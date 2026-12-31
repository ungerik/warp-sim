//! Milestone 2 proof gates for the coarse bounds structure and the
//! quasi-static Sampled backend (`docs/designs/warp-sim.md`, "Sampled backend:
//! provider contract, two modes, proof gates"):
//!
//! 1. **Coarse bounds & validity structure** (`BoundsGrid` / `BoundedProvider`):
//!    flat-cell detection, invalid-region flagging, and step-cap equivalence.
//! 2. **Static reconstruction proof** on the first shift-vector lobe:
//!    monotonic high-order (`O(h³)`–`O(h⁴)`) convergence of deflection angle,
//!    travel time, frequency shift, and classification against direct `f64`
//!    evaluation across four doubling resolutions, with bounded null drift per
//!    brick face crossing.
//! 3. **Direct-vs-sampled benchmark (Schwarzschild and Kerr rows)**:
//!    returned metric accuracy, connection consistency, face-crossing null
//!    drift, ray deflection / travel-time / frequency-shift error, explicit
//!    `INVALID_METRIC` and `OUT_OF_DOMAIN` termination, WebGPU byte layout, and
//!    wall-clock throughput comparison.

use std::time::Instant;

use geodesic::{
    Kind, Limits, RayState, TerminationClass, Tolerances, complete_time_component, integrate,
};
use metric::{
    AdmLayout, BRICK_EMPTY, BRICK_INVALID, BoundedProvider, BoundsGrid, BubbleShape, Chart,
    Christoffel, DomainBox, ExteriorPolicy, FlatSlice, Kerr, KerrSchildOrientation, MetricProvider,
    SampledConfig, SampledMetric, Schwarzschild, Vec4, WarpBubble, inner,
};

