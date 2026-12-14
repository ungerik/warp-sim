//! Spacetime curvature tensors, invariants, ADM decomposition, tidal tensor,
//! and observer-sampled classical energy conditions (WEC, NEC, SEC, DEC).
//!
//! All quantities are computed in geometric units (`G = c = 1`, signature
//! `(−, +, +, +)`) directly from a [`MetricDerivatives`] Tier-2 jet
//! (`g_μν`, `g^μν`, `∂_α g_μν`, `∂_α ∂_β g_μν`).
//!
//! Conventions (matching Misner-Thorne-Wheeler, Wald, Carroll, SymPy, and
//! Müller & Grave's *Catalogue of Spacetimes* [arXiv:0904.4184](https://arxiv.org/abs/0904.4184)):
//!
//! - Christoffel symbols:
//!   `Γ^μ_{αβ} = ½ g^{μσ} (∂_α g_{σβ} + ∂_β g_{σα} − ∂_σ g_{αβ})`.
//! - Riemann tensor:
//!   `R^μ_{νρσ} = ∂_ρ Γ^μ_{νσ} − ∂_σ Γ^μ_{νρ} + Γ^μ_{ρλ} Γ^λ_{νσ} − Γ^μ_{σλ} Γ^λ_{νρ}`.
//! - Ricci tensor & scalar: `R_{νσ} = R^μ_{νμσ}`, `R = g^{νσ} R_{νσ}`.
//! - Einstein tensor & implied stress-energy:
//!   `G_{μν} = R_{μν} − ½ g_{μν} R`, `T_{μν} = G_{μν} / (8π)`.
//! - ADM decomposition in warp-sim's Alcubierre shift sign convention
//!   `ds² = −α² dt² + γ_{ij}(dx^i − β^i dt)(dx^j − β^j dt)`:
//!   `g_{00} = −α² + γ_{ij} β^i β^j`, `g_{0i} = −γ_{ij} β^j`, `g_{ij} = γ_{ij}`,
//!   future-directed Eulerian normal `n^μ = (1/α, β^i/α)`, `n_μ = (−α, 0, 0, 0)`,
//!   extrinsic curvature `K_{ij} = −(1 / 2α)(∂_t γ_{ij} + D_i β_j + D_j β_i)`.

use std::f64::consts::PI;

use metric::{ChristoffelSymbols, Mat4, MetricDerivatives, MetricJet2, Vec4, inner};
use serde::{Deserialize, Serialize};

/// 4-index tensor `t[a][b][c][d]`.
pub type Tensor4 = [[[[f64; 4]; 4]; 4]; 4];

/// 3×3 spatial matrix.
pub type Mat3 = [[f64; 3]; 3];

/// 3-vector.
pub type Vec3 = [f64; 3];

/// ADM decomposition on a constant-`t` spatial slice at a 4-position.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdmDecomposition {
    /// Lapse `α = (−g^{00})^{−1/2}` (positive on a spacelike slice).
    pub lapse: f64,
    /// Contravariant shift vector `β^i = −α² g^{0i}`.
    pub shift: Vec3,
    /// Covariant shift covector `β_i = −g_{0i}`.
    pub shift_down: Vec3,
    /// Spatial 3-metric `γ_{ij} = g_{ij}`.
    pub gamma: Mat3,
    /// Inverse spatial 3-metric `γ^{ij} = g^{ij} + β^i β^j / α²`.
    pub gamma_inv: Mat3,
    /// Determinant `det(γ_{ij})`.
    pub det_gamma: f64,
    /// Whether `α > 0` and `γ_{ij}` is strictly positive definite (Sylvester's
    /// criterion on leading principal minors).
    pub spacelike_slice: bool,
    /// Future-directed unit Eulerian normal `n^μ = (1/α, β^i/α)`.
    pub eulerian_normal: Vec4,
    /// Extrinsic curvature `K_{ij} = −(1 / 2α)(∂_t γ_{ij} + D_i β_j + D_j β_i)`.
    pub extrinsic_curvature: Mat3,
    /// Mean curvature trace `K = γ^{ij} K_{ij}` (`−∇_μ n^μ`).
    pub trace_k: f64,
    /// Frobenius-like contraction `K_{ij} K^{ij}`.
    pub k_squared: f64,
    /// Euclidean curl `ω = ∇ × β` of the shift vector (used by the
    /// Santiago-Schuster-Visser flat-slice vorticity identity,
    /// [arXiv:2105.03079](https://arxiv.org/abs/2105.03079)).
    pub shift_vorticity: Vec3,
    /// Shift speed ratio `|β|_γ / α = √(γ_{ij} β^i β^j) / α`. Values `≥ 1`
    /// indicate that coordinate-stationary observers are spacelike (an
    /// ergoregion or flow horizon).
    pub shift_over_lapse: f64,
}

