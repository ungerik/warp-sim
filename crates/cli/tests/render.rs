//! `warp-sim render` end to end with the real oracle, on 32×18 images
//! (about 600 rays at the default 1e-12 tolerance; the test profile builds
//! the binary with opt-level 2).

mod common;

use std::fs;
use std::path::Path;

use common::{TempDir, assert_exit, fixture, run, scene_with, stderr, warp_sim};
use serde_json::json;

/// BLAKE3 of the probe dump of `fixtures/scenes/schwarzschild-tiny.json`.
/// The oracle's render path uses only IEEE basic operations and `libm`, so
/// the bytes are the same on every platform. A change here means the oracle,
/// the probe set or the dump format changed: check why, then update.
const TINY_PROBE_DUMP_BLAKE3: &str =
    "fc77c7e78fa6261073fed11675a6bca73842d31d1544da7cd4055edbdce37d08";

fn render(scene: &Path, out_dir: &Path) -> std::process::Command {
    let mut command = warp_sim();
    command
        .arg("render")
        .arg(scene)
        .arg("-o")
        .arg(out_dir.join("still.png"))
        .args(["--tile-size", "8"]);
    command
}

fn outputs(out_dir: &Path) -> (Vec<u8>, Vec<u8>) {
    let png = fs::read(out_dir.join("still.png")).expect("PNG written");
    let dump = fs::read(out_dir.join("still.probes.json")).expect("probe dump written");
    (png, dump)
}

#[test]
fn bad_scene_exits_2_with_the_entity_path() {
    let dir = TempDir::new("render-bad");
    type Edit = fn(&mut serde_json::Value);
    let cases: [(&str, Edit, &str); 2] = [
        (
            "kind.json",
            |v| v["entities"][0]["kind"] = json!("wormhole"),
            "entities[0] (bh).kind: unknown entity kind `wormhole`",
        ),
        (
            "mass.json",
            |v| v["entities"][0]["mass"] = json!(-2.0),
            "entities[0] (bh).mass: must be finite and > 0, got -2.0",
        ),
    ];
    for (name, edit, expected) in cases {
        let scene = scene_with(dir.path(), name, edit);
        let output = run(render(&scene, dir.path()).arg("--oracle-only"));
        assert_exit(&output, 2);
        assert!(stderr(&output).contains(expected), "{}", stderr(&output));
        assert!(!dir.path().join("still.png").exists());
    }
}

#[test]
fn no_adapter_renders_oracle_outputs_and_exits_0() {
    let dir = TempDir::new("render-noadapter");
    let output = run(
        render(&fixture("schwarzschild-tiny.json"), dir.path()).env("WARP_SIM_NO_ADAPTER", "1")
    );
    assert_exit(&output, 0);
    let err = stderr(&output);
    assert!(err.contains("no adapter, oracle only"), "{err}");
    assert!(err.contains("resumed 0 of 12 tiles"), "{err}");

    let (png, dump) = outputs(dir.path());
    let reader = png::Decoder::new(std::io::Cursor::new(&png))
        .read_info()
        .unwrap();
    let info = reader.info();
    assert_eq!((info.width, info.height), (32, 18));
    let text = |key: &str| {
        info.uncompressed_latin1_text
            .iter()
            .find(|t| t.keyword == key)
            .map(|t| t.text.clone())
    };
    let golden: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(fixture("revision-ids.json")).unwrap()).unwrap();
    let revision = golden["schwarzschild-tiny.json"].as_str().unwrap();
    assert_eq!(text("warp-sim:revision").as_deref(), Some(revision));
    assert_eq!(
        text("warp-sim:scene").as_deref(),
        Some("schwarzschild-tiny.json")
    );
    assert!(text("Software").unwrap().starts_with("warp-sim "));

    let dump: serde_json::Value = serde_json::from_slice(&dump).unwrap();
    assert_eq!(dump["revision"], revision);
    let probes = dump["probes"].as_array().unwrap();
    assert_eq!(probes.len(), 257);
    // The last probe is the centre pixel: inside the shadow at r = 30 M.
    assert_eq!(probes[256]["px"], 16);
    assert_eq!(probes[256]["py"], 9);
    assert_eq!(probes[256]["class"], "CAPTURED");
    assert_eq!(probes[0]["class"], "SKY");

    assert!(
        !dir.path().join("still.png.tiles").exists(),
        "checkpoints removed"
    );
}

