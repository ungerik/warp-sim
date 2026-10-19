//! The oracle against the committed external referee fixtures: the Gyoto
//! probe-ray fixture (D2, D16) and Bruneton's deflection tables.

use geodesic::{Limits, TerminationClass, Tolerances};
use metric::{Analytic, AnalyticProvider, TracingDirection};
use oracle::probe::{self, Leg};
use oracle::{Settings, referee};
use serde::Deserialize;

const MASS: f64 = 1.0;

fn fixture(path: &str) -> String {
    let full = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("reading {full}: {e}"))
}

fn provider() -> AnalyticProvider {
    Analytic::Schwarzschild { mass: MASS }.provider(TracingDirection::BackwardNull)
}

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

fn rel(a: f64, b: f64) -> f64 {
    ((a - b) / b).abs()
}

#[derive(Deserialize)]
struct GyotoFixture {
    rays: Vec<GyotoRay>,
}

#[derive(Deserialize)]
struct GyotoRay {
    r_sky: f64,
    b: f64,
    outcome: String,
    dphi: Option<f64>,
    dt: Option<f64>,
    r_min: Option<f64>,
    exit_kr: Option<f64>,
    exit_kphi: Option<f64>,
}

/// Gyoto (RKF78 in Boyer-Lindquist, generated once locally, conventions in
/// fixtures/gyoto/README.md) against the oracle (Dormand-Prince in outgoing
/// Kerr-Schild) on the same probe rays and the same r_sky.
#[test]
fn gyoto_probe_ray_fixture() {
    let f: GyotoFixture =
        serde_json::from_str(&fixture("fixtures/gyoto/schwarzschild_probe_rays.json")).unwrap();
    assert!(f.rays.len() >= 50, "fixture has {} rays", f.rays.len());
    let mut worst = [0.0_f64; 5];
    for ray in &f.rays {
        let p = probe::trace_equatorial(
            &provider(),
            MASS,
            ray.b,
            ray.r_sky,
            Leg::Incoming,
            &limits(ray.r_sky),
        )
        .unwrap();
        let id = format!("r_sky = {}, b = {}", ray.r_sky, ray.b);
        match ray.outcome.as_str() {
            "captured" => assert_eq!(p.class, TerminationClass::Captured, "{id}"),
            "escaped" => {
                assert_eq!(p.class, TerminationClass::Sky, "{id}");
                let pairs = [
                    ("dphi", p.swept_azimuth, ray.dphi.unwrap()),
                    ("dt", p.travel_time, ray.dt.unwrap()),
                    ("r_min", p.min_radius, ray.r_min.unwrap()),
                    ("exit_kr", p.exit_kr, ray.exit_kr.unwrap()),
                    ("exit_kphi", p.exit_kphi, ray.exit_kphi.unwrap()),
                ];
                for (i, (name, ours, gyoto)) in pairs.into_iter().enumerate() {
                    let e = rel(ours, gyoto);
                    worst[i] = worst[i].max(e);
                    // Gate: relative 1e-6 (milestone-1 criterion).
                    assert!(
                        e < 1e-6,
                        "{id}: {name} oracle {ours} vs Gyoto {gyoto}, rel {e:e}"
                    );
                }
            }
            other => panic!("{id}: unknown outcome {other}"),
        }
    }
    eprintln!("Gyoto: worst relative differences dphi, dt, r_min, exit_kr, exit_kphi = {worst:?}");
    // Regression guard well inside the gate.
    assert!(
        worst.iter().all(|&w| w < 1e-8),
        "worst relative differences {worst:?}"
    );
}

#[derive(Deserialize)]
struct BrunetonFixture {
    samples: Vec<BrunetonSample>,
}

#[derive(Deserialize)]
struct BrunetonSample {
    i: u32,
    k: u32,
    at_apsis: bool,
    at_horizon: bool,
    m_units: MUnits,
    deflection: Deflection,
}

#[derive(Deserialize)]
struct MUnits {
    b: String,
    r: String,
}

