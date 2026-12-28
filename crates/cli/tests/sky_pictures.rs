//! The pictures the photo sky offers on its own
//! (`site/public/demo/photo-sky/assets/`): rendered by this project from its
//! desert scene, so the site ships nobody's photo. Two of them:
//!
//! - the 360° panorama from where the S4 demo's camera stands, stitched from
//!   six square views (a cube around the camera), the craft in its middle;
//! - an ordinary 3:2 photo of the procedural Arizona desert.
//!
//! `WARP_SIM_UPDATE_DOCS=1 WARP_GPU_TESTS=1 cargo test -p cli --test
//! sky_pictures` renders them again, names each by its hash and writes the
//! name into the scene that shows it (`panorama.json`, `photo.json`). The
//! page's list (`site/src/live/sky-photo.ts`) and the scenes' posters are then
//! due (`docs/dev-setup.md`, "Posters and terrain assets", says how).
//! Without `WARP_SIM_UPDATE_DOCS` it checks that the committed pictures are
//! still what the renderer draws, and that `validate` and `render` find a
//! scene's picture beside it.

mod common;

use std::path::{Path, PathBuf};

use render::{Renderer, SessionOptions, SkyPixels};
use serde_json::{Value, json};

type Vec3 = [f64; 3];

fn demo_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo")
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `scene` from its own camera position, looking along `forward`.
fn view(
    renderer: &Renderer,
    scene: &Value,
    forward: Vec3,
    up: Vec3,
    fov: f64,
    size: [u32; 2],
) -> Vec<u8> {
    let mut scene = scene.clone();
    let camera = &mut scene["camera"];
    let at: Vec3 = serde_json::from_value(camera["position"].clone()).unwrap();
    camera["look_at"] = json!([
        at[0] + 10.0 * forward[0],
        at[1] + 10.0 * forward[1],
        at[2] + 10.0 * forward[2]
    ]);
    camera["up"] = json!(up);
    camera["vertical_fov_deg"] = json!(fov);
    camera["width"] = json!(size[0]);
    camera["height"] = json!(size[1]);
    let (scene, revision) = scene::parse_with_revision(&scene.to_string()).unwrap();
    let mut inputs = diff::columns::inputs(&scene);
    let assets = common::assets_beside(&demo_dir().join("s4/papoose.json"));
    diff::columns::load_terrain(&mut inputs, &assets).unwrap();
    let (job, _) = diff::columns::chosen_gpu_job(&inputs, revision).unwrap();
    let options = SessionOptions {
        read_diagnostics: false,
        ..Default::default()
    };
    renderer.render(&job, options, |_| {}).unwrap().rgba
}

/// The equirectangular panorama around the camera of `scene`, 2·`height`
/// wide, `centre` (a horizontal unit vector) in its middle.
fn panorama(renderer: &Renderer, scene: &Value, centre: Vec3, height: u32) -> SkyPixels {
    let up = [0.0, 0.0, 1.0];
    let right = cross(centre, up);
    let minus = |v: Vec3| [-v[0], -v[1], -v[2]];
    // A face's middle is where the panorama is coarsest beside it: its
    // pixels are as fine there as the panorama's.
    let side = (f64::from(height) * 2.0 / std::f64::consts::PI).ceil() as u32;
    let faces: Vec<(Vec3, Vec3, Vec3, Vec<u8>)> = [
        (centre, up),
        (right, up),
        (minus(centre), up),
        (minus(right), up),
        (up, minus(centre)),
        (minus(up), centre),
    ]
    .into_iter()
    .map(|(f, u)| {
        (
            f,
            cross(f, u),
            u,
            view(renderer, scene, f, u, 90.0, [side, side]),
        )
    })
    .collect();
    let width = 2 * height;
    let mut rgba = Vec::with_capacity(4 * (width * height) as usize);
    for y in 0..height {
        let latitude = (0.5 - (f64::from(y) + 0.5) / f64::from(height)) * std::f64::consts::PI;
        for x in 0..width {
            let turn = ((f64::from(x) + 0.5) / f64::from(width) - 0.5) * std::f64::consts::TAU;
            let d: Vec3 = std::array::from_fn(|i| {
                latitude.cos() * (turn.cos() * centre[i] + turn.sin() * right[i])
                    + latitude.sin() * up[i]
            });
            let (f, r, u, face) = faces
                .iter()
                .max_by(|a, b| dot(a.0, d).total_cmp(&dot(b.0, d)))
                .unwrap();
            let place = |across: f64| {
                ((across / dot(*f, d) + 1.0) / 2.0 * f64::from(side) - 0.5)
                    .clamp(0.0, f64::from(side - 1))
            };
            let (fx, fy) = (place(dot(*r, d)), place(-dot(*u, d)));
            let (x0, y0) = (fx as u32, fy as u32);
            let (x1, y1) = ((x0 + 1).min(side - 1), (y0 + 1).min(side - 1));
            let texel = |x: u32, y: u32, c: usize| f64::from(face[4 * (y * side + x) as usize + c]);
            let (wx, wy) = (fx.fract(), fy.fract());
            for c in 0..3 {
                let top = texel(x0, y0, c) * (1.0 - wx) + texel(x1, y0, c) * wx;
                let bottom = texel(x0, y1, c) * (1.0 - wx) + texel(x1, y1, c) * wx;
                rgba.push((top * (1.0 - wy) + bottom * wy).round() as u8);
            }
            rgba.push(255);
        }
    }
    SkyPixels::new(width, height, rgba).unwrap()
}