/// Complete curvature tensors, invariants, and implied stress-energy at a
/// single spacetime event.
#[derive(Clone, Debug, PartialEq)]
pub struct CurvaturePoint {
    pub jet: MetricJet2,
    /// `Γ^μ_{αβ}` indexed `[mu][alpha][beta]`.
    pub christoffel: ChristoffelSymbols,
    /// `∂_ρ Γ^μ_{αβ}` indexed `[rho][mu][alpha][beta]`.
    pub d_christoffel: Tensor4,
    /// Mixed Riemann tensor `R^μ_{νρσ}` indexed `[mu][nu][rho][sigma]`.
    pub riemann_mixed: Tensor4,
    /// Fully covariant Riemann tensor `R_{μνρσ}`.
    pub riemann_down: Tensor4,
    /// Fully covariant Weyl conformal tensor `C_{μνρσ}`.
    pub weyl_down: Tensor4,
    /// Ricci tensor `R_{μν}`.
    pub ricci: Mat4,
    /// Ricci scalar `R = g^{μν} R_{μν}`.
    pub ricci_scalar: f64,
    /// Ricci squared `R_{μν} R^{μν}`.
    pub ricci_squared: f64,
    /// Kretschmann invariant `K = R_{αβγδ} R^{αβγδ}`.
    pub kretschmann: f64,
    /// Weyl invariant `C² = C_{αβγδ} C^{αβγδ}`.
    pub weyl_squared: f64,
    /// Einstein tensor `G_{μν} = R_{μν} − ½ g_{μν} R`.
    pub einstein: Mat4,
    /// Implied stress-energy tensor `T_{μν} = G_{μν} / (8π)`.
    pub stress_energy: Mat4,
    /// Mixed stress-energy `T^μ_ν = g^{μα} T_{αν}`.
    pub stress_energy_mixed: Mat4,
    /// Contravariant stress-energy `T^{μν} = g^{μα} g^{νβ} T_{αβ}`.
    pub stress_energy_up: Mat4,
    /// Stress-energy trace `T = g^{μν} T_{μν} = −R / (8π)`.
    pub stress_energy_trace: f64,
    /// ADM split on the `t = const` foliation if the slice is spacelike (`g^{00} < 0`).
    pub adm: Option<AdmDecomposition>,
}

/// Orthonormal local tetrad `{e_(0), e_(1), e_(2), e_(3)}` at an event, where
/// `e_(0)` is the observer's future-directed unit 4-velocity (`g(e_0, e_0) = −1`)
/// and `e_(1..3)` span the observer's local spatial rest frame (`g(e_a, e_b) = δ_ab`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrthonormalTetrad {
    pub basis: [Vec4; 4],
}

/// Electric tidal tensor `E_{(a)(b)} = R_{αμβν} e_{(a)}^α u^μ e_{(b)}^β u^ν`
/// in an observer's orthonormal spatial triad.
///
/// Geodesic deviation obeys `D²ξ^{(a)}/dτ² = −E_{(a)(b)} ξ^{(b)}`, so a
/// negative eigenvalue corresponds to tidal stretching and a positive
/// eigenvalue to tidal compression.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TidalTensor {
    /// Symmetric 3×3 tidal matrix `E_{(a)(b)}` in geometric units (`L⁻²`).
    pub matrix: Mat3,
    /// Sorted principal eigenvalues `λ_0 ≤ λ_1 ≤ λ_2` (`L⁻²`).
    pub eigenvalues: Vec3,
    /// Trace `E_{(a)}^{(a)} = R_{μν} u^μ u^ν`.
    pub trace: f64,
    /// Largest principal tidal magnitude `max_a |λ_a|` (`L⁻²`).
    pub max_gradient: f64,
}

/// Observer-sampled pointwise energy-condition summary at an event (following
/// Santiago-Schuster-Visser [arXiv:2105.03079](https://arxiv.org/abs/2105.03079)
/// and Warp Factory [arXiv:2404.03095](https://arxiv.org/abs/2404.03095)).
///
/// All margins are in geometric energy-density units (`L⁻²`); negative values
/// indicate violation of the corresponding condition.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnergyConditions {
    /// Eulerian energy density `ρ_E = T_{μν} n^μ n^ν`.
    pub eulerian_density: f64,
    /// Worst sampled normalized WEC margin `min T(ũ, ũ)` over timelike
    /// `ũ = (1, v d̂)` (`|v| < 1`). Note that Eulerian positivity (`ρ_E ≥ 0`)
    /// does not imply WEC (`wec_min ≥ 0`).
    pub wec_min: f64,
    /// Worst sampled NEC margin `min T(k, k)` over null `k = (1, d̂)`.
    pub nec_min: f64,
    /// Worst sampled normalized SEC margin `min (T_{μν} − ½ T g_{μν}) ũ^μ ũ^ν`.
    pub sec_min: f64,
    /// Worst sampled DEC margin `min (j^{(0)} − |j⃗|)` over future-directed
    /// timelike observers, where `j^μ = −T^μ_ν ũ^ν`.
    pub dec_min: f64,
    /// Eulerian energy-flux squared norm `g_{μν} j_E^μ j_E^ν = |j⃗_E|² − ρ_E²`.
    /// Strictly positive means the Eulerian energy flux is spacelike
    /// (superluminal energy transport required).
    pub eulerian_flux_norm_sq: f64,
    /// Maximum `g_{μν} j^μ j^ν` over all sampled observers (`> tol` flags
    /// spacelike energy transport).
    pub max_flux_norm_sq: f64,
    /// Numerical tolerance used to separate genuine violations from vacuum
    /// floating-point rounding (`O(10⁻¹²)` scaled by local curvature).
    pub numerical_tolerance: f64,
    pub wec_violated: bool,
    pub nec_violated: bool,
    pub sec_violated: bool,
    pub dec_violated: bool,
    /// True when energy flux `j^μ = −T^μ_ν u^ν` is strictly spacelike for some
    /// sampled observer (Bobrick-Martire [arXiv:2102.06824](https://arxiv.org/abs/2102.06824),
    /// Van Den Broeck [arXiv:gr-qc/9906050](https://arxiv.org/abs/gr-qc/9906050)).
    pub spacelike_energy_flux: bool,
}