#[derive(Deserialize)]
struct Deflection {
    stored: String,
    reference: String,
}

/// Bruneton's Δ(e, u): the turning of the ray's tangent between infinity and
/// radius r on the incoming leg. By time-reversal symmetry it equals the
/// turning between r on the outgoing leg and infinity, which the oracle
/// measures as the tangent turning from r to a far sky sphere plus the
/// closed-form direction tail beyond it.
///
/// The stored float32 values carry the upstream generator's first-order
/// integration error (up to 2.5e-5 rad, fixtures/bruneton/README.md), so they
/// are checked at that level; the 1e-6 check runs against the per-node mpmath
/// reference committed beside them.
#[test]
fn bruneton_deflection_table() {
    let f: BrunetonFixture =
        serde_json::from_str(&fixture("fixtures/bruneton/deflection_samples.json")).unwrap();
    let mut checked = 0;
    let (mut worst_stored, mut worst_reference): (f64, f64) = (0.0, 0.0);
    for s in f.samples.iter().filter(|s| !s.at_apsis && !s.at_horizon) {
        let b: f64 = s.m_units.b.parse().unwrap();
        let r: f64 = s.m_units.r.parse().unwrap();
        let stored: f64 = s.deflection.stored.parse().unwrap();
        let reference: f64 = s.deflection.reference.parse().unwrap();
        let r_sky = 1e3 * r.max(b);
        let id = format!("texel ({}, {}), b = {b}, r = {r}", s.i, s.k);
        let p = probe::trace_equatorial(&provider(), MASS, b, r, Leg::Outgoing, &limits(r_sky))
            .unwrap_or_else(|| panic!("{id}: no outgoing ray"));
        assert_eq!(p.class, TerminationClass::Sky, "{id}");
        let delta = p.tangent_turning + referee::direction_tail(b, r_sky, MASS);
        let e_stored = (delta - stored).abs();
        let e_reference = (delta - reference).abs();
        worst_stored = worst_stored.max(e_stored);
        worst_reference = worst_reference.max(e_reference / reference.abs().max(1e-6));
        assert!(e_stored < 3e-5, "{id}: oracle {delta} vs stored {stored}");
        assert!(
            e_reference <= 1e-6 * reference.abs() + 1e-11,
            "{id}: oracle {delta} vs reference {reference}"
        );
        checked += 1;
    }
    assert!(checked >= 400, "only {checked} samples checked");
    eprintln!(
        "Bruneton: {checked} samples, worst |oracle − stored| {worst_stored:e} rad, worst relative to reference {worst_reference:e}"
    );
}

#[derive(Deserialize)]
struct InverseRadiusFixture {
    samples: Vec<InverseRadiusSample>,
}

#[derive(Deserialize)]
struct InverseRadiusSample {
    i: u32,
    k: u32,
    m_units: InverseRadiusParameters,
    inverse_radius: InverseRadiusValue,
}

#[derive(Deserialize)]
struct InverseRadiusParameters {
    b: String,
    phi: String,
}

#[derive(Deserialize)]
struct InverseRadiusValue {
    stored: String,
    reference_m_units: String,
}

/// Signed angle from `a` to `b` in the equatorial plane.
fn plane_angle(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
}

