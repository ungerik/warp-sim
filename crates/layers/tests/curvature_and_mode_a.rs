//! Verification of `layers::curvature` and `layers::plausibility` (Mode A)
//! against exact analytic GR identities:
//!
//! - Riemann algebraic symmetries, first Bianchi identity, and 4D Weyl identity
//!   `C² = K − 2 R_{μν} R^{μν} + ⅓ R²`.
//! - Schwarzschild vacuum (`R_{μν} = 0`), Kretschmann `K = 48 M² / r⁶`, static
//!   tidal eigenvalues `(−2M/r³, +M/r³, +M/r³)`, and ADM mass `E_ADM = M`.
//! - Kerr (`χ ∈ {0.5, 0.9, 0.998}`, both Kerr-Schild orientations) vacuum
//!   `R_{μν} = 0`, exact Kretschmann invariant
//!   `48 M² (r² − a² cos²θ)[(r² + a² cos²θ)² − 16 r² a² cos²θ] / (r² + a² cos²θ)⁶`,
//!   and ADM mass `E_ADM = M`.
//! - Flat-slice Alcubierre bubble exact Eq. (19) Eulerian energy density
//!   `ρ_E = −(v² / 32π) ((x² + y²) / r²) (f'(r))²`, Gauss-Codazzi Hamiltonian
//!   constraint `ρ_E = (K² − K_{ij} K^{ij}) / (16π)`, Santiago-Schuster-Visser
//!   vorticity identity `∫ ρ_E d³x = −(1/32π) ∫ |∇ × β|² d³x`
//!   ([arXiv:2105.03079](https://arxiv.org/abs/2105.03079)), and Barzegar et al.
//!   `E_ADM = 0` DEC-violation theorem ([arXiv:2602.16495](https://arxiv.org/abs/2602.16495)).
//! - Mode A horizon/Hawking readout, chronology checks, semiclassical
//!   reliability gauge, and Casimir source-gap meter.

use std::f64::consts::PI;

use layers::{
    CurvaturePoint, PhysicalScale, PlausibilityMode, ReliabilityStatus, SliceGrid, TrustTag,
    boundary_adm_energy, casimir_energy_density_j_m3, evaluate_mode_a,
    everett_ctc_acceleration_threshold, shoshany_snodgrass_boost_threshold,
};
use metric::{
    BubbleShape, FlatSlice, Kerr, KerrSchildOrientation, MetricDerivatives, MetricProvider,
    Minkowski, Schwarzschild, WarpBubble, kerr_radius,
};

fn assert_riemann_symmetries(cp: &CurvaturePoint, tol: f64, label: &str) {
    let r = &cp.riemann_down;
    let scale = r
        .iter()
        .flatten()
        .flatten()
        .flatten()
        .fold(1.0_f64, |m, v| m.max(v.abs()));
    let bound = tol * scale;
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    assert!(
                        (r[a][b][c][d] + r[b][a][c][d]).abs() <= bound,
                        "{label}: antisymmetry(ab) failed at ({a},{b},{c},{d})"
                    );
                    assert!(
                        (r[a][b][c][d] + r[a][b][d][c]).abs() <= bound,
                        "{label}: antisymmetry(cd) failed at ({a},{b},{c},{d})"
                    );
                    assert!(
                        (r[a][b][c][d] - r[c][d][a][b]).abs() <= bound,
                        "{label}: pair symmetry failed at ({a},{b},{c},{d})"
                    );
                    let bianchi = r[a][b][c][d] + r[a][c][d][b] + r[a][d][b][c];
                    assert!(
                        bianchi.abs() <= bound,
                        "{label}: first Bianchi failed ({bianchi:e}) at ({a},{b},{c},{d})"
                    );
                }
            }
        }
    }
    // 4D identity: C² = K − 2 R_{μν} R^{μν} + ⅓ R²
    let weyl_expected =
        cp.kretschmann - 2.0 * cp.ricci_squared + (cp.ricci_scalar * cp.ricci_scalar) / 3.0;
    let inv_scale = cp.kretschmann.abs().max(cp.weyl_squared().abs()).max(1.0);
    assert!(
        (cp.weyl_squared() - weyl_expected).abs() <= tol * inv_scale,
        "{label}: Weyl identity C²={} vs K - 2Ric² + R²/3 = {}",
        cp.weyl_squared(),
        weyl_expected
    );
}

