//! Tier-1 consistency (decision D9): the hot-path geodesic acceleration equals
//! the contraction of the referee-path Christoffel symbols.
//!
//! Both now come from one `metric-compiler` graph, so their agreement alone
//! would not catch an error in the graph itself. The black holes are
//! therefore also checked against a hand-written Kerr-Schild metric whose
//! Christoffel symbols come from finite differences, at the same random
//! points (the bubbles against their hand-written closed form, in
//! `flat_slice.rs`'s unit tests; all of them against SymPy at fixed points
//! in `sympy_referee.rs`).

use metric::{
    Christoffel, ETA, FlatSlice, Kerr, KerrSchildOrientation, Mat4, MetricProvider, Schwarzschild,
    Vec4, WarpBubble,
};

/// SplitMix64: a deterministic generator so the probe points never change.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64()
    }
}

/// A probe point with r in [0.2M, 60M] (inside and outside the horizon) and a
/// momentum with components of order one.
fn probe(rng: &mut SplitMix64, mass: f64) -> (Vec4, Vec4) {
    let r = mass * rng.uniform(0.2, 60.0);
    let cos_theta = rng.uniform(-1.0, 1.0);
    let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();
    let phi = rng.uniform(0.0, std::f64::consts::TAU);
    let x = [
        rng.uniform(-50.0, 50.0),
        r * sin_theta * phi.cos(),
        r * sin_theta * phi.sin(),
        r * cos_theta,
    ];
    let k = [
        rng.uniform(-2.0, 2.0),
        rng.uniform(-2.0, 2.0),
        rng.uniform(-2.0, 2.0),
        rng.uniform(-2.0, 2.0),
    ];
    (x, k)
}

/// max |a + Γ^μ_αβ k^α k^β| over μ, against the largest term of the sum.
fn check_contraction<M: MetricProvider + Christoffel>(metric: &M, x: &Vec4, k: &Vec4, label: &str) {
    let a = metric.geodesic_acceleration(x, k);
    let gamma = metric.christoffel(x);
    let mut scale = 0.0_f64;
    let mut contracted = [0.0; 4];
    for mu in 0..4 {
        for al in 0..4 {
            for be in 0..4 {
                let term = gamma[mu][al][be] * k[al] * k[be];
                contracted[mu] -= term;
                scale = scale.max(term.abs());
            }
        }
    }
    for mu in 0..4 {
        let err = (a[mu] - contracted[mu]).abs();
        assert!(
            err <= 1e-13 * scale.max(f64::MIN_POSITIVE),
            "{label} x={x:?} k={k:?} mu={mu}: closed form {} vs contraction {} \
             (err {err:e}, scale {scale:e})",
            a[mu],
            contracted[mu],
        );
    }
}

/// g = η + f l⊗l for a Kerr black hole of mass `m` and spin `a` in
/// Cartesian Kerr-Schild coordinates with orientation sign `s`, written out
/// by hand rather than taken from `metric-compiler`.
fn hand_kerr_metric(m: f64, a: f64, s: f64, x: &Vec4) -> (Mat4, Mat4) {
    let rho2 = x[1] * x[1] + x[2] * x[2] + x[3] * x[3];
    let a2 = a * a;
    let u = rho2 - a2;
    let r2 = 0.5 * (u + (u * u + 4.0 * a2 * x[3] * x[3]).sqrt());
    let r = r2.sqrt();
    let f = 2.0 * m * r * r2 / (r2 * r2 + a2 * x[3] * x[3]);
    let l = [
        1.0,
        (s * r * x[1] + a * x[2]) / (r2 + a2),
        (s * r * x[2] - a * x[1]) / (r2 + a2),
        s * x[3] / r,
    ];
    let l_up = [-1.0, l[1], l[2], l[3]];
    let mut g = ETA;
    let mut g_inv = ETA;
    for mu in 0..4 {
        for nu in 0..4 {
            g[mu][nu] += f * l[mu] * l[nu];
            g_inv[mu][nu] -= f * l_up[mu] * l_up[nu];
        }
    }
    (g, g_inv)
}

