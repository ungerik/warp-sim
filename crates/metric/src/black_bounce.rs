//! The black bounce of Simpson and Visser (the hole-to-wormhole demo): one family of
//! spacetimes that runs from a black hole to a wormhole as its throat widens
//! ([2019](https://doi.org/10.1088/1475-7516/2019/02/042)).
//!
//! ```text
//!   ds² = −f dt² + dl²/f + r² dΩ²,   r = √(a² + l²),  f = 1 − 2m/r
//! ```
//!
//! It is Ellis's wormhole of throat radius a with the potential of a mass m,
//! and Schwarzschild's black hole where a = 0:
//!
//! | a             | what it is                                              |
//! |---------------|---------------------------------------------------------|
//! | 0             | a black hole, a singularity inside its horizon r = 2m   |
//! | 0 < a < 2m    | a black hole whose inside is a tunnel to another region |
//! | 2m            | a wormhole whose throat is a horizon: one way only      |
//! | > 2m          | a wormhole without a horizon: both ways                 |
//!
//! Light circles at r = 3m while a < 3m, so the shadow, or the window the
//! wormhole opens in its place, looks equally large for all of them; beyond,
//! light circles at the throat itself
//! ([Tsukamoto 2021](https://doi.org/10.1103/PhysRevD.103.024033)).
//!
//! # Two time coordinates
//!
//! On the wormhole's sheets ([`Wormhole`](crate::Wormhole): R = a + |l|)
//!
//! ```text
//!   g_tt = −f,  g_ti = P n_i,  g_ij = (r/R)² δ_ij + (Q − (r/R)²) n_i n_j
//! ```
//!
//! with P² + f Q = 1 for whatever time is chosen:
//!
//! - *with a horizon* (a ≤ 2m) Kerr-Schild time, P = s·2m/r and Q = 1 + 2m/r,
//!   which is regular on the horizon rays reach (s, [`KerrSchildOrientation`]);
//!   for a = 0 it is exactly [`Schwarzschild`](crate::Schwarzschild)'s chart.
//!   Rays end at the horizon, so only the scene's side is ever needed;
//! - *without one* the clocks at rest, P = 0 and Q = 1/f. This time is the
//!   same on both sheets, so a ray passes the throat without a jump in t.
//!   A Kerr-Schild time would flow inward on one sheet and outward on the
//!   other.

use crate::KerrSchildOrientation;

/// A black bounce: the throat's radius a, the mass m, and the orientation of
/// its Kerr-Schild time where it has a horizon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlackBounce {
    pub throat: f64,
    pub mass: f64,
    pub orientation: KerrSchildOrientation,
}

/// A function of l with its first two derivatives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Jet {
    pub v: f64,
    pub d: f64,
    pub d2: f64,
}

/// f, P and Q of the module's metric at one l.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Potential {
    pub f: Jet,
    pub p: Jet,
    pub q: Jet,
}

impl BlackBounce {
    /// Whether it has a horizon: the throat is no wider than 2m.
    pub fn has_horizon(&self) -> bool {
        self.throat <= 2.0 * self.mass
    }

    /// How far (in l) from the throat the horizon lies, `None` without one.
    pub fn horizon(&self) -> Option<f64> {
        self.has_horizon()
            .then(|| ((2.0 * self.mass - self.throat) * (2.0 * self.mass + self.throat)).sqrt())
    }

    /// How far (in l) from the throat light can circle; 0 once the throat is
    /// wider than 3m, where it circles there.
    pub fn light_ring(&self) -> f64 {
        ((3.0 * self.mass - self.throat) * (3.0 * self.mass + self.throat))
            .max(0.0)
            .sqrt()
    }

    /// The horizon's surface gravity, half of f's slope there: l/(8m²) at the
    /// horizon's l, and so 0 where the horizon lies on the throat (a = 2m).
    pub fn surface_gravity(&self) -> Option<f64> {
        self.horizon().map(|l| l / (8.0 * self.mass * self.mass))
    }

    /// Whether light of energy `energy` and angular momentum `turn` at the
    /// distance `l` from the throat can never leave: without a horizon, and
    /// with a throat narrower than 3m, f/r² has a dip between the light rings
    /// on its two sides, and light aimed to pass further from the centre than
    /// the rings' 3√3 m swings to and fro in it for ever. (A sky inside the
    /// rings would be reached all the same; scenes have none there.) The
    /// margin keeps rays that pass a ring by a hair, and rounding, out of it:
    /// a millionth, or half the dip's depth where that is less.
    pub fn is_caged(&self, l: f64, energy: f64, turn: f64) -> bool {
        if self.has_horizon() || l.abs() >= self.light_ring() {
            return false;
        }
        let (a, m) = (self.throat, self.mass);
        // The largest squared impact parameter there is in the dip, that of
        // light along the throat, a³/(a − 2m), over 27m².
        let depth = (a - 3.0 * m).powi(2) * (a + 6.0 * m) / (a - 2.0 * m);
        let critical = 27.0 * m * m + (27e-6 * m * m).min(0.5 * depth);
        turn * turn > critical * energy * energy
    }

    /// The impact parameter below which a ray from far away does not come
    /// back: 3√3 m, or the throat's √(a³/(a − 2m)) once light circles there.
    pub fn critical_impact(&self) -> f64 {
        let r = self.throat.max(3.0 * self.mass);
        r / (1.0 - 2.0 * self.mass / r).sqrt()
    }