#[test]
fn minkowski_is_identically_flat_and_passes_mode_a() {
    let cp = CurvaturePoint::evaluate(&Minkowski, &[1.2, -3.4, 5.6, -7.8]);
    assert_eq!(cp.kretschmann, 0.0);
    assert_eq!(cp.ricci_scalar, 0.0);
    assert_eq!(cp.weyl_squared(), 0.0);
    assert_eq!(cp.min_curvature_radius(), f64::INFINITY);
    let ec = cp.energy_conditions().expect("spacelike slice");
    assert!(!ec.wec_violated && !ec.nec_violated && !ec.sec_violated && !ec.dec_violated);
    assert!(!ec.spacelike_energy_flux);

    let report = evaluate_mode_a(
        &Minkowski,
        SliceGrid::cube(0.0, 5.0, 4),
        PhysicalScale::METRES,
        10e-9,
    );
    assert_eq!(report.mode, PlausibilityMode::ModeAUnknownClassical);
    assert_eq!(report.exotic_budget.wec_violating_cells, 0);
    assert_eq!(report.adm_identities.adm_energy_geom, 0.0);
    assert!(!report.adm_identities.zero_adm_forces_dec_violation);
    assert!(!report.horizon.horizon_present);
    assert!(report.chronology.stable_causality_on_slice);
    assert!(!report.chronology.ctc_capable_by_composition);
    assert_eq!(report.reliability.status, ReliabilityStatus::Reliable);
}

#[test]
fn schwarzschild_vacuum_kretschmann_tidal_and_adm_mass() {
    let mass = 1.7;
    for orientation in [
        KerrSchildOrientation::Ingoing,
        KerrSchildOrientation::Outgoing,
    ] {
        let bh = Schwarzschild::new(mass, orientation);
        let pts = [
            [0.0, 5.0, 0.0, 0.0],
            [2.0, -3.2, 4.1, 2.7],
            [-1.5, 1.8, -1.9, 1.4], // inside r_h = 3.4 M: regular in Kerr-Schild!
        ];
        for x in pts {
            let cp = CurvaturePoint::evaluate(&bh, &x);
            assert_riemann_symmetries(&cp, 1e-11, "Schwarzschild");

            // Exact Kretschmann K = 48 M² / r⁶
            let r = (x[1] * x[1] + x[2] * x[2] + x[3] * x[3]).sqrt();
            let k_exact = 48.0 * mass * mass / r.powi(6);
            let k_rel = (cp.kretschmann - k_exact).abs() / k_exact;
            assert!(
                k_rel < 1e-12,
                "Schwarzschild ({orientation:?}) at r={r}: K={} vs {k_exact} (rel {k_rel:e})",
                cp.kretschmann
            );

            // Vacuum: Ricci, Einstein, and stress-energy vanish.
            let max_ricci = cp
                .ricci
                .iter()
                .flatten()
                .fold(0.0_f64, |m, v| m.max(v.abs()));
            assert!(
                max_ricci < 1e-12 * k_exact.sqrt(),
                "Schwarzschild vacuum Ricci {max_ricci:e}"
            );

            // Vacuum energy conditions must not trip on floating-point noise.
            let ec = cp
                .energy_conditions()
                .expect("KS slice is spacelike everywhere");
            assert!(
                !ec.wec_violated,
                "Schwarzschild false WEC violation: {ec:?}"
            );
            assert!(
                !ec.nec_violated,
                "Schwarzschild false NEC violation: {ec:?}"
            );
            assert!(
                !ec.sec_violated,
                "Schwarzschild false SEC violation: {ec:?}"
            );
            assert!(
                !ec.dec_violated,
                "Schwarzschild false DEC violation: {ec:?}"
            );
            assert!(!ec.spacelike_energy_flux);

            // Static observer tidal eigenvalues outside the horizon: (−2M/r³, +M/r³, +M/r³).
            if r > 2.0 * mass {
                let u_static = bh.stationarity_frame(&x).expect("outside horizon");
                let tidal = cp
                    .tidal_tensor(&u_static)
                    .expect("timelike static observer");
                let expected = [-2.0 * mass / r.powi(3), mass / r.powi(3), mass / r.powi(3)];
                for i in 0..3 {
                    let err = (tidal.eigenvalues[i] - expected[i]).abs() / expected[0].abs();
                    assert!(
                        err < 1e-12,
                        "Schwarzschild tidal eig[{i}] = {} vs {} (rel {err:e})",
                        tidal.eigenvalues[i],
                        expected[i]
                    );
                }
                assert!(tidal.trace.abs() < 1e-12 * expected[0].abs());
            }
        }

        // ADM boundary integral on a box of half-extent 80M recovers M accurately.
        let adm_e = boundary_adm_energy(&bh, &SliceGrid::cube(0.0, 80.0 * mass, 16));
        let rel_adm = (adm_e - mass).abs() / mass;
        assert!(
            rel_adm < 1e-3,
            "Schwarzschild ADM mass {adm_e} vs {mass} (rel {rel_adm:e})"
        );
    }
}

