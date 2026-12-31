//! The ship in a passing warp bubble, as the GPU draws it (local,
//! `WARP_GPU_TESTS=1`): the light the page traces on the CPU to grab and
//! follow the ship (site/src/live/passing-light.ts) names the direction the
//! renderer shows it in. site/tests/unit/passing-light.test.ts pins the same
//! numbers.

use diff::acceptance::{Column, compare_in};
use diff::columns;
use geodesic::TerminationClass;
use render::{GpuRay, Renderer, SessionOptions};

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

/// (speed in c, scene time) for the sky around the bubble, seen from 60 beside
/// the track: at each speed the moment with the largest error of a scan over
/// the pass (34 moments in all).
const SKIES: [(f64, f64); 6] = [
    (0.5, 90.0),
    (1.0, 75.0),
    (2.0, 62.0),
    (5.0, 58.5),
    (10.0, 56.0),
    (20.0, 55.0),
];

// Value: protects=the accuracy voyage.html states for the outside view: how far the renderer's light rays end from the f64 oracle's, below, at and above light speed; fails_when=the outside camera's integrator loses precision or a ray fails; why_new=review finding: the page's numbers had no source, and its largest error above 2 c was too small; seam=diff::acceptance::compare_in over the voyage's own GPU job; no_claim=the ship and the lights, which the oracle does not draw, and speeds and times between those listed
#[test]
fn the_sky_around_the_bubble_is_as_exact_as_the_page_says() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let renderer =
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"));
    for (speed, time) in SKIES {
        let at = format!("v={speed} t={time}");
        let x = -speed * time;
        let text = serde_json::json!({
            "schema_version": 1, "name": "sky",
            "entities": [
                {"kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0], "radius": 10.0, "wall": 1.8,
                 "speed": speed, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0},
                {"kind": "voyage", "id": "flight", "velocity": [speed, 0.0, 0.0], "starfield": false, "outside": true}
            ],
            "camera": {"model": "pinhole", "time": time, "position": [x, -60.0, 0.0],
                       "look_at": [x, -59.0, 0.0], "up": [0.0, 0.0, 1.0],
                       "vertical_fov_deg": 60.0, "width": 640, "height": 360},
            "sky": {"r_sky": 10000.0, "pattern": "numbered_grid"}
        })
        .to_string();
        let (scene, revision) = scene::parse_with_revision(&text).expect("sky scene");
        let inputs = columns::inputs(&scene);
        let job = columns::chosen_gpu_job(&inputs, revision)
            .expect("GPU job")
            .0;
        assert!(job.voyage.as_ref().is_some_and(|v| v.outside));
        let mut rays = vec![GpuRay::default(); 640 * 360];
        let frame = renderer
            .render(
                &job,
                SessionOptions {
                    read_back_rays: true,
                    ..Default::default()
                },
                |batch| {
                    let start = batch.offset as usize;
                    rays[start..start + batch.rays.len()].copy_from_slice(&batch.rays);
                },
            )
            .expect("render");
        let gpu: Vec<_> = rays
            .iter()
            .map(|ray| columns::gpu_record(ray, &inputs).expect("a class"))
            .collect();
        let job = columns::oracle_job(&inputs, revision).expect("oracle job");
        let trace =
            |y: u32| -> Vec<_> { (0..640).map(|x| oracle::trace_pixel(&job, x, y)).collect() };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let rows: Vec<u32> = (0..360).collect();
        let oracle: Vec<_> = std::thread::scope(|scope| {
            let parts: Vec<_> = rows
                .chunks(360_usize.div_ceil(threads))
                .map(|part| {
                    scope.spawn(move || part.iter().flat_map(|y| trace(*y)).collect::<Vec<_>>())
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|p| p.join().expect("oracle thread"))
                .collect()
        });
        let rgba: Vec<u8> = oracle.iter().flat_map(oracle::pixel_color).collect();
        let (all, _) = compare_in(
            &inputs.metric,
            &columns::geometry(&inputs),
            Column {
                records: &oracle,
                rgba: &rgba,
            },
            Column {
                records: &gpu,
                rgba: &frame.rgba,
            },
        );
        let (p99, max) = (
            all.judged.displacement_p99_px,
            all.judged.displacement_max_px,
        );
        eprintln!(
            "{at}: {} sky pixels, 99 % within {p99:.4} px, largest {max:.3} px",
            all.judged.sky
        );
        assert_eq!(all.failed, 0, "{at}: failed rays");
        assert_eq!(all.flips.judged, 0, "{at}: rays that end elsewhere");
        assert!(
            all.judged.sky > 200_000,
            "{at}: {} compared",
            all.judged.sky
        );
        // voyage.html, "Like the cockpit view this is a preview".
        let max_limit = match speed {
            v if v <= 2.0 => 0.2,
            v if v <= 10.0 => 0.5,
            _ => 1.5,
        };
        assert!(p99 <= 0.006, "{at}: 99 % within {p99} px");
        assert!(max <= max_limit, "{at}: largest {max} px");
    }
}

