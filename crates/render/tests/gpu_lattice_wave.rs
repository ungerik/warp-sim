//! The lattice's gravitational-wave mode on the GPU (env_lattice_wave.wgsl)
//! against its f64 reference (metric::binary_wave): the colours stand where
//! the wave stretches and squeezes, and the dots where the reference draws
//! them. Local only (`WARP_GPU_TESTS=1`, decision D7 B).

use metric::{Analytic, BinaryWave};
use oracle::{Camera, Job, Settings};
use render::{
    CameraRays, GpuJob, GpuSettings, Lattice, LatticeFlowMode, LatticeWave, Renderer,
    SessionOptions,
};

const SIZE: u32 = 720;
const HEIGHT: f64 = 640.0;
const EXTENT: f64 = 330.0;

/// The camera straight above the orbit, +y up in the picture.
fn from_above(lattice: Lattice) -> GpuJob {
    looking([0.0, 0.0, HEIGHT], [0.0, 0.0, -1.0], 58.0, lattice)
}

/// The camera at `at`, looking along `forward`, +y up in the picture.
fn looking(at: [f64; 3], forward: [f64; 3], fov_deg: f64, lattice: Lattice) -> GpuJob {
    let job = Job::new(
        Analytic::Minkowski,
        Camera {
            position: [0.0, at[0], at[1], at[2]],
            forward,
            up: [0.0, 1.0, 0.0],
            vertical_fov_deg: fov_deg,
            width: SIZE,
            height: SIZE,
        },
        Settings::default(),
        [7; 32],
    )
    .expect("valid job");
    let t = job.camera_tetrad();
    GpuJob {
        metric: *job.metric(),
        camera: CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: SIZE,
            height: SIZE,
        },
        r_sky: job.settings().r_sky,
        sky: render::Sky::Stars,
        desert: None,
        voyage: None,
        disk: None,
        lattice: Some(lattice),
        destination: Default::default(),
        beacon: None,
        capture_delta: job.settings().capture_delta,
        length_unit: job.length_unit(),
        revision: job.revision(),
        settings: GpuSettings::default(),
    }
}

/// The pixel of the point (x, y, z) in [`from_above`]'s picture.
fn pixel(p: [f64; 3]) -> (i64, i64) {
    let scale = f64::from(SIZE) / 2.0 / 29f64.to_radians().tan() / (HEIGHT - p[2]);
    let half = f64::from(SIZE) / 2.0;
    (
        (half + p[0] * scale).floor() as i64,
        (half - p[1] * scale).floor() as i64,
    )
}

/// The mean (r, g, b) of the pixels within `reach` of `at`.
fn mean(image: &[u8], at: (i64, i64), reach: i64) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for y in at.1 - reach..=at.1 + reach {
        for x in at.0 - reach..=at.0 + reach {
            let i = 4 * (y * i64::from(SIZE) + x) as usize;
            for (c, s) in sum.iter_mut().enumerate() {
                *s += f64::from(image[i + c]);
            }
        }
    }
    sum.map(|s| s / ((2 * reach + 1) * (2 * reach + 1)) as f64)
}

fn lattice(source: BinaryWave, magnification: f64, phase: f64, color: bool) -> Lattice {
    Lattice {
        spacing: 20.0,
        extent: EXTENT,
        phase,
        flow_mode: LatticeFlowMode::Wave,
        speed_color: color,
        dots_per_edge: 10,
        wave: Some(LatticeWave {
            source,
            magnification,
            slab: 10.0,
            reference: false,
        }),
    }
}

fn picture(renderer: &Renderer, job: &GpuJob) -> Vec<u8> {
    job.validate().expect("a valid job");
    renderer
        .render(job, SessionOptions::default(), |_| {})
        .expect("render")
        .rgba
}

const STEADY: BinaryWave = BinaryWave {
    total_mass: 1.0,
    separation: 10.0,
    inspiral: false,
};

#[test]
fn the_picture_follows_the_f64_wave() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let renderer = Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU");
    colours_show_stretch_and_squeeze(&renderer);
    dots_are_drawn_where_the_reference_puts_them(&renderer);
    a_camera_in_the_orbital_plane_sees_no_tint(&renderer);
    a_ray_between_small_far_holes_passes(&renderer);
}

