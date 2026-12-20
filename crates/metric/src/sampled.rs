//! Quasi-static sparse 3D brick-grid Sampled backend (`docs/designs/warp-sim.md`,
//! "Sampled backend: provider contract, two modes, proof gates").
//!
//! Architecture:
//! - Stores **ADM primitives** (`α`, `β^i`, and optional symmetric `γ_{ij}`),
//!   never raw `g_{μν}` components, using [`AdmLayout`] so shift-only lobes
//!   store 3 floats/sample instead of 10 (or 150 for precomputed derivatives).
//! - Each active brick holds `BRICK_CELLS³ = 4³` interior cells backed by
//!   `BRICK_CTRL³ = 7³` uniform cubic B-spline control points (1-cell ghost
//!   margin on all 6 faces, matching-level continuous `C²` across every brick
//!   face).
//! - Control points are computed locally via the separable `O(h⁴)` cubic
//!   B-spline quasi-interpolant `c_i = −(1/6) f_{i−1} + (4/3) f_i − (1/6) f_{i+1}`,
//!   giving `O(h⁴)` metric accuracy and `O(h³)` Christoffel / geodesic
//!   convergence with zero global linear solve.
//! - **Whole-cell Lorentzian certification**: because cubic B-spline basis
//!   functions are non-negative and sum to 1 everywhere on `[0, 1]³`, checking
//!   `α ≥ α_min > 0`, `γ ⪰ λ_min I`, and `α_min² λ_min³ ≥ DET_G_MARGIN` on all
//!   `7³` control points mathematically certifies Lorentzian signature at every
//!   interior point of the brick.
//! - **Metric-compatible connection**: Christoffels and geodesic acceleration
//!   are derived by analytically differentiating the reconstructed cubic
//!   B-spline (no separately stored/interpolated `∂g`).
//! - Active bricks are Morton-ordered under a shallow top-level brick index with
//!   6-neighbour links and an explicit WebGPU byte-budget calculation
//!   ([`GpuMemoryLayout`]).

use crate::bounds::{BoundsGrid, CellBounds, DET_G_MARGIN, DomainBox};
use crate::{Chart, Christoffel, ChristoffelSymbols, ETA, Mat4, MetricProvider, Vec4};

/// Interior cells per brick along each spatial axis (`4³ = 64` cells/brick).
pub const BRICK_CELLS: usize = 4;
/// Cubic B-spline control points per brick along each spatial axis
/// (`BRICK_CELLS + 3 = 7`, covering indices `-1..=5` so every cell's `4³`
/// stencil lies completely inside a single brick).
pub const BRICK_CTRL: usize = BRICK_CELLS + 3;
/// Samples per brick axis needed to build `BRICK_CTRL` quasi-interpolated
/// control points (`BRICK_CTRL + 2 = 9`).
const BRICK_RAW: usize = BRICK_CTRL + 2;
/// Sentinel brick index for exact flat Minkowski bricks.
pub const BRICK_EMPTY: u32 = u32::MAX;
/// Sentinel brick index for uncertified / invalid bricks (rays terminate
/// `INVALID_METRIC`).
pub const BRICK_INVALID: u32 = u32::MAX - 1;
/// WebGPU 1.0 default storage-binding limit (128 MiB).
pub const WEBGPU_STORAGE_BINDING_LIMIT_BYTES: usize = 128 * 1024 * 1024;
/// Minimum certified lapse across a brick's control-point convex hull.
const MIN_CERTIFIED_LAPSE: f64 = 1e-4;
/// Minimum certified eigenvalue of `γ_{ij}` across a brick's control-point convex hull.
const MIN_CERTIFIED_GAMMA_EIG: f64 = 1e-4;

/// Which ADM components a [`SampledMetric`] stores per control point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdmLayout {
    /// Unit lapse `α = 1`, flat spatial slice `γ_{ij} = δ_{ij}`; stores only
    /// `[β^x, β^y, β^z]` (3 floats/sample).
    ShiftOnly,
    /// Flat spatial slice `γ_{ij} = δ_{ij}`; stores `[α, β^x, β^y, β^z]`
    /// (4 floats/sample).
    LapseAndShift,
    /// General ADM slice; stores `[α, β^x, β^y, β^z, γ_xx, γ_xy, γ_xz, γ_yy, γ_yz, γ_zz]`
    /// (10 floats/sample).
    FullAdm,
}

impl AdmLayout {
    pub const fn floats_per_sample(self) -> usize {
        match self {
            Self::ShiftOnly => 3,
            Self::LapseAndShift => 4,
            Self::FullAdm => 10,
        }
    }
}

/// Behaviour of a [`SampledMetric`] outside its declared root [`DomainBox`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExteriorPolicy {
    /// Leaving the root domain sets `in_domain(x) == false` (`OUT_OF_DOMAIN`).
    OutOfDomain,
    /// Outside the root domain spacetime is exact flat Minkowski (`in_domain == true`),
    /// appropriate for compactly supported warp lobes whose sky sits far outside
    /// the sampled support box.
    FlatMinkowski,
}

/// Configuration for building a quasi-static [`SampledMetric`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampledConfig {
    pub domain: DomainBox,
    /// Number of bricks along `(x, y, z)`; total cells = `brick_dims * BRICK_CELLS`.
    pub brick_dims: [usize; 3],
    pub layout: AdmLayout,
    pub exterior: ExteriorPolicy,
    /// Coordinate time at which the quasi-static slice is sampled.
    pub sample_time: f64,
    /// Optional horizon radius `r_h` for black-hole capture checks (`r < r_h(1 − δ)`).
    pub horizon_radius: Option<f64>,
    /// Optional spin parameter `a` so Kerr-Schild horizon checks use `kerr_radius`.
    pub horizon_spin: f64,
    /// Chart declaration carried through `MetricProvider::chart`.
    pub chart: Chart,
}

