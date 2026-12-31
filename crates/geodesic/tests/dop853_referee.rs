//! Integrator referee (decision D6): `ode_solvers::Dop853` integrates the same
//! coordinate-time right-hand side as the hand-written Dormand-Prince stepper
//! on the milestone-1 probe rays; final positions and momenta agree to a
//! relative 1e-10. This separates a stepper bug from a metric bug: both sides
//! share the metric, so only the stepping can differ.

use geodesic::{
    Kind, Limits, RayState, TerminationClass, Tolerances, complete_time_component, integrate, rhs,
};
use metric::{Analytic, AnalyticProvider, TracingDirection};
use ode_solvers::{Dop853, OutputType, SVector, System};

type State8 = SVector<f64, 8>;

/// The right-hand side in s = −t: ode_solvers' initial-step heuristic
/// mishandles a negative integration direction, so the referee always
/// integrates forward in s.
struct ReversedRhs(AnalyticProvider);

impl System<f64, State8> for ReversedRhs {
    fn system(&self, _s: f64, y: &State8, dy: &mut State8) {
        let mut a = [0.0; 8];
        a.copy_from_slice(y.as_slice());
        let f = rhs(&self.0, &a);
        for i in 0..8 {
            dy[i] = -f[i];
        }
    }
}

fn provider() -> AnalyticProvider {
    Analytic::Schwarzschild { mass: 1.0 }.provider(TracingDirection::BackwardNull)
}

/// An equatorial probe ray at radius `r` moving inward with E = 1, L = b,
/// traced backward (past-directed) as the oracle traces camera rays.
fn probe_start(metric: &AnalyticProvider, b: f64, r: f64) -> RayState {
    let radial = (1.0 - (1.0 - 2.0 / r) * b * b / (r * r)).sqrt();
    let x = [0.0, r, 0.0, 0.0];
    let mut k = [0.0, -radial, b / r, 0.0];
    k[0] = complete_time_component(metric, &x, &k, Kind::Null, -1.0).unwrap();
    RayState { x, k }
}

fn in_house(metric: &AnalyticProvider, start: RayState, t_end: f64) -> RayState {
    let limits = Limits {
        tolerances: Tolerances {
            rtol: 1e-12,
            atol: 1e-12,
        },
        r_sky: f64::INFINITY,
        capture_delta: 1.0, // r < 0: never; the referee compares at fixed t
        max_steps: 1_000_000,
        null_tolerance: f64::INFINITY,
        t_end: Some(t_end),
        length_unit: 1.0,
        disk: None,
    };
    let trace = integrate(metric, start, Kind::Null, &limits, |_| {});
    assert_eq!(
        trace.class,
        TerminationClass::Active,
        "in-house run did not reach t_end"
    );
    assert_eq!(trace.state.x[0], t_end);
    trace.state
}

/// Dop853 at a tighter tolerance than the oracle's 1e-12, so the comparison
/// measures the in-house stepper's global error. Its default maximum step is
/// the whole interval, which lets the first trial steps leap across the hole;
/// a 5 M cap keeps it in its asymptotic regime (its error control otherwise
/// unchanged: Hairer's defaults). Sparse output returns the accepted steps
/// themselves: in ode_solvers 0.6.2 the dense-output interpolant at the end
/// point is wrong.
fn referee(metric: &AnalyticProvider, start: RayState, t_end: f64) -> RayState {
    let y0 = State8::from_column_slice(&[
        start.x[0], start.x[1], start.x[2], start.x[3], start.k[0], start.k[1], start.k[2],
        start.k[3],
    ]);
    assert!(t_end < start.x[0], "backward rays only");
    let mut solver = Dop853::from_param(
        ReversedRhs(*metric),
        -start.x[0],
        -t_end,
        start.x[0] - t_end,
        y0,
        1e-14,
        1e-14,
        0.9,
        0.0,
        0.333,
        6.0,
        5.0,
        0.0,
        1_000_000,
        1000,
        OutputType::Sparse,
    );
    solver.integrate().expect("Dop853 integration");
    assert_eq!(
        *solver.x_out().last().unwrap(),
        -t_end,
        "Dop853 stopped early"
    );
    let y = solver.y_out().last().unwrap();
    RayState {
        x: [y[0], y[1], y[2], y[3]],
        k: [y[4], y[5], y[6], y[7]],
    }
}

