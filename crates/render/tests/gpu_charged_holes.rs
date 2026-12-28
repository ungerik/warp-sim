//! The WGSL charged holes (Majumdar–Papapetrou) against the f64 provider and
//! the oracle, local only like `tests/gpu.rs` (decision D7 B):
//! `WARP_GPU_TESTS=1 cargo test -p render --test gpu_charged_holes`. Without
//! the variable the tests return at once.

use std::sync::OnceLock;

use geodesic::TerminationClass;
use metric::wgsl::SceneParams;
use metric::{Analytic, ChargedHole, MajumdarPapapetrou, MetricProvider, TracingDirection};
use oracle::sky::captor_color;
use oracle::{Camera, Job, Settings};
use render::{BatchReadback, GpuRay, GpuSettings, Renderer, SessionOptions, Sky};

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

/// A deterministic generator in [0, 1).
struct Lcg(u64);

impl Lcg {
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn direction(&mut self) -> [f64; 3] {
        let z = 2.0 * self.unit() - 1.0;
        let phi = std::f64::consts::TAU * self.unit();
        let s = (1.0 - z * z).sqrt();
        [s * phi.cos(), s * phi.sin(), z]
    }
}

/// max |a − b| / max |b|.
fn relative_error(a: &[f64], b: &[f64]) -> f64 {
    let scale = b.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let diff = a
        .iter()
        .zip(b)
        .fold(0.0_f64, |m, (x, y)| m.max((x - y).abs()));
    diff / scale
}

fn flat(m: &[[f64; 4]; 4]) -> Vec<f64> {
    m.iter().flatten().copied().collect()
}

fn flat32(m: &[[f32; 4]; 4]) -> Vec<f64> {
    m.iter().flatten().map(|&v| f64::from(v)).collect()
}

fn hole(position: [f64; 3], mass: f64) -> ChargedHole {
    ChargedHole { position, mass }
}

/// Two holes on the x axis, `separation` apart around the origin.
fn pair(separation: f64, left: f64, right: f64) -> Vec<ChargedHole> {
    vec![
        hole([-0.5 * separation, 0.0, 0.0], left),
        hole([0.5 * separation, 0.0, 0.0], right),
    ]
}

