//! Minimal SVG charts for the evidence page: lines and markers on
//! logarithmic axes (the page's errors span many decades), with labelled
//! reference lines. Deterministic output, so a regenerated chart diffs only
//! where its data changed.

use std::fmt::Write;

/// How a series is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Line,
    /// A dashed line: a model or prediction beside measured data.
    Dashed,
    Markers,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub label: String,
    pub colour: &'static str,
    pub style: Style,
    pub points: Vec<(f64, f64)>,
}

/// A horizontal reference line (a tolerance, a regression guard).
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub label: String,
    pub colour: &'static str,
    pub y: f64,
}

/// A vertical reference line (a boundary on the x axis).
#[derive(Clone, Debug, PartialEq)]
pub struct Vertical {
    pub label: String,
    pub colour: &'static str,
    pub x: f64,
}

/// Where the legend sits inside the plot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Legend {
    #[default]
    TopLeft,
    TopRight,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub series: Vec<Series>,
    pub references: Vec<Reference>,
    pub verticals: Vec<Vertical>,
    pub legend: Legend,
}

const WIDTH: f64 = 640.0;
const HEIGHT: f64 = 400.0;
const LEFT: f64 = 78.0;
const RIGHT: f64 = 20.0;
const TOP: f64 = 36.0;
const BOTTOM: f64 = 52.0;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A logarithmic axis: its range in whole decades.
struct Axis {
    lo: f64,
    hi: f64,
}

impl Axis {
    fn new(values: impl Iterator<Item = f64>) -> Self {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in values.filter(|v| v.is_finite() && *v > 0.0) {
            lo = lo.min(v.log10());
            hi = hi.max(v.log10());
        }
        if !lo.is_finite() {
            (lo, hi) = (0.0, 1.0);
        }
        Self {
            lo: lo.floor(),
            hi: hi.ceil().max(lo.floor() + 1.0),
        }
    }

    /// Position in [0, 1] of a data value.
    fn at(&self, v: f64) -> f64 {
        (v.max(1e-300).log10() - self.lo) / (self.hi - self.lo)
    }

    fn ticks(&self) -> Vec<(f64, String)> {
        let step = ((self.hi - self.lo) / 8.0).ceil().max(1.0) as i32;
        (self.lo as i32..=self.hi as i32)
            .step_by(step as usize)
            .map(|d| (10f64.powi(d), format!("1e{d}")))
            .collect()
    }
}

fn dash(style: Style) -> &'static str {
    match style {
        Style::Dashed => r#" stroke-dasharray="7 4""#,
        Style::Line | Style::Markers => "",
    }
}

