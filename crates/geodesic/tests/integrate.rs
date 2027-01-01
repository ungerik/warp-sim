//! The integration loop's failure classes and the k^t completion, on test
//! metrics built from the public `MetricProvider` trait. The physical
//! classes (SKY, CAPTURED, MAX_STEPS, NULL_DRIFT_EXCEEDED mid-ray) are checked
//! on Schwarzschild in the oracle crate; the classes here never occur for the
//! milestone-1 analytic metrics but are part of the termination contract
//! shared with the WGSL integrator.

use geodesic::{
    Kind, Limits, RayState, TerminationClass, Tolerances, complete_time_component, integrate,
};
use metric::{
    Analytic, Chart, ETA, FlatSlice, Mat4, MetricProvider, Minkowski, TracingDirection, Vec4,
    WarpBubble, inner,
};

/// Where flat spacetime breaks down past the plane x = 1.
#[derive(Clone, Copy, Debug)]
enum Wall {
    /// No wall: plain Minkowski (the control row).
    None,
    /// `valid` is false.
    Invalid,
    /// `in_domain` is false.
    OutOfDomain,
    /// The acceleration is NaN while the metric stays valid, so every step
    /// that reaches the wall is rejected.
    SingularAcceleration,
    /// Inside a "horizon" whose metric no longer makes the ray null, so the
    /// state there is both captured and drifted.
    DriftingHorizon,
}

struct WalledFlat(Wall);

impl WalledFlat {
    fn beyond(&self, x: &Vec4, wall: Wall) -> bool {
        std::mem::discriminant(&self.0) == std::mem::discriminant(&wall) && x[1] > 1.0
    }
}

impl MetricProvider for WalledFlat {
    fn chart(&self) -> Chart {
        Chart::Cartesian
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        let mut g = ETA;
        if self.beyond(x, Wall::DriftingHorizon) {
            g[1][1] = 4.0;
        }
        g
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        let mut g = ETA;
        if self.beyond(x, Wall::DriftingHorizon) {
            g[1][1] = 0.25;
        }
        g
    }

    fn geodesic_acceleration(&self, x: &Vec4, _k: &Vec4) -> Vec4 {
        if self.beyond(x, Wall::SingularAcceleration) {
            [f64::NAN; 4]
        } else {
            [0.0; 4]
        }
    }

    fn valid(&self, x: &Vec4) -> bool {
        x.iter().all(|c| c.is_finite()) && !self.beyond(x, Wall::Invalid)
    }

    fn in_domain(&self, x: &Vec4) -> bool {
        !self.beyond(x, Wall::OutOfDomain)
    }

    fn stationarity_frame(&self, _x: &Vec4) -> Option<Vec4> {
        Some([1.0, 0.0, 0.0, 0.0])
    }

    fn inside_horizon(&self, x: &Vec4, _delta: f64) -> bool {
        self.beyond(x, Wall::DriftingHorizon)
    }
}

fn limits() -> Limits {
    Limits {
        tolerances: Tolerances {
            rtol: 1e-12,
            atol: 1e-12,
        },
        r_sky: 100.0,
        capture_delta: 0.01,
        max_steps: 100_000,
        null_tolerance: 1e-6,
        t_end: None,
        length_unit: 1.0,
        disk: None,
    }
}

/// A future-directed null ray from the origin along +x, towards the wall.
fn towards_wall() -> RayState {
    RayState {
        x: [0.0; 4],
        k: [1.0, 1.0, 0.0, 0.0],
    }
}

