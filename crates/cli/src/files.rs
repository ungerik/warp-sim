//! File access: reading scene files, and atomic writes so a reader never
//! sees a partial output or checkpoint.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::CliError;

/// Reads a scene file. An unreadable file is a runtime error (exit 1); a
/// file that is not UTF-8 is an invalid scene (exit 2), since JSON is UTF-8.
/// One leading byte order mark (written by some Windows editors) is dropped,
/// as browsers do when the editor reads the same file, so both see the same
/// text and revision id.
pub fn read_scene(path: &Path) -> Result<String, CliError> {
    let bytes = fs::read(path).map_err(|err| CliError::io("reading", path, err))?;
    let mut text = String::from_utf8(bytes).map_err(|err| CliError::InvalidScene {
        file: path.to_owned(),
        issues: vec![scene::Issue {
            path: scene::ROOT_PATH.to_owned(),
            message: format!("not UTF-8 text: {err}"),
        }],
    })?;
    if text.starts_with('\u{FEFF}') {
        text.drain(..'\u{FEFF}'.len_utf8());
    }
    Ok(text)
}

/// The folder of a scene file's assets: `assets/` beside it
/// (`docs/designs/s4-demo.md`, decision R3).
pub fn assets_dir(scene: &Path) -> PathBuf {
    parent_dir(scene).join("assets")
}

/// The height assets `grids` name, read from `dir` as `<hash>.png`. An
/// absent asset is left out, so the terrain reports it missing (an invalid
/// scene); one that is not a regular file (a symbolic link, a FIFO that
/// would block the open, a folder), is larger than a 16-bit PNG of its grid
/// can be, or cannot be read is an I/O failure (exit 1), read no further
/// than that size.
pub fn read_assets(
    dir: &Path,
    grids: &[render::environment::GridSpec],
) -> Result<render::environment::AssetBytes, CliError> {
    let mut assets = render::environment::AssetBytes::new();
    for grid in grids {
        let path = dir.join(format!("{}.png", grid.asset));
        let fail = |err: &dyn std::fmt::Display| CliError::io("reading", &path, err);
        // Looked at before it is opened, without following a link.
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_file() => {}
            Ok(_) => return Err(fail(&"not a regular file")),
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(fail(&err)),
        }
        let file = fs::File::open(&path).map_err(|err| fail(&err))?;
        let most = largest_png(grid.samples);
        let mut bytes = Vec::new();
        file.take(most + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| fail(&err))?;
        if bytes.len() as u64 > most {
            return Err(fail(&format_args!(
                "larger than a {0}x{0} height asset can be ({most} bytes)",
                grid.samples
            )));
        }
        assets.insert(grid.asset.clone(), bytes);
    }
    Ok(assets)
}

/// The most bytes a sky picture's file may take.
const MAX_SKY_IMAGE_BYTES: u64 = 256 << 20;

/// The sky picture `asset` names, read from `dir` as `<hash>.png`, `.jpg` or
/// `.jpeg`, the first that exists. Absent, not a regular file and too large
/// are treated as in [`read_assets`].
pub fn read_sky_image(
    dir: &Path,
    asset: &str,
) -> Result<render::environment::AssetBytes, CliError> {
    let mut assets = render::environment::AssetBytes::new();
    for extension in ["png", "jpg", "jpeg"] {
        let path = dir.join(format!("{asset}.{extension}"));
        let fail = |err: &dyn std::fmt::Display| CliError::io("reading", &path, err);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_file() => {}
            Ok(_) => return Err(fail(&"not a regular file")),
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(fail(&err)),
        }
        let file = fs::File::open(&path).map_err(|err| fail(&err))?;
        let mut bytes = Vec::new();
        file.take(MAX_SKY_IMAGE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| fail(&err))?;
        if bytes.len() as u64 > MAX_SKY_IMAGE_BYTES {
            return Err(fail(&format_args!(
                "larger than a sky picture may be ({MAX_SKY_IMAGE_BYTES} bytes)"
            )));
        }
        assets.insert(asset.to_owned(), bytes);
        break;
    }
    Ok(assets)
}

/// The most bytes a `samples` × `samples` 16-bit greyscale PNG takes: its
/// rows uncompressed (two bytes a sample and a filter byte), the deflate and
/// chunk framing (well under 1/64 of that), and 64 KiB for the headers and
/// any text chunks.
fn largest_png(samples: u32) -> u64 {
    let s = u64::from(samples);
    let raw = s * (2 * s + 1);
    raw + raw / 64 + 65_536
}

/// Writes `bytes` to a temporary file next to `path`, then renames it over
/// `path`. A process killed mid-write leaves at most a stray temporary file
/// (see [`temp_target`]), never a truncated `path`.
///
/// The temporary file is created exclusively (`create_new`, which also
/// refuses a symbolic link planted at that name) under an unpredictable
/// name, so another user sharing the directory cannot redirect the write.
/// The rename replaces whatever is at `path` without following it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_via_temp(path, bytes, false)
}

