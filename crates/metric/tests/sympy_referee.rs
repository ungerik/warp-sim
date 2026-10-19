//! The SymPy referee (task T2, decision D19.3 C): the hand-written Rust
//! metric, inverse, Christoffel symbols and geodesic acceleration agree with
//! SymPy's evaluation of the metric strings in referee/metrics/ to a relative
//! 1e-10, in both Kerr-Schild orientations. The fixture is keyed by the
//! SHA-256 of the metric definition file, so a changed metric string without
//! a regenerated fixture fails here (`python referee/sympy_referee.py`).

use std::path::PathBuf;

use metric::{Christoffel, KerrSchildOrientation, MetricProvider, Schwarzschild};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct Fixture {
    metric_sha256_16: String,
    parameter_sets: Vec<ParameterSet>,
}

#[derive(Deserialize)]
struct ParameterSet {
    #[serde(rename = "M")]
    mass: String,
    s: String,
    orientation: String,
    points: Vec<Point>,
}

#[derive(Deserialize)]
struct Point {
    x: [String; 4],
    k: [String; 4],
    g: [[String; 4]; 4],
    g_inv: [[String; 4]; 4],
    gamma: [[[String; 4]; 4]; 4],
    accel: [String; 4],
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn num(s: &str) -> f64 {
    s.parse().unwrap_or_else(|e| panic!("{s}: {e}"))
}

fn rational(s: &str) -> f64 {
    match s.split_once('/') {
        Some((n, d)) => num(n) / num(d),
        None => num(s),
    }
}

/// |ours − reference| ≤ 1e-10 · max(|reference|, scale), where scale is the
/// largest magnitude in the compared tensor (components can vanish).
fn check(label: &str, ours: &[f64], reference: &[f64]) {
    let scale = reference.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    for (i, (a, b)) in ours.iter().zip(reference).enumerate() {
        let tol = 1e-10 * b.abs().max(scale);
        assert!((a - b).abs() <= tol, "{label}[{i}]: Rust {a} vs SymPy {b}");
    }
}

#[test]
fn rust_metric_matches_sympy_referee() {
    let metric_file = repo().join("referee/metrics/schwarzschild_kerr_schild.json");
    let hash = Sha256::digest(std::fs::read(&metric_file).unwrap());
    let key: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let fixture_path = repo().join(format!(
        "referee/fixtures/schwarzschild_kerr_schild.{key}.json"
    ));
    let text = std::fs::read_to_string(&fixture_path).unwrap_or_else(|_| {
        panic!(
            "no SymPy fixture for metric hash {key}: run `python referee/sympy_referee.py` \
             (metric strings changed?)"
        )
    });
    let fixture: Fixture = serde_json::from_str(&text).unwrap();
    assert_eq!(fixture.metric_sha256_16, key);

    let mut checked = 0;
    for set in &fixture.parameter_sets {
        let orientation = match (set.s.as_str(), set.orientation.as_str()) {
            ("1", "ingoing") => KerrSchildOrientation::Ingoing,
            ("-1", "outgoing") => KerrSchildOrientation::Outgoing,
            other => panic!("unexpected parameter set {other:?}"),
        };
        let metric = Schwarzschild::new(rational(&set.mass), orientation);
        for (i, p) in set.points.iter().enumerate() {
            let label = format!("M={} {:?} point {i}", set.mass, orientation);
            let x = p.x.each_ref().map(|s| num(s));
            let k = p.k.each_ref().map(|s| num(s));
            let flat2 =
                |m: &[[String; 4]; 4]| m.iter().flatten().map(|s| num(s)).collect::<Vec<_>>();
            check(
                &format!("{label} g"),
                metric.metric(&x).as_flattened(),
                &flat2(&p.g),
            );
            check(
                &format!("{label} g_inv"),
                metric.inverse_metric(&x).as_flattened(),
                &flat2(&p.g_inv),
            );
            let gamma = metric.christoffel(&x);
            let ours: Vec<f64> = gamma.iter().flatten().flatten().copied().collect();
            let theirs: Vec<f64> = p.gamma.iter().flatten().flatten().map(|s| num(s)).collect();
            check(&format!("{label} Γ"), &ours, &theirs);
            let accel = p.accel.each_ref().map(|s| num(s));
            check(
                &format!("{label} accel"),
                &metric.geodesic_acceleration(&x, &k),
                &accel,
            );
            checked += 1;
        }
    }
    assert!(checked >= 64, "only {checked} points checked");
}