impl SampledConfig {
    /// Cell spacing `(hx, hy, hz)`.
    pub fn cell_size(&self) -> [f64; 3] {
        let ext = self.domain.extent();
        [
            ext[0] / (self.brick_dims[0] * BRICK_CELLS) as f64,
            ext[1] / (self.brick_dims[1] * BRICK_CELLS) as f64,
            ext[2] / (self.brick_dims[2] * BRICK_CELLS) as f64,
        ]
    }
}

/// Explicit GPU byte-budget accounting for a [`SampledMetric`] (computed from
/// actual buffer counts, never asserted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuMemoryLayout {
    pub total_bricks: usize,
    pub active_bricks: usize,
    pub empty_bricks: usize,
    pub invalid_bricks: usize,
    pub floats_per_sample: usize,
    /// Active brick control points stored as `f32` (`active_bricks * 7³ * floats * 4`).
    pub samples_bytes: usize,
    /// Dense top-level brick index (`total_bricks * 4`).
    pub index_bytes: usize,
    /// 6-neighbour links per active brick (`active_bricks * 6 * 4`).
    pub neighbors_bytes: usize,
    /// Per-brick bounds & flags (`total_bricks * 16`).
    pub bounds_bytes: usize,
    /// Single-revision total GPU bytes.
    pub single_buffer_bytes: usize,
    /// Double-buffered total GPU bytes (live revision + rebuild target).
    pub double_buffer_bytes: usize,
    /// Number of 128 MiB WebGPU storage bindings needed for `samples_bytes`.
    pub sample_storage_bindings_128mib: usize,
}

/// One allocated brick in Morton order.
#[derive(Clone, Debug)]
struct Brick {
    /// Brick coordinates `(bx, by, bz)`.
    coord: [usize; 3],
    /// Morton code of `coord`.
    morton: u64,
    /// 6-neighbour indices (`-x, +x, -y, +y, -z, +z`): active slot, `BRICK_EMPTY`,
    /// or `BRICK_INVALID` (or `BRICK_EMPTY` at the outer domain boundary).
    neighbors: [u32; 6],
    /// Offset into `SampledMetric::ctrl_data` (in `f64` elements).
    data_offset: usize,
    /// Whole-brick conservative bounds.
    bounds: CellBounds,
}

/// Quasi-static sparse 3D brick-grid sampled metric with cubic B-spline ADM
/// reconstruction and convex-hull Lorentzian validity certification.
#[derive(Clone, Debug)]
pub struct SampledMetric {
    config: SampledConfig,
    cell_size: [f64; 3],
    brick_size: [f64; 3],
    /// Top-level dense index `((bx * by_dim) + by) * bz_dim + bz` →
    /// active brick index `0..bricks.len()`, `BRICK_EMPTY`, or `BRICK_INVALID`.
    index: Vec<u32>,
    /// Morton-ordered active bricks.
    bricks: Vec<Brick>,
    /// Packed `f64` control-point pool (`bricks.len() * 7³ * floats_per_sample`).
    ctrl_data: Vec<f64>,
    /// Coarse bounds grid (one cell per brick) sharing exact brick validity & bounds.
    bounds: BoundsGrid,
}

impl SampledMetric {
    /// Samples any [`MetricProvider`] at `config.sample_time` into a sparse
    /// Morton-ordered cubic B-spline ADM brick grid, certifying Lorentzian
    /// validity over each brick's control-point convex hull.
    pub fn from_provider<M: MetricProvider + ?Sized>(metric: &M, config: SampledConfig) -> Self {
        let [bx_dim, by_dim, bz_dim] = config.brick_dims;
        assert!(bx_dim > 0 && by_dim > 0 && bz_dim > 0);
        let cell_size = config.cell_size();
        let brick_size = [
            cell_size[0] * BRICK_CELLS as f64,
            cell_size[1] * BRICK_CELLS as f64,
            cell_size[2] * BRICK_CELLS as f64,
        ];
        let total_bricks = bx_dim * by_dim * bz_dim;
        let stride = config.layout.floats_per_sample();
        let flat_eps = 1e-13;

        // Pass 1: build Morton-sorted brick coordinates.
        let mut ordered: Vec<(u64, [usize; 3])> = Vec::with_capacity(total_bricks);
        for bx in 0..bx_dim {
            for by in 0..by_dim {
                for bz in 0..bz_dim {
                    ordered.push((
                        morton_encode3(bx as u32, by as u32, bz as u32),
                        [bx, by, bz],
                    ));
                }
            }
        }
        ordered.sort_unstable_by_key(|&(m, _)| m);

        let mut index = vec![BRICK_EMPTY; total_bricks];
        let mut cell_bounds = vec![CellBounds::FLAT; total_bricks];
        let mut bricks: Vec<Brick> = Vec::new();
        let mut ctrl_data: Vec<f64> = Vec::new();

        // Scratch buffers reused per brick.
        let mut raw = vec![0.0_f64; BRICK_RAW * BRICK_RAW * BRICK_RAW * stride];
        let mut ctrl = vec![0.0_f64; BRICK_CTRL * BRICK_CTRL * BRICK_CTRL * stride];

        for (morton, coord) in ordered {
            let [bx, by, bz] = coord;
            let flat = (bx * by_dim + by) * bz_dim + bz;

            // Sample 9³ nodal ADM primitives covering [-2..=6] relative to brick origin.
            let mut all_valid = true;
            let mut all_flat = true;
            'sample: for sx in 0..BRICK_RAW {
                let gx = (bx * BRICK_CELLS) as isize + (sx as isize - 2);
                let px = config.domain.min[0] + gx as f64 * cell_size[0];
                for sy in 0..BRICK_RAW {
                    let gy = (by * BRICK_CELLS) as isize + (sy as isize - 2);
                    let py = config.domain.min[1] + gy as f64 * cell_size[1];
                    for sz in 0..BRICK_RAW {
                        let gz = (bz * BRICK_CELLS) as isize + (sz as isize - 2);
                        let pz = config.domain.min[2] + gz as f64 * cell_size[2];
                        let x = [config.sample_time, px, py, pz];
                        if !metric.valid(&x) || !metric.in_domain(&x) {
                            all_valid = false;
                            all_flat = false;
                            break 'sample;
                        }
                        let Some(adm) = extract_adm(metric, &x) else {
                            all_valid = false;
                            all_flat = false;
                            break 'sample;
                        };
                        if !adm.is_flat(flat_eps) {
                            all_flat = false;
                        }
                        let base = ((sx * BRICK_RAW + sy) * BRICK_RAW + sz) * stride;
                        adm.write_into(config.layout, &mut raw[base..base + stride]);
                    }
                }
            }

            if !all_valid {
                index[flat] = BRICK_INVALID;
                cell_bounds[flat] = CellBounds::INVALID;
                continue;
            }
            if all_flat {
                index[flat] = BRICK_EMPTY;
                cell_bounds[flat] = CellBounds::FLAT;
                continue;
            }

            // Compute separable 3D O(h⁴) cubic B-spline quasi-interpolant control points.
            quasi_interpolate_3d(&raw, stride, &mut ctrl);

            // Whole-brick Lorentzian certification over the control-point convex hull!
            let Some(cert) = certify_control_points(&ctrl, config.layout) else {
                index[flat] = BRICK_INVALID;
                cell_bounds[flat] = CellBounds::INVALID;
                continue;
            };

            let data_offset = ctrl_data.len();
            ctrl_data.extend_from_slice(&ctrl);
            let brick_slot = bricks.len() as u32;
            index[flat] = brick_slot;

            // Estimate conservative Christoffel bound at brick cell centres.
            let max_chris =
                estimate_brick_max_christoffel(&ctrl_data[data_offset..], config.layout, cell_size);
            let bnds = CellBounds {
                valid: true,
                empty: false,
                min_lapse: cert.min_lapse,
                max_christoffel: max_chris * 1.5,
                det_g_upper: cert.det_g_upper,
            };
            cell_bounds[flat] = bnds;
            bricks.push(Brick {
                coord,
                morton,
                neighbors: [BRICK_EMPTY; 6],
                data_offset,
                bounds: bnds,
            });
        }