/// [`write_atomic`], and the data and the rename are on disk when it
/// returns: for the final outputs, after which the checkpoints that could
/// rebuild them are deleted. Tiles skip this; their checksum catches a write
/// torn by a crash.
pub fn write_durable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_via_temp(path, bytes, true)
}

fn write_via_temp(path: &Path, bytes: &[u8], durable: bool) -> io::Result<()> {
    let (tmp, mut file) = create_temp(path)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| if durable { sync(&file) } else { Ok(()) });
    drop(file);
    if let Err(err) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    #[cfg(unix)]
    if durable {
        // The rename itself lives in the directory. Best effort: the output
        // is in place either way, and some file systems cannot sync a
        // directory at all.
        let _ = fs::File::open(parent_dir(path)).and_then(|dir| sync(&dir));
    }
    Ok(())
}

/// The directory holding `path`: its parent, `.` for a bare file name.
pub fn parent_dir(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// The last component of `path`, which must name a file.
fn file_name(path: &Path) -> io::Result<&OsStr> {
    path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no file name", crate::report::shown(path)),
        )
    })
}

/// `sync_all`. On macOS that is the full flush `F_FULLFSYNC`, which some
/// network and FUSE file systems reject; a plain `fsync` is what they offer,
/// so it is tried next (as SQLite does). Elsewhere `sync_all` already is
/// `fsync`, and retrying a failed one could report success for lost data.
fn sync(file: &fs::File) -> io::Result<()> {
    let result = file.sync_all();
    #[cfg(target_vendor = "apple")]
    if result.is_err() {
        use std::os::fd::AsRawFd;
        // SAFETY: a valid open descriptor; fsync has no other preconditions.
        if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
            return Ok(());
        }
    }
    result
}

/// Held while a render writes its outputs: a second render of the same PNG
/// refuses to start instead of interleaving its outputs and checkpoint
/// cleanup with this one's. The lock file ([`lock_path`]) is removed when the
/// guard drops.
pub struct OutputLock {
    #[cfg(unix)]
    path: PathBuf,
    #[cfg(unix)]
    file: fs::File,
}

impl Drop for OutputLock {
    fn drop(&mut self) {
        // Unlinked while still held; a waiting process re-checks the path.
        // Only if the path still names the locked file: a file renamed over
        // it since is someone's data, not the lock.
        #[cfg(unix)]
        if names_file(&self.path, &self.file) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// The lock file of `png`: `.<png name>.lock` next to it.
pub fn lock_path(png: &Path) -> io::Result<PathBuf> {
    let mut lock_name = OsString::from(".");
    lock_name.push(file_name(png)?);
    lock_name.push(".lock");
    Ok(png.with_file_name(lock_name))
}

/// Whether `path` (not followed if a symbolic link) is the open `file`.
#[cfg(unix)]
fn names_file(path: &Path, file: &fs::File) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::symlink_metadata(path), file.metadata()) {
        (Ok(now), Ok(held)) => (now.dev(), now.ino()) == (held.dev(), held.ino()),
        _ => false,
    }
}

/// Takes the output lock of `png` without waiting. `Ok(None)` means another
/// process holds it.
#[cfg(unix)]
pub fn lock_output(png: &Path) -> io::Result<Option<OutputLock>> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    let path = lock_path(png)?;
    // The holder unlinks the file before releasing it, so a lock taken on a
    // file no longer at the path is retried on the new one.
    for _ in 0..16 {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)?;
        // SAFETY: a valid open descriptor; flock has no other preconditions.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let err = io::Error::last_os_error();
            return match err.kind() {
                io::ErrorKind::WouldBlock => Ok(None),
                _ => Err(err),
            };
        }
        if names_file(&path, &file) {
            return Ok(Some(OutputLock { path, file }));
        }
    }
    Err(io::Error::other(format!(
        "lock file {} keeps being replaced",
        crate::report::shown(&path)
    )))
}

/// No advisory locks here: renders of the same output are not serialised.
#[cfg(not(unix))]
pub fn lock_output(_png: &Path) -> io::Result<Option<OutputLock>> {
    Ok(Some(OutputLock {}))
}

/// Creates `.<name>.tmp-<pid>-<nonce>` next to `path`, retrying on the
/// (unlikely) collision with an existing file.
fn create_temp(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    for _ in 0..16 {
        let tmp = temp_path(path)?;
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => return Ok((tmp, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "no free temporary file name next to {}",
            crate::report::shown(path)
        ),
    ))
}