// Value: protects=the light that shows the hull has the momentum it has at the hull, so the ship's colour shift and shading are right also where the wall's flow reaches it; fails_when=a hit keeps the direction or frequency of the end of the step it lies in; why_new=review finding: thick walls gave shifts up to 10 % off; seam=geodesic::integrate to the hit's own time, in f64; no_claim=the hull's shape and colours
#[test]
fn light_from_the_hull_has_its_momentum_there() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let renderer =
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"));
    for (radius, wall, speed) in [(10.0, 1.8, 2.0), (10.0, 3.6, 5.0), (10.0, 5.0, 5.0)] {
        let at = format!("R={radius} wall={wall} v={speed}");
        // Before the bubble's centre is nearest, with the ship in the picture.
        let (time, distance) = (75.0, 80.0);
        let x = -speed * time;
        let text = serde_json::json!({
            "schema_version": 1, "name": "hull",
            "entities": [
                {"kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0], "radius": radius, "wall": wall,
                 "speed": speed, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0},
                {"kind": "voyage", "id": "flight", "velocity": [speed, 0.0, 0.0], "starfield": false, "outside": true, "ship": true}
            ],
            "camera": {"model": "pinhole", "time": time, "position": [x, -distance, 0.0],
                       "look_at": [x, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                       "vertical_fov_deg": 60.0, "width": 640, "height": 360},
            "sky": {"r_sky": 10000.0, "pattern": "numbered_grid"}
        })
        .to_string();
        let (scene, revision) = scene::parse_with_revision(&text).expect("hull scene");
        let inputs = columns::inputs(&scene);
        let gpu = columns::chosen_gpu_job(&inputs, revision)
            .expect("GPU job")
            .0;
        let mut rays = vec![GpuRay::default(); 640 * 360];
        let options = SessionOptions {
            read_back_rays: true,
            ..Default::default()
        };
        renderer
            .render(&gpu, options, |batch| {
                let start = batch.offset as usize;
                rays[start..start + batch.rays.len()].copy_from_slice(&batch.rays);
            })
            .expect("render");
        let oracle = columns::oracle_job(&inputs, revision).expect("oracle job");
        let mut seen = 0;
        let mut worst = 0.0_f64;
        for (i, ray) in (0_u32..).zip(&rays) {
            let hit = columns::gpu_record(ray, &inputs).expect("a class");
            if hit.class != TerminationClass::Hull {
                continue;
            }
            seen += 1;
            let ndc_x = 2.0 * (f64::from(i % 640) + 0.5) / 640.0 - 1.0;
            let ndc_y = 1.0 - 2.0 * (f64::from(i / 640) + 0.5) / 360.0;
            let there = geodesic::integrate(
                oracle.provider(),
                oracle.ray_at(ndc_x, ndc_y),
                geodesic::Kind::Null,
                &geodesic::Limits {
                    t_end: Some(hit.final_position[0]),
                    ..oracle.limits()
                },
                |_| {},
            );
            assert_eq!(there.class, TerminationClass::Active, "{at}");
            for a in 0..4 {
                let off = (there.state.k[a] - hit.final_momentum[a]).abs() / there.state.k[0].abs();
                worst = worst.max(off);
            }
        }
        eprintln!("{at}: {seen} hull pixels, momentum within {worst:.5}");
        assert!(seen > 100, "{at}: {seen} hull pixels");
        assert!(worst < 0.01, "{at}: {worst}");
    }
}

