// warp-sim integrator module, milestone 1: the f32 port of the oracle's
// coordinate-time Dormand-Prince integrator (crates/geodesic/src/dopri5.rs and
// integrate.rs), with persistent ray state across dispatches (decision D10).
// Concatenated after the metric module (decision D8) and an environment
// module (docs/designs/s4-demo.md, D11 B) by
// render::shader::integrator_source; it calls only the provider interface
// declared in the metric module (metric_at, geodesic_accel, metric_valid,
// metric_in_domain, metric_inside_horizon, metric_step_cap,
// metric_trap_budget, metric_in_trap_region, metric_trapped_at_horizon,
// scene) and the environment interface (env_sky, env_hit, env_shade,
// env_max_step, env_sag, env_pixel, env_resolve; EnvHit is declared here).
//
// Step caps. A metric with thin features away from the origin (a warp
// bubble's wall) caps the steps itself (metric_step_cap, decision D20 A);
// otherwise a step is at most max_step_over_r · max(r, L) long, as in the
// oracle, and never longer than the environment's longest chord.
//
// Surfaces. Every accepted step's chord, the straight segment from its start
// to its end, goes to env_hit; a chord that meets the environment's ground or
// hull ends the ray there (GROUND or HULL), shaded by env_shade. In flat
// space the chord is the ray. A curved step (in a warp bubble) is tested on
// as many sub-chords of its cubic Hermite interpolant as keep each within
// env_sag() of the curve, by a closed-form bound (decision R10), so a step
// that grazes the hull's rim while its chord misses still finds it. A march
// that reaches its work cap reports how far the chord is clear: the step is
// cut there and the next one marches on from it. Shading a surface, the
// ray's last act, is bounded by the environment's own caps (its shadow
// ray's), so a dispatch runs at most one shading past its budget.
//
// The trap rule (decision R1, D12 A). A ray whose accepted steps that start
// and end in the metric's trap region (a warp bubble's support sphere) add up
// to more than metric_trap_budget() of coordinate time, or that hugs a flow
// horizon (metric_trapped_at_horizon), ends TRAPPED, painted black, as in
// the oracle (integrate.rs `integrate`).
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
// right-hand-side evaluations per ray (the session's budget for a full
// batch, more for a smaller one: SessionOptions::batch_budget), counting
// rejected trials (Codex #6); a trial costs at most TRIAL_COST (six
// stages, FSAL, plus the re-evaluation after an accepted step's
// projection), and every dispatch makes at least one trial, so a budget
// below TRIAL_COST means one trial per dispatch. The ray carries everything
// the next trial needs (state, FSAL derivative, step size, controller), so
// the result does not depend on the budget. The
// environment's marches on a step's chord count too, ENV_WORK_PER_RHS
// iterations as one evaluation (decision R13); the shading of the surface a
// ray ends on is bounded by the environment's own caps instead.
//
// Tiles. A GPU runs its threads in groups of 32 in lockstep, each group as
// slow as its slowest ray, and rays through neighbouring pixels take
// similar paths: 32 consecutive threads trace an 8 × 4 tile of pixels, not
// 32 pixels of one row (ray_slot; 10% faster on Demo 6, docs/performance.md).
// Only the order changes: the ray state stays in pixel order, so the
// readback and the probes do not see it.
//
// Shading last. A ray that meets a surface leaves the loop and is shaded
// after it. Shaded inside the loop, a group would run the shading once for
// every iteration at which one of its rays ends, the others idle each time;
// after the loop it runs once for all the rays of the group that ended in
// this dispatch (4% faster on Demo 6, docs/performance.md).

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
// A warp bubble's trap rule (decision R1).
const CLASS_TRAPPED: u32 = 10u;
const CLASS_GROUND: u32 = 11u;