        // Pass 2: populate 6-neighbour links for every active brick.
        for brick in &mut bricks {
            let [bx, by, bz] = brick.coord;
            let lookup = |x: isize, y: isize, z: isize| -> u32 {
                if x < 0
                    || y < 0
                    || z < 0
                    || x >= bx_dim as isize
                    || y >= by_dim as isize
                    || z >= bz_dim as isize
                {
                    BRICK_EMPTY
                } else {
                    index[(x as usize * by_dim + y as usize) * bz_dim + z as usize]
                }
            };
            brick.neighbors = [
                lookup(bx as isize - 1, by as isize, bz as isize),
                lookup(bx as isize + 1, by as isize, bz as isize),
                lookup(bx as isize, by as isize - 1, bz as isize),
                lookup(bx as isize, by as isize + 1, bz as isize),
                lookup(bx as isize, by as isize, bz as isize - 1),
                lookup(bx as isize, by as isize, bz as isize + 1),
            ];
        }

        let bounds = BoundsGrid::from_cells(config.domain, config.brick_dims, cell_bounds);

        Self {
            config,
            cell_size,
            brick_size,
            index,
            bricks,
            ctrl_data,
            bounds,
        }
    }

    pub fn config(&self) -> SampledConfig {
        self.config
    }

    pub fn bounds(&self) -> &BoundsGrid {
        &self.bounds
    }

    pub fn cell_size(&self) -> [f64; 3] {
        self.cell_size
    }

    pub fn brick_size(&self) -> [f64; 3] {
        self.brick_size
    }

    pub fn active_brick_count(&self) -> usize {
        self.bricks.len()
    }

    /// Fraction of the sampled domain occupied by uncertified / invalid bricks.
    pub fn invalid_volume_fraction(&self) -> f64 {
        self.bounds.invalid_volume_fraction()
    }

    /// Explicit WebGPU byte layout for this brick grid.
    pub fn gpu_memory_layout(&self) -> GpuMemoryLayout {
        let total_bricks = self.index.len();
        let active_bricks = self.bricks.len();
        let empty_bricks = self.index.iter().filter(|&&id| id == BRICK_EMPTY).count();
        let invalid_bricks = self.index.iter().filter(|&&id| id == BRICK_INVALID).count();
        let floats_per_sample = self.config.layout.floats_per_sample();
        let samples_bytes =
            active_bricks * BRICK_CTRL * BRICK_CTRL * BRICK_CTRL * floats_per_sample * 4;
        let index_bytes = total_bricks * 4;
        let neighbors_bytes = active_bricks * 6 * 4;
        let bounds_bytes = self.bounds.gpu_bytes();
        let single_buffer_bytes = samples_bytes + index_bytes + neighbors_bytes + bounds_bytes;
        let sample_storage_bindings_128mib = samples_bytes
            .div_ceil(WEBGPU_STORAGE_BINDING_LIMIT_BYTES)
            .max(1);
        GpuMemoryLayout {
            total_bricks,
            active_bricks,
            empty_bricks,
            invalid_bricks,
            floats_per_sample,
            samples_bytes,
            index_bytes,
            neighbors_bytes,
            bounds_bytes,
            single_buffer_bytes,
            double_buffer_bytes: single_buffer_bytes * 2,
            sample_storage_bindings_128mib,
        }
    }

    /// Neighbor brick indices (`-x, +x, -y, +y, -z, +z`) of an active brick slot.
    pub fn brick_neighbors(&self, active_slot: u32) -> Option<[u32; 6]> {
        self.bricks.get(active_slot as usize).map(|b| b.neighbors)
    }

    /// Morton code of an active brick slot (monotonically increasing across `0..active_brick_count()`).
    pub fn brick_morton(&self, active_slot: u32) -> Option<u64> {
        self.bricks.get(active_slot as usize).map(|b| b.morton)
    }

    /// Bounds of an active brick slot.
    pub fn brick_bounds(&self, active_slot: u32) -> Option<CellBounds> {
        self.bricks.get(active_slot as usize).map(|b| b.bounds)
    }

    /// Locates `(brick_coord, flat_index, brick_slot)` for spatial position `p`.
    fn locate_brick(&self, p: &[f64; 3]) -> Option<([usize; 3], usize, u32)> {
        let bcoord = self.bounds.locate(p)?;
        let flat = self.bounds.flat_index(bcoord);
        Some((bcoord, flat, self.index[flat]))
    }

    /// The control points of the active brick holding `x`, the brick-relative
    /// cell there and the offset in it: `None` outside the domain and in empty
    /// or invalid bricks, where every evaluation falls back to flat space.
    fn brick_cell(&self, x: &Vec4) -> Option<(&[f64], [usize; 3], [f64; 3])> {
        let p = [x[1], x[2], x[3]];
        let (bcoord, _, slot) = self.locate_brick(&p)?;
        if slot == BRICK_EMPTY || slot == BRICK_INVALID {
            return None;
        }
        let brick = &self.bricks[slot as usize];
        let ctrl = &self.ctrl_data[brick.data_offset..];

        // Brick-relative cell index (0..4) and fractional coordinate u ∈ [0, 1].
        let mut cell = [0usize; 3];
        let mut u = [0.0_f64; 3];
        for a in 0..3 {
            let b_origin = self.config.domain.min[a] + bcoord[a] as f64 * self.brick_size[a];
            let local_cells = (p[a] - b_origin) / self.cell_size[a];
            let ci = (local_cells.floor() as isize).clamp(0, BRICK_CELLS as isize - 1) as usize;
            cell[a] = ci;
            u[a] = (local_cells - ci as f64).clamp(0.0, 1.0);
        }

        Some((ctrl, cell, u))
    }

    /// The reconstructed ADM primitives at `x` inside an active brick.
    fn eval_adm(&self, x: &Vec4) -> Option<AdmSample> {
        let (ctrl, cell, u) = self.brick_cell(x)?;
        Some(eval_bspline_adm(ctrl, self.config.layout, cell, u))
    }

    /// The reconstructed ADM primitives and their exact spatial gradients at
    /// `x` inside an active brick.
    fn eval_adm_and_grad(&self, x: &Vec4) -> Option<(AdmSample, [AdmSample; 3])> {
        let (ctrl, cell, u) = self.brick_cell(x)?;
        Some(eval_bspline_adm_grad(
            ctrl,
            self.config.layout,
            cell,
            u,
            self.cell_size,
        ))
    }
}

