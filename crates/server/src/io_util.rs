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