// What env_hit found on a chord.
const ENV_MISS: u32 = 0u;
const ENV_SURFACE: u32 = 1u;
// The march stopped at its work cap; the chord is clear up to s.
const ENV_INCOMPLETE: u32 = 2u;
// Environment march iterations that cost as much as one right-hand-side
// evaluation in the dispatch budget.
const ENV_WORK_PER_RHS: u32 = 4u;

// Whether a ray that ended in `code` failed (a flag class), rather than
// ending where the scene put it or being cancelled.
fn class_failed(code: u32) -> bool {
    return code == CLASS_MAX_STEPS || code == CLASS_STEP_UNDERFLOW || code == CLASS_NULL_DRIFT_EXCEEDED
        || code == CLASS_OUT_OF_DOMAIN || code == CLASS_INVALID_METRIC;
}

// A chord against the environment's surfaces (env_hit).
struct EnvHit {
    // Fraction of the chord where it meets the surface, or up to which it is
    // known clear (ENV_INCOMPLETE).
    s: f32,
    status: u32,
    // The class it ends the ray in: CLASS_GROUND or CLASS_HULL.
    code: u32,
    // What the environment hit, for its shading (its own codes).
    material: u32,
    // Unit surface normal at the hit.
    normal: vec3f,
    // March iterations spent.
    work: u32,
}

// One dispatch's work on a resumable shading (env_shade_continue): done
// once the colour is known, with the class the ray ends in.
struct ShadeStep {
    done: bool,
    code: u32,
    colour: vec3f,
    // Right-hand-side evaluations spent.
    used: u32,
}

// Right-hand-side evaluations of one trial, at most: six stages and the FSAL
// re-evaluation after an accepted step's null re-projection.
const TRIAL_COST: u32 = 7u;

// Ray.status: the class in the low byte, the controller's "last trial was
// rejected" flag above it, and the flag of a ray that met its surface and
// waits for the environment's resumable shading (env_shade_begin), still
// ACTIVE.
const STATUS_CLASS_MASK: u32 = 0xffu;
const STATUS_REJECTED: u32 = 0x100u;
const STATUS_SHADING: u32 = 0x200u;

// One ray in flight, mirrored by render::layout::GpuRay (112 bytes).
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
    // Coordinate time of the accepted steps that start and end in the
    // metric's trap region (the TRAPPED rule, part one).
    trapped: f32,
    // The Killing energy k_t = g_tμ k^μ at the camera, which the ray
    // conserves in a static metric (the TRAPPED rule, part two).
    energy: f32,
    // Light the environment's glowing air gave the ray on its way
    // (env_glow), and the same weighted by its shift: (∫ g⁴ ε ds, ∫ g⁵ ε ds).
    glow: f32,
    glow_shift: f32,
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

// Per-batch parameters, mirrored by render::layout::BatchParams, written
// once when the batch begins.
struct BatchParams {
    // First pixel (row-major) of the batch and its ray count.
    offset: u32,
    count: u32,
    rhs_budget: u32,
    probe_count: u32,
    // The session's finished counter when the batch began: it counts up
    // across batches and is never cleared, so the batch is done once it has
    // grown by `count` (wrapping).
    base: u32,
    // The anti-aliasing sample the batch traces (read by the environment's
    // env_pixel and env_resolve, and by finish_with).
    sample: u32,
    _pad: vec2u,
}

