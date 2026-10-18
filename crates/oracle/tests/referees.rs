//! The milestone-1 credibility gate on the oracle: Schwarzschild probe rays
//! against Darwin's exact deflection, the b_c bisection, the r_sky
//! convergence row, termination classes, null-constraint monitoring and the
//! shadow edge seen by a static camera.

use std::f64::consts::PI;

use geodesic::{Limits, TerminationClass, Tolerances};
use metric::{Analytic, AnalyticProvider, TracingDirection};
use oracle::{Camera, Job, Settings, probe, referee, trace_ray};

const MASS: f64 = 1.0;

/// The milestone-1 probe impact parameters (in M); b_c(1 + 1e-3) is first.
fn probe_impact_parameters() -> Vec<f64> {
    let bc = referee::critical_impact_parameter(MASS);
    let mut b = vec![bc * (1.0 + 1e-3)];
    b.extend([
        5.25, 5.5, 6.0, 7.0, 8.0, 10.0, 12.0, 15.0, 20.0, 30.0, 50.0, 100.0, 200.0, 500.0, 1000.0,
    ]);
    b
}

fn provider() -> AnalyticProvider {
    Analytic::Schwarzschild { mass: MASS }.provider(TracingDirection::BackwardNull)
}

/// Limits at the oracle's design tolerances (premise 9) for a given sky.
fn limits(r_sky: f64) -> Limits {
    let s = Settings::default();
    Limits {
        tolerances: Tolerances {
            rtol: s.rtol,
            atol: s.atol,
        },
        r_sky,
        capture_delta: s.capture_delta,
        max_steps: s.max_steps,
        null_tolerance: s.null_tolerance,
        t_end: None,
    }
}

/// Deflection from a probe ray that starts and ends on the sky sphere: the
/// swept azimuth plus the weak-field tails of both legs beyond r_sky, minus π.
fn probe_deflection(b: f64, r_sky: f64) -> (f64, probe::ProbeResult) {
    let p = probe::trace_equatorial(
        &provider(),
        MASS,
        b,
        r_sky,
        probe::Leg::Incoming,
        &limits(r_sky),
    )
    .expect("probe reaches r_sky");
    assert_eq!(p.class, TerminationClass::Sky, "b = {b}, r_sky = {r_sky}");
    let alpha = p.swept_azimuth + 2.0 * referee::azimuth_tail(b, r_sky, MASS) - PI;
    (alpha, p)
}

/// The same gate on the observable the design names (D16): the exit
/// direction. The tangent's turning between the two sky crossings plus the
/// closed-form direction tails of both legs beyond r_sky is α itself (a
/// straight line does not turn).
#[test]
fn darwin_deflection_gate_on_exit_directions() {
    let r_sky = Settings::default().r_sky;
    for b in probe_impact_parameters() {
        let (_, p) = probe_deflection(b, r_sky);
        let alpha = p.tangent_turning + 2.0 * referee::direction_tail(b, r_sky, MASS);
        let exact = referee::darwin_deflection(b, MASS).unwrap();
        let rel = ((alpha - exact) / exact).abs();
        assert!(
            rel < 1e-6,
            "b = {b}: oracle {alpha}, Darwin {exact}, rel {rel:e}"
        );
        assert!(rel < 1e-8, "b = {b}: regression guard, rel {rel:e}");
    }
}

#[test]
fn darwin_deflection_gate() {
    let r_sky = Settings::default().r_sky;
    for b in probe_impact_parameters() {
        let (alpha, p) = probe_deflection(b, r_sky);
        let exact = referee::darwin_deflection(b, MASS).unwrap();
        let rel = ((alpha - exact) / exact).abs();
        // Gate: relative 1e-6 (milestone-1 success criterion). The oracle
        // reaches ~1e-10, so a regression guard sits two orders below the
        // gate as well.
        assert!(
            rel < 1e-6,
            "b = {b}: oracle {alpha}, Darwin {exact}, rel {rel:e}"
        );
        assert!(rel < 1e-8, "b = {b}: regression guard, rel {rel:e}");
        assert!(
            (p.exit_radius - r_sky).abs() <= 1e-12 * r_sky,
            "exit not on the sky sphere"
        );
    }
}

/// The error-atlas convergence row (D16): the deflection residual with the
/// tail correction stays below 1e-7 at r_sky = 1e3, 1e4 and 1e5 M.
#[test]
fn r_sky_convergence_row() {
    for r_sky in [1e3, 1e4, 1e5] {
        let mut worst: f64 = 0.0;
        for b in probe_impact_parameters()
            .into_iter()
            .filter(|&b| b < r_sky / 2.0)
        {
            let (alpha, _) = probe_deflection(b, r_sky);
            let exact = referee::darwin_deflection(b, MASS).unwrap();
            worst = worst.max(((alpha - exact) / exact).abs());
        }
        assert!(
            worst < 1e-7,
            "r_sky = {r_sky}: worst relative residual {worst:e}"
        );
    }
}

fn is_captured(b: f64) -> bool {
    let p = probe::trace_equatorial(
        &provider(),
        MASS,
        b,
        1e4,
        probe::Leg::Incoming,
        &limits(1e4),
    )
    .unwrap();
    match p.class {
        TerminationClass::Captured => true,
        TerminationClass::Sky => false,
        other => panic!("b = {b}: unexpected class {other:?}"),
    }
}

