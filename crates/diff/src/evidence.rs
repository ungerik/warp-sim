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

/// GPU timings are the fastest of this many renders: anything else running
/// on the machine (a browser, the window server sharing the GPU) only ever
/// adds time, and regenerations on one machine differed by up to 2.3× in
/// the median.
pub const TIMING_RUNS: usize = 5;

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

/// The failure of the error atlas's law at one measurement: `what`'s
/// largest judged angular error `angle` exceeds K · tol + F at `tolerance`.
pub fn law_failure(what: &str, tolerance: f64, angle: f64) -> String {
    format!(
        "{what}: judged angular error {angle:e} rad exceeds the law's {:e} at tolerance {tolerance:e}",
        tolerance::edge_error(tolerance)
    )
}

impl SceneEvidence {
    /// (tolerance, largest judged angular error) where the error atlas's
    /// law applies: in curved space (flat space has no photon sphere).
    pub fn law_point(&self) -> Option<(f64, f64)> {
        (self.geometry.mass > 0.0)
            .then_some((self.gpu_tolerance, self.comparison.judged.angle_max_rad))
    }

    /// The tolerance claim every rendered scene makes: rendered at the
    /// tolerance its pixel size calls for; its failure, described.
    pub fn tolerance_failure(&self) -> Option<String> {
        tolerance::mismatch(self.gpu_tolerance, &self.geometry).map(|chosen| {
            format!(
                "{}: rendered at tolerance {:e}, the pixel size calls for {chosen:e}",
                self.name, self.gpu_tolerance
            )
        })
    }

    /// The coverage claim every rendered scene makes: every pixel of the
    /// frame compared, judged or critical; its failure, described.
    pub fn coverage_failure(&self) -> Option<String> {
        let c = &self.comparison;
        let pixels = self.geometry.width as usize * self.geometry.height as usize;
        let compared = c.judged.pixels + c.critical.pixels;
        (compared != pixels || c.pixels != pixels).then(|| {
            format!(
                "{}: {compared} pixels compared of the frame's {pixels}",
                self.name
            )
        })
    }

    /// The claims every rendered scene makes, checked: every pixel compared,
    /// the tolerance claim, and the law where it applies.
    pub fn failed_claims(&self) -> Vec<String> {
        let law = self
            .law_point()
            .filter(|&(tol, angle)| !(angle <= tolerance::edge_error(tol)))
            .map(|(tol, angle)| law_failure(&self.name, tol, angle));
        self.coverage_failure()
            .into_iter()
            .chain(self.tolerance_failure())
            .chain(law)
            .collect()
    }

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

/// Thin-disk equatorial crossing radius on Schwarzschild probe rays against
/// the closed-form elliptic integral (`oracle::referee::schwarzschild_disk_crossing_radius`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiskCrossing {
    pub rays: usize,
    pub worst_rel: f64,
}

/// The oracle against its referees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Referees {
    pub darwin: Vec<DarwinRow>,
    pub critical_impact_parameter: Bisection,
    pub synge: Vec<SyngeRow>,
    pub gyoto: Gyoto,
    pub bruneton: Bruneton,
    pub disk_crossing: DiskCrossing,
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
    let mask_r = if has_mask {
        s.geometry.critical_radius()
    } else {
        3.0 * (1.0 + acceptance::EPSILON_CRIT)
    };
    let has_disk = j.disk.is_some() || k.disk.is_some();
    let mut b = if has_disk {
        format!(
            "| Measure | Outside the mask: judged | Critical mask (r < {} M): for information |\n|---|---|---|\n",
            sci(mask_r)
        )
    } else {
        format!(
            "| Measure | Outside the mask: displacement judged | Critical mask (r < {} M): displacement for information |\n|---|---|---|\n",
            sci(mask_r)
        )
    };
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
    if j.disk.is_some() || k.disk.is_some() {
        let disk_rel = |t: &acceptance::Stats| match &t.disk {
            None => "no disk pixels".to_owned(),
            Some(d) => format!(
                "{} / {} / {}",
                sci(d.crossing_max_rel),
                sci(d.crossing_p99_rel),
                sci(d.crossing_median_rel)
            ),
        };
        b += &format!(
            "| First disk crossing radius: max / 99th percentile / median (relative) | {} |\n",
            cell(disk_rel(j), disk_rel(k))
        );
    }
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
    if c.disk_pixels > 0 {
        b += &format!(
            "| Accretion-disk pixels (`DISK` in both columns) | {} ({:.2} % of the image) |\n",
            c.disk_pixels,
            100.0 * c.disk_pixels as f64 / c.pixels.max(1) as f64
        );
    }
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