/// Every failure class is reported where it occurs, on the start state (no
/// step taken, state untouched) and mid-ray, instead of turning into SKY, a
/// hang or CAPTURED. Flat walls stand in for real singular metrics.
#[test]
fn failure_classes_are_reported_where_they_occur() {
    let start = towards_wall();
    let at = |x: f64| RayState {
        x: [0.0, x, 0.0, 0.0],
        ..start
    };
    let cases: [(&str, Wall, RayState, TerminationClass, bool); 13] = [
        // Control: the same ray escapes when nothing is in its way.
        ("no wall", Wall::None, start, TerminationClass::Sky, true),
        (
            "k^t = 0 at the start",
            Wall::None,
            RayState {
                k: [0.0, 1.0, 0.0, 0.0],
                ..start
            },
            TerminationClass::InvalidMetric,
            false,
        ),
        (
            "non-finite k^t at the start",
            Wall::None,
            RayState {
                k: [f64::NAN, 1.0, 0.0, 0.0],
                ..start
            },
            TerminationClass::InvalidMetric,
            false,
        ),
        (
            "starts at an invalid point",
            Wall::Invalid,
            RayState {
                x: [0.0, 2.0, 0.0, 0.0],
                ..start
            },
            TerminationClass::InvalidMetric,
            false,
        ),
        (
            "runs into an invalid region",
            Wall::Invalid,
            start,
            TerminationClass::InvalidMetric,
            true,
        ),
        (
            "leaves the domain",
            Wall::OutOfDomain,
            start,
            TerminationClass::OutOfDomain,
            true,
        ),
        (
            "singular acceleration",
            Wall::SingularAcceleration,
            start,
            TerminationClass::StepUnderflow,
            true,
        ),
        (
            "drifted state inside the horizon",
            Wall::DriftingHorizon,
            start,
            TerminationClass::NullDriftExceeded,
            true,
        ),
        (
            "starts outside the domain",
            Wall::OutOfDomain,
            at(2.0),
            TerminationClass::OutOfDomain,
            false,
        ),
        (
            "starts drifted inside the horizon (drift wins over capture)",
            Wall::DriftingHorizon,
            at(2.0),
            TerminationClass::NullDriftExceeded,
            false,
        ),
        (
            "starts beyond the sky, moving outward",
            Wall::None,
            at(200.0),
            TerminationClass::Sky,
            false,
        ),
        (
            "starts against the singular wall",
            Wall::SingularAcceleration,
            at(1.0 - 1e-15),
            TerminationClass::StepUnderflow,
            false,
        ),
        (
            "zero step budget",
            Wall::None,
            start,
            TerminationClass::MaxSteps,
            false,
        ),
    ];
    for (label, wall, start, expected, steps_taken) in cases {
        let mut l = limits();
        if label == "zero step budget" {
            l.max_steps = 0;
        }
        let trace = integrate(&WalledFlat(wall), start, Kind::Null, &l, |_| {});
        assert_eq!(trace.class, expected, "{label}: {trace:?}");
        assert!(trace.class.is_terminal(), "{label}");
        if steps_taken {
            assert!(trace.steps > 0, "{label}: stopped at the start state");
        } else {
            assert_eq!(trace.steps, 0, "{label}: took a step");
            if expected != TerminationClass::StepUnderflow && expected != TerminationClass::MaxSteps
            {
                assert_eq!(
                    trace.rhs_evaluations, 0,
                    "{label}: integrated a ray that the start checks reject"
                );
            }
            let bits = |s: &RayState| (s.x.map(f64::to_bits), s.k.map(f64::to_bits));
            assert_eq!(bits(&trace.state), bits(&start), "{label}: state moved");
        }
    }

    // The underflow stops at the wall instead of stepping through it.
    let trace = integrate(
        &WalledFlat(Wall::SingularAcceleration),
        towards_wall(),
        Kind::Null,
        &limits(),
        |_| {},
    );
    let x = trace.state.x[1];
    assert!(x <= 1.0 && x > 1.0 - 1e-9, "stopped at x = {x}");

    // A ray that starts beyond the sky moving inward, with its periapsis
    // (r = 120) still outside r_sky = 100, ends SKY at the first state moving
    // outward again, never at a pre-periapsis state.
    let trace = integrate(
        &WalledFlat(Wall::None),
        RayState {
            x: [0.0, 120.0, -300.0, 0.0],
            k: [1.0, 0.0, 1.0, 0.0],
        },
        Kind::Null,
        &limits(),
        |_| {},
    );
    let s = trace.state;
    assert_eq!(trace.class, TerminationClass::Sky, "{trace:?}");
    assert!(
        s.x[1] * s.k[1] + s.x[2] * s.k[2] + s.x[3] * s.k[3] >= 0.0,
        "inward final state {s:?}"
    );
    // The periapsis was passed (min_radius is a Hermite estimate inside a
    // step as long as r; the old pre-periapsis stop reported 172.5).
    assert!((trace.min_radius - 120.0).abs() < 2.0, "{trace:?}");

    // A start inside the horizon is captured without stepping.
    let schwarzschild =
        Analytic::Schwarzschild { mass: 1.0 }.provider(TracingDirection::BackwardNull);
    let x = [0.0, 1.5, 0.0, 0.0];
    let mut k = [0.0, -1.0, 0.0, 0.0];
    k[0] = complete_time_component(&schwarzschild, &x, &k, Kind::Null, -1.0).unwrap();
    let trace = integrate(
        &schwarzschild,
        RayState { x, k },
        Kind::Null,
        &limits(),
        |_| {},
    );
    assert_eq!(trace.class, TerminationClass::Captured);
    assert_eq!((trace.steps, trace.rhs_evaluations), (0, 0));
}

