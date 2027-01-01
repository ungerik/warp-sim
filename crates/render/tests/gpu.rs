//! GPU tests, local only (decision D7 B): `WARP_GPU_TESTS=1 cargo test -p
//! render --test gpu`. Without the variable every test returns at once (CI
//! runners have no GPU); with it, a missing adapter fails the run.
//!
//! - the WGSL metric module against the f64 Rust metric, relative 1e-5;
//! - the dispatch budget does not change any ray (N = 1 ≡ N = ∞), nor does
//!   the batch size;
//! - a revision published mid-flight: rays finish on the revision they
//!   started on or end CANCELLED, and the diagnostics say which;
//! - the f32 image against the f64 oracle on the default scene.

use std::sync::OnceLock;

use geodesic::TerminationClass;
use metric::wgsl::SceneParams;
use metric::{
    Analytic, KerrSchildOrientation, MetricProvider, Minkowski, Schwarzschild, TracingDirection,
};
use oracle::{Camera, Job, PixelRecord, Settings};
use render::{
    BatchReadback, CameraRays, EditPolicy, Frame, GpuJob, GpuRay, GpuSettings, RenderError,
    Renderer, SessionOptions,
};

fn renderer() -> Option<&'static Renderer> {
    static RENDERER: OnceLock<Renderer> = OnceLock::new();
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return None;
    }
    Some(RENDERER.get_or_init(|| {
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"))
    }))
}

/// The default scene's camera: (0, −30, 0) looking at the origin, +z up,
/// 60° vertical field of view.
fn oracle_job(width: u32, height: u32, mass: f64, revision: u8) -> Job {
    Job::new(
        Analytic::Schwarzschild { mass },
        Camera {
            position: [0.0, 0.0, -30.0, 0.0],
            forward: [0.0, 30.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 60.0,
            width,
            height,
        },
        Settings::default(),
        [revision; 32],
    )
    .expect("valid job")
}

/// The GPU job for the oracle job's scene, from the oracle's tetrad.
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
        sky: render::Sky::NumberedGrid,
        desert: None,
        voyage: None,
        disk: None,
        lattice: None,
        destination: Default::default(),
        beacon: None,
        capture_delta: job.settings().capture_delta,
        length_unit: job.length_unit(),
        revision: job.revision(),
        settings: GpuSettings::default(),
    }
}

/// Renders `job` and returns the frame and every pixel's final ray.
fn render(r: &Renderer, job: &GpuJob, options: SessionOptions) -> (Frame, Vec<GpuRay>) {
    let pixels = job.pixel_count() as usize;
    let mut rays = vec![None; pixels];
    let frame = r
        .render(
            job,
            SessionOptions {
                read_back_rays: true,
                ..options
            },
            |batch: BatchReadback| {
                for (i, ray) in batch.rays.into_iter().enumerate() {
                    rays[batch.offset as usize + i] = Some(ray);
                }
            },
        )
        .expect("render");
    let rays = rays
        .into_iter()
        .map(|r| r.expect("every pixel read back"))
        .collect();
    (frame, rays)
}

fn same_bits(a: &GpuRay, b: &GpuRay) -> bool {
    bytemuck::bytes_of(a) == bytemuck::bytes_of(b)
}

/// A small deterministic generator for sample points.
struct Lcg(u64);

impl Lcg {
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn direction(&mut self) -> [f64; 3] {
        let z = 2.0 * self.unit() - 1.0;
        let phi = std::f64::consts::TAU * self.unit();
        let s = (1.0 - z * z).sqrt();
        [s * phi.cos(), s * phi.sin(), z]
    }
}

/// Class flips between the GPU rays and the oracle records of a `width`-wide
/// image: (judged, edge moved). A flip between settled classes (sky,
/// captured) to the class a 4-neighbour has in both columns is the class
/// edge moved by less than a pixel; every other flip is judged
/// (diff::acceptance judges flips the same way).
fn class_flips(width: u32, oracle: &[PixelRecord], gpu: &[GpuRay]) -> (usize, usize) {
    let w = width as usize;
    let h = oracle.len() / w;
    let class = |x: usize, y: usize| oracle[y * w + x].class;
    let (mut judged, mut moved) = (0, 0);
    for (i, ray) in gpu.iter().enumerate() {
        let (x, y) = (i % w, i / w);
        let here = class(x, y);
        if ray.class() == Some(here) {
            continue;
        }
        let settled = |c: Option<TerminationClass>| {
            matches!(c, Some(TerminationClass::Sky | TerminationClass::Captured))
        };
        let moved_to = |nx: usize, ny: usize| {
            settled(ray.class())
                && settled(Some(here))
                && ray.class() == Some(class(nx, ny))
                && gpu[ny * w + nx].class() == ray.class()
        };
        let edge_moved = (x > 0 && moved_to(x - 1, y))
            || (x + 1 < w && moved_to(x + 1, y))
            || (y > 0 && moved_to(x, y - 1))
            || (y + 1 < h && moved_to(x, y + 1));
        if edge_moved {
            moved += 1;
        } else {
            judged += 1;
        }
    }
    (judged, moved)
}

/// max |a − b| / max |b|.
fn relative_error(a: &[f64], b: &[f64]) -> f64 {
    let scale = b.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let diff = a
        .iter()
        .zip(b)
        .fold(0.0_f64, |m, (x, y)| m.max((x - y).abs()));
    if scale == 0.0 { diff } else { diff / scale }
}

fn flat(m: &[[f64; 4]; 4]) -> Vec<f64> {
    m.iter().flatten().copied().collect()
}

fn flat32(m: &[[f32; 4]; 4]) -> Vec<f64> {
    m.iter().flatten().map(|&v| f64::from(v)).collect()
}

/// The WGSL metric module (metric_at, geodesic_accel, the flags) agrees
/// with the hand-written f64 Rust metric to a relative 1e-5 in both
/// Kerr-Schild orientations, evaluated at the same f32 inputs, from just
/// outside the horizon to the default sky and inside the horizon.
#[test]
fn wgsl_metric_matches_the_f64_metric() {
    let Some(r) = renderer() else { return };
    const TOLERANCE: f64 = 1e-5;
    let mass = 1.0;
    let delta = 0.01;
    let mut rng = Lcg(0x5eed);
    let mut points = Vec::new();
    for i in 0..600 {
        // Radii log-spaced over [0.3 M, 1e4 M]; skip the capture threshold
        // r_h(1 − δ), where a flag may flip on rounding.
        let radius = 0.3 * (1e4f64 / 0.3).powf(i as f64 / 599.0);
        if (radius / (2.0 * mass * (1.0 - delta)) - 1.0).abs() < 1e-4 {
            continue;
        }
        let n = rng.direction();
        let d = rng.direction();
        let t = 200.0 * rng.unit() - 100.0;
        let x = [t, radius * n[0], radius * n[1], radius * n[2]];
        let k = [-(1.0 + rng.unit()), d[0], d[1], d[2]];
        points.push((x.map(|v| v as f32), k.map(|v| v as f32)));
    }
    let mut worst = (0.0_f64, 0.0_f64, 0.0_f64);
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
            &Analytic::Schwarzschild { mass },
            direction,
            1e4,
            delta,
            [0; 32],
        );
        let reference = Schwarzschild::new(mass, orientation);
        let samples = r.probe_metric(&params, &points).expect("probe");
        for ((x, k), s) in points.iter().zip(&samples) {
            let x = x.map(f64::from);
            let k = k.map(f64::from);
            let eg = relative_error(&flat32(&s.g), &flat(&reference.metric(&x)));
            let ei = relative_error(&flat32(&s.g_inv), &flat(&reference.inverse_metric(&x)));
            let a: Vec<f64> = s.accel.iter().map(|&v| f64::from(v)).collect();
            let ea = relative_error(&a, &reference.geodesic_acceleration(&x, &k));
            worst = (worst.0.max(eg), worst.1.max(ei), worst.2.max(ea));
            assert!(
                eg <= TOLERANCE && ei <= TOLERANCE && ea <= TOLERANCE,
                "{orientation:?} at {x:?}: g {eg:e}, g_inv {ei:e}, accel {ea:e}"
            );
            assert_eq!(s.valid, reference.valid(&x), "valid at {x:?}");
            assert!(s.in_domain);
            assert_eq!(
                s.inside_horizon,
                reference.inside_horizon(&x, delta),
                "inside_horizon at {x:?}"
            );
        }
    }
    eprintln!(
        "worst relative error: g {:e}, g_inv {:e}, accel {:e}",
        worst.0, worst.1, worst.2
    );

    // Flat space: η and no acceleration, valid everywhere it is finite.
    let flat_params = SceneParams::new(
        &Analytic::Minkowski,
        TracingDirection::BackwardNull,
        1e4,
        delta,
        [0; 32],
    );
    let samples = r.probe_metric(&flat_params, &points[..32]).expect("probe");
    for ((x, _), s) in points.iter().zip(&samples) {
        let x = x.map(f64::from);
        assert_eq!(flat32(&s.g), flat(&Minkowski.metric(&x)));
        assert_eq!(s.accel, [0.0; 4]);
        assert!(s.valid && !s.inside_horizon);
    }

    // Non-finite positions are invalid (checked by bit pattern, so Metal's
    // fast math cannot fold the test away).
    let bad = [
        ([f32::NAN, 5.0, 0.0, 0.0], [-1.0, 1.0, 0.0, 0.0]),
        ([0.0, f32::INFINITY, 0.0, 0.0], [-1.0, 1.0, 0.0, 0.0]),
        ([0.0, 5.0, f32::NAN, 0.0], [-1.0, 1.0, 0.0, 0.0]),
    ];
    let params = SceneParams::new(
        &Analytic::Schwarzschild { mass },
        TracingDirection::BackwardNull,
        1e4,
        delta,
        [0; 32],
    );
    for s in r.probe_metric(&params, &bad).expect("probe") {
        assert!(!s.valid, "a non-finite position passed metric_valid");
    }
}

/// N = 1 ≡ N = ∞: one trial per dispatch and an unlimited budget give the
/// same rays bit for bit (state, FSAL stage, step size, controller, counts),
/// the same image and the same diagnostics. Batches of 7 rays (not dividing
/// the image) stitch to the same result as one batch.
#[test]
fn budget_and_batch_size_do_not_change_any_ray() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 1));
    // A cap of 1: no batch spends more than the budget.
    let options = |budget, batch| SessionOptions {
        rhs_budget: budget,
        max_budget_scale: 1,
        batch_size: batch,
        rounds_per_submit: 8,
        ..Default::default()
    };
    let (unbounded, rays) = render(r, &job, options(u32::MAX, None));
    let (one_trial, rays_one) = render(r, &job, options(1, None));
    let (batched, rays_batched) = render(r, &job, options(6 * 3, Some(7)));

    let classes: Vec<_> = rays.iter().map(|r| r.class()).collect();
    assert!(
        classes
            .iter()
            .all(|c| c.is_some_and(TerminationClass::is_terminal))
    );
    assert!(classes.contains(&Some(TerminationClass::Sky)));
    assert!(classes.contains(&Some(TerminationClass::Captured)));
    for (i, ((a, b), c)) in rays.iter().zip(&rays_one).zip(&rays_batched).enumerate() {
        assert!(same_bits(a, b), "pixel {i}: budget 1 differs\n{a:?}\n{b:?}");
        assert!(
            same_bits(a, c),
            "pixel {i}: batches of 7 differ\n{a:?}\n{c:?}"
        );
    }
    assert_eq!(unbounded, one_trial);
    assert_eq!(unbounded, batched);
    // A ray that needed many trials really was spread over many dispatches.
    assert!(rays.iter().map(|r| r.rhs).max().unwrap() > render::TRIAL_COST * 20);
}

