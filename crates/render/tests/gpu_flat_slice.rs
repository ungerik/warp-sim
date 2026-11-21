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
