//! `warp-sim render` end to end with the real oracle, on 32×18 images
//! (about 600 rays at the default 1e-12 tolerance; the test profile builds
//! the binary with opt-level 2).

mod common;

use std::fs;
use std::path::Path;

use common::{TempDir, assert_exit, fixture, golden_revision, run, scene_with, stderr, warp_sim};
use serde_json::json;

/// BLAKE3 of the probe dump of `fixtures/scenes/schwarzschild-tiny.json`.
/// The oracle's render path uses only IEEE basic operations and `libm`, so
/// the bytes are the same on every platform. A change here means the oracle,
/// the probe set or the dump format changed: check why, then update.
const TINY_PROBE_DUMP_BLAKE3: &str =
    "611c86677379ea02151cb49c7ce085f3ec9e88c050b7c0dc917b56e80798631b";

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

/// The tile files under a checkpoint directory, summed over its render
/// subdirectories.
fn tile_files(checkpoint_dir: &Path) -> usize {
    fs::read_dir(checkpoint_dir)
        .expect("checkpoint directory")
        .map(|entry| fs::read_dir(entry.unwrap().path()).unwrap().count())
        .sum()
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
            |v| v["entities"][0]["kind"] = json!("white_hole"),
            "entities[0] (bh).kind: unknown entity kind `white_hole`",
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
    let revision = golden_revision("schwarzschild-tiny.json");
    assert_eq!(text("warp-sim:revision"), Some(revision.clone()));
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
    let tiles = tile_files(&dir.path().join("still.png.tiles"));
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

/// After a killed render and an edit to the scene, the next render reuses no
/// tile of the old revision, says why, matches a fresh render and, its
/// default checkpoint directory belonging to this output, removes the stale
/// tiles too.
#[test]
fn edited_scene_does_not_reuse_stale_tiles() {
    let dir = TempDir::new("render-edited");
    let scene = scene_with(dir.path(), "scene.json", |_| {});
    let out = dir.path().join("out");
    let killed = run(render(&scene, &out)
        .arg("--oracle-only")
        .env("WARP_SIM_TEST_ABORT_AFTER_TILES", "5"));
    assert_exit(&killed, 1);

    // The author edits the scene in place, then renders again.
    scene_with(dir.path(), "scene.json", |v| {
        v["entities"][0]["mass"] = json!(1.5)
    });
    let resumed = run(render(&scene, &out).arg("--oracle-only"));
    assert_exit(&resumed, 0);
    let err = stderr(&resumed);
    assert!(err.contains("resumed 0 of 12 tiles"), "{err}");
    assert!(
        err.contains("also holds the tiles of 1 other render(s) (another scene revision"),
        "{err}"
    );
    assert!(!out.join("still.png.tiles").exists(), "stale tiles kept");

    let fresh = dir.path().join("fresh");
    assert_exit(&run(render(&scene, &fresh).arg("--oracle-only")), 0);
    assert_eq!(outputs(&out), outputs(&fresh));
}

/// Two scenes rendered with one explicit --checkpoint-dir keep their tiles
/// apart: the second render neither reuses nor deletes the first one's, and
/// the first still resumes afterwards. A directory the user named stays.
#[test]
fn renders_sharing_a_checkpoint_dir_keep_each_others_tiles() {
    let dir = TempDir::new("render-shared-ckpt");
    let shared = dir.path().join("ckpt");
    let a = scene_with(dir.path(), "a.json", |_| {});
    let b = scene_with(dir.path(), "b.json", |v| {
        v["entities"][0]["mass"] = json!(1.5)
    });
    let with_shared = |scene: &Path, out: &str| {
        let mut command = render(scene, &dir.path().join(out));
        command
            .arg("--checkpoint-dir")
            .arg(&shared)
            .arg("--oracle-only");
        command
    };
    let killed = run(with_shared(&a, "a").env("WARP_SIM_TEST_ABORT_AFTER_TILES", "3"));
    assert_exit(&killed, 1);

    let other = run(&mut with_shared(&b, "b"));
    assert_exit(&other, 0);
    let err = stderr(&other);
    assert!(err.contains("resumed 0 of 12 tiles"), "{err}");
    assert!(err.contains("kept the tiles of 1 other render(s)"), "{err}");
    assert_eq!(tile_files(&shared), 3);

    let resumed = run(&mut with_shared(&a, "a"));
    assert_exit(&resumed, 0);
    assert!(
        stderr(&resumed).contains("resumed 3 of 12 tiles"),
        "{}",
        stderr(&resumed)
    );
    // The last render did not create the directory, so it stays, empty.
    assert_eq!(fs::read_dir(&shared).unwrap().count(), 0);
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
        .args(["--oracle-only", "--threads", "1", "--tile-size", "13"]);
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

/// No output may overwrite the input scene or another output, however the
/// path is spelled, and whether or not its directory exists yet: each
/// collision is a usage error (exit 64) that writes nothing and leaves the
/// scene intact.
#[test]
fn outputs_never_overwrite_the_scene_or_each_other() {
    let dir = TempDir::new("render-collisions");
    let scene = scene_with(dir.path(), "scene.json", |_| {});
    let original = fs::read(&scene).unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    let at = |rel: &str| std::ffi::OsString::from(dir.path().join(rel));
    // Only the Unix cases below need `mut`.
    #[cfg_attr(not(unix), expect(unused_mut))]
    let mut cases: Vec<(&str, Vec<std::ffi::OsString>)> = vec![
        ("-o scene", vec!["-o".into(), scene.clone().into()]),
        ("-o ./scene", vec!["-o".into(), at("./scene.json")]),
        (
            "-o sub/../scene",
            vec!["-o".into(), at("sub/../scene.json")],
        ),
        (
            "-o through a directory still to be created",
            vec!["-o".into(), at("new/deeper/../../scene.json")],
        ),
        // Relative to the working directory, against the absolute scene path.
        ("-o relative scene", vec!["-o".into(), "scene.json".into()]),
        (
            "--probes scene",
            vec!["--probes".into(), scene.clone().into()],
        ),
        (
            "--checkpoint-dir scene",
            vec!["--checkpoint-dir".into(), scene.clone().into()],
        ),
        (
            "--probes equal to -o",
            vec![
                "-o".into(),
                at("out.png"),
                "--probes".into(),
                at("./out.png"),
            ],
        ),
        (
            "--probes equal to -o in a new directory",
            vec![
                "-o".into(),
                at("nd/a.png"),
                "--probes".into(),
                at("nd/../nd/a.png"),
            ],
        ),
        (
            "--probes equal to -o up to case",
            vec!["-o".into(), at("ci.png"), "--probes".into(), at("CI.PNG")],
        ),
        (
            "--checkpoint-dir equal to -o",
            vec![
                "-o".into(),
                at("out.png"),
                "--checkpoint-dir".into(),
                at("sub/../out.png"),
            ],
        ),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path(), dir.path().join("link")).unwrap();
        cases.push((
            "-o through a symlink",
            vec!["-o".into(), at("link/scene.json")],
        ));
    }
    for (label, extra) in cases {
        let mut command = warp_sim();
        command
            .current_dir(dir.path())
            .arg("render")
            .arg(&scene)
            .args(&extra)
            .arg("--oracle-only");
        let output = run(&mut command);
        assert_exit(&output, 64);
        assert!(
            stderr(&output).contains("would both be"),
            "{label}: {}",
            stderr(&output)
        );
        assert_eq!(
            fs::read(&scene).unwrap(),
            original,
            "{label}: scene changed"
        );
        for written in ["out.png", "nd", "ci.png", "new"] {
            assert!(
                !dir.path().join(written).exists(),
                "{label}: wrote {written}"
            );
        }
    }
}

/// On macOS the file system treats names that differ only in Unicode
/// normalisation as one file. The probe dump never replaces the PNG through
/// such an alias: the clash is caught once the PNG exists, and the
/// checkpoints stay for the rerun.
#[cfg(target_os = "macos")]
#[test]
fn normalisation_aliases_never_overwrite_the_png() {
    let dir = TempDir::new("render-nfd");
    let scene = scene_with(dir.path(), "scene.json", |_| {});
    let output = run(warp_sim()
        .arg("render")
        .arg(&scene)
        .arg("-o")
        .arg(dir.path().join("caf\u{e9}.png"))
        .arg("--probes")
        .arg(dir.path().join("cafe\u{301}.png"))
        .arg("--oracle-only"));
    assert_exit(&output, 64);
    assert!(
        stderr(&output).contains("would both be"),
        "{}",
        stderr(&output)
    );
    let png = fs::read(dir.path().join("caf\u{e9}.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG"), "the PNG was replaced");
    assert_eq!(tile_files(&dir.path().join("caf\u{e9}.png.tiles")), 1);
}

/// An output path that can only be a directory is refused before rendering,
/// instead of failing after the last tile and leaving a hidden `.tiles`
/// checkpoint directory behind.
#[test]
fn directory_outputs_are_refused_before_rendering() {
    let dir = TempDir::new("render-directory-outputs");
    let scene = scene_with(dir.path(), "scene.json", |_| {});
    fs::create_dir(dir.path().join("renders")).unwrap();
    let cases: [(&str, &[&str]); 6] = [
        ("-o existing directory", &["-o", "renders"]),
        ("-o trailing separator", &["-o", "renders/"]),
        ("-o new directory", &["-o", "fresh/"]),
        ("-o .", &["-o", "."]),
        ("-o trailing /.", &["-o", "out.png/."]),
        ("--probes existing directory", &["--probes", "renders"]),
    ];
    for (label, extra) in cases {
        let output = run(warp_sim()
            .current_dir(dir.path())
            .arg("render")
            .arg(&scene)
            .args(extra)
            .arg("--oracle-only"));
        assert_exit(&output, 64);
        assert!(
            stderr(&output).contains("must name a file"),
            "{label}: {}",
            stderr(&output)
        );
        assert_eq!(
            fs::read_dir(dir.path().join("renders")).unwrap().count(),
            0,
            "{label}: wrote into renders/"
        );
        assert!(!dir.path().join("fresh").exists(), "{label}");
        assert!(!dir.path().join("out.png").exists(), "{label}");
        assert!(!dir.path().join("scene.png").exists(), "{label}");
    }
}

/// The RGBA pixels of a PNG.
fn pixels(path: &Path) -> Vec<u8> {
    let bytes = fs::read(path).expect("PNG");
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .expect("PNG header");
    let mut out = vec![0; reader.output_buffer_size().expect("size")];
    reader.next_frame(&mut out).expect("PNG data");
    out
}

/// With a GPU (local only, `WARP_GPU_TESTS=1`, decision D7 B): the GPU
/// column is written next to the PNG, and its probe dump agrees with the
/// oracle's: the same probes, the same classes outside the critical region
/// (oracle ray reaching r < 3M(1 + ε_crit) = 3.3 M) and exit directions
/// within half a pixel there. The probes are too sparse to tell a moved
/// class edge from a failed ray, so the shadow is checked on the stills:
/// every captured (black) oracle pixel whose 4-neighbours are captured too
/// is captured in the GPU still, inside the critical mask as everywhere
/// (amended D17).
#[test]
fn gpu_column_agrees_with_the_oracle_probes() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let dir = TempDir::new("render-gpu");
    // The CLI skips software adapters unless asked; the GPU tests run on
    // whatever adapter Renderer::new finds.
    let output =
        run(render(&fixture("schwarzschild-tiny.json"), dir.path())
            .env("WARP_SIM_SOFTWARE_GPU", "1"));
    assert_exit(&output, 0);
    let err = stderr(&output);
    assert!(err.contains("adapter: "), "{err}");
    assert!(err.contains("GPU column: 32x18 in"), "{err}");

    let read = |name: &str| -> serde_json::Value {
        serde_json::from_slice(&fs::read(dir.path().join(name)).expect(name)).expect(name)
    };
    let oracle = read("still.probes.json");
    let gpu = read("still.gpu.probes.json");
    assert_eq!(gpu["revision"], oracle["revision"]);
    assert!(gpu["adapter"]["name"].is_string());
    let (oracle, gpu) = (
        oracle["probes"].as_array().unwrap(),
        gpu["probes"].as_array().unwrap(),
    );
    assert_eq!(gpu.len(), oracle.len());
    // The D17 definitions, from the crate that owns them.
    let geometry = diff::acceptance::Geometry {
        width: 32,
        height: 18,
        vertical_fov_deg: 60.0,
        mass: 1.0,
    };
    let mut compared = 0;
    for (o, g) in oracle.iter().zip(gpu) {
        assert_eq!((&o["px"], &o["py"]), (&g["px"], &g["py"]));
        if o["min_radius"].as_f64().unwrap() < geometry.critical_radius() {
            continue;
        }
        assert_eq!(o["class"], g["class"], "probe ({}, {})", o["px"], o["py"]);
        if o["class"] == "SKY" {
            let d = |v: &serde_json::Value| -> Vec<f64> {
                v["exit_direction"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c.as_f64().unwrap())
                    .collect()
            };
            let (a, b) = (d(o), d(g));
            let cos: f64 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
            let at = |key: &str| o[key].as_u64().unwrap() as u32;
            let pixels = cos.clamp(-1.0, 1.0).acos() / geometry.pixel_angle(at("px"), at("py"));
            assert!(
                pixels < diff::acceptance::ACCEPTANCE_LINE_PX,
                "probe ({}, {}): {pixels} px",
                o["px"],
                o["py"]
            );
            compared += 1;
        }
    }
    assert!(compared > 100, "only {compared} sky probes compared");

    let (oracle, gpu) = (
        pixels(&dir.path().join("still.png")),
        pixels(&dir.path().join("still.gpu.png")),
    );
    let (w, h) = (32i32, 18i32);
    let black = |img: &[u8], x: i32, y: i32| {
        !(0..w).contains(&x)
            || !(0..h).contains(&y)
            || img[4 * (y * w + x) as usize..][..3] == [0, 0, 0]
    };
    let mut interior = 0;
    for y in 0..h {
        for x in 0..w {
            let shadow = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .all(|(dx, dy)| black(&oracle, x + dx, y + dy));
            if shadow {
                interior += 1;
                assert!(
                    black(&gpu, x, y),
                    "shadow pixel ({x}, {y}) is not captured on the GPU"
                );
            }
        }
    }
    assert!(interior > 0, "no interior shadow pixel to compare");
}
