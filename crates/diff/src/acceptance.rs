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
//!          │ no                    pixel angle = vertical field of view / height
//!          ▼
//!  AGREE (both CAPTURED, ...)
//!
//!  r₁ < 3M(1 + ε_crit) ?  yes ─► CRITICAL: measured and reported, not judged
//!                                (photon-ring rays amplify any error)
//!                         no  ─► judged: no class flip, displacement below the
//!                                line (0.5 px, provisional)
//! ```
//!
//! A camera inside 3M(1 + ε_crit) makes every pixel critical: the judgement
//! is then empty and the critical measurements are the only evidence.
//!
//! Class stability across frames (the third part of D17) needs a time
//! sequence; stills have one frame.

use oracle::PixelRecord;
use serde::Serialize;

use geodesic::TerminationClass;

/// ε_crit of the critical mask, fixed for milestone 1.
pub const EPSILON_CRIT: f64 = 0.05;

/// The provisional acceptance line in pixels (milestone 1).
pub const ACCEPTANCE_LINE_PX: f64 = 0.5;

/// What one pixel's comparison found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelOutcome {
    pub kind: Outcome,
    /// The oracle ray came within the critical radius: measured, not judged.
    pub critical: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// The two columns end the ray in different classes.
    ClassFlip,
    /// Both rays reached the sky; the displacement in pixels.
    Sky(f64),
    /// Same non-SKY class (CAPTURED and the like).
    Agree,
}

/// The image the two columns render.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub vertical_fov_deg: f64,
    /// Black-hole mass; 0 for flat space (no critical region).
    pub mass: f64,
}

impl Geometry {
    /// Angle subtended by one pixel, in radians.
    pub fn pixel_angle(&self) -> f64 {
        self.vertical_fov_deg.to_radians() / f64::from(self.height)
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

/// Statistics over one set of pixels (judged, or critical).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Stats {
    pub pixels: usize,
    pub class_flips: usize,
    /// Pixels where both columns reached the sky.
    pub sky: usize,
    pub displacement_max_px: f64,
    pub displacement_p99_px: f64,
    pub displacement_median_px: f64,
    /// Largest |GPU − oracle| / oracle of the travel time and the frequency
    /// ratio over the sky pixels.
    pub travel_time_max_rel: f64,
    pub frequency_ratio_max_rel: f64,
    /// Pixels whose colours differ.
    pub colour_differences: usize,
}

/// The summary of a comparison: the acceptance numbers and the context the
/// error atlas reports beside them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    pub pixels: usize,
    /// Pixels outside the critical mask: the acceptance judgement.
    pub judged: Stats,
    /// Pixels inside the mask, for information.
    pub critical: Stats,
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
    /// no class flip outside the mask, every displacement below the line.
    pub fn accepted(&self) -> bool {
        self.judged.class_flips == 0 && self.judged.displacement_max_px < ACCEPTANCE_LINE_PX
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
}

impl Tally {
    fn finish(mut self) -> Stats {
        self.displacements.sort_by(f64::total_cmp);
        let d = &self.displacements;
        self.stats.displacement_max_px = d.last().copied().unwrap_or(0.0);
        self.stats.displacement_p99_px = quantile(d, 0.99);
        self.stats.displacement_median_px = quantile(d, 0.5);
        self.stats
    }
}

fn angle_between(a: &[f64; 3], b: &[f64; 3]) -> f64 {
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

fn relative(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        a.abs()
    } else {
        ((a - b) / b).abs()
    }
}

/// The value below which a fraction `q` of the sorted `values` lies.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[i]
}

/// Compares the GPU column with the oracle. Both columns must cover the
/// whole image.
pub fn compare(
    geometry: &Geometry,
    oracle: Column<'_>,
    gpu: Column<'_>,
) -> (Comparison, Vec<PixelOutcome>) {
    let pixels = geometry.width as usize * geometry.height as usize;
    assert_eq!(oracle.records.len(), pixels, "oracle records");
    assert_eq!(gpu.records.len(), pixels, "GPU records");
    assert_eq!(oracle.rgba.len(), 4 * pixels, "oracle colours");
    assert_eq!(gpu.rgba.len(), 4 * pixels, "GPU colours");
    let pixel_angle = geometry.pixel_angle();
    let critical_radius = geometry.critical_radius();
    let mut outcomes = Vec::with_capacity(pixels);
    let (mut judged, mut critical) = (Tally::default(), Tally::default());
    let mut c = Comparison {
        pixels,
        judged: Stats::default(),
        critical: Stats::default(),
        oracle_max_null_drift: 0.0,
        gpu_max_null_drift: 0.0,
        oracle_mean_steps: 0.0,
        gpu_mean_steps: 0.0,
        oracle_mean_rhs: 0.0,
        gpu_mean_rhs: 0.0,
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
        let kind = if o.class != g.class {
            t.stats.class_flips += 1;
            Outcome::ClassFlip
        } else if o.class == TerminationClass::Sky {
            let px = angle_between(&o.exit_direction, &g.exit_direction) / pixel_angle;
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
        };
        outcomes.push(PixelOutcome {
            kind,
            critical: is_critical,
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

#[cfg(test)]
mod tests {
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
        }
    }

    /// Value: protects=the D17 definitions (mask, flips, displacement in
    /// pixels); fails_when=the mask radius, the pixel angle or the flip rule
    /// change; why_new=first implementation; seam=none; no_claim=real renders.
    #[test]
    fn mask_flips_and_displacement_follow_d17() {
        // 4×4 image, 90° vertical field of view: 22.5° per pixel.
        let g = Geometry {
            width: 4,
            height: 4,
            vertical_fov_deg: 90.0,
            mass: 1.0,
        };
        let sky = TerminationClass::Sky;
        let a = 22.5f64.to_radians() * 0.25; // a quarter pixel
        let oracle = vec![
            record(sky, [1.0, 0.0, 0.0], 10.0),
            record(sky, [1.0, 0.0, 0.0], 3.0), // inside 3.15: critical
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
        assert!(!at(0).critical);
        // Inside 3.15 M: measured (here a flip), not judged.
        assert_eq!((at(1).kind, at(1).critical), (Outcome::ClassFlip, true));
        assert_eq!((at(2).kind, at(2).critical), (Outcome::ClassFlip, false));
        assert_eq!((at(3).kind, at(3).critical), (Outcome::Agree, true));
        assert_eq!((c.judged.pixels, c.critical.pixels), (14, 2));
        assert_eq!((c.judged.class_flips, c.critical.class_flips), (1, 1));
        assert_eq!(c.judged.sky, 13);
        assert_eq!(c.judged.colour_differences, 1);
        assert!((c.judged.displacement_max_px - 0.25).abs() < 1e-12);
        assert!(!c.accepted(), "a class flip fails acceptance");
    }

    #[test]
    fn tiny_angles_are_resolved() {
        let a = [1.0, 0.0, 0.0];
        let e = 1e-9;
        let b = [(1.0f64 - e * e).sqrt(), e, 0.0];
        assert!((angle_between(&a, &b) - 1e-9).abs() < 1e-18);
    }
}