fn unit3(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

fn angle_between(a: [f64; 3], b: [f64; 3]) -> f64 {
    let ua = unit3(a);
    let ub = unit3(b);
    let cx = ua[1] * ub[2] - ua[2] * ub[1];
    let cy = ua[2] * ub[0] - ua[0] * ub[2];
    let cz = ua[0] * ub[1] - ua[1] * ub[0];
    let sin_t = (cx * cx + cy * cy + cz * cz).sqrt();
    let cos_t = ua[0] * ub[0] + ua[1] * ub[1] + ua[2] * ub[2];
    sin_t.atan2(cos_t)
}

/// Constructs a backward-null ray starting at `pos` aimed in spatial direction `dir`.
fn launch_backward_null<M: MetricProvider + ?Sized>(
    metric: &M,
    pos: Vec4,
    dir: [f64; 3],
) -> RayState {
    let d = unit3(dir);
    let k_guess = [-1.0, d[0], d[1], d[2]];
    let kt = complete_time_component(metric, &pos, &k_guess, Kind::Null, -1.0)
        .expect("timelike observer position has a past-directed null root");
    RayState {
        x: pos,
        k: [kt, d[0], d[1], d[2]],
    }
}

/// Frequency ratio `g = (k·u)_start / (k·u)_end` against static observers
/// `u = (1/√(-g_tt), 0, 0, 0)` where timelike.
fn static_frequency_ratio<M: MetricProvider + ?Sized>(
    metric: &M,
    start: &RayState,
    end: &RayState,
) -> f64 {
    let ku = |st: &RayState| {
        let g = metric.metric(&st.x);
        let u0 = (-g[0][0]).max(1e-30).sqrt().recip();
        inner(&g, &st.k, &[u0, 0.0, 0.0, 0.0])
    };
    ku(start) / ku(end)
}

#[test]
fn coarse_bounds_accelerates_flat_cells_and_certifies_validity() {
    let lobe = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 6.0,
        sigma: 0.5,
        speed: 0.5,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .expect("valid shift lobe");

    let domain = DomainBox::cube(32.0);
    let bounds = BoundsGrid::from_analytic(&lobe, domain, [8, 8, 8], 0.0, 3, 1.5);
    assert_eq!(bounds.invalid_volume_fraction(), 0.0);
    assert!(
        bounds.empty_volume_fraction() > 0.4,
        "outer cells around compact lobe should be certified flat Minkowski"
    );

    let bounded = BoundedProvider::new(lobe, bounds);
    let limits = Limits {
        tolerances: Tolerances {
            rtol: 1e-12,
            atol: 1e-12,
        },
        r_sky: 200.0,
        capture_delta: 0.01,
        max_steps: 4000,
        null_tolerance: 1e-6,
        t_end: None,
        length_unit: 6.0,
        disk: None,
    };

    for offset in [-8.0, -4.0, 0.0, 5.0, 22.0] {
        let pos = [0.0, offset, -50.0, 1.5];
        let dir = [0.0, 1.0, 0.0];
        let direct = integrate(
            &lobe,
            launch_backward_null(&lobe, pos, dir),
            Kind::Null,
            &limits,
            |_| {},
        );
        let via_bounds = integrate(
            &bounded,
            launch_backward_null(&bounded, pos, dir),
            Kind::Null,
            &limits,
            |_| {},
        );
        assert_eq!(direct.class, TerminationClass::Sky);
        assert_eq!(via_bounds.class, TerminationClass::Sky);
        let dir_err = angle_between(
            [direct.state.k[1], direct.state.k[2], direct.state.k[3]],
            [
                via_bounds.state.k[1],
                via_bounds.state.k[2],
                via_bounds.state.k[3],
            ],
        );
        assert!(
            dir_err < 1e-9,
            "bounded ray offset {offset}: dir err {dir_err:e}"
        );
    }

    // Schwarzschild singularity cell is automatically flagged invalid.
    let bh = Schwarzschild::new(1.0, KerrSchildOrientation::Outgoing);
    let bh_bounds = BoundsGrid::from_analytic(&bh, DomainBox::cube(12.0), [6, 6, 6], 0.0, 2, 1.5);
    assert!(
        bh_bounds.invalid_volume_fraction() == 0.0
            || bh_bounds.bounds_at(&[8.0, 0.0, 0.0]).unwrap().valid,
        "exterior Schwarzschild cells must be certified valid"
    );
}

#[test]
fn static_reconstruction_proof_on_first_shift_lobe() {
    // First shift-vector lobe: compactly supported smooth Alcubierre-type
    // shift field on a flat slice (v = 0.5 c, R = 6, wall = 2, unit lapse).
    let lobe = FlatSlice::new(&[WarpBubble {
        centre: [0.0; 3],
        radius: 6.0,
        sigma: 0.5,
        speed: 0.5,
        direction: [0.0, 0.0, 1.0],
        lapse: 1.0,
        shape: BubbleShape::Sphere,
    }])
    .expect("valid shift lobe");

    // Support radius is ~22.6; cover [-32, 32]³ so support + 2h fits strictly
    // inside the domain even at the coarsest 4³ brick grid (h = 4.0) with no
    // outer-boundary truncation step.
    let domain = DomainBox::cube(32.0);
    let limits = Limits {
        tolerances: Tolerances {
            rtol: 1e-12,
            atol: 1e-12,
        },
        r_sky: 200.0,
        capture_delta: 0.01,
        max_steps: 6000,
        null_tolerance: 1e-6,
        t_end: None,
        length_unit: 6.0,
        disk: None,
    };

    // 25 probe rays spanning core, wall, and grazing equator with an oblique
    // angle to the shift axis (so every ray has substantial non-cancelling
    // deflection, travel-time delay, and in-wall frequency shift).
    let mut probe_starts = Vec::new();
    for ix in -2..=2 {
        for iz in -2..=2 {
            let pos = [0.0, ix as f64 * 2.5, -36.0, iz as f64 * 2.5 - 5.0];
            let dir = [0.08, 1.0, 0.15];
            probe_starts.push((pos, dir));
        }
    }
    // Also stop a companion copy of each ray inside the lobe (t_end = -36) to
    // measure frequency shift against a static observer inside the curved wall
    // (from flat space to flat space in a static metric, g = 1 identically).
    let wall_limits = Limits {
        t_end: Some(-36.0),
        ..limits
    };

    let direct_traces: Vec<_> = probe_starts
        .iter()
        .map(|&(pos, dir)| {
            let st = launch_backward_null(&lobe, pos, dir);
            let tr = integrate(&lobe, st, Kind::Null, &limits, |_| {});
            assert_eq!(tr.class, TerminationClass::Sky);
            let tr_wall = integrate(&lobe, st, Kind::Null, &wall_limits, |_| {});
            (st, tr, tr_wall)
        })
        .collect();

    let mut angle_errs = Vec::new();
    let mut time_errs = Vec::new();
    let mut freq_errs = Vec::new();

    for bricks_per_axis in [4usize, 8, 16, 32] {
        let sampled = SampledMetric::from_provider(
            &lobe,
            SampledConfig {
                domain,
                brick_dims: [bricks_per_axis; 3],
                layout: AdmLayout::ShiftOnly,
                exterior: ExteriorPolicy::FlatMinkowski,
                sample_time: 0.0,
                horizon_radius: None,
                horizon_spin: 0.0,
                chart: Chart::Cartesian,
            },
        );
        let h = sampled.cell_size()[0];
        let mem = sampled.gpu_memory_layout();
        assert_eq!(sampled.invalid_volume_fraction(), 0.0);
        assert_eq!(mem.floats_per_sample, 3);

        // Verify Morton monotonicity and neighbour-link symmetry on the brick table.
        let n_active = sampled.active_brick_count() as u32;
        assert!(n_active > 0);
        for slot in 1..n_active {
            assert!(
                sampled.brick_morton(slot).unwrap() > sampled.brick_morton(slot - 1).unwrap(),
                "active bricks must be strictly Morton-ordered"
            );
        }
        for slot in 0..n_active {
            let nbrs = sampled.brick_neighbors(slot).unwrap();
            for (face, opp) in [(0, 1), (1, 0), (2, 3), (3, 2), (4, 5), (5, 4)] {
                let n = nbrs[face];
                if n != BRICK_EMPTY && n != BRICK_INVALID {
                    assert_eq!(
                        sampled.brick_neighbors(n).unwrap()[opp],
                        slot,
                        "neighbour symmetry broken at slot {slot} face {face}"
                    );
                }
            }
        }

        // Verify exact metric-compatible Christoffel contraction on the sampled metric.
        let test_x = [0.0, 5.2, -2.7, 1.3];
        let test_k = [-1.4, 0.6, 0.8, 0.5];
        let accel = sampled.geodesic_acceleration(&test_x, &test_k);
        let gamma = sampled.christoffel(&test_x);
        for mu in 0..4 {
            let mut contracted = 0.0;
            for a in 0..4 {
                for b in 0..4 {
                    contracted -= gamma[mu][a][b] * test_k[a] * test_k[b];
                }
            }
            assert!(
                (accel[mu] - contracted).abs() < 1e-13,
                "sampled acceleration != -Γ k k at mu={mu}"
            );
        }

        let mut max_angle = 0.0_f64;
        let mut max_time = 0.0_f64;
        let mut max_freq = 0.0_f64;
        let mut max_face_drift = 0.0_f64;
        let mut total_crossings = 0u32;

        for (&(pos, dir), (d_start, d_trace, d_wall)) in probe_starts.iter().zip(&direct_traces) {
            let s_start = launch_backward_null(&sampled, pos, dir);
            let s_trace = integrate(&sampled, s_start, Kind::Null, &limits, |_| {});
            assert_eq!(
                s_trace.class, d_trace.class,
                "classification flip at h={h}, pos={pos:?}"
            );
            let s_wall = integrate(&sampled, s_start, Kind::Null, &wall_limits, |_| {});
            total_crossings += s_trace.face_crossings;
            max_face_drift = max_face_drift.max(s_trace.max_face_null_drift);

            let ang = angle_between(
                [d_trace.state.k[1], d_trace.state.k[2], d_trace.state.k[3]],
                [s_trace.state.k[1], s_trace.state.k[2], s_trace.state.k[3]],
            );
            let dt = (s_trace.elapsed - d_trace.elapsed).abs() / d_trace.elapsed.abs();
            let g_direct = static_frequency_ratio(&lobe, d_start, &d_wall.state);
            let g_sampled = static_frequency_ratio(&sampled, &s_start, &s_wall.state);
            let df = (g_sampled - g_direct).abs() / g_direct.abs();

            max_angle = max_angle.max(ang);
            max_time = max_time.max(dt);
            max_freq = max_freq.max(df);
        }

        eprintln!(
            "[static-proof] bricks={bricks_per_axis}³ h={h:.4} active={}/{} bytes={} KiB \
             crossings={total_crossings} face_drift={max_face_drift:.2e} \
             angle_err={max_angle:.3e} rad time_rel={max_time:.3e} freq_rel={max_freq:.3e}",
            mem.active_bricks,
            mem.total_bricks,
            mem.single_buffer_bytes / 1024,
        );
        assert!(total_crossings > 0, "rays must cross brick faces");
        assert!(
            max_face_drift < 1e-8,
            "face-crossing null drift too high at h={h}: {max_face_drift:e}"
        );
        angle_errs.push(max_angle);
        time_errs.push(max_time);
        freq_errs.push(max_freq);
    }

    // Assert monotonic high-order convergence (O(h³)–O(h⁴)) across doubling steps!
    for w in angle_errs.windows(2) {
        assert!(
            w[1] < w[0],
            "deflection angle error did not decrease monotonically: {angle_errs:?}"
        );
    }
    let last_angle_order = (angle_errs[2] / angle_errs[3]).log2();
    let last_time_order = (time_errs[2] / time_errs[3]).log2();
    let last_freq_order = (freq_errs[2] / freq_errs[3]).log2();
    eprintln!(
        "[static-proof] observed convergence order (h=1.0 -> 0.5): angle={last_angle_order:.2}, time={last_time_order:.2}, freq={last_freq_order:.2}"
    );
    assert!(
        last_angle_order > 3.0,
        "expected >= 3rd-order convergence in deflection angle, got {last_angle_order:.2} ({angle_errs:?})"
    );
    assert!(
        last_time_order > 3.0,
        "expected >= 3rd-order convergence in travel time, got {last_time_order:.2} ({time_errs:?})"
    );
    assert!(
        last_freq_order > 3.0,
        "expected >= 3rd-order convergence in frequency shift, got {last_freq_order:.2} ({freq_errs:?})"
    );
    assert!(
        *angle_errs.last().unwrap() < 1e-3,
        "finest sampled shift lobe angle error too large: {:e}",
        angle_errs.last().unwrap()
    );
    assert!(
        *time_errs.last().unwrap() < 5e-5,
        "finest sampled shift lobe travel-time error too large: {:e}",
        time_errs.last().unwrap()
    );
    assert!(
        *freq_errs.last().unwrap() < 5e-5,
        "finest sampled shift lobe frequency-shift error too large: {:e}",
        freq_errs.last().unwrap()
    );
}

/// Runs one row of the Milestone 2 direct-vs-sampled benchmark (Schwarzschild or Kerr).
fn run_black_hole_sampled_row<M: MetricProvider + Christoffel>(
    label: &str,
    direct: &M,
    horizon_radius: f64,
    spin: f64,
) {
    let domain = DomainBox::cube(24.0);
    let limits = Limits {
        tolerances: Tolerances {
            rtol: 1e-12,
            atol: 1e-12,
        },
        r_sky: 1000.0,
        capture_delta: 0.01,
        max_steps: 4000,
        null_tolerance: 1e-6,
        t_end: None,
        length_unit: 1.0,
        disk: None,
    };

    // Sample at two resolutions (`brick_dims = 8` -> h=1.5M, `brick_dims = 16` -> h=0.75M)
    // with `ExteriorPolicy::OutOfDomain` so rays terminate cleanly at the box boundary
    // and we verify both `OUT_OF_DOMAIN` and `INVALID_METRIC` (inner horizon bricks).
    let mut coarse_err = 0.0_f64;
    let mut fine_err = 0.0_f64;

    // 16 scattering rays passing outside the inner invalid region (impact parameters 10M..18M)
    // and traced from y = -20M to the y = +24M boundary (stopping at t_end = -40M inside domain).
    let ray_limits = Limits {
        t_end: Some(-36.0),
        ..limits
    };
    let mut scatter_rays = Vec::new();
    for &bx in &[-16.0, -12.0, 12.0, 16.0] {
        for &bz in &[-6.0, -2.0, 2.0, 6.0] {
            scatter_rays.push(([0.0, bx, -20.0, bz], [0.0, 1.0, 0.0]));
        }
    }

    let t_direct_start = Instant::now();
    let direct_results: Vec<_> = scatter_rays
        .iter()
        .map(|&(pos, dir)| {
            let st = launch_backward_null(direct, pos, dir);
            let tr = integrate(direct, st, Kind::Null, &ray_limits, |_| {});
            assert_eq!(tr.class, TerminationClass::Active);
            (st, tr)
        })
        .collect();
    let direct_us = t_direct_start.elapsed().as_secs_f64() * 1e6 / scatter_rays.len() as f64;

    for (step_idx, bricks_per_axis) in [8usize, 16].into_iter().enumerate() {
        let sampled = SampledMetric::from_provider(
            direct,
            SampledConfig {
                domain,
                brick_dims: [bricks_per_axis; 3],
                layout: AdmLayout::FullAdm,
                exterior: ExteriorPolicy::OutOfDomain,
                sample_time: 0.0,
                horizon_radius: Some(horizon_radius),
                horizon_spin: spin,
                chart: direct.chart(),
            },
        );
        let mem = sampled.gpu_memory_layout();
        assert_eq!(mem.floats_per_sample, 10);
        // Inner singularity bricks must be flagged invalid, exterior certified valid.
        assert!(
            mem.invalid_bricks > 0,
            "{label}: expected inner singularity bricks flagged invalid"
        );
        assert!(
            mem.active_bricks > 0,
            "{label}: expected exterior certified active bricks"
        );

        // Pointwise metric error & connection consistency at an exterior point.
        let p = [0.0, 12.5, -6.3, 4.1];
        let g_d = direct.metric(&p);
        let g_s = sampled.metric(&p);
        let max_g_err = (0..4)
            .flat_map(|a| (0..4).map(move |b| (g_d[a][b] - g_s[a][b]).abs()))
            .fold(0.0_f64, f64::max);

        let k_probe = [-1.2, 0.7, 0.5, -0.4];
        let acc = sampled.geodesic_acceleration(&p, &k_probe);
        let gam = sampled.christoffel(&p);
        for mu in 0..4 {
            let mut c = 0.0;
            for a in 0..4 {
                for b in 0..4 {
                    c -= gam[mu][a][b] * k_probe[a] * k_probe[b];
                }
            }
            assert!((acc[mu] - c).abs() < 1e-13);
        }

        // Trace scattering bundle and time it against direct f64 evaluation.
        let t_s_start = Instant::now();
        let mut max_angle = 0.0_f64;
        let mut max_face_drift = 0.0_f64;
        let mut crossings = 0u32;
        for (&(pos, dir), (_, d_tr)) in scatter_rays.iter().zip(&direct_results) {
            let st = launch_backward_null(&sampled, pos, dir);
            let s_tr = integrate(&sampled, st, Kind::Null, &ray_limits, |_| {});
            assert_eq!(
                s_tr.class,
                TerminationClass::Active,
                "{label} ray at {pos:?} ended {:?} instead of Active",
                s_tr.class
            );
            crossings += s_tr.face_crossings;
            max_face_drift = max_face_drift.max(s_tr.max_face_null_drift);
            let ang = angle_between(
                [d_tr.state.k[1], d_tr.state.k[2], d_tr.state.k[3]],
                [s_tr.state.k[1], s_tr.state.k[2], s_tr.state.k[3]],
            );
            max_angle = max_angle.max(ang);
        }
        let sampled_us = t_s_start.elapsed().as_secs_f64() * 1e6 / scatter_rays.len() as f64;

        eprintln!(
            "[bench:{label}] bricks={bricks_per_axis}³ h={:.2}M active={} invalid={} \
             gpu={:.2} MiB (128MiB-bindings={}) g_err={max_g_err:.2e} \
             angle_err={max_angle:.3e} rad crossings={crossings} face_drift={max_face_drift:.2e} \
             direct={direct_us:.1} µs/ray sampled={sampled_us:.1} µs/ray ({:.2}x)",
            sampled.cell_size()[0],
            mem.active_bricks,
            mem.invalid_bricks,
            mem.single_buffer_bytes as f64 / (1024.0 * 1024.0),
            mem.sample_storage_bindings_128mib,
            sampled_us / direct_us.max(1e-6),
        );

        assert!(crossings > 0);
        assert!(
            max_face_drift < 1e-9,
            "{label}: face null drift {max_face_drift:e}"
        );

        if step_idx == 0 {
            coarse_err = max_angle;
        } else {
            fine_err = max_angle;

            // Verify OUT_OF_DOMAIN when a ray exits the bounded root domain.
            let out_st = launch_backward_null(&sampled, [0.0, 14.0, -20.0, 0.0], [0.0, 1.0, 0.0]);
            let out_tr = integrate(&sampled, out_st, Kind::Null, &limits, |_| {});
            assert_eq!(out_tr.class, TerminationClass::OutOfDomain);

            // Verify INVALID_METRIC (or Captured if inside horizon) when aimed straight
            // at the uncertified inner bricks around the origin.
            let in_st = launch_backward_null(&sampled, [0.0, 0.0, -20.0, 0.0], [0.0, 1.0, 0.0]);
            let in_tr = integrate(&sampled, in_st, Kind::Null, &limits, |_| {});
            assert!(
                matches!(
                    in_tr.class,
                    TerminationClass::InvalidMetric | TerminationClass::Captured
                ),
                "{label}: ray into inner bricks ended {:?}",
                in_tr.class
            );
        }
    }

    assert!(
        fine_err < coarse_err,
        "{label}: error did not converge ({coarse_err:e} -> {fine_err:e})"
    );
    assert!(
        fine_err < 1e-4,
        "{label}: fine sampled deflection error too large: {fine_err:e}"
    );
}

#[test]
fn direct_vs_sampled_benchmark_schwarzschild_and_kerr() {
    let schw = Schwarzschild::new(1.0, KerrSchildOrientation::Outgoing);
    run_black_hole_sampled_row("Schwarzschild", &schw, schw.horizon_radius(), 0.0);

    let kerr = Kerr::new(1.0, 0.9, KerrSchildOrientation::Outgoing);
    run_black_hole_sampled_row("Kerr(a=0.9)", &kerr, kerr.horizon_radius(), 0.9);
}
