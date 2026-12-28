//! Coarse 3D bounds and validity structure shared by all backends (analytic
//! and sampled; `docs/designs/warp-sim.md`, "Two structures, not one").
//!
//! Each coarse cell holds per-cell bounds:
//! - `valid`: whether the metric is Lorentzian (`α > 0`, `γ_ij ≻ 0`,
//!   `det g ≤ −margin`) across the cell. [`BoundsGrid::from_analytic`]
//!   estimates it from point samples; [`BoundedProvider::valid`] still asks
//!   the wrapped provider at every point, so a missed invalid pocket never
//!   lets a ray through.
//! - `empty`: whether spacetime is flat Minkowski inside the cell (enabling
//!   a ray to cross the entire cell in a single step without trial steps).
//!   Always certified, never sampled: [`BoundedProvider`] substitutes `η`
//!   there.
//! - `min_lapse`: lower bound on the ADM lapse `α` inside the cell.
//! - `max_christoffel`: upper bound on `max |Γ^μ_{αβ}|` inside the cell,
//!   driving step control without using cell size as an error bound.
//! - `det_g_upper`: upper bound on `det(g)` inside the cell (strictly negative
//!   when Lorentzian).

use crate::{Chart, Christoffel, ChristoffelSymbols, ETA, Mat4, MetricProvider, Vec4};

/// Default determinant validity margin `det g ≤ −DET_G_MARGIN` for certified
/// Lorentzian cells (`docs/designs/warp-sim.md`, routing shell & sampled contract).
pub const DET_G_MARGIN: f64 = 1e-6;

/// Conservative per-cell bounds inside a [`BoundsGrid`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellBounds {
    /// Whether the cell is certified Lorentzian everywhere inside it.
    pub valid: bool,
    /// Whether the cell is exact flat Minkowski (`g = η`, `Γ = 0`).
    pub empty: bool,
    /// Lower bound on ADM lapse `α = (−g^{00})^{−1/2}` inside the cell.
    pub min_lapse: f64,
    /// Conservative upper bound on `max_{μ,α,β} |Γ^μ_{αβ}|` inside the cell.
    pub max_christoffel: f64,
    /// Conservative upper bound on `det(g)` inside the cell (must be `< 0`).
    pub det_g_upper: f64,
}

impl CellBounds {
    /// Exact flat Minkowski cell.
    pub const FLAT: Self = Self {
        valid: true,
        empty: true,
        min_lapse: 1.0,
        max_christoffel: 0.0,
        det_g_upper: -1.0,
    };

    /// Uncertified / non-Lorentzian cell.
    pub const INVALID: Self = Self {
        valid: false,
        empty: false,
        min_lapse: 0.0,
        max_christoffel: f64::INFINITY,
        det_g_upper: 0.0,
    };
}

/// Axis-aligned 3D spatial domain `[min, max]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomainBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl DomainBox {
    pub fn new(min: [f64; 3], max: [f64; 3]) -> Self {
        for a in 0..3 {
            assert!(
                min[a].is_finite() && max[a].is_finite() && max[a] > min[a],
                "invalid domain axis {a}: [{}, {}]",
                min[a],
                max[a]
            );
        }
        Self { min, max }
    }

    pub fn cube(half_extent: f64) -> Self {
        Self::new([-half_extent; 3], [half_extent; 3])
    }

    pub fn extent(&self) -> [f64; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }

    /// True when `p = (x, y, z)` lies inside `[min, max]` (closed box).
    pub fn contains(&self, p: &[f64; 3]) -> bool {
        p[0] >= self.min[0]
            && p[0] <= self.max[0]
            && p[1] >= self.min[1]
            && p[1] <= self.max[1]
            && p[2] >= self.min[2]
            && p[2] <= self.max[2]
    }

    /// First time `t ≥ 0` at which the ray `p + motion * t` enters this box
    /// (returns `0.0` if already inside, `None` if it misses).
    pub fn time_to_enter(&self, p: &[f64; 3], motion: &[f64; 3]) -> Option<f64> {
        let mut t_min = 0.0_f64;
        let mut t_max = f64::INFINITY;
        for a in 0..3 {
            let v = motion[a];
            if v.abs() == 0.0 {
                if p[a] < self.min[a] || p[a] > self.max[a] {
                    return None;
                }
            } else {
                let inv = 1.0 / v;
                let mut t0 = (self.min[a] - p[a]) * inv;
                let mut t1 = (self.max[a] - p[a]) * inv;
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                }
                t_min = t_min.max(t0);
                t_max = t_max.min(t1);
                if t_min > t_max {
                    return None;
                }
            }
        }
        Some(t_min)
    }

    /// First positive time `t > 0` at which the ray `p + motion * t` exits
    /// this box (assuming `p` is inside or on its boundary).
    pub fn time_to_exit(&self, p: &[f64; 3], motion: &[f64; 3]) -> f64 {
        let mut t_exit = f64::INFINITY;
        for a in 0..3 {
            let v = motion[a];
            if v > 0.0 {
                let t = (self.max[a] - p[a]) / v;
                if t >= 0.0 {
                    t_exit = t_exit.min(t);
                }
            } else if v < 0.0 {
                let t = (self.min[a] - p[a]) / v;
                if t >= 0.0 {
                    t_exit = t_exit.min(t);
                }
            }
        }
        t_exit
    }
}