impl CurvaturePoint {
    /// Evaluates full curvature tensors and implied stress-energy from any
    /// Tier-2 [`MetricDerivatives`] provider at 4-position `x`.
    pub fn evaluate<M: MetricDerivatives + ?Sized>(metric: &M, x: &Vec4) -> Self {
        Self::from_jet(&metric.metric_jet2(x))
    }

    /// Derives all curvature tensors, invariants, and ADM fields from a
    /// precomputed [`MetricJet2`].
    pub fn from_jet(jet: &MetricJet2) -> Self {
        let g = &jet.g;
        let g_inv = &jet.g_inv;
        let dg = &jet.dg;
        let d2g = &jet.d2g;

        // ∂_ρ g^{μσ} = −g^{μλ} (∂_ρ g_{λκ}) g^{κσ}
        let mut dg_inv = [[[0.0_f64; 4]; 4]; 4];
        for rho in 0..4 {
            let mut tmp = [[0.0_f64; 4]; 4];
            for mu in 0..4 {
                for kappa in 0..4 {
                    let mut s = 0.0;
                    for lam in 0..4 {
                        s += g_inv[mu][lam] * dg[rho][lam][kappa];
                    }
                    tmp[mu][kappa] = s;
                }
            }
            for mu in 0..4 {
                for sigma in 0..4 {
                    let mut s = 0.0;
                    for kappa in 0..4 {
                        s += tmp[mu][kappa] * g_inv[kappa][sigma];
                    }
                    dg_inv[rho][mu][sigma] = -s;
                }
            }
        }

        // First-kind bracket B_{σ,αβ} = ∂_α g_{σβ} + ∂_β g_{σα} − ∂_σ g_{αβ}
        let mut bracket = [[[0.0_f64; 4]; 4]; 4];
        for sigma in 0..4 {
            for a in 0..4 {
                for b in 0..4 {
                    bracket[sigma][a][b] = dg[a][sigma][b] + dg[b][sigma][a] - dg[sigma][a][b];
                }
            }
        }

        // Christoffel symbols Γ^μ_{αβ} = ½ g^{μσ} B_{σ,αβ}
        let mut christoffel = [[[0.0_f64; 4]; 4]; 4];
        for mu in 0..4 {
            for a in 0..4 {
                for b in a..4 {
                    let mut s = 0.0;
                    for sigma in 0..4 {
                        s += g_inv[mu][sigma] * bracket[sigma][a][b];
                    }
                    let val = 0.5 * s;
                    christoffel[mu][a][b] = val;
                    christoffel[mu][b][a] = val;
                }
            }
        }

        // ∂_ρ Γ^μ_{αβ} = ½ (∂_ρ g^{μσ}) B_{σ,αβ} + ½ g^{μσ} ∂_ρ B_{σ,αβ}
        let mut d_christoffel = [[[[0.0_f64; 4]; 4]; 4]; 4];
        for rho in 0..4 {
            for mu in 0..4 {
                for a in 0..4 {
                    for b in a..4 {
                        let mut s = 0.0;
                        for sigma in 0..4 {
                            let d_br = d2g[rho][a][sigma][b] + d2g[rho][b][sigma][a]
                                - d2g[rho][sigma][a][b];
                            s += dg_inv[rho][mu][sigma] * bracket[sigma][a][b]
                                + g_inv[mu][sigma] * d_br;
                        }
                        let val = 0.5 * s;
                        d_christoffel[rho][mu][a][b] = val;
                        d_christoffel[rho][mu][b][a] = val;
                    }
                }
            }
        }

        // R^μ_{νρσ} = ∂_ρ Γ^μ_{νσ} − ∂_σ Γ^μ_{νρ} + Γ^μ_{ρλ} Γ^λ_{νσ} − Γ^μ_{σλ} Γ^λ_{νρ}
        let mut riemann_mixed = [[[[0.0_f64; 4]; 4]; 4]; 4];
        for mu in 0..4 {
            for nu in 0..4 {
                for rho in 0..4 {
                    for sigma in (rho + 1)..4 {
                        let mut val =
                            d_christoffel[rho][mu][nu][sigma] - d_christoffel[sigma][mu][nu][rho];
                        for lam in 0..4 {
                            val += christoffel[mu][rho][lam] * christoffel[lam][nu][sigma]
                                - christoffel[mu][sigma][lam] * christoffel[lam][nu][rho];
                        }
                        riemann_mixed[mu][nu][rho][sigma] = val;
                        riemann_mixed[mu][nu][sigma][rho] = -val;
                    }
                }
            }
        }

        // R_{ανρσ} = g_{αμ} R^μ_{νρσ}
        let mut riemann_down = [[[[0.0_f64; 4]; 4]; 4]; 4];
        for a in 0..4 {
            for nu in 0..4 {
                for rho in 0..4 {
                    for sigma in (rho + 1)..4 {
                        let mut s = 0.0;
                        for mu in 0..4 {
                            s += g[a][mu] * riemann_mixed[mu][nu][rho][sigma];
                        }
                        riemann_down[a][nu][rho][sigma] = s;
                        riemann_down[a][nu][sigma][rho] = -s;
                    }
                }
            }
        }

        // Ricci tensor R_{νσ} = R^μ_{νμσ}
        let mut ricci = [[0.0_f64; 4]; 4];
        for nu in 0..4 {
            for sigma in 0..4 {
                let mut s = 0.0;
                for mu in 0..4 {
                    s += riemann_mixed[mu][nu][mu][sigma];
                }
                ricci[nu][sigma] = s;
            }
        }

        // Ricci scalar R = g^{νσ} R_{νσ} and R_{μν} R^{μν}
        let mut ricci_scalar = 0.0;
        let mut ricci_up = [[0.0_f64; 4]; 4];
        for a in 0..4 {
            for b in 0..4 {
                ricci_scalar += g_inv[a][b] * ricci[a][b];
                let mut s = 0.0;
                for m in 0..4 {
                    for n in 0..4 {
                        s += g_inv[a][m] * g_inv[b][n] * ricci[m][n];
                    }
                }
                ricci_up[a][b] = s;
            }
        }
        let mut ricci_squared = 0.0;
        for a in 0..4 {
            for b in 0..4 {
                ricci_squared += ricci[a][b] * ricci_up[a][b];
            }
        }

        // Kretschmann invariant K = R_{αβγδ} R^{αβγδ}
        let kretschmann = contract_tensor4_sq(&riemann_down, g_inv);

        // Weyl conformal tensor C_{αβγδ} in 4D
        let mut weyl_down = [[[[0.0_f64; 4]; 4]; 4]; 4];
        for a in 0..4 {
            for b in 0..4 {
                for c in 0..4 {
                    for d in 0..4 {
                        let ricci_part =
                            g[a][c] * ricci[b][d] - g[a][d] * ricci[b][c] - g[b][c] * ricci[a][d]
                                + g[b][d] * ricci[a][c];
                        let scalar_part = g[a][c] * g[b][d] - g[a][d] * g[b][c];
                        weyl_down[a][b][c][d] = riemann_down[a][b][c][d] - 0.5 * ricci_part
                            + (ricci_scalar / 6.0) * scalar_part;
                    }
                }
            }
        }
        let weyl_squared = contract_tensor4_sq(&weyl_down, g_inv);

        // Einstein tensor G_{μν} = R_{μν} − ½ g_{μν} R and T_{μν} = G_{μν} / (8π)
        let inv_8pi = 1.0 / (8.0 * PI);
        let mut einstein = [[0.0_f64; 4]; 4];
        let mut stress_energy = [[0.0_f64; 4]; 4];
        for mu in 0..4 {
            for nu in 0..4 {
                let val = ricci[mu][nu] - 0.5 * g[mu][nu] * ricci_scalar;
                einstein[mu][nu] = val;
                stress_energy[mu][nu] = val * inv_8pi;
            }
        }

        let mut stress_energy_mixed = [[0.0_f64; 4]; 4];
        for mu in 0..4 {
            for nu in 0..4 {
                let mut s = 0.0;
                for a in 0..4 {
                    s += g_inv[mu][a] * stress_energy[a][nu];
                }
                stress_energy_mixed[mu][nu] = s;
            }
        }
        let mut stress_energy_up = [[0.0_f64; 4]; 4];
        for mu in 0..4 {
            for nu in 0..4 {
                let mut s = 0.0;
                for b in 0..4 {
                    s += stress_energy_mixed[mu][b] * g_inv[nu][b];
                }
                stress_energy_up[mu][nu] = s;
            }
        }
        let mut stress_energy_trace = 0.0;
        for mu in 0..4 {
            stress_energy_trace += stress_energy_mixed[mu][mu];
        }

        let adm = adm_decomposition(jet);

        Self {
            jet: *jet,
            christoffel,
            d_christoffel,
            riemann_mixed,
            riemann_down,
            weyl_down,
            ricci,
            ricci_scalar,
            ricci_squared,
            kretschmann,
            weyl_squared,
            einstein,
            stress_energy,
            stress_energy_mixed,
            stress_energy_up,
            stress_energy_trace,
            adm,
        }
    }

