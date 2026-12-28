//! The SymPy referee (task T2, decision D19.3 C): the hand-written Rust
//! metric, inverse, Christoffel symbols and geodesic acceleration agree with
//! SymPy's evaluation of the metric strings in referee/metrics/ to a relative
//! 1e-10: Schwarzschild in both Kerr-Schild orientations, and the flat-slice
//! warp bubbles (flow only, clocks only, both, two overlapping), one to
//! three extremally charged holes at rest, and the two wormholes. Each fixture
//! is keyed by the SHA-256 of its metric definition file, so a changed metric
//! string without a regenerated fixture fails here
//! (`python referee/sympy_referee.py`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use metric::{
    BubbleShape, ChargedHole, Christoffel, FlatSlice, Kerr, KerrSchildOrientation,
    MajumdarPapapetrou, MetricProvider, Schwarzschild, WarpBubble, Wormhole, WormholeShape,
    WormholeSide,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct Fixture<S> {
    metric_sha256_16: String,
    parameter_sets: Vec<S>,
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
struct KerrSet {
    #[serde(rename = "M")]
    mass: String,
    a: String,
    s: String,
    orientation: String,
    points: Vec<Point>,
}

/// A bubble parameter set: its label, the parameters as rationals (and the
/// `alcubierre` flag) and the points.
#[derive(Deserialize)]
struct BubbleSet {
    label: String,
    #[serde(flatten)]
    values: BTreeMap<String, serde_json::Value>,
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

/// The fixture of metric definition `name`, found by the hash of its file.
fn fixture<S: DeserializeOwned>(name: &str) -> Fixture<S> {
    let metric_file = repo().join(format!("referee/metrics/{name}.json"));
    let hash = Sha256::digest(std::fs::read(&metric_file).unwrap());
    let key: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let fixture_path = repo().join(format!("referee/fixtures/{name}.{key}.json"));
    let text = std::fs::read_to_string(&fixture_path).unwrap_or_else(|_| {
        panic!(
            "no SymPy fixture for metric hash {key}: run `python referee/sympy_referee.py` \
             (metric strings changed?)"
        )
    });
    let fixture: Fixture<S> = serde_json::from_str(&text).unwrap();
    assert_eq!(fixture.metric_sha256_16, key);
    fixture
}

/// g, g⁻¹, Γ and the acceleration of `metric` at one fixture point.
fn check_point<M: MetricProvider + Christoffel>(label: &str, metric: &M, p: &Point) {
    let x = p.x.each_ref().map(|s| num(s));
    let k = p.k.each_ref().map(|s| num(s));
    let flat2 = |m: &[[String; 4]; 4]| m.iter().flatten().map(|s| num(s)).collect::<Vec<_>>();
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
}

#[test]
fn rust_metric_matches_sympy_referee() {
    let fixture: Fixture<ParameterSet> = fixture("schwarzschild_kerr_schild");
    let mut checked = 0;
    for set in &fixture.parameter_sets {
        let orientation = match (set.s.as_str(), set.orientation.as_str()) {
            ("1", "ingoing") => KerrSchildOrientation::Ingoing,
            ("-1", "outgoing") => KerrSchildOrientation::Outgoing,
            other => panic!("unexpected parameter set {other:?}"),
        };
        let metric = Schwarzschild::new(rational(&set.mass), orientation);
        for (i, p) in set.points.iter().enumerate() {
            check_point(
                &format!("M={} {orientation:?} point {i}", set.mass),
                &metric,
                p,
            );
            checked += 1;
        }
    }
    assert!(checked >= 64, "only {checked} points checked");
}

#[test]
fn kerr_matches_sympy_referee() {
    let fixture: Fixture<KerrSet> = fixture("kerr_kerr_schild");
    let mut checked = 0;
    for set in &fixture.parameter_sets {
        let orientation = match (set.s.as_str(), set.orientation.as_str()) {
            ("1", "ingoing") => KerrSchildOrientation::Ingoing,
            ("-1", "outgoing") => KerrSchildOrientation::Outgoing,
            other => panic!("unexpected parameter set {other:?}"),
        };
        let metric = Kerr::new(rational(&set.mass), rational(&set.a), orientation);
        for (i, p) in set.points.iter().enumerate() {
            check_point(
                &format!("Kerr M={} a={} {orientation:?} point {i}", set.mass, set.a),
                &metric,
                p,
            );
            checked += 1;
        }
    }
    assert!(checked >= 64, "only {checked} Kerr points checked");
}

#[test]
fn flat_slice_matches_sympy_referee() {
    check_bubbles(
        "flat_slice_bubbles",
        [BubbleShape::Sphere, BubbleShape::Sphere],
        64,
    );
}

// Value: protects=Lazar's heart-shaped bubble (T22) matches SymPy's metric, inverse, Christoffel symbols and acceleration at 1e-10, alone and beside a sphere, in the wall and the core, tilted and with a thin wall; fails_when=the shaped radius, its gradient (r_s ∇r_s), the axis's sign or k differ from the definition's; why_new=the heart is new (T22); seam=none; no_claim=the WGSL copy (crates/render/tests/gpu_flat_slice.rs)
#[test]
fn heart_matches_sympy_referee() {
    check_bubbles(
        "flat_slice_heart",
        [BubbleShape::Heart, BubbleShape::Sphere],
        48,
    );
}

#[test]
fn comoving_alcubierre_matches_sympy_referee() {
    check_bubbles(
        "flat_slice_comoving",
        [BubbleShape::Sphere, BubbleShape::Sphere],
        48,
    );
}

// One to three extremally charged holes (Majumdar–Papapetrou). A set with
// fewer than three gives the absent holes the mass 0, which the provider
// does not take: they are left out here.
#[test]
fn charged_holes_match_sympy_referee() {
    let fixture: Fixture<BubbleSet> = fixture("majumdar_papapetrou");
    let mut checked = 0;
    for set in &fixture.parameter_sets {
        let value = |name: String| {
            let v = set.values.get(&name).and_then(|v| v.as_str());
            rational(v.unwrap_or_else(|| panic!("{}: no parameter {name}", set.label)))
        };
        let holes: Vec<ChargedHole> = (1..=3)
            .map(|i| ChargedHole {
                position: ["x", "y", "z"].map(|axis| value(format!("c{i}{axis}"))),
                mass: value(format!("m{i}")),
            })
            .filter(|hole| hole.mass > 0.0)
            .collect();
        let metric = MajumdarPapapetrou::new(&holes).unwrap();
        for (i, p) in set.points.iter().enumerate() {
            check_point(&format!("{} point {i}", set.label), &metric, p);
            checked += 1;
        }
    }
    assert!(checked >= 48, "only {checked} points checked");
}

#[derive(Deserialize)]
struct WormholeSet {
    rho: String,
    a: String,
    #[serde(rename = "M")]
    mass: String,
    side: String,
    points: Vec<Point>,
}

/// Both wormhole shapes, beyond the throat and in the continuation below it
/// that the step across the throat uses.
#[test]
fn wormholes_match_sympy_referee() {
    for (name, least) in [("wormhole_ellis", 48), ("wormhole_interstellar", 64)] {
        let fixture: Fixture<WormholeSet> = fixture(name);
        let mut checked = 0;
        for set in &fixture.parameter_sets {
            let metric = Wormhole {
                throat_radius: rational(&set.rho),
                shape: if name == "wormhole_ellis" {
                    WormholeShape::Ellis
                } else {
                    WormholeShape::Interstellar {
                        half_length: rational(&set.a),
                        lensing_mass: rational(&set.mass),
                    }
                },
                side: WormholeSide::Near,
            };
            for (i, p) in set.points.iter().enumerate() {
                let label = format!("{name} rho={} side={} point {i}", set.rho, set.side);
                check_point(&label, &metric, p);
                checked += 1;
            }
        }
        assert!(checked >= least, "{name}: only {checked} points checked");
    }
}

#[derive(Deserialize)]
struct BlackBounceSet {
    a: String,
    m: String,
    s: String,
    points: Vec<Point>,
}

/// The black bounce with a horizon, in both orientations of its chart, and
/// without one: Rust picks the time coordinate from a and m as the fixture's
/// parameter `horizon` says.
#[test]
fn black_bounce_matches_sympy_referee() {
    let fixture: Fixture<BlackBounceSet> = fixture("black_bounce");
    let mut checked = 0;
    for set in &fixture.parameter_sets {
        let metric = Wormhole {
            throat_radius: rational(&set.a),
            shape: WormholeShape::BlackBounce {
                mass: rational(&set.m),
                orientation: if set.s == "1" {
                    KerrSchildOrientation::Ingoing
                } else {
                    KerrSchildOrientation::Outgoing
                },
            },
            side: WormholeSide::Near,
        };
        for (i, p) in set.points.iter().enumerate() {
            check_point(&format!("black_bounce a={} point {i}", set.a), &metric, p);
            checked += 1;
        }
    }
    assert!(checked >= 80, "only {checked} points checked");
}

/// The bubble fixture `name`, its two bubbles with `shapes`, against the
/// FlatSlice provider, at no fewer than `least` points (each fixture's own
/// count: a regeneration that loses points fails).
fn check_bubbles(name: &str, shapes: [BubbleShape; 2], least: usize) {
    let fixture: Fixture<BubbleSet> = fixture(name);
    let mut checked = 0;
    for set in &fixture.parameter_sets {
        let value = |name: &str| {
            let v = set.values.get(name).and_then(|v| v.as_str());
            rational(v.unwrap_or_else(|| panic!("{}: no parameter {name}", set.label)))
        };
        let bg = ["bgx", "bgy", "bgz"].map(|name| {
            set.values
                .get(name)
                .and_then(|v| v.as_str())
                .map_or(0.0, rational)
        });
        // Both bubbles, the absent one too (v = 0, α₀ = 1 adds nothing).
        let bubbles: Vec<WarpBubble> = (1..=2)
            .map(|i| WarpBubble {
                centre: ["x", "y", "z"].map(|axis| value(&format!("c{i}{axis}"))),
                radius: value(&format!("R{i}")),
                sigma: value(&format!("sigma{i}")),
                speed: value(&format!("v{i}")),
                direction: ["x", "y", "z"].map(|axis| value(&format!("e{i}{axis}"))),
                lapse: value(&format!("a{i}")),
                shape: shapes[i - 1],
            })
            .collect();
        let metric = FlatSlice::with_background_shift(&bubbles, bg).unwrap();
        for (i, p) in set.points.iter().enumerate() {
            check_point(&format!("{} point {i}", set.label), &metric, p);
            checked += 1;
        }
    }
    assert!(checked >= least, "{name}: only {checked} points checked");
}