impl MetricProvider for SampledMetric {
    fn chart(&self) -> Chart {
        self.config.chart
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        self.eval_adm(x).map_or(ETA, |adm| adm.metric())
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        self.eval_adm(x).map_or(ETA, |adm| adm.inverse_metric())
    }

    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        self.eval_adm_and_grad(x).map_or([0.0; 4], |(adm, grad)| {
            adm_geodesic_acceleration(&adm, &grad, k)
        })
    }

    fn valid(&self, x: &Vec4) -> bool {
        if !x.iter().all(|v| v.is_finite()) {
            return false;
        }
        let p = [x[1], x[2], x[3]];
        match self.locate_brick(&p) {
            Some((_, _, BRICK_INVALID)) => false,
            Some(_) => true,
            None => matches!(
                self.config.exterior,
                ExteriorPolicy::FlatMinkowski | ExteriorPolicy::OutOfDomain
            ),
        }
    }

    fn in_domain(&self, x: &Vec4) -> bool {
        match self.config.exterior {
            ExteriorPolicy::FlatMinkowski => true,
            ExteriorPolicy::OutOfDomain => self.config.domain.contains(&[x[1], x[2], x[3]]),
        }
    }

    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        if !self.valid(x) || !self.in_domain(x) {
            return None;
        }
        let g = self.metric(x);
        (g[0][0] < 0.0).then_some([1.0, 0.0, 0.0, 0.0])
    }

    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        let Some(r_h) = self.config.horizon_radius else {
            return false;
        };
        let r = if self.config.horizon_spin != 0.0 {
            crate::kerr_radius(x, self.config.horizon_spin)
        } else {
            crate::spatial_norm(x)
        };
        r < r_h * (1.0 - delta)
    }

    fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        Some(self.bounds.step_cap(x, motion))
    }

    fn brick_id(&self, x: &Vec4) -> Option<u32> {
        let p = [x[1], x[2], x[3]];
        match self.locate_brick(&p) {
            Some((_, flat, _)) => Some(flat as u32),
            None => Some(BRICK_EMPTY),
        }
    }

    fn next_face_time(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        let p = [x[1], x[2], x[3]];
        match self.bounds.locate_along(&p, motion) {
            Some(idx) => Some(self.bounds.cell_box(idx).time_to_exit(&p, motion)),
            None => self.config.domain.time_to_enter(&p, motion),
        }
    }
}

impl Christoffel for SampledMetric {
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        self.eval_adm_and_grad(x)
            .map_or([[[0.0; 4]; 4]; 4], |(adm, grad)| {
                adm_christoffel(&adm, &grad)
            })
    }
}

/// 3D Morton (Z-order) bit-interleaving of `(x, y, z)` (up to 21 bits per axis).
pub fn morton_encode3(x: u32, y: u32, z: u32) -> u64 {
    fn split(v: u32) -> u64 {
        let mut x = (v as u64) & 0x1f_ffff;
        x = (x | (x << 32)) & 0x001f_0000_0000_ffff;
        x = (x | (x << 16)) & 0x001f_0000_ff00_00ff;
        x = (x | (x << 8)) & 0x100f_00f0_0f00_f00f;
        x = (x | (x << 4)) & 0x10c3_0c30_c30c_30c3;
        x = (x | (x << 2)) & 0x1249_2492_4924_9249;
        x
    }
    split(x) | (split(y) << 1) | (split(z) << 2)
}

