//! Traversable wormholes (Showcase Demo 5): two flat universes joined by a
//! throat, in one chart that runs through it.
//!
//! The first two shapes are static, with clocks that run alike everywhere:
//!
//! ```text
//!   ds² = −dt² + dl² + r(l)² (dθ² + sin²θ dφ²)
//! ```
//!
//! l is the proper distance from the throat, positive on one side and
//! negative on the other; 2πr(l) is the circumference of the sphere at l.
//!
//! - *Ellis*: r = √(ρ² + l²)
//!   ([Ellis 1973](https://doi.org/10.1063/1.1666161); Morris and Thorne's
//!   teaching example, [1988](https://doi.org/10.1119/1.15620)).
//! - *Interstellar*, the wormhole of the film: a cylinder r = ρ for |l| ≤ a,
//!   joined to r = ρ + M (x atan x − ½ ln(1 + x²)), x = 2(|l| − a)/(πM)
//!   ([James, von Tunzelmann, Franklin and Thorne 2015](https://arxiv.org/abs/1502.03809),
//!   eq. 5, their "Dneg" wormhole). M sets how gently the mouth opens: they
//!   describe it by the lensing width W = 1.42953 M.
//!
//! The third, the *black bounce*, is Ellis's shape with the pull of a mass,
//! which makes it a black hole while the throat is narrow
//! ([`black_bounce`](crate::black_bounce)).
//!
//! # The chart through the throat
//!
//! (l, θ, φ) has poles, where a ray's φ turns arbitrarily fast. This chart
//! has none: each side of the throat is one *sheet* of Cartesian
//! coordinates x⃗ = R n⃗ with R = ρ + |l|, so the throat is the sphere
//! |x⃗| = ρ of both sheets, and both have the same metric:
//!
//! ```text
//!   g_ij = A δ_ij + B x_i x_j,   A = (r/R)²,  B = (1 − A)/R².
//! ```
//!
//! A ray that steps to R < ρ has passed the throat: [`Wormhole`]'s
//! [`change_sheet`](crate::MetricProvider::change_sheet) moves it to the
//! other sheet, at R' = 2ρ − R, moving outward there. Until then the metric
//! continues analytically below ρ (l = R − ρ < 0), so the step that crosses
//! needs no care of its own. The other sheet's coordinates are mirrored
//! along x: a traveller who flies in along x comes out along x, with the
//! same direction and the same "up" in coordinates, and right stays right
//! (the change of sheet turns the sphere of directions inside out, a
//! mirroring, and the mirror along x undoes it).

use crate::black_bounce::{BlackBounce, Jet, Potential};
use crate::{
    Chart, Christoffel, ChristoffelSymbols, ETA, KerrSchildOrientation, Mat4, MetricDerivatives,
    MetricJet2, MetricProvider, TracingDirection, Vec4, spatial_norm,
};

/// Lensing width W over the length M of the interstellar shape: how much the
/// radius r has grown from ρ where the mouth's embedding has turned from
/// vertical to 45°, r′ = 1/√2 (James et al. 2015, eq. 7).
pub const LENSING_WIDTH_OVER_M: f64 = 1.42953;

/// The share of the distance to the edge of the throat region that one step
/// may cover (`step_cap`), and the share of the region's own scale it may
/// always cover.
pub const FEATURE_SHARE: f64 = 0.5;

/// The least radial speed `step_cap` divides by: a ray that runs round the
/// throat takes longer steps than one that runs through it, but not
/// unboundedly long ones.
pub const LEAST_RADIAL_SPEED: f64 = 0.1;