#[test]
fn kerr_vacuum_exact_kretschmann_and_adm_mass() {
    let mass = 1.5;
    for chi in [0.5, 0.9, 0.998] {
        let a = chi * mass;
        for orientation in [
            KerrSchildOrientation::Ingoing,
            KerrSchildOrientation::Outgoing,
        ] {
            let kerr = Kerr::new(mass, a, orientation);
            let pts = [
                [0.0, 6.0, 0.0, 0.0],   // equatorial
                [1.0, 3.5, -2.8, 4.2],  // general 3D
                [-2.0, 1.5, 2.1, -3.7], // negative z
                [0.0, 1.9, 0.7, 0.6],   // inside ergosphere / near horizon
            ];
            for x in pts {
                let cp = CurvaturePoint::evaluate(&kerr, &x);
                assert_riemann_symmetries(&cp, 1e-10, &format!("Kerr chi={chi}"));

                let r = kerr_radius(&x, a);
                let cos_t = x[3] / r;
                let a2c2 = a * a * cos_t * cos_t;
                let r2 = r * r;
                let sigma = r2 + a2c2;
                // Exact Kerr Kretschmann invariant (Henry 2000, ApJ 535, 350;
                // doi:10.1086/308819):
                // K = 48 M² (r² − a² cos²θ) [(r² + a² cos²θ)² − 16 r² a² cos²θ] / (r² + a² cos²θ)⁶
                let k_exact = 48.0 * mass * mass * (r2 - a2c2) * (sigma * sigma - 16.0 * r2 * a2c2)
                    / sigma.powi(6);
                let k_scale = (48.0 * mass * mass / sigma.powi(3)).max(k_exact.abs());
                let k_rel = (cp.kretschmann - k_exact).abs() / k_scale;
                assert!(
                    k_rel < 1e-11,
                    "Kerr (chi={chi}, {orientation:?}) at {x:?}: K={} vs {k_exact} (rel {k_rel:e})",
                    cp.kretschmann
                );

                // Vacuum Ricci flatness: R_{μν} = 0.
                let max_ricci = cp
                    .ricci
                    .iter()
                    .flatten()
                    .fold(0.0_f64, |m, v| m.max(v.abs()));
                assert!(
                    max_ricci < 1e-11 * k_scale.sqrt(),
                    "Kerr (chi={chi}, {orientation:?}) vacuum Ricci {max_ricci:e}"
                );

                let ec = cp.energy_conditions().expect("Kerr KS slice is spacelike");
                assert!(!ec.wec_violated, "Kerr false WEC violation: {ec:?}");
                assert!(!ec.nec_violated, "Kerr false NEC violation: {ec:?}");
                assert!(!ec.sec_violated, "Kerr false SEC violation: {ec:?}");
                assert!(!ec.dec_violated, "Kerr false DEC violation: {ec:?}");
            }
        }

        // ADM energy on a large box recovers M regardless of spin.
        let kerr = Kerr::new(mass, a, KerrSchildOrientation::Outgoing);
        let adm_e = boundary_adm_energy(&kerr, &SliceGrid::cube(0.0, 100.0 * mass, 16));
        let rel_adm = (adm_e - mass).abs() / mass;
        assert!(
            rel_adm < 1e-3,
            "Kerr (chi={chi}) ADM mass {adm_e} vs {mass} (rel {rel_adm:e})"
        );
    }
}