/// Coarse 3D bounds grid serving both analytic and sampled backends.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundsGrid {
    domain: DomainBox,
    dims: [usize; 3],
    cell_size: [f64; 3],
    cells: Vec<CellBounds>,
}

impl BoundsGrid {
    /// Constructs a bounds grid from explicit per-cell bounds in `(x, y, z)`
    /// row-major order `((ix * ny) + iy) * nz + iz`.
    pub fn from_cells(domain: DomainBox, dims: [usize; 3], cells: Vec<CellBounds>) -> Self {
        assert!(dims[0] > 0 && dims[1] > 0 && dims[2] > 0);
        assert_eq!(cells.len(), dims[0] * dims[1] * dims[2]);
        let ext = domain.extent();
        let cell_size = [
            ext[0] / dims[0] as f64,
            ext[1] / dims[1] as f64,
            ext[2] / dims[2] as f64,
        ];
        Self {
            domain,
            dims,
            cell_size,
            cells,
        }
    }

    /// Builds a bounds grid for any analytic `MetricProvider + Christoffel` at
    /// `time`. A cell is `empty` only when the provider certifies the whole
    /// cell flat ([`MetricProvider::flat_in_box`]); point samples cannot,
    /// because a wall thinner than their spacing hides between them. The
    /// other cells probe `sub_samples³` interior points (at least 2 per axis)
    /// for validity, lapse and `det g`, and inflate the measured Christoffel
    /// maximum by `safety_factor` (e.g. `1.5`): estimates for step control
    /// and display, not certificates.
    pub fn from_analytic<M: MetricProvider + Christoffel + ?Sized>(
        metric: &M,
        domain: DomainBox,
        dims: [usize; 3],
        time: f64,
        sub_samples: usize,
        safety_factor: f64,
    ) -> Self {
        let sub = sub_samples.max(2);
        let ext = domain.extent();
        let cell_size = [
            ext[0] / dims[0] as f64,
            ext[1] / dims[1] as f64,
            ext[2] / dims[2] as f64,
        ];
        let mut cells = Vec::with_capacity(dims[0] * dims[1] * dims[2]);

        for ix in 0..dims[0] {
            let x0 = domain.min[0] + ix as f64 * cell_size[0];
            for iy in 0..dims[1] {
                let y0 = domain.min[1] + iy as f64 * cell_size[1];
                for iz in 0..dims[2] {
                    let z0 = domain.min[2] + iz as f64 * cell_size[2];
                    let cell_min = [x0, y0, z0];
                    let cell_max = [x0 + cell_size[0], y0 + cell_size[1], z0 + cell_size[2]];
                    if metric.flat_in_box(&cell_min, &cell_max, time) {
                        cells.push(CellBounds::FLAT);
                        continue;
                    }
                    let mut valid = true;
                    let mut min_lapse = f64::INFINITY;
                    let mut max_chris = 0.0_f64;
                    let mut det_g_upper = f64::NEG_INFINITY;

                    'cell: for sx in 0..sub {
                        let fx = (sx as f64 + 0.5) / sub as f64;
                        let px = x0 + fx * cell_size[0];
                        for sy in 0..sub {
                            let fy = (sy as f64 + 0.5) / sub as f64;
                            let py = y0 + fy * cell_size[1];
                            for sz in 0..sub {
                                let fz = (sz as f64 + 0.5) / sub as f64;
                                let pz = z0 + fz * cell_size[2];
                                let x = [time, px, py, pz];
                                if !metric.valid(&x) || metric.behind_throat(&x) {
                                    valid = false;
                                    break 'cell;
                                }
                                let g = metric.metric(&x);
                                let g_inv = metric.inverse_metric(&x);
                                if !(g_inv[0][0].is_finite() && g_inv[0][0] < 0.0) {
                                    valid = false;
                                    break 'cell;
                                }
                                let lapse = (-1.0 / g_inv[0][0]).sqrt();
                                let det_g = det4(&g);
                                if !(lapse.is_finite()
                                    && lapse > 0.0
                                    && det_g.is_finite()
                                    && det_g <= -DET_G_MARGIN)
                                {
                                    valid = false;
                                    break 'cell;
                                }
                                min_lapse = min_lapse.min(lapse);
                                det_g_upper = det_g_upper.max(det_g);

                                let gamma = metric.christoffel(&x);
                                let c_max = gamma
                                    .iter()
                                    .flatten()
                                    .flatten()
                                    .fold(0.0_f64, |m, v| m.max(v.abs()));
                                if !c_max.is_finite() {
                                    valid = false;
                                    break 'cell;
                                }
                                max_chris = max_chris.max(c_max);
                            }
                        }
                    }

                    if !valid {
                        cells.push(CellBounds::INVALID);
                    } else {
                        cells.push(CellBounds {
                            valid: true,
                            empty: false,
                            min_lapse,
                            max_christoffel: max_chris * safety_factor.max(1.0),
                            det_g_upper,
                        });
                    }
                }
            }
        }