    /// f at the distance `l` from the throat: 1 − 2m/r, without the difference
    /// of nearly equal numbers it has near a horizon.
    pub fn lapse_squared(&self, l: f64) -> f64 {
        let r = self.throat.hypot(l);
        let (a, m2) = (self.throat, 2.0 * self.mass);
        (l * l + (a - m2) * (a + m2)) / (r * (r + m2))
    }

    pub(crate) fn potential(&self, l: f64) -> Potential {
        let r = self.throat.hypot(l);
        let (r1, r2) = (l / r, self.throat * self.throat / (r * r * r));
        let h = 2.0 * self.mass / r;
        let h1 = -h * r1 / r;
        let h2 = h * (2.0 * r1 * r1 / r - r2) / r;
        let f = Jet {
            v: self.lapse_squared(l),
            d: -h1,
            d2: -h2,
        };
        if self.has_horizon() {
            let s = self.orientation.sign();
            return Potential {
                f,
                p: Jet {
                    v: s * h,
                    d: s * h1,
                    d2: s * h2,
                },
                q: Jet {
                    v: 1.0 + h,
                    d: h1,
                    d2: h2,
                },
            };
        }
        let q = 1.0 / f.v;
        Potential {
            f,
            p: Jet {
                v: 0.0,
                d: 0.0,
                d2: 0.0,
            },
            q: Jet {
                v: q,
                d: -f.d * q * q,
                d2: (2.0 * f.d * f.d * q - f.d2) * q * q,
            },
        }
    }

    /// The accelerations of t and l along a geodesic with the rates `w` = dt/dλ
    /// and `v` = dl/dλ, without the centrifugal one. From the Lagrangian's
    /// equations −f ẅ + P v̈ = F_t and P ẅ + Q v̈ = F_l, whose determinant is
    /// −(fQ + P²) = −1. Returns (ẗ, l̈).
    pub(crate) fn pull(p: &Potential, w: f64, v: f64) -> (f64, f64) {
        let along_t = p.f.d * v * w - p.p.d * v * v;
        let along_l = -0.5 * (p.f.d * w * w + p.q.d * v * v);
        (
            p.p.v * along_l - p.q.v * along_t,
            p.f.v * along_l + p.p.v * along_t,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MetricProvider, Schwarzschild, Wormhole, WormholeShape, WormholeSide};

    fn bounce(throat: f64) -> BlackBounce {
        BlackBounce {
            throat,
            mass: 1.0,
            orientation: KerrSchildOrientation::Outgoing,
        }
    }

    /// The published regimes: where the horizon and the light ring are, and
    /// how large the shadow looks from far away.
    #[test]
    fn horizon_light_ring_and_shadow_follow_the_throat() {
        assert_eq!(bounce(0.0).horizon(), Some(2.0));
        assert_eq!(bounce(2.0).horizon(), Some(0.0));
        assert_eq!(bounce(2.0 + 1e-12).horizon(), None);
        let schwarzschild = 27.0_f64.sqrt();
        for a in [0.0, 1.0, 2.0, 2.5, 3.0] {
            let b = bounce(a);
            assert!((a.hypot(b.light_ring()) - 3.0).abs() < 1e-14);
            assert!((b.critical_impact() - schwarzschild).abs() < 1e-14);
        }
        assert_eq!(bounce(3.5).light_ring(), 0.0);
        let wide = (3.5_f64.powi(3) / 1.5).sqrt();
        assert!((bounce(3.5).critical_impact() - wide).abs() < 1e-14);
        // The horizon is where f vanishes, on both sides of the throat.
        let b = bounce(1.2);
        for l in [1.6, -1.6] {
            assert!(b.lapse_squared(l).abs() < 1e-15);
        }
    }

    /// Without a throat it is Schwarzschild's black hole, in the same chart.
    #[test]
    fn without_a_throat_it_is_schwarzschilds_black_hole() {
        for orientation in [
            KerrSchildOrientation::Outgoing,
            KerrSchildOrientation::Ingoing,
        ] {
            let hole = Schwarzschild::new(1.0, orientation);
            let bounce = Wormhole {
                throat_radius: 0.0,
                shape: WormholeShape::BlackBounce {
                    mass: 1.0,
                    orientation,
                },
                side: WormholeSide::Near,
            };
            let k = [-1.2, 0.3, 0.9, -0.5];
            for r in [0.7, 2.0, 3.0, 40.0] {
                let x = [1.0, 0.36 * r, -0.48 * r, 0.8 * r];
                let pairs = [
                    (hole.metric(&x), bounce.metric(&x)),
                    (hole.inverse_metric(&x), bounce.inverse_metric(&x)),
                    (
                        [hole.geodesic_acceleration(&x, &k); 4],
                        [bounce.geodesic_acceleration(&x, &k); 4],
                    ),
                ];
                for (want, got) in pairs {
                    for (w, g) in want.iter().flatten().zip(got.iter().flatten()) {
                        assert!((w - g).abs() < 1e-13 * (1.0 + w.abs()), "{r}: {g} vs {w}");
                    }
                }
                assert_eq!(
                    hole.inside_horizon(&x, 1e-3),
                    bounce.inside_horizon(&x, 1e-3)
                );
            }
        }
    }
}
