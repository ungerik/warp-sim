// warp-sim integrator module, milestone 1: the f32 port of the oracle's
// coordinate-time Dormand-Prince integrator (crates/geodesic/src/dopri5.rs and
// integrate.rs), with persistent ray state across dispatches (decision D10).
// Concatenated after the metric module (decision D8) by
// render::shader::integrator_source; it calls only the provider interface
// declared there (metric_at, geodesic_accel, metric_valid, metric_in_domain,
// metric_inside_horizon, scene).
//
// Time origin. The ray state carries τ = t − t_camera in x.x, as the oracle
// carries the elapsed time instead of t, so a large camera time costs no
// precision. The metric is evaluated at (τ, x⃗): exact for the static
// milestone-1 metrics; a time-dependent metric adds its time origin as a
// scene parameter.
//
// Fast math. wgpu compiles Metal shaders with Apple's default options, which
// enable fast math: NaN and infinity need not survive comparisons, so every
// finiteness test here reads the bit pattern instead (is_finite).
//
// Null re-projection. Unlike the f64 oracle, which only monitors the null
// constraint, this integrator puts the momentum back on the light cone after
// every accepted step: g(k,k) = 0 is solved for k^t with the spatial part kept
// (geodesic::complete_time_component), and the FSAL stage is re-evaluated at
// the projected state. Without it, a camera just outside the horizon fails:
// there k^t is of order (1 − 2M/r)^(−1/2) at the start and falls by orders of
// magnitude along the ray, so the f32 error budget of the early steps becomes
// a relative constraint error of order one near the horizon. The drift check
// therefore bounds the drift one step introduces (measured before its
// projection), and max_drift is the largest of those.
//
// Budget. One advance dispatch spends at most `batch.rhs_budget`
// right-hand-side evaluations per ray, counting rejected trials (Codex #6); a
// trial costs at most TRIAL_COST (six stages, FSAL, plus the re-evaluation
// after an accepted step's projection), and every dispatch makes at least one
// trial, so a budget below TRIAL_COST means one trial per dispatch. The ray
// carries everything the next trial needs (state, FSAL derivative, step size,
// controller), so the result does not depend on the budget.

const CLASS_ACTIVE: u32 = 0u;
const CLASS_SKY: u32 = 1u;
const CLASS_CAPTURED: u32 = 2u;
const CLASS_HULL: u32 = 3u;
const CLASS_MAX_STEPS: u32 = 4u;
const CLASS_STEP_UNDERFLOW: u32 = 5u;
const CLASS_NULL_DRIFT_EXCEEDED: u32 = 6u;
const CLASS_OUT_OF_DOMAIN: u32 = 7u;
const CLASS_INVALID_METRIC: u32 = 8u;
const CLASS_CANCELLED: u32 = 9u;

// Right-hand-side evaluations of one trial, at most: six stages and the FSAL
// re-evaluation after an accepted step's null re-projection.
const TRIAL_COST: u32 = 7u;

// Ray.status: the class in the low byte, the controller's "last trial was
// rejected" flag above it.
const STATUS_CLASS_MASK: u32 = 0xffu;
const STATUS_REJECTED: u32 = 0x100u;

// One ray in flight, mirrored by render::layout::GpuRay (96 bytes).
struct Ray {
    // (τ, x, y, z), τ = t − t_camera.
    x: vec4f,
    // Affine momentum k^μ, past-directed for camera rays.
    k: vec4f,
    // dY/dt at (x, k), the first stage of the next trial (FSAL):
    // fx = dx/dt = (1, k⃗/k^t), fk = dk/dt = a/k^t.
    fx: vec4f,
    fk: vec4f,
    // Next trial step Δt, signed like k^t.
    h: f32,
    // ln of the previous accepted error, floored at 1e-4 (PI controller).
    ln_facold: f32,
    // Smallest Euclidean coordinate radius so far.
    min_radius: f32,
    // Largest relative null-constraint drift one step introduced (before its
    // re-projection).
    max_drift: f32,
    // Accepted steps.
    steps: u32,
    // Right-hand-side evaluations, including rejected trials (saturating).
    rhs: u32,
    status: u32,
    // First word of the revision id the ray was started on.
    revision: u32,
}

// Per-revision render parameters, mirrored by render::layout::RenderParams.
// The camera tetrad is computed in f64 on the CPU (the oracle's camera frame).
struct RenderParams {
    // Camera event (0, x, y, z): τ = 0 at the camera.
    origin: vec4f,
    // The camera's static observer and its orthonormal spatial triad.
    u: vec4f,
    forward: vec4f,
    right: vec4f,
    up: vec4f,
    width: u32,
    height: u32,
    max_steps: u32,
    // What SKY rays show: SKY_GRID or SKY_STARS (render::Sky::code).
    sky: u32,
    tan_half_fov: f32,
    aspect: f32,
    rtol: f32,
    atol: f32,
    null_tolerance: f32,
    // The scene's unit of length (geodesic::Limits::length_unit).
    length_unit: f32,
    _pad1: f32,
    _pad2: f32,
}

// Per-batch parameters, mirrored by render::layout::BatchParams.
struct BatchParams {
    // First pixel (row-major) of the batch and its ray count.
    offset: u32,
    count: u32,
    rhs_budget: u32,
    probe_count: u32,
}

@group(0) @binding(0) var<storage, read_write> rays: array<Ray>;
@group(0) @binding(1) var image: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var diagnostics: texture_storage_2d<rgba32uint, write>;
@group(0) @binding(3) var<uniform> batch: BatchParams;
@group(0) @binding(4) var<storage, read_write> finished: atomic<u32>;
@group(0) @binding(5) var<storage, read> probe_pixels: array<u32>;
@group(0) @binding(6) var<storage, read_write> probe_rays: array<Ray>;
// The Milky Way's faint-star density (galaxy_density), and the same map as
// fill_density_map writes it, once per renderer, in a pipeline of its own.
@group(0) @binding(7) var density_map: texture_2d_array<f32>;
@group(0) @binding(8) var density_map_out: texture_storage_2d_array<r32float, write>;
@group(1) @binding(1) var<uniform> render: RenderParams;

