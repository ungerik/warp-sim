//! Hardened file I/O shared across `crates/server`: BOM-stripping UTF-8 scene
//! reads, bounded regular-file terrain asset reads (matching `crates/cli/src/files.rs`),
//! and atomic/durable file writes.

use std::ffi::OsString;
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use render::environment::{AssetBytes, GridSpec};

use crate::error::EngineError;

/// Strips one leading UTF-8 BOM (`\u{FEFF}`) if present, matching the CLI and
/// browser so both compute identical revision IDs.
pub fn strip_utf8_bom(mut text: String) -> String {
    if text.starts_with('\u{FEFF}') {
        text.drain(..'\u{FEFF}'.len_utf8());
    }
    text
}

/// Reads a scene file as UTF-8, dropping one leading BOM. An unreadable file is
/// `EngineError::Io` (exit 1); non-UTF-8 bytes are `EngineError::InvalidScene`
/// (exit 2).
pub fn read_scene_file(path: &Path) -> Result<String, EngineError> {
    let bytes = fs::read(path).map_err(|err| EngineError::io("reading", path, err))?;
    let text = String::from_utf8(bytes)
        .map_err(|err| EngineError::invalid_scene_root(path, format!("not UTF-8 text: {err}")))?;
    Ok(strip_utf8_bom(text))
}

/// Reads height assets named by `grids` from `dir` as `<hash>.png`.
///
/// Mirrors `crates/cli/src/files.rs::read_assets`:
/// - Absent files are omitted so `diff::columns::load_terrain` reports them as
///   invalid-scene missing-asset issues (exit 2).
/// - Symlinks, FIFOs, and directories are refused before opening (`symlink_metadata`).
/// - Reads are capped at [`largest_png`] bytes for the grid's sample count.
/// - I/O failures surface as `EngineError::Io` (exit 1), never silently ignored.
pub fn read_terrain_assets(
    dir: Option<&Path>,
    grids: &[GridSpec],
) -> Result<AssetBytes, EngineError> {
    let mut assets = AssetBytes::new();
    if grids.is_empty() {
        return Ok(assets);
    }
    let Some(dir) = dir else {
        // Leave `assets` empty so `diff::columns::load_terrain` emits the exact
        // per-grid invalid-scene missing-asset issues.
        return Ok(assets);
    };
    for grid in grids {
        if assets.contains_key(&grid.asset) {
            continue;
        }
        let path = dir.join(format!("{}.png", grid.asset));
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_file() => {}
            Ok(_) => {
                return Err(EngineError::io("reading", &path, "not a regular file"));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(EngineError::io("reading", &path, err)),
        }
        let file = fs::File::open(&path).map_err(|err| EngineError::io("reading", &path, err))?;
        let most = largest_png(grid.samples);
        let mut bytes = Vec::new();
        file.take(most + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| EngineError::io("reading", &path, err))?;
        if bytes.len() as u64 > most {
            return Err(EngineError::io(
                "reading",
                &path,
                format!(
                    "larger than a {}x{} height asset can be ({most} bytes)",
                    grid.samples, grid.samples
                ),
            ));
        }
        assets.insert(grid.asset.clone(), bytes);
    }
    Ok(assets)
}

/// The most bytes a sky picture's file may take.
const MAX_SKY_IMAGE_BYTES: u64 = 256 << 20;

