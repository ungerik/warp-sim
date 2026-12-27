//! The step recorder behind the ray-tracing page (`web::ray_steps`): its
//! rays end where the oracle's do, and take the steps the GPU takes at the
//! tolerance of the page's picture.
//!
//! The comparison with the GPU is local only (decision D7 B):
//! `WARP_GPU_TESTS=1 cargo test -p web --test ray_steps`.

#![cfg(not(target_arch = "wasm32"))]

use geodesic::TerminationClass;
use render::{Renderer, SessionOptions};
use web::ray_steps::Tracer;

const COLUMNS: u32 = 64;
const ROWS: u32 = 36;

/// The page's scenes (`site/src/live/rays.ts`, `RAY_SCENES`): the picture
/// is 1280 × 720, so the tolerance is a live figure's.
fn scene(entities: &str, position: [f64; 3], width: u32, height: u32) -> String {
    format!(
        r#"{{ "schema_version": 1, "name": "ray-steps", "entities": [{entities}],
            "camera": {{ "model": "pinhole", "time": 0.0, "position": {position:?},
                "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                "vertical_fov_deg": 50.0, "width": {width}, "height": {height} }} }}"#
    )
}

const HOLE: &str = r#"{ "kind": "black_hole", "id": "hole", "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0] }"#;
const BUBBLE: &str = r#"{ "kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0],
    "radius": 6.0, "wall": 0.6, "speed": 0.5, "direction": [0.0, 1.0, 0.0], "clock_rate": 0.6 }"#;

fn scenes(width: u32, height: u32) -> [(&'static str, String); 3] {
    let camera = [0.0, -20.0, 4.0];
    [
        ("black hole", scene(HOLE, camera, width, height)),
        ("bubble", scene(BUBBLE, camera, width, height)),
        ("flat", scene("", camera, width, height)),
    ]
}

/// The oracle's record of every pixel.
fn oracle(json: &str) -> Vec<oracle::PixelRecord> {
    let (scene, revision) = scene::parse_with_revision(json).expect("a scene");
    let inputs = diff::columns::inputs(&scene);
    let job = oracle::Job::new(
        inputs.metric,
        inputs.camera,
        inputs.settings,
        *revision.as_bytes(),
    )
    .expect("a job");
    let tile = oracle::Tile {
        x: 0,
        y: 0,
        width: COLUMNS,
        height: ROWS,
    };
    oracle::render_tile(&job, tile).pixels
}

#[test]
fn rays_end_where_the_oracles_do() {
    for (name, json) in scenes(COLUMNS, ROWS) {
        let tracer = Tracer::new(&json, None).expect(name);
        let overview = tracer.overview(COLUMNS, ROWS, 4).expect(name);
        let records = oracle(&json);
        let same = overview
            .classes
            .iter()
            .zip(&records)
            .filter(|(class, record)| **class == record.class.code())
            .count();
        // A pixel on the shadow's edge may fall either way.
        assert!(
            same + 4 >= records.len(),
            "{name}: {same} of {}",
            records.len()
        );
        assert_eq!(overview.paths.len(), 16 * 9, "{name}");
        if name == "flat" {
            assert!(overview.steps.iter().all(|&steps| steps == 1), "one leap");
            assert!(overview.trials.iter().all(|&trials| trials == 0));
        }
    }
}

#[test]
fn a_ray_keeps_every_trial() {
    let [(_, json), ..] = scenes(1280, 720);
    let tracer = Tracer::new(&json, Some(1e-2)).expect("a tracer");
    let ray = tracer.ray(0.24, 0.0, true);
    let accepted = ray.trials.iter().filter(|t| t.accepted).count();
    assert_eq!(accepted as u32, ray.steps);
    assert_eq!(
        ray.points.len(),
        accepted + 1,
        "the start and every step's end"
    );
    let ends = ray.trials.iter().filter(|t| t.accepted).map(|t| t.end);
    assert!(ends.eq(ray.points[1..].iter().map(|p| p.x)));
    for trial in &ray.trials {
        assert_eq!(trial.probes.len(), 6);
        assert_eq!(trial.accepted, trial.error.is_some_and(|e| e <= 1.0));
    }
    // Loosening the tolerance takes fewer steps.
    let fine = Tracer::new(&json, Some(1e-6)).expect("a tracer");
    assert!(fine.ray(0.24, 0.0, true).steps > 2 * ray.steps);
}

#[test]
fn refuses_what_it_cannot_follow() {
    let [(_, json), ..] = scenes(1280, 720);
    assert!(Tracer::new(&json, Some(0.0)).is_err());
    assert!(Tracer::new(&json, Some(f64::NAN)).is_err());
    let tracer = Tracer::new(&json, None).expect("a tracer");
    assert!(tracer.overview(0, 9, 1).is_err());
    assert!(tracer.overview(10_000, 10_000, 1).is_err());
    let two = scene(
        &format!("{BUBBLE}, {}", BUBBLE.replace("\"bubble\"", "\"other\"")),
        [0.0, -20.0, 4.0],
        1280,
        720,
    );
    assert!(Tracer::new(&two, None).is_err(), "overlapping bubbles");
}

/// The page says its rays take the renderer's own steps.
#[test]
fn rays_take_the_steps_the_gpu_takes() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let renderer = Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU");
    let page = scenes(1280, 720).map(|(_, json)| json);
    for ((name, json), page) in scenes(COLUMNS, ROWS).into_iter().zip(page) {
        let tracer = Tracer::new(&page, None).expect(name);
        let overview = tracer.overview(COLUMNS, ROWS, 4).expect(name);
        let mut job = web::live_jobs(&json, None, &web::Grounds::default())
            .expect(name)
            .full;
        // Few pixels, each traced as finely as in the page's picture.
        assert!(tracer.settings().rtol <= job.settings.rtol, "{name}");
        job.settings = tracer.settings().clone();
        let options = SessionOptions {
            read_back_rays: true,
            ..Default::default()
        };
        let mut nearest = vec![0.0; (COLUMNS * ROWS) as usize];
        let frame = renderer
            .render(&job, options, |batch| {
                for (i, ray) in batch.rays.iter().enumerate() {
                    nearest[batch.offset as usize + i] = ray.min_radius;
                }
            })
            .expect(name);
        // How close each ray to the sky comes to the centre. One the hole took
        // ends wherever its last step lands inside the horizon. In the bubble
        // both read it off steps of about the bubble's size, which are not
        // the same ones: to a hundredth of its radius.
        let within = if name == "bubble" { 0.06 } else { 0.01 };
        let sky = TerminationClass::Sky.code();
        let (mut close, mut skies) = (0, 0);
        for (i, gpu) in nearest.iter().enumerate() {
            if overview.classes[i] == sky && frame.diagnostics[i][0] == sky {
                skies += 1;
                close += usize::from((overview.min_radius[i] - gpu).abs() < within);
            }
        }
        assert!(skies > nearest.len() / 2, "{name}: {skies}");
        assert!(100 * close >= 99 * skies, "{name}: {close} of {skies}");
        let mean = |counts: &mut dyn Iterator<Item = u32>| {
            let counts: Vec<u32> = counts.collect();
            counts.iter().sum::<u32>() as f64 / counts.len() as f64
        };
        let gpu = &frame.diagnostics;
        let steps = (
            mean(&mut overview.steps.iter().copied()),
            mean(&mut gpu.iter().map(|d| d[1])),
        );
        let rhs = (
            mean(&mut overview.rhs.iter().copied()),
            mean(&mut gpu.iter().map(|d| d[2])),
        );
        let near = (0..gpu.len())
            .filter(|&i| overview.steps[i].abs_diff(gpu[i][1]) <= 2)
            .count() as f64
            / gpu.len() as f64;
        let classes = (0..gpu.len())
            .filter(|&i| overview.classes[i] == gpu[i][0])
            .count();
        println!("{name}: steps {steps:.2?}, evaluations {rhs:.1?}, within two steps {near:.4}");
        assert!(classes + 4 >= gpu.len(), "{name}: {classes} classes agree");
        assert!((steps.0 / steps.1 - 1.0).abs() < 0.02, "{name}: {steps:?}");
        assert!((rhs.0 - rhs.1).abs() <= 0.03 * rhs.1, "{name}: {rhs:?}");
        assert!(near > 0.95, "{name}: {near}");
        assert!(gpu.iter().all(|d| d[0] != TerminationClass::Active.code()));
    }
}

/// The recorder repeats three of the shader's numbers.
#[test]
fn the_shaders_numbers_are_the_recorders() {
    let recorder = include_str!("../src/ray_steps.rs");
    for name in ["INTEGRATOR_WALL_CHORD", "INTEGRATOR_TAIL_CHORD"] {
        let value = |source: &str, kind: &str| {
            let line = format!("const {name}: {kind} = ");
            let at = source.find(&line).expect(name) + line.len();
            source[at..].split(';').next().expect(name).to_owned()
        };
        assert_eq!(
            value(metric::wgsl::METRIC_WGSL, "f32"),
            value(recorder, "f64"),
            "{name}"
        );
    }
    let shader = include_str!("../../render/shaders/integrator.wgsl");
    assert!(shader.contains("abs(y.k.x - kt_before) > 1e-6 * abs(y.k.x)"));
    assert!(recorder.contains("const REPROJECTION_EPSILON: f64 = 1e-6;"));
}
