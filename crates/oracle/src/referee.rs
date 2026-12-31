//! Closed-form Schwarzschild referees for the oracle (milestone-1 gate).
//!
//! Units: G = c = 1, mass `m`. For an equatorial null ray with impact
//! parameter b = L/E, u = 1/r obeys (du/dφ)² = P(u) with
//! P(u) = 1/b² − u² + 2m u³. The total swept azimuth from infinity to
//! infinity is π + α, where α is the deflection angle.

use std::f64::consts::PI;

/// The critical impact parameter b_c = 3√3 m.
pub fn critical_impact_parameter(m: f64) -> f64 {
    3.0 * 3f64.sqrt() * m
}

/// Periapsis radius r₀ of a ray with impact parameter `b` > b_c: the largest
/// root of r³ − b² r + 2m b² = 0, r₀ = (2b/√3) cos(⅓ arccos(−b_c/b)).
/// `None` for b ≤ b_c (the ray is captured).
pub fn periapsis(b: f64, m: f64) -> Option<f64> {
    let bc = critical_impact_parameter(m);
    if !(b > bc) {
        return None;
    }
    Some(2.0 * b / 3f64.sqrt() * libm::cos(libm::acos(-bc / b) / 3.0))
}

/// Carlson's symmetric elliptic integral R_F(x, y, z) by the duplication
/// theorem (Carlson 1995, Numer. Algorithms 10, 13), to full f64 precision.
/// NaN outside its domain (finite, non-negative arguments with at most one
/// zero), so a broken referee input fails a test instead of hanging it.
pub fn carlson_rf(x: f64, y: f64, z: f64) -> f64 {
    let args = [x, y, z];
    let in_domain = args.iter().all(|v| v.is_finite() && *v >= 0.0)
        && args.iter().filter(|v| **v == 0.0).count() <= 1;
    if !in_domain {
        return f64::NAN;
    }
    let (mut x, mut y, mut z) = (x, y, z);
    // Each duplication shrinks the spread fourfold; 100 is far beyond what
    // any f64 input needs.
    for _ in 0..100 {
        let a = (x + y + z) / 3.0;
        let dx = 1.0 - x / a;
        let dy = 1.0 - y / a;
        let dz = 1.0 - z / a;
        if dx.abs().max(dy.abs()).max(dz.abs()) < 1e-3 {
            let e2 = dx * dy - dz * dz;
            let e3 = dx * dy * dz;
            return (1.0 - e2 / 10.0 + e3 / 14.0 + e2 * e2 / 24.0 - 3.0 * e2 * e3 / 44.0)
                / a.sqrt();
        }
        let (sx, sy, sz) = (x.sqrt(), y.sqrt(), z.sqrt());
        let lambda = sx * sy + sy * sz + sz * sx;
        x = 0.25 * (x + lambda);
        y = 0.25 * (y + lambda);
        z = 0.25 * (z + lambda);
    }
    f64::NAN
}

/// Complete elliptic integral of the first kind K(m), parameter m = k².
pub fn elliptic_k(m: f64) -> f64 {
    carlson_rf(0.0, 1.0 - m, 1.0)
}

/// Incomplete elliptic integral of the first kind F(φ | m), parameter m = k².
pub fn elliptic_f(phi: f64, m: f64) -> f64 {
    let s = libm::sin(phi);
    let c = libm::cos(phi);
    s * carlson_rf(c * c, 1.0 - m * s * s, 1.0)
}

/// Darwin's exact deflection angle of a Schwarzschild null ray (Darwin 1959,
/// Proc. R. Soc. A 249, 180): with periapsis r₀,
/// Q² = (r₀ − 2m)(r₀ + 6m), k² = (Q − r₀ + 6m)/(2Q),
/// sin² ζ = (Q − r₀ + 2m)/(Q − r₀ + 6m),
/// α = −π + 4 √(r₀/Q) [K(k) − F(ζ, k)].
/// `None` for b ≤ b_c.
pub fn darwin_deflection(b: f64, m: f64) -> Option<f64> {
    let r0 = periapsis(b, m)?;
    let q = ((r0 - 2.0 * m) * (r0 + 6.0 * m)).sqrt();
    // Q − r₀ without cancellation: ((r₀−2m)(r₀+6m) − r₀²) / (Q + r₀).
    let q_minus_r0 = (4.0 * m * r0 - 12.0 * m * m) / (q + r0);
    let k2 = (q_minus_r0 + 6.0 * m) / (2.0 * q);
    let sin2_zeta = (q_minus_r0 + 2.0 * m) / (q_minus_r0 + 6.0 * m);
    let zeta = libm::asin(sin2_zeta.sqrt());
    Some(-PI + 4.0 * (r0 / q).sqrt() * (elliptic_k(k2) - elliptic_f(zeta, k2)))
}

