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
//! What it measures: five gallery scenes rendered by both columns and
//! compared as decision D17 defines it; the oracle against Darwin's
//! deflection, the critical impact parameter, Synge's shadow edge, Gyoto's
//! probe rays, Bruneton's tables and the Schwarzschild thin-disk crossing
//! radius; the WGSL metric against the f64
//! metric; the error atlas (a zoomed view of the shadow's edge, distant
//! cameras, a sub-pixel camera pan, the sky-radius convergence, and the
//! black-hole scene at every sweep tolerance, at 320×180 only unless
//! writing: the larger sizes take most of a minute); render times. Every
//! number goes into a `diff::evidence::Evidence`; the page's blocks and
//! charts are what that module makes of it, and CI rebuilds them from the
//! committed `data.json` (`validation_files.rs`).

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use diff::acceptance::{self, Column, Geometry, PixelOutcome};
use diff::atlas::{
    self, Atlas, PhotonRing, RING_TOLERANCES, SKY_RADII, SWEEP_TOLERANCES, SizeRow, SkyRadiusRow,
    StabilityRow, SweepPoint, WEAK_FIELD_RADIUS, WeakFieldRow,
};
use diff::columns::{self, JobInputs};
use diff::evidence::{
    Bisection, Bruneton, DarwinRow, DiskCrossing, Evidence, Gyoto, GyotoWorst, MetricProbe,
    Performance, Provenance, Referees, SceneEvidence, SyngeRow, TIMING_RUNS, Timing, worst,
};
use diff::{heatmap, html, page, stamp, tolerance};
use geodesic::TerminationClass;
use metric::wgsl::SceneParams;
use metric::{Analytic, KerrSchildOrientation, MetricProvider, Schwarzschild, TracingDirection};
use oracle::probe::{self, Leg};
use oracle::{Camera, Job, PixelRecord, Settings, referee};
use render::{GpuSettings, Renderer, SessionOptions};
use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const PAGE: &str = "docs/validation.md";
const PAGE_HTML: &str = "docs/validation.html";
const OUT: &str = "docs/validation";
const MASS: f64 = 1.0;

/// One scene file: its name (path under `docs/validation/scenes`), its
/// camera, and whether a black hole (with optional spin and accretion disk)
/// sits at the origin.
#[derive(Clone, Debug)]
struct Spec {
    name: String,
    black_hole: bool,
    spin: f64,
    /// Optional accretion disk: `(outer_radius, temperature)` with `film_look = false`
    /// and inner radius at the prograde ISCO.
    disk: Option<(f64, f64)>,
    position: [f64; 3],
    look_at: [f64; 3],
    vertical_fov_deg: f64,
    r_sky: f64,
    width: u32,
    height: u32,
}

impl Spec {
    fn new(name: &str, black_hole: bool, position: [f64; 3], look_at: [f64; 3], fov: f64) -> Self {
        Self {
            name: name.to_owned(),
            black_hole,
            spin: 0.0,
            disk: None,
            position,
            look_at,
            vertical_fov_deg: fov,
            r_sky: 10_000.0,
            width: 320,
            height: 180,
        }
    }

    fn with_sky(mut self, r_sky: f64) -> Self {
        self.r_sky = r_sky;
        self
    }

    fn sized(&self, name: &str, width: u32, height: u32) -> Self {
        Self {
            name: name.to_owned(),
            width,
            height,
            ..self.clone()
        }
    }

    fn geometry(&self) -> Geometry {
        let mass = if !self.black_hole {
            0.0
        } else if self.spin == 0.0 {
            MASS
        } else {
            metric::kerr_outer_photon_orbit_radius(MASS, self.spin * MASS) / 3.0
        };
        Geometry {
            width: self.width,
            height: self.height,
            vertical_fov_deg: self.vertical_fov_deg,
            mass,
        }
    }

