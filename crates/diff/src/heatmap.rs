//! The displacement heatmap: where, and by how much, the GPU column's sky
//! directions differ from the oracle's.
//!
//! Sky pixels are coloured by log₁₀ of the displacement on a viridis-like
//! ramp from [`FLOOR_PX`] (and below) to [`CEILING_PX`]; displacements at or
//! above the acceptance line are red. Class flips are magenta, pixels both
//! columns end in the same settled non-SKY class (CAPTURED) black, rays that
//! fail in both columns orange. Outcomes measured but not
//! judged (displacements inside the critical mask, flips where the oracle's
//! class edge moved by less than a pixel) keep their colour, dimmed halfway
//! to grey.

use crate::acceptance::{ACCEPTANCE_LINE_PX, Outcome, PixelOutcome};

/// Displacements at or below this many pixels get the ramp's first colour.
pub const FLOOR_PX: f64 = 1e-4;
/// The ramp's last colour, reached at one pixel.
pub const CEILING_PX: f64 = 1.0;

/// The grey outcomes not judged are dimmed towards.
pub const NOT_JUDGED: [u8; 3] = [128, 128, 128];
pub const CLASS_FLIP: [u8; 3] = [255, 0, 255];
pub const AGREE: [u8; 3] = [0, 0, 0];
pub const FAILED: [u8; 3] = [255, 140, 0];
pub const OVER_LINE: [u8; 3] = [230, 40, 40];

/// Anchors of the ramp (viridis at 0, ¼, ½, ¾, 1).
const RAMP: [[f64; 3]; 5] = [
    [68.0, 1.0, 84.0],
    [59.0, 82.0, 139.0],
    [33.0, 145.0, 140.0],
    [94.0, 201.0, 98.0],
    [253.0, 231.0, 37.0],
];

/// The ramp colour at t ∈ [0, 1].
pub fn ramp(t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) * (RAMP.len() - 1) as f64;
    let i = (t.floor() as usize).min(RAMP.len() - 2);
    let f = t - i as f64;
    std::array::from_fn(|c| (RAMP[i][c] + f * (RAMP[i + 1][c] - RAMP[i][c])).round() as u8)
}

/// The ramp position of a displacement in pixels.
pub fn position(px: f64) -> f64 {
    let (lo, hi) = (FLOOR_PX.log10(), CEILING_PX.log10());
    (px.max(FLOOR_PX).log10() - lo) / (hi - lo)
}

/// The colour of one pixel's outcome.
pub fn colour(outcome: PixelOutcome) -> [u8; 3] {
    let base = match outcome.kind {
        Outcome::ClassFlip => CLASS_FLIP,
        Outcome::Agree => AGREE,
        Outcome::Failed => FAILED,
        Outcome::Sky(px) if px >= ACCEPTANCE_LINE_PX => OVER_LINE,
        Outcome::Sky(px) => ramp(position(px)),
    };
    if outcome.judged() { base } else { dim(base) }
}

/// Halfway from `c` to [`NOT_JUDGED`] grey.
pub fn dim(c: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|i| ((u16::from(c[i]) + u16::from(NOT_JUDGED[i])) / 2) as u8)
}

/// The heatmap as row-major 8-bit RGBA.
pub fn rgba(outcomes: &[PixelOutcome]) -> Vec<u8> {
    outcomes
        .iter()
        .flat_map(|&o| {
            let [r, g, b] = colour(o);
            [r, g, b, 255]
        })
        .collect()
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// An SVG legend for the heatmap: the ramp with decade ticks and the
/// acceptance line, and the three category colours.
pub fn legend_svg() -> String {
    let (width, bar_x, bar_w, bar_y, bar_h) = (640.0, 20.0, 420.0, 30.0, 18.0);
    let mut s = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="112" viewBox="0 0 {width} 112" font-family="sans-serif" font-size="12">
<rect width="100%" height="100%" fill="white"/>
<text x="{bar_x}" y="20">GPU − oracle sky-direction displacement (pixels)</text>
<defs><linearGradient id="ramp">"#
    );
    for (i, anchor) in RAMP.iter().enumerate() {
        let colour = hex(anchor.map(|c| c as u8));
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
    let decades = (FLOOR_PX.log10().round() as i32)..=(CEILING_PX.log10().round() as i32);
    for d in decades {
        let x = bar_x + bar_w * position(10f64.powi(d));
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
    let x = bar_x + bar_w * position(ACCEPTANCE_LINE_PX);
    s += &format!(
        r#"<line x1="{x}" y1="{y0}" x2="{x}" y2="{y1}" stroke="{red}" stroke-width="2"/><text x="{x}" y="{yt}" text-anchor="middle" fill="{red}">{ACCEPTANCE_LINE_PX} (line)</text>
"#,
        y0 = bar_y - 4.0,
        y1 = bar_y + bar_h + 4.0,
        yt = bar_y + bar_h + 34.0,
        red = hex(OVER_LINE)
    );
    for (i, (label, colour)) in [
        ("not judged: dimmed", dim(ramp(0.5))),
        ("class flip", CLASS_FLIP),
        ("same non-sky class", AGREE),
        ("failed in both", FAILED),
    ]
    .iter()
    .enumerate()
    {
        let y = 24.0 + 22.0 * i as f64;
        s += &format!(
            r#"<rect x="470" y="{y}" width="14" height="14" fill="{c}" stroke="black" stroke-width="0.5"/><text x="490" y="{yt}">{label}</text>
"#,
            c = hex(*colour),
            yt = y + 11.0
        );
    }
    s += "</svg>\n";
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_spans_floor_to_ceiling() {
        let judged = |kind| PixelOutcome {
            kind,
            critical: false,
            boundary: false,
            edge_moved: false,
        };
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
}