/// t_end is reached exactly, including the degenerate cases: at the start,
/// behind the start in the tracing direction, and a hair past the start.
/// A sky crossing inside the step that would reach t_end keeps its own time.
#[test]
fn t_end_is_reached_exactly_and_never_mislabels_a_crossing() {
    let start = towards_wall();
    let run = |t_end: f64, r_sky: f64| {
        let l = Limits {
            t_end: Some(t_end),
            r_sky,
            ..limits()
        };
        integrate(&WalledFlat(Wall::None), start, Kind::Null, &l, |_| {})
    };
    let bits = |s: &RayState| (s.x.map(f64::to_bits), s.k.map(f64::to_bits));

    for t_end in [0.0, -2.0] {
        let trace = run(t_end, 100.0);
        assert_eq!(trace.class, TerminationClass::Active, "t_end = {t_end}");
        assert_eq!(
            (trace.steps, trace.rhs_evaluations),
            (0, 0),
            "t_end = {t_end}"
        );
        assert_eq!(bits(&trace.state), bits(&start), "t_end = {t_end}");
    }

    let trace = run(1e-20, 100.0);
    assert_eq!(trace.class, TerminationClass::Active);
    assert_eq!(trace.state.x[0], 1e-20);

    let trace = run(5.0, 100.0);
    assert_eq!(trace.class, TerminationClass::Active);
    assert_eq!(trace.state.x[0], 5.0);
    assert!((trace.state.x[1] - 5.0).abs() < 1e-12);

    // r_sky = 1 is crossed at t = 1, inside the step that is clipped to land
    // on t_end = 1.000001 (steps are capped at max(r, 1) = 1).
    let trace = run(1.000001, 1.0);
    assert_eq!(trace.class, TerminationClass::Sky);
    assert!((trace.state.radius() - 1.0).abs() < 1e-12);
    assert_eq!(trace.state.x[0], start.x[0] + trace.elapsed, "{trace:?}");
}

/// With t_end set, every other termination still wins over reaching it: a
/// failing state check on the step that lands on t_end, collapsing steps
/// before it, and an exhausted step budget.
#[test]
fn t_end_never_hides_another_termination() {
    use TerminationClass::*;
    let at = |t_end: f64, max_steps: u32| Limits {
        t_end: Some(t_end),
        max_steps,
        ..limits()
    };
    let run = |wall: Wall, l: &Limits| {
        integrate(&WalledFlat(wall), towards_wall(), Kind::Null, l, |_| {})
    };

    // The step that lands on t_end = 1.1 is the first one past the wall at x = 1.
    for (wall, class) in [
        (Wall::Invalid, InvalidMetric),
        (Wall::OutOfDomain, OutOfDomain),
        (Wall::DriftingHorizon, NullDriftExceeded),
    ] {
        let trace = run(wall, &at(1.1, 100_000));
        assert_eq!((trace.class, trace.state.x[0]), (class, 1.1), "{wall:?}");
    }
    let no_drift_check = Limits {
        null_tolerance: f64::INFINITY,
        ..at(1.1, 100_000)
    };
    assert_eq!(run(Wall::DriftingHorizon, &no_drift_check).class, Captured);

    assert_eq!(
        run(Wall::SingularAcceleration, &at(5.0, 100_000)).class,
        StepUnderflow
    );
    let trace = run(Wall::None, &at(50.0, 3));
    assert_eq!((trace.class, trace.steps), (MaxSteps, 3));
}