    /// The scene file (pretty JSON, schema version 1).
    fn file(&self) -> String {
        let entities = if self.black_hole {
            let mut bh = json!({
                "kind": "black_hole",
                "id": "bh",
                "mass": MASS,
                "spin": self.spin,
                "position": [0.0, 0.0, 0.0],
            });
            if let Some((outer_radius, temperature)) = self.disk {
                bh["disk"] = json!({
                    "outer_radius": outer_radius,
                    "temperature": temperature,
                    "film_look": false,
                });
            }
            json!([bh])
        } else {
            json!([])
        };
        let oracle_settings = Settings::default();
        let scene = json!({
            "schema_version": 1,
            "name": self.name.rsplit('/').next().expect("a name"),
            "entities": entities,
            "camera": {
                "model": "pinhole",
                "time": 0.0,
                "position": self.position,
                "look_at": self.look_at,
                "up": [0.0, 0.0, 1.0],
                "vertical_fov_deg": self.vertical_fov_deg,
                "width": self.width,
                "height": self.height,
            },
            "sky": { "r_sky": self.r_sky, "pattern": "numbered_grid" },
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
}

fn gallery() -> [Spec; 5] {
    [
        Spec::new("flat", false, [0.0, -30.0, 0.0], [0.0; 3], 60.0),
        Spec::new("black-hole", true, [0.0, -30.0, 0.0], [0.0; 3], 60.0),
        Spec::new(
            "photon-sphere",
            true,
            [0.0, -3.0, 0.0],
            [1.0, -3.0, 0.0],
            100.0,
        ),
        Spec::new(
            "near-horizon",
            true,
            [0.0, -2.1, 0.0],
            [0.0, -10.0, 0.0],
            120.0,
        ),
        Spec {
            spin: 0.6,
            disk: Some((20.0, 4500.0)),
            ..Spec::new(
                "accretion-disk",
                true,
                [0.0, -73.966_485_212_3, 4.446_241_709_43],
                [0.0; 3],
                16.0,
            )
        },
    ]
}

/// The black-hole scene's camera looking at the shadow's edge, which a
/// static camera at 30 M sees at Synge's angle from the hole, through a
/// narrow field of view.
fn zoom_spec() -> Spec {
    let r: f64 = 30.0;
    let edge = (3.0 * 3f64.sqrt() * MASS / r * (1.0 - 2.0 * MASS / r).sqrt()).asin();
    Spec::new(
        "photon-ring-zoom",
        true,
        [0.0, -r, 0.0],
        [r * edge.tan(), 0.0, 0.0],
        3.0,
    )
}

/// Distant cameras looking at the hole; the field of view keeps the shadow
/// at the same size in the frame.
fn far_specs() -> [(f64, Spec); 3] {
    [
        (1000.0, 3.0, 10_000.0),
        (5000.0, 0.6, 10_000.0),
        (100_000.0, 0.03, 200_000.0),
    ]
    .map(|(distance, fov, r_sky)| {
        (
            distance,
            Spec::new(
                &format!("far-{distance}"),
                true,
                [0.0, -distance, 0.0],
                [0.0; 3],
                fov,
            )
            .with_sky(r_sky),
        )
    })
}

/// The pan: the black-hole scene's camera turned about its up axis by
/// `PAN_PX_PER_FRAME` of the centre pixel's angle per frame, over
/// `PAN_FRAMES` frames (one pixel in all).
const PAN_FRAMES: usize = 9;
const PAN_PX_PER_FRAME: f64 = 0.125;

fn pan_specs() -> Vec<Spec> {
    let base = &gallery()[1];
    let delta = 2.0 * (0.5 * base.vertical_fov_deg.to_radians()).tan() / f64::from(base.height);
    let forward: [f64; 3] = std::array::from_fn(|i| base.look_at[i] - base.position[i]);
    (0..PAN_FRAMES)
        .map(|f| {
            let (sin, cos) = (f as f64 * PAN_PX_PER_FRAME * delta).sin_cos();
            let turned = [
                forward[0] * cos - forward[1] * sin,
                forward[0] * sin + forward[1] * cos,
                forward[2],
            ];
            Spec {
                name: format!("pan/frame-{f}"),
                look_at: std::array::from_fn(|i| base.position[i] + turned[i]),
                ..base.clone()
            }
        })
        .collect()
}

/// The sizes of the size row and of the speed table.
const SIZES: [(u32, u32); 4] = [(320, 180), (960, 540), (1920, 1080), (3840, 2160)];
const TIMED_SIZES: [(u32, u32); 4] = [(320, 180), (960, 540), (1920, 1080), (3840, 2160)];

fn size_spec(width: u32, height: u32) -> Spec {
    let base = &gallery()[1];
    if (width, height) == (base.width, base.height) {
        base.clone()
    } else {
        base.sized(&format!("sizes/black-hole-{width}x{height}"), width, height)
    }
}

/// The scene file's inputs, oracle job and revision, mapped as `warp-sim
/// render` maps them (`diff::columns`).
fn load(text: &str) -> (JobInputs, Job, String) {
    let (scene, revision) = scene::parse_with_revision(text).expect("valid scene");
    let inputs = columns::inputs(&scene);
    let job = columns::oracle_job(&inputs, revision).expect("valid job");
    (inputs, job, revision.to_string())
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

fn settings(tolerance: f64) -> GpuSettings {
    GpuSettings {
        rtol: tolerance,
        atol: tolerance,
        ..GpuSettings::default()
    }
}

/// The GPU column's still and records (every ray read back and converted
/// with `diff::columns::gpu_record` as its batch arrives; no diagnostics
/// texture, which the page does not show).
fn render_gpu(
    r: &Renderer,
    inputs: &JobInputs,
    job: &Job,
    tolerance: f64,
) -> (Vec<PixelRecord>, Vec<u8>) {
    let gj = columns::gpu_job_for(job, settings(tolerance));
    let mut records: Vec<Option<PixelRecord>> = vec![None; gj.pixel_count() as usize];
    let frame = r
        .render(
            &gj,
            SessionOptions {
                read_back_rays: true,
                read_diagnostics: false,
                ..Default::default()
            },
            |batch| {
                for (i, ray) in batch.rays.into_iter().enumerate() {
                    records[batch.offset as usize + i] =
                        Some(columns::gpu_record(&ray, inputs).expect("known class"));
                }
            },
        )
        .expect("GPU render");
    let records = records
        .into_iter()
        .map(|record| record.expect("read back"))
        .collect();
    (records, frame.rgba)
}

/// The fastest wall time of `runs` GPU renders of `job` as the CLI renders
/// them (colours read back; no ray readback, no diagnostics texture), after
/// one warm-up render.
fn time_gpu(r: &Renderer, job: &Job, tolerance: f64, runs: usize) -> Duration {
    let gj = columns::gpu_job_for(job, settings(tolerance));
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
    (0..runs).map(|_| once()).min().expect("at least one run")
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

/// One scene rendered by both columns and compared.
struct Rendered {
    evidence: SceneEvidence,
    oracle: Vec<PixelRecord>,
    gpu: Vec<PixelRecord>,
    outcomes: Vec<PixelOutcome>,
    oracle_rgba: Vec<u8>,
    gpu_rgba: Vec<u8>,
}

impl Rendered {
    /// The stills and the heatmaps, as (kind, PNG).
    fn images(&self, with_relative: bool) -> Vec<(&'static str, Vec<u8>)> {
        let g = &self.evidence.geometry;
        let (w, h) = (g.width, g.height);
        let mut images = vec![
            ("oracle", png(&self.oracle_rgba, w, h)),
            ("gpu", png(&self.gpu_rgba, w, h)),
            ("heatmap", png(&heatmap::rgba(&self.outcomes), w, h)),
        ];
        if with_relative {
            for (kind, field) in [
                (
                    "travel-time",
                    (|r: &PixelRecord| r.travel_time) as fn(&PixelRecord) -> f64,
                ),
                ("frequency", |r: &PixelRecord| r.frequency_ratio),
            ] {
                let values = acceptance::sky_relative(&self.oracle, &self.gpu, field);
                images.push((
                    kind,
                    png(&heatmap::relative_rgba(&self.outcomes, &values), w, h),
                ));
            }
        }
        images
    }
}

/// Renders `spec` with the oracle and with the GPU at the tolerance the
/// pixel size calls for, and compares the two.
fn render_scene(r: &Renderer, spec: &Spec) -> Rendered {
    let text = spec.file();
    let (inputs, job, revision) = load(&text);
    let geometry = spec.geometry();
    assert_eq!(columns::geometry(&inputs), geometry, "{}", spec.name);
    let tolerance = tolerance::choose(&geometry).tolerance;
    let (oracle, oracle_rgba, oracle_time) = render_oracle(&job);
    let (gpu, gpu_rgba) = render_gpu(r, &inputs, &job, tolerance);
    let (comparison, outcomes) = acceptance::compare(
        &geometry,
        Column {
            records: &oracle,
            rgba: &oracle_rgba,
        },
        Column {
            records: &gpu,
            rgba: &gpu_rgba,
        },
    );
    eprintln!("{} at {tolerance:e}: {comparison:?}", spec.name);
    Rendered {
        evidence: SceneEvidence {
            name: spec.name.clone(),
            revision,
            geometry,
            gpu_tolerance: tolerance,
            comparison,
            oracle_seconds: oracle_time.as_secs_f64(),
        },
        oracle,
        gpu,
        outcomes,
        oracle_rgba,
        gpu_rgba,
    }
}

/// One size of the black-hole scene at every sweep tolerance (and the
/// chosen one), with the closest-approach bins at the ring tolerances.
fn size_row(r: &Renderer, spec: &Spec) -> (SizeRow, Vec<Vec<(usize, f64)>>) {
    let text = spec.file();
    let (inputs, job, revision) = load(&text);
    let geometry = spec.geometry();
    let choice = tolerance::choose(&geometry);
    let (oracle, oracle_rgba, _) = render_oracle(&job);
    let mut tolerances = SWEEP_TOLERANCES.to_vec();
    if !tolerances.contains(&choice.tolerance) {
        tolerances.push(choice.tolerance);
        tolerances.sort_by(|a, b| b.total_cmp(a));
    }
    let mut sweep = Vec::new();
    let mut bins = Vec::new();
    for tol in tolerances {
        let (gpu, gpu_rgba) = render_gpu(r, &inputs, &job, tol);
        let (c, _) = acceptance::compare(
            &geometry,
            Column {
                records: &oracle,
                rgba: &oracle_rgba,
            },
            Column {
                records: &gpu,
                rgba: &gpu_rgba,
            },
        );
        eprintln!("{} at {tol:e}: {c:?}", spec.name);
        if RING_TOLERANCES.contains(&tol) {
            bins.push(atlas::bin_by_closest_approach(MASS, &oracle, &gpu));
        }
        sweep.push(SweepPoint::of(tol, &c));
    }
    (
        SizeRow {
            name: spec.name.clone(),
            revision,
            geometry,
            choice,
            sweep,
        },
        bins,
    )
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

/// The milestone-1 probe impact parameters (in M); b_c(1 + 1e-3) is first.
fn probe_impact_parameters() -> Vec<f64> {
    let bc = referee::critical_impact_parameter(MASS);
    let mut bs = vec![bc * (1.0 + 1e-3)];
    bs.extend([
        5.25, 5.5, 6.0, 7.0, 8.0, 10.0, 12.0, 15.0, 20.0, 30.0, 50.0, 100.0, 200.0, 500.0, 1000.0,
    ]);
    bs
}

fn sky_probe(b: f64, r_sky: f64) -> probe::ProbeResult {
    let p = probe::trace_equatorial(&provider(), MASS, b, r_sky, Leg::Incoming, &limits(r_sky))
        .expect("probe reaches the sky");
    assert_eq!(p.class, TerminationClass::Sky, "b = {b}, r_sky = {r_sky}");
    p
}

/// Darwin's α against the oracle's on the probe impact parameters,
/// observed through the exit direction with the closed-form direction tails
/// beyond r_sky (as `referees.rs` gates it).
fn darwin_rows() -> Vec<DarwinRow> {
    let r_sky = Settings::default().r_sky;
    probe_impact_parameters()
        .into_iter()
        .map(|b| {
            let p = sky_probe(b, r_sky);
            let alpha = p.tangent_turning + 2.0 * referee::direction_tail(b, r_sky, MASS);
            let exact = referee::darwin_deflection(b, MASS).expect("b > b_c");
            DarwinRow {
                b,
                darwin: exact,
                oracle: alpha,
                rel: ((alpha - exact) / exact).abs(),
            }
        })
        .collect()
}

/// The error atlas's sky-radius row (D16): the Darwin residual with the
/// tails beyond r_sky, on position angles and exit directions, at
/// `SKY_RADII` (as `referees.rs` gates it).
fn sky_radius_rows() -> Vec<SkyRadiusRow> {
    SKY_RADII
        .into_iter()
        .map(|r_sky| {
            let (mut position, mut direction, mut rays) = (0.0, 0.0, 0);
            for b in probe_impact_parameters()
                .into_iter()
                .filter(|&b| b < r_sky / 2.0)
            {
                let p = sky_probe(b, r_sky);
                let exact = referee::darwin_deflection(b, MASS).expect("b > b_c");
                let by_position =
                    p.swept_azimuth + 2.0 * referee::azimuth_tail(b, r_sky, MASS) - PI;
                let by_direction =
                    p.tangent_turning + 2.0 * referee::direction_tail(b, r_sky, MASS);
                position = worst(position, ((by_position - exact) / exact).abs());
                direction = worst(direction, ((by_direction - exact) / exact).abs());
                rays += 1;
            }
            SkyRadiusRow {
                r_sky,
                rays,
                position_rel: position,
                direction_rel: direction,
            }
        })
        .collect()
}

/// The critical impact parameter by bisection on the CAPTURED/SKY outcome.
fn bc_bisection() -> Bisection {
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
    let (bisection, exact) = (0.5 * (lo + hi), referee::critical_impact_parameter(MASS));
    Bisection {
        bisection,
        exact,
        rel: acceptance::relative(bisection, exact),
    }
}

/// Synge's shadow edge for a static camera at `radius`, bisecting the
/// camera's vertical axis.
fn synge(radius: f64) -> SyngeRow {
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
    SyngeRow {
        radius,
        measured_rad: (0.5 * (lo + hi) * tan_half).atan(),
        exact_rad: (3.0 * 3f64.sqrt() * MASS / radius * (1.0 - 2.0 * MASS / radius).sqrt()).asin(),
    }
}

fn fixture(path: &str) -> Value {
    let text = std::fs::read_to_string(repo().join(path)).expect("fixture");
    serde_json::from_str(&text).expect("fixture parses")
}

/// Gyoto's probe rays: escaped and captured rays and the worst relative
/// difference of each observable.
fn gyoto() -> Gyoto {
    let f = fixture("fixtures/gyoto/schwarzschild_probe_rays.json");
    let (mut escaped, mut captured, mut w) = (0, 0, [0.0_f64; 5]);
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
            w[i] = worst(w[i], acceptance::relative(ours[i], theirs[i]));
        }
    }
    Gyoto {
        escaped,
        captured,
        worst_rel: GyotoWorst {
            dphi: w[0],
            dt: w[1],
            r_min: w[2],
            exit_kr: w[3],
            exit_kphi: w[4],
        },
    }
}

/// Bruneton's deflection table: the samples, the worst |oracle − stored|
/// in rad, and the worst relative difference from the per-node mpmath
/// reference.
fn bruneton() -> Bruneton {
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
    Bruneton {
        samples: n,
        worst_abs_stored_rad: stored_worst,
        worst_rel_reference: reference_worst,
    }
}

/// Thin-disk equatorial crossing radius on Schwarzschild probe rays against
/// the closed-form elliptic integral (`oracle::tests::referees::disk_crossing_radius_matches_analytic_on_probe_rays`).
fn disk_crossing_referee() -> DiskCrossing {
    let metric = provider();
    let r_start = 50.0;
    let start_meridian = |b: f64, inc_rad: f64, downward: bool| {
        let eq = probe::equatorial_start(&metric, MASS, b, r_start, Leg::Incoming)
            .expect("probe reaches r_start");
        let (s, c) = inc_rad.sin_cos();
        let er = [0.0, -c, s];
        let et = if downward { [0.0, -s, -c] } else { [0.0, s, c] };
        let (kr, kt) = (eq.k[1], eq.k[2]);
        geodesic::RayState {
            x: [0.0, r_start * er[0], r_start * er[1], r_start * er[2]],
            k: [
                eq.k[0],
                kr * er[0] + kt * et[0],
                kr * er[1] + kt * et[1],
                kr * er[2] + kt * et[2],
            ],
        }
    };
    let mut lim = limits(1e4);
    lim.disk = Some(geodesic::Disk {
        inner_radius: 6.0,
        outer_radius: 20.0,
        spin: 0.0,
    });
    let cases: &[(f64, f64, bool, f64)] = &[
        (7.5, 25.0, true, 25.0_f64.to_radians()),
        (10.0, 40.0, true, 40.0_f64.to_radians()),
        (14.0, 55.0, true, 55.0_f64.to_radians()),
        (4.2, 20.0, true, 20.0_f64.to_radians()),
        (7.0, 10.0, false, PI - 10.0_f64.to_radians()),
        (9.0, 15.0, false, PI - 15.0_f64.to_radians()),
        (11.0, 20.0, false, PI - 20.0_f64.to_radians()),
        (6.5, 6.0, true, PI + 6.0_f64.to_radians()),
    ];
    let mut worst_rel = 0.0_f64;
    let mut rays = 0usize;
    for &(b, inc_deg, downward, target_dphi) in cases {
        let exact = referee::schwarzschild_disk_crossing_radius(b, MASS, r_start, target_dphi)
            .expect("analytic crossing");
        let trace = geodesic::integrate(
            &metric,
            start_meridian(b, inc_deg.to_radians(), downward),
            geodesic::Kind::Null,
            &lim,
            |_| {},
        );
        assert_eq!(trace.class, TerminationClass::Disk, "b = {b}");
        let r = trace.disk_crossing.expect("disk crossing").radius;
        worst_rel = worst(worst_rel, acceptance::relative(r, exact));
        rays += 1;
    }
    // Secondary (n = 1) crossing around the photon ring.
    let (b_ring, inc_ring) = (5.21, 10.0_f64.to_radians());
    let r_n1 =
        referee::schwarzschild_disk_crossing_radius(b_ring, MASS, r_start, 2.0 * PI - inc_ring)
            .expect("n=1 analytic crossing");
    let mut ring_lim = limits(1e4);
    ring_lim.disk = Some(geodesic::Disk {
        inner_radius: r_n1 - 0.2,
        outer_radius: r_n1 + 0.2,
        spin: 0.0,
    });
    let ring_trace = geodesic::integrate(
        &metric,
        start_meridian(b_ring, inc_ring, false),
        geodesic::Kind::Null,
        &ring_lim,
        |_| {},
    );
    assert_eq!(ring_trace.class, TerminationClass::Disk);
    let r = ring_trace.disk_crossing.expect("n=1 crossing").radius;
    worst_rel = worst(worst_rel, acceptance::relative(r, r_n1));
    rays += 1;
    DiskCrossing { rays, worst_rel }
}

/// The WGSL metric module against the f64 metric at points from just outside
/// the horizon to the sky, both Kerr-Schild orientations: worst relative
/// error of g, g⁻¹ and the geodesic acceleration.
fn metric_probe(r: &Renderer) -> MetricProbe {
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
    let mut w = [0.0_f64; 3];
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
                    .fold(0.0_f64, |m, (p, q)| worst(m, (p - q).abs()))
                    / scale
            };
            let flat32 = |m: [[f32; 4]; 4]| m.iter().flatten().map(|&v| f64::from(v)).collect();
            let flat = |m: [[f64; 4]; 4]| m.iter().flatten().copied().collect();
            w[0] = worst(w[0], rel_err(flat32(s.g), flat(reference.metric(&x))));
            w[1] = worst(
                w[1],
                rel_err(flat32(s.g_inv), flat(reference.inverse_metric(&x))),
            );
            w[2] = worst(
                w[2],
                rel_err(
                    s.accel.iter().map(|&v| f64::from(v)).collect(),
                    reference.geodesic_acceleration(&x, &k).to_vec(),
                ),
            );
        }
    }
    MetricProbe {
        points: 2 * points.len(),
        g: w[0],
        g_inv: w[1],
        accel: w[2],
    }
}

// ----------------------------------------------------------------------------
// The page

/// Files to write, and the scene files among them.
#[derive(Default)]
struct Files(Vec<(PathBuf, Vec<u8>)>);

impl Files {
    fn add(&mut self, path: &str, bytes: Vec<u8>) {
        self.0.push((repo().join(OUT).join(path), bytes));
    }