fn relative(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let diff: f64 = a
        .iter()
        .zip(b)
        .map(|(p, q)| (p - q) * (p - q))
        .sum::<f64>()
        .sqrt();
    let norm: f64 = b.iter().map(|q| q * q).sum::<f64>().sqrt();
    diff / norm
}

fn compare(label: &str, metric: &AnalyticProvider, start: RayState, t_end: f64) {
    let ours = in_house(metric, start, t_end);
    let theirs = referee(metric, start, t_end);
    let ex = relative(&ours.x, &theirs.x);
    let ek = relative(&ours.k, &theirs.k);
    eprintln!("{label}: position rel {ex:.1e}, momentum rel {ek:.1e}");
    assert!(
        ex < 1e-10 && ek < 1e-10,
        "{label}: position rel {ex:e}, momentum rel {ek:e}"
    );
}

/// Scattered probe rays from r = 1000 M through periapsis and back out to
/// roughly r = 500 M (coordinate time −1500 M).
#[test]
fn scattered_probe_rays_match_dop853() {
    let metric = provider();
    for b in [5.25, 6.0, 8.0, 10.0, 20.0, 50.0] {
        compare(
            &format!("b = {b}"),
            &metric,
            probe_start(&metric, b, 1e3),
            -1500.0,
        );
    }
}

/// Scattered Kerr probe rays (spin a = 0.9 M, prograde, retrograde, and
/// inclined 3D) compared against Dop853 at 1e-10 (milestone 2 Kerr gate).
#[test]
fn kerr_probe_rays_match_dop853() {
    let metric = Analytic::Kerr {
        mass: 1.0,
        spin: 0.9,
    }
    .provider(TracingDirection::BackwardNull);
    for (label, x, k_spatial, t_end) in [
        (
            "Kerr a=0.9 prograde",
            [0.0, 40.0, 0.0, 0.0],
            [-0.95, 0.3122498999, 0.0],
            -90.0,
        ),
        (
            "Kerr a=0.9 retrograde",
            [0.0, 40.0, 0.0, 0.0],
            [-0.95, -0.3122498999, 0.0],
            -90.0,
        ),
        (
            "Kerr a=0.9 inclined 3D",
            [0.0, 30.0, -20.0, 15.0],
            [-0.8, 0.5, -0.3],
            -80.0,
        ),
    ] {
        let mut k = [0.0, k_spatial[0], k_spatial[1], k_spatial[2]];
        k[0] = complete_time_component(&metric, &x, &k, Kind::Null, -1.0).unwrap();
        compare(label, &metric, RayState { x, k }, t_end);
    }
}

/// A captured probe ray followed through the past horizon to r ≈ 1.3 M,
/// which outgoing Kerr-Schild covers regularly (decision D15).
#[test]
fn captured_probe_ray_matches_dop853_through_the_horizon() {
    let metric = provider();
    let start = probe_start(&metric, 4.0, 1e3);
    // Find the coordinate time at which the ray first reaches r < 1.3 M
    // (inside the horizon, before the r < 1.2 M capture fires).
    let mut t_inside = None;
    let limits = Limits {
        tolerances: Tolerances {
            rtol: 1e-12,
            atol: 1e-12,
        },
        r_sky: f64::INFINITY,
        capture_delta: 0.4, // capture at r < 1.2 M
        max_steps: 1_000_000,
        null_tolerance: f64::INFINITY,
        t_end: None,
        length_unit: 1.0,
        disk: None,
    };
    let trace = integrate(&metric, start, Kind::Null, &limits, |s| {
        if t_inside.is_none() && s.radius() < 1.3 {
            t_inside = Some(s.x[0]);
        }
    });
    assert_eq!(trace.class, TerminationClass::Captured);
    compare(
        "b = 4 (captured)",
        &metric,
        start,
        t_inside.expect("ray reached r < 1.3 M"),
    );
}