/// Decodes a 3D Morton code back into `(x, y, z)`.
pub fn morton_decode3(code: u64) -> (u32, u32, u32) {
    fn compact(mut x: u64) -> u32 {
        x &= 0x1249_2492_4924_9249;
        x = (x ^ (x >> 2)) & 0x10c3_0c30_c30c_30c3;
        x = (x ^ (x >> 4)) & 0x100f_00f0_0f00_f00f;
        x = (x ^ (x >> 8)) & 0x001f_0000_ff00_00ff;
        x = (x ^ (x >> 16)) & 0x001f_0000_0000_ffff;
        x = (x ^ (x >> 32)) & 0x0000_0000_001f_ffff;
        x as u32
    }
    (compact(code), compact(code >> 1), compact(code >> 2))
}

#[derive(Clone, Copy, Debug)]
struct AdmSample {
    alpha: f64,
    beta: [f64; 3],
    /// Symmetric 3-metric `[xx, xy, xz, yy, yz, zz]`.
    gamma: [f64; 6],
}

impl AdmSample {
    fn is_flat(&self, eps: f64) -> bool {
        (self.alpha - 1.0).abs() <= eps
            && self.beta.iter().all(|b| b.abs() <= eps)
            && (self.gamma[0] - 1.0).abs() <= eps
            && self.gamma[1].abs() <= eps
            && self.gamma[2].abs() <= eps
            && (self.gamma[3] - 1.0).abs() <= eps
            && self.gamma[4].abs() <= eps
            && (self.gamma[5] - 1.0).abs() <= eps
    }

    fn write_into(&self, layout: AdmLayout, dst: &mut [f64]) {
        match layout {
            AdmLayout::ShiftOnly => {
                dst[0] = self.beta[0];
                dst[1] = self.beta[1];
                dst[2] = self.beta[2];
            }
            AdmLayout::LapseAndShift => {
                dst[0] = self.alpha;
                dst[1] = self.beta[0];
                dst[2] = self.beta[1];
                dst[3] = self.beta[2];
            }
            AdmLayout::FullAdm => {
                dst[0] = self.alpha;
                dst[1] = self.beta[0];
                dst[2] = self.beta[1];
                dst[3] = self.beta[2];
                dst[4..10].copy_from_slice(&self.gamma);
            }
        }
    }

    fn read_value(layout: AdmLayout, src: &[f64]) -> Self {
        match layout {
            AdmLayout::ShiftOnly => Self {
                alpha: 1.0,
                beta: [src[0], src[1], src[2]],
                gamma: [1.0, 0.0, 0.0, 1.0, 0.0, 1.0],
            },
            AdmLayout::LapseAndShift => Self {
                alpha: src[0],
                beta: [src[1], src[2], src[3]],
                gamma: [1.0, 0.0, 0.0, 1.0, 0.0, 1.0],
            },
            AdmLayout::FullAdm => Self {
                alpha: src[0],
                beta: [src[1], src[2], src[3]],
                gamma: [src[4], src[5], src[6], src[7], src[8], src[9]],
            },
        }
    }

    fn read_deriv(layout: AdmLayout, src: &[f64]) -> Self {
        match layout {
            AdmLayout::ShiftOnly => Self {
                alpha: 0.0,
                beta: [src[0], src[1], src[2]],
                gamma: [0.0; 6],
            },
            AdmLayout::LapseAndShift => Self {
                alpha: src[0],
                beta: [src[1], src[2], src[3]],
                gamma: [0.0; 6],
            },
            AdmLayout::FullAdm => Self {
                alpha: src[0],
                beta: [src[1], src[2], src[3]],
                gamma: [src[4], src[5], src[6], src[7], src[8], src[9]],
            },
        }
    }

    fn gamma_mat(&self) -> [[f64; 3]; 3] {
        [
            [self.gamma[0], self.gamma[1], self.gamma[2]],
            [self.gamma[1], self.gamma[3], self.gamma[4]],
            [self.gamma[2], self.gamma[4], self.gamma[5]],
        ]
    }

    fn metric(&self) -> Mat4 {
        let gm = self.gamma_mat();
        let mut beta_down = [0.0; 3];
        let mut b2 = 0.0;
        for i in 0..3 {
            let mut s = 0.0;
            for j in 0..3 {
                s += gm[i][j] * self.beta[j];
            }
            beta_down[i] = s;
            b2 += s * self.beta[i];
        }
        [
            [
                -self.alpha * self.alpha + b2,
                -beta_down[0],
                -beta_down[1],
                -beta_down[2],
            ],
            [-beta_down[0], gm[0][0], gm[0][1], gm[0][2]],
            [-beta_down[1], gm[1][0], gm[1][1], gm[1][2]],
            [-beta_down[2], gm[2][0], gm[2][1], gm[2][2]],
        ]
    }

    fn inverse_metric(&self) -> Mat4 {
        let gm = self.gamma_mat();
        let g_inv3 = invert_sym3(&gm);
        let inv_a2 = 1.0 / (self.alpha * self.alpha);
        let mut out = [[0.0; 4]; 4];
        out[0][0] = -inv_a2;
        for i in 0..3 {
            out[0][i + 1] = -self.beta[i] * inv_a2;
            out[i + 1][0] = -self.beta[i] * inv_a2;
            for j in 0..3 {
                out[i + 1][j + 1] = g_inv3[i][j] - self.beta[i] * self.beta[j] * inv_a2;
            }
        }
        out
    }
}

fn extract_adm<M: MetricProvider + ?Sized>(metric: &M, x: &Vec4) -> Option<AdmSample> {
    let g = metric.metric(x);
    let g_inv = metric.inverse_metric(x);
    if !(g_inv[0][0].is_finite() && g_inv[0][0] < 0.0) {
        return None;
    }
    let a2 = -1.0 / g_inv[0][0];
    let alpha = a2.sqrt();
    if !(alpha.is_finite() && alpha > 0.0) {
        return None;
    }
    let beta = [-a2 * g_inv[0][1], -a2 * g_inv[0][2], -a2 * g_inv[0][3]];
    let gamma = [g[1][1], g[1][2], g[1][3], g[2][2], g[2][3], g[3][3]];
    if !beta.iter().all(|v| v.is_finite()) || !gamma.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(AdmSample { alpha, beta, gamma })
}

