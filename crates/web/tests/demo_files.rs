//! The showcase's files on the site (`site/public/demo/`): every scene file
//! is one the live canvas renders, as a view the reader steers, and its
//! poster is the GPU column's still of that very file (the `warp-sim:column`
//! and `warp-sim:revision` chunks `warp-sim render` writes), at the scene's
//! size. A scene edited without rendering its poster again fails here.
//!
//! The poster of `<name>.json` is the GPU column of a `warp-sim render`:
//!
//! ```sh
//! cargo run --release -p cli -- render site/public/demo/<name>.json -o target/demo/<name>.png
//! cp target/demo/<name>.gpu.png site/public/demo/<name>.png
//! ```
//!
//! and likewise for the scenes in folders (`s4/papoose.json`), whose height
//! assets lie in `assets/` beside them.

// Reads files: native only.
#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

fn demo_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo")
}

/// The demo scene files: in `site/public/demo` and its folders (a scene with
/// height assets keeps them in `assets/` beside it).
fn demo_scenes() -> Vec<PathBuf> {
    let mut scenes = Vec::new();
    let mut dirs = vec![demo_dir()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("a demo directory") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() && path.file_name().is_some_and(|n| n != "assets") {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "json") {
                scenes.push(path);
            }
        }
    }
    scenes.sort();
    scenes
}

/// The height assets beside a scene file, by name.
fn assets_beside(scene: &Path) -> render::environment::AssetBytes {
    let dir = scene.with_file_name("assets");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Default::default();
    };
    entries
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "png"))
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&path).expect("an asset"))
        })
        .collect()
}

/// The text chunks of a PNG, and its size.
fn png_text(path: &Path) -> (Vec<(String, String)>, (u32, u32)) {
    let file = std::fs::File::open(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    let reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    let info = reader.info();
    let text = info
        .uncompressed_latin1_text
        .iter()
        .map(|t| (t.keyword.clone(), t.text.clone()))
        .collect();
    (text, (info.width, info.height))
}

#[test]
fn every_demo_scene_renders_live_and_its_poster_is_its_gpu_still() {
    let mut scenes = 0;
    for path in demo_scenes() {
        scenes += 1;
        let json = std::fs::read_to_string(&path).expect("a scene file");
        let grounds = web::Grounds::new(assets_beside(&path));
        let jobs = web::live_jobs(&json, Some(web::PREVIEW_PIXELS), &grounds)
            .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let poster = path.with_extension("png");
        let (text, size) = png_text(&poster);
        let chunk = |key: &str| {
            text.iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
                .unwrap_or_else(|| panic!("{}: no {key} chunk", poster.display()))
        };
        assert_eq!(chunk("warp-sim:column"), "gpu", "{}", poster.display());
        assert_eq!(
            chunk("warp-sim:revision"),
            jobs.revision.to_string(),
            "{} is not the still of {}: render it again (see this test's header)",
            poster.display(),
            path.display()
        );
        assert_eq!(
            size,
            (jobs.full.camera.width, jobs.full.camera.height),
            "{}",
            poster.display()
        );
    }
    assert!(scenes > 0, "no demo scene in {}", demo_dir().display());
}

// Value: protects=the site's favicon is rendered from its scene, the landing page's black-hole physics in a square frame, by today's renderer revision; fails_when=site/icons/favicon.json is edited, or the scene format changes its revision, without running scripts/render_favicon.sh; why_new=the favicon is new; seam=the still's warp-sim:revision chunk against the scene's live revision; no_claim=the icons scaled from the still (the script writes them together)
#[test]
fn the_favicon_still_is_the_gpu_still_of_its_scene() {
    let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/icons/favicon.json");
    let json = std::fs::read_to_string(&scene).expect("site/icons/favicon.json");
    let jobs = web::live_jobs(&json, Some(web::PREVIEW_PIXELS), &web::Grounds::default())
        .unwrap_or_else(|err| panic!("{}: {err}", scene.display()));
    let still = scene.with_extension("png");
    let (text, size) = png_text(&still);
    let chunk = |key: &str| {
        text.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("{}: no {key} chunk", still.display()))
    };
    assert_eq!(chunk("warp-sim:column"), "gpu");
    assert_eq!(
        chunk("warp-sim:revision"),
        jobs.revision.to_string(),
        "{} is not the still of {}: run scripts/render_favicon.sh",
        still.display(),
        scene.display()
    );
    assert_eq!(size, (jobs.full.camera.width, jobs.full.camera.height));
    // The landing page's black-hole card, framed square: the same physics.
    let card: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(demo_dir().join("interstellar-physics.json"))
            .expect("the card's scene"),
    )
    .expect("the card's scene");
    let favicon: serde_json::Value = serde_json::from_str(&json).expect("favicon.json");
    assert_eq!(favicon["entities"], card["entities"]);
    assert_eq!(favicon["sky"], card["sky"]);
    for key in ["position", "look_at", "up", "vertical_fov_deg"] {
        assert_eq!(favicon["camera"][key], card["camera"][key], "camera.{key}");
    }
}

// Value: protects=every height asset on the site is the file its scenes name (its BLAKE3 hash) and the file the fetch script wrote (the provenance file's SHA-256), so a re-fetched or edited asset cannot ship under an old name or without its record; fails_when=an asset is replaced without renaming it, renamed without updating the provenance, or the provenance lists a file that is not there; why_new=the S4 terrain assets are new (T20, decision R3: "provenance JSON matches the committed asset's hash"); seam=none; no_claim=what the heights are (scripts/fetch_papoose_terrain.py)
#[test]
fn every_height_asset_is_named_by_its_hash_and_recorded() {
    use sha2::Digest;

    let dir = demo_dir().join("s4/assets");
    let provenance: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("papoose-terrain.provenance.json")).expect("provenance"),
    )
    .expect("provenance JSON");
    let grids = provenance["grids"].as_array().expect("grids");
    let mut pngs = 0;
    for entry in std::fs::read_dir(&dir).expect("site/public/demo/s4/assets") {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_none_or(|e| e != "png") {
            continue;
        }
        pngs += 1;
        let bytes = std::fs::read(&path).expect("an asset");
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        assert_eq!(
            blake3::hash(&bytes).to_hex().as_str(),
            name,
            "{} is not named by its BLAKE3 hash",
            path.display()
        );
        let record = grids
            .iter()
            .find(|g| g["asset"] == format!("{name}.png"))
            .unwrap_or_else(|| panic!("{} has no provenance record", path.display()));
        let sha: String = sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            record["sha256"],
            sha,
            "{} differs from what was fetched",
            path.display()
        );
    }
    assert_eq!(pngs, grids.len(), "every recorded grid is on the site");
}