/// `metric_at`, `geodesic_accel` and the flags of the WGSL branch against
/// the f64 provider at the same f32 inputs, from just outside the capture
/// spheres to far away. Coordinates are f32, so the distance ρ to a centre
/// keeps a relative error of ε₃₂ · |x⃗| / ρ, which the bound allows for.
#[test]
fn wgsl_holes_match_the_f64_holes() {
    let Some(r) = renderer() else { return };
    let sets = [
        vec![hole([0.0; 3], 1.0)],
        pair(2.4, 0.5, 0.5),
        pair(0.2, 0.9, 0.1),
        vec![
            hole([3.0, -1.0, 2.0], 0.5),
            hole([-4.0, 0.0, 0.5], 1.5),
            hole([0.0, 6.0, -2.0], 0.2),
            hole([0.5, 0.5, 0.5], 1.0),
        ],
    ];
    let mut rng = Lcg(0xc4a26ed);
    let mut worst = 0.0_f64;
    for holes in &sets {
        let holes: Vec<_> = holes
            .iter()
            .map(|h| hole(h.position.map(|c| f64::from(c as f32)), h.mass))
            .collect();
        let metric = MajumdarPapapetrou::new(&holes).unwrap();
        let params = SceneParams::new(
            &Analytic::ChargedHoles(metric),
            TracingDirection::BackwardNull,
            1e3,
            0.01,
            [0; 32],
        );
        let mut points = Vec::new();
        for (i, h) in holes.iter().enumerate() {
            for _ in 0..400 {
                // From half the capture radius out to 1000 of them.
                let rho = metric.capture_radius(i) * 0.5 * 2000.0_f64.powf(rng.unit());
                let (n, d) = (rng.direction(), rng.direction());
                let x = [
                    0.0,
                    h.position[0] + rho * n[0],
                    h.position[1] + rho * n[1],
                    h.position[2] + rho * n[2],
                ];
                let u = metric.potential(&x);
                points.push((
                    x.map(|v| v as f32),
                    [-u * u, d[0], d[1], d[2]].map(|v| v as f32),
                ));
            }
        }
        let samples = r.probe_metric(&params, &points).expect("probe");
        for ((x, k), s) in points.iter().zip(&samples) {
            let (x, k) = (x.map(f64::from), k.map(f64::from));
            let nearest = holes
                .iter()
                .map(|h| {
                    let d = [0, 1, 2].map(|i| x[i + 1] - h.position[i]);
                    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            let reach = 1.0 + metric::spatial_norm(&x) / nearest;
            let tolerance = 2e-6 + 8.0 * f64::from(f32::EPSILON) * reach;
            let errors = [
                relative_error(&flat32(&s.g), &flat(&metric.metric(&x))),
                relative_error(&flat32(&s.g_inv), &flat(&metric.inverse_metric(&x))),
                relative_error(
                    &s.accel.map(f64::from)[1..],
                    &metric.geodesic_acceleration(&x, &k)[1..],
                ),
                relative_error(
                    &s.accel.map(f64::from),
                    &metric.geodesic_acceleration(&x, &k),
                ),
            ];
            let error = errors.iter().fold(0.0_f64, |m, &e| m.max(e));
            worst = worst.max(error / tolerance);
            assert!(
                error <= tolerance,
                "{holes:?} at {x:?}: g, g_inv, accel: {errors:?} (bound {tolerance:e})"
            );
            assert!(s.valid && s.in_domain, "flags at {x:?}");
            // Away from the sphere's surface by more than f32 resolves.
            if metric.inside_horizon(&x, 0.011) || !metric.inside_horizon(&x, 0.009) {
                assert_eq!(
                    s.inside_horizon,
                    metric.inside_horizon(&x, 0.01),
                    "capture at {x:?}"
                );
            }
        }
    }
    eprintln!("worst error over its bound: {worst:.3}");
}

struct View {
    name: &'static str,
    holes: Vec<ChargedHole>,
    position: [f64; 3],
    target: [f64; 3],
    fov: f64,
}

/// The fate of a ray: which hole swallowed it, `None` for the sky, or the
/// failure class.
fn fate(
    metric: &MajumdarPapapetrou,
    class: TerminationClass,
    end: &[f64; 4],
) -> Result<Option<usize>, TerminationClass> {
    match class {
        TerminationClass::Captured => Ok(Some(metric.captor(end))),
        TerminationClass::Sky => Ok(None),
        failure => Err(failure),
    }
}

/// The step tolerance the CLI and the site give this image.
fn chosen_settings(job: &Job, metric: &MajumdarPapapetrou) -> GpuSettings {
    let camera = job.camera();
    diff::tolerance::choose(&diff::acceptance::Geometry {
        width: camera.width,
        height: camera.height,
        vertical_fov_deg: camera.vertical_fov_deg,
        // Any mass but 0: only flat space keeps the loosest tolerance.
        mass: metric.total_mass(),
    })
    .settings()
}

/// The fate of every pixel's ray as the oracle traces it, row by row on
/// all cores.
fn oracle_fates(job: &Job, metric: &MajumdarPapapetrou) -> Vec<Option<usize>> {
    let (width, height) = (job.camera().width, job.camera().height);
    let mut fates = vec![None; (width * height) as usize];
    let cores = std::thread::available_parallelism().map_or(4, usize::from);
    let rows = (height as usize).div_ceil(4 * cores);
    let bands: Vec<_> = fates
        .chunks_mut(rows * width as usize)
        .enumerate()
        .collect();
    let bands = std::sync::Mutex::new(bands);
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| {
                loop {
                    let Some((band, fates)) = bands.lock().unwrap().pop() else {
                        return;
                    };
                    for (i, out) in fates.iter_mut().enumerate() {
                        let (x, y) = (i as u32 % width, i as u32 / width);
                        let end = oracle::trace_pixel(job, x, y + (band * rows) as u32);
                        *out = fate(metric, end.class, &end.final_position)
                            .expect("the oracle settles every ray");
                    }
                }
            });
        }
    });
    fates
}

/// How far from the centre of pixel (px, py), in pixels, the oracle finds a
/// ray of fate `wanted`: along the image's axes and diagonals, in steps of a
/// fiftieth of a pixel up to one pixel.
fn nearest_with_fate(
    job: &Job,
    metric: &MajumdarPapapetrou,
    px: u32,
    py: u32,
    wanted: Option<usize>,
) -> Option<f64> {
    let size = [
        f64::from(job.camera().width),
        f64::from(job.camera().height),
    ];
    (1..50).map(|i| f64::from(i) / 50.0).find(|&d| {
        [-1.0, 0.0, 1.0].into_iter().any(|sx: f64| {
            [-1.0, 0.0, 1.0].into_iter().any(|sy: f64| {
                let x = f64::from(px) + 0.5 + sx * d;
                let y = f64::from(py) + 0.5 + sy * d;
                let start = job.ray_at(2.0 * x / size[0] - 1.0, 1.0 - 2.0 * y / size[1]);
                let end = oracle::trace_ray(job, start);
                fate(metric, end.class, &end.final_position) == Ok(wanted)
            })
        })
    })
}

