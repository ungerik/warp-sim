//! The integration loop: coordinate-time Dormand-Prince steps with the
//! termination checks of [`TerminationClass`].

use metric::{MetricProvider, Vec4, inner, spatial_norm};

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

/// A thin accretion disk in the equatorial plane `z = 0`, between the
/// Boyer-Lindquist radii `inner_radius` and `outer_radius`, around a black
/// hole of spin parameter `spin` (in length units, `a = (a/M) * M`; 0 for
/// Schwarzschild). On `z = 0`, Kerr-Schild coordinates satisfy
/// `x² + y² = r² + a²`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    pub inner_radius: f64,
    pub outer_radius: f64,
    pub spin: f64,
}

impl Disk {
    /// Boyer-Lindquist radius on the equatorial plane `z = 0`.
    pub fn radius_at(&self, x: &Vec4) -> f64 {
        (x[1] * x[1] + x[2] * x[2] - self.spin * self.spin)
            .max(0.0)
            .sqrt()
    }
}

/// One equatorial crossing of a thin [`Disk`] by a ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiskCrossing {
    /// Crossing event `x^μ = (t, x, y, 0)` in the chart.
    pub x: Vec4,
    /// Affine 4-momentum `k^μ` at the crossing.
    pub k: Vec4,
    /// Boyer-Lindquist radius `r = √(max(x² + y² − a², 0))` at `z = 0`.
    pub radius: f64,
    /// Coordinate time elapsed `t_cross − t_start` (negative for backward rays).
    pub elapsed: f64,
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
    /// and dispatch-budget equivalence); a time not ahead of the start in the
    /// tracing direction counts as already reached. `None` integrates until
    /// termination.
    pub t_end: Option<f64>,
    /// The scene's unit of length L (for example the black-hole mass). The
    /// integrator's absolute step limits are multiples of it: the step floor
    /// near the start, the step cap near the origin and the initial-step
    /// fallbacks. A scene scaled by s with L scaled by s therefore traces the
    /// same rays instead of collapsing into STEP_UNDERFLOW at small s.
    /// Anything but a finite positive value counts as 1.
    pub length_unit: f64,
    /// Optional thin equatorial accretion disk. Rays that cross `z = 0` inside
    /// `[inner_radius, outer_radius]` record their first crossing and finish
    /// as [`TerminationClass::Disk`] unless the integration ends in a failure
    /// class.
    pub disk: Option<Disk>,
}

/// A coarse safety cap: steps never exceed this multiple of max(r, L) with L
/// the length unit, unless the metric provider sets its own cap
/// ([`MetricProvider::step_cap`], the warp bubbles' caps around their walls),
/// which replaces this one. At the oracle's tolerances the error control
/// limits the step long before the cap does; the cap matters only for loose
/// tolerances.
pub const MAX_STEP_OVER_R: f64 = 1.0;

/// The outcome of an integration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trace {
    pub class: TerminationClass,
    /// Final state. For SKY: on the sky sphere, or, for a ray that starts on
    /// or beyond it and has not entered it yet, the start state when it moves
    /// outward there and else the first accepted state that moves outward
    /// beyond the sphere. For ACTIVE:
    /// at `t_end`, or the start state when `t_end` is not ahead of the start
    /// in the tracing direction.
    pub state: RayState,
    /// Coordinate time elapsed, t_final − t_start, accumulated as the
    /// integration variable itself (negative for backward rays, 0 when no
    /// step was taken). Unlike
    /// `state.x[0] − start.x[0]` it keeps full precision when the start time
    /// is large.
    pub elapsed: f64,
    /// Accepted steps.
    pub steps: u32,
    /// Right-hand-side evaluations, including rejected trial steps and the
    /// sky-crossing location.
    pub rhs_evaluations: u32,
    /// Largest relative constraint drift seen at the start and at every
    /// accepted step, including the final one.
    pub max_null_drift: f64,
    /// Smallest Euclidean coordinate radius along the ray, with periapses
    /// between steps located by cubic Hermite interpolation.
    pub min_radius: f64,
    /// Number of sampled-brick face crossings taken by the ray (`0` for
    /// analytic providers without brick faces).
    pub face_crossings: u32,
    /// Largest relative constraint drift measured across brick face crossings
    /// (before face null re-projection).
    pub max_face_null_drift: f64,
    /// First crossing of the equatorial accretion disk (`limits.disk`), if the
    /// ray crossed `z = 0` between `inner_radius` and `outer_radius`.
    pub disk_crossing: Option<DiskCrossing>,
    /// Total number of equatorial disk crossings along the ray.
    pub disk_crossings: u32,
    /// Whether the ray reached the sky sphere (`SKY`, `FAR_SKY`, or a `DISK`
    /// ray that continued through the disk to `r_sky`), or is light at rest
    /// in flat space, whose state stays where it was.
    pub reached_sky: bool,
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

