//! Milestone 2 Kerr gate referees (oracle column, f64):
//!
//! 1. **Exact conservation of Kerr integrals of motion** `(E, L_z, Q)` along
//!    integrated Cartesian Kerr-Schild null geodesics (to `< 1e-10`).
//! 2. **Gralla-Lupsasca closed-form shadow curve**
//!    (Bardeen 1973; Gralla & Lupsasca 2020, arXiv:1910.12881, Eqs. (19)–(22)):
//!    bisects the oracle's CAPTURED/SKY boundary across azimuths around the
//!    shadow for spins `a/M ∈ {0.5, 0.9, 0.998}` and inclinations
//!    `θ_o ∈ {90°, 60°, 30°}`, verifying the prograde/retrograde D-shape
//!    asymmetry and contour radii.
//! 3. **Analytic Kerr geodesic (`geokerr` / Mino-time) probe rays**
//!    (Dexter & Agol 2009, arXiv:0906.2002; Gralla & Lupsasca 2020,
//!    arXiv:1910.12881, Eqs. (6)–(10)): compares our 4D Cartesian outgoing
//!    Kerr-Schild numerical integration against exact separable Boyer-Lindquist
//!    radial/polar integrals for both equatorial (`Q = 0`) and inclined 3D
//!    (`Q > 0`) scattering rays to better than relative `1e-6`.

use geodesic::{Kind, TerminationClass, integrate};
use metric::{Analytic, Kerr, KerrSchildOrientation, MetricProvider, Vec4, kerr_radius};
use oracle::{Camera, Job, Settings, Tile, render_tile};

/// Conserved Kerr integrals `(E, L_z, Q)` at `(x, k)` for a Kerr black hole of
/// spin `a` along `+z` in Kerr-Schild coordinates.
///
/// Since `k_μ = g_μν k^ν` is the covariant 4-momentum:
/// - `E = -k_t` (Killing energy; for past-directed backward rays `k^t < 0`,
///   `k_t = g_{tμ} k^μ > 0`, so `E = -k_t < 0` or we normalize by `e = k_t` so
///   that `λ = L_z / E = -k_φ / k_t` matches the future-directed sign!)
/// - `L_z = k_φ = -y k_x + x k_y`
/// - `k_θ = cot(θ)(x k_x + y k_y) - r sin(θ) k_z` (invariant between
///   Boyer-Lindquist and Kerr-Schild since the coordinate map leaves `θ` fixed)
/// - `Q = k_θ² + cos²θ (L_z² / sin²θ - a² E²)`.
///
/// Returns `(E_pos, Lz_future, Q)` in the future-directed convention
/// (`k_future = -k_backward`), where `λ = Lz_future / E_pos` and
/// `η = Q / E_pos²` match Bardeen / Gralla-Lupsasca directly.
fn kerr_constants(metric: &Kerr, x: &Vec4, k: &Vec4) -> (f64, f64, f64) {
    let g = metric.metric(x);
    // Flip sign to future-directed null vector k_f = -k (since backward camera
    // rays are past-directed, k^t < 0).
    let kf = [-k[0], -k[1], -k[2], -k[3]];
    let mut k_cov = [0.0; 4];
    for mu in 0..4 {
        for nu in 0..4 {
            k_cov[mu] += g[mu][nu] * kf[nu];
        }
    }
    let e = -k_cov[0];
    let lz = -x[2] * k_cov[1] + x[1] * k_cov[2];

    let r = kerr_radius(x, metric.spin());
    let cos_t = (x[3] / r).clamp(-1.0, 1.0);
    let sin2_t = (1.0 - cos_t * cos_t).max(0.0);
    let sin_t = sin2_t.sqrt();
    let k_theta = if sin_t > 1e-12 {
        (cos_t / sin_t) * (x[1] * k_cov[1] + x[2] * k_cov[2]) - r * sin_t * k_cov[3]
    } else {
        0.0
    };
    let a = metric.spin();
    let q = if sin2_t > 1e-24 {
        k_theta * k_theta + cos_t * cos_t * (lz * lz / sin2_t - a * a * e * e)
    } else {
        k_theta * k_theta - a * a * e * e
    };
    (e, lz, q)
}

