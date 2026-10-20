//! The evidence page's data and everything generated from it: the page's
//! generated blocks and its charts.
//!
//! `tests/validation_page.rs` measures an [`Evidence`] on a GPU and writes
//! it as `docs/validation/data.json`; `tests/validation_files.rs`, in CI,
//! reads that file back and checks that every generated block of
//! `docs/validation.md` and every chart is what this module makes of it,
//! so no number on the page can drift from the data by hand or by a merge.
//! The images are rendered on the GPU and are not rebuilt in CI; their
//! scene files and revisions are checked instead.

use oracle::referee;
use render::AdapterSummary;
use serde::{Deserialize, Serialize};

use crate::acceptance::{self, Comparison, Geometry};
use crate::atlas::Atlas;
use crate::chart::{Chart, Legend, Reference, Series, Style};
use crate::stamp::Fingerprint;
use crate::{html, tolerance};

/// Paths in the page are relative to it; the evidence lives here.
pub const LINK: &str = "validation";

/// GPU timings are the median of this many renders.
pub const TIMING_RUNS: usize = 3;

/// The command that measures the evidence and writes the page.
pub const REGENERATE: &str = "WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture";

/// Everything the page shows that is measured.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub provenance: Provenance,
    /// The gallery, in page order.
    pub scenes: Vec<SceneEvidence>,
    pub referees: Referees,
    pub metric_probe: MetricProbe,
    pub atlas: Atlas,
    pub performance: Performance,
}

/// Where and on what the evidence was generated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    /// YYYY-MM-DD (UTC).
    pub date: String,
    pub fingerprint: Fingerprint,
    pub adapter: AdapterSummary,
    pub cpu_threads: usize,
}

/// One scene rendered by both columns and compared (decision D17).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneEvidence {
    /// The scene file's path under `docs/validation/scenes`, without
    /// `.json`; its images are `images/<name>-<kind>.png`.
    pub name: String,
    /// The scene file's revision id (hex).
    pub revision: String,
    pub geometry: Geometry,
    /// The GPU column's step tolerance (rtol = atol).
    pub gpu_tolerance: f64,
    pub comparison: Comparison,
    pub oracle_seconds: f64,
}

impl SceneEvidence {
    /// The page link of one of the scene's images.
    pub fn image(&self, kind: &str) -> String {
        format!("{LINK}/images/{}-{kind}.png", self.name)
    }

    /// The page link of the scene file.
    pub fn file(&self) -> String {
        format!("{LINK}/scenes/{}.json", self.name)
    }

    /// The scene file as cited on the page: link and short revision.
    pub fn citation(&self) -> String {
        format!(
            "[`{0}`]({0}), revision `{1}`",
            self.file(),
            &self.revision[..12]
        )
    }
}

/// (b, Darwin's α, the oracle's α, relative difference).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DarwinRow {
    pub b: f64,
    pub darwin: f64,
    pub oracle: f64,
    pub rel: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bisection {
    pub bisection: f64,
    pub exact: f64,
    pub rel: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyngeRow {
    pub radius: f64,
    pub measured_rad: f64,
    pub exact_rad: f64,
}

/// The worst relative difference of each Gyoto observable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GyotoWorst {
    pub dphi: f64,
    pub dt: f64,
    pub r_min: f64,
    pub exit_kr: f64,
    pub exit_kphi: f64,
}

