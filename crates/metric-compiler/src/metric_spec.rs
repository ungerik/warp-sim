//! High-level metric specifications and compilation to SSA [`Program`]s.
//!
//! Supports:
//! - Single-source metrics via [`MetricForm`] (`KerrSchild`, `Adm`, `General`),
//!   emitting `metric`, `inverse_metric`, `metric_and_inverse`, contracted
//!   `geodesic_accel` (via single-pass JVP + VJP), and the full 40-component
//!   `christoffel` tensor.
//! - N-entity composed ADM metrics via [`ComposedAdmSpec`] (R3-13): one
//!   symbolic entity perturbation `(Δα, Δβ)` is differentiated once and summed
//!   in a fixed-bound loop over the scene parameter buffer in both Rust and
//!   WGSL.

use crate::ad::DiffCache;
use crate::expr::{CompileError, CompileLimits, Coord, ExprGraph, ExprId};
use crate::ir::Program;

/// Upper-triangle index pairs `(a, b)` with `a <= b` for symmetric 4×4 tensors.
pub const SYM4_PAIRS: [(usize, usize); 10] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (1, 1),
    (1, 2),
    (1, 3),
    (2, 2),
    (2, 3),
    (3, 3),
];

/// Structural representation of a spacetime metric in coordinates `(t, x, y, z)`.
#[derive(Clone, Debug)]
pub enum MetricForm {
    /// Kerr-Schild form: `g_μν = η_μν + f l_μ l_ν` with null covector `l_μ`
    /// (`η^μν l_μ l_ν = 0`), so `g^μν = η^μν - f l^μ l^ν` with
    /// `l^μ = (-l_0, l_1, l_2, l_3)`.
    KerrSchild { f: ExprId, l: [ExprId; 4] },
    /// ADM form in warp-sim's Alcubierre sign convention:
    /// `ds² = -α² dt² + γ_ij (dx^i - β^i dt)(dx^j - β^j dt)`,
    /// so `g_00 = -α² + γ_ij β^i β^j`, `g_0i = -γ_ij β^j`, `g_ij = γ_ij`.
    /// `gamma: None` denotes a flat spatial slice `γ_ij = δ_ij`.
    Adm {
        alpha: ExprId,
        beta: [ExprId; 3],
        gamma: Option<[[ExprId; 3]; 3]>,
    },
    /// General symmetric 4×4 metric tensor `g[μ][ν]`. If `g_inv` is `None`,
    /// the symbolic inverse is derived via 2×2 sub-determinant Laplace expansion.
    General {
        g: [[ExprId; 4]; 4],
        g_inv: Option<[[ExprId; 4]; 4]>,
    },
}

/// Specification of a single-source analytic metric ready to compile.
#[derive(Clone, Debug)]
pub struct MetricSpec {
    pub name: String,
    pub form: MetricForm,
}

/// Raw tuple returned by `metric_jet2` evaluators: `(g, g_inv, dg, d2g)` where
/// `dg[α][μ][ν] = ∂_α g_μν` and `d2g[α][β][μ][ν] = ∂_α ∂_β g_μν`.
pub type RawMetricJet2 = (
    [[f64; 4]; 4],
    [[f64; 4]; 4],
    [[[f64; 4]; 4]; 4],
    [[[[f64; 4]; 4]; 4]; 4],
);

/// Compiled SSA programs for a single-source analytic metric.
#[derive(Clone, Debug)]
pub struct CompiledMetric {
    pub name: String,
    /// 10 symmetric components of `g_μν` in [`SYM4_PAIRS`] order.
    pub metric: Program,
    /// 10 symmetric components of `g^μν` in [`SYM4_PAIRS`] order.
    pub inverse_metric: Program,
    /// 20 components (`g_μν` then `g^μν`) sharing common subexpressions.
    pub metric_and_inverse: Program,
    /// 4 components of `a^μ = -Γ^μ_αβ k^α k^β` (contracted hot path).
    pub geodesic_accel: Program,
    /// 40 independent components `Γ^μ_αβ` (`μ ∈ 0..4`, `(α, β) ∈ SYM4_PAIRS`).
    pub christoffel: Program,
    /// Optional Tier-2 jet program (160 outputs: 10 `g`, 10 `g_inv`, 40 `dg`,
    /// 100 `d2g` in [`SYM4_PAIRS`] order) for curvature & stress-energy.
    pub metric_jet2: Option<Program>,
}

impl CompiledMetric {
    /// Compiles `spec` from `graph` (Tier 1 only), deriving the inverse metric
    /// (when not provided), contracted geodesic acceleration, and Christoffel
    /// symbols.
    pub fn compile(
        graph: &mut ExprGraph,
        spec: &MetricSpec,
        limits: CompileLimits,
    ) -> Result<Self, CompileError> {
        Self::compile_inner(graph, spec, limits, false)
    }

    /// Compiles `spec` from `graph` including Tier-2 first and second metric
    /// derivatives (`metric_jet2`) for the `layers::curvature` module.
    pub fn compile_with_jet2(
        graph: &mut ExprGraph,
        spec: &MetricSpec,
        limits: CompileLimits,
    ) -> Result<Self, CompileError> {
        Self::compile_inner(graph, spec, limits, true)
    }