#[test]
fn critical_impact_parameter_by_bisection() {
    let bc = referee::critical_impact_parameter(MASS);
    assert!(is_captured(bc * (1.0 - 1e-3)));
    assert!(!is_captured(bc * (1.0 + 1e-3)));
    let (mut lo, mut hi) = (5.0, 5.4);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if is_captured(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let estimate = 0.5 * (lo + hi);
    let rel = ((estimate - bc) / bc).abs();
    // Plan: within 0.1 %. Regression guard: the bisection lands far closer.
    assert!(rel < 1e-3, "b_c estimate {estimate}, exact {bc}");
    assert!(
        rel < 1e-8,
        "b_c estimate {estimate}, exact {bc}, rel {rel:e}"
    );
}

#[test]
fn captured_rays_stop_just_inside_the_horizon() {
    let bc = referee::critical_impact_parameter(MASS);
    let delta = Settings::default().capture_delta;
    for b in [0.0, 2.0, 4.0, 5.0, bc * (1.0 - 1e-3)] {
        let p = probe::trace_equatorial(
            &provider(),
            MASS,
            b,
            1e4,
            probe::Leg::Incoming,
            &limits(1e4),
        )
        .unwrap();
        assert_eq!(p.class, TerminationClass::Captured, "b = {b}");
        let r_h = 2.0 * MASS;
        assert!(
            p.exit_radius < r_h * (1.0 - delta),
            "b = {b}: stopped at r = {}",
            p.exit_radius
        );
        // The step that crossed r_h(1 − δ) started outside it, so the ray
        // never marches towards the singularity.
        assert!(
            p.exit_radius > 0.5 * r_h,
            "b = {b}: marched to r = {}",
            p.exit_radius
        );
    }
}

#[test]
fn max_steps_is_distinct_from_capture() {
    let mut l = limits(1e4);
    l.max_steps = 5;
    let p = probe::trace_equatorial(&provider(), MASS, 6.0, 1e4, probe::Leg::Incoming, &l).unwrap();
    assert_eq!(p.class, TerminationClass::MaxSteps);
    assert_eq!(p.steps, 5);
    assert_ne!(
        TerminationClass::MaxSteps.code(),
        TerminationClass::Captured.code()
    );
}

/// The relative null drift |g(k,k)| / (α k^t)² stays at the level the 1e-12
/// step tolerance implies: ≈ 1e-11 worst case after ~10³ steps near the photon
/// sphere (the test plan's 1e-12 line needs rtol = atol = 1e-13, checked below).
#[test]
fn null_constraint_is_monitored() {
    for b in probe_impact_parameters() {
        let p = probe::trace_equatorial(
            &provider(),
            MASS,
            b,
            1e4,
            probe::Leg::Incoming,
            &limits(1e4),
        )
        .unwrap();
        assert!(
            p.max_null_drift < 1e-10,
            "b = {b}: drift {:e}",
            p.max_null_drift
        );
    }
    let mut tight = limits(1e4);
    tight.tolerances = Tolerances {
        rtol: 1e-13,
        atol: 1e-13,
    };
    for b in probe_impact_parameters() {
        let p = probe::trace_equatorial(&provider(), MASS, b, 1e4, probe::Leg::Incoming, &tight)
            .unwrap();
        assert!(
            p.max_null_drift < 1e-12,
            "b = {b} at 1e-13: drift {:e}",
            p.max_null_drift
        );
    }
    let mut forced = limits(1e4);
    forced.null_tolerance = 1e-30;
    let p = probe::trace_equatorial(&provider(), MASS, 8.0, 1e4, probe::Leg::Incoming, &forced)
        .unwrap();
    assert_eq!(p.class, TerminationClass::NullDriftExceeded);
}

fn camera_at(radius: f64) -> Camera {
    Camera {
        position: [0.0, 0.0, -radius, 0.0],
        forward: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
        vertical_fov_deg: 60.0,
        width: 64,
        height: 64,
    }
}

/// A static observer at radius r sees the shadow edge at angle α from the
/// direction of the hole with sin α = (3√3 M / r) √(1 − 2M/r) (Synge 1966).
/// Bisecting the camera's vertical axis for the CAPTURED/SKY flip checks the
/// camera tetrad, the capture rule and the metric together.
#[test]
fn shadow_edge_matches_synge() {
    for radius in [10.0, 30.0, 100.0] {
        let camera = camera_at(radius);
        let tan_half = (0.5 * camera.vertical_fov_deg.to_radians()).tan();
        let job = Job::new(
            Analytic::Schwarzschild { mass: MASS },
            camera,
            Settings::default(),
            [0; 32],
        )
        .unwrap();
        let captured = |ndc_y: f64| {
            trace_ray(&job, job.ray_at(0.0, ndc_y)).class == TerminationClass::Captured
        };
        let (mut lo, mut hi) = (0.0, 1.0);
        assert!(captured(lo) && !captured(hi));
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
        let rel = ((measured - exact) / exact).abs();
        assert!(
            rel < 1e-8,
            "r = {radius}: shadow edge {measured} vs Synge {exact}, rel {rel:e}"
        );
    }
}

/// A camera ray that escapes is blueshifted by √((1 − 2M/r_sky)/(1 − 2M/r_cam))
/// between static observers at the sky and the camera.
#[test]
fn frequency_ratio_between_static_observers() {
    let radius = 30.0;
    let settings = Settings::default();
    let r_sky = settings.r_sky;
    let job = Job::new(
        Analytic::Schwarzschild { mass: MASS },
        camera_at(radius),
        settings,
        [0; 32],
    )
    .unwrap();
    let record = trace_ray(&job, job.ray_at(0.9, 0.3));
    assert_eq!(record.class, TerminationClass::Sky);
    let exact = ((1.0 - 2.0 * MASS / r_sky) / (1.0 - 2.0 * MASS / radius)).sqrt();
    assert!(
        (record.frequency_ratio - exact).abs() < 1e-10,
        "{} vs {exact}",
        record.frequency_ratio
    );
}