// Value: protects=multi-dispatch advance stays bit-identical to single-dispatch across hundreds of workgroups (a 32×18 batch has only 9 workgroups, which rarely triggers Apple Metal thread-local spill miscompilation); fails_when=a pointer into the local `Ray` struct inside `advance` corrupts `h`/`ln_facold`/`min_radius`/`max_drift` on 32-thread simdgroups across rounds; why_new=budget_and_batch_size_do_not_change_any_ray uses 32×18 (too few workgroups), while 320×180 max_steps=2 budget=1 reproduced the Metal miscompilation 50/50 times before passing `max_drift` through a scalar copy; seam=none; no_claim=drivers other than the local adapter
#[test]
fn multi_dispatch_advance_matches_single_dispatch_across_workgroups() {
    let Some(r) = renderer() else { return };
    let mut job = gpu_job(&oracle_job(320, 180, 1.0, 72));
    job.settings.max_steps = 2;
    let (_, reference) = render(
        r,
        &job,
        SessionOptions {
            rhs_budget: u32::MAX,
            ..Default::default()
        },
    );
    let options = SessionOptions {
        rhs_budget: 1,
        max_budget_scale: 1,
        rounds_per_submit: 1,
        ..Default::default()
    };
    for run in 0..5 {
        let (_, rays) = render(r, &job, options.clone());
        for (i, (got, base)) in rays.iter().zip(&reference).enumerate() {
            assert!(
                same_bits(got, base),
                "run {run} pixel {i}: multi-dispatch differs\n  got:  {got:?}\n  base: {base:?}"
            );
        }
    }
}

/// Steps `job`'s session to its end: how many steps its batches took to
/// trace (not the steps that only wait for the rays' readback), and every
/// pixel's final ray.
fn stepped(r: &Renderer, job: &GpuJob, options: SessionOptions) -> (u32, Vec<GpuRay>) {
    let mut session = r
        .session(
            job,
            SessionOptions {
                read_back_rays: true,
                ..options
            },
        )
        .expect("session");
    let mut rays = vec![None; job.pixel_count() as usize];
    let mut traced = None;
    for steps in 1..=100_000 {
        let progress = session.step().expect("step");
        if traced.is_none() && session.traced_fraction() >= 1.0 {
            traced = Some(steps);
        }
        for batch in progress.batches {
            for (i, ray) in batch.rays.into_iter().enumerate() {
                rays[batch.offset as usize + i] = Some(ray);
            }
        }
        if progress.done {
            let rays = rays
                .into_iter()
                .map(|r| r.expect("every pixel read back"))
                .collect();
            return (traced.expect("done once traced"), rays);
        }
    }
    panic!("the session never finished");
}

// Value: protects=the budget a dispatch gets is the session's scaled one: a session told its rays are an eighth of the batch the budget is for ends its rays in far fewer dispatches, with every ray the same bit for bit, and a session alone keeps the plain budget; fails_when=begin_batch passes rhs_budget unscaled, Session::new drops budget_batch or scales a lone session against DEFAULT_MAX_BATCH, or a larger budget changes a ray; why_new=dispatch.rs tests batch_budget's arithmetic, and every GPU test of the budget sets max_budget_scale 1; seam=none; no_claim=how long a dispatch takes on a device
/// One trial a dispatch for a full batch: a session whose 576 rays are a
/// eighth of the batch its budget is for makes eight trials a dispatch,
/// and gives the same rays as one held to the budget.
#[test]
fn a_smaller_batch_ends_its_rays_in_fewer_dispatches() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 1));
    let pixels = job.pixel_count() as u32;
    let options = SessionOptions {
        rhs_budget: render::TRIAL_COST,
        rounds_per_submit: 1,
        ..Default::default()
    };
    let (held_steps, held) = stepped(
        r,
        &job,
        SessionOptions {
            max_budget_scale: 1,
            budget_batch: Some(8 * pixels),
            ..options.clone()
        },
    );
    // Alone the session's own batch is the reference: the plain budget.
    let (alone_steps, alone) = stepped(r, &job, options.clone());
    let (scaled_steps, scaled) = stepped(
        r,
        &job,
        SessionOptions {
            budget_batch: Some(8 * pixels),
            ..options
        },
    );
    for (i, ((a, b), c)) in held.iter().zip(&alone).zip(&scaled).enumerate() {
        assert!(same_bits(a, b), "pixel {i}: alone differs\n{a:?}\n{b:?}");
        assert!(same_bits(a, c), "pixel {i}: scaled differs\n{a:?}\n{c:?}");
    }
    // The slowest ray's trials, one a dispatch at the plain budget.
    let trials = held.iter().map(|r| r.steps).max().unwrap();
    assert!(trials > 40, "{trials} trials");
    assert!(
        held_steps >= trials,
        "{held_steps} held steps for {trials} trials"
    );
    // Alone starts at the plain budget and scales up dynamically as the active
    // queue compacts; a smaller batch against an 8× reference starts scaled.
    assert!(
        alone_steps <= held_steps,
        "{alone_steps} alone steps exceeded {held_steps} held steps"
    );
    assert!(
        scaled_steps < held_steps / 4 && scaled_steps < alone_steps / 2,
        "{scaled_steps} steps at 8 times the budget against {held_steps} held / {alone_steps} alone"
    );
}

// Value: protects=a session reports the batch its budget is for and its largest batch (what LiveRender gives its previews), and refuses a budget scale or reference of zero when it is made; fails_when=batch_size reports the asked size instead of the image's when the image is smaller, budget_batch ignores the option or the clamp to the image, or Session::new stops calling the options' check; why_new=the accessors and the two refusals are new, and the refusals were tested on SessionOptions::check alone; seam=none; no_claim=the device's own limit on a batch
/// The batch a session's budget is for is its own unless it is told
/// another; its own is the image when the image fits in one.
#[test]
fn a_session_reports_the_batch_its_budget_is_for() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 1));
    let sizes = |options: SessionOptions| {
        let s = r.session(&job, options).expect("session");
        (s.batch_size(), s.budget_batch())
    };
    assert_eq!(sizes(SessionOptions::default()), (576, 576));
    let batch = |n| SessionOptions {
        batch_size: Some(n),
        ..Default::default()
    };
    // Batches of 100 and a last of 76; a batch larger than the image.
    assert_eq!(sizes(batch(100)), (100, 100));
    assert_eq!(sizes(batch(5000)), (576, 576));
    assert_eq!(
        sizes(SessionOptions {
            budget_batch: Some(2304),
            ..batch(100)
        }),
        (100, 2304)
    );
    for refused in [
        SessionOptions {
            max_budget_scale: 0,
            ..Default::default()
        },
        SessionOptions {
            budget_batch: Some(0),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            r.session(&job, refused).err(),
            Some(RenderError::Limit(_))
        ));
    }
}

/// The diagnostics texel of every pixel matches its final ray: class,
/// steps, right-hand-side evaluations, revision word; the probe readback
/// returns the probe pixels' rays.
#[test]
fn diagnostics_and_probes_match_the_rays() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 2));
    let probes = vec![(0, 0), (16, 9), (31, 17), (16, 9)];
    let (frame, rays) = render(
        r,
        &job,
        SessionOptions {
            probes: probes.clone(),
            batch_size: Some(100),
            ..Default::default()
        },
    );
    for (i, (ray, texel)) in rays.iter().zip(&frame.diagnostics).enumerate() {
        assert_eq!(
            *texel,
            [ray.status & 0xff, ray.steps, ray.rhs, job.revision_word()],
            "pixel {i}"
        );
        assert_eq!(ray.revision, job.revision_word());
    }
    assert_eq!(frame.probes.len(), probes.len());
    for (&(px, py), probe) in probes.iter().zip(&frame.probes) {
        assert!(
            same_bits(probe, &rays[(py * 32 + px) as usize]),
            "probe ({px}, {py})"
        );
    }
}

/// Steps a fresh session until its first batch is in flight, publishes
/// `edit` with `policy` and finishes; returns every readback in arrival
/// order and the frame.
fn edit_mid_flight(
    r: &Renderer,
    first: &GpuJob,
    edit: &GpuJob,
    policy: EditPolicy,
) -> (Vec<BatchReadback>, Frame) {
    let mut session = r
        .session(
            first,
            SessionOptions {
                batch_size: Some(100),
                read_back_rays: true,
                ..Default::default()
            },
        )
        .expect("session");
    let mut readbacks = Vec::new();
    while session.in_flight().is_none() {
        readbacks.extend(session.step().expect("step").batches);
    }
    assert_eq!(session.in_flight().unwrap().generation, 0);
    assert_eq!(session.publish(edit, policy).expect("publish"), 1);
    assert!(session.pinned_revisions() <= 2);
    let frame = loop {
        let progress = session.step().expect("step");
        assert!(session.pinned_revisions() <= 2);
        readbacks.extend(progress.batches);
        if progress.done {
            assert_eq!(
                session.pinned_revisions(),
                1,
                "only the latest stays pinned"
            );
            break session.read_frame().expect("frame");
        }
    };
    (readbacks, frame)
}

/// Finish policy: the batch in flight when the edit lands completes on the
/// old revision (every ray terminal, none cancelled, the old revision word);
/// then every batch is traced on the new one, and the final diagnostics show
/// only the new revision.
#[test]
fn edit_mid_flight_finishes_on_the_old_revision() {
    let Some(r) = renderer() else { return };
    let first = gpu_job(&oracle_job(32, 18, 1.0, 3));
    let edit = gpu_job(&oracle_job(32, 18, 1.5, 4));
    let (readbacks, frame) = edit_mid_flight(r, &first, &edit, EditPolicy::Finish);

    let old: Vec<_> = readbacks.iter().filter(|b| b.generation == 0).collect();
    assert_eq!(
        old.len(),
        1,
        "exactly the batch in flight finishes on the old revision"
    );
    assert_eq!(old[0].revision, first.revision);
    for ray in &old[0].rays {
        assert_eq!(ray.revision, first.revision_word());
        let class = ray.class().unwrap();
        assert!(
            class.is_terminal() && class != TerminationClass::Cancelled,
            "{class:?}"
        );
    }
    let new: Vec<_> = readbacks.iter().filter(|b| b.generation == 1).collect();
    assert_eq!(new.len(), 6, "all 576 pixels again, in batches of 100");
    assert!(
        new.iter()
            .all(|b| b.rays.iter().all(|r| r.revision == edit.revision_word()))
    );
    assert!(
        frame
            .diagnostics
            .iter()
            .all(|t| t[3] == edit.revision_word())
    );
    // The edit changed the picture: a heavier hole captures more rays.
    let captured = |frame: &Frame| {
        frame
            .diagnostics
            .iter()
            .filter(|t| t[0] == TerminationClass::Captured.code())
            .count()
    };
    let (unedited, _) = render(r, &first, SessionOptions::default());
    assert!(captured(&frame) > captured(&unedited));
}

/// Cancel policy: the batch in flight ends with every active ray CANCELLED
/// under the old revision word; the image is then traced on the new
/// revision with no cancelled pixel left.
#[test]
fn edit_mid_flight_cancels_the_old_revision() {
    let Some(r) = renderer() else { return };
    let first = gpu_job(&oracle_job(32, 18, 1.0, 5));
    let edit = gpu_job(&oracle_job(32, 18, 1.5, 6));
    let (readbacks, frame) = edit_mid_flight(r, &first, &edit, EditPolicy::Cancel);

    let old: Vec<_> = readbacks.iter().filter(|b| b.generation == 0).collect();
    assert_eq!(old.len(), 1);
    // Published right after the batch started: no advance dispatch ran, so
    // every ray of it (none terminates at its start) is cancelled.
    for ray in &old[0].rays {
        assert_eq!(ray.class(), Some(TerminationClass::Cancelled));
        assert_eq!(ray.revision, first.revision_word());
    }
    assert_eq!(readbacks.iter().filter(|b| b.generation == 1).count(), 6);
    assert!(
        frame
            .diagnostics
            .iter()
            .all(|t| t[3] == edit.revision_word() && t[0] != TerminationClass::Cancelled.code())
    );
}