    fn compile_inner(
        graph: &mut ExprGraph,
        spec: &MetricSpec,
        limits: CompileLimits,
        include_jet2: bool,
    ) -> Result<Self, CompileError> {
        let mut ad = DiffCache::new();
        let (g, g_inv, accel_exprs) = match &spec.form {
            MetricForm::KerrSchild { f, l } => {
                let (g, g_inv) = build_kerr_schild(graph, *f, *l);
                let accel = build_kerr_schild_accel(graph, &mut ad, *f, *l, &g_inv)?;
                (g, g_inv, accel)
            }
            MetricForm::Adm { alpha, beta, gamma } => {
                let (g, g_inv) = build_adm(graph, *alpha, *beta, gamma.as_ref());
                let accel = build_general_accel(graph, &mut ad, &g, &g_inv)?;
                (g, g_inv, accel)
            }
            MetricForm::General { g, g_inv } => {
                let g_inv = match g_inv {
                    Some(inv) => *inv,
                    None => invert_sym4(graph, g),
                };
                let accel = build_general_accel(graph, &mut ad, g, &g_inv)?;
                (*g, g_inv, accel)
            }
        };

        let christoffel_exprs = build_christoffel(graph, &mut ad, &g, &g_inv)?;

        let g_out: Vec<ExprId> = SYM4_PAIRS.iter().map(|&(a, b)| g[a][b]).collect();
        let g_inv_out: Vec<ExprId> = SYM4_PAIRS.iter().map(|&(a, b)| g_inv[a][b]).collect();
        let mut both_out = Vec::with_capacity(20);
        both_out.extend_from_slice(&g_out);
        both_out.extend_from_slice(&g_inv_out);

        let metric_jet2 = if include_jet2 {
            let mut jet_out = Vec::with_capacity(160);
            jet_out.extend_from_slice(&g_out);
            jet_out.extend_from_slice(&g_inv_out);
            let mut dg_sym = [[graph.zero(); 10]; 4];
            for c in Coord::ALL {
                for (p, &(m, n)) in SYM4_PAIRS.iter().enumerate() {
                    let d = ad.diff_coord(graph, g[m][n], c)?;
                    dg_sym[c.index()][p] = d;
                    jet_out.push(d);
                }
            }
            for &(a, b) in &SYM4_PAIRS {
                let cb = Coord::ALL[b];
                for p in 0..10 {
                    let d2 = ad.diff_coord(graph, dg_sym[a][p], cb)?;
                    jet_out.push(d2);
                }
            }
            Some(Program::lower(graph, &jet_out, limits)?)
        } else {
            None
        };

        Ok(Self {
            name: spec.name.clone(),
            metric: Program::lower(graph, &g_out, limits)?,
            inverse_metric: Program::lower(graph, &g_inv_out, limits)?,
            metric_and_inverse: Program::lower(graph, &both_out, limits)?,
            geodesic_accel: Program::lower(graph, &accel_exprs, limits)?,
            christoffel: Program::lower(graph, &christoffel_exprs, limits)?,
            metric_jet2,
        })
    }

    pub fn eval_metric(&self, x: &[f64; 4], params: &[f64]) -> [[f64; 4]; 4] {
        unpack_sym4(&self.metric.eval(x, &[0.0; 4], params))
    }

    pub fn eval_inverse_metric(&self, x: &[f64; 4], params: &[f64]) -> [[f64; 4]; 4] {
        unpack_sym4(&self.inverse_metric.eval(x, &[0.0; 4], params))
    }

    pub fn eval_geodesic_acceleration(
        &self,
        x: &[f64; 4],
        k: &[f64; 4],
        params: &[f64],
    ) -> [f64; 4] {
        let v = self.geodesic_accel.eval(x, k, params);
        [v[0], v[1], v[2], v[3]]
    }

    pub fn eval_christoffel(&self, x: &[f64; 4], params: &[f64]) -> [[[f64; 4]; 4]; 4] {
        unpack_christoffel(&self.christoffel.eval(x, &[0.0; 4], params))
    }

    /// Evaluates `(g, g_inv, dg, d2g)` if compiled with [`Self::compile_with_jet2`].
    pub fn eval_metric_jet2(&self, x: &[f64; 4], params: &[f64]) -> Option<RawMetricJet2> {
        let prog = self.metric_jet2.as_ref()?;
        let v = prog.eval(x, &[0.0; 4], params);
        let g = unpack_sym4(&v[0..10]);
        let g_inv = unpack_sym4(&v[10..20]);
        let mut dg = [[[0.0; 4]; 4]; 4];
        let mut idx = 20;
        for alpha in 0..4 {
            for &(m, n) in &SYM4_PAIRS {
                let val = v[idx];
                dg[alpha][m][n] = val;
                dg[alpha][n][m] = val;
                idx += 1;
            }
        }
        let mut d2g = [[[[0.0; 4]; 4]; 4]; 4];
        for &(a, b) in &SYM4_PAIRS {
            for &(m, n) in &SYM4_PAIRS {
                let val = v[idx];
                d2g[a][b][m][n] = val;
                d2g[a][b][n][m] = val;
                d2g[b][a][m][n] = val;
                d2g[b][a][n][m] = val;
                idx += 1;
            }
        }
        Some((g, g_inv, dg, d2g))
    }
}

/// Specification of a composed N-entity flat-slice ADM metric (R3-13):
///
/// ```text
/// α(x)   = 1 + Σ_{i=0}^{N-1} Δα(x; e_i)
/// β^a(x) =     Σ_{i=0}^{N-1} Δβ^a(x; e_i)
/// γ_ij   = δ_ij
/// ```
///
/// The compiler differentiates a single entity's `(Δα, Δβ)` once and emits
/// a parameter-buffer loop over `0..min(entity_count, MAX_ENTITIES)`.
#[derive(Clone, Debug)]
pub struct ComposedAdmSpec {
    pub name: String,
    /// Optional fast skip predicate expression: if `skip_if_nonneg >= 0.0`,
    /// this entity contributes zero (e.g., `|x - c|^2 - support^2`).
    pub skip_if_nonneg: Option<ExprId>,
    /// Per-entity contribution `Δα(x; e)` to the lapse (added to 1).
    pub delta_alpha: ExprId,
    /// Per-entity contribution `Δβ^i(x; e)` to the shift vector.
    pub delta_beta: [ExprId; 3],
}