/// The sky picture `asset` names, read from `dir` as `<hash>.png`, `.jpg` or
/// `.jpeg`, the first that exists. Absent, not a regular file and too large
/// are treated as in [`read_terrain_assets`].
pub fn read_sky_image(dir: Option<&Path>, asset: &str) -> Result<AssetBytes, EngineError> {
    let mut assets = AssetBytes::new();
    let Some(dir) = dir else {
        // `diff::columns::load_sky_image` reports the picture missing.
        return Ok(assets);
    };
    for extension in ["png", "jpg", "jpeg"] {
        let path = dir.join(format!("{asset}.{extension}"));
        let fail = |err: &dyn std::fmt::Display| EngineError::io("reading", &path, err);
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

fn largest_png(samples: u32) -> u64 {
    let s = u64::from(samples);
    let raw = s * (2 * s + 1);
    raw + raw / 64 + 65_536
}

/// Atomically writes `bytes` to `path` via an exclusively created sibling
/// temporary file + `sync_all` + `rename`, creating parent directories as
/// needed.
pub fn write_atomic_durable(path: &Path, bytes: &[u8]) -> Result<(), EngineError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| EngineError::io("creating", parent, err))?;
    }
    let (tmp, mut file) =
        create_temp(path).map_err(|err| EngineError::io("creating temp file for", path, err))?;
    let write_res = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(EngineError::io("writing", path, err));
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(EngineError::io("renaming", path, err));
    }
    Ok(())
}

fn create_temp(target: &Path) -> io::Result<(PathBuf, fs::File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let stem = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let pid = std::process::id();
    for _ in 0..32 {
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let nonce = RandomState::new().hash_one((pid, seq));
        let mut name = OsString::from(".warp-sim.");
        name.push(stem);
        name.push(format!(".{pid}.{nonce:016x}.tmp"));
        let tmp = parent.join(name);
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
        "could not allocate unique temporary file",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(asset: &str, samples: u32) -> GridSpec {
        GridSpec {
            asset: asset.to_owned(),
            cell: 30.0,
            samples,
        }
    }

    // Terrain assets are named by a scene (an MCP client may send any scene
    // with any `assets_dir`), so the reader only takes regular files of a
    // plausible size: a symlink or directory is an I/O error (exit 1) before
    // it is opened, an oversized file is refused after reading one byte past
    // the cap, and a missing file is left out so `load_terrain` reports it as
    // a scene issue (exit 2) naming the grid.
    // Value: protects=missing assets omitted, symlinks/directories/oversized files refused as Io, duplicates read once, no dir means no reads; fails_when=symlink_metadata becomes metadata (follows links), the size cap is dropped, or NotFound turns into an Io error; why_new=no test read terrain assets from disk; seam=temp directory with hand-made files; no_claim=FIFOs (same branch as directories)
    #[test]
    fn terrain_assets_are_regular_files_of_bounded_size() {
        let dir = std::env::temp_dir().join(format!("warp-sim-assets-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let samples = 4;
        let cap = largest_png(samples) as usize;
        fs::write(dir.join("good.png"), b"png bytes").unwrap();
        fs::write(dir.join("exact.png"), vec![0u8; cap]).unwrap();
        fs::write(dir.join("huge.png"), vec![0u8; cap + 1]).unwrap();
        fs::create_dir(dir.join("folder.png")).unwrap();

        // No directory: nothing is read, `load_terrain` reports the grids.
        assert!(
            read_terrain_assets(None, &[grid("good", samples)])
                .unwrap()
                .is_empty()
        );

        let assets = read_terrain_assets(
            Some(&dir),
            &[
                grid("good", samples),
                grid("missing", samples),
                grid("good", samples),
                grid("exact", samples),
            ],
        )
        .unwrap();
        assert_eq!(assets.len(), 2, "missing assets are omitted");
        assert_eq!(assets["good"], b"png bytes");
        assert_eq!(assets["exact"].len(), cap);

        let refused = |name: &str| match read_terrain_assets(Some(&dir), &[grid(name, samples)])
            .unwrap_err()
        {
            EngineError::Io { path, detail, .. } => {
                assert_eq!(path, dir.join(format!("{name}.png")));
                detail
            }
            other => panic!("{name}: {other:?}"),
        };
        assert!(refused("huge").contains("larger than a 4x4 height asset"));
        assert!(refused("folder").contains("not a regular file"));

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("good.png"), dir.join("link.png")).unwrap();
            assert!(refused("link").contains("not a regular file"));
        }

        fs::remove_dir_all(&dir).unwrap();
    }
}