#[test]
fn alcubierre_flat_slice_matches_eq19_gauss_codazzi_and_bubble_centre() {
    let radius = 10.0;
    let sigma = 1.0;
    let speed = 1.5;
    let bubble = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius,
        sigma,
        speed,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .expect("valid bubble");

    // Verify exact bubble centre r = 0 produces finite, NaN-free jet2 and curvature.
    let centre_cp = CurvaturePoint::evaluate(&bubble, &[0.0, 0.0, 0.0, 0.0]);
    assert!(centre_cp.kretschmann.is_finite());
    assert!(centre_cp.ricci_scalar.is_finite());
    assert_riemann_symmetries(&centre_cp, 1e-11, "FlatSlice centre");

    // Across the wall, check Alcubierre Eq. (19) and Gauss-Codazzi constraint:
    //   ρ_E = −(v² / 32π) ((x² + y²) / r²) (df/dr)² = (K² − K_{ij} K^{ij}) / (16π)
    let pts = [
        [0.0, 10.0, 0.0, 0.0], // equator of wall (peak negative density)
        [0.0, 6.0, 8.0, 0.0],  // rotated equator
        [0.0, 5.0, 4.0, 7.6],  // off-equator wall
        [0.0, 0.0, 0.0, 10.0], // nose on symmetry axis (ρ_E = 0!)
        [0.0, 9.2, 1.5, -3.5], // inner wall shoulder
    ];
    for x in pts {
        let cp = CurvaturePoint::evaluate(&bubble, &x);
        assert_riemann_symmetries(&cp, 1e-11, "Alcubierre wall");
        let adm = cp.adm.expect("flat slice is spacelike");
        let ec = cp.energy_conditions().expect("tetrad");

        // Exact Gauss-Codazzi Hamiltonian constraint on flat slice (^(3)R = 0):
        //   ρ_E = (K² − K_{ij} K^{ij}) / (16π).
        let rho_gc = (adm.trace_k * adm.trace_k - adm.k_squared) / (16.0 * PI);
        let scale = rho_gc.abs().max(1e-6);
        assert!(
            (ec.eulerian_density - rho_gc).abs() <= 1e-12 * scale,
            "Gauss-Codazzi mismatch at {x:?}: {} vs {rho_gc}",
            ec.eulerian_density
        );

        // Exact Alcubierre Eq. (19) from the shift gradient dg[a][0][3] = -∂_a β_z:
        let jet = bubble.metric_jet2(&x);
        let r = (x[1] * x[1] + x[2] * x[2] + x[3] * x[3]).sqrt();
        // Radial derivative ∂_r (v f) = (x·∇ β_z) / r
        let dbz_dr =
            -(x[1] * jet.dg[1][0][3] + x[2] * jet.dg[2][0][3] + x[3] * jet.dg[3][0][3]) / r;
        let sin2_theta = (x[1] * x[1] + x[2] * x[2]) / (r * r);
        let rho_eq19 = -(sin2_theta * dbz_dr * dbz_dr) / (32.0 * PI);
        assert!(
            (ec.eulerian_density - rho_eq19).abs() <= 1e-12 * scale,
            "Alcubierre Eq. 19 mismatch at {x:?}: {} vs {rho_eq19}",
            ec.eulerian_density
        );
    }

    // On the equator of the wall, all four energy conditions must be violated.
    let eq_cp = CurvaturePoint::evaluate(&bubble, &[0.0, 10.0, 0.0, 0.0]);
    let eq_ec = eq_cp.energy_conditions().expect("equator");
    assert!(eq_ec.eulerian_density < -1e-3);
    assert!(eq_ec.wec_violated);
    assert!(eq_ec.nec_violated);
    assert!(eq_ec.sec_violated);
    assert!(eq_ec.dec_violated);
}

