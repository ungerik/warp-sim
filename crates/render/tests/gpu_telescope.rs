//! The telescope view (`render::telescope`): its angular scale against the
//! exact places of the gas's images, and its blur, normalisation and colours
//! against the same steps done here in f64. Local only like `tests/gpu.rs`
//! (decision D7 B): `WARP_GPU_TESTS=1 cargo test -p render --test
//! gpu_telescope`. Without the variable the tests return at once.

use std::sync::OnceLock;

use metric::Analytic;
use oracle::{Camera, Job, Settings};
use render::telescope::FWHM_PER_SIGMA;
use render::{CameraRays, Disk, GpuJob, GpuSettings, Renderer, SessionOptions, Telescope};

const SIDE: u32 = 240;
/// The picture's side in microarcseconds, and the hole's gravitational
/// radius (M87*'s).
const FIELD_UAS: f64 = 128.0;
const THETA_G: f64 = 3.8;
const DISTANCE: f64 = 200.0;

fn renderer() -> Option<&'static Renderer> {
    static RENDERER: OnceLock<Renderer> = OnceLock::new();
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return None;
    }
    Some(RENDERER.get_or_init(|| {
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"))
    }))
}

/// A hole of spin `spin` seen through a telescope of beam `beam` (µas),
/// `inclination` degrees between its spin axis and the camera, the axis
/// pointing up in the picture.
fn job(spin: f64, inclination: f64, beam: f64, samples: u32) -> GpuJob {
    let i = inclination.to_radians();
    let position = [0.0, 0.0, -i.sin() * DISTANCE, i.cos() * DISTANCE];
    let half_field = FIELD_UAS / THETA_G / 2.0 * (1.0 - 2.0 / DISTANCE).sqrt() / DISTANCE;
    let metric = if spin == 0.0 {
        Analytic::Schwarzschild { mass: 1.0 }
    } else {
        Analytic::Kerr { mass: 1.0, spin }
    };
    let oracle = Job::new(
        metric,
        Camera {
            position,
            forward: [-position[1], -position[2], -position[3]],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 2.0 * half_field.atan().to_degrees(),
            width: SIDE,
            height: SIDE,
        },
        Settings::default(),
        [0x7e; 32],
    )
    .expect("a valid job");
    let t = oracle.camera_tetrad();
    GpuJob {
        metric,
        camera: CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: SIDE,
            height: SIDE,
        },
        r_sky: oracle.settings().r_sky,
        sky: render::Sky::Stars,
        desert: None,
        voyage: None,
        disk: Some(Disk {
            inner_radius: metric::kerr_prograde_isco_radius(1.0, spin),
            outer_radius: 20.0,
            temperature: 4500.0,
            film_look: false,
            telescope: Some(Telescope {
                gravitational_radius_uas: THETA_G,
                beam_fwhm_uas: beam,
                scale_bar_uas: None,
                samples,
            }),
        }),
        lattice: None,
        destination: render::Destination::default(),
        beacon: None,
        capture_delta: oracle.settings().capture_delta,
        length_unit: oracle.length_unit(),
        revision: oracle.revision(),
        settings: GpuSettings::default(),
    }
}

/// The false-colour picture turned back into brightness, 1 at the brightest
/// pixel: the inverse of the scale (2v, 2v − ½, 2v − 1), clamped.
fn brightness(r: &Renderer, job: &GpuJob) -> Vec<f64> {
    let frame = r
        .render(job, SessionOptions::default(), |_| {})
        .expect("render");
    frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[red, green, blue, alpha]| {
            assert_eq!(alpha, 255, "every pixel traced");
            let [red, green, blue] = [red, green, blue].map(|c| f64::from(c) / 255.0);
            // Failed rays show magenta, which is not on the scale.
            assert!(green >= blue, "off the scale: {red} {green} {blue}");
            if red < 1.0 {
                red / 2.0
            } else if blue > 0.0 {
                (blue + 1.0) / 2.0
            } else {
                (green + 0.5) / 2.0
            }
        })
        .collect()
}

/// The radius (in M) at which light of impact parameter `b` (in M) from a
/// far camera on the axis of a hole without spin crosses the equatorial
/// plane for the `n`-th time (0 the first): Schwarzschild's orbit equation
/// u″ = 3u² − u for u = M/r, integrated from infinity by RK4 to the angle
/// (n + ½)π. `None` where the light has fallen in or escaped before.
fn crossing(b: f64, n: u32) -> Option<f64> {
    let steps = 20_000;
    let h = (f64::from(n) + 0.5) * std::f64::consts::PI / f64::from(steps);
    let f = |u: f64| 3.0 * u * u - u;
    let (mut u, mut du) = (0.0, 1.0 / b);
    for _ in 0..steps {
        let (k1, l1) = (du, f(u));
        let (k2, l2) = (du + h / 2.0 * l1, f(u + h / 2.0 * k1));
        let (k3, l3) = (du + h / 2.0 * l2, f(u + h / 2.0 * k2));
        let (k4, l4) = (du + h * l3, f(u + h * k3));
        u += h / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        du += h / 6.0 * (l1 + 2.0 * l2 + 2.0 * l3 + l4);
        if !(u > 0.0 && u < 0.5) {
            return None;
        }
    }
    Some(1.0 / u)
}

