//! Pure General-Relativity diagnostic overlays (`crates/layers`).
//!
//! Every overlay in this module is derived strictly from the spacetime metric
//! and its derivatives (no unmodelled plasma, corona, or artistic effects),
//! tagged with [`OverlayTier::GeneralRelativity`] so the UI's honesty layer
//! always distinguishes GR outputs from labelled non-GR layers
//! (`docs/designs/warp-sim.md`, Product surface).
//!
//! Provided overlays:
//! - 2D coordinate slices of curvature scalars (`Kretschmann`, `RicciScalar`,
//!   `WeylScalar`), stress-energy & energy conditions (`EulerianEnergyDensity`,
//!   `WecMinMargin`), tidal acceleration eigenvalue (`TidalMaxEigenvalue`),
//!   proper-time clock rate (`ClockRate` = `sqrt(-g_tt)`), and local horizon /
//!   surface-gravity temperature proxy (`HorizonTemperature` = `|∇α| / 2π` or
//!   `|∇(|β|-α)| / 2π` at trapping surfaces; Hawking 1975,
//!   [doi:10.1007/BF02345020](https://doi.org/10.1007/BF02345020);
//!   Finazzi, Liberati & Barceló 2009,
//!   [arXiv:0904.0141](https://arxiv.org/abs/0904.0141)).
//! - Static-observer frequency shift ratio `g = (k·u_cam) / (k·u_emit)` for a
//!   pixel grid or ray sample.
//! - Coarse bounds / tree-cell slice (`BoundsSliceOverlay`) for the Tree cells
//!   view tab and Explainer page 2.

use std::f64::consts::TAU;

use metric::bounds::{BoundsGrid, DomainBox};
use metric::{Christoffel, MetricDerivatives, MetricProvider};
use serde::{Deserialize, Serialize};

use crate::curvature::CurvaturePoint;

/// Provenance tag carried by every overlay output so the UI can enforce the
/// design's honesty layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayTier {
    /// Computed strictly from the GR metric, connection, or curvature tensor.
    GeneralRelativity,
    /// Explicitly labelled non-GR / phenomenological overlay (off by default).
    NonGrLabelled,
}

/// Which coordinate plane a 2D slice cuts through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlicePlane {
    /// `(x, y)` at fixed `z = offset`.
    Xy,
    /// `(x, z)` at fixed `y = offset`.
    Xz,
    /// `(y, z)` at fixed `x = offset`.
    Yz,
}

impl SlicePlane {
    /// Converts 2D slice coordinates `(u, v)` at `offset` and `time` into a
    /// 4-event `(t, x, y, z)`.
    pub fn event(self, time: f64, u: f64, v: f64, offset: f64) -> [f64; 4] {
        match self {
            Self::Xy => [time, u, v, offset],
            Self::Xz => [time, u, offset, v],
            Self::Yz => [time, offset, u, v],
        }
    }

    /// Axis labels `(u_label, v_label, normal_label)`.
    pub fn axis_labels(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Xy => ("x", "y", "z"),
            Self::Xz => ("x", "z", "y"),
            Self::Yz => ("y", "z", "x"),
        }
    }
}

/// Specification of a 2D diagnostic slice grid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OverlaySliceGrid {
    pub plane: SlicePlane,
    pub offset: f64,
    pub time: f64,
    pub half_extent: f64,
    pub width: u32,
    pub height: u32,
}

/// Pure-GR scalar field rendered on a 2D slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrOverlayField {
    /// Kretschmann scalar `K = R_{abcd} R^{abcd}`.
    Kretschmann,
    /// Ricci scalar `R = g^{ab} R_{ab}`.
    RicciScalar,
    /// Weyl invariant `C_{abcd} C^{abcd}` (vacuum tidal curvature).
    WeylScalar,
    /// Eulerian energy density `ρ_E = T_{μν} n^μ n^ν` (geometric units `G=c=1`).
    EulerianEnergyDensity,
    /// Minimum observed Weak Energy Condition margin `min_u T_{μν} u^μ u^ν`
    /// across boosted Eulerian frames (`< 0` marks WEC violation).
    WecMinMargin,
    /// Maximum absolute tidal tensor eigenvalue `max |λ_i(E^i_j)|`.
    TidalMaxEigenvalue,
    /// Static-observer proper-time clock rate `dτ/dt = √(-g_{tt})` where a
    /// static observer exists (`g_{tt} < 0`), `0` inside an ergosphere /
    /// superluminal shift region.
    ClockRate,
    /// Local surface-gravity temperature proxy `T_loc = |∇(α - |β|)| / (2π)`
    /// in geometric units (`ℏ = c = k_B = 1`), peaking on event and flow
    /// horizons (Hawking 1975; Finazzi, Liberati & Barceló 2009).
    HorizonTemperature,
    /// ADM lapse `α` (normal-observer clock rate).
    Lapse,
    /// Shift magnitude `|β|` (spatial frame-dragging / flow speed in units of c).
    ShiftSpeed,
}