/// Compiled SSA programs for an N-entity composed flat-slice ADM metric.
#[derive(Clone, Debug)]
pub struct CompiledComposedAdm {
    pub name: String,
    /// Whether all entity time derivatives `∂_t Δα, ∂_t Δβ` vanish statically.
    pub is_static: bool,
    /// Optional skip test program (1 output: skip entity when `>= 0.0`).
    pub skip_test: Option<Program>,
    /// Per-entity value program: `[Δα, Δβ_x, Δβ_y, Δβ_z]` (4 outputs).
    pub entity_values: Program,
    /// Per-entity value + coordinate derivative program (20 outputs):
    /// `[Δα, ∂_t Δα, ∂_x Δα, ∂_y Δα, ∂_z Δα,
    ///   Δβ_x, ∂_t Δβ_x, ∂_x Δβ_x, ∂_y Δβ_x, ∂_z Δβ_x,
    ///   Δβ_y, ∂_t Δβ_y, ∂_x Δβ_y, ∂_y Δβ_y, ∂_z Δβ_y,
    ///   Δβ_z, ∂_t Δβ_z, ∂_x Δβ_z, ∂_y Δβ_z, ∂_z Δβ_z]`.
    pub entity_fields: Program,
    /// Optional Tier-2 per-entity jet program (60 outputs): for each of
    /// `(Δα, Δβ_x, Δβ_y, Δβ_z)`, 1 value + 4 first partials + 10 second
    /// partials in [`SYM4_PAIRS`] order.
    pub entity_jet2: Option<Program>,
}

impl CompiledComposedAdm {
    pub fn compile(
        graph: &mut ExprGraph,
        spec: &ComposedAdmSpec,
        limits: CompileLimits,
    ) -> Result<Self, CompileError> {
        Self::compile_inner(graph, spec, limits, false)
    }

    pub fn compile_with_jet2(
        graph: &mut ExprGraph,
        spec: &ComposedAdmSpec,
        limits: CompileLimits,
    ) -> Result<Self, CompileError> {
        Self::compile_inner(graph, spec, limits, true)
    }

    fn compile_inner(
        graph: &mut ExprGraph,
        spec: &ComposedAdmSpec,
        limits: CompileLimits,
        include_jet2: bool,
    ) -> Result<Self, CompileError> {
        let mut ad = DiffCache::new();
        let mut d_alpha = [graph.zero(); 4];
        let mut d_beta = [[graph.zero(); 4]; 3];
        for c in Coord::ALL {
            d_alpha[c.index()] = ad.diff_coord(graph, spec.delta_alpha, c)?;
            for i in 0..3 {
                d_beta[i][c.index()] = ad.diff_coord(graph, spec.delta_beta[i], c)?;
            }
        }
        let is_static = graph.is_zero(d_alpha[0]) && d_beta.iter().all(|row| graph.is_zero(row[0]));

        let skip_test = match spec.skip_if_nonneg {
            Some(expr) => Some(Program::lower(graph, &[expr], limits)?),
            None => None,
        };
        let val_out = [
            spec.delta_alpha,
            spec.delta_beta[0],
            spec.delta_beta[1],
            spec.delta_beta[2],
        ];
        let mut field_out = Vec::with_capacity(20);
        field_out.push(spec.delta_alpha);
        field_out.extend_from_slice(&d_alpha);
        for i in 0..3 {
            field_out.push(spec.delta_beta[i]);
            field_out.extend_from_slice(&d_beta[i]);
        }

        let entity_jet2 = if include_jet2 {
            let mut jet_out = Vec::with_capacity(60);
            jet_out.push(spec.delta_alpha);
            jet_out.extend_from_slice(&d_alpha);
            for &(a, b) in &SYM4_PAIRS {
                jet_out.push(ad.diff_coord(graph, d_alpha[a], Coord::ALL[b])?);
            }
            for i in 0..3 {
                jet_out.push(spec.delta_beta[i]);
                jet_out.extend_from_slice(&d_beta[i]);
                for &(a, b) in &SYM4_PAIRS {
                    jet_out.push(ad.diff_coord(graph, d_beta[i][a], Coord::ALL[b])?);
                }
            }
            Some(Program::lower(graph, &jet_out, limits)?)
        } else {
            None
        };

        Ok(Self {
            name: spec.name.clone(),
            is_static,
            skip_test,
            entity_values: Program::lower(graph, &val_out, limits)?,
            entity_fields: Program::lower(graph, &field_out, limits)?,
            entity_jet2,
        })
    }

