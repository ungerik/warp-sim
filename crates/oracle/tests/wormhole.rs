//! The oracle's wormhole rays (Showcase Demo 5) against exact answers: the
//! angle a ray sweeps about the throat is an integral of the metric's r(l)
//! alone, computed here by quadrature without the chart, its two sheets or
//! the change between them; an Ellis wormhole's deflection has a closed form.

use std::f64::consts::PI;

use geodesic::{Kind, RayState, TerminationClass, integrate};
use metric::{
    Analytic, MetricProvider, TracingDirection, Wormhole, WormholeShape, WormholeSide, spatial_norm,
};
use oracle::{Camera, Job, PixelRecord, Settings, trace_ray};

fn wormhole(shape: WormholeShape, side: WormholeSide) -> Wormhole {
    Wormhole {
        throat_radius: 1.0,
        shape,
        side,
    }
}

const ELLIS: WormholeShape = WormholeShape::Ellis;
const FILM: WormholeShape = WormholeShape::Interstellar {
    half_length: 0.01,
    lensing_mass: 0.05 / metric::LENSING_WIDTH_OVER_M,
};
const TUNNEL: WormholeShape = WormholeShape::Interstellar {
    half_length: 1.5,
    lensing_mass: 0.3,
};

/// A camera at R = `radius` on the +x axis, looking at the throat.
fn job(w: Wormhole, radius: f64, r_sky: f64) -> Job {
    Job::new(
        Analytic::Wormhole(w),
        Camera {
            position: [0.0, radius, 0.0, 0.0],
            forward: [-1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 60.0,
            width: 64,
            height: 36,
        },
        Settings {
            r_sky,
            ..Settings::default()
        },
        [0; 32],
    )
    .expect("a valid job")
}

/// The backward null ray from R = `radius` on the +x axis with impact
/// parameter `b` (|k⃗| = 1, turning towards +y), moving inward or outward.
fn ray(w: &Wormhole, radius: f64, b: f64, inward: bool) -> RayState {
    let r = w.circumference_radius(radius - w.throat_radius);
    let radial = (1.0 - (b / r).powi(2)).sqrt();
    RayState {
        x: [0.0, radius, 0.0, 0.0],
        // The coordinate component along y of the unit angular part b/r.
        k: [
            -1.0,
            if inward { -radial } else { radial },
            b / r * radius / r,
            0.0,
        ],
    }
}

/// ∫ f over [0, 1] by composite Gauss-Legendre quadrature (8 points a panel).
fn quadrature(f: impl Fn(f64) -> f64, panels: usize) -> f64 {
    const NODES: [(f64, f64); 4] = [
        (0.183_434_642_495_649_8, 0.362_683_783_378_362),
        (0.525_532_409_916_329, 0.313_706_645_877_887_3),
        (0.796_666_477_413_626_7, 0.222_381_034_453_374_48),
        (0.960_289_856_497_536_2, 0.101_228_536_290_376_26),
    ];
    let h = 1.0 / panels as f64;
    let mut sum = 0.0;
    for i in 0..panels {
        let mid = (i as f64 + 0.5) * h;
        for (x, w) in NODES {
            sum += w * (f(mid - 0.5 * h * x) + f(mid + 0.5 * h * x));
        }
    }
    0.5 * h * sum
}

/// ∫ b dl/(r² √(1 − b²/r²)) from l0 to l1, the angle swept between the two
/// distances; `turning` when l0 is the ray's turning point, r(l0) = b, whose
/// square-root singularity the substitution l = l0 + s² removes.
fn swept(w: &Wormhole, b: f64, l0: f64, l1: f64, turning: bool) -> f64 {
    let rate = |l: f64| {
        let r = w.circumference_radius(l);
        b / (r * (r * r - b * b).sqrt())
    };
    // Panels grow geometrically with the distance: l = l0 + (e^u − 1) c.
    let c = 0.02;
    let top = ((l1 - l0) / c).ln_1p();
    if turning {
        let top = top.sqrt();
        quadrature(
            |s| {
                let u = (top * s).powi(2);
                2.0 * top * top * s * c * u.exp() * rate(l0 + c * u.exp_m1())
            },
            600,
        )
    } else {
        quadrature(
            |s| {
                let u = top * s;
                top * c * u.exp() * rate(l0 + c * u.exp_m1())
            },
            600,
        )
    }
}

/// The distance at which r(l) = b, by bisection.
fn turning_point(w: &Wormhole, b: f64) -> f64 {
    let (mut lo, mut hi) = (w.half_length(), w.half_length() + 10.0 * b);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if w.circumference_radius(mid) < b {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// Where a ray of impact parameter `b` that swept the angle `phi` crosses
/// the sky sphere, going outward: its direction on that side's sheet. On the
/// far side the sheet is mirrored along x.
fn exit_direction(w: &Wormhole, b: f64, r_sky: f64, phi: f64, far: bool) -> [f64; 3] {
    let r = w.circumference_radius(r_sky - w.throat_radius);
    let radial = (1.0 - (b / r).powi(2)).sqrt();
    let across = b / r * r_sky / r;
    let norm = radial.hypot(across);
    let (radial, across) = (radial / norm, across / norm);
    let x = radial * phi.cos() - across * phi.sin();
    let y = radial * phi.sin() + across * phi.cos();
    [if far { -x } else { x }, y, 0.0]
}

/// The exit's class and direction, to 5e-9 rad, and near the mouth's edge
/// b = ρ to 1e-10/|1 − b/ρ|: a ray's errors grow there as its winding does.
/// The long tunnel needs the 5e-9: it winds the most, and r″ jumps at its
/// ends. The error is the integrator's, 3e-9 at the default tolerance of 1e-12
/// and 2e-12 at 1e-14.
fn assert_exit(label: &str, b: f64, got: &PixelRecord, class: TerminationClass, want: [f64; 3]) {
    let tolerance = 5e-9_f64.max(1e-10 / (1.0 - b).abs());
    assert_eq!(got.class, class, "{label}");
    for (g, w) in got.exit_direction.iter().zip(want) {
        assert!(
            (g - w).abs() < tolerance,
            "{label}: leaves along {:?}, not {want:?}",
            got.exit_direction
        );
    }
}

/// Rays through the throat (b < ρ) and rays turned back outside it (b > ρ),
/// from either side, end on the right side of it in the direction the
/// quadrature gives.
#[test]
fn rays_leave_where_the_quadrature_says() {
    let (radius, r_sky) = (6.0, 500.0);
    for shape in [ELLIS, FILM, TUNNEL] {
        for side in [WormholeSide::Near, WormholeSide::Far] {
            let w = wormhole(shape, side);
            let job = job(w, radius, r_sky);
            let (start, end) = (radius - 1.0, r_sky - 1.0);
            let (same, other) = match side {
                WormholeSide::Near => (TerminationClass::Sky, TerminationClass::FarSky),
                WormholeSide::Far => (TerminationClass::FarSky, TerminationClass::Sky),
            };
            for b in [0.0, 0.2, 0.6, 0.9, 0.99] {
                // From the throat, in two parts: r″ jumps at the tunnel's end.
                let a = w.half_length();
                let phi = 2.0 * swept(&w, b, 0.0, a, false)
                    + swept(&w, b, a, start, false)
                    + swept(&w, b, a, end, false);
                let got = trace_ray(&job, ray(&w, radius, b, true));
                // The exact answer is on the sheet the ray ends on, whose x
                // runs against the starting sheet's.
                let want = exit_direction(&w, b, r_sky, phi, true);
                assert_exit(&format!("{shape:?} {side:?} b = {b}"), b, &got, other, want);
            }
            for b in [1.01, 1.2, 2.0, 4.0] {
                if b > w.circumference_radius(start) {
                    // The long tunnel's mouth has not opened that far yet.
                    continue;
                }
                let l0 = turning_point(&w, b);
                let phi = swept(&w, b, l0, start, true) + swept(&w, b, l0, end, true);
                let got = trace_ray(&job, ray(&w, radius, b, true));
                let want = exit_direction(&w, b, r_sky, phi, false);
                assert_exit(&format!("{shape:?} {side:?} b = {b}"), b, &got, same, want);
                assert!((got.min_radius - 1.0 - l0).abs() < 1e-3, "b = {b}");
            }
        }
    }
}

/// The complete elliptic integral K(k) by the arithmetic-geometric mean.
fn elliptic_k(k: f64) -> f64 {
    let (mut a, mut g) = (1.0, (1.0 - k * k).sqrt());
    while (a - g).abs() > 1e-15 {
        (a, g) = (0.5 * (a + g), (a * g).sqrt());
    }
    PI / (2.0 * a)
}

/// No sphere is smaller than the throat: a ray that passes it came as near as
/// its radius, however far below it the step ended that crossed.
#[test]
fn a_ray_through_the_throat_comes_as_near_as_its_radius() {
    for shape in [ELLIS, FILM] {
        let w = wormhole(shape, WormholeSide::Near);
        let job = job(w, 5.0, 100.0);
        for b in [0.0, 0.3, 0.9] {
            let got = trace_ray(&job, ray(&w, 5.0, b, true));
            assert_eq!(got.class, TerminationClass::FarSky, "b = {b}");
            assert!((got.min_radius - 1.0).abs() < 1e-12, "{}", got.min_radius);
        }
    }
}

/// An Ellis wormhole deflects a ray of impact parameter b > ρ by
/// α = 2K(ρ/b) − π (Tsukamoto 2016, <https://arxiv.org/abs/1607.01120>,
/// eq. 3.11, after Chetouani and Clément 1984,
/// <https://doi.org/10.1007/BF00762440>).
#[test]
fn ellis_deflection_is_tsukamotos() {
    let w = wormhole(ELLIS, WormholeSide::Near);
    let far = 1e5;
    let job = job(w, far, 1.000_001 * far);
    for b in [1.001, 1.01, 1.1, 1.5, 2.0, 5.0, 20.0] {
        let start = ray(&w, far, b, true);
        let got = trace_ray(&job, start);
        assert_eq!(got.class, TerminationClass::Sky);
        let turned = |k: &[f64; 4]| k[2].atan2(k[1]);
        let before = turned(&start.k);
        let mut after = got.exit_direction[1].atan2(got.exit_direction[0]);
        let exact = 2.0 * elliptic_k(1.0 / b) - PI;
        // The two directions differ by α up to whole turns.
        while after - before < exact - PI {
            after += 2.0 * PI;
        }
        let alpha = after - before;
        assert!(
            (alpha - exact).abs() < 2e-8 * (1.0 + exact) + 5.0 * b / far.powi(2),
            "b = {b}: oracle {alpha}, exact {exact}, off by {:e}",
            alpha - exact
        );
    }
}

/// The two skies meet at b = ρ: the mouth's edge, seen from r at the angle
/// asin(ρ/r) from its centre.
#[test]
fn the_mouth_ends_at_the_throats_circumference() {
    for shape in [ELLIS, FILM, TUNNEL] {
        let w = wormhole(shape, WormholeSide::Near);
        let job = job(w, 6.0, 500.0);
        let class = |b: f64| trace_ray(&job, ray(&w, 6.0, b, true)).class;
        let (mut through, mut back) = (0.5, 1.5);
        for _ in 0..24 {
            let b = 0.5 * (through + back);
            match class(b) {
                TerminationClass::FarSky => through = b,
                TerminationClass::Sky => back = b,
                other => panic!("{shape:?} b = {b}: {other:?}"),
            }
        }
        assert!((through - 1.0).abs() < 1e-6, "{shape:?}: {through}");
    }
}

/// A traveller falling freely along the axis goes straight through at the
/// speed they started with: clocks run alike everywhere, so nothing pulls.
#[test]
fn a_traveller_coasts_through() {
    let w = wormhole(FILM, WormholeSide::Near);
    let provider = Analytic::Wormhole(w).provider(TracingDirection::ForwardTimelike);
    let limits = geodesic::Limits {
        t_end: Some(20.0),
        ..job(w, 6.0, 500.0).limits()
    };
    let speed: f64 = 0.5;
    let gamma = 1.0 / (1.0 - speed * speed).sqrt();
    let start = RayState {
        x: [0.0, 6.0, 0.0, 0.0],
        k: [gamma, -gamma * speed, 0.0, 0.0],
    };
    let trace = integrate(&provider, start, Kind::Timelike, &limits, |_| {});
    assert_eq!(trace.class, TerminationClass::Active);
    // 10 units along: 5 to the throat, 5 beyond it.
    assert!((trace.state.x[1] + 6.0).abs() < 1e-9, "{:?}", trace.state);
    assert!((spatial_norm(&trace.state.k) - gamma * speed).abs() < 1e-9);
    assert!(
        provider
            .change_sheet(&trace.state.x, &trace.state.k)
            .is_none()
    );
}
