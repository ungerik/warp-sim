//! The integration loop: coordinate-time Dormand-Prince steps with the
//! termination checks of [`TerminationClass`].

use metric::{MetricProvider, Vec4, inner};

use crate::TerminationClass;
use crate::dopri5::{self, Controller, State, Tolerances};

/// Position and affine momentum of a ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayState {
    /// x^μ = (t, x, y, z).
    pub x: Vec4,
    /// k^μ = dx^μ/dλ, λ increasing in the tracing direction.
    pub k: Vec4,
}

impl RayState {
    fn pack(&self) -> State {
        [
            self.x[0], self.x[1], self.x[2], self.x[3], self.k[0], self.k[1], self.k[2], self.k[3],
        ]
    }

    fn unpack(y: &State) -> Self {
        Self {
            x: [y[0], y[1], y[2], y[3]],
            k: [y[4], y[5], y[6], y[7]],
        }
    }

    /// Euclidean coordinate radius of the spatial position.
    pub fn radius(&self) -> f64 {
        spatial_norm(&self.x)
    }
}

/// Null rays (g(k,k) = 0) or timelike particles (g(k,k) = −1, λ = proper time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Null,
    Timelike,
}

impl Kind {
    /// The value of g(k, k) the constraint preserves.
    pub fn norm(self) -> f64 {
        match self {
            Self::Null => 0.0,
            Self::Timelike => -1.0,
        }
    }
}

/// Termination limits and tolerances of one integration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub tolerances: Tolerances,
    /// Sky sphere radius (Euclidean coordinate radius); `f64::INFINITY`
    /// disables the SKY check.
    pub r_sky: f64,
    /// Relative capture margin δ of the CAPTURED rule r < r_h(1 − δ).
    pub capture_delta: f64,
    /// Accepted-step budget; exhausting it terminates MAX_STEPS.
    pub max_steps: u32,
    /// Largest allowed relative constraint drift |g(k,k) − norm| / (α k^t)²;
    /// `f64::INFINITY` disables the check.
    pub null_tolerance: f64,
    /// Stop exactly at this coordinate time and report ACTIVE (referee tests
    /// and dispatch-budget equivalence); `None` integrates until termination.
    pub t_end: Option<f64>,
}

/// Steps are capped at this multiple of max(r, 1) so a single step never
/// jumps across the strong-field region.
pub const MAX_STEP_OVER_R: f64 = 1.0;

/// The outcome of an integration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trace {
    pub class: TerminationClass,
    /// Final state (on the sky sphere for SKY, at `t_end` for ACTIVE).
    pub state: RayState,
    /// Accepted steps.
    pub steps: u32,
    /// Right-hand-side evaluations, including rejected trial steps and the
    /// sky-crossing location.
    pub rhs_evaluations: u32,
    /// Largest relative constraint drift seen at accepted steps.
    pub max_null_drift: f64,
    /// Smallest Euclidean coordinate radius along the ray, with periapses
    /// between steps located by cubic Hermite interpolation.
    pub min_radius: f64,
}

/// dY/dt for Y = (x^μ, k^μ): dx^μ/dt = k^μ/k^t and dk^μ/dt = a^μ/k^t, the
/// geodesic equation reparametrised from the affine λ to coordinate time t
/// with dλ/dt = 1/k^t. The momentum stays affine.
pub fn rhs<M: MetricProvider + ?Sized>(metric: &M, y: &State) -> State {
    let x = [y[0], y[1], y[2], y[3]];
    let k = [y[4], y[5], y[6], y[7]];
    let a = metric.geodesic_acceleration(&x, &k);
    let inv = 1.0 / k[0];
    [
        1.0,
        k[1] * inv,
        k[2] * inv,
        k[3] * inv,
        a[0] * inv,
        a[1] * inv,
        a[2] * inv,
        a[3] * inv,
    ]
}

/// Relative constraint drift |g(k,k) − norm| / (α k^t)², where α² = −1/g^tt
/// is the squared lapse. For a null ray this compares the spatial and
/// temporal parts of the null condition.
pub fn constraint_drift<M: MetricProvider + ?Sized>(
    metric: &M,
    state: &RayState,
    kind: Kind,
) -> f64 {
    let g = metric.metric(&state.x);
    let ginv = metric.inverse_metric(&state.x);
    let alpha2 = -1.0 / ginv[0][0];
    let scale = alpha2 * state.k[0] * state.k[0];
    (inner(&g, &state.k, &state.k) - kind.norm()).abs() / scale
}

