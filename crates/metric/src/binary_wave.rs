//! The gravitational wave of two equal masses on a circular orbit, to leading
//! order far from the pair: the f64 reference of the lattice demo's wave mode
//! (`crates/render/shaders/env_lattice_wave.wgsl`).
//!
//! This is no metric provider: nothing traces rays through the wave. It is
//! the quadrupole formula (Flanagan & Hughes 2005,
//! [arXiv:gr-qc/0501041](https://arxiv.org/abs/gr-qc/0501041), section 4),
//!
//! ```text
//! h_ij = (2/r) [P Q″ P + ½ P (n·Q″·n)]_ij    at the retarded time t − r,
//! ```
//!
//! with `n = x/r`, `P = 1 − n n` the projector across the line of travel and
//! `Q″` the second time derivative of the pair's mass quadrupole. It holds
//! beyond about [`BinaryWave::near_zone_radius`]. With
//! [`BinaryWave::inspiral`] the orbit shrinks as the wave carries energy away
//! (Peters 1964,
//! [doi:10.1103/PhysRev.136.B1224](https://doi.org/10.1103/PhysRev.136.B1224)).

/// The separation, in units of the total mass, at which a shrinking orbit is
/// stopped: the last orbits and the merger are beyond these formulas.
pub const LAST_SEPARATION: f64 = 6.0;

/// Two equal masses circling each other in the x-y plane about the origin,
/// on the x axis at t = 0 and turning from x to y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BinaryWave {
    /// The pair's total mass M; each hole has M/2.
    pub total_mass: f64,
    /// The distance between the holes, d, at t = 0.
    pub separation: f64,
    /// Whether the orbit shrinks as the wave carries energy away; without it
    /// the orbit is a circle for ever.
    pub inspiral: bool,
}

/// The orbit at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitState {
    /// The angle of the first hole from the x axis, in radians.
    pub phase: f64,
    /// The distance between the holes.
    pub separation: f64,
}

impl BinaryWave {
    /// The orbital angular frequency at separation `d`: Ω² = M/d³.
    fn omega_at(&self, d: f64) -> f64 {
        (self.total_mass / (d * d * d)).sqrt()
    }

    /// The orbital angular frequency at t = 0. The wave has twice it.
    pub fn omega(&self) -> f64 {
        self.omega_at(self.separation)
    }

    /// The wavelength of the wave the opening orbit sends out: π/Ω.
    pub fn wavelength(&self) -> f64 {
        std::f64::consts::PI / self.omega()
    }

    /// The opening wavelength / 2π, 1/(2Ω): the formula describes the wave
    /// well beyond it and not at all within it.
    pub fn near_zone_radius(&self) -> f64 {
        0.5 / self.omega()
    }

    /// The time from t = 0 to the merger of two shrinking point masses:
    /// τ = 5 d⁴ / (256 μ M²), with μ = M/4.
    pub fn merger_time(&self) -> f64 {
        5.0 * self.separation.powi(4) / (64.0 * self.total_mass.powi(3))
    }

    /// (d_last/d)⁴: what is left of the merger time when the orbit is stopped.
    fn last_fraction(&self) -> f64 {
        (LAST_SEPARATION * self.total_mass / self.separation)
            .powi(4)
            .min(1.0)
    }

    /// When a shrinking orbit reaches [`LAST_SEPARATION`] and is stopped.
    pub fn end_time(&self) -> f64 {
        self.merger_time() * (1.0 - self.last_fraction())
    }

    /// The orbit at time `t`, held at its end once it has been stopped.
    pub fn orbit(&self, t: f64) -> OrbitState {
        let omega = self.omega();
        if !self.inspiral {
            return OrbitState {
                phase: omega * t,
                separation: self.separation,
            };
        }
        let tau = self.merger_time();
        let s = (1.0 - t / tau).max(self.last_fraction());
        OrbitState {
            phase: 1.6 * omega * tau * (1.0 - s.powf(0.625)),
            separation: self.separation * s.powf(0.25),
        }
    }

    /// `q = 2μM/d = M²/(2d)`, the size of `Q″`: the strain's amplitude at
    /// distance r, seen from above the orbit, is 2q/r = 4μΩ²d²/r.
    fn quadrupole_at(&self, d: f64) -> f64 {
        self.total_mass * self.total_mass / (2.0 * d)
    }

