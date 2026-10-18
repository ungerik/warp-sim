//! Schwarzschild in Cartesian Kerr-Schild coordinates, both orientations.
//!
//! g_μν = η_μν + f l_μ l_ν with f = 2M/r and l_μ = (1, s·x/r, s·y/r, s·z/r),
//! where s = +1 is ingoing Kerr-Schild (regular on the future horizon) and
//! s = −1 is outgoing, time-reversed Kerr-Schild (regular on the past
//! horizon, used for backward null rays, decision D15). The vector l is null
//! with respect to both η and g, so g^μν = η^μν − f l^μ l^ν with
//! l^μ = (−1, s·x/r, s·y/r, s·z/r). r is the Euclidean radius of (x, y, z),
//! which equals the Schwarzschild areal radius.
//!
//! Two hand-written paths must agree: [`MetricProvider::geodesic_acceleration`]
//! (a closed form, the hot path) and [`Christoffel::christoffel`] (assembled
//! from ∂h, the referee path); a unit test asserts the contraction matches.

use crate::{
    Chart, Christoffel, ChristoffelSymbols, ETA, KerrSchildOrientation, Mat4, MetricProvider, Vec4,
};

/// A Schwarzschild black hole of mass `mass` at the spatial origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schwarzschild {
    mass: f64,
    orientation: KerrSchildOrientation,
}

impl Schwarzschild {
    /// Panics if `mass` is not finite and positive; scene validation rejects
    /// such values before they reach a provider.
    pub fn new(mass: f64, orientation: KerrSchildOrientation) -> Self {
        assert!(
            mass.is_finite() && mass > 0.0,
            "Schwarzschild mass must be finite and positive, got {mass}"
        );
        Self { mass, orientation }
    }

    pub fn mass(&self) -> f64 {
        self.mass
    }

    pub fn orientation(&self) -> KerrSchildOrientation {
        self.orientation
    }

    /// Horizon radius r_h = 2M.
    pub fn horizon_radius(&self) -> f64 {
        2.0 * self.mass
    }

    /// Kerr-Schild data at `x`: (r, n = x⃗/r, f = 2M/r, l_μ).
    fn ks(&self, x: &Vec4) -> (f64, [f64; 3], f64, Vec4) {
        let r = radius(x);
        let n = [x[1] / r, x[2] / r, x[3] / r];
        let s = self.orientation.sign();
        let f = 2.0 * self.mass / r;
        (r, n, f, [1.0, s * n[0], s * n[1], s * n[2]])
    }
}

/// Euclidean radius of the spatial part of `x`.
pub(crate) fn radius(x: &Vec4) -> f64 {
    (x[1] * x[1] + x[2] * x[2] + x[3] * x[3]).sqrt()
}

impl MetricProvider for Schwarzschild {
    fn chart(&self) -> Chart {
        Chart::KerrSchild(self.orientation)
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        let (_, _, f, l) = self.ks(x);
        let mut g = ETA;
        for mu in 0..4 {
            for nu in 0..4 {
                g[mu][nu] += f * l[mu] * l[nu];
            }
        }
        g
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        let (_, _, f, l) = self.ks(x);
        let l_up = [-l[0], l[1], l[2], l[3]];
        let mut g = ETA;
        for mu in 0..4 {
            for nu in 0..4 {
                g[mu][nu] -= f * l_up[mu] * l_up[nu];
            }
        }
        g
    }

    /// Closed form of −Γ^μ_{αβ} k^α k^β. With n·k and |k|² the Euclidean
    /// products of n and the spatial part of k, L = l_μ k^μ = k^t + s n·k:
    ///
    /// T = (2M/r²) [s(|k|² − (n·k)²) − (n·k) L],  Q = s T + (M/r²) L²,
    /// a^t = (1 + f) T − s f Q,  a^i = −n^i [(1 − f) Q + s f T].
    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        let (r, n, f, _) = self.ks(x);
        let s = self.orientation.sign();
        let m_r2 = self.mass / (r * r);
        let nk = n[0] * k[1] + n[1] * k[2] + n[2] * k[3];
        let kk = k[1] * k[1] + k[2] * k[2] + k[3] * k[3];
        let l = k[0] + s * nk;
        let t = 2.0 * m_r2 * (s * (kk - nk * nk) - nk * l);
        let q = s * t + m_r2 * l * l;
        let radial = -((1.0 - f) * q + s * f * t);
        [
            (1.0 + f) * t - s * f * q,
            radial * n[0],
            radial * n[1],
            radial * n[2],
        ]
    }

    fn valid(&self, x: &Vec4) -> bool {
        let r = radius(x);
        x[0].is_finite() && r.is_finite() && r > 0.0
    }

    /// ∂_t is a Killing vector in both orientations; it is timelike for r > 2M.
    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        (radius(x) > self.horizon_radius()).then_some([1.0, 0.0, 0.0, 0.0])
    }

    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        radius(x) < self.horizon_radius() * (1.0 - delta)
    }
}

impl Christoffel for Schwarzschild {
    /// Γ^μ_{αβ} = ½ g^μν (∂_α h_νβ + ∂_β h_να − ∂_ν h_αβ) with h = f l⊗l,
    /// ∂_j f = −2M n_j / r², ∂_j l_i = s(δ_ij − n_i n_j)/r, ∂_t = 0.
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        let (r, n, f, l) = self.ks(x);
        let s = self.orientation.sign();
        let ginv = self.inverse_metric(x);

        let mut df = [0.0; 4];
        let mut dl = [[0.0; 4]; 4]; // dl[γ][α] = ∂_γ l_α
        for j in 0..3 {
            df[j + 1] = -2.0 * self.mass * n[j] / (r * r);
            for i in 0..3 {
                let delta = if i == j { 1.0 } else { 0.0 };
                dl[j + 1][i + 1] = s * (delta - n[i] * n[j]) / r;
            }
        }

        let mut dh = [[[0.0; 4]; 4]; 4]; // dh[γ][α][β] = ∂_γ h_αβ
        for g in 1..4 {
            for a in 0..4 {
                for b in 0..4 {
                    dh[g][a][b] = df[g] * l[a] * l[b] + f * (dl[g][a] * l[b] + l[a] * dl[g][b]);
                }
            }
        }

        let mut gamma = [[[0.0; 4]; 4]; 4];
        for mu in 0..4 {
            for a in 0..4 {
                for b in a..4 {
                    let mut sum = 0.0;
                    for nu in 0..4 {
                        sum += ginv[mu][nu] * (dh[a][nu][b] + dh[b][nu][a] - dh[nu][a][b]);
                    }
                    gamma[mu][a][b] = 0.5 * sum;
                    gamma[mu][b][a] = 0.5 * sum;
                }
            }
        }
        gamma
    }
}