    /// Minimum local curvature radius `r_curv` in geometric length units:
    ///
    /// `r_curv = min(|K|^{-1/4}, |R|^{-1/2}, |R_{μν} R^{μν}|^{-1/4}, (K_{ij} K^{ij})^{-1/2})`
    ///
    /// Returns `f64::INFINITY` in flat spacetime (all invariants zero). Used by
    /// the semiclassical reliability gauge (`docs/research/quantum-limits-on-spacetime-engineering.md`,
    /// item 8).
    pub fn min_curvature_radius(&self) -> f64 {
        let mut r = f64::INFINITY;
        let k_abs = self.kretschmann.abs();
        if k_abs > 0.0 {
            r = r.min(k_abs.powf(-0.25));
        }
        let r_abs = self.ricci_scalar.abs();
        if r_abs > 0.0 {
            r = r.min(r_abs.powf(-0.5));
        }
        let r2_abs = self.ricci_squared.abs();
        if r2_abs > 0.0 {
            r = r.min(r2_abs.powf(-0.25));
        }
        if let Some(adm) = &self.adm
            && adm.k_squared > 0.0
        {
            r = r.min(adm.k_squared.powf(-0.5));
        }
        r
    }

    /// Builds an orthonormal tetrad whose time leg `e_(0)` is the future-directed
    /// unit observer 4-velocity `observer` (`g(u, u) < 0`, normalized automatically).
    /// Returns `None` if `observer` is not strictly timelike.
    pub fn orthonormal_tetrad(&self, observer: &Vec4) -> Option<OrthonormalTetrad> {
        build_orthonormal_tetrad(&self.jet.g, observer)
    }

