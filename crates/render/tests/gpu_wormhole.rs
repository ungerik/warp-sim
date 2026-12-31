//! The wormhole (Showcase Demo 5) on the GPU, local only (decision D7 B):
//! `WARP_GPU_TESTS=1 cargo test -p render --test gpu_wormhole`. The WGSL
//! metric against the f64 one, and the f32 images against the oracle's, from
//! both sides of the throat, close to it and inside the tunnel; and the rays
//! that go on to the black hole beyond it.

use std::sync::OnceLock;

use geodesic::{Kind, Limits, RayState, TerminationClass, Tolerances, integrate};
use metric::wgsl::SceneParams;
use metric::{
    Analytic, Kerr, KerrSchildOrientation, MetricProvider, TracingDirection, Wormhole,
    WormholeShape, WormholeSide,
};
use oracle::{Camera, Job, Settings};
use render::{CameraRays, GpuJob, GpuSettings, Renderer, SessionOptions};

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

const SHAPES: [WormholeShape; 3] = [
    WormholeShape::Ellis,
    WormholeShape::Interstellar {
        half_length: 0.01,
        lensing_mass: 0.05 / metric::LENSING_WIDTH_OVER_M,
    },
    WormholeShape::Interstellar {
        half_length: 1.0,
        lensing_mass: 0.3,
    },
];

/// A black bounce of `mass` in the chart backward rays take.
const fn bounce(mass: f64) -> WormholeShape {
    WormholeShape::BlackBounce {
        mass,
        orientation: KerrSchildOrientation::Outgoing,
    }
}

fn relative_error(a: &[f32], b: &[f64]) -> f64 {
    let scale = b.iter().fold(1e-30_f64, |m, v| m.max(v.abs()));
    a.iter()
        .zip(b)
        .fold(0.0_f64, |m, (x, y)| m.max((f64::from(*x) - y).abs()))
        / scale
}

#[test]
fn wgsl_wormholes_match_the_f64_metric() {
    let Some(r) = renderer() else { return };
    // With a horizon 2.2 beyond the throat, on it, and without one.
    for shape in SHAPES
        .into_iter()
        .chain([bounce(1.5), bounce(1.0), bounce(0.9), bounce(0.5)])
    {
        let w = Wormhole {
            throat_radius: 2.0,
            shape,
            side: WormholeSide::Near,
        };
        let params = SceneParams::new(
            &Analytic::Wormhole(w),
            TracingDirection::BackwardNull,
            1e4,
            0.01,
            [0; 32],
        );
        // From inside a crossing step's reach to far out, along a direction
        // that turns from point to point.
        let points: Vec<([f32; 4], [f32; 4])> = (0..200)
            .map(|i| {
                let s = f64::from(i);
                let radius = 1.1 * 500f64.powf(s / 199.0);
                let (z, phi) = ((0.7 * s).sin(), 2.4 * s);
                let across = (1.0 - z * z).sqrt();
                let n = [across * phi.cos(), across * phi.sin(), z];
                let x = [0.0, radius * n[0], radius * n[1], radius * n[2]];
                let k = [-1.2, (1.3 * s).sin(), (2.1 * s).cos(), (0.4 * s).cos()];
                (x.map(|v| v as f32), k.map(|v| v as f32))
            })
            .collect();
        let samples = r.probe_metric(&params, &points).expect("probe");
        let mut worst = [0.0_f64; 4];
        for ((x, k), s) in points.iter().zip(&samples) {
            let (x, k) = (x.map(f64::from), k.map(f64::from));
            let motion = [k[1], k[2], k[3]];
            let errors = [
                relative_error(s.g.as_flattened(), w.metric(&x).as_flattened()),
                relative_error(s.g_inv.as_flattened(), w.inverse_metric(&x).as_flattened()),
                // Against the acceleration's own scale, |k|² ρ/R²: its parts
                // cancel along some directions.
                (0..4)
                    .map(|i| (f64::from(s.accel[i]) - w.geodesic_acceleration(&x, &k)[i]).abs())
                    .fold(0.0, f64::max)
                    * metric::spatial_norm(&x).powi(2)
                    / 2.0,
                (f64::from(s.step_cap) / w.step_cap(&x, &motion).unwrap() - 1.0).abs(),
            ];
            for (w, e) in worst.iter_mut().zip(errors) {
                *w = w.max(e);
            }
            assert!(s.valid && s.in_domain, "{shape:?} {x:?}");
            assert_eq!(
                s.trapped_at_horizon,
                w.trapped_at_horizon(&x, &k, 1.0),
                "{shape:?} {x:?}"
            );
            assert_eq!(
                s.inside_horizon,
                w.inside_horizon(&x, 0.01),
                "{shape:?} {x:?}"
            );
        }
        eprintln!("{shape:?}: worst g, g_inv, accel, step cap {worst:?}");
        assert!(
            worst[0] < 1e-5 && worst[1] < 1e-5 && worst[3] < 1e-3,
            "{shape:?}: {worst:?}"
        );
        // r r′ − R loses digits far out for the film's shape: R ε₃₂ on ρ.
        assert!(worst[2] < 1e-4, "{shape:?}: {worst:?}");
    }
}