        Self {
            domain,
            dims,
            cell_size,
            cells,
        }
    }

    pub fn domain(&self) -> DomainBox {
        self.domain
    }

    pub fn dims(&self) -> [usize; 3] {
        self.dims
    }

    pub fn cell_size(&self) -> [f64; 3] {
        self.cell_size
    }

    pub fn cells(&self) -> &[CellBounds] {
        &self.cells
    }

    /// Fraction of cells in the grid whose `valid` flag is `false`.
    pub fn invalid_volume_fraction(&self) -> f64 {
        let bad = self.cells.iter().filter(|c| !c.valid).count();
        bad as f64 / self.cells.len() as f64
    }

    /// Fraction of cells certified exact flat Minkowski.
    pub fn empty_volume_fraction(&self) -> f64 {
        let empty = self.cells.iter().filter(|c| c.empty).count();
        empty as f64 / self.cells.len() as f64
    }

    /// Cell indices `(ix, iy, iz)` containing `p`, or `None` if outside the domain.
    pub fn locate(&self, p: &[f64; 3]) -> Option<[usize; 3]> {
        if !self.domain.contains(p) {
            return None;
        }
        let mut idx = [0usize; 3];
        for a in 0..3 {
            let f = (p[a] - self.domain.min[a]) / self.cell_size[a];
            idx[a] = (f.floor() as isize).clamp(0, self.dims[a] as isize - 1) as usize;
        }
        Some(idx)
    }

    /// Linear cell index `((ix * ny) + iy) * nz + iz`.
    pub fn flat_index(&self, idx: [usize; 3]) -> usize {
        (idx[0] * self.dims[1] + idx[1]) * self.dims[2] + idx[2]
    }

    /// Bounds of the cell containing `p`, or `None` outside the domain.
    pub fn bounds_at(&self, p: &[f64; 3]) -> Option<CellBounds> {
        let idx = self.locate(p)?;
        Some(self.cells[self.flat_index(idx)])
    }

    /// Axis-aligned bounding box of cell `idx`.
    pub fn cell_box(&self, idx: [usize; 3]) -> DomainBox {
        let min = [
            self.domain.min[0] + idx[0] as f64 * self.cell_size[0],
            self.domain.min[1] + idx[1] as f64 * self.cell_size[1],
            self.domain.min[2] + idx[2] as f64 * self.cell_size[2],
        ];
        let max = [
            min[0] + self.cell_size[0],
            min[1] + self.cell_size[1],
            min[2] + self.cell_size[2],
        ];
        DomainBox { min, max }
    }

    /// Cell indices `(ix, iy, iz)` containing `p`, breaking ties on cell faces
    /// in the direction of `motion` so a ray sitting on a face immediately sees
    /// the destination cell rather than a zero exit time.
    pub fn locate_along(&self, p: &[f64; 3], motion: &[f64; 3]) -> Option<[usize; 3]> {
        let mut idx = [0usize; 3];
        for a in 0..3 {
            let eps = 1e-11 * self.cell_size[a];
            if p[a] < self.domain.min[a] - eps || p[a] > self.domain.max[a] + eps {
                return None;
            }
            let nudge = if motion[a] > 0.0 {
                eps
            } else if motion[a] < 0.0 {
                -eps
            } else {
                0.0
            };
            let shifted = p[a] + nudge;
            if shifted < self.domain.min[a] || shifted > self.domain.max[a] {
                return None;
            }
            let f = (shifted - self.domain.min[a]) / self.cell_size[a];
            idx[a] = (f.floor() as isize).clamp(0, self.dims[a] as isize - 1) as usize;
        }
        Some(idx)
    }

    /// Coordinate-time step cap from `x` along `motion = dx⃗/d|t|`:
    /// - Outside the domain: steps up to domain entry (or `INFINITY` if missing).
    /// - Inside an `empty` (flat) cell: steps straight across the cell (with a
    ///   tiny nudge past the exit face so the ray enters the next cell cleanly).
    /// - Inside a curved cell: bounded by `min(exit_time, 0.25 / (max_christoffel * (1 + |motion|)))`.
    pub fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> f64 {
        let p = [x[1], x[2], x[3]];
        let speed = (motion[0] * motion[0] + motion[1] * motion[1] + motion[2] * motion[2]).sqrt();
        if !(speed > 0.0) {
            return f64::INFINITY;
        }
        let min_h = self.cell_size[0]
            .min(self.cell_size[1])
            .min(self.cell_size[2]);
        let min_step = 1e-6 * min_h / speed;
        let Some(idx) = self.locate_along(&p, motion) else {
            return match self.domain.time_to_enter(&p, motion) {
                Some(t) if t > min_step => t + 1e-10 * min_h / speed,
                _ => f64::INFINITY,
            };
        };
        let cell = self.cells[self.flat_index(idx)];
        let t_exit = self.cell_box(idx).time_to_exit(&p, motion).max(min_step);
        let t_cross = t_exit + 1e-10 * min_h / speed;
        if cell.empty || cell.max_christoffel <= 0.0 {
            return t_cross;
        }
        let curv_cap = 0.25 / (cell.max_christoffel * (1.0 + speed));
        t_cross.min(curv_cap.max(min_step))
    }

    /// Byte size of the bounds table for GPU memory accounting (16 bytes per cell:
    /// `min_lapse: f32`, `max_christoffel: f32`, `det_g_upper: f32`, `flags: u32`).
    pub fn gpu_bytes(&self) -> usize {
        self.cells.len() * 16
    }
}