impl GyotoWorst {
    pub fn all(&self) -> [f64; 5] {
        [self.dphi, self.dt, self.r_min, self.exit_kr, self.exit_kphi]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gyoto {
    pub escaped: usize,
    pub captured: usize,
    pub worst_rel: GyotoWorst,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bruneton {
    pub samples: usize,
    pub worst_abs_stored_rad: f64,
    pub worst_rel_reference: f64,
}

/// The oracle against its referees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Referees {
    pub darwin: Vec<DarwinRow>,
    pub critical_impact_parameter: Bisection,
    pub synge: Vec<SyngeRow>,
    pub gyoto: Gyoto,
    pub bruneton: Bruneton,
}

impl Referees {
    pub fn darwin_worst(&self) -> f64 {
        self.darwin.iter().fold(0.0, |m, r| worst(m, r.rel))
    }

    pub fn synge_worst(&self) -> f64 {
        self.synge.iter().fold(0.0, |m, r| {
            worst(m, acceptance::relative(r.measured_rad, r.exact_rad))
        })
    }

    pub fn gyoto_worst(&self) -> f64 {
        self.gyoto.worst_rel.all().into_iter().fold(0.0, worst)
    }
}

/// The WGSL metric against the f64 metric.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetricProbe {
    pub points: usize,
    pub g: f64,
    pub g_inv: f64,
    pub accel: f64,
}

/// One size of the speed table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    pub width: u32,
    pub height: u32,
    pub gpu_tolerance: f64,
    pub gpu_seconds: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Performance {
    /// The black-hole scene at each size.
    pub rows: Vec<Timing>,
    /// The oracle's 320×180 black-hole render, for the sentence below the
    /// table.
    pub oracle_seconds: f64,
    pub oracle_tolerance: f64,
    pub oracle_mean_steps: f64,
    pub gpu_mean_steps: f64,
    pub gpu_tolerance: f64,
}

/// The larger of `m` and `v`, a NaN counting as infinite: `f64::max`
/// ignores a NaN, which would let a broken measurement vanish from a worst
/// case and pass its gate.
pub fn worst(m: f64, v: f64) -> f64 {
    if v.is_nan() { f64::INFINITY } else { m.max(v) }
}

/// 10ⁿ with a superscript exponent.
fn power_of_ten(n: i32) -> String {
    const SUPERSCRIPT: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let exponent: String = n
        .to_string()
        .chars()
        .map(|c| c.to_digit(10).map_or('⁻', |d| SUPERSCRIPT[d as usize]))
        .collect();
    format!("10{exponent}")
}

/// Two significant digits; scientific (×10ⁿ) below 10⁻³.
pub fn sci(x: f64) -> String {
    if x == 0.0 {
        return "0".to_owned();
    }
    if !x.is_finite() {
        return if x.is_nan() { "NaN" } else { "∞" }.to_owned();
    }
    if (1e-3..1e5).contains(&x.abs()) {
        return format!("{}", (x * 1e4).round() / 1e4);
    }
    let mut exponent = x.abs().log10().floor() as i32;
    let mut mantissa = x / 10f64.powi(exponent);
    if mantissa.abs() >= 9.95 {
        exponent += 1;
        mantissa /= 10.0;
    }
    // A setting such as 1e-12 is an exact power of ten: 10⁻¹², not 1.0×10⁻¹².
    if (mantissa - 1.0).abs() < 1e-9 {
        return power_of_ten(exponent);
    }
    format!("{mantissa:.1}×{}", power_of_ten(exponent))
}

/// An exact power of ten as 10ⁿ (a radius such as 10³ M); anything else as
/// [`sci`] prints it.
pub fn decade(x: f64) -> String {
    let n = x.log10().round() as i32;
    if x > 0.0 && 10f64.powi(n) == x {
        power_of_ten(n)
    } else {
        sci(x)
    }
}

/// A duration in seconds as milliseconds below one second.
pub fn seconds(s: f64) -> String {
    if s < 1.0 {
        format!("{:.1} ms", s * 1e3)
    } else {
        format!("{s:.2} s")
    }
}

/// The table of one scene's comparison: the judged and critical regions,
/// then the whole image.
pub fn comparison_tables(s: &SceneEvidence, cpu_threads: usize) -> String {
    let c = &s.comparison;
    let (j, k) = (&c.judged, &c.critical);
    let has_mask = s.geometry.mass > 0.0;
    let cell = |judged: String, critical: String| {
        if has_mask {
            format!("{judged} | {critical}")
        } else {
            format!("{judged} | none")
        }
    };
    let mut b = format!(
        "| Measure | Outside the mask: displacement judged | Critical mask (r < {} M): displacement for information |\n|---|---|---|\n",
        sci(3.0 * (1.0 + acceptance::EPSILON_CRIT))
    );
    b += &format!(
        "| Pixels | {} | {} |\n",
        j.pixels,
        if has_mask {
            format!(
                "{} ({:.2} % of the image)",
                k.pixels,
                100.0 * c.critical_fraction()
            )
        } else {
            "none: flat space has no photon sphere".to_owned()
        }
    );
    let disp = |t: &acceptance::Stats| {
        if t.sky == 0 {
            "no sky pixels".to_owned()
        } else {
            format!(
                "{} / {} / {} px",
                sci(t.displacement_max_px),
                sci(t.displacement_p99_px),
                sci(t.displacement_median_px)
            )
        }
    };
    b += &format!(
        "| Sky displacement: max / 99th percentile / median | {} |\n",
        cell(disp(j), disp(k))
    );
    // An empty region has no differences to report, not zero ones.
    let rels = |t: &acceptance::Stats| {
        if t.sky == 0 {
            "no sky pixels".to_owned()
        } else {
            format!(
                "{} / {}",
                sci(t.travel_time_max_rel),
                sci(t.frequency_ratio_max_rel)
            )
        }
    };
    let colours = |t: &acceptance::Stats| {
        if t.pixels == 0 {
            "no pixels".to_owned()
        } else {
            t.colour_differences.to_string()
        }
    };
    b += &format!(
        "| Travel time / frequency ratio: largest relative difference | {} |\n",
        cell(rels(j), rels(k))
    );
    b += &format!(
        "| Pixels whose colour differs | {} |\n",
        cell(colours(j), colours(k))
    );
    b += "\n| Whole image | |\n|---|---|\n";
    b += &format!(
        "| Class flips: judged / where the oracle's class edge moved by less than a pixel ({} edge pixels) | {} / {} |\n",
        c.flips.boundary_pixels, c.flips.judged, c.flips.edge_moved
    );
    b += &format!(
        "| Rays that failed in both columns (a failure class, never an agreement) | {} |\n",
        c.failed
    );
    b += &format!(
        "| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | {} / {} |\n",
        sci(c.oracle_max_null_drift),
        sci(c.gpu_max_null_drift)
    );
    b += &format!(
        "| Mean steps per ray: oracle / GPU | {:.0} / {:.0} |\n",
        c.oracle_mean_steps, c.gpu_mean_steps
    );
    b += &format!(
        "| GPU step tolerance ([chosen from the pixel size](#image-size-and-tolerance)) | {} |\n",
        sci(s.gpu_tolerance)
    );
    b += &format!(
        "| Oracle render time ({cpu_threads} CPU threads) | {} |\n",
        seconds(s.oracle_seconds)
    );
    b += &format!("| Scene file | {} |\n", s.citation());
    b
}

/// A gallery scene's block: the stills, the heatmaps and the tables.
pub fn scene_block(s: &SceneEvidence, cpu_threads: usize) -> String {
    let img = |kind: &str, alt: &str| format!("![{alt}]({})", s.image(kind));
    let mut b = String::new();
    b += "| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |\n|:---:|:---:|:---:|\n";
    b += &format!(
        "| {} | {} | {} |\n",
        img("oracle", "oracle still"),
        img("gpu", "GPU still"),
        img("heatmap", "displacement heatmap")
    );
    b += &format!(
        "| **Travel-time difference** | **Frequency-ratio difference** | |\n| {} | {} | |\n\n",
        img("travel-time", "travel-time difference heatmap"),
        img("frequency", "frequency-ratio difference heatmap")
    );
    b += &comparison_tables(s, cpu_threads);
    b
}

fn referees_block(r: &Referees) -> String {
    let mut t = String::from(
        "| Referee | What agrees | Measured | Test gate | Test |\n|---|---|---|---|---|\n",
    );
    t += &format!(
        "| Darwin's exact deflection | deflection α on {} rays, b from b_c(1 + 10⁻³) to 1000 M | {} (largest relative difference) | 10⁻⁶ (guard 10⁻⁸) | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        r.darwin.len(),
        sci(r.darwin_worst())
    );
    let bc = &r.critical_impact_parameter;
    t += &format!(
        "| Critical impact parameter b_c = 3√3 M | capture/escape boundary by bisection: {:.10} M vs {:.10} M | {} | 10⁻³ (guard 10⁻⁸) | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        bc.bisection,
        bc.exact,
        sci(bc.rel)
    );
    t += &format!(
        "| Synge's shadow edge | shadow radius seen by a static camera at r = {}: {} | {} | 10⁻⁸ | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        r.synge
            .iter()
            .map(|s| s.radius.to_string())
            .collect::<Vec<_>>()
            .join(", ")
            + " M",
        r.synge
            .iter()
            .map(|s| format!("{:.4}° at {} M", s.measured_rad.to_degrees(), s.radius))
            .collect::<Vec<_>>()
            .join(", "),
        sci(r.synge_worst())
    );
    t += &format!(
        "| Gyoto probe rays | {} escaped rays (swept azimuth, travel time, periapsis, exit momentum) and {} captured rays (class) | {} (worst over the five observables) | 10⁻⁶ (guard 10⁻⁸) | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |\n",
        r.gyoto.escaped,
        r.gyoto.captured,
        sci(r.gyoto_worst())
    );
    t += &format!(
        "| Bruneton's deflection table | Δ(e, u) at {} table nodes | {} relative to the mpmath value of each node; {} rad from the stored float32 values | 10⁻⁶; 3×10⁻⁵ rad | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |\n",
        r.bruneton.samples,
        sci(r.bruneton.worst_rel_reference),
        sci(r.bruneton.worst_abs_stored_rad)
    );
    t += "| Dop853 (Hairer's 8th-order integrator) | the same geodesic equation integrated independently through periapsis and through the horizon | gate only, not re-measured here | 10⁻¹⁰ | [`dop853_referee.rs`](../crates/geodesic/tests/dop853_referee.rs) |\n";
    t += "| SymPy and the Catalogue of Spacetimes | metric, inverse, all 40 Christoffel symbols and the acceleration at sample points | gate only, not re-measured here | 10⁻¹⁰ | [`sympy_referee.rs`](../crates/metric/tests/sympy_referee.rs), [`referee/`](../referee/README.md) |\n";
    t
}

fn metric_probe_block(p: &MetricProbe) -> String {
    format!(
        "| Quantity | Largest relative error, {} points |\n|---|---|\n| metric g_μν | {} |\n| inverse g^μν | {} |\n| geodesic acceleration −Γ^μ_αβ k^α k^β | {} |\n",
        p.points,
        sci(p.g),
        sci(p.g_inv),
        sci(p.accel)
    )
}

fn performance_block(p: &Performance, cpu_threads: usize) -> String {
    let mut b = format!(
        "| Image | Rays | GPU step tolerance | GPU column (median of {TIMING_RUNS}) | GPU rays per second |\n|---|---:|---:|---:|---:|\n",
    );
    for t in &p.rows {
        let rays = u64::from(t.width) * u64::from(t.height);
        b += &format!(
            "| {}×{} | {rays} | {} | {} | {:.1} million |\n",
            t.width,
            t.height,
            sci(t.gpu_tolerance),
            seconds(t.gpu_seconds),
            rays as f64 / t.gpu_seconds / 1e6
        );
    }
    b += &format!(
        "\nThe f64 oracle renders the 320×180 image in {} on {cpu_threads} CPU threads ({:.0} steps per ray on average against the GPU's {:.0}: its tolerance is {}, the GPU's {}).\n",
        seconds(p.oracle_seconds),
        p.oracle_mean_steps,
        p.gpu_mean_steps,
        sci(p.oracle_tolerance),
        sci(p.gpu_tolerance)
    );
    b
}

fn provenance_block(p: &Provenance) -> String {
    let f = &p.fingerprint;
    let mut b = format!(
        "Generated on {} from commit [`{}`]({}/commit/{}){} on {} ({}, {}) with {} CPU threads, by\n\n```sh\n{REGENERATE}\n```\n\n",
        p.date,
        &f.commit[..12],
        html::REPOSITORY,
        f.commit,
        if f.dirty {
            " plus uncommitted changes"
        } else {
            ""
        },
        p.adapter.name,
        p.adapter.backend,
        p.adapter.device_type,
        p.cpu_threads
    );
    b += "<details><summary>Evidence fingerprint (decision D18)</summary>\n\n| Path | Git tree |\n|---|---|\n";
    for (path, hash) in &f.trees {
        b += &format!("| `{path}` | `{hash}` |\n");
    }
    b += "\n</details>\n";
    b
}

/// The deflection chart: Darwin's curve, the oracle's probe rays and the
/// weak-field limit.
pub fn darwin_deflection_chart(r: &Referees) -> Chart {
    let mass = 1.0;
    let bc = referee::critical_impact_parameter(mass);
    let first = bc * (1.0 + 1e-3);
    Chart {
        title: "Deflection of light by a Schwarzschild black hole".into(),
        x_label: "impact parameter b (M)".into(),
        y_label: "deflection angle α (rad)".into(),
        series: vec![
            Series {
                label: "Darwin's exact formula".into(),
                colour: "#1f77b4",
                style: Style::Line,
                points: (0..200)
                    .map(|i| {
                        let b = first * (1000.0 / first).powf(f64::from(i) / 199.0);
                        (b, referee::darwin_deflection(b, mass).unwrap_or(f64::NAN))
                    })
                    .collect(),
            },
            Series {
                label: "oracle probe rays".into(),
                colour: "#d62728",
                style: Style::Markers,
                points: r.darwin.iter().map(|d| (d.b, d.oracle)).collect(),
            },
            Series {
                label: "weak-field limit 4M/b".into(),
                colour: "#7f7f7f",
                style: Style::Line,
                points: vec![(5.2, 4.0 / 5.2), (1000.0, 4.0 / 1000.0)],
            },
        ],
        references: vec![],
        verticals: vec![],
        legend: Legend::TopRight,
    }
}

/// The oracle's relative difference from Darwin per probe ray.
pub fn darwin_residual_chart(r: &Referees) -> Chart {
    Chart {
        title: "Oracle against Darwin: relative difference".into(),
        x_label: "impact parameter b (M)".into(),
        y_label: "|α_oracle − α_Darwin| / α_Darwin".into(),
        series: vec![Series {
            label: "oracle probe rays".into(),
            colour: "#d62728",
            style: Style::Markers,
            points: r.darwin.iter().map(|d| (d.b, d.rel.max(1e-16))).collect(),
        }],
        references: vec![
            Reference {
                label: "test gate 10⁻⁶".into(),
                colour: "#d62728",
                y: 1e-6,
            },
            Reference {
                label: "regression guard 10⁻⁸".into(),
                colour: "#ff7f0e",
                y: 1e-8,
            },
        ],
        verticals: vec![],
        legend: Legend::TopLeft,
    }
}

impl Evidence {
    /// Every generated block of the page, by name.
    pub fn blocks(&self) -> Vec<(String, String)> {
        let threads = self.provenance.cpu_threads;
        let mut blocks: Vec<(String, String)> = self
            .scenes
            .iter()
            .map(|s| (format!("scene-{}", s.name), scene_block(s, threads)))
            .collect();
        blocks.push(("referees".into(), referees_block(&self.referees)));
        blocks.push((
            "metric-probe".into(),
            metric_probe_block(&self.metric_probe),
        ));
        blocks.extend(self.atlas.blocks(threads));
        blocks.push((
            "performance".into(),
            performance_block(&self.performance, threads),
        ));
        blocks.push(("provenance".into(), provenance_block(&self.provenance)));
        blocks
    }