/// k^t completion returns a root of g(k,k) = norm with the requested time
/// orientation, for null and timelike vectors outside, on and inside the
/// horizon, or None when there is no such root. Which root is picked when
/// both have the requested sign is not specified.
#[test]
fn time_component_completes_the_constraint_or_reports_none() {
    let schwarzschild =
        Analytic::Schwarzschild { mass: 1.0 }.provider(TracingDirection::BackwardNull);
    let check = |label: &str,
                 metric: &dyn MetricProvider,
                 x: Vec4,
                 k: Vec4,
                 kind: Kind,
                 sign: f64,
                 expect_root: bool| {
        let root = complete_time_component(metric, &x, &k, kind, sign);
        match (root, expect_root) {
            (Some(kt), true) => {
                assert!(kt.is_finite() && kt * sign > 0.0, "{label}: k^t = {kt}");
                let full = [kt, k[1], k[2], k[3]];
                let g = metric.metric(&x);
                let residual = inner(&g, &full, &full) - kind.norm();
                let scale = full.iter().map(|c| c * c).sum::<f64>();
                assert!(
                    residual.abs() <= 1e-14 * scale,
                    "{label}: g(k,k) − norm = {residual:e} for k = {full:?}"
                );
            }
            (None, false) => {}
            (other, _) => panic!("{label}: got {other:?}, expected a root: {expect_root}"),
        }
    };

    // Flat space: k^t = ±|k⃗| (null) and ±√(|k⃗|² + 1) (timelike).
    let x = [0.0, 1.0, 2.0, 3.0];
    for sign in [1.0, -1.0] {
        let kt = complete_time_component(&Minkowski, &x, &[0.0, 3.0, 4.0, 0.0], Kind::Null, sign);
        assert_eq!(kt, Some(5.0 * sign));
        check(
            "flat null",
            &Minkowski,
            x,
            [0.0, 3.0, 4.0, 0.0],
            Kind::Null,
            sign,
            true,
        );
        check(
            "flat timelike",
            &Minkowski,
            x,
            [0.0, 0.3, 0.0, 0.4],
            Kind::Timelike,
            sign,
            true,
        );
    }

    // Outside the horizon (r = 10 M) both time orientations exist.
    let outside = [0.0, 6.0, 8.0, 0.0];
    for sign in [1.0, -1.0] {
        for kind in [Kind::Null, Kind::Timelike] {
            check(
                "r = 10 M",
                &schwarzschild,
                outside,
                [0.0, -0.5, 0.2, 0.7],
                kind,
                sign,
                true,
            );
        }
    }

    // On the horizon r = 2M of the outgoing chart g_tt = 0 exactly, so the
    // constraint is linear in k^t: a ray moving inward is past-directed only,
    // one moving outward future-directed only.
    let horizon = [0.0, 2.0, 0.0, 0.0];
    assert_eq!(schwarzschild.metric(&horizon)[0][0], 0.0);
    let inward = [0.0, -1.0, 0.3, 0.0];
    let outward = [0.0, 1.0, 0.3, 0.0];
    check(
        "horizon, inward",
        &schwarzschild,
        horizon,
        inward,
        Kind::Null,
        -1.0,
        true,
    );
    check(
        "horizon, inward",
        &schwarzschild,
        horizon,
        inward,
        Kind::Null,
        1.0,
        false,
    );
    check(
        "horizon, outward",
        &schwarzschild,
        horizon,
        outward,
        Kind::Null,
        1.0,
        true,
    );
    check(
        "horizon, outward",
        &schwarzschild,
        horizon,
        outward,
        Kind::Null,
        -1.0,
        false,
    );

    // On the horizon, a null direction tangent to it has no k^t at all (the
    // linear coefficient vanishes too); a static timelike particle neither.
    for sign in [1.0, -1.0] {
        check(
            "horizon, tangential",
            &schwarzschild,
            horizon,
            [0.0, 0.0, 1.0, 0.0],
            Kind::Null,
            sign,
            false,
        );
        check(
            "horizon, at rest",
            &schwarzschild,
            horizon,
            [0.0; 4],
            Kind::Timelike,
            sign,
            false,
        );
    }

    // Inside the horizon (r = M) no null direction is purely tangential.
    let inside = [0.0, 1.0, 0.0, 0.0];
    let tangential = [0.0, 0.0, 1.0, 0.5];
    for sign in [1.0, -1.0] {
        check(
            "inside, tangential",
            &schwarzschild,
            inside,
            tangential,
            Kind::Null,
            sign,
            false,
        );
    }
}

/// A length unit that is not finite and positive counts as 1: the same ray
/// traces bit for bit as with an explicit 1. The ray starts at the origin,
/// where the step cap max(r, L) is L alone.
#[test]
fn invalid_length_unit_counts_as_one() {
    let start = RayState {
        x: [0.0; 4],
        k: [1.0, 0.6, 0.8, 0.0],
    };
    let run = |length_unit| {
        let l = Limits {
            length_unit,
            ..limits()
        };
        integrate(&WalledFlat(Wall::None), start, Kind::Null, &l, |_| {})
    };
    let reference = run(1.0);
    for unit in [0.0, -2.0, f64::NAN, f64::INFINITY] {
        assert_eq!(run(unit), reference, "length_unit = {unit}");
    }
}

/// The step cap max(r, L) scales with the length unit: a flat-space ray in
/// any units passes its periapsis (1.6 L) in several capped steps, so the
/// Hermite estimate of min_radius stays close to it.
#[test]
fn step_cap_scales_with_the_length_unit() {
    for s in [1e-6, 1e-3, 1.0, 1e3, 1e6] {
        let l = Limits {
            r_sky: 100.0 * s,
            length_unit: s,
            ..limits()
        };
        let start = RayState {
            x: [0.0, 0.5 * s, -2.0 * s, 0.0],
            k: [1.0, 0.6, 0.8, 0.0],
        };
        let trace = integrate(&WalledFlat(Wall::None), start, Kind::Null, &l, |_| {});
        assert_eq!(trace.class, TerminationClass::Sky, "s = {s}");
        assert!(
            (trace.min_radius / s - 1.6).abs() < 0.05,
            "s = {s}: {trace:?}"
        );
    }
}