/// The impact parameter whose `n`-th crossing is at radius `r` (in M), for
/// light that turned outside the photon sphere: there the crossing moves
/// outwards with b.
fn impact(r: f64, n: u32) -> f64 {
    let (mut lo, mut hi) = (27.0_f64.sqrt(), 12.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        // Escaped before the crossing: b is too large.
        if crossing(mid, n).is_some_and(|c| c < r) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

// Value: protects=the picture's angular scale, on which the page's whole comparison with the published images rests: without spin and seen along the axis, the first light outside the dark centre bright enough to see is the gas's inner edge at 6 M seen by light bent half way round the hole, whose place on the sky Schwarzschild's orbit equation gives; and the gas's direct image starts where that equation puts it; fails_when=Telescope::microarcseconds_per_pixel, the camera's field or the gas's crossings are off by more than a pixel in 40; why_new=the telescope view is new; seam=an f64 integration of the orbit equation, written here; no_claim=the gas's brightness, the photon ring proper (thinner than these pixels)
#[test]
fn the_rings_have_their_exact_angular_radii() {
    // The critical impact parameter: light that grazes the photon sphere.
    assert!(crossing(27.0_f64.sqrt() * 0.99, 2).is_none());
    let Some(r) = renderer() else { return };
    let job = job(0.0, 1.0, 0.0, 16);
    let per_pixel = job
        .telescope()
        .and_then(|t| t.microarcseconds_per_pixel(&job))
        .expect("a telescope job");
    assert!((per_pixel - FIELD_UAS / f64::from(SIDE)).abs() < 1e-6 * per_pixel);
    let v = brightness(r, &job);
    let side = SIDE as usize;
    // The gas fades in from 6 M outwards.
    let (lensed, direct) = (impact(6.0, 1) * THETA_G, impact(6.0, 0) * THETA_G);
    // Outwards from the centre along the picture's four half axes.
    for (dx, dy) in [(1_i64, 0_i64), (-1, 0), (0, 1), (0, -1)] {
        let along: Vec<f64> = (0..side as i64 / 2)
            .map(|n| {
                let x = side as i64 / 2 + dx * n - i64::from(dx < 0);
                let y = side as i64 / 2 + dy * n - i64::from(dy < 0);
                v[y as usize * side + x as usize]
            })
            .collect();
        let radius = |pixel: usize| (pixel as f64 + 0.5) * per_pixel;
        let ring = along.iter().position(|&v| v > 0.05).expect("a ring");
        eprintln!(
            "towards ({dx}, {dy}): first light {:.2} µas, bent image {lensed:.2}, direct {direct:.2}",
            radius(ring)
        );
        assert!((radius(ring) - lensed).abs() < 1.5 * per_pixel);
        // From the direct image's edge on the gas is bright.
        let edge = (direct / per_pixel) as usize;
        assert!(along[edge + 4] > 0.3, "{:?}", &along[edge - 4..edge + 6]);
    }
}

// Value: protects=the beam's blur, the normalisation to the brightest blurred pixel and the colour scale: the GPU's blurred picture is what blurring its own sharp picture in f64 gives; fails_when=the Gaussian's width is taken for its FWHM, a pass is skipped or run along the wrong axis, the edge or the kernel's cut is normalised wrongly, or the peak is the unblurred one's; why_new=post_telescope.wgsl is new; seam=the sharp picture read back through the colour scale (8 bits); no_claim=the light the rays collect
#[test]
fn the_blurred_picture_is_the_sharp_one_under_a_gaussian_beam() {
    let Some(r) = renderer() else { return };
    let beam = 20.0;
    let sharp = brightness(r, &job(0.8, 163.0, 0.0, 4));
    let blurred = brightness(r, &job(0.8, 163.0, beam, 4));
    let side = SIDE as usize;
    let sigma = beam / FWHM_PER_SIGMA / (FIELD_UAS / f64::from(SIDE));
    let kernel: Vec<f64> = (0..side)
        .map(|d| (-0.5 * (d as f64 / sigma).powi(2)).exp())
        .collect();
    // Separable: rows, then columns.
    let pass = |src: &[f64], stride: usize, across: usize| {
        let mut out = vec![0.0; src.len()];
        for line in 0..side {
            for at in 0..side {
                out[line * across + at * stride] = (0..side)
                    .map(|from| kernel[at.abs_diff(from)] * src[line * across + from * stride])
                    .sum();
            }
        }
        out
    };
    let mut want = pass(&pass(&sharp, 1, side), side, 1);
    let peak = want.iter().fold(0.0_f64, |a, &b| a.max(b));
    want.iter_mut().for_each(|v| *v /= peak);
    let worst = want
        .iter()
        .zip(&blurred)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    eprintln!("blur: largest difference {worst:.4} of the peak");
    assert!(worst < 0.01, "{worst}");
}

// Value: protects=which side is bright: gas turning with the hole towards the camera outshines the gas turning away, on the left when the camera stands on −y with the axis up; fails_when=the shift g is dropped, inverted or not raised to a positive power, or the gas turns the wrong way; why_new=DISK_RADIO is new; seam=none; no_claim=how much brighter
#[test]
fn the_side_turning_towards_the_camera_is_the_bright_one() {
    let Some(r) = renderer() else { return };
    let v = brightness(r, &job(0.8, 163.0, 20.0, 1));
    let side = SIDE as usize;
    let mut halves = [0.0; 2];
    for (i, v) in v.iter().enumerate() {
        halves[usize::from(i % side >= side / 2)] += v;
    }
    eprintln!("left {:.1}, right {:.1}", halves[0], halves[1]);
    // The camera is on −y: gas turning counter-clockwise about +z comes
    // towards it on the −x side, the left as in the Interstellar view.
    assert!(halves[0] > 1.5 * halves[1], "{halves:?}");
}

#[test]
fn near_horizon_camera_does_not_overflow_raw_f16_texture() {
    let Some(r) = renderer() else { return };
    // Camera at r = 2.002 M on the axis of a Schwarzschild hole: without
    // removing the static camera's gravitational blueshift, g^4 exceeds
    // f16::MAX (65504) and peak normalisation turns the entire frame black.
    let metric = Analytic::Schwarzschild { mass: 1.0 };
    let oracle = Job::new(
        metric,
        Camera {
            position: [0.0, 0.0, 0.0, 2.002],
            // Near the horizon the entire outside sky (and the disk at 6..20 M)
            // crowds into an overhead disc along +z.
            forward: [0.0, 0.0, 1.0],
            up: [0.0, 1.0, 0.0],
            vertical_fov_deg: 15.0,
            width: 128,
            height: 128,
        },
        Settings::default(),
        [0x7f; 32],
    )
    .expect("valid near-horizon job");
    let t = oracle.camera_tetrad();
    let j = GpuJob {
        metric,
        camera: CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: 128,
            height: 128,
        },
        r_sky: oracle.settings().r_sky,
        sky: render::Sky::Stars,
        desert: None,
        voyage: None,
        disk: Some(Disk {
            inner_radius: 6.0,
            outer_radius: 20.0,
            temperature: 4500.0,
            film_look: false,
            telescope: Some(Telescope {
                gravitational_radius_uas: THETA_G,
                beam_fwhm_uas: 0.0,
                scale_bar_uas: None,
                samples: 1,
            }),
        }),
        lattice: None,
        destination: render::Destination::default(),
        beacon: None,
        capture_delta: oracle.settings().capture_delta,
        length_unit: oracle.length_unit(),
        revision: oracle.revision(),
        settings: GpuSettings::default(),
    };
    let v = brightness(r, &j);
    let bright = v.iter().filter(|&&b| b > 0.25).count();
    let peak = v.iter().copied().fold(0.0_f64, f64::max);
    assert!(peak > 0.9, "peak brightness collapsed: {peak}");
    assert!(
        bright > 100,
        "near-horizon frame went black: only {bright} bright pixels"
    );
}

#[test]
fn kerr_spin_axis_inside_2m_uses_kerr_redshift_for_angular_scale() {
    let metric = Analytic::Kerr {
        mass: 1.0,
        spin: 0.8,
    };
    let r = 1.8;
    let oracle = Job::new(
        metric,
        Camera {
            position: [0.0, 0.0, 0.0, r],
            forward: [0.0, 0.0, -1.0],
            up: [0.0, 1.0, 0.0],
            vertical_fov_deg: 15.0,
            width: 240,
            height: 240,
        },
        Settings::default(),
        [0x80; 32],
    )
    .expect("valid Kerr polar camera inside 2M");
    let t = oracle.camera_tetrad();
    let telescope = Telescope {
        gravitational_radius_uas: THETA_G,
        beam_fwhm_uas: 20.0,
        scale_bar_uas: None,
        samples: 1,
    };
    let j = GpuJob {
        metric,
        camera: CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: 240,
            height: 240,
        },
        r_sky: oracle.settings().r_sky,
        sky: render::Sky::Stars,
        desert: None,
        voyage: None,
        disk: Some(Disk {
            inner_radius: metric::kerr_prograde_isco_radius(1.0, 0.8),
            outer_radius: 20.0,
            temperature: 4500.0,
            film_look: false,
            telescope: Some(telescope),
        }),
        lattice: None,
        destination: render::Destination::default(),
        beacon: None,
        capture_delta: oracle.settings().capture_delta,
        length_unit: oracle.length_unit(),
        revision: oracle.revision(),
        settings: GpuSettings::default(),
    };
    let got = telescope.microarcseconds_per_pixel(&j).unwrap();
    let expected_redshift = (1.0 - 2.0 * r / (r * r + 0.8_f64 * 0.8)).sqrt();
    let expected = THETA_G * r * (2.0 * t.tan_half_fov / 240.0) / expected_redshift;
    assert!(
        (got / expected - 1.0).abs() < 1e-6,
        "got {got}, expected {expected}"
    );
}