/// Solves the constraint g(k,k) = norm for k^t given the spatial components
/// of `k`, choosing the root whose sign matches `time_sign`. Returns `None`
/// when no such root exists. Used to complete initial data and, from
/// milestone 2, to re-project the momentum at brick faces.
pub fn complete_time_component<M: MetricProvider + ?Sized>(
    metric: &M,
    x: &Vec4,
    k: &Vec4,
    kind: Kind,
    time_sign: f64,
) -> Option<f64> {
    let g = metric.metric(x);
    // g_tt (k^t)² + 2 g_ti k^i k^t + g_ij k^i k^j − norm = 0
    let a = g[0][0];
    let mut b = 0.0;
    let mut c = -kind.norm();
    for i in 1..4 {
        b += 2.0 * g[0][i] * k[i];
        for j in 1..4 {
            c += g[i][j] * k[i] * k[j];
        }
    }
    if a == 0.0 {
        let t = -c / b;
        return (t * time_sign > 0.0).then_some(t);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    // Numerically stable roots.
    let q = -0.5 * (b + b.signum() * disc.sqrt());
    let roots = [q / a, if q != 0.0 { c / q } else { 0.0 }];
    roots
        .into_iter()
        .filter(|t| t * time_sign > 0.0)
        .max_by(|p, q| p.abs().total_cmp(&q.abs()))
}

fn spatial_norm(x: &Vec4) -> f64 {
    (x[1] * x[1] + x[2] * x[2] + x[3] * x[3]).sqrt()
}

/// d|x⃗|/dt from a state and its derivative.
fn radial_rate(y: &State, dydt: &State) -> f64 {
    let r = (y[1] * y[1] + y[2] * y[2] + y[3] * y[3]).sqrt();
    (y[1] * dydt[1] + y[2] * dydt[2] + y[3] * dydt[3]) / r
}

/// Minimum over s ∈ [0, 1] of the cubic Hermite interpolant of r(t) on a
/// step of size `h` with end values `r0`, `r1` and rates `v0`, `v1`.
fn hermite_min(r0: f64, r1: f64, v0: f64, v1: f64, h: f64) -> f64 {
    let (d0, d1) = (v0 * h, v1 * h);
    // p(s) = r0 + d0 s + (3(r1−r0) − 2d0 − d1) s² + (2(r0−r1) + d0 + d1) s³
    let c2 = 3.0 * (r1 - r0) - 2.0 * d0 - d1;
    let c3 = 2.0 * (r0 - r1) + d0 + d1;
    let p = |s: f64| r0 + s * (d0 + s * (c2 + s * c3));
    // p'(s) = d0 + 2 c2 s + 3 c3 s²
    let mut best = r0.min(r1);
    let (qa, qb, qc) = (3.0 * c3, 2.0 * c2, d0);
    let mut consider = |s: f64| {
        if (0.0..=1.0).contains(&s) {
            best = best.min(p(s));
        }
    };
    if qa.abs() < 1e-300 {
        if qb != 0.0 {
            consider(-qc / qb);
        }
    } else {
        let disc = qb * qb - 4.0 * qa * qc;
        if disc >= 0.0 {
            let sq = disc.sqrt();
            consider((-qb + sq) / (2.0 * qa));
            consider((-qb - sq) / (2.0 * qa));
        }
    }
    best
}

/// Integrates a ray from `start` until it terminates (or reaches
/// `limits.t_end`), calling `observer` after every accepted step.
///
/// The independent variable is coordinate time; the step sign follows k^t,
/// so backward camera rays (k^t < 0) run to earlier t.
pub fn integrate<M, F>(
    metric: &M,
    start: RayState,
    kind: Kind,
    limits: &Limits,
    mut observer: F,
) -> Trace
where
    M: MetricProvider + ?Sized,
    F: FnMut(&RayState),
{
    let tol = limits.tolerances;
    let mut evaluations: u32 = 0;
    let mut rhs_fn = |y: &State| {
        evaluations += 1;
        rhs(metric, y)
    };

    let mut trace = Trace {
        class: TerminationClass::Active,
        state: start,
        steps: 0,
        rhs_evaluations: 0,
        max_null_drift: 0.0,
        min_radius: start.radius(),
    };

    if let Some(class) = point_checks(metric, &start, limits) {
        trace.class = class;
        return trace;
    }
    let drift = constraint_drift(metric, &start, kind);
    trace.max_null_drift = drift;
    if drift.is_nan() || drift > limits.null_tolerance {
        trace.class = TerminationClass::NullDriftExceeded;
        return trace;
    }
    let direction = start.k[0].signum();
    if start.k[0] == 0.0 || !start.k[0].is_finite() {
        trace.class = TerminationClass::InvalidMetric;
        return trace;
    }
    if limits.t_end.is_some_and(|t| t == start.x[0]) {
        return trace;
    }

    let mut y = start.pack();
    let mut f = rhs_fn(&y);
    let h_cap =
        |y: &State| MAX_STEP_OVER_R * (y[1] * y[1] + y[2] * y[2] + y[3] * y[3]).sqrt().max(1.0);
    let mut h = dopri5::initial_step(&mut rhs_fn, &y, &f, direction, h_cap(&y), tol);
    let mut controller = Controller::default();

    loop {
        if trace.steps >= limits.max_steps {
            trace.class = TerminationClass::MaxSteps;
            break;
        }
        let mut h_try = h.abs().min(h_cap(&y)) * direction;
        let mut lands_on_t_end = false;
        if let Some(t_end) = limits.t_end
            && (y[0] + h_try - t_end) * direction >= 0.0
        {
            h_try = t_end - y[0];
            lands_on_t_end = true;
        }
        if h_try.abs() <= 64.0 * f64::EPSILON * y[0].abs().max(1.0) {
            trace.class = TerminationClass::StepUnderflow;
            break;
        }

        let trial = dopri5::step(&mut rhs_fn, &y, &f, h_try, tol);
        let (accepted, h_next) = controller.decide(trial.err, h_try);
        if !accepted {
            h = h_next;
            continue;
        }

        let mut y1 = trial.y;
        let mut f1 = trial.dydt;
        let mut h_taken = h_try;
        let mut sky = false;
        if lands_on_t_end {
            y1[0] = limits.t_end.unwrap_or(y1[0]);
        }
        let r1 = (y1[1] * y1[1] + y1[2] * y1[2] + y1[3] * y1[3]).sqrt();
        // Outward means dr/dλ = x⃗·k⃗/r > 0; dr/dt has the opposite sign on
        // backward rays.
        let outward = y1[1] * y1[5] + y1[2] * y1[6] + y1[3] * y1[7] > 0.0;
        if r1 >= limits.r_sky && outward {
            // Locate the crossing r = r_sky by Newton iteration on the step
            // size, re-taking the step from the same start each time.
            let r0 = (y[1] * y[1] + y[2] * y[2] + y[3] * y[3]).sqrt();
            let mut hs = h_try * ((limits.r_sky - r0) / (r1 - r0)).clamp(0.0, 1.0);
            for _ in 0..12 {
                let t = dopri5::step(&mut rhs_fn, &y, &f, hs, tol);
                let r = (t.y[1] * t.y[1] + t.y[2] * t.y[2] + t.y[3] * t.y[3]).sqrt();
                y1 = t.y;
                f1 = t.dydt;
                h_taken = hs;
                let residual = r - limits.r_sky;
                if residual.abs() <= 4.0 * f64::EPSILON * limits.r_sky {
                    break;
                }
                hs -= residual / radial_rate(&t.y, &t.dydt);
            }
            sky = true;
        }

        trace.steps += 1;
        let r0 = (y[1] * y[1] + y[2] * y[2] + y[3] * y[3]).sqrt();
        let r1 = (y1[1] * y1[1] + y1[2] * y1[2] + y1[3] * y1[3]).sqrt();
        let v0 = radial_rate(&y, &f);
        let v1 = radial_rate(&y1, &f1);
        // A periapsis lies inside the step when r decreases at its start and
        // increases at its end along the integration direction (v·h is dr per
        // unit step fraction, whatever the sign of h).
        let segment_min = if v0 * h_taken < 0.0 && v1 * h_taken > 0.0 {
            hermite_min(r0, r1, v0, v1, h_taken)
        } else {
            r0.min(r1)
        };
        trace.min_radius = trace.min_radius.min(segment_min);

        y = y1;
        f = f1;
        h = h_next;
        let state = RayState::unpack(&y);
        trace.state = state;
        observer(&state);

        if let Some(class) = point_checks(metric, &state, limits) {
            trace.class = class;
            break;
        }
        if sky {
            trace.class = TerminationClass::Sky;
            break;
        }
        let drift = constraint_drift(metric, &state, kind);
        trace.max_null_drift = trace.max_null_drift.max(drift);
        if drift.is_nan() || drift > limits.null_tolerance {
            trace.class = TerminationClass::NullDriftExceeded;
            break;
        }
        if lands_on_t_end {
            break;
        }
    }
    trace.rhs_evaluations = evaluations;
    trace
}

/// Checks that depend only on the position: validity, domain, capture.
fn point_checks<M: MetricProvider + ?Sized>(
    metric: &M,
    state: &RayState,
    limits: &Limits,
) -> Option<TerminationClass> {
    if !state.x.iter().chain(state.k.iter()).all(|v| v.is_finite()) || !metric.valid(&state.x) {
        return Some(TerminationClass::InvalidMetric);
    }
    if !metric.in_domain(&state.x) {
        return Some(TerminationClass::OutOfDomain);
    }
    if metric.inside_horizon(&state.x, limits.capture_delta) {
        return Some(TerminationClass::Captured);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hermite_min_finds_interior_minimum() {
        // r(t) = 1 + (t − 0.5)² on [0, 1]: r0 = r1 = 1.25, v0 = −1, v1 = 1.
        let m = hermite_min(1.25, 1.25, -1.0, 1.0, 1.0);
        assert!((m - 1.0).abs() < 1e-15, "{m}");
    }

    #[test]
    fn hermite_min_without_interior_minimum_is_endpoint_min() {
        assert_eq!(hermite_min(2.0, 3.0, 1.0, 1.0, 1.0), 2.0);
    }
}