    /// Evaluates `(g, g_inv, dg, d2g)` across all `entities` if compiled with
    /// [`Self::compile_with_jet2`].
    pub fn eval_metric_jet2(&self, x: &[f64; 4], entities: &[Vec<f64>]) -> Option<RawMetricJet2> {
        let prog = self.entity_jet2.as_ref()?;
        let mut alpha = 1.0_f64;
        let mut d_alpha = [0.0_f64; 4];
        let mut d2_alpha = [[0.0_f64; 4]; 4];
        let mut beta = [0.0_f64; 3];
        let mut d_beta = [[0.0_f64; 4]; 3];
        let mut d2_beta = [[[0.0_f64; 4]; 4]; 3];
        for params in entities {
            if let Some(skip) = &self.skip_test
                && skip.eval(x, &[0.0; 4], params)[0] >= 0.0
            {
                continue;
            }
            let v = prog.eval(x, &[0.0; 4], params);
            alpha += v[0];
            for mu in 0..4 {
                d_alpha[mu] += v[1 + mu];
            }
            for (p, &(a, b)) in SYM4_PAIRS.iter().enumerate() {
                let val = v[5 + p];
                d2_alpha[a][b] += val;
                if a != b {
                    d2_alpha[b][a] += val;
                }
            }
            for i in 0..3 {
                let base = 15 + i * 15;
                beta[i] += v[base];
                for mu in 0..4 {
                    d_beta[i][mu] += v[base + 1 + mu];
                }
                for (p, &(a, b)) in SYM4_PAIRS.iter().enumerate() {
                    let val = v[base + 5 + p];
                    d2_beta[i][a][b] += val;
                    if a != b {
                        d2_beta[i][b][a] += val;
                    }
                }
            }
        }

        let b2 = beta[0] * beta[0] + beta[1] * beta[1] + beta[2] * beta[2];
        let g = [
            [-alpha * alpha + b2, -beta[0], -beta[1], -beta[2]],
            [-beta[0], 1.0, 0.0, 0.0],
            [-beta[1], 0.0, 1.0, 0.0],
            [-beta[2], 0.0, 0.0, 1.0],
        ];
        let inv_a2 = 1.0 / (alpha * alpha);
        let mut g_inv = [
            [
                -inv_a2,
                -beta[0] * inv_a2,
                -beta[1] * inv_a2,
                -beta[2] * inv_a2,
            ],
            [-beta[0] * inv_a2, 1.0, 0.0, 0.0],
            [-beta[1] * inv_a2, 0.0, 1.0, 0.0],
            [-beta[2] * inv_a2, 0.0, 0.0, 1.0],
        ];
        for i in 0..3 {
            for j in 0..3 {
                g_inv[i + 1][j + 1] -= beta[i] * beta[j] * inv_a2;
            }
        }
        let mut dg = [[[0.0; 4]; 4]; 4];
        for a in 0..4 {
            let b_dot_db = beta[0] * d_beta[0][a] + beta[1] * d_beta[1][a] + beta[2] * d_beta[2][a];
            dg[a][0][0] = -2.0 * alpha * d_alpha[a] + 2.0 * b_dot_db;
            for i in 0..3 {
                dg[a][0][i + 1] = -d_beta[i][a];
                dg[a][i + 1][0] = -d_beta[i][a];
            }
        }
        let mut d2g = [[[[0.0; 4]; 4]; 4]; 4];
        for a in 0..4 {
            for b in a..4 {
                let db_dot_db = d_beta[0][a] * d_beta[0][b]
                    + d_beta[1][a] * d_beta[1][b]
                    + d_beta[2][a] * d_beta[2][b];
                let b_dot_d2b = beta[0] * d2_beta[0][a][b]
                    + beta[1] * d2_beta[1][a][b]
                    + beta[2] * d2_beta[2][a][b];
                let tt = -2.0 * (d_alpha[a] * d_alpha[b] + alpha * d2_alpha[a][b])
                    + 2.0 * (db_dot_db + b_dot_d2b);
                d2g[a][b][0][0] = tt;
                d2g[b][a][0][0] = tt;
                for i in 0..3 {
                    let ti = -d2_beta[i][a][b];
                    d2g[a][b][0][i + 1] = ti;
                    d2g[a][b][i + 1][0] = ti;
                    d2g[b][a][0][i + 1] = ti;
                    d2g[b][a][i + 1][0] = ti;
                }
            }
        }
        Some((g, g_inv, dg, d2g))
    }

    fn accumulate_values(&self, x: &[f64; 4], entities: &[Vec<f64>]) -> (f64, [f64; 3]) {
        let mut alpha = 1.0;
        let mut beta = [0.0; 3];
        for params in entities {
            if let Some(skip) = &self.skip_test
                && skip.eval(x, &[0.0; 4], params)[0] >= 0.0
            {
                continue;
            }
            let v = self.entity_values.eval(x, &[0.0; 4], params);
            alpha += v[0];
            beta[0] += v[1];
            beta[1] += v[2];
            beta[2] += v[3];
        }
        (alpha, beta)
    }

    /// Accumulates `(α, ∂_μ α, β^i, ∂_μ β^i)` across all `entities`.
    fn accumulate_fields(
        &self,
        x: &[f64; 4],
        entities: &[Vec<f64>],
    ) -> (f64, [f64; 4], [f64; 3], [[f64; 4]; 3]) {
        let mut alpha = 1.0;
        let mut d_alpha = [0.0; 4];
        let mut beta = [0.0; 3];
        let mut d_beta = [[0.0; 4]; 3];
        for params in entities {
            if let Some(skip) = &self.skip_test
                && skip.eval(x, &[0.0; 4], params)[0] >= 0.0
            {
                continue;
            }
            let v = self.entity_fields.eval(x, &[0.0; 4], params);
            alpha += v[0];
            for mu in 0..4 {
                d_alpha[mu] += v[1 + mu];
            }
            for i in 0..3 {
                let base = 5 + i * 5;
                beta[i] += v[base];
                for mu in 0..4 {
                    d_beta[i][mu] += v[base + 1 + mu];
                }
            }
        }
        (alpha, d_alpha, beta, d_beta)
    }