/// How the sphere's radius r depends on the distance l from the throat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WormholeShape {
    /// r = √(ρ² + l²).
    Ellis,
    /// The film's wormhole: a tunnel of length 2 × `half_length`, then a
    /// mouth that opens over the length `lensing_mass` (M).
    Interstellar { half_length: f64, lensing_mass: f64 },
    /// Ellis's r(l) with the pull of a mass m: Simpson and Visser's black
    /// bounce, a black hole while ρ ≤ 2m and a wormhole beyond
    /// ([`black_bounce`](crate::black_bounce)). The orientation is that of
    /// the chart where it has a horizon; [`Wormhole::for_direction`] sets it.
    BlackBounce {
        mass: f64,
        orientation: KerrSchildOrientation,
    },
}

/// The side of the throat a scene's coordinates are given on, the camera's:
/// a [`Wormhole`]'s rays start there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WormholeSide {
    #[default]
    Near,
    Far,
}

/// A wormhole with its throat at the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wormhole {
    /// ρ, the throat's radius: its circumference over 2π.
    pub throat_radius: f64,
    pub shape: WormholeShape,
    pub side: WormholeSide,
}

/// r(l) and its first two derivatives.
#[derive(Clone, Copy, Debug)]
struct Profile {
    r: f64,
    dr: f64,
    d2r: f64,
}

impl Wormhole {
    /// The circumference radius r(l) of the sphere at proper distance `l`
    /// from the throat.
    pub fn circumference_radius(&self, l: f64) -> f64 {
        self.profile(l).r
    }

    /// The black bounce this wormhole is, if it is one.
    pub fn black_bounce(&self) -> Option<BlackBounce> {
        match self.shape {
            WormholeShape::BlackBounce { mass, orientation } => Some(BlackBounce {
                throat: self.throat_radius,
                mass,
                orientation,
            }),
            _ => None,
        }
    }

    /// What the reports call this spacetime.
    pub fn kind_name(&self) -> &'static str {
        match self.black_bounce() {
            Some(b) if b.has_horizon() => "black_bounce (black hole)",
            Some(_) => "black_bounce (wormhole)",
            None => "wormhole",
        }
    }

    /// The scene's unit of length: ρ, or the mass of a black bounce, whose
    /// throat may be as narrow as it likes.
    pub fn length_unit(&self) -> f64 {
        self.black_bounce().map_or(self.throat_radius, |b| b.mass)
    }

    /// The same wormhole in the chart that direction needs.
    pub fn for_direction(mut self, direction: TracingDirection) -> Self {
        if let WormholeShape::BlackBounce { orientation, .. } = &mut self.shape {
            *orientation = KerrSchildOrientation::for_direction(direction);
        }
        self
    }

    /// Half the length of the tunnel of constant radius: 0 but for the
    /// interstellar shape.
    pub fn half_length(&self) -> f64 {
        match self.shape {
            WormholeShape::Ellis | WormholeShape::BlackBounce { .. } => 0.0,
            WormholeShape::Interstellar { half_length, .. } => half_length,
        }
    }

    /// The length over which the mouth opens: M, or ρ for Ellis.
    fn opening(&self) -> f64 {
        match self.shape {
            WormholeShape::Ellis | WormholeShape::BlackBounce { .. } => self.throat_radius,
            WormholeShape::Interstellar { lensing_mass, .. } => {
                lensing_mass.min(self.throat_radius)
            }
        }
    }

    fn profile(&self, l: f64) -> Profile {
        let rho = self.throat_radius;
        match self.shape {
            WormholeShape::Ellis | WormholeShape::BlackBounce { .. } => {
                let r = rho.hypot(l);
                Profile {
                    r,
                    dr: l / r,
                    d2r: rho * rho / (r * r * r),
                }
            }
            WormholeShape::Interstellar {
                half_length,
                lensing_mass: m,
            } => {
                let beyond = l.abs() - half_length;
                if beyond <= 0.0 {
                    return Profile {
                        r: rho,
                        dr: 0.0,
                        d2r: 0.0,
                    };
                }
                let per_l = std::f64::consts::FRAC_2_PI / m;
                let x = per_l * beyond;
                Profile {
                    r: rho + m * (x * x.atan() - 0.5 * (x * x).ln_1p()),
                    dr: std::f64::consts::FRAC_2_PI * x.atan() * l.signum(),
                    d2r: std::f64::consts::FRAC_2_PI * per_l / (1.0 + x * x),
                }
            }
        }
    }

    /// The profile at coordinate radius `radius`: l = R − ρ, which runs on
    /// below the throat until the ray changes sheets.
    fn at_radius(&self, radius: f64) -> Profile {
        self.profile(radius - self.throat_radius)
    }

    /// (A, B) of g_ij = A δ_ij + B x_i x_j, or of the inverse with r and R
    /// exchanged in A.
    fn isotropic(a: f64, radius: f64) -> (f64, f64) {
        (a, (1.0 - a) / (radius * radius))
    }

    /// The black bounce's block of −f, P and Q (`tt`, `tl`, `ll`), or of its
    /// inverse, with the sphere's (r/R)² or its inverse in `a`.
    fn assemble_bounce(x: &Vec4, radius: f64, [tt, tl, ll]: [f64; 3], a: f64) -> Mat4 {
        let mut g = Self::assemble(x, (a, (ll - a) / (radius * radius)));
        g[0][0] = tt;
        for i in 1..4 {
            g[0][i] = tl * x[i] / radius;
            g[i][0] = g[0][i];
        }
        g
    }

    fn assemble(x: &Vec4, (a, b): (f64, f64)) -> Mat4 {
        let mut g = ETA;
        for i in 1..4 {
            for j in 1..4 {
                g[i][j] = b * x[i] * x[j] + if i == j { a } else { 0.0 };
            }
        }
        g
    }
}