    /// Every chart, as (path under `docs/validation/images`, SVG).
    pub fn charts(&self) -> Vec<(String, String)> {
        let mut charts = vec![
            (
                "darwin-deflection.svg".to_owned(),
                crate::chart::render(&darwin_deflection_chart(&self.referees)),
            ),
            (
                "darwin-residual.svg".to_owned(),
                crate::chart::render(&darwin_residual_chart(&self.referees)),
            ),
            (
                "heatmap-legend.svg".to_owned(),
                crate::heatmap::legend_svg(),
            ),
            (
                "relative-legend.svg".to_owned(),
                crate::heatmap::relative_legend_svg(),
            ),
            (
                "stability-legend.svg".to_owned(),
                crate::heatmap::stability_legend_svg(),
            ),
        ];
        charts.extend(self.atlas.charts());
        charts
    }

    /// Every scene file the evidence was rendered from: (name, revision),
    /// by name. A file rendered twice (the gallery's black-hole scene is
    /// also the size row's 320×180) is listed once; one name recorded with
    /// two revisions is listed twice, so it matches no file list.
    pub fn scene_revisions(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .scenes
            .iter()
            .map(|s| (s.name.clone(), s.revision.clone()))
            .chain(self.atlas.scene_revisions())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// The claims the page makes about its numbers, checked: every failed
    /// claim, described. The GPU test asserts this on fresh measurements;
    /// CI asserts it on the committed data.
    pub fn failed_claims(&self) -> Vec<String> {
        let mut failed = Vec::new();
        for s in &self.scenes {
            if !s.comparison.accepted() {
                failed.push(format!(
                    "{}: the GPU column misses the acceptance line: {:?}",
                    s.name, s.comparison
                ));
            }
        }
        let r = &self.referees;
        let checks = [
            ("Darwin", r.darwin_worst(), 1e-6),
            ("b_c", r.critical_impact_parameter.rel, 1e-3),
            ("Synge", r.synge_worst(), 1e-8),
            ("Gyoto", r.gyoto_worst(), 1e-6),
            ("Bruneton reference", r.bruneton.worst_rel_reference, 1e-6),
            ("Bruneton stored", r.bruneton.worst_abs_stored_rad, 3e-5),
            ("metric probe g", self.metric_probe.g, 1e-5),
            ("metric probe g_inv", self.metric_probe.g_inv, 1e-5),
            ("metric probe accel", self.metric_probe.accel, 1e-5),
        ];
        for (what, value, gate) in checks {
            if !(value < gate) {
                failed.push(format!("{what}: {value:e} is not below {gate:e}"));
            }
        }
        for s in &self.scenes {
            let chosen = tolerance::choose(&s.geometry).tolerance;
            if s.gpu_tolerance != chosen {
                failed.push(format!(
                    "{}: rendered at tolerance {:e}, the pixel size calls for {chosen:e}",
                    s.name, s.gpu_tolerance
                ));
            }
            let (angle, bound) = (
                s.comparison.judged.angle_max_rad,
                tolerance::edge_error(s.gpu_tolerance),
            );
            if s.geometry.mass > 0.0 && !(angle <= bound) {
                failed.push(format!(
                    "{}: judged angular error {angle:e} rad exceeds the law's {bound:e}",
                    s.name
                ));
            }
        }
        failed.extend(self.atlas.failed_claims());
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Value: protects=the numbers the evidence page prints: settings that are exact powers of ten read 10⁻¹², measurements keep one decimal, mid-range values print plainly, a mantissa that rounds up carries into the exponent, and a broken measurement prints as such; fails_when=sci() changes format; why_new=moved from the GPU-gated page test with the formatters; seam=none; no_claim=the page's other formatting
    #[test]
    fn sci_prints_the_page_numbers() {
        assert_eq!(sci(1e-12), "10⁻¹²");
        assert_eq!(sci(2.5e-7), "2.5×10⁻⁷");
        assert_eq!(sci(9.96e-5), "1.0×10⁻⁴");
        assert_eq!(sci(1.00001e-5), "1.0×10⁻⁵");
        assert_eq!(sci(3.15), "3.15");
        assert_eq!(sci(0.0), "0");
        assert_eq!(sci(f64::INFINITY), "∞");
        assert_eq!(sci(f64::NAN), "NaN");
        assert_eq!(decade(1e3), "10³");
        assert_eq!(decade(1e5), "10⁵");
        assert_eq!(decade(2e3), "2000");
        assert_eq!(seconds(0.2365), "236.5 ms");
        assert_eq!(seconds(38.9), "38.90 s");
    }

    #[test]
    fn worst_counts_a_nan_as_infinite() {
        assert_eq!(worst(1.0, 2.0), 2.0);
        assert_eq!(worst(2.0, 1.0), 2.0);
        assert_eq!(worst(1.0, f64::NAN), f64::INFINITY);
    }
}