/// Azimuth swept by the outgoing leg of a ray with impact parameter `b`
/// from radius `r` to infinity, Φ(u) = ∫₀^u du′ / √P(u′) with u = 1/r,
/// expanded in m (weak field, requires r > b):
///
/// Φ = arcsin(bu) − m (u²/(√A + √s))² / √s + (3/2) m² A (θ⁷/7 + θ⁹/9),
///
/// with A = 1/b², s = A − u², θ = arcsin(bu). The first-order term is exact;
/// the second-order term is the leading series, and higher orders are below
/// 1e-12 relative for the milestone-1 probe set (checked against quadrature
/// in the tests).
pub fn azimuth_tail(b: f64, r: f64, m: f64) -> f64 {
    let u = 1.0 / r;
    let a = 1.0 / (b * b);
    let s = a - u * u;
    assert!(s > 0.0, "azimuth_tail needs r > b (r = {r}, b = {b})");
    let theta = libm::asin(b * u);
    let first = {
        let d = u * u / (a.sqrt() + s.sqrt());
        d * d / s.sqrt()
    };
    let t7 = theta.powi(7);
    let second = 1.5 * a * (t7 / 7.0 + t7 * theta * theta / 9.0);
    theta - m * first + m * m * second
}

/// Turning of the coordinate tangent of a ray with impact parameter `b`
/// between radius `r` and infinity on one leg, in the (r cos φ, r sin φ)
/// plane of Schwarzschild or Kerr-Schild coordinates:
/// Δ(u) = Φ(u) − arctan(u / √P(u)) (Bruneton 2020, algorithm 1), with Φ from
/// [`azimuth_tail`]. In these charts Δ ≈ (3/4) m b³/r⁴, so the exit
/// direction converges to the asymptotic direction much faster than the exit
/// position does.
pub fn direction_tail(b: f64, r: f64, m: f64) -> f64 {
    let u = 1.0 / r;
    let p = 1.0 / (b * b) - u * u + 2.0 * m * u * u * u;
    azimuth_tail(b, r, m) - libm::atan(u / p.sqrt())
}

/// Gauss-Legendre nodes and weights on [0, 1] (Newton iteration on P_n).
pub fn gauss_legendre_unit(n: usize) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut x = libm::cos(PI * (i as f64 + 0.75) / (n as f64 + 0.5));
        let mut dp = 0.0;
        for _ in 0..100 {
            let (mut p0, mut p1) = (1.0, x);
            for j in 2..=n {
                let p2 = ((2 * j - 1) as f64 * x * p1 - (j - 1) as f64 * p0) / j as f64;
                p0 = p1;
                p1 = p2;
            }
            dp = n as f64 * (x * p1 - p0) / (x * x - 1.0);
            let dx = p1 / dp;
            x -= dx;
            if dx.abs() < 1e-16 {
                break;
            }
        }
        let w = 2.0 / ((1.0 - x * x) * dp * dp);
        out.push((0.5 * (1.0 - x), 0.5 * w));
    }
    out
}

/// Azimuth swept between periapsis and radius `r` (one leg), by quadrature
/// with the substitution u = u₀ − (u₀ − u_r) t², which removes the square-root
/// singularity at periapsis: dφ = 2√(u₀ − u_r) dt / √Q(u), where
/// P(u) = (u₀ − u) Q(u) and Q(u) = (1 − 2m u₀)(u + u₀) − 2m u².
/// `r = f64::INFINITY` gives (π + α)/2. Independent of the closed forms above.
pub fn azimuth_leg_quadrature(b: f64, r: f64, m: f64, nodes: usize) -> Option<f64> {
    let u0 = 1.0 / periapsis(b, m)?;
    let ur = if r.is_finite() { 1.0 / r } else { 0.0 };
    let span = u0 - ur;
    let mut sum = 0.0;
    for (t, w) in gauss_legendre_unit(nodes) {
        let u = u0 - span * t * t;
        let q = (1.0 - 2.0 * m * u0) * (u + u0) - 2.0 * m * u * u;
        sum += w * 2.0 * span.sqrt() / q.sqrt();
    }
    Some(sum)
}

