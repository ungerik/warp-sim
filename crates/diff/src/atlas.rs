//! The error atlas: where and how the f32 GPU column departs from the f64
//! oracle, one row per kind of stress, each tagged with the milestone that
//! first populates it.
//!
//! ```text
//!  row                          milestone  stress                       verdict from
//!  photon ring                      1      r_min → 3M: error ∝ 1/(b−b_c) the law θ ≤ K·tol + F
//!  image size and tolerance         1      smaller pixels               the line, per size
//!  long weak-deflection paths       1      far cameras, narrow views    the line, r_min ≥ 10 M
//!  frame stability                  1      sub-pixel camera motion      D17 class stability
//!  sky radius                       1      r_sky = 10³, 10⁴, 10⁵ M      residual < 10⁻⁷ (D16)
//!  warp-wall gradients, caustics    4      (not yet populated)
//! ```
//!
//! The rows are measured by `tests/validation_page.rs` on a GPU and shown in
//! `docs/validation.md` ("The error atlas"). The measurement helpers here
//! ([`bin_by_closest_approach`], [`weak_field`]) are pure functions of the
//! two columns' records, so they are tested without a GPU.

use oracle::PixelRecord;
use render::MIN_TOLERANCE;
use serde::{Deserialize, Serialize};

use crate::acceptance::{
    self, ACCEPTANCE_LINE_PX, EPSILON_CRIT, Outcome, PixelOutcome, Stability, quantile,
};
use crate::chart::{Chart, Legend, Reference, Series, Style, Vertical};
use crate::evidence::{
    LINK, SceneEvidence, comparison_tables, decade, image_row, law_failure, sci, worst,
};
use crate::tolerance::{self, Choice, ERROR_FLOOR, ERROR_PER_TOLERANCE, MAX_TOLERANCE, edge_error};

/// The tolerances every size of the size row is rendered at (the chosen
/// one is added when it is not among them).
pub const SWEEP_TOLERANCES: [f64; 6] = [MAX_TOLERANCE, 5e-7, 3e-7, 2e-7, 1.5e-7, MIN_TOLERANCE];

/// The tolerances the photon-ring chart shows.
pub const RING_TOLERANCES: [f64; 3] = [MAX_TOLERANCE, 3e-7, MIN_TOLERANCE];

/// Closest-approach bins per decade of d = r_min − 3M.
pub const BINS_PER_DECADE: u32 = 4;
/// The bins span 10^FIRST_DECADE to 10^(FIRST_DECADE + DECADES) M.
pub const FIRST_DECADE: i32 = -3;
pub const DECADES: u32 = 5;

/// Rays whose closest approach stays at or beyond this radius (in M) are
/// the weak-field rays of the long-path row: deflected by less than about
/// half a radian.
pub const WEAK_FIELD_RADIUS: f64 = 10.0;

/// The sky-radius row's gate (decision D16).
pub const SKY_RADIUS_GATE: f64 = 1e-7;

/// The sky radii (in M) the sky-radius row measures (decision D16).
pub const SKY_RADII: [f64; 3] = [1e3, 1e4, 1e5];

/// The bin edges in d = r_min − 3M, in units of M.
pub fn bin_edges() -> Vec<f64> {
    (0..=BINS_PER_DECADE * DECADES)
        .map(|k| 10f64.powf(f64::from(FIRST_DECADE) + f64::from(k) / f64::from(BINS_PER_DECADE)))
        .collect()
}

/// For every closest-approach bin: the rays both columns end on the sky,
/// and the largest angle between their exit directions (radians). Rays
/// outside the bins' span are left out.
pub fn bin_by_closest_approach(
    mass: f64,
    oracle: &[PixelRecord],
    gpu: &[PixelRecord],
) -> Vec<(usize, f64)> {
    assert_eq!(oracle.len(), gpu.len(), "one record per pixel in each");
    let bins = (BINS_PER_DECADE * DECADES) as usize;
    let mut out = vec![(0, 0.0); bins];
    for (o, g) in oracle.iter().zip(gpu) {
        if !o.has_sky_exit() || !g.has_sky_exit() || g.class != o.class {
            continue;
        }
        let d = (o.min_radius - 3.0 * mass) / mass;
        if !(d > 0.0) {
            continue;
        }
        let k = ((d.log10() - f64::from(FIRST_DECADE)) * f64::from(BINS_PER_DECADE)).floor();
        if !(k >= 0.0 && k < bins as f64) {
            continue;
        }
        let bin = &mut out[k as usize];
        bin.0 += 1;
        bin.1 = worst(
            bin.1,
            acceptance::angle_between(&o.exit_direction, &g.exit_direction),
        );
    }
    out
}

/// Statistics of the sky rays whose oracle ray stays at or beyond a radius.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WeakStats {
    pub rays: usize,
    pub displacement_max_px: f64,
    pub displacement_p99_px: f64,
    pub travel_time_max_rel: f64,
    pub frequency_ratio_max_rel: f64,
}