#[test]
fn resume_after_kill_gives_identical_outputs() {
    let scene = fixture("schwarzschild-tiny.json");
    let reference = TempDir::new("render-reference");
    assert_exit(
        &run(render(&scene, reference.path()).arg("--oracle-only")),
        0,
    );

    let dir = TempDir::new("render-resume");
    let killed = run(render(&scene, dir.path())
        .arg("--oracle-only")
        .env("WARP_SIM_TEST_ABORT_AFTER_TILES", "5"));
    assert_exit(&killed, 1);
    assert!(
        stderr(&killed).contains("aborted after 5 checkpointed tiles"),
        "{}",
        stderr(&killed)
    );
    assert!(!dir.path().join("still.png").exists());
    let tiles = fs::read_dir(dir.path().join("still.png.tiles"))
        .unwrap()
        .count();
    assert_eq!(tiles, 5);

    let resumed = run(render(&scene, dir.path()).arg("--oracle-only"));
    assert_exit(&resumed, 0);
    assert!(
        stderr(&resumed).contains("resumed 5 of 12 tiles"),
        "{}",
        stderr(&resumed)
    );
    assert_eq!(outputs(dir.path()), outputs(reference.path()));
    assert!(!dir.path().join("still.png.tiles").exists());
}

#[test]
fn no_resume_ignores_checkpoints() {
    let scene = fixture("schwarzschild-tiny.json");
    let dir = TempDir::new("render-noresume");
    let killed = run(render(&scene, dir.path())
        .arg("--oracle-only")
        .env("WARP_SIM_TEST_ABORT_AFTER_TILES", "3"));
    assert_exit(&killed, 1);
    let fresh = run(render(&scene, dir.path()).args(["--oracle-only", "--no-resume"]));
    assert_exit(&fresh, 0);
    assert!(
        stderr(&fresh).contains("resumed 0 of 12 tiles"),
        "{}",
        stderr(&fresh)
    );
}

#[test]
fn renders_are_deterministic_and_match_the_golden_probe_dump() {
    let scene = fixture("schwarzschild-tiny.json");
    let first = TempDir::new("render-det-1");
    let second = TempDir::new("render-det-2");
    assert_exit(&run(render(&scene, first.path()).arg("--oracle-only")), 0);
    // Another tiling and one thread: pixels depend only on the job.
    let mut other_tiling = warp_sim();
    other_tiling
        .arg("render")
        .arg(&scene)
        .arg("-o")
        .arg(second.path().join("still.png"))
        .args(["--oracle-only", "--threads", "1", "--tile-size", "5"]);
    assert_exit(&run(&mut other_tiling), 0);
    let (png_a, dump_a) = outputs(first.path());
    let (png_b, dump_b) = outputs(second.path());
    assert_eq!(dump_a, dump_b, "probe dumps differ between runs");
    assert_eq!(png_a, png_b, "PNGs differ between runs");
    assert_eq!(
        blake3::hash(&dump_a).to_hex().as_str(),
        TINY_PROBE_DUMP_BLAKE3,
        "golden probe-dump checksum"
    );
}

#[test]
fn default_output_paths() {
    let dir = TempDir::new("render-defaults");
    let scene = scene_with(dir.path(), "tiny-copy.json", |_| {});
    let output =
        run(warp_sim()
            .current_dir(dir.path())
            .args(["render", "tiny-copy.json", "--oracle-only"]));
    assert_exit(&output, 0);
    assert!(dir.path().join("tiny-copy.png").exists());
    assert!(dir.path().join("tiny-copy.probes.json").exists());
    assert!(!dir.path().join("tiny-copy.png.tiles").exists());
    assert!(scene.exists());
}
