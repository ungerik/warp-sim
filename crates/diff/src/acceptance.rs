//! The milestone-1 acceptance measure (decision D17): the f32 GPU column
//! against the f64 oracle, pixel by pixel.
//!
//! ```text
//!  pixel (px, py) ─┬─► oracle ray (f64) ─► class₁, exit direction d₁, min radius r₁
//!                  └─► GPU ray    (f32) ─► class₂, exit direction d₂
//!
//!  class₁ ≠ class₂ ? ────── yes ─► CLASS FLIP
//!          │ no
//!          ▼
//!  both SKY ? ───────────── yes ─► displacement = ∠(d₁, d₂) / pixel angle,
//!          │ no                    the angle this pixel subtends in the camera
//!          ▼
//!  AGREE (both CAPTURED, ...)
//!
//!  displacement: r₁ < 3M(1 + ε_crit) ?  yes ─► CRITICAL: measured, not judged
//!                                             (photon-ring rays amplify any error)
//!                                      no  ─► judged: below the line (0.5 px,
//!                                             provisional)
//!  class flip:   class₂ is the oracle class of a 4-neighbour ?
//!                                      yes ─► EDGE MOVED by less than a pixel:
//!                                             reported, not judged
//!                                      no  ─► judged: fails, critical or not
//! ```
//!
//! The critical mask excuses displacements only: every captured ray also
//! passes inside 3M, so a mask on flips would excuse the whole shadow (the
//! ship review's amendment of D17). A flip is excused only when the GPU's
//! class is the one the oracle gives a neighbouring pixel: a GPU ray that
//! ends in a failure class on the shadow's rim still fails. A camera inside 3M(1 + ε_crit) makes
//! every pixel critical: the displacement judgement is then empty and the
//! critical measurements and the flips are the evidence.
//!
//! A pinhole camera's pixels subtend smaller angles towards the edges of the
//! frame, and smallest along the line to the image centre, so the
//! displacement is measured in the smallest angle the pixel itself subtends,
//! not in the field of view divided by the height (the ship review's second
//! amendment of D17: in the mean unit a whole real pixel at a corner passed
//! the line). A ray that ends in a failure class (MAX_STEPS, STEP_UNDERFLOW,
//! NULL_DRIFT_EXCEEDED, ...) is never an agreement, even when both columns
//! fail alike, and a flip to or from one is never a moved edge.
//!
//! Class stability across frames, the third part of D17 ([`stability`]):
//! over a sequence of frames, a pixel whose GPU class changes between two
//! frames fails only where the oracle's class changes too. A class edge
//! that moves with the camera changes both columns alike; a GPU column that
//! flickers changes alone.
//!
//! ```text
//!  frame f ──► oracle class o_f, GPU class g_f      (every pixel)
//!  frame f+1 ► oracle class o_f+1, GPU class g_f+1
//!
//!  g_f ≠ g_f+1 and o_f = o_f+1 ─► UNMATCHED: the GPU flickers, judged
//!  g_f ≠ g_f+1 and o_f ≠ o_f+1 ─► both changed: the edge moved, reported
//!  g_f = g_f+1 and o_f ≠ o_f+1 ─► MISSED: reported (it is a class flip in
//!                                 one of the two frames' comparisons)
//! ```

use oracle::PixelRecord;
use serde::{Deserialize, Serialize};

use geodesic::TerminationClass;
use metric::Analytic;

/// ε_crit of the critical mask, fixed for milestone 1: 0.1, widened from
/// 0.05 after the error atlas showed f32's floor at r_min = 3.15 M kept a
/// 4K frame and a 3° view of the shadow's edge over the line at any
/// tolerance (decision D17, amended 2026-10-21).
pub const EPSILON_CRIT: f64 = 0.1;

/// The provisional acceptance line in pixels (milestone 1).
pub const ACCEPTANCE_LINE_PX: f64 = 0.5;

/// Provisional relative acceptance line for the first accretion-disk crossing
/// radius (|r_gpu − r_oracle| / r_oracle): 10⁻³ (0.1%). Derived from keeping
/// the steepest thin-disk radial emission law (ε ∝ r⁻⁴) below one 8-bit
/// colour step (4 · Δr/r < 1/255 ⇒ Δr/r < 10⁻³); geometrically this also keeps
/// the radial shift well under half a pixel on the gallery camera.
pub const DISK_CROSSING_LINE_REL: f64 = 1e-3;

/// What one pixel's comparison found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelOutcome {
    pub kind: Outcome,
    /// The oracle ray came within the critical radius: its displacement is
    /// measured, not judged.
    pub critical: bool,
    /// A 4-neighbour ends in another oracle class (the pixel is on a class
    /// edge).
    pub boundary: bool,
    /// A class flip to a settled class that a 4-neighbour has in both
    /// columns: the class edge moved by less than a pixel, so the flip is
    /// reported, not judged.
    pub edge_moved: bool,
}

impl PixelOutcome {
    /// Whether the acceptance judgement counts this pixel's outcome.
    pub fn judged(&self) -> bool {
        match self.kind {
            Outcome::ClassFlip => !self.edge_moved,
            Outcome::Sky(_) => !self.critical,
            Outcome::Agree | Outcome::Failed => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// The two columns end the ray in different classes.
    ClassFlip,
    /// Both rays reached the sky; the displacement in pixels.
    Sky(f64),
    /// Same settled non-SKY class (CAPTURED, HULL, TRAPPED).
    Agree,
    /// The same failure class in both columns: judged, never an agreement.
    Failed,
}

/// Whether a ray ended where the scene put it (the sky, the horizon, a
/// hull, the ground, a warp bubble's trap) rather than in a failure of the
/// integration or unfinished.
pub fn settled(class: TerminationClass) -> bool {
    matches!(
        class,
        TerminationClass::Sky
            | TerminationClass::FarSky
            | TerminationClass::Captured
            | TerminationClass::Hull
            | TerminationClass::Ground
            | TerminationClass::Trapped
            | TerminationClass::Disk
    )
}

/// The image the two columns render.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub vertical_fov_deg: f64,
    /// Black-hole mass; 0 for flat space (no critical region). For other
    /// spacetimes with bound light orbits, the mass whose photon sphere 3 M
    /// reaches as far from the origin as they do (`columns::geometry`).
    pub mass: f64,
}

impl Geometry {
    /// The smallest angle pixel (`px`, `py`) subtends in the pinhole camera
    /// both columns use, in radians: the smallest turn of its ray to a ray
    /// one pixel away. On the image plane at unit distance the pixels are
    /// squares of side δ = 2 tan(fov/2) / height; from the pixel's centre at
    /// r = √(a² + b²) off the axis, a step of δ turns the ray least outwards,
    /// away from the image centre: atan(r + δ) − atan(r), which is
    /// atan(δ / (1 + r² + r δ)) exactly (the form computed, free of
    /// cancellation); across, the turn is atan(δ / √(1 + r²)), never less.
    /// For small pixels it is δ / (1 + a² + b²) (decision D9): δ at the
    /// centre, less towards the edges; for large ones (a few pixels across
    /// a wide field of view) it stays the turn to the next pixel, so a
    /// displacement of a whole pixel never reads as less, and opposite
    /// directions read as more than half a pixel. Measured in it, no
    /// displacement of a whole real pixel in any direction stays under the
    /// line.
    pub fn pixel_angle(&self, px: u32, py: u32) -> f64 {
        let delta = 2.0 * (0.5 * self.vertical_fov_deg.to_radians()).tan() / f64::from(self.height);
        let a = (f64::from(px) + 0.5 - 0.5 * f64::from(self.width)) * delta;
        let b = (0.5 * f64::from(self.height) - f64::from(py) - 0.5) * delta;
        let r = a.hypot(b);
        (delta / (1.0 + r * r + r * delta)).atan()
    }

    /// The smallest angle any pixel subtends: a corner pixel's, the unit
    /// the line is judged in where the frame is most demanding.
    pub fn smallest_pixel_angle(&self) -> f64 {
        self.pixel_angle(0, 0)
    }