/// Milestone-2 Kerr gate (GPU column vs f64 oracle): a spinning Kerr black
/// hole (`a = 0.9 M`, viewed at 70° inclination, 320×180) rendered through the
/// compiler-generated WGSL and Rust kernels meets the acceptance line
/// (`<= 0.5 px` outside the critical mask `r < r_ph+(M, a) (1 + ε_crit)`,
/// `0` judged class flips, `0` failed rays).
#[test]
fn gpu_kerr_image_agrees_with_the_oracle() {
    let Some(r) = renderer() else { return };
    let (width, height) = (320, 180);
    let mass = 1.0;
    let spin = 0.9;
    let theta = 70.0_f64.to_radians();
    let dist = 30.0;
    let oracle = Job::new(
        Analytic::Kerr { mass, spin },
        Camera {
            position: [0.0, 0.0, -dist * theta.sin(), dist * theta.cos()],
            forward: [0.0, dist * theta.sin(), -dist * theta.cos()],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 60.0,
            width,
            height,
        },
        Settings::default(),
        [0x7e; 32],
    )
    .expect("valid Kerr job");
    let job = gpu_job(&oracle);
    let start = std::time::Instant::now();
    let (frame, rays) = render(r, &job, SessionOptions::default());
    let gpu_time = start.elapsed();

    let geometry = diff::acceptance::Geometry {
        width,
        height,
        vertical_fov_deg: 60.0,
        mass: metric::kerr_outer_photon_orbit_radius(mass, spin) / 3.0,
    };
    let tile = oracle::render_tile(
        &oracle,
        oracle::Tile {
            x: 0,
            y: 0,
            width,
            height,
        },
    );
    let gpu_records: Vec<PixelRecord> = rays
        .iter()
        .map(|ray| {
            diff::gpu_record(ray, oracle.metric(), oracle.camera().position[0])
                .expect("valid GPU record")
        })
        .collect();
    let (report, _outcomes) = diff::acceptance::compare(
        &geometry,
        diff::acceptance::Column {
            records: &tile.pixels,
            rgba: tile.rgba.as_flattened(),
        },
        diff::acceptance::Column {
            records: &gpu_records,
            rgba: &frame.rgba,
        },
    );
    eprintln!(
        "GPU Kerr a=0.9 {width}x{height} in {gpu_time:?} on {}: masked {:.2}%, judged flips {}, \
         edge moved {}, failed {}, max {:.3e} px, p99 {:.3e} px",
        r.adapter().name,
        100.0 * report.critical_fraction(),
        report.flips.judged,
        report.flips.edge_moved,
        report.failed,
        report.judged.displacement_max_px,
        report.judged.displacement_p99_px,
    );
    assert!(
        report.accepted(),
        "Kerr GPU column missed acceptance line: {report:#?}"
    );
}

/// The f32 image of the default scene (320×180) against the f64 oracle:
/// the termination class agrees on every pixel, inside the critical mask
/// too, except where the class edge moved by less than a pixel; outside the
/// critical region (oracle ray reaching r < 3M(1 + ε_crit) = 3.3 M, the
/// milestone-1 mask) the sky exit directions agree within 0.5 px (the provisional
/// milestone-1 acceptance line) and the sky colours almost everywhere. The
/// numbers are printed for the error atlas; the diff harness (task T5) owns
/// the full report.
#[test]
fn gpu_image_agrees_with_the_oracle() {
    let Some(r) = renderer() else { return };
    let (width, height) = (320, 180);
    let oracle = oracle_job(width, height, 1.0, 7);
    let job = gpu_job(&oracle);
    let start = std::time::Instant::now();
    let (frame, rays) = render(r, &job, SessionOptions::default());
    let gpu_time = start.elapsed();

    // Judged as diff::acceptance judges: each pixel's smallest angle, and the
    // critical mask r < 3M(1 + ε_crit).
    let geometry = diff::acceptance::Geometry {
        width,
        height,
        vertical_fov_deg: 60.0,
        mass: 1.0,
    };
    let pixel_angle = |i: usize| geometry.pixel_angle(i as u32 % width, i as u32 / width);
    let critical = geometry.critical_radius();
    let references: Vec<PixelRecord> = (0..height)
        .flat_map(|py| (0..width).map(move |px| (px, py)))
        .map(|(px, py)| oracle::trace_pixel(&oracle, px, py))
        .collect();
    let (class_flips, edge_flips) = class_flips(width, &references, &rays);
    let (mut masked, mut colour_diffs, mut worst_px) = (0, 0, 0.0_f64);
    let mut displacements = Vec::new();
    let mut worst_radius = 0.0_f64;
    for (i, reference) in references.iter().enumerate() {
        if reference.min_radius < critical {
            masked += 1;
            continue;
        }
        let gpu = &rays[i];
        if gpu.class() != Some(reference.class) {
            continue;
        }
        let radius_error =
            (f64::from(gpu.min_radius) - reference.min_radius).abs() / reference.min_radius;
        worst_radius = worst_radius.max(radius_error);
        if reference.class == TerminationClass::Sky {
            let d = gpu.direction();
            let e = reference.exit_direction;
            let cos = (d[0] * e[0] + d[1] * e[1] + d[2] * e[2]).clamp(-1.0, 1.0);
            let px_off = cos.acos() / pixel_angle(i);
            worst_px = worst_px.max(px_off);
            displacements.push(px_off);
        }
        let colour = oracle::pixel_color(reference);
        if frame.rgba[4 * i..4 * i + 4] != colour {
            colour_diffs += 1;
        }
    }
    displacements.sort_by(f64::total_cmp);
    let p99 = displacements[displacements.len() * 99 / 100];
    let outside = (width * height) as usize - masked;
    eprintln!(
        "GPU {width}x{height} in {gpu_time:?} on {}: masked {masked} ({:.2}%), class flips {class_flips} \
         (edge moved {edge_flips}), displacement max {worst_px:.3e} px, p99 {p99:.3e} px, \
         colour differences {colour_diffs}",
        r.adapter().name,
        100.0 * masked as f64 / (width * height) as f64,
    );
    assert_eq!(class_flips, 0, "class flips other than a moved class edge");
    assert!(
        worst_px < 0.5,
        "displacement {worst_px} px outside the critical region"
    );
    assert!(
        (colour_diffs as f64) < 0.01 * outside as f64,
        "{colour_diffs} of {outside} colours differ"
    );

    // Value: protects=the GPU min_radius (written to <stem>.gpu.probes.json) against the oracle's, Hermite minimum included; fails_when=hermite_min or its sign test on the backward step is broken, leaving step-endpoint minima; why_new=no test compared any GPU min_radius; seam=none; no_claim=rays inside the critical region
    eprintln!("min_radius worst relative error {worst_radius:.3e}");
    assert!(
        worst_radius < 2e-4,
        "min_radius differs by {worst_radius:e} (relative) outside the critical region"
    );
}

/// Cameras just outside the horizon, looking outward, where k^t starts of
/// order (1 − 2M/r)^(−1/2) and falls by orders of magnitude along each ray:
/// without the per-step null re-projection the f32 constraint error reaches
/// order one here and rays end NULL_DRIFT_EXCEEDED instead of CAPTURED. With
/// it, the drift stays at the step tolerance, no ray fails, and every class
/// matches the oracle except on the shadow edge itself.
#[test]
fn near_horizon_cameras_keep_the_light_cone() {
    let Some(r) = renderer() else { return };
    let (width, height) = (64, 36);
    // Looking away from the hole (the escape cone), and looking at it with a
    // narrow field of view: there the start ray k = d − u cancels two
    // vectors of order (1 − 2M/r)^(−1/2), so the f32 camera frame alone
    // would read as drift unless the start ray is projected first.
    let cameras = [
        (2.000001, -1.0, 120.0),
        (2.001, -1.0, 120.0),
        (2.1, -1.0, 120.0),
        (2.0003, 1.0, 2.0),
        (2.000001, 1.0, 2.0),
        (2.0003, 1.0, 60.0),
    ];
    for (radius, look, vertical_fov_deg) in cameras {
        let oracle = Job::new(
            Analytic::Schwarzschild { mass: 1.0 },
            Camera {
                position: [0.0, 0.0, -radius, 0.0],
                forward: [0.0, look, 0.0],
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg,
                width,
                height,
            },
            Settings::default(),
            [8; 32],
        )
        .expect("valid job");
        let (_, rays) = render(r, &gpu_job(&oracle), SessionOptions::default());
        let mut references = Vec::new();
        for py in 0..height {
            for px in 0..width {
                let gpu = &rays[(py * width + px) as usize];
                assert_ne!(
                    gpu.class(),
                    Some(TerminationClass::NullDriftExceeded),
                    "r = {radius}, look {look}: pixel ({px}, {py})"
                );
                assert!(
                    gpu.max_drift < 1e-4,
                    "r = {radius}, look {look}: drift {}",
                    gpu.max_drift
                );
                references.push(oracle::trace_pixel(&oracle, px, py));
            }
        }
        let (flips, edge_flips) = class_flips(width, &references, &rays);
        eprintln!(
            "camera at r = {radius} M, look {look}: {flips} judged class flips, {edge_flips} where the class edge moved"
        );
        assert_eq!(flips, 0, "r = {radius}, look {look}: class flips");
    }
}

// Value: protects=image and diagnostics readback at widths whose texture rows need 256-byte copy padding; fails_when=read_texture keeps, misplaces or miscounts row padding; why_new=every other GPU test uses a width (32, 64, 320) whose rows need no padding; seam=none; no_claim=textures larger than one 8 MiB strip (tall_images_read_back_across_strips, tall_images_read_back_each_strip_from_its_own_rows)
/// Widths whose rows are not a multiple of 256 bytes (8 bytes an image
/// texel, 16 a diagnostics texel) are copied with padded rows, which the
/// readback strips: every diagnostics texel matches its pixel's final ray,
/// and every image texel is the oracle's colour for that ray (the exact flag
/// colour, or the sky colour of its exit direction, which f32 against f64
/// rounding may flip only on a grid line).
#[test]
fn odd_widths_read_back_without_row_padding() {
    let Some(r) = renderer() else { return };
    for (width, height) in [(37, 21), (1, 5)] {
        let job = gpu_job(&oracle_job(width, height, 1.0, 10));
        let (frame, rays) = render(r, &job, SessionOptions::default());
        let pixels = (width * height) as usize;
        assert_eq!(
            (frame.rgba.len(), frame.diagnostics.len()),
            (4 * pixels, pixels),
            "{width}x{height}"
        );
        let mut sky_diffs = 0;
        for (i, ray) in rays.iter().enumerate() {
            assert_eq!(
                frame.diagnostics[i],
                [ray.status & 0xff, ray.steps, ray.rhs, job.revision_word()],
                "{width}x{height} pixel {i}"
            );
            let class = ray.class().expect("a known class");
            let rgba = &frame.rgba[4 * i..4 * i + 4];
            if class == TerminationClass::Sky {
                assert_eq!(rgba[3], 255, "{width}x{height} pixel {i}: alpha");
                if rgba != oracle::sky::sky_color(&ray.direction()) {
                    sky_diffs += 1;
                }
            } else {
                assert_eq!(
                    rgba,
                    oracle::sky::class_color(class),
                    "{width}x{height} pixel {i}: {class:?}"
                );
            }
        }
        assert!(
            sky_diffs <= 1 + pixels / 100,
            "{width}x{height}: {sky_diffs} sky colours differ"
        );
    }
}