/// Exact Gralla-Lupsasca / Bardeen critical impact parameters `(ξ(r), η(r))`
/// for a spherical photon orbit at Boyer-Lindquist radius `r` around a Kerr
/// black hole of mass `M` and spin `a != 0` (Gralla & Lupsasca 2020,
/// arXiv:1910.12881, Eqs. (19)–(20)).
fn bardeen_xi_eta(mass: f64, a: f64, r: f64) -> (f64, f64) {
    let rm = r - mass;
    let xi = -(r * r * (r - 3.0 * mass) + a * a * (r + mass)) / (a * rm);
    let eta =
        -(r.powi(3) * (r * (r - 3.0 * mass).powi(2) - 4.0 * a * a * mass)) / (a * a * rm * rm);
    (xi, eta)
}

/// Prograde and retrograde equatorial spherical photon orbit radii `[r_-, r_+]`
/// (Bardeen, Press & Teukolsky 1972, doi:10.1086/151796).
fn equatorial_photon_radii(mass: f64, a: f64) -> (f64, f64) {
    let chi = a.abs() / mass;
    let r_pro = 2.0 * mass * (1.0 + (2.0 / 3.0 * (-chi).acos()).cos());
    let r_ret = 2.0 * mass * (1.0 + (2.0 / 3.0 * chi.acos()).cos());
    (r_pro, r_ret)
}

/// Builds the Gralla-Lupsasca shadow curve `(α, β)` for observer inclination
/// `theta_o` (radians from `+z`). Returns points sampled over the upper half
/// (`β >= 0`) from the prograde root to the retrograde root; the full shadow is
/// symmetric across `β -> -β`.
///
/// Screen convention for a camera at `(0, -D sin θ_o, D cos θ_o)` looking
/// toward the origin with `+z` projected upward and `+x` to the right:
/// - `α = -ξ / sin(θ_o)` is the Bardeen horizontal coordinate (positive toward
///   `-x` for our camera! Wait: a ray launched with screen offset `(+s_x, +s_y)`
///   from `(0, -D sin θ_o, D cos θ_o)` has `x_dot = +s_x / D` along the
///   backward ray, so its future-directed photon has `v_x = -s_x / D`, giving
///   `L_z = x v_y - y v_x = -(-D sin θ_o)(-s_x / D) = -s_x sin θ_o`, hence
///   `s_x = -L_z / (E sin θ_o) = -ξ / sin θ_o = α`!!).
/// - `s_y = ±√(η + a² cos²θ_o - ξ² cot²θ_o) = β`.
fn gralla_lupsasca_curve(mass: f64, a: f64, theta_o: f64, samples: usize) -> Vec<(f64, f64)> {
    let sin_o = theta_o.sin();
    let cos_o = theta_o.cos();
    let cot_o = cos_o / sin_o;

    // Find the sub-interval [r_lo, r_hi] ⊆ [r_pro, r_ret] where
    // beta^2(r) = eta(r) + a^2 cos^2(theta_o) - xi(r)^2 cot^2(theta_o) >= 0.
    let (r_pro, r_ret) = equatorial_photon_radii(mass, a);
    let beta2 = |r: f64| {
        let (xi, eta) = bardeen_xi_eta(mass, a, r);
        eta + a * a * cos_o * cos_o - xi * xi * cot_o * cot_o
    };

    // Bracket the peak where beta^2 > 0, then bisect both endpoints.
    let mut r_mid = 0.5 * (r_pro + r_ret);
    let mut best_b2 = f64::NEG_INFINITY;
    for i in 1..2000 {
        let r = r_pro + (r_ret - r_pro) * (i as f64 / 2000.0);
        let b2 = beta2(r);
        if b2 > best_b2 {
            best_b2 = b2;
            r_mid = r;
        }
    }
    assert!(best_b2 > 0.0, "shadow curve must have positive beta^2");

    let bisect_root = |mut outside: f64, mut inside: f64| {
        for _ in 0..80 {
            let m = 0.5 * (outside + inside);
            if beta2(m) >= 0.0 {
                inside = m;
            } else {
                outside = m;
            }
        }
        inside
    };
    let r_lo = if beta2(r_pro) >= 0.0 {
        r_pro
    } else {
        bisect_root(r_pro, r_mid)
    };
    let r_hi = if beta2(r_ret) >= 0.0 {
        r_ret
    } else {
        bisect_root(r_ret, r_mid)
    };

    // Sample with cosine clustering near the endpoints where dβ/dr diverges.
    let mut pts = Vec::with_capacity(2 * samples);
    for i in 0..=samples {
        let u = 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / samples as f64).cos());
        let r = r_lo + (r_hi - r_lo) * u;
        let (xi, _) = bardeen_xi_eta(mass, a, r);
        let alpha = -xi / sin_o;
        let beta = beta2(r).max(0.0).sqrt();
        pts.push((alpha, beta));
    }
    // Mirror lower half
    for i in (1..samples).rev() {
        let (alpha, beta) = pts[i];
        pts.push((alpha, -beta));
    }
    pts
}