#[test]
fn heart_bubble_has_valid_tier2_curvature_and_symmetries() {
    let heart = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 14.0,
        sigma: 0.7,
        speed: 0.6,
        direction: [0.0, 0.0, -1.0],
        lapse: 0.5,
        shape: BubbleShape::Heart,
    }])
    .expect("valid heart");
    for x in [
        [0.0, 12.0, 2.0, -3.0],
        [0.0, 1.0, -1.0, 4.0],
        [0.0, 0.0, 5.0, -8.0],
    ] {
        let cp = CurvaturePoint::evaluate(&heart, &x);
        assert_riemann_symmetries(&cp, 1e-10, "Heart bubble");
        assert!(cp.kretschmann.is_finite());
        assert!(cp.adm.is_some());
    }
}

#[test]
fn mode_a_subluminal_vs_superluminal_bubble_and_ssv_identity() {
    // Subluminal bubble (v = 0.5 c, R = 10 m, wall 1 m)
    let sub = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 10.0,
        sigma: 1.0,
        speed: 0.5,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .expect("valid subluminal bubble");
    let grid = SliceGrid::cube(0.0, 15.0, 18);
    let rep_sub = evaluate_mode_a(&sub, grid, PhysicalScale::METRES, 10e-9);

    assert_eq!(rep_sub.mode, PlausibilityMode::ModeAUnknownClassical);
    assert_eq!(rep_sub.exotic_budget.trust, TrustTag::Hard);
    assert_eq!(rep_sub.adm_identities.trust, TrustTag::Hard);
    assert_eq!(rep_sub.horizon.horizon_trust, TrustTag::Hard);
    assert_eq!(rep_sub.horizon.hawking_trust, TrustTag::Estimate);
    assert_eq!(rep_sub.reliability.trust, TrustTag::Estimate);

    // Barzegar-Buchert-Vigneron Theorem IV.19 / IV.20: E_ADM = 0 on flat slice,
    // forcing DEC violation somewhere.
    assert!(rep_sub.adm_identities.spatially_flat_slice);
    assert!(rep_sub.adm_identities.unit_lapse_slice);
    assert_eq!(rep_sub.adm_identities.adm_energy_geom, 0.0);
    assert!(rep_sub.adm_identities.zero_adm_forces_dec_violation);
    assert!(rep_sub.exotic_budget.dec_violating_cells > 0);
    assert!(rep_sub.exotic_budget.nec_violating_cells > 0);
    assert!(rep_sub.exotic_budget.negative_energy_geom < 0.0);

    // Santiago-Schuster-Visser vorticity identity:
    //   ∫ ρ_E d³x == −(1 / 32π) ∫ |∇ × β|² d³x
    // For a 1D-flow Alcubierre bubble, the integrand agrees pointwise everywhere!
    let ssv_rel = (rep_sub.exotic_budget.net_energy_geom
        - rep_sub.adm_identities.ssv_vorticity_energy_geom)
        .abs()
        / rep_sub.adm_identities.ssv_vorticity_energy_geom.abs();
    assert!(
        ssv_rel < 1e-11,
        "SSV vorticity identity mismatch: net={} vs vorticity={} (rel {ssv_rel:e})",
        rep_sub.exotic_budget.net_energy_geom,
        rep_sub.adm_identities.ssv_vorticity_energy_geom
    );

    // Subluminal: NO flow horizon, NO Hawking flux, NOT CTC-capable, reliable.
    assert!(!rep_sub.horizon.horizon_present);
    assert!(!rep_sub.horizon.uncontrollable_from_inside);
    assert!(rep_sub.horizon.hawking_temperature_k.is_none());
    assert!(rep_sub.chronology.stable_causality_on_slice);
    assert!(!rep_sub.chronology.ctc_capable_by_composition);
    assert_eq!(rep_sub.reliability.status, ReliabilityStatus::Reliable);

    // Superluminal bubble (v = 2.0 c, R = 10 m, wall 1 m)
    let sup = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 10.0,
        sigma: 1.0,
        speed: 2.0,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .expect("valid superluminal bubble");
    let rep_sup = evaluate_mode_a(&sup, grid, PhysicalScale::METRES, 10e-9);

    assert!(rep_sup.horizon.horizon_present);
    assert!(rep_sup.horizon.uncontrollable_from_inside);
    assert!(rep_sup.horizon.max_shift_over_lapse > 1.9);
    let t_h = rep_sup
        .horizon
        .hawking_temperature_k
        .expect("Hawking temperature estimated at superluminal wall");
    let t_inst = rep_sup
        .horizon
        .instability_timescale_s
        .expect("instability timescale estimated");
    // Finazzi-Liberati-Barceló (arXiv:0904.0141): for a ~1 m wall, T_H ~ O(0.1–10 mK),
    // instability timescale t_inst ~ O(0.5–10 ns).
    assert!(
        t_h > 1e-5 && t_h < 1e-1,
        "unexpected 1 m wall T_H = {t_h:e} K"
    );
    assert!(
        t_inst > 1e-11 && t_inst < 1e-7,
        "unexpected 1 m wall t_inst = {t_inst:e} s"
    );
    assert!(rep_sup.chronology.stable_causality_on_slice);
    assert!(rep_sup.chronology.ctc_capable_by_composition);
    assert!(rep_sup.exotic_budget.requires_superluminal_energy_flux);

    // Casimir 10 nm gap meter: ρ_C(10 nm) ≈ −4.33 × 10⁴ J/m³; 1 m v=2c wall
    // exceeds it by ~37–39 orders of magnitude.
    let rho_c = casimir_energy_density_j_m3(10e-9);
    assert!(
        (rho_c - (-4.33e4)).abs() / 4.33e4 < 0.02,
        "Casimir 10 nm density {rho_c:e}"
    );
    let gap = rep_sup
        .source_gap
        .log10_gap_to_casimir
        .expect("positive gap");
    assert!(
        gap > 35.0 && gap < 42.0,
        "unexpected Casimir log10 gap {gap}"
    );
}