// Value: protects=Session and publish refuse bad batch sizes, out-of-image probes, oversized images, invalid jobs, resized revisions; fails_when=a bound check is dropped, off by one (probe x == width aliases the next row) or runs after the schedule moved; why_new=no test reaches any Session::new or publish error path; seam=none; no_claim=device loss, out-of-memory or the probe_metric point limit
/// Everything a session cannot render is refused with a limit or job error
/// before any GPU work, and a refused revision publishes nothing: the batch
/// in flight goes on, and the frame shows the first revision only.
#[test]
fn sessions_refuse_what_they_cannot_render() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 11));
    let limit = |job: &GpuJob, options: SessionOptions| match r.session(job, options).err() {
        Some(RenderError::Limit(message)) => message,
        other => panic!("expected a limit error, got {other:?}"),
    };
    let with = |batch_size: Option<u32>, probes: &[(u32, u32)]| SessionOptions {
        batch_size,
        probes: probes.to_vec(),
        ..Default::default()
    };
    let message = limit(&job, with(Some(0), &[]));
    assert!(message.contains("batch size must be positive"), "{message}");
    let message = limit(&job, with(Some(u32::MAX), &[]));
    assert!(message.contains("exceeds the device's"), "{message}");
    for probe in [(32, 0), (0, 18)] {
        let message = limit(&job, with(None, &[(0, 0), probe]));
        assert!(
            message.contains(&format!(
                "({}, {}) is outside the 32x18 image",
                probe.0, probe.1
            )),
            "{message}"
        );
    }
    assert!(
        r.session(&job, with(None, &[(31, 17)])).is_ok(),
        "the last pixel is a valid probe"
    );
    let mut wide = job.clone();
    wide.camera.width = r.limits().max_texture_dimension_2d + 1;
    let message = limit(&wide, SessionOptions::default());
    assert!(message.contains("texture limit"), "{message}");
    let mut invalid = job.clone();
    invalid.settings.max_steps = 0;
    match r.session(&invalid, SessionOptions::default()).err() {
        Some(RenderError::Job(err)) => assert_eq!(err.field, "settings.max_steps"),
        other => panic!("expected a job error, got {other:?}"),
    }

    let mut session = r.session(&job, with(Some(100), &[])).expect("session");
    while session.in_flight().is_none() {
        session.step().expect("step");
    }
    let in_flight = session.in_flight();
    let resized = gpu_job(&oracle_job(16, 18, 1.0, 12));
    match session.publish(&resized, EditPolicy::Cancel) {
        Err(RenderError::Limit(message)) => {
            assert!(message.contains("must keep the image size"), "{message}")
        }
        other => panic!("expected a limit error, got {other:?}"),
    }
    match session.publish(&invalid, EditPolicy::Cancel) {
        Err(RenderError::Job(err)) => assert_eq!(err.field, "settings.max_steps"),
        other => panic!("expected a job error, got {other:?}"),
    }
    assert_eq!(
        (
            session.generation(),
            session.in_flight(),
            session.pinned_revisions()
        ),
        (0, in_flight, 1),
        "a refused revision publishes nothing"
    );
    let frame = session.finish(|_| {}).expect("frame");
    assert!(
        frame
            .diagnostics
            .iter()
            .all(|t| { t[3] == job.revision_word() && t[0] != TerminationClass::Cancelled.code() })
    );
}

// Value: protects=the per-ray accepted-step budget and the MAX_STEPS diagnostics and flag colour shared with the oracle palette; fails_when=the max_steps check is off by one or not packed, or WGSL class_color drifts from sky.rs; why_new=no GPU test ends a ray as anything but SKY, CAPTURED or CANCELLED; seam=none; no_claim=STEP_UNDERFLOW, NULL_DRIFT_EXCEEDED or INVALID_METRIC endings
/// A ray that has taken `max_steps` accepted steps ends MAX_STEPS. Three
/// steps take no ray of the default scene to the sky or the horizon, so
/// every ray, diagnostics texel and pixel says MAX_STEPS after exactly
/// three steps, in the oracle's flag colour.
#[test]
fn max_steps_ends_every_ray_in_the_oracle_flag_colour() {
    let Some(r) = renderer() else { return };
    let mut job = gpu_job(&oracle_job(32, 18, 1.0, 13));
    job.settings.max_steps = 3;
    let (frame, rays) = render(r, &job, SessionOptions::default());
    let max_steps = TerminationClass::MaxSteps;
    for (i, ray) in rays.iter().enumerate() {
        assert_eq!((ray.class(), ray.steps), (Some(max_steps), 3), "pixel {i}");
        assert_eq!(
            frame.diagnostics[i][..2],
            [max_steps.code(), 3],
            "pixel {i}"
        );
        assert_eq!(
            frame.rgba[4 * i..4 * i + 4],
            oracle::sky::class_color(max_steps),
            "pixel {i}"
        );
    }
}

// Value: protects=readbacks through one Renderer shared by several threads (probe_metric, a session's texture and probe readbacks) each return their own results; fails_when=a reader stops polling once its submission is done instead of once its own map callback has run (wait_until reverted to wait, or its settled check dropped), so another thread's poll runs the callback late and the reader finds its buffer unmapped; why_new=only the incidental parallelism of this file's tests reached the race (2 of 25 full runs failed before the fix), this failed every run with either reader reverted (20 of 20 each on an M5 Pro); seam=none; no_claim=the MAX_POLLS bound, a failed mapping or device loss
/// A map callback runs on whichever thread's poll collects it, so threads
/// reading back through one Renderer at once must each wait for their own
/// buffer: every thread gets exactly the results it gets alone.
#[test]
fn threads_sharing_a_renderer_read_back_their_own_results() {
    let Some(r) = renderer() else { return };
    const THREADS: u8 = 8;
    const ROUNDS: usize = 100;
    let params = SceneParams::new(
        &Analytic::Schwarzschild { mass: 1.0 },
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
    let options = || SessionOptions {
        probes: vec![(0, 0), (7, 3), (3, 2)],
        ..Default::default()
    };
    // Thread t probes its own points and renders its own revision.
    let work = |t: u8| {
        let radius = 3.0 + f32::from(t);
        let points: Vec<_> = (0..16u8)
            .map(|i| {
                (
                    [0.0, radius, 0.5, f32::from(i) / 16.0],
                    [-1.0, 0.6, 0.0, 0.8],
                )
            })
            .collect();
        (points, gpu_job(&oracle_job(8, 4, 1.0, 20 + t)))
    };
    // Each thread's results alone, one thread at a time.
    let alone: Vec<_> = (0..THREADS)
        .map(|t| {
            let (points, job) = work(t);
            let samples = r.probe_metric(&params, &points).expect("probe");
            let frame = r.render(&job, options(), |_| {}).expect("render");
            (samples, frame)
        })
        .collect();
    std::thread::scope(|s| {
        for (t, (samples, frame)) in (0..THREADS).zip(&alone) {
            let (points, job) = work(t);
            let options = options();
            s.spawn(move || {
                // Several readbacks of each kind a round, so each kind also
                // overlaps itself on other threads.
                for round in 0..ROUNDS {
                    for _ in 0..4 {
                        let got = r
                            .probe_metric(&params, &points)
                            .unwrap_or_else(|err| panic!("thread {t} round {round}: probe: {err}"));
                        assert_eq!(&got, samples, "thread {t} round {round}: probe");
                    }
                    for _ in 0..2 {
                        let got = r
                            .render(&job, options.clone(), |_| {})
                            .unwrap_or_else(|err| {
                                panic!("thread {t} round {round}: render: {err}")
                            });
                        assert_eq!(&got, frame, "thread {t} round {round}: frame");
                    }
                }
            });
        }
    });
}

/// Renders the 32×18 black-hole scene with `edit` applied to its GPU job and
/// checks that every ray ends in `class` after `steps` steps and `rhs`
/// evaluations, with the oracle's flag colour and a matching diagnostics
/// texel.
fn every_ray_ends(edit: impl Fn(&mut GpuJob), class: TerminationClass, steps: u32, rhs: u32) {
    let Some(r) = renderer() else { return };
    let mut job = gpu_job(&oracle_job(32, 18, 1.0, 16));
    edit(&mut job);
    let (frame, rays) = render(r, &job, SessionOptions::default());
    for (i, ray) in rays.iter().enumerate() {
        assert_eq!(
            (ray.class(), ray.steps, ray.rhs),
            (Some(class), steps, rhs),
            "pixel {i}"
        );
        assert_eq!(
            frame.diagnostics[i],
            [class.code(), steps, rhs, job.revision_word()],
            "pixel {i}"
        );
        assert_eq!(
            frame.rgba[4 * i..4 * i + 4],
            oracle::sky::class_color(class),
            "pixel {i}"
        );
    }
}

// Value: protects=the STEP_UNDERFLOW ending: class, counts, diagnostics and the oracle's flag colour; fails_when=the step-floor check, its class code or its colour drift from the oracle; why_new=no GPU ray ended STEP_UNDERFLOW in any test; seam=none; no_claim=when the floor triggers in real scenes
#[test]
fn step_underflow_ends_every_ray_in_the_oracle_flag_colour() {
    // A step floor of 64 ulp of a 1e10 length unit lies above every first step.
    every_ray_ends(
        |job| job.length_unit = 1e10,
        TerminationClass::StepUnderflow,
        0,
        2,
    );
}

// Value: protects=the NULL_DRIFT_EXCEEDED ending (at the camera event, after projection); fails_when=the drift check, its class code or its colour drift from the oracle; why_new=GPU tests only asserted its absence; seam=none; no_claim=drift growing during integration
#[test]
fn null_drift_ends_every_ray_in_the_oracle_flag_colour() {
    // No f32 ray meets a 1e-30 null tolerance, even projected.
    every_ray_ends(
        |job| job.settings.null_tolerance = 1e-30,
        TerminationClass::NullDriftExceeded,
        0,
        0,
    );
}

// Value: protects=the INVALID_METRIC ending; fails_when=metric_valid stops rejecting the singularity or the class code or colour drift; why_new=only metric_valid itself was probed, never a ray ending on it; seam=none; no_claim=NaN produced mid-integration
#[test]
fn invalid_metric_ends_every_ray_in_the_oracle_flag_colour() {
    // The camera at the singularity: Schwarzschild metric_valid needs r > 0.
    every_ray_ends(
        |job| job.camera.position = [0.0; 4],
        TerminationClass::InvalidMetric,
        0,
        0,
    );
}

// Value: protects=publishing a revision after the frame is done re-traces every batch on it, under either policy, with one revision pinned at the end; fails_when=an idle publish skips batches, cancels nothing wrongly or leaves the old revision pinned; why_new=every publish in the tests had a batch in flight; seam=none; no_claim=publishing while a readback is pending
#[test]
fn publishing_after_done_retraces_on_the_new_revision() {
    let Some(r) = renderer() else { return };
    let first = gpu_job(&oracle_job(32, 18, 1.0, 17));
    let edit = gpu_job(&oracle_job(32, 18, 1.5, 18));
    for policy in [render::EditPolicy::Finish, render::EditPolicy::Cancel] {
        let options = SessionOptions {
            batch_size: Some(100),
            read_back_rays: true,
            ..Default::default()
        };
        let mut session = r.session(&first, options).expect("session");
        while !session.step().expect("step").done {}
        assert_eq!(session.publish(&edit, policy).expect("publish"), 1);
        let mut generations = Vec::new();
        loop {
            let progress = session.step().expect("step");
            generations.extend(progress.batches.iter().map(|b| b.generation));
            if progress.done {
                break;
            }
        }
        assert_eq!(generations, vec![1; 6], "{policy:?}");
        assert_eq!(session.pinned_revisions(), 1, "{policy:?}");
        let frame = session.read_frame().expect("frame");
        assert!(
            frame
                .diagnostics
                .iter()
                .all(|t| t[3] == edit.revision_word()),
            "{policy:?}"
        );
    }
}

// Value: protects=two edits while a batch is in flight keep at most two revisions pinned and the batch completes once on the oldest, never on the intermediate; fails_when=release keeps the intermediate revision or re-pins it; why_new=edit tests publish once; seam=none; no_claim=three or more edits
#[test]
fn two_finish_edits_keep_two_revisions_pinned() {
    let Some(r) = renderer() else { return };
    let first = gpu_job(&oracle_job(32, 18, 1.0, 19));
    let mid = gpu_job(&oracle_job(32, 18, 1.2, 20));
    let last = gpu_job(&oracle_job(32, 18, 1.5, 21));
    let options = SessionOptions {
        batch_size: Some(100),
        read_back_rays: true,
        ..Default::default()
    };
    let mut session = r.session(&first, options).expect("session");
    let mut readbacks = Vec::new();
    while session.in_flight().is_none() {
        readbacks.extend(session.step().expect("step").batches);
    }
    session
        .publish(&mid, render::EditPolicy::Finish)
        .expect("publish");
    session
        .publish(&last, render::EditPolicy::Finish)
        .expect("publish");
    assert_eq!(
        (
            session.pinned_revisions(),
            session.in_flight().unwrap().generation
        ),
        (2, 0)
    );
    loop {
        let progress = session.step().expect("step");
        readbacks.extend(progress.batches);
        if progress.done {
            break;
        }
    }
    let count = |g| readbacks.iter().filter(|b| b.generation == g).count();
    assert_eq!((count(0), count(1), count(2)), (1, 0, 6));
    assert_eq!(session.pinned_revisions(), 1);
}

// Value: protects=readback of textures larger than one staging strip: every texel arrives; fails_when=the last partial strip or a whole strip is dropped; why_new=every other test reads one strip; seam=none; no_claim=texels landing in their own rows (tall_images_read_back_each_strip_from_its_own_rows) or readback speed
#[test]
fn tall_images_read_back_across_strips() {
    let Some(r) = renderer() else { return };
    // 4096 × 2100: 17 diagnostics strips (128 rows each) and 9 image strips.
    let (width, height) = (4096, 2100);
    let mut job = gpu_job(&oracle_job(width, height, 1.0, 22));
    job.settings.max_steps = 3;
    let frame = r
        .render(&job, SessionOptions::default(), |_| {})
        .expect("render");
    let class = TerminationClass::MaxSteps;
    let colour = oracle::sky::class_color(class);
    assert_eq!(frame.diagnostics.len(), (width * height) as usize);
    for (i, t) in frame.diagnostics.iter().enumerate() {
        assert_eq!(
            [t[0], t[1], t[3]],
            [class.code(), 3, job.revision_word()],
            "pixel {i}"
        );
        assert_eq!(frame.rgba[4 * i..4 * i + 4], colour, "pixel {i}");
    }
}

// Value: protects=each readback strip lands in its own rows, image and diagnostics alike; fails_when=a strip is copied from or written to the wrong rows (a copy origin of y: 0 instead of the strip's first row passes the uniform max_steps test); why_new=cycle-2 testing review, confirmed by mutation; seam=none; no_claim=readback speed
#[test]
fn tall_images_read_back_each_strip_from_its_own_rows() {
    let Some(r) = renderer() else { return };
    let (width, height) = (4096, 2100);
    let job = gpu_job(&oracle_job(width, height, 1.0, 24));
    // Rows on both sides of strip boundaries (128 diagnostics rows, 256
    // image rows a strip), the centre row where rays are captured, the last.
    let probes: Vec<(u32, u32)> = [0u32, 127, 128, 255, 256, 1023, 1024, 1050, 2047, 2048, 2099]
        .iter()
        .flat_map(|&y| [0u32, 2048, 4095].map(|x| (x, y)))
        .collect();
    let frame = r
        .render(
            &job,
            SessionOptions {
                probes: probes.clone(),
                ..Default::default()
            },
            |_| {},
        )
        .expect("render");
    let mut steps = std::collections::BTreeSet::new();
    for (&(x, y), ray) in probes.iter().zip(&frame.probes) {
        let i = (y * width + x) as usize;
        assert_eq!(
            frame.diagnostics[i],
            [ray.status & 0xff, ray.steps, ray.rhs, job.revision_word()],
            "({x}, {y})"
        );
        let class = ray.class().expect("a known class");
        if class != TerminationClass::Sky {
            assert_eq!(
                frame.rgba[4 * i..4 * i + 4],
                oracle::sky::class_color(class),
                "({x}, {y})"
            );
        }
        steps.insert(ray.steps);
    }
    // The probes differ, so a misplaced strip shows.
    assert!(steps.len() > 3, "{steps:?}");
}

// Value: protects=a still without diagnostics keeps colours and probes and returns no diagnostics; fails_when=the 1×1 stand-in texture breaks the image or the probes, or diagnostics are read anyway; why_new=read_diagnostics is new; seam=none; no_claim=GPU memory saved
#[test]
fn stills_without_diagnostics_keep_colours_and_probes() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 23));
    let probes = vec![(0, 0), (16, 9)];
    let with = r
        .render(
            &job,
            SessionOptions {
                probes: probes.clone(),
                ..Default::default()
            },
            |_| {},
        )
        .expect("render");
    let without = r
        .render(
            &job,
            SessionOptions {
                probes,
                read_diagnostics: false,
                ..Default::default()
            },
            |_| {},
        )
        .expect("render");
    assert!(without.diagnostics.is_empty());
    assert_eq!(without.rgba, with.rgba);
    assert!(
        without
            .probes
            .iter()
            .zip(&with.probes)
            .all(|(a, b)| same_bits(a, b))
    );
}