/// Solves the constraint `g(k,k) = norm` for `k^t` given the spatial components
/// of `k`, returning all finite roots whose sign matches `time_sign`.
fn time_component_roots<M: MetricProvider + ?Sized>(
    metric: &M,
    x: &Vec4,
    k: &Vec4,
    kind: Kind,
    time_sign: f64,
) -> ([f64; 2], usize) {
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
    let mut out = [0.0_f64; 2];
    let mut len = 0;
    if a == 0.0 {
        // g_tt = 0 (on a Kerr-Schild horizon): linear in k^t, no root when
        // the linear coefficient vanishes too (a ray tangent to the horizon).
        let t = -c / b;
        if t.is_finite() && t * time_sign > 0.0 {
            out[0] = t;
            len = 1;
        }
        return (out, len);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return (out, 0);
    }
    // Numerically stable roots.
    let q = -0.5 * (b + b.signum() * disc.sqrt());
    for t in [q / a, if q != 0.0 { c / q } else { 0.0 }] {
        if t.is_finite() && t * time_sign > 0.0 {
            out[len] = t;
            len += 1;
        }
    }
    (out, len)
}

/// Solves the constraint g(k,k) = norm for k^t given the spatial components
/// of `k`, choosing the root whose sign matches `time_sign`. Returns `None`
/// when no such root exists. Used to complete initial data.
///
/// Where g_tt < 0 at most one root has the requested sign. Where g_tt > 0
/// (inside an ergosphere, a Kerr-Schild horizon or a superluminal shift
/// lobe) both roots can, and this returns the smaller |k^t|. That root is
/// the one that continues the single root outside the region: as g_tt
/// rises through 0 the other root arrives from infinity (it behaves like
/// −b/g_tt), and the two cannot cross without the discriminant vanishing.
/// In a flow at speed v along k⃗ the chosen root is the light moving
/// downstream at v + 1, not the light swept along at v − 1. Until milestone
/// 2 this returned the larger |k^t|, the root that appears from infinity;
/// no caller started a ray where g_tt > 0 then (the probes start outside
/// the horizon, the cameras build k from an observer's tetrad).
pub fn complete_time_component<M: MetricProvider + ?Sized>(
    metric: &M,
    x: &Vec4,
    k: &Vec4,
    kind: Kind,
    time_sign: f64,
) -> Option<f64> {
    let (roots, len) = time_component_roots(metric, x, k, kind, time_sign);
    smallest_abs(&roots[..len])
}

/// The root of least magnitude.
fn smallest_abs(roots: &[f64]) -> Option<f64> {
    roots
        .iter()
        .copied()
        .min_by(|p, q| p.abs().total_cmp(&q.abs()))
}

/// Re-projects `k^t` onto the constraint cone `g(k,k) = norm` at a sampled
/// brick face, preserving branch continuity by choosing the matching-sign
/// root closest to the incoming `k[0]`.
pub fn reproject_time_component<M: MetricProvider + ?Sized>(
    metric: &M,
    x: &Vec4,
    k: &Vec4,
    kind: Kind,
    time_sign: f64,
) -> Option<f64> {
    let (roots, len) = time_component_roots(metric, x, k, kind, time_sign);
    if k[0].is_finite() && k[0] * time_sign > 0.0 {
        roots[..len]
            .iter()
            .copied()
            .min_by(|p, q| (p - k[0]).abs().total_cmp(&(q - k[0]).abs()))
    } else {
        smallest_abs(&roots[..len])
    }
}

