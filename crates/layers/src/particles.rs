//! Timelike test-particle streamlines and null geodesic bundle tracing.
//!
//! Test particles follow free-fall timelike geodesics (`g_{μν} u^μ u^ν = -1`,
//! `u^t > 0`) integrated forward in coordinate time `t` by
//! [`geodesic::integrate`] with [`geodesic::Kind::Timelike`]. No hydrodynamic
//! pressure or drag forces are included: the streamlines answer the pure-GR
//! question of whether a geometry sweeps matter up in front, pulls it inward,
//! or routes it around a region (McMonigal, Lewis & O'Byrne 2012,
//! [arXiv:1202.5708](https://arxiv.org/abs/1202.5708)).
//!
//! For black-hole spacetimes, forward timelike motion crosses the future event
//! horizon smoothly in **ingoing** Kerr-Schild coordinates
//! ([`metric::KerrSchildOrientation::Ingoing`]), whereas backward camera rays
//! use outgoing Kerr-Schild coordinates.

use geodesic::{Kind, Limits, RayState, TerminationClass, Tolerances, integrate};
use metric::{Analytic, AnalyticProvider, MetricProvider, TracingDirection, inner};
use scene::{ParticleMedium, Scene, TestParticleSet};
use serde::{Deserialize, Serialize};

/// One sampled state along a timelike particle worldline or null geodesic.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrajectorySample {
    /// Coordinate event `(t, x, y, z)`.
    pub x: [f64; 4],
    /// Four-velocity `u^μ` (timelike) or affine wavevector `k^μ` (null).
    pub k: [f64; 4],
    /// Accumulated proper time `τ` (for timelike particles; `0.0` for null).
    pub proper_time: f64,
    /// Instantaneous proper-time clock rate `dτ/dt = 1 / u^t` (timelike) or
    /// static-observer frequency shift `g` relative to launch (null).
    pub clock_or_shift: f64,
}

/// Complete trace of one timelike test particle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleTrace {
    /// Initial spatial position `(x, y, z)`.
    pub launch_position: [f64; 3],
    /// Initial coordinate 3-velocity `v^i = dx^i/dt`.
    pub launch_velocity: [f64; 3],
    /// Outcome (`Active` when `t_end` is reached, `Captured`, `Sky`, etc.).
    pub class: String,
    /// Total coordinate time elapsed `Δt`.
    pub coordinate_time: f64,
    /// Total proper time elapsed `Δτ = ∫ (1/u^t) dt`.
    pub proper_time: f64,
    /// Mean clock-rate ratio `Δτ / Δt`.
    pub mean_clock_rate: f64,
    /// Coordinate deflection angle (radians) between initial and final spatial
    /// velocity directions (0 when initial or final speed is 0).
    pub deflection_rad: f64,
    /// Closest Euclidean distance reached from the origin.
    pub min_radius: f64,
    /// Number of accepted Dormand-Prince steps.
    pub steps: u32,
    /// Largest relative timelike-norm drift `|g(u,u) + 1| / (α u^t)²`.
    pub max_norm_drift: f64,
    /// Sampled worldline points (decimated to `max_samples` for visualisation).
    pub samples: Vec<TrajectorySample>,
}

/// Result of integrating an entire [`TestParticleSet`] rake.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleSetTrace {
    /// Optional entity id.
    pub id: Option<String>,
    /// Descriptive medium label (`dust`, `air`, `water`).
    pub medium: ParticleMedium,
    /// Individual particle worldlines.
    pub particles: Vec<ParticleTrace>,
    /// Number of particles whose initial launch state was invalid (e.g.
    /// spacelike or inside an invalid zone) and therefore skipped.
    pub rejected_launches: usize,
    /// Mean clock-rate ratio `Δτ/Δt` across traced particles.
    pub mean_clock_rate: f64,
    /// Maximum coordinate deflection angle (radians) across traced particles.
    pub max_deflection_rad: f64,
    /// Fraction of particles captured or trapped.
    pub captured_fraction: f64,
    /// Ratio of minimum final inter-particle spacing to initial spacing
    /// (`< 1` indicates compression/focusing, `> 1` indicates divergence/routing).
    pub compression_ratio: f64,
}

/// Complete trace of one null geodesic in a diagnostic bundle (with adaptive
/// step locations preserved so the Geodesics view can show step concentration).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NullGeodesicTrace {
    /// Impact parameter or launch index label.
    pub label: String,
    /// Outcome (`Sky`, `Captured`, `Trapped`, ...).
    pub class: String,
    /// Accepted Dormand-Prince steps.
    pub steps: u32,
    /// Closest coordinate radius reached.
    pub min_radius: f64,
    /// Coordinate deflection angle (radians) between launch and exit directions.
    pub deflection_rad: f64,
    /// Coordinate travel time `|Δt|`.
    pub travel_time: f64,
    /// Largest relative null-constraint drift.
    pub max_null_drift: f64,
    /// Sampled step points along the ray (`clock_or_shift` holds static
    /// frequency ratio `g` where a static observer exists, else `0.0`).
    pub samples: Vec<TrajectorySample>,
}

