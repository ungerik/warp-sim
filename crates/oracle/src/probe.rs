//! Equatorial probe rays for the Schwarzschild referees.
//!
//! A probe ray starts at radius `r_start` on the x axis (t = 0, φ = 0) on the
//! incoming or outgoing leg with conserved |E| = 1 and L = b, so φ increases,
//! and is traced in the chart the metric serves for backward null rays
//! (outgoing Kerr-Schild). Its spatial path is that of a photon with impact
//! parameter b; the observables below (swept azimuth, tangent turning, travel
//! time, exit k^r and k^φ) are chart-independent between Boyer-Lindquist and
//! Kerr-Schild for a ray that starts and ends on the same sphere, which is
//! what makes them comparable with the Gyoto fixture and the closed forms.
//!
//! Time direction: outgoing Kerr-Schild is regular along the outgoing null
//! congruence, i.e. for past-directed rays moving inward (the camera's shadow
//! rays, which cross the past horizon) and for future-directed rays moving
//! outward. An incoming-leg probe is therefore traced past-directed, like a
//! camera ray, and an outgoing-leg probe future-directed. The reverse
//! pairing creeps along the future horizon in this chart (decision D15).

use geodesic::{Kind, Limits, RayState, TerminationClass, complete_time_component, integrate};
use metric::{MetricProvider, spatial_norm};

/// Which leg of the orbit a probe starts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// Moving inward (towards periapsis or the horizon).
    Incoming,
    /// Moving outward (away from periapsis).
    Outgoing,
}

/// The traced probe and its observables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbeResult {
    pub class: TerminationClass,
    /// Total azimuth swept, unwrapped (radians).
    pub swept_azimuth: f64,
    /// Total turning of the spatial tangent k⃗ in the orbit plane, unwrapped
    /// (radians, positive towards the hole for φ increasing).
    pub tangent_turning: f64,
    /// Coordinate time elapsed, |t_end − t_start|.
    pub travel_time: f64,
    /// Smallest radius reached.
    pub min_radius: f64,
    /// Radial component k^r = dr/dλ at the end (outward positive), E = 1.
    pub exit_kr: f64,
    /// Azimuthal component k^φ = dφ/dλ at the end, E = 1.
    pub exit_kphi: f64,
    /// Final radius.
    pub exit_radius: f64,
    pub steps: u32,
    pub rhs_evaluations: u32,
    pub max_null_drift: f64,
}

/// The starting state of an equatorial probe ray around a Schwarzschild mass
/// `mass`, or `None` if b is too large to reach `r_start` (turning point
/// outside it).
pub fn equatorial_start<M: MetricProvider + ?Sized>(
    metric: &M,
    mass: f64,
    b: f64,
    r_start: f64,
    leg: Leg,
) -> Option<RayState> {
    let radial2 = 1.0 - (1.0 - 2.0 * mass / r_start) * b * b / (r_start * r_start);
    if !(radial2 >= 0.0) {
        return None;
    }
    let (kr, time_sign) = match leg {
        Leg::Incoming => (-radial2.sqrt(), -1.0),
        Leg::Outgoing => (radial2.sqrt(), 1.0),
    };
    let x = [0.0, r_start, 0.0, 0.0];
    let mut k = [0.0, kr, b / r_start, 0.0];
    k[0] = complete_time_component(metric, &x, &k, Kind::Null, time_sign)?;
    Some(RayState { x, k })
}

/// Signed angle from `a` to `b` in the equatorial plane.
pub fn plane_angle(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1])
}

/// Traces an equatorial probe ray until it terminates.
pub fn trace_equatorial<M: MetricProvider + ?Sized>(
    metric: &M,
    mass: f64,
    b: f64,
    r_start: f64,
    leg: Leg,
    limits: &Limits,
) -> Option<ProbeResult> {
    let start = equatorial_start(metric, mass, b, r_start, leg)?;
    let mut previous_x = [start.x[1], start.x[2]];
    let mut previous_k = [start.k[1], start.k[2]];
    let mut swept = 0.0;
    let mut turning = 0.0;
    let trace = integrate(metric, start, Kind::Null, limits, |state| {
        let x = [state.x[1], state.x[2]];
        let k = [state.k[1], state.k[2]];
        swept += plane_angle(previous_x, x);
        turning += plane_angle(previous_k, k);
        previous_x = x;
        previous_k = k;
    });
    let x = trace.state.x;
    let k = trace.state.k;
    let r = spatial_norm(&x);
    let r2 = x[1] * x[1] + x[2] * x[2] + x[3] * x[3];
    Some(ProbeResult {
        class: trace.class,
        swept_azimuth: swept,
        tangent_turning: turning,
        travel_time: trace.elapsed.abs(),
        min_radius: trace.min_radius,
        exit_kr: (x[1] * k[1] + x[2] * k[2] + x[3] * k[3]) / r,
        exit_kphi: (x[1] * k[2] - x[2] * k[1]) / r2,
        exit_radius: r,
        steps: trace.steps,
        rhs_evaluations: trace.rhs_evaluations,
        max_null_drift: trace.max_null_drift,
    })
}