    fn scene(&mut self, spec: &Spec) {
        self.add(
            &format!("scenes/{}.json", spec.name),
            spec.file().into_bytes(),
        );
    }

    fn images(&mut self, rendered: &Rendered, with_relative: bool) {
        for (kind, bytes) in rendered.images(with_relative) {
            self.add(
                &format!("images/{}-{kind}.png", rendered.evidence.name),
                bytes,
            );
        }
    }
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
    let mut files = Files::default();

    // Gallery.
    let mut scenes = Vec::new();
    for spec in gallery() {
        let rendered = render_scene(r, &spec);
        files.scene(&spec);
        files.images(&rendered, true);
        scenes.push(rendered.evidence);
    }

    // Referees of the oracle, and the WGSL metric.
    let referees = Referees {
        darwin: darwin_rows(),
        critical_impact_parameter: bc_bisection(),
        synge: [10.0, 30.0, 100.0].map(synge).to_vec(),
        gyoto: gyoto(),
        bruneton: bruneton(),
        disk_crossing: disk_crossing_referee(),
    };
    let probe = metric_probe(r);

    // The error atlas.
    let zoom_spec = zoom_spec();
    let zoom = render_scene(r, &zoom_spec);
    files.scene(&zoom_spec);
    files.images(&zoom, false);

