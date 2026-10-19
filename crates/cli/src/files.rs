//! File access: reading scene files, and atomic writes so a reader never
//! sees a partial output or checkpoint.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::CliError;

/// Reads a scene file. An unreadable file is a runtime error (exit 1); a
/// file that is not UTF-8 is an invalid scene (exit 2), since JSON is UTF-8.
pub fn read_scene(path: &Path) -> Result<String, CliError> {
    let bytes = fs::read(path)
        .map_err(|err| CliError::runtime(format_args!("reading {}", path.display()), err))?;
    String::from_utf8(bytes).map_err(|err| CliError::InvalidScene {
        file: path.to_owned(),
        issues: vec![scene::Issue {
            path: scene::ROOT_PATH.to_owned(),
            message: format!("not UTF-8 text: {err}"),
        }],
    })
}

/// Writes `bytes` to a temporary file next to `path`, then renames it over
/// `path`. A process killed mid-write leaves at most a stray temporary file
/// (see [`is_temp_file_of`]), never a truncated `path`.
///
/// The temporary file is created exclusively (`create_new`, which also
/// refuses a symbolic link planted at that name) under an unpredictable
/// name, so another user sharing the directory cannot redirect the write.
/// The rename replaces whatever is at `path` without following it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (tmp, mut file) = create_temp(path)?;
    if let Err(err) = file.write_all(bytes) {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    drop(file);
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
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
        format!("no free temporary file name next to {}", path.display()),
    ))
}

/// `.<name>.tmp-<pid>-<nonce>` next to `path`. The pid keeps concurrent
/// processes apart; the nonce (a hash of the pid, a counter and the clock)
/// makes the name unpredictable to other users.
fn temp_path(path: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no file name", path.display()),
        )
    })?;
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut hasher = blake3::Hasher::new();
    hasher.update(&pid.to_le_bytes());
    hasher.update(&COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    hasher.update(&nanos.to_le_bytes());
    let nonce = hasher.finalize().to_hex();
    Ok(path.with_file_name(format!(
        ".{}.tmp-{pid}-{}",
        name.to_string_lossy(),
        &nonce[..16]
    )))
}

/// Whether `file_name` is a temporary file [`write_atomic`] made for a file
/// named `target_name` (by any process).
pub fn is_temp_file_of(file_name: &str, target_name: &str) -> bool {
    file_name
        .strip_prefix('.')
        .and_then(|rest| rest.strip_prefix(target_name))
        .is_some_and(|rest| rest.starts_with(".tmp-"))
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

    #[test]
    fn recognises_its_temp_files() {
        let tmp = temp_path(Path::new("dir/tile.bin")).unwrap();
        let tmp_name = tmp.file_name().unwrap().to_str().unwrap();
        assert!(is_temp_file_of(tmp_name, "tile.bin"));
        assert!(is_temp_file_of(".tile.bin.tmp-123", "tile.bin"));
        assert!(!is_temp_file_of("tile.bin", "tile.bin"));
        assert!(!is_temp_file_of(".other.bin.tmp-1", "tile.bin"));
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