/// Attaches a coarse [`BoundsGrid`] to any [`MetricProvider`] so rays cross
/// flat regions in single cell-sized steps and take Christoffel-bounded steps
/// in curved cells.
#[derive(Clone, Debug)]
pub struct BoundedProvider<M> {
    inner: M,
    bounds: BoundsGrid,
}

impl<M> BoundedProvider<M> {
    pub fn new(inner: M, bounds: BoundsGrid) -> Self {
        Self { inner, bounds }
    }

    pub fn inner(&self) -> &M {
        &self.inner
    }

    pub fn bounds(&self) -> &BoundsGrid {
        &self.bounds
    }
}

impl<M: MetricProvider> MetricProvider for BoundedProvider<M> {
    fn chart(&self) -> Chart {
        self.inner.chart()
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        let p = [x[1], x[2], x[3]];
        if self.bounds.bounds_at(&p).is_some_and(|c| c.empty) {
            return ETA;
        }
        self.inner.metric(x)
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        let p = [x[1], x[2], x[3]];
        if self.bounds.bounds_at(&p).is_some_and(|c| c.empty) {
            return ETA;
        }
        self.inner.inverse_metric(x)
    }

    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        let p = [x[1], x[2], x[3]];
        if self.bounds.bounds_at(&p).is_some_and(|c| c.empty) {
            return [0.0; 4];
        }
        self.inner.geodesic_acceleration(x, k)
    }

    fn valid(&self, x: &Vec4) -> bool {
        let p = [x[1], x[2], x[3]];
        if let Some(cell) = self.bounds.bounds_at(&p)
            && !cell.valid
        {
            return false;
        }
        self.inner.valid(x)
    }

    fn in_domain(&self, x: &Vec4) -> bool {
        self.inner.in_domain(x)
    }

    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        self.inner.stationarity_frame(x)
    }

    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        self.inner.inside_horizon(x, delta)
    }

    /// The bounds grid's cap where it has one, combined with the wrapped
    /// provider's. Where the grid sets no cap (outside the domain moving
    /// away, or no motion) the wrapped provider's answer stands, so `None`
    /// still selects the integrator's own cap around the origin instead of
    /// lifting every cap.
    fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        let b_cap = self.bounds.step_cap(x, motion);
        let inner_cap = self.inner.step_cap(x, motion);
        if !b_cap.is_finite() {
            return inner_cap;
        }
        Some(inner_cap.map_or(b_cap, |c| b_cap.min(c)))
    }

    fn trap_budget(&self) -> Option<f64> {
        self.inner.trap_budget()
    }

    fn in_trap_region(&self, x: &Vec4) -> bool {
        self.inner.in_trap_region(x)
    }

    fn trapped_at_horizon(&self, x: &Vec4, k: &Vec4, energy: f64) -> bool {
        self.inner.trapped_at_horizon(x, k, energy)
    }

    fn change_sheet(&self, x: &Vec4, k: &Vec4) -> Option<(Vec4, Vec4)> {
        self.inner.change_sheet(x, k)
    }

    fn behind_throat(&self, x: &Vec4) -> bool {
        self.inner.behind_throat(x)
    }

    fn horizon_gravity(&self) -> Option<f64> {
        self.inner.horizon_gravity()
    }

    fn starts_on_far_side(&self) -> bool {
        self.inner.starts_on_far_side()
    }

    fn flat_in_box(&self, min: &[f64; 3], max: &[f64; 3], time: f64) -> bool {
        self.inner.flat_in_box(min, max, time)
    }

    fn brick_id(&self, x: &Vec4) -> Option<u32> {
        self.inner.brick_id(x)
    }

    fn next_face_time(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        self.inner.next_face_time(x, motion)
    }
}