// Value: protects=edits that land while the CPU is behind the GPU: a Finish or Cancel publish after the batch already ended on the GPU changes no ray, a Cancel while rays are active ends them CANCELLED, and the old batch's finished count never ends the next batch early; fails_when=the cancel pass touches ended rays, or a stale counter readback (another serial) counts for the new batch; why_new=cycle-2 state-machines review (batch-ended-on-gpu and batch-advancing × publish cells); seam=none; no_claim=edits racing more than one batch
#[test]
fn edits_while_the_cpu_is_behind_the_gpu() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 70));
    let edit = gpu_job(&oracle_job(32, 18, 1.5, 71));
    let (_, reference) = render(r, &job, SessionOptions::default());
    let (_, edited) = render(r, &edit, SessionOptions::default());
    for policy in [EditPolicy::Finish, EditPolicy::Cancel] {
        // Unlimited budget: every ray ends in the first dispatch. Budget 1:
        // rays are still active when the edit lands.
        for (budget, steps) in [(u32::MAX, 1), (1, 3)] {
            let options = SessionOptions {
                read_back_rays: true,
                rhs_budget: budget,
                max_budget_scale: 1,
                rounds_per_submit: 1,
                ..Default::default()
            };
            let mut session = r.session(&job, options).expect("session");
            let mut readbacks = Vec::new();
            while session.in_flight().is_none() {
                readbacks.extend(session.step().expect("step").batches);
            }
            for _ in 0..steps {
                readbacks.extend(session.step().expect("step").batches);
            }
            assert!(session.in_flight().is_some());
            session.publish(&edit, policy).expect("publish");
            session.finish(|b| readbacks.push(b)).expect("finish");
            let old: Vec<_> = readbacks.iter().filter(|b| b.generation == 0).collect();
            assert_eq!(old.len(), 1, "{policy:?} budget {budget}");
            for (i, ray) in old[0].rays.iter().enumerate() {
                match (policy, budget) {
                    (EditPolicy::Cancel, 1) => {
                        assert_eq!(ray.class(), Some(TerminationClass::Cancelled), "ray {i}")
                    }
                    _ => assert!(
                        same_bits(ray, &reference[i]),
                        "{policy:?} budget {budget} ray {i}"
                    ),
                }
            }
            let new: Vec<_> = readbacks.iter().filter(|b| b.generation == 1).collect();
            assert_eq!(new.len(), 1, "{policy:?} budget {budget}");
            for (i, ray) in new[0].rays.iter().enumerate() {
                assert!(
                    same_bits(ray, &edited[i]),
                    "{policy:?} budget {budget} ray {i}"
                );
            }
        }
    }
}

// Value: protects=ray readbacks collected while end_batch waits for a full ray ring are held and delivered once each, in completion order; fails_when=held readbacks are dropped, delivered twice or out of order; why_new=cycle-2 state-machines review (the held-readback path had no test); seam=none; no_claim=how often the ring fills in a real render
#[test]
fn readbacks_held_while_the_ray_ring_is_full_arrive_once_in_order() {
    let Some(r) = renderer() else { return };
    let jobs: Vec<_> = (0..4u8)
        .map(|i| gpu_job(&oracle_job(256, 256, 1.0 + 0.1 * f64::from(i), 50 + i)))
        .collect();
    for policies in [
        [EditPolicy::Cancel; 3],
        [EditPolicy::Cancel, EditPolicy::Cancel, EditPolicy::Finish],
    ] {
        let options = SessionOptions {
            batch_size: Some(16384),
            read_back_rays: true,
            rhs_budget: u32::MAX,
            rounds_per_submit: 8,
            ..Default::default()
        };
        let mut session = r.session(&jobs[0], options).expect("session");
        let mut readbacks = Vec::new();
        for (edit, policy) in jobs[1..].iter().zip(policies) {
            while session.in_flight().is_none() {
                readbacks.extend(session.step().expect("step").batches);
            }
            readbacks.extend(session.step().expect("step").batches);
            session.publish(edit, policy).expect("publish");
        }
        session.finish(|b| readbacks.push(b)).expect("finish");
        let order: Vec<_> = readbacks.iter().map(|b| (b.generation, b.offset)).collect();
        assert_eq!(
            order,
            vec![
                (0, 0),
                (1, 0),
                (2, 0),
                (3, 0),
                (3, 16384),
                (3, 32768),
                (3, 49152)
            ],
            "{policies:?}"
        );
    }
}

// Value: protects=a cancel pass leaves every ray that already ended as it ended, in each terminal class (SKY, CAPTURED, MAX_STEPS, STEP_UNDERFLOW, NULL_DRIFT_EXCEEDED, INVALID_METRIC), bit for bit; fails_when=cancel overwrites an ended ray's status or state; why_new=cycle-2 state-machines review (terminal class × cancel cells); seam=none; no_claim=OUT_OF_DOMAIN (unreachable in milestone 1)
#[test]
fn a_cancel_pass_keeps_every_ray_that_already_ended() {
    let Some(r) = renderer() else { return };
    let edit = gpu_job(&oracle_job(32, 18, 1.5, 43));
    type Edit = fn(&mut GpuJob);
    let cases: [(Edit, Option<TerminationClass>); 5] = [
        // SKY and CAPTURED, checked bit for bit below.
        (|_| {}, None),
        (
            |j| j.settings.max_steps = 1,
            Some(TerminationClass::MaxSteps),
        ),
        (
            |j| j.length_unit = 1e10,
            Some(TerminationClass::StepUnderflow),
        ),
        (
            |j| j.settings.null_tolerance = 1e-30,
            Some(TerminationClass::NullDriftExceeded),
        ),
        (
            |j| j.camera.position = [0.0; 4],
            Some(TerminationClass::InvalidMetric),
        ),
    ];
    for (edit_job, class) in cases {
        let mut job = gpu_job(&oracle_job(32, 18, 1.0, 42));
        edit_job(&mut job);
        let (_, reference) = render(r, &job, SessionOptions::default());
        // An unlimited budget ends every ray in the first advance dispatch,
        // queued before the cancel pass; the CPU has not read the count yet.
        let options = SessionOptions {
            read_back_rays: true,
            rhs_budget: u32::MAX,
            rounds_per_submit: 1,
            ..Default::default()
        };
        let mut session = r.session(&job, options).expect("session");
        let mut readbacks = Vec::new();
        while session.in_flight().is_none() {
            readbacks.extend(session.step().expect("step").batches);
        }
        readbacks.extend(session.step().expect("step").batches);
        session.publish(&edit, EditPolicy::Cancel).expect("publish");
        session.finish(|b| readbacks.push(b)).expect("finish");
        let old = readbacks
            .iter()
            .find(|b| b.generation == 0)
            .expect("cancelled batch");
        for (i, ray) in old.rays.iter().enumerate() {
            assert!(same_bits(ray, &reference[i]), "{class:?} ray {i}");
            if let Some(class) = class {
                assert_eq!(ray.class(), Some(class), "ray {i}");
            }
        }
    }
}

// Value: protects=a cancel pass ends every active ray, including one that holds a rejected step (STATUS_REJECTED above the class byte), so no ray of a cancelled batch reads back ACTIVE; fails_when=cancel compares the whole status word with ACTIVE instead of its class byte (that mutation passed every other test); why_new=cycle-3 state-machines review; seam=none; no_claim=which rays hold a rejected step when the edit lands
#[test]
fn a_cancel_pass_cancels_rays_that_hold_a_rejected_step() {
    let Some(r) = renderer() else { return };
    let job = gpu_job(&oracle_job(32, 18, 1.0, 44));
    let edit = gpu_job(&oracle_job(32, 18, 1.5, 45));
    let mut flagged = 0;
    for steps in 12..=24 {
        let options = SessionOptions {
            read_back_rays: true,
            rhs_budget: 1,
            max_budget_scale: 1,
            rounds_per_submit: 1,
            ..Default::default()
        };
        let mut session = r.session(&job, options).expect("session");
        let mut readbacks = Vec::new();
        while session.in_flight().is_none() {
            readbacks.extend(session.step().expect("step").batches);
        }
        for _ in 0..steps {
            readbacks.extend(session.step().expect("step").batches);
        }
        if session.in_flight().is_none() {
            continue;
        }
        session.publish(&edit, EditPolicy::Cancel).expect("publish");
        session.finish(|b| readbacks.push(b)).expect("finish");
        let old = readbacks
            .iter()
            .find(|b| b.generation == 0)
            .expect("cancelled batch");
        for (i, ray) in old.rays.iter().enumerate() {
            assert_ne!(
                ray.class(),
                Some(TerminationClass::Active),
                "steps {steps} ray {i}"
            );
            if ray.status & 0x100 != 0 && ray.class() == Some(TerminationClass::Cancelled) {
                flagged += 1;
            }
        }
    }
    assert!(
        flagged > 0,
        "no ray held a rejected step when the edit landed"
    );
}