/// Warm where the distance around the pair is stretched, cool where it is
/// squeezed: which way the arms wind, when each part of the wave was sent and
/// how a shrinking orbit speeds it up are all in the sign.
fn colours_show_stretch_and_squeeze(renderer: &Renderer) {
    let shrinking = BinaryWave {
        inspiral: true,
        ..STEADY
    };
    for (source, phase) in [(STEADY, 20.0), (STEADY, 1234.0), (shrinking, 600.0)] {
        // Unmagnified, a point is drawn where it is.
        let image = picture(renderer, &from_above(lattice(source, 0.0, phase, true)));
        let mut judged = 0;
        for i in 0..400 {
            let (r, phi) = (40.0 + 0.55 * f64::from(i), 2.4 * f64::from(i));
            let x = [r * phi.cos(), r * phi.sin(), 0.0];
            let h = source.strain(x, phase);
            let e = [-phi.sin(), phi.cos()];
            let around: f64 = (0..2)
                .flat_map(|a| (0..2).map(move |b| (a, b)))
                .map(|(a, b)| 0.5 * h[a][b] * e[a] * e[b])
                .sum();
            // Near a sign change a pixel's block straddles both colours.
            if around.abs() < 0.5 * source.amplitude(r) / 4.0 {
                continue;
            }
            let [red, _, blue] = mean(&image, pixel(x), 1);
            assert_eq!(
                red > blue,
                around > 0.0,
                "{source:?} t = {phase}, r = {r}, phi = {phi}: strain {around:e}, red {red}, blue {blue}"
            );
            judged += 1;
        }
        assert!(judged > 200, "{judged}");
    }
}

/// The magnified lattice's vertices glow where x + G·ξ(x) puts them, and the
/// places they left are dark.
fn dots_are_drawn_where_the_reference_puts_them(renderer: &Renderer) {
    let (magnification, phase) = (90.0, 20.0);
    let image = picture(
        renderer,
        &from_above(lattice(STEADY, magnification, phase, false)),
    );
    let light = |p: [f64; 3]| mean(&image, pixel(p), 1).iter().sum::<f64>();
    let (mut drawn, mut left, mut n) = (0.0, 0.0, 0);
    for i in -11i32..=11 {
        for j in -11i32..=11 {
            // The upper sheet, half a cube above the orbit.
            let p = [20.0 * f64::from(i), 20.0 * f64::from(j), 10.0];
            let r = p[0].hypot(p[1]);
            if !(60.0..=240.0).contains(&r) {
                continue;
            }
            let xi = STEADY.drawn_shift(p, phase);
            let q: [f64; 3] = std::array::from_fn(|k| p[k] + magnification * xi[k]);
            // Only where the shift crosses both lines through the vertex.
            if (q[0] - p[0]).abs() < 3.5 || (q[1] - p[1]).abs() < 3.5 {
                continue;
            }
            drawn += light(q);
            left += light(p);
            n += 1;
        }
    }
    assert!(n > 20, "{n}");
    assert!(
        drawn > 4.0 * left,
        "vertices {drawn:.0}, places left {left:.0}, over {n}"
    );
}

/// The coloured sheet lies in the orbital plane, so it must not paint its
/// colour at the camera's own place over all a camera in that plane sees.
fn a_camera_in_the_orbital_plane_sees_no_tint(renderer: &Renderer) {
    // From a cube's centre up through its open top face: only the sky.
    let up = |color| {
        let job = looking(
            [70.0, 10.0, 0.0],
            [0.0, 0.0, 1.0],
            30.0,
            lattice(STEADY, 0.0, 60.0, color),
        );
        picture(renderer, &job)
    };
    assert!(up(true) == up(false), "the sheet tints the sky");
}

/// The nearest distance of a ray to a hole far smaller than the camera's
/// distance keeps its f32 precision: the gap between the holes stays open.
fn a_ray_between_small_far_holes_passes(renderer: &Renderer) {
    let small = BinaryWave {
        total_mass: 0.02,
        separation: 0.2,
        inspiral: false,
    };
    let mut wave = lattice(small, 0.0, 0.0, false);
    wave.spacing = 1.0;
    wave.extent = 20.0;
    // Thinner than the first sheet's height: no lattice in the ray's way.
    wave.wave.as_mut().unwrap().slab = 0.2;
    let job = looking([0.0, 0.0, HEIGHT], [0.0, 0.0, -1.0], 0.1, wave);
    let image = picture(renderer, &job);
    let centre = i64::from(SIZE) / 2;
    let light = |x: i64| mean(&image, (x, centre), 8).iter().sum::<f64>();
    // The hole at x = 0.1 is 0.02 in radius, a pixel 0.00155; its rim glows.
    let (gap, rim) = (light(centre), light(centre + 64 + 12));
    assert!(gap < 10.0 && rim > 100.0, "gap {gap}, rim {rim}");
}