// Value: protects=two places the straight-light shortcuts of the outside view leave: light at rest beside a bubble at exactly c is starlight, and the track's lights bend with the sky when the camera (looking round a recorded ray) stands in the space the bubble bends; fails_when=the first ends in a failure class, or the second draws the lights along the unbent ray or not at all; why_new=review findings; seam=columns and render::Renderer; no_claim=the lights' look
#[test]
fn starlight_at_rest_and_track_lights_from_within() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let renderer =
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"));
    let render = |speed: f64, away: f64, look: [f64; 3], (width, height): (u32, u32), lit: bool| {
        let lights = if lit {
            serde_json::json!({"radius": 40.0, "spacing": 10.0})
        } else {
            serde_json::Value::Null
        };
        let text = serde_json::json!({
            "schema_version": 1, "name": "within",
            "entities": [
                {"kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0], "radius": 10.0, "wall": 1.8,
                 "speed": speed, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0},
                {"kind": "voyage", "id": "flight", "velocity": [speed, 0.0, 0.0], "outside": true,
                 "starfield": false, "galaxy": false, "track_lights": lights}
            ],
            "camera": {"model": "pinhole", "time": 0.0, "position": [0.0, -away, 0.0],
                       "look_at": [look[0], look[1] - away, look[2]], "up": [0.0, 0.0, 1.0],
                       "vertical_fov_deg": 60.0, "width": width, "height": height},
            "sky": {"r_sky": 10000.0, "pattern": "stars"}
        })
        .to_string();
        let (scene, revision) = scene::parse_with_revision(&text).expect("a scene");
        let job = columns::chosen_gpu_job(&columns::inputs(&scene), revision)
            .expect("GPU job")
            .0;
        let options = SessionOptions {
            read_diagnostics: true,
            ..Default::default()
        };
        renderer.render(&job, options, |_| {}).expect("render")
    };
    let at_rest = render(1.0, 40.0, [-1.0, 0.0, 0.0], (1, 1), false);
    assert_eq!(
        TerminationClass::from_code(at_rest.diagnostics[0][0]),
        Some(TerminationClass::Sky)
    );

    // Deep in the bent space and looking out of it, the pixels the lights
    // change: with their first piece drawn along the unbent rays, as it is
    // for a camera outside, a tenth of them would not move with the speed.
    let lights = |speed: f64| -> Vec<bool> {
        let picture = |lit: bool| render(speed, 8.0, [0.0, -1.0, 0.0], (640, 360), lit).rgba;
        let (with, without) = (picture(true), picture(false));
        with.as_chunks::<4>()
            .0
            .iter()
            .zip(without.as_chunks::<4>().0)
            .map(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 40))
            .collect()
    };
    let (still, bent) = (lights(0.001), lights(0.5));
    let count = |lit: &[bool]| lit.iter().filter(|l| **l).count();
    let both = still.iter().zip(&bent).filter(|(a, b)| **a && **b).count();
    let (still, bent) = (count(&still), count(&bent));
    eprintln!("lights: {still} pixels beside a slow bubble, {bent} at 0.5 c, {both} the same");
    assert!(still > 200 && bent > 200, "{still}, {bent}");
    assert!(both * 50 < bent, "{both} of {bent}");
}