#[test]
fn reliability_gauge_flags_planck_scale_necks_as_no_prediction() {
    // Same dimensionless bubble geometry scaled to L = 1e-34 m (~6 Planck lengths),
    // mimicking a Van Den Broeck Planck-scale neck (arXiv:gr-qc/9905084).
    let bubble = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 10.0,
        sigma: 1.0,
        speed: 1.0,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .expect("valid bubble");
    let scale_planck = PhysicalScale {
        length_unit_m: 1e-34,
    };
    let report = evaluate_mode_a(&bubble, SliceGrid::cube(0.0, 12.0, 10), scale_planck, 10e-9);
    assert!(
        matches!(
            report.reliability.status,
            ReliabilityStatus::NoPrediction { .. }
        ),
        "expected NoPrediction at Planck scale, got {:?}",
        report.reliability
    );
}

#[test]
fn chronology_composition_thresholds_match_published_formulas() {
    // Everett 1996: a_min = 4 / (β² D)
    let a_min = everett_ctc_acceleration_threshold(0.5, 100.0).unwrap();
    assert!((a_min - 0.16).abs() < 1e-12);
    assert!(everett_ctc_acceleration_threshold(1.0, 100.0).is_none());

    // Shoshany-Snodgrass 2023: u_min = (v1 + v2) / (1 + v1 v2)
    let u_min = shoshany_snodgrass_boost_threshold(2.0, 2.0).unwrap();
    assert!((u_min - 0.8).abs() < 1e-12);
}

