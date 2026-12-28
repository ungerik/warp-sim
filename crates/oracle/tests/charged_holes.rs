//! The oracle on extremally charged holes at rest (Majumdar–Papapetrou).
//!
//! One hole has closed forms to check against. In the areal radius
//! R = ρ + m its metric is −f dt² + dR²/f + R² dΩ² with f = (1 − m/R)², so a
//! light ray with impact parameter b obeys, with u = 1/R,
//!
//! ```text
//! (du/dφ)² = 1/b² − u² (1 − m u)².
//! ```
//!
//! The right side has a double root where u (1 − m u) is largest: at
//! u = 1/(2m), where it is 1/(4m). So the light ring is at R = 2m (ρ = m)
//! and the critical impact parameter is 4m (Schwarzschild: 3M and 3√3 M).
//!
//! Several holes have no such formula: their light rays are chaotic. What
//! remains exact is what each ray conserves, and the limits in which the
//! holes are far apart or on top of each other.

use std::f64::consts::PI;

use geodesic::TerminationClass;
use metric::{Analytic, ChargedHole, MajumdarPapapetrou, MetricProvider};
use oracle::{Camera, Job, PixelRecord, Settings, trace_ray};

const R_SKY: f64 = 1e4;

fn hole(position: [f64; 3], mass: f64) -> ChargedHole {
    ChargedHole { position, mass }
}

fn job(holes: &[ChargedHole], settings: Settings) -> Job {
    Job::new(
        Analytic::ChargedHoles(MajumdarPapapetrou::new(holes).unwrap()),
        Camera {
            position: [0.0, 0.0, -30.0, 0.0],
            forward: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 60.0,
            width: 16,
            height: 16,
        },
        settings,
        [0; 32],
    )
    .expect("valid job")
}

fn metric_of(job: &Job) -> MajumdarPapapetrou {
    match job.metric() {
        Analytic::ChargedHoles(holes) => *holes,
        other => panic!("not charged holes: {other:?}"),
    }
}

/// The camera ray (past-directed) at the spatial point `p` in the direction
/// `d`, with Killing energy 1: |k⃗| = 1 and |k^t| = U².
fn ray(metric: &MajumdarPapapetrou, p: [f64; 3], d: [f64; 3]) -> geodesic::RayState {
    let x = [0.0, p[0], p[1], p[2]];
    let norm = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let u = metric.potential(&x);
    geodesic::RayState {
        x,
        k: [-u * u, d[0] / norm, d[1] / norm, d[2] / norm],
    }
}

/// A ray that falls in the xy plane from the distance `rho` along +y towards
/// the origin with impact parameter `b`: U² ρ sin θ = b, θ its angle to the
/// direction of the origin.
fn falling(metric: &MajumdarPapapetrou, rho: f64, b: f64) -> geodesic::RayState {
    let u = metric.potential(&[0.0, 0.0, -rho, 0.0]);
    let sin = b / (u * u * rho);
    ray(
        metric,
        [0.0, -rho, 0.0],
        [sin, (1.0 - sin * sin).sqrt(), 0.0],
    )
}

/// The impact parameter between capture and escape, by bisection.
fn critical_impact_parameter(job: &Job, rho: f64, mut low: f64, mut high: f64) -> f64 {
    let metric = metric_of(job);
    let class = |b: f64| trace_ray(job, falling(&metric, rho, b)).class;
    assert_eq!(class(low), TerminationClass::Captured, "b = {low}");
    assert_eq!(class(high), TerminationClass::Sky, "b = {high}");
    while high - low > 1e-10 * high {
        let b = 0.5 * (low + high);
        match class(b) {
            TerminationClass::Captured => low = b,
            TerminationClass::Sky => high = b,
            other => panic!("b = {b}: {other:?}"),
        }
    }
    0.5 * (low + high)
}