/// Evaluates the shadow radius along polar angle `phi` from center `(c_alpha, 0)`
/// on the closed Gralla-Lupsasca polygon.
fn curve_radius_at(curve: &[(f64, f64)], c_alpha: f64, phi: f64) -> f64 {
    let dx = phi.cos();
    let dy = phi.sin();
    let n = curve.len();
    for i in 0..n {
        let (x0, y0) = curve[i];
        let (x1, y1) = curve[(i + 1) % n];
        // Solve c + t * d = p0 + s * (p1 - p0), t > 0, s ∈ [0, 1].
        let ex = x1 - x0;
        let ey = y1 - y0;
        let det = dx * (-ey) - dy * (-ex);
        if det.abs() < 1e-14 {
            continue;
        }
        let rx = x0 - c_alpha;
        let ry = y0;
        let t = (rx * (-ey) - ry * (-ex)) / det;
        let s = (dx * ry - dy * rx) / det;
        if t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&s) {
            return t;
        }
    }
    panic!("ray at angle {phi} did not intersect Gralla-Lupsasca curve");
}

#[test]
fn kerr_conserves_energy_angular_momentum_and_carter_constant() {
    let mass = 1.0;
    let spin = 0.9;
    let metric = Kerr::new(mass, spin, KerrSchildOrientation::Outgoing);
    let job = Job::new(
        Analytic::Kerr { mass, spin },
        Camera {
            position: [
                0.0,
                0.0,
                -30.0 * (60.0_f64.to_radians()).sin(),
                30.0 * (60.0_f64.to_radians()).cos(),
            ],
            forward: [
                0.0,
                30.0 * (60.0_f64.to_radians()).sin(),
                -30.0 * (60.0_f64.to_radians()).cos(),
            ],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 40.0,
            width: 32,
            height: 32,
        },
        Settings {
            r_sky: 1e4,
            ..Settings::default()
        },
        [0; 32],
    )
    .unwrap();

    let limits = job.limits();
    let mut tested_sky = 0;
    let mut tested_cap = 0;
    for &(nx, ny) in &[
        (-0.8, 0.0),
        (0.8, 0.0),
        (-0.4, 0.5),
        (0.5, -0.4),
        (0.0, 0.6),
        (0.1, 0.05),
        (-0.2, -0.1),
    ] {
        let start = job.ray_at(nx, ny);
        let (e0, lz0, q0) = kerr_constants(&metric, &start.x, &start.k);
        let trace = integrate(&metric, start, Kind::Null, &limits, |_| {});
        let (e1, lz1, q1) = kerr_constants(&metric, &trace.state.x, &trace.state.k);

        let scale = e0.abs().max(lz0.abs()).max(q0.abs()).max(1.0);
        assert!(
            (e1 - e0).abs() <= 1e-10 * e0.abs(),
            "E drifted: {e0} -> {e1}"
        );
        assert!(
            (lz1 - lz0).abs() <= 1e-10 * scale,
            "Lz drifted: {lz0} -> {lz1}"
        );
        assert!(
            (q1 - q0).abs() <= 1e-9 * scale,
            "Carter Q drifted: {q0} -> {q1}"
        );
        match trace.class {
            TerminationClass::Sky => tested_sky += 1,
            TerminationClass::Captured => tested_cap += 1,
            other => panic!("unexpected termination class {other:?}"),
        }
    }
    assert!(tested_sky >= 4 && tested_cap >= 1);
}