/// [`WeakStats`] of the pixels both columns end on the sky with the
/// oracle's closest approach at or beyond `radius`.
pub fn weak_field(
    outcomes: &[PixelOutcome],
    oracle: &[PixelRecord],
    gpu: &[PixelRecord],
    radius: f64,
) -> WeakStats {
    assert!(outcomes.len() == oracle.len() && oracle.len() == gpu.len());
    let mut s = WeakStats::default();
    let mut displacements = Vec::new();
    for ((outcome, o), g) in outcomes.iter().zip(oracle).zip(gpu) {
        let Outcome::Sky(px) = outcome.kind else {
            continue;
        };
        if !(o.min_radius >= radius) {
            continue;
        }
        displacements.push(px);
        s.travel_time_max_rel = worst(
            s.travel_time_max_rel,
            acceptance::relative(g.travel_time, o.travel_time),
        );
        s.frequency_ratio_max_rel = worst(
            s.frequency_ratio_max_rel,
            acceptance::relative(g.frequency_ratio, o.frequency_ratio),
        );
    }
    displacements.sort_by(f64::total_cmp);
    s.rays = displacements.len();
    s.displacement_max_px = displacements.last().copied().unwrap_or(0.0);
    s.displacement_p99_px = quantile(&displacements, 0.99);
    s
}

/// One closest-approach bin of the photon-ring row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RingBin {
    pub d_lo: f64,
    pub d_hi: f64,
    pub rays: usize,
    /// The largest angular error in the bin at each of
    /// [`PhotonRing::tolerances`].
    pub max_angle_rad: Vec<f64>,
}

/// The photon-ring row: the angular error against the closest approach.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhotonRing {
    /// The scene the bins come from (a size-row scene).
    pub scene: String,
    pub mass: f64,
    pub tolerances: Vec<f64>,
    /// The largest judged (outside the mask) angular error at each
    /// tolerance: the error just outside the mask's edge.
    pub edge_angle_rad: Vec<f64>,
    /// Bins with at least one ray.
    pub bins: Vec<RingBin>,
    /// The shadow's edge seen through a narrow field of view: tiny pixels
    /// where the error is largest.
    pub zoom: SceneEvidence,
}

impl PhotonRing {
    /// Builds the bins from per-tolerance [`bin_by_closest_approach`]
    /// results, dropping empty bins.
    pub fn bins_from(per_tolerance: &[Vec<(usize, f64)>]) -> Vec<RingBin> {
        let edges = bin_edges();
        (0..edges.len() - 1)
            .filter(|&k| per_tolerance.first().is_some_and(|b| b[k].0 > 0))
            .map(|k| RingBin {
                d_lo: edges[k],
                d_hi: edges[k + 1],
                rays: per_tolerance[0][k].0,
                max_angle_rad: per_tolerance.iter().map(|b| b[k].1).collect(),
            })
            .collect()
    }
}

/// One tolerance of one size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepPoint {
    pub tolerance: f64,
    pub displacement_max_px: f64,
    pub displacement_p99_px: f64,
    /// The largest judged angular error (radians).
    pub angle_max_rad: f64,
    /// Judged class flips and rays failed in both columns: they fail
    /// wherever they are, the f32 floor excuses none of them.
    pub judged_flips: usize,
    pub failed: usize,
    pub gpu_mean_rhs: f64,
}

impl SweepPoint {
    /// Whether the point meets the acceptance definition: no judged flip,
    /// no failed ray, every judged displacement under the line.
    pub fn accepted(&self) -> bool {
        self.judged_flips == 0 && self.failed == 0 && self.displacement_max_px < ACCEPTANCE_LINE_PX
    }

    pub fn of(tolerance: f64, c: &acceptance::Comparison) -> Self {
        Self {
            tolerance,
            displacement_max_px: c.judged.displacement_max_px,
            displacement_p99_px: c.judged.displacement_p99_px,
            angle_max_rad: c.judged.angle_max_rad,
            judged_flips: c.flips.judged,
            failed: c.failed,
            gpu_mean_rhs: c.gpu_mean_rhs,
        }
    }
}

/// One image size of the black-hole scene at every sweep tolerance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SizeRow {
    /// The scene file (under `docs/validation/scenes`, without `.json`).
    pub name: String,
    pub revision: String,
    pub geometry: acceptance::Geometry,
    pub choice: Choice,
    /// By decreasing tolerance; the chosen tolerance is among them.
    pub sweep: Vec<SweepPoint>,
}

impl SizeRow {
    /// The sweep point at the chosen tolerance.
    pub fn chosen(&self) -> Option<&SweepPoint> {
        self.sweep
            .iter()
            .find(|p| p.tolerance == self.choice.tolerance)
    }

    /// The sweep point at `tolerance`.
    pub fn at(&self, tolerance: f64) -> Option<&SweepPoint> {
        self.sweep.iter().find(|p| p.tolerance == tolerance)
    }