/// u = 1/r of the ray with impact parameter `b` after it has swept azimuth
/// `phi` from its incoming asymptote. The ray is traced inward from
/// r = 1e6 M (the azimuth swept before that is the closed-form tail); the
/// accepted step that passes `phi` is then re-integrated from its start to
/// the exact coordinate time where the azimuth equals `phi` (Newton on t,
/// each evaluation an exact t_end integration), so no interpolation enters.
fn inverse_radius_at(b: f64, phi: f64) -> f64 {
    let metric = provider();
    let r_start = 1e6;
    let mut limits = limits(2.0 * r_start);
    let start = probe::equatorial_start(&metric, MASS, b, r_start, Leg::Incoming).unwrap();
    let phi_start = referee::azimuth_tail(b, r_start, MASS);
    assert!(
        phi > phi_start,
        "b = {b}: phi = {phi} lies beyond r = {r_start}"
    );

    let mut states = vec![(phi_start, start)];
    let mut swept = phi_start;
    let mut previous = [start.x[1], start.x[2]];
    geodesic::integrate(&metric, start, geodesic::Kind::Null, &limits, |s| {
        if swept >= phi {
            return;
        }
        let p = [s.x[1], s.x[2]];
        swept += plane_angle(previous, p);
        previous = p;
        states.push((swept, *s));
    });
    let idx = states
        .iter()
        .position(|(sw, _)| *sw >= phi)
        .unwrap_or_else(|| panic!("b = {b}: the ray never reached phi = {phi}"));
    let (phi_a, a) = states[idx - 1];
    let (phi_b, end) = states[idx];

    let mut tau = (end.x[0] - a.x[0]) * (phi - phi_a) / (phi_b - phi_a);
    let mut r = f64::NAN;
    for _ in 0..30 {
        limits.t_end = Some(a.x[0] + tau);
        let trace = geodesic::integrate(&metric, a, geodesic::Kind::Null, &limits, |_| {});
        assert_eq!(
            trace.class,
            TerminationClass::Active,
            "b = {b}, phi = {phi}"
        );
        let e = trace.state;
        let reached = phi_a + plane_angle([a.x[1], a.x[2]], [e.x[1], e.x[2]]);
        let r2 = e.x[1] * e.x[1] + e.x[2] * e.x[2];
        r = r2.sqrt();
        let residual = reached - phi;
        if residual.abs() <= 4.0 * f64::EPSILON * phi {
            break;
        }
        let dphi_dt = (e.x[1] * e.k[2] - e.x[2] * e.k[1]) / r2 / e.k[0];
        tau -= residual / dphi_dt;
    }
    1.0 / r
}

/// Bruneton's U(e, φ): the inverse radius along a ray from infinity after it
/// has swept azimuth φ, on scattered rays (past the apsis onto the outgoing
/// branch) and captured rays (down towards the horizon). Unlike the
/// deflection table, the stored float32 values are accurate to float32
/// precision (fixtures/bruneton/README.md), so the oracle is checked against
/// both the stored values and the per-node mpmath reference.
#[test]
fn bruneton_inverse_radius_table() {
    let f: InverseRadiusFixture =
        serde_json::from_str(&fixture("fixtures/bruneton/inverse_radius_samples.json")).unwrap();
    let (mut checked, mut worst_reference, mut worst_stored) = (0, 0.0_f64, 0.0_f64);
    for s in &f.samples {
        let b: f64 = s.m_units.b.parse().unwrap();
        let phi: f64 = s.m_units.phi.parse().unwrap();
        let reference: f64 = s.inverse_radius.reference_m_units.parse().unwrap();
        // Bruneton stores u = r_s/r with r_s = 2M.
        let stored = s.inverse_radius.stored.parse::<f64>().unwrap() / 2.0;
        if reference == 0.0 {
            continue;
        }
        let u = inverse_radius_at(b, phi);
        let id = format!("texel ({}, {}), b = {b}, phi = {phi}", s.i, s.k);
        let e_reference = rel(u, reference);
        let e_stored = rel(u, stored);
        worst_reference = worst_reference.max(e_reference);
        worst_stored = worst_stored.max(e_stored);
        assert!(
            e_reference < 1e-6,
            "{id}: oracle u = {u}, reference {reference}"
        );
        assert!(e_stored < 2e-7, "{id}: oracle u = {u}, stored {stored}");
        checked += 1;
    }
    assert!(checked >= 100, "only {checked} samples checked");
    eprintln!(
        "Bruneton inverse radius: {checked} samples, worst relative to reference {worst_reference:e}, to stored {worst_stored:e}"
    );
    assert!(
        worst_reference < 1e-8,
        "regression guard: {worst_reference:e}"
    );
}
