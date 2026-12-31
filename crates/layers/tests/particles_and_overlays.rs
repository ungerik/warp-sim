//! Physics verification for timelike test particles, null geodesic bundles,
//! and pure-GR overlays in `crates/layers`.

use geodesic::{Limits, Tolerances};
use layers::{
    BoundsCellStatus, GrOverlayField, NullBundleSpec, OverlaySliceGrid, OverlayTier, SlicePlane,
    compute_bounds_slice, compute_slice_overlay, trace_null_bundle, trace_particle_set,
    trace_timelike_particle,
};
use metric::{BubbleShape, FlatSlice, KerrSchildOrientation, Minkowski, Schwarzschild, WarpBubble};
use scene::{ParticleMedium, TestParticleSet};

fn timelike_limits(length_unit: f64) -> Limits {
    Limits {
        tolerances: Tolerances {
            rtol: 1e-12,
            atol: 1e-12,
        },
        r_sky: 500.0,
        capture_delta: 0.01,
        max_steps: 20_000,
        null_tolerance: 1e-6,
        t_end: None,
        length_unit,
        disk: None,
    }
}

#[test]
fn minkowski_timelike_particle_matches_exact_lorentz_time_dilation() {
    let v = [0.6, 0.0, 0.0];
    let duration = 25.0;
    let tr = trace_timelike_particle(
        &Minkowski,
        [0.0, 0.0, 0.0, 0.0],
        v,
        duration,
        &timelike_limits(1.0),
        32,
    )
    .expect("subluminal launch");
    assert_eq!(tr.class, "active");
    let expected_tau = duration * (1.0_f64 - 0.36).sqrt();
    assert!(
        (tr.proper_time - expected_tau).abs() < 1e-12,
        "proper_time={} expected={expected_tau}",
        tr.proper_time
    );
    assert!(tr.deflection_rad < 1e-12);
    assert!(tr.max_norm_drift < 1e-12);
}

#[test]
fn schwarzschild_circular_orbit_holds_radius_and_exact_clock_rate() {
    let bh = Schwarzschild::new(1.0, KerrSchildOrientation::Ingoing);
    let r0 = 10.0_f64;
    // Exact circular orbit angular speed Ω = sqrt(M / r³) is identical in
    // Schwarzschild and Kerr-Schild coordinates because ∂_t and ∂_φ coincide
    // and dr/dt = 0. Therefore v_y = r * Ω = sqrt(M / r) at (x, y, z) = (r, 0, 0),
    // and dτ/dt = sqrt(1 - 3M/r) = sqrt(0.7).
    let v_circ = (1.0 / r0).sqrt();
    let duration = 40.0;
    let tr = trace_timelike_particle(
        &bh,
        [0.0, r0, 0.0, 0.0],
        [0.0, v_circ, 0.0],
        duration,
        &timelike_limits(1.0),
        64,
    )
    .expect("circular orbit launch");
    assert_eq!(tr.class, "active");
    let expected_clock = (1.0 - 3.0 / r0).sqrt();
    assert!(
        (tr.mean_clock_rate - expected_clock).abs() < 1e-10,
        "clock_rate={} expected={expected_clock}",
        tr.mean_clock_rate
    );
    for s in &tr.samples {
        let r = (s.x[1] * s.x[1] + s.x[2] * s.x[2] + s.x[3] * s.x[3]).sqrt();
        assert!(
            (r - r0).abs() < 1e-8,
            "circular orbit drifted: r={r} vs r0={r0}"
        );
    }
}