    /// The centre pixel's angle: where this scene's photon ring sits.
    pub fn centre_pixel_angle(&self) -> f64 {
        let g = &self.geometry;
        g.pixel_angle(g.width / 2, g.height / 2)
    }
}

/// A distant camera's view of the hole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeakFieldRow {
    pub scene: SceneEvidence,
    /// The camera's distance from the hole (M).
    pub distance: f64,
    pub weak: WeakStats,
}

/// A camera panning by a fraction of a pixel per frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StabilityRow {
    /// Every frame's own comparison, in order.
    pub frames: Vec<SceneEvidence>,
    /// The pan per frame, in the centre pixel's angle.
    pub pan_px_per_frame: f64,
    pub stability: Stability,
}

/// The D16 convergence row at one sky radius.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkyRadiusRow {
    pub r_sky: f64,
    pub rays: usize,
    /// Worst relative residual against Darwin with the closed-form tail, on
    /// the swept azimuth (position angles) and on the exit direction.
    pub position_rel: f64,
    pub direction_rel: f64,
}

/// The milestone-1 rows of the error atlas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Atlas {
    pub photon_ring: PhotonRing,
    pub sizes: Vec<SizeRow>,
    pub weak_field: Vec<WeakFieldRow>,
    pub stability: StabilityRow,
    pub sky_radius: Vec<SkyRadiusRow>,
}

fn size_label(g: &acceptance::Geometry) -> String {
    format!("{}×{}", g.width, g.height)
}

impl Atlas {
    /// The largest size up to which every size is accepted at its chosen
    /// tolerance, and the first that is not.
    pub fn line_holds_up_to(&self) -> (Option<&SizeRow>, Option<&SizeRow>) {
        let mut holds = None;
        for row in &self.sizes {
            if row.chosen().is_some_and(SweepPoint::accepted) {
                holds = Some(row);
            } else {
                return (holds, Some(row));
            }
        }
        (holds, None)
    }