/// The mean difference of two pictures of one shape, in 8-bit levels, at
/// the coarsest of `a`'s levels at least 64 texels wide.
fn difference(a: &SkyPixels, b: &SkyPixels) -> f64 {
    let coarse = |p: &SkyPixels| {
        let levels = p.levels(u32::MAX);
        levels.into_iter().rev().find(|l| l.width() >= 64).unwrap()
    };
    let (a, b) = (coarse(a), coarse(b));
    assert_eq!((a.width(), a.height()), (b.width(), b.height()));
    let sum: u64 = a
        .rgba()
        .iter()
        .zip(b.rgba())
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    sum as f64 / a.rgba().len() as f64
}

/// The CLI reads a scene's picture from `assets/` beside the scene file, as
/// JPEG or PNG; a missing picture, one edited under its old name and a file
/// that is none are each an invalid scene that names the field.
#[test]
fn a_scene_with_a_picture_sky_validates_on_the_picture_beside_it() {
    let scene_file = demo_dir().join("photo-sky/photo.json");
    let text = std::fs::read_to_string(&scene_file).unwrap();
    let output = common::run(common::warp_sim().arg("validate").arg(&scene_file));
    common::assert_exit(&output, 0);
    let revision = scene::revision_id(&text).unwrap().to_string();
    assert_eq!(common::stdout(&output).trim_end(), revision);

    let dir = common::TempDir::new("sky-picture");
    let copy = dir.path().join("photo.json");
    let assets = dir.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let mut scene: Value = serde_json::from_str(&text).unwrap();
    let mut validate = |asset: &str| {
        scene["sky"]["pattern"]["image"]["asset"] = json!(asset);
        std::fs::write(&copy, scene.to_string()).unwrap();
        common::run(common::warp_sim().arg("validate").arg(&copy))
    };
    let refused = |output: &std::process::Output, why: &str| {
        common::assert_exit(output, 2);
        let err = common::stderr(output);
        assert!(
            err.contains("sky.pattern.image.asset") && err.contains(why),
            "{err}"
        );
    };

    let png = std::fs::read(demo_dir().join("photo-sky/photo.png")).unwrap();
    let name = blake3::hash(&png).to_hex().to_string();
    refused(&validate(&name), "is missing");
    let file = assets.join(format!("{name}.png"));
    std::fs::write(&file, &png).unwrap();
    common::assert_exit(&validate(&name), 0);
    std::fs::write(&file, [&png[..], b"x"].concat()).unwrap();
    refused(&validate(&name), "BLAKE3 hash is ");

    let note = b"not a picture";
    let name = blake3::hash(note).to_hex().to_string();
    std::fs::write(assets.join(format!("{name}.jpg")), note).unwrap();
    refused(&validate(&name), &name);
}

