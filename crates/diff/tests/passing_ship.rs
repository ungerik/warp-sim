//! The ship in a passing warp bubble, as the GPU draws it (local,
//! `WARP_GPU_TESTS=1`): the light the page traces on the CPU to grab and
//! follow the ship (site/src/live/passing-light.ts) names the direction the
//! renderer shows it in. site/tests/unit/passing-light.test.ts pins the same
//! numbers.

use diff::columns;
use geodesic::TerminationClass;
use render::{Renderer, SessionOptions};

/// (speed in c, scene time, the ship's angle past broadside in degrees) for a
/// camera 40 from the track of a bubble of radius 10 with a wall of 1.8.
const SIGHTS: [(f64, f64, f64); 5] = [
    (0.5, 40.0, 6.839),
    (1.0, 20.0, -15.492),
    (2.0, 26.0, -12.694),
    (2.0, 37.0, 13.937),
    (5.0, 37.0, 18.651),
];
const WIDTH: u32 = 160;
const HEIGHT: u32 = 90;
const FOV_DEG: f64 = 1.5;
/// Half the length of the ship drawn, small enough that the wall magnifies
/// both of its ends alike: the middle of its picture is that of its centre.
const HALF_LENGTH: f64 = 0.1;

fn job(speed: f64, time: f64, angle_deg: f64, ship: bool) -> render::GpuJob {
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let x = -speed * time;
    let mut voyage = serde_json::json!({
        "kind": "voyage", "id": "flight", "velocity": [speed, 0.0, 0.0],
        "starfield": false, "outside": true
    });
    if ship {
        voyage["ship"] = true.into();
    }
    let text = serde_json::json!({
        "schema_version": 1, "name": "passing",
        "entities": [{"kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0],
                      "radius": 10.0, "wall": 1.8, "speed": speed, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0}, voyage],
        "camera": {"model": "pinhole", "time": time, "position": [x, -40.0, 0.0],
                   "look_at": [x + sin, -40.0 + cos, 0.0], "up": [0.0, 0.0, 1.0],
                   "vertical_fov_deg": FOV_DEG, "width": WIDTH, "height": HEIGHT},
        "sky": {"r_sky": 10000.0, "pattern": "stars"}
    })
    .to_string();
    let (scene, revision) = scene::parse_with_revision(&text).expect("passing scene");
    let mut job = columns::chosen_gpu_job(&columns::inputs(&scene), revision)
        .expect("GPU job")
        .0;
    let voyage = job.voyage.as_mut().expect("a voyage");
    assert_eq!(voyage.passing.ship_half_length > 0.0, ship);
    if ship {
        voyage.passing.ship_half_length = HALF_LENGTH;
    }
    job
}

// Value: protects=the renderer draws the ship centred where its light, traced on the CPU, comes from, below, at and above light speed, and draws none without `ship`; splitting the work differently changes no pixel; fails_when=the ship leaves the bubble's centre, the wall's bending or the retarded time drifts from the page's trace, a ray passes through the hull, or the shading of a hull end depends on the dispatch it falls in; why_new=the ship and its shader are new; seam=diff::columns and render::Renderer; no_claim=the hull's shape and colours, which no oracle has
#[test]
fn the_ship_is_seen_where_its_light_comes_from() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let renderer =
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"));
    let options = |rhs_budget: u32| SessionOptions {
        rhs_budget,
        read_diagnostics: true,
        ..Default::default()
    };
    for (speed, time, angle) in SIGHTS {
        let at = format!("v={speed} t={time}");
        let render = |ship: bool, budget: u32| {
            renderer
                .render(&job(speed, time, angle, ship), options(budget), |_| {})
                .expect("render")
        };
        let hull = |pixels: &[_]| -> Vec<(f64, f64)> {
            let classes: Vec<_> = pixels
                .iter()
                .map(|d: &[u32; 4]| TerminationClass::from_code(d[0]))
                .collect();
            assert!(
                classes.iter().all(|c| matches!(
                    c,
                    Some(
                        TerminationClass::Sky | TerminationClass::Trapped | TerminationClass::Hull
                    )
                )),
                "{at}: a ray failed"
            );
            (0u32..)
                .zip(&classes)
                .filter(|(_, c)| **c == Some(TerminationClass::Hull))
                .map(|(i, _)| (f64::from(i % WIDTH) + 0.5, f64::from(i / WIDTH) + 0.5))
                .collect()
        };
        let with = render(true, 4096);
        let ship = hull(&with.diagnostics);
        assert!(ship.len() > 12, "{at}: {} hull pixels", ship.len());
        // The middle of what is seen, in degrees from the picture's middle.
        let n = ship.len() as f64;
        let (x, y) = ship
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
        let per_pixel = FOV_DEG / f64::from(HEIGHT);
        let off = (x - f64::from(WIDTH) / 2.0) * per_pixel;
        let up = (y - f64::from(HEIGHT) / 2.0) * per_pixel;
        eprintln!(
            "{at}: {} hull pixels, middle {off:.2}, {up:.2} degrees off",
            ship.len()
        );
        assert!(off.abs() < 0.05 && up.abs() < 0.05, "{at}: {off}, {up}");
        assert!(
            hull(&render(false, 4096).diagnostics).is_empty(),
            "{at}: no ship asked for"
        );
        assert_eq!(with.rgba, render(true, 37).rgba, "{at}: split differently");
    }
}
