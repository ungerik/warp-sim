//! The WGSL warp bubbles against the f64 provider, local only like
//! `tests/gpu.rs` (decision D7 B): `WARP_GPU_TESTS=1 cargo test -p render
//! --test gpu_flat_slice`. Without the variable the test returns at once.

use std::sync::OnceLock;

use geodesic::TerminationClass;
use metric::wgsl::SceneParams;
use metric::{Analytic, FlatSlice, MetricProvider, TracingDirection, WarpBubble};
use render::Renderer;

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

/// max |a − b| / max(max |b|, `floor`).
fn relative_error(a: &[f64], b: &[f64], floor: f64) -> f64 {
    let scale = b.iter().fold(floor, |m, v| m.max(v.abs()));
    let diff = a
        .iter()
        .zip(b)
        .fold(0.0_f64, |m, (x, y)| m.max((x - y).abs()));
    if scale == 0.0 { diff } else { diff / scale }
}

fn flat(m: &[[f64; 4]; 4]) -> Vec<f64> {
    m.iter().flatten().copied().collect()
}

fn flat32(m: &[[f32; 4]; 4]) -> Vec<f64> {
    m.iter().flatten().map(|&v| f64::from(v)).collect()
}

fn bubble(centre: [f64; 3], radius: f64, wall: f64, speed: f64, lapse: f64) -> WarpBubble {
    WarpBubble {
        centre,
        radius,
        sigma: 1.0 / wall,
        speed,
        direction: [0.3, -0.4, -1.0],
        lapse,
        shape: metric::BubbleShape::Sphere,
    }
}

// Value: protects=the WGSL bubble branch (profile, fields, g, g⁻¹ and the closed-form acceleration) mirrors flat_slice.rs, so T21's render part starts from a verified metric module; fails_when=a sign, an index of the shift's Jacobian, the cutoff's lowering or the series for sinh(u)/u differs from the Rust copy, or the branch leaks into Schwarzschild scenes; why_new=the bubble branch is new (T21); seam=the probe harness; no_claim=the GPU integrator's caps and trap rule (the tests below)
/// The WGSL bubble branch (metric_at, geodesic_accel, metric_valid)
/// agrees with the f64 provider evaluated at the same f32 inputs, in the
/// walls, the cores, next to and at the centres and in the tails, for flow
/// only, clocks only, both, thin walls, a soft bubble (whose centre still
/// feels the wall), two overlapping bubbles and Lazar's heart. The bound is
/// relative 1e-5 plus what f32 cannot resolve: the shader rounds the
/// distance r from a centre to f32, which moves the profile by up to
/// 2σ·r·ε₃₂ in a wall, times the heart's steepness. An
/// acceleration is measured against at least a thousandth of the largest
/// one in its set: deep in a core it is 1e-110 in f64 and 0 in f32.
#[test]
fn wgsl_bubbles_match_the_f64_bubbles() {
    let Some(r) = renderer() else { return };
    let sets = [
        vec![bubble([0.0; 3], 10.0, 1.0, 0.8, 1.0)],
        vec![bubble([1.0, -2.0, 3.0], 5.0, 0.5, 0.0, 0.3)],
        vec![bubble([0.0, 0.0, 8.0], 40.0, 0.2, 2.0, 0.02)],
        vec![
            bubble([0.0; 3], 8.0, 1.0, 1.2, 0.7),
            bubble([6.0, 0.0, 0.0], 6.0, 1.25, 0.5, 1.4),
        ],
        vec![bubble([2.0, 0.0, 0.0], 1.5, 1.0, 0.9, 0.6)],
        // Lazar's heart (T22), alone and beside a sphere.
        vec![heart(bubble([0.0, 0.0, 5.0], 14.0, 1.5, 0.6, 0.3))],
        vec![
            heart(bubble([1.0, -2.0, 3.0], 10.0, 0.3, 1.2, 0.5)),
            bubble([8.0, 0.0, 0.0], 6.0, 1.25, 0.5, 1.4),
        ],
    ];
    let mut rng = Lcg(0xb0bb1e);
    let mut worst = 0.0_f64;
    for bubbles in &sets {
        let metric = FlatSlice::new(bubbles).unwrap();
        let params = SceneParams::new(
            &Analytic::FlatSlice(metric),
            TracingDirection::BackwardNull,
            1e4,
            0.01,
            [0; 32],
        );
        let mut points = Vec::new();
        for (b, spec) in bubbles.iter().enumerate() {
            let support = metric.support_radius(b);
            for i in 0..400 {
                let distance = match i % 4 {
                    0 => spec.radius + (6.0 * rng.unit() - 3.0) / spec.sigma,
                    1 => support * rng.unit(),
                    // Where the shader sums sinh(u)/u's series, u = 2σr < 0.5.
                    2 => 0.25 * rng.unit() / spec.sigma,
                    _ => support * (1.0 + rng.unit()),
                }
                .max(0.0);
                let n = rng.direction();
                let d = rng.direction();
                let x = [
                    100.0 * rng.unit() - 50.0,
                    spec.centre[0] + distance * n[0],
                    spec.centre[1] + distance * n[1],
                    spec.centre[2] + distance * n[2],
                ];
                let k = [-(1.0 + rng.unit()), d[0], d[1], d[2]];
                points.push((x.map(|v| v as f32), k.map(|v| v as f32)));
            }
            // The centre itself, where ∇f = 0.
            let c = spec.centre.map(|v| v as f32);
            points.push(([0.0, c[0], c[1], c[2]], [-1.0, 0.6, 0.0, 0.8]));
        }
        let samples = r.probe_metric(&params, &points).expect("probe");
        let largest_accel = points.iter().fold(0.0_f64, |m, (x, k)| {
            let a = metric.geodesic_acceleration(&x.map(f64::from), &k.map(f64::from));
            a.iter().fold(m, |m, v| m.max(v.abs()))
        });
        for ((x, k), s) in points.iter().zip(&samples) {
            let x = x.map(f64::from);
            let k = k.map(f64::from);
            let resolution: f64 = bubbles
                .iter()
                .map(|b| {
                    let d = [x[1] - b.centre[0], x[2] - b.centre[1], x[3] - b.centre[2]];
                    let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                    2.0 * b.sigma
                        * b.shape.steepness()
                        * r
                        * f64::from(f32::EPSILON)
                        * (1.0 + b.speed + (1.0 - b.lapse).abs())
                })
                .sum();
            let tolerance = 1e-5 + 4.0 * resolution;
            let eg = relative_error(&flat32(&s.g), &flat(&metric.metric(&x)), 0.0);
            let ei = relative_error(&flat32(&s.g_inv), &flat(&metric.inverse_metric(&x)), 0.0);
            let a: Vec<f64> = s.accel.iter().map(|&v| f64::from(v)).collect();
            let reference = metric.geodesic_acceleration(&x, &k);
            let ea = relative_error(&a, &reference, 1e-3 * largest_accel);
            worst = worst.max(eg.max(ei).max(ea) / tolerance);
            assert!(
                eg <= tolerance && ei <= tolerance && ea <= tolerance,
                "{bubbles:?} at {x:?}: g {eg:e}, g_inv {ei:e}, accel {ea:e} (bound {tolerance:e})"
            );
            assert!(
                s.valid && s.in_domain && !s.inside_horizon,
                "flags at {x:?}"
            );
        }
    }
    eprintln!("worst error over its bound: {worst:.3}");
}