    /// Radius below which an oracle ray marks its pixel critical.
    pub fn critical_radius(&self) -> f64 {
        3.0 * self.mass * (1.0 + EPSILON_CRIT)
    }
}

/// One column's still: a record and an 8-bit sRGB RGBA pixel per pixel,
/// row-major.
#[derive(Clone, Copy, Debug)]
pub struct Column<'a> {
    pub records: &'a [PixelRecord],
    pub rgba: &'a [u8],
}

/// First equatorial accretion-disk crossing comparison over one region
/// (outside or inside the critical mask).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DiskStats {
    /// Pixels both columns classify as `DISK` (with the same sky/captured fate).
    pub pixels: usize,
    /// Relative difference |r_gpu − r_oracle| / r_oracle of the first
    /// equatorial crossing radius.
    pub crossing_max_rel: f64,
    pub crossing_p99_rel: f64,
    pub crossing_median_rel: f64,
}

/// Statistics over one region of pixels (outside the critical mask, or
/// inside it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub pixels: usize,
    pub class_flips: usize,
    /// Pixels where both columns reached the sky (including `DISK` rays that
    /// continued through the disk to `r_sky`).
    pub sky: usize,
    pub displacement_max_px: f64,
    pub displacement_p99_px: f64,
    pub displacement_median_px: f64,
    /// The largest angle between the two exit directions, in radians: the
    /// error itself, before it is divided by a pixel's angle.
    pub angle_max_rad: f64,
    /// Largest |GPU − oracle| / oracle of the travel time and the frequency
    /// ratio over the pixels that reached the sky.
    pub travel_time_max_rel: f64,
    pub frequency_ratio_max_rel: f64,
    /// Pixels whose colours differ.
    pub colour_differences: usize,
    /// First equatorial disk crossing statistics (omitted from JSON when
    /// there are no agreed `DISK` pixels, so non-disk scenes keep their exact
    /// format).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<DiskStats>,
}

/// Class flips against the oracle's class edges.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Flips {
    /// Pixels with a 4-neighbour the oracle ends in another class.
    pub boundary_pixels: usize,
    /// Flips to a settled class a 4-neighbour has in both columns: a class
    /// edge moved by less than a pixel, reported, not judged.
    pub edge_moved: usize,
    /// Every other flip, inside the critical mask too, failure classes on a
    /// class edge and classes swapped across an edge included: the class
    /// judgement.
    pub judged: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The summary of a comparison: the acceptance numbers and the context the
/// error atlas reports beside them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub pixels: usize,
    /// Pixels outside the critical mask: the displacement judgement.
    pub judged: Stats,
    /// Pixels inside the mask: displacements for information.
    pub critical: Stats,
    /// Class flips: judged everywhere, inside the mask too, except where a
    /// class edge moved by less than a pixel.
    pub flips: Flips,
    /// Pixels both columns end in the same failure class: judged, never an
    /// agreement.
    pub failed: usize,
    /// Pixels both columns classify as `DISK` (omitted from JSON when zero so
    /// non-disk scenes keep their exact format).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub disk_pixels: usize,
    /// The oracle's drift accumulated along a ray, the GPU's per step (it
    /// re-projects after every step): the largest over all pixels.
    pub oracle_max_null_drift: f64,
    pub gpu_max_null_drift: f64,
    pub oracle_mean_steps: f64,
    pub gpu_mean_steps: f64,
    pub oracle_mean_rhs: f64,
    pub gpu_mean_rhs: f64,
}

impl Comparison {
    /// Whether the comparison meets the milestone-1 acceptance definition:
    /// no class flip but moved class edges, no ray failed in both columns,
    /// every sky displacement outside the mask below the line, and every
    /// first disk-crossing radius outside the mask below
    /// [`DISK_CROSSING_LINE_REL`].
    pub fn accepted(&self) -> bool {
        let disk_ok = self
            .judged
            .disk
            .as_ref()
            .is_none_or(|d| d.crossing_max_rel < DISK_CROSSING_LINE_REL);
        self.flips.judged == 0
            && self.failed == 0
            && self.judged.displacement_max_px < ACCEPTANCE_LINE_PX
            && disk_ok
    }

    /// The critical fraction of the image.
    pub fn critical_fraction(&self) -> f64 {
        self.critical.pixels as f64 / self.pixels.max(1) as f64
    }
}

/// Accumulates [`Stats`].
#[derive(Default)]
struct Tally {
    stats: Stats,
    displacements: Vec<f64>,
    disk_crossings: Vec<f64>,
}

impl Tally {
    fn finish(mut self) -> Stats {
        self.displacements.sort_by(f64::total_cmp);
        let d = &self.displacements;
        self.stats.displacement_max_px = d.last().copied().unwrap_or(0.0);
        self.stats.displacement_p99_px = quantile(d, 0.99);
        self.stats.displacement_median_px = quantile(d, 0.5);
        if !self.disk_crossings.is_empty() {
            self.disk_crossings.sort_by(f64::total_cmp);
            let dc = &self.disk_crossings;
            self.stats.disk = Some(DiskStats {
                pixels: dc.len(),
                crossing_max_rel: dc.last().copied().unwrap_or(0.0),
                crossing_p99_rel: quantile(dc, 0.99),
                crossing_median_rel: quantile(dc, 0.5),
            });
        }
        self.stats
    }
}

/// The angle between two unit directions, accurate for tiny angles.
pub fn angle_between(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    // atan2 of |a × b| and a·b keeps tiny angles accurate (acos does not).
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let sin = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    let cos = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    sin.atan2(cos)
}

/// |a − b| / |b| (|a| when b = 0); a non-finite result counts as infinite,
/// so it fails every bound instead of vanishing from a maximum.
pub fn relative(a: f64, b: f64) -> f64 {
    let r = if b == 0.0 {
        a.abs()
    } else {
        ((a - b) / b).abs()
    };
    if r.is_nan() { f64::INFINITY } else { r }
}

/// The value below which a fraction `q` of the sorted `values` lies.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[i]
}

/// The indices of pixel `i`'s 4-neighbours (inside the image).
fn neighbours(geometry: &Geometry, i: usize) -> impl Iterator<Item = usize> {
    let (w, h) = (geometry.width as usize, geometry.height as usize);
    let (x, y) = (i % w, i / w);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < w).then(|| i + 1),
        (y > 0).then(|| i - w),
        (y + 1 < h).then(|| i + w),
    ]
    .into_iter()
    .flatten()
}

/// Compares the GPU column with the oracle. Both columns must cover the
/// whole image. For a spacetime with several black holes use
/// [`compare_in`], which tells their shadows apart.
pub fn compare(
    geometry: &Geometry,
    oracle: Column<'_>,
    gpu: Column<'_>,
) -> (Comparison, Vec<PixelOutcome>) {
    compare_fates(geometry, oracle, gpu, |record| {
        let sub = match record.class {
            TerminationClass::Disk => usize::from(record.has_sky_exit()),
            _ => 0,
        };
        (record.class, sub)
    })
}

/// [`compare`] for columns traced in `metric`: a ray's end is its class and,
/// if a hole swallowed it, which one ([`Analytic::captor`]), so a pixel whose
/// two rays fell into different holes is a flip like one that is a shadow in
/// one column and sky in the other; for `DISK` rays, escaping to the sky and
/// falling into the horizon after the crossing are likewise distinct ends.
pub fn compare_in(
    metric: &Analytic,
    geometry: &Geometry,
    oracle: Column<'_>,
    gpu: Column<'_>,
) -> (Comparison, Vec<PixelOutcome>) {
    compare_fates(geometry, oracle, gpu, |record| {
        let sub = match record.class {
            TerminationClass::Captured => metric.captor(&record.final_position),
            TerminationClass::Disk => usize::from(record.has_sky_exit()),
            _ => 0,
        };
        (record.class, sub)
    })
}