/// −Γ^μ_αβ k^α k^β of [`hand_kerr_metric`], with ∂_i g_μν from fourth-order
/// central differences (the metric is stationary: ∂_t g = 0).
fn hand_kerr_acceleration(m: f64, a: f64, s: f64, x: &Vec4, k: &Vec4) -> Vec4 {
    let (_, g_inv) = hand_kerr_metric(m, a, s, x);
    let h = 1e-3 * (x[1] * x[1] + x[2] * x[2] + x[3] * x[3]).sqrt();
    let mut dg = [[[0.0; 4]; 4]; 4];
    for i in 1..4 {
        let at = |d: f64| {
            let mut y = *x;
            y[i] += d;
            hand_kerr_metric(m, a, s, &y).0
        };
        let (p1, m1, p2, m2) = (at(h), at(-h), at(2.0 * h), at(-2.0 * h));
        for mu in 0..4 {
            for nu in 0..4 {
                dg[i][mu][nu] =
                    (8.0 * (p1[mu][nu] - m1[mu][nu]) - (p2[mu][nu] - m2[mu][nu])) / (12.0 * h);
            }
        }
    }
    let mut out = [0.0; 4];
    for (mu, o) in out.iter_mut().enumerate() {
        for al in 0..4 {
            for be in 0..4 {
                let mut gamma = 0.0;
                for nu in 0..4 {
                    gamma +=
                        0.5 * g_inv[mu][nu] * (dg[al][nu][be] + dg[be][nu][al] - dg[nu][al][be]);
                }
                *o -= gamma * k[al] * k[be];
            }
        }
    }
    out
}

/// The provider's metric and acceleration against [`hand_kerr_metric`] and
/// [`hand_kerr_acceleration`]. Points close to the ring singularity, where
/// the finite differences lose their accuracy, are skipped.
fn check_against_hand_kerr<M: MetricProvider>(
    metric: &M,
    m: f64,
    a: f64,
    s: f64,
    x: &Vec4,
    k: &Vec4,
    label: &str,
) -> bool {
    let rho2 = x[1] * x[1] + x[2] * x[2] + x[3] * x[3];
    let ring = ((x[1] * x[1] + x[2] * x[2]).sqrt() - a.abs()).hypot(x[3]);
    if rho2.sqrt() < 0.5 * m || ring < 0.3 * m {
        return false;
    }
    let (g, _) = hand_kerr_metric(m, a, s, x);
    let ours = metric.metric(x);
    for mu in 0..4 {
        for nu in 0..4 {
            assert!(
                (ours[mu][nu] - g[mu][nu]).abs() <= 1e-12 * (1.0 + g[mu][nu].abs()),
                "{label} x={x:?} g[{mu}][{nu}]: compiled {} vs hand {}",
                ours[mu][nu],
                g[mu][nu]
            );
        }
    }
    let want = hand_kerr_acceleration(m, a, s, x, k);
    let got = metric.geodesic_acceleration(x, k);
    let scale = want.iter().fold(0.0_f64, |acc, v| acc.max(v.abs()));
    for mu in 0..4 {
        assert!(
            (got[mu] - want[mu]).abs() <= 1e-7 * scale.max(1e-12),
            "{label} x={x:?} k={k:?} mu={mu}: compiled {} vs hand {} (scale {scale:e})",
            got[mu],
            want[mu]
        );
    }
    true
}

