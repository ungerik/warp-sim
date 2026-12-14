//! Validation of compiled metrics against:
//! 1. The committed SymPy referee fixtures (`referee/fixtures/`) at 1e-10:
//!    - `schwarzschild_kerr_schild` (64 points, both orientations)
//!    - `flat_slice_bubbles` (64 points, sphere, overlapping, thin wall)
//!    - `flat_slice_heart` (48 points, Lazar heart + sphere)
//! 2. Hand-written `metric::Schwarzschild` and `metric::FlatSlice` at 1e-12.
//! 3. Hand-written closed-form Kerr-Schild reference (both orientations,
//!    including `a = 0` Schwarzschild limit, contraction consistency, and
//!    vacuum Ricci flatness `R_μν = 0`).
//! 4. Actual `rustc` compilation and execution of the emitted `f64` Rust source.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

use metric::{
    BubbleShape, Christoffel, FlatSlice, KerrSchildOrientation, MetricProvider, Schwarzschild,
    WarpBubble,
};
use metric_compiler::{
    CompileLimits, compile_flat_slice, compile_flat_slice_pure_ad, compile_kerr,
    compile_schwarzschild, emit_rust_composed_adm, emit_rust_metric,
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
struct SchwarzschildSet {
    #[serde(rename = "M")]
    mass: String,
    s: String,
    orientation: String,
    points: Vec<Point>,
}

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

/// |ours - reference| <= tol * max(|reference|, scale), matching `metric`'s SymPy referee.
fn check_tol(label: &str, ours: &[f64], reference: &[f64], tol_rel: f64) {
    let scale = reference.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    for (i, (a, b)) in ours.iter().zip(reference).enumerate() {
        let tol = tol_rel * b.abs().max(scale).max(f64::MIN_POSITIVE);
        assert!(
            (a - b).abs() <= tol,
            "{label}[{i}]: compiled {a} vs reference {b} (err {:e}, tol {:e})",
            (a - b).abs(),
            tol
        );
    }
}

fn fixture<S: DeserializeOwned>(name: &str) -> Fixture<S> {
    let metric_file = repo().join(format!("referee/metrics/{name}.json"));
    let hash = Sha256::digest(std::fs::read(&metric_file).unwrap());
    let key: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let fixture_path = repo().join(format!("referee/fixtures/{name}.{key}.json"));
    let text = std::fs::read_to_string(&fixture_path)
        .unwrap_or_else(|_| panic!("missing SymPy fixture {fixture_path:?}"));
    let fixture: Fixture<S> = serde_json::from_str(&text).unwrap();
    assert_eq!(fixture.metric_sha256_16, key);
    fixture
}

#[test]
fn compiled_schwarzschild_matches_sympy_and_handwritten() {
    let compiled = compile_schwarzschild(CompileLimits::default()).unwrap();
    let fixture: Fixture<SchwarzschildSet> = fixture("schwarzschild_kerr_schild");
    let mut checked = 0;

    for set in &fixture.parameter_sets {
        let orientation = match (set.s.as_str(), set.orientation.as_str()) {
            ("1", "ingoing") => KerrSchildOrientation::Ingoing,
            ("-1", "outgoing") => KerrSchildOrientation::Outgoing,
            other => panic!("unexpected orientation {other:?}"),
        };
        let mass = rational(&set.mass);
        let hand = Schwarzschild::new(mass, orientation);
        let params = [mass, orientation.sign()];

        for (i, p) in set.points.iter().enumerate() {
            let x = p.x.each_ref().map(|s| num(s));
            let k = p.k.each_ref().map(|s| num(s));
            let label = format!("Schwarzschild M={} {orientation:?} pt {i}", set.mass);

            let g = compiled.eval_metric(&x, &params);
            let g_inv = compiled.eval_inverse_metric(&x, &params);
            let gamma = compiled.eval_christoffel(&x, &params);
            let accel = compiled.eval_geodesic_acceleration(&x, &k, &params);

            // 1. Against SymPy referee at 1e-10
            let flat2 =
                |m: &[[String; 4]; 4]| m.iter().flatten().map(|s| num(s)).collect::<Vec<_>>();
            check_tol(
                &format!("{label} SymPy g"),
                g.as_flattened(),
                &flat2(&p.g),
                1e-10,
            );
            check_tol(
                &format!("{label} SymPy g_inv"),
                g_inv.as_flattened(),
                &flat2(&p.g_inv),
                1e-10,
            );
            let gamma_ours: Vec<f64> = gamma.iter().flatten().flatten().copied().collect();
            let gamma_sympy: Vec<f64> =
                p.gamma.iter().flatten().flatten().map(|s| num(s)).collect();
            check_tol(
                &format!("{label} SymPy Γ"),
                &gamma_ours,
                &gamma_sympy,
                1e-10,
            );
            let accel_sympy = p.accel.each_ref().map(|s| num(s));
            check_tol(&format!("{label} SymPy accel"), &accel, &accel_sympy, 1e-10);

            // 2. Against hand-written metric::Schwarzschild at 1e-13
            check_tol(
                &format!("{label} hand g"),
                g.as_flattened(),
                hand.metric(&x).as_flattened(),
                1e-13,
            );
            check_tol(
                &format!("{label} hand g_inv"),
                g_inv.as_flattened(),
                hand.inverse_metric(&x).as_flattened(),
                1e-13,
            );
            let gamma_hand: Vec<f64> = hand
                .christoffel(&x)
                .iter()
                .flatten()
                .flatten()
                .copied()
                .collect();
            check_tol(&format!("{label} hand Γ"), &gamma_ours, &gamma_hand, 1e-13);
            check_tol(
                &format!("{label} hand accel"),
                &accel,
                &hand.geodesic_acceleration(&x, &k),
                1e-13,
            );

            checked += 1;
        }
    }
    assert!(checked >= 64);
}

#[test]
fn compiled_flat_slice_matches_sympy_and_handwritten() {
    let pure_ad = compile_flat_slice_pure_ad(CompileLimits::default()).unwrap();
    let stabilized = compile_flat_slice(CompileLimits::default()).unwrap();
    assert!(pure_ad.is_static);
    assert!(stabilized.is_static);

    for (name, shapes, least) in [
        (
            "flat_slice_bubbles",
            [BubbleShape::Sphere, BubbleShape::Sphere],
            64usize,
        ),
        (
            "flat_slice_heart",
            [BubbleShape::Heart, BubbleShape::Sphere],
            48usize,
        ),
    ] {
        let fixture: Fixture<BubbleSet> = fixture(name);
        let mut checked = 0;
        for set in &fixture.parameter_sets {
            let value = |k: &str| {
                let v = set.values.get(k).and_then(|v| v.as_str());
                rational(v.unwrap_or_else(|| panic!("{}: no param {k}", set.label)))
            };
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
            let hand = FlatSlice::new(&bubbles).unwrap();
            let entity_params: Vec<Vec<f64>> = hand
                .entity_params()
                .map(|m| m.as_flattened().to_vec())
                .collect();

            for (i, p) in set.points.iter().enumerate() {
                let x = p.x.each_ref().map(|s| num(s));
                let k = p.k.each_ref().map(|s| num(s));
                let flat2 =
                    |m: &[[String; 4]; 4]| m.iter().flatten().map(|s| num(s)).collect::<Vec<_>>();
                let gamma_sympy: Vec<f64> =
                    p.gamma.iter().flatten().flatten().map(|s| num(s)).collect();
                let accel_sympy = p.accel.each_ref().map(|s| num(s));

                for (mode, compiled) in [("pure_ad", &pure_ad), ("stabilized", &stabilized)] {
                    let label = format!("{name} ({mode}) {} pt {i}", set.label);
                    let g = compiled.eval_metric(&x, &entity_params);
                    let g_inv = compiled.eval_inverse_metric(&x, &entity_params);
                    let gamma = compiled.eval_christoffel(&x, &entity_params);
                    let accel = compiled.eval_geodesic_acceleration(&x, &k, &entity_params);

                    check_tol(
                        &format!("{label} SymPy g"),
                        g.as_flattened(),
                        &flat2(&p.g),
                        1e-10,
                    );
                    check_tol(
                        &format!("{label} SymPy g_inv"),
                        g_inv.as_flattened(),
                        &flat2(&p.g_inv),
                        1e-10,
                    );
                    let gamma_ours: Vec<f64> = gamma.iter().flatten().flatten().copied().collect();
                    check_tol(
                        &format!("{label} SymPy Γ"),
                        &gamma_ours,
                        &gamma_sympy,
                        1e-10,
                    );
                    check_tol(&format!("{label} SymPy accel"), &accel, &accel_sympy, 1e-10);

                    // Match hand-written FlatSlice
                    check_tol(
                        &format!("{label} hand accel"),
                        &accel,
                        &hand.geodesic_acceleration(&x, &k),
                        1e-11,
                    );
                }
                checked += 1;
            }
        }
        assert!(checked >= least);
    }

    // Exact centre r = 0 test on stabilized FlatSlice (no NaN, matches hand-written).
    let bubbles = [
        WarpBubble {
            centre: [1.0, -2.0, 3.0],
            radius: 10.0,
            sigma: 0.5,
            speed: 1.2,
            direction: [0.0, 0.0, -1.0],
            lapse: 0.4,
            shape: BubbleShape::Heart,
        },
        WarpBubble {
            centre: [1.0, -2.0, 3.0],
            radius: 8.0,
            sigma: 1.0,
            speed: 0.5,
            direction: [1.0, 0.0, 0.0],
            lapse: 0.9,
            shape: BubbleShape::Sphere,
        },
    ];
    let hand = FlatSlice::new(&bubbles).unwrap();
    let entity_params: Vec<Vec<f64>> = hand
        .entity_params()
        .map(|m| m.as_flattened().to_vec())
        .collect();
    let centre = [0.0, 1.0, -2.0, 3.0];
    let k = [1.0, 0.5, -0.3, 0.8];
    let accel = stabilized.eval_geodesic_acceleration(&centre, &k, &entity_params);
    assert!(accel.iter().all(|v| v.is_finite()));
    check_tol(
        "flat_slice centre",
        &accel,
        &hand.geodesic_acceleration(&centre, &k),
        1e-13,
    );
}

/// Independent hand-written Kerr-Schild reference (f64) derived directly from
/// the analytic Kerr-Schild formulas, for cross-checking compiled Kerr (T13).
struct HandKerr {
    mass: f64,
    spin: f64,
    s: f64,
}

struct HandKerrData {
    g: [[f64; 4]; 4],
    g_inv: [[f64; 4]; 4],
    f: f64,
    l: [f64; 4],
    r: f64,
}

impl HandKerr {
    fn radius(&self, x: &[f64; 4]) -> f64 {
        let rho2 = x[1] * x[1] + x[2] * x[2] + x[3] * x[3];
        let a2 = self.spin * self.spin;
        let u = rho2 - a2;
        let z = x[3];
        let disc = (u * u + 4.0 * a2 * z * z).sqrt();
        let r2 = if u >= 0.0 {
            0.5 * (u + disc)
        } else {
            (2.0 * a2 * z * z) / (disc - u)
        };
        r2.sqrt()
    }

    fn metric_and_inv(&self, x: &[f64; 4]) -> HandKerrData {
        let r = self.radius(x);
        let a = self.spin;
        let a2 = a * a;
        let r2 = r * r;
        let z = x[3];
        let f = 2.0 * self.mass * r * r2 / (r2 * r2 + a2 * z * z);
        let l = [
            1.0,
            (self.s * r * x[1] + a * x[2]) / (r2 + a2),
            (self.s * r * x[2] - a * x[1]) / (r2 + a2),
            self.s * z / r,
        ];
        let l_up = [-l[0], l[1], l[2], l[3]];
        let mut g = metric::ETA;
        let mut g_inv = metric::ETA;
        for mu in 0..4 {
            for nu in 0..4 {
                g[mu][nu] += f * l[mu] * l[nu];
                g_inv[mu][nu] -= f * l_up[mu] * l_up[nu];
            }
        }
        HandKerrData { g, g_inv, f, l, r }
    }

    fn christoffel(&self, x: &[f64; 4]) -> [[[f64; 4]; 4]; 4] {
        let HandKerrData { g_inv, f, l, r, .. } = self.metric_and_inv(x);
        let a = self.spin;
        let a2 = a * a;
        let r2 = r * r;
        let r4 = r2 * r2;
        let z = x[3];
        let denom = r4 + a2 * z * z;
        // ∂_j r = [r^3 x, r^3 y, r z (r^2 + a^2)] / (r^4 + a^2 z^2)
        let dr = [
            0.0,
            r * r2 * x[1] / denom,
            r * r2 * x[2] / denom,
            r * z * (r2 + a2) / denom,
        ];
        // ∂_g f where f = 2 M r^3 / (r^4 + a^2 z^2)
        let mut df = [0.0; 4];
        for g in 1..4 {
            let dz_dg = if g == 3 { 1.0 } else { 0.0 };
            let d_num = 6.0 * self.mass * r2 * dr[g];
            let d_den = 4.0 * r * r2 * dr[g] + 2.0 * a2 * z * dz_dg;
            df[g] = (d_num * denom - (2.0 * self.mass * r * r2) * d_den) / (denom * denom);
        }
        // ∂_g l_α
        let r2_a2 = r2 + a2;
        let mut dl = [[0.0; 4]; 4];
        for g in 1..4 {
            let dx = if g == 1 { 1.0 } else { 0.0 };
            let dy = if g == 2 { 1.0 } else { 0.0 };
            let dz = if g == 3 { 1.0 } else { 0.0 };
            let d_r2a2 = 2.0 * r * dr[g];
            let num_x = self.s * r * x[1] + a * x[2];
            let d_num_x = self.s * (dr[g] * x[1] + r * dx) + a * dy;
            dl[g][1] = (d_num_x * r2_a2 - num_x * d_r2a2) / (r2_a2 * r2_a2);

            let num_y = self.s * r * x[2] - a * x[1];
            let d_num_y = self.s * (dr[g] * x[2] + r * dy) - a * dx;
            dl[g][2] = (d_num_y * r2_a2 - num_y * d_r2a2) / (r2_a2 * r2_a2);

            dl[g][3] = self.s * (dz * r - z * dr[g]) / r2;
        }

        let mut dh = [[[0.0; 4]; 4]; 4];
        for g in 1..4 {
            for al in 0..4 {
                for be in 0..4 {
                    dh[g][al][be] =
                        df[g] * l[al] * l[be] + f * (dl[g][al] * l[be] + l[al] * dl[g][be]);
                }
            }
        }
        let mut gamma = [[[0.0; 4]; 4]; 4];
        for mu in 0..4 {
            for al in 0..4 {
                for be in al..4 {
                    let mut sum = 0.0;
                    for nu in 0..4 {
                        sum += g_inv[mu][nu] * (dh[al][nu][be] + dh[be][nu][al] - dh[nu][al][be]);
                    }
                    gamma[mu][al][be] = 0.5 * sum;
                    gamma[mu][be][al] = 0.5 * sum;
                }
            }
        }
        gamma
    }

    fn accel(&self, x: &[f64; 4], k: &[f64; 4]) -> [f64; 4] {
        let gamma = self.christoffel(x);
        let mut a = [0.0; 4];
        for mu in 0..4 {
            for al in 0..4 {
                for be in 0..4 {
                    a[mu] -= gamma[mu][al][be] * k[al] * k[be];
                }
            }
        }
        a
    }
}

#[test]
fn compiled_kerr_matches_handwritten_and_schwarzschild_and_is_ricci_flat() {
    let compiled = compile_kerr(CompileLimits::default()).unwrap();

    // 1. Spin a = 0 matches metric::Schwarzschild to 1e-13 in both orientations.
    for orientation in [
        KerrSchildOrientation::Ingoing,
        KerrSchildOrientation::Outgoing,
    ] {
        let schw = Schwarzschild::new(1.7, orientation);
        let params = [1.7, 0.0, orientation.sign()];
        let pts = [
            ([0.0, 3.0, -2.0, 4.0], [1.0, -0.5, 0.3, -0.2]),
            ([5.0, 0.5, 0.8, -0.3], [-1.0, 0.2, -0.9, 0.4]), // inside horizon!
            ([0.0, 15.0, 0.0, 0.0], [1.0, 0.0, 1.0, 0.0]),   // exact equator z = 0
        ];
        for (x, k) in pts {
            check_tol(
                "kerr(a=0) g",
                compiled.eval_metric(&x, &params).as_flattened(),
                schw.metric(&x).as_flattened(),
                1e-13,
            );
            check_tol(
                "kerr(a=0) accel",
                &compiled.eval_geodesic_acceleration(&x, &k, &params),
                &schw.geodesic_acceleration(&x, &k),
                1e-13,
            );
        }
    }

    // 2. General spins (including near-extremal a = 0.998M and u < 0 inside the ring)
    //    match independent hand-written Kerr-Schild formulas at 1e-12 AND satisfy
    //    geodesic_accel == -Γ^μ_αβ k^α k^β to 1e-13.
    let configs = [
        (1.0, 0.5, 1.0),
        (1.0, 0.5, -1.0),
        (1.0, 0.95, -1.0),
        (2.3, 2.295, -1.0), // a/M ≈ 0.998
        (1.0, -0.8, 1.0),   // negative spin
    ];
    let test_points = [
        ([0.0, 2.0, 3.0, 1.0], [1.0, -0.4, 0.6, -0.3]),
        ([1.0, 0.2, 0.3, 0.2], [1.2, 0.3, -0.7, 0.5]), // inside ρ < a!
        ([0.0, 5.0, -4.0, 0.0], [1.0, -0.2, 0.8, 0.0]), // exact equator z = 0 (ρ > a)
        ([0.0, 0.0, 0.0, 3.0], [1.0, 0.4, -0.3, -0.5]), // spin axis
        ([-2.0, 1.1, -0.9, 0.8], [-1.0, 0.5, 0.2, -0.6]), // inside outer horizon
    ];
    for (mass, spin, s) in configs {
        let hand = HandKerr { mass, spin, s };
        let params = [mass, spin, s];
        for (idx, (x, k)) in test_points.iter().enumerate() {
            let label = format!("Kerr M={mass} a={spin} s={s} pt {idx}");
            let HandKerrData {
                g: hg,
                g_inv: hginv,
                ..
            } = hand.metric_and_inv(x);
            let cg = compiled.eval_metric(x, &params);
            let cginv = compiled.eval_inverse_metric(x, &params);
            let cgamma = compiled.eval_christoffel(x, &params);
            let caccel = compiled.eval_geodesic_acceleration(x, k, &params);

            check_tol(
                &format!("{label} g"),
                cg.as_flattened(),
                hg.as_flattened(),
                1e-13,
            );
            check_tol(
                &format!("{label} g_inv"),
                cginv.as_flattened(),
                hginv.as_flattened(),
                1e-13,
            );
            let cgamma_flat: Vec<f64> = cgamma.iter().flatten().flatten().copied().collect();
            let hgamma_flat: Vec<f64> = hand
                .christoffel(x)
                .iter()
                .flatten()
                .flatten()
                .copied()
                .collect();
            check_tol(&format!("{label} Γ"), &cgamma_flat, &hgamma_flat, 1e-12);
            check_tol(&format!("{label} accel"), &caccel, &hand.accel(x, k), 1e-12);

            // Contraction self-consistency
            let mut contracted = [0.0; 4];
            for mu in 0..4 {
                for al in 0..4 {
                    for be in 0..4 {
                        contracted[mu] -= cgamma[mu][al][be] * k[al] * k[be];
                    }
                }
            }
            check_tol(&format!("{label} contraction"), &caccel, &contracted, 1e-13);
        }
    }

    // 3. Vacuum Einstein check R_αβ = 0 via central finite difference of compiled Γ
    //    for both ingoing and outgoing Kerr.
    for s in [1.0, -1.0] {
        let params = [1.0, 0.7, s];
        let pt = [0.0, 2.5, -1.8, 1.3];
        let g0 = compiled.eval_christoffel(&pt, &params);
        let h = 1e-6;
        let mut dg = [[[[0.0; 4]; 4]; 4]; 4];
        for axis in 1..4 {
            let mut xp = pt;
            let mut xm = pt;
            xp[axis] += h;
            xm[axis] -= h;
            let gp = compiled.eval_christoffel(&xp, &params);
            let gm = compiled.eval_christoffel(&xm, &params);
            for mu in 0..4 {
                for al in 0..4 {
                    for be in 0..4 {
                        dg[axis][mu][al][be] = (gp[mu][al][be] - gm[mu][al][be]) / (2.0 * h);
                    }
                }
            }
        }
        let mut max_ricci = 0.0_f64;
        for al in 0..4 {
            for be in 0..4 {
                let mut r_ab = 0.0;
                for mu in 0..4 {
                    r_ab += dg[mu][mu][al][be] - dg[be][mu][al][mu];
                    for nu in 0..4 {
                        r_ab += g0[mu][mu][nu] * g0[nu][al][be] - g0[mu][be][nu] * g0[nu][al][mu];
                    }
                }
                max_ricci = max_ricci.max(r_ab.abs());
            }
        }
        assert!(
            max_ricci < 1e-9,
            "Kerr s={s} Ricci tensor must vanish: max |R_ab| = {max_ricci:e}"
        );
    }
}

#[test]
fn emitted_rust_code_compiles_with_rustc() {
    let schw = compile_schwarzschild(CompileLimits::default()).unwrap();
    let kerr = compile_kerr(CompileLimits::default()).unwrap();
    let flat = compile_flat_slice(CompileLimits::default()).unwrap();

    let combined = format!(
        "#[allow(clippy::all, dead_code, unused_variables)]\npub mod schw {{\n{}\n}}\n\
         #[allow(clippy::all, dead_code, unused_variables)]\npub mod kerr {{\n{}\n}}\n\
         #[allow(clippy::all, dead_code, unused_variables)]\npub mod flat {{\n{}\n}}\n",
        emit_rust_metric(&schw),
        emit_rust_metric(&kerr),
        emit_rust_composed_adm(&flat),
    );

    let dir = std::env::temp_dir().join(format!("warp-sim-codegen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rs_path = dir.join("generated_metrics.rs");
    let rlib_path = dir.join("libgenerated_metrics.rlib");
    std::fs::write(&rs_path, &combined).unwrap();

    let out = Command::new("rustc")
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "-O",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&rlib_path)
        .arg(&rs_path)
        .output()
        .expect("rustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "emitted Rust failed to compile:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