fn compare_fates(
    geometry: &Geometry,
    oracle: Column<'_>,
    gpu: Column<'_>,
    fate: impl Fn(&PixelRecord) -> (TerminationClass, usize),
) -> (Comparison, Vec<PixelOutcome>) {
    let pixels = geometry.width as usize * geometry.height as usize;
    assert_eq!(oracle.records.len(), pixels, "oracle records");
    assert_eq!(gpu.records.len(), pixels, "GPU records");
    assert_eq!(oracle.rgba.len(), 4 * pixels, "oracle colours");
    assert_eq!(gpu.rgba.len(), 4 * pixels, "GPU colours");
    let critical_radius = geometry.critical_radius();
    let mut outcomes = Vec::with_capacity(pixels);
    let (mut judged, mut critical) = (Tally::default(), Tally::default());
    let mut c = Comparison {
        pixels,
        ..Default::default()
    };
    for (i, (o, g)) in oracle.records.iter().zip(gpu.records).enumerate() {
        c.oracle_max_null_drift = c.oracle_max_null_drift.max(o.max_null_drift);
        c.gpu_max_null_drift = c.gpu_max_null_drift.max(g.max_null_drift);
        c.oracle_mean_steps += f64::from(o.steps);
        c.gpu_mean_steps += f64::from(g.steps);
        c.oracle_mean_rhs += f64::from(o.rhs_evaluations);
        c.gpu_mean_rhs += f64::from(g.rhs_evaluations);
        let is_critical = o.min_radius < critical_radius;
        let t = if is_critical {
            &mut critical
        } else {
            &mut judged
        };
        t.stats.pixels += 1;
        if oracle.rgba[4 * i..4 * i + 4] != gpu.rgba[4 * i..4 * i + 4] {
            t.stats.colour_differences += 1;
        }
        let boundary = neighbours(geometry, i).any(|n| fate(&oracle.records[n]) != fate(o));
        c.flips.boundary_pixels += usize::from(boundary);
        let mut edge_moved = false;
        let kind = if fate(o) != fate(g) {
            t.stats.class_flips += 1;
            // The edge moved only if a neighbour holds the GPU's class in
            // both columns (not a swap across the edge) and both classes are
            // settled ones (a failure is never an edge).
            edge_moved = settled(o.class)
                && settled(g.class)
                && neighbours(geometry, i).any(|n| {
                    fate(&oracle.records[n]) == fate(g) && fate(&gpu.records[n]) == fate(g)
                });
            if edge_moved {
                c.flips.edge_moved += 1;
            } else {
                c.flips.judged += 1;
            }
            Outcome::ClassFlip
        } else if o.class == TerminationClass::Disk {
            c.disk_pixels += 1;
            let crossing_rel = match (o.disk_crossing_radius, g.disk_crossing_radius) {
                (Some(ro), Some(rg)) if ro > 0.0 => relative(rg, ro),
                _ => f64::INFINITY,
            };
            t.disk_crossings.push(crossing_rel);
            if o.has_sky_exit() {
                let w = geometry.width as usize;
                let pixel_angle = geometry.pixel_angle((i % w) as u32, (i / w) as u32);
                let angle = angle_between(&o.exit_direction, &g.exit_direction);
                let angle = if angle.is_nan() { f64::INFINITY } else { angle };
                t.stats.angle_max_rad = t.stats.angle_max_rad.max(angle);
                let px = angle / pixel_angle;
                t.displacements.push(px);
                t.stats.sky += 1;
                t.stats.travel_time_max_rel = t
                    .stats
                    .travel_time_max_rel
                    .max(relative(g.travel_time, o.travel_time));
                t.stats.frequency_ratio_max_rel = t
                    .stats
                    .frequency_ratio_max_rel
                    .max(relative(g.frequency_ratio, o.frequency_ratio));
                Outcome::Sky(px)
            } else {
                Outcome::Agree
            }
        } else if o.class.is_sky() {
            let w = geometry.width as usize;
            let pixel_angle = geometry.pixel_angle((i % w) as u32, (i / w) as u32);
            let angle = angle_between(&o.exit_direction, &g.exit_direction);
            // A NaN (of either sign) would sort below every displacement and
            // drop out of the maximum: count it as infinitely displaced.
            let angle = if angle.is_nan() { f64::INFINITY } else { angle };
            t.stats.angle_max_rad = t.stats.angle_max_rad.max(angle);
            let px = angle / pixel_angle;
            t.displacements.push(px);
            t.stats.sky += 1;
            t.stats.travel_time_max_rel = t
                .stats
                .travel_time_max_rel
                .max(relative(g.travel_time, o.travel_time));
            t.stats.frequency_ratio_max_rel = t
                .stats
                .frequency_ratio_max_rel
                .max(relative(g.frequency_ratio, o.frequency_ratio));
            Outcome::Sky(px)
        } else if settled(o.class) {
            Outcome::Agree
        } else {
            c.failed += 1;
            Outcome::Failed
        };
        outcomes.push(PixelOutcome {
            kind,
            critical: is_critical,
            boundary,
            edge_moved,
        });
    }
    let n = pixels.max(1) as f64;
    c.oracle_mean_steps /= n;
    c.gpu_mean_steps /= n;
    c.oracle_mean_rhs /= n;
    c.gpu_mean_rhs /= n;
    c.judged = judged.finish();
    c.critical = critical.finish();
    (c, outcomes)
}

/// The relative difference |GPU − oracle| / |oracle| of `field` for every
/// pixel both columns end on the sky (including `DISK` rays that continued to
/// `r_sky`), NaN for every other pixel (a non-finite difference is infinite):
/// the values of a relative-difference heatmap.
pub fn sky_relative(
    oracle: &[PixelRecord],
    gpu: &[PixelRecord],
    field: fn(&PixelRecord) -> f64,
) -> Vec<f64> {
    assert_eq!(oracle.len(), gpu.len(), "one record per pixel in each");
    oracle
        .iter()
        .zip(gpu)
        .map(|(o, g)| {
            if o.has_sky_exit() && g.has_sky_exit() && g.class == o.class {
                relative(field(g), field(o))
            } else {
                f64::NAN
            }
        })
        .collect()
}

/// One frame of a sequence: both columns' records, row-major.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub oracle: &'a [PixelRecord],
    pub gpu: &'a [PixelRecord],
}

/// One pixel's class changes over a sequence, counted in frame pairs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelStability {
    /// Pairs in which the oracle's class changed.
    pub oracle_changes: u32,
    /// Pairs in which the GPU's class changed and the oracle's did not.
    pub unmatched: u32,
    /// Pairs in which the oracle's class changed and the GPU's did not.
    pub missed: u32,
}

/// Class stability over a sequence of frames (D17's third part).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stability {
    pub frames: usize,
    pub pixels: usize,
    /// Pixel class changes between consecutive frames, summed over pairs.
    pub oracle_changes: usize,
    pub gpu_changes: usize,
    /// GPU changes where the oracle's class did not change: judged.
    pub unmatched: usize,
    /// Oracle changes the GPU did not make: reported.
    pub missed: usize,
}

impl Stability {
    /// Whether the GPU column's classes are as stable as the oracle's: no
    /// GPU class change the oracle does not also make.
    pub fn accepted(&self) -> bool {
        self.unmatched == 0
    }
}

/// Compares every pair of consecutive frames. All frames must have the same
/// number of pixels in both columns.
///
/// The verdict depends on the step between frames: a GPU class edge offset
/// from the oracle's by more than a step, but less than a pixel, passes
/// each frame's comparison as a moved edge yet changes each pixel a pair
/// later than the oracle does (unmatched); a spurious GPU change in the
/// same pair as an oracle change is matched. The error atlas pans by an
/// eighth of a pixel, where both columns' edges coincide.
pub fn stability(frames: &[Frame<'_>]) -> (Stability, Vec<PixelStability>) {
    let pixels = frames.first().map_or(0, |f| f.oracle.len());
    for (i, f) in frames.iter().enumerate() {
        assert_eq!(f.oracle.len(), pixels, "frame {i}: oracle records");
        assert_eq!(f.gpu.len(), pixels, "frame {i}: GPU records");
    }
    let mut s = Stability {
        frames: frames.len(),
        pixels,
        ..Default::default()
    };
    let mut per_pixel = vec![PixelStability::default(); pixels];
    for pair in frames.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        for (i, p) in per_pixel.iter_mut().enumerate() {
            let oracle_changed = a.oracle[i].class != b.oracle[i].class;
            let gpu_changed = a.gpu[i].class != b.gpu[i].class;
            s.oracle_changes += usize::from(oracle_changed);
            s.gpu_changes += usize::from(gpu_changed);
            p.oracle_changes += u32::from(oracle_changed);
            if gpu_changed && !oracle_changed {
                s.unmatched += 1;
                p.unmatched += 1;
            }
            if oracle_changed && !gpu_changed {
                s.missed += 1;
                p.missed += 1;
            }
        }
    }
    (s, per_pixel)
}