    /// Orthonormal tetrad of the Eulerian normal observer `n^μ = (1/α, β^i/α)`,
    /// if the constant-`t` slice is spacelike at this point.
    pub fn eulerian_tetrad(&self) -> Option<OrthonormalTetrad> {
        let adm = self.adm.as_ref()?;
        self.orthonormal_tetrad(&adm.eulerian_normal)
    }

    /// Electric tidal tensor `E_{(a)(b)} = R_{αμβν} e_{(a)}^α u^μ e_{(b)}^β u^ν`
    /// measured by an observer with timelike 4-velocity `observer`.
    pub fn tidal_tensor(&self, observer: &Vec4) -> Option<TidalTensor> {
        let tetrad = self.orthonormal_tetrad(observer)?;
        let u = tetrad.basis[0];
        let mut matrix = [[0.0_f64; 3]; 3];
        for a in 0..3 {
            let ea = tetrad.basis[a + 1];
            for b in a..3 {
                let eb = tetrad.basis[b + 1];
                let mut sum = 0.0;
                for al in 0..4 {
                    for mu in 0..4 {
                        for be in 0..4 {
                            for nu in 0..4 {
                                sum += self.riemann_down[al][mu][be][nu]
                                    * ea[al]
                                    * u[mu]
                                    * eb[be]
                                    * u[nu];
                            }
                        }
                    }
                }
                matrix[a][b] = sum;
                matrix[b][a] = sum;
            }
        }
        let eigenvalues = sym3_eigenvalues(matrix);
        let trace = matrix[0][0] + matrix[1][1] + matrix[2][2];
        let max_gradient = eigenvalues.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        Some(TidalTensor {
            matrix,
            eigenvalues,
            trace,
            max_gradient,
        })
    }

    /// Evaluates WEC, NEC, SEC, DEC and energy-flux causality over a sampled
    /// family of boosted timelike and null observers in the Eulerian orthonormal
    /// frame (or using `observer` if provided).
    ///
    /// Following Santiago-Schuster-Visser ([arXiv:2105.03079](https://arxiv.org/abs/2105.03079))
    /// and Warp Factory ([arXiv:2404.03095](https://arxiv.org/abs/2404.03095)),
    /// Eulerian positivity alone does not establish WEC, so all four conditions
    /// are checked across 70 spatial directions and 7 boost speeds up to `v = 0.995`.
    pub fn energy_conditions(&self) -> Option<EnergyConditions> {
        let tetrad = self.eulerian_tetrad()?;
        Some(self.energy_conditions_in_tetrad(&tetrad))
    }