/// `warp-sim render` draws the picture beside the scene file: a daylight
/// photo fills the sky that the stars leave dark.
#[test]
fn a_render_shows_the_picture_beside_the_scene() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let dir = common::TempDir::new("sky-render");
    let mean_blue = |scene: &str, extra: &[&str]| {
        let png = dir.path().join("sky.png");
        let output = common::run(
            common::warp_sim()
                .arg("render")
                .arg(demo_dir().join(scene))
                .args(["--gpu-only", "--width", "96", "--height", "54"])
                .args(extra)
                .arg("-o")
                .arg(&png),
        );
        common::assert_exit(&output, 0);
        let shown = SkyPixels::decode(&std::fs::read(&png).unwrap()).unwrap();
        assert_eq!((shown.width(), shown.height()), (96, 54));
        let blue = shown.rgba().chunks(4).map(|p| f64::from(p[2]));
        blue.sum::<f64>() / f64::from(96 * 54)
    };
    let photo = mean_blue("photo-sky/photo.json", &[]);
    let stars = mean_blue("photo-sky/photo.json", &["--set", "sky.pattern=stars"]);
    assert!(photo > stars + 60.0, "{photo} against {stars}");
}

/// The committed pictures are the project's own renders of its desert, at a
/// size that shares the committed one's halvings, on any adapter.
#[test]
fn the_built_in_sky_pictures_are_the_projects_own_renders() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let update = std::env::var("WARP_SIM_UPDATE_DOCS").as_deref() == Ok("1");
    let renderer = Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU");

    let text = std::fs::read_to_string(demo_dir().join("s4/papoose.json")).unwrap();
    let papoose: Value = serde_json::from_str(&text).unwrap();
    let at: Vec3 = serde_json::from_value(papoose["camera"]["position"].clone()).unwrap();
    let length = at[0].hypot(at[1]);
    let towards_craft = [-at[0] / length, -at[1] / length, 0.0];

    let mut arizona = papoose.clone();
    let entities = arizona["entities"].as_array_mut().unwrap();
    entities.retain(|e| e["kind"] == "environment");
    let site = entities[0].as_object_mut().unwrap();
    site.insert("site".into(), json!("arizona"));
    site.insert("terrain".into(), json!([]));
    site.insert("elevation_origin".into(), json!(800.0));
    site.insert("doors".into(), json!("closed"));

    // Checked at a quarter of the size: the same picture, soon rendered.
    let scale = if update { 1 } else { 4 };
    let pictures = [
        (
            "panorama",
            panorama(&renderer, &papoose, towards_craft, 2048 / scale),
        ),
        ("photo", {
            let [w, h] = [1920 / scale, 1280 / scale];
            let slightly_up = [0.8, 0.59, 0.11];
            let rgba = view(
                &renderer,
                &arizona,
                slightly_up,
                [0.0, 0.0, 1.0],
                50.0,
                [w, h],
            );
            SkyPixels::new(w, h, rgba).unwrap()
        }),
    ];
    let dir = demo_dir().join("photo-sky");
    for (name, rendered) in pictures {
        let scene_file = dir.join(format!("{name}.json"));
        let mut scene: Value =
            serde_json::from_str(&std::fs::read_to_string(&scene_file).unwrap()).unwrap();
        let asset = &mut scene["sky"]["pattern"]["image"]["asset"];
        let old = dir.join(format!("assets/{}.jpg", asset.as_str().unwrap()));
        if update {
            let mut jpeg = Vec::new();
            jpeg_encoder::Encoder::new(&mut jpeg, 88)
                .encode(
                    rendered.rgba(),
                    rendered.width() as u16,
                    rendered.height() as u16,
                    jpeg_encoder::ColorType::Rgba,
                )
                .unwrap();
            let hash = blake3::hash(&jpeg).to_hex().to_string();
            std::fs::create_dir_all(dir.join("assets")).unwrap();
            if old.exists() {
                std::fs::remove_file(&old).unwrap();
            }
            std::fs::write(dir.join(format!("assets/{hash}.jpg")), jpeg).unwrap();
            *asset = json!(hash);
            let text = serde_json::to_string_pretty(&scene).unwrap() + "\n";
            std::fs::write(&scene_file, text).unwrap();
        } else {
            let committed = SkyPixels::decode(&std::fs::read(&old).unwrap()).unwrap();
            let difference = difference(&committed, &rendered);
            eprintln!("{name}: {difference:.2} levels from today's render");
            assert!(difference < 3.0, "{name}: {difference} levels");
        }
    }
}