/// A retrace mid-flight leaves nothing of the old revision in the image:
/// right after it the image is transparent, though rays of the old revision
/// were in flight and finished before the cancel pass ran; then the new
/// revision traces to the still a fresh session renders.
#[test]
fn a_retrace_clears_the_image_of_the_old_revision() {
    let Some(r) = renderer() else { return };
    let first = gpu_job(&oracle_job(64, 36, 1.0, 1));
    let edit = GpuJob {
        camera: CameraRays {
            tan_half_fov: first.camera.tan_half_fov * 0.5,
            ..first.camera.clone()
        },
        revision: [2; 32],
        ..first.clone()
    };
    let options = SessionOptions {
        batch_size: Some(500),
        read_diagnostics: false,
        ..Default::default()
    };
    let mut session = r.session(&first, options.clone()).expect("session");
    // Some of the first revision on the image, a batch of it in flight.
    while session.traced_fraction() == 0.0 || session.in_flight().is_none() {
        session.step().expect("step");
    }
    session.retrace(&edit).expect("retrace");
    assert_eq!(session.traced_fraction(), 0.0);
    let cleared = session.read_frame().expect("frame");
    assert!(cleared.rgba.iter().all(|&b| b == 0), "the image is cleared");
    let frame = session.finish(|_| {}).expect("finish");
    let fresh = r.render(&edit, options, |_| {}).expect("render");
    assert_eq!(frame.rgba, fresh.rgba);
}

// Value: protects=a retrace between two batches (none in flight, so nothing to cancel) still clears the image and requeues every batch, and a retrace the session refuses (another size) leaves the revision being traced untouched, its image ending as a fresh session's; fails_when=retrace assumes a batch in flight, skips the clear when there is none, or a refused retrace has already published, pinned or cleared; why_new=state-machines review (D6): only a retrace with a batch in flight was tested; seam=Session::retrace; no_claim=the live render's use of it (live.rs)
/// A retrace between batches clears the image and traces the new revision
/// to a fresh session's still; one of another size is refused, and the
/// session goes on with its revision as if it had not been asked.
#[test]
fn a_retrace_between_batches_and_a_refused_one() {
    let Some(r) = renderer() else { return };
    let first = gpu_job(&oracle_job(64, 36, 1.0, 1));
    let edit = GpuJob {
        camera: CameraRays {
            tan_half_fov: first.camera.tan_half_fov * 0.5,
            ..first.camera.clone()
        },
        revision: [2; 32],
        ..first.clone()
    };
    let options = SessionOptions {
        batch_size: Some(500),
        read_diagnostics: false,
        ..Default::default()
    };
    let fresh = |job: &GpuJob| r.render(job, options.clone(), |_| {}).expect("render").rgba;

    // Between batches: the first ended, the next not started.
    let mut session = r.session(&first, options.clone()).expect("session");
    while session.traced_fraction() == 0.0 || session.in_flight().is_some() {
        session.step().expect("step");
    }
    session.retrace(&edit).expect("retrace");
    assert_eq!(session.traced_fraction(), 0.0);
    assert!(
        session
            .read_frame()
            .expect("frame")
            .rgba
            .iter()
            .all(|&b| b == 0),
        "the image is cleared"
    );
    assert_eq!(session.finish(|_| {}).expect("finish").rgba, fresh(&edit));

    // Refused, with a batch in flight: nothing of it happened.
    let mut session = r.session(&first, options.clone()).expect("session");
    while session.traced_fraction() == 0.0 || session.in_flight().is_none() {
        session.step().expect("step");
    }
    let generation = session.generation();
    let traced = session.traced_fraction();
    let other_size = gpu_job(&oracle_job(32, 18, 1.0, 3));
    assert!(matches!(
        session.retrace(&other_size),
        Err(RenderError::Limit(_))
    ));
    assert_eq!(session.generation(), generation);
    assert_eq!(session.traced_fraction(), traced);
    assert_eq!(session.pinned_revisions(), 1);
    assert_eq!(session.finish(|_| {}).expect("finish").rgba, fresh(&first));
}

// Value: protects=the session cells a live view's preview sessions pass through at every edit: a finished session stepped again stays done, a finished one retraced clears and traces the new revision (take_up's hot path), a publish between batches requeues every batch without cancelling, refused retraces and publishes at either point change nothing, and natively a step with every counter readback pending waits for one instead of reporting `waiting`; fails_when=retrace assumes a batch in flight, a refusal leaves state behind, or the native step stops waiting; why_new=state-machines review, second pass (all-traced and between-batches cells, counters-full x step); seam=Session; no_claim=the browser row of counters-full x step (waiting is true only where readbacks map between frames: the WebGPU drag test)
/// A session's cells between batches and once traced.
#[test]
fn session_cells_between_batches_and_once_traced() {
    let Some(r) = renderer() else { return };
    let first = gpu_job(&oracle_job(64, 36, 1.0, 1));
    let edit = GpuJob {
        camera: CameraRays {
            tan_half_fov: first.camera.tan_half_fov * 0.5,
            ..first.camera.clone()
        },
        revision: [2; 32],
        ..first.clone()
    };
    let other_size = gpu_job(&oracle_job(32, 18, 1.0, 3));
    let options = SessionOptions {
        batch_size: Some(500),
        read_diagnostics: false,
        ..Default::default()
    };
    let fresh = |job: &GpuJob| r.render(job, options.clone(), |_| {}).expect("render").rgba;
    let traced = |options: SessionOptions| {
        let mut s = r.session(&first, options).expect("session");
        while !s.step().expect("step").done {}
        s
    };
    let between = || {
        let mut s = r.session(&first, options.clone()).expect("session");
        while s.traced_fraction() == 0.0 || s.in_flight().is_some() {
            s.step().expect("step");
        }
        s
    };

    // Traced: another step changes nothing.
    let mut s = traced(options.clone());
    let p = s.step().expect("step");
    assert!(p.done && !p.waiting && p.batches.is_empty());
    assert_eq!(
        (s.generation(), s.in_flight(), s.traced_fraction()),
        (0, None, 1.0)
    );
    // Traced, retraced: cleared at once, then the new revision.
    s.retrace(&edit).expect("retrace");
    assert_eq!(s.traced_fraction(), 0.0);
    assert!(
        s.read_frame().expect("frame").rgba.iter().all(|&b| b == 0),
        "cleared"
    );
    assert_eq!(s.finish(|_| {}).expect("finish").rgba, fresh(&edit));

    // Refused, traced or between batches: nothing changes.
    for mut s in [traced(options.clone()), between()] {
        let before = s.traced_fraction();
        assert!(matches!(s.retrace(&other_size), Err(RenderError::Limit(_))));
        assert!(matches!(
            s.publish(&other_size, EditPolicy::Cancel),
            Err(RenderError::Limit(_))
        ));
        assert_eq!(
            (s.generation(), s.traced_fraction(), s.pinned_revisions()),
            (0, before, 1)
        );
        assert_eq!(s.finish(|_| {}).expect("finish").rgba, fresh(&first));
    }

    // Between batches, published: every batch again on the new revision,
    // nothing to cancel, the old revision released.
    let mut s = between();
    assert_eq!(s.publish(&edit, EditPolicy::Finish).expect("publish"), 1);
    assert_eq!((s.pinned_revisions(), s.traced_fraction()), (1, 0.0));
    assert_eq!(s.finish(|_| {}).expect("finish").rgba, fresh(&edit));

    // Natively a step with every counter readback pending waits for the
    // oldest and goes on: never `waiting`.
    let slow = SessionOptions {
        rhs_budget: 1,
        max_budget_scale: 1,
        rounds_per_submit: 1,
        ..options.clone()
    };
    let mut s = r.session(&first, slow).expect("session");
    while s.in_flight().is_none() {
        s.step().expect("step");
    }
    for _ in 0..8 {
        assert!(!s.step().expect("step").waiting);
    }
    assert_eq!(s.finish(|_| {}).expect("finish").rgba, fresh(&first));
}

/// The star sky changes colours, never a ray: every ray ends as on the
/// numbered grid, captured pixels stay black, and the sky is the same in
/// every render.
#[test]
fn the_star_sky_paints_the_same_rays_the_same_way() {
    let Some(r) = renderer() else { return };
    let grid = gpu_job(&oracle_job(160, 90, 1.0, 4));
    let stars = GpuJob {
        sky: render::Sky::Stars,
        ..grid.clone()
    };
    let (grid_frame, grid_rays) = render(r, &grid, SessionOptions::default());
    let (stars_frame, stars_rays) = render(r, &stars, SessionOptions::default());
    assert!(
        grid_rays
            .iter()
            .zip(&stars_rays)
            .all(|(a, b)| same_bits(a, b))
    );
    assert_eq!(grid_frame.diagnostics, stars_frame.diagnostics);
    assert_ne!(grid_frame.rgba, stars_frame.rgba);
    let mut sky = 0;
    for (ray, pixel) in stars_rays.iter().zip(stars_frame.rgba.as_chunks::<4>().0) {
        match ray.class() {
            Some(TerminationClass::Captured) => assert_eq!(*pixel, [0, 0, 0, 255]),
            Some(TerminationClass::Sky) => sky += 1,
            other => panic!("ray ended {other:?}"),
        }
    }
    assert!(sky > 1000, "{sky} sky pixels");
    let again = r
        .render(&stars, SessionOptions::default(), |_| {})
        .expect("render");
    assert_eq!(again.rgba, stars_frame.rgba);
}

/// Mean linear luminance of 8-bit sRGB pixels.
fn mean_luminance(rgba: &[u8]) -> f64 {
    let lum = luminance_blocks(rgba, rgba.len() / 4, 1);
    lum.iter().sum::<f64>() / lum.len() as f64
}

/// The star sky is as bright in a live view's preview as in its full image,
/// at every preview size the site uses, so the canvas does not flash when
/// the full image replaces the preview:
/// the sky is exposed for its radiance, so a star's flux is spread over the
/// sky its disc covers whatever the pixels' size, and the stars too faint
/// for the preview's pixels are too faint to matter.
#[test]
fn the_star_sky_is_as_bright_in_a_preview_as_in_full() {
    let Some(r) = renderer() else { return };
    for (mass, look) in [(1.0, [0.0, 30.0, 0.0]), (1.0, [30.0, 0.0, 10.0])] {
        let at = |width, height| {
            let job = Job::new(
                Analytic::Schwarzschild { mass },
                Camera {
                    position: [0.0, 0.0, -30.0, 0.0],
                    forward: look,
                    up: [0.0, 0.0, 1.0],
                    vertical_fov_deg: 60.0,
                    width,
                    height,
                },
                Settings::default(),
                [5; 32],
            )
            .expect("valid job");
            GpuJob {
                sky: render::Sky::Stars,
                ..gpu_job(&job)
            }
        };
        let options = || SessionOptions {
            read_diagnostics: false,
            ..Default::default()
        };
        let full = mean_luminance(
            &r.render(&at(1280, 720), options(), |_| {})
                .expect("full")
                .rgba,
        );
        // The site's previews range from 10 000 pixels to the full image.
        for budget in [10_000, 100_000, 400_000] {
            let (pw, ph) = render::live::preview_size(1280, 720, budget);
            let preview = mean_luminance(
                &r.render(&at(pw, ph), options(), |_| {})
                    .expect("preview")
                    .rgba,
            );
            eprintln!(
                "star sky looking {look:?}: mean luminance {full:.5} full, {preview:.5} at {pw}x{ph}"
            );
            assert!(
                (preview / full - 1.0).abs() < 0.1,
                "{pw}x{ph}: preview {preview} against full {full}"
            );
        }
    }
}

