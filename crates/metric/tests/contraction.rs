//! Tier-1 consistency (decision D9): the hot-path geodesic acceleration equals
//! the contraction of the referee-path Christoffel symbols.

use metric::{
    Christoffel, FlatSlice, Kerr, KerrSchildOrientation, MetricProvider, Schwarzschild, Vec4,
    WarpBubble,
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
            for _ in 0..500 {
                let (x, k) = probe(&mut rng, mass);
                check_contraction(
                    &metric,
                    &x,
                    &k,
                    &format!("Kerr {orientation:?} M={mass} chi={chi}"),
                );
            }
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
            for _ in 0..1000 {
                let (x, k) = probe(&mut rng, mass);
                check_contraction(&metric, &x, &k, &format!("{orientation:?} M={mass}"));
            }
        }
    }
}
