//! `warp-sim validate` and the usage-error exit code.

mod common;

use common::{TempDir, assert_exit, fixture, run, scene_with, stderr, stdout, warp_sim};
use serde_json::json;

#[test]
fn prints_the_golden_revision_id() {
    let golden: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("revision-ids.json")).unwrap())
            .unwrap();
    for name in ["schwarzschild-default.json", "minkowski.json"] {
        let output = run(warp_sim().arg("validate").arg(fixture(name)));
        assert_exit(&output, 0);
        assert_eq!(stdout(&output).trim_end(), golden[name], "{name}");
    }
}

#[test]
fn unknown_entity_kind_exits_2_with_the_entity_path() {
    let dir = TempDir::new("validate-kind");
    let scene = scene_with(dir.path(), "bad.json", |v| {
        v["entities"][0]["kind"] = json!("wormhole")
    });
    let output = run(warp_sim().arg("validate").arg(&scene));
    assert_exit(&output, 2);
    let err = stderr(&output);
    assert!(err.contains("invalid scene"), "{err}");
    assert!(
        err.contains(
            "entities[0] (bh).kind: unknown entity kind `wormhole`; known kinds: `black_hole`"
        ),
        "{err}"
    );
    assert!(stdout(&output).is_empty());
}

#[test]
fn non_positive_mass_exits_2_with_the_entity_path() {
    let dir = TempDir::new("validate-mass");
    let scene = scene_with(dir.path(), "bad.json", |v| {
        v["entities"][0]["mass"] = json!(0.0)
    });
    let output = run(warp_sim().arg("validate").arg(&scene));
    assert_exit(&output, 2);
    assert!(
        stderr(&output).contains("entities[0] (bh).mass: must be finite and > 0, got 0.0"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn every_issue_is_listed() {
    let dir = TempDir::new("validate-all");
    let scene = scene_with(dir.path(), "bad.json", |v| {
        v["entities"][0]["spin"] = json!(0.5);
        v["camera"]["width"] = json!(0);
        v["oracle"]["capture_delta"] = json!(0.7);
    });
    let output = run(warp_sim().arg("validate").arg(&scene));
    assert_exit(&output, 2);
    let err = stderr(&output);
    for path in [
        "entities[0] (bh).spin:",
        "camera.width:",
        "oracle.capture_delta:",
    ] {
        assert!(err.contains(path), "{path} missing in {err}");
    }
}

#[test]
fn json_syntax_errors_exit_2_with_a_path() {
    let dir = TempDir::new("validate-nan");
    let path = dir.path().join("nan.json");
    let text = std::fs::read_to_string(fixture("schwarzschild-tiny.json"))
        .unwrap()
        .replace("\"time\": 0.0", "\"time\": NaN");
    std::fs::write(&path, text).unwrap();
    let output = run(warp_sim().arg("validate").arg(&path));
    assert_exit(&output, 2);
    assert!(
        stderr(&output).contains("camera.time: expected value"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn non_utf8_file_is_an_invalid_scene() {
    let dir = TempDir::new("validate-latin1");
    let path = dir.path().join("latin1.json");
    std::fs::write(&path, b"{\"name\": \"caf\xe9\"}").unwrap();
    let output = run(warp_sim().arg("validate").arg(&path));
    assert_exit(&output, 2);
    assert!(
        stderr(&output).contains("(root): not UTF-8 text"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn missing_file_exits_1() {
    let dir = TempDir::new("validate-missing");
    let output = run(warp_sim().arg("validate").arg(dir.path().join("nope.json")));
    assert_exit(&output, 1);
    assert!(stderr(&output).contains("nope.json"));
}

#[test]
fn usage_errors_exit_64() {
    let cases: &[&[&str]] = &[
        &[],
        &["frobnicate"],
        &["validate"],
        &["render"],
        &["render", "s.json", "--tile-size", "0"],
        &["render", "s.json", "--tile-size", "7"],
        &["render", "s.json", "--threads", "zero"],
        &["render", "s.json", "--bogus"],
    ];
    for args in cases {
        let output = run(warp_sim().args(*args));
        assert_exit(&output, 64);
        assert!(!stderr(&output).is_empty(), "{args:?}");
    }
}

#[test]
fn help_and_version_exit_0() {
    for flag in ["--help", "--version"] {
        let output = run(warp_sim().arg(flag));
        assert_exit(&output, 0);
        assert!(stdout(&output).contains("warp-sim"), "{flag}");
    }
}

/// A closed stdout is reported as a runtime error (exit 1, or 0 when the
/// revision id still fit into the pipe before it closed), never a panic.
#[test]
fn closed_stdout_is_not_a_panic() {
    let scene = fixture("schwarzschild-tiny.json");
    let mut child = warp_sim()
        .arg("validate")
        .arg(&scene)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn warp-sim");
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("wait");
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(!err.contains("panicked"), "{err}");
    assert!(matches!(output.status.code(), Some(0 | 1)), "{output:?}");
}
