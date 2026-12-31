//! The oracle as a pure tile function: determinism, seamless tiling, flat
//! space sanity, camera validation and the warp bubbles' termination.

use geodesic::TerminationClass;
use metric::{Analytic, FlatSlice, WarpBubble};
use oracle::{
    Camera, Job, JobError, PixelRecord, Settings, Tile, render_tile, sky, tiles, trace_pixel,
};

fn camera(width: u32, height: u32) -> Camera {
    Camera {
        position: [0.0, 0.0, -30.0, 0.0],
        forward: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
        vertical_fov_deg: 60.0,
        width,
        height,
    }
}

/// A Schwarzschild (M = 1) job at the default settings.
fn schwarzschild(camera: Camera) -> Result<Job, JobError> {
    Job::new(
        Analytic::Schwarzschild { mass: 1.0 },
        camera,
        Settings::default(),
        [0; 32],
    )
}

fn schwarzschild_job(width: u32, height: u32) -> Job {
    Job::new(
        Analytic::Schwarzschild { mass: 1.0 },
        camera(width, height),
        Settings::default(),
        [7; 32],
    )
    .unwrap()
}

/// Every f64 of a record as raw bits, so equality means bitwise identity.
fn bits(r: &PixelRecord) -> Vec<u64> {
    let mut out = vec![
        r.class.code() as u64,
        r.steps as u64,
        r.rhs_evaluations as u64,
    ];
    out.extend(r.floats().map(f64::to_bits));
    out
}

