//! Heatmaps: where, and by how much, the GPU column differs from the oracle.
//!
//! The displacement heatmap colours pixels that reached the sky (including
//! escaping `DISK` rays) by log₁₀ of the displacement on a viridis-like ramp
//! from [`FLOOR_PX`] (and below) to [`CEILING_PX`]; displacements at or above
//! the acceptance line are red. Class flips are magenta, pixels both columns
//! end in the same settled non-sky class (CAPTURED, TRAPPED, GROUND, HULL, or
//! a DISK ray captured behind the disk) black, rays that fail in both columns
//! orange. Outcomes measured but not judged (displacements inside the critical
//! mask, flips where the oracle's class edge moved by less than a pixel) keep
//! their colour, dimmed halfway to grey.
//!
//! The travel-time and frequency-ratio heatmaps ([`relative_rgba`]) colour
//! sky pixels by the relative difference on the same ramp over
//! [`RELATIVE`]; nothing there is judged, so nothing is dimmed. The
//! stability map ([`stability_rgba`]) marks the pixels whose class changed
//! over a frame sequence.

// The live canvas's debug layers colour by the same ramp.
use render::debug_layer::RAMP;

use crate::acceptance::{ACCEPTANCE_LINE_PX, Outcome, PixelOutcome, PixelStability};

/// Displacements at or below this many pixels get the ramp's first colour.
pub const FLOOR_PX: f64 = 1e-4;
/// The ramp's last colour, reached at one pixel.
pub const CEILING_PX: f64 = 1.0;

/// A logarithmic colour ramp from `floor` (and below) to `ceiling` (and
/// above).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogRamp {
    pub floor: f64,
    pub ceiling: f64,
}

impl LogRamp {
    /// The ramp position in [0, 1] of a value.
    pub fn position(&self, v: f64) -> f64 {
        let (lo, hi) = (self.floor.log10(), self.ceiling.log10());
        ((v.max(self.floor).log10() - lo) / (hi - lo)).min(1.0)
    }
}

/// The displacement heatmap's ramp, in pixels.
pub const DISPLACEMENT: LogRamp = LogRamp {
    floor: FLOOR_PX,
    ceiling: CEILING_PX,
};

/// The relative-difference heatmaps' ramp: from below f32's resolution of
/// a single value (about 10⁻⁷) to well above what the gallery reaches.
pub const RELATIVE: LogRamp = LogRamp {
    floor: 1e-9,
    ceiling: 1e-4,
};

/// The grey outcomes not judged are dimmed towards.
pub const NOT_JUDGED: [u8; 3] = [128, 128, 128];
pub const CLASS_FLIP: [u8; 3] = [255, 0, 255];
pub const AGREE: [u8; 3] = [0, 0, 0];
pub const FAILED: [u8; 3] = [255, 140, 0];
pub const OVER_LINE: [u8; 3] = [230, 40, 40];

/// Stability map: a pixel whose class changed in both columns (the class
/// edge moved with the camera).
pub const BOTH_CHANGED: [u8; 3] = [255, 255, 255];
/// Stability map: the oracle's class changed, the GPU's did not.
pub const MISSED: [u8; 3] = [0, 190, 255];
/// Stability map: a steady sky pixel; steady non-sky pixels are [`AGREE`].
pub const STEADY_SKY: [u8; 3] = [52, 52, 60];

/// The ramp colour at t ∈ [0, 1].
pub fn ramp(t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) * (RAMP.len() - 1) as f64;
    let i = (t.floor() as usize).min(RAMP.len() - 2);
    let f = t - i as f64;
    std::array::from_fn(|c| {
        let (a, b) = (f64::from(RAMP[i][c]), f64::from(RAMP[i + 1][c]));
        (a + f * (b - a)).round() as u8
    })
}

/// The ramp position of a displacement in pixels.
pub fn position(px: f64) -> f64 {
    DISPLACEMENT.position(px)
}