/// A t_end that is already reached never hides a start state that
/// terminates on its own: the start checks come first.
#[test]
fn t_end_not_ahead_never_hides_a_terminal_start() {
    use TerminationClass::*;
    let at = |x: f64| RayState {
        x: [0.0, x, 0.0, 0.0],
        ..towards_wall()
    };
    let l = Limits {
        t_end: Some(0.0),
        ..limits()
    };
    for (wall, start, class) in [
        (Wall::Invalid, at(2.0), InvalidMetric),
        (Wall::OutOfDomain, at(2.0), OutOfDomain),
        (Wall::DriftingHorizon, at(2.0), NullDriftExceeded),
        (Wall::None, at(200.0), Sky),
    ] {
        let trace = integrate(&WalledFlat(wall), start, Kind::Null, &l, |_| {});
        assert_eq!((trace.class, trace.steps), (class, 0), "{wall:?}");
    }
    let no_drift_check = Limits {
        null_tolerance: f64::INFINITY,
        ..l
    };
    let trace = integrate(
        &WalledFlat(Wall::DriftingHorizon),
        at(2.0),
        Kind::Null,
        &no_drift_check,
        |_| {},
    );
    assert_eq!(trace.class, Captured);
}

/// A ray that started beyond the sky sphere and first moves outward again on
/// the step clipped to t_end (unshortened: nothing to locate) ends SKY at
/// exactly t_end, not at t_start + τ_end rounded.
#[test]
fn sky_beyond_the_sphere_on_the_t_end_step_keeps_t_end() {
    // Backward ray from t = 1000, beyond r_sky = 100 and moving inward, with
    // its periapsis (r = 120) at t = 0.2.
    let start = RayState {
        x: [1000.0, 120.0, -999.8, 0.0],
        k: [-1.0, 0.0, 1.0, 0.0],
    };
    let l = Limits {
        t_end: Some(0.1),
        ..limits()
    };
    let trace = integrate(&WalledFlat(Wall::None), start, Kind::Null, &l, |_| {});
    assert_eq!(
        (trace.class, trace.state.x[0]),
        (TerminationClass::Sky, 0.1),
        "{trace:?}"
    );
    assert!(trace.state.radius() > 100.0, "{trace:?}");
}

/// The oracle's default tolerances (`oracle::Settings::default`) with a sky
/// far outside the bubbles, in metres.
fn bubble_limits() -> Limits {
    Limits {
        r_sky: 1e4,
        max_steps: 1_000_000,
        length_unit: 40.0,
        ..limits()
    }
}

/// A bubble at the origin with the given dials, flowing along −z.
fn bubble(radius: f64, wall: f64, speed: f64, lapse: f64) -> FlatSlice {
    FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius,
        sigma: 1.0 / wall,
        speed,
        direction: [0.0, 0.0, -1.0],
        lapse,
        shape: metric::BubbleShape::Sphere,
    }])
    .expect("valid bubble")
}

/// A backward null ray from (0, −120, 0) turned `a` degrees towards +x and
/// `b` degrees towards +z from the +y axis, in flat space there.
fn camera_ray(a: f64, b: f64) -> RayState {
    let d = [a.to_radians().tan(), 1.0, b.to_radians().tan()];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    RayState {
        x: [0.0, 0.0, -120.0, 0.0],
        k: [-1.0, d[0] / n, d[1] / n, d[2] / n],
    }
}

// Value: protects=decision D20 A's proof, the wall-shell step caps and both parts of the trap rule ending every ray of the extreme bubble TRAPPED or SKY within 2,000 accepted steps; fails_when=a cap is dropped or skips a wall (rays end NULL_DRIFT_EXCEEDED with drift 1/α₀²), the horizon rule is dropped (rays blueshift to STEP_UNDERFLOW after 24,000 steps) or the wall cap applies across the whole support sphere; why_new=the bubble metric and its caps are new (T21); seam=none; no_claim=the GPU integrator (render's tests/gpu_flat_slice.rs) or tolerances looser than the oracle's
/// Decision D20 A's proof in the f64 integrator: rays from a camera 120 m
/// away, over the bubble and past its edge, through R = 40 m, a 0.2 m wall,
/// flow 2c and a clock rate of 0.02 (and each extreme alone) end TRAPPED or
/// SKY within 2,000 accepted steps. Rays caught at the horizon pair end
/// TRAPPED by the horizon rule, long before the time budget.
#[test]
fn extreme_bubble_rays_end_trapped_or_sky_within_2000_steps() {
    for (speed, lapse) in [(2.0, 0.02), (2.0, 1.0), (0.0, 0.02)] {
        let metric = bubble(40.0, 0.2, speed, lapse);
        let mut classes = std::collections::HashMap::new();
        let mut most_steps = 0;
        // ±25° covers the support sphere (±20.3°) with a margin.
        for i in 0..=30 {
            for j in 0..=30 {
                let ray = camera_ray(i as f64 * 50.0 / 30.0 - 25.0, j as f64 * 50.0 / 30.0 - 25.0);
                let trace = integrate(&metric, ray, Kind::Null, &bubble_limits(), |_| {});
                assert!(
                    matches!(
                        trace.class,
                        TerminationClass::Sky | TerminationClass::Trapped
                    ) && trace.steps <= 2000,
                    "v = {speed}, α₀ = {lapse}, ray ({i}, {j}): {:?} after {} steps",
                    trace.class,
                    trace.steps
                );
                *classes.entry(trace.class).or_insert(0) += 1;
                most_steps = most_steps.max(trace.steps);
            }
        }
        eprintln!("v = {speed}, α₀ = {lapse}: {classes:?}, at most {most_steps} steps");
        if speed > 1.0 {
            assert!(
                classes
                    .get(&TerminationClass::Trapped)
                    .is_some_and(|&n| n > 100)
            );
        }
    }
}