// Value: protects=stars at the corners of a wide view (100° FOV, as in the Photon sphere preset) stay pixel-sized rather than bloating by ~1/cos²θ radially (~7× at 100° corners) when sized from the centre pixel; fails_when=stars_over reverts to the centre pixel's angle (corner stars bloat to >3× the centre RMS radius and >10× the lit pixel area), or star_cells drops corner stars so the corner goes dark; why_new=TODOS.md "Star discs of each pixel's own size"; seam=Renderer::render with Sky::Stars in flat space; no_claim=lensing stretch near a black hole
#[test]
fn corner_stars_stay_pixel_sized_on_a_wide_view() {
    let Some(r) = renderer() else { return };
    let (w, h) = (1280u32, 720u32);
    let fov = 100.0_f64;
    let render_view = |forward: [f64; 3]| {
        let job = Job::new(
            Analytic::Minkowski,
            Camera {
                position: [0.0, 0.0, 0.0, 0.0],
                forward,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: fov,
                width: w,
                height: h,
            },
            Settings::default(),
            [7; 32],
        )
        .expect("valid job");
        let gj = GpuJob {
            sky: render::Sky::Stars,
            ..gpu_job(&job)
        };
        let frame = r
            .render(
                &gj,
                SessionOptions {
                    read_diagnostics: false,
                    ..Default::default()
                },
                |_| {},
            )
            .expect("render");
        (job, frame.rgba)
    };
    let lum_grid = |rgba: &[u8]| -> Vec<f64> { luminance_blocks(rgba, w as usize, 1) };
    // Measure an isolated star around peak (cx, cy) within half-window `rad`:
    // subtract the window's border median as background, then flood-fill the
    // star's own connected disc above 10% of peak (ignoring unrelated nearby
    // stars in the window) and return (rms_radius_px, lit_pixels, peak_above_bg).
    let measure_star = |lum: &[f64], cx: i32, cy: i32, rad: i32| -> (f64, usize, f64) {
        let mut border = Vec::new();
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                if dx.abs() == rad || dy.abs() == rad {
                    let i = (cy + dy) as usize * w as usize + (cx + dx) as usize;
                    border.push(lum[i]);
                }
            }
        }
        border.sort_by(f64::total_cmp);
        let bg = border[border.len() / 2];
        let val = |x: i32, y: i32| (lum[y as usize * w as usize + x as usize] - bg).max(0.0);
        let peak = val(cx, cy);
        let threshold = 0.1 * peak;
        let side = (2 * rad + 1) as usize;
        let mut seen = vec![false; side * side];
        let mut stack = vec![(0i32, 0i32)];
        seen[rad as usize * side + rad as usize] = true;
        let mut pixels = Vec::new();
        while let Some((dx, dy)) = stack.pop() {
            let v = val(cx + dx, cy + dy);
            if v < threshold {
                continue;
            }
            pixels.push((f64::from(dx), f64::from(dy), v));
            for (nx, ny) in [(dx - 1, dy), (dx + 1, dy), (dx, dy - 1), (dx, dy + 1)] {
                if nx.abs() <= rad && ny.abs() <= rad {
                    let idx = (ny + rad) as usize * side + (nx + rad) as usize;
                    if !seen[idx] {
                        seen[idx] = true;
                        stack.push((nx, ny));
                    }
                }
            }
        }
        let wsum: f64 = pixels.iter().map(|p| p.2).sum();
        let ox = pixels.iter().map(|p| p.0 * p.2).sum::<f64>() / wsum;
        let oy = pixels.iter().map(|p| p.1 * p.2).sum::<f64>() / wsum;
        let r2sum: f64 = pixels
            .iter()
            .map(|p| p.2 * ((p.0 - ox).powi(2) + (p.1 - oy).powi(2)))
            .sum();
        ((r2sum / wsum).sqrt(), pixels.len(), peak)
    };

    // Look along +x (same direction as the 100° Photon sphere preset, without
    // the hole's lensing) and find the brightest unsaturated star across the
    // four outer corners (keeping 20 px from the border for a clean window).
    let (wide_job, wide_rgba) = render_view([1.0, 0.0, 0.0]);
    let wide_lum = lum_grid(&wide_rgba);
    let rad = 16i32;
    let corners = [
        (20..220i32, 20..140i32),
        ((w as i32 - 220)..(w as i32 - 20), 20..140i32),
        (20..220i32, (h as i32 - 140)..(h as i32 - 20)),
        (
            (w as i32 - 220)..(w as i32 - 20),
            (h as i32 - 140)..(h as i32 - 20),
        ),
    ];
    let mut best = (0.0_f64, 0i32, 0i32);
    for (xs, ys) in corners {
        for y in ys {
            for x in xs.clone() {
                let v = wide_lum[y as usize * w as usize + x as usize];
                if v > best.0 && v < 0.95 {
                    best = (v, x, y);
                }
            }
        }
    }
    let (peak_val, cx, cy) = best;
    assert!(
        peak_val > 0.2,
        "expected a bright unsaturated star in the corners, got peak luminance {peak_val}"
    );
    let (corner_rms, corner_lit, corner_peak) = measure_star(&wide_lum, cx, cy, rad);

    // Point a second 100° camera straight at that corner pixel's sky direction
    // so the very same star sits at the image centre.
    let ndc_x = 2.0 * ((f64::from(cx) + 0.5) / f64::from(w)) - 1.0;
    let ndc_y = 1.0 - 2.0 * ((f64::from(cy) + 0.5) / f64::from(h));
    let ray = wide_job.ray_at(ndc_x, ndc_y);
    let dir = [ray.k[1], ray.k[2], ray.k[3]];
    let (_, centred_rgba) = render_view(dir);
    let centred_lum = lum_grid(&centred_rgba);
    // Locate the star's exact peak within a few pixels of the centre.
    let (mut c_best, mut ccx, mut ccy) = (0.0_f64, w as i32 / 2, h as i32 / 2);
    for y in (h as i32 / 2 - 4)..=(h as i32 / 2 + 4) {
        for x in (w as i32 / 2 - 4)..=(w as i32 / 2 + 4) {
            let v = centred_lum[y as usize * w as usize + x as usize];
            if v > c_best {
                c_best = v;
                ccx = x;
                ccy = y;
            }
        }
    }
    let (centre_rms, centre_lit, centre_peak) = measure_star(&centred_lum, ccx, ccy, rad);
    eprintln!(
        "100° corner star at ({cx}, {cy}): rms={corner_rms:.2} px, lit={corner_lit} px, peak={corner_peak:.3}; \
         same star at centre ({ccx}, {ccy}): rms={centre_rms:.2} px, lit={centre_lit} px, peak={centre_peak:.3}"
    );
    // Before per-pixel sizing, this corner star bloated to >3× the centre RMS
    // radius and >8× the lit pixel count; with √dΩ sizing its pixel area stays
    // close to the centre's and its RMS radius stays well below 2× the centre's.
    assert!(
        corner_rms < 2.0 * centre_rms,
        "corner star bloated: rms {corner_rms:.2} px vs centre {centre_rms:.2} px"
    );
    assert!(
        corner_lit <= 3 * centre_lit.max(1),
        "corner star covers too many pixels: {corner_lit} vs centre {centre_lit}"
    );
    // Because the corner pixel subtends a smaller solid angle (~cos³θ) than a
    // centre pixel of the same 100° view, flux conservation (exposure ∝ 1/dΩ)
    // makes the unsaturated star noticeably brighter at the corner than at the
    // centre; reverting exposure to centre-pixel scaling would leave corner_peak
    // near or below centre_peak.
    assert!(
        corner_peak > 1.5 * centre_peak,
        "corner star failed to brighten with smaller pixel solid angle: peak {corner_peak:.3} vs centre {centre_peak:.3}"
    );
}