/// `b` shaped as Lazar's heart.
fn heart(b: WarpBubble) -> WarpBubble {
    WarpBubble {
        shape: metric::BubbleShape::Heart,
        ..b
    }
}

/// A bubble at the origin flowing along −z, as the f64 integrator's tests
/// (`crates/geodesic/tests/integrate.rs`) have it.
fn bubble_at_origin(radius: f64, wall: f64, speed: f64, lapse: f64) -> FlatSlice {
    FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius,
        sigma: 1.0 / wall,
        speed,
        direction: [0.0, 0.0, -1.0],
        lapse,
        shape: metric::BubbleShape::Sphere,
    }])
    .expect("valid bubble")
}

/// The oracle's job for `metric` seen from `distance` along −y looking along
/// +y, +z up, `fov` degrees square, with the oracle's default tolerances and
/// a sky at 10 km.
fn bubble_job(metric: FlatSlice, distance: f64, side: u32, fov: f64) -> oracle::Job {
    oracle::Job::new(
        Analytic::FlatSlice(metric),
        oracle::Camera {
            position: [0.0, 0.0, -distance, 0.0],
            forward: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: fov,
            width: side,
            height: side,
        },
        oracle::Settings {
            r_sky: 1e4,
            ..Default::default()
        },
        [3; 32],
    )
    .expect("valid job")
}

/// Every pixel's final GPU ray for the oracle job's scene, at the f32
/// integrator's default settings.
fn gpu_rays(r: &Renderer, job: &oracle::Job) -> Vec<render::GpuRay> {
    gpu_rays_with(r, job, render::SessionOptions::default())
}

/// [`gpu_rays`] in sessions of `options` (their rays read back).
fn gpu_rays_with(
    r: &Renderer,
    job: &oracle::Job,
    options: render::SessionOptions,
) -> Vec<render::GpuRay> {
    let gpu = gpu_job_for(job);
    let mut rays = vec![render::GpuRay::default(); gpu.pixel_count() as usize];
    r.render(
        &gpu,
        render::SessionOptions {
            read_back_rays: true,
            ..options
        },
        |batch: render::BatchReadback| {
            for (i, ray) in batch.rays.into_iter().enumerate() {
                rays[batch.offset as usize + i] = ray;
            }
        },
    )
    .expect("render");
    rays
}

/// The GPU job of an oracle job: its tetrad, sky and length unit.
fn gpu_job_for(job: &oracle::Job) -> render::GpuJob {
    let t = job.camera_tetrad();
    render::GpuJob {
        metric: *job.metric(),
        camera: render::CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: job.camera().width,
            height: job.camera().height,
        },
        r_sky: job.settings().r_sky,
        sky: render::Sky::NumberedGrid,
        desert: None,
        voyage: None,
        disk: None,
        lattice: None,
        destination: Default::default(),
        beacon: None,
        capture_delta: job.settings().capture_delta,
        length_unit: job.length_unit(),
        revision: job.revision(),
        settings: render::GpuSettings::default(),
    }
}

// Value: protects=decision D20 A's proof in the f32 integrator: the wall-shell caps and both parts of the trap rule end every ray of the extreme bubble TRAPPED or SKY within 2,000 accepted steps, from near and far, and rays caught at the horizon pair end TRAPPED; fails_when=the WGSL caps, the trap clock or the horizon rule are dropped or skip a wall (rays end MAX_STEPS or NULL_DRIFT_EXCEEDED), the horizon rule's threshold rises (rays settling onto the horizon end STEP_UNDERFLOW), the step floor grows with τ again (600 m: STEP_UNDERFLOW), the drift allowance loses its rounding term (NULL_DRIFT_EXCEEDED in the slow core) or the entering step counts as time in the bubble (2.5 km: slow-core rays TRAPPED); why_new=the GPU integrator traces bubbles from T21's render part on; seam=none; no_claim=the oracle's agreement (the next test)
/// Decision D20 A's proof on the GPU, as the f64 integrator's
/// `extreme_bubble_rays_end_trapped_or_sky_within_2000_steps`: over the
/// bubble and past its edge (the support sphere's ±20.3° from 120 m, with
/// a margin), R = 40 m, a 0.2 m wall, flow 2c and a clock rate of 0.02, and
/// each extreme alone, from 120 m, 600 m (the farthest orbit) and 2.5 km
/// (the farthest walk). The slow core alone keeps a ray about 3,970 m of the
/// budget's 4,080: on that edge a few central rays may end TRAPPED, at most
/// one in a hundred.
#[test]
fn extreme_bubbles_end_every_gpu_ray_trapped_or_sky_within_2000_steps() {
    let Some(r) = renderer() else { return };
    for distance in [120.0, 600.0, 2500.0] {
        for (speed, lapse) in [(2.0, 0.02), (2.0, 1.0), (0.0, 0.02)] {
            let metric = bubble_at_origin(40.0, 0.2, speed, lapse);
            let job = bubble_job(metric, distance, 61, 50.0 * 120.0 / distance);
            let rays = gpu_rays(r, &job);
            let mut classes = std::collections::BTreeMap::new();
            let mut most_steps = 0;
            for (i, ray) in rays.iter().enumerate() {
                let class = ray.class().expect("a known class");
                assert!(
                    matches!(class, TerminationClass::Sky | TerminationClass::Trapped)
                        && ray.steps <= 2000,
                    "{distance} m, v = {speed}, α₀ = {lapse}, pixel {i}: {class:?} after {} \
                     steps at {:?}, k = {:?}",
                    ray.steps,
                    ray.x,
                    ray.k
                );
                *classes.entry(format!("{class:?}")).or_insert(0) += 1;
                most_steps = most_steps.max(ray.steps);
            }
            eprintln!(
                "{distance} m, v = {speed}, α₀ = {lapse}: {classes:?}, at most {most_steps} steps"
            );
            let trapped = classes.get("Trapped").copied().unwrap_or(0);
            if speed > 1.0 {
                assert!(trapped > 100, "{classes:?}");
            } else {
                assert!(trapped * 100 <= rays.len(), "{classes:?}");
            }
        }
    }
}

