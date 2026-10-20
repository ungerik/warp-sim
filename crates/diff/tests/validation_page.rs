//! The evidence behind `docs/validation.md`, measured and checked on every
//! local GPU run and written into the page on request (decision D7 B: the
//! GPU evidence is produced on the development machine and committed).
//!
//! ```sh
//! WARP_GPU_TESTS=1 cargo test -p diff --test validation_page            # measure and check
//! WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture
//! ```
//!
//! The second form also writes the scene files, stills, heatmaps, charts and
//! `docs/validation/data.json`, refills the page's generated blocks and
//! renders the page as `docs/validation.html`. Tests never write tracked
//! files unasked: a plain test run must leave the tree as it found it.
//!
//! What it measures: four scenes rendered by both columns and compared as
//! decision D17 defines it; the oracle against Darwin's deflection, the
//! critical impact parameter, Synge's shadow edge, Gyoto's probe rays and
//! Bruneton's tables; the WGSL metric against the f64 metric; render times;
//! and, when writing, the black-hole scene's precision at larger sizes.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use diff::acceptance::{self, Column, Comparison, Geometry};
use diff::chart::{self, Chart, Legend, Reference, Series, Style};
use diff::{heatmap, html, page, stamp};
use geodesic::TerminationClass;
use metric::wgsl::SceneParams;
use metric::{Analytic, KerrSchildOrientation, MetricProvider, Schwarzschild, TracingDirection};
use oracle::probe::{self, Leg};
use oracle::{Camera, Job, PixelRecord, Settings, referee};
use render::{CameraRays, GpuJob, GpuSettings, Renderer, SessionOptions};
use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const PAGE: &str = "docs/validation.md";
const PAGE_HTML: &str = "docs/validation.html";
const OUT: &str = "docs/validation";
/// Paths in the page are relative to it.
const LINK: &str = "validation";
const MASS: f64 = 1.0;
/// GPU timings are the median of this many renders.
const TIMING_RUNS: usize = 3;

/// One gallery scene: its file name, its camera, and what it is for.
struct Spec {
    name: &'static str,
    black_hole: bool,
    position: [f64; 3],
    look_at: [f64; 3],
    vertical_fov_deg: f64,
}

const SCENES: [Spec; 4] = [
    Spec {
        name: "flat",
        black_hole: false,
        position: [0.0, -30.0, 0.0],
        look_at: [0.0, 0.0, 0.0],
        vertical_fov_deg: 60.0,
    },
    Spec {
        name: "black-hole",
        black_hole: true,
        position: [0.0, -30.0, 0.0],
        look_at: [0.0, 0.0, 0.0],
        vertical_fov_deg: 60.0,
    },
    Spec {
        name: "photon-sphere",
        black_hole: true,
        position: [0.0, -3.0, 0.0],
        look_at: [1.0, -3.0, 0.0],
        vertical_fov_deg: 100.0,
    },
    Spec {
        name: "near-horizon",
        black_hole: true,
        position: [0.0, -2.1, 0.0],
        look_at: [0.0, -10.0, 0.0],
        vertical_fov_deg: 120.0,
    },
];

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

/// The scene file of a spec (pretty JSON, schema version 1).
fn scene_file(spec: &Spec, width: u32, height: u32) -> String {
    let entities = if spec.black_hole {
        json!([{ "kind": "black_hole", "id": "bh", "mass": MASS, "spin": 0.0, "position": [0.0, 0.0, 0.0] }])
    } else {
        json!([])
    };
    let oracle_settings = Settings::default();
    let scene = json!({
        "schema_version": 1,
        "name": spec.name,
        "entities": entities,
        "camera": {
            "model": "pinhole",
            "time": 0.0,
            "position": spec.position,
            "look_at": spec.look_at,
            "up": [0.0, 0.0, 1.0],
            "vertical_fov_deg": spec.vertical_fov_deg,
            "width": width,
            "height": height,
        },
        "sky": { "r_sky": 10000.0, "pattern": "numbered_grid" },
        "oracle": {
            "rtol": oracle_settings.rtol,
            "atol": oracle_settings.atol,
            "capture_delta": oracle_settings.capture_delta,
            "max_steps": oracle_settings.max_steps,
            "null_tolerance": oracle_settings.null_tolerance,
        },
    });
    let mut text = serde_json::to_string_pretty(&scene).expect("scene serialises");
    text.push('\n');
    text
}