/// Whole images against the oracle: every GPU ray ends in the sky or in a
/// hole, no more than one in 500 elsewhere than the oracle's ray of that
/// pixel, and such a ray is the oracle's moved by less than a pixel. (The
/// rays are chaotic near the shadows' edges: between two shadows there is
/// always a thinner one, down to far below a pixel, so a pixel there has no
/// stable answer in either precision.) The WGSL paints the hole Rust's
/// `captor` names, in the colour `oracle::sky::captor_color` gives it.
#[test]
fn gpu_images_of_two_holes_agree_with_the_oracle() {
    let Some(r) = renderer() else { return };
    let (width, height) = (240, 150);
    let side = |name, holes| View {
        name,
        holes,
        position: [0.0, -14.0, 0.0],
        target: [0.0; 3],
        fov: 60.0,
    };
    let views = [
        side("side, 2.4 apart", pair(2.4, 0.5, 0.5)),
        side("side, 0.2 apart", pair(0.2, 0.5, 0.5)),
        side("side, 8 apart", pair(8.0, 0.5, 0.5)),
        side("side, 9 to 1", pair(2.4, 0.9, 0.1)),
        View {
            name: "along the line",
            position: [14.0, 0.0, 0.0],
            ..side("", pair(2.4, 0.5, 0.5))
        },
        View {
            name: "close-up of an eyebrow",
            position: [0.0, -14.0, 0.0],
            target: [-4.0, 0.0, 0.0],
            fov: 6.0,
            ..side("", pair(2.4, 0.5, 0.5))
        },
        // The demo's telescope view and its narrowest field of view, on the
        // shadows' repeats at the outer edge of an eyebrow.
        View {
            name: "shadows in shadows",
            target: [-14.0 * 16.6_f64.to_radians().tan(), 0.0, 0.0],
            fov: 4.0,
            ..side("", pair(2.4, 0.5, 0.5))
        },
        View {
            name: "one degree",
            target: [-14.0 * 17.2_f64.to_radians().tan(), 0.0, 0.0],
            fov: 1.0,
            ..side("", pair(2.4, 0.5, 0.5))
        },
        // Between a₁ and √2 a₁ = 0.54 for these masses, where light has
        // stable orbits around the pair (Shipley and Dolan 2016,
        // arXiv:1603.04469): rays linger there longest.
        side("side, 0.45 apart", pair(0.45, 0.5, 0.5)),
        side("side, 0.3 apart", pair(0.3, 0.5, 0.5)),
        // The corners of the demo's sliders, at its nearest cameras.
        View {
            position: [0.0, -2.2, 0.0],
            fov: 120.0,
            ..side("nearest, 0.2 apart, 1 to 9", pair(0.2, 0.1, 0.9))
        },
        View {
            position: [8.4, 0.0, 0.0],
            fov: 120.0,
            ..side(
                "nearest, 8 apart, 9 to 1",
                vec![hole([-0.8, 0.0, 0.0], 0.9), hole([7.2, 0.0, 0.0], 0.1)],
            )
        },
        View {
            name: "near",
            position: [0.5, -2.5, 0.6],
            ..side("", pair(2.4, 0.4, 0.6))
        },
        View {
            name: "three holes off the axes",
            ..side(
                "",
                vec![
                    hole([-2.0, 0.5, 0.0], 0.5),
                    hole([2.0, 0.0, 0.7], 0.3),
                    hole([0.2, -0.4, -1.8], 0.4),
                ],
            )
        },
    ];
    for view in views {
        let metric = MajumdarPapapetrou::new(&view.holes).unwrap();
        let p = view.position;
        let oracle = Job::new(
            Analytic::ChargedHoles(metric),
            Camera {
                position: [0.0, p[0], p[1], p[2]],
                forward: [0, 1, 2].map(|i| view.target[i] - p[i]),
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: view.fov,
                width,
                height,
            },
            Settings {
                r_sky: 1e3,
                ..Settings::default()
            },
            [9; 32],
        )
        .expect("valid job");
        let mut job = diff::columns::gpu_job_for(&oracle, chosen_settings(&oracle, &metric));
        job.sky = Sky::Captor;
        let mut rays: Vec<Option<GpuRay>> = vec![None; (width * height) as usize];
        let frame = r
            .render(
                &job,
                SessionOptions {
                    read_back_rays: true,
                    ..SessionOptions::default()
                },
                |batch: BatchReadback| {
                    for (i, ray) in batch.rays.into_iter().enumerate() {
                        rays[batch.offset as usize + i] = Some(ray);
                    }
                },
            )
            .expect("render");
        let expected = oracle_fates(&oracle, &metric);
        let (mut edge, mut worst) = (0, 0.0_f64);
        let mut seen = vec![0; view.holes.len()];
        for (i, ray) in rays.iter().enumerate() {
            let ray = ray.expect("every pixel read back");
            let got = fate(
                &metric,
                ray.class().expect("known class"),
                &ray.x.map(f64::from),
            )
            .unwrap_or_else(|class| panic!("{}: pixel {i} ended {class:?}", view.name));
            if let Some(h) = got {
                assert_eq!(
                    frame.rgba[4 * i..4 * i + 4],
                    captor_color(h),
                    "{}: pixel {i}",
                    view.name
                );
                seen[h] += 1;
            }
            if got == expected[i] {
                continue;
            }
            edge += 1;
            let (px, py) = (i as u32 % width, i as u32 / width);
            let nearby = nearest_with_fate(&oracle, &metric, px, py, got);
            worst = worst.max(nearby.unwrap_or(f64::INFINITY));
        }
        eprintln!(
            "{}: {edge} pixels differ, moved by at most {worst} px; captured {seen:?}",
            view.name
        );
        assert!(seen.iter().all(|&n| n > 0), "{}: {seen:?}", view.name);
        assert!(worst < 1.0, "{}: moved by {worst} px", view.name);
        assert!(edge <= rays.len() / 500, "{}: {edge} differ", view.name);
    }
}