impl MetricProvider for Wormhole {
    fn chart(&self) -> Chart {
        match self.black_bounce() {
            Some(b) if b.has_horizon() => Chart::KerrSchild(b.orientation),
            _ => Chart::Cartesian,
        }
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        let radius = spatial_norm(x);
        let u = self.at_radius(radius).r / radius;
        if let Some(b) = self.black_bounce() {
            let Potential { f, p, q } = b.potential(radius - self.throat_radius);
            return Self::assemble_bounce(x, radius, [-f.v, p.v, q.v], u * u);
        }
        Self::assemble(x, Self::isotropic(u * u, radius))
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        let radius = spatial_norm(x);
        let u = radius / self.at_radius(radius).r;
        if let Some(b) = self.black_bounce() {
            let Potential { f, p, q } = b.potential(radius - self.throat_radius);
            return Self::assemble_bounce(x, radius, [-q.v, p.v, f.v], u * u);
        }
        Self::assemble(x, Self::isotropic(u * u, radius))
    }

    /// With n⃗ = x⃗/R, v_R = n⃗·k⃗ and k⃗_⊥ = k⃗ − v_R n⃗:
    /// a⃗ = (r r′ − R) |k⃗_⊥|²/R² n⃗ + 2 v_R (1 − R r′/r) k⃗_⊥/R, and aᵗ = 0.
    /// The two brackets are −ρ and ρ(ρ − l)/r² for Ellis, written without
    /// the differences of nearly equal numbers they have far out. A black
    /// bounce adds its mass's pull to Ellis's, and weakens the centrifugal
    /// push by f: f l − R = −ρ − (2m/r) l.
    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        let radius = spatial_norm(x);
        let rho = self.throat_radius;
        let p = self.at_radius(radius);
        let (centrifugal, coriolis) = match self.shape {
            WormholeShape::Ellis => (-rho, rho * (2.0 * rho - radius) / (p.r * p.r)),
            WormholeShape::Interstellar { .. } => (p.r * p.dr - radius, 1.0 - radius * p.dr / p.r),
            WormholeShape::BlackBounce { mass, .. } => (
                -rho - 2.0 * mass / p.r * (radius - rho),
                rho * (2.0 * rho - radius) / (p.r * p.r),
            ),
        };
        let n = [x[1] / radius, x[2] / radius, x[3] / radius];
        let v = n[0] * k[1] + n[1] * k[2] + n[2] * k[3];
        let across = [k[1] - v * n[0], k[2] - v * n[1], k[3] - v * n[2]];
        let q2 = across.iter().map(|c| c * c).sum::<f64>();
        let mut radial = centrifugal * q2 / (radius * radius);
        let turn = 2.0 * v * coriolis / radius;
        let mut time = 0.0;
        if let Some(b) = self.black_bounce() {
            let potential = b.potential(radius - rho);
            let (t, l) = BlackBounce::pull(&potential, k[0], v);
            // The centrifugal force r r′ω² drives t as well where P ≠ 0.
            time = t + potential.p.v * (radius - rho) * q2 / (radius * radius);
            radial += l;
        }
        [
            time,
            radial * n[0] + turn * across[0],
            radial * n[1] + turn * across[1],
            radial * n[2] + turn * across[2],
        ]
    }

    fn valid(&self, x: &Vec4) -> bool {
        x.iter().all(|c| c.is_finite()) && spatial_norm(x) > 0.0
    }

    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        let at_rest = self
            .black_bounce()
            .is_none_or(|b| b.lapse_squared(spatial_norm(x) - self.throat_radius) > 0.0);
        at_rest.then_some([1.0, 0.0, 0.0, 0.0])
    }

    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        self.black_bounce()
            .and_then(|b| b.horizon())
            .is_some_and(|l| spatial_norm(x) - self.throat_radius < l * (1.0 - delta))
    }

    /// Two caps. The first keeps every stage of a step that dives through
    /// the throat at R ≥ ρ/2, away from the chart's centre (the speed
    /// |dR/dt| is at most 1): the ray changes sheets after the step. The
    /// second keeps a step from jumping over the edge of the tunnel
    /// (|l| = a), where the mouth opens within a short distance: a step
    /// covers at most half the way to it plus half the opening's length.
    /// A black bounce, whose throat may have no width, takes one: half of R.
    fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        let radius = spatial_norm(x);
        if self.black_bounce().is_some() {
            return Some(0.5 * radius);
        }
        let l = radius - self.throat_radius;
        let dive = (l + 0.5 * self.throat_radius).max(0.5 * self.opening());
        let radial_speed =
            ((x[1] * motion[0] + x[2] * motion[1] + x[3] * motion[2]) / radius).abs();
        let feature = FEATURE_SHARE * ((l.abs() - self.half_length()).abs() + self.opening());
        Some(dive.min(feature / radial_speed.max(LEAST_RADIAL_SPEED)))
    }

    fn change_sheet(&self, x: &Vec4, k: &Vec4) -> Option<(Vec4, Vec4)> {
        let radius = spatial_norm(x);
        // Not `radius >= …`: an invalid position stays where it is. And no
        // ray passes a throat behind a horizon: it has ended there.
        if radius.is_nan()
            || radius >= self.throat_radius
            || radius == 0.0
            || self.black_bounce().is_some_and(|b| b.has_horizon())
        {
            return None;
        }
        let beyond = 2.0 * self.throat_radius - radius;
        let scale = beyond / radius;
        let n = [x[1] / radius, x[2] / radius, x[3] / radius];
        let v = n[0] * k[1] + n[1] * k[2] + n[2] * k[3];
        // The angular velocity k⃗_⊥/R carries over, the radial one turns
        // round: k⃗' = (k⃗ − v n⃗) R'/R − v n⃗.
        let turned: [f64; 3] = std::array::from_fn(|i| (k[i + 1] - v * n[i]) * scale - v * n[i]);
        Some((
            [x[0], -x[1] * scale, x[2] * scale, x[3] * scale],
            [k[0], -turned[0], turned[1], turned[2]],
        ))
    }

    fn behind_throat(&self, x: &Vec4) -> bool {
        spatial_norm(x) < self.throat_radius
    }

    fn horizon_gravity(&self) -> Option<f64> {
        self.black_bounce().and_then(|b| b.surface_gravity())
    }

    /// Light a black bounce has caged ([`BlackBounce::is_caged`]): its angular
    /// momentum is r² times the angular velocity |k⃗_⊥|/R.
    fn trapped_at_horizon(&self, x: &Vec4, k: &Vec4, energy: f64) -> bool {
        let Some(b) = self.black_bounce() else {
            return false;
        };
        let radius = spatial_norm(x);
        let l = radius - self.throat_radius;
        let v = (x[1] * k[1] + x[2] * k[2] + x[3] * k[3]) / radius;
        let across = (1..4)
            .map(|i| (k[i] - v * x[i] / radius).powi(2))
            .sum::<f64>()
            .sqrt();
        b.is_caged(
            l,
            energy,
            self.at_radius(radius).r.powi(2) * across / radius,
        )
    }

    fn starts_on_far_side(&self) -> bool {
        self.side == WormholeSide::Far
    }
}