#[test]
fn shift_lobe_and_lapse_lobe_test_particle_rakes() {
    let shift = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 6.0,
        sigma: 0.5,
        speed: 0.5,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .unwrap();
    let rake = TestParticleSet {
        id: Some("air".into()),
        medium: ParticleMedium::Air,
        origin: [0.0, -14.0, 0.0],
        span: [6.0, 0.0, 0.0],
        velocity: [0.0, 0.3, 0.0],
        count: 7,
        duration: 60.0,
    };
    let set_trace = trace_particle_set(&shift, &rake, 0.0, &timelike_limits(6.0), 48);
    assert_eq!(set_trace.particles.len(), 7);
    assert_eq!(set_trace.rejected_launches, 0);
    assert!(
        set_trace.max_deflection_rad > 1e-3,
        "shift lobe should measurably deflect test particles, got {}",
        set_trace.max_deflection_rad
    );

    let lapse = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 6.0,
        sigma: 0.5,
        speed: 0.0,
        direction: [0.0, 0.0, 1.0],
        lapse: 0.5,
        shape: BubbleShape::Sphere,
    }])
    .unwrap();
    let lapse_trace = trace_particle_set(&lapse, &rake, 0.0, &timelike_limits(6.0), 48);
    assert!(lapse_trace.mean_clock_rate < (1.0_f64 - 0.09).sqrt());
    assert!(lapse_trace.max_deflection_rad > 1e-2);
}

#[test]
fn null_bundle_separates_captured_and_escaping_schwarzschild_rays() {
    let bh = Schwarzschild::new(1.0, KerrSchildOrientation::Outgoing);
    let rays = trace_null_bundle(
        &bh,
        NullBundleSpec {
            t0: 0.0,
            start_y: -25.0,
            z_plane: 0.0,
            max_impact: 12.0,
            count: 11,
            r_sky: 100.0,
            length_unit: 1.0,
            max_samples_per_ray: 64,
        },
    );
    assert_eq!(rays.len(), 11);
    let captured = rays.iter().filter(|r| r.class == "captured").count();
    let sky = rays.iter().filter(|r| r.class == "sky").count();
    assert!(
        captured >= 3,
        "expected central rays captured, got {captured}"
    );
    assert!(sky >= 4, "expected outer rays to reach sky, got {sky}");
}

#[test]
fn gr_overlays_and_bounds_slice_match_schwarzschild_and_shift_lobe() {
    let bh = Schwarzschild::new(1.0, KerrSchildOrientation::Outgoing);
    let grid = OverlaySliceGrid {
        plane: SlicePlane::Xy,
        offset: 0.0,
        time: 0.0,
        half_extent: 12.0,
        width: 17,
        height: 17,
    };

    let clock = compute_slice_overlay(&bh, grid, GrOverlayField::ClockRate);
    assert_eq!(clock.tier, OverlayTier::GeneralRelativity);
    // Corner at (12, 12, 0) has r = 12 * sqrt(2): g_tt = -(1 - 2/r).
    let r_corner = (12.0_f64 * 12.0 + 12.0 * 12.0).sqrt();
    let expected = (1.0 - 2.0 / r_corner).sqrt();
    assert!((clock.values[0] - expected).abs() < 1e-12);
    // Center pixel is inside horizon -> masked invalid.
    assert!(!clock.valid[8 * 17 + 8]);

    let ricci = compute_slice_overlay(&bh, grid, GrOverlayField::RicciScalar);
    assert!(ricci.max.abs() < 1e-10 && ricci.min.abs() < 1e-10);

    let kret = compute_slice_overlay(&bh, grid, GrOverlayField::Kretschmann);
    assert!(kret.max > 0.1);

    let temp = compute_slice_overlay(&bh, grid, GrOverlayField::HorizonTemperature);
    assert!(temp.max > 0.0);

    let bh_bounds = compute_bounds_slice(&bh, 0.0, 12.0, 12, SlicePlane::Xy, 0.0);
    assert!(
        bh_bounds
            .cells
            .iter()
            .any(|c| c.status == BoundsCellStatus::InvalidOrHorizon)
    );

    let lobe = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 6.0,
        sigma: 0.5,
        speed: 0.5,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .unwrap();
    let wec = compute_slice_overlay(&lobe, grid, GrOverlayField::WecMinMargin);
    assert!(
        wec.negative_fraction > 0.05,
        "shift lobe wall should show WEC violations, got {}",
        wec.negative_fraction
    );
    let lobe_bounds = compute_bounds_slice(&lobe, 0.0, 32.0, 8, SlicePlane::Xy, 0.0);
    assert!(lobe_bounds.empty_fraction_3d > 0.2);
    assert_eq!(lobe_bounds.invalid_fraction_3d, 0.0);
}