@group(0) @binding(0) var<storage, read_write> rays: array<Ray>;
@group(0) @binding(1) var image: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var diagnostics: texture_storage_2d<rgba32uint, write>;
@group(0) @binding(3) var<uniform> batch: BatchParams;
@group(0) @binding(4) var<storage, read_write> finished: atomic<u32>;
@group(0) @binding(5) var<storage, read> probe_pixels: array<u32>;
@group(0) @binding(6) var<storage, read_write> probe_rays: array<Ray>;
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
// The floor is STEP_FLOOR_ULPS ulps of the length unit L, not of
// max(|τ|, L) as in the oracle: every metric here is static, so τ is
// bookkeeping the metric never reads, and a floor that grew with the time
// since the camera ended rays from distant cameras STEP_UNDERFLOW where the
// oracle's go on (a warp bubble's wall seen from 600 m, a black hole's
// shadow from 7 × 10⁴ M). A time-dependent metric (Demo 4's moving bubble)
// needs τ carried precisely first (TODOS.md, "A GPU step floor for
// distant cameras").
const MAX_STEP_OVER_R: f32 = 1.0;
const F32_EPSILON: f32 = 1.1920929e-7;
const STEP_FLOOR_ULPS: f32 = 64.0;
// accept_state's allowance for f32 rounding in the null constraint where
// space flows faster than light, in ulps of |β|²/α² − 1 = −g_tt g^tt.
const DRIFT_ROUNDING_ULPS: f32 = 64.0;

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

// The step cap from a state y with derivative f (integrate.rs `h_cap`):
// the metric's own (a warp bubble's caps around its wall, decision D20 A)
// from the spatial motion per unit of |Δt|, or else max_step_over_r ·
// max(r, L) around the origin; and at most the environment's longest chord
// from y moving along its spatial momentum.
fn step_cap(r: f32, y: Y, f: Y, direction: f32) -> f32 {
    var cap = metric_step_cap(y.x, f.x.yzw * direction);
    if (cap < 0.0) {
        cap = MAX_STEP_OVER_R * max(r, render.length_unit);
    }
    return min(cap, env_max_step(y.x.yzw, y.k.yzw));
}

// A curved step's surfaces are tested on sub-chords of its cubic Hermite
// interpolant, each within the environment's tolerance env_sag() of the
// curve, at most this many (decision R10).
const MAX_CHORD_PIECES: u32 = 16u;

// How many sub-chords of the step from y0 (derivative f0) to y1 (f1) of
// size h the surfaces are tested on: one in flat space, where the chord is
// the ray. The interpolant p(s) strays from its chord by s(1 − s)[(1 − s)a −
// s b] with a = h f0 − Δ, b = h f1 − Δ and Δ the chord; its second
// derivative is linear in s, at most M = max(|4a + 2b|, |2a + 4b|), so a
// sub-chord of 1/n of the step strays at most M/(8n²) from the curve.
fn chord_pieces(y0: Y, f0: Y, y1: Y, f1: Y, h: f32) -> u32 {
    let delta = y1.x.yzw - y0.x.yzw;
    let a = h * f0.x.yzw - delta;
    let b = h * f1.x.yzw - delta;
    let bend = max(length(4.0 * a + 2.0 * b), length(2.0 * a + 4.0 * b));
    // M/8 over the sag, not M over 8 sags: env_stars' sag of 3e38 times 8
    // overflows f32, and a GPU compiled with fast math need not keep ∞.
    let n = ceil(sqrt(bend * 0.125 / env_sag()));
    if (!(n > 1.0)) {
        return 1u;
    }
    return u32(min(n, f32(MAX_CHORD_PIECES)));
}