#[cfg(test)]
mod tests {
    use metric::{ChargedHole, MajumdarPapapetrou};

    use super::*;

    fn record(class: TerminationClass, dir: [f64; 3], min_radius: f64) -> PixelRecord {
        PixelRecord {
            class,
            steps: 10,
            rhs_evaluations: 60,
            exit_direction: dir,
            travel_time: 100.0,
            frequency_ratio: 1.0,
            max_null_drift: 1e-9,
            min_radius,
            final_position: [0.0; 4],
            final_momentum: [0.0; 4],
            disk_crossing_radius: None,
        }
    }

    /// Two holes' shadows are different ends for a ray: a pixel whose GPU
    /// ray fell into the other hole is a flip, and judged unless the edge
    /// between the shadows only moved.
    #[test]
    fn a_ray_in_the_wrong_hole_is_a_flip() {
        let g = Geometry {
            width: 5,
            height: 1,
            vertical_fov_deg: 20.0,
            mass: 0.0,
        };
        let holes = [-1.0, 1.0].map(|x| ChargedHole {
            position: [x, 0.0, 0.0],
            mass: 0.5,
        });
        let metric = Analytic::ChargedHoles(MajumdarPapapetrou::new(&holes).unwrap());
        let captured = |hole: usize| PixelRecord {
            final_position: [0.0, holes[hole].position[0], 0.01, 0.0],
            ..record(TerminationClass::Captured, [0.0; 3], 0.1)
        };
        let judged = |oracle: [usize; 5], gpu: [usize; 5]| {
            let rgba = [0; 20];
            let (oracle, gpu) = (oracle.map(captured), gpu.map(captured));
            let (c, _) = compare_in(
                &metric,
                &g,
                Column {
                    records: &oracle,
                    rgba: &rgba,
                },
                Column {
                    records: &gpu,
                    rgba: &rgba,
                },
            );
            (c.flips.judged, c.flips.edge_moved, c.accepted())
        };
        assert_eq!(judged([0, 0, 0, 1, 1], [0, 0, 0, 1, 1]), (0, 0, true));
        assert_eq!(judged([0, 0, 0, 1, 1], [0, 0, 1, 1, 1]), (0, 1, true));
        assert_eq!(judged([0, 0, 0, 1, 1], [1, 0, 0, 1, 1]), (1, 0, false));
    }

    /// Value: protects=the D17 definitions (mask, flips, displacement in
    /// pixels); fails_when=the mask radius, the pixel angle or the flip rule
    /// change; why_new=first implementation; seam=none; no_claim=real renders.
    #[test]
    fn mask_flips_and_displacement_follow_d17() {
        // Row 0: sky, critical sky, sky, captured; rows 1-3 sky. The
        // captured pixel's neighbours (2 and 7) and itself are on a class
        // edge.
        // 4×4 image, 90° vertical field of view.
        let g = Geometry {
            width: 4,
            height: 4,
            vertical_fov_deg: 90.0,
            mass: 1.0,
        };
        let sky = TerminationClass::Sky;
        let a = 0.25 * g.pixel_angle(0, 0); // a quarter of the corner pixel
        let oracle = vec![
            record(sky, [1.0, 0.0, 0.0], 10.0),
            record(sky, [1.0, 0.0, 0.0], 3.0), // inside 3.3 M: critical
            record(sky, [1.0, 0.0, 0.0], 10.0),
            record(TerminationClass::Captured, [0.0; 3], 1.9),
        ];
        let gpu = vec![
            record(sky, [a.cos(), a.sin(), 0.0], 10.0),
            record(TerminationClass::Captured, [0.0; 3], 1.9),
            record(TerminationClass::Captured, [0.0; 3], 1.9),
            record(TerminationClass::Captured, [0.0; 3], 1.9),
        ];
        let mut records_o = oracle.clone();
        records_o.extend(std::iter::repeat_n(oracle[0].clone(), 12));
        let mut records_g = gpu.clone();
        records_g.extend(std::iter::repeat_n(oracle[0].clone(), 12));
        let rgba_o = vec![7u8; 64];
        let mut rgba_g = rgba_o.clone();
        rgba_g[0] = 8;
        let (c, outcomes) = compare(
            &g,
            Column {
                records: &records_o,
                rgba: &rgba_o,
            },
            Column {
                records: &records_g,
                rgba: &rgba_g,
            },
        );
        let at = |i: usize| outcomes[i];
        assert!(matches!(at(0).kind, Outcome::Sky(px) if (px - 0.25).abs() < 1e-12));
        assert!(!at(0).critical && at(0).judged());
        // Inside 3.3 M and away from a class edge: the flip is judged.
        assert_eq!(
            (at(1).kind, at(1).critical, at(1).boundary),
            (Outcome::ClassFlip, true, false)
        );
        assert!(at(1).judged());
        // Next to the captured pixel and captured on the GPU: the edge
        // moved, reported only.
        assert_eq!(
            (at(2).kind, at(2).critical, at(2).boundary, at(2).edge_moved),
            (Outcome::ClassFlip, false, true, true)
        );
        assert!(!at(2).judged());
        assert_eq!((at(3).kind, at(3).critical), (Outcome::Agree, true));
        assert_eq!((c.judged.pixels, c.critical.pixels), (14, 2));
        assert_eq!((c.judged.class_flips, c.critical.class_flips), (1, 1));
        assert_eq!(
            c.flips,
            Flips {
                boundary_pixels: 3,
                edge_moved: 1,
                judged: 1
            }
        );
        assert_eq!(c.judged.sky, 13);
        assert_eq!(c.judged.colour_differences, 1);
        assert!((c.judged.displacement_max_px - 0.25).abs() < 1e-12);
        assert!(!c.accepted(), "a class flip off a class edge fails");
    }

    /// The GPU direction of the SKY record of pixel `i` turned by `px` of
    /// that pixel's angles.
    fn turned(o: &PixelRecord, g: &Geometry, i: usize, px: f64) -> PixelRecord {
        let w = g.width as usize;
        let a = px * g.pixel_angle((i % w) as u32, (i / w) as u32);
        PixelRecord {
            exit_direction: [a.cos(), a.sin(), 0.0],
            ..o.clone()
        }
    }

    fn compare_records(
        g: &Geometry,
        oracle: &[PixelRecord],
        gpu: &[PixelRecord],
    ) -> (Comparison, Vec<PixelOutcome>) {
        let rgba = vec![0u8; 4 * oracle.len()];
        compare(
            g,
            Column {
                records: oracle,
                rgba: &rgba,
            },
            Column {
                records: gpu,
                rgba: &rgba,
            },
        )
    }

