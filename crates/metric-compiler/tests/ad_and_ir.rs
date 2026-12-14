//! Unit and integration tests for `expr`, `ad`, and `ir`:
//! - algebraic simplification & hash-consing CSE
//! - forward, JVP (directional), and VJP (reverse) AD agreement
//! - task T13 implicit let-bound subexpression (Kerr-Schild radius) first AND
//!   second derivatives
//! - branch-safe `Select` sinking (no NaN in untaken divisions)
//! - `CompileLimits` enforcement (TODO D19.4)
//! - `MetricForm::General` 4×4 symbolic inverse vs `MetricForm::KerrSchild`

use metric_compiler::ad::{DiffCache, diff_coord, directional_diff, grad_coords};
use metric_compiler::{
    CmpOp, CompileError, CompileLimits, CompiledMetric, Coord, ExprGraph, MetricForm, MetricSpec,
    Program,
};

#[test]
fn implicit_kerr_schild_radius_first_and_second_derivatives() {
    let mut g = ExprGraph::new();
    let [_, x, y, z] = g.coords();
    let a = g.param("a");

    let rho2_raw = g.dot3([x, y, z], [x, y, z]);
    let rho2 = g.let_explicit("rho2", rho2_raw);
    let a2_raw = g.sqr(a);
    let a2 = g.let_explicit("a2", a2_raw);
    let u_raw = g.sub(rho2, a2);
    let u = g.let_explicit("u", u_raw);
    let z2_raw = g.sqr(z);
    let z2 = g.let_explicit("z2", z2_raw);
    let a2z2_raw = g.mul(a2, z2);
    let a2z2 = g.let_explicit("a2z2", a2z2_raw);

    let u2 = g.sqr(u);
    let four = g.constant(4.0);
    let four_a2z2 = g.mul(four, a2z2);
    let disc = g.add(u2, four_a2z2);
    let s_raw = g.sqrt(disc);
    let s = g.let_explicit("s", s_raw);

    let half = g.constant(0.5);
    let u_plus_s = g.add(u, s);
    let r2_pos = g.mul(half, u_plus_s);
    let two = g.constant(2.0);
    let num_neg = g.mul(two, a2z2);
    let den_neg = g.sub(s, u);
    let r2_neg = g.div(num_neg, den_neg);
    let zero = g.zero();
    let r2_val = g.select(CmpOp::Ge, u, zero, r2_pos, r2_neg);
    let r_val = g.sqrt(r2_val);

    // Task T13 implicit binding: F(r) = r^4 - (rho^2 - a^2) r^2 - a^2 z^2 = 0
    let r = g.let_implicit("r", r_val, |g, r| {
        let r2 = g.sqr(r);
        let r4 = g.sqr(r2);
        let ur2 = g.mul(u, r2);
        let t = g.sub(r4, ur2);
        g.sub(t, a2z2)
    });

    let mut ad = DiffCache::new();
    let dr_fwd = [
        ad.diff_coord(&mut g, r, Coord::T).unwrap(),
        ad.diff_coord(&mut g, r, Coord::X).unwrap(),
        ad.diff_coord(&mut g, r, Coord::Y).unwrap(),
        ad.diff_coord(&mut g, r, Coord::Z).unwrap(),
    ];
    let dr_rev = ad.grad_coords(&mut g, r).unwrap();
    let k = g.momenta();
    let dr_jvp = ad.directional_diff(&mut g, &[r], k).unwrap()[0];

    // Tier-2 readiness: second derivatives ∂_x ∂_z r and ∂_x ∂_x r through the
    // implicit let-binding!
    let d2r_xz = ad.diff_coord(&mut g, dr_fwd[3], Coord::X).unwrap();
    let d2r_xx = ad.diff_coord(&mut g, dr_fwd[1], Coord::X).unwrap();

    let prog = Program::lower(
        &g,
        &[
            r, dr_fwd[0], dr_fwd[1], dr_fwd[2], dr_fwd[3], dr_rev[0], dr_rev[1], dr_rev[2],
            dr_rev[3], dr_jvp, d2r_xz, d2r_xx,
        ],
        CompileLimits::default(),
    )
    .unwrap();

    // Test points covering: outside ring (u > 0), inside ring (u < 0), near equator,
    // and Schwarzschild limit (a = 0).
    let cases = [
        ([0.0, 2.0, 3.0, 1.0], [1.0, -0.5, 0.7, -0.3], 0.9),
        ([1.0, 0.2, 0.3, 0.15], [1.2, 0.4, -0.8, 0.5], 0.95), // u < 0 (inside ring!)
        ([0.0, 5.0, -1.0, 1e-4], [1.0, 0.1, 0.2, 0.3], 0.998), // near equator
        ([0.0, 3.0, -4.0, 2.0], [1.0, -0.2, 0.6, -0.1], 0.0), // Schwarzschild limit
    ];

    for (pt, kv, spin) in cases {
        let out = prog.eval(&pt, &kv, &[spin]);
        let r_num = out[0];
        let [_, xv, yv, zv] = pt;
        let a2v = spin * spin;

        // Implicit residual must vanish to machine precision.
        let rho2v = xv * xv + yv * yv + zv * zv;
        let residual = r_num.powi(4) - (rho2v - a2v) * r_num.powi(2) - a2v * zv * zv;
        assert!(
            residual.abs() < 1e-13 * r_num.powi(4).max(1.0),
            "residual={residual}"
        );

        // Closed-form analytic derivatives of Kerr-Schild radius:
        //   dr/dx = r^3 x / (r^4 + a^2 z^2)
        //   dr/dy = r^3 y / (r^4 + a^2 z^2)
        //   dr/dz = r z (r^2 + a^2) / (r^4 + a^2 z^2)
        let den = r_num.powi(4) + a2v * zv * zv;
        let exact = [
            0.0,
            r_num.powi(3) * xv / den,
            r_num.powi(3) * yv / den,
            r_num * zv * (r_num * r_num + a2v) / den,
        ];
        for mu in 0..4 {
            assert!(
                (out[1 + mu] - exact[mu]).abs() < 1e-13,
                "fwd dr/dx[{mu}]: got {}, exact {}",
                out[1 + mu],
                exact[mu]
            );
            assert!(
                (out[5 + mu] - exact[mu]).abs() < 1e-13,
                "rev dr/dx[{mu}]: got {}, exact {}",
                out[5 + mu],
                exact[mu]
            );
        }
        let expected_jvp: f64 = (0..4).map(|mu| kv[mu] * exact[mu]).sum();
        assert!(
            (out[9] - expected_jvp).abs() < 1e-13,
            "jvp: got {}, expected {expected_jvp}",
            out[9]
        );

        // Verify 2nd derivatives against central finite differences of 1st derivatives.
        let h = 1e-6;
        let mut p_xp = pt;
        let mut p_xm = pt;
        p_xp[1] += h;
        p_xm[1] -= h;
        let out_xp = prog.eval(&p_xp, &kv, &[spin]);
        let out_xm = prog.eval(&p_xm, &kv, &[spin]);
        let fd_xz = (out_xp[4] - out_xm[4]) / (2.0 * h);
        let fd_xx = (out_xp[2] - out_xm[2]) / (2.0 * h);
        assert!(
            (out[10] - fd_xz).abs() < 1e-8 * fd_xz.abs().max(1.0),
            "d2r/dx dz: got {}, fd {fd_xz}",
            out[10]
        );
        assert!(
            (out[11] - fd_xx).abs() < 1e-8 * fd_xx.abs().max(1.0),
            "d2r/dx^2: got {}, fd {fd_xx}",
            out[11]
        );
    }
}