/// The azimuth a ray sweeps from the areal radius `r_start` in to its
/// periapsis and out to `r_end`, from the first integral above. The
/// substitution u = u₀ (1 − s²) removes the square root at the periapsis
/// u₀ = (1 − √(1 − 4m/b))/(2m); Simpson's rule does the rest.
fn exact_sweep(m: f64, b: f64, r_start: f64, r_end: f64) -> f64 {
    let u0 = (1.0 - (1.0 - 4.0 * m / b).sqrt()) / (2.0 * m);
    let leg = |r: f64| {
        let s_end = (1.0 - 1.0 / (r * u0)).sqrt();
        // 1/b² − u²(1 − mu)² = (1/b − w)(1/b + w), w = u(1 − mu), and
        // 1/b − w = (u₀ − u)(1 − m(u₀ + u)), u₀ − u = u₀ s².
        let integrand = |s: f64| {
            let u = u0 * (1.0 - s * s);
            let w = u * (1.0 - m * u);
            2.0 * u0.sqrt() / ((1.0 - m * (u0 + u)) * (1.0 / b + w)).sqrt()
        };
        let n = 20_000;
        let h = s_end / f64::from(n);
        let inner: f64 = (1..n)
            .map(|i| if i % 2 == 1 { 4.0 } else { 2.0 } * integrand(f64::from(i) * h))
            .sum();
        h / 3.0 * (integrand(0.0) + inner + integrand(s_end))
    };
    leg(r_start) + leg(r_end)
}

#[test]
fn one_hole_has_its_light_ring_at_rho_m() {
    for m in [0.4, 1.0, 3.0] {
        let metric = MajumdarPapapetrou::new(&[hole([0.0; 3], m)]).unwrap();
        // A circle of coordinate radius ρ needs the acceleration −|k⃗|²/ρ
        // towards the centre, and nothing along the ray.
        let excess = |rho: f64| {
            let state = ray(&metric, [rho, 0.0, 0.0], [0.0, 1.0, 0.0]);
            let a = metric.geodesic_acceleration(&state.x, &state.k);
            assert!(a[0].abs() < 1e-14 && a[2].abs() < 1e-14 && a[3].abs() < 1e-14);
            a[1] + 1.0 / rho
        };
        assert!(excess(m).abs() < 1e-14, "m = {m}: {}", excess(m));
        assert!(excess(0.99 * m) < 0.0, "closer in the light falls");
        assert!(excess(1.01 * m) > 0.0, "further out it escapes");
    }
}

#[test]
fn one_hole_captures_below_the_impact_parameter_4m() {
    for (m, position) in [
        (1.0, [0.0; 3]),
        (0.25, [0.0; 3]),
        // On the ray's axis but not at the origin.
        (1.0, [0.0, 7.0, 0.0]),
    ] {
        let job = job(&[hole(position, m)], Settings::default());
        // The impact parameter is about the hole, so start far away and
        // correct for its place: falling() measures b about the origin.
        let start = 100.0;
        let metric = metric_of(&job);
        let bc = critical_impact_parameter(&job, start, 3.0 * m, 6.0 * m);
        let u = metric.potential(&[0.0, 0.0, -start, 0.0]);
        let sin = bc / (u * u * start);
        let b = sin * (start + position[1]) * u * u;
        assert!(
            (b / (4.0 * m) - 1.0).abs() < 1e-8,
            "m = {m} at {position:?}: critical b = {b}, 4m = {}",
            4.0 * m
        );
    }
}

#[test]
fn one_hole_bends_light_by_the_exact_angle() {
    let m = 1.0;
    let job = job(&[hole([0.0; 3], m)], Settings::default());
    let metric = metric_of(&job);
    let start = 200.0;
    for b in [4.004, 4.1, 4.5, 6.0, 10.0, 40.0] {
        let record = trace_ray(&job, falling(&metric, start, b));
        assert_eq!(record.class, TerminationClass::Sky, "b = {b}");
        // The ray starts at the azimuth −π/2 and passes on the +x side.
        let end = record.final_position[2].atan2(record.final_position[1]);
        let swept = exact_sweep(m, b, start + m, R_SKY + m);
        let off = (end + 0.5 * PI - swept + PI).rem_euclid(2.0 * PI) - PI;
        assert!(off.abs() < 1e-8, "b = {b}: swept {swept}, off by {off:e}");
    }
}