    let mut weak_field = Vec::new();
    let far = far_specs();
    for (i, (distance, spec)) in far.iter().enumerate() {
        let rendered = render_scene(r, spec);
        files.scene(spec);
        // The page shows the farthest view only.
        if i + 1 == far.len() {
            files.images(&rendered, false);
        }
        let weak = atlas::weak_field(
            &rendered.outcomes,
            &rendered.oracle,
            &rendered.gpu,
            WEAK_FIELD_RADIUS * MASS,
        );
        eprintln!("{}: weak field {weak:?}", spec.name);
        weak_field.push(WeakFieldRow {
            scene: rendered.evidence,
            distance: *distance,
            weak,
        });
    }

    let pan = pan_specs();
    let frames: Vec<Rendered> = pan.iter().map(|spec| render_scene(r, spec)).collect();
    let (stability, per_pixel) = acceptance::stability(
        &frames
            .iter()
            .map(|f| acceptance::Frame {
                oracle: &f.oracle,
                gpu: &f.gpu,
            })
            .collect::<Vec<_>>(),
    );
    eprintln!("pan: {stability:?}");
    let steady_sky: Vec<bool> = frames[0]
        .oracle
        .iter()
        .map(|o| o.class == TerminationClass::Sky)
        .collect();
    let g = &frames[0].evidence.geometry;
    files.add(
        "images/pan-stability.png",
        png(
            &heatmap::stability_rgba(&per_pixel, &steady_sky),
            g.width,
            g.height,
        ),
    );
    pan.iter().for_each(|spec| files.scene(spec));
    let stability = StabilityRow {
        frames: frames.into_iter().map(|f| f.evidence).collect(),
        pan_px_per_frame: PAN_PX_PER_FRAME,
        stability,
    };