impl Christoffel for Wormhole {
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        let jet = self.metric_jet2(x);
        let mut gamma = [[[0.0; 4]; 4]; 4];
        for (mu, gamma_mu) in gamma.iter_mut().enumerate() {
            for (al, row) in gamma_mu.iter_mut().enumerate() {
                for (be, out) in row.iter_mut().enumerate() {
                    *out = (0..4)
                        .map(|nu| {
                            0.5 * jet.g_inv[mu][nu]
                                * (jet.dg[al][nu][be] + jet.dg[be][nu][al] - jet.dg[nu][al][be])
                        })
                        .sum();
                }
            }
        }
        gamma
    }
}

impl MetricDerivatives for Wormhole {
    /// The chain rule through A(R) and B(R) = (Q − A)/R², and for a black
    /// bounce g_tt = −f and g_ti = D(R) x_i, D = P/R: ∂_k f = f′ n_k and
    /// ∂_k ∂_l f = f″ n_k n_l + f′/R (δ_kl − n_k n_l).
    fn metric_jet2(&self, x: &Vec4) -> MetricJet2 {
        let radius = spatial_norm(x);
        let p = self.at_radius(radius);
        let (r1, r2) = (radius, radius * radius);
        let u = p.r / r1;
        let du = (p.dr - u) / r1;
        let d2u = (p.d2r - 2.0 * du) / r1;
        let a = u * u;
        let da = 2.0 * u * du;
        let d2a = 2.0 * (du * du + u * d2u);
        let constant = |v| Jet { v, d: 0.0, d2: 0.0 };
        let Potential { f, p: shift, q } = self.black_bounce().map_or(
            Potential {
                f: constant(1.0),
                p: constant(0.0),
                q: constant(1.0),
            },
            |b| b.potential(radius - self.throat_radius),
        );
        let b = (q.v - a) / r2;
        let db = (q.d - da - 2.0 * r1 * b) / r2;
        let d2b = (q.d2 - d2a - 2.0 * b - 4.0 * r1 * db) / r2;
        let c = shift.v / r1;
        let dc = (shift.d - c) / r1;
        let d2c = (shift.d2 - 2.0 * dc) / r1;

        let delta = |i: usize, j: usize| if i == j { 1.0 } else { 0.0 };
        let n = [0.0, x[1] / r1, x[2] / r1, x[3] / r1];
        let second = |d1: f64, d2: f64, k: usize, l: usize| {
            d2 * n[k] * n[l] + d1 / r1 * (delta(k, l) - n[k] * n[l])
        };
        let mut dg = [[[0.0; 4]; 4]; 4];
        let mut d2g = [[[[0.0; 4]; 4]; 4]; 4];
        for k in 1..4 {
            dg[k][0][0] = -f.d * n[k];
            for l in 1..4 {
                d2g[k][l][0][0] = -second(f.d, f.d2, k, l);
            }
            for i in 1..4 {
                dg[k][0][i] = dc * n[k] * x[i] + c * delta(k, i);
                dg[k][i][0] = dg[k][0][i];
                for l in 1..4 {
                    d2g[k][l][0][i] = second(dc, d2c, k, l) * x[i]
                        + dc * (n[k] * delta(l, i) + n[l] * delta(k, i));
                    d2g[k][l][i][0] = d2g[k][l][0][i];
                }
            }
        }
        for i in 1..4 {
            for j in 1..4 {
                // ∂_k (x_i x_j)
                let dxx = |k: usize| delta(k, i) * x[j] + x[i] * delta(k, j);
                for k in 1..4 {
                    dg[k][i][j] = da * n[k] * delta(i, j) + db * n[k] * x[i] * x[j] + b * dxx(k);
                    for l in 1..4 {
                        d2g[k][l][i][j] = second(da, d2a, k, l) * delta(i, j)
                            + second(db, d2b, k, l) * x[i] * x[j]
                            + db * (n[k] * dxx(l) + n[l] * dxx(k))
                            + b * (delta(k, i) * delta(l, j) + delta(l, i) * delta(k, j));
                    }
                }
            }
        }
        MetricJet2 {
            g: self.metric(x),
            g_inv: self.inverse_metric(x),
            dg,
            d2g,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inner;

    fn shapes() -> [Wormhole; 6] {
        let at = |throat_radius, shape| Wormhole {
            throat_radius,
            shape,
            side: WormholeSide::Near,
        };
        [
            at(2.0, WormholeShape::Ellis),
            at(
                2.0,
                WormholeShape::Interstellar {
                    half_length: 0.02,
                    lensing_mass: 0.5,
                },
            ),
            at(
                1.0,
                WormholeShape::Interstellar {
                    half_length: 1.5,
                    lensing_mass: 0.2,
                },
            ),
            // With a horizon, both charts, and without.
            at(1.5, bounce(1.0, KerrSchildOrientation::Outgoing)),
            at(1.5, bounce(1.0, KerrSchildOrientation::Ingoing)),
            at(2.0, bounce(0.8, KerrSchildOrientation::Outgoing)),
        ]
    }

    fn bounce(mass: f64, orientation: KerrSchildOrientation) -> WormholeShape {
        WormholeShape::BlackBounce { mass, orientation }
    }

    /// The shapes a ray can pass through.
    fn open_shapes() -> Vec<Wormhole> {
        let mut open = shapes().to_vec();
        open.retain(|w| w.black_bounce().is_none_or(|b| !b.has_horizon()));
        assert_eq!(open.len(), 4);
        open
    }

    /// Points on both sides of the throat radius, as the trial stages of a
    /// crossing step see them, and far out.
    fn points(w: &Wormhole) -> Vec<Vec4> {
        let n = [0.36, -0.48, 0.8];
        [0.55, 0.9, 1.0001, 1.7, 3.1, 9.0, 400.0]
            .iter()
            .map(|s| {
                let r = s * w.throat_radius;
                [1.0, r * n[0], r * n[1], r * n[2]]
            })
            .collect()
    }

    const K: Vec4 = [-1.2, 0.3, 0.9, -0.5];

    #[test]
    fn inverse_and_acceleration_match_the_metric() {
        for w in shapes() {
            for x in points(&w) {
                let (g, inv) = (w.metric(&x), w.inverse_metric(&x));
                for i in 0..4 {
                    for j in 0..4 {
                        let e: f64 = (0..4).map(|m| g[i][m] * inv[m][j]).sum();
                        let want = if i == j { 1.0 } else { 0.0 };
                        assert!((e - want).abs() < 1e-12, "{w:?} {x:?}: {e}");
                    }
                }
                let gamma = w.christoffel(&x);
                let a = w.geodesic_acceleration(&x, &K);
                for mu in 0..4 {
                    let (mut sum, mut scale) = (0.0, 1e-300_f64);
                    for al in 0..4 {
                        for be in 0..4 {
                            let term = gamma[mu][al][be] * K[al] * K[be];
                            sum -= term;
                            scale = scale.max(term.abs());
                        }
                    }
                    assert!(
                        (a[mu] - sum).abs() <= 1e-10 * scale,
                        "{w:?} {x:?} {mu}: {} vs {sum}",
                        a[mu]
                    );
                }
            }
        }
    }

    #[test]
    fn derivatives_match_finite_differences() {
        for w in shapes() {
            for x in points(&w) {
                let jet = w.metric_jet2(&x);
                let h = 1e-4 * w.throat_radius.min(w.opening());
                for k in 1..4 {
                    let (mut up, mut down) = (x, x);
                    up[k] += h;
                    down[k] -= h;
                    let (gu, gd) = (w.metric(&up), w.metric(&down));
                    let (ju, jd) = (w.metric_jet2(&up), w.metric_jet2(&down));
                    for i in 0..4 {
                        for j in 0..4 {
                            let d = (gu[i][j] - gd[i][j]) / (2.0 * h);
                            assert!(
                                (jet.dg[k][i][j] - d).abs() < 1e-5 / w.opening(),
                                "{w:?} {x:?} d{k} g{i}{j}: {} vs {d}",
                                jet.dg[k][i][j]
                            );
                            for l in 1..4 {
                                let d2 = (ju.dg[l][i][j] - jd.dg[l][i][j]) / (2.0 * h);
                                assert!(
                                    (jet.d2g[k][l][i][j] - d2).abs() < 1e-4 / w.opening().powi(2),
                                    "{w:?} {x:?} d{k}d{l} g{i}{j}: {} vs {d2}",
                                    jet.d2g[k][l][i][j]
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// The change of sheets is an isometry that turns the motion outward,
    /// and undoing it (from the mirrored inside point) comes back.
    #[test]
    fn changing_sheets_keeps_the_norm_and_turns_outward() {
        for w in open_shapes() {
            let r = 0.8 * w.throat_radius;
            let x = [3.0, 0.36 * r, -0.48 * r, 0.8 * r];
            let k = [-1.0, -0.4, 0.5, -0.9];
            let (y, q) = w.change_sheet(&x, &k).expect("inside the throat");
            assert!((spatial_norm(&y) - 1.2 * w.throat_radius).abs() < 1e-14);
            let before = inner(&w.metric(&x), &k, &k);
            let after = inner(&w.metric(&y), &q, &q);
            assert!((before - after).abs() < 1e-13, "{before} vs {after}");
            let rate =
                |x: &Vec4, k: &Vec4| (x[1] * k[1] + x[2] * k[2] + x[3] * k[3]) / spatial_norm(x);
            assert!((rate(&x, &k) + rate(&y, &q)).abs() < 1e-14);
            assert_eq!((y[0], q[0]), (x[0], k[0]));
            assert_eq!(w.change_sheet(&y, &q), None);
        }
    }

    /// A traveller along −x comes out along −x, on the other side.
    #[test]
    fn the_axis_runs_straight_through() {
        for w in open_shapes() {
            let r = 0.9 * w.throat_radius;
            let (y, q) = w
                .change_sheet(&[0.0, r, 0.0, 0.0], &[-1.0, -1.0, 0.0, 0.0])
                .unwrap();
            assert!((y[1] + 1.1 * w.throat_radius).abs() < 1e-14);
            assert_eq!((q[1], y[2], y[3]), (-1.0, 0.0, 0.0));
        }
    }

    #[test]
    fn both_shapes_flatten_far_out() {
        for w in shapes() {
            assert_eq!(w.circumference_radius(0.0), w.throat_radius);
            let slope = w.profile(1e6).dr;
            assert!((slope - 1.0).abs() < 1e-5, "{slope}");
            assert_eq!(w.circumference_radius(3.0), w.circumference_radius(-3.0));
        }
    }
}
