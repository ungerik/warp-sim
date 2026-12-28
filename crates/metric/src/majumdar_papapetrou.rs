//! Several black holes at rest: the Majumdar–Papapetrou solution.
//!
//! Black holes that each carry as much electric charge as their mass allows
//! (|Q| = M, "extremal") repel each other electrically exactly as strongly as
//! they attract each other gravitationally, so any number of them stays at
//! rest at any positions, and the spacetime around them is one formula
//! (Majumdar 1947, [doi:10.1103/PhysRev.72.390](https://doi.org/10.1103/PhysRev.72.390);
//! Papapetrou 1947, Proc. R. Irish Acad. A 51, 191,
//! [INSPIRE 4126](https://inspirehep.net/literature/4126); Hartle and Hawking 1972,
//! [doi:10.1007/BF01645696](https://doi.org/10.1007/BF01645696), who showed
//! that it describes black holes):
//!
//! ```text
//! ds² = −U⁻² dt² + U² (dx² + dy² + dz²),   U = 1 + Σᵢ mᵢ / |x⃗ − x⃗ᵢ|
//! ```
//!
//! U is harmonic (ΔU = 0 away from the centres), which is all the
//! Einstein–Maxwell equations ask of it. In these coordinates each horizon
//! is the single point x⃗ = x⃗ᵢ: a sphere of area 4π mᵢ² that the coordinates
//! squeeze into a point. A ray falling into hole i approaches x⃗ᵢ for ever
//! in coordinate time without reaching it, so the capture rule is a small
//! sphere around each centre ([`MajumdarPapapetrou::capture_radius`]).
//!
//! With one centre this is the extremal Reissner–Nordström black hole in
//! isotropic coordinates (areal radius R = ρ + m): light ring at ρ = m
//! (R = 2m), critical impact parameter 4m.
//!
//! Unlike Schwarzschild and Kerr this provider is written by hand, not
//! emitted by `metric-compiler`: the sum over a run-time number of centres
//! is a loop, and every tensor here is a few products of U and its
//! derivatives. The SymPy referee checks it like the others
//! (`referee/metrics/majumdar_papapetrou.json`).

use crate::{
    Chart, Christoffel, ChristoffelSymbols, Mat4, MetricDerivatives, MetricJet2, MetricProvider,
    Vec4,
};

/// Most holes one spacetime holds.
pub const MAX_CHARGED_HOLES: usize = 4;

/// The capture sphere of hole i has the isotropic radius `CAPTURE_FRACTION ·
/// mᵢ / cᵢ`, where `mᵢ / cᵢ` is the radius of the light ring the hole would
/// have if the other holes' potential were constant across it
/// (cᵢ = 1 + Σ_{j≠i} mⱼ / |x⃗ᵢ − x⃗ⱼ|). A ray from outside that reaches this
/// depth is far inside that light ring, where the other holes' tide is of
/// relative order `CAPTURE_FRACTION²`, and does not come out again. The
/// sphere of a hole m reaches a much smaller partner nearer than about
/// `CAPTURE_FRACTION · m`, which it would hide: the scene validator refuses
/// such a pair (`scene::charged_holes`).
pub const CAPTURE_FRACTION: f64 = 0.03;

/// How far a step may go, as a fraction of the distance to the nearest
/// centre.
const STEP_OVER_DISTANCE: f64 = 0.5;

/// One extremally charged black hole: its mass (and charge, |Q| = M) and
/// the point its horizon is squeezed into.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChargedHole {
    pub position: [f64; 3],
    pub mass: f64,
}

/// Why a set of holes is not a spacetime this provider serves.
#[derive(Clone, Debug, PartialEq)]
pub enum ChargedHolesError {
    /// Fewer than one hole or more than [`MAX_CHARGED_HOLES`].
    Count(usize),
    /// A mass that is not finite and positive.
    Mass { index: usize, mass: f64 },
    /// A position that is not finite.
    Position { index: usize },
    /// Two holes at one position.
    Coincident { first: usize, second: usize },
}