    // The size row: every size when writing, the gallery size otherwise.
    let sizes: Vec<(u32, u32)> = if update {
        SIZES.to_vec()
    } else {
        SIZES[..1].to_vec()
    };
    let ring_size = if update { (1920, 1080) } else { SIZES[0] };
    let (mut size_rows, mut ring) = (Vec::new(), None);
    for (w, h) in sizes {
        let spec = size_spec(w, h);
        if (w, h) != SIZES[0] {
            files.scene(&spec);
        }
        let (row, bins) = size_row(r, &spec);
        if (w, h) == ring_size {
            ring = Some((row.clone(), bins));
        }
        size_rows.push(row);
    }
    let (ring_row, ring_bins) = ring.expect("the ring's size is in the size row");
    let photon_ring = PhotonRing {
        scene: ring_row.name.clone(),
        mass: MASS,
        tolerances: RING_TOLERANCES.to_vec(),
        edge_angle_rad: RING_TOLERANCES
            .iter()
            .map(|t| ring_row.at(*t).expect("a sweep tolerance").angle_max_rad)
            .collect(),
        bins: PhotonRing::bins_from(&ring_bins),
        zoom: zoom.evidence,
    };
    let atlas = Atlas {
        photon_ring,
        sizes: size_rows,
        weak_field,
        stability,
        sky_radius: sky_radius_rows(),
    };