#[test]
fn degenerate_implicit_residual_is_rejected() {
    let mut g = ExprGraph::new();
    let [_, x, _, _] = g.coords();
    let u = g.let_implicit("u", x, |g, _u| {
        // Residual does not mention `u`!
        g.sqr(x)
    });
    let err = diff_coord(&mut g, u, Coord::X).unwrap_err();
    assert_eq!(
        err,
        CompileError::DegenerateImplicitResidual {
            name: "u".to_owned()
        }
    );
}

#[test]
fn select_sinks_guarded_division_so_zero_does_not_nan() {
    let mut g = ExprGraph::new();
    let [_, x, y, _] = g.coords();
    let zero = g.zero();
    let div_xy = g.div(y, x);
    let safe = g.select(CmpOp::Eq, x, zero, zero, div_xy);
    let d_safe_dy = diff_coord(&mut g, safe, Coord::Y).unwrap();

    let prog = Program::lower(&g, &[safe, d_safe_dy], CompileLimits::default()).unwrap();
    // At x = 0, div_xy must never execute!
    let at_zero = prog.eval(&[0.0, 0.0, 5.0, 0.0], &[0.0; 4], &[]);
    assert_eq!(at_zero, vec![0.0, 0.0]);

    let nonzero = prog.eval(&[0.0, 2.0, 5.0, 0.0], &[0.0; 4], &[]);
    assert!((nonzero[0] - 2.5).abs() < 1e-14);
    assert!((nonzero[1] - 0.5).abs() < 1e-14);
}

#[test]
fn compile_limits_reject_oversized_and_deep_graphs() {
    let mut g = ExprGraph::new();
    let [_, mut acc, _, _] = g.coords();
    for _ in 0..30 {
        let one = g.one();
        let next = g.add(acc, one);
        acc = g.sqrt(next);
    }
    let err_depth = Program::lower(
        &g,
        &[acc],
        CompileLimits {
            max_nodes: 1000,
            max_depth: 10,
        },
    )
    .unwrap_err();
    assert!(matches!(err_depth, CompileError::DepthLimitExceeded { .. }));

    let err_nodes = Program::lower(
        &g,
        &[acc],
        CompileLimits {
            max_nodes: 5,
            max_depth: 1000,
        },
    )
    .unwrap_err();
    assert!(matches!(err_nodes, CompileError::NodeLimitExceeded { .. }));
}