// Dormand-Prince 5(4) tableau; the system is autonomous, so no c_i.
const A21: f32 = 1.0 / 5.0;
const A31: f32 = 3.0 / 40.0;
const A32: f32 = 9.0 / 40.0;
const A41: f32 = 44.0 / 45.0;
const A42: f32 = -56.0 / 15.0;
const A43: f32 = 32.0 / 9.0;
const A51: f32 = 19372.0 / 6561.0;
const A52: f32 = -25360.0 / 2187.0;
const A53: f32 = 64448.0 / 6561.0;
const A54: f32 = -212.0 / 729.0;
const A61: f32 = 9017.0 / 3168.0;
const A62: f32 = -355.0 / 33.0;
const A63: f32 = 46732.0 / 5247.0;
const A64: f32 = 49.0 / 176.0;
const A65: f32 = -5103.0 / 18656.0;
const A71: f32 = 35.0 / 384.0;
const A73: f32 = 500.0 / 1113.0;
const A74: f32 = 125.0 / 192.0;
const A75: f32 = -2187.0 / 6784.0;
const A76: f32 = 11.0 / 84.0;
const E1: f32 = 71.0 / 57600.0;
const E3: f32 = -71.0 / 16695.0;
const E4: f32 = 71.0 / 1920.0;
const E5: f32 = -17253.0 / 339200.0;
const E6: f32 = 22.0 / 525.0;
const E7: f32 = -1.0 / 40.0;

// DOPRI5 step control, as in dopri5.rs.
const SAFE: f32 = 0.9;
const BETA: f32 = 0.04;
const EXPO1: f32 = 0.17; // 0.2 − 0.75 BETA
const FACC1: f32 = 5.0;
const FACC2: f32 = 0.1;
const FACOLD_FLOOR: f32 = 1e-4;
const LN_FACOLD_FLOOR: f32 = -9.210340371976184; // ln 1e-4
// log(0) is −∞; errors below this floor give the same clamped step factor.
const ERR_FLOOR: f32 = 1e-30;

// geodesic::MAX_STEP_OVER_R and the step floor of integrate.rs, in f32.
const MAX_STEP_OVER_R: f32 = 1.0;
const F32_EPSILON: f32 = 1.1920929e-7;
const STEP_FLOOR_ULPS: f32 = 64.0;

// The integrated state Y = (x^μ, k^μ), or its derivative dY/dt.
struct Y {
    x: vec4f,
    k: vec4f,
}

fn is_finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

fn is_finite4(v: vec4f) -> bool {
    let e = bitcast<vec4u>(v) & vec4u(0x7f800000u);
    return all(e != vec4u(0x7f800000u));
}

// dY/dt: dx/dt = k/k^t, dk/dt = a/k^t (integrate.rs `rhs`).
fn rhs(y: Y) -> Y {
    let a = geodesic_accel(y.x, y.k);
    let inv = 1.0 / y.k.x;
    return Y(vec4f(1.0, y.k.yzw * inv), a * inv);
}

fn add_scaled(y: Y, h: f32, f: Y) -> Y {
    return Y(y.x + h * f.x, y.k + h * f.k);
}

struct Trial {
    // Fifth-order solution at t + h and its derivative (FSAL).
    y: Y,
    f: Y,
    // Error norm; meaningful only when `finite`.
    err: f32,
    finite: bool,
}

// One Dormand-Prince step of size h from y with derivative f0: six
// right-hand-side evaluations.
fn dp_step(y: Y, f0: Y, h: f32) -> Trial {
    let k2 = rhs(Y(y.x + h * (A21 * f0.x), y.k + h * (A21 * f0.k)));
    let k3 = rhs(Y(
        y.x + h * (A31 * f0.x + A32 * k2.x),
        y.k + h * (A31 * f0.k + A32 * k2.k),
    ));
    let k4 = rhs(Y(
        y.x + h * (A41 * f0.x + A42 * k2.x + A43 * k3.x),
        y.k + h * (A41 * f0.k + A42 * k2.k + A43 * k3.k),
    ));
    let k5 = rhs(Y(
        y.x + h * (A51 * f0.x + A52 * k2.x + A53 * k3.x + A54 * k4.x),
        y.k + h * (A51 * f0.k + A52 * k2.k + A53 * k3.k + A54 * k4.k),
    ));
    let k6 = rhs(Y(
        y.x + h * (A61 * f0.x + A62 * k2.x + A63 * k3.x + A64 * k4.x + A65 * k5.x),
        y.k + h * (A61 * f0.k + A62 * k2.k + A63 * k3.k + A64 * k4.k + A65 * k5.k),
    ));
    let y1 = Y(
        y.x + h * (A71 * f0.x + A73 * k3.x + A74 * k4.x + A75 * k5.x + A76 * k6.x),
        y.k + h * (A71 * f0.k + A73 * k3.k + A74 * k4.k + A75 * k5.k + A76 * k6.k),
    );
    let k7 = rhs(y1);

    let ex = h * (E1 * f0.x + E3 * k3.x + E4 * k4.x + E5 * k5.x + E6 * k6.x + E7 * k7.x);
    let ek = h * (E1 * f0.k + E3 * k3.k + E4 * k4.k + E5 * k5.k + E6 * k6.k + E7 * k7.k);
    let qx = ex / (render.atol + render.rtol * max(abs(y.x), abs(y1.x)));
    let qk = ek / (render.atol + render.rtol * max(abs(y.k), abs(y1.k)));
    let err = sqrt((dot(qx, qx) + dot(qk, qk)) / 8.0);
    let finite = is_finite(err) && is_finite4(y1.x) && is_finite4(y1.k)
        && is_finite4(k7.x) && is_finite4(k7.k);
    return Trial(y1, k7, err, finite);
}

// Hairer's initial step guess (dopri5.rs `initial_step`): one
// right-hand-side evaluation.
fn initial_step(y0: Y, f0: Y, direction: f32, h_max: f32, unit: f32) -> f32 {
    let skx = render.atol + render.rtol * abs(y0.x);
    let skk = render.atol + render.rtol * abs(y0.k);
    let dnf = dot(f0.x / skx, f0.x / skx) + dot(f0.k / skk, f0.k / skk);
    let dny = dot(y0.x / skx, y0.x / skx) + dot(y0.k / skk, y0.k / skk);
    var h = 1e-6 * unit;
    if (!(dnf <= 1e-10 || dny <= 1e-10)) {
        h = sqrt(dny / dnf) * 0.01;
    }
    h = min(h, h_max) * direction;
    let f1 = rhs(add_scaled(y0, h, f0));
    let dx = (f1.x - f0.x) / skx;
    let dk = (f1.k - f0.k) / skk;
    let der2 = sqrt(dot(dx, dx) + dot(dk, dk)) / abs(h);
    let der12 = max(der2, sqrt(dnf));
    var h1 = max(abs(h) * 1e-3, 1e-6 * unit);
    if (der12 > 1e-15) {
        h1 = pow(0.01 / der12, 0.2);
    }
    let hh = min(min(100.0 * abs(h), h1), h_max);
    if (is_finite(hh) && hh > 0.0) {
        return hh * direction;
    }
    return 1e-6 * unit * direction;
}