/// Every trial step of a [`FlatSlice`] capped at a fixed short length, the
/// reference the bubble's own caps are measured against.
struct FineSteps(FlatSlice, f64);

impl MetricProvider for FineSteps {
    fn chart(&self) -> Chart {
        self.0.chart()
    }
    fn metric(&self, x: &Vec4) -> Mat4 {
        self.0.metric(x)
    }
    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        self.0.inverse_metric(x)
    }
    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        self.0.geodesic_acceleration(x, k)
    }
    fn valid(&self, x: &Vec4) -> bool {
        self.0.valid(x)
    }
    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        self.0.stationarity_frame(x)
    }
    fn step_cap(&self, _x: &Vec4, _motion: &[f64; 3]) -> Option<f64> {
        Some(self.1)
    }
    fn trap_budget(&self) -> Option<f64> {
        self.0.trap_budget()
    }
    fn in_trap_region(&self, x: &Vec4) -> bool {
        self.0.in_trap_region(x)
    }
    fn trapped_at_horizon(&self, x: &Vec4, k: &Vec4, energy: f64) -> bool {
        self.0.trapped_at_horizon(x, k, energy)
    }
}

// Value: protects=the step caps never let a step's stages jump a thin wall, so a ray's bend through the wall is the one a fixed fine step finds; fails_when=a cap is lost where a step lands on a sphere (the bug a rounded d·d − ρ² caused: the ray crossed the wall unbent) or the shell cap is loosened; why_new=the caps are new (T21); seam=none; no_claim=rays at a horizon (the trap rule's test)
/// The bubble's caps against a fixed 1 cm step everywhere: the same state
/// once the ray has left the bubble, for rays bent through a 0.2 m wall,
/// flowing at 0.3c with a clock rate of 0.5 (no horizon: v f < 1 − ½ f
/// everywhere), including rays that graze it. Both stop at t = −1,500,
/// when every ray is behind the bubble (rays through the core cross it at
/// half the speed of light).
#[test]
fn step_caps_bend_rays_through_a_thin_wall_as_fine_steps_do() {
    let metric = bubble(20.0, 0.2, 0.3, 0.5);
    let fine = FineSteps(metric, 0.01);
    let limits = Limits {
        t_end: Some(-1500.0),
        ..bubble_limits()
    };
    let mut bends = Vec::new();
    for (a, b) in [
        (0.0, 0.0),
        (3.0, 1.0),
        (6.0, -4.0),
        (9.0, 2.5),
        (9.6, 0.0),
        (0.0, -9.5),
    ] {
        let ray = camera_ray(a, b);
        let ours = integrate(&metric, ray, Kind::Null, &limits, |_| {});
        let reference = integrate(&fine, ray, Kind::Null, &limits, |_| {});
        for trace in [&ours, &reference] {
            assert_eq!(trace.class, TerminationClass::Active, "({a}, {b})");
            assert!(
                !metric.in_trap_region(&trace.state.x),
                "({a}, {b}) {:?}",
                trace.state.x
            );
        }
        let direction = |t: &geodesic::Trace| {
            let k = t.state.k;
            let n = (k[1] * k[1] + k[2] * k[2] + k[3] * k[3]).sqrt();
            [k[1] / n, k[2] / n, k[3] / n]
        };
        let (d, e) = (direction(&ours), direction(&reference));
        let miss = ((d[0] - e[0]).powi(2) + (d[1] - e[1]).powi(2) + (d[2] - e[2]).powi(2)).sqrt();
        let offset: f64 = (1..4)
            .map(|i| (ours.state.x[i] - reference.state.x[i]).powi(2))
            .sum();
        // A skipped wall would miss the bend, at least 1e-3 here: a metre
        // after a kilometre. The 150,000 fine steps add up rounding of their
        // own, about 1e-9 in direction.
        eprintln!(
            "({a}, {b}): {miss:e} rad, {:e} m, {} vs {} steps",
            offset.sqrt(),
            ours.steps,
            reference.steps
        );
        assert!(
            miss < 1e-7 && offset.sqrt() < 1e-4,
            "({a}, {b}): directions differ by {miss:e}, positions by {:e}",
            offset.sqrt()
        );
        assert!(
            ours.steps * 10 < reference.steps,
            "({a}, {b}): {} vs {} steps",
            ours.steps,
            reference.steps
        );
        bends.push((d[0] * -ray.k[1] + d[1] * -ray.k[2] + d[2] * -ray.k[3]).acos());
    }
    // The wall bends every ray but the central one.
    assert!(bends[1..].iter().all(|&bend| bend > 1e-3), "{bends:?}");
}

