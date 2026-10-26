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

// Reads files: native only.
#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

fn demo_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo")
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
    for entry in std::fs::read_dir(demo_dir()).expect("site/public/demo") {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        scenes += 1;
        let json = std::fs::read_to_string(&path).expect("a scene file");
        let jobs = web::live_jobs(&json, Some(web::PREVIEW_PIXELS))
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