    pub fn eval_metric(&self, x: &[f64; 4], entities: &[Vec<f64>]) -> [[f64; 4]; 4] {
        let (alpha, beta) = self.accumulate_values(x, entities);
        let b2 = beta[0] * beta[0] + beta[1] * beta[1] + beta[2] * beta[2];
        let mut g = [
            [-alpha * alpha + b2, -beta[0], -beta[1], -beta[2]],
            [-beta[0], 1.0, 0.0, 0.0],
            [-beta[1], 0.0, 1.0, 0.0],
            [-beta[2], 0.0, 0.0, 1.0],
        ];
        // Explicitly preserve symmetry.
        for i in 1..4 {
            g[i][0] = g[0][i];
        }
        g
    }

    pub fn eval_inverse_metric(&self, x: &[f64; 4], entities: &[Vec<f64>]) -> [[f64; 4]; 4] {
        let (alpha, beta) = self.accumulate_values(x, entities);
        let inv_a2 = 1.0 / (alpha * alpha);
        let mut g_inv = [
            [
                -inv_a2,
                -beta[0] * inv_a2,
                -beta[1] * inv_a2,
                -beta[2] * inv_a2,
            ],
            [-beta[0] * inv_a2, 1.0, 0.0, 0.0],
            [-beta[1] * inv_a2, 0.0, 1.0, 0.0],
            [-beta[2] * inv_a2, 0.0, 0.0, 1.0],
        ];
        for i in 0..3 {
            for j in 0..3 {
                g_inv[i + 1][j + 1] -= beta[i] * beta[j] * inv_a2;
            }
        }
        g_inv
    }

    pub fn eval_christoffel(&self, x: &[f64; 4], entities: &[Vec<f64>]) -> [[[f64; 4]; 4]; 4] {
        let (alpha, d_alpha, beta, d_beta) = self.accumulate_fields(x, entities);
        let inv_a2 = 1.0 / (alpha * alpha);
        let mut g_inv = [
            [
                -inv_a2,
                -beta[0] * inv_a2,
                -beta[1] * inv_a2,
                -beta[2] * inv_a2,
            ],
            [-beta[0] * inv_a2, 1.0, 0.0, 0.0],
            [-beta[1] * inv_a2, 0.0, 1.0, 0.0],
            [-beta[2] * inv_a2, 0.0, 0.0, 1.0],
        ];
        for i in 0..3 {
            for j in 0..3 {
                g_inv[i + 1][j + 1] -= beta[i] * beta[j] * inv_a2;
            }
        }
        // dg[gamma][a][b] = ∂_gamma g_ab
        let mut dg = [[[0.0; 4]; 4]; 4];
        for g in 0..4 {
            let b_dot_db = beta[0] * d_beta[0][g] + beta[1] * d_beta[1][g] + beta[2] * d_beta[2][g];
            dg[g][0][0] = -2.0 * alpha * d_alpha[g] + 2.0 * b_dot_db;
            for i in 0..3 {
                dg[g][0][i + 1] = -d_beta[i][g];
                dg[g][i + 1][0] = -d_beta[i][g];
            }
        }
        let mut gamma = [[[0.0; 4]; 4]; 4];
        for mu in 0..4 {
            for a in 0..4 {
                for b in a..4 {
                    let mut sum = 0.0;
                    for nu in 0..4 {
                        sum += g_inv[mu][nu] * (dg[a][nu][b] + dg[b][nu][a] - dg[nu][a][b]);
                    }
                    gamma[mu][a][b] = 0.5 * sum;
                    gamma[mu][b][a] = 0.5 * sum;
                }
            }
        }
        gamma
    }

    pub fn eval_geodesic_acceleration(
        &self,
        x: &[f64; 4],
        k: &[f64; 4],
        entities: &[Vec<f64>],
    ) -> [f64; 4] {
        let (alpha, d_alpha, beta, d_beta) = self.accumulate_fields(x, entities);
        let kt = k[0];
        // Directional derivatives along k: D_k α = k^μ ∂_μ α, D_k β^i = k^μ ∂_μ β^i
        let dk_alpha =
            k[0] * d_alpha[0] + k[1] * d_alpha[1] + k[2] * d_alpha[2] + k[3] * d_alpha[3];
        let dk_beta = std::array::from_fn::<f64, 3, _>(|i| {
            k[0] * d_beta[i][0] + k[1] * d_beta[i][1] + k[2] * d_beta[i][2] + k[3] * d_beta[i][3]
        });
        // B_ν = ½ ∂_ν (g_αβ k^α k^β) - D_k (g_να k^α)
        // With L_var = (-α² + |β|²) kt² - 2 kt (β·k⃗):
        //   ½ ∂_ν L_var = kt² (-α ∂_ν α + β·∂_ν β) - kt (k⃗·∂_ν β)
        // And p_t = (-α² + |β|²) kt - β·k⃗, p_i = -kt β^i + k^i:
        //   D_k p_t = (-2 α D_k α + 2 β·D_k β) kt - k⃗·D_k β
        //   D_k p_i = -kt D_k β^i
        let mut b = [0.0; 4];
        for nu in 0..4 {
            let b_dot_db =
                beta[0] * d_beta[0][nu] + beta[1] * d_beta[1][nu] + beta[2] * d_beta[2][nu];
            let k_dot_db = k[1] * d_beta[0][nu] + k[2] * d_beta[1][nu] + k[3] * d_beta[2][nu];
            b[nu] = kt * kt * (-alpha * d_alpha[nu] + b_dot_db) - kt * k_dot_db;
        }
        let b_dot_dkb = beta[0] * dk_beta[0] + beta[1] * dk_beta[1] + beta[2] * dk_beta[2];
        let k_dot_dkb = k[1] * dk_beta[0] + k[2] * dk_beta[1] + k[3] * dk_beta[2];
        b[0] -= (-2.0 * alpha * dk_alpha + 2.0 * b_dot_dkb) * kt - k_dot_dkb;
        for i in 0..3 {
            b[i + 1] += kt * dk_beta[i];
        }
        // a^μ = g^μν B_ν with W = (B_t + β·B⃗)/α²: a^t = -W, a^i = B_i - β^i W.
        let w = (b[0] + beta[0] * b[1] + beta[1] * b[2] + beta[2] * b[3]) / (alpha * alpha);
        [
            -w,
            b[1] - beta[0] * w,
            b[2] - beta[1] * w,
            b[3] - beta[2] * w,
        ]
    }
}