#[test]
fn schwarzschild_horizon_temperature_and_null_bundle_redshift_match_exact_formulas() {
    use std::f64::consts::TAU;

    let bh = Schwarzschild::new(1.0, KerrSchildOrientation::Outgoing);
    // Single-pixel slice centered at (x=4M, y=0, z=0) by using offset=0 and
    // a 3×3 grid with half_extent=4.0: pixel (row=1, col=2) sits at (4, 0, 0).
    let grid = OverlaySliceGrid {
        plane: SlicePlane::Xy,
        offset: 0.0,
        time: 0.0,
        half_extent: 4.0,
        width: 3,
        height: 3,
    };
    let temp = compute_slice_overlay(&bh, grid, GrOverlayField::HorizonTemperature);
    let measured = temp.values[3 + 2];
    // In Kerr-Schild Schwarzschild (M=1):
    //   α(r) = (1 + 2/r)^(-1/2)      => dα/dr = +(1/r²) (1 + 2/r)^(-3/2)
    //   |β|(r) = (2/r) (1 + 2/r)^(-1/2) => d|β|/dr = -(2/r²) (1 + 1/r) (1 + 2/r)^(-3/2)
    //   |d(α - |β|)/dr| = ((3 + 2/r) / r²) (1 + 2/r)^(-3/2)
    let r = 4.0_f64;
    let factor = (1.0 + 2.0 / r).powf(-1.5);
    let expected = ((3.0 + 2.0 / r) / (r * r)) * factor / TAU;
    assert!(
        (measured - expected).abs() < 1e-12,
        "HorizonTemperature at r=4M: got {measured}, expected {expected}"
    );

    // Null bundle around Schwarzschild must report exact gravitational redshift
    // ν_obs(r_launch) / ν_obs(r) = sqrt((1 - 2M/r) / (1 - 2M/r_launch)) < 1
    // at periapsis rather than a constant conserved 1.0.
    let rays = trace_null_bundle(
        &bh,
        NullBundleSpec {
            t0: 0.0,
            start_y: -25.0,
            z_plane: 0.0,
            max_impact: 6.0,
            count: 5,
            r_sky: 100.0,
            length_unit: 1.0,
            max_samples_per_ray: 64,
        },
    );
    let grazing = rays
        .iter()
        .find(|r| r.class == "sky" && r.min_radius < 7.0)
        .expect("expected a grazing sky ray");
    let min_shift = grazing
        .samples
        .iter()
        .map(|s| s.clock_or_shift)
        .fold(f64::INFINITY, f64::min);
    assert!(
        min_shift < 0.9,
        "grazing ray near Schwarzschild must show gravitational frequency shift < 0.9, got {min_shift}"
    );
    // Check every sample outside the horizon matches the exact static redshift ratio.
    let r0 = (grazing.samples[0].x[1].powi(2)
        + grazing.samples[0].x[2].powi(2)
        + grazing.samples[0].x[3].powi(2))
    .sqrt();
    let lapse0 = (1.0 - 2.0 / r0).sqrt();
    for s in &grazing.samples {
        let rs = (s.x[1].powi(2) + s.x[2].powi(2) + s.x[3].powi(2)).sqrt();
        if rs > 2.1 {
            let expected_shift = (1.0 - 2.0 / rs).sqrt() / lapse0;
            assert!(
                (s.clock_or_shift - expected_shift).abs() < 1e-6,
                "at r={rs}: got {}, expected {expected_shift}",
                s.clock_or_shift
            );
        }
    }
}