// The surfaces on the step from y0 to y1 (decision R10): its chord, or, on
// a curved step, the sub-chords between `pieces` points of its Hermite
// interpolant, the first that meets a surface or whose march stops; the
// fraction s of the step and the work of every sub-chord tested. `chord` is
// the (sub-)chord's direction there, for the shading.
fn step_hit(y0: Y, f0: Y, y1: Y, f1: Y, h: f32, pieces: u32, chord: ptr<function, vec3f>) -> EnvHit {
    if (pieces == 1u) {
        *chord = y1.x.yzw - y0.x.yzw;
        return env_hit(y0.x.yzw, y1.x.yzw);
    }
    var a = y0.x.yzw;
    var work = 0u;
    for (var i = 1u; i <= pieces; i++) {
        var b = y1.x.yzw;
        if (i < pieces) {
            b = hermite_at(y0, f0, y1, f1, h, f32(i) / f32(pieces)).x.yzw;
        }
        var hit = env_hit(a, b);
        work += hit.work;
        if (hit.status != ENV_MISS) {
            *chord = b - a;
            hit.s = (f32(i - 1u) + hit.s) / f32(pieces);
            hit.work = work;
            return hit;
        }
        a = b;
    }
    *chord = y1.x.yzw - y0.x.yzw;
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), work);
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
fn project_null(g: mat4x4f, alpha2: f32, tolerance: f32, k: ptr<function, vec4f>) -> f32 {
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
        if (is_finite(residual) && residual <= tolerance && t * kv.x > 0.0) {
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
//
// The drift is judged against the null tolerance plus what f32 rounding
// alone leaves where space flows faster than light: g(k, k) sums terms as
// large as (α² + |β|²)(kᵗ)² against the drift's scale (α kᵗ)², so where
// |β| ≫ α (a warp bubble's slow core) rounding reaches ε₃₂ |β|²/α². The
// allowance is DRIFT_ROUNDING_ULPS ε₃₂ max(|β|²/α² − 1, 0), and |β|²/α² − 1
// = −g_tt g^tt; where the flow is slower than light rounding stays within
// a few ε₃₂, far below any null tolerance. Added, not multiplied: a fast
// flow loosens the check by its rounding, never by a multiple of the
// tolerance. In flat space and around a black hole outside its horizon
// the allowance is 0, and the check the null tolerance alone.
fn accept_state(x: vec4f, k: ptr<function, vec4f>, max_drift: ptr<function, f32>, at_camera: bool) -> u32 {
    if (!is_finite4(x) || !is_finite4(*k) || !metric_valid(x)) {
        return CLASS_INVALID_METRIC;
    }
    if (!metric_in_domain(x)) {
        return CLASS_OUT_OF_DOMAIN;
    }
    let m = metric_at(x);
    let alpha2 = -1.0 / m.g_inv[0][0];
    let rounding = DRIFT_ROUNDING_ULPS * F32_EPSILON * max(-m.g[0][0] * m.g_inv[0][0], 0.0);
    let tolerance = render.null_tolerance + rounding;
    if (at_camera && project_null(m.g, alpha2, tolerance, k) < 0.0) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    let kv = *k;
    let drift = abs(dot(kv, m.g * kv)) / (alpha2 * kv.x * kv.x);
    if (!is_finite(drift)) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    *max_drift = max(*max_drift, drift);
    if (drift > tolerance) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    let residual = project_null(m.g, alpha2, tolerance, k);
    if (residual < 0.0) {
        return CLASS_NULL_DRIFT_EXCEEDED;
    }
    *max_drift = max(*max_drift, residual);
    if (metric_inside_horizon(x)) {
        return CLASS_CAPTURED;
    }
    return CLASS_ACTIVE;
}

// Flag colours of sky.rs `class_color`.
fn class_color(code: u32) -> vec3f {
    switch code {
        case CLASS_CAPTURED: { return vec3f(0.0, 0.0, 0.0); }
        case CLASS_TRAPPED: { return vec3f(0.0, 0.0, 0.0); }
        case CLASS_HULL: { return vec3f(128.0, 128.0, 128.0); }
        case CLASS_MAX_STEPS: { return vec3f(255.0, 0.0, 255.0); }
        case CLASS_STEP_UNDERFLOW: { return vec3f(255.0, 255.0, 0.0); }
        case CLASS_NULL_DRIFT_EXCEEDED: { return vec3f(255.0, 128.0, 0.0); }
        case CLASS_OUT_OF_DOMAIN: { return vec3f(0.0, 255.0, 255.0); }
        case CLASS_INVALID_METRIC: { return vec3f(255.0, 0.0, 0.0); }
        case CLASS_GROUND: { return vec3f(139.0, 90.0, 43.0); }
        default: { return vec3f(0.0, 0.0, 96.0); }
    }
}

// Terminates ray i of the batch with `class`: the image texel (sRGB values;
// the grid's and the flag colours are 8-bit values / 255, so a readback
// recovers the bytes exactly), the diagnostics
// texel (class, steps, right-hand-side evaluations, revision word) and the
// finished counter.
fn finish(i: u32, ray: ptr<function, Ray>, code: u32) {
    var colour = class_color(code) / 255.0;
    if (code == CLASS_SKY) {
        colour = env_sky(normalize((*ray).k.yzw));
    }
    finish_with(i, ray, code, colour);
}

// finish() with the texel's colour given (a shaded surface). The
// diagnostics texel is the first sample's (the pixel's centre), or a later
// sample's that failed, so a failure is never averaged away.
fn finish_with(i: u32, ray: ptr<function, Ray>, code: u32, colour: vec3f) {
    (*ray).status = ((*ray).status & ~STATUS_CLASS_MASK) | code;
    let p = batch.offset + i;
    let texel = vec2u(p % render.width, p / render.width);
    let lit = env_add_glow(code, colour, vec2f((*ray).glow, (*ray).glow_shift));
    textureStore(image, texel, vec4f(env_resolve(p, code, lit), 1.0));
    if (batch.sample == 0u || class_failed(code)) {
        textureStore(diagnostics, texel, vec4u(code, (*ray).steps, (*ray).rhs, (*ray).revision));
    }
    atomicAdd(&finished, 1u);
}

// Rows of the bands of pixels ray_slot traces column by column.
const TILE_ROWS: u32 = 4u;

// The ray slot (pixel batch.offset + slot) thread j of the batch traces: in
// a band of TILE_ROWS whole rows inside the batch its pixels column by
// column, so that 32 consecutive threads take an 8 × 4 tile; in a band the
// batch holds only in part, pixel j of the batch.
fn ray_slot(j: u32) -> u32 {
    let w = render.width;
    let q = batch.offset + j;
    let band = q / (TILE_ROWS * w);
    let first = band * TILE_ROWS * w;
    let rows = min(TILE_ROWS, render.height - band * TILE_ROWS);
    if (first < batch.offset || first + rows * w > batch.offset + batch.count) {
        return j;
    }
    let local = q - first;
    return first + (local % rows) * w + local / rows - batch.offset;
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
    if (gid.x >= batch.count) {
        return;
    }
    let i = ray_slot(gid.x);
    let p = batch.offset + i;
    let px = p % render.width;
    let py = p / render.width;
    // Where in the pixel the ray goes: its centre, or an anti-aliasing
    // sample's point.
    let at = env_pixel(px, py);
    let ndc_x = 2.0 * ((f32(px) + at.x) / f32(render.width)) - 1.0;
    let ndc_y = 1.0 - 2.0 * ((f32(py) + at.y) / f32(render.height));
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
    ray.trapped = 0.0;
    ray.energy = 0.0;
    ray.glow = 0.0;
    ray.glow_shift = 0.0;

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
        ray.energy = dot(metric_at(ray.x).g[0], ray.k);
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
        ray.h = initial_step(y, f, direction, step_cap(radius(y.x), y, f, direction), render.length_unit);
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
    if (gid.x >= batch.count) {
        return;
    }
    // Every ray of the batch has finished: the dispatches queued before the
    // CPU learns so are no-ops, and this skips loading 112 bytes per ray.
    if (atomicLoad(&finished) - batch.base >= batch.count) {
        return;
    }
    let i = ray_slot(gid.x);
    // A finished ray is told by its status: one word read, not the ray's
    // 112 bytes, in the dispatches the batch's slowest rays still need.
    if ((rays[i].status & STATUS_CLASS_MASK) != CLASS_ACTIVE) {
        return;
    }
    var ray = rays[i];
    if (ray.revision != scene.revision.x) {
        // Advanced with another revision's parameters: never mix two
        // revisions in one ray.
        finish(i, &ray, CLASS_CANCELLED);
        rays[i] = ray;
        return;
    }
    if ((ray.status & STATUS_SHADING) != 0u) {
        // The ray met its surface: the environment's shading goes on within
        // this dispatch's budget, and the ray ends once it is done.
        let step = env_shade_continue(i, batch.rhs_budget);
        ray.rhs = add_rhs(ray.rhs, step.used);
        if (step.done) {
            ray.status &= ~STATUS_SHADING;
            finish_with(i, &ray, step.code, step.colour);
        }
        rays[i] = ray;
        return;
    }
    let direction = sign(ray.k.x);
    let unit = render.length_unit;
    var y = Y(ray.x, ray.k);
    var f = Y(ray.fx, ray.fk);
    var code = CLASS_ACTIVE;
    var used = 0u;
    // The surface the ray ends on, when it does, and the direction of the
    // chord that met it: shaded after the loop (see "Shading last").
    var shaded = false;
    var met: EnvHit;
    var met_along = vec3f(0.0);
    let trap_budget = metric_trap_budget();
    loop {
        if (used > 0u && (used >= batch.rhs_budget || batch.rhs_budget - used < TRIAL_COST)) {
            break;
        }
        if (ray.steps >= render.max_steps) {
            code = CLASS_MAX_STEPS;
            break;
        }
        let r0 = radius(y.x);
        let h_try = min(abs(ray.h), step_cap(r0, y, f, direction)) * direction;
        if (abs(h_try) <= STEP_FLOOR_ULPS * F32_EPSILON * unit) {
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
        // Surfaces on the step's chord, or on a curved step's sub-chords.
        var chord: vec3f;
        let pieces = chord_pieces(y, f, y1, f1, h_taken);
        let surface = step_hit(y, f, y1, f1, h_taken, pieces, &chord);
        used += (surface.work + ENV_WORK_PER_RHS - 1u) / ENV_WORK_PER_RHS;
        if (surface.status != ENV_MISS) {
            // Cut the step where the chord meets the surface or its march
            // stopped: on the chord when the momentum did not change (flat
            // space, where the chord is the ray, exactly); a curved step is
            // taken again to that fraction, as neither the end's momentum
            // nor the interpolant's lies on the light cone there, by up to a
            // percent across a bubble's wall.
            if (all(y1.k == y.k)) {
                y1 = Y(mix(y.x, y1.x, surface.s), y1.k);
            } else {
                let cut = dp_step(y, f, surface.s * h_taken);
                used += 6u;
                ray.rhs = add_rhs(ray.rhs, 6u);
                if (cut.finite) {
                    y1 = cut.y;
                    f1 = cut.f;
                } else {
                    y1 = hermite_at(y, f, y1, f1, h_taken, surface.s);
                }
            }
            h_taken = surface.s * h_taken;
            sky = false;
        }
        // Light from glowing air along the step's chord.
        let glow = env_glow(y.x.yzw, y1.x.yzw);
        ray.glow += glow.x;
        ray.glow_shift += glow.y;
        if (trap_budget > 0.0 && metric_in_trap_region(y.x) && metric_in_trap_region(y1.x)) {
            ray.trapped += abs(h_taken);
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
        if (surface.status == ENV_SURFACE) {
            code = surface.code;
            met = surface;
            met_along = normalize(chord);
            shaded = true;
            break;
        }
        if (sky) {
            code = CLASS_SKY;
            break;
        }
        if ((trap_budget > 0.0 && ray.trapped > trap_budget) || metric_trapped_at_horizon(y.x, y.k, ray.energy)) {
            code = CLASS_TRAPPED;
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
    if (shaded) {
        // Its shading handed to the environment (STATUS_SHADING), or done
        // here.
        if (env_shade_begin(i, met, y.x.yzw, met_along)) {
            ray.status |= STATUS_SHADING;
        } else {
            finish_with(i, &ray, code, env_shade(met, y.x.yzw, met_along));
        }
    } else if (code != CLASS_ACTIVE) {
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