fn unpack_sym4(v: &[f64]) -> [[f64; 4]; 4] {
    let mut m = [[0.0; 4]; 4];
    for (idx, &(a, b)) in SYM4_PAIRS.iter().enumerate() {
        m[a][b] = v[idx];
        m[b][a] = v[idx];
    }
    m
}

fn unpack_christoffel(v: &[f64]) -> [[[f64; 4]; 4]; 4] {
    let mut gamma = [[[0.0; 4]; 4]; 4];
    let mut idx = 0;
    for mu in 0..4 {
        for &(a, b) in &SYM4_PAIRS {
            gamma[mu][a][b] = v[idx];
            gamma[mu][b][a] = v[idx];
            idx += 1;
        }
    }
    gamma
}

fn build_kerr_schild(
    graph: &mut ExprGraph,
    f: ExprId,
    l: [ExprId; 4],
) -> ([[ExprId; 4]; 4], [[ExprId; 4]; 4]) {
    let zero = graph.zero();
    let one = graph.one();
    let neg_one = graph.constant(-1.0);
    let eta = [neg_one, one, one, one];
    let l_up = [graph.neg(l[0]), l[1], l[2], l[3]];
    let mut g = [[zero; 4]; 4];
    let mut g_inv = [[zero; 4]; 4];
    for a in 0..4 {
        for b in a..4 {
            let fl = graph.mul(f, l[a]);
            let flb = graph.mul(fl, l[b]);
            let diag = if a == b { eta[a] } else { zero };
            let gab = graph.add(diag, flb);
            g[a][b] = gab;
            g[b][a] = gab;

            let flu = graph.mul(f, l_up[a]);
            let flub = graph.mul(flu, l_up[b]);
            let giab = graph.sub(diag, flub);
            g_inv[a][b] = giab;
            g_inv[b][a] = giab;
        }
    }
    (g, g_inv)
}

/// Exploits the Kerr-Schild rank-1 structure `g = η + f l⊗l` inside the
/// contracted identity `a^μ = g^μν (½ ∂_ν(f (l·k)²) - D_k(f (l·k) l_ν))`,
/// keeping the emitted expression as compact as a hand-written closed form.
fn build_kerr_schild_accel(
    graph: &mut ExprGraph,
    ad: &mut DiffCache,
    f: ExprId,
    l: [ExprId; 4],
    g_inv: &[[ExprId; 4]; 4],
) -> Result<[ExprId; 4], CompileError> {
    let k = graph.momenta();
    let lk_raw = graph.dot4(l, k);
    let lk = graph.let_explicit("lk", lk_raw);
    let flk_raw = graph.mul(f, lk);
    let flk = graph.let_explicit("flk", flk_raw);

    // L_ks = f (l·k)² = flk * lk
    let lag = graph.mul(flk, lk);
    let grad_lag = ad.grad_coords(graph, lag)?;

    // p_ν^ks = flk * l_ν
    let p_ks: [ExprId; 4] = std::array::from_fn(|nu| graph.mul(flk, l[nu]));
    let dp_ks = ad.directional_diff(graph, &p_ks, k)?;

    let half = graph.constant(0.5);
    let b: [ExprId; 4] = std::array::from_fn(|nu| {
        let half_gl = graph.mul(half, grad_lag[nu]);
        graph.sub(half_gl, dp_ks[nu])
    });

    // Contract a^μ = g^μν B_ν = η^μν B_ν - f (l^ν B_ν) l^μ!
    // Using the rank-1 inverse avoids 16 scalar multiplications.
    let _ = g_inv;
    let l_up = [graph.neg(l[0]), l[1], l[2], l[3]];
    let lb_raw = graph.dot4(l_up, b);
    let flb_raw = graph.mul(f, lb_raw);
    let flb = graph.let_explicit("flb", flb_raw);
    let neg_b0 = graph.neg(b[0]);
    let eta_b = [neg_b0, b[1], b[2], b[3]];
    Ok(std::array::from_fn(|mu| {
        let term = graph.mul(flb, l_up[mu]);
        graph.sub(eta_b[mu], term)
    }))
}