fn radius(x: vec4f) -> f32 {
    return length(x.yzw);
}

// d|x⃗|/dt from a state and its derivative.
fn radial_rate(y: Y, f: Y) -> f32 {
    return dot(y.x.yzw, f.x.yzw) / radius(y.x);
}

// The step cap max_step_over_r · max(r, L) (integrate.rs `h_cap`).
fn step_cap(r: f32) -> f32 {
    return MAX_STEP_OVER_R * max(r, render.length_unit);
}

// Minimum over s ∈ [0, 1] of the cubic Hermite interpolant of r(t) on a step
// of size h (integrate.rs `hermite_min`).
fn hermite_min(r0: f32, r1: f32, v0: f32, v1: f32, h: f32) -> f32 {
    let d0 = v0 * h;
    let d1 = v1 * h;
    let c2 = 3.0 * (r1 - r0) - 2.0 * d0 - d1;
    let c3 = 2.0 * (r0 - r1) + d0 + d1;
    var best = min(r0, r1);
    let qa = 3.0 * c3;
    let qb = 2.0 * c2;
    let qc = d0;
    var roots = array<f32, 2>(-1.0, -1.0);
    if (abs(qa) < 1e-30) {
        if (qb != 0.0) {
            roots[0] = -qc / qb;
        }
    } else {
        let disc = qb * qb - 4.0 * qa * qc;
        if (disc >= 0.0) {
            let sq = sqrt(disc);
            roots[0] = (-qb + sq) / (2.0 * qa);
            roots[1] = (-qb - sq) / (2.0 * qa);
        }
    }
    for (var i = 0u; i < 2u; i++) {
        let s = roots[i];
        if (s >= 0.0 && s <= 1.0) {
            best = min(best, r0 + s * (d0 + s * (c2 + s * c3)));
        }
    }
    return best;
}

// Cubic Hermite interpolation of the state across a step of size h, and its
// t-derivative, at fraction s.
fn hermite_at(y0: Y, f0: Y, y1: Y, f1: Y, h: f32, s: f32) -> Y {
    let s2 = s * s;
    let s3 = s2 * s;
    let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
    let h10 = (s3 - 2.0 * s2 + s) * h;
    let h01 = 3.0 * s2 - 2.0 * s3;
    let h11 = (s3 - s2) * h;
    return Y(
        h00 * y0.x + h10 * f0.x + h01 * y1.x + h11 * f1.x,
        h00 * y0.k + h10 * f0.k + h01 * y1.k + h11 * f1.k,
    );
}

fn hermite_rate_at(y0: Y, f0: Y, y1: Y, f1: Y, h: f32, s: f32) -> Y {
    let s2 = s * s;
    let d00 = (6.0 * s2 - 6.0 * s) / h;
    let d10 = 3.0 * s2 - 4.0 * s + 1.0;
    let d01 = (6.0 * s - 6.0 * s2) / h;
    let d11 = 3.0 * s2 - 2.0 * s;
    return Y(
        d00 * y0.x + d10 * f0.x + d01 * y1.x + d11 * f1.x,
        d00 * y0.k + d10 * f0.k + d01 * y1.k + d11 * f1.k,
    );
}