/// The table row of a scene's oracle still, GPU still and displacement
/// heatmap, with its header.
pub fn image_row(s: &SceneEvidence) -> String {
    let img = |kind: &str, alt: &str| format!("![{alt}]({})", s.image(kind));
    format!(
        "| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |\n|:---:|:---:|:---:|\n| {} | {} | {} |\n",
        img("oracle", "oracle still"),
        img("gpu", "GPU still"),
        img("heatmap", "displacement heatmap")
    )
}

/// A gallery scene's block: the stills, the heatmaps and the tables.
pub fn scene_block(s: &SceneEvidence, cpu_threads: usize) -> String {
    let img = |kind: &str, alt: &str| format!("![{alt}]({})", s.image(kind));
    let mut b = image_row(s);
    b += &format!(
        "| **Travel-time difference** | **Frequency-ratio difference** | |\n| {} | {} | |\n\n",
        img("travel-time", "travel-time difference heatmap"),
        img("frequency", "frequency-ratio difference heatmap")
    );
    b += &comparison_tables(s, cpu_threads);
    b
}

/// The referees' test gates: the page states them and
/// [`Evidence::failed_claims`] checks them, from these constants. The
/// referee tests that enforce them (crates/oracle/tests/referees.rs and
/// external_fixtures.rs, crates/render/tests/gpu.rs for the metric probe)
/// hold the same values; change both together.
pub const DARWIN_GATE: f64 = 1e-6;
pub const CRITICAL_IMPACT_PARAMETER_GATE: f64 = 1e-3;
pub const SYNGE_GATE: f64 = 1e-8;
pub const GYOTO_GATE: f64 = 1e-6;
pub const BRUNETON_REFERENCE_GATE: f64 = 1e-6;
/// Radians: the stored table holds float32 values.
pub const BRUNETON_STORED_GATE: f64 = 3e-5;
/// Relative crossing-radius gate for Schwarzschild thin-disk probe rays.
pub const DISK_CROSSING_GATE: f64 = 1e-6;
/// The metric probe's gate on g, g⁻¹ and the acceleration (f32 against f64).
pub const METRIC_PROBE_GATE: f64 = 1e-5;
/// The regression guard the oracle's referee tests keep below the gates.
const REFEREE_GUARD: f64 = 1e-8;