impl std::fmt::Display for ChargedHolesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Count(count) => write!(
                f,
                "needs between 1 and {MAX_CHARGED_HOLES} holes, got {count}"
            ),
            Self::Mass { index, mass } => {
                write!(
                    f,
                    "hole {index}: mass must be finite and positive, got {mass}"
                )
            }
            Self::Position { index } => write!(f, "hole {index}: position must be finite"),
            Self::Coincident { first, second } => {
                write!(f, "holes {first} and {second} are at the same position")
            }
        }
    }
}

impl std::error::Error for ChargedHolesError {}

/// The Majumdar–Papapetrou spacetime of up to [`MAX_CHARGED_HOLES`] holes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MajumdarPapapetrou {
    holes: [ChargedHole; MAX_CHARGED_HOLES],
    capture: [f64; MAX_CHARGED_HOLES],
    count: usize,
}

/// U, ∇U and the Hessian ∂ᵢ∂ⱼU at a point.
struct Potential {
    u: f64,
    grad: [f64; 3],
    hess: [[f64; 3]; 3],
}

impl MajumdarPapapetrou {
    /// The spacetime of `holes`, in the order given (a ray's captor is an
    /// index into it).
    pub fn new(holes: &[ChargedHole]) -> Result<Self, ChargedHolesError> {
        if holes.is_empty() || holes.len() > MAX_CHARGED_HOLES {
            return Err(ChargedHolesError::Count(holes.len()));
        }
        for (index, hole) in holes.iter().enumerate() {
            if !(hole.mass.is_finite() && hole.mass > 0.0) {
                return Err(ChargedHolesError::Mass {
                    index,
                    mass: hole.mass,
                });
            }
            if !hole.position.iter().all(|c| c.is_finite()) {
                return Err(ChargedHolesError::Position { index });
            }
            for (first, other) in holes[..index].iter().enumerate() {
                if distance(&other.position, &hole.position) == 0.0 {
                    return Err(ChargedHolesError::Coincident {
                        first,
                        second: index,
                    });
                }
            }
        }
        let mut packed = [ChargedHole::default(); MAX_CHARGED_HOLES];
        packed[..holes.len()].copy_from_slice(holes);
        let mut capture = [0.0; MAX_CHARGED_HOLES];
        for (i, hole) in holes.iter().enumerate() {
            let others: f64 = holes
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, other)| other.mass / distance(&other.position, &hole.position))
                .sum();
            capture[i] = CAPTURE_FRACTION * hole.mass / (1.0 + others);
        }
        Ok(Self {
            holes: packed,
            capture,
            count: holes.len(),
        })
    }

    /// The holes, in the order given to [`MajumdarPapapetrou::new`].
    pub fn holes(&self) -> &[ChargedHole] {
        &self.holes[..self.count]
    }

    /// The isotropic radius of hole `index`'s capture sphere
    /// ([`CAPTURE_FRACTION`]).
    pub fn capture_radius(&self, index: usize) -> f64 {
        self.capture[index]
    }

    /// The smallest mass: the scene's unit of length for the integrators'
    /// absolute step limits.
    pub fn smallest_mass(&self) -> f64 {
        self.holes()
            .iter()
            .map(|hole| hole.mass)
            .fold(f64::INFINITY, f64::min)
    }

    /// The mass of all holes together: that of the one hole they look like
    /// from far away.
    pub fn total_mass(&self) -> f64 {
        self.holes().iter().map(|hole| hole.mass).sum()
    }

    /// The smallest distance from the straight segment between the spatial
    /// parts of `a` and `b` to a centre.
    pub fn nearest_approach(&self, a: &Vec4, b: &Vec4) -> f64 {
        let along = [b[1] - a[1], b[2] - a[2], b[3] - a[3]];
        let length2: f64 = along.iter().map(|c| c * c).sum();
        self.holes()
            .iter()
            .map(|hole| {
                let to = [1, 2, 3].map(|c| hole.position[c - 1] - a[c]);
                let dot: f64 = to.iter().zip(&along).map(|(t, l)| t * l).sum();
                let part = if length2 > 0.0 {
                    (dot / length2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                distance(&to, &along.map(|c| part * c))
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// The hole whose capture sphere `x` is deepest in, measured in capture
    /// radii: for a ray that ended CAPTURED, the hole that swallowed it.
    pub fn captor(&self, x: &Vec4) -> usize {
        let mut best = (0, f64::INFINITY);
        for (i, hole) in self.holes().iter().enumerate() {
            let depth = distance(&hole.position, &[x[1], x[2], x[3]]) / self.capture[i];
            if depth < best.1 {
                best = (i, depth);
            }
        }
        best.0
    }

    /// U = 1 + Σ mᵢ/ρᵢ at the spatial part of `x`.
    pub fn potential(&self, x: &Vec4) -> f64 {
        let mut u = 1.0;
        for hole in self.holes() {
            u += hole.mass / distance(&hole.position, &[x[1], x[2], x[3]]);
        }
        u
    }

    /// Distance from the spatial part of `x` to the nearest centre.
    fn nearest_distance(&self, x: &Vec4) -> f64 {
        self.holes()
            .iter()
            .map(|hole| distance(&hole.position, &[x[1], x[2], x[3]]))
            .fold(f64::INFINITY, f64::min)
    }

    fn potential_jet(&self, x: &Vec4, with_hessian: bool) -> Potential {
        let mut p = Potential {
            u: 1.0,
            grad: [0.0; 3],
            hess: [[0.0; 3]; 3],
        };
        for hole in self.holes() {
            let d = [
                x[1] - hole.position[0],
                x[2] - hole.position[1],
                x[3] - hole.position[2],
            ];
            let r2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
            let inv = 1.0 / r2.sqrt();
            let inv3 = hole.mass * inv * inv * inv;
            p.u += hole.mass * inv;
            for i in 0..3 {
                // ∂ᵢ(m/ρ) = −m dᵢ/ρ³.
                p.grad[i] -= inv3 * d[i];
            }
            if with_hessian {
                // ∂ᵢ∂ⱼ(m/ρ) = m (3 dᵢ dⱼ − ρ² δᵢⱼ)/ρ⁵.
                let inv5 = inv3 * inv * inv;
                for i in 0..3 {
                    for j in 0..3 {
                        let delta = if i == j { r2 } else { 0.0 };
                        p.hess[i][j] += inv5 * (3.0 * d[i] * d[j] - delta);
                    }
                }
            }
        }
        p
    }
}

fn distance(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

impl MetricProvider for MajumdarPapapetrou {
    /// Static, in one Cartesian chart that serves both tracing directions.
    fn chart(&self) -> Chart {
        Chart::Cartesian
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        let u2 = self.potential(x).powi(2);
        let mut g = [[0.0; 4]; 4];
        g[0][0] = -1.0 / u2;
        for i in 1..4 {
            g[i][i] = u2;
        }
        g
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        let u2 = self.potential(x).powi(2);
        let mut g = [[0.0; 4]; 4];
        g[0][0] = -u2;
        for i in 1..4 {
            g[i][i] = 1.0 / u2;
        }
        g
    }

    /// a^t = 2 k^t (k⃗·∇U)/U and
    /// a⃗ = ∇U (k^t)²/U⁵ − (2 k⃗ (k⃗·∇U) − |k⃗|² ∇U)/U, from the Christoffel
    /// symbols of [`Christoffel::christoffel`] below.
    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        let p = self.potential_jet(x, false);
        let k_grad = k[1] * p.grad[0] + k[2] * p.grad[1] + k[3] * p.grad[2];
        let k2 = k[1] * k[1] + k[2] * k[2] + k[3] * k[3];
        // (k^t/U²)², the square of the spatial speed's scale, formed before
        // the division by U so it stays of order |k⃗|² near a centre.
        let w = k[0] / (p.u * p.u);
        let mut a = [2.0 * k[0] * k_grad / p.u, 0.0, 0.0, 0.0];
        for i in 0..3 {
            a[i + 1] = (p.grad[i] * (w * w + k2) - 2.0 * k[i + 1] * k_grad) / p.u;
        }
        a
    }

    fn valid(&self, x: &Vec4) -> bool {
        let r = self.nearest_distance(x);
        x.iter().all(|c| c.is_finite()) && r > 0.0
    }

    /// ∂_t is timelike everywhere outside the centres: every point has a
    /// static observer.
    fn stationarity_frame(&self, _x: &Vec4) -> Option<Vec4> {
        Some([1.0, 0.0, 0.0, 0.0])
    }

    /// Inside a hole's capture sphere, shrunk by the relative margin `delta`.
    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        self.holes().iter().enumerate().any(|(i, hole)| {
            distance(&hole.position, &[x[1], x[2], x[3]]) < self.capture[i] * (1.0 - delta)
        })
    }

    /// Half the distance to the nearest centre, in coordinate time at the
    /// ray's coordinate speed (at least light's, 1/U², so a slow particle's
    /// cap stays finite): the holes are not at the origin, where the
    /// integrators' own cap assumes the scene's one body.
    fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        let speed = (motion[0] * motion[0] + motion[1] * motion[1] + motion[2] * motion[2]).sqrt();
        let light = self.potential(x).powi(-2);
        Some(STEP_OVER_DISTANCE * self.nearest_distance(x) / speed.max(light))
    }
}

impl Christoffel for MajumdarPapapetrou {
    /// With g_tt = −U⁻² and g_ij = U² δ_ij:
    /// Γ^t_{ti} = −∂ᵢU/U, Γ^i_{tt} = −∂ᵢU/U⁵,
    /// Γ^i_{jk} = (δ_ij ∂ₖU + δ_ik ∂ⱼU − δ_jk ∂ᵢU)/U.
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        let p = self.potential_jet(x, false);
        let mut gamma = [[[0.0; 4]; 4]; 4];
        let u5 = p.u.powi(5);
        for i in 0..3 {
            let du = p.grad[i] / p.u;
            gamma[0][0][i + 1] = -du;
            gamma[0][i + 1][0] = -du;
            gamma[i + 1][0][0] = -p.grad[i] / u5;
            for j in 0..3 {
                for k in 0..3 {
                    let mut sum = 0.0;
                    if i == j {
                        sum += p.grad[k];
                    }
                    if i == k {
                        sum += p.grad[j];
                    }
                    if j == k {
                        sum -= p.grad[i];
                    }
                    gamma[i + 1][j + 1][k + 1] = sum / p.u;
                }
            }
        }
        gamma
    }
}

impl MetricDerivatives for MajumdarPapapetrou {
    /// ∂ᵢ g_tt = 2 U⁻³ ∂ᵢU, ∂ᵢ∂ⱼ g_tt = −6 U⁻⁴ ∂ᵢU ∂ⱼU + 2 U⁻³ ∂ᵢ∂ⱼU;
    /// ∂ᵢ g_kk = 2 U ∂ᵢU, ∂ᵢ∂ⱼ g_kk = 2 ∂ᵢU ∂ⱼU + 2 U ∂ᵢ∂ⱼU.
    fn metric_jet2(&self, x: &Vec4) -> MetricJet2 {
        let p = self.potential_jet(x, true);
        let mut dg = [[[0.0; 4]; 4]; 4];
        let mut d2g = [[[[0.0; 4]; 4]; 4]; 4];
        let (u3, u4) = (p.u.powi(3), p.u.powi(4));
        for i in 0..3 {
            dg[i + 1][0][0] = 2.0 * p.grad[i] / u3;
            for k in 1..4 {
                dg[i + 1][k][k] = 2.0 * p.u * p.grad[i];
            }
            for j in 0..3 {
                let gg = p.grad[i] * p.grad[j];
                d2g[i + 1][j + 1][0][0] = -6.0 * gg / u4 + 2.0 * p.hess[i][j] / u3;
                for k in 1..4 {
                    d2g[i + 1][j + 1][k][k] = 2.0 * gg + 2.0 * p.u * p.hess[i][j];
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

    fn pair() -> MajumdarPapapetrou {
        MajumdarPapapetrou::new(&[
            ChargedHole {
                position: [-1.5, 0.0, 0.0],
                mass: 1.0,
            },
            ChargedHole {
                position: [1.5, 0.25, 0.0],
                mass: 0.5,
            },
        ])
        .unwrap()
    }

    #[test]
    fn rejects_what_is_not_a_set_of_holes() {
        let hole = |x: f64, mass: f64| ChargedHole {
            position: [x, 0.0, 0.0],
            mass,
        };
        assert_eq!(
            MajumdarPapapetrou::new(&[]),
            Err(ChargedHolesError::Count(0))
        );
        let five: Vec<_> = (0..5).map(|i| hole(f64::from(i), 1.0)).collect();
        assert_eq!(
            MajumdarPapapetrou::new(&five),
            Err(ChargedHolesError::Count(5))
        );
        assert!(matches!(
            MajumdarPapapetrou::new(&[hole(0.0, 0.0)]),
            Err(ChargedHolesError::Mass { index: 0, .. })
        ));
        assert!(matches!(
            MajumdarPapapetrou::new(&[hole(f64::NAN, 1.0)]),
            Err(ChargedHolesError::Position { index: 0 })
        ));
        assert_eq!(
            MajumdarPapapetrou::new(&[hole(1.0, 1.0), hole(1.0, 2.0)]),
            Err(ChargedHolesError::Coincident {
                first: 0,
                second: 1
            })
        );
    }

    // The potential solves Laplace's equation away from the centres: that is
    // the whole content of the Einstein–Maxwell equations for this metric.
    #[test]
    fn potential_is_harmonic() {
        let p = pair().potential_jet(&[0.0, 0.3, -0.7, 0.4], true);
        let laplacian = p.hess[0][0] + p.hess[1][1] + p.hess[2][2];
        let scale = p.hess[0][0].abs().max(p.hess[1][1].abs());
        assert!(laplacian.abs() < 1e-14 * scale, "ΔU = {laplacian}");
    }

    // The analytic first and second derivatives of the metric against central
    // differences.
    #[test]
    fn jet_matches_finite_differences() {
        let metric = pair();
        let x = [0.0, 0.3, -0.7, 0.4];
        let jet = metric.metric_jet2(&x);
        let h = 1e-5;
        for axis in 1..4 {
            let (mut lo, mut hi) = (x, x);
            lo[axis] -= h;
            hi[axis] += h;
            let (g_lo, g_hi) = (metric.metric(&lo), metric.metric(&hi));
            let (j_lo, j_hi) = (metric.metric_jet2(&lo), metric.metric_jet2(&hi));
            for mu in 0..4 {
                for nu in 0..4 {
                    let d = (g_hi[mu][nu] - g_lo[mu][nu]) / (2.0 * h);
                    assert!(
                        (d - jet.dg[axis][mu][nu]).abs() < 1e-8,
                        "∂{axis} g[{mu}][{nu}]: {d} vs {}",
                        jet.dg[axis][mu][nu]
                    );
                    for other in 1..4 {
                        let d2 = (j_hi.dg[other][mu][nu] - j_lo.dg[other][mu][nu]) / (2.0 * h);
                        assert!(
                            (d2 - jet.d2g[axis][other][mu][nu]).abs() < 1e-7,
                            "∂{axis}∂{other} g[{mu}][{nu}]: {d2} vs {}",
                            jet.d2g[axis][other][mu][nu]
                        );
                    }
                }
            }
        }
    }

    // The capture spheres shrink as the holes come together (each sits deeper
    // in the other's potential), so those of comparable holes never overlap.
    #[test]
    fn capture_spheres_follow_the_local_light_ring() {
        let single = MajumdarPapapetrou::new(&[ChargedHole {
            position: [0.0; 3],
            mass: 2.0,
        }])
        .unwrap();
        assert_eq!(single.capture_radius(0), CAPTURE_FRACTION * 2.0);
        let metric = pair();
        let d = distance(&metric.holes()[0].position, &metric.holes()[1].position);
        assert_eq!(
            metric.capture_radius(0),
            CAPTURE_FRACTION * 1.0 / (1.0 + 0.5 / d)
        );
        assert!(metric.capture_radius(0) + metric.capture_radius(1) < d);
        let inside = [0.0, 1.5, 0.25 + 0.5 * metric.capture_radius(1), 0.0];
        assert!(metric.inside_horizon(&inside, 0.0));
        assert_eq!(metric.captor(&inside), 1);
        assert!(!metric.inside_horizon(&[0.0, 0.0, 0.0, 0.0], 0.0));
    }
}