    // Speed: the black-hole scene at four sizes (960×540 for the laptop
    // estimate's half of full HD, timed rather than scaled).
    let mut rows = Vec::new();
    for (w, h) in TIMED_SIZES {
        let spec = size_spec(w, h);
        let (_, job, _) = load(&spec.file());
        let tol = tolerance::choose(&spec.geometry()).tolerance;
        let time = time_gpu(r, &job, tol, TIMING_RUNS);
        rows.push(Timing {
            width: w,
            height: h,
            gpu_tolerance: tol,
            gpu_seconds: time.as_secs_f64(),
        });
    }
    let bh = scenes
        .iter()
        .find(|s| s.name == "black-hole")
        .expect("the black-hole scene");
    let performance = Performance {
        rows,
        oracle_seconds: bh.oracle_seconds,
        oracle_tolerance: Settings::default().rtol,
        oracle_mean_steps: bh.comparison.oracle_mean_steps,
        gpu_mean_steps: bh.comparison.gpu_mean_steps,
        gpu_tolerance: bh.gpu_tolerance,
    };

    let evidence = Evidence {
        provenance: Provenance {
            date: today(),
            fingerprint: stamp::fingerprint(&repo()).expect("git fingerprint"),
            adapter: r.adapter().clone(),
            cpu_threads: threads(),
        },
        scenes,
        referees,
        metric_probe: probe,
        atlas,
        performance,
    };