    // Value: protects=T5's own check of the measure: identical columns read zero and are accepted, and every pixel's exit direction turned by exactly its own smallest angle reads one pixel everywhere in the frame (centre and corners alike) and misses the line; fails_when=the displacement is divided by another unit than each pixel's smallest angle, or identical directions do not read exactly zero; why_new=the plan's T5 Verify line ("identical → zero; 1 px shift → 1 px") had no direct test, only 0.25 and 0.4 px cases; seam=none; no_claim=real renders
    #[test]
    fn identical_columns_read_zero_and_a_one_pixel_turn_reads_one_pixel() {
        let g = Geometry {
            width: 16,
            height: 9,
            vertical_fov_deg: 60.0,
            mass: 1.0,
        };
        let sky = record(TerminationClass::Sky, [1.0, 0.0, 0.0], 10.0);
        let oracle = vec![sky.clone(); 16 * 9];
        let (same, _) = compare_records(&g, &oracle, &oracle);
        assert_eq!(same.judged.displacement_max_px, 0.0);
        assert_eq!(same.judged.angle_max_rad, 0.0);
        assert!(same.accepted());

        let gpu: Vec<PixelRecord> = (0..oracle.len())
            .map(|i| turned(&oracle[i], &g, i, 1.0))
            .collect();
        let (shifted, outcomes) = compare_records(&g, &oracle, &gpu);
        for (i, o) in outcomes.iter().enumerate() {
            assert!(
                matches!(o.kind, Outcome::Sky(px) if (px - 1.0).abs() < 1e-9),
                "pixel {i}: {o:?}"
            );
        }
        assert!((shifted.judged.displacement_max_px - 1.0).abs() < 1e-9);
        assert!((shifted.judged.displacement_median_px - 1.0).abs() < 1e-9);
        assert!(!shifted.accepted(), "a whole pixel misses the 0.5 px line");
    }

    // Value: protects=D17's split: only displacements outside the critical mask decide acceptance, the mask scales with the mass (none in flat space), and the line is strict; each region's largest angular error is the angle in radians of its own sky pixels, the number the error atlas's law is fitted to and judged by; fails_when=accepted() counts critical displacements or edge flips, the mask ignores the mass, `<` becomes `<=`, or angle_max_rad stays 0, records pixels instead of radians, or takes the critical region's angles into the judged one (the law check would then pass vacuously or falsely); why_new=the existing test fails acceptance through a judged flip, so no CI test reaches an accepted comparison (validation_page checks the real scenes on a local GPU only), and nothing read angle_max_rad from compare() except the GPU-gated page test; seam=none; no_claim=real renders
    #[test]
    fn critical_pixels_are_measured_not_judged() {
        let g = Geometry {
            width: 4,
            height: 1,
            vertical_fov_deg: 1.0,
            mass: 1.0,
        };
        let sky = TerminationClass::Sky;
        let far = record(sky, [1.0, 0.0, 0.0], 10.0);
        let near = record(sky, [1.0, 0.0, 0.0], 3.0); // inside 3.3 M
        // A hull pixel (settled, and outside the mask).
        let hull = record(TerminationClass::Hull, [0.0; 3], 10.0);
        let oracle = [far.clone(), near.clone(), near.clone(), hull.clone()];
        let gpu = [
            turned(&far, &g, 0, 0.4),
            turned(&near, &g, 1, 5.0),
            // Takes the class of the HULL pixel next to it, which the GPU
            // keeps: the class edge moved.
            record(TerminationClass::Hull, [0.0; 3], 3.0),
            hull,
        ];
        let (c, outcomes) = compare_records(&g, &oracle, &gpu);
        let critical: Vec<bool> = outcomes.iter().map(|o| o.critical).collect();
        assert_eq!(critical, [false, true, true, false]);
        assert_eq!(outcomes[3].kind, Outcome::Agree);
        assert_eq!(
            (c.judged.pixels, c.judged.class_flips, c.judged.sky),
            (2, 0, 1)
        );
        assert_eq!(
            (c.critical.pixels, c.critical.class_flips, c.critical.sky),
            (2, 1, 1)
        );
        assert!((c.judged.displacement_max_px - 0.4).abs() < 1e-9);
        assert!((c.critical.displacement_max_px - 5.0).abs() < 1e-9);
        // The same errors as angles, before the division by each pixel's
        // angle: 0.4 of pixel 0's outside the mask, 5 of pixel 1's inside.
        let angle = |px: u32, of: f64| of * g.pixel_angle(px, 0);
        assert!(
            (c.judged.angle_max_rad - angle(0, 0.4)).abs() < 1e-12,
            "{:?}",
            c.judged
        );
        assert!(
            (c.critical.angle_max_rad - angle(1, 5.0)).abs() < 1e-12,
            "{:?}",
            c.critical
        );
        assert_eq!(c.critical_fraction(), 0.5);
        assert!(
            c.accepted(),
            "5 px inside the mask and a moved class edge are not judged"
        );

        // The line itself is outside the acceptance.
        let at_line = |px: f64| Comparison {
            judged: Stats {
                displacement_max_px: px,
                ..c.judged.clone()
            },
            ..c.clone()
        };
        assert!(!at_line(ACCEPTANCE_LINE_PX).accepted());
        assert!(at_line(ACCEPTANCE_LINE_PX - 1e-12).accepted());

        // Flat space has no photon sphere, so nothing is masked and the
        // 5 px displacement is judged.
        let flat = Geometry { mass: 0.0, ..g };
        let (c, outcomes) = compare_records(&flat, &oracle, &gpu);
        assert!(outcomes.iter().all(|o| !o.critical));
        assert_eq!((c.judged.pixels, c.judged.class_flips), (4, 1));
        assert!(!c.accepted());
    }

    // Value: protects=the ship review's amendment of D17: a class flip fails acceptance anywhere, inside the critical mask too, unless the GPU ends the ray in the oracle class of a 4-neighbour (the class edge moved by less than a pixel); fails_when=flips inside the mask go back to being excused (the whole shadow would be: every captured ray passes inside 3M), a failure class on the shadow's rim is excused as an edge, or the edge test misses a neighbour; why_new=D2 B of the ship review and the cycle-2 red team (failed rim rays passed); seam=none; no_claim=real renders
    #[test]
    fn flips_inside_the_shadow_fail_unless_the_edge_moved() {
        // A strip across the shadow's edge: captured, captured, captured,
        // sky, sky. Pixels 2 and 3 are on the edge.
        let g = Geometry {
            width: 5,
            height: 1,
            vertical_fov_deg: 1.0,
            mass: 1.0,
        };
        let captured = record(TerminationClass::Captured, [0.0; 3], 1.9);
        let sky = record(TerminationClass::Sky, [1.0, 0.0, 0.0], 10.0);
        let oracle = [
            captured.clone(),
            captured.clone(),
            captured.clone(),
            sky.clone(),
            sky.clone(),
        ];
        let boundary = |o: &[PixelOutcome]| o.iter().map(|o| o.boundary).collect::<Vec<_>>();

        // The edge moved by a pixel, both ways: reported, accepted.
        for (i, class) in [(2, &sky), (3, &captured)] {
            let mut gpu = oracle.clone();
            gpu[i] = class.clone();
            let (c, outcomes) = compare_records(&g, &oracle, &gpu);
            assert_eq!(boundary(&outcomes), [false, false, true, true, false]);
            assert_eq!((c.flips.edge_moved, c.flips.judged), (1, 0));
            assert!(c.accepted(), "{:?}", c.flips);
        }

        // Rays on the rim ending in failure classes: the edge did not move,
        // so both flips are judged.
        let mut gpu = oracle.clone();
        gpu[2] = record(TerminationClass::MaxSteps, [0.0; 3], 1.9);
        gpu[3] = record(TerminationClass::NullDriftExceeded, [0.0; 3], 3.0);
        let (c, outcomes) = compare_records(&g, &oracle, &gpu);
        assert!(outcomes[2].boundary && !outcomes[2].edge_moved && outcomes[2].judged());
        assert_eq!((c.flips.edge_moved, c.flips.judged), (0, 2));
        assert!(!c.accepted());

        // A shadow pixel off the edge ending in a failure class: judged,
        // although every captured pixel is inside the critical mask.
        let mut gpu = oracle.clone();
        gpu[0] = record(TerminationClass::NullDriftExceeded, [0.0; 3], 1.9);
        let (c, outcomes) = compare_records(&g, &oracle, &gpu);
        assert!(outcomes[0].critical && outcomes[0].judged());
        assert_eq!((c.flips.boundary_pixels, c.flips.judged), (2, 1));
        assert!(!c.accepted());

        // The same strip as a column: the edge test looks up and down too.
        let tall = Geometry {
            width: 1,
            height: 5,
            ..g
        };
        let (c, outcomes) = compare_records(&tall, &oracle, &gpu);
        assert_eq!(boundary(&outcomes), [false, false, true, true, false]);
        assert_eq!(c.flips.judged, 1);
    }