/// Constructs the future-directed normalised timelike 4-velocity `u^μ` for a
/// particle at event `x` with coordinate 3-velocity `v^i = dx^i/dt`.
///
/// Returns `None` if `metric.valid(&x)` is false or the 3-velocity is not
/// strictly subluminal (`g_{00} + 2 g_{0i} v^i + g_{ij} v^i v^j >= 0`).
pub fn timelike_state<M: MetricProvider + ?Sized>(
    metric: &M,
    x: [f64; 4],
    velocity: [f64; 3],
) -> Option<RayState> {
    if !metric.valid(&x) || !metric.in_domain(&x) {
        return None;
    }
    let g = metric.metric(&x);
    let mut q = g[0][0];
    for i in 0..3 {
        q += 2.0 * g[0][i + 1] * velocity[i];
        for j in 0..3 {
            q += g[i + 1][j + 1] * velocity[i] * velocity[j];
        }
    }
    if !(q < 0.0 && q.is_finite()) {
        return None;
    }
    let ut = 1.0 / (-q).sqrt();
    let k = [ut, ut * velocity[0], ut * velocity[1], ut * velocity[2]];
    let check = inner(&g, &k, &k);
    if !check.is_finite() || (check + 1.0).abs() > 1e-9 {
        return None;
    }
    Some(RayState { x, k })
}

/// Builds the appropriate analytic metric provider for forward timelike
/// geodesics on a [`Scene`]: ingoing Kerr-Schild for black holes (regular
/// across the future horizon), `FlatSlice` for bubbles/lobes, or `Minkowski`.
pub fn forward_metric_for_scene(scene: &Scene) -> AnalyticProvider {
    let analytic = if let Some(bh) = scene.black_hole() {
        if bh.spin == 0.0 {
            Analytic::Schwarzschild { mass: bh.mass }
        } else {
            Analytic::Kerr {
                mass: bh.mass,
                spin: bh.spin * bh.mass,
            }
        }
    } else if let Some(slice) = scene.flat_slice() {
        Analytic::FlatSlice(slice)
    } else {
        Analytic::Minkowski
    };
    analytic.provider(TracingDirection::ForwardTimelike)
}

/// Integrates a single timelike test particle forward from `x` with coordinate
/// 3-velocity `velocity` for coordinate time `duration`.
pub fn trace_timelike_particle<M: MetricProvider + ?Sized>(
    metric: &M,
    x: [f64; 4],
    velocity: [f64; 3],
    duration: f64,
    limits: &Limits,
    max_samples: usize,
) -> Option<ParticleTrace> {
    let start = timelike_state(metric, x, velocity)?;
    let mut run_limits = *limits;
    run_limits.t_end = Some(x[0] + duration);

    let mut raw_samples = Vec::new();
    let mut prev_t = start.x[0];
    let mut prev_inv_ut = 1.0 / start.k[0];
    let mut proper_time = 0.0_f64;

    raw_samples.push(TrajectorySample {
        x: start.x,
        k: start.k,
        proper_time: 0.0,
        clock_or_shift: prev_inv_ut,
    });

    let trace = integrate(metric, start, Kind::Timelike, &run_limits, |st| {
        let dt = st.x[0] - prev_t;
        let inv_ut = if st.k[0].is_finite() && st.k[0] > 0.0 {
            1.0 / st.k[0]
        } else {
            0.0
        };
        if dt.is_finite() && dt >= 0.0 {
            proper_time += 0.5 * (prev_inv_ut + inv_ut) * dt;
        }
        prev_t = st.x[0];
        prev_inv_ut = inv_ut;
        raw_samples.push(TrajectorySample {
            x: st.x,
            k: st.k,
            proper_time,
            clock_or_shift: inv_ut,
        });
    });

    let v_end = if trace.state.k[0].is_finite() && trace.state.k[0] != 0.0 {
        [
            trace.state.k[1] / trace.state.k[0],
            trace.state.k[2] / trace.state.k[0],
            trace.state.k[3] / trace.state.k[0],
        ]
    } else {
        [0.0; 3]
    };
    let deflection_rad = angle_between_3(velocity, v_end);
    let coord_time = trace.elapsed;
    let mean_clock_rate = if coord_time > 0.0 {
        proper_time / coord_time
    } else {
        1.0 / start.k[0]
    };

    Some(ParticleTrace {
        launch_position: [x[1], x[2], x[3]],
        launch_velocity: velocity,
        class: class_name(trace.class).to_owned(),
        coordinate_time: coord_time,
        proper_time,
        mean_clock_rate,
        deflection_rad,
        min_radius: trace.min_radius,
        steps: trace.steps,
        max_norm_drift: trace.max_null_drift,
        samples: decimate_samples(raw_samples, max_samples.max(2)),
    })
}