/// The camera range the live canvas allows: at its ends and between them,
/// looking at the hole, away from it, along the horizon and obliquely, with
/// narrow and wide fields of view and both ends of the tolerance range, no
/// GPU ray ends in a failure class. At the far end the field of view is
/// also narrowed until the shadow fills the frame, so its rays are sampled.
#[test]
fn the_camera_range_ends_no_ray_in_a_failure_class() {
    let Some(r) = renderer() else { return };
    let (near, far) = render::CAMERA_DISTANCE_RANGE;
    let views = [
        ("at the hole", [0.0, 1.0, 0.0]),
        ("away", [0.0, -1.0, 0.0]),
        ("along the horizon", [1.0, 0.0, 0.0]),
        ("oblique", [1.0, 1.0, 0.5]),
    ];
    let shadow_fov = 4.0 * 3.0 * 3f64.sqrt() / far * 180.0 / std::f64::consts::PI;
    let mut cases = Vec::new();
    for distance in [near, 2.01, 2.1, 3.0, 6.0, 30.0, 1000.0, 30_000.0, far] {
        for (view, forward) in views {
            for fov in [1.0, 60.0, 150.0] {
                cases.push((distance, view, forward, fov));
            }
        }
    }
    cases.push((far, "at the shadow", [0.0, 1.0, 0.0], shadow_fov));
    let mut failures = Vec::new();
    for (distance, view, forward, fov) in cases {
        let job = Job::new(
            Analytic::Schwarzschild { mass: 1.0 },
            Camera {
                position: [0.0, 0.0, -distance, 0.0],
                forward,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: fov,
                width: 48,
                height: 27,
            },
            Settings {
                r_sky: 2.0 * far,
                ..Settings::default()
            },
            [6; 32],
        )
        .expect("valid job");
        for tolerance in [render::MIN_TOLERANCE, 1e-6] {
            let gj = GpuJob {
                settings: GpuSettings {
                    rtol: tolerance,
                    atol: tolerance,
                    ..GpuSettings::default()
                },
                ..gpu_job(&job)
            };
            let frame = r
                .render(&gj, SessionOptions::default(), |_| {})
                .expect("render");
            let failed = frame
                .diagnostics
                .iter()
                .filter(|t| {
                    t[0] != TerminationClass::Sky.code()
                        && t[0] != TerminationClass::Captured.code()
                })
                .count();
            if failed > 0 {
                failures.push(format!(
                    "{distance} M, {view}, {fov}°, tolerance {tolerance:e}: {failed} rays"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "rays in a failure class:\n{}",
        failures.join("\n")
    );
}

/// Linear luminance of 8-bit sRGB pixels, row-major, `width` wide;
/// `factor` sums each `factor`×`factor` block into one pixel.
fn luminance_blocks(rgba: &[u8], width: usize, factor: usize) -> Vec<f64> {
    let height = rgba.len() / 4 / width;
    let linear = |b: u8| {
        let c = f64::from(b) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = |i: usize| {
        let p = &rgba[4 * i..4 * i + 3];
        0.2126 * linear(p[0]) + 0.7152 * linear(p[1]) + 0.0722 * linear(p[2])
    };
    let (w, h) = (width / factor, height / factor);
    let mut out = vec![0.0; w * h];
    for y in 0..h * factor {
        for x in 0..w * factor {
            out[(y / factor) * w + x / factor] += lum(y * width + x);
        }
    }
    out
}

/// `values` (`width` wide) with every value replaced by the sum of its 3×3
/// neighbourhood, so a sampling phase difference counts less than a shift.
fn blurred(values: &[f64], width: usize) -> Vec<f64> {
    let height = values.len() / width;
    let mut out = vec![0.0; values.len()];
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            for dy in 0..3 {
                for dx in 0..3 {
                    out[y * width + x] += values[(y + dy - 1) * width + x + dx - 1];
                }
            }
        }
    }
    out
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma) * (x - ma);
        bb += (y - mb) * (y - mb);
    }
    ab / (aa * bb).sqrt()
}

/// The stars stay where they are whatever the pixel size: a live view's
/// preview and its full image show the same stars in the same places, so
/// nothing jumps when the full image replaces the preview. The sky away
/// from the Milky Way at half and full size correlate, pixel block for
/// pixel block, once the full image is summed down to the half's pixels and
/// both are blurred over 3×3 pixels (a star sampled at another phase of its
/// pixel is not a star moved).
#[test]
fn the_stars_stay_put_at_every_pixel_size() {
    let Some(r) = renderer() else { return };
    let at = |width, height| {
        let job = Job::new(
            Analytic::Minkowski,
            Camera {
                position: [0.0, 0.0, -30.0, 0.0],
                // Towards the Milky Way's pole: stars, hardly any glow.
                forward: [-0.548, 0.179, 0.817],
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 40.0,
                width,
                height,
            },
            Settings::default(),
            [7; 32],
        )
        .expect("valid job");
        let job = GpuJob {
            sky: render::Sky::Stars,
            ..gpu_job(&job)
        };
        r.render(&job, SessionOptions::default(), |_| {})
            .expect("render")
            .rgba
    };
    let half = blurred(&luminance_blocks(&at(480, 270), 480, 1), 480);
    let full = blurred(&luminance_blocks(&at(960, 540), 960, 2), 480);
    let c = correlation(&half, &full);
    eprintln!("star sky at 480x270 against 960x540 averaged down: correlation {c:.3}");
    // About 0.94; with stars placed by the pixel size it was 0.55.
    assert!(c > 0.85, "correlation {c}");
}

// Value: protects=the accretion disk (accretion_disk.wgsl env_glow/env_add_glow): painted on top of unchanged ray paths (crossing rays end as DISK), its approaching side brightened only in the physical look; fails_when=the disk is not painted, bends rays, or the shift g is inverted, dropped or applied in the film look; why_new=no test rendered a disk; seam=none; no_claim=the disk's colours or brightness against a referee (only crossing geometry is checked against the oracle)
/// A Kerr hole (a = 0.6 M) with the film's disk, seen from 30 M a few
/// degrees above it. The disk is light the rays collect on their way, so
/// every ray follows the same path and ends at the same state as without one
/// (crossing rays finish classed `DISK`); the disk only changes pixels and
/// class. The gas orbits with the hole, counter-clockwise seen from +z:
/// from a camera on −y, the left (−x) side moves towards it, so with the
/// Doppler and gravitational shifts the left side outshines the right many
/// times over (James et al. 2015, arXiv:1502.03808, section 4.1.2; about 15
/// times in summed sRGB here, where the bright side burns to white), and the
/// film look, which leaves the shifts out, keeps the two sides even (1.00).
#[test]
fn an_accretion_disk_paints_over_unchanged_rays_and_shifts_only_in_the_physical_look() {
    let Some(r) = renderer() else { return };
    let (width, height) = (240, 135);
    let (mass, spin) = (1.0, 0.6);
    let (dist, elevation) = (30.0, 6.0_f64.to_radians());
    let oracle = Job::new(
        Analytic::Kerr { mass, spin },
        Camera {
            position: [0.0, 0.0, -dist * elevation.cos(), dist * elevation.sin()],
            forward: [0.0, dist * elevation.cos(), -dist * elevation.sin()],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 50.0,
            width,
            height,
        },
        Settings::default(),
        [0x5d; 32],
    )
    .expect("valid Kerr job");
    let plain = gpu_job(&oracle);
    let with_disk = |film_look| GpuJob {
        disk: Some(render::Disk {
            inner_radius: metric::kerr_prograde_isco_radius(mass, spin),
            outer_radius: 15.0,
            temperature: 4500.0,
            film_look,
            telescope: None,
        }),
        ..plain.clone()
    };
    let (none, none_rays) = render(r, &plain, SessionOptions::default());
    // Per side of the image, the brightness the disk adds: the sum over
    // its pixels of the increase in the sRGB channels.
    let added = |frame: &Frame, none: &Frame| {
        let mut sides = [0.0_f64; 2];
        let mut painted = 0;
        for (i, (a, b)) in frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(none.rgba.as_chunks::<4>().0)
            .enumerate()
        {
            let gain: f64 = (0..3).map(|c| f64::from(a[c]) - f64::from(b[c])).sum();
            if gain.abs() > 3.0 {
                painted += 1;
            }
            let x = i % width as usize;
            if x != width as usize / 2 {
                sides[usize::from(x > width as usize / 2)] += gain.max(0.0);
            }
        }
        (painted, sides)
    };
    let mut ratios = Vec::new();
    let mut depths = Vec::new();
    for film_look in [true, false] {
        let job = with_disk(film_look);
        let (frame, rays) = render(r, &job, SessionOptions::default());
        // The disk's optical depth, its emission without the shift.
        depths.push(
            rays.iter()
                .map(|ray| ray.disk_sums()[1])
                .collect::<Vec<_>>(),
        );
        // The same ray paths, bit for bit, apart from the light they
        // collected and the DISK class on rays that crossed the disk.
        let mut disk_rays = 0usize;
        for (i, (a, b)) in rays.iter().zip(&none_rays).enumerate() {
            assert_eq!(
                (a.x, a.k, a.steps, a.rhs),
                (b.x, b.k, b.steps, b.rhs),
                "film_look {film_look}, pixel {i}"
            );
            if a.class() == Some(TerminationClass::Disk) {
                disk_rays += 1;
            } else {
                assert_eq!(a.status, b.status, "film_look {film_look}, pixel {i}");
            }
        }
        assert!(
            disk_rays > 1000,
            "film_look {film_look}: {disk_rays} disk rays"
        );
        let (painted, [left, right]) = added(&frame, &none);
        let fraction = painted as f64 / (width * height) as f64;
        let ratio = left / right.max(1.0);
        eprintln!(
            "disk film_look {film_look}: {:.1}% of pixels painted, left/right brightness {ratio:.2}",
            100.0 * fraction
        );
        assert!(fraction > 0.05, "film_look {film_look}: {fraction}");
        ratios.push(ratio);
    }
    let [film, physical] = ratios[..] else {
        unreachable!()
    };
    assert!((0.67..1.5).contains(&film), "film look left/right {film}");
    assert!(physical > 2.0, "physical look left/right {physical}");
    // The shifts change the disk's light, never how much it hides: gas
    // redshifted dark is as opaque as in the film look (adversarial review:
    // the depth was rebuilt from the shifted light, so it went see-through).
    assert!(depths[0].iter().any(|&d| d > 0.0));
    assert_eq!(
        depths[0], depths[1],
        "optical depth per ray, film vs physical"
    );
    // A hole spinning the other way turns its gas the other way: the right
    // side approaches and outshines the left, also for a spin so small that
    // g_tφ rounds away in f32 (adversarial review: the sense came from it).
    for reversed in [-spin, -1e-9] {
        let mirrored = GpuJob {
            metric: Analytic::Kerr {
                mass,
                spin: reversed,
            },
            ..with_disk(false)
        };
        let (frame, _) = render(r, &mirrored, SessionOptions::default());
        let (none, _) = render(
            r,
            &GpuJob {
                disk: None,
                ..mirrored.clone()
            },
            SessionOptions::default(),
        );
        let (_, [left, right]) = added(&frame, &none);
        let ratio = left / right.max(1.0);
        eprintln!("disk at spin {reversed}: left/right brightness {ratio:.2}");
        assert!(ratio < 0.5, "spin {reversed}: left/right {ratio}");
    }
}

// Value: protects=the disk hides what lies behind it, also its own far side and the images that circle the hole: a crossing's light is dimmed by the crossings in front of it; fails_when=env_glow adds each crossing's light undimmed (the light equals the depth in the film look), dims the first crossing by itself, or the sums lose a crossing; why_new=the code review's note that later crossings were not dimmed; seam=GpuRay::glow and disk_sums; no_claim=the right opacity (DISK_OPACITY is a look, James et al. 2015 call the disk marginally optically thick)
/// Rays leave the camera towards the past, so the first crossing a ray meets
/// is the one nearest the camera. In the film look every crossing gives its
/// emission S as light, dimmed by exp(−κ·D) of the depth D in front of it:
/// a ray that crosses once collects S, all of it; a ray that passes the near
/// side and then, bent under the hole, the far side's underside collects
/// less than the depth it summed. The light equals the emission seen, the
/// sum the colour is weighed by.
#[test]
fn later_disk_crossings_are_dimmed_by_the_disk_in_front() {
    let Some(r) = renderer() else { return };
    let (width, height) = (240, 135);
    let (mass, spin) = (1.0, 0.6);
    let (dist, elevation) = (30.0, 6.0_f64.to_radians());
    let oracle = Job::new(
        Analytic::Kerr { mass, spin },
        Camera {
            position: [0.0, 0.0, -dist * elevation.cos(), dist * elevation.sin()],
            forward: [0.0, dist * elevation.cos(), -dist * elevation.sin()],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 50.0,
            width,
            height,
        },
        Settings::default(),
        [0x5d; 32],
    )
    .expect("valid Kerr job");
    let job = GpuJob {
        disk: Some(render::Disk {
            inner_radius: metric::kerr_prograde_isco_radius(mass, spin),
            outer_radius: 15.0,
            temperature: 4500.0,
            film_look: true,
            telescope: None,
        }),
        ..gpu_job(&oracle)
    };
    let (_, rays) = render(r, &job, SessionOptions::default());
    let (mut once, mut behind, mut dimmed) = (0, 0, 0);
    for (i, ray) in rays.iter().enumerate() {
        let [seen, depth] = ray.disk_sums();
        let light = ray.glow;
        // The seen emission is summed in bfloat16, 2⁻⁸ relative precision,
        // rounded at every crossing.
        let close = |a: f32, b: f32| (a - b).abs() <= 2e-2 * a.abs().max(b.abs()) + 1e-4;
        assert!(close(light, seen), "pixel {i}: light {light}, seen {seen}");
        assert!(
            seen <= depth + 2e-2 * depth + 1e-4,
            "pixel {i}: seen {seen} > depth {depth}"
        );
        if depth > 0.0 {
            if close(seen, depth) {
                once += 1;
            } else {
                behind += 1;
                if light < 0.9 * depth {
                    dimmed += 1;
                }
            }
        }
    }
    eprintln!(
        "disk crossings: {once} rays see all they cross, {behind} see some of it through the disk, {dimmed} lose over 10 %"
    );
    assert!(once > 1000, "{once}");
    assert!(dimmed > 20, "{dimmed} of {behind}");
}

/// The site's "Edge on" preset puts the camera exactly in the disk's plane,
/// inside the disk. Every ray then starts on the plane, and a ray leaving it
/// downward must not count that start as a crossing: that would paint the
/// disk's glow at the camera's own place over the whole lower half of the
/// picture. The hole and the disk are mirror symmetric across the plane, so
/// the upper and lower halves of the picture must gain the same light.
#[test]
fn a_camera_in_the_disk_plane_sees_both_halves_alike() {
    let Some(r) = renderer() else { return };
    let (width, height) = (240, 135);
    let (mass, spin) = (1.0, 0.6);
    let oracle = Job::new(
        Analytic::Kerr { mass, spin },
        Camera {
            position: [0.0, 0.0, -20.0, 0.0],
            forward: [0.0, 20.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 90.0,
            width,
            height,
        },
        Settings::default(),
        [0x5d; 32],
    )
    .expect("valid Kerr job");
    let plain = gpu_job(&oracle);
    let job = GpuJob {
        disk: Some(render::Disk {
            inner_radius: metric::kerr_prograde_isco_radius(mass, spin),
            outer_radius: 30.0,
            temperature: 4500.0,
            film_look: false,
            telescope: None,
        }),
        ..plain.clone()
    };
    let (none, _) = render(r, &plain, SessionOptions::default());
    let (frame, _) = render(r, &job, SessionOptions::default());
    // Per half of the image, the summed increase in the sRGB channels; the
    // middle row lies on the plane and belongs to neither half.
    let mut halves = [0.0_f64; 2];
    for (i, (a, b)) in frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(none.rgba.as_chunks::<4>().0)
        .enumerate()
    {
        let y = i / width as usize;
        if y != height as usize / 2 {
            let gain: f64 = (0..3).map(|c| f64::from(a[c]) - f64::from(b[c])).sum();
            halves[usize::from(y > height as usize / 2)] += gain.max(0.0);
        }
    }
    let [upper, lower] = halves;
    eprintln!("in-plane camera: disk light upper {upper:.0}, lower {lower:.0}");
    assert!(upper > 1000.0, "the disk shows: {upper}");
    let ratio = lower / upper;
    assert!((0.9..1.1).contains(&ratio), "lower/upper {ratio}");
}