impl GrOverlayField {
    /// Short human-readable title, formula, and geometric unit label.
    pub fn metadata(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Kretschmann => ("Kretschmann scalar", "K = R_{μνρσ} R^{μνρσ}", "L^-4"),
            Self::RicciScalar => ("Ricci scalar", "R = g^{μν} R_{μν}", "L^-2"),
            Self::WeylScalar => ("Weyl curvature", "C^2 = C_{μνρσ} C^{μνρσ}", "L^-4"),
            Self::EulerianEnergyDensity => {
                ("Eulerian energy density", "ρ_E = T_{μν} n^μ n^ν", "L^-2")
            }
            Self::WecMinMargin => (
                "Observer-sampled WEC margin",
                "min_u T_{μν} u^μ u^ν",
                "L^-2",
            ),
            Self::TidalMaxEigenvalue => ("Peak tidal gradient", "max |λ_i(R_{0i0j})|", "L^-2"),
            Self::ClockRate => ("Static clock rate", "dτ/dt = √(-g_{tt})", "1"),
            Self::HorizonTemperature => (
                "Local horizon temperature proxy",
                "T_loc = |∇(α - |β|)| / (2π)",
                "L^-1",
            ),
            Self::Lapse => ("ADM lapse", "α = (-g^{tt})^{-1/2}", "1"),
            Self::ShiftSpeed => ("Shift speed", "|β| = (γ_{ij} β^i β^j)^{1/2}", "c"),
        }
    }
}

/// Output of evaluating a pure-GR scalar field on a 2D slice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceOverlay {
    pub tier: OverlayTier,
    pub field: GrOverlayField,
    pub title: String,
    pub formula: String,
    pub units: String,
    pub width: u32,
    pub height: u32,
    pub half_extent: f64,
    pub plane: SlicePlane,
    pub offset: f64,
    pub time: f64,
    /// Row-major (`y * width + x`) scalar values; `0.0` at invalid / masked
    /// pixels (`valid[i] == false`).
    pub values: Vec<f64>,
    /// Whether the metric was valid and Lorentzian at each pixel.
    pub valid: Vec<bool>,
    /// Minimum finite valid value.
    pub min: f64,
    /// Maximum finite valid value.
    pub max: f64,
    /// 95th percentile of `|value|` over valid pixels (useful for robust color
    /// scaling without horizon poles dominating the map).
    pub abs_p95: f64,
    /// Fraction of pixels where `values[i] < -1e-12` (e.g. negative energy
    /// density or WEC violation area fraction).
    pub negative_fraction: f64,
}

/// Evaluates `field` across `grid` using the analytic Tier-2 derivative
/// provider `metric`.
pub fn compute_slice_overlay<M: MetricProvider + MetricDerivatives + ?Sized>(
    metric: &M,
    grid: OverlaySliceGrid,
    field: GrOverlayField,
) -> SliceOverlay {
    let w = grid.width.max(1) as usize;
    let h = grid.height.max(1) as usize;
    let n = w * h;
    let mut values = vec![0.0_f64; n];
    let mut valid = vec![false; n];
    let mut abs_samples = Vec::with_capacity(n);
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut neg_count = 0usize;
    let mut valid_count = 0usize;

    for iy in 0..h {
        let v = if h == 1 {
            0.0
        } else {
            // Top row = +half_extent, bottom row = -half_extent.
            grid.half_extent * (1.0 - 2.0 * (iy as f64) / ((h - 1) as f64))
        };
        for ix in 0..w {
            let u = if w == 1 {
                0.0
            } else {
                grid.half_extent * (-1.0 + 2.0 * (ix as f64) / ((w - 1) as f64))
            };
            let x = grid.plane.event(grid.time, u, v, grid.offset);
            let idx = iy * w + ix;
            if !metric.valid(&x) || !metric.in_domain(&x) || metric.inside_horizon(&x, -0.02) {
                continue;
            }
            let val = sample_field_at(metric, &x, field);
            if let Some(val) = val
                && val.is_finite()
            {
                values[idx] = val;
                valid[idx] = true;
                valid_count += 1;
                if val < min {
                    min = val;
                }
                if val > max {
                    max = val;
                }
                if val < -1e-12 {
                    neg_count += 1;
                }
                abs_samples.push(val.abs());
            }
        }
    }

    if valid_count == 0 {
        min = 0.0;
        max = 0.0;
    }
    abs_samples.sort_by(|a, b| a.total_cmp(b));
    let abs_p95 = if abs_samples.is_empty() {
        0.0
    } else {
        let idx = ((abs_samples.len() - 1) as f64 * 0.95).round() as usize;
        abs_samples[idx]
    };
    let negative_fraction = if valid_count > 0 {
        neg_count as f64 / valid_count as f64
    } else {
        0.0
    };
    let (title, formula, units) = field.metadata();

    SliceOverlay {
        tier: OverlayTier::GeneralRelativity,
        field,
        title: title.to_owned(),
        formula: formula.to_owned(),
        units: units.to_owned(),
        width: grid.width.max(1),
        height: grid.height.max(1),
        half_extent: grid.half_extent,
        plane: grid.plane,
        offset: grid.offset,
        time: grid.time,
        values,
        valid,
        min,
        max,
        abs_p95,
        negative_fraction,
    }
}