/// Integrates every particle in a [`TestParticleSet`] rake starting at `t0`.
pub fn trace_particle_set<M: MetricProvider + ?Sized>(
    metric: &M,
    set: &TestParticleSet,
    t0: f64,
    limits: &Limits,
    max_samples_per_particle: usize,
) -> ParticleSetTrace {
    let n = set.count as usize;
    let mut particles = Vec::with_capacity(n);
    let mut rejected = 0usize;

    for i in 0..n {
        let s = if n == 1 {
            0.0
        } else {
            -1.0 + 2.0 * (i as f64) / ((n - 1) as f64)
        };
        let pos = [
            set.origin[0] + s * set.span[0],
            set.origin[1] + s * set.span[1],
            set.origin[2] + s * set.span[2],
        ];
        match trace_timelike_particle(
            metric,
            [t0, pos[0], pos[1], pos[2]],
            set.velocity,
            set.duration,
            limits,
            max_samples_per_particle,
        ) {
            Some(tr) => particles.push(tr),
            None => rejected += 1,
        }
    }

    let traced = particles.len();
    let mean_clock_rate = if traced > 0 {
        particles.iter().map(|p| p.mean_clock_rate).sum::<f64>() / (traced as f64)
    } else {
        0.0
    };
    let max_deflection_rad = particles
        .iter()
        .map(|p| p.deflection_rad)
        .fold(0.0_f64, f64::max);
    let captured = particles
        .iter()
        .filter(|p| p.class == "captured" || p.class == "trapped")
        .count();
    let captured_fraction = if traced > 0 {
        captured as f64 / traced as f64
    } else {
        0.0
    };

    // Measure minimum adjacent-particle final spacing relative to initial spacing.
    let mut min_ratio = 1.0_f64;
    if particles.len() >= 2 {
        min_ratio = f64::INFINITY;
        for w in particles.windows(2) {
            let d0 = dist3(w[0].launch_position, w[1].launch_position);
            if d0 > 1e-12
                && let (Some(a), Some(b)) = (w[0].samples.last(), w[1].samples.last())
            {
                let d1 = dist3([a.x[1], a.x[2], a.x[3]], [b.x[1], b.x[2], b.x[3]]);
                min_ratio = min_ratio.min(d1 / d0);
            }
        }
        if !min_ratio.is_finite() {
            min_ratio = 1.0;
        }
    }

    ParticleSetTrace {
        id: set.id.clone(),
        medium: set.medium,
        particles,
        rejected_launches: rejected,
        mean_clock_rate,
        max_deflection_rad,
        captured_fraction,
        compression_ratio: min_ratio,
    }
}

/// Configuration for an equatorial null geodesic diagnostic bundle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NullBundleSpec {
    pub t0: f64,
    pub start_y: f64,
    pub z_plane: f64,
    pub max_impact: f64,
    pub count: usize,
    pub r_sky: f64,
    pub length_unit: f64,
    pub max_samples_per_ray: usize,
}

/// Traces an equatorial fan or parallel bundle of null geodesics across a
/// spacetime for the Geodesics debug view and Explainer page 2.
///
/// Launches `spec.count` backward null rays from `spec.start_y` along `+y`
/// spanning impact parameters `x ∈ [-spec.max_impact, +spec.max_impact]` at
/// `z = spec.z_plane`.
pub fn trace_null_bundle<M: MetricProvider + ?Sized>(
    metric: &M,
    spec: NullBundleSpec,
) -> Vec<NullGeodesicTrace> {
    let n = spec.count.max(1);
    let limits = Limits {
        tolerances: Tolerances {
            rtol: 1e-10,
            atol: 1e-10,
        },
        r_sky: spec.r_sky,
        capture_delta: 0.01,
        max_steps: 4000,
        null_tolerance: 1e-5,
        t_end: None,
        length_unit: spec.length_unit,
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let s = if n == 1 {
            0.0
        } else {
            -1.0 + 2.0 * (i as f64) / ((n - 1) as f64)
        };
        let b = s * spec.max_impact;
        let x0 = [spec.t0, b, spec.start_y, spec.z_plane];
        let dir = [0.0, 1.0, 0.0];
        let Some(start) = backward_null_state(metric, x0, dir) else {
            continue;
        };
        let launch_e = static_energy(metric, &start);
        let mut raw = vec![TrajectorySample {
            x: start.x,
            k: start.k,
            proper_time: 0.0,
            clock_or_shift: 1.0,
        }];
        let trace = integrate(metric, start, Kind::Null, &limits, |st| {
            let g_shift = match (launch_e, static_energy(metric, st)) {
                (Some(e0), Some(e1)) if e1.abs() > 1e-15 => e0 / e1,
                _ => 0.0,
            };
            raw.push(TrajectorySample {
                x: st.x,
                k: st.k,
                proper_time: 0.0,
                clock_or_shift: g_shift,
            });
        });
        let exit_dir = [trace.state.k[1], trace.state.k[2], trace.state.k[3]];
        let deflection = angle_between_3(dir, exit_dir);
        out.push(NullGeodesicTrace {
            label: format!("b = {b:.2}"),
            class: class_name(trace.class).to_owned(),
            steps: trace.steps,
            min_radius: trace.min_radius,
            deflection_rad: deflection,
            travel_time: trace.elapsed.abs(),
            max_null_drift: trace.max_null_drift,
            samples: decimate_samples(raw, spec.max_samples_per_ray.max(2)),
        });
    }
    out
}