/// The flat-slice bubbles: flow only, clocks only, both, two overlapping
/// lobes and a thin wall, at points through their walls, cores and centres.
#[test]
fn bubble_acceleration_equals_christoffel_contraction() {
    let mut rng = SplitMix64(0x5157_a2c4_11d0_0002);
    let bubble = |centre, radius, sigma, speed, direction, lapse| WarpBubble {
        centre,
        radius,
        sigma,
        speed,
        direction,
        lapse,
        shape: metric::BubbleShape::Sphere,
    };
    let sets = [
        vec![bubble([0.0; 3], 10.0, 1.0, 0.8, [0.0, 0.0, -1.0], 1.0)],
        vec![bubble(
            [1.0, -2.0, 3.0],
            5.0,
            2.0,
            0.0,
            [1.0, 0.0, 0.0],
            0.3,
        )],
        vec![bubble(
            [0.0, 0.0, 8.0],
            16.0,
            0.5,
            2.0,
            [3.0, 0.0, -4.0],
            0.6,
        )],
        vec![
            bubble([0.0; 3], 8.0, 1.0, 1.2, [0.0, 1.0, 0.0], 0.7),
            bubble([6.0, 0.0, 0.0], 6.0, 0.8, 0.5, [1.0, 1.0, 0.0], 1.4),
        ],
        vec![bubble([0.0; 3], 40.0, 5.0, 2.0, [0.0, 0.0, -1.0], 0.02)],
    ];
    for bubbles in &sets {
        let metric = FlatSlice::new(bubbles).expect("valid bubbles");
        for (b, spec) in bubbles.iter().enumerate() {
            let support = metric.support_radius(b);
            for i in 0..400 {
                // Half the points in the wall, the rest anywhere inside the
                // support sphere, a few at and next to the centre.
                let r = match i {
                    0 => 0.0,
                    1 => 1e-9,
                    _ if i % 2 == 0 => spec.radius + (rng.uniform(-6.0, 6.0) / spec.sigma),
                    _ => support * rng.uniform(0.0, 1.0),
                }
                .clamp(0.0, support);
                let cos_theta = rng.uniform(-1.0, 1.0);
                let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();
                let phi = rng.uniform(0.0, std::f64::consts::TAU);
                let x = [
                    rng.uniform(-50.0, 50.0),
                    spec.centre[0] + r * sin_theta * phi.cos(),
                    spec.centre[1] + r * sin_theta * phi.sin(),
                    spec.centre[2] + r * cos_theta,
                ];
                let k = [
                    rng.uniform(-2.0, 2.0),
                    rng.uniform(-2.0, 2.0),
                    rng.uniform(-2.0, 2.0),
                    rng.uniform(-2.0, 2.0),
                ];
                check_contraction(&metric, &x, &k, &format!("bubbles {bubbles:?}"));
            }
        }
    }
}

#[test]
fn kerr_acceleration_equals_christoffel_contraction() {
    let mut rng = SplitMix64(0x5157_a2c4_11d0_0003);
    for orientation in [
        KerrSchildOrientation::Ingoing,
        KerrSchildOrientation::Outgoing,
    ] {
        for (mass, chi) in [(1.0, 0.0), (1.0, 0.5), (1.0, 0.95), (2.3, -0.998)] {
            let metric = Kerr::new(mass, chi * mass, orientation);
            let label = format!("Kerr {orientation:?} M={mass} chi={chi}");
            let mut independent = 0;
            for _ in 0..500 {
                let (x, k) = probe(&mut rng, mass);
                check_contraction(&metric, &x, &k, &label);
                if check_against_hand_kerr(
                    &metric,
                    mass,
                    chi * mass,
                    orientation.sign(),
                    &x,
                    &k,
                    &label,
                ) {
                    independent += 1;
                }
            }
            assert!(
                independent > 400,
                "{label}: only {independent} hand-checked points"
            );
        }
    }
}

#[test]
fn acceleration_equals_christoffel_contraction() {
    let mut rng = SplitMix64(0x5157_a2c4_11d0_0001);
    for orientation in [
        KerrSchildOrientation::Ingoing,
        KerrSchildOrientation::Outgoing,
    ] {
        for mass in [1.0, 0.37, 4.2] {
            let metric = Schwarzschild::new(mass, orientation);
            let label = format!("{orientation:?} M={mass}");
            let mut independent = 0;
            for _ in 0..1000 {
                let (x, k) = probe(&mut rng, mass);
                check_contraction(&metric, &x, &k, &label);
                if check_against_hand_kerr(&metric, mass, 0.0, orientation.sign(), &x, &k, &label) {
                    independent += 1;
                }
            }
            assert!(
                independent > 900,
                "{label}: only {independent} hand-checked points"
            );
        }
    }
}