fn build_adm(
    graph: &mut ExprGraph,
    alpha: ExprId,
    beta: [ExprId; 3],
    gamma: Option<&[[ExprId; 3]; 3]>,
) -> ([[ExprId; 4]; 4], [[ExprId; 4]; 4]) {
    let zero = graph.zero();
    let one = graph.one();
    let a2_raw = graph.sqr(alpha);
    let a2 = graph.let_explicit("alpha2", a2_raw);
    let inv_a2_raw = graph.div(one, a2);
    let inv_a2 = graph.let_explicit("inv_alpha2", inv_a2_raw);

    let mut g = [[zero; 4]; 4];
    let mut g_inv = [[zero; 4]; 4];

    match gamma {
        None => {
            let b2 = graph.dot3(beta, beta);
            g[0][0] = graph.sub(b2, a2);
            for i in 0..3 {
                let nb = graph.neg(beta[i]);
                g[0][i + 1] = nb;
                g[i + 1][0] = nb;
                g[i + 1][i + 1] = one;
            }
            g_inv[0][0] = graph.neg(inv_a2);
            for i in 0..3 {
                let bi_inv = graph.mul(beta[i], inv_a2);
                let nbi = graph.neg(bi_inv);
                g_inv[0][i + 1] = nbi;
                g_inv[i + 1][0] = nbi;
                for j in i..3 {
                    let bibj = graph.mul(bi_inv, beta[j]);
                    let entry = if i == j {
                        graph.sub(one, bibj)
                    } else {
                        graph.neg(bibj)
                    };
                    g_inv[i + 1][j + 1] = entry;
                    g_inv[j + 1][i + 1] = entry;
                }
            }
        }
        Some(gam) => {
            // β_i = γ_ij β^j
            let beta_low: [ExprId; 3] = std::array::from_fn(|i| graph.dot3(gam[i], beta));
            let b2 = graph.dot3(beta, beta_low);
            g[0][0] = graph.sub(b2, a2);
            for i in 0..3 {
                let nb = graph.neg(beta_low[i]);
                g[0][i + 1] = nb;
                g[i + 1][0] = nb;
                for j in 0..3 {
                    g[i + 1][j + 1] = gam[i][j];
                }
            }
            let gam_inv = invert_sym3(graph, gam);
            g_inv[0][0] = graph.neg(inv_a2);
            for i in 0..3 {
                let bi_inv = graph.mul(beta[i], inv_a2);
                let nbi = graph.neg(bi_inv);
                g_inv[0][i + 1] = nbi;
                g_inv[i + 1][0] = nbi;
                for j in i..3 {
                    let bibj = graph.mul(bi_inv, beta[j]);
                    let entry = graph.sub(gam_inv[i][j], bibj);
                    g_inv[i + 1][j + 1] = entry;
                    g_inv[j + 1][i + 1] = entry;
                }
            }
        }
    }

    (g, g_inv)
}

/// General contracted geodesic acceleration via single-pass VJP + JVP:
/// `a^μ = g^μν (½ ∂_ν(g_αβ k^α k^β) - D_k(g_να k^α))`.
fn build_general_accel(
    graph: &mut ExprGraph,
    ad: &mut DiffCache,
    g: &[[ExprId; 4]; 4],
    g_inv: &[[ExprId; 4]; 4],
) -> Result<[ExprId; 4], CompileError> {
    let k = graph.momenta();
    let p: [ExprId; 4] = std::array::from_fn(|nu| graph.dot4(g[nu], k));
    let lag = graph.dot4(p, k);
    let grad_lag = ad.grad_coords(graph, lag)?;
    let dp = ad.directional_diff(graph, &p, k)?;

    let half = graph.constant(0.5);
    let b: [ExprId; 4] = std::array::from_fn(|nu| {
        let half_gl = graph.mul(half, grad_lag[nu]);
        graph.sub(half_gl, dp[nu])
    });

    Ok(std::array::from_fn(|mu| graph.dot4(g_inv[mu], b)))
}

/// Full 40-component Christoffel tensor `Γ^μ_αβ` (`μ ∈ 0..4, α <= β`).
fn build_christoffel(
    graph: &mut ExprGraph,
    ad: &mut DiffCache,
    g: &[[ExprId; 4]; 4],
    g_inv: &[[ExprId; 4]; 4],
) -> Result<Vec<ExprId>, CompileError> {
    let zero = graph.zero();
    // dg[gamma][a][b] = ∂_gamma g_ab
    let mut dg = [[[zero; 4]; 4]; 4];
    for c in Coord::ALL {
        let ci = c.index();
        for &(a, b) in &SYM4_PAIRS {
            let d = ad.diff_coord(graph, g[a][b], c)?;
            dg[ci][a][b] = d;
            dg[ci][b][a] = d;
        }
    }

    let half = graph.constant(0.5);
    let mut out = Vec::with_capacity(40);
    for mu in 0..4 {
        for &(a, b) in &SYM4_PAIRS {
            let mut terms = [zero; 4];
            for nu in 0..4 {
                let s1 = graph.add(dg[a][nu][b], dg[b][nu][a]);
                let bracket = graph.sub(s1, dg[nu][a][b]);
                terms[nu] = graph.mul(g_inv[mu][nu], bracket);
            }
            let sum = graph.sum(&terms);
            out.push(graph.mul(half, sum));
        }
    }
    Ok(out)
}

/// Symbolic inverse of a symmetric 3×3 matrix via cofactors.
fn invert_sym3(graph: &mut ExprGraph, m: &[[ExprId; 3]; 3]) -> [[ExprId; 3]; 3] {
    let c00 = det2(graph, m[1][1], m[1][2], m[2][1], m[2][2]);
    let c01 = det2(graph, m[1][2], m[1][0], m[2][2], m[2][0]);
    let c02 = det2(graph, m[1][0], m[1][1], m[2][0], m[2][1]);
    let c11 = det2(graph, m[0][0], m[0][2], m[2][0], m[2][2]);
    let c12 = det2(graph, m[0][1], m[0][0], m[2][1], m[2][0]);
    let c22 = det2(graph, m[0][0], m[0][1], m[1][0], m[1][1]);

    let det_raw = graph.dot3([m[0][0], m[0][1], m[0][2]], [c00, c01, c02]);
    let one = graph.one();
    let inv_det_raw = graph.div(one, det_raw);
    let inv_det = graph.let_explicit("inv_det3", inv_det_raw);

    let i00 = graph.mul(c00, inv_det);
    let i01 = graph.mul(c01, inv_det);
    let i02 = graph.mul(c02, inv_det);
    let i11 = graph.mul(c11, inv_det);
    let i12 = graph.mul(c12, inv_det);
    let i22 = graph.mul(c22, inv_det);
    [[i00, i01, i02], [i01, i11, i12], [i02, i12, i22]]
}