    /// The strain's amplitude A at distance `r` above the opening orbit.
    pub fn amplitude(&self, r: f64) -> f64 {
        2.0 * self.quadrupole_at(self.separation) / r
    }

    /// `Q″` at (retarded) time `u`.
    fn quadrupole(&self, u: f64) -> [[f64; 3]; 3] {
        let o = self.orbit(u);
        let q = self.quadrupole_at(o.separation);
        let (s, c) = (2.0 * o.phase).sin_cos();
        [[-q * c, -q * s, 0.0], [-q * s, q * c, 0.0], [0.0, 0.0, 0.0]]
    }

    /// The strain h_ij at `x` and time `t`.
    pub fn strain(&self, x: [f64; 3], t: f64) -> [[f64; 3]; 3] {
        let r = norm(x);
        let n = x.map(|v| v / r);
        let q = self.quadrupole(t - r);
        let p: [[f64; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| f64::from(u8::from(i == j)) - n[i] * n[j])
        });
        let nqn = dot(n, apply(&q, n));
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let pqp: f64 = (0..3)
                    .flat_map(|k| (0..3).map(move |l| (k, l)))
                    .map(|(k, l)| p[i][k] * q[k][l] * p[l][j])
                    .sum();
                2.0 / r * (pqp + 0.5 * p[i][j] * nqn)
            })
        })
    }

    /// Where the lattice draws the dot at `x`, relative to `x`, before the
    /// magnification: `ξ = Q″n + ½ (n·Q″·n) n`.
    ///
    /// Along every sphere around the pair, neighbouring dots drawn at `x + ξ`
    /// are stretched apart by h/2, the wave's own relative change of distance,
    /// to first order in the wave (all the formula gives). The shift between one sphere and the next has no such
    /// meaning: the wave curves space, so no flat picture shows every
    /// distance at once.
    pub fn drawn_shift(&self, x: [f64; 3], t: f64) -> [f64; 3] {
        let r = norm(x);
        let n = x.map(|v| v / r);
        let qn = apply(&self.quadrupole(t - r), n);
        let nqn = dot(n, qn);
        std::array::from_fn(|i| qn[i] + 0.5 * nqn * n[i])
    }

    /// The largest [`Self::drawn_shift`] over the wave's life, 3q/2.
    pub fn max_shift(&self) -> f64 {
        1.5 * self.quadrupole_at(self.smallest_separation())
    }

    /// The wavelength sent out at the smallest separation of the wave's life.
    pub fn shortest_wavelength(&self) -> f64 {
        std::f64::consts::PI / self.omega_at(self.smallest_separation())
    }

    /// How much [`Self::drawn_shift`] changes per unit of distance outward, at
    /// most: 2Ω · 3q/2. Magnified past 1, the drawn lattice would fold over
    /// itself.
    pub fn max_shear(&self) -> f64 {
        2.0 * self.omega_at(self.smallest_separation()) * self.max_shift()
    }

    fn smallest_separation(&self) -> f64 {
        if self.inspiral {
            self.separation.min(LAST_SEPARATION * self.total_mass)
        } else {
            self.separation
        }
    }

    /// `t` reduced for an f32 shader: by the orbit's period, or held at the
    /// end of a shrinking orbit.
    pub fn reduced_time(&self, t: f64) -> f64 {
        if self.inspiral {
            t.min(self.end_time())
        } else {
            t.rem_euclid(std::f64::consts::TAU / self.omega())
        }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn apply(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    m.map(|row| dot(row, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAIR: BinaryWave = BinaryWave {
        total_mass: 1.0,
        separation: 10.0,
        inspiral: false,
    };

    /// Points and times around the pair, on no axis of symmetry.
    fn samples() -> impl Iterator<Item = ([f64; 3], f64)> {
        (0..60).map(|i| {
            let a = f64::from(i);
            let (r, theta, phi) = (40.0 + 5.0 * a, 0.1 + 0.05 * a, 1.7 * a);
            (
                [
                    r * theta.sin() * phi.cos(),
                    r * theta.sin() * phi.sin(),
                    r * theta.cos(),
                ],
                13.0 * a,
            )
        })
    }

    /// The unit vectors of growing polar angle and azimuth at `x`.
    fn sphere_frame(x: [f64; 3]) -> ([f64; 3], [f64; 3], f64, f64) {
        let r = norm(x);
        let theta = (x[2] / r).acos();
        let phi = x[1].atan2(x[0]);
        (
            [
                theta.cos() * phi.cos(),
                theta.cos() * phi.sin(),
                -theta.sin(),
            ],
            [-phi.sin(), phi.cos(), 0.0],
            theta,
            phi,
        )
    }

    /// The tensor form gives the textbook polarisations of a circular pair:
    /// amplitude 4μΩ²d²/r, (1 + cos²ι)/2 and cos ι, at twice the orbital
    /// phase, with the overall sign in which space is squeezed along the line
    /// joining the masses.
    #[test]
    fn the_strain_has_the_textbook_polarisations() {
        for (x, t) in samples() {
            let h = PAIR.strain(x, t);
            let (e_theta, e_phi, iota, phi) = sphere_frame(x);
            let r = norm(x);
            let plus = 0.5 * (dot(e_theta, apply(&h, e_theta)) - dot(e_phi, apply(&h, e_phi)));
            let cross = dot(e_theta, apply(&h, e_phi));
            let mu = 0.25;
            let a = 4.0 * mu * PAIR.omega().powi(2) * PAIR.separation.powi(2) / r;
            assert!((a - PAIR.amplitude(r)).abs() < 1e-15);
            let arg = 2.0 * (PAIR.omega() * (t - r) - phi);
            let c = iota.cos();
            let want_plus = -a * 0.5 * (1.0 + c * c) * arg.cos();
            let want_cross = -a * c * arg.sin();
            assert!((plus - want_plus).abs() < 1e-14, "{plus} {want_plus}");
            assert!((cross - want_cross).abs() < 1e-14, "{cross} {want_cross}");
        }
    }

    /// `Q″` is the second time derivative of the two masses' quadrupole.
    #[test]
    fn the_source_is_the_pairs_mass_quadrupole() {
        // Σ m x_i x_j less its trace: both holes of mass 1/2 at ±d/2.
        let quadrupole = |t: f64| -> [[f64; 3]; 3] {
            let o = PAIR.orbit(t);
            let p = [
                0.5 * o.separation * o.phase.cos(),
                0.5 * o.separation * o.phase.sin(),
                0.0,
            ];
            std::array::from_fn(|i| {
                std::array::from_fn(|j| p[i] * p[j] - f64::from(u8::from(i == j)) * dot(p, p) / 3.0)
            })
        };
        let dt = 0.05;
        for t in [0.0, 7.0, 31.0, 90.0] {
            let (a, b, c) = (quadrupole(t - dt), quadrupole(t), quadrupole(t + dt));
            let want = PAIR.quadrupole(t);
            for i in 0..3 {
                for j in 0..3 {
                    let got = (a[i][j] - 2.0 * b[i][j] + c[i][j]) / (dt * dt);
                    assert!((got - want[i][j]).abs() < 1e-6, "{got} {}", want[i][j]);
                }
            }
        }
    }

    /// The claim the demo page makes: along a sphere around the pair, the
    /// drawn dots are stretched and sheared by h/2, to first order.
    #[test]
    fn dots_along_a_sphere_are_drawn_apart_by_half_the_strain() {
        let step = 1e-3;
        for (x, t) in samples() {
            let r = norm(x);
            let h = PAIR.strain(x, t);
            let (e_theta, e_phi, ..) = sphere_frame(x);
            // dξ along the unit tangent e, by central difference on the sphere.
            let along = |e: [f64; 3]| -> [f64; 3] {
                let at = |s: f64| {
                    let y: [f64; 3] = std::array::from_fn(|i| x[i] + s * e[i]);
                    let k = r / norm(y);
                    PAIR.drawn_shift(y.map(|v| v * k), t)
                };
                let (a, b) = (at(-step), at(step));
                std::array::from_fn(|i| (b[i] - a[i]) / (2.0 * step))
            };
            let (dt, dp) = (along(e_theta), along(e_phi));
            for (got, want) in [
                (dot(dt, e_theta), dot(e_theta, apply(&h, e_theta))),
                (dot(dp, e_phi), dot(e_phi, apply(&h, e_phi))),
                (
                    0.5 * (dot(dt, e_phi) + dot(dp, e_theta)),
                    dot(e_theta, apply(&h, e_phi)),
                ),
            ] {
                assert!((got - 0.5 * want).abs() < 1e-9, "{got} {}", 0.5 * want);
            }
        }
    }

    /// The shrinking orbit loses energy at the rate the wave carries it off
    /// (Peters 1964: ḋ = −(64/5) μM²/d³), turns at Ω(d), and stops at 6 M.
    #[test]
    fn the_inspiral_follows_peters() {
        let pair = BinaryWave {
            inspiral: true,
            ..PAIR
        };
        let dt = 1e-3;
        for t in [-400.0, 0.0, 300.0, 600.0] {
            let (a, b, c) = (pair.orbit(t - dt), pair.orbit(t), pair.orbit(t + dt));
            let shrink = (c.separation - a.separation) / (2.0 * dt);
            let want = -64.0 / 5.0 * 0.25 / b.separation.powi(3);
            assert!((shrink / want - 1.0).abs() < 1e-6, "{shrink} {want}");
            let turn = (c.phase - a.phase) / (2.0 * dt);
            assert!((turn / pair.omega_at(b.separation) - 1.0).abs() < 1e-6);
        }
        let end = pair.end_time();
        assert!((pair.orbit(end).separation - 6.0).abs() < 1e-9);
        assert_eq!(pair.orbit(end + 50.0), pair.orbit(end + 500.0));
        assert_eq!(pair.reduced_time(end + 50.0), end);
        // Its wave is shortest at the stop: π · 6^1.5.
        assert!((pair.shortest_wavelength() - 46.171).abs() < 1e-3);
        assert_eq!(PAIR.shortest_wavelength(), PAIR.wavelength());
    }

    /// The energy the wave carries through a sphere, (1/32π) ∮ ḣ_ij ḣ_ij r² dΩ
    /// (Flanagan & Hughes, section 5.3), is the energy the shrinking orbit
    /// loses, with E = −μM/(2d): the wave and the inspiral agree.
    #[test]
    fn the_wave_carries_away_what_the_orbit_loses() {
        let (r, dt, n) = (500.0, 1e-3, 200);
        let mut flux = 0.0;
        for i in 0..n {
            for j in 0..n {
                let c = -1.0 + 2.0 * (f64::from(i) + 0.5) / f64::from(n);
                let phi = std::f64::consts::TAU * (f64::from(j) + 0.5) / f64::from(n);
                let s = (1.0 - c * c).sqrt();
                let x = [r * s * phi.cos(), r * s * phi.sin(), r * c];
                let (a, b) = (PAIR.strain(x, -dt), PAIR.strain(x, dt));
                let sum: f64 = (0..9)
                    .map(|k| ((b[k / 3][k % 3] - a[k / 3][k % 3]) / (2.0 * dt)).powi(2))
                    .sum();
                flux += sum * r * r * (4.0 * std::f64::consts::PI) / f64::from(n * n);
            }
        }
        flux /= 32.0 * std::f64::consts::PI;
        let pair = BinaryWave {
            inspiral: true,
            ..PAIR
        };
        let energy = |t: f64| -0.25 / (2.0 * pair.orbit(t).separation);
        let loss = -(energy(0.01) - energy(-0.01)) / 0.02;
        assert!((flux / loss - 1.0).abs() < 1e-3, "{flux} {loss}");
    }

    /// The bounds the validator relies on: no drawn shift, and no change of
    /// it from one sphere to the next, exceeds them.
    #[test]
    fn the_shift_stays_within_its_bounds() {
        for inspiral in [false, true] {
            let pair = BinaryWave { inspiral, ..PAIR };
            let mut largest: f64 = 0.0;
            for i in 0..4000 {
                let (r, t) = (40.0, 0.2 * f64::from(i));
                let x = [r, 0.0, 0.0];
                let (a, b) = (
                    pair.drawn_shift(x, t),
                    pair.drawn_shift([r + 0.01, 0.0, 0.0], t),
                );
                largest = largest.max(norm(a));
                let d: [f64; 3] = std::array::from_fn(|k| (b[k] - a[k]) / 0.01);
                assert!(
                    norm(d) <= pair.max_shear() * 1.02,
                    "{} {}",
                    norm(d),
                    pair.max_shear()
                );
            }
            assert!(largest <= pair.max_shift() * (1.0 + 1e-12));
            assert!(largest > pair.max_shift() * 0.98, "{largest}");
        }
    }

    /// Reducing the time by the orbit's period moves nothing.
    #[test]
    fn a_reduced_time_shows_the_same_wave() {
        let x = [60.0, 20.0, 10.0];
        let (a, b) = (
            PAIR.drawn_shift(x, 1e5),
            PAIR.drawn_shift(x, PAIR.reduced_time(1e5)),
        );
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < 1e-10);
        }
    }
}
