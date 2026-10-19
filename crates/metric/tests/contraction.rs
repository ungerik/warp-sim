//! Tier-1 consistency (decision D9): the hot-path geodesic acceleration equals
//! the contraction of the referee-path Christoffel symbols.

use metric::{Christoffel, KerrSchildOrientation, MetricProvider, Schwarzschild, Vec4};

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
                let a = metric.geodesic_acceleration(&x, &k);
                let gamma = metric.christoffel(&x);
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
                        "{orientation:?} M={mass} x={x:?} k={k:?} mu={mu}: \
                         closed form {} vs contraction {} (err {err:e}, scale {scale:e})",
                        a[mu],
                        contracted[mu],
                    );
                }
            }
        }
    }
}