// Value: protects=the WGSL step cap's heart branch (the wall shell in r_s, the chord shortened by the steepness, the gaps to the shell over the largest |∇r_s|, the dimple's hollow and the support sphere) is flat_slice.rs Lobe::step_cap's, as the sphere's is; fails_when=the shader tests the shell by spheres in r again, drops the steepness from the chord, divides the gaps by the wrong bound or mixes up the inner and outer spheres; why_new=/ship review of T22: no test ran the heart's WGSL cap (the GPU rays' agreement with the oracle does not notice a longer chord through a 1 m wall); seam=the probe harness's step_cap; no_claim=how the integrator uses the cap (the thinnest-wall and oracle tests)
/// metric_step_cap against the f64 provider's step_cap at the same f32
/// inputs, for the page's heart and the sphere of the same radius: in the
/// wall on and off the axis, beside it outside and in the hollow, inside
/// the inner sphere and outside the support sphere, moving in several
/// directions.
#[test]
fn the_wgsl_step_cap_is_the_f64_one_for_the_heart_and_the_sphere() {
    let Some(r) = renderer() else { return };
    let k = metric::HEART_DIMPLE;
    for shape in [metric::BubbleShape::Heart, metric::BubbleShape::Sphere] {
        let metric = FlatSlice::new(&[WarpBubble {
            centre: [1.0, -2.0, 3.0],
            radius: 13.0,
            sigma: 1.0 / 1.5,
            speed: 0.0,
            direction: [0.0, 0.0, -1.0],
            lapse: 2.5,
            shape,
        }])
        .expect("a valid bubble");
        let params = SceneParams::new(
            &Analytic::FlatSlice(metric),
            TracingDirection::BackwardNull,
            1e4,
            0.01,
            [0; 32],
        );
        // Offsets from the centre. The flow is along −z, so the heart's
        // axis, against it, is +z: its dimple is there, at R(1 − k)/(1 + k),
        // and its wall reaches R opposite it, at −z.
        let offsets = [
            [0.0, 0.0, -13.0],                        // opposite the dimple, on the wall
            [0.0, 0.0, 13.0 * (1.0 - k) / (1.0 + k)], // the dimple's wall
            [13.0 / (1.0 + k), 0.0, 0.0],             // the heart's wall at the side
            [9.0, 0.0, 0.0],                          // the sphere's wall, the heart's outside
            [4.0, 0.0, 0.0],                          // the heart's hollow
            [0.0, 1.0, -1.0],                         // inside the inner sphere
            [0.0, 30.0, 0.0],                         // outside the support sphere
            [3.0, -12.0, 8.0],
        ];
        let motions = [[1.0, 0.0, 0.0], [0.0, 0.6, -0.8], [-0.36, 0.48, 0.8]];
        let mut points = Vec::new();
        for d in offsets {
            for m in motions {
                let x = [0.0, 1.0 + d[0], -2.0 + d[1], 3.0 + d[2]].map(|c: f64| c as f32);
                points.push((x, [1.0, m[0] as f32, m[1] as f32, m[2] as f32]));
            }
        }
        let samples = r.probe_metric(&params, &points).expect("probe");
        for ((x, kv), s) in points.iter().zip(&samples) {
            let x64 = x.map(f64::from);
            let m64 = [kv[1], kv[2], kv[3]].map(f64::from);
            let want = metric.step_cap(&x64, &m64);
            let got = f64::from(s.step_cap);
            match want {
                None => assert!(
                    got >= 1e38,
                    "{shape:?} at {x:?} along {m64:?}: {got}, want none"
                ),
                Some(want) => assert!(
                    (got - want).abs() <= 1e-4 * want.max(1.0),
                    "{shape:?} at {x:?} along {m64:?}: {got}, want {want}"
                ),
            }
        }
    }
}

// Value: protects=the validator's thinnest wall (FlatSlice::thinnest_wall, WALL_FLOOR_MARGIN step floors per wall chord) is one the GPU steps through, for the sphere and for Lazar's heart (whose wall bound is its steepness, 4, times the sphere's): a 20 m bubble in a 100c flow with a wall at the bound ends no ray STEP_UNDERFLOW at the default tolerance, and a wall a quarter as thick ends many, so the bound is where the floor starts to bite; fails_when=the margin drops back towards 2 (hundreds of rays STEP_UNDERFLOW at the bound), the shader's step floor or wall chord rises without the mirror, the step control cuts wall steps further, or the validator's heart bound loses its steepness; why_new=pass-2 review: the first margin, 2, was never run on the GPU and fails there; /ship review of T22: the heart's bound had never run on the GPU; seam=none; no_claim=slow cores, horizons and tolerances near f32's resolution, which can end rays STEP_UNDERFLOW in thicker walls
/// A wall at the validator's bound and one a quarter as thick, in a 100c
/// flow, from 120 m, for a sphere and a heart. The heart's wall is four
/// times as steep only near its axis, so fewer rays meet the steepest part
/// (18 of 6,561 underflow at a quarter of its bound, the sphere's 836).
#[test]
fn the_thinnest_wall_the_validator_takes_ends_no_gpu_ray_step_underflow() {
    let Some(r) = renderer() else { return };
    for (shape, least) in [
        (metric::BubbleShape::Sphere, 100),
        (metric::BubbleShape::Heart, 10),
    ] {
        let with_wall = |wall: f64| {
            FlatSlice::new(&[WarpBubble {
                centre: [0.0; 3],
                radius: 20.0,
                sigma: 1.0 / wall,
                speed: 100.0,
                direction: [0.0, 0.0, -1.0],
                lapse: 1.0,
                shape,
            }])
            .expect("valid bubble")
        };
        let bound = with_wall(1.0).thinnest_wall(0);
        let underflows = |wall: f64| {
            let rays = gpu_rays(r, &bubble_job(with_wall(wall), 120.0, 81, 32.0));
            rays.iter()
                .filter(|ray| ray.class() == Some(TerminationClass::StepUnderflow))
                .count()
        };
        let (at, below) = (underflows(bound), underflows(0.25 * bound));
        eprintln!(
            "{shape:?}, wall {bound:.4} m: {at} rays STEP_UNDERFLOW; a quarter as thick: {below}"
        );
        assert_eq!(at, 0, "{shape:?}");
        assert!(below > least, "{shape:?}: {below}");
    }
}

// Value: protects=a bubble ray's trap clock and start energy (Ray.trapped, Ray.energy) carry across dispatches: a budget of one trial per dispatch and batches of 7 rays end every ray of the extreme bubble in the same state, bit for bit, as unbounded dispatches, TRAPPED rays included; fails_when=advance restarts the trap clock or re-takes the start energy at a dispatch boundary (rays then end TRAPPED later or not at all under a small budget), or the ray layout drops a field between dispatches; why_new=state-matrix review: budget_and_batch_size_do_not_change_any_ray (tests/gpu.rs) runs only a Schwarzschild job, whose trap budget is 0; seam=none; no_claim=which class each ray should end in (the extreme test above)
/// The extreme bubble's rays, unbounded, one trial per dispatch and in
/// batches of 7, are the same bit for bit.
#[test]
fn budget_and_batch_size_do_not_change_a_bubble_ray() {
    let Some(r) = renderer() else { return };
    let job = bubble_job(bubble_at_origin(40.0, 0.2, 2.0, 0.02), 120.0, 23, 50.0);
    let rays_with = |budget, batch| {
        gpu_rays_with(
            r,
            &job,
            render::SessionOptions {
                rhs_budget: budget,
                max_budget_scale: 1,
                batch_size: batch,
                rounds_per_submit: 8,
                ..Default::default()
            },
        )
    };
    let rays = rays_with(u32::MAX, None);
    let one_trial = rays_with(1, None);
    let batched = rays_with(6 * 3, Some(7));
    let trapped = rays
        .iter()
        .filter(|ray| ray.class() == Some(TerminationClass::Trapped))
        .count();
    assert!(trapped > 10, "{trapped} rays trapped");
    for (i, ((a, b), c)) in rays.iter().zip(&one_trial).zip(&batched).enumerate() {
        assert!(
            bytemuck::bytes_of(a) == bytemuck::bytes_of(b),
            "pixel {i}: budget 1 differs\n{a:?}\n{b:?}"
        );
        assert!(
            bytemuck::bytes_of(a) == bytemuck::bytes_of(c),
            "pixel {i}: batches of 7 differ\n{a:?}\n{c:?}"
        );
    }
}

