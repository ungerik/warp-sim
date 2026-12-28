//! `warp-sim validate` and the usage-error exit code.

mod common;

use common::{
    TempDir, assert_exit, fixture, golden_revision, run, scene_with, stderr, stdout, warp_sim,
};
use serde_json::json;

#[test]
fn prints_the_golden_revision_id() {
    for name in ["schwarzschild-default.json", "minkowski.json"] {
        let output = run(warp_sim().arg("validate").arg(fixture(name)));
        assert_exit(&output, 0);
        assert_eq!(stdout(&output).trim_end(), golden_revision(name), "{name}");
    }
}

#[test]
fn unknown_entity_kind_exits_2_with_the_entity_path() {
    let dir = TempDir::new("validate-kind");
    let scene = scene_with(dir.path(), "bad.json", |v| {
        v["entities"][0]["kind"] = json!("white_hole")
    });
    let output = run(warp_sim().arg("validate").arg(&scene));
    assert_exit(&output, 2);
    let err = stderr(&output);
    assert!(err.contains("invalid scene"), "{err}");
    assert!(
        err.contains(
            "entities[0] (bh).kind: unknown entity kind `white_hole`; known kinds: `black_hole`"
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
        v["entities"][0]["spin"] = json!(1.0);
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

/// Showcase Demo 6's scene file, its height assets in `assets/` beside it.
fn s4_scene() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo/s4/papoose.json")
}

// Value: protects=the CLI reads a desert scene's height assets from assets/ beside the scene file, and a missing asset, or one edited under its old name, is an invalid scene (exit 2) naming the file and the grid (decision R3), while a folder or an oversized file under an asset's name is an I/O failure (exit 1) read no further than the grid's PNG can be; fails_when=read_assets looks elsewhere, reads whatever it finds, load skips the terrain or lets a stale asset through, or load_terrain loses the grid index in the issue path; why_new=no CLI test ran a desert scene: demo_posters.rs and demo_files.rs read the assets with helpers of their own; seam=none; no_claim=the rendered pixels (demo_posters.rs, GPU)
#[test]
fn a_desert_scene_validates_on_the_assets_beside_it_and_names_a_missing_or_stale_one() {
    let scene = s4_scene();
    let text = std::fs::read_to_string(&scene).expect("the S4 scene");
    let output = run(warp_sim().arg("validate").arg(&scene));
    assert_exit(&output, 0);
    let revision = scene::revision_id(&text)
        .expect("a valid scene")
        .to_string();
    assert_eq!(stdout(&output).trim_end(), revision);

    // The same scene in a folder without its assets: the first grid's is
    // missing.
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let names: Vec<String> = value["entities"][0]["terrain"]
        .as_array()
        .expect("terrain grids")
        .iter()
        .map(|grid| grid["asset"].as_str().expect("an asset name").to_owned())
        .collect();
    assert_eq!(names.len(), 3);
    let dir = TempDir::new("validate-assets");
    let copy = dir.path().join("papoose.json");
    std::fs::write(&copy, &text).unwrap();
    let output = run(warp_sim().arg("validate").arg(&copy));
    assert_exit(&output, 2);
    let err = stderr(&output);
    assert!(
        err.contains("invalid scene") && err.contains("papoose.json"),
        "{err}"
    );
    assert!(
        err.contains(&format!(
            "entities[0] (site).terrain[0].asset: asset {} is missing",
            names[0]
        )),
        "{err}"
    );

    // Every asset beside the copy, the middle grid's edited under its old
    // name: refused at that grid.
    let assets = dir.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    for name in &names {
        let file = format!("{name}.png");
        std::fs::copy(
            scene.with_file_name("assets").join(&file),
            assets.join(&file),
        )
        .expect("copy an asset");
    }
    let stale = assets.join(format!("{}.png", names[1]));
    let original = std::fs::read(&stale).unwrap();
    let mut edited = original.clone();
    *edited.last_mut().unwrap() ^= 1;
    std::fs::write(&stale, &edited).unwrap();
    let output = run(warp_sim().arg("validate").arg(&copy));
    assert_exit(&output, 2);
    let err = stderr(&output);
    assert!(
        err.contains(&format!(
            "entities[0] (site).terrain[1].asset: asset {}: its BLAKE3 hash is ",
            names[1]
        )),
        "{err}"
    );

    // Something else under the asset's name: a folder, or a file larger
    // than the middle grid's 800 × 800 PNG can be.
    std::fs::remove_file(&stale).unwrap();
    std::fs::create_dir(&stale).unwrap();
    let output = run(warp_sim().arg("validate").arg(&copy));
    assert_exit(&output, 1);
    assert!(
        stderr(&output).contains("not a regular file"),
        "{}",
        stderr(&output)
    );
    std::fs::remove_dir(&stale).unwrap();
    // A link, even to the asset itself, is not read.
    #[cfg(unix)]
    {
        let elsewhere = dir.path().join("elsewhere.png");
        std::fs::write(&elsewhere, &original).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &stale).unwrap();
        let output = run(warp_sim().arg("validate").arg(&copy));
        assert_exit(&output, 1);
        assert!(
            stderr(&output).contains("not a regular file"),
            "{}",
            stderr(&output)
        );
        std::fs::remove_file(&stale).unwrap();
    }
    std::fs::write(&stale, vec![0u8; 1_500_000]).unwrap();
    let output = run(warp_sim().arg("validate").arg(&copy));
    assert_exit(&output, 1);
    assert!(
        stderr(&output).contains("larger than a 800x800 height asset can be"),
        "{}",
        stderr(&output)
    );

    // Restored, the copy validates as the original does.
    std::fs::write(&stale, &original).unwrap();
    let output = run(warp_sim().arg("validate").arg(&copy));
    assert_exit(&output, 0);
    assert_eq!(stdout(&output).trim_end(), revision);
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
