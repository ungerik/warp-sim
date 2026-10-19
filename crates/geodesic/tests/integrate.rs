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
    Analytic, Chart, ETA, Mat4, MetricProvider, Minkowski, TracingDirection, Vec4, inner,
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