    // Value: protects=the numbers the evidence page prints per region: median and 99th-percentile displacement, largest relative travel-time and frequency-ratio difference, mean steps and right-hand-side evaluations, largest null drift per column; fails_when=a quantile index, a relative difference, a mean's divisor or a column is wrong, or critical pixels leak into the judged numbers; why_new=the existing test checks only pixel counts, flips and the largest displacement, and validation_page prints these numbers without checking them; seam=none; no_claim=the formatting on the page
    #[test]
    fn statistics_summarise_each_region() {
        // 101 judged sky pixels displaced by 0, 0.001, ..., 0.1 px and two
        // critical ones far off in every measure.
        let g = Geometry {
            width: 103,
            height: 1,
            vertical_fov_deg: 1.0,
            mass: 1.0,
        };
        let sky = TerminationClass::Sky;
        let mut oracle = vec![record(sky, [1.0, 0.0, 0.0], 10.0); 101];
        oracle.extend([
            record(sky, [1.0, 0.0, 0.0], 3.0),
            record(sky, [1.0, 0.0, 0.0], 3.0),
        ]);
        let mut gpu: Vec<PixelRecord> = oracle
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let px = if i < 101 { i as f64 * 1e-3 } else { 2.0 };
                PixelRecord {
                    steps: 20,
                    rhs_evaluations: 120,
                    ..turned(o, &g, i, px)
                }
            })
            .collect();
        gpu[10].travel_time = 100.0 * (1.0 + 1e-6);
        gpu[20].frequency_ratio = 1.0 - 2e-6;
        gpu[30].max_null_drift = 1e-5;
        oracle[40].max_null_drift = 1e-7;
        gpu[101].travel_time = 150.0;
        gpu[102].frequency_ratio = 1.25;
        let (c, _) = compare_records(&g, &oracle, &gpu);
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1e-3);

        let j = &c.judged;
        assert_eq!((j.pixels, j.sky, j.class_flips), (101, 101, 0));
        assert!(close(j.displacement_max_px, 0.1), "{j:?}");
        assert!(close(j.displacement_p99_px, 0.099), "{j:?}");
        assert!(close(j.displacement_median_px, 0.05), "{j:?}");
        assert!(close(j.travel_time_max_rel, 1e-6), "{j:?}");
        assert!(close(j.frequency_ratio_max_rel, 2e-6), "{j:?}");

        let k = &c.critical;
        assert_eq!((k.pixels, k.sky), (2, 2));
        assert!(close(k.displacement_max_px, 2.0), "{k:?}");
        assert!(close(k.travel_time_max_rel, 0.5), "{k:?}");
        assert!(close(k.frequency_ratio_max_rel, 0.25), "{k:?}");

        assert_eq!((c.oracle_mean_steps, c.gpu_mean_steps), (10.0, 20.0));
        assert_eq!((c.oracle_mean_rhs, c.gpu_mean_rhs), (60.0, 120.0));
        assert_eq!(
            (c.oracle_max_null_drift, c.gpu_max_null_drift),
            (1e-7, 1e-5)
        );
    }

    // Value: protects=the pixel unit of the displacement (ship review D9 B, tightened in cycle 3, exact since the second /ship review): the smallest turn to a ray one pixel away, the outward radial step, ≈ δ/(1 + a² + b²) and atan(δ) at the centre; fails_when=the unit goes back to fov/height or to the solid-angle mean (a radial 0.6 real px passed at a corner), or a or b is off by half a pixel; why_new=cycle-2 and cycle-3 red team; seam=none; no_claim=lensing magnification between the sky and the image
    #[test]
    fn pixel_angles_are_the_smallest_step_between_neighbouring_rays() {
        let g = Geometry {
            width: 320,
            height: 180,
            vertical_fov_deg: 60.0,
            mass: 0.0,
        };
        let delta = 2.0 * 30f64.to_radians().tan() / 180.0;
        let ray = |a: f64, b: f64| {
            let n = (1.0 + a * a + b * b).sqrt();
            [a / n, b / n, 1.0 / n]
        };
        // Independently: the angle between the pixel's ray and the rays one
        // pixel away, outwards along the line from the image centre (the
        // smallest), inwards and across it.
        for (px, py) in [(0, 0), (319, 179), (40, 150), (300, 20)] {
            let a = (f64::from(px) + 0.5 - 160.0) * delta;
            let b = (90.0 - f64::from(py) - 0.5) * delta;
            let r = (a * a + b * b).sqrt();
            let (ua, ub) = (a / r, b / r);
            let here = ray(a, b);
            let outwards = angle_between(&here, &ray(a + delta * ua, b + delta * ub));
            let inwards = angle_between(&here, &ray(a - delta * ua, b - delta * ub));
            let across = angle_between(&here, &ray(a - delta * ub, b + delta * ua));
            let angle = g.pixel_angle(px, py);
            assert!(
                (angle - outwards).abs() < 1e-9 * angle,
                "({px}, {py}): {angle} vs {outwards}"
            );
            assert!(inwards > outwards && across > outwards, "({px}, {py})");
            // D9's small-pixel form, to r δ / (1 + r²): 0.3 % at the corners
            // of these 320×180 pixels, less for smaller ones.
            assert!((angle - delta / (1.0 + r * r)).abs() < 1e-2 * angle);
        }
        // The centre of an odd-sized image is atan(δ), δ to 10⁻⁵; a corner
        // pixel of a 60° 16:9 frame about 0.42 of it.
        let odd = Geometry {
            width: 321,
            height: 181,
            ..g
        };
        let centre = 2.0 * 30f64.to_radians().tan() / 181.0;
        assert!((odd.pixel_angle(160, 90) - centre.atan()).abs() < 1e-15);
        let ratio = g.pixel_angle(0, 0) / g.pixel_angle(160, 90);
        assert!((0.40..0.44).contains(&ratio), "{ratio}");
    }

    // Value: protects=frames whose pixels are not small (a wide field of view over few pixels) still measure displacement in real pixels: every pixel angle stays below π, so opposite sky directions read as more than half a pixel and fail, and the turn to the next pixel outwards reads a whole pixel; fails_when=the pixel angle goes back to the small-pixel form δ/(1 + a² + b²), which reached 12.7 rad at the centre of a 179.9° 321×181 frame and let any direction pass, or to the centred segment, under which the next pixel read 0.378 px there; why_new=Codex adversarial review; seam=none; no_claim=that such frames are useful pictures
    #[test]
    fn large_pixels_keep_opposite_directions_over_the_line() {
        for g in [
            Geometry {
                width: 321,
                height: 181,
                vertical_fov_deg: 179.9,
                mass: 0.0,
            },
            Geometry {
                width: 2,
                height: 2,
                vertical_fov_deg: 120.0,
                mass: 0.0,
            },
        ] {
            // (160, 89) of the 179.9° frame: its next pixel read 0.378 px
            // under the centred segment.
            for (px, py) in [
                (0, 0),
                (g.width / 2, g.height / 2),
                (g.width / 2, g.height / 2 - 1),
                (g.width - 1, 0),
            ] {
                let angle = g.pixel_angle(px, py);
                assert!(
                    angle > 0.0 && angle < std::f64::consts::PI,
                    "{g:?} ({px}, {py}): {angle}"
                );
                assert!(
                    std::f64::consts::PI / angle > ACCEPTANCE_LINE_PX,
                    "{g:?} ({px}, {py}): opposite directions read {} px",
                    std::f64::consts::PI / angle
                );
            }
        }
    }

    // Value: protects=failure classes are never agreement (two columns failing alike fail acceptance) and never a moved edge, and an edge counts as moved only where a neighbour keeps the GPU's class in both columns; fails_when=a shared MAX_STEPS reads as Agree, a flip to a failure class or a swap across an edge is excused; why_new=cycle-3 red team (an image failing everywhere in both columns was accepted; a two-pixel swap passed); seam=none; no_claim=real renders
    #[test]
    fn failures_and_swaps_are_never_agreement() {
        let g = Geometry {
            width: 5,
            height: 1,
            vertical_fov_deg: 1.0,
            mass: 1.0,
        };
        let failed = record(TerminationClass::MaxSteps, [0.0; 3], 10.0);
        // Failing alike everywhere.
        let all = vec![failed.clone(); 5];
        let (c, outcomes) = compare_records(&g, &all, &all);
        assert!(
            outcomes
                .iter()
                .all(|o| o.kind == Outcome::Failed && o.judged())
        );
        assert_eq!(c.failed, 5);
        assert!(!c.accepted());

        // A GPU failure class next to an oracle failure of the same class is
        // not a moved edge.
        let captured = record(TerminationClass::Captured, [0.0; 3], 1.9);
        let oracle = [
            captured.clone(),
            failed.clone(),
            captured.clone(),
            captured.clone(),
            captured.clone(),
        ];
        let mut gpu = oracle.clone();
        gpu[0] = failed.clone();
        let (c, _) = compare_records(&g, &oracle, &gpu);
        assert_eq!((c.flips.edge_moved, c.flips.judged, c.failed), (0, 1, 1));

        // Two pixels swapping classes across an edge: neither edge moved.
        let sky = record(TerminationClass::Sky, [1.0, 0.0, 0.0], 10.0);
        let oracle = [
            captured.clone(),
            captured.clone(),
            captured.clone(),
            sky.clone(),
            sky.clone(),
        ];
        let mut gpu = oracle.clone();
        gpu.swap(2, 3);
        let (c, _) = compare_records(&g, &oracle, &gpu);
        assert_eq!((c.flips.edge_moved, c.flips.judged), (0, 2));
        assert!(!c.accepted());
    }

    // Value: protects=a warp bubble's TRAPPED rays are a settled class: alike in both columns they agree, and a flip to TRAPPED beside them is a moved edge, not a failure; fails_when=settled() drops TRAPPED: every trapped pixel then fails in both columns and no bubble comparison can be accepted; why_new=TRAPPED is new (T21) and no test reached settled() with it; seam=none; no_claim=real bubble renders (the ladder has not run on bubbles yet)
    #[test]
    fn trapped_rays_are_settled_like_captured_ones() {
        // A flat slice: no photon sphere, no critical mask.
        let g = Geometry {
            width: 5,
            height: 1,
            vertical_fov_deg: 1.0,
            mass: 0.0,
        };
        let sky = record(TerminationClass::Sky, [1.0, 0.0, 0.0], 50.0);
        let trapped = record(TerminationClass::Trapped, [0.0; 3], 5.0);
        let oracle = [
            sky.clone(),
            sky.clone(),
            trapped.clone(),
            trapped.clone(),
            trapped.clone(),
        ];
        // The bubble's shadow a pixel wider on the GPU.
        let mut gpu = oracle.clone();
        gpu[1] = trapped.clone();
        let (c, outcomes) = compare_records(&g, &oracle, &gpu);
        for o in &outcomes[2..] {
            assert_eq!(o.kind, Outcome::Agree, "{o:?}");
        }
        assert!(outcomes[1].edge_moved && !outcomes[1].judged());
        assert_eq!((c.failed, c.flips.edge_moved, c.flips.judged), (0, 1, 0));
        assert!(c.accepted());
    }

    // Value: protects=settled() for every class: the scene's ends (SKY, FAR_SKY, CAPTURED, HULL, GROUND, TRAPPED) settle, the integration's failures, an unfinished ray and a cancelled one do not, so the same class in both columns agrees for the first and counts failed for the rest; fails_when=a class moves between the lists (GROUND unsettled fails every desert pixel, ACTIVE settled lets an unfinished render pass); why_new=state-matrix review: no test reached settled() with GROUND, OUT_OF_DOMAIN, INVALID_METRIC, ACTIVE or CANCELLED; seam=none; no_claim=which classes each column can produce
    #[test]
    fn only_the_scenes_ends_are_settled() {
        use TerminationClass::*;
        let g = Geometry {
            width: 1,
            height: 1,
            vertical_fov_deg: 1.0,
            mass: 0.0,
        };
        for class in TerminationClass::ALL {
            let ends = matches!(
                class,
                Sky | FarSky | Captured | Hull | Ground | Trapped | Disk
            );
            assert_eq!(settled(class), ends, "{class:?}");
            let mut r = record(class, [1.0, 0.0, 0.0], 5.0);
            if class == Disk {
                r.disk_crossing_radius = Some(8.0);
            }
            let (c, outcomes) =
                compare_records(&g, std::slice::from_ref(&r), std::slice::from_ref(&r));
            let expected = match class {
                Sky | FarSky | Disk => Outcome::Sky(0.0),
                _ if ends => Outcome::Agree,
                _ => Outcome::Failed,
            };
            assert_eq!(outcomes[0].kind, expected, "{class:?}");
            assert_eq!(c.failed, usize::from(!ends), "{class:?}");
        }
    }

    // Value: protects=the WGSL class_failed, which picks the diagnostics texel and flag colour a desert pixel keeps, names exactly the classes settled() calls failures, ACTIVE and CANCELLED aside (no finished still holds them); fails_when=a class joins one list and not the other (TRAPPED in class_failed would flag every trapped desert pixel, a new failure class missing from it would hide one); why_new=review: the two hand-kept lists had no tie; seam=render::shader::INTEGRATOR_WGSL's source text; no_claim=how the shader uses the list
    #[test]
    fn the_shaders_failure_list_is_what_settled_leaves() {
        let source = render::shader::INTEGRATOR_WGSL;
        let start = source.find("fn class_failed(").expect("class_failed");
        let body = &source[start..start + source[start..].find('}').expect("its body")];
        let named: std::collections::BTreeSet<&str> = body
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|w| w.starts_with("CLASS_"))
            .collect();
        let failures: Vec<String> = TerminationClass::ALL
            .into_iter()
            .filter(|&c| {
                !settled(c) && c != TerminationClass::Active && c != TerminationClass::Cancelled
            })
            .map(|c| {
                format!(
                    "CLASS_{}",
                    serde_json::to_value(c).unwrap().as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(
            named,
            failures.iter().map(String::as_str).collect(),
            "class_failed in integrator.wgsl"
        );
    }

    #[test]
    fn tiny_angles_are_resolved() {
        let a = [1.0, 0.0, 0.0];
        let e = 1e-9;
        let b = [(1.0f64 - e * e).sqrt(), e, 0.0];
        assert!((angle_between(&a, &b) - 1e-9).abs() < 1e-18);
    }

    // Value: protects=a non-finite exit direction or observable fails acceptance whatever the sign of its NaN; fails_when=NaN displacements or relative differences drop out of the maxima (total_cmp sorts a negative NaN first); why_new=no test fed non-finite records; seam=none; no_claim=how a NaN reaches a record
    #[test]
    fn a_nan_displacement_fails_acceptance_whatever_its_sign() {
        let g = Geometry {
            width: 2,
            height: 1,
            vertical_fov_deg: 1.0,
            mass: 0.0,
        };
        let ok = record(TerminationClass::Sky, [1.0, 0.0, 0.0], 10.0);
        for nan in [f64::NAN, -f64::NAN] {
            let bad = PixelRecord {
                exit_direction: [nan, 0.0, 0.0],
                travel_time: nan,
                ..ok.clone()
            };
            let records_o = [ok.clone(), ok.clone()];
            let records_g = [ok.clone(), bad];
            let rgba = [0u8; 8];
            let (c, outcomes) = compare(
                &g,
                Column {
                    records: &records_o,
                    rgba: &rgba,
                },
                Column {
                    records: &records_g,
                    rgba: &rgba,
                },
            );
            assert!(
                !c.accepted(),
                "NaN negative = {}: {:?}",
                nan.is_sign_negative(),
                c.judged
            );
            assert_eq!(c.judged.displacement_max_px, f64::INFINITY);
            assert_eq!(c.judged.travel_time_max_rel, f64::INFINITY);
            // The error atlas's law reads the angle: NaN must not slip past it.
            assert_eq!(c.judged.angle_max_rad, f64::INFINITY);
            assert_eq!(outcomes[1].kind, Outcome::Sky(f64::INFINITY));
        }
    }

    // Value: protects=D17's class-stability rule: a GPU class change between frames fails only where the oracle's class does not change too, and a change the GPU misses is reported, not judged here; fails_when=unmatched counts every GPU change, ignores the oracle, or compares non-consecutive frames; why_new=the third part of D17 had no implementation (stills have one frame); seam=none; no_claim=real renders (the atlas test runs a camera pan on the GPU)
    #[test]
    fn stability_judges_only_gpu_changes_the_oracle_does_not_make() {
        let (sky, cap) = (TerminationClass::Sky, TerminationClass::Captured);
        let r = |c| record(c, [1.0, 0.0, 0.0], 10.0);
        // Pixel 0: the edge moves across it in both columns between frames
        // 0 and 1. Pixel 1: the GPU flickers in frame 1 only (two unmatched
        // changes). Pixel 2: the oracle changes, the GPU does not (missed).
        // Pixel 3: steady.
        let o0 = [r(sky), r(sky), r(sky), r(cap)];
        let g0 = [r(sky), r(sky), r(sky), r(cap)];
        let o1 = [r(cap), r(sky), r(cap), r(cap)];
        let g1 = [r(cap), r(cap), r(sky), r(cap)];
        let o2 = [r(cap), r(sky), r(cap), r(cap)];
        let g2 = [r(cap), r(sky), r(sky), r(cap)];
        let columns = [(o0, g0), (o1, g1), (o2, g2)];
        let frames: Vec<Frame> = columns
            .iter()
            .map(|(oracle, gpu)| Frame { oracle, gpu })
            .collect();
        let (s, per_pixel) = stability(&frames);
        assert_eq!(
            s,
            Stability {
                frames: 3,
                pixels: 4,
                oracle_changes: 2,
                gpu_changes: 3,
                unmatched: 2,
                missed: 1,
            }
        );
        assert!(!s.accepted());
        assert_eq!(
            per_pixel,
            [
                PixelStability {
                    oracle_changes: 1,
                    unmatched: 0,
                    missed: 0
                },
                PixelStability {
                    oracle_changes: 0,
                    unmatched: 2,
                    missed: 0
                },
                PixelStability {
                    oracle_changes: 1,
                    unmatched: 0,
                    missed: 1
                },
                PixelStability::default(),
            ]
        );
        // The same edge move without the flicker is stable.
        let (s, _) = stability(&[frames[0], frames[2]]);
        assert_eq!((s.unmatched, s.missed, s.gpu_changes), (0, 1, 1));
        assert!(s.accepted());
        // One frame has no pairs.
        assert_eq!(stability(&frames[..1]).0.oracle_changes, 0);
        // Both columns change, to different classes: the GPU's change is
        // matched (D17 asks only that the oracle changes too); which class
        // each ends in is the frame comparison's class judgement.
        let max_steps = TerminationClass::MaxSteps;
        let (o3, g3) = ([r(sky)], [r(sky)]);
        let (o4, g4) = ([r(cap)], [r(max_steps)]);
        let (s, _) = stability(&[
            Frame {
                oracle: &o3,
                gpu: &g3,
            },
            Frame {
                oracle: &o4,
                gpu: &g4,
            },
        ]);
        assert_eq!(
            (s.oracle_changes, s.gpu_changes, s.unmatched, s.missed),
            (1, 1, 0, 0)
        );
    }

    // Value: protects=the relative-difference heatmaps read only pixels both columns end on the sky, with the same relative() as the statistics (a NaN GPU value counts as infinite); fails_when=a class flip or a captured pixel gets a value, or the difference is taken against the GPU; why_new=new heatmap input; seam=none; no_claim=colours (heatmap tests)
    #[test]
    fn sky_relative_reads_sky_pixels_only() {
        let sky = |t| PixelRecord {
            travel_time: t,
            ..record(TerminationClass::Sky, [1.0, 0.0, 0.0], 10.0)
        };
        let captured = record(TerminationClass::Captured, [0.0; 3], 1.9);
        let oracle = [sky(100.0), sky(100.0), captured.clone(), sky(100.0)];
        let gpu = [sky(100.5), captured.clone(), captured, sky(f64::NAN)];
        let v = sky_relative(&oracle, &gpu, |r| r.travel_time);
        assert!((v[0] - 5e-3).abs() < 1e-15);
        assert!(v[1].is_nan() && v[2].is_nan());
        assert_eq!(v[3], f64::INFINITY);
    }

    #[test]
    fn disk_crossing_radius_and_sky_exit_are_compared_and_gated() {
        let g = Geometry {
            width: 3,
            height: 1,
            vertical_fov_deg: 20.0,
            mass: 1.0,
        };
        let disk_ray = |r_disk: Option<f64>, dir: [f64; 3], min_r: f64| PixelRecord {
            disk_crossing_radius: r_disk,
            ..record(TerminationClass::Disk, dir, min_r)
        };
        // Pixel 0: judged DISK+sky, tiny crossing difference (1e-4 < 1e-3).
        // Pixel 1: judged DISK+captured, tiny crossing difference (2e-4 < 1e-3).
        // Pixel 2: critical DISK+sky, large crossing difference (0.5, not judged).
        let oracle = [
            disk_ray(Some(10.0), [1.0, 0.0, 0.0], 6.0),
            disk_ray(Some(5.0), [0.0; 3], 4.0),
            disk_ray(Some(4.0), [1.0, 0.0, 0.0], 3.1),
        ];
        let gpu_good = [
            disk_ray(Some(10.001), [1.0, 0.0, 0.0], 6.0),
            disk_ray(Some(5.001), [0.0; 3], 4.0),
            disk_ray(Some(6.0), [1.0, 0.0, 0.0], 3.1),
        ];
        let (c, outcomes) = compare_records(&g, &oracle, &gpu_good);
        assert!(c.accepted(), "{c:?}");
        assert_eq!(c.disk_pixels, 3);
        assert_eq!(c.judged.sky, 1);
        assert_eq!(c.critical.sky, 1);
        assert_eq!(outcomes[0].kind, Outcome::Sky(0.0));
        assert_eq!(outcomes[1].kind, Outcome::Agree);
        let jd = c.judged.disk.as_ref().expect("judged disk stats");
        assert_eq!(jd.pixels, 2);
        assert!((jd.crossing_max_rel - 2e-4).abs() < 1e-12);
        let cd = c.critical.disk.as_ref().expect("critical disk stats");
        assert_eq!(cd.pixels, 1);
        assert!((cd.crossing_max_rel - 0.5).abs() < 1e-12);

        // A wrong crossing radius outside the critical mask (8 M vs 12 M) fails acceptance.
        let mut gpu_bad = gpu_good.clone();
        gpu_bad[0].disk_crossing_radius = Some(8.0);
        let mut oracle_12 = oracle.clone();
        oracle_12[0].disk_crossing_radius = Some(12.0);
        let (c_bad, _) = compare_records(&g, &oracle_12, &gpu_bad);
        assert!(!c_bad.accepted());
        assert!((c_bad.judged.disk.unwrap().crossing_max_rel - 1.0 / 3.0).abs() < 1e-12);

        // Missing crossing radius on a DISK pixel counts as infinite and fails acceptance.
        let mut gpu_missing = gpu_good.clone();
        gpu_missing[1].disk_crossing_radius = None;
        let (c_miss, _) = compare_records(&g, &oracle, &gpu_missing);
        assert!(!c_miss.accepted());
        assert!(c_miss.judged.disk.unwrap().crossing_max_rel.is_infinite());

        // DISK+sky vs DISK+captured away from the edge is a judged class flip.
        let mut gpu_flip = gpu_good;
        gpu_flip[0].exit_direction = [0.0; 3];
        let (c_flip, outcomes_flip) = compare_records(&g, &oracle, &gpu_flip);
        assert_eq!(outcomes_flip[0].kind, Outcome::ClassFlip);
        assert_eq!(c_flip.flips.judged, 0, "neighbour pixel 1 is DISK+captured");
        assert_eq!(c_flip.flips.edge_moved, 1);
    }
}