/// Applies the separable 3D `O(h⁴)` cubic B-spline quasi-interpolant stencil
/// `c_i = −(1/6) f_{i−1} + (4/3) f_i − (1/6) f_{i+1}` mapping `9³` raw nodal
/// samples to `7³` B-spline control points.
fn quasi_interpolate_3d(raw: &[f64], stride: usize, out: &mut [f64]) {
    let mut tmp1 = vec![0.0_f64; BRICK_CTRL * BRICK_RAW * BRICK_RAW * stride];
    let mut tmp2 = vec![0.0_f64; BRICK_CTRL * BRICK_CTRL * BRICK_RAW * stride];

    // Pass X: 9 -> 7
    for ix in 0..BRICK_CTRL {
        for iy in 0..BRICK_RAW {
            for iz in 0..BRICK_RAW {
                let m = ((ix * BRICK_RAW + iy) * BRICK_RAW + iz) * stride;
                let a = ((ix * BRICK_RAW + iy) * BRICK_RAW + iz) * stride;
                let b = (((ix + 1) * BRICK_RAW + iy) * BRICK_RAW + iz) * stride;
                let c = (((ix + 2) * BRICK_RAW + iy) * BRICK_RAW + iz) * stride;
                for k in 0..stride {
                    tmp1[m + k] = (-raw[a + k] + 8.0 * raw[b + k] - raw[c + k]) / 6.0;
                }
            }
        }
    }
    // Pass Y: 9 -> 7
    for ix in 0..BRICK_CTRL {
        for iy in 0..BRICK_CTRL {
            for iz in 0..BRICK_RAW {
                let m = ((ix * BRICK_CTRL + iy) * BRICK_RAW + iz) * stride;
                let a = ((ix * BRICK_RAW + iy) * BRICK_RAW + iz) * stride;
                let b = ((ix * BRICK_RAW + (iy + 1)) * BRICK_RAW + iz) * stride;
                let c = ((ix * BRICK_RAW + (iy + 2)) * BRICK_RAW + iz) * stride;
                for k in 0..stride {
                    tmp2[m + k] = (-tmp1[a + k] + 8.0 * tmp1[b + k] - tmp1[c + k]) / 6.0;
                }
            }
        }
    }
    // Pass Z: 9 -> 7
    for ix in 0..BRICK_CTRL {
        for iy in 0..BRICK_CTRL {
            for iz in 0..BRICK_CTRL {
                let m = ((ix * BRICK_CTRL + iy) * BRICK_CTRL + iz) * stride;
                let a = ((ix * BRICK_CTRL + iy) * BRICK_RAW + iz) * stride;
                let b = ((ix * BRICK_CTRL + iy) * BRICK_RAW + (iz + 1)) * stride;
                let c = ((ix * BRICK_CTRL + iy) * BRICK_RAW + (iz + 2)) * stride;
                for k in 0..stride {
                    out[m + k] = (-tmp2[a + k] + 8.0 * tmp2[b + k] - tmp2[c + k]) / 6.0;
                }
            }
        }
    }
}

struct BrickCert {
    min_lapse: f64,
    det_g_upper: f64,
}

/// Whole-brick Lorentzian certification over the cubic B-spline control-point
/// convex hull: guarantees `α(x) ≥ min_lapse > 0`, `γ(x) ⪰ λ_min I`, and
/// `det g(x) ≤ det_g_upper ≤ −DET_G_MARGIN` at EVERY point inside the brick.
fn certify_control_points(ctrl: &[f64], layout: AdmLayout) -> Option<BrickCert> {
    let stride = layout.floats_per_sample();
    let count = BRICK_CTRL * BRICK_CTRL * BRICK_CTRL;
    let mut min_lapse = f64::INFINITY;
    let mut min_gamma_eig = f64::INFINITY;

    for idx in 0..count {
        let base = idx * stride;
        let s = AdmSample::read_value(layout, &ctrl[base..base + stride]);
        if !s.alpha.is_finite()
            || s.alpha < MIN_CERTIFIED_LAPSE
            || !s.beta.iter().all(|v| v.is_finite())
            || !s.gamma.iter().all(|v| v.is_finite())
        {
            return None;
        }
        min_lapse = min_lapse.min(s.alpha);

        if layout == AdmLayout::FullAdm {
            let gm = s.gamma_mat();
            // Quick Sylvester positivity check before exact smallest eigenvalue.
            let m1 = gm[0][0];
            let m2 = gm[0][0] * gm[1][1] - gm[0][1] * gm[1][0];
            let det = det3(&gm);
            if !(m1 > 0.0 && m2 > 0.0 && det > 0.0) {
                return None;
            }
            let lam_min = sym3_min_eigenvalue(gm);
            if !(lam_min.is_finite() && lam_min >= MIN_CERTIFIED_GAMMA_EIG) {
                return None;
            }
            min_gamma_eig = min_gamma_eig.min(lam_min);
        } else {
            min_gamma_eig = 1.0;
        }
    }

    // By the convex-hull property of cubic B-splines and convexity of the cone
    // {γ ⪰ λ_min I}: det(γ(x)) ≥ λ_min³ and det(g(x)) = −α(x)² det(γ(x)) ≤ −α_min² λ_min³.
    let det_g_upper = -(min_lapse * min_lapse) * (min_gamma_eig * min_gamma_eig * min_gamma_eig);
    if !(det_g_upper.is_finite() && det_g_upper <= -DET_G_MARGIN) {
        return None;
    }
    Some(BrickCert {
        min_lapse,
        det_g_upper,
    })
}

/// Evaluates uniform cubic B-spline basis `B_0..3(u)` and derivatives `B'_0..3(u)` on `[0, 1]`.
#[inline]
fn cubic_bspline_basis(u: f64) -> ([f64; 4], [f64; 4]) {
    let om = 1.0 - u;
    let u2 = u * u;
    let u3 = u2 * u;
    let w = [
        (om * om * om) / 6.0,
        (3.0 * u3 - 6.0 * u2 + 4.0) / 6.0,
        (-3.0 * u3 + 3.0 * u2 + 3.0 * u + 1.0) / 6.0,
        u3 / 6.0,
    ];
    let dw = [
        -0.5 * om * om,
        0.5 * (3.0 * u2 - 4.0 * u),
        0.5 * (-3.0 * u2 + 2.0 * u + 1.0),
        0.5 * u2,
    ];
    (w, dw)
}