/// `.<name>.tmp-<pid>-<nonce>` next to `path`. The pid keeps concurrent
/// processes apart; the nonce (a counter hashed with keys from the operating
/// system's random source) makes the name unpredictable to other users.
fn temp_path(path: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = file_name(path)?;
    let pid = std::process::id();
    let nonce = RandomState::new().hash_one(COUNTER.fetch_add(1, Ordering::Relaxed));
    Ok(path.with_file_name(format!(
        ".{}.tmp-{pid}-{nonce:016x}",
        name.to_string_lossy()
    )))
}

/// The name of the file a temporary file named `file_name` was made for by
/// [`write_atomic`] (in any process); `None` if it is no such file.
pub fn temp_target(file_name: &str) -> Option<&str> {
    let (target, _) = file_name.strip_prefix('.')?.split_once(".tmp-")?;
    Some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_replaces_without_leaving_temp_files() {
        let dir = crate::test_support::TempDir::new("files");
        let path = dir.path().join("out.bin");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["out.bin"]);
    }

    /// A leading byte order mark is dropped (one only); the scene and its
    /// revision id are those of the same file without it.
    #[test]
    fn scene_files_with_a_byte_order_mark_read_as_without() {
        let dir = crate::test_support::TempDir::new("files-bom");
        let plain =
            fs::read_to_string(crate::test_support::fixture("schwarzschild-tiny.json")).unwrap();
        let bom = dir.path().join("bom.json");
        fs::write(&bom, format!("\u{FEFF}{plain}")).unwrap();
        let text = read_scene(&bom).unwrap();
        assert_eq!(text, plain);
        assert_eq!(
            scene::revision_id(&text).unwrap(),
            scene::revision_id(&plain).unwrap()
        );

        let twice = dir.path().join("twice.json");
        fs::write(&twice, format!("\u{FEFF}\u{FEFF}{plain}")).unwrap();
        assert!(read_scene(&twice).unwrap().starts_with('\u{FEFF}'));
    }

    /// One render at a time per output: the second lock attempt fails while
    /// the first is held, and the lock file goes with the guard.
    #[cfg(unix)]
    #[test]
    fn output_lock_is_exclusive_and_cleaned_up() {
        let dir = crate::test_support::TempDir::new("files-lock");
        let png = dir.path().join("out.png");
        let first = lock_output(&png).unwrap().expect("free lock");
        assert!(dir.path().join(".out.png.lock").exists());
        assert!(lock_output(&png).unwrap().is_none(), "second holder");
        drop(first);
        assert!(!dir.path().join(".out.png.lock").exists());
        assert!(lock_output(&png).unwrap().is_some());
    }

    /// The guard deletes its own lock file only: a file renamed over the
    /// lock's name while it is held (an output the file system maps onto
    /// that name) stays.
    #[cfg(unix)]
    #[test]
    fn output_lock_never_deletes_a_file_that_replaced_it() {
        let dir = crate::test_support::TempDir::new("files-lock-replaced");
        let png = dir.path().join("out.png");
        let lock = lock_output(&png).unwrap().expect("free lock");
        let path = lock_path(&png).unwrap();
        assert_eq!(path, dir.path().join(".out.png.lock"));
        write_atomic(&path, b"probe dump").unwrap();
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), b"probe dump");
    }

    #[test]
    fn durable_writes_replace_without_leaving_temp_files() {
        let dir = crate::test_support::TempDir::new("files-durable");
        let path = dir.path().join("out.png");
        write_durable(&path, b"first").unwrap();
        write_durable(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn recognises_its_temp_files() {
        let tmp = temp_path(Path::new("dir/tile.bin")).unwrap();
        let tmp_name = tmp.file_name().unwrap().to_str().unwrap();
        assert_eq!(temp_target(tmp_name), Some("tile.bin"));
        assert_eq!(temp_target(".tile.bin.tmp-123"), Some("tile.bin"));
        assert_eq!(temp_target("tile.bin"), None);
        assert_eq!(temp_target(".tile.bin"), None);
    }

    /// A symbolic link planted at a temporary name is never followed: the
    /// name is unpredictable, and even a collision fails `create_new`.
    #[cfg(unix)]
    #[test]
    fn temp_names_are_unique_and_never_followed() {
        let dir = crate::test_support::TempDir::new("files-symlink");
        let target = dir.path().join("out.bin");
        let a = temp_path(&target).unwrap();
        let b = temp_path(&target).unwrap();
        assert_ne!(a, b, "temporary names repeat");

        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"keep").unwrap();
        std::os::unix::fs::symlink(&victim, &a).unwrap();
        let err = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&a)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        write_atomic(&target, b"data").unwrap();
        assert_eq!(fs::read(&victim).unwrap(), b"keep");
        assert_eq!(fs::read(&target).unwrap(), b"data");
    }

    #[test]
    fn fails_without_a_file_name() {
        assert!(write_atomic(Path::new("/"), b"x").is_err());
    }
}