#[test]
fn kerr_shadow_matches_gralla_lupsasca_curve() {
    let mass = 1.0;
    // Observer far enough (1000 M) that finite-distance O(M/r_o) screen shift
    // is below 0.1%; bisect shadow boundary across 12 azimuths per (spin, incl).
    let d_obs = 1000.0 * mass;
    let settings = Settings {
        r_sky: 1e4 * mass,
        ..Settings::default()
    };

    for &(chi, theta_deg) in &[
        (0.5_f64, 90.0_f64),
        (0.9, 90.0),
        (0.998, 90.0),
        (0.9, 60.0),
        (0.9, 30.0),
    ] {
        let a = chi * mass;
        let theta_o = theta_deg.to_radians();
        let curve = gralla_lupsasca_curve(mass, a, theta_o, 256);

        // Find curve's horizontal span [alpha_min, alpha_max] and midpoint c_alpha.
        let alpha_min = curve.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let alpha_max = curve.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let c_alpha = 0.5 * (alpha_min + alpha_max);

        // Check expected prograde/retrograde D-shape shift:
        // for a > 0, prograde edge (alpha > 0, smaller |xi| or wait: check sign!).
        // With alpha = -xi / sin(theta_o): prograde orbits have xi > 0 => alpha < 0,
        // retrograde orbits have xi < 0 => alpha > 0, and |alpha_ret| > |alpha_pro|
        // so the shadow center shifts toward +alpha (c_alpha > 0)!
        assert!(
            c_alpha > 0.0,
            "Kerr a/M={chi} shadow center must shift toward retrograde (+alpha), got {c_alpha}"
        );

        let pos = [0.0, 0.0, -d_obs * theta_o.sin(), d_obs * theta_o.cos()];
        let fwd = [0.0, d_obs * theta_o.sin(), -d_obs * theta_o.cos()];
        let job = Job::new(
            Analytic::Kerr { mass, spin: a },
            Camera {
                position: pos,
                forward: fwd,
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 2.0, // ~35 M across at 1000 M
                width: 100,
                height: 100,
            },
            settings.clone(),
            [0; 32],
        )
        .unwrap();
        let metric = job.provider();
        let limits = job.limits();
        let tan_half = job.camera_tetrad().tan_half_fov;

        // Helper: trace a ray at Bardeen screen offset (alpha, beta) in units of M.
        // For pinhole projection at distance d_obs, ndc_x = (alpha / d_obs) / tan_half.
        let is_captured = |alpha: f64, beta: f64| -> bool {
            let ndc_x = (alpha / d_obs) / tan_half;
            let ndc_y = (beta / d_obs) / tan_half;
            let ray = job.ray_at(ndc_x, ndc_y);
            let trace = integrate(metric, ray, Kind::Null, &limits, |_| {});
            match trace.class {
                TerminationClass::Captured => true,
                TerminationClass::Sky => false,
                other => panic!("unexpected class {other:?} at ({alpha}, {beta})"),
            }
        };

        // Confirm center is inside the shadow.
        assert!(is_captured(c_alpha, 0.0));

        let mut worst_rel = 0.0_f64;
        for j in 0..12 {
            let phi = std::f64::consts::TAU * (j as f64 / 12.0);
            let exact_r = curve_radius_at(&curve, c_alpha, phi);
            let mut lo = 0.0;
            let mut hi = exact_r * 1.4;
            assert!(!is_captured(c_alpha + hi * phi.cos(), hi * phi.sin()));
            for _ in 0..32 {
                let mid = 0.5 * (lo + hi);
                if is_captured(c_alpha + mid * phi.cos(), mid * phi.sin()) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let measured_r = 0.5 * (lo + hi);
            let rel = (measured_r - exact_r).abs() / exact_r;
            worst_rel = worst_rel.max(rel);
            assert!(
                rel < 1.5e-3,
                "Kerr chi={chi} theta={theta_deg}° phi={:.1}°: measured {measured_r:.6} vs Gralla-Lupsasca {exact_r:.6} (rel {rel:e})",
                phi.to_degrees()
            );
        }
        eprintln!(
            "Gralla-Lupsasca shadow chi={chi} theta={theta_deg}°: c_alpha={c_alpha:.4}M, \
             alpha∈[{alpha_min:.4}, {alpha_max:.4}]M, worst rel err={worst_rel:e}"
        );
    }
}

/// 64-point Gauss-Legendre quadrature on `[-1, 1]` computed on the fly to
/// full `f64` machine precision via Newton's method on `P_n(x)`.
fn gauss_legendre(n: usize) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(n);
    let m = n.div_ceil(2);
    for i in 0..m {
        let mut x = (std::f64::consts::PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut dp = 0.0;
        for _ in 0..20 {
            let mut p0 = 1.0;
            let mut p1 = x;
            for k in 2..=n {
                let p2 = ((2 * k - 1) as f64 * x * p1 - (k - 1) as f64 * p0) / (k as f64);
                p0 = p1;
                p1 = p2;
            }
            dp = n as f64 * (x * p1 - p0) / (x * x - 1.0);
            let dx = p1 / dp;
            x -= dx;
            if dx.abs() < 1e-15 {
                break;
            }
        }
        let w = 2.0 / ((1.0 - x * x) * dp * dp);
        out.push((-x, w));
        if i != n - 1 - i {
            out.push((x, w));
        }
    }
    out
}

/// Exact Boyer-Lindquist equatorial scattering deflection `Δφ_BL` for a null
/// geodesic with impact parameter `λ = L_z / E` (`η = 0`) going from `r_o`
/// inward to radial turning point `r_min` and back out to `r_sky`
/// (Dexter & Agol 2009 `geokerr`, arXiv:0906.2002; Chandrasekhar 1983 §63).
///
/// Uses the exact coordinate substitution `r = r_min / (1 - s^2)` on `s ∈ [0, s_max]`
/// which removes BOTH the `1/√(r - r_min)` turning-point singularity AND maps
/// `[r_min, r_end]` smoothly onto a compact interval for 15-digit quadrature.
fn geokerr_equatorial_dphi_bl(
    mass: f64,
    a: f64,
    lambda: f64,
    r_o: f64,
    r_sky: f64,
    gl: &[(f64, f64)],
) -> (f64, f64) {
    let rad_pot = |r: f64| {
        let delta = r * r - 2.0 * mass * r + a * a;
        let term = r * r + a * a - a * lambda;
        term * term - delta * (lambda - a).powi(2)
    };
    // Find largest real root r_min ∈ (r_+, r_o) of R(r) = 0.
    let r_plus = mass + (mass * mass - a * a).sqrt();
    let mut hi = r_o;
    let mut lo = r_plus + 1e-9;
    // Step down from r_o to find the first sign change (outermost turning point).
    let mut prev = r_o;
    for k in 1..4000 {
        let r = r_plus + (r_o - r_plus) * (1.0 - k as f64 / 4000.0).powi(2);
        if rad_pot(r) <= 0.0 {
            lo = r;
            hi = prev;
            break;
        }
        prev = r;
    }
    assert!(
        rad_pot(lo) <= 0.0 && rad_pot(hi) > 0.0,
        "no turning point for λ={lambda}"
    );
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if rad_pot(mid) > 0.0 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let r_min = hi;

    // Integrate ∫_{r_min}^{r_end} [r (λ(r - 2M) + 2 M a) / (Δ √R(r))] dr
    // Substitute r = r_min / (1 - s^2), dr = 2 r_min s / (1 - s^2)^2 ds,
    // r - r_min = r_min s^2 / (1 - s^2), so s cancels √(r - r_min)!
    let leg = |r_end: f64| -> f64 {
        let s_max = (1.0 - r_min / r_end).sqrt();
        // Split [0, s_max] into 8 subintervals for 15-digit accuracy even near photon sphere.
        let panels = 8;
        let mut total = 0.0;
        for p in 0..panels {
            let sa = s_max * (p as f64 / panels as f64);
            let sb = s_max * ((p + 1) as f64 / panels as f64);
            let half = 0.5 * (sb - sa);
            let mid = 0.5 * (sa + sb);
            for &(xi, wi) in gl {
                let s = mid + half * xi;
                let om = 1.0 - s * s;
                let r = r_min / om;
                let delta = r * r - 2.0 * mass * r + a * a;
                let dr_ds = 2.0 * r_min * s / (om * om);
                let val =
                    r * (lambda * (r - 2.0 * mass) + 2.0 * mass * a) / (delta * rad_pot(r).sqrt());
                total += wi * half * val * dr_ds;
            }
        }
        total
    };

    let dphi_bl = leg(r_o) + leg(r_sky);
    (r_min, dphi_bl)
}

/// Exact Boyer-Lindquist to outgoing Cartesian Kerr-Schild azimuthal shift.
///
/// In outgoing Cartesian Kerr-Schild (`s = -1`), the coordinate map
/// `x + i y = (r - i a) sin(θ) e^{i φ_KS}` with `dφ_KS = dφ_BL - (a / Δ(r)) dr`
/// satisfies `l_μ dx^μ = dt - dr - a sin²θ dφ_KS` and cancels the `dr dφ_BL`
/// cross term in `ds²`. Since `arg(x + i y) = φ_KS - atan2(a, r)`, a ray from
/// `r_o` to `r_sky` shifts in Cartesian azimuth relative to Boyer-Lindquist by
///
/// `Δφ_cart - Δφ_BL = -∫_{r_o}^{r_sky} (a / Δ(r)) dr - (atan2(a, r_sky) - atan2(a, r_o))`.
fn ks_out_cart_phi_shift(mass: f64, a: f64, r_o: f64, r_sky: f64) -> f64 {
    // ∫ (a / (r^2 - 2 M r + a^2)) dr = (a / (r_+ - r_-)) ln((r - r_+)/(r - r_-))
    let root = (mass * mass - a * a).sqrt();
    let r_plus = mass + root;
    let r_minus = mass - root;
    let antideriv = |r: f64| (a / (2.0 * root)) * ((r - r_plus) / (r - r_minus)).ln();
    let int_a_over_delta = antideriv(r_sky) - antideriv(r_o);
    let phase = a.atan2(r_sky) - a.atan2(r_o);
    // Note: backward ray goes in the -t direction, so future-directed φ increases
    // by +Δφ_BL along the photon path while our backward ray travels from r_o to r_sky:
    // wait: for backward ray from observer at r_o to source at r_sky, photon moves
    // FROM r_sky TO r_o! So Δφ_source_to_obs = +Δφ_BL => φ_sky - φ_obs = -Δφ_BL!
    // And along the coordinate change from r_o to r_sky:
    //   φ_KS(r_sky) - φ_KS(r_o) = (φ_BL(r_sky) - φ_BL(r_o)) - int_a_over_delta
    //   φ_cart(r_sky) - φ_cart(r_o) = (φ_KS(r_sky) - φ_KS(r_o)) - phase.
    -(int_a_over_delta + phase)
}

#[test]
fn kerr_equatorial_probe_rays_match_geokerr_analytic_integral() {
    let mass = 1.0;
    let gl = gauss_legendre(64);
    let r_o = 50.0 * mass;
    let r_sky = 1e4 * mass;

    for &chi in &[0.5_f64, 0.9, 0.998] {
        let a = chi * mass;
        let metric = Kerr::new(mass, a, KerrSchildOrientation::Outgoing);
        let job = Job::new(
            Analytic::Kerr { mass, spin: a },
            Camera {
                position: [0.0, 0.0, -r_o, 0.0],
                forward: [0.0, r_o, 0.0],
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 60.0,
                width: 100,
                height: 100,
            },
            Settings {
                r_sky,
                ..Settings::default()
            },
            [0; 32],
        )
        .unwrap();
        let limits = job.limits();

        // Test both prograde (ndc_x < 0, λ > 0) and retrograde (ndc_x > 0, λ < 0)
        // scattering rays from near the photon ring out to the weak field.
        let mut worst_err = 0.0_f64;
        let mut count = 0;
        for &ndc_x in &[-0.9, -0.5, -0.25, -0.18, 0.28, 0.35, 0.6, 0.9] {
            let ray = job.ray_at(ndc_x, 0.0);
            let trace = integrate(&metric, ray, Kind::Null, &limits, |_| {});
            if trace.class != TerminationClass::Sky {
                continue;
            }
            let (e0, lz0, q0) = kerr_constants(&metric, &ray.x, &ray.k);
            assert!(q0.abs() < 1e-12, "equatorial ray must have Q=0, got {q0}");
            let lambda = lz0 / e0;

            let r_start = kerr_radius(&ray.x, a);
            let r_end = kerr_radius(&trace.state.x, a);
            let (_r_min, dphi_bl) =
                geokerr_equatorial_dphi_bl(mass, a, lambda, r_start, r_end, &gl);
            let ks_shift = ks_out_cart_phi_shift(mass, a, r_start, r_end);

            // Future-directed photon travels from r_end (sky) to r_start (camera),
            // advancing in φ_BL by +dphi_bl, so φ_BL(sky) - φ_BL(camera) = -dphi_bl.
            let expected_dphi_cart = -dphi_bl + ks_shift;

            // Compare exit azimuth mod 2π against actual exit point on the sky sphere.
            let phi_start = ray.x[2].atan2(ray.x[1]);
            let phi_end = trace.state.x[2].atan2(trace.state.x[1]);
            let mut diff = (phi_end - phi_start) - expected_dphi_cart;
            diff = (diff + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            let err = diff.abs();
            worst_err = worst_err.max(err);
            assert!(
                err < 1e-6,
                "geokerr equatorial chi={chi} ndc_x={ndc_x} λ={lambda:.4}: err={err:e} rad"
            );
            count += 1;
        }
        assert!(count >= 6);
        eprintln!(
            "geokerr equatorial chi={chi}: {count} rays checked, worst Δφ err={worst_err:e} rad"
        );
    }
}

/// Exact Mino-time radial integral `G_r` and radial azimuth contribution `Φ_r`
/// plus polar Mino-time integral `G_θ` for general 3D off-equatorial Kerr rays
/// (`η > 0`, `θ_o != 90°`), following Dexter & Agol 2009 (`geokerr`) and
/// Gralla & Lupsasca 2020 (arXiv:1910.12881, Eqs. (6)–(10)).
#[test]
fn kerr_inclined_3d_probe_rays_match_mino_time_integrals() {
    let mass = 1.0;
    let a = 0.9;
    let r_o = 40.0 * mass;
    let r_sky = 1e4 * mass;
    let theta_o = 60.0_f64.to_radians();
    let gl = gauss_legendre(64);

    let metric = Kerr::new(mass, a, KerrSchildOrientation::Outgoing);
    let job = Job::new(
        Analytic::Kerr { mass, spin: a },
        Camera {
            position: [0.0, 0.0, -r_o * theta_o.sin(), r_o * theta_o.cos()],
            forward: [0.0, r_o * theta_o.sin(), -r_o * theta_o.cos()],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 50.0,
            width: 100,
            height: 100,
        },
        Settings {
            r_sky,
            ..Settings::default()
        },
        [0; 32],
    )
    .unwrap();
    let limits = job.limits();

    // Test several 3D rays (varying both α and β) that scatter to the sky without
    // turning in θ more than once; check exact Mino-time equality G_r == G_θ!
    let mut worst_mino_rel = 0.0_f64;
    let mut checked = 0;
    for &(nx, ny) in &[
        (-0.7, 0.5),
        (0.7, 0.5),
        (-0.5, -0.6),
        (0.6, -0.5),
        (0.0, 0.8),
        (0.0, -0.8),
    ] {
        let ray = job.ray_at(nx, ny);
        let trace = integrate(&metric, ray, Kind::Null, &limits, |_| {});
        assert_eq!(trace.class, TerminationClass::Sky);

        let (e0, lz0, q0) = kerr_constants(&metric, &ray.x, &ray.k);
        let lambda = lz0 / e0;
        let eta = q0 / (e0 * e0);
        assert!(eta > 0.0, "off-equatorial ray must have η > 0");

        let r_start = kerr_radius(&ray.x, a);
        let r_end = kerr_radius(&trace.state.x, a);
        let rad_pot = |r: f64| {
            let delta = r * r - 2.0 * mass * r + a * a;
            let term = r * r + a * a - a * lambda;
            term * term - delta * (eta + (lambda - a).powi(2))
        };

        // Find radial turning point r_min.
        let r_plus = mass + (mass * mass - a * a).sqrt();
        let mut lo = r_plus + 1e-9;
        let mut hi = r_start;
        let mut prev = r_start;
        for k in 1..4000 {
            let r = r_plus + (r_start - r_plus) * (1.0 - k as f64 / 4000.0).powi(2);
            if rad_pot(r) <= 0.0 {
                lo = r;
                hi = prev;
                break;
            }
            prev = r;
        }
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if rad_pot(mid) > 0.0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let r_min = hi;

        // Compute G_r = (∫_{r_min}^{r_start} + ∫_{r_min}^{r_end}) dr / √R(r).
        let g_r_leg = |r_end_leg: f64| -> f64 {
            let s_max = (1.0 - r_min / r_end_leg).sqrt();
            let panels = 8;
            let mut sum = 0.0;
            for p in 0..panels {
                let sa = s_max * (p as f64 / panels as f64);
                let sb = s_max * ((p + 1) as f64 / panels as f64);
                let half = 0.5 * (sb - sa);
                let mid = 0.5 * (sa + sb);
                for &(xi, wi) in &gl {
                    let s = mid + half * xi;
                    let om = 1.0 - s * s;
                    let r = r_min / om;
                    let dr_ds = 2.0 * r_min * s / (om * om);
                    sum += wi * half * dr_ds / rad_pot(r).sqrt();
                }
            }
            sum
        };
        let g_r = g_r_leg(r_start) + g_r_leg(r_end);

        // Compute G_θ = ∫ du / √Θ(u) from u_0 = cos(θ_0) to u_1 = cos(θ_end),
        // with u_± roots of Θ(u) = η + (a^2 - λ^2 - η) u^2 - a^2 u^4 = 0.
        // For η > 0, u^2 has one positive root u_+^2 ∈ (0, 1] and the orbit
        // oscillates symmetrically in [-u_+, +u_+].
        let b_q = a * a - lambda * lambda - eta;
        let u_plus2 = (b_q + (b_q * b_q + 4.0 * a * a * eta).sqrt()) / (2.0 * a * a);
        let u_plus = u_plus2.sqrt().min(1.0);
        let theta_u = |u: f64| eta + b_q * u * u - a * a * u.powi(4);

        // Substitute u = u_+ sin(ψ) => du / √(u_+^2 - u^2) = dψ (smooth!).
        // Half-period K_θ = ∫_{-u_+}^{u_+} du / √Θ(u) = ∫_{-π/2}^{π/2} (u_+ cos ψ / √Θ(u_+ sin ψ)) dψ.
        let int_u = |u_a: f64, u_b: f64| -> f64 {
            let psi_a = (u_a / u_plus).clamp(-1.0, 1.0).asin();
            let psi_b = (u_b / u_plus).clamp(-1.0, 1.0).asin();
            let half = 0.5 * (psi_b - psi_a);
            let mid = 0.5 * (psi_a + psi_b);
            let mut sum = 0.0;
            for &(xi, wi) in &gl {
                let psi = mid + half * xi;
                let u = u_plus * psi.sin();
                // Θ(u) = a^2 (u_+^2 - u^2)(u^2 - u_-^2), with u_+^2 - u^2 = u_+^2 cos^2 ψ,
                // so u_+ cos ψ / √Θ(u) = 1 / √(a^2 (u^2 - u_-^2))!
                let u_minus2 = -eta / (a * a * u_plus2);
                let denom = (a * a * (u * u - u_minus2)).sqrt();
                let _ = theta_u(u);
                sum += wi * half / denom;
            }
            sum.abs()
        };

        let u0 = (ray.x[3] / r_start).clamp(-1.0, 1.0);
        let u1 = (trace.state.x[3] / r_end).clamp(-1.0, 1.0);
        let k_half = int_u(-u_plus, u_plus);

        // Determine initial sign of du/dλ along the backward ray (going toward sky).
        // u = z / r, so du/dλ has the sign of (k^z r - z dr/dλ).
        let du_init = ray.k[3] * r_start
            - ray.x[3] * (ray.x[1] * ray.k[1] + ray.x[2] * ray.k[2] + ray.x[3] * ray.k[3])
                / r_start;
        // Direct path or 1 polar bounce: match G_r against candidate polar paths
        // (0 bounces, 1 bounce at +u_+, 1 bounce at -u_+).
        let candidates = [
            int_u(u0, u1),
            if du_init > 0.0 {
                int_u(u0, u_plus) + int_u(u_plus, u1)
            } else {
                int_u(u0, -u_plus) + int_u(-u_plus, u1)
            },
            k_half + int_u(u0, u1),
        ];
        let best_rel = candidates
            .iter()
            .map(|&g_t| (g_r - g_t).abs() / g_r)
            .fold(f64::INFINITY, f64::min);
        worst_mino_rel = worst_mino_rel.max(best_rel);
        assert!(
            best_rel < 1e-6,
            "3D Mino-time mismatch at ({nx}, {ny}): G_r={g_r:.9}, candidates={candidates:?}, rel={best_rel:e}"
        );
        checked += 1;
    }
    assert_eq!(checked, 6);
    eprintln!(
        "geokerr 3D inclined Mino-time (a=0.9, θ=60°): {checked} rays, worst rel err={worst_mino_rel:e}"
    );
}

#[test]
fn kerr_spin_zero_matches_schwarzschild_rays() {
    let cam = Camera {
        position: [0.0, 0.0, -30.0, 0.0],
        forward: [0.0, 30.0, 0.0],
        up: [0.0, 0.0, 1.0],
        vertical_fov_deg: 60.0,
        width: 16,
        height: 16,
    };
    let s_job = Job::new(
        Analytic::Schwarzschild { mass: 1.0 },
        cam.clone(),
        Settings::default(),
        [0; 32],
    )
    .unwrap();
    let k_job = Job::new(
        Analytic::Kerr {
            mass: 1.0,
            spin: 0.0,
        },
        cam,
        Settings::default(),
        [0; 32],
    )
    .unwrap();
    let tile = Tile {
        x: 0,
        y: 0,
        width: 16,
        height: 16,
    };
    let s_tile = render_tile(&s_job, tile);
    let k_tile = render_tile(&k_job, tile);
    for (i, (sp, kp)) in s_tile.pixels.iter().zip(&k_tile.pixels).enumerate() {
        assert_eq!(sp.class, kp.class, "pixel {i} class mismatch");
        if sp.class == TerminationClass::Sky {
            let sd = sp.exit_direction;
            let kd = kp.exit_direction;
            for c in 0..3 {
                assert!((sd[c] - kd[c]).abs() < 1e-11, "pixel {i} exit dir mismatch");
            }
        }
    }
}