fn sample_field_at<M: MetricProvider + MetricDerivatives + ?Sized>(
    metric: &M,
    x: &[f64; 4],
    field: GrOverlayField,
) -> Option<f64> {
    match field {
        GrOverlayField::ClockRate => {
            let g = metric.metric(x);
            Some(if g[0][0] < 0.0 {
                (-g[0][0]).sqrt()
            } else {
                0.0
            })
        }
        GrOverlayField::Lapse => {
            let ginv = metric.inverse_metric(x);
            let a2 = -1.0 / ginv[0][0];
            (a2 > 0.0 && a2.is_finite()).then(|| a2.sqrt())
        }
        GrOverlayField::ShiftSpeed => {
            let g = metric.metric(x);
            let ginv = metric.inverse_metric(x);
            let a2 = -1.0 / ginv[0][0];
            if !(a2 > 0.0 && a2.is_finite()) {
                return None;
            }
            // |β|² = g_00 + α² (since g_00 = -α² + γ_ij β^i β^j).
            Some((g[0][0] + a2).max(0.0).sqrt())
        }
        GrOverlayField::HorizonTemperature => {
            // Compute |∇(α - |β|)| / (2π) from the Tier-1 metric jet dg.
            let jet = metric.metric_jet2(x);
            let g = jet.g;
            let ginv = jet.g_inv;
            let a2 = -1.0 / ginv[0][0];
            if !(a2 > 0.0 && a2.is_finite()) {
                return None;
            }
            let alpha = a2.sqrt();
            // α² = -1 / g^{00} => ∂_k α = -(α³ / 2) ∂_k g^{00}
            // and ∂_k g^{00} = -g^{0a} g^{0b} ∂_k g_{ab}.
            let mut grad_alpha = [0.0_f64; 3];
            let mut grad_beta2 = [0.0_f64; 3];
            let beta2 = (g[0][0] + a2).max(0.0);
            let beta_mag = beta2.sqrt();
            for k in 0..3 {
                let mut dg_inv00 = 0.0;
                for a in 0..4 {
                    for b in 0..4 {
                        dg_inv00 -= ginv[0][a] * ginv[0][b] * jet.dg[k + 1][a][b];
                    }
                }
                let da = -0.5 * alpha * alpha * alpha * dg_inv00;
                grad_alpha[k] = da;
                // β² = g_00 + α² => ∂_k (β²) = ∂_k g_00 + 2 α ∂_k α.
                grad_beta2[k] = jet.dg[k + 1][0][0] + 2.0 * alpha * da;
            }
            let mut grad_norm2 = 0.0;
            for k in 0..3 {
                let d_beta = if beta_mag > 1e-12 {
                    0.5 * grad_beta2[k] / beta_mag
                } else {
                    0.0
                };
                let d_diff = grad_alpha[k] - d_beta;
                grad_norm2 += d_diff * d_diff;
            }
            Some(grad_norm2.sqrt() / TAU)
        }
        GrOverlayField::Kretschmann
        | GrOverlayField::RicciScalar
        | GrOverlayField::WeylScalar
        | GrOverlayField::EulerianEnergyDensity
        | GrOverlayField::WecMinMargin
        | GrOverlayField::TidalMaxEigenvalue => {
            let c = CurvaturePoint::evaluate(metric, x);
            match field {
                GrOverlayField::Kretschmann => Some(c.kretschmann),
                GrOverlayField::RicciScalar => Some(c.ricci_scalar),
                GrOverlayField::WeylScalar => Some(c.weyl_squared),
                GrOverlayField::EulerianEnergyDensity => {
                    let adm = c.adm.as_ref()?;
                    let n = adm.eulerian_normal;
                    let mut rho = 0.0;
                    for mu in 0..4 {
                        for nu in 0..4 {
                            rho += c.stress_energy[mu][nu] * n[mu] * n[nu];
                        }
                    }
                    Some(rho)
                }
                GrOverlayField::WecMinMargin => c.energy_conditions().map(|ec| ec.wec_min),
                GrOverlayField::TidalMaxEigenvalue => {
                    let adm = c.adm.as_ref()?;
                    c.tidal_tensor(&adm.eulerian_normal).map(|t| t.max_gradient)
                }
                _ => unreachable!(),
            }
        }
    }
}