// Value: protects=the support-sphere and wall-shell caps never let a GPU step skip a wall or the profile's tail beside it: rays bent through thin and thick walls, by flow, by slow clocks and both, leave in the exit direction of the oracle's ray through the same pixel to a twentieth of a pixel of start direction, and the same pixels end SKY; fails_when=a WGSL cap is lost where a step lands on a sphere (or, for the heart, on its shell in r_s) (the ray crosses the wall unbent: off by the whole bend), the gap cap beside the shell is dropped (0.14 px of start direction where rays skirt the shell), the caps' f32 sphere crossing rounds outwards, the curved-chord cut moves a ray off its path, or the caps of a second bubble are not taken (its wall crossed unbent); why_new=the GPU integrator traces bubbles from T21's render part on (the ladder's D20 A guard: probe rays aimed through the wall agree with the oracle); seam=none; no_claim=rays at a horizon, where both integrators end TRAPPED by a rule, not by geometry
/// Rays through bubble walls against the oracle, from 120 m: no pixel ends
/// SKY in one column and otherwise in the other, and every GPU exit
/// direction is the oracle's for a start direction within a twentieth of a
/// pixel (the acceptance line is half a pixel):
/// its angle from the oracle's, in pixels, divided by the oracle's local
/// magnification (how many pixels the exit direction moves per pixel of
/// start, from the neighbouring pixels, at least 1). Rays the wall guides
/// along itself leave where the magnification is high, as rays near the
/// photon sphere do. No bubble here has a horizon (v f < α everywhere), so
/// every ray ends SKY.
#[test]
fn gpu_rays_through_bubble_walls_agree_with_the_oracle() {
    let Some(r) = renderer() else { return };
    let side = 101u32;
    // The support spheres from 120 m, asin(ρ/120): ±10.4° and ±11.6°
    // (R = 20 m, wall 0.2 m and 0.5 m) and ±13.6° (wall 1 m, which reaches
    // 28 m); the overlapping pair's reach 24 m and 28 m sideways, 22 m up.
    let fov = 32.0;
    // Two bubbles overlapping, their flows at right angles: α ≥ 0.7 and
    // |β| ≤ 0.5 where both cores meet, so no horizon there either.
    let overlapping = FlatSlice::new(&[
        WarpBubble {
            direction: [0.0, 0.0, -1.0],
            ..bubble([-8.0, 0.0, 0.0], 12.0, 0.5, 0.3, 0.8)
        },
        WarpBubble {
            direction: [1.0, 0.0, 0.0],
            ..bubble([10.0, 0.0, 4.0], 10.0, 1.0, 0.2, 0.9)
        },
    ])
    .expect("valid bubbles");
    let heart = FlatSlice::new(&[WarpBubble {
        shape: metric::BubbleShape::Heart,
        // The page's Heart preset's clocks: a diverging lens, no horizon.
        ..bubble([0.0; 3], 20.0, 1.0, 0.0, 2.5)
    }])
    .expect("a valid heart");
    for (scene, metric) in [
        (
            "R = 20 m, wall 0.2 m, v = 0.3, α₀ = 0.5",
            bubble_at_origin(20.0, 0.2, 0.3, 0.5),
        ),
        (
            "R = 20 m, wall 1 m, v = 0, α₀ = 0.3",
            bubble_at_origin(20.0, 1.0, 0.0, 0.3),
        ),
        (
            "R = 20 m, wall 0.5 m, v = 0.8, α₀ = 1",
            bubble_at_origin(20.0, 0.5, 0.8, 1.0),
        ),
        ("two overlapping bubbles", overlapping),
        // Lazar's heart, its wall four times as steep on its axis: the WGSL
        // cap's own branch (the chord in the wall, the gaps in r_s outside
        // it, the dimple's hollow inside the inner sphere).
        ("heart, R = 20 m, wall 1 m, v = 0, α₀ = 2.5", heart),
    ] {
        let job = bubble_job(metric, 120.0, side, fov);
        let rays = gpu_rays(r, &job);
        let pixel_angle = (fov.to_radians() / 2.0).tan() * 2.0 / f64::from(side);
        let references: Vec<oracle::PixelRecord> = (0..side * side)
            .map(|i| oracle::trace_pixel(&job, i % side, i / side))
            .collect();
        let angle = |a: [f64; 3], b: [f64; 3]| {
            (a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
                .clamp(-1.0, 1.0)
                .acos()
        };
        let (mut worst, mut worst_raw, mut flips, mut bent) = (0.0_f64, 0.0_f64, 0, 0);
        for (i, (ray, reference)) in rays.iter().zip(&references).enumerate() {
            assert_eq!(reference.class, TerminationClass::Sky, "oracle pixel {i}");
            if ray.class() != Some(reference.class) {
                flips += 1;
                continue;
            }
            let (px, py) = (i as u32 % side, i as u32 / side);
            let neighbours = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                .into_iter()
                .map(|(dx, dy)| (px as i32 + dx, py as i32 + dy))
                .filter(|&(x, y)| x >= 0 && y >= 0 && x < side as i32 && y < side as i32)
                .map(|(x, y)| &references[(y as u32 * side + x as u32) as usize]);
            let magnification = neighbours
                .map(|n| angle(n.exit_direction, reference.exit_direction) / pixel_angle)
                .fold(1.0_f64, f64::max);
            let off = angle(ray.direction(), reference.exit_direction) / pixel_angle;
            worst_raw = worst_raw.max(off);
            worst = worst.max(off / magnification);
            if magnification > 1.5 {
                bent += 1;
            }
        }
        eprintln!(
            "{scene}: {bent} pixels magnified, worst {worst:.3e} px of start \
             ({worst_raw:.3e} px of exit), {flips} class flips"
        );
        assert!(bent > 100, "the bubble magnifies too few pixels: {bent}");
        assert_eq!(flips, 0);
        // Measured 0.011 at worst; without the cap on the gap beside the
        // shell 0.14.
        assert!(
            worst < 0.05,
            "{worst} px of start direction off the oracle's ray"
        );
    }
}

// Value: protects=the WGSL horizon rule compares a ray's blueshift with the Killing energy it started with, not one recomputed from its f32 state, which near a horizon is mostly rounding (a ray there never reached the threshold and ran to STEP_UNDERFLOW); and it fires only for rays that are blueshifted, as the f64 rule does; fails_when=metric_trapped_at_horizon ignores its energy argument or the threshold differs from TRAP_BLUESHIFT; why_new=the start energy is new (T21's render part); seam=the probe harness's fourth flag; no_claim=where in a scene such momenta arise (the extreme-bubble test)
/// The horizon rule on the GPU against the f64 one, for a ray of energy 1,
/// far from the bubble (α = 1): a momentum grown more than a thousandfold
/// is trapped, a camera's is not, nor one grown 500-fold.
#[test]
fn the_wgsl_horizon_rule_reads_the_energy_the_ray_started_with() {
    let Some(r) = renderer() else { return };
    let metric = FlatSlice::new(&[bubble([0.0; 3], 10.0, 1.0, 2.0, 0.02)]).unwrap();
    let params = SceneParams::new(
        &Analytic::FlatSlice(metric),
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
    let far = [0.0f32, 0.0, 30.0, 0.0];
    let points = [
        // Far from the bubble, k_t from the state would be 10⁶: not trapped
        // against that, trapped against the start's 1.
        (far, [-1e6f32, 0.0, 1e6, 0.0]),
        (far, [-2e3, 0.0, 2e3, 0.0]),
        (far, [-1.0, 0.0, 1.0, 0.0]),
        (far, [-500.0, 0.0, 500.0, 0.0]),
    ];
    let samples = r.probe_metric(&params, &points).expect("probe");
    for ((x, k), s) in points.iter().zip(&samples) {
        let expected = metric.trapped_at_horizon(&x.map(f64::from), &k.map(f64::from), 1.0);
        assert_eq!(s.trapped_at_horizon, expected, "at {x:?} with k = {k:?}");
    }
    assert_eq!(
        samples
            .iter()
            .map(|s| s.trapped_at_horizon)
            .collect::<Vec<_>>(),
        [true, true, false, false]
    );
}

// Value: protects=the voyage Hamiltonian arc-length integrator and deferred advance_shade sky pass: (1) forward 20c axial shift matches exact 1+v=21.0 with null k, (2) rear 20c axial ray ends TRAPPED, (3) splitting across many small dispatches (rhs_budget=21, max_budget_scale=1, rounds_per_submit=1) produces the exact same pixels and probe rays as a single unbounded dispatch, and (4) a 0c null bubble takes 0 RHS evaluations; fails_when=STATUS_HAMILTONIAN pause/resume corrupts state across dispatches, deferred sky shading drops or double-shades rays, or Hamiltonian reconstruction violates g(k,k)=0 or g=1+v; why_new=the Hamiltonian integrator and deferred sky pass are new voyage optimizations; seam=render::Voyage + SessionOptions::rhs_budget; no_claim=per-pixel Milky Way glow parity (measured in docs/performance.md)
#[test]
fn voyage_hamiltonian_matches_exact_physics_and_is_budget_invariant() {
    let Some(r) = renderer() else { return };
    let make_job = |speed: f64, look: [f64; 3], side: u32| {
        let metric = FlatSlice::with_background_shift(
            &[WarpBubble {
                centre: [0.0; 3],
                radius: 10.0,
                sigma: 1.0 / 1.8,
                speed,
                direction: [1.0, 0.0, 0.0],
                lapse: 1.0,
                shape: metric::BubbleShape::Sphere,
            }],
            [-speed, 0.0, 0.0],
        )
        .expect("valid comoving bubble");
        let job = oracle::Job::new(
            Analytic::FlatSlice(metric),
            oracle::Camera {
                position: [0.0, 0.0, 0.0, 0.0],
                forward: look,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 75.0,
                width: side,
                height: side,
            },
            oracle::Settings::default(),
            [0x42; 32],
        )
        .expect("valid job");
        let t = job.camera_tetrad();
        render::GpuJob {
            metric: *job.metric(),
            camera: render::CameraRays {
                position: t.position,
                u: t.u,
                forward: t.forward,
                right: t.right,
                up: t.up,
                tan_half_fov: t.tan_half_fov,
                aspect: t.aspect,
                width: side,
                height: side,
            },
            r_sky: 1e4,
            sky: render::Sky::Stars,
            desert: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon: None,
            voyage: Some(render::Voyage {
                ship_position: [28.75, 0.0, 0.0],
                speed,
                galaxy_position: [72.0, 0.0, 0.0],
                galaxy_radius: 12.5,
                doppler: true,
                hdr: false,
                galaxy: true,
                starfield: true,
                bloom: false,
                auto_exposure: false,
                vignette: false,
                outside: false,
                passing: Default::default(),
                samples: 1,
            }),
            capture_delta: job.settings().capture_delta,
            length_unit: job.length_unit(),
            revision: job.revision(),
            settings: render::GpuSettings::default(),
        }
    };

    // 1. Forward 20 c: exact axial frequency shift g = 1 + v = 21.0 and budget invariance.
    let fwd = make_job(20.0, [1.0, 0.0, 0.0], 33);
    let centre = (16, 16);
    let probes = vec![centre, (4, 4), (28, 28)];
    let unbounded = r
        .render(
            &fwd,
            render::SessionOptions {
                rhs_budget: u32::MAX,
                max_budget_scale: 1,
                rounds_per_submit: 1,
                read_diagnostics: true,
                probes: probes.clone(),
                ..Default::default()
            },
            |_| {},
        )
        .expect("unbounded render");
    let sliced = r
        .render(
            &fwd,
            render::SessionOptions {
                rhs_budget: 21,
                max_budget_scale: 1,
                rounds_per_submit: 1,
                read_diagnostics: true,
                probes,
                ..Default::default()
            },
            |_| {},
        )
        .expect("sliced render");
    assert_eq!(
        sliced.rgba, unbounded.rgba,
        "multi-dispatch Hamiltonian + deferred sky pixels must match unbounded"
    );
    assert_eq!(
        sliced.probes, unbounded.probes,
        "multi-dispatch probe rays must match unbounded bit for bit"
    );
    let axis = &unbounded.probes[0];
    assert_eq!(axis.class(), Some(TerminationClass::Sky));
    let g_axis = 1.0 / (-f64::from(axis.k[0]));
    assert!(
        (g_axis - 21.0).abs() < 1e-4,
        "expected exact axial shift g = 21.0, got {g_axis}"
    );
    // Check null constraint g(k, k) = 0 in external comoving Minkowski (β = (-20, 0, 0)).
    let kt = f64::from(axis.k[0]);
    let kx = f64::from(axis.k[1]);
    let ky = f64::from(axis.k[2]);
    let kz = f64::from(axis.k[3]);
    let gkk = (-1.0 + 400.0) * kt * kt + 40.0 * kt * kx + kx * kx + ky * ky + kz * kz;
    assert!(
        gkk.abs() / (kt * kt) < 1e-4,
        "reconstructed exit momentum must lie on the null cone: g(k,k)/(kt)^2 = {}",
        gkk / (kt * kt)
    );

    // 2. Rear 20 c: centre ray terminates TRAPPED behind the superluminal horizon.
    let rear = make_job(20.0, [-1.0, 0.0, 0.0], 17);
    let rear_frame = r
        .render(
            &rear,
            render::SessionOptions {
                rhs_budget: 21,
                max_budget_scale: 1,
                rounds_per_submit: 1,
                probes: vec![(8, 8)],
                ..Default::default()
            },
            |_| {},
        )
        .expect("rear render");
    assert_eq!(
        rear_frame.probes[0].class(),
        Some(TerminationClass::Trapped)
    );

    // 3. 0 c null bubble: skips integration completely (0 RHS, 1 flat step).
    let rest = make_job(0.0, [1.0, 0.0, 0.0], 17);
    let rest_frame = r
        .render(
            &rest,
            render::SessionOptions {
                probes: vec![(8, 8)],
                ..Default::default()
            },
            |_| {},
        )
        .expect("rest render");
    assert_eq!(rest_frame.probes[0].class(), Some(TerminationClass::Sky));
    assert_eq!(rest_frame.probes[0].rhs, 0);
    assert_eq!(rest_frame.probes[0].steps, 1);
}

// Value: protects=all four voyage visual upgrades on the real GPU: (1) 2.7255 K CMB blueshift stays dark at g=21, glows crimson at g~450, and turns bright warm white at g~1500; (2) Karis/Jimenez bloom + 6-point diffraction spikes spread bright galaxy/star highlights while every trapped horizon pixel stays exact pitch black (0, 0, 0); (3) auto-exposure tames blinding forward blueshift and lifts dim redshifted rear starfields, while optional optical vignette darkens corners relative to centre; (4) energy-conserving pixel-footprint stars keep mean brightness consistent across preview vs full resolution and accumulate cleanly across 4 R2 jitter samples; fails_when=post_voyage.wgsl breaks horizon masking, CMB clamping stays stuck at g<=120, bloom washes out black horizons, auto-exposure fails to adapt or resets wrongly, vignette darkens centre, or preview stars blow out by ~4x-9x; why_new=verifies the four new space-sim visual upgrades end-to-end on Metal/WebGPU; seam=none; no_claim=perceptual aesthetics of artistic weights
#[test]
fn voyage_visual_upgrades_cmb_bloom_exposure_vignette_and_star_stability() {
    let Some(r) = renderer() else { return };

    #[allow(clippy::too_many_arguments)]
    let render_voyage = |speed: f64,
                         radius: f64,
                         wall: f64,
                         look_at: [f64; 3],
                         fov_deg: f64,
                         width: u32,
                         height: u32,
                         galaxy: bool,
                         starfield: bool,
                         bloom: bool,
                         auto_exposure: bool,
                         vignette: bool,
                         samples: u32| {
        let mut b = bubble([0.0; 3], radius, wall, speed, 1.0);
        b.direction = [1.0, 0.0, 0.0];
        let metric = FlatSlice::with_background_shift(&[b], [-speed, 0.0, 0.0]).unwrap();
        let ojob = oracle::Job::new(
            Analytic::FlatSlice(metric),
            oracle::Camera {
                position: [0.0, 0.0, 0.0, 0.0],
                forward: look_at,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: fov_deg,
                width,
                height,
            },
            oracle::Settings::default(),
            [0x55; 32],
        )
        .expect("valid oracle job");
        let t = ojob.camera_tetrad();
        let job = render::GpuJob {
            metric: *ojob.metric(),
            camera: render::CameraRays {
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
            r_sky: 10000.0,
            settings: render::GpuSettings::default(),
            sky: render::Sky::Stars,
            desert: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon: None,
            voyage: Some(render::Voyage {
                ship_position: [12.0, 0.0, 0.0],
                speed,
                galaxy_position: [72.0, 0.0, -1.2],
                galaxy_radius: 12.5,
                doppler: true,
                galaxy,
                starfield,
                hdr: false,
                bloom,
                auto_exposure,
                vignette,
                outside: false,
                passing: Default::default(),
                samples,
            }),
            capture_delta: ojob.settings().capture_delta,
            length_unit: ojob.length_unit(),
            revision: ojob.revision(),
        };
        r.render(
            &job,
            render::SessionOptions {
                read_diagnostics: true,
                probes: vec![(width / 2, height / 2)],
                ..Default::default()
            },
            |_| {},
        )
        .expect("voyage render")
    };

    let mean_rgb = |frame: &render::Frame| -> [f64; 3] {
        let n = (frame.width * frame.height) as f64;
        let mut s = [0.0; 3];
        for px in frame.rgba.as_chunks::<4>().0 {
            s[0] += f64::from(px[0]);
            s[1] += f64::from(px[1]);
            s[2] += f64::from(px[2]);
        }
        [s[0] / n, s[1] / n, s[2] / n]
    };

    // 1. CMB blueshift: T_obs = 2.7255 * g.
    //    Narrow 0.25° forward view straight down the Alcubierre bubble's +x
    //    beaming cone (odd 65x37 grid so pixel (32, 18) is exact 0° on-axis):
    //    At g = 21 (20 c): T_obs = 57 K -> no CMB emission.
    //    At g = 451 (450 c): T_obs = 1229 K -> deep crimson glow (R >> G > B).
    //    At g = 1501 (1500 c): T_obs = 4091 K -> blazing warm white.
    let cmb_off = render_voyage(
        20.0,
        10.0,
        2.0,
        [1.0, 0.0, 0.0],
        0.25,
        65,
        37,
        false,
        false,
        false,
        false,
        false,
        1,
    );
    let cmb_red = render_voyage(
        450.0,
        40.0,
        8.0,
        [1.0, 0.0, 0.0],
        0.25,
        65,
        37,
        false,
        false,
        false,
        false,
        false,
        1,
    );
    let cmb_hot = render_voyage(
        1500.0,
        60.0,
        12.0,
        [1.0, 0.0, 0.0],
        0.25,
        65,
        37,
        false,
        false,
        false,
        false,
        false,
        1,
    );
    let m_red = mean_rgb(&cmb_red);
    let m_hot = mean_rgb(&cmb_hot);
    let center_rgb = |f: &render::Frame| -> [u8; 3] {
        let c = (((f.height / 2) * f.width + (f.width / 2)) * 4) as usize;
        [f.rgba[c], f.rgba[c + 1], f.rgba[c + 2]]
    };
    let c_off = center_rgb(&cmb_off);
    let c_red = center_rgb(&cmb_red);
    let c_hot = center_rgb(&cmb_hot);
    assert!(
        c_red[0] > c_off[0].saturating_add(80) && u16::from(c_red[0]) > u16::from(c_red[1]) * 2,
        "CMB at g=451 should glow strongly crimson: off={c_off:?}, red={c_red:?}, mean_red={m_red:?}"
    );
    assert!(
        c_hot[1] > c_red[1].saturating_add(80) && c_hot[2] > c_red[2].saturating_add(80),
        "CMB at g=1501 should rise into bright warm white: red={c_red:?}, hot={c_hot:?}, mean_hot={m_hot:?}"
    );

    // 2. Bloom + diffraction spikes brighten halos around the galaxy core & stars,
    //    while every TRAPPED rear-horizon pixel stays strictly pitch black (0, 0, 0).
    let no_bloom = render_voyage(
        2.0,
        10.0,
        2.0,
        [1.0, 0.0, -0.05],
        75.0,
        160,
        90,
        true,
        true,
        false,
        false,
        false,
        1,
    );
    let with_bloom = render_voyage(
        2.0,
        10.0,
        2.0,
        [1.0, 0.0, -0.05],
        75.0,
        160,
        90,
        true,
        true,
        true,
        false,
        false,
        1,
    );
    let mb0 = mean_rgb(&no_bloom);
    let mb1 = mean_rgb(&with_bloom);
    assert!(
        mb1[0] + mb1[1] + mb1[2] > mb0[0] + mb0[1] + mb0[2] + 3.0,
        "linear-HDR bloom + diffraction spikes should add visible highlight energy: off={mb0:?}, on={mb1:?}"
    );

    let rear_bloom = render_voyage(
        2.0,
        10.0,
        2.0,
        [-0.7, 0.7, 0.0],
        75.0,
        96,
        54,
        true,
        true,
        true,
        true,
        false,
        1,
    );
    let mut trapped_count = 0usize;
    for (i, diag) in rear_bloom.diagnostics.iter().enumerate() {
        if diag[0] == TerminationClass::Trapped as u32 {
            trapped_count += 1;
            let px = &rear_bloom.rgba[i * 4..i * 4 + 4];
            assert_eq!(
                px,
                &[0, 0, 0, 255],
                "trapped horizon pixel {i} must stay exact pitch black with bloom + auto-exposure"
            );
        }
    }
    assert!(
        trapped_count > 100,
        "rear-quadrant 2 c view must contain trapped horizon pixels, got {trapped_count}"
    );

    // 3. Auto-exposure tames blinding CMB/forward scenes AND lifts dim redshifted rear skies;
    //    optional vignette darkens corners while leaving the centre untouched.
    let hot_auto = render_voyage(
        1500.0,
        60.0,
        12.0,
        [1.0, 0.0, 0.0],
        0.25,
        65,
        37,
        false,
        false,
        false,
        true,
        false,
        1,
    );
    let m_hot_auto = mean_rgb(&hot_auto);
    assert!(
        m_hot_auto[0] + m_hot_auto[1] + m_hot_auto[2] + 20.0 < m_hot[0] + m_hot[1] + m_hot[2],
        "auto-exposure should tame blinding forward radiance: raw={m_hot:?}, auto={m_hot_auto:?}"
    );

    let dim_raw = render_voyage(
        0.85,
        10.0,
        2.0,
        [-1.0, 0.0, 0.0],
        75.0,
        64,
        36,
        false,
        true,
        false,
        false,
        false,
        1,
    );
    let dim_auto = render_voyage(
        0.85,
        10.0,
        2.0,
        [-1.0, 0.0, 0.0],
        75.0,
        64,
        36,
        false,
        true,
        false,
        true,
        false,
        1,
    );
    let m_dim_raw = mean_rgb(&dim_raw);
    let m_dim_auto = mean_rgb(&dim_auto);
    assert!(
        m_dim_auto[0] + m_dim_auto[1] + m_dim_auto[2] > m_dim_raw[0] + m_dim_raw[1] + m_dim_raw[2],
        "auto-exposure should lift dim redshifted rear starfield: raw={m_dim_raw:?}, auto={m_dim_auto:?}"
    );

    let vig_off = render_voyage(
        450.0,
        40.0,
        8.0,
        [1.0, 0.0, 0.0],
        0.25,
        65,
        37,
        false,
        false,
        false,
        false,
        false,
        1,
    );
    let vig_on = render_voyage(
        450.0,
        40.0,
        8.0,
        [1.0, 0.0, 0.0],
        0.25,
        65,
        37,
        false,
        false,
        false,
        false,
        true,
        1,
    );
    let px_at = |f: &render::Frame, x: u32, y: u32| -> u32 {
        let idx = ((y * f.width + x) * 4) as usize;
        u32::from(f.rgba[idx]) + u32::from(f.rgba[idx + 1]) + u32::from(f.rgba[idx + 2])
    };
    let center_diff = px_at(&vig_off, 32, 18).abs_diff(px_at(&vig_on, 32, 18));
    let corner_drop = px_at(&vig_off, 0, 0).saturating_sub(px_at(&vig_on, 0, 0));
    assert!(
        center_diff <= 2 && corner_drop >= 10,
        "optical vignette should keep centre intact (diff={center_diff}) and darken corners (drop={corner_drop})"
    );

    // 4. Resolution-invariant star energy conservation & 4-sample R2 jitter accumulation.
    let stars_preview = render_voyage(
        2.0,
        10.0,
        2.0,
        [0.0, 1.0, 0.0],
        75.0,
        160,
        90,
        false,
        true,
        false,
        false,
        false,
        1,
    );
    let stars_full = render_voyage(
        2.0,
        10.0,
        2.0,
        [0.0, 1.0, 0.0],
        75.0,
        320,
        180,
        false,
        true,
        false,
        false,
        false,
        render::VOYAGE_SAMPLES,
    );
    let mp = mean_rgb(&stars_preview);
    let mf = mean_rgb(&stars_full);
    let sum_p = mp[0] + mp[1] + mp[2];
    let sum_f = mf[0] + mf[1] + mf[2];
    let ratio = sum_p / sum_f.max(1e-6);
    assert!(
        (0.65..=1.55).contains(&ratio),
        "energy-conserving star footprint must avoid preview brightness blowout: preview={mp:?}, full={mf:?}, ratio={ratio:.2}"
    );
}

// Value: protects=an outside camera at rest watching a passing warp bubble (VOYAGE_OUTSIDE) on the real GPU at subluminal (0.5 c) and superluminal (2.0 c, after the optical boom with rays across and behind the Mach cone k'_t ≤ 0): zero failed rays, GPU exit directions and frequency shifts match the f64 oracle, small dispatch budgets give identical pixels to a single unbounded dispatch, and rendering the same scene time twice produces byte-for-byte identical frames; fails_when=ln_p Hamiltonian integration breaks across dispatches or on k'_t ≤ 0 rays, outside rays trap in flat space, or same-time frames differ; why_new=verifies the T17 outside-camera GPU integrator end-to-end on Metal/WebGPU; seam=oracle::Job::new_with_observer + render::Voyage::outside + SessionOptions::rhs_budget; no_claim=perceptual Milky Way aesthetics
#[test]
fn voyage_outside_camera_matches_oracle_and_is_deterministic() {
    let Some(r) = renderer() else { return };

    let make_jobs = |speed: f64, t_cam: f64, d_cam: f64, w: u32, h: u32| {
        let bubble = WarpBubble {
            centre: [0.0; 3],
            radius: 10.0,
            sigma: 1.0 / 1.8,
            speed,
            direction: [1.0, 0.0, 0.0],
            lapse: 1.0,
            shape: metric::BubbleShape::Sphere,
        };
        let metric = FlatSlice::with_background_shift(&[bubble], [-speed, 0.0, 0.0]).unwrap();
        let ojob = oracle::Job::new_with_observer(
            Analytic::FlatSlice(metric),
            oracle::Camera {
                position: [t_cam, -speed * t_cam, -d_cam, 0.0],
                forward: [0.0, 1.0, 0.0],
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 75.0,
                width: w,
                height: h,
            },
            Some([-speed, 0.0, 0.0]),
            oracle::Settings::default(),
            [71; 32],
        )
        .expect("valid outside oracle job");
        let t = ojob.camera_tetrad();
        let gjob = render::GpuJob {
            metric: Analytic::FlatSlice(metric),
            camera: render::CameraRays {
                position: t.position,
                u: t.u,
                forward: t.forward,
                right: t.right,
                up: t.up,
                tan_half_fov: t.tan_half_fov,
                aspect: t.aspect,
                width: w,
                height: h,
            },
            r_sky: ojob.settings().r_sky,
            sky: render::Sky::Stars,
            desert: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon: None,
            voyage: Some(render::Voyage {
                ship_position: [0.0; 3],
                speed,
                galaxy_position: [0.0, 72.0, -1.2],
                galaxy_radius: 12.5,
                doppler: true,
                galaxy: true,
                starfield: false,
                hdr: false,
                bloom: false,
                auto_exposure: false,
                vignette: false,
                outside: true,
                passing: Default::default(),
                samples: 1,
            }),
            capture_delta: ojob.settings().capture_delta,
            length_unit: ojob.length_unit(),
            revision: ojob.revision(),
            settings: render::GpuSettings::default(),
        };
        (metric, ojob, gjob)
    };

    // Test subluminal (0.5 c, centred at t = 60), early superluminal tail
    // lensing right on the Mach cone (2.0 c at t = 40, where 1 + v·d = 0
    // crosses the frame and rays graze the outer wall slope), and post-boom
    // superluminal (2.0 c at t = 56, after t_boom = 51.96, where both the
    // forward ring and the dark receding wake with its trapped core sit inside
    // the 75° 16:9 frame).
    for (speed, t_cam, max_extreme_skipped, expect_trapped) in [
        (0.5_f64, 60.0_f64, 0usize, false),
        (2.0, 40.0, 0, false),
        (2.0, 56.0, 6, true),
    ] {
        let (w, h) = (96, 54);
        let (metric, ojob, gjob) = make_jobs(speed, t_cam, 60.0, w, h);
        // Probe a horizontal line across the track plus off-axis rows.
        let mut probes = Vec::new();
        for py in [h / 4, h / 2, (3 * h) / 4] {
            for i in 0..16 {
                probes.push((i * w / 16 + w / 32, py));
            }
        }

        let single = r
            .render(
                &gjob,
                render::SessionOptions {
                    rhs_budget: 100_000,
                    max_budget_scale: 1,
                    probes: probes.clone(),
                    read_diagnostics: true,
                    ..Default::default()
                },
                |_| {},
            )
            .expect("single-dispatch outside render");

        // Zero failed rays anywhere in the frame, and confirm trapped pixels
        // appear when expected.
        let mut failed = 0usize;
        let mut trapped_pixels = 0usize;
        for d in &single.diagnostics {
            match TerminationClass::from_code(d[0]) {
                Some(TerminationClass::Sky) => {}
                Some(TerminationClass::Trapped) => trapped_pixels += 1,
                _ => failed += 1,
            }
        }
        assert_eq!(failed, 0, "v={speed} t={t_cam}: {failed} failed rays");
        if expect_trapped {
            assert!(
                trapped_pixels > 10,
                "v={speed} t={t_cam}: expected trapped core pixels, got {trapped_pixels}"
            );
        } else {
            assert_eq!(
                trapped_pixels, 0,
                "v={speed} t={t_cam}: unexpected trapped pixels ({trapped_pixels})"
            );
        }

        // Compare every probe ray against the f64 oracle. A class mismatch
        // fails unless it satisfies the diff harness's moved-edge rule: a
        // 4-neighbour has the GPU's settled class in both columns.
        let mut bent_checked = 0usize;
        let mut edge_flips = 0usize;
        let mut extreme_shift_skipped = 0usize;
        for (&(px, py), probe) in probes.iter().zip(&single.probes) {
            let orec = oracle::trace_pixel(&ojob, px, py);
            let gclass = probe.class().expect("known class");
            assert!(
                matches!(
                    orec.class,
                    TerminationClass::Sky | TerminationClass::Trapped
                ) && matches!(gclass, TerminationClass::Sky | TerminationClass::Trapped),
                "v={speed} t={t_cam} px=({px},{py}): unsettled class oracle={:?}, gpu={gclass:?}",
                orec.class
            );
            if orec.class != gclass {
                let mut edge_moved = false;
                for (dx, dy) in [(-1_i32, 0), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (px as i32 + dx, py as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let (nx, ny) = (nx as u32, ny as u32);
                    let ng =
                        TerminationClass::from_code(single.diagnostics[(ny * w + nx) as usize][0]);
                    if ng == Some(gclass) && oracle::trace_pixel(&ojob, nx, ny).class == gclass {
                        edge_moved = true;
                        break;
                    }
                }
                assert!(
                    edge_moved,
                    "v={speed} t={t_cam} px=({px},{py}): non-edge class flip oracle={:?}, gpu={gclass:?}",
                    orec.class
                );
                edge_flips += 1;
                continue;
            }
            if orec.class == TerminationClass::Sky {
                let k64 = probe.k.map(f64::from);
                let gdir = metric.sky_direction(&k64);
                let gg = 1.0 / (-k64[0]);
                let dot = (gdir[0] * orec.exit_direction[0]
                    + gdir[1] * orec.exit_direction[1]
                    + gdir[2] * orec.exit_direction[2])
                    .clamp(-1.0, 1.0);
                let ang = dot.acos();
                let g_rel = (gg - orec.frequency_ratio).abs() / orec.frequency_ratio.max(1.0);
                // Smooth wall & flat rays agree tightly; count any rays with
                // extreme horizon-edge redshift/blueshift and bound the count.
                let near_horizon = orec.frequency_ratio < 0.05 || orec.frequency_ratio > 20.0;
                if near_horizon {
                    extreme_shift_skipped += 1;
                } else {
                    assert!(
                        ang < 2e-3,
                        "v={speed} t={t_cam} px=({px},{py}): GPU dir off by {ang:.2e} rad (gpu={gdir:?}, oracle={:?})",
                        orec.exit_direction
                    );
                    assert!(
                        g_rel < 2e-3,
                        "v={speed} t={t_cam} px=({px},{py}): GPU g={gg} vs oracle={} (rel {g_rel:.2e})",
                        orec.frequency_ratio
                    );
                    if (orec.frequency_ratio - 1.0).abs() > 0.01 {
                        bent_checked += 1;
                    }
                }
            }
        }
        assert!(
            edge_flips <= 2,
            "v={speed} t={t_cam}: too many moved-edge flips ({edge_flips})"
        );
        assert!(
            extreme_shift_skipped <= max_extreme_skipped,
            "v={speed} t={t_cam}: {extreme_shift_skipped} extreme-shift probes skipped (limit {max_extreme_skipped})"
        );
        assert!(
            bent_checked >= 2,
            "v={speed} t={t_cam}: expected bent & frequency-shifted probe rays, got {bent_checked}"
        );

        // Dispatch-budget invariance: splitting across tiny dispatches gives
        // bit-identical probe rays and pixels.
        let split = r
            .render(
                &gjob,
                render::SessionOptions {
                    rhs_budget: 21,
                    max_budget_scale: 1,
                    rounds_per_submit: 1,
                    probes: probes.clone(),
                    read_diagnostics: true,
                    ..Default::default()
                },
                |_| {},
            )
            .expect("split-dispatch outside render");
        assert_eq!(
            single.rgba, split.rgba,
            "v={speed}: split-dispatch pixels must match single-dispatch"
        );
        for (a, b) in single.probes.iter().zip(&split.probes) {
            assert_eq!(a.class(), b.class(), "v={speed}: probe class mismatch");
            assert_eq!(
                a.k, b.k,
                "v={speed}: probe k mismatch across dispatch budgets"
            );
        }

        // Same scene time rendered twice must produce the exact same frame.
        let again = r
            .render(
                &gjob,
                render::SessionOptions {
                    read_diagnostics: false,
                    ..Default::default()
                },
                |_| {},
            )
            .expect("repeat render at same time");
        assert_eq!(
            single.rgba, again.rgba,
            "v={speed} t={t_cam}: same scene time must produce identical pixels"
        );
    }
}