    fn summary_block(&self) -> String {
        let ring = &self.photon_ring;
        let at = |i: usize| ring.edge_angle_rad.get(i).copied().unwrap_or(f64::NAN);
        let (holds, fails) = self.line_holds_up_to();
        let law_holds = self.law_violations().is_empty();
        let mut b = String::from(
            "| Row | Milestone | What it stresses | Measured | Verdict |\n|---|:---:|---|---|---|\n",
        );
        b += &format!(
            "| [The photon ring](#the-photon-ring) | 1 | rays passing close to the photon sphere, where an error grows as 1/(b − b_c) | error just outside the mask: {} rad at tolerance {}, {} rad at {}; a {}° view of the shadow's edge: {} px | {} |\n",
            sci(at(0)),
            sci(ring.tolerances.first().copied().unwrap_or(f64::NAN)),
            sci(at(ring.tolerances.len().saturating_sub(1))),
            sci(ring.tolerances.last().copied().unwrap_or(f64::NAN)),
            ring.zoom.geometry.vertical_fov_deg,
            sci(ring.zoom.comparison.judged.displacement_max_px),
            match (law_holds, ring.zoom.comparison.accepted()) {
                (true, false) => {
                    "the law bounds every judged measurement; the zoomed view reaches the f32 floor"
                }
                (true, true) => {
                    "the law bounds every judged measurement; the zoomed view meets the line"
                }
                (false, _) => "**the law fails**: see below",
            }
        );
        b += &format!(
            "| [Image size and tolerance](#image-size-and-tolerance) | 1 | smaller pixels at larger sizes | largest judged displacement at the chosen tolerance: {} | {} |\n",
            self.sizes
                .iter()
                .map(|r| format!(
                    "{} px at {}",
                    sci(r.chosen().map_or(f64::NAN, |p| p.displacement_max_px)),
                    size_label(&r.geometry)
                ))
                .collect::<Vec<_>>()
                .join(", "),
            match (holds, fails) {
                (Some(h), Some(f)) => format!(
                    "the line holds up to {}; {} reaches the f32 floor",
                    size_label(&h.geometry),
                    size_label(&f.geometry)
                ),
                (Some(_), None) => "the line holds at every size".to_owned(),
                (None, _) => "**the line fails at the smallest size**".to_owned(),
            }
        );
        let weak_ok = self
            .weak_field
            .iter()
            .all(|w| w.weak.displacement_max_px < ACCEPTANCE_LINE_PX);
        let distances: Vec<String> = self
            .weak_field
            .iter()
            .map(|w| w.distance.to_string())
            .collect();
        let distance_list = match distances.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [init @ .., last] => format!("{} and {last}", init.join(", ")),
        };
        b += &format!(
            "| [Long weak-deflection paths](#long-weak-deflection-paths) | 1 | cameras {distance_list} M away with narrow fields of view | rays that stay beyond {WEAK_FIELD_RADIUS} M: largest displacement {} | {} |\n",
            self.weak_field
                .iter()
                .map(|w| format!("{} px", sci(w.weak.displacement_max_px)))
                .collect::<Vec<_>>()
                .join(", "),
            if weak_ok {
                "below the line"
            } else {
                "**misses the line**"
            }
        );
        let s = &self.stability;
        b += &format!(
            "| [Frame stability](#frame-stability) | 1 | a camera panning {} px per frame | GPU class changes the oracle does not make: {} of {} | {} |\n",
            s.pan_px_per_frame,
            s.stability.unmatched,
            s.stability.gpu_changes,
            if s.stability.accepted() {
                "stable"
            } else {
                "**flickers**"
            }
        );
        let sky_worst = self
            .sky_radius
            .iter()
            .fold(0.0, |m, r| worst(worst(m, r.position_rel), r.direction_rel));
        b += &format!(
            "| [Sky radius](#sky-radius) | 1 | the sky sphere at {} M (oracle) | residual against Darwin with the tail beyond the sky: worst {} | {} |\n",
            self.sky_radius
                .iter()
                .map(|r| decade(r.r_sky))
                .collect::<Vec<_>>()
                .join(", "),
            sci(sky_worst),
            if sky_worst < SKY_RADIUS_GATE {
                format!("below {}", sci(SKY_RADIUS_GATE))
            } else {
                format!("**not below {}**", sci(SKY_RADIUS_GATE))
            }
        );
        b += "| Warp-wall gradients | 4 | steep metric gradients at an Alcubierre bubble's wall | not yet populated | |\n";
        b += "| Caustics | 4 | rays focused into caustics behind a lens | not yet populated | |\n";
        b
    }

    fn photon_ring_block(&self, cpu_threads: usize) -> String {
        let ring = &self.photon_ring;
        let scene = self
            .sizes
            .iter()
            .find(|r| r.name == ring.scene)
            .map_or_else(|| ring.scene.clone(), |r| size_label(&r.geometry));
        let mut b = format!(
            "| Black-hole scene at {scene} | {} |\n|---|{}\n",
            ring.tolerances
                .iter()
                .map(|t| format!("tolerance {}", sci(*t)))
                .collect::<Vec<_>>()
                .join(" | "),
            "---|".repeat(ring.tolerances.len())
        );
        b += &format!(
            "| Largest error just outside the mask (r_min ≥ {} M) | {} |\n",
            sci(3.0 * (1.0 + EPSILON_CRIT)),
            ring.edge_angle_rad
                .iter()
                .map(|a| format!("{} rad", sci(*a)))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        b += &format!(
            "| The law there, K · tol + F | {} |\n",
            ring.tolerances
                .iter()
                .map(|t| format!("{} rad", sci(edge_error(*t))))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        if let Some(nearest) = ring.bins.first() {
            b += &format!(
                "| Largest error nearest the photon sphere ({} M < r_min − 3M < {} M, {} rays, inside the mask) | {} |\n",
                sci(nearest.d_lo),
                sci(nearest.d_hi),
                nearest.rays,
                nearest
                    .max_angle_rad
                    .iter()
                    .map(|a| format!("{} rad", sci(*a)))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
        }
        b += &format!(
            "\nThe law θ ≈ (A · tol + B) · M / (b − b_c) with A = {} rad and B = {} rad ([`tolerance.rs`](../crates/diff/src/tolerance.rs)); at the mask's edge, where M / (b − b_c) = {}, that is K = {} rad per unit of tolerance and F = {} rad.\n\n",
            sci(ERROR_PER_TOLERANCE),
            sci(ERROR_FLOOR),
            sci(tolerance::edge_sensitivity()),
            sci(tolerance::edge_error_per_tolerance()),
            sci(tolerance::edge_error_floor())
        );
        let z = &ring.zoom;
        let choice = tolerance::choose(&z.geometry);
        b += &format!(
            "**The shadow's edge through a {}° field of view** ({}, smallest pixel angle {} rad: the law predicts up to {} px at the smallest tolerance).\n\n",
            z.geometry.vertical_fov_deg,
            size_label(&z.geometry),
            sci(choice.pixel_angle),
            sci(choice.predicted_px)
        );
        b += &image_row(z);
        b += "\n";
        b += &comparison_tables(z, cpu_threads);
        b
    }

    fn sizes_block(&self) -> String {
        let mut b = format!(
            "| Image | Smallest pixel angle | Tolerance chosen | Predicted at the corners | Largest judged displacement: at {} / chosen | 99th percentile, chosen | Accepted | Scene file |\n|---|---:|---:|---:|---:|---:|:---:|---|\n",
            sci(MAX_TOLERANCE)
        );
        for r in &self.sizes {
            let chosen = r.chosen();
            b += &format!(
                "| {} | {} rad | {} | {} px | {} / {} px | {} px | {} | [`{}.json`]({LINK}/scenes/{}.json) |\n",
                size_label(&r.geometry),
                sci(r.choice.pixel_angle),
                sci(r.choice.tolerance),
                sci(r.choice.predicted_px),
                sci(r
                    .at(MAX_TOLERANCE)
                    .map_or(f64::NAN, |p| p.displacement_max_px)),
                sci(chosen.map_or(f64::NAN, |p| p.displacement_max_px)),
                sci(chosen.map_or(f64::NAN, |p| p.displacement_p99_px)),
                match chosen {
                    Some(p) if p.accepted() => "yes",
                    _ => "no",
                },
                r.name,
                r.name
            );
        }
        match self.line_holds_up_to() {
            (Some(h), Some(f)) => {
                b += &format!(
                    "\nWith the tolerance it chooses, the GPU column meets the line up to {} for this scene. At {} even the smallest tolerance leaves {} px: the f32 floor.\n",
                    size_label(&h.geometry),
                    size_label(&f.geometry),
                    sci(f.chosen().map_or(f64::NAN, |p| p.displacement_max_px))
                );
            }
            (Some(_), None) => {
                b += "\nWith the tolerance it chooses, the GPU column meets the line at every size of the row.\n";
            }
            (None, _) => {}
        }
        b
    }

    fn weak_field_block(&self) -> String {
        let mut b = format!(
            "| Camera | Field of view | Smallest pixel angle | GPU step tolerance | Rays beyond {WEAK_FIELD_RADIUS} M: count / largest / 99th percentile displacement | Travel time beyond {WEAK_FIELD_RADIUS} M: largest relative difference | Whole image: largest judged displacement | Scene file |\n|---|---:|---:|---:|---:|---:|---:|---|\n"
        );
        for w in &self.weak_field {
            let s = &w.scene;
            b += &format!(
                "| {} M from the hole | {}° | {} rad | {} | {} / {} / {} px | {} | {} px | {} |\n",
                w.distance,
                s.geometry.vertical_fov_deg,
                sci(s.geometry.smallest_pixel_angle()),
                sci(s.gpu_tolerance),
                w.weak.rays,
                sci(w.weak.displacement_max_px),
                sci(w.weak.displacement_p99_px),
                sci(w.weak.travel_time_max_rel),
                sci(s.comparison.judged.displacement_max_px),
                s.citation()
            );
        }
        if let Some(last) = self.weak_field.last() {
            b += &format!(
                "\n**The view from {} M** ({}° field of view):\n\n",
                last.distance, last.scene.geometry.vertical_fov_deg
            );
            b += &image_row(&last.scene);
            b += "\n";
        }
        b
    }

    fn stability_block(&self) -> String {
        let s = &self.stability;
        let first = s.frames.first();
        let worst_px = s.frames.iter().fold(0.0, |m, f| {
            worst(m, f.comparison.judged.displacement_max_px)
        });
        let all_accepted = s.frames.iter().all(|f| f.comparison.accepted());
        let mut b = String::from(
            "| Frames | Pan per frame | Class changes between frames: oracle / GPU | GPU changes the oracle did not make (judged) | Oracle changes the GPU did not make | Every frame accepted (largest judged displacement) |\n|---:|---:|---:|---:|---:|---|\n",
        );
        b += &format!(
            "| {} | {} px | {} / {} | {} | {} | {} ({} px) |\n\n",
            s.stability.frames,
            s.pan_px_per_frame,
            s.stability.oracle_changes,
            s.stability.gpu_changes,
            s.stability.unmatched,
            s.stability.missed,
            if all_accepted { "yes" } else { "no" },
            sci(worst_px)
        );
        b += &format!(
            "![Class changes over the pan]({LINK}/images/pan-stability.png)\n\nScene files: {}, …, {} (GPU step tolerance {}).\n",
            first.map_or(String::new(), SceneEvidence::citation),
            s.frames
                .last()
                .map_or(String::new(), SceneEvidence::citation),
            sci(first.map_or(f64::NAN, |f| f.gpu_tolerance))
        );
        b
    }

    fn sky_radius_block(&self) -> String {
        let mut b = String::from(
            "| Sky radius | Rays | Residual: position angles | Residual: exit directions | Gate |\n|---:|---:|---:|---:|---:|\n",
        );
        for r in &self.sky_radius {
            b += &format!(
                "| {} M | {} | {} | {} | {} |\n",
                decade(r.r_sky),
                r.rays,
                sci(r.position_rel),
                sci(r.direction_rel),
                sci(SKY_RADIUS_GATE)
            );
        }
        b
    }

    /// The atlas's generated blocks, by name.
    pub fn blocks(&self, cpu_threads: usize) -> Vec<(String, String)> {
        vec![
            ("atlas-summary".into(), self.summary_block()),
            (
                "atlas-photon-ring".into(),
                self.photon_ring_block(cpu_threads),
            ),
            ("atlas-sizes".into(), self.sizes_block()),
            ("atlas-weak-field".into(), self.weak_field_block()),
            ("atlas-stability".into(), self.stability_block()),
            ("atlas-sky-radius".into(), self.sky_radius_block()),
        ]
    }

    /// The photon-ring chart: the angular error against the closest
    /// approach at each tolerance, the law beside it, the mask's edge.
    pub fn photon_ring_chart(&self) -> Chart {
        const COLOURS: [&str; 3] = ["#d62728", "#ff7f0e", "#1f77b4"];
        let ring = &self.photon_ring;
        let mut series = Vec::new();
        for (i, tol) in ring.tolerances.iter().enumerate() {
            series.push(Series {
                label: format!("measured, tolerance {}", sci(*tol)),
                colour: COLOURS[i % COLOURS.len()],
                style: Style::Markers,
                points: ring
                    .bins
                    .iter()
                    .map(|b| ((b.d_lo * b.d_hi).sqrt(), b.max_angle_rad[i]))
                    .collect(),
            });
        }
        for (i, tol) in ring.tolerances.iter().enumerate() {
            if i != 0 && i + 1 != ring.tolerances.len() {
                continue;
            }
            series.push(Series {
                label: format!("law, tolerance {}", sci(*tol)),
                colour: COLOURS[i % COLOURS.len()],
                style: Style::Dashed,
                points: (0..=60)
                    .map(|k| {
                        let d = 10f64.powf(
                            f64::from(FIRST_DECADE) + f64::from(DECADES) * f64::from(k) / 60.0,
                        );
                        (
                            d,
                            tolerance::predicted_error(
                                *tol,
                                3.0 * ring.mass + d * ring.mass,
                                ring.mass,
                            ),
                        )
                    })
                    .collect(),
            });
        }
        Chart {
            title: "GPU − oracle exit-direction error against closest approach".into(),
            x_label: "closest approach above the photon sphere, r_min − 3M (M)".into(),
            y_label: "largest angular error (rad)".into(),
            series,
            references: vec![],
            verticals: vec![Vertical {
                label: "mask edge".into(),
                colour: "#555555",
                x: 3.0 * EPSILON_CRIT,
            }],
            legend: Legend::TopRight,
        }
    }

    /// The tolerance chart: the largest judged angular error against the
    /// tolerance per image size, the law, and each size's half pixel.
    pub fn tolerance_chart(&self) -> Chart {
        const COLOURS: [&str; 4] = ["#2ca02c", "#1f77b4", "#ff7f0e", "#d62728"];
        let mut series: Vec<Series> = self
            .sizes
            .iter()
            .enumerate()
            .map(|(i, r)| Series {
                label: format!("{}, half a pixel dashed", size_label(&r.geometry)),
                colour: COLOURS[i % COLOURS.len()],
                style: Style::Markers,
                points: r
                    .sweep
                    .iter()
                    .map(|p| (p.tolerance, p.angle_max_rad))
                    .collect(),
            })
            .collect();
        series.push(Series {
            label: "law K · tol + F".into(),
            colour: "#000000",
            style: Style::Dashed,
            points: (0..=20)
                .map(|k| {
                    let t =
                        MIN_TOLERANCE * (MAX_TOLERANCE / MIN_TOLERANCE).powf(f64::from(k) / 20.0);
                    (t, edge_error(t))
                })
                .collect(),
        });
        Chart {
            title: "Largest judged angular error against the GPU's tolerance".into(),
            x_label: "GPU step tolerance (rtol = atol)".into(),
            y_label: "largest judged angular error (rad)".into(),
            series,
            references: self
                .sizes
                .iter()
                .enumerate()
                .map(|(i, r)| Reference {
                    label: String::new(),
                    colour: COLOURS[i % COLOURS.len()],
                    y: ACCEPTANCE_LINE_PX * r.centre_pixel_angle(),
                })
                .collect(),
            verticals: vec![],
            legend: Legend::TopLeft,
        }
    }

    /// The atlas's charts, as (file name under `docs/validation/images`, SVG).
    pub fn charts(&self) -> Vec<(String, String)> {
        vec![
            (
                "atlas-photon-ring.svg".to_owned(),
                crate::chart::render(&self.photon_ring_chart()),
            ),
            (
                "atlas-tolerance.svg".to_owned(),
                crate::chart::render(&self.tolerance_chart()),
            ),
        ]
    }

    /// Every scene file the atlas rendered: (name, revision).
    pub fn scene_revisions(&self) -> Vec<(String, String)> {
        let scenes = std::iter::once(&self.photon_ring.zoom)
            .chain(self.weak_field.iter().map(|w| &w.scene))
            .chain(&self.stability.frames)
            .map(|s| (s.name.clone(), s.revision.clone()));
        scenes
            .chain(
                self.sizes
                    .iter()
                    .map(|r| (r.name.clone(), r.revision.clone())),
            )
            .collect()
    }

    /// Every curved-space measurement whose largest judged angular error
    /// exceeds the law K · tol + F: (what, tolerance, measured).
    pub fn law_violations(&self) -> Vec<(String, f64, f64)> {
        let mut points: Vec<(String, f64, f64)> = Vec::new();
        let mut scene = |s: &SceneEvidence| {
            if let Some((tolerance, angle)) = s.law_point() {
                points.push((s.name.clone(), tolerance, angle));
            }
        };
        scene(&self.photon_ring.zoom);
        self.weak_field.iter().for_each(|w| scene(&w.scene));
        self.stability.frames.iter().for_each(&mut scene);
        // The photon-ring chart's markers outside the mask, and its edge
        // errors: judged rays, under the same bound.
        let ring = &self.photon_ring;
        // The bands are in units of M (d = (r_min − 3M)/M), like the cutoff.
        let outside = EPSILON_CRIT * 3.0;
        for (i, &tol) in ring.tolerances.iter().enumerate() {
            if let Some(&angle) = ring.edge_angle_rad.get(i) {
                points.push((format!("{} edge at {tol:e}", ring.scene), tol, angle));
            }
            for bin in ring.bins.iter().filter(|b| b.d_lo >= outside) {
                if let Some(&angle) = bin.max_angle_rad.get(i) {
                    points.push((
                        format!(
                            "{} photon-ring band {}–{} M at {tol:e}",
                            ring.scene,
                            sci(bin.d_lo),
                            sci(bin.d_hi)
                        ),
                        tol,
                        angle,
                    ));
                }
            }
        }
        for r in &self.sizes {
            for p in &r.sweep {
                points.push((
                    format!("{} at {:e}", r.name, p.tolerance),
                    p.tolerance,
                    p.angle_max_rad,
                ));
            }
        }
        points
            .into_iter()
            .filter(|(_, tol, angle)| !(*angle <= edge_error(*tol)))
            .collect()
    }

    /// The claims the atlas makes, checked: every failed one, described.
    pub fn failed_claims(&self) -> Vec<String> {
        let mut failed: Vec<String> = self
            .law_violations()
            .into_iter()
            .map(|(what, tol, angle)| law_failure(&what, tol, angle))
            .collect();
        // Class flips and failed rays fail everywhere (D17); the f32 floor
        // excuses only displacement, so where the prediction stays under the
        // line, the line must hold too.
        let promised = |what: &str,
                        choice: &Choice,
                        (flips, failures, accepted): (usize, usize, bool),
                        failed: &mut Vec<String>| {
            if flips > 0 || failures > 0 {
                failed.push(format!(
                    "{what}: {flips} judged class flips, {failures} rays failed in both columns"
                ));
            }
            if !choice.floor_limited() && !accepted {
                failed.push(format!(
                    "{what}: predicted {} px, under the line, but not accepted",
                    choice.predicted_px
                ));
            }
        };
        // The size rows' choice is derived again from their geometry, and
        // their verdicts from their numbers.
        for r in &self.sizes {
            if let Some(chosen) = tolerance::mismatch(r.choice.tolerance, &r.geometry) {
                failed.push(format!(
                    "{}: chose tolerance {:e}, the pixel size calls for {chosen:e}",
                    r.name, r.choice.tolerance
                ));
            }
            match r.chosen() {
                Some(p) => promised(
                    &r.name,
                    &tolerance::choose(&r.geometry),
                    (p.judged_flips, p.failed, p.accepted()),
                    &mut failed,
                ),
                None => failed.push(format!("{}: the chosen tolerance was not rendered", r.name)),
            }
        }
        // The photon-ring chart is the one its legend names: every vector
        // holds one value per tolerance shown.
        let ring = &self.photon_ring;
        let n = ring.tolerances.len();
        if ring.tolerances != RING_TOLERANCES
            || ring.edge_angle_rad.len() != n
            || ring.bins.iter().any(|b| b.max_angle_rad.len() != n)
        {
            failed.push(format!(
                "photon ring: measured at {:?} with {} edge errors, the chart shows {:?}",
                ring.tolerances,
                ring.edge_angle_rad.len(),
                RING_TOLERANCES
            ));
        }
        let rows = [
            ("size rows", self.sizes.len()),
            ("weak-field rows", self.weak_field.len()),
            ("photon-ring bands", self.photon_ring.bins.len()),
        ];
        for (what, count) in rows {
            if count == 0 {
                failed.push(format!("{what}: none measured"));
            }
        }
        for r in &self.sky_radius {
            if r.rays == 0 {
                failed.push(format!("sky radius {}: no rays", r.r_sky));
            }
        }
        let mut scenes: Vec<&SceneEvidence> = vec![&self.photon_ring.zoom];
        scenes.extend(self.weak_field.iter().map(|w| &w.scene));
        scenes.extend(&self.stability.frames);
        for s in scenes {
            let choice = tolerance::choose(&s.geometry);
            failed.extend(s.coverage_failure());
            failed.extend(s.tolerance_failure());
            let c = &s.comparison;
            promised(
                &s.name,
                &choice,
                (c.flips.judged, c.failed, c.accepted()),
                &mut failed,
            );
        }
        for w in &self.weak_field {
            if !(w.weak.displacement_max_px < ACCEPTANCE_LINE_PX) || w.weak.rays == 0 {
                failed.push(format!(
                    "{}: weak-field rays reach {} px ({} rays)",
                    w.scene.name, w.weak.displacement_max_px, w.weak.rays
                ));
            }
        }
        let s = &self.stability;
        if !s.stability.accepted() {
            failed.push(format!("frame stability: {:?}", s.stability));
        }
        if s.stability.frames != s.frames.len() || s.frames.len() < 2 {
            failed.push(format!(
                "frame stability: {} frames compared, {} recorded",
                s.stability.frames,
                s.frames.len()
            ));
        }
        for f in &s.frames {
            if !f.comparison.accepted() {
                failed.push(format!("{}: frame not accepted", f.name));
            }
        }
        for r in &self.sky_radius {
            if !(r.position_rel < SKY_RADIUS_GATE && r.direction_rel < SKY_RADIUS_GATE) {
                failed.push(format!("sky radius {}: {r:?}", r.r_sky));
            }
        }
        let radii: Vec<f64> = self.sky_radius.iter().map(|r| r.r_sky).collect();
        if radii != SKY_RADII {
            failed.push(format!(
                "sky radii {radii:?} measured, {SKY_RADII:?} expected (D16)"
            ));
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use geodesic::TerminationClass;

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

    fn turned(r: &PixelRecord, angle: f64) -> PixelRecord {
        PixelRecord {
            exit_direction: [angle.cos(), angle.sin(), 0.0],
            ..r.clone()
        }
    }

    // Value: protects=the photon-ring row's binning: d = r_min − 3M in units of M on log bins, only rays both columns end on the sky, the largest angle per bin, nothing outside the span; fails_when=a bin edge, the mass scaling or the class filter changes; why_new=new measurement; seam=none; no_claim=real renders
    #[test]
    fn closest_approach_bins_take_the_largest_error() {
        let sky = TerminationClass::Sky;
        let base = record(sky, [1.0, 0.0, 0.0], 0.0);
        let at = |r_min: f64| PixelRecord {
            min_radius: r_min,
            ..base.clone()
        };
        let m = 2.0;
        // d = 0.0015 M twice (first bin), d = 0.5 M, d = 1e3 M (outside),
        // a captured ray.
        let oracle = vec![
            at(m * 3.0015),
            at(m * 3.0015),
            at(m * 3.5),
            at(m * 1003.0),
            record(TerminationClass::Captured, [0.0; 3], 1.0),
        ];
        let gpu = vec![
            turned(&oracle[0], 1e-3),
            turned(&oracle[1], 2e-3),
            turned(&oracle[2], 1e-5),
            turned(&oracle[3], 1.0),
            oracle[4].clone(),
        ];
        let bins = bin_by_closest_approach(m, &oracle, &gpu);
        assert_eq!(bins.len(), 20);
        assert_eq!(bins[0].0, 2);
        assert!((bins[0].1 - 2e-3).abs() < 1e-15);
        // log10(0.5) = −0.301: bin floor((−0.301 + 3) · 4) = 10.
        assert_eq!(bins[10].0, 1);
        assert!((bins[10].1 - 1e-5).abs() < 1e-17);
        assert_eq!(bins.iter().map(|b| b.0).sum::<usize>(), 3);
        let edges = bin_edges();
        assert_eq!(edges.len(), 21);
        assert!((edges[0] - 1e-3).abs() < 1e-18 && (edges[20] - 100.0).abs() < 1e-9);
        let ring = PhotonRing::bins_from(&[bins.clone(), bins]);
        assert_eq!(ring.len(), 2);
        assert_eq!(ring[1].max_angle_rad.len(), 2);
    }

    // Value: protects=the long-path row counts only sky pixels whose oracle ray stays beyond the radius, with their displacement and relative differences; fails_when=critical or captured pixels enter, or the radius test flips; why_new=new measurement; seam=none; no_claim=real renders
    #[test]
    fn weak_field_keeps_rays_beyond_the_radius() {
        let sky = TerminationClass::Sky;
        let o = vec![
            record(sky, [1.0, 0.0, 0.0], 12.0),
            record(sky, [1.0, 0.0, 0.0], 9.0),
            record(TerminationClass::Captured, [0.0; 3], 1.9),
        ];
        let mut g = o.clone();
        g[0].travel_time = 100.1;
        let outcome = |kind| PixelOutcome {
            kind,
            critical: false,
            boundary: false,
            edge_moved: false,
        };
        let outcomes = [
            outcome(Outcome::Sky(0.2)),
            outcome(Outcome::Sky(0.9)),
            outcome(Outcome::Agree),
        ];
        let w = weak_field(&outcomes, &o, &g, 10.0);
        assert_eq!(w.rays, 1);
        assert_eq!(w.displacement_max_px, 0.2);
        assert!((w.travel_time_max_rel - 1e-3).abs() < 1e-12);
        assert_eq!(weak_field(&outcomes, &o, &g, 100.0), WeakStats::default());
    }
}