#[test]
fn general_form_symbolic_inverse_matches_kerr_schild() {
    // Build Schwarzschild using MetricForm::General with g_inv = None (full
    // symbolic 4×4 Laplace inversion) and verify it matches compile_schwarzschild.
    let mut g = ExprGraph::new();
    let [_, x, y, z] = g.coords();
    let mass = g.param("mass");
    let s = g.param("ks_sign");

    let r2 = g.dot3([x, y, z], [x, y, z]);
    let r = g.sqrt(r2);
    let two = g.constant(2.0);
    let two_m = g.mul(two, mass);
    let f = g.div(two_m, r);
    let one = g.one();
    let sx = g.mul(s, x);
    let sy = g.mul(s, y);
    let sz = g.mul(s, z);
    let l = [one, g.div(sx, r), g.div(sy, r), g.div(sz, r)];
    let neg_one = g.constant(-1.0);
    let eta = [neg_one, one, one, one];
    let zero = g.zero();
    let mut g_mat = [[zero; 4]; 4];
    for a in 0..4 {
        for b in a..4 {
            let fl = g.mul(f, l[a]);
            let flb = g.mul(fl, l[b]);
            let d = if a == b { eta[a] } else { zero };
            let gab = g.add(d, flb);
            g_mat[a][b] = gab;
            g_mat[b][a] = gab;
        }
    }
    let general = CompiledMetric::compile(
        &mut g,
        &MetricSpec {
            name: "schwarzschild_general".to_owned(),
            form: MetricForm::General {
                g: g_mat,
                g_inv: None,
            },
        },
        CompileLimits::default(),
    )
    .unwrap();
    let ks = metric_compiler::compile_schwarzschild(CompileLimits::default()).unwrap();

    let x_pt = [1.5, 2.3, -1.7, 3.1];
    let k_pt = [1.0, -0.4, 0.6, -0.2];
    let params = [1.3, -1.0];

    let g1 = general.eval_inverse_metric(&x_pt, &params);
    let g2 = ks.eval_inverse_metric(&x_pt, &params);
    for a in 0..4 {
        for b in 0..4 {
            assert!((g1[a][b] - g2[a][b]).abs() < 1e-13);
        }
    }
    let a1 = general.eval_geodesic_acceleration(&x_pt, &k_pt, &params);
    let a2 = ks.eval_geodesic_acceleration(&x_pt, &k_pt, &params);
    for mu in 0..4 {
        assert!((a1[mu] - a2[mu]).abs() < 1e-13);
    }
    let c1 = general.eval_christoffel(&x_pt, &params);
    let c2 = ks.eval_christoffel(&x_pt, &params);
    for mu in 0..4 {
        for a in 0..4 {
            for b in 0..4 {
                assert!((c1[mu][a][b] - c2[mu][a][b]).abs() < 1e-13);
            }
        }
    }
}

#[test]
fn ad_modes_agree_on_transcendental_composite() {
    let mut g = ExprGraph::new();
    let [t, x, y, z] = g.coords();
    let k = g.momenta();
    let a = g.param("a");

    let tx = g.mul(t, x);
    let e1 = g.sin(tx);
    let y2 = g.sqr(y);
    let ny2 = g.neg(y2);
    let e2 = g.exp(ny2);
    let az = g.mul(a, z);
    let e3 = g.tanh(az);
    let p1 = g.mul(e1, e2);
    let root = g.add(p1, e3);

    let fwd = [
        diff_coord(&mut g, root, Coord::T).unwrap(),
        diff_coord(&mut g, root, Coord::X).unwrap(),
        diff_coord(&mut g, root, Coord::Y).unwrap(),
        diff_coord(&mut g, root, Coord::Z).unwrap(),
    ];
    let rev = grad_coords(&mut g, root).unwrap();
    let jvp = directional_diff(&mut g, &[root], k).unwrap()[0];

    let prog = Program::lower(
        &g,
        &[
            root, fwd[0], fwd[1], fwd[2], fwd[3], rev[0], rev[1], rev[2], rev[3], jvp,
        ],
        CompileLimits::default(),
    )
    .unwrap();
    let pt = [0.7, -1.2, 0.4, 0.9];
    let kv = [0.3, -0.8, 1.1, -0.5];
    let out = prog.eval(&pt, &kv, &[1.7]);
    let mut dot_kv = 0.0;
    for mu in 0..4 {
        assert!((out[1 + mu] - out[5 + mu]).abs() < 1e-14);
        dot_kv += kv[mu] * out[1 + mu];
    }
    assert!((out[9] - dot_kv).abs() < 1e-14);
}