/// The oracle job for a scene file, mapped as `warp-sim render` maps it.
fn oracle_job(text: &str) -> (Job, String) {
    let (scene, revision) = scene::parse_with_revision(text).expect("valid scene");
    let metric = match scene.black_hole() {
        Some(bh) => Analytic::Schwarzschild { mass: bh.mass },
        None => Analytic::Minkowski,
    };
    let c = &scene.camera;
    let camera = Camera {
        position: [c.time, c.position[0], c.position[1], c.position[2]],
        forward: std::array::from_fn(|i| c.look_at[i] - c.position[i]),
        up: c.up,
        vertical_fov_deg: c.vertical_fov_deg,
        width: c.width,
        height: c.height,
    };
    let o = &scene.oracle;
    let settings = Settings {
        r_sky: scene.sky.r_sky,
        capture_delta: o.capture_delta,
        rtol: o.rtol,
        atol: o.atol,
        max_steps: o.max_steps,
        null_tolerance: o.null_tolerance,
    };
    let job = Job::new(metric, camera, settings, *revision.as_bytes()).expect("valid job");
    (job, revision.to_string())
}

fn gpu_job(job: &Job) -> GpuJob {
    let t = job.camera_tetrad();
    GpuJob {
        metric: *job.metric(),
        camera: CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: job.camera().width,
            height: job.camera().height,
        },
        r_sky: job.settings().r_sky,
        capture_delta: job.settings().capture_delta,
        length_unit: job.length_unit(),
        revision: job.revision(),
        settings: GpuSettings::default(),
    }
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// The oracle's still and records, rows shared out over every CPU thread.
fn render_oracle(job: &Job) -> (Vec<PixelRecord>, Vec<u8>, Duration) {
    let (w, h) = (job.camera().width, job.camera().height);
    let rows: Vec<Mutex<Vec<PixelRecord>>> = (0..h).map(|_| Mutex::new(Vec::new())).collect();
    let next = AtomicU32::new(0);
    let start = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads() {
            s.spawn(|| {
                loop {
                    let py = next.fetch_add(1, Ordering::Relaxed);
                    if py >= h {
                        break;
                    }
                    let row = (0..w).map(|px| oracle::trace_pixel(job, px, py)).collect();
                    *rows[py as usize].lock().unwrap() = row;
                }
            });
        }
    });
    let elapsed = start.elapsed();
    let records: Vec<PixelRecord> = rows
        .into_iter()
        .flat_map(|r| r.into_inner().unwrap())
        .collect();
    let rgba = records.iter().flat_map(oracle::pixel_color).collect();
    (records, rgba, elapsed)
}

/// The GPU column's still and records (every ray read back and converted
/// with `diff::gpu_record`).
fn render_gpu(r: &Renderer, job: &Job) -> (Vec<PixelRecord>, Vec<u8>) {
    let gj = gpu_job(job);
    let mut rays = vec![None; gj.pixel_count() as usize];
    let frame = r
        .render(
            &gj,
            SessionOptions {
                read_back_rays: true,
                ..Default::default()
            },
            |batch| {
                for (i, ray) in batch.rays.into_iter().enumerate() {
                    rays[batch.offset as usize + i] = Some(ray);
                }
            },
        )
        .expect("GPU render");
    let records = rays
        .into_iter()
        .map(|ray| {
            diff::gpu_record(
                &ray.expect("read back"),
                job.metric(),
                job.camera().position[0],
            )
            .expect("known class")
        })
        .collect();
    (records, frame.rgba)
}

/// Median wall time of `runs` GPU renders of `job` as the CLI renders them
/// (colours read back; no ray readback, no diagnostics texture), after one
/// warm-up render.
fn time_gpu(r: &Renderer, job: &Job, runs: usize) -> Duration {
    let gj = gpu_job(job);
    let options = SessionOptions {
        read_diagnostics: false,
        ..Default::default()
    };
    let once = || {
        let start = Instant::now();
        r.render(&gj, options.clone(), |_| {}).expect("GPU render");
        start.elapsed()
    };
    once();
    let mut times: Vec<Duration> = (0..runs).map(|_| once()).collect();
    times.sort();
    times[runs / 2]
}