/// Tensor-product evaluation of the ADM primitives alone inside a single brick
/// ([`eval_bspline_adm_grad`] without the gradients, summed in the same order).
fn eval_bspline_adm(ctrl: &[f64], layout: AdmLayout, cell: [usize; 3], u: [f64; 3]) -> AdmSample {
    let stride = layout.floats_per_sample();
    let (wx, _) = cubic_bspline_basis(u[0]);
    let (wy, _) = cubic_bspline_basis(u[1]);
    let (wz, _) = cubic_bspline_basis(u[2]);
    let mut val = [0.0_f64; 10];
    for ix in 0..4 {
        let cx = cell[0] + ix;
        for iy in 0..4 {
            let cy = cell[1] + iy;
            let wxy = wx[ix] * wy[iy];
            for iz in 0..4 {
                let cz = cell[2] + iz;
                let base = ((cx * BRICK_CTRL + cy) * BRICK_CTRL + cz) * stride;
                let w0 = wxy * wz[iz];
                for m in 0..stride {
                    val[m] += w0 * ctrl[base + m];
                }
            }
        }
    }
    AdmSample::read_value(layout, &val[..stride])
}

/// Tensor-product evaluation of ADM primitives and exact spatial gradients inside
/// a single brick at cell `cell ∈ [0..4]³` and local offset `u ∈ [0, 1]³`.
fn eval_bspline_adm_grad(
    ctrl: &[f64],
    layout: AdmLayout,
    cell: [usize; 3],
    u: [f64; 3],
    cell_size: [f64; 3],
) -> (AdmSample, [AdmSample; 3]) {
    let stride = layout.floats_per_sample();
    let (wx, dwx) = cubic_bspline_basis(u[0]);
    let (wy, dwy) = cubic_bspline_basis(u[1]);
    let (wz, dwz) = cubic_bspline_basis(u[2]);
    let inv_hx = 1.0 / cell_size[0];
    let inv_hy = 1.0 / cell_size[1];
    let inv_hz = 1.0 / cell_size[2];

    let mut val = [0.0_f64; 10];
    let mut gx = [0.0_f64; 10];
    let mut gy = [0.0_f64; 10];
    let mut gz = [0.0_f64; 10];

    for ix in 0..4 {
        let cx = cell[0] + ix;
        let wx_i = wx[ix];
        let dwx_i = dwx[ix] * inv_hx;
        for iy in 0..4 {
            let cy = cell[1] + iy;
            let wxy = wx_i * wy[iy];
            let dx_wy = dwx_i * wy[iy];
            let wx_dy = wx_i * (dwy[iy] * inv_hy);
            for iz in 0..4 {
                let cz = cell[2] + iz;
                let base = ((cx * BRICK_CTRL + cy) * BRICK_CTRL + cz) * stride;
                let wz_k = wz[iz];
                let dwz_k = dwz[iz] * inv_hz;
                let w0 = wxy * wz_k;
                let wx_g = dx_wy * wz_k;
                let wy_g = wx_dy * wz_k;
                let wz_g = wxy * dwz_k;
                for m in 0..stride {
                    let c = ctrl[base + m];
                    val[m] += w0 * c;
                    gx[m] += wx_g * c;
                    gy[m] += wy_g * c;
                    gz[m] += wz_g * c;
                }
            }
        }
    }

    (
        AdmSample::read_value(layout, &val[..stride]),
        [
            AdmSample::read_deriv(layout, &gx[..stride]),
            AdmSample::read_deriv(layout, &gy[..stride]),
            AdmSample::read_deriv(layout, &gz[..stride]),
        ],
    )
}

/// Spatial derivatives `dg[rho][mu][nu] = ∂_rho g_{mu nu}` (`dg[0] = 0` for
/// quasi-static slices) derived analytically from `(adm, grad)`.
fn adm_metric_derivatives(adm: &AdmSample, grad: &[AdmSample; 3]) -> [[[f64; 4]; 4]; 4] {
    let gm = adm.gamma_mat();
    let mut beta_down = [0.0; 3];
    for i in 0..3 {
        let mut s = 0.0;
        for j in 0..3 {
            s += gm[i][j] * adm.beta[j];
        }
        beta_down[i] = s;
    }
    let mut dg = [[[0.0_f64; 4]; 4]; 4];
    for axis in 0..3 {
        let d = &grad[axis];
        let dgm = d.gamma_mat();
        let rho = axis + 1;
        let mut d_beta_down = [0.0; 3];
        let mut d_b2 = 0.0;
        for i in 0..3 {
            let mut s = 0.0;
            for j in 0..3 {
                s += dgm[i][j] * adm.beta[j] + gm[i][j] * d.beta[j];
            }
            d_beta_down[i] = s;
            d_b2 += s * adm.beta[i] + beta_down[i] * d.beta[i];
        }
        dg[rho][0][0] = -2.0 * adm.alpha * d.alpha + d_b2;
        for i in 0..3 {
            dg[rho][0][i + 1] = -d_beta_down[i];
            dg[rho][i + 1][0] = -d_beta_down[i];
            for j in 0..3 {
                dg[rho][i + 1][j + 1] = dgm[i][j];
            }
        }
    }
    dg
}

fn adm_christoffel(adm: &AdmSample, grad: &[AdmSample; 3]) -> ChristoffelSymbols {
    let g_inv = adm.inverse_metric();
    let dg = adm_metric_derivatives(adm, grad);
    let mut gamma = [[[0.0_f64; 4]; 4]; 4];
    for mu in 0..4 {
        for a in 0..4 {
            for b in a..4 {
                let mut s = 0.0;
                for nu in 0..4 {
                    s += g_inv[mu][nu] * (dg[a][nu][b] + dg[b][nu][a] - dg[nu][a][b]);
                }
                let val = 0.5 * s;
                gamma[mu][a][b] = val;
                gamma[mu][b][a] = val;
            }
        }
    }
    gamma
}