fn referees_block(r: &Referees) -> String {
    let mut t = String::from(
        "| Referee | What agrees | Measured | Test gate | Test |\n|---|---|---|---|---|\n",
    );
    t += &format!(
        "| Darwin's exact deflection | deflection α on {} rays, b from b_c(1 + 10⁻³) to 1000 M | {} (largest relative difference) | {} (guard {}) | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        r.darwin.len(),
        sci(r.darwin_worst()),
        decade(DARWIN_GATE),
        decade(REFEREE_GUARD)
    );
    let bc = &r.critical_impact_parameter;
    t += &format!(
        "| Critical impact parameter b_c = 3√3 M | capture/escape boundary by bisection: {:.10} M vs {:.10} M | {} | {} (guard {}) | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        bc.bisection,
        bc.exact,
        sci(bc.rel),
        decade(CRITICAL_IMPACT_PARAMETER_GATE),
        decade(REFEREE_GUARD)
    );
    t += &format!(
        "| Synge's shadow edge | shadow radius seen by a static camera at r = {}: {} | {} | {} | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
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
        sci(r.synge_worst()),
        decade(SYNGE_GATE)
    );
    t += &format!(
        "| Gyoto probe rays | {} escaped rays (swept azimuth, travel time, periapsis, exit momentum) and {} captured rays (class) | {} (worst over the five observables) | {} (guard {}) | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |\n",
        r.gyoto.escaped,
        r.gyoto.captured,
        sci(r.gyoto_worst()),
        decade(GYOTO_GATE),
        decade(REFEREE_GUARD)
    );
    t += &format!(
        "| Bruneton's deflection table | Δ(e, u) at {} table nodes | {} relative to the mpmath value of each node; {} rad from the stored float32 values | {}; {} rad | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |\n",
        r.bruneton.samples,
        sci(r.bruneton.worst_rel_reference),
        sci(r.bruneton.worst_abs_stored_rad),
        decade(BRUNETON_REFERENCE_GATE),
        decade(BRUNETON_STORED_GATE)
    );
    t += &format!(
        "| Thin-disk crossing radius | {} Schwarzschild probe rays (near side, plunging, far-side arches, n = 1 subring) against the exact elliptic integral | {} (largest relative difference) | {} (guard {}) | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        r.disk_crossing.rays,
        sci(r.disk_crossing.worst_rel),
        decade(DISK_CROSSING_GATE),
        decade(REFEREE_GUARD)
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
        "| Image | Rays | GPU step tolerance | GPU column (fastest of {TIMING_RUNS}) | GPU rays per second |\n|---|---:|---:|---:|---:|\n",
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

/// A GPU's score in a cross-vendor GPU compute benchmark (Geekbench 6
/// OpenCL), with its source, for scaling the measured times to other GPUs.
pub struct BenchmarkScore {
    /// The GPU's name as the page prints it.
    pub name: &'static str,
    pub score: f64,
    /// The source, as a Markdown link.
    pub source: &'static str,
}

/// The GPU this page's times are measured on, and what its adapter's name
/// contains: only its times are scaled.
pub const MEASURED_GPU_SCORE: BenchmarkScore = BenchmarkScore {
    name: "Apple M5 Pro",
    score: 87_000.0,
    source: "[Notebookcheck](https://www.notebookcheck.net/Apple-M5-Pro-gets-thrashed-by-Nvidia-RTX-5060-Laptop-in-OpenCL-benchmark-despite-impressive-generational-improvements.1244783.0.html)",
};
pub const MEASURED_GPU_ADAPTER: &str = "M5 Pro";

/// Two typical laptop GPUs, in any order (the page takes the faster and
/// the slower by score).
pub const LAPTOP_GPU_SCORES: [BenchmarkScore; 2] = [
    BenchmarkScore {
        name: "AMD's Radeon 780M",
        score: 32_000.0,
        source: "[NanoReview](https://nanoreview.net/en/gpu-compare/radeon-780m-vs-intel-iris-xe-graphics-g7-96eu)",
    },
    BenchmarkScore {
        name: "Intel's Iris Xe G7",
        score: 17_000.0,
        source: "[NanoReview](https://nanoreview.net/en/gpu-compare/radeon-780m-vs-intel-iris-xe-graphics-g7-96eu)",
    },
];

/// The frame rate the page calls real time.
pub const REAL_TIME_FPS: f64 = 24.0;

/// The share of the timing the verdict leaves to noise: within it of
/// [`REAL_TIME_FPS`] the page says "about real time" (regenerations on one
/// machine differ by several percent).
pub const REAL_TIME_MARGIN: f64 = 0.1;

/// Two significant digits: an estimate's precision (85, 160, 4.2).
fn roughly(x: f64) -> String {
    if !(x > 0.0 && x.is_finite()) {
        return sci(x);
    }
    let exponent = x.log10().floor() as i32 - 1;
    if exponent >= 0 {
        let step = 10f64.powi(exponent);
        format!("{}", ((x / step).round() * step) as i64)
    } else {
        format!("{:.*}", (-exponent) as usize, x)
    }
}

/// The measured full-HD and 960×540 times scaled to typical laptop GPUs by
/// the ratio of their benchmark scores (milestone 1's interactive-rates criterion, as
/// the user amended it on 2026-10-21): how fast such a GPU traces, before
/// the browser's frame pacing (the page states that separately). Only times
/// measured on the GPU the reference score belongs to are scaled.
fn laptop_estimate_block(p: &Performance, adapter: &AdapterSummary) -> String {
    let reference = &MEASURED_GPU_SCORE;
    if !adapter.name.contains(MEASURED_GPU_ADAPTER) {
        return format!(
            "**On an average laptop.** These times were measured on {}, which this page has no benchmark score for, so it estimates no other GPU.\n",
            adapter.name
        );
    }
    let timed = |size: (u32, u32)| p.rows.iter().find(|t| (t.width, t.height) == size);
    let (Some(full_hd), Some(half_hd)) = (timed((1920, 1080)), timed((960, 540))) else {
        return "**On an average laptop.** The full-HD and 960×540 times were not both measured, so the page estimates no other GPU.\n".into();
    };
    let [a, b] = &LAPTOP_GPU_SCORES;
    let (fast, slow) = if a.score >= b.score { (a, b) } else { (b, a) };
    let range = |t: &Timing| {
        let ms = |score: f64| 1e3 * t.gpu_seconds * reference.score / score;
        let (lo, hi) = (ms(fast.score), ms(slow.score));
        (
            format!("roughly {} to {} ms", roughly(lo), roughly(hi)),
            format!("{:.0} to {:.0} frames per second", 1e3 / hi, 1e3 / lo),
            1e3 / hi,
        )
    };
    let (hd_ms, hd_fps, _) = range(full_hd);
    let (half_ms, half_fps, half_slowest) = range(half_hd);
    let verdict = if half_slowest >= REAL_TIME_FPS * (1.0 + REAL_TIME_MARGIN) {
        format!(
            "both trace frames of about half of full-HD resolution in real time ({REAL_TIME_FPS:.0} frames per second or more)"
        )
    } else if half_slowest >= REAL_TIME_FPS * (1.0 - REAL_TIME_MARGIN) {
        format!(
            "frames of about half of full-HD resolution reach about real time ({REAL_TIME_FPS:.0} frames per second, within the timing's noise) on the slower and more on the faster"
        )
    } else {
        format!(
            "on the slower of them even half of full-HD resolution stays below real time ({REAL_TIME_FPS:.0} frames per second)"
        )
    };
    format!(
        "**On an average laptop.** These times were measured on the {} ({}). A cross-vendor GPU compute benchmark, Geekbench 6 OpenCL, scores it about {} ({}), {} about {} and {} about {} ({}): typical laptop GPUs are {:.1} to {:.1} times slower. Scaled by those ratios, a full-HD frame of this scene would take {hd_ms} there ({hd_fps}), and a 960×540 frame {half_ms} ({half_fps}): {verdict}.\n",
        adapter.name,
        adapter.backend,
        thousands(reference.score),
        reference.source,
        fast.name,
        thousands(fast.score),
        slow.name,
        thousands(slow.score),
        fast.source,
        reference.score / fast.score,
        reference.score / slow.score,
    )
}

/// A benchmark score with a space between thousands: 87 000.
fn thousands(score: f64) -> String {
    let n = score.round() as u64;
    if n < 10_000 {
        return n.to_string();
    }
    format!("{} {:03}", n / 1000, n % 1000)
}

fn provenance_block(p: &Provenance) -> String {
    let f = &p.fingerprint;
    let mut b = format!(
        "Generated on {} from commit [`{}`]({}/commit/{}){} on {} with {} CPU threads, by\n\n```sh\n{REGENERATE}\n```\n\n",
        p.date,
        &f.commit[..12],
        html::REPOSITORY,
        f.commit,
        if f.dirty {
            " plus uncommitted changes"
        } else {
            ""
        },
        p.adapter,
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
                label: format!("test gate {}", decade(DARWIN_GATE)),
                colour: "#d62728",
                y: DARWIN_GATE,
            },
            Reference {
                label: format!("regression guard {}", decade(REFEREE_GUARD)),
                colour: "#ff7f0e",
                y: REFEREE_GUARD,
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
        blocks.push((
            "laptop-estimate".into(),
            laptop_estimate_block(&self.performance, &self.provenance.adapter),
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
            ("Darwin", r.darwin_worst(), DARWIN_GATE),
            (
                "b_c",
                r.critical_impact_parameter.rel,
                CRITICAL_IMPACT_PARAMETER_GATE,
            ),
            ("Synge", r.synge_worst(), SYNGE_GATE),
            ("Gyoto", r.gyoto_worst(), GYOTO_GATE),
            (
                "Bruneton reference",
                r.bruneton.worst_rel_reference,
                BRUNETON_REFERENCE_GATE,
            ),
            (
                "Bruneton stored",
                r.bruneton.worst_abs_stored_rad,
                BRUNETON_STORED_GATE,
            ),
            (
                "disk crossing radius",
                r.disk_crossing.worst_rel,
                DISK_CROSSING_GATE,
            ),
            ("metric probe g", self.metric_probe.g, METRIC_PROBE_GATE),
            (
                "metric probe g_inv",
                self.metric_probe.g_inv,
                METRIC_PROBE_GATE,
            ),
            (
                "metric probe accel",
                self.metric_probe.accel,
                METRIC_PROBE_GATE,
            ),
        ];
        for (what, value, gate) in checks {
            if !(value < gate) {
                failed.push(format!("{what}: {value:e} is not below {gate:e}"));
            }
        }
        // A gate over nothing passes vacuously.
        let measured = [
            ("Darwin rays", r.darwin.len()),
            ("Synge radii", r.synge.len()),
            ("Gyoto escaped rays", r.gyoto.escaped),
            ("Gyoto captured rays", r.gyoto.captured),
            ("Bruneton table nodes", r.bruneton.samples),
            ("disk crossing rays", r.disk_crossing.rays),
            ("metric probe points", self.metric_probe.points),
            ("gallery scenes", self.scenes.len()),
            ("timings", self.performance.rows.len()),
        ];
        // The laptop estimate reads these two timings.
        for size in [(960, 540), (1920, 1080)] {
            if !self
                .performance
                .rows
                .iter()
                .any(|t| (t.width, t.height) == size)
            {
                failed.push(format!("the {}×{} timing: none measured", size.0, size.1));
            }
        }
        for (what, count) in measured {
            if count == 0 {
                failed.push(format!("{what}: none measured"));
            }
        }
        for s in &self.scenes {
            failed.extend(s.failed_claims());
        }
        // Each timing is the black-hole gallery scene at its size, at the
        // tolerance its pixel size calls for (measured without the atlas's
        // size rows too).
        match self.scenes.iter().find(|s| s.name == "black-hole") {
            Some(bh) => {
                for t in &self.performance.rows {
                    let geometry = Geometry {
                        width: t.width,
                        height: t.height,
                        ..bh.geometry
                    };
                    if let Some(chosen) = tolerance::mismatch(t.gpu_tolerance, &geometry) {
                        failed.push(format!(
                            "the {}×{} timing: timed at tolerance {:e}, the pixel size calls for {chosen:e}",
                            t.width, t.height, t.gpu_tolerance
                        ));
                    }
                }
            }
            None => failed.push("the timings: no black-hole scene to time".into()),
        }
        failed.extend(self.atlas.failed_claims());
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Value: protects=the laptop estimate on the evidence page follows the measured full-HD time (scaled by the cited benchmark ratios, a quarter of it for 960×540), uses the timed 960×540 row (not a quarter of full HD: a frame has a fixed cost), claims real time only with REAL_TIME_MARGIN to spare on the slower laptop GPU, says "about real time" within that margin and "below" under it, scales nothing measured on a GPU without a reference score, says so when the full-HD or the 960×540 time is missing, and prints a zero time without panicking; fails_when=the estimate is hand-copied again, the verdict flips on a timing's noise, another machine's times are scaled by the M5 Pro's score, or the two reasons for no estimate are mixed up; why_new=testing and maintainability review (the prose's numbers went stale at every regeneration); seam=none; no_claim=that the benchmark predicts this shader
    #[test]
    fn the_laptop_estimate_follows_the_measured_time() {
        // Full HD at `hd_seconds`, 960×540 at a quarter of it plus 1 ms (a
        // frame's fixed cost): the estimate must read the 960×540 row.
        let performance = |hd_seconds: f64| Performance {
            rows: vec![
                Timing {
                    width: 960,
                    height: 540,
                    gpu_tolerance: 5e-7,
                    gpu_seconds: hd_seconds / 4.0 + 1e-3,
                },
                Timing {
                    width: 1920,
                    height: 1080,
                    gpu_tolerance: 1.7e-7,
                    gpu_seconds: hd_seconds,
                },
            ],
            oracle_seconds: 0.3,
            oracle_tolerance: 1e-12,
            oracle_mean_steps: 348.0,
            gpu_mean_steps: 34.0,
            gpu_tolerance: 1e-6,
        };
        let adapter = |name: &str| AdapterSummary {
            name: name.into(),
            backend: "Metal".into(),
            device_type: "IntegratedGpu".into(),
        };
        let m5 = adapter("Apple M5 Pro");
        let page = laptop_estimate_block(&performance(0.0312), &m5);
        for part in [
            "measured on the Apple M5 Pro (Metal)",
            "scores it about 87 000",
            "2.7 to 5.1 times slower",
            "roughly 85 to 160 ms there (6 to 12 frames per second)",
            "and a 960×540 frame roughly 24 to 45 ms (22 to 42 frames per second): frames of about half of full-HD resolution reach about real time",
        ] {
            assert!(page.contains(part), "{part:?} in {page}");
        }
        let fast = laptop_estimate_block(&performance(0.025), &m5);
        assert!(
            fast.contains("both trace frames of about half of full-HD resolution in real time"),
            "{fast}"
        );
        let slow = laptop_estimate_block(&performance(0.05), &m5);
        assert!(slow.contains("stays below real time"), "{slow}");
        let no_hd = Performance {
            rows: vec![],
            ..performance(0.0312)
        };
        let none = laptop_estimate_block(&no_hd, &m5);
        assert!(none.contains("were not both measured"), "{none}");
        let mut no_half = performance(0.0312);
        no_half.rows.retain(|t| t.width != 960);
        let none = laptop_estimate_block(&no_half, &m5);
        assert!(none.contains("were not both measured"), "{none}");
        let other =
            laptop_estimate_block(&performance(0.0312), &adapter("NVIDIA GeForce RTX 4080"));
        assert!(other.contains("no benchmark score"), "{other}");
        assert!(!other.contains(" ms"), "{other}");
        assert_eq!(
            [
                roughly(84.8),
                roughly(159.7),
                roughly(4.234),
                roughly(21.2),
                roughly(0.0)
            ],
            ["85", "160", "4.2", "21", "0"]
        );
    }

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
