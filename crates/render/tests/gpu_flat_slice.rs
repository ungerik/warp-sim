//! The WGSL warp bubbles against the f64 provider, local only like
//! `tests/gpu.rs` (decision D7 B): `WARP_GPU_TESTS=1 cargo test -p render
//! --test gpu_flat_slice`. Without the variable the test returns at once.

use std::sync::OnceLock;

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
    }
}

// Value: protects=the WGSL bubble branch (profile, fields, g, g⁻¹ and the closed-form acceleration) mirrors flat_slice.rs, so T21's render part starts from a verified metric module; fails_when=a sign, an index of the shift's Jacobian, the cutoff's lowering or the series for sinh(u)/u differs from the Rust copy, or the branch leaks into Schwarzschild scenes; why_new=the bubble branch is new (T21); seam=the probe harness; no_claim=the GPU integrator's caps and trap rule (T21's render part)
/// The WGSL bubble branch (metric_at, geodesic_accel, metric_valid)
/// agrees with the f64 provider evaluated at the same f32 inputs, in the
/// walls, the cores, next to and at the centres and in the tails, for flow
/// only, clocks only, both, thin walls, a soft bubble (whose centre still
/// feels the wall) and two overlapping bubbles. The bound is relative
/// 1e-5 plus what f32 cannot resolve: the shader rounds the distance r from
/// a centre to f32, which moves the profile by up to 2σ·r·ε₃₂ in a wall. An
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
