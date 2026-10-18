//! The oracle as a pure tile function: determinism, seamless tiling, flat
//! space sanity and camera validation.

use geodesic::TerminationClass;
use metric::Analytic;
use oracle::{Camera, Job, JobError, PixelRecord, Settings, Tile, render_tile, tiles, trace_pixel};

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
    out.extend(r.exit_direction.iter().map(|v| v.to_bits()));
    out.extend(
        [
            r.travel_time,
            r.frequency_ratio,
            r.max_null_drift,
            r.min_radius,
        ]
        .map(f64::to_bits),
    );
    out.extend(
        r.final_position
            .iter()
            .chain(r.final_momentum.iter())
            .map(|v| v.to_bits()),
    );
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

#[test]
fn camera_inside_the_horizon_is_rejected() {
    let mut cam = camera(4, 4);
    cam.position = [0.0, 0.0, -1.5, 0.0];
    let err = Job::new(
        Analytic::Schwarzschild { mass: 1.0 },
        cam,
        Settings::default(),
        [0; 32],
    )
    .unwrap_err();
    assert!(matches!(err, JobError::Camera(_)), "{err:?}");
}

#[test]
fn camera_outside_the_sky_is_rejected() {
    let mut cam = camera(4, 4);
    cam.position = [0.0, 0.0, -2e4, 0.0];
    let err = Job::new(
        Analytic::Schwarzschild { mass: 1.0 },
        cam,
        Settings::default(),
        [0; 32],
    )
    .unwrap_err();
    assert!(matches!(err, JobError::Camera(_)), "{err:?}");
}

#[test]
fn up_parallel_to_forward_is_rejected() {
    let mut cam = camera(4, 4);
    cam.up = [0.0, 2.0, 0.0];
    let err = Job::new(Analytic::Minkowski, cam, Settings::default(), [0; 32]).unwrap_err();
    assert!(matches!(err, JobError::Camera(_)), "{err:?}");
}