/// Class for class and pixel for pixel: every ray ends in the oracle's
/// universe unless the mouth's edge moved by less than a pixel, none fails,
/// and away from that edge, where a pixel sees less than ten times its own
/// width of sky, the directions agree within half a pixel.
#[test]
fn gpu_wormhole_images_agree_with_the_oracle() {
    let Some(r) = renderer() else { return };
    let (width, height) = (160, 90);
    for (shape, side, radius, forward) in [
        (SHAPES[0], WormholeSide::Near, 5.0, [-1.0, 0.1, 0.05]),
        (SHAPES[1], WormholeSide::Near, 5.0, [-1.0, 0.1, 0.05]),
        (SHAPES[1], WormholeSide::Far, 3.0, [1.0, 0.0, 0.1]),
        (SHAPES[1], WormholeSide::Near, 1.0, [0.2, 1.0, 0.0]),
        (SHAPES[2], WormholeSide::Near, 1.5, [-1.0, 0.0, 0.2]),
        (SHAPES[2], WormholeSide::Far, 4.0, [1.0, 0.0, 0.0]),
        // Black bounces: throats of 1, 2, 2.05, 2.5 and 3.5 masses.
        (bounce(1.0), WormholeSide::Near, 11.0, [-1.0, 0.1, 0.05]),
        (bounce(0.5), WormholeSide::Near, 6.0, [-1.0, 0.1, 0.05]),
        (
            bounce(1.0 / 2.05),
            WormholeSide::Near,
            5.0,
            [-1.0, 0.0, 0.2],
        ),
        (bounce(0.4), WormholeSide::Near, 5.0, [-1.0, 0.1, 0.05]),
        (bounce(0.4), WormholeSide::Far, 3.0, [1.0, 0.0, 0.1]),
        // Between the light rings, looking along the throat: caged light,
        // and both skies beside it.
        (bounce(0.4), WormholeSide::Near, 1.0, [0.0, 1.0, 0.0]),
        (bounce(0.4), WormholeSide::Near, 1.4, [-0.2, 1.0, 0.0]),
        (
            bounce(1.0 / 3.5),
            WormholeSide::Near,
            5.0,
            [-1.0, 0.1, 0.05],
        ),
    ] {
        let w = Wormhole {
            throat_radius: 1.0,
            shape,
            side,
        };
        let x = if side == WormholeSide::Far {
            -radius
        } else {
            radius
        };
        let oracle = Job::new(
            Analytic::Wormhole(w),
            Camera {
                position: [0.0, x, 0.0, 0.0],
                forward,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 60.0,
                width,
                height,
            },
            Settings {
                r_sky: 1000.0,
                ..Settings::default()
            },
            [7; 32],
        )
        .expect("valid job");
        let t = oracle.camera_tetrad();
        let job = GpuJob {
            metric: *oracle.metric(),
            camera: CameraRays {
                position: t.position,
                u: t.u,
                forward: t.forward,
                right: t.right,
                up: t.up,
                tan_half_fov: t.tan_half_fov,
                aspect: t.aspect,
                width,
                height,
            },
            r_sky: 1000.0,
            sky: render::Sky::NumberedGrid,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon: None,
            capture_delta: 0.01,
            length_unit: oracle.length_unit(),
            revision: oracle.revision(),
            settings: GpuSettings::default(),
        };
        let mut rays = vec![None; (width * height) as usize];
        let options = SessionOptions {
            read_back_rays: true,
            ..Default::default()
        };
        let frame = r
            .render(&job, options, |batch| {
                for (i, ray) in batch.rays.into_iter().enumerate() {
                    rays[batch.offset as usize + i] = Some(ray);
                }
            })
            .expect("render");
        let gpu: Vec<_> = rays
            .into_iter()
            .map(|ray| {
                diff::gpu_record(&ray.expect("read back"), oracle.metric(), 0.0).expect("a record")
            })
            .collect();
        let tile = oracle::render_tile(
            &oracle,
            oracle::Tile {
                x: 0,
                y: 0,
                width,
                height,
            },
        );
        let pixel_angle = 2.0 * t.tan_half_fov / f64::from(height);
        let at = |i: usize, dx: i64, dy: i64| {
            let (px, py) = (
                i as i64 % i64::from(width) + dx,
                i as i64 / i64::from(width) + dy,
            );
            ((0..i64::from(width)).contains(&px) && (0..i64::from(height)).contains(&py))
                .then(|| (py * i64::from(width) + px) as usize)
        };
        const NEXT: [(i64, i64); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        let angle = |a: &[f64; 3], b: &[f64; 3]| {
            2.0 * (0.5 * (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()).asin()
        };
        let (mut judged, mut worst, mut moved, mut far, mut colours) = (0, 0.0_f64, 0, 0, 0);
        for (i, (o, g)) in tile.pixels.iter().zip(&gpu).enumerate() {
            let caged = w
                .black_bounce()
                .is_some_and(|b| radius - 1.0 < b.light_ring());
            let hole = w.black_bounce().is_some_and(|b| b.has_horizon());
            for (column, class) in [("oracle", o.class), ("GPU", g.class)] {
                assert!(
                    class.is_sky()
                        || (hole && class == TerminationClass::Captured)
                        || (caged && class == TerminationClass::Trapped),
                    "{w:?}: pixel {i} of the {column} ends {class:?}"
                );
            }
            far += usize::from(o.class == TerminationClass::FarSky);
            let around: Vec<_> = NEXT
                .iter()
                .filter_map(|&(dx, dy)| at(i, dx, dy))
                .map(|n| &tile.pixels[n])
                .collect();
            if o.class != g.class {
                assert!(
                    around.iter().any(|n| n.class == g.class),
                    "{w:?}: pixel {i} is on the wrong side of the wormhole"
                );
                moved += 1;
                continue;
            }
            // The rays wind without bound towards the mouth's edge.
            let steep = around.iter().any(|n| {
                n.class != o.class
                    || angle(&n.exit_direction, &o.exit_direction) > 10.0 * pixel_angle
            });
            judged += usize::from(!steep);
            if !steep && o.class.is_sky() {
                worst = worst.max(angle(&o.exit_direction, &g.exit_direction) / pixel_angle);
                colours += usize::from(tile.rgba[i] != frame.rgba[4 * i..4 * i + 4]);
            }
        }
        eprintln!(
            "{shape:?} {side:?} R={radius}: {far} far, judged {judged}, moved {moved}, worst {worst:.2e} px, colours {colours}"
        );
        assert!(
            judged > (width * height / 3) as usize,
            "{w:?}: only {judged} judged"
        );
        assert!(worst < 0.5, "{w:?}: off by {worst} px");
        assert!(moved < 8, "{w:?}: {moved} pixels changed sides");
        assert!(colours * 200 < judged, "{w:?}: {colours} colours differ");
    }
}

/// The ray of the far side's flat coordinates at `p`, light coming from the
/// unit direction `d`, as a Kerr state around the hole at `centre`: the
/// momentum d − u in the frame of the observer at rest, built here by
/// Gram-Schmidt on the metric instead of the shader's closed form.
fn kerr_start(kerr: &Kerr, p: [f64; 3], d: [f64; 3], centre: [f64; 3]) -> RayState {
    let x = [0.0, p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]];
    let g = kerr.metric(&x);
    let dot = |a: &[f64; 4], b: &[f64; 4]| -> f64 {
        (0..4)
            .map(|i| (0..4).map(|j| g[i][j] * a[i] * b[j]).sum::<f64>())
            .sum()
    };
    let lapse = (-g[0][0]).sqrt();
    let u = [1.0 / lapse, 0.0, 0.0, 0.0];
    // The one direction in which space is stretched for that observer, and
    // the plane across it, where it is not.
    let shift = [g[0][1], g[0][2], g[0][3]];
    let size = shift.iter().map(|c| c * c).sum::<f64>().sqrt();
    let l = shift.map(|c| c / size);
    let v = (0..3).map(|i| d[i] * l[i]).sum::<f64>();
    let leg = |e: [f64; 3]| {
        let e = [0.0, e[0], e[1], e[2]];
        let along_u = dot(&e, &u);
        let e: [f64; 4] = std::array::from_fn(|i| e[i] + along_u * u[i]);
        let n = dot(&e, &e).sqrt();
        e.map(|c| c / n)
    };
    let radial = leg(l);
    let across: [f64; 3] = std::array::from_fn(|i| d[i] - v * l[i]);
    let w = across.iter().map(|c| c * c).sum::<f64>().sqrt();
    let sideways = leg(across);
    RayState {
        x,
        k: std::array::from_fn(|i| v * radial[i] + w * sideways[i] - u[i]),
    }
}

/// Through the wormhole and on to the black hole: the GPU's rays against an
/// f64 trace of the two metrics one after the other, joined by this test's
/// own hand-over at the ball's edge.
#[test]
fn rays_go_on_from_the_wormhole_to_the_black_hole() {
    let Some(r) = renderer() else { return };
    let (width, height) = (160, 90);
    let at = metric::destination::BLACK_HOLE_AT;
    let kerr = Kerr::new(
        metric::destination::BLACK_HOLE_MASS,
        metric::destination::BLACK_HOLE_SPIN,
        KerrSchildOrientation::for_direction(TracingDirection::BackwardNull),
    );
    for (shape, side, radius) in [
        (SHAPES[0], WormholeSide::Near, 3.0),
        (SHAPES[1], WormholeSide::Near, 1.4),
        (SHAPES[2], WormholeSide::Far, 4.0),
        (SHAPES[1], WormholeSide::Far, 32.0),
    ] {
        let w = Wormhole {
            throat_radius: 1.0,
            shape,
            side,
        };
        let far = side == WormholeSide::Far;
        let camera = [0.0, if far { -radius } else { radius }, 0.0, 0.0];
        let aim = if far {
            let p = w.flat_place(&camera);
            std::array::from_fn(|i| at[i] - p[i])
        } else {
            [-1.0, 0.0, 0.0]
        };
        let oracle = Job::new(
            Analytic::Wormhole(w),
            Camera {
                position: camera,
                forward: aim,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 60.0,
                width,
                height,
            },
            Settings {
                r_sky: 1000.0,
                ..Settings::default()
            },
            [7; 32],
        )
        .expect("valid job");
        let t = oracle.camera_tetrad();
        let job = GpuJob {
            metric: Analytic::Wormhole(w),
            camera: CameraRays {
                position: t.position,
                u: t.u,
                forward: t.forward,
                right: t.right,
                up: t.up,
                tan_half_fov: t.tan_half_fov,
                aspect: t.aspect,
                width,
                height,
            },
            r_sky: 1000.0,
            sky: render::Sky::Stars,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: render::Destination::BlackHole,
            beacon: None,
            capture_delta: 0.01,
            length_unit: 1.0,
            revision: oracle.revision(),
            settings: GpuSettings::default(),
        };
        let mut rays = vec![None; (width * height) as usize];
        let options = SessionOptions {
            read_back_rays: true,
            ..Default::default()
        };
        r.render(&job, options, |batch| {
            for (i, ray) in batch.rays.into_iter().enumerate() {
                rays[batch.offset as usize + i] = Some(ray);
            }
        })
        .expect("render");

        // A step limit that holds beyond its region would cost the live view
        // its frame rate and change no pixel.
        let steps = rays.iter().flatten().map(|ray| ray.steps).max();
        assert!(steps < Some(1000), "{w:?}: a ray took {steps:?} steps");

        let (edge, _) = w.far_ball();
        let limits = |r_sky| Limits {
            tolerances: Tolerances {
                rtol: 1e-10,
                atol: 1e-10,
            },
            r_sky,
            capture_delta: 0.01,
            max_steps: 100_000,
            null_tolerance: 1e-6,
            t_end: None,
            length_unit: 1.0,
            disk: None,
        };
        let pixel_angle = 2.0 * t.tan_half_fov / f64::from(height);
        // Each pixel's end: captured, or its direction; None on the near side
        // and where the ray meets the ball again.
        let reference: Vec<Option<(TerminationClass, [f64; 3])>> = (0..width * height)
            .map(|i| {
                let ndc = |p: u32, n: u32| 2.0 * (f64::from(p) + 0.5) / f64::from(n) - 1.0;
                let a = ndc(i % width, width) * t.tan_half_fov * t.aspect;
                let b = -ndc(i / width, height) * t.tan_half_fov;
                let inv = 1.0 / (1.0 + a * a + b * b).sqrt();
                let k = std::array::from_fn(|m| {
                    (t.forward[m] + a * t.right[m] + b * t.up[m]) * inv - t.u[m]
                });
                let start = RayState { x: camera, k };
                let left = if far && radius >= edge {
                    start
                } else {
                    let trace = integrate(&w, start, Kind::Null, &limits(edge), |_| {});
                    if trace.class != TerminationClass::FarSky {
                        return None;
                    }
                    trace.state
                };
                // The frame at rest: lengths across are r/R of the chart's.
                let size = metric::spatial_norm(&left.x);
                let p = w.flat_place(&left.x);
                let scale = w.circumference_radius(size - 1.0) / size;
                let n: [f64; 3] = std::array::from_fn(|i| left.x[i + 1] / size);
                let v = (0..3).map(|i| n[i] * left.k[i + 1]).sum::<f64>();
                let d: [f64; 3] =
                    std::array::from_fn(|i| v * n[i] + (left.k[i + 1] - v * n[i]) * scale);
                let len = d.iter().map(|c| c * c).sum::<f64>().sqrt();
                let mut met_ball = false;
                let (_, ball) = w.far_ball();
                let mut steps = 0;
                let trace = integrate(
                    &kerr,
                    kerr_start(&kerr, p, d.map(|c| c / len), at),
                    Kind::Null,
                    &limits(1000.0),
                    |s| {
                        let away = (0..3)
                            .map(|i| (s.x[i + 1] + at[i]).powi(2))
                            .sum::<f64>()
                            .sqrt();
                        met_ball |= steps > 1 && away < 1.3 * ball && {
                            (0..3)
                                .map(|i| (s.x[i + 1] + at[i]) * s.k[i + 1])
                                .sum::<f64>()
                                < 0.0
                        };
                        steps += 1;
                    },
                );
                let k = trace.state.k;
                let len = metric::spatial_norm(&k);
                // The Kerr trace's stars are the far side's.
                let class = if trace.class == TerminationClass::Sky {
                    TerminationClass::FarSky
                } else {
                    trace.class
                };
                (!met_ball).then_some((class, [k[1] / len, k[2] / len, k[3] / len]))
            })
            .collect();
        let angle = |a: &[f64; 3], b: &[f64; 3]| {
            2.0 * (0.5 * (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()).asin()
        };
        let (mut judged, mut captured, mut moved, mut worst) = (0, 0, 0, 0.0_f64);
        for (i, want) in reference.iter().enumerate() {
            let Some((class, direction)) = want else {
                continue;
            };
            let g = diff::gpu_record(&rays[i].expect("read back"), oracle.metric(), 0.0)
                .expect("a record");
            captured += usize::from(*class == TerminationClass::Captured);
            let (px, py) = (i % width as usize, i / width as usize);
            let around: Vec<_> = [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)]
                .iter()
                .filter_map(|(dx, dy)| {
                    let (x, y) = (px as i64 + dx, py as i64 + dy);
                    ((0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y))
                        .then(|| &reference[(y * i64::from(width) + x) as usize])
                })
                .collect();
            if *class != g.class {
                assert!(
                    around.iter().any(|n| n.is_none_or(|(c, _)| c == g.class)),
                    "{w:?}: pixel {px}, {py} ends {:?}, not {class:?}",
                    g.class
                );
                moved += 1;
                continue;
            }
            let steep = around.iter().any(|n| {
                n.is_none_or(|(c, d)| c != *class || angle(&d, direction) > 10.0 * pixel_angle)
            });
            if *class == TerminationClass::FarSky && !steep {
                judged += 1;
                worst = worst.max(angle(direction, &g.exit_direction) / pixel_angle);
            }
        }
        eprintln!(
            "{shape:?} {side:?} R={radius}: judged {judged}, captured {captured}, moved {moved}, worst {worst:.2e} px"
        );
        assert!(judged > 2000, "{w:?}: only {judged} judged");
        assert!(captured > 5, "{w:?}: no black hole in sight");
        assert!(worst < 0.1, "{w:?}: off by {worst} px");
        assert!(moved < 12, "{w:?}: {moved} pixels changed class");
    }
}

/// The disk of the black hole beyond the wormhole is the physical one, shifted
/// by the Doppler effect and gravity: every ray of a camera out there brings
/// back the light a camera at the same place brings back from the same hole
/// without a wormhole, which has the disk of Showcase Demo 2. The two agree
/// from just inside the mouth's ball too, where rays are handed over.
#[test]
fn the_far_black_holes_disk_is_the_physical_one() {
    let Some(r) = renderer() else { return };
    let (width, height) = (160, 90);
    let at = metric::destination::BLACK_HOLE_AT;
    let (mass, spin) = (
        metric::destination::BLACK_HOLE_MASS,
        metric::destination::BLACK_HOLE_SPIN,
    );
    let kerr = Kerr::new(
        mass,
        spin,
        KerrSchildOrientation::for_direction(TracingDirection::BackwardNull),
    );
    let w = Wormhole {
        throat_radius: 1.0,
        shape: SHAPES[1],
        side: WormholeSide::Far,
    };
    for radius in [w.far_ball().0 - 0.1, 37.0, 51.0] {
        let position = [0.0, -radius, 0.0, 0.0];
        let place = w.flat_place(&position);
        // The camera's frame: forward to the hole, in the frame at rest.
        let aim: [f64; 3] = std::array::from_fn(|i| at[i] - place[i]);
        let len = aim.iter().map(|c| c * c).sum::<f64>().sqrt();
        let forward = aim.map(|c| c / len);
        let flat = (forward[0].powi(2) + forward[1].powi(2)).sqrt();
        let right = [forward[1] / flat, -forward[0] / flat, 0.0];
        let up = [
            right[1] * forward[2],
            -right[0] * forward[2],
            right[0] * forward[1] - right[1] * forward[0],
        ];
        // At rest in the wormhole's chart lengths across are R/r as long.
        let scale = radius / place[0].abs();
        let in_chart = |d: [f64; 3]| [0.0, d[0], d[1] * scale, d[2] * scale];
        // At rest by the hole: k = d − u, so d = k + u.
        let lapse = {
            let x = [0.0, place[0] - at[0], place[1] - at[1], place[2] - at[2]];
            (-kerr.metric(&x)[0][0]).sqrt()
        };
        let u = [1.0 / lapse, 0.0, 0.0, 0.0];
        let by_hole = |d: [f64; 3]| {
            let k = kerr_start(&kerr, place, d, at).k;
            std::array::from_fn(|i| k[i] + u[i])
        };
        let beyond = GpuJob {
            metric: Analytic::Wormhole(w),
            camera: CameraRays {
                position,
                u: [1.0, 0.0, 0.0, 0.0],
                forward: in_chart(forward),
                right: in_chart(right),
                up: in_chart(up),
                tan_half_fov: 0.4,
                aspect: 16.0 / 9.0,
                width,
                height,
            },
            r_sky: 1000.0,
            sky: render::Sky::Stars,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: render::Destination::BlackHole,
            beacon: None,
            capture_delta: 0.01,
            length_unit: 1.0,
            revision: [7; 32],
            settings: GpuSettings::default(),
        };
        let alone = GpuJob {
            metric: Analytic::Kerr { mass, spin },
            camera: CameraRays {
                position: [0.0, place[0] - at[0], place[1] - at[1], place[2] - at[2]],
                u,
                forward: by_hole(forward),
                right: by_hole(right),
                up: by_hole(up),
                ..beyond.camera.clone()
            },
            disk: Some(render::Disk {
                inner_radius: metric::kerr_prograde_isco_radius(mass, spin),
                outer_radius: metric::destination::BLACK_HOLE_DISK_OUTER_RADIUS,
                temperature: metric::destination::BLACK_HOLE_DISK_TEMPERATURE,
                film_look: false,
                telescope: None,
            }),
            destination: render::Destination::default(),
            beacon: None,
            ..beyond.clone()
        };
        let trace = |job: &GpuJob| {
            let mut rays = vec![None; (width * height) as usize];
            let options = SessionOptions {
                read_back_rays: true,
                ..Default::default()
            };
            r.render(job, options, |batch| {
                for (i, ray) in batch.rays.into_iter().enumerate() {
                    rays[batch.offset as usize + i] = Some(ray);
                }
            })
            .expect("render");
            rays
        };
        // How much brighter the shifts make each ray's gas, B(g).
        let brightness = |ray: &render::GpuRay| {
            let [seen, _] = ray.disk_sums();
            (seen > 0.05).then(|| f64::from(ray.glow / seen))
        };
        let (beyond, alone) = (trace(&beyond), trace(&alone));
        let (mut errors, mut range) = (Vec::new(), [f64::INFINITY, 0.0_f64]);
        for (a, b) in beyond.iter().flatten().zip(alone.iter().flatten()) {
            if let (Some(a), Some(b)) = (brightness(a), brightness(b)) {
                errors.push((a / b - 1.0).abs());
                range = [range[0].min(b), range[1].max(b)];
            }
        }
        errors.sort_by(f64::total_cmp);
        let at_share = |s: f64| errors[(s * (errors.len() - 1) as f64) as usize];
        eprintln!(
            "R={radius:.2}: {} rays, brightness {range:.2?}, off by {:.1e} (half), {:.1e} (95 %)",
            errors.len(),
            at_share(0.5),
            at_share(0.95)
        );
        assert!(errors.len() > 200, "R={radius}: only {} rays", errors.len());
        assert!(range[1] > 4.0 * range[0], "R={radius}: no shift, {range:?}");
        assert!(at_share(0.5) < 0.01, "R={radius}: off by {}", at_share(0.5));
        assert!(
            at_share(0.95) < 0.04,
            "R={radius}: off by {}",
            at_share(0.95)
        );
    }
}

/// No seam wanders through the picture while the camera flies: a step too
/// small to see (1/2000 of the throat's radius) moves no edge of the near
/// side's planet and its ring, bright and sharp in a stretched sky, by a
/// visible amount. A pixel's strip of the sky once took a whole number of
/// samples, and along the circle round the mouth where that number changed,
/// every edge jumped by 24 to 38 of 255 levels.
#[test]
fn a_hair_of_the_flight_moves_no_edge() {
    let Some(r) = renderer() else { return };
    let (width, height) = (970u32, 546u32);
    let w = Wormhole {
        throat_radius: 1.0,
        shape: WormholeShape::Interstellar {
            half_length: 0.01,
            lensing_mass: 0.2 / metric::LENSING_WIDTH_OVER_M,
        },
        side: WormholeSide::Near,
    };
    let picture = |radius: f64| {
        // At rest in the wormhole's chart lengths across are R/r as long.
        let across = radius / w.circumference_radius(radius - 1.0);
        let job = GpuJob {
            metric: Analytic::Wormhole(w),
            camera: CameraRays {
                position: [0.0, radius, 0.0, 0.0],
                u: [1.0, 0.0, 0.0, 0.0],
                forward: [0.0, -1.0, 0.0, 0.0],
                right: [0.0, 0.0, across, 0.0],
                up: [0.0, 0.0, 0.0, across],
                tan_half_fov: 37.5_f64.to_radians().tan(),
                aspect: f64::from(width) / f64::from(height),
                width,
                height,
            },
            r_sky: 1000.0,
            sky: render::Sky::Stars,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: render::Destination::default(),
            beacon: None,
            capture_delta: 0.01,
            length_unit: 1.0,
            revision: [7; 32],
            settings: GpuSettings::default(),
        };
        r.render(&job, SessionOptions::default(), |_| {})
            .expect("render")
            .rgba
    };
    for radius in [2.4, 2.6, 2.8, 3.0] {
        let (before, after) = (picture(radius), picture(radius + 5e-4));
        // The planet and its rings are at the lower left: keep only bright
        // connected regions of at least 200 pixels so sharp pixel-sized stars
        // (and thin lensed star arcs) in the dark sky beside the planet are
        // not mistaken for the planet's edge.
        let (bx, by) = (230usize, (height - 286) as usize);
        let mut seen = vec![false; bx * by];
        let (mut lit, mut worst) = (0, 0);
        for sy in 0..by {
            for sx in 0..bx {
                if seen[sy * bx + sx] {
                    continue;
                }
                let idx = |lx: usize, ly: usize| 4 * ((ly + 286) * width as usize + lx);
                if before[idx(sx, sy)] <= 60 {
                    continue;
                }
                let mut stack = vec![(sx, sy)];
                let mut region = Vec::new();
                seen[sy * bx + sx] = true;
                while let Some((lx, ly)) = stack.pop() {
                    region.push((lx, ly));
                    for (nx, ny) in [
                        (lx.wrapping_sub(1), ly),
                        (lx + 1, ly),
                        (lx, ly.wrapping_sub(1)),
                        (lx, ly + 1),
                    ] {
                        if nx < bx && ny < by && !seen[ny * bx + nx] && before[idx(nx, ny)] > 60 {
                            seen[ny * bx + nx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
                if region.len() < 200 {
                    continue;
                }
                lit += region.len();
                for (lx, ly) in region {
                    let i = idx(lx, ly);
                    for c in i..i + 3 {
                        worst = worst.max(before[c].abs_diff(after[c]));
                    }
                }
            }
        }
        eprintln!("R={radius}: {lit} pixels of the planet, the largest change {worst}");
        assert!(lit > 20_000, "R={radius}: the planet is not where it was");
        assert!(worst <= 14, "R={radius}: an edge jumped by {worst} levels");
    }
}

/// A picture of a painted destination, and the class every ray ended with.
struct Shot {
    rgba: Vec<u8>,
    classes: Vec<TerminationClass>,
}

/// What a camera at rest at `position` sees looking along `forward` (level),
/// lengths in throat radii.
fn shot(
    r: &Renderer,
    w: Wormhole,
    destination: render::Destination,
    position: [f64; 3],
    forward: [f64; 2],
    tan_half_fov: f64,
    (width, height): (u32, u32),
) -> Shot {
    let position = position.map(|c| c * w.throat_radius);
    let radius = metric::spatial_norm(&[0.0, position[0], position[1], position[2]]);
    let n = position.map(|c| c / radius);
    // At rest in the wormhole's chart lengths across are R/r as long.
    let across = radius / w.circumference_radius(radius - w.throat_radius);
    let in_chart = |d: [f64; 3]| {
        let v: f64 = (0..3).map(|i| n[i] * d[i]).sum();
        let at = |i: usize| v * n[i] + (d[i] - v * n[i]) * across;
        [0.0, at(0), at(1), at(2)]
    };
    let job = GpuJob {
        metric: Analytic::Wormhole(w),
        camera: CameraRays {
            position: [0.0, position[0], position[1], position[2]],
            u: [1.0, 0.0, 0.0, 0.0],
            forward: in_chart([forward[0], forward[1], 0.0]),
            right: in_chart([forward[1], -forward[0], 0.0]),
            up: in_chart([0.0, 0.0, 1.0]),
            tan_half_fov,
            aspect: f64::from(width) / f64::from(height),
            width,
            height,
        },
        r_sky: (1000.0 * w.throat_radius).max(2.0 * radius),
        sky: render::Sky::Stars,
        desert: None,
        voyage: None,
        disk: None,
        lattice: None,
        destination,
        beacon: None,
        capture_delta: 0.01,
        length_unit: w.throat_radius,
        revision: [7; 32],
        settings: GpuSettings::default(),
    };
    let mut classes = vec![TerminationClass::Active; (width * height) as usize];
    let options = SessionOptions {
        read_back_rays: true,
        ..Default::default()
    };
    let frame = r
        .render(&job, options, |batch| {
            for (i, ray) in batch.rays.into_iter().enumerate() {
                classes[batch.offset as usize + i] = ray.class().expect("a known class");
            }
        })
        .expect("render");
    Shot {
        rgba: frame.rgba,
        classes,
    }
}

fn film_wormhole(half_length: f64, side: WormholeSide) -> Wormhole {
    Wormhole {
        throat_radius: 1.0,
        shape: WormholeShape::Interstellar {
            half_length,
            lensing_mass: 0.2 / metric::LENSING_WIDTH_OVER_M,
        },
        side,
    }
}

/// Looking sideways in the tunnel, the middle column of a picture an odd
/// number of pixels wide has no radial speed at all: such a ray would circle
/// in the tunnel for ever, and once painted a magenta line. Every ray leaves,
/// half of them for each universe, also from a long tunnel with the pixels of
/// a picture 25,000 pixels high. (A much narrower mouth than this one, 0.05
/// throat radii wide, still loses some in so fine a picture.)
#[test]
fn a_sideways_look_in_the_tunnel_loses_no_ray() {
    let Some(r) = renderer() else { return };
    for (half_length, position, tan_half_fov) in [
        (0.01, 1.0, 0.767),
        (3.0, 1.0, 0.767),
        (3.0, 2.5, 0.767),
        (3.0, 2.5, 0.004),
        (10.0, 1.0, 0.004),
    ] {
        let shot = shot(
            r,
            film_wormhole(half_length, WormholeSide::Near),
            render::Destination::DeepSky,
            [position, 0.0, 0.0],
            [0.0, 1.0],
            tan_half_fov,
            (241, 135),
        );
        let count = |class| shot.classes.iter().filter(|c| **c == class).count();
        let (near, far) = (
            count(TerminationClass::Sky),
            count(TerminationClass::FarSky),
        );
        eprintln!("a = {half_length}, R = {position}: {near} near, {far} far");
        assert_eq!(near + far, shot.classes.len(), "a ray was lost");
        assert!(near.abs_diff(far) <= 135, "{near} near, {far} far");
    }
}

/// The gas giant hides the wormhole behind it, with the near universe in its
/// mouth: seen from the giant's night side, the mouth's pixels are dark.
#[test]
fn the_gas_giant_hides_the_mouth_behind_it() {
    let Some(r) = renderer() else { return };
    let light = |destination| {
        let shot = shot(
            r,
            film_wormhole(0.01, WormholeSide::Far),
            destination,
            [0.0, 40.0, 0.0],
            [0.0, -1.0],
            0.06,
            (161, 91),
        );
        let mouth: Vec<_> = (0..shot.classes.len())
            .filter(|i| shot.classes[*i] == TerminationClass::Sky)
            .map(|i| f64::from(shot.rgba[4 * i]) + f64::from(shot.rgba[4 * i + 2]))
            .collect();
        assert!(mouth.len() > 300, "{} pixels of the mouth", mouth.len());
        mouth.iter().sum::<f64>() / mouth.len() as f64
    };
    let (open, hidden) = (
        light(render::Destination::DeepSky),
        light(render::Destination::GasGiant),
    );
    eprintln!("the mouth's light {open:.1}, behind the giant {hidden:.1}");
    assert!(hidden < 0.5 * open, "{hidden} of {open} comes through");
}

/// It hides the right part of it: from where the giant's edge runs across
/// the mouth, the straight line to each pixel's place there tells which.
#[test]
fn the_gas_giants_edge_runs_across_the_mouth_where_it_should() {
    let Some(r) = renderer() else { return };
    let w = film_wormhole(0.01, WormholeSide::Far);
    let (centre, radius) = (
        metric::destination::GAS_GIANT_AT,
        metric::destination::GAS_GIANT_RADIUS,
    );
    let (tan_half_fov, width, height) = (0.06, 161_u32, 91_u32);
    // Level lines through the mouth that touch the giant, on either side.
    let level = centre[0].hypot(centre[1]);
    let towards = centre[0].atan2(centre[1]);
    let off = ((radius * radius - centre[2] * centre[2]).sqrt() / level).asin();
    for angle in [towards - off, towards + off] {
        let away = [angle.sin(), angle.cos()];
        let position = [40.0 * away[0], 40.0 * away[1], 0.0];
        let forward = [-away[0], -away[1]];
        let picture = |destination| {
            shot(
                r,
                w,
                destination,
                position,
                forward,
                tan_half_fov,
                (width, height),
            )
        };
        let (open, giant) = (
            picture(render::Destination::DeepSky),
            picture(render::Destination::GasGiant),
        );
        let camera = position.map(|c| c * w.circumference_radius(39.0) / 40.0);
        let (mut hidden, mut missing, mut free, mut covered) = (0, 0, 0, 0);
        for (i, class) in giant.classes.iter().enumerate() {
            if *class != TerminationClass::Sky {
                continue;
            }
            let (px, py) = (i as u32 % width, i as u32 / width);
            let ndc = |p: u32, n: u32| 2.0 * (f64::from(p) + 0.5) / f64::from(n) - 1.0;
            let a = ndc(px, width) * tan_half_fov * f64::from(width) / f64::from(height);
            let b = -ndc(py, height) * tan_half_fov;
            let d = [forward[0] + a * forward[1], forward[1] - a * forward[0], b];
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let to: [f64; 3] = std::array::from_fn(|i| centre[i] - camera[i]);
            let along: f64 = (0..3).map(|i| to[i] * d[i] / n).sum();
            let miss = (to.iter().map(|c| c * c).sum::<f64>() - along * along).sqrt() / radius;
            let light =
                |shot: &Shot| -> i32 { (0..3).map(|c| i32::from(shot.rgba[4 * i + c])).sum() };
            let by_the_giant = light(&giant) - light(&open);
            if miss < 0.985 {
                hidden += 1;
                missing += usize::from(by_the_giant < 100);
            } else if miss > 1.015 {
                // Its atmosphere's glow, fainter than the giant, is there.
                free += 1;
                covered += usize::from(by_the_giant > 250);
            }
        }
        eprintln!("{hidden} hidden but {missing}; {free} free but {covered}");
        assert!(hidden > 150 && free > 150, "{hidden} hidden, {free} free");
        assert!(
            missing <= hidden / 10 && covered <= free / 10,
            "{missing} of {hidden} without the giant, {covered} of {free} with it"
        );
    }
}

/// Lengths have no scale of their own: a wormhole a thousand times as large
/// shows the same picture, the gas giant in its mouth included.
#[test]
fn a_larger_wormhole_shows_the_same_picture() {
    let Some(r) = renderer() else { return };
    let picture = |scale: f64| {
        let w = Wormhole {
            throat_radius: scale,
            shape: WormholeShape::Interstellar {
                half_length: 0.01 * scale,
                lensing_mass: 0.14 * scale,
            },
            side: WormholeSide::Near,
        };
        shot(
            r,
            w,
            render::Destination::GasGiant,
            [3.0, 0.0, 0.0],
            [-1.0, 0.0],
            0.767,
            (240, 135),
        )
        .rgba
    };
    let (one, thousand) = (picture(1.0), picture(1e3));
    let differ = (0..one.len() / 4)
        .filter(|i| (0..3).any(|c| one[4 * i + c].abs_diff(thousand[4 * i + c]) > 24))
        .count();
    eprintln!("{differ} of {} pixels differ", one.len() / 4);
    assert!(differ * 50 < one.len() / 4, "{differ} pixels differ");
}

/// A ray that sets out away from the mouth has none of the tunnel's winding,
/// whichever its impact parameter: looking ahead from just past a long tunnel,
/// the stars are as many inside the circle b = ρ as outside. The tunnel's
/// blur once put them all out inside it, up to an edge that wandered through
/// the picture as the camera flew.
#[test]
fn no_edge_of_the_blur_lies_in_the_sky_ahead() {
    let Some(r) = renderer() else { return };
    let w = film_wormhole(2.0, WormholeSide::Far);
    let radius = 3.4;
    let circle = (1.0 / w.circumference_radius(radius - 1.0)).asin();
    let (width, height) = (961u32, 541u32);
    let tan = 60.0_f64.to_radians().tan();
    let shot = shot(
        r,
        w,
        render::Destination::DeepSky,
        [-radius, 0.0, 0.0],
        [-1.0, 0.0],
        tan,
        (width, height),
    );
    let pixel = 2.0 * tan / f64::from(height);
    // Pixels brighter than the dark sky, per pixel, in a ring of 7° beside
    // the circle.
    let stars = |from: f64, to: f64| {
        let (mut lit, mut all) = (0, 0);
        for y in 0..height {
            for x in 0..width {
                let a = (f64::from(x) + 0.5 - 0.5 * f64::from(width)) * pixel;
                let b = (f64::from(y) + 0.5 - 0.5 * f64::from(height)) * pixel;
                let off = a.hypot(b).atan() - circle;
                if (from..to).contains(&off) {
                    all += 1;
                    lit += usize::from(shot.rgba[4 * (y * width + x) as usize + 1] > 40);
                }
            }
        }
        f64::from(u32::try_from(lit).unwrap()) / f64::from(all)
    };
    let seven = 7.0_f64.to_radians();
    let (inside, outside) = (stars(-seven, 0.0), stars(0.0, seven));
    eprintln!(
        "circle at {:.1}°: stars on {:.2} % inside, {:.2} % outside",
        circle.to_degrees(),
        100.0 * inside,
        100.0 * outside
    );
    assert!(
        inside > 0.4 * outside && outside > 0.4 * inside,
        "{inside} against {outside}"
    );
}

/// So far from the black hole that its pull rounds to nothing in f32, the
/// hand-over of the camera's rays to its space divides nothing by nothing: no
/// ray is lost.
#[test]
fn a_camera_far_beyond_the_black_hole_loses_no_ray() {
    let Some(r) = renderer() else { return };
    let shot = shot(
        r,
        film_wormhole(0.01, WormholeSide::Far),
        render::Destination::BlackHole,
        [-1e8, 0.0, 0.0],
        [-1.0, 0.0],
        0.767,
        (32, 18),
    );
    let lost = |c: &&TerminationClass| **c != TerminationClass::FarSky;
    assert_eq!(shot.classes.iter().find(lost), None);
}

/// Where a ray of impact parameter `b` that reaches a camera at rest at
/// `camera` (l, unit mass) now has been: (time, l, angle from the camera),
/// followed back by Runge-Kutta steps of its own equations, none of them the
/// renderer's.
fn way_back(hole: &metric::BlackBounce, camera: f64, b: f64) -> Vec<[f64; 3]> {
    let radius = |l: f64| hole.throat.hypot(l);
    let rate = |y: [f64; 4]| {
        let (r, f) = (radius(y[1]), hole.lapse_squared(y[1]));
        // Schwarzschild's time, or Kerr and Schild's, in which light goes
        // out at speed 1.
        let p = if hole.has_horizon() { -2.0 / r } else { 0.0 };
        [
            (p * y[3] - 1.0) / f,
            y[3],
            b / (r * r),
            b * b * y[1] * (r - 3.0) / r.powi(5),
        ]
    };
    let f = hole.lapse_squared(camera);
    let mut y = [
        0.0,
        camera,
        0.0,
        -(1.0 - f * (b / radius(camera)).powi(2)).sqrt(),
    ];
    let mut way = vec![[y[0], y[1], y[2]]];
    let h = 0.002;
    while y[1] > hole.horizon().unwrap_or(-15.0) + 1e-3 && y[1] < 15.0 && y[0] > -200.0 {
        let step = |a: [f64; 4], k: [f64; 4], s: f64| std::array::from_fn(|i| a[i] + s * k[i]);
        let k1 = rate(y);
        let k2 = rate(step(y, k1, 0.5 * h));
        let k3 = rate(step(y, k2, 0.5 * h));
        let k4 = rate(step(y, k3, h));
        y = std::array::from_fn(|i| y[i] + h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
        way.push([y[0], y[1], y[2]]);
    }
    way
}

/// Light caged between the light rings can still come from the lamp: a camera
/// in the throat that looks along it sees the lamp fall by, one radian round.
#[test]
fn the_lamp_is_seen_round_the_throat() {
    let Some(r) = renderer() else { return };
    let throat = 2.5_f64;
    let w = Wormhole {
        throat_radius: throat,
        shape: bounce(1.0),
        side: WormholeSide::Near,
    };
    let oracle = Job::new(
        Analytic::Wormhole(w),
        Camera {
            position: [0.0, throat, 0.0, 0.0],
            forward: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 40.0,
            width: 101,
            height: 101,
        },
        Settings::default(),
        [7; 32],
    )
    .expect("valid job");
    let t = oracle.camera_tetrad();
    // It falls through the throat a time after its drop at l = 0.6; light
    // along the throat takes a/√f a radian.
    let hole = w.black_bounce().expect("a black bounce");
    let (events, _) = metric::beacon::beacon_events(&hole, 0.6, 20.0);
    let falls = events.iter().find(|e| e.l <= 0.0).expect("it falls").t;
    let time = falls + throat / hole.lapse_squared(0.0).sqrt();
    let picture = |beacon| {
        let job = GpuJob {
            metric: *oracle.metric(),
            camera: CameraRays {
                position: t.position,
                u: t.u,
                forward: t.forward,
                right: t.right,
                up: t.up,
                tan_half_fov: t.tan_half_fov,
                aspect: t.aspect,
                width: 101,
                height: 101,
            },
            r_sky: 1000.0,
            sky: render::Sky::Stars,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon,
            capture_delta: 0.01,
            length_unit: 1.0,
            revision: [7; 32],
            settings: GpuSettings::default(),
        };
        r.render(&job, SessionOptions::default(), |_| {})
            .expect("render")
            .rgba
    };
    let centre = 4 * (50 * 101 + 50);
    let at = |rgba: &[u8]| rgba[centre..centre + 3].to_vec();
    let from = [
        (throat + 0.6) * 1f64.cos(),
        (throat + 0.6) * 1f64.sin(),
        0.0,
    ];
    assert_eq!(at(&picture(None)), [0, 0, 0], "caged light is black");
    let lit = at(&picture(Some(render::Beacon { from, time })));
    assert!(lit[0] > 60, "the lamp is not seen: {lit:?}");
}

/// The falling lamp is seen where the light it sent out arrives from: the ray
/// that meets it, found by trying rays and comparing times, points at the
/// centre of the glow; and nothing is seen before the first light arrives. On
/// its way back it flies almost as fast as that light, and the picture is
/// still one round glow, without a stray pixel.
#[test]
fn the_falling_lamp_is_where_its_light_comes_from() {
    let Some(r) = renderer() else { return };
    let (width, height, tan_half_fov) = (480u32, 270u32, 0.35);
    let lean = 0.2_f64;
    for (throat, time) in [
        (1.0, 1.0),
        (1.0, 8.0),
        (1.0, 20.0),
        (2.5, 8.0),
        (2.5, 30.0),
        (2.5, 44.0),
        // Seen on its way back: beyond the throat, in it, and on our side.
        (2.5, 75.6),
        (2.5, 77.7),
        (2.5, 80.6),
        (3.5, 40.0),
    ] {
        let hole = metric::BlackBounce {
            throat,
            mass: 1.0,
            orientation: KerrSchildOrientation::Outgoing,
        };
        let (camera, from) = (9.0, 7.5);
        let w = Wormhole {
            throat_radius: throat,
            shape: bounce(1.0),
            side: WormholeSide::Near,
        };
        let oracle = Job::new(
            Analytic::Wormhole(w),
            Camera {
                position: [0.0, throat + camera, 0.0, 0.0],
                forward: [-1.0, 0.0, 0.0],
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 2.0 * f64::atan(tan_half_fov).to_degrees(),
                width,
                height,
            },
            Settings::default(),
            [7; 32],
        )
        .expect("valid job");
        let t = oracle.camera_tetrad();
        let drop = throat + from;
        let job = |beacon| GpuJob {
            metric: *oracle.metric(),
            camera: CameraRays {
                position: t.position,
                u: t.u,
                forward: t.forward,
                right: t.right,
                up: t.up,
                tan_half_fov: t.tan_half_fov,
                aspect: t.aspect,
                width,
                height,
            },
            r_sky: 1000.0,
            sky: render::Sky::Stars,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon,
            capture_delta: 0.01,
            length_unit: 1.0,
            revision: [7; 32],
            settings: GpuSettings::default(),
        };
        let picture = |beacon| {
            r.render(&job(beacon), SessionOptions::default(), |_| {})
                .expect("render")
                .rgba
        };
        let dark = picture(None);
        let lit = picture(Some(render::Beacon {
            from: [drop * lean.cos(), drop * lean.sin(), 0.0],
            time,
        }));
        // The glow's centre, in pixels from the picture's. The shader lays the
        // glow over the sky as 1 - (1 - sky) e^-glow; undone here, or the
        // painted sky behind the lamp would pull the centre to its dark parts.
        let linear = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let glow: Vec<f64> = lit
            .chunks(4)
            .zip(dark.chunks(4))
            .map(|(l, d)| -> f64 {
                (0..3)
                    .map(|c| ((1.0 - linear(d[c])) / (1.0 - linear(l[c])).max(0.01)).ln())
                    .sum()
            })
            .collect();
        // Its middle within some columns: that of the pixels at least half as
        // bright as the brightest there. Right of the picture's middle the
        // window's rim is left out: there lie the images by light that went
        // round once more, thinner than a pixel.
        let rim = width / 2 + 165;
        let middle = |columns: std::ops::Range<u32>| {
            let side = |i: usize| columns.contains(&(i as u32 % width));
            let most = (0..glow.len())
                .filter(|&i| side(i))
                .map(|i| glow[i])
                .fold(0.0, f64::max);
            let mut sums = [0.0_f64; 3];
            for i in (0..glow.len()).filter(|&i| side(i) && glow[i] > 0.5 * most) {
                let (x, y) = (i as u32 % width, i as u32 / width);
                sums[0] += 1.0;
                sums[1] += f64::from(x) + 0.5 - 0.5 * f64::from(width);
                sums[2] += f64::from(y) + 0.5 - 0.5 * f64::from(height);
            }
            (most, sums[1] / sums[0], sums[2] / sums[0])
        };
        // How far the ray of impact parameter b passes the lamp by, in angle.
        let (events, _) = metric::beacon::beacon_events(&hole, from, time);
        let lamp = |t: f64| {
            let next = events
                .partition_point(|e| e.t < t)
                .clamp(1, events.len() - 1);
            let (a, b) = (events[next - 1], events[next]);
            a.l + (t - a.t) / (b.t - a.t) * (b.l - a.l)
        };
        // Light comes to it straight, past the angle `lean`, or the other way
        // round the throat, past 2 pi - lean.
        let miss = |b: f64, angle: f64| {
            way_back(&hole, camera, b)
                .into_iter()
                .take_while(|p| p[0] > -time)
                .find(|p| p[1] <= lamp(time + p[0]))
                .map(|p| p[2] - angle)
        };
        if miss(0.0, lean).is_none() {
            assert_eq!(time, 1.0, "a = {throat}: no light by {time}");
            assert!(
                glow.iter().all(|&g| g == 0.0),
                "a = {throat}: seen before its light arrives"
            );
            continue;
        }
        let least = 0.3 * middle(width / 2..rim).0;
        let bright = |x: u32, y: u32| glow[(y * width + x) as usize] > least;
        let strays = (1..height - 1)
            .flat_map(|y| (width / 2..rim).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let near = (y - 1..=y + 1).flat_map(|j| (x - 1..=x + 1).map(move |i| (i, j)));
                bright(x, y) && near.filter(|&(i, j)| bright(i, j)).count() < 4
            })
            .count();
        assert_eq!(strays, 0, "a = {throat}, t = {time}: stray pixels");
        let mut seen = 0;
        for (right, angle) in [(true, lean), (false, std::f64::consts::TAU - lean)] {
            let half = if right { width / 2..rim } else { 0..width / 2 };
            if middle(half.clone()).0 < 0.2 {
                continue;
            }
            let (mut lo, mut hi) = (0.0, 7.0);
            for _ in 0..30 {
                let mid = 0.5 * (lo + hi);
                if miss(mid, angle).is_none_or(|m| m > 0.0) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let sine = lo * hole.lapse_squared(camera).sqrt() / throat.hypot(camera);
            let want = sine / (1.0 - sine * sine).sqrt() / tan_half_fov * 0.5 * f64::from(height);
            // Left of the middle more than one image can be seen at once, one
            // for every time round the hole: only the one meant here counts.
            let (most, x, y) = middle(if right {
                half
            } else {
                let near = (0.5 * f64::from(width) - want) as u32;
                near.saturating_sub(12)..near + 12
            });
            assert!(most > 0.1, "a = {throat}, t = {time}: no glow near {want}");
            eprintln!(
                "a = {throat}, t = {time}: seen at ({x:.2}, {y:.2}) px, its light from {want:.2}"
            );
            // The light that went round is squeezed towards the window's
            // edge, so the middle of that image is not the lamp's.
            let off = if right { 1.0 } else { 2.0 };
            assert!(
                (x.abs() - want).abs() < off && y.abs() < 0.5,
                "a = {throat}, t = {time}"
            );
            seen += 1;
        }
        assert!(seen > 0, "a = {throat}, t = {time}: not seen");
    }
}