/// Cell classification inside a [`BoundsSliceOverlay`] (for the Tree cells view
/// tab and Explainer page 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundsCellStatus {
    /// Metric is flat within `1e-12`: rays cross the cell in one stride.
    EmptyFlat,
    /// Smooth curved valid region with a certified finite `step_cap`.
    CurvedValid,
    /// Cell touches a horizon, ergosphere, or non-Lorentzian region.
    InvalidOrHorizon,
}

/// One cell in a 2D slice through the coarse [`BoundsGrid`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoundsCellInfo {
    pub ix: usize,
    pub iy: usize,
    pub status: BoundsCellStatus,
    pub step_cap: f64,
    pub max_grad: f64,
    pub min_abs_det_g: f64,
}

/// 2D slice through a [`BoundsGrid`] for the Tree cells view tab and
/// Explainer page 2.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoundsSliceOverlay {
    pub tier: OverlayTier,
    pub plane: SlicePlane,
    pub offset: f64,
    pub half_extent: f64,
    pub dims: [usize; 2],
    pub total_cells_3d: usize,
    pub empty_fraction_3d: f64,
    pub invalid_fraction_3d: f64,
    pub gpu_bytes: usize,
    pub cells: Vec<BoundsCellInfo>,
}

/// Builds a [`BoundsGrid`] over `[-half_extent, half_extent]³` with `n_per_axis`
/// cells per axis and extracts the 2D slice at `plane` / `offset`.
pub fn compute_bounds_slice<M: MetricProvider + Christoffel + ?Sized>(
    metric: &M,
    time: f64,
    half_extent: f64,
    n_per_axis: usize,
    plane: SlicePlane,
    offset: f64,
) -> BoundsSliceOverlay {
    let n = n_per_axis.clamp(2, 32);
    let domain = DomainBox::cube(half_extent);
    let grid = BoundsGrid::from_analytic(metric, domain, [n, n, n], time, 3, 1.5);
    let cell_size = grid.cell_size();
    let all_cells = grid.cells();

    let normal_idx = (((offset - domain.min[0]) / cell_size[0]).floor() as isize)
        .clamp(0, (n as isize) - 1) as usize;

    let mut cells = Vec::with_capacity(n * n);
    for iy in 0..n {
        // Flip v so row 0 is +half_extent (consistent with SliceOverlay).
        let iv = n - 1 - iy;
        for ix in 0..n {
            let [gx, gy, gz] = match plane {
                SlicePlane::Xy => [ix, iv, normal_idx],
                SlicePlane::Xz => [ix, normal_idx, iv],
                SlicePlane::Yz => [normal_idx, ix, iv],
            };
            let cell = all_cells[(gx * n + gy) * n + gz];
            let cx = domain.min[0] + (gx as f64 + 0.5) * cell_size[0];
            let cy = domain.min[1] + (gy as f64 + 0.5) * cell_size[1];
            let cz = domain.min[2] + (gz as f64 + 0.5) * cell_size[2];
            let in_horizon = metric.inside_horizon(&[time, cx, cy, cz], 0.0);
            let status = if !cell.valid || in_horizon {
                BoundsCellStatus::InvalidOrHorizon
            } else if cell.empty {
                BoundsCellStatus::EmptyFlat
            } else {
                BoundsCellStatus::CurvedValid
            };
            let step_cap = if cell.valid && !cell.empty && cell.max_christoffel > 0.0 {
                0.25 / cell.max_christoffel
            } else {
                0.0
            };
            cells.push(BoundsCellInfo {
                ix,
                iy,
                status,
                step_cap,
                max_grad: cell.max_christoffel,
                min_abs_det_g: (-cell.det_g_upper).max(0.0),
            });
        }
    }

    BoundsSliceOverlay {
        tier: OverlayTier::GeneralRelativity,
        plane,
        offset,
        half_extent,
        dims: [n, n],
        total_cells_3d: n * n * n,
        empty_fraction_3d: grid.empty_volume_fraction(),
        invalid_fraction_3d: grid.invalid_volume_fraction(),
        gpu_bytes: grid.gpu_bytes(),
        cells,
    }
}