/// A bubble with no flow and clock rate 1 is flat space: rays through it
/// keep their momentum, and rays that miss every bubble reach the sky in a
/// handful of steps (a Dormand-Prince step is exact in flat space, and no
/// cap holds it back once the bubble is behind).
#[test]
fn a_null_bubble_bends_no_ray_and_missed_bubbles_cost_no_steps() {
    let metric = bubble(10.0, 0.5, 0.0, 1.0);
    for (a, b) in [(0.0, 0.0), (3.0, 2.0), (4.7, 0.0)] {
        let ray = camera_ray(a, b);
        let trace = integrate(&metric, ray, Kind::Null, &bubble_limits(), |_| {});
        assert_eq!(trace.class, TerminationClass::Sky);
        for mu in 0..4 {
            assert!(
                (trace.state.k[mu] - ray.k[mu]).abs() <= 1e-15,
                "({a}, {b}): {:?}",
                trace.state.k
            );
        }
    }
    let busy = bubble(10.0, 0.2, 2.0, 0.02);
    let away = RayState {
        k: [-1.0, 0.0, -1.0, 0.0],
        ..camera_ray(0.0, 0.0)
    };
    for ray in [camera_ray(20.0, 0.0), camera_ray(0.0, -30.0), away] {
        let trace = integrate(&busy, ray, Kind::Null, &bubble_limits(), |_| {});
        assert_eq!(trace.class, TerminationClass::Sky);
        assert!(trace.steps <= 15, "{} steps", trace.steps);
    }
}

/// The trap rule's two parts. A core with a clock rate of 0.01 holds a ray
/// for 2R/α₀ = 4,000 m of coordinate time, beyond the 50 crossings of
/// 2(R + 4/σ) = 48 m: part one ends it, while its blueshift stays at
/// 1/α₀ = 100. A ray met head-on by a flow of 2c settles onto the horizon,
/// where |β| = α, and part two ends it within a few crossings.
#[test]
fn trapped_rays_end_by_time_in_a_slow_core_and_by_blueshift_at_a_horizon() {
    let slow = bubble(20.0, 1.0, 0.0, 0.01);
    let budget = slow.trap_budget().unwrap();
    assert_eq!(budget, 50.0 * 48.0);
    let mut max_ratio = 0.0_f64;
    let trace = integrate(
        &slow,
        camera_ray(0.0, 0.0),
        Kind::Null,
        &bubble_limits(),
        |s| {
            assert!(!slow.trapped_at_horizon(&s.x, &s.k, 1.0));
            let ginv = slow.inverse_metric(&s.x);
            let k_t: f64 = (0..4).map(|nu| slow.metric(&s.x)[0][nu] * s.k[nu]).sum();
            max_ratio = max_ratio.max((-1.0 / ginv[0][0]).sqrt() * s.k[0].abs() / k_t.abs());
        },
    );
    // One exact step crosses the flat core, so the ray may end a crossing
    // past the budget.
    assert_eq!(trace.class, TerminationClass::Trapped);
    assert!(-trace.elapsed > budget && trace.steps < 1000, "{trace:?}");
    assert!((max_ratio - 100.0).abs() < 1e-6, "{max_ratio}");

    // Flowing along −z at 2c, seen from above: the light reaching the
    // camera rose against the flow, so traced back it stalls where v f = α
    // in the upper wall.
    let fast = bubble(20.0, 1.0, 2.0, 1.0);
    let ray = RayState {
        x: [0.0, 0.0, 0.0, 60.0],
        k: [-1.0, 0.0, 0.0, -1.0],
    };
    let trace = integrate(&fast, ray, Kind::Null, &bubble_limits(), |_| {});
    assert_eq!(trace.class, TerminationClass::Trapped);
    assert!(-trace.elapsed < 0.1 * budget, "{}", trace.elapsed);
    assert!(fast.trapped_at_horizon(&trace.state.x, &trace.state.k, 1.0));
}