    // The checks the page's claims rest on.
    let failed = evidence.failed_claims();
    assert!(failed.is_empty(), "{failed:#?}");

    if !update {
        eprintln!("measured; set WARP_SIM_UPDATE_DOCS=1 to write {PAGE}, {PAGE_HTML} and {OUT}/");
        return;
    }
    let page_path = repo().join(PAGE);
    let mut text = std::fs::read_to_string(&page_path).expect("the page exists");
    let blocks = evidence.blocks();
    for (name, content) in &blocks {
        text = page::fill_block(&text, name, content).unwrap_or_else(|err| panic!("{err}"));
    }
    for name in page::block_names(&text) {
        assert!(
            blocks.iter().any(|(b, _)| *b == name),
            "the page has a block `{name}` nothing fills"
        );
    }
    for (name, svg) in evidence.charts() {
        files.add(&format!("images/{name}"), svg.into_bytes());
    }
    let data = serde_json::to_string_pretty(&evidence).expect("data");
    // JSON has no ∞ or NaN (serde_json writes null, which reads back as no
    // number at all): the data must read back as it was measured.
    let read_back: Evidence = serde_json::from_str(&data).expect("data.json reads back");
    assert!(
        read_back == evidence,
        "data.json does not read back as measured"
    );
    files.add("data.json", (data + "\n").into_bytes());
    files
        .0
        .push((repo().join(PAGE_HTML), html::page(&text).into_bytes()));
    std::fs::write(&page_path, text).expect("write the page");
    for (path, bytes) in files.0 {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, bytes).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    }
    eprintln!("wrote {PAGE}, {PAGE_HTML} and {OUT}/");
}

