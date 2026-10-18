//! File access: reading scene files, and atomic writes so a reader never
//! sees a partial output or checkpoint.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = temp_path(path)?;
    if let Err(err) = fs::write(&tmp, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// `.<name>.tmp-<pid>` next to `path`; the pid keeps concurrent processes
/// from clobbering each other's temporary files.
fn temp_path(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no file name", path.display()),
        )
    })?;
    Ok(path.with_file_name(format!(
        ".{}.tmp-{}",
        name.to_string_lossy(),
        std::process::id()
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

    #[test]
    fn fails_without_a_file_name() {
        assert!(write_atomic(Path::new("/"), b"x").is_err());
    }
}