/// Metric-compatible geodesic acceleration `a^μ = −Γ^μ_{αβ} k^α k^β` contracted
/// directly from `(g^μν, ∂_ρ g_{αβ})`:
/// `a^μ = g^{μν} (½ (∂_ν g_{αβ}) k^α k^β − k^ρ (∂_ρ g_{να}) k^α)`.
fn adm_geodesic_acceleration(adm: &AdmSample, grad: &[AdmSample; 3], k: &Vec4) -> Vec4 {
    let g_inv = adm.inverse_metric();
    let dg = adm_metric_derivatives(adm, grad);
    let mut b = [0.0_f64; 4];
    for nu in 0..4 {
        let mut half_quad = 0.0;
        let mut dir_deriv = 0.0;
        for a in 0..4 {
            for c in 0..4 {
                half_quad += dg[nu][a][c] * k[a] * k[c];
                dir_deriv += k[a] * dg[a][nu][c] * k[c];
            }
        }
        b[nu] = 0.5 * half_quad - dir_deriv;
    }
    let mut accel = [0.0_f64; 4];
    for mu in 0..4 {
        let mut s = 0.0;
        for nu in 0..4 {
            s += g_inv[mu][nu] * b[nu];
        }
        accel[mu] = s;
    }
    accel
}

fn estimate_brick_max_christoffel(ctrl: &[f64], layout: AdmLayout, cell_size: [f64; 3]) -> f64 {
    let mut max_c = 0.0_f64;
    for cx in 0..BRICK_CELLS {
        for cy in 0..BRICK_CELLS {
            for cz in 0..BRICK_CELLS {
                let (adm, grad) =
                    eval_bspline_adm_grad(ctrl, layout, [cx, cy, cz], [0.5, 0.5, 0.5], cell_size);
                let gamma = adm_christoffel(&adm, &grad);
                for mu in 0..4 {
                    for a in 0..4 {
                        for b in a..4 {
                            max_c = max_c.max(gamma[mu][a][b].abs());
                        }
                    }
                }
            }
        }
    }
    max_c
}

fn det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn invert_sym3(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let inv_det = 1.0 / (m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02);
    [
        [c00 * inv_det, c01 * inv_det, c02 * inv_det],
        [c01 * inv_det, c11 * inv_det, c12 * inv_det],
        [c02 * inv_det, c12 * inv_det, c22 * inv_det],
    ]
}

/// Exact smallest eigenvalue of a real symmetric 3×3 matrix via cyclic Jacobi.
fn sym3_min_eigenvalue(mut a: [[f64; 3]; 3]) -> f64 {
    for _ in 0..24 {
        let (mut p, mut q, mut max_off) = (0usize, 1usize, a[0][1].abs());
        for (i, j) in [(0, 2), (1, 2)] {
            if a[i][j].abs() > max_off {
                p = i;
                q = j;
                max_off = a[i][j].abs();
            }
        }
        if max_off <= 1e-14 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()).max(1e-300) {
            break;
        }
        let tau = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
        let t = if tau >= 0.0 {
            1.0 / (tau + (1.0 + tau * tau).sqrt())
        } else {
            -1.0 / (-tau + (1.0 + tau * tau).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        let app = a[p][p];
        let aqq = a[q][q];
        let apq = a[p][q];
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
    a[0][0].min(a[1][1]).min(a[2][2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morton_round_trips() {
        for x in [0u32, 1, 5, 17, 1023] {
            for y in [0u32, 2, 11, 511] {
                for z in [0u32, 3, 29, 255] {
                    let code = morton_encode3(x, y, z);
                    assert_eq!(morton_decode3(code), (x, y, z));
                }
            }
        }
    }

    #[test]
    fn bspline_quasi_interpolant_reproduces_cubics_exactly() {
        // Test 3D cubic polynomial f(x,y,z) = 1 + 2x - 3y + 0.5 z + x²y - 0.25 z³
        let f = |x: f64, y: f64, z: f64| {
            1.0 + 2.0 * x - 3.0 * y + 0.5 * z + x * x * y - 0.25 * z * z * z
        };
        let df = |x: f64, y: f64, z: f64| [2.0 + 2.0 * x * y, -3.0 + x * x, 0.5 - 0.75 * z * z];

        let h = 0.5;
        let mut raw = vec![0.0_f64; BRICK_RAW * BRICK_RAW * BRICK_RAW * 3];
        for sx in 0..BRICK_RAW {
            let x = (sx as isize - 2) as f64 * h;
            for sy in 0..BRICK_RAW {
                let y = (sy as isize - 2) as f64 * h;
                for sz in 0..BRICK_RAW {
                    let z = (sz as isize - 2) as f64 * h;
                    let base = ((sx * BRICK_RAW + sy) * BRICK_RAW + sz) * 3;
                    raw[base] = f(x, y, z);
                    raw[base + 1] = 0.0;
                    raw[base + 2] = 0.0;
                }
            }
        }
        let mut ctrl = vec![0.0_f64; BRICK_CTRL * BRICK_CTRL * BRICK_CTRL * 3];
        quasi_interpolate_3d(&raw, 3, &mut ctrl);

        for cx in 0..BRICK_CELLS {
            for cy in 0..BRICK_CELLS {
                for cz in 0..BRICK_CELLS {
                    let u = [0.3, 0.7, 0.45];
                    let x = (cx as f64 + u[0]) * h;
                    let y = (cy as f64 + u[1]) * h;
                    let z = (cz as f64 + u[2]) * h;
                    let (val, grad) =
                        eval_bspline_adm_grad(&ctrl, AdmLayout::ShiftOnly, [cx, cy, cz], u, [h; 3]);
                    assert!((val.beta[0] - f(x, y, z)).abs() < 1e-12);
                    let exact_g = df(x, y, z);
                    for a in 0..3 {
                        assert!((grad[a].beta[0] - exact_g[a]).abs() < 1e-12);
                    }
                }
            }
        }
    }
}