impl<M: Christoffel> Christoffel for BoundedProvider<M> {
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        let p = [x[1], x[2], x[3]];
        if self.bounds.bounds_at(&p).is_some_and(|c| c.empty) {
            return [[[0.0; 4]; 4]; 4];
        }
        self.inner.christoffel(x)
    }
}

/// Determinant of a 4×4 matrix via 2×2 Laplace expansion.
pub(crate) fn det4(m: &Mat4) -> f64 {
    let s0 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let s1 = m[0][0] * m[1][2] - m[0][2] * m[1][0];
    let s2 = m[0][0] * m[1][3] - m[0][3] * m[1][0];
    let s3 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let s4 = m[0][1] * m[1][3] - m[0][3] * m[1][1];
    let s5 = m[0][2] * m[1][3] - m[0][3] * m[1][2];

    let c5 = m[2][2] * m[3][3] - m[2][3] * m[3][2];
    let c4 = m[2][1] * m[3][3] - m[2][3] * m[3][1];
    let c3 = m[2][1] * m[3][2] - m[2][2] * m[3][1];
    let c2 = m[2][0] * m[3][3] - m[2][3] * m[3][0];
    let c1 = m[2][0] * m[3][2] - m[2][2] * m[3][0];
    let c0 = m[2][0] * m[3][1] - m[2][1] * m[3][0];

    s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BubbleShape, FlatSlice, KerrSchildOrientation, Minkowski, Schwarzschild, WarpBubble,
    };

    /// A flat provider with one brick face at x = 0, standing in for a
    /// sampled backend.
    struct TwoBricks;

    impl MetricProvider for TwoBricks {
        fn chart(&self) -> Chart {
            Chart::Cartesian
        }
        fn metric(&self, _x: &Vec4) -> Mat4 {
            ETA
        }
        fn inverse_metric(&self, _x: &Vec4) -> Mat4 {
            ETA
        }
        fn geodesic_acceleration(&self, _x: &Vec4, _k: &Vec4) -> Vec4 {
            [0.0; 4]
        }
        fn valid(&self, _x: &Vec4) -> bool {
            true
        }
        fn stationarity_frame(&self, _x: &Vec4) -> Option<Vec4> {
            Some([1.0, 0.0, 0.0, 0.0])
        }
        fn brick_id(&self, x: &Vec4) -> Option<u32> {
            Some(u32::from(x[1] >= 0.0))
        }
        fn next_face_time(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
            Some((0.0 - x[1]) / motion[0])
        }
    }

    impl Christoffel for TwoBricks {
        fn christoffel(&self, _x: &Vec4) -> ChristoffelSymbols {
            [[[0.0; 4]; 4]; 4]
        }
    }

    // Value: protects=the integrator's brick-face clipping and k^t re-projection for a sampled backend wrapped in BoundedProvider; fails_when=BoundedProvider stops forwarding brick_id or next_face_time and falls back to the trait's None; why_new=/code-review finding: the wrapper forwarded every other hook but these two
    #[test]
    fn bounded_provider_forwards_brick_hooks() {
        let bounds =
            BoundsGrid::from_analytic(&TwoBricks, DomainBox::cube(4.0), [2, 2, 2], 0.0, 2, 1.5);
        let bounded = BoundedProvider::new(TwoBricks, bounds);
        assert_eq!(bounded.brick_id(&[0.0, -1.0, 0.0, 0.0]), Some(0));
        assert_eq!(bounded.brick_id(&[0.0, 1.0, 0.0, 0.0]), Some(1));
        assert_eq!(
            bounded.next_face_time(&[0.0, -1.0, 0.0, 0.0], &[2.0, 0.0, 0.0]),
            Some(0.5)
        );
    }

    // Value: protects=MAX_STEP_OVER_R × r around a black hole wrapped in BoundedProvider; fails_when=the wrapper turns the grid's "no cap" (infinity) into Some(INFINITY), which lifts the integrator's default cap; why_new=/code-review finding
    #[test]
    fn bounded_provider_keeps_the_default_cap_where_the_grid_has_none() {
        let bh = Schwarzschild::new(1.0, KerrSchildOrientation::Outgoing);
        let bounds = BoundsGrid::from_analytic(&bh, DomainBox::cube(24.0), [4, 4, 4], 0.0, 2, 1.5);
        let bounded = BoundedProvider::new(bh, bounds);
        // Outside the box, moving away: the grid sets no cap.
        assert_eq!(
            bounded.step_cap(&[0.0, 100.0, 0.0, 0.0], &[1.0, 0.0, 0.0]),
            None
        );
        // Outside the box, moving towards it: capped at the domain entry.
        let entry = bounded
            .step_cap(&[0.0, 100.0, 0.0, 0.0], &[-1.0, 0.0, 0.0])
            .expect("entry cap");
        assert!((entry - 76.0).abs() < 1e-6, "entry cap {entry}");
    }

    // Value: protects=a thin lobe between the sample points keeps its curvature under BoundedProvider and shows as curved in the Tree cells view; fails_when=from_analytic certifies flatness from point samples again; why_new=/code-review finding: a lobe of radius 0.5 hid between samples 1.33 apart
    #[test]
    fn a_lobe_between_sample_points_is_not_certified_flat() {
        // Cells 4 wide, samples at 0.67, 2 and 3.33 within each cell; the
        // lobe sits at offset 1.33 on every axis of the cell [0, 4]³, more
        // than its support (0.78) from every sample (1.15 away at least).
        let centre = [1.33, 1.33, 1.33];
        let lobe = FlatSlice::new(&[WarpBubble {
            centre,
            radius: 0.5,
            sigma: 30.0,
            speed: 0.5,
            direction: [0.0, 0.0, 1.0],
            lapse: 1.0,
            shape: BubbleShape::Sphere,
        }])
        .expect("valid lobe");
        let bounds =
            BoundsGrid::from_analytic(&lobe, DomainBox::cube(24.0), [12, 12, 12], 0.0, 3, 1.5);
        let cell = bounds.bounds_at(&centre).expect("inside the domain");
        assert!(!cell.empty, "the lobe's cell must not be certified flat");
        let far = bounds
            .bounds_at(&[-20.0, -20.0, -20.0])
            .expect("inside the domain");
        assert!(far.empty, "cells beyond the support sphere stay flat");

        let bounded = BoundedProvider::new(lobe, bounds);
        let x = [0.0, centre[0], centre[1], centre[2]];
        assert_eq!(bounded.metric(&x), lobe.metric(&x));
        assert_ne!(bounded.metric(&x), ETA);
    }

    #[test]
    fn minkowski_is_flat_everywhere() {
        let bounds =
            BoundsGrid::from_analytic(&Minkowski, DomainBox::cube(8.0), [4, 4, 4], 0.0, 2, 1.5);
        assert_eq!(bounds.empty_volume_fraction(), 1.0);
    }
}