/// Light on a circle around the line through two equal holes, halfway between
/// them. Shipley and Dolan (2016, arXiv:1603.04469) find that such circles
/// exist only while the holes are closer than √2 a₁ with a₁ = 4M/√27 (M the
/// mass of each): two of them, the outer one unstable, the inner one stable
/// as long as the holes are further apart than a₁. Here the acceleration of a tangential ray decides.
#[test]
fn two_equal_holes_keep_light_on_circles_below_the_published_separation() {
    let m = 0.5;
    let limit = 2.0_f64.sqrt() * 4.0 * m / 27.0_f64.sqrt();
    let circles = |separation: f64| {
        let metric = MajumdarPapapetrou::new(&[
            hole([-0.5 * separation, 0.0, 0.0], m),
            hole([0.5 * separation, 0.0, 0.0], m),
        ])
        .unwrap();
        let excess = |rho: f64| {
            let state = ray(&metric, [0.0, rho, 0.0], [0.0, 0.0, 1.0]);
            metric.geodesic_acceleration(&state.x, &state.k)[2] + 1.0 / rho
        };
        let radii: Vec<f64> = (1..=40_000).map(|i| f64::from(i) * 1e-4 * m).collect();
        radii
            .windows(2)
            .filter(|w| (excess(w[0]) > 0.0) != (excess(w[1]) > 0.0))
            .count()
    };
    assert_eq!(circles(0.999 * limit), 2);
    assert_eq!(circles(1.001 * limit), 0);
}

/// Two holes on top of each other look like one of their total mass, and a
/// hole far from its partner like a hole on its own.
#[test]
fn two_holes_approach_one_hole_in_both_limits() {
    // In the plane of the rays: a ray in the mirror plane between two equal
    // holes would slip through between them, however close they are.
    let near = job(
        &[hole([0.01, 0.0, 0.0], 0.5), hole([-0.01, 0.0, 0.0], 0.5)],
        Settings::default(),
    );
    let bc = critical_impact_parameter(&near, 100.0, 3.9, 6.0);
    assert!((bc / 4.0 - 1.0).abs() < 1e-4, "merged: {bc}");
    // The partner's potential m/d is almost constant around the hole: it
    // rescales lengths by 1 + m/d and leaves the shape alone.
    let d = 1000.0;
    let far = job(
        &[hole([0.0; 3], 1.0), hole([0.0, 0.0, d], 1.0)],
        Settings::default(),
    );
    let bc = critical_impact_parameter(&far, 30.0, 3.0, 6.0);
    assert!((bc / 4.0 - 1.0).abs() < 3.0 / d, "apart: {bc}");
}

/// A deterministic generator in [0, 1).
struct Lcg(u64);