fn backward_null_state<M: MetricProvider + ?Sized>(
    metric: &M,
    x: [f64; 4],
    dir: [f64; 3],
) -> Option<RayState> {
    if !metric.valid(&x) || !metric.in_domain(&x) {
        return None;
    }
    let g = metric.metric(&x);
    let a = g[0][0];
    let mut b_coef = 0.0;
    let mut c_coef = 0.0;
    for i in 0..3 {
        b_coef += 2.0 * g[0][i + 1] * dir[i];
        for j in 0..3 {
            c_coef += g[i + 1][j + 1] * dir[i] * dir[j];
        }
    }
    let disc = b_coef * b_coef - 4.0 * a * c_coef;
    if !(disc >= 0.0 && a.abs() > 1e-15) {
        return None;
    }
    let r1 = (-b_coef - disc.sqrt()) / (2.0 * a);
    let r2 = (-b_coef + disc.sqrt()) / (2.0 * a);
    // Past-directed backward null ray: k^t < 0 (select smaller negative root or
    // the negative root when g_00 < 0).
    let kt = if r1 < 0.0 && r2 < 0.0 {
        r1.max(r2)
    } else if r1 < 0.0 {
        r1
    } else if r2 < 0.0 {
        r2
    } else {
        return None;
    };
    Some(RayState {
        x,
        k: [kt, dir[0], dir[1], dir[2]],
    })
}

fn static_energy<M: MetricProvider + ?Sized>(metric: &M, st: &RayState) -> Option<f64> {
    let u = metric.stationarity_frame(&st.x)?;
    let g = metric.metric(&st.x);
    let norm2 = -inner(&g, &u, &u);
    if !(norm2 > 0.0 && norm2.is_finite()) {
        return None;
    }
    Some(-inner(&g, &st.k, &u) / norm2.sqrt())
}

fn decimate_samples(samples: Vec<TrajectorySample>, max_samples: usize) -> Vec<TrajectorySample> {
    if samples.len() <= max_samples {
        return samples;
    }
    let last = samples.len() - 1;
    let mut out = Vec::with_capacity(max_samples);
    for i in 0..max_samples {
        let idx = (i * last) / (max_samples - 1);
        out.push(samples[idx]);
    }
    out
}

fn angle_between_3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let na = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let nb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
    if na < 1e-15 || nb < 1e-15 {
        return 0.0;
    }
    let ua = [a[0] / na, a[1] / na, a[2] / na];
    let ub = [b[0] / nb, b[1] / nb, b[2] / nb];
    let dot = (ua[0] * ub[0] + ua[1] * ub[1] + ua[2] * ub[2]).clamp(-1.0, 1.0);
    let cx = ua[1] * ub[2] - ua[2] * ub[1];
    let cy = ua[2] * ub[0] - ua[0] * ub[2];
    let cz = ua[0] * ub[1] - ua[1] * ub[0];
    (cx * cx + cy * cy + cz * cz).sqrt().atan2(dot)
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn class_name(class: TerminationClass) -> &'static str {
    match class {
        TerminationClass::Active => "active",
        TerminationClass::Sky => "sky",
        TerminationClass::Captured => "captured",
        TerminationClass::Trapped => "trapped",
        TerminationClass::Hull => "hull",
        TerminationClass::Ground => "ground",
        TerminationClass::MaxSteps => "max_steps",
        TerminationClass::StepUnderflow => "step_underflow",
        TerminationClass::NullDriftExceeded => "null_drift_exceeded",
        TerminationClass::OutOfDomain => "out_of_domain",
        TerminationClass::InvalidMetric => "invalid_metric",
        TerminationClass::Cancelled => "cancelled",
    }
}