/// The Killing energy k_t = g_tμ k^μ of a state, which a ray conserves in
/// a static metric.
fn killing_energy<M: MetricProvider + ?Sized>(metric: &M, state: &RayState) -> f64 {
    let g = metric.metric(&state.x);
    (0..4).map(|nu| g[0][nu] * state.k[nu]).sum()
}

/// The position x^μ of a packed state.
fn position(y: &State) -> Vec4 {
    [y[0], y[1], y[2], y[3]]
}

/// Euclidean radius of a packed state's position.
fn radius(y: &State) -> f64 {
    spatial_norm(&[y[0], y[1], y[2], y[3]])
}

/// d|x⃗|/dt from a state and its derivative.
fn radial_rate(y: &State, dydt: &State) -> f64 {
    let r = radius(y);
    (y[1] * dydt[1] + y[2] * dydt[2] + y[3] * dydt[3]) / r
}

/// Exact closest Euclidean distance to the origin along the straight segment
/// from `p0` to `p1` (always ≥ 0).
fn segment_min_radius(p0: [f64; 3], p1: [f64; 3]) -> f64 {
    let seg = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let seg2 = seg[0] * seg[0] + seg[1] * seg[1] + seg[2] * seg[2];
    if seg2 == 0.0 {
        return (p0[0] * p0[0] + p0[1] * p0[1] + p0[2] * p0[2]).sqrt();
    }
    let u = (-(p0[0] * seg[0] + p0[1] * seg[1] + p0[2] * seg[2]) / seg2).clamp(0.0, 1.0);
    let q = [p0[0] + u * seg[0], p0[1] + u * seg[1], p0[2] + u * seg[2]];
    (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt()
}

/// Minimum over s ∈ [0, 1] of the cubic Hermite interpolant of r(t) on a
/// step of size `h` with end values `r0`, `r1` and rates `v0`, `v1`, clamped
/// to ≥ 0 since a radius cannot be negative.
pub fn hermite_min(r0: f64, r1: f64, v0: f64, v1: f64, h: f64) -> f64 {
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
    best.max(0.0)
}

/// Integrates a ray from `start` until it terminates (or reaches
/// `limits.t_end`), calling `observer` after every accepted step.
///
/// The independent variable is coordinate time; the step sign follows k^t,
/// so backward camera rays (k^t < 0) run to earlier t. The integrator carries
/// the elapsed time τ = t − t_start rather than t itself and adds t_start back
/// only where the metric is evaluated, so neither the step floor nor the
/// error norm depends on the absolute start time.
///
/// A provider with a trap rule ends the ray TRAPPED once the coordinate time
/// of its accepted steps that start and end in the trap region exceeds
/// [`MetricProvider::trap_budget`], or once an accepted state hugs a horizon
/// ([`MetricProvider::trapped_at_horizon`], with the Killing energy k_t of
/// the start state).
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
    let t0 = start.x[0];
    let absolute = |y: &State| {
        let mut a = *y;
        a[0] += t0;
        a
    };
    let mut evaluations: u32 = 0;
    let mut rhs_fn = |y: &State| {
        // Saturating: a budget near u32::MAX steps must not wrap the count.
        evaluations = evaluations.saturating_add(1);
        rhs(metric, &absolute(y))
    };

    let mut trace = Trace {
        class: TerminationClass::Active,
        state: start,
        elapsed: 0.0,
        steps: 0,
        rhs_evaluations: 0,
        max_null_drift: 0.0,
        min_radius: start.radius(),
        face_crossings: 0,
        max_face_null_drift: 0.0,
        disk_crossing: None,
        disk_crossings: 0,
        reached_sky: false,
    };

    // The side of a wormhole's throat the ray is on, and so whose stars it
    // reaches.
    let mut far = metric.starts_on_far_side();
    let sky_class = |far: bool| match far {
        true => TerminationClass::FarSky,
        false => TerminationClass::Sky,
    };

    let direction = start.k[0].signum();
    if start.k[0] == 0.0 || !start.k[0].is_finite() {
        trace.class = TerminationClass::InvalidMetric;
        return trace;
    }
    if let Some(class) = state_checks(metric, &start, kind, limits, &mut trace.max_null_drift) {
        trace.class = class;
        return trace;
    }
    if start.radius() >= limits.r_sky
        && start.x[1] * start.k[1] + start.x[2] * start.k[2] + start.x[3] * start.k[3] > 0.0
    {
        // Already on or beyond the sky sphere and moving outward.
        trace.reached_sky = true;
        trace.class = sky_class(far);
        return trace;
    }
    // A t_end that is not ahead of the start in the tracing direction counts
    // as reached: the ray reports ACTIVE without stepping.
    let tau_end = limits.t_end.map(|t| t - t0);
    if tau_end.is_some_and(|tau| tau * direction <= 0.0) {
        return trace;
    }

    let unit = if limits.length_unit.is_finite() && limits.length_unit > 0.0 {
        limits.length_unit
    } else {
        1.0
    };
    let mut y = start.pack();
    y[0] = 0.0;
    let mut f = rhs_fn(&y);
    // The provider's cap from the position and the spatial motion per unit
    // of |Δt|, dx⃗/dt signed by the tracing direction; else the cap around
    // the origin.
    let h_cap = |y: &State, f: &State| {
        let motion = [f[1] * direction, f[2] * direction, f[3] * direction];
        metric
            .step_cap(&position(&absolute(y)), &motion)
            .unwrap_or_else(|| MAX_STEP_OVER_R * radius(y).max(unit))
    };
    let mut h = dopri5::initial_step(&mut rhs_fn, &y, &f, direction, h_cap(&y, &f), unit, tol);
    let mut controller = Controller::default();
    let trap_budget = metric.trap_budget();
    let mut trapped_time = 0.0;
    let energy = killing_energy(metric, &start);
    // The brick a step starts in and the largest step from (y, f): they
    // change only with y and f, so a rejected step keeps them.
    let step_limits = |y: &State, f: &State| {
        let pos0 = position(&absolute(y));
        let brick0 = metric.brick_id(&pos0);
        let mut h_cap_step = h_cap(y, f);
        if brick0.is_some() {
            let motion = [f[1] * direction, f[2] * direction, f[3] * direction];
            let face_floor = 1e-9 * unit;
            if let Some(t_face) = metric.next_face_time(&pos0, &motion)
                && t_face.is_finite()
                && t_face > face_floor
            {
                // Clip the step to the brick face plus a tiny nudge so interior
                // DOPRI5 stages stay inside `brick0` while the endpoint crosses
                // cleanly into the neighbouring brick without stalling on the face.
                let face_step = t_face + (1e-11 * t_face).max(1e-12 * unit);
                h_cap_step = h_cap_step.min(face_step);
            }
        }
        (brick0, h_cap_step)
    };
    let (mut brick0, mut h_cap_step) = step_limits(&y, &f);
    // Whether a step's start lies in the trap region (only with a budget);
    // its end is the next step's start (a brick face's reprojection moves
    // only k).
    let in_trap =
        |y: &State| trap_budget.is_some() && metric.in_trap_region(&position(&absolute(y)));
    let mut trapped0 = in_trap(&y);

    loop {
        if trace.steps >= limits.max_steps {
            trace.class = TerminationClass::MaxSteps;
            break;
        }
        if kind == Kind::Null
            && h_cap_step == f64::INFINITY
            && limits.t_end.is_none()
            && f[1..] == [0.0; 7]
        {
            // Light at rest in these coordinates in flat space, such as light
            // that flies along beside a warp bubble at exactly c: nothing
            // changes from here on, however long a step. To the distant stars
            // it is straight light like any other, and it left from there.
            trace.reached_sky = true;
            trace.class = sky_class(far);
            break;
        }
        let mut h_try = h.abs().min(h_cap_step) * direction;
        if !h_try.is_finite() {
            trace.class = TerminationClass::MaxSteps;
            break;
        }
        // (t_end, tau_end) when this step is clipped to end on t_end.
        let mut landing = None;
        if let (Some(t_end), Some(tau_end)) = (limits.t_end, tau_end)
            && (y[0] + h_try - tau_end) * direction >= 0.0
        {
            h_try = tau_end - y[0];
            landing = Some((t_end, tau_end));
        }
        if h_try.abs() <= 64.0 * f64::EPSILON * y[0].abs().max(unit) {
            if let Some((t_end, tau_end)) = landing {
                // The remaining interval is below the step floor: t_end is reached.
                trace.state.x[0] = t_end;
                trace.elapsed = tau_end;
            } else {
                trace.class = TerminationClass::StepUnderflow;
            }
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
        let mut located = false;
        if let Some((_, tau_end)) = landing {
            y1[0] = tau_end;
        }
        let r0 = radius(&y);
        let r1 = radius(&y1);
        // Outward means dr/dλ = x⃗·k⃗/r > 0; dr/dt has the opposite sign on
        // backward rays.
        let outward = y1[1] * y1[5] + y1[2] * y1[6] + y1[3] * y1[7] > 0.0;
        if r1 >= limits.r_sky && outward {
            // Only a step that starts inside the sphere crosses it; a step
            // that starts on or beyond it (a ray that began there and has
            // not entered yet) ends at its own end state.
            if r0 < limits.r_sky {
                (y1, f1, h_taken) =
                    locate_sky_crossing(&mut rhs_fn, &y, &f, (y1, f1, h_try), limits.r_sky, tol);
                located = true;
            }
            sky = true;
        }

        // Thin equatorial accretion disk crossing: half-open sides so a step
        // ending on z = 0 counts once, excluding a camera sitting on z = 0.
        if let Some(disk) = limits.disk
            && ((y[3] >= 0.0) != (y1[3] >= 0.0))
            && !(trace.steps == 0 && y[3] == 0.0)
        {
            let (yc, _, _) =
                locate_equatorial_crossing(&mut rhs_fn, &y, &f, (y1, f1, h_taken), tol);
            let abs_c = absolute(&yc);
            let xc = [abs_c[0], abs_c[1], abs_c[2], abs_c[3]];
            let r_disk = disk.radius_at(&xc);
            if r_disk >= disk.inner_radius && r_disk <= disk.outer_radius {
                trace.disk_crossings += 1;
                if trace.disk_crossing.is_none() {
                    trace.disk_crossing = Some(DiskCrossing {
                        x: xc,
                        k: [abs_c[4], abs_c[5], abs_c[6], abs_c[7]],
                        radius: r_disk,
                        elapsed: yc[0],
                    });
                }
            }
        }

        trace.steps += 1;
        let r1 = radius(&y1);
        let v0 = radial_rate(&y, &f);
        let v1 = radial_rate(&y1, &f1);
        // A periapsis lies inside the step when r decreases at its start and
        // increases at its end along the integration direction (v·h is dr per
        // unit step fraction, whatever the sign of h). On a straight flat step
        // (zero acceleration at both ends and constant momentum), use the exact
        // closest approach of the segment so a long step past the origin cannot
        // undershoot via a cubic Hermite fit to r(t).
        let straight_flat = y1[4..8] == y[4..8] && f[4..8] == [0.0; 4] && f1[4..8] == [0.0; 4];
        let segment_min = if straight_flat {
            segment_min_radius([y[1], y[2], y[3]], [y1[1], y1[2], y1[3]])
        } else if v0 * h_taken < 0.0 && v1 * h_taken > 0.0 {
            hermite_min(r0, r1, v0, v1, h_taken)
        } else {
            r0.min(r1)
        };
        trace.min_radius = trace.min_radius.min(segment_min);
        let trapped1 = in_trap(&y1);
        if trapped0 && trapped1 {
            trapped_time += h_taken.abs();
        }
        trapped0 = trapped1;

        y = y1;
        f = f1;
        h = h_next;
        let mut state = RayState::unpack(&absolute(&y));
        if let Some((t_end, _)) = landing
            && !located
        {
            // Only an unshortened step ends exactly on t_end; a sky crossing
            // located inside it keeps the crossing's own time.
            state.x[0] = t_end;
        }

        // Sampled-backend brick face crossing: measure pre-projection drift,
        // re-project k^t onto the constraint cone on the far side, and
        // re-evaluate f (never carrying stale FSAL across brick boundaries).
        if let Some(b0) = brick0
            && let Some(b1) = metric.brick_id(&state.x)
            && b1 != b0
        {
            trace.face_crossings += 1;
            if state.x.iter().chain(state.k.iter()).all(|v| v.is_finite())
                && metric.valid(&state.x)
                && metric.in_domain(&state.x)
            {
                let face_drift = constraint_drift(metric, &state, kind);
                trace.max_face_null_drift = trace.max_face_null_drift.max(face_drift);
                if let Some(kt) =
                    reproject_time_component(metric, &state.x, &state.k, kind, direction)
                {
                    state.k[0] = kt;
                    y[4] = kt;
                    f = rhs_fn(&y);
                }
            }
        }

        // Past a wormhole's throat the ray goes on in the other side's
        // coordinates, where its derivative is another one (FSAL).
        if let Some((x, k)) = metric.change_sheet(&state.x, &state.k) {
            far = !far;
            // The throat is the least sphere there is: the step ended as far
            // below it as the other side's point is beyond it.
            let throat = 0.5 * (metric::spatial_norm(&state.x) + metric::spatial_norm(&x));
            trace.min_radius = trace.min_radius.max(throat);
            state = RayState { x, k };
            y[1..4].copy_from_slice(&x[1..4]);
            y[4..8].copy_from_slice(&k);
            f = rhs_fn(&y);
        }

        trace.state = state;
        trace.elapsed = y[0];
        observer(&state);

        if let Some(class) = state_checks(metric, &state, kind, limits, &mut trace.max_null_drift) {
            trace.class = if class == TerminationClass::Captured && trace.disk_crossings > 0 {
                TerminationClass::Disk
            } else {
                class
            };
            break;
        }
        if sky {
            trace.reached_sky = true;
            trace.class = if trace.disk_crossings > 0 {
                TerminationClass::Disk
            } else {
                sky_class(far)
            };
            break;
        }
        if trap_budget.is_some_and(|budget| trapped_time > budget)
            || metric.trapped_at_horizon(&state.x, &state.k, energy)
        {
            trace.class = TerminationClass::Trapped;
            break;
        }
        if landing.is_some() {
            break;
        }
        (brick0, h_cap_step) = step_limits(&y, &f);
    }
    trace.rhs_evaluations = evaluations;
    trace
}

/// Re-takes the step from `y` (inside the sphere) with Newton iteration on
/// the step size so that it ends on r = r_sky, safeguarded by bisection: the
/// iterate stays inside the bracket (0, h] in which r crosses r_sky, and a
/// Newton step that would leave it is replaced by the bracket midpoint. `full` is the accepted step
/// (end state, derivative, size h) that crossed the sphere. Returns the end
/// state, its derivative and the step size taken.
fn locate_sky_crossing(
    rhs_fn: &mut impl FnMut(&State) -> State,
    y: &State,
    f: &State,
    full: (State, State, f64),
    r_sky: f64,
    tol: Tolerances,
) -> (State, State, f64) {
    let r0 = radius(y);
    let h = full.2;
    // Bracket in units of the full step: r < r_sky at `lo`, r ≥ r_sky at `hi`.
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    let r1 = radius(&full.0);
    let mut best = full;
    let mut frac = ((r_sky - r0) / (r1 - r0)).clamp(0.0, 1.0);
    for _ in 0..60 {
        let trial = dopri5::step(rhs_fn, y, f, frac * h, tol);
        let residual = radius(&trial.y) - r_sky;
        best = (trial.y, trial.dydt, frac * h);
        if residual.abs() <= 4.0 * f64::EPSILON * r_sky {
            break;
        }
        if residual < 0.0 {
            lo = frac;
        } else {
            hi = frac;
        }
        let newton = frac - residual / (radial_rate(&trial.y, &trial.dydt) * h);
        frac = if newton > lo && newton < hi && newton.is_finite() {
            newton
        } else {
            0.5 * (lo + hi)
        };
    }
    best
}

/// Re-takes the step from `y` with safeguarded Newton iteration on the step
/// size so that it ends on the equatorial plane `z = 0`, given that `y[3]`
/// and `full.0[3]` lie on opposite sides of `z = 0` (half-open). Returns the
/// crossing state, its derivative, and the step size taken.
fn locate_equatorial_crossing(
    rhs_fn: &mut impl FnMut(&State) -> State,
    y: &State,
    f: &State,
    full: (State, State, f64),
    tol: Tolerances,
) -> (State, State, f64) {
    let z0 = y[3];
    let z1 = full.0[3];
    let h = full.2;
    if z1 == 0.0 {
        return full;
    }
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    let mut best = full;
    let mut frac = (z0 / (z0 - z1)).clamp(0.0, 1.0);
    let neg0 = z0 < 0.0;
    for _ in 0..60 {
        let trial = dopri5::step(rhs_fn, y, f, frac * h, tol);
        let z = trial.y[3];
        best = (trial.y, trial.dydt, frac * h);
        let scale = radius(&trial.y).max(1.0);
        if z.abs() <= 4.0 * f64::EPSILON * scale || (hi - lo) <= 4.0 * f64::EPSILON {
            break;
        }
        if (z < 0.0) == neg0 {
            lo = frac;
        } else {
            hi = frac;
        }
        let dz = trial.dydt[3] * h;
        let newton = frac - z / dz;
        frac = if newton > lo && newton < hi && newton.is_finite() {
            newton
        } else {
            0.5 * (lo + hi)
        };
    }
    best
}

/// Checks on an accepted state, in order: finite and valid metric
/// (INVALID_METRIC), inside the domain (OUT_OF_DOMAIN), constraint drift
/// within tolerance (NULL_DRIFT_EXCEEDED, so a final state that cannot be
/// trusted is never reported as SKY or CAPTURED), and the capture rule
/// (CAPTURED). Records the drift in `max_drift`.
fn state_checks<M: MetricProvider + ?Sized>(
    metric: &M,
    state: &RayState,
    kind: Kind,
    limits: &Limits,
    max_drift: &mut f64,
) -> Option<TerminationClass> {
    if !state.x.iter().chain(state.k.iter()).all(|v| v.is_finite()) || !metric.valid(&state.x) {
        return Some(TerminationClass::InvalidMetric);
    }
    if !metric.in_domain(&state.x) {
        return Some(TerminationClass::OutOfDomain);
    }
    let drift = constraint_drift(metric, state, kind);
    *max_drift = max_drift.max(drift);
    if drift.is_nan() || drift > limits.null_tolerance {
        return Some(TerminationClass::NullDriftExceeded);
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

    #[test]
    fn hermite_min_never_returns_negative() {
        // Steep symmetric slopes over a long step make the raw cubic undershoot
        // deep below zero; clamping keeps the estimated radius non-negative.
        let m = hermite_min(640.0, 10_000.0, -10.0, 10.0, 1000.0);
        assert!(m >= 0.0, "hermite_min returned negative radius {m}");
    }

    #[test]
    fn segment_min_radius_finds_exact_closest_approach() {
        let m = segment_min_radius([-640.0, -60.0, 0.0], [9_000.0, -60.0, 0.0]);
        assert!((m - 60.0).abs() < 1e-12, "{m}");
    }
}