#[test]
fn tiles_are_bitwise_deterministic_and_seamless() {
    let (w, h) = (24, 14);
    let job = schwarzschild_job(w, h);
    let full = render_tile(
        &job,
        Tile {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
    );
    assert_eq!(full.revision, [7; 32]);

    let again = render_tile(
        &job,
        Tile {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
    );
    assert_eq!(full.rgba, again.rgba);
    assert!(
        full.pixels
            .iter()
            .zip(&again.pixels)
            .all(|(a, b)| bits(a) == bits(b))
    );

    for t in tiles(w, h, 5) {
        let out = render_tile(&job, t);
        for ty in 0..t.height {
            for tx in 0..t.width {
                let i_tile = (ty * t.width + tx) as usize;
                let i_full = ((t.y + ty) * w + t.x + tx) as usize;
                assert_eq!(out.rgba[i_tile], full.rgba[i_full]);
                assert_eq!(bits(&out.pixels[i_tile]), bits(&full.pixels[i_full]));
            }
        }
    }
}

#[test]
fn the_hole_is_black_and_the_corners_are_sky() {
    let job = schwarzschild_job(33, 33);
    let centre = trace_pixel(&job, 16, 16);
    assert_eq!(centre.class, TerminationClass::Captured);
    assert_eq!(oracle::pixel_color(&centre), [0, 0, 0, 255]);
    for (x, y) in [(0, 0), (32, 0), (0, 32), (32, 32)] {
        assert_eq!(trace_pixel(&job, x, y).class, TerminationClass::Sky);
    }
}

/// In flat space every camera ray is a straight line: it exits in its initial
/// direction after a coordinate time of exactly r_sky (camera at the origin).
#[test]
fn minkowski_rays_are_straight() {
    let mut cam = camera(9, 7);
    cam.position = [0.0; 4];
    let settings = Settings::default();
    let r_sky = settings.r_sky;
    let job = Job::new(Analytic::Minkowski, cam, settings, [0; 32]).unwrap();
    for py in 0..7 {
        for px in 0..9 {
            let start = job.ray_at(
                2.0 * ((px as f64 + 0.5) / 9.0) - 1.0,
                1.0 - 2.0 * ((py as f64 + 0.5) / 7.0),
            );
            let n = (start.k[1].powi(2) + start.k[2].powi(2) + start.k[3].powi(2)).sqrt();
            let r = trace_pixel(&job, px, py);
            assert_eq!(r.class, TerminationClass::Sky);
            for i in 0..3 {
                assert!((r.exit_direction[i] - start.k[i + 1] / n).abs() < 1e-14);
            }
            assert!(
                (r.travel_time - r_sky).abs() < 1e-9 * r_sky,
                "{}",
                r.travel_time
            );
            assert!((r.frequency_ratio - 1.0).abs() < 1e-14);
        }
    }
}

/// Camera orientation against a closed form, independent of the camera's own
/// basis vectors: looking along +y with +z up, image right is +x, and the
/// centre of pixel (px, py) looks along normalise(ŷ + a x̂ + b ẑ) with
/// a = ndc_x tan(fov/2) · width/height and b = ndc_y tan(fov/2).
#[test]
fn camera_orientation_matches_the_closed_form() {
    let mut cam = camera(20, 10);
    cam.position = [0.0; 4];
    let tan_half = (0.5 * cam.vertical_fov_deg.to_radians()).tan();
    let job = Job::new(Analytic::Minkowski, cam, Settings::default(), [0; 32]).unwrap();
    for (px, py) in [(19, 0), (0, 0), (0, 9), (19, 9), (7, 3)] {
        let ndc_x = 2.0 * ((px as f64 + 0.5) / 20.0) - 1.0;
        let ndc_y = 1.0 - 2.0 * ((py as f64 + 0.5) / 10.0);
        let (a, b) = (ndc_x * tan_half * 2.0, ndc_y * tan_half);
        let n = (1.0 + a * a + b * b).sqrt();
        let expected = [a / n, 1.0 / n, b / n];
        let got = trace_pixel(&job, px, py).exit_direction;
        for i in 0..3 {
            assert!(
                (got[i] - expected[i]).abs() < 1e-14,
                "pixel ({px}, {py}): {got:?} vs {expected:?}"
            );
        }
    }
}

/// The metric is static, so a camera at t = 1e12 sees exactly what a camera
/// at t = 0 sees: the integrator carries elapsed time, not absolute time.
#[test]
fn results_do_not_depend_on_the_camera_time() {
    let job_at = |t: f64| {
        let mut cam = camera(9, 5);
        cam.position[0] = t;
        schwarzschild(cam).unwrap()
    };
    let (early, late) = (job_at(0.0), job_at(1e12));
    for py in 0..5 {
        for px in 0..9 {
            let (a, b) = (trace_pixel(&early, px, py), trace_pixel(&late, px, py));
            assert_eq!(a.class, b.class);
            assert_eq!(a.steps, b.steps);
            assert_eq!(
                a.exit_direction.map(f64::to_bits),
                b.exit_direction.map(f64::to_bits)
            );
            assert_eq!(a.travel_time.to_bits(), b.travel_time.to_bits());
            assert_eq!(
                a.final_momentum.map(f64::to_bits),
                b.final_momentum.map(f64::to_bits)
            );
        }
    }
}

#[test]
fn invalid_metric_and_settings_are_errors_not_panics() {
    for mass in [0.0, -1.0, f64::NAN, oracle::MIN_LENGTH / 10.0] {
        let err = Job::new(
            Analytic::Schwarzschild { mass },
            camera(4, 4),
            Settings::default(),
            [0; 32],
        )
        .unwrap_err();
        assert!(matches!(err, JobError::Metric(_)), "{err:?}");
    }
    let s = Settings {
        null_tolerance: 1e-10, // below 1e3 × rtol
        ..Settings::default()
    };
    let err = Job::new(Analytic::Minkowski, camera(4, 4), s, [0; 32]).unwrap_err();
    assert!(
        matches!(
            err,
            JobError::Settings {
                field: "null_tolerance",
                ..
            }
        ),
        "{err:?}"
    );
}

/// Every guard of `Job::new` turns an out-of-range setting or camera into a
/// `JobError` (web workers will call it without the scene validator in front).
#[test]
fn every_job_guard_is_an_error_not_a_hang() {
    // Each guard names the field it rejects; the CLI turns it into the scene
    // path of the issue.
    type Edit = fn(&mut Settings);
    let settings_cases: [(&str, Edit); 13] = [
        ("r_sky", |s| s.r_sky = 0.0),
        ("r_sky", |s| s.r_sky = oracle::MIN_LENGTH / 10.0),
        ("r_sky", |s| s.r_sky = f64::NAN),
        ("r_sky", |s| s.r_sky = f64::INFINITY),
        ("r_sky", |s| s.r_sky = 1e200),
        ("capture_delta", |s| s.capture_delta = -0.1),
        ("capture_delta", |s| s.capture_delta = 1.0),
        ("capture_delta", |s| s.capture_delta = f64::NAN),
        ("rtol", |s| s.rtol = 0.0),
        ("atol", |s| s.atol = f64::INFINITY),
        ("rtol", |s| s.rtol = f64::NAN),
        ("max_steps", |s| s.max_steps = 0),
        ("null_tolerance", |s| s.null_tolerance = f64::NAN),
    ];
    for (expected, edit) in settings_cases {
        let mut settings = Settings::default();
        edit(&mut settings);
        match Job::new(Analytic::Minkowski, camera(4, 4), settings.clone(), [0; 32]) {
            Err(JobError::Settings { field, .. }) => assert_eq!(field, expected, "{settings:?}"),
            other => panic!("{settings:?}: {other:?}"),
        }
    }
    let camera_cases: [fn(&mut Camera); 8] = [
        |c| c.vertical_fov_deg = 0.0,
        |c| c.vertical_fov_deg = 180.0,
        |c| c.vertical_fov_deg = f64::NAN,
        |c| c.width = 0,
        |c| c.height = 0,
        |c| c.forward = [0.0; 3],
        |c| c.up = [0.0, f64::INFINITY, 0.0],
        |c| c.position[1] = f64::NAN,
    ];
    for (i, edit) in camera_cases.into_iter().enumerate() {
        let mut c = camera(4, 4);
        edit(&mut c);
        let err = Job::new(Analytic::Minkowski, c, Settings::default(), [0; 32]).unwrap_err();
        assert!(
            matches!(err, JobError::Camera(_)),
            "camera case {i}: {err:?}"
        );
    }
}

/// The scene validator checks directions scale-free, so tiny and huge `up`
/// and view vectors are valid scenes; the camera must build the same frame
/// from them as from unit vectors.
#[test]
fn camera_vector_scale_does_not_matter() {
    let reference = schwarzschild(camera(9, 5)).unwrap();
    for factor in [1e-13, 1e-150, 1e150, 1e300] {
        let mut c = camera(9, 5);
        c.up = c.up.map(|v| v * factor);
        c.forward = c.forward.map(|v| v * factor);
        let job = schwarzschild(c).unwrap_or_else(|e| panic!("factor {factor:e}: {e:?}"));
        for (px, py) in [(0, 0), (4, 2), (8, 4)] {
            let (a, b) = (trace_pixel(&reference, px, py), trace_pixel(&job, px, py));
            assert_eq!(a.class, b.class, "factor {factor:e}, pixel ({px}, {py})");
            for i in 0..3 {
                assert!(
                    (a.exit_direction[i] - b.exit_direction[i]).abs() < 1e-12,
                    "factor {factor:e}, pixel ({px}, {py}): {:?} vs {:?}",
                    a.exit_direction,
                    b.exit_direction
                );
            }
        }
    }
}

#[test]
fn camera_inside_the_horizon_is_rejected() {
    let mut cam = camera(4, 4);
    cam.position = [0.0, 0.0, -1.5, 0.0];
    let err = schwarzschild(cam).unwrap_err();
    assert!(matches!(err, JobError::Camera(_)), "{err:?}");
}

#[test]
fn camera_outside_the_sky_is_rejected() {
    let mut cam = camera(4, 4);
    cam.position = [0.0, 0.0, -2e4, 0.0];
    let err = schwarzschild(cam).unwrap_err();
    assert!(matches!(err, JobError::Camera(_)), "{err:?}");
}

#[test]
fn up_parallel_to_forward_is_rejected() {
    let mut cam = camera(4, 4);
    cam.up = [0.0, 2.0, 0.0];
    let err = Job::new(Analytic::Minkowski, cam, Settings::default(), [0; 32]).unwrap_err();
    assert!(matches!(err, JobError::Camera(_)), "{err:?}");
}

/// A scene in other units (mass, camera and sky scaled by s, tolerances
/// unchanged) traces the same rays as at unit scale: same termination
/// classes and exit directions. The integrator's step limits used to be
/// absolute lengths, so every ray of a scene scaled to 1e-14 ended in
/// STEP_UNDERFLOW without a single step.
#[test]
fn scaled_scenes_trace_the_same_rays() {
    let (w, h) = (12, 7);
    let job_at = |s: f64| {
        let mut c = camera(w, h);
        c.position = c.position.map(|v| v * s);
        let settings = Settings {
            r_sky: 1e4 * s,
            ..Settings::default()
        };
        Job::new(Analytic::Schwarzschild { mass: s }, c, settings, [7; 32]).unwrap()
    };
    let unit = job_at(1.0);
    let reference: Vec<PixelRecord> = (0..h)
        .flat_map(|py| (0..w).map(move |px| (px, py)))
        .map(|(px, py)| trace_pixel(&unit, px, py))
        .collect();
    for s in [1e-14, 1e-13, 1e10] {
        let scaled = job_at(s);
        assert_eq!(scaled.length_unit(), s);
        for (i, a) in reference.iter().enumerate() {
            let (px, py) = (i as u32 % w, i as u32 / w);
            let b = trace_pixel(&scaled, px, py);
            assert_eq!(a.class, b.class, "s = {s}, pixel ({px}, {py}): {b:?}");
            let diff = a
                .exit_direction
                .iter()
                .zip(&b.exit_direction)
                .map(|(p, q)| (p - q).abs())
                .fold(0.0, f64::max);
            assert!(
                diff < 1e-8,
                "s = {s}, pixel ({px}, {py}): direction off by {diff:e}"
            );
        }
    }
}

/// Flat space has no mass to set the scale: the camera's distance from the
/// origin does, or 1 at the origin.
#[test]
fn flat_space_length_unit_is_the_camera_distance() {
    let job = |position| {
        let c = Camera {
            position,
            ..camera(4, 4)
        };
        Job::new(Analytic::Minkowski, c, Settings::default(), [0; 32]).unwrap()
    };
    assert_eq!(job([0.0, 0.0, -30.0, 0.0]).length_unit(), 30.0);
    assert_eq!(job([0.0; 4]).length_unit(), 1.0);
}

/// The largest sky the oracle (and the scene validator) accepts packs into
/// the f32 GPU parameters as a finite value whose square is finite too, so
/// the WGSL `length(x)` of a point on the sky sphere does not overflow.
#[test]
fn largest_accepted_sky_packs_to_a_finite_f32() {
    let p = metric::wgsl::SceneParams::new(
        &Analytic::Schwarzschild { mass: 1.0 },
        metric::TracingDirection::BackwardNull,
        oracle::MAX_SKY_RADIUS,
        0.01,
        [0; 32],
    );
    assert!(p.r_sky.is_finite() && (p.r_sky * p.r_sky).is_finite());
}

/// The smallest mass the oracle (and the scene validator) accepts packs into
/// the f32 GPU parameters as a normal value whose square is normal too, so
/// the WGSL `mass / (r * r)` near the horizon neither sees flat space nor
/// divides by zero.
#[test]
fn smallest_accepted_mass_packs_to_a_normal_f32() {
    let p = metric::wgsl::SceneParams::new(
        &Analytic::Schwarzschild {
            mass: oracle::MIN_LENGTH,
        },
        metric::TracingDirection::BackwardNull,
        oracle::MIN_LENGTH * 1e4,
        0.01,
        [0; 32],
    );
    let mass = p.entities[0].p0[0];
    assert!(mass.is_normal() && (mass * mass).is_normal(), "{mass:e}");
    assert!(p.r_sky.is_normal());
}

/// A mass below the f32 range would pack as zero, which the GPU reads as
/// flat space: packing it panics instead.
#[test]
#[should_panic(expected = "no normal f32 value")]
fn masses_without_an_f32_value_are_not_packed() {
    metric::wgsl::SceneParams::new(
        &Analytic::Schwarzschild { mass: 1e-50 },
        metric::TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
}

/// A bubble at the origin, flowing along −z (Lazar's "belly towards the
/// target" for a craft above the ground).
fn bubble(radius: f64, wall: f64, speed: f64, lapse: f64) -> Analytic {
    Analytic::FlatSlice(
        FlatSlice::new(&[WarpBubble {
            centre: [0.0; 3],
            radius,
            sigma: 1.0 / wall,
            speed,
            direction: [0.0, 0.0, -1.0],
            lapse,
            shape: metric::BubbleShape::Sphere,
        }])
        .unwrap(),
    )
}

/// A 48×27 still of a 10 m bubble from 30 m away, the bubble filling the
/// middle of the frame.
fn bubble_tile(metric: Analytic) -> oracle::TileOutput {
    let job = Job::new(metric, camera(48, 27), Settings::default(), [3; 32]).unwrap();
    render_tile(
        &job,
        Tile {
            x: 0,
            y: 0,
            width: 48,
            height: 27,
        },
    )
}

/// The null-bubble guard: no flow and a clock rate of 1 is flat space, so
/// the still equals the one without a bubble, class for class and colour
/// for colour.
#[test]
fn a_null_bubble_renders_the_flat_still() {
    let flat = bubble_tile(Analytic::Minkowski);
    let null = bubble_tile(bubble(10.0, 0.5, 0.0, 1.0));
    assert_eq!(null.rgba, flat.rgba);
    for (a, b) in null.pixels.iter().zip(&flat.pixels) {
        assert_eq!(a.class, b.class);
        assert_eq!(a.exit_direction, b.exit_direction);
    }
}

/// The extreme dials: rays end SKY or TRAPPED, never in a failure class,
/// TRAPPED pixels are black like a black hole's shadow, and the bubble
/// bends the sky behind it.
#[test]
fn a_bubble_bends_the_sky_and_paints_its_trapped_rays_black() {
    let flat = bubble_tile(Analytic::Minkowski);
    let tile = bubble_tile(bubble(10.0, 0.2, 2.0, 0.02));
    let mut trapped = 0;
    let mut moved = 0;
    for ((record, rgba), flat) in tile.pixels.iter().zip(&tile.rgba).zip(&flat.pixels) {
        match record.class {
            TerminationClass::Trapped => {
                trapped += 1;
                assert_eq!(*rgba, [0, 0, 0, 255]);
            }
            TerminationClass::Sky => {
                assert_eq!(*rgba, sky::sky_color(&record.exit_direction));
                let d = record.exit_direction;
                let e = flat.exit_direction;
                if (d[0] - e[0]).abs() + (d[1] - e[1]).abs() + (d[2] - e[2]).abs() > 1e-3 {
                    moved += 1;
                }
            }
            class => panic!("{class:?} in a bubble's still"),
        }
    }
    assert!(
        trapped > 20 && moved > 20,
        "{trapped} trapped, {moved} moved"
    );
}

/// A camera needs a static observer: refused where the flow outruns light
/// (|β| ≥ α, the core of a 2c bubble), accepted in a slow-clock core, where
/// the observer's clock runs at α₀.
#[test]
fn a_camera_inside_a_bubble_needs_a_static_observer() {
    let inside = Camera {
        position: [0.0, 0.0, 0.0, 0.0],
        ..camera(4, 4)
    };
    let err = Job::new(
        bubble(10.0, 0.5, 2.0, 1.0),
        inside.clone(),
        Settings::default(),
        [0; 32],
    )
    .unwrap_err();
    assert!(
        matches!(&err, JobError::Camera(m) if m.contains("static observer")),
        "{err}"
    );
    let job = Job::new(
        bubble(10.0, 0.5, 0.0, 0.25),
        inside,
        Settings::default(),
        [0; 32],
    )
    .unwrap();
    let u = job.camera_tetrad().u;
    assert!((u[0] - 4.0).abs() < 1e-12 && u[1..] == [0.0; 3], "{u:?}");
    assert_eq!(job.length_unit(), 10.0);
}

/// Comoving Alcubierre warp bubble (arXiv:gr-qc/0009013; Clark, Hiscock &
/// Larson, arXiv:gr-qc/9907019): a pilot at the bubble centre sees forward
/// axial light blueshifted by 1 + v (subluminal and superluminal alike), rear
/// axial light redshifted by 1 − v for v < 1, and a black rear event horizon
/// (TRAPPED) for v > 1. Without a bubble (Special Relativity, v < 1), a pilot
/// sees exact Einstein aberration and Doppler shift.
#[test]
fn comoving_alcubierre_and_special_relativity_match_closed_forms() {
    let comoving_bubble = |v: f64| {
        Analytic::FlatSlice(
            FlatSlice::with_background_shift(
                &[WarpBubble {
                    centre: [0.0; 3],
                    radius: 10.0,
                    sigma: 0.6,
                    speed: v,
                    direction: [1.0, 0.0, 0.0],
                    lapse: 1.0,
                    shape: metric::BubbleShape::Sphere,
                }],
                [-v, 0.0, 0.0],
            )
            .unwrap(),
        )
    };
    let cockpit = |forward: [f64; 3]| Camera {
        position: [0.0, 0.0, 0.0, 0.0],
        forward,
        up: [0.0, 0.0, 1.0],
        vertical_fov_deg: 60.0,
        width: 1,
        height: 1,
    };

    for v in [0.5, 0.9, 2.0, 5.0] {
        let metric = comoving_bubble(v);
        let fwd_job = Job::new(
            metric,
            cockpit([1.0, 0.0, 0.0]),
            Settings::default(),
            [0; 32],
        )
        .unwrap();
        let fwd = trace_pixel(&fwd_job, 0, 0);
        assert_eq!(fwd.class, TerminationClass::Sky, "v={v} forward");
        assert!(
            (fwd.exit_direction[0] - 1.0).abs() < 1e-10,
            "v={v} fwd dir {:?}",
            fwd.exit_direction
        );
        assert!(
            (fwd.frequency_ratio - (1.0 + v)).abs() < 1e-7 * (1.0 + v),
            "v={v}: got {} expected {}",
            fwd.frequency_ratio,
            1.0 + v
        );

        let rear_job = Job::new(
            metric,
            cockpit([-1.0, 0.0, 0.0]),
            Settings::default(),
            [0; 32],
        )
        .unwrap();
        let rear = trace_pixel(&rear_job, 0, 0);
        if v < 1.0 {
            assert_eq!(rear.class, TerminationClass::Sky, "v={v} rear");
            assert!(
                (rear.exit_direction[0] + 1.0).abs() < 1e-10,
                "v={v} rear dir {:?}",
                rear.exit_direction
            );
            assert!(
                (rear.frequency_ratio - (1.0 - v)).abs() < 1e-7,
                "v={v}: got {} expected {}",
                rear.frequency_ratio,
                1.0 - v
            );
        } else {
            assert_eq!(
                rear.class,
                TerminationClass::Trapped,
                "v={v}: superluminal rear ray must hit the rear horizon"
            );
        }
    }

    // Near-light-speed subluminal comoving warp (0.9995 c -> |k^t| = 2000 > TRAP_BLUESHIFT,
    // and 0.99 c with R=4, wall=5 -> ~3020 time units > base 2400 budget): neither has a
    // horizon, so both rear axial rays must escape to the sky with exact g = 1 - v.
    for (v, radius, wall) in [(0.9995_f64, 10.0_f64, 1.8_f64), (0.99, 4.0, 5.0)] {
        let bubble = WarpBubble {
            centre: [0.0; 3],
            radius,
            sigma: 1.0 / wall,
            speed: v,
            direction: [1.0, 0.0, 0.0],
            lapse: 1.0,
            shape: metric::BubbleShape::Sphere,
        };
        let metric = Analytic::FlatSlice(
            FlatSlice::with_background_shift(&[bubble], [-v, 0.0, 0.0]).unwrap(),
        );
        let rear = trace_pixel(
            &Job::new(
                metric,
                cockpit([-1.0, 0.0, 0.0]),
                Settings::default(),
                [0; 32],
            )
            .unwrap(),
            0,
            0,
        );
        assert_eq!(
            rear.class,
            TerminationClass::Sky,
            "v={v}, R={radius}, wall={wall}: subluminal rear ray must escape, not trap"
        );
        assert!(
            (rear.frequency_ratio - (1.0 - v)).abs() < 1e-5,
            "v={v}: rear frequency ratio got {} expected {}",
            rear.frequency_ratio,
            1.0 - v
        );
    }

    // Special Relativity (no bubble, v = 0.9 and v = 0.96): exact Einstein aberration & Doppler,
    // including oblique 45° camera angles compensated by look_at.x *= 1/γ for the boosted metric.
    let v: f64 = 0.9;
    let gamma = 1.0 / (1.0 - v * v).sqrt();
    let inv_gamma = (1.0 - v * v).sqrt();
    let sr = Analytic::FlatSlice(FlatSlice::with_background_shift(&[], [-v, 0.0, 0.0]).unwrap());
    let f45 = std::f64::consts::FRAC_PI_4;
    for (dir, theta_cam) in [
        ([1.0, 0.0, 0.0], 0.0_f64),
        ([f45.cos() * inv_gamma, f45.sin(), 0.0], f45),
        ([0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_2),
        ([-1.0, 0.0, 0.0], std::f64::consts::PI),
    ] {
        let job = Job::new(sr, cockpit(dir), Settings::default(), [0; 32]).unwrap();
        let rec = trace_pixel(&job, 0, 0);
        assert_eq!(rec.class, TerminationClass::Sky);
        let c = theta_cam.cos();
        let want_cos_sky = (c - v) / (1.0 - v * c);
        let want_g = 1.0 / (gamma * (1.0 - v * c));
        assert!(
            (rec.exit_direction[0] - want_cos_sky).abs() < 1e-12,
            "theta={theta_cam}: got {} expected {want_cos_sky}",
            rec.exit_direction[0]
        );
        assert!(
            (rec.frequency_ratio - want_g).abs() < 1e-12 * want_g,
            "theta={theta_cam}: got {} expected {want_g}",
            rec.frequency_ratio
        );
    }
}

/// Independent genuinely time-dependent Alcubierre warp bubble in external
/// laboratory coordinates `(t, x, y, z)`, with bubble centre `x_b(t) = v t`
/// and shift `β_ext(t, x) = v f(|x − v t|)` (`α = 1`). Used to prove that the
/// static comoving diffeomorphism `x' = x − v t` with external observer
/// `u' = (1, −v)` reproduces the exact same null geodesics at every speed
/// (subluminal, luminal and superluminal, including rays on and behind the
/// Mach cone `1 + v·d̂ ≤ 0`).
struct TimeDependentAlcubierre {
    radius: f64,
    sigma: f64,
    v: [f64; 3],
    q: f64,
    numerator: f64,
    support: f64,
    /// Same horizon blueshift threshold as `FlatSlice::trapped_at_horizon`:
    /// `TRAP_BLUESHIFT * max(|k'_t|, 1.0)`.
    trap_kt_limit: f64,
}

impl TimeDependentAlcubierre {
    fn new(radius: f64, sigma: f64, speed: f64, trap_kt_limit: f64) -> Self {
        let q = libm::exp(-2.0 * sigma * radius);
        let numerator = (1.0 + q) * (1.0 + q);
        let cutoff = metric::flat_slice::PROFILE_CUTOFF;
        let a = numerator / cutoff - 1.0 - q * q;
        let support_exp = 0.5 * (a + (a * a - 4.0 * q * q).sqrt());
        let support = radius + libm::log(support_exp) / (2.0 * sigma);
        Self {
            radius,
            sigma,
            v: [speed, 0.0, 0.0],
            q,
            numerator,
            support,
            trap_kt_limit,
        }
    }

    fn profile(&self, r: f64) -> (f64, f64) {
        if r >= self.support {
            return (0.0, 0.0);
        }
        let s = self.sigma;
        let e_plus = libm::exp(2.0 * s * (r - self.radius));
        let e_minus = libm::exp(-2.0 * s * (r + self.radius));
        let d = 1.0 + self.q * self.q + e_plus + e_minus;
        let u = 2.0 * s * r;
        let diff_over_r = if u < 0.5 {
            let sinhc = if u == 0.0 { 1.0 } else { libm::sinh(u) / u };
            4.0 * s * self.q * sinhc
        } else {
            (e_plus - e_minus) / r
        };
        let rescale = 1.0 / (1.0 - metric::flat_slice::PROFILE_CUTOFF);
        (
            (self.numerator / d - metric::flat_slice::PROFILE_CUTOFF) * rescale,
            -self.numerator * 2.0 * s * diff_over_r / (d * d) * rescale,
        )
    }

    fn offset(&self, x: &metric::Vec4) -> [f64; 3] {
        [
            x[1] - self.v[0] * x[0],
            x[2] - self.v[1] * x[0],
            x[3] - self.v[2] * x[0],
        ]
    }

    /// Shift `β_ext(t, x)` and its full 4D derivatives `dβ[mu][i] = ∂_mu β^i`,
    /// including `∂_t β^i = −(v·∇)β^i`.
    fn beta_and_derivs(&self, x: &metric::Vec4) -> ([f64; 3], [[f64; 3]; 4]) {
        let d = self.offset(x);
        let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let (f, df_over_r) = self.profile(r);
        if f == 0.0 {
            return ([0.0; 3], [[0.0; 3]; 4]);
        }
        let beta = [self.v[0] * f, self.v[1] * f, self.v[2] * f];
        let v_dot_d = self.v[0] * d[0] + self.v[1] * d[1] + self.v[2] * d[2];
        let df_dt = -df_over_r * v_dot_d;
        let grad_f = [df_over_r * d[0], df_over_r * d[1], df_over_r * d[2]];
        let dbeta = [
            [self.v[0] * df_dt, self.v[1] * df_dt, self.v[2] * df_dt],
            [
                self.v[0] * grad_f[0],
                self.v[1] * grad_f[0],
                self.v[2] * grad_f[0],
            ],
            [
                self.v[0] * grad_f[1],
                self.v[1] * grad_f[1],
                self.v[2] * grad_f[1],
            ],
            [
                self.v[0] * grad_f[2],
                self.v[1] * grad_f[2],
                self.v[2] * grad_f[2],
            ],
        ];
        (beta, dbeta)
    }

    fn dg(&self, x: &metric::Vec4) -> [metric::Mat4; 4] {
        let (beta, dbeta) = self.beta_and_derivs(x);
        let mut out = [[[0.0; 4]; 4]; 4];
        for mu in 0..4 {
            out[mu][0][0] =
                2.0 * (beta[0] * dbeta[mu][0] + beta[1] * dbeta[mu][1] + beta[2] * dbeta[mu][2]);
            for i in 0..3 {
                out[mu][0][i + 1] = -dbeta[mu][i];
                out[mu][i + 1][0] = -dbeta[mu][i];
            }
        }
        out
    }
}

impl metric::MetricProvider for TimeDependentAlcubierre {
    fn chart(&self) -> metric::Chart {
        metric::Chart::Cartesian
    }

    fn metric(&self, x: &metric::Vec4) -> metric::Mat4 {
        let (b, _) = self.beta_and_derivs(x);
        let b2 = b[0] * b[0] + b[1] * b[1] + b[2] * b[2];
        [
            [-1.0 + b2, -b[0], -b[1], -b[2]],
            [-b[0], 1.0, 0.0, 0.0],
            [-b[1], 0.0, 1.0, 0.0],
            [-b[2], 0.0, 0.0, 1.0],
        ]
    }

    fn inverse_metric(&self, x: &metric::Vec4) -> metric::Mat4 {
        let (b, _) = self.beta_and_derivs(x);
        [
            [-1.0, -b[0], -b[1], -b[2]],
            [-b[0], 1.0 - b[0] * b[0], -b[0] * b[1], -b[0] * b[2]],
            [-b[1], -b[1] * b[0], 1.0 - b[1] * b[1], -b[1] * b[2]],
            [-b[2], -b[2] * b[0], -b[2] * b[1], 1.0 - b[2] * b[2]],
        ]
    }

    fn geodesic_acceleration(&self, x: &metric::Vec4, k: &metric::Vec4) -> metric::Vec4 {
        let g_inv = self.inverse_metric(x);
        let dg = self.dg(x);
        let mut b = [0.0; 4];
        for nu in 0..4 {
            let mut sum = 0.0;
            for alpha in 0..4 {
                for beta in 0..4 {
                    sum += (0.5 * dg[nu][alpha][beta] - dg[beta][nu][alpha]) * k[alpha] * k[beta];
                }
            }
            b[nu] = sum;
        }
        let mut a = [0.0; 4];
        for mu in 0..4 {
            for nu in 0..4 {
                a[mu] += g_inv[mu][nu] * b[nu];
            }
        }
        a
    }

    fn valid(&self, x: &metric::Vec4) -> bool {
        x.iter().all(|c| c.is_finite())
    }

    fn stationarity_frame(&self, x: &metric::Vec4) -> Option<metric::Vec4> {
        let g = self.metric(x);
        (g[0][0] < 0.0).then_some([1.0, 0.0, 0.0, 0.0])
    }

    fn step_cap(&self, x: &metric::Vec4, motion: &[f64; 3]) -> Option<f64> {
        // Motion relative to the moving bubble centre x_b(t) = v t:
        // backward rays decrease t, so d(x − v t)/d|t| = motion + v.
        let d = self.offset(x);
        let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let rel = [
            motion[0] + self.v[0],
            motion[1] + self.v[1],
            motion[2] + self.v[2],
        ];
        let spd = (rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2]).sqrt();
        let chord = metric::flat_slice::WALL_CHORD / self.sigma / spd.max(1e-6);
        let w = metric::flat_slice::WALL_SHELL / self.sigma;
        if r >= self.support {
            // Conservative step toward the support sphere.
            let gap = (r - self.support) / spd.max(1e-6);
            return Some(gap.max(chord));
        }
        if (r - self.radius).abs() <= w {
            return Some(chord);
        }
        let gap = ((r - self.radius).abs() - w) / spd.max(1e-6);
        Some(gap.max(chord))
    }

    fn trap_budget(&self) -> Option<f64> {
        Some(
            metric::flat_slice::TRAP_CROSSINGS
                * 2.0
                * (self.radius + metric::flat_slice::WALL_SHELL / self.sigma),
        )
    }

    fn in_trap_region(&self, x: &metric::Vec4) -> bool {
        let d = self.offset(x);
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < self.support * self.support
    }

    fn trapped_at_horizon(&self, x: &metric::Vec4, k: &metric::Vec4, _energy: f64) -> bool {
        let v = self.v[0];
        if v < 1.0 || !self.in_trap_region(x) {
            return false;
        }
        // In external coordinates α = 1, so α|k^t| = |k^t|, matching the
        // comoving trap threshold `TRAP_BLUESHIFT * max(|k'_t|, 1)`.
        k[0].abs() > self.trap_kt_limit
    }
}

// Value: protects=every pixel of a picture taken beside a bubble at exactly c ends: light that flies along beside the bubble is starlight like any other; fails_when=the step grows without end for a ray at rest in the bubble's coordinates and is rejected for ever; why_new=review finding: the oracle hung on this pixel; seam=oracle::Job::new_with_observer; no_claim=other speeds
#[test]
fn light_that_keeps_pace_with_a_bubble_at_c_comes_from_the_sky() {
    let bubble = metric::WarpBubble {
        centre: [0.0; 3],
        radius: 10.0,
        sigma: 1.0 / 1.8,
        speed: 1.0,
        direction: [1.0, 0.0, 0.0],
        lapse: 1.0,
        shape: metric::BubbleShape::Sphere,
    };
    let slice = metric::FlatSlice::with_background_shift(&[bubble], [-1.0, 0.0, 0.0]).unwrap();
    let job = oracle::Job::new_with_observer(
        metric::Analytic::FlatSlice(slice),
        oracle::Camera {
            position: [0.0, 0.0, -40.0, 0.0],
            forward: [-1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 60.0,
            width: 1,
            height: 1,
        },
        Some([-1.0, 0.0, 0.0]),
        oracle::Settings::default(),
        [7; 32],
    )
    .unwrap();
    let seen = oracle::trace_pixel(&job, 0, 0);
    assert_eq!(seen.class, TerminationClass::Sky);
    assert!((seen.exit_direction[0] + 1.0).abs() < 1e-12);
    assert!((seen.frequency_ratio - 1.0).abs() < 1e-12);
}

// Value: protects=the static comoving-coordinate diffeomorphism (x' = x − v t, u' = (1, −v)) for a passing warp bubble seen from outside reproduces the exact same null geodesics as a genuinely time-dependent external-coordinate Alcubierre metric β(x − v t) at subluminal (0.5 c), luminal (1.0 c) and superluminal (2.0 c, 5.0 c) speeds, including rays before the optical boom, rays on and behind the Mach cone (k'_t ≤ 0) that form the superluminal double image, and the exact moving-lens frequency shift g = (1 + v·d̂_sky)/(1 + v·d̂_cam); fails_when=the comoving observer 4-velocity, spatial triad, sky exit direction, frequency shift, or trap rule mishandles x' = x − v t or k'_t ≤ 0; why_new=proves the chosen comoving approach against an independent time-dependent f64 integrator (T17 outside camera); seam=oracle::Job::new_with_observer + geodesic::integrate; no_claim=GPU f32 rounding (covered by render::tests::gpu_flat_slice)
#[test]
fn outside_observer_comoving_coordinates_match_time_dependent_external_metric() {
    use geodesic::{Kind, Limits, RayState, Tolerances, integrate};
    use metric::MetricProvider;

    let radius = 10.0;
    let wall = 1.8;
    let sigma = 1.0 / wall;
    let d_cam = 45.0; // Camera at external (0, -45, 0), safely outside support (~25).

    // First verify TimeDependentAlcubierre's analytic 4D derivatives against
    // central finite differences in ALL four coordinates (t, x, y, z).
    {
        let td = TimeDependentAlcubierre::new(radius, sigma, 2.0, 1e6);
        let x0 = [12.3, 24.6 + 6.5, -7.2, 2.1];
        let dg = td.dg(&x0);
        let eps = 1e-6;
        for mu in 0..4 {
            let mut xp = x0;
            let mut xm = x0;
            xp[mu] += eps;
            xm[mu] -= eps;
            let gp = td.metric(&xp);
            let gm = td.metric(&xm);
            for a in 0..4 {
                for b in 0..4 {
                    let num = (gp[a][b] - gm[a][b]) / (2.0 * eps);
                    assert!(
                        (dg[mu][a][b] - num).abs() < 1e-7,
                        "dg[{mu}][{a}][{b}]: analytic {} vs fd {num}",
                        dg[mu][a][b]
                    );
                }
            }
        }
    }

    // Compare external time-dependent integration vs comoving static FlatSlice
    // across subluminal, luminal and superluminal speeds and scene times.
    // Note: for v = 2.0 c, D = 45 and support ≈ 25, the centre's Mach cone reaches
    // the camera at D * sqrt(3)/2 ≈ 39.0, that of a sphere of radius r at 39.0 - r:
    // the support sphere's at ≈ 14.0, the wall's middle (R = 10) at ≈ 29.0.
    let cases: &[(f64, f64, bool)] = &[
        (0.5, 45.0, true),  // subluminal, bubble centred straight ahead at retarded time 0
        (0.5, 20.0, true),  // subluminal, bubble approaching from the left
        (1.0, 45.0, true),  // luminal, bubble centred straight ahead
        (2.0, 15.0, false), // superluminal, only the support's edge has arrived (~14.0), where f is about 2^-24: calm sky
        (2.0, 42.0, true), // superluminal AFTER centre boom (~39.0): BOTH forward (k'_t > 0) and receding (k'_t < 0) images!
        (2.0, 45.0, true), // superluminal, forward image dead centre, receding image at -53°
        (5.0, 45.0, true), // high superluminal, forward image dead centre
    ];

    // Fan of horizontal viewing angles around straight ahead (+y), plus vertical offsets
    // to sweep across the bubble's front/rear walls, core, Mach cone (cos θ = -1/v), and flat sky.
    let mut angles: Vec<(f64, f64)> = Vec::new();
    for deg in (-60..=40).step_by(5) {
        angles.push((deg as f64, 0.0));
    }
    for pitch in [-12.0, -6.0, 6.0, 12.0] {
        for deg in [-40.0, -25.0, -10.0, 0.0, 10.0] {
            angles.push((deg, pitch));
        }
    }

    let mut bent_sky_rays = 0usize;
    let mut shifted_sky_rays = 0usize;
    let mut behind_mach_bent_rays = 0usize;

    for &(speed, t_cam, expect_hit) in cases {
        let comoving = Analytic::FlatSlice(
            FlatSlice::with_background_shift(
                &[WarpBubble {
                    centre: [0.0; 3],
                    radius,
                    sigma,
                    speed,
                    direction: [1.0, 0.0, 0.0],
                    lapse: 1.0,
                    shape: metric::BubbleShape::Sphere,
                }],
                [-speed, 0.0, 0.0],
            )
            .unwrap(),
        );
        // Include the exact Mach cone angle (cos θ = -1/v, i.e. dx = -1/v) when v > 1.
        let mut case_angles = angles.clone();
        if speed > 1.0 {
            let mach_deg = (-1.0 / speed).asin().to_degrees();
            case_angles.push((mach_deg, 0.0));
            case_angles.push((mach_deg - 4.0, 0.0));
            case_angles.push((mach_deg + 4.0, 0.0));
        }

        let mut hit_in_case = 0usize;
        for &(yaw_from_y_deg, pitch_deg) in &case_angles {
            let yaw = yaw_from_y_deg.to_radians();
            let pitch = pitch_deg.to_radians();
            // Straight ahead is +y = (0, 1, 0); positive yaw tilts toward +x (right).
            let dir = [
                pitch.cos() * yaw.sin(),
                pitch.cos() * yaw.cos(),
                pitch.sin(),
            ];

            // 1. Comoving static integration via oracle::Job::new_with_observer.
            let cam_comoving = Camera {
                position: [t_cam, -speed * t_cam, -d_cam, 0.0],
                forward: dir,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 60.0,
                width: 1,
                height: 1,
            };
            let com_job = Job::new_with_observer(
                comoving,
                cam_comoving,
                Some([-speed, 0.0, 0.0]),
                Settings::default(),
                [0; 32],
            )
            .expect("valid outside comoving camera");
            let com_rec = trace_pixel(&com_job, 0, 0);

            // 2. Independent genuinely time-dependent integration in external coordinates.
            let td_limit =
                metric::flat_slice::TRAP_BLUESHIFT * (1.0 + speed * dir[0]).abs().max(1.0);
            let td = TimeDependentAlcubierre::new(radius, sigma, speed, td_limit);
            let start_ext = RayState {
                x: [t_cam, 0.0, -d_cam, 0.0],
                k: [-1.0, dir[0], dir[1], dir[2]],
            };
            let limits = Limits {
                tolerances: Tolerances {
                    rtol: 1e-12,
                    atol: 1e-12,
                },
                r_sky: 1e4,
                capture_delta: 1e-2,
                max_steps: 1_000_000,
                null_tolerance: 1e-6,
                t_end: None,
                length_unit: radius,
                disk: None,
            };
            let td_trace = integrate(&td, start_ext, Kind::Null, &limits, |_| {});

            assert_eq!(
                com_rec.class, td_trace.class,
                "v={speed} t={t_cam} yaw={yaw_from_y_deg} pitch={pitch_deg}: comoving {:?} vs time-dependent {:?}",
                com_rec.class, td_trace.class
            );
            if com_rec.class == TerminationClass::Sky {
                let k_ext = td_trace.state.k;
                let k_len =
                    (k_ext[1] * k_ext[1] + k_ext[2] * k_ext[2] + k_ext[3] * k_ext[3]).sqrt();
                let ext_dir = [k_ext[1] / k_len, k_ext[2] / k_len, k_ext[3] / k_len];
                let ext_g = 1.0 / (-k_ext[0]);

                let dot_dir = (com_rec.exit_direction[0] * ext_dir[0]
                    + com_rec.exit_direction[1] * ext_dir[1]
                    + com_rec.exit_direction[2] * ext_dir[2])
                    .clamp(-1.0, 1.0);
                let ang_err = dot_dir.acos();
                // At r = support, f(r) reaches 0 with slope jump O(σ · PROFILE_CUTOFF)
                // (PROFILE_CUTOFF = 2^-24 ≈ 6e-8), so two integrators with different
                // step phases across the support sphere agree to O(v · 2^-24) (~3e-7 at 5c).
                assert!(
                    ang_err < 2e-6,
                    "v={speed} t={t_cam} yaw={yaw_from_y_deg} pitch={pitch_deg}: exit dir differs by {ang_err:.2e} rad (com={:?}, ext={ext_dir:?})",
                    com_rec.exit_direction
                );
                let g_rel = (com_rec.frequency_ratio - ext_g).abs() / ext_g.max(1.0);
                assert!(
                    g_rel < 2e-6,
                    "v={speed} t={t_cam} yaw={yaw_from_y_deg} pitch={pitch_deg}: frequency shift differs by {g_rel:.2e} (com={}, ext={ext_g})",
                    com_rec.frequency_ratio
                );

                // Check exact Killing-energy conservation:
                // g = (1 + v·d̂_sky) / (1 + v·d̂_cam) wherever 1 + v·d̂_cam is away from 0.
                let e_cam = 1.0 + speed * dir[0];
                let e_sky = 1.0 + speed * com_rec.exit_direction[0];
                if e_cam.abs() > 0.05 {
                    let want_g = e_sky / e_cam;
                    assert!(
                        (com_rec.frequency_ratio - want_g).abs() < 1e-7 * want_g.abs().max(1.0),
                        "v={speed} t={t_cam}: Killing conservation violated: got {} vs {want_g}",
                        com_rec.frequency_ratio
                    );
                }

                let bend = (com_rec.exit_direction[0] * dir[0]
                    + com_rec.exit_direction[1] * dir[1]
                    + com_rec.exit_direction[2] * dir[2])
                    .clamp(-1.0, 1.0)
                    .acos();
                if bend > 0.01 {
                    bent_sky_rays += 1;
                    hit_in_case += 1;
                    if e_cam < -0.05 {
                        behind_mach_bent_rays += 1;
                    }
                }
                if (com_rec.frequency_ratio - 1.0).abs() > 0.01 {
                    shifted_sky_rays += 1;
                }
            } else {
                assert_eq!(com_rec.class, TerminationClass::Trapped);
                hit_in_case += 1;
            }
        }

        if expect_hit {
            assert!(
                hit_in_case > 0,
                "v={speed} t={t_cam}: expected rays to interact with the passing bubble"
            );
        } else {
            assert_eq!(
                hit_in_case, 0,
                "v={speed} t={t_cam} (before optical boom): no ray may hit the bubble yet"
            );
        }
    }

    assert!(
        bent_sky_rays >= 20,
        "expected many deflected sky rays across speeds, got {bent_sky_rays}"
    );
    assert!(
        shifted_sky_rays >= 20,
        "expected many frequency-shifted rays from the moving bubble, got {shifted_sky_rays}"
    );
    assert!(
        behind_mach_bent_rays >= 3,
        "expected bent rays behind the superluminal Mach cone (k'_t < 0, receding second image), got {behind_mach_bent_rays}"
    );
}