impl Lcg {
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Rays from around the pair aimed at random points near it.
fn aimed_rays(metric: &MajumdarPapapetrou, count: usize, seed: u64) -> Vec<geodesic::RayState> {
    let mut rng = Lcg(seed);
    let mut point = |scale: f64| [(); 3].map(|()| scale * (2.0 * rng.unit() - 1.0));
    (0..count)
        .map(|_| {
            let direction = point(1.0);
            let n = direction.iter().map(|c| c * c).sum::<f64>().sqrt();
            let from = direction.map(|c| 20.0 * c / n);
            let to = point(4.0);
            ray(metric, from, [0, 1, 2].map(|i| to[i] - from[i]))
        })
        .collect()
}

/// Every ray keeps its energy (|k⃗| = 1 and |k^t| = U²), and its angular
/// momentum about the line through the two holes, U² (x⃗ × k⃗)ₓ.
#[test]
fn rays_around_two_holes_keep_what_they_conserve() {
    let job = job(
        &[hole([-1.5, 0.0, 0.0], 1.0), hole([1.0, 0.0, 0.0], 0.4)],
        Settings::default(),
    );
    let metric = metric_of(&job);
    let momentum =
        |x: &[f64; 4], k: &[f64; 4]| metric.potential(x).powi(2) * (x[2] * k[3] - x[3] * k[2]);
    let mut classes = [0; 2];
    for start in aimed_rays(&metric, 300, 0x3141) {
        let PixelRecord {
            class,
            final_position: x,
            final_momentum: k,
            ..
        } = trace_ray(&job, start);
        classes[usize::from(class == TerminationClass::Captured)] += 1;
        assert!(
            matches!(class, TerminationClass::Captured | TerminationClass::Sky),
            "{start:?}: {class:?}"
        );
        let speed = (k[1] * k[1] + k[2] * k[2] + k[3] * k[3]).sqrt();
        assert!((speed - 1.0).abs() < 1e-7, "{start:?}: |k| = {speed}");
        let energy = -k[0] / metric.potential(&x).powi(2);
        assert!((energy - 1.0).abs() < 1e-7, "{start:?}: E = {energy}");
        let (before, after) = (momentum(&start.x, &start.k), momentum(&x, &k));
        assert!(
            (after - before).abs() < 1e-6 * before.abs().max(1.0),
            "{start:?}: L = {before} became {after}"
        );
    }
    assert!(classes.iter().all(|&n| n > 30), "sky/captured: {classes:?}");
}

/// The radius the acceptance mask reads is the distance to the nearest hole,
/// so a scene moved away from the origin is masked where the holes are.
#[test]
fn the_smallest_radius_is_the_distance_to_the_nearest_hole() {
    let rays = |shift: f64| {
        let job = job(
            &[
                hole([shift - 1.2, 0.0, 0.0], 0.5),
                hole([shift + 1.2, 0.0, 0.0], 0.5),
            ],
            Settings::default(),
        );
        let metric = metric_of(&job);
        [0.0, 1.2, 4.0, 9.0]
            .map(|x| trace_ray(&job, ray(&metric, [shift + x, -14.0, 0.0], [0.0, 1.0, 0.0])))
            .map(|record| record.min_radius)
    };
    let here = rays(0.0);
    // Straight at a hole: it ends in the capture sphere, 0.03 · 0.5 / (1 + 0.5/2.4).
    assert!(here[1] < 0.0125, "{here:?}");
    // To the side of the pair, drawn in by about its mass from 9 − 1.2.
    assert!((6.3..7.3).contains(&here[3]), "{here:?}");
    // The rays that get away, through the middle and past the side; where a
    // swallowed one stops inside the capture sphere is up to its last step.
    let there = rays(100.0);
    for i in [0, 3] {
        assert!((here[i] - there[i]).abs() < 1e-4, "{here:?} {there:?}");
    }
    assert!(there[1] < 0.0125, "{there:?}");
}

/// The capture sphere is a rule, not physics: a tenth of its radius ends
/// every ray in the same place, the same hole included.
#[test]
fn a_smaller_capture_sphere_swallows_the_same_rays() {
    for (separation, masses) in [(0.3, [0.5, 0.5]), (2.4, [0.5, 0.5]), (6.0, [0.9, 0.1])] {
        let holes = [
            hole([-0.5 * separation, 0.0, 0.0], masses[0]),
            hole([0.5 * separation, 0.0, 0.0], masses[1]),
        ];
        let normal = job(&holes, Settings::default());
        let small = job(
            &holes,
            Settings {
                capture_delta: 0.9,
                ..Settings::default()
            },
        );
        let metric = metric_of(&normal);
        let end = |job: &Job, start| {
            let record = trace_ray(job, start);
            let captured = record.class == TerminationClass::Captured;
            (
                record.class,
                captured.then(|| metric.captor(&record.final_position)),
            )
        };
        let mut swallowed = [0; 2];
        for start in aimed_rays(&metric, 200, 0x2718) {
            let expected = end(&normal, start);
            assert_eq!(end(&small, start), expected, "{separation}: {start:?}");
            if let Some(i) = expected.1 {
                swallowed[i] += 1;
            }
        }
        assert!(
            swallowed.iter().all(|&n| n > 0),
            "{separation}: {swallowed:?}"
        );
    }
}