// Value: protects=the camera pan of the frame-stability row: the frames turn the black-hole scene's camera about its up axis by an eighth of the centre pixel's angle each, from the gallery's own camera; fails_when=the pan turns about another axis, by another step, or frame 0 differs from the gallery scene; why_new=the pan's geometry is computed only here, and the GPU-gated test would report a wrong pan as a stable one; seam=none; no_claim=the renders
#[test]
fn the_pan_turns_by_an_eighth_of_a_pixel_per_frame() {
    let frames = pan_specs();
    let base = &gallery()[1];
    assert_eq!(frames.len(), PAN_FRAMES);
    assert_eq!(frames[0].look_at, base.look_at);
    let delta = 2.0 * 30f64.to_radians().tan() / 180.0;
    for (f, spec) in frames.iter().enumerate() {
        let forward: [f64; 3] = std::array::from_fn(|i| spec.look_at[i] - spec.position[i]);
        let angle = forward[0].atan2(forward[1]).abs();
        assert!(
            (angle - f as f64 * PAN_PX_PER_FRAME * delta).abs() < 1e-12,
            "frame {f}: {angle}"
        );
        assert_eq!(forward[2], 0.0);
        assert_eq!(spec.position, base.position);
        scene::parse(&spec.file()).expect("a valid scene file");
    }
}