    /// Evaluates observer-sampled energy conditions in an explicit orthonormal tetrad.
    pub fn energy_conditions_in_tetrad(&self, tetrad: &OrthonormalTetrad) -> EnergyConditions {
        // Transform T_{μν} into the orthonormal frame: T_{(a)(b)} = T_{μν} e_a^μ e_b^ν.
        let mut t_hat = [[0.0_f64; 4]; 4];
        for a in 0..4 {
            for b in a..4 {
                let mut s = 0.0;
                for mu in 0..4 {
                    for nu in 0..4 {
                        s += self.stress_energy[mu][nu] * tetrad.basis[a][mu] * tetrad.basis[b][nu];
                    }
                }
                t_hat[a][b] = s;
                t_hat[b][a] = s;
            }
        }
        let trace = -t_hat[0][0] + t_hat[1][1] + t_hat[2][2] + t_hat[3][3];
        let eulerian_density = t_hat[0][0];

        // Scale tolerance by local curvature so vacuum spacetimes (Schwarzschild,
        // Kerr) do not trip on O(1e-14) floating-point noise while small genuine
        // exotic densities still register.
        let curv_scale = self
            .kretschmann
            .abs()
            .sqrt()
            .max(self.ricci_scalar.abs())
            .max(self.ricci_squared.abs().sqrt());
        let t_scale = t_hat.iter().flatten().fold(0.0_f64, |m, v| m.max(v.abs()));
        let numerical_tolerance = 1e-11 * curv_scale.max(t_scale).max(1e-30);
        let flux_tol = numerical_tolerance * numerical_tolerance.max(t_scale.max(1e-15));

        let eval_t_uu = |u: [f64; 4]| -> f64 {
            let mut s = 0.0;
            for a in 0..4 {
                for b in 0..4 {
                    s += t_hat[a][b] * u[a] * u[b];
                }
            }
            s
        };

        // Energy flux j^{(a)} = -T^{(a)}_{(b)} u^{(b)} in orthonormal frame η = diag(-1,1,1,1):
        //   j^{(0)} = +T_{(0)(b)} u^{(b)}
        //   j^{(i)} = -T_{(i)(b)} u^{(b)}
        let eval_flux = |u: [f64; 4]| -> [f64; 4] {
            let mut j = [0.0; 4];
            for b in 0..4 {
                j[0] += t_hat[0][b] * u[b];
                j[1] -= t_hat[1][b] * u[b];
                j[2] -= t_hat[2][b] * u[b];
                j[3] -= t_hat[3][b] * u[b];
            }
            j
        };

        let j_eul = eval_flux([1.0, 0.0, 0.0, 0.0]);
        let eulerian_flux_norm_sq =
            j_eul[1] * j_eul[1] + j_eul[2] * j_eul[2] + j_eul[3] * j_eul[3] - j_eul[0] * j_eul[0];

        let mut wec_min = eulerian_density;
        let mut sec_min = eulerian_density + 0.5 * trace;
        let mut dec_min =
            j_eul[0] - (j_eul[1] * j_eul[1] + j_eul[2] * j_eul[2] + j_eul[3] * j_eul[3]).sqrt();
        let mut nec_min = f64::INFINITY;
        let mut max_flux_norm_sq = eulerian_flux_norm_sq;

        let dirs = sample_unit_directions();
        const SPEEDS: [f64; 6] = [0.25, 0.5, 0.75, 0.9, 0.98, 0.995];

        for d in &dirs {
            // Null vector k = (1, d̂)
            let k = [1.0, d[0], d[1], d[2]];
            let t_kk = eval_t_uu(k);
            nec_min = nec_min.min(t_kk);

            // Boosted timelike observers ũ = (1, v d̂) (normalized by u^(0) = γ)
            for &v in &SPEEDS {
                let u = [1.0, v * d[0], v * d[1], v * d[2]];
                let t_uu = eval_t_uu(u);
                wec_min = wec_min.min(t_uu);

                // (T_{μν} − ½ T g_{μν}) ũ^μ ũ^ν with g(ũ, ũ) = −(1 − v²)
                let sec_val = t_uu + 0.5 * trace * (1.0 - v * v);
                sec_min = sec_min.min(sec_val);

                let j = eval_flux(u);
                let j_space_sq = j[1] * j[1] + j[2] * j[2] + j[3] * j[3];
                let j_norm_sq = j_space_sq - j[0] * j[0];
                max_flux_norm_sq = max_flux_norm_sq.max(j_norm_sq);
                dec_min = dec_min.min(j[0] - j_space_sq.sqrt());
            }
        }

        // NEC is a boundary limit of WEC/SEC as v -> 1, so include it in WEC/SEC bounds.
        wec_min = wec_min.min(nec_min);
        sec_min = sec_min.min(nec_min);

        let wec_violated = wec_min < -numerical_tolerance;
        let nec_violated = nec_min < -numerical_tolerance;
        let sec_violated = sec_min < -numerical_tolerance;
        let dec_violated = dec_min < -numerical_tolerance;
        let spacelike_energy_flux = max_flux_norm_sq > flux_tol;

        EnergyConditions {
            eulerian_density,
            wec_min,
            nec_min,
            sec_min,
            dec_min,
            eulerian_flux_norm_sq,
            max_flux_norm_sq,
            numerical_tolerance,
            wec_violated,
            nec_violated,
            sec_violated,
            dec_violated,
            spacelike_energy_flux,
        }
    }
}

