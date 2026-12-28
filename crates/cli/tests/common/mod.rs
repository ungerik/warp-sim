//! Helpers for the `warp-sim` binary tests.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The binary under test, with the warp-sim environment hooks cleared.
pub fn warp_sim() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_warp-sim"));
    command
        .env_remove("WARP_SIM_NO_ADAPTER")
        .env_remove("WARP_SIM_TEST_ABORT_AFTER_TILES");
    command
}

/// Runs `command` and returns its output.
pub fn run(command: &mut Command) -> Output {
    match command.output() {
        Ok(output) => output,
        Err(err) => panic!("cannot run {command:?}: {err}"),
    }
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Asserts the exit code, showing stderr on failure.
pub fn assert_exit(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
}

/// `fixtures/scenes/<name>`.
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/scenes")
        .join(name)
}

/// The golden revision id of `fixtures/scenes/<name>`
/// (`fixtures/scenes/revision-ids.json`).
pub fn golden_revision(name: &str) -> String {
    let text = fs::read_to_string(fixture("revision-ids.json")).expect("golden ids");
    let golden: serde_json::Value = serde_json::from_str(&text).expect("golden ids parse");
    golden[name].as_str().expect("golden id").to_owned()
}

/// Writes the tiny (32×18) Schwarzschild fixture, edited, to `dir/name`.
pub fn scene_with(dir: &Path, name: &str, edit: impl FnOnce(&mut serde_json::Value)) -> PathBuf {
    let text = fs::read_to_string(fixture("schwarzschild-tiny.json")).expect("fixture");
    let mut value: serde_json::Value = serde_json::from_str(&text).expect("fixture parses");
    edit(&mut value);
    let path = dir.join(name);
    fs::write(&path, value.to_string()).expect("write scene");
    path
}

/// A fresh directory under the system temp dir, removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "warp-sim-cli-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The assets (height maps, sky pictures) beside a scene file, by name, as
/// the CLI reads them.
pub fn assets_beside(scene: &Path) -> render::environment::AssetBytes {
    let dir = scene.with_file_name("assets");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Default::default();
    };
    entries
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "png" || e == "jpg"))
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&path).expect("an asset"))
        })
        .collect()
}