/// Renders the chart as a standalone SVG document.
pub fn render(chart: &Chart) -> String {
    let xs = chart
        .series
        .iter()
        .flat_map(|s| s.points.iter().map(|p| p.0))
        .chain(chart.verticals.iter().map(|v| v.x));
    let ys = chart
        .series
        .iter()
        .flat_map(|s| s.points.iter().map(|p| p.1))
        .chain(chart.references.iter().map(|r| r.y));
    let x = Axis::new(xs);
    let y = Axis::new(ys);
    let (pw, ph) = (WIDTH - LEFT - RIGHT, HEIGHT - TOP - BOTTOM);
    let px = |v: f64| LEFT + pw * x.at(v);
    let py = |v: f64| TOP + ph * (1.0 - y.at(v));
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}" font-family="sans-serif" font-size="12">"#
    );
    let _ = writeln!(s, r#"<rect width="100%" height="100%" fill="white"/>"#);
    let _ = writeln!(
        s,
        r#"<text x="{}" y="22" text-anchor="middle" font-size="14">{}</text>"#,
        WIDTH / 2.0,
        escape(&chart.title)
    );
    for (v, label) in x.ticks() {
        let xx = px(v);
        let _ = writeln!(
            s,
            r##"<line x1="{xx:.1}" y1="{TOP}" x2="{xx:.1}" y2="{:.1}" stroke="#e4e4e4"/><text x="{xx:.1}" y="{:.1}" text-anchor="middle">{label}</text>"##,
            TOP + ph,
            TOP + ph + 16.0
        );
    }
    for (v, label) in y.ticks() {
        let yy = py(v);
        let _ = writeln!(
            s,
            r##"<line x1="{LEFT}" y1="{yy:.1}" x2="{:.1}" y2="{yy:.1}" stroke="#e4e4e4"/><text x="{:.1}" y="{:.1}" text-anchor="end">{label}</text>"##,
            LEFT + pw,
            LEFT - 6.0,
            yy + 4.0
        );
    }
    let _ = writeln!(
        s,
        r#"<rect x="{LEFT}" y="{TOP}" width="{pw}" height="{ph}" fill="none" stroke="black"/>"#
    );
    let _ = writeln!(
        s,
        r#"<text x="{:.1}" y="{:.1}" text-anchor="middle">{}</text>"#,
        LEFT + pw / 2.0,
        HEIGHT - 12.0,
        escape(&chart.x_label)
    );
    let _ = writeln!(
        s,
        r#"<text transform="translate(18 {:.1}) rotate(-90)" text-anchor="middle">{}</text>"#,
        TOP + ph / 2.0,
        escape(&chart.y_label)
    );
    for r in &chart.references {
        let yy = py(r.y);
        let _ = write!(
            s,
            r#"<line x1="{LEFT}" y1="{yy:.1}" x2="{:.1}" y2="{yy:.1}" stroke="{}" stroke-dasharray="6 4"/>"#,
            LEFT + pw,
            r.colour
        );
        // An unlabelled line is explained by the legend (a series of its
        // colour).
        if !r.label.is_empty() {
            let _ = write!(
                s,
                r#"<text x="{:.1}" y="{:.1}" text-anchor="end" fill="{}">{}</text>"#,
                LEFT + pw - 4.0,
                yy - 4.0,
                r.colour,
                escape(&r.label)
            );
        }
        s.push('\n');
    }
    for v in &chart.verticals {
        let xx = px(v.x);
        let _ = writeln!(
            s,
            r#"<line x1="{xx:.1}" y1="{TOP}" x2="{xx:.1}" y2="{:.1}" stroke="{}" stroke-dasharray="6 4"/><text x="{:.1}" y="{:.1}" fill="{}">{}</text>"#,
            TOP + ph,
            v.colour,
            xx + 4.0,
            TOP + ph - 6.0,
            v.colour,
            escape(&v.label)
        );
    }
    for series in &chart.series {
        let points: Vec<(f64, f64)> = series
            .points
            .iter()
            // A log axis has no place for zero or negative values.
            .filter(|(a, b)| a.is_finite() && b.is_finite() && *a > 0.0 && *b > 0.0)
            .map(|&(a, b)| (px(a), py(b)))
            .collect();
        match series.style {
            Style::Line | Style::Dashed => {
                let path: Vec<String> = points
                    .iter()
                    .map(|(a, b)| format!("{a:.1},{b:.1}"))
                    .collect();
                let _ = writeln!(
                    s,
                    r#"<polyline points="{}" fill="none" stroke="{}" stroke-width="2"{}/>"#,
                    path.join(" "),
                    series.colour,
                    dash(series.style)
                );
            }
            Style::Markers => {
                for (a, b) in points {
                    let _ = writeln!(
                        s,
                        r#"<circle cx="{a:.1}" cy="{b:.1}" r="3.5" fill="{}"/>"#,
                        series.colour
                    );
                }
            }
        }
    }
    // Legend entries are about 7 px per character plus the mark.
    let longest = chart
        .series
        .iter()
        .map(|s| s.label.chars().count())
        .max()
        .unwrap_or(0);
    let legend_x = match chart.legend {
        Legend::TopLeft => LEFT + 12.0,
        Legend::TopRight => LEFT + pw - 36.0 - 7.0 * longest as f64,
    };
    for (i, series) in chart.series.iter().enumerate() {
        let (lx, ly) = (legend_x, TOP + 16.0 + 18.0 * i as f64);
        let mark = match series.style {
            Style::Line | Style::Dashed => format!(
                r#"<line x1="{lx}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{}" stroke-width="2"{}/>"#,
                ly - 4.0,
                lx + 18.0,
                ly - 4.0,
                series.colour,
                dash(series.style)
            ),
            Style::Markers => format!(
                r#"<circle cx="{:.1}" cy="{:.1}" r="3.5" fill="{}"/>"#,
                lx + 9.0,
                ly - 4.0,
                series.colour
            ),
        };
        let _ = writeln!(
            s,
            r#"{mark}<text x="{:.1}" y="{ly:.1}">{}</text>"#,
            lx + 24.0,
            escape(&series.label)
        );
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_axes_round_to_decades_and_output_is_deterministic() {
        let chart = Chart {
            title: "t <1>".into(),
            x_label: "b".into(),
            y_label: "rel".into(),
            series: vec![Series {
                label: "oracle".into(),
                colour: "#1f77b4",
                style: Style::Markers,
                points: vec![(5.2, 3e-12), (1000.0, 1e-10)],
            }],
            references: vec![Reference {
                label: "gate 1e-6".into(),
                colour: "#d62728",
                y: 1e-6,
            }],
            verticals: vec![],
            legend: Legend::TopLeft,
        };
        let svg = render(&chart);
        assert_eq!(svg, render(&chart));
        assert!(svg.contains("t &lt;1&gt;"));
        assert!(svg.contains(">1e-12<") && svg.contains(">1e-6<"));
        assert_eq!(
            svg.matches("<circle").count(),
            3,
            "two points and a legend mark"
        );
    }

    // Value: protects=points a log axis cannot place are left out instead of drawn far outside the plot; fails_when=the y ≤ 0 filter on a log y axis is dropped (a zero residual would be drawn at y ≈ 46680); why_new=only the x filter was exercised; seam=none; no_claim=linear axes
    #[test]
    fn log_axes_drop_points_they_cannot_place() {
        let chart = Chart {
            title: "t".into(),
            x_label: "x".into(),
            y_label: "y".into(),
            series: vec![Series {
                label: "s".into(),
                colour: "#000",
                style: Style::Markers,
                points: vec![(10.0, 1e-3), (100.0, 0.0), (0.0, 1e-2), (1000.0, -1.0)],
            }],
            references: vec![],
            verticals: vec![],
            legend: Legend::TopLeft,
        };
        let svg = render(&chart);
        assert_eq!(
            svg.matches("<circle").count(),
            2,
            "one point and a legend mark"
        );
        for cy in svg.split("cy=\"").skip(1) {
            let y: f64 = cy.split('"').next().unwrap().parse().unwrap();
            assert!((0.0..=HEIGHT).contains(&y), "a point drawn at y = {y}");
        }
    }

    // Value: protects=a vertical reference widens the x axis to include it and is drawn dashed with its label; dashed series are dashed in the plot and the legend; fails_when=verticals are left out of the x range or drawn solid; why_new=the error atlas's photon-ring chart marks the mask edge; seam=none; no_claim=label placement
    #[test]
    fn verticals_and_dashed_series() {
        let chart = Chart {
            title: "t".into(),
            x_label: "x".into(),
            y_label: "y".into(),
            series: vec![Series {
                label: "model".into(),
                colour: "#000",
                style: Style::Dashed,
                points: vec![(1.0, 1.0), (10.0, 0.01)],
            }],
            references: vec![],
            verticals: vec![Vertical {
                label: "edge".into(),
                colour: "#d62728",
                x: 0.15,
            }],
            legend: Legend::TopRight,
        };
        let svg = render(&chart);
        assert!(svg.contains(">1e-1<"), "the x axis reaches the vertical");
        assert!(svg.contains(">edge<"));
        assert_eq!(svg.matches("stroke-dasharray=\"7 4\"").count(), 2);
        assert_eq!(svg.matches("stroke-dasharray=\"6 4\"").count(), 1);
    }
}