fn png(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut e = png::Encoder::new(&mut bytes, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut writer = e.write_header().expect("PNG header");
    writer.write_image_data(rgba).expect("PNG data");
    writer.finish().expect("PNG end");
    bytes
}

/// Two significant digits; scientific (×10ⁿ) below 10⁻³.
fn sci(x: f64) -> String {
    if x == 0.0 {
        return "0".to_owned();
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
    const SUPERSCRIPT: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let superscript: String = exponent
        .to_string()
        .chars()
        .map(|c| c.to_digit(10).map_or('⁻', |d| SUPERSCRIPT[d as usize]))
        .collect();
    // A setting such as 1e-12 is an exact power of ten: 10⁻¹², not 1.0×10⁻¹².
    if (mantissa - 1.0).abs() < 1e-9 {
        return format!("10{superscript}");
    }
    format!("{mantissa:.1}×10{superscript}")
}

fn seconds(d: Duration) -> String {
    let s = d.as_secs_f64();
    if s < 1.0 {
        format!("{:.1} ms", s * 1e3)
    } else {
        format!("{s:.2} s")
    }
}

/// Today's date (UTC), YYYY-MM-DD, from the system clock.
fn today() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

// ----------------------------------------------------------------------------
// Referees of the oracle (the same measurements its tests assert)

fn provider() -> metric::AnalyticProvider {
    Analytic::Schwarzschild { mass: MASS }.provider(TracingDirection::BackwardNull)
}

fn limits(r_sky: f64) -> geodesic::Limits {
    geodesic::Limits {
        r_sky,
        ..Settings::default().limits()
    }
}

/// (b, Darwin α, oracle α, relative difference) on the milestone-1 probe
/// impact parameters, observed through the exit direction with the
/// closed-form direction tails beyond r_sky (as `referees.rs` gates it).
fn darwin_rows() -> Vec<(f64, f64, f64, f64)> {
    let bc = referee::critical_impact_parameter(MASS);
    let mut bs = vec![bc * (1.0 + 1e-3)];
    bs.extend([
        5.25, 5.5, 6.0, 7.0, 8.0, 10.0, 12.0, 15.0, 20.0, 30.0, 50.0, 100.0, 200.0, 500.0, 1000.0,
    ]);
    let r_sky = Settings::default().r_sky;
    bs.into_iter()
        .map(|b| {
            let p =
                probe::trace_equatorial(&provider(), MASS, b, r_sky, Leg::Incoming, &limits(r_sky))
                    .expect("probe reaches the sky");
            assert_eq!(p.class, TerminationClass::Sky, "b = {b}");
            let alpha = p.tangent_turning + 2.0 * referee::direction_tail(b, r_sky, MASS);
            let exact = referee::darwin_deflection(b, MASS).expect("b > b_c");
            (b, exact, alpha, ((alpha - exact) / exact).abs())
        })
        .collect()
}

/// The critical impact parameter by bisection on the CAPTURED/SKY outcome.
fn bc_bisection() -> (f64, f64) {
    let captured = |b: f64| {
        let p = probe::trace_equatorial(&provider(), MASS, b, 1e4, Leg::Incoming, &limits(1e4))
            .expect("probe");
        p.class == TerminationClass::Captured
    };
    let (mut lo, mut hi) = (5.0, 5.4);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if captured(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (0.5 * (lo + hi), referee::critical_impact_parameter(MASS))
}

/// Synge's shadow edge for a static camera at `radius`: (measured, exact) in
/// radians, bisecting the camera's vertical axis.
fn synge(radius: f64) -> (f64, f64) {
    let camera = Camera {
        position: [0.0, 0.0, -radius, 0.0],
        forward: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
        vertical_fov_deg: 60.0,
        width: 64,
        height: 64,
    };
    let tan_half = (30f64).to_radians().tan();
    let job = Job::new(
        Analytic::Schwarzschild { mass: MASS },
        camera,
        Settings::default(),
        [0; 32],
    )
    .expect("job");
    let captured =
        |y: f64| oracle::trace_ray(&job, job.ray_at(0.0, y)).class == TerminationClass::Captured;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if captured(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let measured = (0.5 * (lo + hi) * tan_half).atan();
    let exact = (3.0 * 3f64.sqrt() * MASS / radius * (1.0 - 2.0 * MASS / radius).sqrt()).asin();
    (measured, exact)
}

fn fixture(path: &str) -> Value {
    let text = std::fs::read_to_string(repo().join(path)).expect("fixture");
    serde_json::from_str(&text).expect("fixture parses")
}

/// The larger of `m` and `v`, a NaN counting as infinite: `f64::max`
/// ignores a NaN, which would let a broken measurement vanish from a worst
/// case and pass its gate.
fn worst(m: f64, v: f64) -> f64 {
    if v.is_nan() { f64::INFINITY } else { m.max(v) }
}

fn rel(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        a.abs()
    } else {
        ((a - b) / b).abs()
    }
}

/// Gyoto's probe rays: (escaped rays, captured rays, worst relative
/// difference of dphi, dt, r_min, exit k^r, exit k^φ).
fn gyoto() -> (usize, usize, [f64; 5]) {
    let f = fixture("fixtures/gyoto/schwarzschild_probe_rays.json");
    let (mut escaped, mut captured, mut worst) = (0, 0, [0.0_f64; 5]);
    for ray in f["rays"].as_array().expect("rays") {
        let num = |k: &str| ray[k].as_f64().expect(k);
        let (b, r_sky) = (num("b"), num("r_sky"));
        let p = probe::trace_equatorial(&provider(), MASS, b, r_sky, Leg::Incoming, &limits(r_sky))
            .expect("probe");
        if ray["outcome"] == "captured" {
            assert_eq!(p.class, TerminationClass::Captured, "b = {b}");
            captured += 1;
            continue;
        }
        assert_eq!(p.class, TerminationClass::Sky, "b = {b}");
        escaped += 1;
        let ours = [
            p.swept_azimuth,
            p.travel_time,
            p.min_radius,
            p.exit_kr,
            p.exit_kphi,
        ];
        let theirs = ["dphi", "dt", "r_min", "exit_kr", "exit_kphi"].map(num);
        for i in 0..5 {
            worst[i] = self::worst(worst[i], rel(ours[i], theirs[i]));
        }
    }
    (escaped, captured, worst)
}

/// Bruneton's deflection table: (samples, worst |oracle − stored| in rad,
/// worst relative difference from the per-node mpmath reference).
fn bruneton() -> (usize, f64, f64) {
    let f = fixture("fixtures/bruneton/deflection_samples.json");
    let (mut n, mut stored_worst, mut reference_worst) = (0, 0.0_f64, 0.0_f64);
    for s in f["samples"].as_array().expect("samples") {
        if s["at_apsis"] == true || s["at_horizon"] == true {
            continue;
        }
        let parse = |v: &Value| {
            v.as_str()
                .expect("decimal string")
                .parse::<f64>()
                .expect("number")
        };
        let b = parse(&s["m_units"]["b"]);
        let r = parse(&s["m_units"]["r"]);
        let stored = parse(&s["deflection"]["stored"]);
        let reference = parse(&s["deflection"]["reference"]);
        let r_sky = 1e3 * r.max(b);
        let p = probe::trace_equatorial(&provider(), MASS, b, r, Leg::Outgoing, &limits(r_sky))
            .expect("outgoing ray");
        let delta = p.tangent_turning + referee::direction_tail(b, r_sky, MASS);
        stored_worst = worst(stored_worst, (delta - stored).abs());
        reference_worst = worst(
            reference_worst,
            (delta - reference).abs() / reference.abs().max(1e-6),
        );
        n += 1;
    }
    (n, stored_worst, reference_worst)
}

/// The WGSL metric module against the f64 metric at points from just outside
/// the horizon to the sky, both Kerr-Schild orientations: worst relative
/// error of g, g⁻¹ and the geodesic acceleration, and the point count.
fn metric_probe(r: &Renderer) -> ([f64; 3], usize) {
    let mut points = Vec::new();
    let mut seed = 0x5eed_u64;
    let mut unit = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    for i in 0..400 {
        let radius = 2.2 * (1e4f64 / 2.2).powf(f64::from(i) / 399.0);
        let z = 2.0 * unit() - 1.0;
        let phi = 2.0 * PI * unit();
        let s = (1.0 - z * z).sqrt();
        let n = [s * phi.cos(), s * phi.sin(), z];
        let x = [0.0, radius * n[0], radius * n[1], radius * n[2]];
        let k = [-1.5, unit() - 0.5, unit() - 0.5, unit() - 0.5];
        points.push((x.map(|v| v as f32), k.map(|v| v as f32)));
    }
    let mut worst = [0.0_f64; 3];
    for (orientation, direction) in [
        (
            KerrSchildOrientation::Outgoing,
            TracingDirection::BackwardNull,
        ),
        (
            KerrSchildOrientation::Ingoing,
            TracingDirection::ForwardTimelike,
        ),
    ] {
        let params = SceneParams::new(
            &Analytic::Schwarzschild { mass: MASS },
            direction,
            1e4,
            0.01,
            [0; 32],
        );
        let reference = Schwarzschild::new(MASS, orientation);
        for ((x, k), s) in points
            .iter()
            .zip(r.probe_metric(&params, &points).expect("probe"))
        {
            let x = x.map(f64::from);
            let k = k.map(f64::from);
            let rel_err = |a: Vec<f64>, b: Vec<f64>| {
                let scale = b.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
                a.iter()
                    .zip(&b)
                    .fold(0.0_f64, |m, (p, q)| self::worst(m, (p - q).abs()))
                    / scale
            };
            let flat32 = |m: [[f32; 4]; 4]| m.iter().flatten().map(|&v| f64::from(v)).collect();
            let flat = |m: [[f64; 4]; 4]| m.iter().flatten().copied().collect();
            worst[0] = self::worst(worst[0], rel_err(flat32(s.g), flat(reference.metric(&x))));
            worst[1] = self::worst(
                worst[1],
                rel_err(flat32(s.g_inv), flat(reference.inverse_metric(&x))),
            );
            worst[2] = self::worst(
                worst[2],
                rel_err(
                    s.accel.iter().map(|&v| f64::from(v)).collect(),
                    reference.geodesic_acceleration(&x, &k).to_vec(),
                ),
            );
        }
    }
    (worst, 2 * points.len())
}

// ----------------------------------------------------------------------------
// The page

struct SceneResult {
    name: &'static str,
    revision: String,
    comparison: Comparison,
    oracle_time: Duration,
    mass: f64,
}

fn scene_block(s: &SceneResult) -> String {
    let c = &s.comparison;
    let img = |kind: &str, alt: &str| format!("![{alt}]({LINK}/images/{}-{kind}.png)", s.name);
    let mut b = String::new();
    b += "| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |\n|:---:|:---:|:---:|\n";
    b += &format!(
        "| {} | {} | {} |\n\n",
        img("oracle", "oracle still"),
        img("gpu", "GPU still"),
        img("heatmap", "displacement heatmap")
    );
    let (j, k) = (&c.judged, &c.critical);
    let has_mask = s.mass > 0.0;
    let cell = |judged: String, critical: String| {
        if has_mask {
            format!("{judged} | {critical}")
        } else {
            format!("{judged} | none")
        }
    };
    let critical_radius = Geometry {
        width: WIDTH,
        height: HEIGHT,
        vertical_fov_deg: 1.0,
        mass: MASS,
    }
    .critical_radius();
    b += &format!(
        "| Measure | Outside the mask: displacement judged | Critical mask (r < {} M): displacement for information |\n|---|---|---|\n",
        sci(critical_radius)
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
        "| Oracle render time ({} CPU threads) | {} |\n",
        threads(),
        seconds(s.oracle_time)
    );
    b += &format!(
        "| Scene file | [`{LINK}/scenes/{}.json`]({LINK}/scenes/{}.json), revision `{}` |\n",
        s.name,
        s.name,
        &s.revision[..12]
    );
    b
}

/// The test.
#[test]
fn validation_page() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to measure the validation page");
        return;
    }
    let update = std::env::var("WARP_SIM_UPDATE_DOCS").as_deref() == Ok("1");
    let renderer =
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"));
    let r = &renderer;
    let out = repo().join(OUT);
    let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut data = serde_json::Map::new();

    // Gallery.
    let mut results = Vec::new();
    for spec in &SCENES {
        let text = scene_file(spec, WIDTH, HEIGHT);
        let (job, revision) = oracle_job(&text);
        let (oracle_records, oracle_rgba, oracle_time) = render_oracle(&job);
        let (gpu_records, gpu_rgba) = render_gpu(r, &job);
        let mass = if spec.black_hole { MASS } else { 0.0 };
        let geometry = Geometry {
            width: WIDTH,
            height: HEIGHT,
            vertical_fov_deg: spec.vertical_fov_deg,
            mass,
        };
        let (comparison, outcomes) = acceptance::compare(
            &geometry,
            Column {
                records: &oracle_records,
                rgba: &oracle_rgba,
            },
            Column {
                records: &gpu_records,
                rgba: &gpu_rgba,
            },
        );
        eprintln!("{}: {comparison:?}", spec.name);
        let img = |kind: &str| out.join(format!("images/{}-{kind}.png", spec.name));
        files.push((
            out.join(format!("scenes/{}.json", spec.name)),
            text.into_bytes(),
        ));
        files.push((img("oracle"), png(&oracle_rgba, WIDTH, HEIGHT)));
        files.push((img("gpu"), png(&gpu_rgba, WIDTH, HEIGHT)));
        files.push((
            img("heatmap"),
            png(&heatmap::rgba(&outcomes), WIDTH, HEIGHT),
        ));
        data.insert(
            spec.name.to_owned(),
            json!({ "revision": revision, "comparison": comparison, "oracle_seconds": oracle_time.as_secs_f64() }),
        );
        results.push(SceneResult {
            name: spec.name,
            revision,
            comparison,
            oracle_time,
            mass,
        });
    }
    for s in &results {
        blocks.push((format!("scene-{}", s.name), scene_block(s)));
    }
    files.push((
        out.join("images/heatmap-legend.svg"),
        heatmap::legend_svg().into_bytes(),
    ));

    // Referees of the oracle.
    let darwin = darwin_rows();
    let darwin_worst = darwin.iter().fold(0.0_f64, |m, row| worst(m, row.3));
    let (bc_estimate, bc_exact) = bc_bisection();
    let bc_rel = rel(bc_estimate, bc_exact);
    let synge_rows: Vec<(f64, f64, f64)> = [10.0, 30.0, 100.0]
        .into_iter()
        .map(|radius| {
            let (measured, exact) = synge(radius);
            (radius, measured, exact)
        })
        .collect();
    let synge_worst = synge_rows
        .iter()
        .fold(0.0_f64, |m, (_, a, b)| worst(m, rel(*a, *b)));
    let (gyoto_escaped, gyoto_captured, gyoto_worst) = gyoto();
    let (bruneton_n, bruneton_stored, bruneton_reference) = bruneton();
    let mut t = String::from(
        "| Referee | What agrees | Measured | Test gate | Test |\n|---|---|---|---|---|\n",
    );
    t += &format!(
        "| Darwin's exact deflection | deflection α on {} rays, b from b_c(1 + 10⁻³) to 1000 M | {} (largest relative difference) | 10⁻⁶ (guard 10⁻⁸) | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        darwin.len(),
        sci(darwin_worst)
    );
    t += &format!(
        "| Critical impact parameter b_c = 3√3 M | capture/escape boundary by bisection: {:.10} M vs {:.10} M | {} | 10⁻³ (guard 10⁻⁸) | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        bc_estimate,
        bc_exact,
        sci(bc_rel)
    );
    t += &format!(
        "| Synge's shadow edge | shadow radius seen by a static camera at r = 10, 30, 100 M: {} | {} | 10⁻⁸ | [`referees.rs`](../crates/oracle/tests/referees.rs) |\n",
        synge_rows
            .iter()
            .map(|(radius, measured, _)| format!("{:.4}° at {radius} M", measured.to_degrees()))
            .collect::<Vec<_>>()
            .join(", "),
        sci(synge_worst)
    );
    t += &format!(
        "| Gyoto probe rays | {} escaped rays (swept azimuth, travel time, periapsis, exit momentum) and {} captured rays (class) | {} (worst over the five observables) | 10⁻⁶ (guard 10⁻⁸) | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |\n",
        gyoto_escaped,
        gyoto_captured,
        sci(gyoto_worst.iter().fold(0.0_f64, |m, v| worst(m, *v)))
    );
    t += &format!(
        "| Bruneton's deflection table | Δ(e, u) at {} table nodes | {} relative to the mpmath value of each node; {} rad from the stored float32 values | 10⁻⁶; 3×10⁻⁵ rad | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |\n",
        bruneton_n,
        sci(bruneton_reference),
        sci(bruneton_stored)
    );
    t += "| Dop853 (Hairer's 8th-order integrator) | the same geodesic equation integrated independently through periapsis and through the horizon | gate only, not re-measured here | 10⁻¹⁰ | [`dop853_referee.rs`](../crates/geodesic/tests/dop853_referee.rs) |\n";
    t += "| SymPy and the Catalogue of Spacetimes | metric, inverse, all 40 Christoffel symbols and the acceleration at sample points | gate only, not re-measured here | 10⁻¹⁰ | [`sympy_referee.rs`](../crates/metric/tests/sympy_referee.rs), [`referee/`](../referee/README.md) |\n";
    blocks.push(("referees".into(), t));
    data.insert(
        "referees".into(),
        json!({
            "darwin": darwin.iter().map(|(b, exact, oracle, rel)| json!({"b": b, "darwin": exact, "oracle": oracle, "rel": rel})).collect::<Vec<_>>(),
            "critical_impact_parameter": {"bisection": bc_estimate, "exact": bc_exact, "rel": bc_rel},
            "synge": synge_rows.iter().map(|(radius, m, e)| json!({"radius": radius, "measured_rad": m, "exact_rad": e})).collect::<Vec<_>>(),
            "gyoto": {"escaped": gyoto_escaped, "captured": gyoto_captured, "worst_rel": {"dphi": gyoto_worst[0], "dt": gyoto_worst[1], "r_min": gyoto_worst[2], "exit_kr": gyoto_worst[3], "exit_kphi": gyoto_worst[4]}},
            "bruneton": {"samples": bruneton_n, "worst_abs_stored_rad": bruneton_stored, "worst_rel_reference": bruneton_reference},
        }),
    );

    // Darwin charts.
    let deflection = Chart {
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
                        let bc = referee::critical_impact_parameter(MASS);
                        let b = bc
                            * (1.0 + 1e-3)
                            * (1000.0 / (bc * (1.0 + 1e-3))).powf(f64::from(i) / 199.0);
                        (b, referee::darwin_deflection(b, MASS).unwrap_or(f64::NAN))
                    })
                    .collect(),
            },
            Series {
                label: "oracle probe rays".into(),
                colour: "#d62728",
                style: Style::Markers,
                points: darwin.iter().map(|(b, _, alpha, _)| (*b, *alpha)).collect(),
            },
            Series {
                label: "weak-field limit 4M/b".into(),
                colour: "#7f7f7f",
                style: Style::Line,
                points: vec![(5.2, 4.0 / 5.2), (1000.0, 4.0 / 1000.0)],
            },
        ],
        references: vec![],
        legend: Legend::TopRight,
    };
    let residual = Chart {
        title: "Oracle against Darwin: relative difference".into(),
        x_label: "impact parameter b (M)".into(),
        y_label: "|α_oracle − α_Darwin| / α_Darwin".into(),
        series: vec![Series {
            label: "oracle probe rays".into(),
            colour: "#d62728",
            style: Style::Markers,
            points: darwin
                .iter()
                .map(|(b, _, _, rel)| (*b, rel.max(1e-16)))
                .collect(),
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
        legend: Legend::TopLeft,
    };
    files.push((
        out.join("images/darwin-deflection.svg"),
        chart::render(&deflection).into_bytes(),
    ));
    files.push((
        out.join("images/darwin-residual.svg"),
        chart::render(&residual).into_bytes(),
    ));

    // The WGSL metric.
    let (probe_worst, probe_points) = metric_probe(r);
    blocks.push((
        "metric-probe".into(),
        format!(
            "| Quantity | Largest relative error, {} points |\n|---|---|\n| metric g_μν | {} |\n| inverse g^μν | {} |\n| geodesic acceleration −Γ^μ_αβ k^α k^β | {} |\n",
            probe_points,
            sci(probe_worst[0]),
            sci(probe_worst[1]),
            sci(probe_worst[2])
        ),
    ));
    data.insert(
        "metric_probe".into(),
        json!({"points": probe_points, "g": probe_worst[0], "g_inv": probe_worst[1], "accel": probe_worst[2]}),
    );

    // Performance: the black-hole scene at three sizes.
    let black_hole = SCENES
        .iter()
        .position(|s| s.name == "black-hole")
        .expect("the black-hole scene");
    let spec = &SCENES[black_hole];
    let mut perf = format!(
        "| Image | Rays | GPU column (median of {TIMING_RUNS}) | GPU rays per second |\n|---|---:|---:|---:|\n",
    );
    let mut perf_data = Vec::new();
    for (w, h) in [(320, 180), (1920, 1080), (3840, 2160)] {
        let (job, _) = oracle_job(&scene_file(spec, w, h));
        let time = time_gpu(r, &job, TIMING_RUNS);
        let rays = u64::from(w) * u64::from(h);
        let rate = rays as f64 / time.as_secs_f64();
        perf += &format!(
            "| {w}×{h} | {rays} | {} | {:.1} million |\n",
            seconds(time),
            rate / 1e6
        );
        perf_data.push(json!({"width": w, "height": h, "gpu_seconds": time.as_secs_f64()}));
    }
    let bh = &results[black_hole];
    let oracle_tolerance = Settings::default().rtol;
    let gpu_tolerance = GpuSettings::default().rtol;
    perf += &format!(
        "\nThe f64 oracle renders the {WIDTH}×{HEIGHT} image in {} on {} CPU threads ({:.0} steps per ray on average against the GPU's {:.0}: its tolerance is {}, the GPU's {}).\n",
        seconds(bh.oracle_time),
        threads(),
        bh.comparison.oracle_mean_steps,
        bh.comparison.gpu_mean_steps,
        sci(oracle_tolerance),
        sci(gpu_tolerance)
    );
    blocks.push(("performance".into(), perf));
    data.insert("performance".into(), json!(perf_data));

    // Precision against image size (information, not judged): the
    // black-hole scene at the sizes of the speed table. Measured only when
    // writing the page: the larger oracle renders take most of a minute.
    if update {
        let mut res = String::from(
            "| Image | Largest judged displacement | 99th percentile | Accepted |\n|---|---:|---:|:---:|\n",
        );
        let mut res_data = Vec::new();
        // The largest size up to which every size is accepted.
        let (mut holds, mut holds_up_to) = (true, None);
        for (w, h) in [(320, 180), (960, 540), (1920, 1080), (3840, 2160)] {
            let comparison = if (w, h) == (WIDTH, HEIGHT) {
                results[black_hole].comparison.clone()
            } else {
                let (job, _) = oracle_job(&scene_file(spec, w, h));
                let (oracle_records, oracle_rgba, _) = render_oracle(&job);
                let (gpu_records, gpu_rgba) = render_gpu(r, &job);
                let geometry = Geometry {
                    width: w,
                    height: h,
                    vertical_fov_deg: spec.vertical_fov_deg,
                    mass: MASS,
                };
                acceptance::compare(
                    &geometry,
                    Column {
                        records: &oracle_records,
                        rgba: &oracle_rgba,
                    },
                    Column {
                        records: &gpu_records,
                        rgba: &gpu_rgba,
                    },
                )
                .0
            };
            let accepted = comparison.accepted();
            holds &= accepted;
            if holds {
                holds_up_to = Some((w, h));
            }
            res += &format!(
                "| {w}×{h} | {} px | {} px | {} |\n",
                sci(comparison.judged.displacement_max_px),
                sci(comparison.judged.displacement_p99_px),
                if accepted { "yes" } else { "no" }
            );
            res_data.push(json!({"width": w, "height": h, "comparison": comparison}));
        }
        let (w, h) = holds_up_to.expect("320×180 is accepted (checked below)");
        res += &format!(
            "\nWith the GPU's default tolerance ({}) the line holds up to {w}×{h} for this scene.\n",
            sci(gpu_tolerance)
        );
        blocks.push(("resolution".into(), res));
        data.insert("resolution".into(), json!(res_data));
    }

    // Provenance.
    let print = stamp::fingerprint(&repo()).expect("git fingerprint");
    let adapter = r.adapter();
    let mut p = format!(
        "Generated on {} from commit [`{}`]({}/commit/{}){} on {} ({}, {}) with {} CPU threads, by\n\n```sh\nWARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture\n```\n\n",
        today(),
        &print.commit[..12],
        html::REPOSITORY,
        print.commit,
        if print.dirty {
            " plus uncommitted changes"
        } else {
            ""
        },
        adapter.name,
        adapter.backend,
        adapter.device_type,
        threads()
    );
    p += "<details><summary>Evidence fingerprint (decision D18)</summary>\n\n| Path | Git tree |\n|---|---|\n";
    for (path, hash) in &print.trees {
        p += &format!("| `{path}` | `{hash}` |\n");
    }
    p += "\n</details>\n";
    blocks.push(("provenance".into(), p));
    data.insert("provenance".into(), json!({"date": today(), "fingerprint": print, "adapter": adapter, "cpu_threads": threads()}));

    // The checks the page's claims rest on.
    for s in &results {
        assert!(
            s.comparison.accepted(),
            "{}: the GPU column misses the acceptance line: {:?}",
            s.name,
            s.comparison
        );
    }
    assert!(darwin_worst < 1e-6, "Darwin {darwin_worst:e}");
    assert!(bc_rel < 1e-3, "b_c {bc_rel:e}");
    assert!(synge_worst < 1e-8, "Synge {synge_worst:e}");
    assert!(
        gyoto_worst.iter().all(|w| *w < 1e-6),
        "Gyoto {gyoto_worst:?}"
    );
    assert!(
        bruneton_reference < 1e-6 && bruneton_stored < 3e-5,
        "Bruneton"
    );
    assert!(
        probe_worst.iter().all(|w| *w < 1e-5),
        "metric probe {probe_worst:?}"
    );

    if !update {
        eprintln!("measured; set WARP_SIM_UPDATE_DOCS=1 to write {PAGE}, {PAGE_HTML} and {OUT}/");
        return;
    }
    let page_path = repo().join(PAGE);
    let mut text = std::fs::read_to_string(&page_path).expect("the page exists");
    for (name, content) in &blocks {
        text = page::fill_block(&text, name, content).unwrap_or_else(|err| panic!("{err}"));
    }
    let names = page::block_names(&text);
    for name in &names {
        assert!(
            blocks.iter().any(|(b, _)| b == name),
            "the page has a block `{name}` nothing fills"
        );
    }
    files.push((repo().join(PAGE_HTML), html::page(&text).into_bytes()));
    std::fs::write(&page_path, text).expect("write the page");
    files.push((
        out.join("data.json"),
        (serde_json::to_string_pretty(&Value::Object(data)).expect("data") + "\n").into_bytes(),
    ));
    for (path, bytes) in files {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, bytes).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    }
    eprintln!("wrote {PAGE}, {PAGE_HTML} and {OUT}/");
}

// Value: protects=the numbers the evidence page prints: settings that are exact powers of ten read 10⁻¹², measurements keep one decimal, mid-range values print plainly and a mantissa that rounds up carries into the exponent; fails_when=sci() changes format; why_new=sci() runs only inside the GPU-gated page test, so CI never checked it; seam=none; no_claim=the page's other formatting
#[test]
fn sci_prints_the_page_numbers() {
    assert_eq!(sci(1e-12), "10⁻¹²");
    assert_eq!(sci(2.5e-7), "2.5×10⁻⁷");
    assert_eq!(sci(9.96e-5), "1.0×10⁻⁴");
    assert_eq!(sci(1.00001e-5), "1.0×10⁻⁵");
    assert_eq!(sci(3.15), "3.15");
    assert_eq!(sci(0.0), "0");
}