// The fraction s ∈ (0, 1] of the step at which the Hermite interpolant
// crosses r = r_sky, given r(0) < r_sky ≤ r(1). The oracle re-takes the step
// with Newton iteration instead; interpolation costs no right-hand-side
// evaluation, and on the weak-field step that reaches the sky its error is
// far below f32 resolution of the exit direction.
fn sky_fraction(y0: Y, f0: Y, y1: Y, f1: Y, h: f32) -> f32 {
    var lo = 0.0;
    var hi = 1.0;
    for (var i = 0u; i < 24u; i++) {
        let mid = 0.5 * (lo + hi);
        if (radius(hermite_at(y0, f0, y1, f1, h, mid).x) < scene.r_sky) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return hi;
}

// Puts k back on the null cone of g by solving g(k,k) = 0 for k^t with the
// spatial part kept, as geodesic::complete_time_component does, taking the
// root on k's side of the cone (the sign of k^t) nearest the current k^t.
// Inside a horizon a spatial momentum at the edge of the cone has a double
// root, and f32 rounding of the state puts the discriminant on either side of
// zero; then the vertex of the parabola, the k^t closest to the cone, is
// taken if its residual drift is within the null tolerance. Returns the
// drift left after the projection (0 on an exact root), or −1 when the
// momentum cannot be put back on the cone.
fn project_null(g: mat4x4f, alpha2: f32, k: ptr<function, vec4f>) -> f32 {
    let kv = *k;
    // g_tt (k^t)² + b k^t + c = 0 with b = 2 g_ti k^i, c = g_ij k^i k^j.
    let a = g[0][0];
    let b = 2.0 * dot(g[0].yzw, kv.yzw);
    let spatial = vec4f(0.0, kv.yzw);
    let c = dot(spatial, g * spatial);
    if (a == 0.0) {
        // On a Kerr-Schild horizon the constraint is linear in k^t.
        let t = -c / b;
        if (is_finite(t) && t * kv.x > 0.0) {
            (*k).x = t;
            return 0.0;
        }
        return -1.0;
    }
    let disc = b * b - 4.0 * a * c;
    if (!(disc >= 0.0)) {
        // No exact root (so a c > 0 and a ≠ 0): the vertex, with residual
        // g(k,k) = −disc / (4a).
        let t = -b / (2.0 * a);
        let residual = abs(disc / (4.0 * a)) / (alpha2 * t * t);
        if (is_finite(residual) && residual <= render.null_tolerance && t * kv.x > 0.0) {
            (*k).x = t;
            return residual;
        }
        return -1.0;
    }
    // Numerically stable roots q/a and c/q.
    var sb = 1.0;
    if (b < 0.0) {
        sb = -1.0;
    }
    let q = -0.5 * (b + sb * sqrt(disc));
    var roots = array<f32, 2>(q / a, 0.0);
    if (q != 0.0) {
        roots[1] = c / q;
    }
    var found = false;
    var best = kv.x;
    for (var i = 0u; i < 2u; i++) {
        let t = roots[i];
        if (is_finite(t) && t * kv.x > 0.0
            && (!found || abs(t - kv.x) < abs(best - kv.x))) {
            best = t;
            found = true;
        }
    }
    if (!found) {
        return -1.0;
    }
    (*k).x = best;
    return 0.0;
}

// Checks on an accepted state, as integrate.rs `state_checks` (finite and
// valid metric, inside the domain, constraint drift within tolerance, the
// capture rule), with the null re-projection between the drift check and the
// capture rule: a momentum that cannot be put back on the light cone ends
// NULL_DRIFT_EXCEEDED, so an untrusted state is never reported CAPTURED.
// Records the step's drift (and any residual the projection leaves) in
// max_drift. Returns CLASS_ACTIVE, with k projected, when the ray goes on.
//
// At the camera (`at_camera`) k is projected before its drift is judged: the
// start ray k = d − u is a difference of two vectors that near a horizon are
// both of order (1 − 2M/r)^(−1/2), so the f32 rounding of the camera frame
// alone can exceed the tolerance, and that rounding is not integration drift.
fn accept_state(x: vec4f, k: ptr<function, vec4f>, max_drift: ptr<function, f32>, at_camera: bool) -> u32 {
    if (!is_finite4(x) || !is_finite4(*k) || !metric_valid(x)) {
        return CLASS_INVALID_METRIC;
    }
    if (!metric_in_domain(x)) {
        return CLASS_OUT_OF_DOMAIN;
    }
    let m = metric_at(x);
    let alpha2 = -1.0 / m.g_inv[0][0];
    if (at_camera && project_null(m.g, alpha2, k) < 0.0) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    let kv = *k;
    let drift = abs(dot(kv, m.g * kv)) / (alpha2 * kv.x * kv.x);
    if (!is_finite(drift)) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    *max_drift = max(*max_drift, drift);
    if (drift > render.null_tolerance) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    let residual = project_null(m.g, alpha2, k);
    if (residual < 0.0) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    *max_drift = max(*max_drift, residual);
    if (metric_inside_horizon(x)) {
        return CLASS_CAPTURED;
    }
    return CLASS_ACTIVE;
}

// The numbered sky grid of crates/oracle/src/sky.rs: 10° cells, dark lines
// 0.35° either side of every cell edge, twelve hues by longitude cell,
// checkered by 0.55.
fn near_line(angle: f32) -> bool {
    let m = angle % 10.0;
    return m < 0.35 || 10.0 - m < 0.35;
}

fn sky_color(d: vec3f) -> vec3f {
    let theta = degrees(acos(clamp(d.z, -1.0, 1.0)));
    var phi = degrees(atan2(d.y, d.x));
    if (phi < 0.0) {
        phi += 360.0;
    }
    if (phi >= 360.0) {
        phi -= 360.0;
    }
    if (near_line(theta) || near_line(phi)) {
        return vec3f(20.0);
    }
    var palette = array<vec3f, 12>(
        vec3f(230.0, 25.0, 75.0),
        vec3f(245.0, 130.0, 48.0),
        vec3f(255.0, 225.0, 25.0),
        vec3f(210.0, 245.0, 60.0),
        vec3f(60.0, 180.0, 75.0),
        vec3f(70.0, 240.0, 240.0),
        vec3f(0.0, 130.0, 200.0),
        vec3f(145.0, 30.0, 180.0),
        vec3f(240.0, 50.0, 230.0),
        vec3f(250.0, 190.0, 212.0),
        vec3f(170.0, 255.0, 195.0),
        vec3f(255.0, 250.0, 200.0),
    );
    let lat = min(u32(theta / 10.0), 17u);
    let lon = min(u32(phi / 10.0), 35u);
    var scale = 0.55;
    if ((lat + lon) % 2u == 0u) {
        scale = 1.0;
    }
    return floor(palette[lon % 12u] * scale);
}

// ---- The star sky (render::Sky::Stars) ----
//
// The showcase's sky: stars down to magnitude 15 in about the counts of
// the real sky (star_count), with
// blackbody colours, and a Milky Way band with a bulge and dust lanes. It is
// procedural, a function of the exit direction alone (and of the pixel
// size, which sets how large a star is drawn and how faint a star still
// shows): every camera and every frame paints the same sky, and there is no
// texture to load and no seam to see. It is not the real sky. The one thing
// precomputed is the Milky Way's density of faint stars, which every star
// that might lie near a pixel needs: a cube map of it, computed by the GPU
// once per renderer from the same function as the glow (fill_density_map),
// costs a star four texel reads instead of the Milky Way's noise.
//
// Stars are discs of the camera's pixel size. A ray samples one direction
// per pixel, so a star smaller than a pixel would be hit by chance; each star
// is a Gaussian of STAR_SIGMA camera pixels with its flux spread over it.
// The sky is exposed for its radiance, as a camera of fixed f-number is: a
// star's light per pixel grows as the pixels shrink, so a narrow field of
// view shows fainter stars, and a live view's preview, stretched over the
// full image, is the full image blurred and no brighter. Lensing stretches
// the discs into arcs and keeps their surface brightness, as it does for
// any extended source; where it shrinks them below a pixel they are hit by
// chance, which only averaging several rays per pixel removes. A disc ends
// at STAR_REACH standard deviations, faded to zero there, so the brightest
// stars, saturated far out, have no hard rim.
//
// Each magnitude class lives on a grid of cells over the six faces of an
// equi-angular cube map, at most one star per cell, placed at least
// STAR_MARGIN of the cell inside it, whatever the pixel size: a star is in
// the same place in every image, a preview and its full image alike. A pixel
// looks at the cell it lies in, and at its eight neighbours (across a cube
// edge on the next face) when a disc can reach past the margin. A class
// whose discs would reach past the neighbours, cells smaller than a star at
// this pixel size, is left out: at a full-HD 60° view that starts at
// magnitude 11, whose stars show at about 4/255 at their brightest.

const SKY_GRID: u32 = 0u;
const SKY_STARS: u32 = 1u;

const PI: f32 = 3.14159265;
// The brightest magnitude class and the number of classes; class c holds
// the stars of magnitude STAR_BRIGHTEST + c to STAR_BRIGHTEST + c + 1, so
// the faintest are of magnitude STAR_BRIGHTEST + STAR_CLASSES (15).
const STAR_BRIGHTEST: f32 = -1.0;
const STAR_CLASSES: u32 = 16u;
// A star's standard deviation in camera pixels, the radius its disc ends at
// in standard deviations, and how far inside its cell a star lies, as a
// share of the cell.
const STAR_SIGMA: f32 = 0.75;
const STAR_REACH: f32 = 3.0;
const STAR_MARGIN: f32 = 0.25;
// The magnitude whose star, centred on a pixel of STAR_REFERENCE_PIXEL
// radians (about a 770-row image at a 60° field of view, the demo's canvas
// and poster), fills it to 1 before tone mapping.
const STAR_FULL_PIXEL: f32 = 3.0;
const STAR_REFERENCE_PIXEL: f32 = 1.5e-3;
// Share of the cells of a class that hold a star, before the Milky Way's
// density.
const STAR_CELL_SHARE: f32 = 0.35;
// The magnitudes over which stars go from ignoring the Milky Way (bright,
// near) to following its density (faint, far).
const STAR_CROWDING_FROM: f32 = 3.0;
const STAR_CROWDING_FULL: f32 = 7.0;
// The Milky Way: its pole and its centre, unit vectors in the scene's
// coordinates, and the third axis of that frame (pole × centre). The band
// passes behind the hole of the demo's default view, its bulge just beside.
const GALACTIC_POLE: vec3f = vec3f(-0.54800342, 0.17934658, 0.81702329);
const GALACTIC_CENTRE: vec3f = vec3f(0.31305629, 0.94973339, 0.00149872);
const GALACTIC_EAST: vec3f = vec3f(-0.77568551, 0.25659559, -0.57660272);

// Chris Wellons' lowbias32 integer hash.
fn hash_u32(v: u32) -> u32 {
    var h = v;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

fn hash4(a: u32, b: u32, c: u32, d: u32) -> u32 {
    return hash_u32(a ^ hash_u32(b ^ hash_u32(c ^ hash_u32(d))));
}

// A uniform number in [0, 1) from 24 bits of a hash.
fn unit_float(h: u32) -> f32 {
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

// A direction on the equi-angular cube map: its face and (u, v) in [0, 1]².
struct CubePoint {
    face: u32,
    uv: vec2f,
}

fn cube_point(d: vec3f) -> CubePoint {
    let a = abs(d);
    var face = 0u;
    var p = d.yz;
    var m = a.x;
    if (a.x >= a.y && a.x >= a.z) {
        face = select(1u, 0u, d.x > 0.0);
    } else if (a.y >= a.z) {
        face = select(3u, 2u, d.y > 0.0);
        p = d.zx;
        m = a.y;
    } else {
        face = select(5u, 4u, d.z > 0.0);
        p = d.xy;
        m = a.z;
    }
    let w = atan(p / m) * (4.0 / PI);
    return CubePoint(face, clamp(0.5 * (w + 1.0), vec2f(0.0), vec2f(1.0)));
}

// The unit direction of a point of the cube map (cube_point's inverse).
fn cube_direction(face: u32, uv: vec2f) -> vec3f {
    let q = tan((2.0 * uv - 1.0) * (PI / 4.0));
    switch face {
        case 0u: { return normalize(vec3f(1.0, q.x, q.y)); }
        case 1u: { return normalize(vec3f(-1.0, q.x, q.y)); }
        case 2u: { return normalize(vec3f(q.y, 1.0, q.x)); }
        case 3u: { return normalize(vec3f(q.y, -1.0, q.x)); }
        case 4u: { return normalize(vec3f(q.x, q.y, 1.0)); }
        default: { return normalize(vec3f(q.x, q.y, -1.0)); }
    }
}

// Smooth value noise on the integer lattice, in [0, 1].
fn lattice(c: vec3i) -> f32 {
    return unit_float(hash4(bitcast<u32>(c.x), bitcast<u32>(c.y), bitcast<u32>(c.z), 0x5bd1e995u));
}

fn value_noise(p: vec3f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec3i(i);
    let x00 = mix(lattice(c), lattice(c + vec3i(1, 0, 0)), u.x);
    let x10 = mix(lattice(c + vec3i(0, 1, 0)), lattice(c + vec3i(1, 1, 0)), u.x);
    let x01 = mix(lattice(c + vec3i(0, 0, 1)), lattice(c + vec3i(1, 0, 1)), u.x);
    let x11 = mix(lattice(c + vec3i(0, 1, 1)), lattice(c + vec3i(1, 1, 1)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

// Four octaves of value noise, in [0, 1].
fn fbm(p: vec3f) -> f32 {
    var sum = 0.0;
    var amplitude = 0.5;
    var q = p;
    for (var i = 0u; i < 4u; i++) {
        sum += amplitude * value_noise(q);
        q = q * 2.03 + vec3f(17.1, 31.7, 7.3);
        amplitude *= 0.5;
    }
    return sum / 0.9375;
}

// The Milky Way at a direction: its glow (linear RGB) and the density of
// faint stars there relative to the sky's mean.
struct Galaxy {
    glow: vec3f,
    density: f32,
}

fn galaxy(d: vec3f) -> Galaxy {
    let b = asin(clamp(dot(d, GALACTIC_POLE), -1.0, 1.0));
    let l = atan2(dot(d, GALACTIC_EAST), dot(d, GALACTIC_CENTRE));
    let deg = 180.0 / PI;
    let bd = b * deg;
    let ld = l * deg;
    // A thin disk, thicker and brighter towards the centre, and the bulge,
    // both broken into star clouds.
    let thickness = 3.0 + 4.0 * exp(-(ld * ld) / 1600.0);
    let disk = exp(-(bd * bd) / (thickness * thickness)) * (0.3 + 0.7 * exp(-(ld * ld) / 3600.0));
    let bulge = exp(-(ld * ld + 2.5 * bd * bd) / 196.0);
    let cloud = fbm(d * 6.0) * (0.45 + 0.9 * fbm(d * 24.0 + vec3f(3.7, 6.1, 2.2)));
    let clumps = 0.1 + 2.2 * cloud * cloud;
    // Dust: patchy lanes along the plane, redder light through them.
    let lane = exp(-((bd + 0.6) * (bd + 0.6)) / 6.0);
    let patches = smoothstep(0.35, 0.7, fbm(d * 13.0 + vec3f(5.2, 1.3, 9.1)));
    let tau = 2.4 * lane * patches + 0.9 * disk * smoothstep(0.5, 0.8, fbm(d * 27.0 + vec3f(2.9, 8.4, 3.3)));
    let extinction = exp(-tau * vec3f(1.3, 1.0, 0.75));
    // Faint emission nebulae along the plane.
    let nebula = disk * smoothstep(0.62, 0.85, fbm(d * 17.0 + vec3f(9.7, 4.1, 0.6)));
    let disk_colour = vec3f(1.0, 0.94, 0.86);
    let bulge_colour = vec3f(1.0, 0.78, 0.52);
    let nebula_colour = vec3f(1.0, 0.32, 0.42);
    let glow = (0.06 * disk * clumps * disk_colour + 0.16 * bulge * clumps * bulge_colour
        + 0.035 * nebula * nebula_colour) * extinction;
    let density = (0.45 + 3.0 * disk * clumps + 2.0 * bulge) * exp(-tau);
    return Galaxy(glow, density);
}

// The colour of a blackbody of temperature t (kelvin, 1667 to 25000) in
// linear sRGB, its largest channel 1: the Planckian locus of Kim et al.
// (2002) in CIE 1931 xy, to XYZ, to sRGB (D65).
fn blackbody(t: f32) -> vec3f {
    let k = 1000.0 / t;
    var x: f32;
    if (t <= 4000.0) {
        x = ((-0.2661239 * k - 0.2343589) * k + 0.8776956) * k + 0.179910;
    } else {
        x = ((-3.0258469 * k + 2.1070379) * k + 0.2226347) * k + 0.240390;
    }
    var y: f32;
    if (t <= 2222.0) {
        y = ((-1.1063814 * x - 1.34811020) * x + 2.18555832) * x - 0.20219683;
    } else if (t <= 4000.0) {
        y = ((-0.9549476 * x - 1.37418593) * x + 2.09137015) * x - 0.16748867;
    } else {
        y = ((3.0817580 * x - 5.87338670) * x + 3.75112997) * x - 0.37001483;
    }
    let xyz = vec3f(x / y, 1.0, (1.0 - x - y) / y);
    let rgb = max(vec3f(
        3.2406 * xyz.x - 1.5372 * xyz.y - 0.4986 * xyz.z,
        -0.9689 * xyz.x + 1.8758 * xyz.y + 0.0415 * xyz.z,
        0.0557 * xyz.x - 0.2040 * xyz.y + 1.0570 * xyz.z,
    ), vec3f(0.0));
    return rgb / max(max(rgb.r, rgb.g), rgb.b);
}

// The sRGB encoding of a linear value in [0, 1].
fn srgb_encode(c: vec3f) -> vec3f {
    let low = 12.92 * c;
    let high = 1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3f(0.0031308));
}

// Stars brighter than magnitude m over the whole sky, about as many as the
// real sky has: log10 N = 0.5 m + 0.6 to magnitude 9, then flattening.
fn star_count(m: f32) -> f32 {
    if (m <= 9.0) {
        return pow(10.0, 0.5 * m + 0.6);
    }
    return pow(10.0, 5.1 + 0.38 * (m - 9.0));
}

// The light the star of class c (magnitudes m to m + 1, `share` of the
// cells holding one) in `cell` of `face` (n cells a side) sends into
// direction d, for discs of standard deviation sigma.
fn star_light(face: u32, cell: vec2f, n: f32, c: u32, m: f32, share: f32, d: vec3f, sigma: f32) -> vec3f {
    let h = hash4(face, u32(cell.x), u32(cell.y), c);
    let h1 = hash_u32(h ^ 0x68e31da4u);
    let h2 = hash_u32(h1 ^ 0xb5297a4du);
    let at = STAR_MARGIN + (1.0 - 2.0 * STAR_MARGIN) * vec2f(unit_float(h1), unit_float(h2));
    let s = cube_direction(face, (cell + at) / n);
    let chord = length(d - s);
    let reach = STAR_REACH * sigma;
    if (chord >= reach) {
        return vec3f(0.0);
    }
    // Bright stars are near and lie anywhere; faint ones follow the Milky
    // Way (its density at the star, so a star is whole or absent).
    var crowding = 1.0;
    if (m > STAR_CROWDING_FROM) {
        let follows = smoothstep(STAR_CROWDING_FROM, STAR_CROWDING_FULL, m);
        crowding = mix(1.0, galaxy_density(face, (cell + at) / n), follows);
    }
    if (unit_float(h) >= share * crowding) {
        return vec3f(0.0);
    }
    let h3 = hash_u32(h2 ^ 0x1b873593u);
    let h4 = hash_u32(h3 ^ 0xcc9e2d51u);
    let magnitude = m + unit_float(h3);
    // Mostly F to K stars, some M dwarfs and a few hot blue ones.
    let r = unit_float(h4);
    var t = 3300.0 + 6500.0 * r * r;
    if (r > 0.93) {
        t = 10000.0 + 200000.0 * (r - 0.93);
    }
    let x = chord / reach;
    let window = (1.0 - x * x) * (1.0 - x * x);
    let profile = exp(-0.5 * chord * chord / (sigma * sigma)) * window;
    return pow(10.0, -0.4 * magnitude) * profile * blackbody(min(t, 25000.0));
}

// The star sky in direction d (a unit vector), as sRGB values in [0, 1].
// The cells whose stars can light a pixel in cell `own` of `face`, of n
// cells a side: its own and, `span` deep, its neighbours, a neighbour across
// a cube edge as the cell of the next face there; each as (face, x, y), in
// rows from the lowest. Each cell once: near a corner two neighbours beyond
// the edges can fall in one cell of the next face. Cells on the pixel's own
// face are always distinct, and at most five of the nine lie across an edge
// (a row and a column).
struct StarCells {
    cells: array<vec3u, 9>,
    count: u32,
}

fn star_cells(face: u32, own: vec2f, n: f32, span: i32) -> StarCells {
    var near: StarCells;
    near.count = 0u;
    for (var dy = -span; dy <= span; dy++) {
        for (var dx = -span; dx <= span; dx++) {
            var f = face;
            var cell = own + vec2f(f32(dx), f32(dy));
            if (any(cell < vec2f(0.0)) || any(cell >= vec2f(n))) {
                // Across a cube edge: the cell of the next face there.
                let next = cube_point(cube_direction(f, (cell + 0.5) / n));
                f = next.face;
                cell = min(floor(next.uv * n), vec2f(n - 1.0));
                let key = vec3u(f, u32(cell.x), u32(cell.y));
                var counted = false;
                for (var k = 0u; k < near.count; k++) {
                    counted = counted || all(near.cells[k] == key);
                }
                if (counted) {
                    continue;
                }
            }
            near.cells[near.count] = vec3u(f, u32(cell.x), u32(cell.y));
            near.count += 1u;
        }
    }
    return near;
}

fn star_sky(d: vec3f) -> vec3f {
    // The angle one camera pixel spans at the image centre, and the stars'
    // standard deviation on the sky.
    let pixel = 2.0 * render.tan_half_fov / f32(render.height);
    let sigma = STAR_SIGMA * pixel;
    let reach = STAR_REACH * sigma;
    // A star of STAR_FULL_PIXEL centred on a pixel of STAR_REFERENCE_PIXEL
    // fills it to 1; on larger pixels its flux spreads over more sky.
    let exposure = pow(10.0, 0.4 * STAR_FULL_PIXEL) * (STAR_REFERENCE_PIXEL / pixel) * (STAR_REFERENCE_PIXEL / pixel);
    let point = cube_point(d);
    let galaxy = galaxy(d);
    var stars = vec3f(0.0);
    for (var c = 0u; c < STAR_CLASSES; c++) {
        let m = STAR_BRIGHTEST + f32(c);
        // Stars of the class over the whole sky, and cells per face side
        // so that about STAR_CELL_SHARE of them hold one.
        let count = star_count(m + 1.0) - star_count(m);
        let n = max(1.0, floor(sqrt(count / (6.0 * STAR_CELL_SHARE))));
        let share = count / (6.0 * n * n);
        // The cell's smallest angular size on the equi-angular map is
        // about 1.11 / n. Classes get finer cells as they get fainter.
        let cell_size = 1.11 / n;
        if (reach > (1.0 + STAR_MARGIN) * cell_size) {
            break;
        }
        let own = min(floor(point.uv * n), vec2f(n - 1.0));
        // A disc reaches past the margin into the neighbouring cells.
        var span = 0;
        if (reach > STAR_MARGIN * cell_size) {
            span = 1;
        }
        let near = star_cells(point.face, own, n, span);
        for (var k = 0u; k < near.count; k++) {
            let cell = near.cells[k];
            stars += star_light(cell.x, vec2f(f32(cell.y), f32(cell.z)), n, c, m, share, d, sigma);
        }
    }
    return srgb_encode(1.0 - exp(-(galaxy.glow + exposure * stars)));
}

// Texels a side of each face of the density map, corner-aligned: texel
// (i, j) of a face holds the density at uv = (i, j) / (DENSITY_MAP_SIZE − 1),
// so the texels on a cube edge hold the same directions on both faces and
// the map is continuous across the edges. About 0.18° a texel: the
// density's finest noise is about 0.25° across.
const DENSITY_MAP_SIZE: u32 = 512u;

// The faint-star density of the Milky Way at point uv of a face of the cube
// map, relative to the sky's mean: the density map, interpolated bilinearly.
fn galaxy_density(face: u32, uv: vec2f) -> f32 {
    let last = f32(DENSITY_MAP_SIZE - 1u);
    let x = clamp(uv, vec2f(0.0), vec2f(1.0)) * last;
    let i = min(vec2u(x), vec2u(DENSITY_MAP_SIZE - 2u));
    let f = x - vec2f(i);
    let d00 = textureLoad(density_map, i, face, 0).r;
    let d10 = textureLoad(density_map, i + vec2u(1u, 0u), face, 0).r;
    let d01 = textureLoad(density_map, i + vec2u(0u, 1u), face, 0).r;
    let d11 = textureLoad(density_map, i + vec2u(1u, 1u), face, 0).r;
    return mix(mix(d00, d10, f.x), mix(d01, d11, f.x), f.y);
}

// Fills the density map: invocation x of row y is texel x % SIZE, x / SIZE of
// face y, for a dispatch of SIZE² / 64 workgroups by 6.
@compute @workgroup_size(64)
fn fill_density_map(@builtin(global_invocation_id) gid: vec3u) {
    let n = DENSITY_MAP_SIZE;
    if (gid.x >= n * n || gid.y >= 6u) {
        return;
    }
    let texel = vec2u(gid.x % n, gid.x / n);
    let d = cube_direction(gid.y, vec2f(texel) / f32(n - 1u));
    textureStore(density_map_out, texel, gid.y, vec4f(galaxy(d).density, 0.0, 0.0, 1.0));
}

// Flag colours of sky.rs `class_color`.
fn class_color(code: u32) -> vec3f {
    switch code {
        case CLASS_CAPTURED: { return vec3f(0.0, 0.0, 0.0); }
        case CLASS_HULL: { return vec3f(128.0, 128.0, 128.0); }
        case CLASS_MAX_STEPS: { return vec3f(255.0, 0.0, 255.0); }
        case CLASS_STEP_UNDERFLOW: { return vec3f(255.0, 255.0, 0.0); }
        case CLASS_NULL_DRIFT_EXCEEDED: { return vec3f(255.0, 128.0, 0.0); }
        case CLASS_OUT_OF_DOMAIN: { return vec3f(0.0, 255.0, 255.0); }
        case CLASS_INVALID_METRIC: { return vec3f(255.0, 0.0, 0.0); }
        default: { return vec3f(0.0, 0.0, 96.0); }
    }
}

// Terminates ray i of the batch with `class`: the image texel (sRGB values;
// the grid's and the flag colours are 8-bit values / 255, so a readback
// recovers the bytes exactly), the diagnostics
// texel (class, steps, right-hand-side evaluations, revision word) and the
// finished counter.
fn finish(i: u32, ray: ptr<function, Ray>, code: u32) {
    (*ray).status = ((*ray).status & ~STATUS_CLASS_MASK) | code;
    var colour = class_color(code) / 255.0;
    if (code == CLASS_SKY) {
        let d = normalize((*ray).k.yzw);
        if (render.sky == SKY_STARS) {
            colour = star_sky(d);
        } else {
            colour = sky_color(d) / 255.0;
        }
    }
    let p = batch.offset + i;
    let texel = vec2u(p % render.width, p / render.width);
    textureStore(image, texel, vec4f(colour, 1.0));
    textureStore(diagnostics, texel, vec4u(code, (*ray).steps, (*ray).rhs, (*ray).revision));
    atomicAdd(&finished, 1u);
}

fn add_rhs(count: u32, n: u32) -> u32 {
    if (count > 0xffffffffu - n) {
        return 0xffffffffu;
    }
    return count + n;
}

// Starts ray i of the batch at the camera: the backward pixel ray of the
// oracle's camera frame (k = d − u, so g(k, u) = 1), the start checks of
// integrate.rs, the FSAL derivative and the initial step (two right-hand-side
// evaluations).
@compute @workgroup_size(64)
fn init_rays(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= batch.count) {
        return;
    }
    let p = batch.offset + i;
    let px = p % render.width;
    let py = p / render.width;
    let ndc_x = 2.0 * ((f32(px) + 0.5) / f32(render.width)) - 1.0;
    let ndc_y = 1.0 - 2.0 * ((f32(py) + 0.5) / f32(render.height));
    let a = ndc_x * render.tan_half_fov * render.aspect;
    let b = ndc_y * render.tan_half_fov;
    let inv = 1.0 / sqrt(1.0 + a * a + b * b);
    let d = (render.forward + a * render.right + b * render.up) * inv;

    var ray: Ray;
    ray.x = render.origin;
    ray.k = d - render.u;
    ray.fx = vec4f(0.0);
    ray.fk = vec4f(0.0);
    ray.h = 0.0;
    ray.ln_facold = LN_FACOLD_FLOOR;
    ray.min_radius = radius(ray.x);
    ray.max_drift = 0.0;
    ray.steps = 0u;
    ray.rhs = 0u;
    ray.status = CLASS_ACTIVE;
    ray.revision = scene.revision.x;

    var code = CLASS_ACTIVE;
    if (ray.k.x == 0.0 || !is_finite(ray.k.x)) {
        code = CLASS_INVALID_METRIC;
    }
    if (code == CLASS_ACTIVE) {
        // WGSL forbids two pointer arguments into one variable when one is
        // written (Tint rejects `&ray.k, &ray.max_drift`): k goes through a
        // copy.
        var k = ray.k;
        code = accept_state(ray.x, &k, &ray.max_drift, true);
        ray.k = k;
    }
    if (code == CLASS_ACTIVE && ray.min_radius >= scene.r_sky
        && dot(ray.x.yzw, ray.k.yzw) > 0.0) {
        // Already on or beyond the sky sphere and moving outward.
        code = CLASS_SKY;
    }
    if (code == CLASS_ACTIVE) {
        let y = Y(ray.x, ray.k);
        let f = rhs(y);
        let direction = sign(ray.k.x);
        ray.h = initial_step(y, f, direction, step_cap(radius(y.x)), render.length_unit);
        ray.fx = f.x;
        ray.fk = f.k;
        ray.rhs = 2u;
    }
    if (code != CLASS_ACTIVE) {
        finish(i, &ray, code);
    }
    rays[i] = ray;
}

// Advances every active ray of the batch by at most `batch.rhs_budget`
// right-hand-side evaluations (at least one trial). The loop body is the
// loop of integrate.rs `integrate` without t_end.
@compute @workgroup_size(64)
fn advance(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= batch.count) {
        return;
    }
    // Every ray of the batch has finished: the dispatches queued before the
    // CPU learns so are no-ops, and this skips loading 96 bytes per ray.
    if (atomicLoad(&finished) >= batch.count) {
        return;
    }
    var ray = rays[i];
    if ((ray.status & STATUS_CLASS_MASK) != CLASS_ACTIVE) {
        return;
    }
    if (ray.revision != scene.revision.x) {
        // Advanced with another revision's parameters: never mix two
        // revisions in one ray.
        finish(i, &ray, CLASS_CANCELLED);
        rays[i] = ray;
        return;
    }
    let direction = sign(ray.k.x);
    let unit = render.length_unit;
    var y = Y(ray.x, ray.k);
    var f = Y(ray.fx, ray.fk);
    var code = CLASS_ACTIVE;
    var used = 0u;
    loop {
        if (used > 0u && (used >= batch.rhs_budget || batch.rhs_budget - used < TRIAL_COST)) {
            break;
        }
        if (ray.steps >= render.max_steps) {
            code = CLASS_MAX_STEPS;
            break;
        }
        let r0 = radius(y.x);
        let h_try = min(abs(ray.h), step_cap(r0)) * direction;
        if (abs(h_try) <= STEP_FLOOR_ULPS * F32_EPSILON * max(abs(y.x.x), unit)) {
            code = CLASS_STEP_UNDERFLOW;
            break;
        }

        let trial = dp_step(y, f, h_try);
        used += 6u;
        ray.rhs = add_rhs(ray.rhs, 6u);

        // PI controller (dopri5.rs `Controller::decide`).
        let rejected_before = (ray.status & STATUS_REJECTED) != 0u;
        if (!trial.finite) {
            ray.status |= STATUS_REJECTED;
            ray.h = h_try * FACC2;
            continue;
        }
        let ln_err = log(max(trial.err, ERR_FLOOR));
        if (trial.err > 1.0) {
            ray.status |= STATUS_REJECTED;
            ray.h = h_try / min(FACC1, exp(EXPO1 * ln_err) / SAFE);
            continue;
        }
        let fac = clamp(exp(EXPO1 * ln_err - BETA * ray.ln_facold) / SAFE, FACC2, FACC1);
        var h_next = h_try / fac;
        if (rejected_before && abs(h_next) > abs(h_try)) {
            h_next = h_try;
        }
        if (trial.err > FACOLD_FLOOR) {
            ray.ln_facold = ln_err;
        } else {
            ray.ln_facold = LN_FACOLD_FLOOR;
        }
        ray.status &= ~STATUS_REJECTED;

        // Accepted.
        var y1 = trial.y;
        var f1 = trial.f;
        var h_taken = h_try;
        var sky = false;
        // Outward means dr/dλ = x⃗·k⃗/r > 0.
        if (radius(y1.x) >= scene.r_sky && dot(y1.x.yzw, y1.k.yzw) > 0.0) {
            if (r0 < scene.r_sky) {
                let s = sky_fraction(y, f, y1, f1, h_try);
                let y_s = hermite_at(y, f, y1, f1, h_try, s);
                f1 = hermite_rate_at(y, f, y1, f1, h_try, s);
                y1 = y_s;
                h_taken = s * h_try;
            }
            sky = true;
        }
        ray.steps += 1u;
        let r1 = radius(y1.x);
        let v0 = radial_rate(y, f);
        let v1 = radial_rate(y1, f1);
        var segment_min = min(r0, r1);
        if (v0 * h_taken < 0.0 && v1 * h_taken > 0.0) {
            segment_min = hermite_min(r0, r1, v0, v1, h_taken);
        }
        ray.min_radius = min(ray.min_radius, segment_min);
        y = y1;
        f = f1;
        ray.h = h_next;

        code = accept_state(y.x, &y.k, &ray.max_drift, false);
        if (code != CLASS_ACTIVE) {
            break;
        }
        if (sky) {
            code = CLASS_SKY;
            break;
        }
        // The FSAL stage of the projected state.
        f = rhs(y);
        used += 1u;
        ray.rhs = add_rhs(ray.rhs, 1u);
    }
    ray.x = y.x;
    ray.k = y.k;
    ray.fx = f.x;
    ray.fk = f.k;
    if (code != CLASS_ACTIVE) {
        finish(i, &ray, code);
    }
    rays[i] = ray;
}

// Cancels every active ray of the batch (its revision was superseded).
@compute @workgroup_size(64)
fn cancel(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= batch.count) {
        return;
    }
    var ray = rays[i];
    if ((ray.status & STATUS_CLASS_MASK) != CLASS_ACTIVE) {
        return;
    }
    finish(i, &ray, CLASS_CANCELLED);
    rays[i] = ray;
}

// Copies the rays of the probe pixels that lie in this batch to their probe
// slots; run once the batch has finished.
@compute @workgroup_size(64)
fn gather_probes(@builtin(global_invocation_id) gid: vec3u) {
    let j = gid.x;
    if (j >= batch.probe_count) {
        return;
    }
    let p = probe_pixels[j];
    if (p >= batch.offset && p - batch.offset < batch.count) {
        probe_rays[j] = rays[p - batch.offset];
    }
}