#[test]
fn observer_sampling_catches_wec_violation_when_eulerian_density_is_nonnegative() {
    // 1. Pure lapse bubble (v = 0, α₀ = 0.5) on a flat slice: by the
    //    Gauss-Codazzi Hamiltonian constraint (^(3)R = 0, K_ij = 0), Eulerian
    //    energy density vanishes identically (ρ_E = 0 everywhere), yet nonzero
    //    anisotropic pressures violate WEC/NEC/SEC/DEC for boosted/null observers.
    let lapse_only = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 10.0,
        sigma: 1.0,
        speed: 0.0,
        direction: [0.0, 0.0, 1.0],
        lapse: 0.5,
        shape: BubbleShape::Sphere,
    }])
    .expect("valid lapse bubble");

    // At the outer shoulder r = R + 0.5, α'' < 0 makes tangential pressure
    // negative while ρ_E == 0 identically, violating WEC, NEC, and DEC.
    let cp_lapse = CurvaturePoint::evaluate(&lapse_only, &[0.0, 10.5, 0.0, 0.0]);
    let ec_lapse = cp_lapse.energy_conditions().expect("spacelike");
    assert!(
        ec_lapse.eulerian_density.abs() < 1e-12,
        "pure lapse flat slice must have ρ_E == 0, got {}",
        ec_lapse.eulerian_density
    );
    assert!(ec_lapse.wec_violated && ec_lapse.nec_violated && ec_lapse.dec_violated);

    // 2. Two overlapping bubbles with perpendicular flows: where both walls
    //    compress along orthogonal axes, K² − K_ij K^ij > 0 gives strictly
    //    positive Eulerian density ρ_E > 0, yet boosted/null observers still
    //    violate WEC/NEC (Santiago-Schuster-Visser arXiv:2105.03079: Eulerian
    //    positivity is not WEC).
    let pair = FlatSlice::new(&[
        WarpBubble {
            centre: [-5.0, 0.0, 0.0],
            radius: 10.0,
            sigma: 1.0,
            speed: 0.6,
            direction: [1.0, 0.0, 0.0],
            lapse: 1.0,
            shape: BubbleShape::Sphere,
        },
        WarpBubble {
            centre: [0.0, 0.0, -5.0],
            radius: 10.0,
            sigma: 1.0,
            speed: 0.6,
            direction: [0.0, 0.0, 1.0],
            lapse: 1.0,
            shape: BubbleShape::Sphere,
        },
    ])
    .expect("valid bubble pair");

    let mut saw_positive_eulerian_with_wec_violation = false;
    for ix in -8..=8 {
        for iz in -8..=8 {
            let x = [0.0, ix as f64, 0.0, iz as f64];
            let cp = CurvaturePoint::evaluate(&pair, &x);
            let ec = cp.energy_conditions().expect("spacelike");
            assert!(ec.wec_min <= ec.eulerian_density + 1e-12);
            if ec.eulerian_density > 1e-4 && ec.wec_violated {
                saw_positive_eulerian_with_wec_violation = true;
            }
        }
    }
    assert!(
        saw_positive_eulerian_with_wec_violation,
        "expected an overlap point with ρ_E > 0 where boosted/null observers violate WEC"
    );
}