/// Computes the ADM decomposition and extrinsic curvature from a Tier-2 jet.
/// Returns `None` if `g^{00} ≥ 0` (the constant-`t` slice is not spacelike).
pub fn adm_decomposition(jet: &MetricJet2) -> Option<AdmDecomposition> {
    let g = &jet.g;
    let g_inv = &jet.g_inv;
    let dg = &jet.dg;

    if !(g_inv[0][0].is_finite() && g_inv[0][0] < 0.0) {
        return None;
    }
    let alpha2 = -1.0 / g_inv[0][0];
    let lapse = alpha2.sqrt();
    if !(lapse.is_finite() && lapse > 0.0) {
        return None;
    }

    let gamma: Mat3 = [
        [g[1][1], g[1][2], g[1][3]],
        [g[2][1], g[2][2], g[2][3]],
        [g[3][1], g[3][2], g[3][3]],
    ];
    let det_gamma = det3(&gamma);
    let m1 = gamma[0][0];
    let m2 = gamma[0][0] * gamma[1][1] - gamma[0][1] * gamma[1][0];
    let spacelike_slice = lapse > 0.0 && m1 > 0.0 && m2 > 0.0 && det_gamma > 0.0;

    // Warp-sim Alcubierre sign convention: g_{0i} = −β_i, g^{0i} = −β^i / α².
    let shift: Vec3 = [
        -alpha2 * g_inv[0][1],
        -alpha2 * g_inv[0][2],
        -alpha2 * g_inv[0][3],
    ];
    let shift_down: Vec3 = [-g[0][1], -g[0][2], -g[0][3]];

    let mut gamma_inv = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            gamma_inv[i][j] = g_inv[i + 1][j + 1] + shift[i] * shift[j] / alpha2;
        }
    }

    let eulerian_normal: Vec4 = [
        1.0 / lapse,
        shift[0] / lapse,
        shift[1] / lapse,
        shift[2] / lapse,
    ];

    // 3D Christoffel symbols ^{(3)}Γ^k_{ij} of γ_{ij}
    let mut gamma3_chris = [[[0.0_f64; 3]; 3]; 3];
    for k in 0..3 {
        for i in 0..3 {
            for j in i..3 {
                let mut s = 0.0;
                for l in 0..3 {
                    let br =
                        dg[i + 1][l + 1][j + 1] + dg[j + 1][l + 1][i + 1] - dg[l + 1][i + 1][j + 1];
                    s += gamma_inv[k][l] * br;
                }
                let val = 0.5 * s;
                gamma3_chris[k][i][j] = val;
                gamma3_chris[k][j][i] = val;
            }
        }
    }

    // D_i β_j = ∂_i β_j − ^{(3)}Γ^k_{ij} β_k, with ∂_i β_j = −∂_i g_{0j}
    let mut d_beta_down = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut cov = -dg[i + 1][0][j + 1];
            for k in 0..3 {
                cov -= gamma3_chris[k][i][j] * shift_down[k];
            }
            d_beta_down[i][j] = cov;
        }
    }

    // K_{ij} = −(1 / 2α)(∂_t γ_{ij} + D_i β_j + D_j β_i)
    let mut extrinsic_curvature = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in i..3 {
            let val = -0.5 * (dg[0][i + 1][j + 1] + d_beta_down[i][j] + d_beta_down[j][i]) / lapse;
            extrinsic_curvature[i][j] = val;
            extrinsic_curvature[j][i] = val;
        }
    }

    let mut trace_k = 0.0;
    let mut k_squared = 0.0;
    for i in 0..3 {
        for j in 0..3 {
            trace_k += gamma_inv[i][j] * extrinsic_curvature[i][j];
            let mut k_up_ij = 0.0;
            for a in 0..3 {
                for b in 0..3 {
                    k_up_ij += gamma_inv[i][a] * gamma_inv[j][b] * extrinsic_curvature[a][b];
                }
            }
            k_squared += extrinsic_curvature[i][j] * k_up_ij;
        }
    }

    // Euclidean curl ω = ∇ × β of the covariant/contravariant shift on flat slices
    // ∂_i β^j = ∂_i(γ^{jk} β_k); for general γ we use ∂_i β_j directly in curl
    // (which equals ∇ × β identically on flat slices γ_{ij} = δ_{ij}).
    let d_b = |coord_i: usize, comp_j: usize| -dg[coord_i + 1][0][comp_j + 1];
    let shift_vorticity = [
        d_b(1, 2) - d_b(2, 1),
        d_b(2, 0) - d_b(0, 2),
        d_b(0, 1) - d_b(1, 0),
    ];

    let beta_norm_sq =
        (shift[0] * shift_down[0] + shift[1] * shift_down[1] + shift[2] * shift_down[2]).max(0.0);
    let shift_over_lapse = beta_norm_sq.sqrt() / lapse;

    Some(AdmDecomposition {
        lapse,
        shift,
        shift_down,
        gamma,
        gamma_inv,
        det_gamma,
        spacelike_slice,
        eulerian_normal,
        extrinsic_curvature,
        trace_k,
        k_squared,
        shift_vorticity,
        shift_over_lapse,
    })
}