/// The colour of one pixel's outcome.
pub fn colour(outcome: PixelOutcome) -> [u8; 3] {
    let base = match outcome.kind {
        Outcome::Sky(px) if px >= ACCEPTANCE_LINE_PX => OVER_LINE,
        Outcome::Sky(px) => ramp(position(px)),
        other => category(other),
    };
    if outcome.judged() { base } else { dim(base) }
}

/// The colour of an outcome that is not a sky pixel.
fn category(kind: Outcome) -> [u8; 3] {
    match kind {
        Outcome::ClassFlip => CLASS_FLIP,
        Outcome::Agree => AGREE,
        Outcome::Failed | Outcome::Sky(_) => FAILED,
    }
}

/// Halfway from `c` to [`NOT_JUDGED`] grey.
pub fn dim(c: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|i| ((u16::from(c[i]) + u16::from(NOT_JUDGED[i])) / 2) as u8)
}

fn rgba_of(colours: impl Iterator<Item = [u8; 3]>) -> Vec<u8> {
    colours.flat_map(|[r, g, b]| [r, g, b, 255]).collect()
}

/// The displacement heatmap as row-major 8-bit RGBA.
pub fn rgba(outcomes: &[PixelOutcome]) -> Vec<u8> {
    rgba_of(outcomes.iter().map(|&o| colour(o)))
}

/// A relative-difference heatmap as row-major 8-bit RGBA: sky pixels by
/// `values` (one per pixel, as `acceptance::sky_relative` gives them) on
/// the [`RELATIVE`] ramp, every other outcome in its category colour.
pub fn relative_rgba(outcomes: &[PixelOutcome], values: &[f64]) -> Vec<u8> {
    assert_eq!(outcomes.len(), values.len(), "one value per pixel");
    rgba_of(outcomes.iter().zip(values).map(|(o, &v)| match o.kind {
        // A NaN difference (a non-finite GPU value) is as far off as the
        // ramp goes.
        Outcome::Sky(_) if v.is_nan() => ramp(1.0),
        Outcome::Sky(_) => ramp(RELATIVE.position(v)),
        other => category(other),
    }))
}

/// The stability map as row-major 8-bit RGBA: pixels whose class the GPU
/// changed alone in [`CLASS_FLIP`] magenta, the oracle alone in [`MISSED`]
/// blue, both in [`BOTH_CHANGED`] white; steady pixels dark, by whether
/// `steady_sky` (one per pixel: the first frame's oracle class is SKY).
pub fn stability_rgba(per_pixel: &[PixelStability], steady_sky: &[bool]) -> Vec<u8> {
    assert_eq!(per_pixel.len(), steady_sky.len(), "one class per pixel");
    rgba_of(per_pixel.iter().zip(steady_sky).map(|(p, &sky)| {
        if p.unmatched > 0 {
            CLASS_FLIP
        } else if p.missed > 0 {
            MISSED
        } else if p.oracle_changes > 0 {
            BOTH_CHANGED
        } else if sky {
            STEADY_SKY
        } else {
            AGREE
        }
    }))
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// An SVG legend: a ramp with decade ticks (and a marked line) when given,
/// and category swatches.
fn legend(
    title: &str,
    scale: Option<(LogRamp, Option<f64>)>,
    categories: &[(&str, [u8; 3])],
) -> String {
    let (width, bar_x, bar_w, bar_y, bar_h) = (640.0, 20.0, 420.0, 30.0, 18.0);
    // Swatches sit beside the ramp, or under the title without one.
    let top = if scale.is_some() { 24.0 } else { 32.0 };
    let height = top + 22.0 * categories.len().max(4) as f64;
    let mut s = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="sans-serif" font-size="12">
<rect width="100%" height="100%" fill="white"/>
<text x="{bar_x}" y="20">{title}</text>
"#
    );
    let swatch_x = if let Some((scale, line)) = scale {
        s += r#"<defs><linearGradient id="ramp">"#;
        for (i, anchor) in RAMP.iter().enumerate() {
            let colour = hex(*anchor);
            s += &format!(
                r#"<stop offset="{}" stop-color="{colour}"/>"#,
                i as f64 / (RAMP.len() - 1) as f64
            );
        }
        s += &format!(
            r#"</linearGradient></defs>
<rect x="{bar_x}" y="{bar_y}" width="{bar_w}" height="{bar_h}" fill="url(#ramp)" stroke="black" stroke-width="0.5"/>
"#
        );
        let decades = (scale.floor.log10().round() as i32)..=(scale.ceiling.log10().round() as i32);
        for d in decades {
            let x = bar_x + bar_w * scale.position(10f64.powi(d));
            let label = if d >= 0 {
                format!("{}", 10f64.powi(d))
            } else {
                format!("1e{d}")
            };
            s += &format!(
                r#"<line x1="{x}" y1="{y0}" x2="{x}" y2="{y1}" stroke="black"/><text x="{x}" y="{yt}" text-anchor="middle">{label}</text>
"#,
                y0 = bar_y + bar_h,
                y1 = bar_y + bar_h + 5.0,
                yt = bar_y + bar_h + 18.0
            );
        }
        if let Some(line) = line {
            let x = bar_x + bar_w * scale.position(line);
            s += &format!(
                r#"<line x1="{x}" y1="{y0}" x2="{x}" y2="{y1}" stroke="{red}" stroke-width="2"/><text x="{x}" y="{yt}" text-anchor="middle" fill="{red}">{line} (line)</text>
"#,
                y0 = bar_y - 4.0,
                y1 = bar_y + bar_h + 4.0,
                yt = bar_y + bar_h + 34.0,
                red = hex(OVER_LINE)
            );
        }
        470.0
    } else {
        bar_x
    };
    for (i, (label, colour)) in categories.iter().enumerate() {
        let y = top + 22.0 * i as f64;
        s += &format!(
            r#"<rect x="{swatch_x}" y="{y}" width="14" height="14" fill="{c}" stroke="black" stroke-width="0.5"/><text x="{tx}" y="{yt}">{label}</text>
"#,
            c = hex(*colour),
            tx = swatch_x + 20.0,
            yt = y + 11.0
        );
    }
    s += "</svg>\n";
    s
}