// Value: protects=which null branch initial data takes where g_tt > 0 (inside a superluminal core or an ergosphere); fails_when=complete_time_component picks the root that arrives from infinity at g_tt = 0 instead of the one continuing the exterior root; why_new=/code-review finding: the choice changed in milestone 2 with only reproject_time_component pinned
#[test]
fn complete_time_component_takes_the_root_continuing_from_outside_the_core() {
    // Same 2c core as below (g_00 = +3, g_0z = +2): for k^z = +1 the roots
    // are k^t = -1/3 and k^t = -1, both on the backward side.
    let fast = bubble(20.0, 1.0, 2.0, 1.0);
    let k = [0.0, 0.0, 0.0, 1.0];
    let core = complete_time_component(&fast, &[0.0; 4], &k, Kind::Null, -1.0).unwrap();
    assert!((core - (-1.0 / 3.0)).abs() < 1e-12, "core root {core}");

    // Walking out through the wall the chosen root never jumps: it stays
    // the root that is the only one with this sign outside the bubble.
    let mut prev = core;
    for i in 1..=2000 {
        let z = 0.02 * f64::from(i);
        let kt = complete_time_component(&fast, &[0.0, 0.0, 0.0, z], &k, Kind::Null, -1.0)
            .unwrap_or_else(|| panic!("no root at z = {z}"));
        assert!(
            (kt - prev).abs() < 0.05,
            "root jumped from {prev} to {kt} at z = {z}"
        );
        prev = kt;
    }
    assert!((prev - (-1.0)).abs() < 1e-9, "flat-space root {prev}");
}

#[test]
fn reproject_time_component_preserves_branch_inside_superluminal_flow() {
    // Inside a 2c warp core (α = 1, |β| = 2 along -z so g_00 = +3, g_0z = +2):
    // A backward null ray moving with the flow has k^t < 0 and k^z = +1, so
    //   3 (k^t)² + 4 k^t + 1 = 0 => k^t = -1/3 and k^t = -1.
    // Re-projection at a brick face must stay on whichever physical branch
    // the incoming k^t was on, rather than jumping to the other root.
    let fast = bubble(20.0, 1.0, 2.0, 1.0);
    let x = [0.0, 0.0, 0.0, 0.0];
    let near_small = [-1.0 / 3.0 - 1e-6, 0.0, 0.0, 1.0];
    let proj_small =
        geodesic::reproject_time_component(&fast, &x, &near_small, Kind::Null, -1.0).unwrap();
    assert!(
        (proj_small - (-1.0 / 3.0)).abs() < 1e-12,
        "expected continuous -1/3 root, got {proj_small}"
    );

    let near_large = [-1.0 + 1e-6, 0.0, 0.0, 1.0];
    let proj_large =
        geodesic::reproject_time_component(&fast, &x, &near_large, Kind::Null, -1.0).unwrap();
    assert!(
        (proj_large - (-1.0)).abs() < 1e-12,
        "expected continuous -1 root, got {proj_large}"
    );
}

// Value: protects=a long straight flat-space step passing past the origin reports its exact Euclidean closest approach (≥ 0), never a negative cubic Hermite undershoot that would trip diff's critical mask when mass = 0; fails_when=integrate runs hermite_min on a straight flat step without segment closest approach (min_radius drops to ~−80 on 10c outside rays); why_new=review of feat/warp-bubble-outside found 14/257 probes with min_radius < 0 at 10c t=64; seam=none; no_claim=curved black-hole periapses
#[test]
fn long_flat_step_past_origin_reports_exact_positive_min_radius() {
    // Same geometry as an outside camera watching a 10 c warp bubble at t = 64,
    // on a ray tilted above the bubble's support sphere so it crosses flat space
    // past the origin in a few huge steps (previously min_radius ≈ −81).
    let metric = FlatSlice::with_background_shift(
        &[WarpBubble {
            centre: [0.0; 3],
            radius: 10.0,
            sigma: 1.0 / 1.8,
            speed: 10.0,
            direction: [1.0, 0.0, 0.0],
            lapse: 1.0,
            shape: metric::BubbleShape::Sphere,
        }],
        [-10.0, 0.0, 0.0],
    )
    .expect("valid boosted bubble");
    let d = [-0.55_f64, 0.65, 0.5244044240850758]; // |d| = 1
    let p0 = [-640.0, -60.0, 0.0];
    let u = [d[0] + 10.0, d[1], d[2]];
    let ray = RayState {
        x: [64.0, p0[0], p0[1], p0[2]],
        k: [-1.0, u[0], u[1], u[2]],
    };
    let trace = integrate(
        &metric,
        ray,
        Kind::Null,
        &Limits {
            r_sky: 1e4,
            length_unit: 10.0,
            ..limits()
        },
        |_| {},
    );
    assert_eq!(trace.class, TerminationClass::Sky);
    // Exact distance from the origin to the ray p(s) = p0 + s u (s ≥ 0).
    let u2 = u[0] * u[0] + u[1] * u[1] + u[2] * u[2];
    let s_star = (-(p0[0] * u[0] + p0[1] * u[1] + p0[2] * u[2]) / u2).max(0.0);
    let q = [
        p0[0] + s_star * u[0],
        p0[1] + s_star * u[1],
        p0[2] + s_star * u[2],
    ];
    let expected = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    assert!(
        trace.min_radius >= 0.0 && (trace.min_radius - expected).abs() < 1e-9,
        "got min_radius = {}, expected exact closest approach {expected}",
        trace.min_radius
    );
}