/// Exact Schwarzschild equatorial crossing radius `r` of an incoming null ray
/// with impact parameter `b` starting at radius `r_start > 2m` after sweeping
/// orbital angle `target_dphi > 0` in its orbit plane.
///
/// For `b > b_c` (escaping rays with periapsis `r_0`), the azimuth from
/// periapsis to radius `r = 1/u` is the closed-form incomplete elliptic
/// integral `Φ(u) = 2√(r_0/Q) [K(k²) − F(θ(u) | k²)]` (Darwin 1959;
/// Luminet 1979), inverted on the incoming leg (`target_dphi ≤ Φ(u_start)`)
/// or outgoing leg (`target_dphi > Φ(u_start)`). For plunging rays
/// (`0 < b < b_c`), the strictly positive integral `∫ du / √P(u)` from
/// `u_start` to `u` is evaluated by Gauss-Legendre quadrature and inverted on
/// `[u_start, 1/(2m)]`. Returns `None` if the ray escapes to infinity or
/// crosses the horizon before reaching `target_dphi`, or if `r_start` lies
/// inside the turning point.
pub fn schwarzschild_disk_crossing_radius(
    b: f64,
    m: f64,
    r_start: f64,
    target_dphi: f64,
) -> Option<f64> {
    if !(b > 0.0 && m > 0.0 && r_start > 2.0 * m && target_dphi > 0.0) {
        return None;
    }
    let u_start = 1.0 / r_start;
    let bc = critical_impact_parameter(m);
    if b > bc {
        let r0 = periapsis(b, m)?;
        let u0 = 1.0 / r0;
        if u_start > u0 {
            return None;
        }
        let q = ((r0 - 2.0 * m) * (r0 + 6.0 * m)).sqrt();
        let q_minus_r0 = (4.0 * m * r0 - 12.0 * m * m) / (q + r0);
        let k2 = (q_minus_r0 + 6.0 * m) / (2.0 * q);
        let u1 = -(q_minus_r0 + 2.0 * m) / (4.0 * m * r0);
        let scale = 2.0 * (r0 / q).sqrt();
        let k_complete = elliptic_k(k2);
        let phi_from_periapsis = |u: f64| {
            let sin2 = ((u - u1) / (u0 - u1)).clamp(0.0, 1.0);
            scale * (k_complete - elliptic_f(libm::asin(sin2.sqrt()), k2))
        };
        let phi_start = phi_from_periapsis(u_start);
        let phi_inf = phi_from_periapsis(0.0);
        if target_dphi >= phi_start + phi_inf {
            return None;
        }
        // On the incoming leg (target_dphi <= phi_start), u increases toward u0;
        // on the outgoing leg (target_dphi > phi_start), u decreases toward 0.
        // In both cases we invert phi_from_periapsis(u) = |phi_start - target_dphi|.
        let want = (phi_start - target_dphi).abs();
        let (mut lo, mut hi) = (0.0_f64, u0);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if phi_from_periapsis(mid) > want {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let u = 0.5 * (lo + hi);
        (u > 0.0).then_some(1.0 / u)
    } else if b < bc {
        let u_h = 1.0 / (2.0 * m);
        let nodes = gauss_legendre_unit(64);
        let dphi_to = |u: f64| {
            let span = u - u_start;
            let mut sum = 0.0;
            for &(t, w) in &nodes {
                let up = u_start + span * t;
                let p = 1.0 / (b * b) - up * up + 2.0 * m * up * up * up;
                sum += w / p.sqrt();
            }
            span * sum
        };
        if target_dphi >= dphi_to(u_h) {
            return None;
        }
        let (mut lo, mut hi) = (u_start, u_h);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if dphi_to(mid) < target_dphi {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(1.0 / (0.5 * (lo + hi)))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elliptic_integrals_match_known_values() {
        // K(0) = π/2; K(1/2) = 1.854074677301372 (A&S table 17.1).
        assert!((elliptic_k(0.0) - PI / 2.0).abs() < 1e-15);
        assert!((elliptic_k(0.5) - 1.854_074_677_301_372).abs() < 1e-14);
        // F(φ | 0) = φ.
        assert!((elliptic_f(0.7, 0.0) - 0.7).abs() < 1e-15);
        // F(π/2 | m) = K(m).
        assert!((elliptic_f(PI / 2.0, 0.3) - elliptic_k(0.3)).abs() < 1e-15);
    }

    /// Inputs outside R_F's domain return NaN at once instead of looping:
    /// a NaN argument used to hang the duplication loop, whose exit test
    /// drops NaNs.
    #[test]
    fn elliptic_integrals_reject_inputs_outside_their_domain() {
        assert!(carlson_rf(0.0, f64::NAN, 1.0).is_nan());
        assert!(carlson_rf(-1.0, 1.0, 1.0).is_nan());
        assert!(carlson_rf(0.0, 0.0, 1.0).is_nan());
        assert!(carlson_rf(1.0, f64::INFINITY, 1.0).is_nan());
        assert!(elliptic_k(1.0).is_nan());
        assert!(darwin_deflection(f64::INFINITY, 1.0).is_none_or(f64::is_nan));
    }

    #[test]
    fn periapsis_solves_the_turning_point_cubic() {
        for b in [5.25, 6.0, 10.0, 100.0] {
            let r0 = periapsis(b, 1.0).unwrap();
            let residual = r0 * r0 * r0 - b * b * r0 + 2.0 * b * b;
            assert!(residual.abs() < 1e-11 * r0 * r0 * r0, "b={b}: {residual}");
        }
        assert_eq!(periapsis(5.0, 1.0), None);
    }

    #[test]
    fn darwin_matches_independent_quadrature() {
        for b in [5.25, 5.5, 6.0, 7.0, 10.0, 20.0, 100.0, 1000.0] {
            let darwin = darwin_deflection(b, 1.0).unwrap();
            let quad = 2.0 * azimuth_leg_quadrature(b, f64::INFINITY, 1.0, 400).unwrap() - PI;
            assert!(
                (darwin - quad).abs() <= 1e-12 * darwin.abs(),
                "b={b}: darwin {darwin} quadrature {quad}"
            );
        }
    }

    #[test]
    fn darwin_has_the_weak_field_limit() {
        // α = 4m/b + (15π/4)(m/b)² + (128/3)(m/b)³ + O((m/b)⁴).
        let b = 1e4;
        let alpha = darwin_deflection(b, 1.0).unwrap();
        let series = 4.0 / b + 15.0 * PI / 4.0 / (b * b) + 128.0 / 3.0 / (b * b * b);
        assert!((alpha - series).abs() < 1e-13, "{alpha} vs {series}");
    }

    #[test]
    fn azimuth_tail_matches_quadrature() {
        for (b, r) in [
            (6.0, 1e3),
            (10.0, 1e3),
            (300.0, 1e3),
            (10.0, 1e4),
            (1000.0, 1e4),
            (50.0, 1e5),
        ] {
            let to_r = azimuth_leg_quadrature(b, r, 1.0, 400).unwrap();
            let to_inf = azimuth_leg_quadrature(b, f64::INFINITY, 1.0, 400).unwrap();
            let tail = azimuth_tail(b, r, 1.0);
            assert!(
                (to_inf - to_r - tail).abs() <= 1e-12 * (PI + darwin_deflection(b, 1.0).unwrap()),
                "b={b} r={r}: quadrature {} closed form {tail}",
                to_inf - to_r
            );
        }
    }

    #[test]
    fn disk_crossing_radius_matches_quadrature_on_both_legs() {
        let (m, r_start) = (1.0, 50.0);
        for (b, dphi) in [
            (10.0, 0.25),           // incoming leg, direct near side
            (8.0, PI - 0.15),       // outgoing leg, far-side upper arch
            (6.0, PI + 0.15),       // outgoing leg, far-side lower arch
            (5.21, 2.0 * PI - 0.1), // outgoing leg, n=1 photon ring
        ] {
            let r = schwarzschild_disk_crossing_radius(b, m, r_start, dphi).unwrap();
            let phi_start = azimuth_leg_quadrature(b, r_start, m, 400).unwrap();
            let phi_r = azimuth_leg_quadrature(b, r, m, 400).unwrap();
            let check = if dphi <= phi_start {
                phi_start - phi_r
            } else {
                phi_start + phi_r
            };
            assert!(
                (check - dphi).abs() < 1e-12,
                "b={b} dphi={dphi}: r={r}, check={check}"
            );
        }
        // Plunging ray (b < b_c) crossing before the horizon.
        let r_plunge = schwarzschild_disk_crossing_radius(4.0, m, r_start, 0.3).unwrap();
        assert!(r_plunge > 2.0 * m && r_plunge < r_start, "{r_plunge}");
    }
}