/// The displacement heatmap's legend: the ramp with decade ticks and the
/// acceptance line, and the category colours.
pub fn legend_svg() -> String {
    legend(
        "GPU − oracle sky-direction displacement (pixels)",
        Some((DISPLACEMENT, Some(ACCEPTANCE_LINE_PX))),
        &[
            ("not judged: dimmed", dim(ramp(0.5))),
            ("class flip", CLASS_FLIP),
            ("same non-sky class", AGREE),
            ("failed in both", FAILED),
        ],
    )
}

/// The relative-difference heatmaps' legend.
pub fn relative_legend_svg() -> String {
    legend(
        "|GPU − oracle| / oracle of the travel time or the frequency ratio (sky rays)",
        Some((RELATIVE, None)),
        &[
            ("class flip", CLASS_FLIP),
            ("same non-sky class", AGREE),
            ("failed in both", FAILED),
        ],
    )
}

/// The stability map's legend.
pub fn stability_legend_svg() -> String {
    legend(
        "Class changes between consecutive frames",
        None,
        &[
            ("GPU changed, oracle did not (judged)", CLASS_FLIP),
            ("oracle changed, GPU did not", MISSED),
            ("both changed: the class edge moved", BOTH_CHANGED),
            ("steady sky", STEADY_SKY),
            ("steady, captured", AGREE),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judged(kind: Outcome) -> PixelOutcome {
        PixelOutcome {
            kind,
            critical: false,
            boundary: false,
            edge_moved: false,
        }
    }

    #[test]
    fn ramp_spans_floor_to_ceiling() {
        assert_eq!(colour(judged(Outcome::Sky(1e-6))), ramp(0.0));
        assert_eq!(ramp(0.0), [68, 1, 84]);
        assert_eq!(ramp(1.0), [253, 231, 37]);
        assert!((position(1e-2) - 0.5).abs() < 1e-12);
        assert_eq!(colour(judged(Outcome::Sky(0.5))), OVER_LINE);
        let svg = legend_svg();
        assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"));
    }

    // Value: protects=the heatmap dims exactly what the acceptance does not judge: critical displacements and flips where the class edge moved, not critical flips, failure classes on an edge or agreeing shadow pixels; fails_when=dimming follows the critical or edge flag alone; why_new=D2 B of the ship review split the judgement by outcome; seam=PixelOutcome::judged; no_claim=the legend's layout
    #[test]
    fn only_outcomes_not_judged_are_dimmed() {
        let at = |kind, critical, boundary, edge_moved| {
            colour(PixelOutcome {
                kind,
                critical,
                boundary,
                edge_moved,
            })
        };
        assert_eq!(at(Outcome::Sky(1e-6), true, false, false), dim(ramp(0.0)));
        assert_eq!(at(Outcome::Sky(1e-6), false, true, false), ramp(0.0));
        assert_eq!(at(Outcome::ClassFlip, true, false, false), CLASS_FLIP);
        assert_eq!(at(Outcome::ClassFlip, false, true, false), CLASS_FLIP);
        assert_eq!(at(Outcome::ClassFlip, false, true, true), dim(CLASS_FLIP));
        assert_eq!(at(Outcome::Agree, true, true, false), AGREE);
        assert_eq!(at(Outcome::Failed, true, true, false), FAILED);
        assert_eq!(dim(AGREE), [64, 64, 64]);
    }

    // Value: protects=the travel-time and frequency-ratio heatmaps colour sky pixels by their relative difference on the RELATIVE ramp (saturating at both ends, NaN at the top) and every other outcome by category, undimmed; fails_when=values are read for non-sky pixels, the ramp is the displacement one, or a NaN difference drops to the floor colour; why_new=new heatmaps; seam=none; no_claim=the legend's layout
    #[test]
    fn relative_heatmaps_colour_sky_pixels_by_value() {
        let critical = PixelOutcome {
            critical: true,
            ..judged(Outcome::Sky(0.1))
        };
        let outcomes = [
            judged(Outcome::Sky(0.1)),
            critical,
            judged(Outcome::Sky(0.1)),
            judged(Outcome::Sky(0.1)),
            judged(Outcome::ClassFlip),
            judged(Outcome::Agree),
            judged(Outcome::Failed),
        ];
        let values = [1e-12, 1e-4, 1.0, f64::NAN, 1.0, 1.0, 1.0];
        let px = relative_rgba(&outcomes, &values);
        let at = |i: usize| [px[4 * i], px[4 * i + 1], px[4 * i + 2]];
        assert_eq!(at(0), ramp(0.0));
        assert_eq!(at(1), ramp(1.0), "critical pixels are not dimmed here");
        assert_eq!(at(2), ramp(1.0));
        assert_eq!(at(3), ramp(1.0));
        assert_eq!((at(4), at(5), at(6)), (CLASS_FLIP, AGREE, FAILED));
        assert!((RELATIVE.position(1e-6) - 0.6).abs() < 1e-12);
        assert!(relative_legend_svg().contains(">1e-9<"));
    }

    // Value: protects=the stability map shows a GPU-only class change above everything else, then an oracle-only one, then a moved edge; fails_when=the precedence changes or steady pixels ignore their class; why_new=new map; seam=none; no_claim=the legend's layout
    #[test]
    fn stability_map_marks_who_changed() {
        let p = |oracle_changes, unmatched, missed| PixelStability {
            oracle_changes,
            unmatched,
            missed,
        };
        let px = stability_rgba(
            &[p(1, 1, 1), p(1, 0, 1), p(2, 0, 0), p(0, 0, 0), p(0, 0, 0)],
            &[true, true, true, true, false],
        );
        let at = |i: usize| [px[4 * i], px[4 * i + 1], px[4 * i + 2]];
        assert_eq!(
            [at(0), at(1), at(2), at(3), at(4)],
            [CLASS_FLIP, MISSED, BOTH_CHANGED, STEADY_SKY, AGREE]
        );
        assert!(stability_legend_svg().matches("<rect x=").count() == 5);
    }
}
