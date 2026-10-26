//! The showcase's posters (`site/public/demo/<name>.png`) against today's GPU
//! column: tracing each demo scene as `warp-sim render` does gives its
//! poster's pixels, byte for byte, on the adapter the poster records
//! (another GPU may round differently: there the test says it skipped). A
//! change to the shader that alters the stills, the star sky's or the
//! integrator's, fails here until the posters are rendered again
//! (`crates/web/tests/demo_files.rs` says how); that test checks the poster
//! belongs to its scene file, this one that it belongs to the code.
//!
//! Local only (decision D7 B): `WARP_GPU_TESTS=1 cargo test -p cli --test
//! demo_posters`.

use std::path::{Path, PathBuf};

use render::{Renderer, SessionOptions};

fn demo_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo")
}

/// The demo scene files: in `site/public/demo` and its folders.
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

/// The height assets beside a scene file, as the CLI reads them.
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

/// A poster's RGBA pixels and its `warp-sim:adapter` chunk.
fn poster(path: &Path) -> (Vec<u8>, String) {
    let file = std::fs::File::open(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    let adapter = reader
        .info()
        .uncompressed_latin1_text
        .iter()
        .find(|t| t.keyword == "warp-sim:adapter")
        .map(|t| t.text.clone())
        .unwrap_or_else(|| panic!("{}: no warp-sim:adapter chunk", path.display()));
    let mut rgba = vec![0; reader.output_buffer_size().expect("a buffer size")];
    let info = reader
        .next_frame(&mut rgba)
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight),
        "{}",
        path.display()
    );
    rgba.truncate(info.buffer_size());
    (rgba, adapter)
}

// Value: protects=the posters on the site and in the README are what today's renderer draws of their scenes, so a shader change (the star sky's density map, its exposure) cannot leave a stale still behind; fails_when=the GPU column's pixels change for a demo scene and its poster is not rendered again; why_new=red-team review (D5): demo_files.rs ties a poster to its scene file's revision, not to the shader, and the T14 review's star-sky changes did change the pixels; seam=diff::columns, the CLI's own mapping and tolerance, traced with the CLI's session options; no_claim=other adapters (skipped: they round differently)
#[test]
fn every_demo_poster_is_todays_gpu_still() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let renderer =
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"));
    let a = renderer.adapter();
    let here = format!("{} ({}, {})", a.name, a.backend, a.device_type);
    let (mut scenes, mut checked) = (0, 0);
    for path in demo_scenes() {
        scenes += 1;
        let png = path.with_extension("png");
        let (pixels, adapter) = poster(&png);
        if adapter != here {
            eprintln!(
                "skipped {}: rendered on {adapter}, this is {here}",
                png.display()
            );
            continue;
        }
        let json = std::fs::read_to_string(&path).expect("a scene file");
        let (scene, revision) = scene::parse_with_revision(&json)
            .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let mut inputs = diff::columns::inputs(&scene);
        diff::columns::load_terrain(&mut inputs, &assets_beside(&path))
            .unwrap_or_else(|issues| panic!("{}: {issues:?}", path.display()));
        let settings = diff::tolerance::choose(&diff::columns::geometry(&inputs)).settings();
        let job = diff::columns::gpu_job(&inputs, revision, settings)
            .unwrap_or_else(|issues| panic!("{}: {issues:?}", path.display()));
        // The render command's options: colours, no diagnostics.
        let options = SessionOptions {
            read_diagnostics: false,
            ..Default::default()
        };
        let frame = renderer
            .render(&job, options, |_| {})
            .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let differing = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(pixels.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            frame.rgba.len() == pixels.len() && differing == 0,
            "{} differs from today's GPU still of {} in {differing} pixels: render it again (crates/web/tests/demo_files.rs says how)",
            png.display(),
            path.display()
        );
        checked += 1;
    }
    assert!(scenes > 0, "no demo scene in {}", demo_dir().display());
    eprintln!("{checked} of {scenes} demo posters are today's GPU stills on {here}");
}