/// Symbolic inverse of a symmetric 4×4 matrix via 2×2 sub-determinant Laplace
/// expansion (24 multiplies + 1 division instead of 16 3×3 cofactors).
fn invert_sym4(graph: &mut ExprGraph, m: &[[ExprId; 4]; 4]) -> [[ExprId; 4]; 4] {
    let s0 = det2(graph, m[0][0], m[0][1], m[1][0], m[1][1]);
    let s1 = det2(graph, m[0][0], m[0][2], m[1][0], m[1][2]);
    let s2 = det2(graph, m[0][0], m[0][3], m[1][0], m[1][3]);
    let s3 = det2(graph, m[0][1], m[0][2], m[1][1], m[1][2]);
    let s4 = det2(graph, m[0][1], m[0][3], m[1][1], m[1][3]);
    let s5 = det2(graph, m[0][2], m[0][3], m[1][2], m[1][3]);

    let c5 = det2(graph, m[2][2], m[2][3], m[3][2], m[3][3]);
    let c4 = det2(graph, m[2][1], m[2][3], m[3][1], m[3][3]);
    let c3 = det2(graph, m[2][1], m[2][2], m[3][1], m[3][2]);
    let c2 = det2(graph, m[2][0], m[2][3], m[3][0], m[3][3]);
    let c1 = det2(graph, m[2][0], m[2][2], m[3][0], m[3][2]);
    let c0 = det2(graph, m[2][0], m[2][1], m[3][0], m[3][1]);

    let t0 = graph.mul(s0, c5);
    let t1 = graph.mul(s1, c4);
    let t2 = graph.mul(s2, c3);
    let t3 = graph.mul(s3, c2);
    let t4 = graph.mul(s4, c1);
    let t5 = graph.mul(s5, c0);
    let d01 = graph.sub(t0, t1);
    let d23 = graph.add(t2, t3);
    let d45 = graph.sub(t5, t4);
    let det_a = graph.add(d01, d23);
    let det_raw = graph.add(det_a, d45);
    let one = graph.one();
    let inv_det_raw = graph.div(one, det_raw);
    let inv_det = graph.let_explicit("inv_det4", inv_det_raw);

    let lin3 =
        |g: &mut ExprGraph, a: (ExprId, ExprId), b: (ExprId, ExprId), c: (ExprId, ExprId)| {
            let p0 = g.mul(a.0, a.1);
            let p1 = g.mul(b.0, b.1);
            let p2 = g.mul(c.0, c.1);
            let s = g.add(p0, p1);
            g.add(s, p2)
        };
    let n = |g: &mut ExprGraph, e: ExprId| g.neg(e);

    // Upper triangle of adjugate for symmetric 4×4:
    let a00 = {
        let nc4 = n(graph, c4);
        lin3(graph, (m[1][1], c5), (m[1][2], nc4), (m[1][3], c3))
    };
    let a01 = {
        let nc5 = n(graph, c5);
        let nc3 = n(graph, c3);
        lin3(graph, (m[0][1], nc5), (m[0][2], c4), (m[0][3], nc3))
    };
    let a02 = {
        let ns4 = n(graph, s4);
        lin3(graph, (m[3][1], s5), (m[3][2], ns4), (m[3][3], s3))
    };
    let a03 = {
        let ns5 = n(graph, s5);
        let ns3 = n(graph, s3);
        lin3(graph, (m[2][1], ns5), (m[2][2], s4), (m[2][3], ns3))
    };
    let a11 = {
        let nc2 = n(graph, c2);
        lin3(graph, (m[0][0], c5), (m[0][2], nc2), (m[0][3], c1))
    };
    let a12 = {
        let ns5 = n(graph, s5);
        let ns1 = n(graph, s1);
        lin3(graph, (m[3][0], ns5), (m[3][2], s2), (m[3][3], ns1))
    };
    let a13 = {
        let ns2 = n(graph, s2);
        lin3(graph, (m[2][0], s5), (m[2][2], ns2), (m[2][3], s1))
    };
    let a22 = {
        let ns2 = n(graph, s2);
        lin3(graph, (m[3][0], s4), (m[3][1], ns2), (m[3][3], s0))
    };
    let a23 = {
        let ns4 = n(graph, s4);
        let ns0 = n(graph, s0);
        lin3(graph, (m[2][0], ns4), (m[2][1], s2), (m[2][3], ns0))
    };
    let a33 = {
        let ns1 = n(graph, s1);
        lin3(graph, (m[2][0], s3), (m[2][1], ns1), (m[2][2], s0))
    };

    let scale = |g: &mut ExprGraph, e: ExprId| g.mul(e, inv_det);
    let i00 = scale(graph, a00);
    let i01 = scale(graph, a01);
    let i02 = scale(graph, a02);
    let i03 = scale(graph, a03);
    let i11 = scale(graph, a11);
    let i12 = scale(graph, a12);
    let i13 = scale(graph, a13);
    let i22 = scale(graph, a22);
    let i23 = scale(graph, a23);
    let i33 = scale(graph, a33);

    [
        [i00, i01, i02, i03],
        [i01, i11, i12, i13],
        [i02, i12, i22, i23],
        [i03, i13, i23, i33],
    ]
}

fn det2(graph: &mut ExprGraph, a: ExprId, b: ExprId, c: ExprId, d: ExprId) -> ExprId {
    let ad = graph.mul(a, d);
    let bc = graph.mul(b, c);
    graph.sub(ad, bc)
}