/// Computes `T_{αβγδ} T^{αβγδ}` by contracting all four indices with `g^{μν}`.
fn contract_tensor4_sq(t_down: &Tensor4, g_inv: &Mat4) -> f64 {
    // Raise one index at a time (4 passes of O(4^5) = 1024 flops instead of O(4^8) = 65536).
    let mut t1 = [[[[0.0_f64; 4]; 4]; 4]; 4];
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let mut s = 0.0;
                    for m in 0..4 {
                        s += g_inv[a][m] * t_down[m][b][c][d];
                    }
                    t1[a][b][c][d] = s;
                }
            }
        }
    }
    let mut t2 = [[[[0.0_f64; 4]; 4]; 4]; 4];
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let mut s = 0.0;
                    for m in 0..4 {
                        s += g_inv[b][m] * t1[a][m][c][d];
                    }
                    t2[a][b][c][d] = s;
                }
            }
        }
    }
    let mut t3 = [[[[0.0_f64; 4]; 4]; 4]; 4];
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let mut s = 0.0;
                    for m in 0..4 {
                        s += g_inv[c][m] * t2[a][b][m][d];
                    }
                    t3[a][b][c][d] = s;
                }
            }
        }
    }
    let mut total = 0.0;
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let mut t_up = 0.0;
                    for m in 0..4 {
                        t_up += g_inv[d][m] * t3[a][b][c][m];
                    }
                    total += t_down[a][b][c][d] * t_up;
                }
            }
        }
    }
    total
}

fn det3(m: &Mat3) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Builds a Lorentzian orthonormal tetrad `{e_0, e_1, e_2, e_3}` from a
/// timelike observer 4-velocity via modified Gram-Schmidt.
pub fn build_orthonormal_tetrad(g: &Mat4, observer: &Vec4) -> Option<OrthonormalTetrad> {
    let norm_sq = inner(g, observer, observer);
    if !(norm_sq.is_finite() && norm_sq < 0.0) {
        return None;
    }
    let inv_norm = (-norm_sq).sqrt().recip();
    let e0 = [
        observer[0] * inv_norm,
        observer[1] * inv_norm,
        observer[2] * inv_norm,
        observer[3] * inv_norm,
    ];

    let candidates: [Vec4; 4] = [
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 0.0],
    ];

    let mut basis = [e0, [0.0; 4], [0.0; 4], [0.0; 4]];
    let mut filled = 1usize;

    for cand in candidates {
        if filled == 4 {
            break;
        }
        let mut v = cand;
        // Two passes of Gram-Schmidt for full f64 orthogonality.
        for _ in 0..2 {
            // Project out timelike e_0 (g(e_0, e_0) = -1, so v += g(v, e_0) e_0).
            let c0 = inner(g, &v, &basis[0]);
            for mu in 0..4 {
                v[mu] += c0 * basis[0][mu];
            }
            // Project out spacelike e_1..e_{filled-1}.
            for prev in &basis[1..filled] {
                let cp = inner(g, &v, prev);
                for mu in 0..4 {
                    v[mu] -= cp * prev[mu];
                }
            }
        }
        let v_sq = inner(g, &v, &v);
        if v_sq.is_finite() && v_sq > 1e-12 {
            let inv = v_sq.sqrt().recip();
            basis[filled] = [v[0] * inv, v[1] * inv, v[2] * inv, v[3] * inv];
            filled += 1;
        }
    }

    (filled == 4).then_some(OrthonormalTetrad { basis })
}

/// Eigenvalues of a real symmetric 3×3 matrix via cyclic Jacobi rotations,
/// returned in ascending order `λ_0 ≤ λ_1 ≤ λ_2`.
pub fn sym3_eigenvalues(mut a: Mat3) -> Vec3 {
    for _ in 0..32 {
        // Find largest off-diagonal element.
        let (mut p, mut q, mut max_off) = (0usize, 1usize, a[0][1].abs());
        for (i, j) in [(0, 2), (1, 2)] {
            if a[i][j].abs() > max_off {
                p = i;
                q = j;
                max_off = a[i][j].abs();
            }
        }
        if max_off <= 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()).max(1e-300) {
            break;
        }
        let app = a[p][p];
        let aqq = a[q][q];
        let apq = a[p][q];
        let tau = (aqq - app) / (2.0 * apq);
        let t = if tau >= 0.0 {
            1.0 / (tau + (1.0 + tau * tau).sqrt())
        } else {
            -1.0 / (-tau + (1.0 + tau * tau).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;

        a[p][p] = app - t * apq;
        a[q][q] = aqq + t * apq;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
        let r = 3 - p - q;
        let arp = a[r][p];
        let arq = a[r][q];
        a[r][p] = c * arp - s * arq;
        a[p][r] = a[r][p];
        a[r][q] = s * arp + c * arq;
        a[q][r] = a[r][q];
    }
    let mut vals = [a[0][0], a[1][1], a[2][2]];
    vals.sort_by(|x, y| x.total_cmp(y));
    vals
}

/// Deterministic set of 70 unit spatial directions (6 cardinal axes + 64
/// golden-angle Fibonacci sphere points) for observer-sampled energy conditions.
fn sample_unit_directions() -> Vec<Vec3> {
    let mut dirs = Vec::with_capacity(70);
    dirs.extend_from_slice(&[
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ]);
    let n = 64usize;
    let golden_angle = PI * (3.0 - 5.0_f64.sqrt());
    for i in 0..n {
        let z = 1.0 - 2.0 * (i as f64 + 0.5) / (n as f64);
        let r = (1.0 - z * z).max(0.0).sqrt();
        let phi = golden_angle * (i as f64);
        dirs.push([r * phi.cos(), r * phi.sin(), z]);
    }
    dirs
}
