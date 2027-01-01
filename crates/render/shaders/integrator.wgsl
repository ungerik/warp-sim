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
// SKY on a wormhole's far side.
const CLASS_FAR_SKY: u32 = 12u;
// Crossed the black hole's thin equatorial accretion disk.
const CLASS_DISK: u32 = 13u;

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
// Adaptive 2×2 lensed-shadow & reflection flags on Ray.status (cleared in init_rays).
const STATUS_SHADOW_DONE: u32 = 0x400u;
const STATUS_SHADOW_LIT: u32 = 0x800u;
const STATUS_SHADOW_WAIT: u32 = 0x1000u;
const STATUS_REFLECT_DONE: u32 = 0x2000u;
// Ray state (fx, fk, h) holds Hamiltonian regularised arc-length (dx/ds, dn/ds, h_s)
// across dispatches on voyage warp-bubble scenes.
const STATUS_HAMILTONIAN: u32 = 0x4000u;
// The ray is on the far side of a wormhole's throat.
const STATUS_FAR_SIDE: u32 = 0x8000u;
// There, the ray is in the region of the black hole the wormhole leads to
// (the metric module's at_hole).
const STATUS_AT_HOLE: u32 = 0x10000u;
// The ray crossed the black hole's thin equatorial accretion disk
// (z = 0, r_in <= r <= r_out).
const STATUS_HIT_DISK: u32 = 0x20000u;
// A CLASS_DISK ray that continued through the disk and reached the sky sphere
// (rather than falling into the horizon); its final state lies on r_sky.
const STATUS_DISK_SKY: u32 = 0x40000u;
// The ray waits for the shading pass having ended on a ship's hull, or
// trapped (env_ends_deferred); neither bit: on the sky.
const STATUS_END_HULL: u32 = 0x80000u;
const STATUS_END_TRAPPED: u32 = 0x100000u;

// Whether the ray this invocation traces is on a wormhole's far side
// (STATUS_FAR_SIDE), for the lamp in a black bounce, which can be on either
// (env_wormhole.wgsl).
var<private> on_far_side: bool = false;
// Hermite-interpolated equatorial disk crossing of the current step, shared
// with accretion_disk.wgsl's disk_glow so shading and CLASS_DISK agree.
var<private> disk_cross_valid: bool = false;
var<private> disk_cross_x: vec4f;
var<private> disk_cross_k: vec4f;
var<private> disk_cross_r: f32 = 0.0;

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
    // metric's trap region (the TRAPPED rule, part one). On the way to the
    // black hole beyond a wormhole: env_wormhole_footprint at the mouth.
    // On a black-hole accretion-disk scene (!FAR_HOLE, trap_budget == 0):
    // Boyer-Lindquist equatorial radius of the first disk crossing.
    trapped: f32,
    // The Killing energy k_t = g_tμ k^μ at the camera, which the ray
    // conserves in a static metric (the TRAPPED rule, part two).
    energy: f32,
    // The two sums the environment's env_glow collects on the ray's way:
    // the desert's corona light and the same weighted by its shift,
    // (∫ g⁴ ε ds, ∫ g⁵ ε ds); the disk's light, and the emission the camera
    // sees and the optical depth as two bfloat16 halves (accretion_disk.wgsl).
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
    // What SKY rays show: SKY_GRID, SKY_STARS, SKY_CAPTOR or SKY_IMAGE
    // (render::Sky::code).
    sky: u32,
    tan_half_fov: f32,
    aspect: f32,
    rtol: f32,
    atol: f32,
    null_tolerance: f32,
    // The scene's unit of length (geodesic::Limits::length_unit).
    length_unit: f32,
    // Voyage flags: 0 for standard scenes; bit 0 active, bit 1 Doppler shift
    // & beaming, bit 2 approaching spiral galaxy, bit 3 3D foreground stars,
    // bit 4 extended-range HDR output, bit 5 bloom + diffraction spikes,
    // bit 6 auto-exposure, bit 7 optical vignette (env_voyage.wgsl's VOYAGE_*).
    voyage_flags: u32,
    // The black hole's accretion disk: DISK_NONE, DISK_SHIFTED or DISK_FILM
    // (accretion_disk.wgsl), render::Disk::look_code.
    disk_look: u32,
    // Ship position in external interstellar coordinates (x, y, z, speed_c).
    voyage_pos: vec4f,
    // Approaching spiral galaxy centre and disk radius (gx, gy, gz, radius).
    voyage_gal: vec4f,
    // The accretion disk's inner and outer radius (scene units) and its
    // rest-frame temperature (kelvin).
    disk: vec4f,
    // The hole the disk orbits: mass M and spin a (length units), 0, 0.
    disk_hole: vec4f,
    // 3D cubic space-lattice parameters: (spacing, extent, phase, dots_per_edge).
    lattice: vec4f,
    // Lattice gravity & style parameters: (mass, spin, mode_code, speed_color).
    lattice_meta: vec4f,
    // The lattice's gravitational-wave mode (env_lattice_wave.wgsl):
    // (separation, magnification, slab half thickness or 0, flags).
    lattice_wave: vec4f,
    // Along a passing bubble's track (env_voyage_outside.wgsl): (the
    // bubble's place among the lights, their spacing or 0, their rows'
    // radius, half the ship's length or 0).
    voyage_track: vec4f,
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
    // Upper bound for dynamic per-dispatch budget scaling as the compacted
    // active ray queue shrinks, and total dispatch work budget.
    max_rhs_budget: u32,
    work_budget: u32,
}

// Wavefront active-ray queue control state (64 bytes).
struct QueueState {
    // Indirect dispatch arguments for advance: (workgroups_x, 1, 1).
    prim_wg_x: u32,
    prim_wg_y: u32,
    prim_wg_z: u32,
    // Indirect dispatch arguments for advance_shade: (workgroups_x, 1, 1).
    shade_wg_x: u32,
    shade_wg_y: u32,
    shade_wg_z: u32,
    // Indirect dispatch arguments for resolve_waits: (workgroups_x, 1, 1).
    wait_wg_x: u32,
    wait_wg_y: u32,
    wait_wg_z: u32,
    // Active ray counts for the current round's input queues.
    prim_in_count: u32,
    shade_in_count: u32,
    wait_in_count: u32,
    // Atomic append counters for the next round's output queues.
    prim_out_count: atomic<u32>,
    shade_out_count: atomic<u32>,
    wait_out_count: atomic<u32>,
    // Ping-pong parity: read_side = parity ^ 1, write_side = parity.
    parity: u32,
}

@group(0) @binding(0) var<storage, read_write> rays: array<Ray>;
@group(0) @binding(1) var image: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var diagnostics: texture_storage_2d<rgba32uint, write>;
@group(0) @binding(3) var<uniform> batch: BatchParams;
@group(0) @binding(4) var<storage, read_write> finished: atomic<u32>;
@group(0) @binding(5) var<storage, read> probe_pixels: array<u32>;
@group(0) @binding(6) var<storage, read_write> probe_rays: array<Ray>;
@group(0) @binding(8) var<storage, read_write> queue: array<u32>;
@group(0) @binding(9) var<storage, read_write> qstate: QueueState;
@group(1) @binding(1) var<uniform> render: RenderParams;

var<workgroup> wg_p_count: atomic<u32>;
var<workgroup> wg_p_base: u32;
var<workgroup> wg_s_count: atomic<u32>;
var<workgroup> wg_s_base: u32;
var<workgroup> wg_w_count: atomic<u32>;
var<workgroup> wg_w_base: u32;

// Dynamic per-dispatch RHS budget: as the compacted active queue shrinks below
// the full batch size, each remaining ray may spend proportionally more RHS
// evaluations within the same total dispatch work budget (capped by
// batch.max_rhs_budget so single-thread latency stays bounded).
fn dynamic_budget(live: u32) -> u32 {
    let base = batch.rhs_budget;
    let cap = batch.max_rhs_budget;
    if (cap <= base || live == 0u) {
        return base;
    }
    return clamp(batch.work_budget / live, base, cap);
}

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
// shadow from 7 × 10⁴ M). A single constant-velocity moving bubble avoids
// time dependence by transforming into comoving coordinates; a genuinely
// time-dependent metric (several bubbles moving at different velocities, or
// one changing shape in time) needs τ carried precisely first (TODOS.md,
// "A GPU step floor for distant cameras").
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

// VOYAGE_OUTSIDE bit of RenderParams.voyage_flags (layout::VOYAGE_OUTSIDE):
// outside camera at rest in external coordinates, integrating ln P = ln(α|kᵗ|)
// directly so rays on and behind a superluminal bubble's Mach cone (k_t ≤ 0)
// never divide by α − β·n = 0.
const VOYAGE_OUTSIDE_BIT: u32 = 256u;

struct HamTrial {
    x: vec4f,
    n: vec3f,
    ln_p: f32,
    fx: vec4f,
    fn_: vec3f,
    flp: f32,
    alpha: f32,
    denom: f32,
    in_bubble: bool,
    err: f32,
    finite: bool,
}

// Reconstructs exact null 4-momentum k^μ from Hamiltonian (x, unit n, Killing
// energy E₀): |p⃗| = E₀/(α − β·n), kᵗ = −|p⃗|/α, k⃗ = |p⃗| n + β kᵗ.
// Satisfies g(k, k) = 0 and k_t = E₀ identically.
fn ham_reconstruct_k(x: vec4f, n: vec3f, energy: f32) -> vec4f {
    let ab = bubble_alpha_beta(x);
    let denom = max(ab.x - dot(ab.yzw, n), 1e-30);
    let pmag = energy / denom;
    let kt = -pmag / ab.x;
    return vec4f(kt, pmag * n + ab.yzw * kt);
}

// Reconstructs exact null 4-momentum k^μ from Hamiltonian (x, unit n, ln P)
// where P = |p⃗| = α|kᵗ| > 0: regular across the superluminal Mach cone where
// the Killing energy k_t = P(α − β·n) crosses zero.
fn ham_reconstruct_k_ln_p(x: vec4f, n: vec3f, ln_p: f32) -> vec4f {
    let ab = bubble_alpha_beta(x);
    let pmag = exp(clamp(ln_p, -60.0, 60.0));
    let kt = -pmag / ab.x;
    return vec4f(kt, pmag * n + ab.yzw * kt);
}

// One Dormand-Prince 5(4) step in regularised spatial arc length s on the
// Hamiltonian flat-slice warp-bubble ODE (x, unit n[, ln P]): 6 RHS calls,
// exact unit-sphere normalisation before FSAL k7, no null re-projection.
fn ham_dp_step(
    x: vec4f,
    n: vec3f,
    ln_p: f32,
    fx0: vec4f,
    fn0: vec3f,
    flp0: f32,
    h: f32,
    track_ln_p: bool,
) -> HamTrial {
    let k2 = bubble_ham_rhs(x + h * (A21 * fx0), n + h * (A21 * fn0));
    let k3 = bubble_ham_rhs(
        x + h * (A31 * fx0 + A32 * k2.dx),
        n + h * (A31 * fn0 + A32 * k2.dn),
    );
    let k4 = bubble_ham_rhs(
        x + h * (A41 * fx0 + A42 * k2.dx + A43 * k3.dx),
        n + h * (A41 * fn0 + A42 * k2.dn + A43 * k3.dn),
    );
    let k5 = bubble_ham_rhs(
        x + h * (A51 * fx0 + A52 * k2.dx + A53 * k3.dx + A54 * k4.dx),
        n + h * (A51 * fn0 + A52 * k2.dn + A53 * k3.dn + A54 * k4.dn),
    );
    let k6 = bubble_ham_rhs(
        x + h * (A61 * fx0 + A62 * k2.dx + A63 * k3.dx + A64 * k4.dx + A65 * k5.dx),
        n + h * (A61 * fn0 + A62 * k2.dn + A63 * k3.dn + A64 * k4.dn + A65 * k5.dn),
    );
    let x1 = x + h * (A71 * fx0 + A73 * k3.dx + A74 * k4.dx + A75 * k5.dx + A76 * k6.dx);
    let n1_raw = n + h * (A71 * fn0 + A73 * k3.dn + A74 * k4.dn + A75 * k5.dn + A76 * k6.dn);
    let n1 = normalize(n1_raw);
    let k7 = bubble_ham_rhs(x1, n1);

    let ex = h * (E1 * fx0.yzw + E3 * k3.dx.yzw + E4 * k4.dx.yzw + E5 * k5.dx.yzw + E6 * k6.dx.yzw + E7 * k7.dx.yzw);
    let en = h * (E1 * fn0 + E3 * k3.dn + E4 * k4.dn + E5 * k5.dn + E6 * k6.dn + E7 * k7.dn);
    let qx = ex / (render.atol + render.rtol * max(abs(x.yzw), abs(x1.yzw)));
    let qn = en / (render.atol + render.rtol * max(abs(n), abs(n1)));
    var lp1 = ln_p;
    var err: f32;
    var lp_ok = true;
    if (track_ln_p) {
        lp1 = ln_p + h * (A71 * flp0 + A73 * k3.dln_p + A74 * k4.dln_p + A75 * k5.dln_p + A76 * k6.dln_p);
        let elp = h * (E1 * flp0 + E3 * k3.dln_p + E4 * k4.dln_p + E5 * k5.dln_p + E6 * k6.dln_p + E7 * k7.dln_p);
        let qlp = elp / (render.atol + render.rtol * max(1.0, max(abs(ln_p), abs(lp1))));
        err = sqrt((dot(qx, qx) + dot(qn, qn) + qlp * qlp) / 7.0);
        lp_ok = is_finite(lp1) && is_finite(k7.dln_p);
    } else {
        err = sqrt((dot(qx, qx) + dot(qn, qn)) / 6.0);
    }
    let finite = is_finite(err) && lp_ok && is_finite4(x1) && is_finite4(vec4f(n1, 0.0))
        && is_finite4(k7.dx) && is_finite4(vec4f(k7.dn, 0.0));
    return HamTrial(x1, n1, lp1, k7.dx, k7.dn, k7.dln_p, k7.alpha, k7.denom, k7.in_bubble, err, finite);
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
    var cap = metric_integrator_step_cap(y.x, f.x.yzw * direction);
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
// the ray, or zero when the entire Hermite capsule misses every surface.
// Outputs the surface bitmask in `mask_out` so step_hit skips irrelevant tests.
fn chord_pieces(y0: Y, f0: Y, y1: Y, f1: Y, h: f32, mask_out: ptr<function, u32>) -> u32 {
    let delta = y1.x.yzw - y0.x.yzw;
    let a = h * f0.x.yzw - delta;
    let b = h * f1.x.yzw - delta;
    let bend = max(length(4.0 * a + 2.0 * b), length(2.0 * a + 4.0 * b));
    let sag = bend * 0.125;
    let mask = env_step_can_hit_mask(y0.x.yzw, y1.x.yzw, sag);
    *mask_out = mask;
    if (mask == 0u) {
        return 0u;
    }
    // M/8 over the sag, not M over 8 sags: env_stars' sag of 3e38 times 8
    // overflows f32, and a GPU compiled with fast math need not keep ∞.
    let n = ceil(sqrt(sag / env_sag_at(0.5 * (y0.x.yzw + y1.x.yzw))));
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
fn step_hit(y0: Y, f0: Y, y1: Y, f1: Y, h: f32, pieces: u32, mask: u32, chord: ptr<function, vec3f>) -> EnvHit {
    if (pieces == 0u) {
        *chord = y1.x.yzw - y0.x.yzw;
        return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
    }
    var a = y0.x.yzw;
    var work = 0u;
    for (var i = 1u; i <= pieces; i++) {
        var b = y1.x.yzw;
        if (i < pieces) {
            b = hermite_at(y0, f0, y1, f1, h, f32(i) / f32(pieces)).x.yzw;
        }
        var hit = env_hit_masked(a, b, mask);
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
    return max(best, 0.0);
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

// The fraction s ∈ [0, 1] of the step at which the Hermite interpolant
// crosses the equatorial plane z = 0, given (y0.x.w >= 0) != (y1.x.w >= 0).
fn disk_fraction(y0: Y, f0: Y, y1: Y, f1: Y, h: f32) -> f32 {
    if (y1.x.w == 0.0) {
        return 1.0;
    }
    var lo = 0.0;
    var hi = 1.0;
    let neg0 = y0.x.w < 0.0;
    for (var i = 0u; i < 24u; i++) {
        let mid = 0.5 * (lo + hi);
        if ((hermite_at(y0, f0, y1, f1, h, mid).x.w < 0.0) == neg0) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return 0.5 * (lo + hi);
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
fn project_null_abc(a: f32, b: f32, c: f32, alpha2: f32, tolerance: f32, k: ptr<function, vec4f>) -> f32 {
    let kv = *k;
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

fn project_null(g: mat4x4f, alpha2: f32, tolerance: f32, k: ptr<function, vec4f>) -> f32 {
    let kv = *k;
    // g_tt (k^t)² + b k^t + c = 0 with b = 2 g_ti k^i, c = g_ij k^i k^j.
    let a = g[0][0];
    let b = 2.0 * dot(g[0].yzw, kv.yzw);
    let spatial = vec4f(0.0, kv.yzw);
    let c = dot(spatial, g * spatial);
    return project_null_abc(a, b, c, alpha2, tolerance, k);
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
fn accept_state(x: vec4f, k: ptr<function, vec4f>, max_drift: ptr<function, f32>, at_camera: bool, alpha2_out: ptr<function, f32>) -> u32 {
    if (!is_finite4(x) || !is_finite4(*k)) {
        return CLASS_INVALID_METRIC;
    }
    if (has_bubbles() || has_bg_shift()) {
        let ab = bubble_alpha_beta(x);
        if (!(ab.x > 0.0)) {
            return CLASS_INVALID_METRIC;
        }
        if (!metric_in_domain(x)) {
            return CLASS_OUT_OF_DOMAIN;
        }
        let alpha2 = ab.x * ab.x;
        *alpha2_out = alpha2;
        if (has_bg_shift() && dot(ab.yzw, ab.yzw) > 1e-4 * alpha2) {
            // Boosted flat slice: g(k, k) = -(α k^t)² + |k⃗ - β k^t|².
            // Checking and projecting p = k⃗ - β k^t avoids the O(|β|⁴ ε)
            // cancellation and double root (disc = 0) of the quadratic in k^t
            // on the superluminal Mach cone (1 + v·d = 0).
            let kt = (*k).x;
            let p = (*k).yzw - ab.yzw * kt;
            let p2 = dot(p, p);
            let denom = alpha2 * kt * kt;
            let drift = abs(p2 - denom) / denom;
            if (!is_finite(drift) || !(p2 > 0.0)) {
                return CLASS_NULL_DRIFT_EXCEEDED;
            }
            let rounding = DRIFT_ROUNDING_ULPS * F32_EPSILON * max(dot(ab.yzw, ab.yzw) / alpha2, 0.0);
            let tolerance = render.null_tolerance + rounding;
            if (!at_camera) {
                *max_drift = max(*max_drift, drift);
                if (drift > tolerance) {
                    return CLASS_NULL_DRIFT_EXCEEDED;
                }
            }
            *k = vec4f(kt, ab.yzw * kt + (ab.x * abs(kt)) * (p * inverseSqrt(p2)));
            return CLASS_ACTIVE;
        }
        let a = -alpha2 + dot(ab.yzw, ab.yzw);
        let rounding = DRIFT_ROUNDING_ULPS * F32_EPSILON * max(a / alpha2, 0.0);
        let tolerance = render.null_tolerance + rounding;
        let kv0 = (*k).yzw;
        let b = -2.0 * dot(ab.yzw, kv0);
        let c = dot(kv0, kv0);
        if (at_camera && project_null_abc(a, b, c, alpha2, tolerance, k) < 0.0) {
            return CLASS_NULL_DRIFT_EXCEEDED;
        }
        let kt = (*k).x;
        let drift = abs(a * kt * kt + b * kt + c) / (alpha2 * kt * kt);
        if (!is_finite(drift)) {
            return CLASS_NULL_DRIFT_EXCEEDED;
        }
        *max_drift = max(*max_drift, drift);
        if (drift > tolerance) {
            return CLASS_NULL_DRIFT_EXCEEDED;
        }
        let residual = project_null_abc(a, b, c, alpha2, tolerance, k);
        if (residual < 0.0) {
            return CLASS_NULL_DRIFT_EXCEEDED;
        }
        *max_drift = max(*max_drift, residual);
        return CLASS_ACTIVE;
    }
    if (!metric_valid(x)) {
        return CLASS_INVALID_METRIC;
    }
    if (!metric_in_domain(x)) {
        return CLASS_OUT_OF_DOMAIN;
    }
    let m = metric_at(x);
    let alpha2 = -1.0 / m.g_inv[0][0];
    *alpha2_out = alpha2;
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
        case CLASS_DISK: { return vec3f(235.0, 160.0, 45.0); }
        default: { return vec3f(0.0, 0.0, 96.0); }
    }
}

// The captor sky pattern's colour for a ray that hole `captor` swallowed
// (oracle::sky::captor_color).
fn captor_color(captor: u32) -> vec3f {
    switch captor % 4u {
        case 0u: { return vec3f(240.0, 150.0, 40.0) / 255.0; }
        case 1u: { return vec3f(60.0, 150.0, 235.0) / 255.0; }
        case 2u: { return vec3f(120.0, 200.0, 90.0) / 255.0; }
        default: { return vec3f(220.0, 90.0, 170.0) / 255.0; }
    }
}

// The class of a ray that leaves for the stars: whose, its side of a
// wormhole says.
fn sky_class(status: u32) -> u32 {
    if (WORMHOLE && (status & STATUS_FAR_SIDE) != 0u) {
        return CLASS_FAR_SKY;
    }
    return CLASS_SKY;
}

// The equivalent angular side of pixel p on the pinhole camera, in radians:
// at angle θ off the optical axis (cos θ = 1 / √(1 + a² + b²)), a pixel spans
// δ cos²θ radially and δ cos θ across (solid angle δ² cos³θ), where δ is the
// centre pixel's angle. Taking the geometric mean δ cos^(3/2)θ = √(dΩ) matches
// each pixel's solid angle so star discs keep the same pixel area and
// radiometric flux everywhere on the frame: at 100° corners, tangential width
// stays at ~0.46–0.49 px (versus ~0.29 px for δ cos²θ) without the 1/cos θ
// radial bloat of δ cos θ. At extreme pinhole views (120°–150°, where cos θ
// falls to 0.13) tangential width drops to ~0.42–0.27 px, trading mild
// pan-time aliasing at the extreme edges against up to 7.7× radial smearing.
fn pixel_angle(p: u32) -> f32 {
    let px = p % render.width;
    let py = p / render.width;
    let ndc_x = 2.0 * ((f32(px) + 0.5) / f32(render.width)) - 1.0;
    let ndc_y = 1.0 - 2.0 * ((f32(py) + 0.5) / f32(render.height));
    let a = ndc_x * render.tan_half_fov * render.aspect;
    let b = ndc_y * render.tan_half_fov;
    let cos_theta = inverseSqrt(1.0 + a * a + b * b);
    let dx = 2.0 * render.tan_half_fov * render.aspect / f32(render.width);
    let dy = 2.0 * render.tan_half_fov / f32(render.height);
    return sqrt(dx * dy) * cos_theta * sqrt(cos_theta);
}

// Terminates ray i of the batch with `class`: the image texel (sRGB values;
// the grid's and the flag colours are 8-bit values / 255, so a readback
// recovers the bytes exactly), the diagnostics
// texel (class, steps, right-hand-side evaluations, revision word) and the
// finished counter. Takes `ray` by value and returns the updated `status` so
// `advance` never takes a function-pointer into its local `Ray` struct
// (which triggers an Apple Metal thread-local spill miscompilation on
// multi-dispatch renders).
fn finish(i: u32, ray: Ray, code: u32) -> u32 {
    var colour = class_color(code) / 255.0;
    let pixel = pixel_angle(batch.offset + i);
    if (WORMHOLE) {
        if (code == CLASS_SKY || code == CLASS_FAR_SKY) {
            var r = ray;
            colour = env_wormhole_sky(&r, code == CLASS_FAR_SKY, pixel);
        }
    } else if (code == CLASS_SKY) {
        let d = metric_exit_direction(ray.k);
        let g = metric_frequency_shift(ray.k);
        colour = env_sky(d, g, pixel);
    } else if (code == CLASS_CAPTURED && render.sky == SKY_CAPTOR) {
        colour = captor_color(metric_captor(ray.x));
    }
    var settled = ray;
    var final_code = code;
    if (!class_failed(code) && code != CLASS_CANCELLED && (settled.status & STATUS_HIT_DISK) != 0u) {
        if (code == CLASS_SKY || code == CLASS_FAR_SKY) {
            settled.status |= STATUS_DISK_SKY;
        }
        final_code = CLASS_DISK;
    }
    return finish_with(i, settled, final_code, colour);
}

// finish() with the texel's colour given (a shaded surface). The
// diagnostics texel is the first sample's (the pixel's centre), or a later
// sample's that failed, so a failure is never averaged away.
fn finish_with(i: u32, ray: Ray, code: u32, colour: vec3f) -> u32 {
    let status = (ray.status & ~STATUS_CLASS_MASK) | code;
    let p = batch.offset + i;
    let texel = vec2u(p % render.width, p / render.width);
    let lit = env_add_glow(code, colour, vec2f(ray.glow, ray.glow_shift));
    textureStore(image, texel, vec4f(env_resolve(p, code, lit), env_pixel_alpha(code)));
    if (batch.sample == 0u || class_failed(code)) {
        textureStore(diagnostics, texel, vec4u(code, ray.steps, ray.rhs, ray.revision));
    }
    atomicAdd(&finished, 1u);
    return status;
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
// evaluations), and compacts active rays into the primary wavefront queue.
@compute @workgroup_size(64)
fn init_rays(
    @builtin(global_invocation_id) gid: vec3u,
    @builtin(local_invocation_id) lid: vec3u,
) {
    var alive = false;
    var i = 0u;
    if (gid.x < batch.count) {
        i = ray_slot(gid.x);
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
        if (WORMHOLE) {
            ray.k = metric_off_the_circle(ray.x, ray.k, 0.5 * render.tan_half_fov / f32(render.height));
        }
        ray.fx = vec4f(0.0);
        ray.fk = vec4f(0.0);
        ray.h = 0.0;
        ray.ln_facold = LN_FACOLD_FLOOR;
        ray.min_radius = radius(ray.x);
        ray.max_drift = 0.0;
        ray.steps = 0u;
        ray.rhs = 0u;
        ray.status = CLASS_ACTIVE;
        if (metric_starts_far()) {
            ray.status |= STATUS_FAR_SIDE;
        }
        ray.revision = scene.revision.x;
        ray.trapped = 0.0;
        ray.energy = 0.0;
        ray.glow = 0.0;
        ray.glow_shift = 0.0;
        if (FAR_HOLE) {
            // A camera beyond the wormhole's ball is in the hole's region,
            // whichever way it looks.
            at_hole = false;
            if (metric_leaves_region(ray.x, vec4f(ray.k.x, ray.x.yzw), metric_starts_far())) {
                ray.trapped = 2.0 * render.tan_half_fov / f32(render.height);
                let there = metric_change_region(ray.x, ray.k);
                ray.x = there.x;
                ray.k = there.k;
                ray.min_radius = radius(ray.x);
                ray.status |= STATUS_AT_HOLE;
            }
        }

        var code = CLASS_ACTIVE;
        if (ray.k.x == 0.0 || !is_finite(ray.k.x)) {
            code = CLASS_INVALID_METRIC;
        }
        if (code == CLASS_ACTIVE) {
            // Pass scalar copies rather than pointers into `ray` (Tint rejects
            // aliasing two fields of `ray`, and passing `&ray.max_drift` inside
            // `advance` triggers a Metal backend miscompilation on Apple GPUs
            // that zeroes `ln_facold`/`min_radius`/`max_drift` on whole
            // 32-thread simdgroups across multi-dispatch rounds).
            var k = ray.k;
            var max_drift = ray.max_drift;
            var alpha2 = 1.0;
            code = accept_state(ray.x, &k, &max_drift, true, &alpha2);
            ray.k = k;
            ray.max_drift = max_drift;
            ray.energy = dot(metric_at(ray.x).g[0], ray.k);
        }
        if (code == CLASS_ACTIVE && ray.min_radius >= scene.r_sky
            && dot(ray.x.yzw, ray.k.yzw) > 0.0) {
            // Already on or beyond the sky sphere and moving outward.
            if (!env_sky_deferred()) {
                code = sky_class(ray.status);
            }
        }
        if (code == CLASS_ACTIVE) {
            let y = Y(ray.x, ray.k);
            let direction = sign(ray.k.x);
            let flat_motion = (ray.k.yzw / ray.k.x) * direction;
            if (metric_flat_step(ray.x, flat_motion) > 0.0
                || (env_use_hamiltonian_bubbles() && has_bubbles())) {
                ray.fx = vec4f(1.0, ray.k.yzw / ray.k.x);
                ray.fk = vec4f(0.0);
                ray.h = render.length_unit * direction;
                ray.rhs = 0u;
                alive = true;
            } else {
                let f = rhs(y);
                ray.h = initial_step(y, f, direction, step_cap(radius(y.x), y, f, direction), render.length_unit);
                ray.fx = f.x;
                ray.fk = f.k;
                ray.rhs = 2u;
                alive = true;
            }
        } else {
            ray.status = finish(i, ray, code);
        }
        rays[i] = ray;
    }

    var local_idx = 0u;
    if (lid.x == 0u) {
        atomicStore(&wg_p_count, 0u);
    }
    workgroupBarrier();
    if (alive) {
        local_idx = atomicAdd(&wg_p_count, 1u);
    }
    workgroupBarrier();
    if (lid.x == 0u) {
        let n = atomicLoad(&wg_p_count);
        if (n > 0u) {
            wg_p_base = atomicAdd(&qstate.prim_out_count, n);
        }
    }
    workgroupBarrier();
    if (alive) {
        queue[wg_p_base + local_idx] = i;
    }
}

// Advances every active primary ray in the compacted primary queue by at most
// `batch.rhs_budget` right-hand-side evaluations (at least one trial), and
// compacts surviving primary rays and newly-started resumable shadings into
// their respective queues for the next round.
@compute @workgroup_size(64)
fn advance(
    @builtin(global_invocation_id) gid: vec3u,
    @builtin(local_invocation_id) lid: vec3u,
) {
    var stay_prim = false;
    var go_shade = false;
    var go_wait = false;
    var i = 0u;
    let stride = batch.count;
    let eff_budget = dynamic_budget(qstate.prim_in_count);
    if (gid.x < qstate.prim_in_count) {
        let read_side = qstate.parity ^ 1u;
        i = queue[read_side * stride + gid.x];
        if ((rays[i].status & STATUS_CLASS_MASK) == CLASS_ACTIVE) {
            var ray = rays[i];
            if (ray.revision != scene.revision.x) {
                // Advanced with another revision's parameters: never mix two
                // revisions in one ray.
                ray.status = finish(i, ray, CLASS_CANCELLED);
                rays[i] = ray;
            } else {
                if (FAR_HOLE) {
                    at_hole = (ray.status & STATUS_AT_HOLE) != 0u;
                }
                if (WORMHOLE) {
                    on_far_side = (ray.status & STATUS_FAR_SIDE) != 0u;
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
                let outside = (render.voyage_flags & VOYAGE_OUTSIDE_BIT) != 0u;
                let use_ham = env_use_hamiltonian_bubbles()
                    && has_bubbles()
                    && ((ray.status & STATUS_HAMILTONIAN) != 0u
                        || metric_flat_step(y.x, f.x.yzw * direction) <= 0.0);
                if (use_ham) {
                    let subluminal = metric_subluminal_margin() > 0.0;
                    let trap_ln_p = log(TRAP_BLUESHIFT * max(abs(ray.energy), 1.0));
                    var hx = y.x;
                    var hn: vec3f;
                    var h_ln_p = 0.0;
                    var hfx: vec4f;
                    var hfn: vec3f;
                    var h_flp = 0.0;
                    var hh: f32;
                    var h_alpha: f32;
                    var h_denom: f32;
                    var h_in_bubble: bool;
                    if ((ray.status & STATUS_HAMILTONIAN) != 0u) {
                        hn = y.k.yzw;
                        h_ln_p = y.k.x;
                        hfx = ray.fx;
                        hfn = ray.fk.yzw;
                        h_flp = ray.fk.x;
                        hh = ray.h;
                        let ab0 = bubble_alpha_beta(hx);
                        h_alpha = ab0.x;
                        h_denom = ab0.x - dot(ab0.yzw, hn);
                        h_in_bubble = metric_in_trap_region(hx);
                    } else {
                        let ab0 = bubble_alpha_beta(hx);
                        hn = normalize(y.k.yzw - ab0.yzw * y.k.x);
                        h_ln_p = log(max(ab0.x * abs(y.k.x), 1e-30));
                        let r0h = bubble_ham_rhs(hx, hn);
                        hfx = r0h.dx;
                        hfn = r0h.dn;
                        h_flp = r0h.dln_p;
                        h_alpha = r0h.alpha;
                        h_denom = r0h.denom;
                        h_in_bubble = r0h.in_bubble;
                        used += 1u;
                        ray.rhs = add_rhs(ray.rhs, 1u);
                        hh = min(0.15 * unit, bubble_arc_step_cap(hx, hfx.yzw));
                    }
                    var exited_flat = false;
                    loop {
                        if (used > 0u && (used >= eff_budget || eff_budget - used < TRIAL_COST)) {
                            break;
                        }
                        if (ray.steps >= render.max_steps) {
                            code = CLASS_MAX_STEPS;
                            break;
                        }
                        if (!(h_alpha > 0.0)) {
                            code = CLASS_INVALID_METRIC;
                            break;
                        }
                        if (!subluminal) {
                            if (outside) {
                                if (h_in_bubble && h_ln_p > trap_ln_p) {
                                    code = CLASS_TRAPPED;
                                    break;
                                }
                            } else if (h_denom <= 1.0 / TRAP_BLUESHIFT) {
                                code = CLASS_TRAPPED;
                                break;
                            }
                        }
                        if (!h_in_bubble && metric_flat_step(hx, -hfx.yzw / hfx.x) > 0.0) {
                            exited_flat = true;
                            break;
                        }
                        let h_try = min(hh, bubble_arc_step_cap(hx, hfx.yzw));
                        if (h_try <= STEP_FLOOR_ULPS * F32_EPSILON * unit) {
                            code = CLASS_STEP_UNDERFLOW;
                            break;
                        }
                        let trial = ham_dp_step(hx, hn, h_ln_p, hfx, hfn, h_flp, h_try, outside);
                        used += 6u;
                        ray.rhs = add_rhs(ray.rhs, 6u);
                        let rejected_before = (ray.status & STATUS_REJECTED) != 0u;
                        if (!trial.finite) {
                            ray.status |= STATUS_REJECTED;
                            hh = h_try * FACC2;
                            continue;
                        }
                        let ln_err = log(max(trial.err, ERR_FLOOR));
                        if (trial.err > 1.0) {
                            ray.status |= STATUS_REJECTED;
                            hh = h_try / min(FACC1, exp(EXPO1 * ln_err) / SAFE);
                            continue;
                        }
                        var h_next = h_try / clamp(exp(EXPO1 * ln_err - BETA * ray.ln_facold) / SAFE, FACC2, FACC1);
                        if (rejected_before && h_next > h_try) {
                            h_next = h_try;
                        }
                        if (trial.err > FACOLD_FLOOR) {
                            ray.ln_facold = ln_err;
                        } else {
                            ray.ln_facold = LN_FACOLD_FLOOR;
                        }
                        ray.status &= ~STATUS_REJECTED;
                        if (trap_budget > 0.0 && h_in_bubble && trial.in_bubble) {
                            ray.trapped += abs(trial.x.x - hx.x);
                        }
                        if (env_has_ship()) {
                            // Space bends little where the ship is, so the
                            // step's chord is the ray there; the wave normal
                            // is taken where it meets the hull too.
                            let s = env_ship_hit(hx.yzw, trial.x.yzw);
                            if (s <= 1.0) {
                                hx = mix(hx, trial.x, s);
                                hn = normalize(mix(hn, trial.n, s));
                                ray.min_radius = min(ray.min_radius, radius(hx));
                                ray.steps += 1u;
                                code = CLASS_HULL;
                                break;
                            }
                        }
                        let r0_h = radius(hx);
                        let r1_h = radius(trial.x);
                        ray.min_radius = min(ray.min_radius, min(r0_h, r1_h));
                        ray.steps += 1u;
                        hx = trial.x;
                        hn = trial.n;
                        h_ln_p = trial.ln_p;
                        hfx = trial.fx;
                        hfn = trial.fn_;
                        h_flp = trial.flp;
                        h_alpha = trial.alpha;
                        h_denom = trial.denom;
                        h_in_bubble = trial.in_bubble;
                        hh = h_next;
                        if (r1_h >= scene.r_sky && dot(hx.yzw, hfx.yzw) > 0.0) {
                            code = CLASS_SKY;
                            break;
                        }
                        if (trap_budget > 0.0 && ray.trapped > trap_budget) {
                            code = CLASS_TRAPPED;
                            break;
                        }
                    }
                    y.x = hx;
                    if (exited_flat) {
                        y.k = select(
                            ham_reconstruct_k(hx, hn, ray.energy),
                            ham_reconstruct_k_ln_p(hx, hn, h_ln_p),
                            outside,
                        );
                        ray.status &= ~STATUS_HAMILTONIAN;
                        let dir = sign(y.k.x);
                        f = Y(vec4f(1.0, y.k.yzw / y.k.x), vec4f(0.0));
                        ray.h = unit * dir;
                        let r_cur = radius(y.x);
                        let motion = f.x.yzw * dir;
                        let fcap = metric_flat_step(y.x, motion);
                        if (fcap > 0.0) {
                            if (r_cur < scene.r_sky) {
                                let t_sky = time_to_sphere(y.x.yzw, motion, scene.r_sky, true);
                                if (t_sky <= fcap) {
                                    let ht = t_sky * dir;
                                    let x_end = y.x + ht * f.x;
                                    let seg = x_end.yzw - y.x.yzw;
                                    let seg2 = dot(seg, seg);
                                    var smin = min(r_cur, radius(x_end));
                                    if (seg2 > 0.0) {
                                        let u = clamp(-dot(y.x.yzw, seg) / seg2, 0.0, 1.0);
                                        smin = min(smin, length(y.x.yzw + u * seg));
                                    }
                                    ray.min_radius = min(ray.min_radius, smin);
                                    y.x = x_end;
                                    ray.steps += 1u;
                                    code = CLASS_SKY;
                                }
                            } else if (dot(y.x.yzw, y.k.yzw) > 0.0) {
                                code = CLASS_SKY;
                            }
                        }
                    } else if (code == CLASS_ACTIVE) {
                        // Keep unit wave-normal hn (and ln P for outside rays)
                        // bit-exact across dispatch boundaries.
                        y.k = vec4f(select(y.k.x, h_ln_p, outside), hn);
                        ray.status |= STATUS_HAMILTONIAN;
                        f = Y(hfx, vec4f(select(0.0, h_flp, outside), hfn));
                        ray.h = hh;
                    } else {
                        // On the ship |β| < α, so its light's energy has no
                        // zero there and gives the momentum at the hull itself.
                        y.k = select(
                            ham_reconstruct_k(hx, hn, ray.energy),
                            ham_reconstruct_k_ln_p(hx, hn, h_ln_p),
                            outside && code != CLASS_HULL,
                        );
                    }
                } else {
                loop {
                    if (used > 0u && (used >= eff_budget || eff_budget - used < TRIAL_COST)) {
                        break;
                    }
                    if (ray.steps >= render.max_steps) {
                        code = CLASS_MAX_STEPS;
                        break;
                    }
                    let r0 = radius(y.x);
                    let flat_cap = metric_flat_step(y.x, f.x.yzw * direction);
                    let is_flat = flat_cap > 0.0;
                    if (!is_flat && outside && env_use_hamiltonian_bubbles() && has_bubbles()) {
                        // Hand off directly to the Hamiltonian arc-length
                        // integrator on the next round instead of taking stiff
                        // coordinate-time steps across a superluminal wall.
                        break;
                    }
                    var y1: Y;
                    var f1: Y;
                    var h_taken = 0.0;
                    var h_next = ray.h;
                    var sky = false;
                    var hit_mask = 0u;
                    var pieces = 0u;
                    if (is_flat) {
                        // Exact straight geodesic in Minkowski space (no bubbles, or outside
                        // every bubble's support sphere): skip DOPRI5, null re-projection and
                        // FSAL re-evaluation completely.
                        let step_max = min(flat_cap, env_max_step(y.x.yzw, y.k.yzw));
                        let motion = f.x.yzw * direction;
                        var h_mag = step_max;
                        if (r0 < scene.r_sky) {
                            let t_sky = time_to_sphere(y.x.yzw, motion, scene.r_sky, true);
                            if (t_sky <= step_max) {
                                h_mag = t_sky;
                                sky = true;
                            }
                        } else if (dot(y.x.yzw, y.k.yzw) > 0.0) {
                            code = CLASS_SKY;
                            break;
                        } else {
                            h_mag = min(step_max, max(r0, unit));
                        }
                        h_taken = h_mag * direction;
                        y1 = Y(y.x + h_taken * f.x, y.k);
                        f1 = f;
                        hit_mask = env_step_can_hit_mask(y.x.yzw, y1.x.yzw, 0.0);
                        pieces = select(0u, 1u, hit_mask != 0u);
                        used += 1u;
                    } else {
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
                        h_next = h_try / fac;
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
                        y1 = trial.y;
                        f1 = trial.f;
                        h_taken = h_try;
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
                        pieces = chord_pieces(y, f, y1, f1, h_taken, &hit_mask);
                    }
                    // Surfaces on the step's chord, or on a curved step's sub-chords.
                    var chord: vec3f;
                    let surface = step_hit(y, f, y1, f1, h_taken, pieces, hit_mask, &chord);
                    used += (surface.work + ENV_WORK_PER_RHS - 1u) / ENV_WORK_PER_RHS;
                    if (is_flat) {
                        if (surface.status != ENV_MISS) {
                            y1.x = mix(y.x, y1.x, surface.s);
                            h_taken *= surface.s;
                            sky = false;
                        }
                        let glow = env_glow(y.x, y.k, y1.x, y1.k, vec2f(ray.glow, ray.glow_shift));
                        ray.glow = glow.x;
                        ray.glow_shift = glow.y;
                        ray.steps += 1u;
                        let seg = y1.x.yzw - y.x.yzw;
                        let seg2 = dot(seg, seg);
                        var segment_min = min(r0, radius(y1.x));
                        if (seg2 > 0.0) {
                            let u = clamp(-dot(y.x.yzw, seg) / seg2, 0.0, 1.0);
                            segment_min = min(segment_min, length(y.x.yzw + u * seg));
                        }
                        ray.min_radius = min(ray.min_radius, segment_min);
                        y = y1;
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
                        continue;
                    }
                    // Whether f1 is the rate at y1: the full step's FSAL stage, or
                    // the re-taken cut's. A chord or Hermite cut keeps the full
                    // step's end rate, so the next step must evaluate rhs afresh.
                    var f1_exact = true;
                    if (surface.status != ENV_MISS) {
                        f1_exact = false;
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
                                f1_exact = true;
                            } else {
                                y1 = hermite_at(y, f, y1, f1, h_taken, surface.s);
                            }
                        }
                        h_taken = surface.s * h_taken;
                        sky = false;
                    }
                    // Thin equatorial accretion disk crossing on the step's
                    // cubic Hermite interpolant: shared with disk_glow so
                    // shading and CLASS_DISK use the same crossing radius.
                    disk_cross_valid = false;
                    if (render.disk_look != 0u && (!FAR_HOLE || at_hole)
                        && ((y.x.w >= 0.0) != (y1.x.w >= 0.0))
                        && !(ray.steps == 0u && y.x.w == 0.0)) {
                        let ds = disk_fraction(y, f, y1, f1, h_taken);
                        let yd = hermite_at(y, f, y1, f1, h_taken, ds);
                        let dp = yd.x.yzw;
                        let dr = sqrt(max(dot(dp.xy, dp.xy) - render.disk_hole.y * render.disk_hole.y, 0.0));
                        if (dr >= render.disk.x && dr <= render.disk.y) {
                            disk_cross_valid = true;
                            disk_cross_x = yd.x;
                            disk_cross_k = yd.k;
                            disk_cross_r = dr;
                            if (!FAR_HOLE) {
                                if ((ray.status & STATUS_HIT_DISK) == 0u) {
                                    ray.trapped = dr;
                                }
                                ray.status |= STATUS_HIT_DISK;
                            }
                        }
                    }
                    // Light from glowing air (or a glowing sheet, the stars'
                    // accretion disk) along the step's chord.
                    let glow = env_glow(y.x, y.k, y1.x, y1.k, vec2f(ray.glow, ray.glow_shift));
                    disk_cross_valid = false;
                    ray.glow = glow.x;
                    ray.glow_shift = glow.y;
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

                    let kt_before = y.k.x;
                    var alpha2 = 1.0;
                    // Scalar copy instead of `&ray.max_drift`: taking a
                    // function-pointer into the local `Ray` struct inside this
                    // loop miscompiles under Metal on Apple GPUs, zeroing
                    // `ln_facold`/`min_radius`/`max_drift` across 32-thread
                    // simdgroups on multi-dispatch renders.
                    var max_drift = ray.max_drift;
                    code = accept_state(y.x, &y.k, &max_drift, false, &alpha2);
                    ray.max_drift = max_drift;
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
                        code = sky_class(ray.status);
                        break;
                    }
                    // Past a wormhole's throat the ray goes on in the other
                    // side's coordinates (its rate is evaluated afresh below).
                    if (metric_leaves_sheet(y.x)) {
                        let there = metric_change_sheet(y.x, y.k);
                        // The throat is the least sphere there is: the step
                        // ended as far below it as the other side's point is
                        // beyond it.
                        ray.min_radius = max(ray.min_radius, 0.5 * (radius(y.x) + radius(there.x)));
                        y = Y(there.x, there.k);
                        ray.status ^= STATUS_FAR_SIDE;
                        on_far_side = !on_far_side;
                    }
                    if (FAR_HOLE && metric_leaves_region(y.x, y.k, (ray.status & STATUS_FAR_SIDE) != 0u)) {
                        if (!at_hole) {
                            ray.x = y.x;
                            ray.k = y.k;
                            var wormhole_ray = ray;
                            ray.trapped = env_wormhole_footprint(&wormhole_ray);
                        }
                        let there = metric_change_region(y.x, y.k);
                        y = Y(there.x, there.k);
                        ray.min_radius = radius(y.x);
                        ray.status ^= STATUS_AT_HOLE;
                    }
                    if ((trap_budget > 0.0 && (ray.trapped > trap_budget
                        || (alpha2 * y.k.x * y.k.x > 1e5 * ray.energy * ray.energy
                            && metric_trapped_at_horizon(y.x, y.k, ray.energy))))
                        || (BOUNCE && metric_trapped_at_horizon(y.x, y.k, ray.energy))) {
                        code = CLASS_TRAPPED;
                        break;
                    }
                    // The FSAL stage of the projected state: skip re-evaluation on
                    // warp bubbles when f is the exact rate at y and null projection
                    // moved k^t within f32 precision.
                    if (!f1_exact || !has_bubbles()
                        || abs(y.k.x - kt_before) > 1e-6 * abs(y.k.x)) {
                        f = rhs(y);
                        used += 1u;
                        ray.rhs = add_rhs(ray.rhs, 1u);
                    }
                }
                }
                ray.x = y.x;
                ray.k = y.k;
                ray.fx = f.x;
                ray.fk = f.k;
                if (shaded) {
                    // Its shading handed to the environment (STATUS_SHADING), or done
                    // here. Non-anchor pixels that need a lensed shadow wait in the
                    // separate wait queue so advance_shade runs 100%-utilized warps
                    // of anchors first.
                    if (env_shade_begin(i, met, y.x.yzw, met_along)) {
                        ray.status |= STATUS_SHADING;
                        let pix = batch.offset + i;
                        let px = pix % render.width;
                        let py = pix / render.width;
                        let ox = batch.sample & 1u;
                        let oy = (batch.sample >> 1u) & 1u;
                        if (render.width >= 2u
                            && render.height >= 2u
                            && (((px ^ ox) | (py ^ oy)) & 1u) != 0u
                            && env_shade_can_wait(i)) {
                            ray.status |= STATUS_SHADOW_WAIT;
                            go_wait = true;
                        } else {
                            go_shade = true;
                        }
                    } else {
                        ray.status = finish_with(i, ray, code, env_shade(met, y.x.yzw, met_along));
                    }
                } else if (code == CLASS_SKY && env_sky_deferred()) {
                    // Deferred sky shading (voyage): hand exit rays to advance_shade
                    // so advance compiles without voyage_sky or BB_LUT registers.
                    ray.status = (ray.status & ~STATUS_CLASS_MASK) | STATUS_SHADING;
                    go_shade = true;
                } else if (env_ends_deferred() && (code == CLASS_HULL || code == CLASS_TRAPPED)) {
                    ray.status = (ray.status & ~STATUS_CLASS_MASK) | STATUS_SHADING
                        | select(STATUS_END_TRAPPED, STATUS_END_HULL, code == CLASS_HULL);
                    go_shade = true;
                } else if (code != CLASS_ACTIVE) {
                    ray.status = finish(i, ray, code);
                } else {
                    stay_prim = true;
                }
                rays[i] = ray;
            }
        }
    }

    var p_local = 0u;
    var s_local = 0u;
    var w_local = 0u;
    if (lid.x == 0u) {
        atomicStore(&wg_p_count, 0u);
        atomicStore(&wg_s_count, 0u);
        atomicStore(&wg_w_count, 0u);
    }
    workgroupBarrier();
    if (stay_prim) {
        p_local = atomicAdd(&wg_p_count, 1u);
    }
    if (go_shade) {
        s_local = atomicAdd(&wg_s_count, 1u);
    }
    if (go_wait) {
        w_local = atomicAdd(&wg_w_count, 1u);
    }
    workgroupBarrier();
    if (lid.x == 0u) {
        let np = atomicLoad(&wg_p_count);
        if (np > 0u) {
            wg_p_base = atomicAdd(&qstate.prim_out_count, np);
        }
        let ns = atomicLoad(&wg_s_count);
        if (ns > 0u) {
            wg_s_base = atomicAdd(&qstate.shade_out_count, ns);
        }
        let nw = atomicLoad(&wg_w_count);
        if (nw > 0u) {
            wg_w_base = atomicAdd(&qstate.wait_out_count, nw);
        }
    }
    workgroupBarrier();
    let write_side = qstate.parity;
    if (stay_prim) {
        queue[write_side * stride + wg_p_base + p_local] = i;
    }
    if (go_shade) {
        queue[(2u + write_side) * stride + wg_s_base + s_local] = i;
    }
    if (go_wait) {
        queue[(4u + write_side) * stride + wg_w_base + w_local] = i;
    }
}

// Advances every active resumable shading in the compacted shading queue by at
// most `dynamic_budget(shade_in_count)` right-hand-side evaluations. Every
// thread in this queue is active work (2×2 shadow anchors, reflections, or
// promoted shadow-edge pixels), giving 100% warp utilization.
@compute @workgroup_size(64)
fn advance_shade(
    @builtin(global_invocation_id) gid: vec3u,
    @builtin(local_invocation_id) lid: vec3u,
) {
    var stay_shade = false;
    var i = 0u;
    let stride = batch.count;
    let eff_budget = dynamic_budget(qstate.shade_in_count);
    if (gid.x < qstate.shade_in_count) {
        let read_side = qstate.parity ^ 1u;
        i = queue[(2u + read_side) * stride + gid.x];
        if (env_sky_deferred()) {
            let st = rays[i].status;
            if ((st & STATUS_CLASS_MASK) == CLASS_ACTIVE && (st & STATUS_SHADING) != 0u) {
                let rev = rays[i].revision;
                let p = batch.offset + i;
                let texel = vec2u(p % render.width, p / render.width);
                var code = CLASS_SKY;
                var colour: vec3f;
                var alpha = -1.0;
                if (rev != scene.revision.x) {
                    code = CLASS_CANCELLED;
                    colour = class_color(CLASS_CANCELLED) / 255.0;
                } else if (env_ends_deferred()) {
                    if ((st & STATUS_END_HULL) != 0u) {
                        code = CLASS_HULL;
                    } else if ((st & STATUS_END_TRAPPED) != 0u) {
                        code = CLASS_TRAPPED;
                    }
                    let seen = env_end_shade(p, code, rays[i].x, rays[i].k);
                    colour = seen.rgb;
                    alpha = seen.a;
                } else {
                    let k = rays[i].k;
                    let d = metric_exit_direction(k);
                    let g = metric_frequency_shift(k);
                    colour = env_sky_shade(d, g, pixel_angle(p));
                }
                rays[i].status = (st & ~(STATUS_CLASS_MASK | STATUS_SHADING | STATUS_END_HULL | STATUS_END_TRAPPED)) | code;
                textureStore(image, texel, vec4f(colour, select(env_pixel_alpha(code), alpha, alpha >= 0.0)));
                if (batch.sample == 0u || class_failed(code)) {
                    textureStore(diagnostics, texel, vec4u(code, rays[i].steps, rays[i].rhs, rev));
                }
                atomicAdd(&finished, 1u);
            }
        } else if ((rays[i].status & STATUS_CLASS_MASK) == CLASS_ACTIVE && (rays[i].status & STATUS_SHADING) != 0u) {
            var ray = rays[i];
            if (ray.revision != scene.revision.x) {
                ray.status = finish_with(i, ray, CLASS_CANCELLED, class_color(CLASS_CANCELLED) / 255.0);
                rays[i] = ray;
            } else {
                let step = env_shade_continue(i, eff_budget);
                ray.rhs = add_rhs(ray.rhs, step.used);
                if ((ray.status & STATUS_SHADOW_DONE) == 0u && env_shade_shadow_done(i)) {
                    ray.status |= STATUS_SHADOW_DONE | select(0u, STATUS_SHADOW_LIT, env_shade_shadow_lit(i));
                }
                if ((ray.status & STATUS_REFLECT_DONE) == 0u && env_shade_reflect_done(i)) {
                    ray.status |= STATUS_REFLECT_DONE;
                }
                if (step.done) {
                    ray.status &= ~STATUS_SHADING;
                    ray.status = finish_with(i, ray, step.code, step.colour);
                } else {
                    stay_shade = true;
                }
                rays[i] = ray;
            }
        }
    }

    var s_local = 0u;
    if (lid.x == 0u) {
        atomicStore(&wg_s_count, 0u);
    }
    workgroupBarrier();
    if (stay_shade) {
        s_local = atomicAdd(&wg_s_count, 1u);
    }
    workgroupBarrier();
    if (lid.x == 0u) {
        let ns = atomicLoad(&wg_s_count);
        if (ns > 0u) {
            wg_s_base = atomicAdd(&qstate.shade_out_count, ns);
        }
    }
    workgroupBarrier();
    if (stay_shade) {
        let write_side = qstate.parity;
        queue[(2u + write_side) * stride + wg_s_base + s_local] = i;
    }
}

// Resolves non-anchor pixels waiting on their 4 surrounding 2×2 shadow anchors
// immediately after advance_shade in the same round. Pixels whose 4 anchors
// agree on the same surface finish shading on the spot (for shadow-only
// surfaces) or advance straight to reflection; edge pixels where anchors
// disagree are compacted into the active shading queue for full per-pixel
// lensed shadow tracing.
@compute @workgroup_size(64)
fn resolve_waits(
    @builtin(global_invocation_id) gid: vec3u,
    @builtin(local_invocation_id) lid: vec3u,
) {
    var go_shade = false;
    var stay_wait = false;
    var i = 0u;
    let stride = batch.count;
    if (gid.x < qstate.wait_in_count) {
        let read_side = qstate.parity ^ 1u;
        i = queue[(4u + read_side) * stride + gid.x];
        if ((rays[i].status & STATUS_CLASS_MASK) == CLASS_ACTIVE && (rays[i].status & STATUS_SHADOW_WAIT) != 0u) {
            var ray = rays[i];
            if (ray.revision != scene.revision.x) {
                ray.status = finish_with(i, ray, CLASS_CANCELLED, class_color(CLASS_CANCELLED) / 255.0);
                rays[i] = ray;
            } else {
                let pix = batch.offset + i;
                let px = pix % render.width;
                let py = pix / render.width;
                let ox = batch.sample & 1u;
                let oy = (batch.sample >> 1u) & 1u;
                // Find the 2×2 anchor cell (parity == (ox, oy)) enclosing (px, py).
                let dx = (px - ox) & 1u;
                let dy = (py - oy) & 1u;
                let ax0 = select(px, select(px - 1u, min(px + 1u, render.width - 1u), px == 0u), dx != 0u);
                let ay0 = select(py, select(py - 1u, min(py + 1u, render.height - 1u), py == 0u), dy != 0u);
                let ax1 = select(ax0, select(ax0 + 2u, ax0, ax0 + 2u >= render.width), dx != 0u && px > 0u);
                let ay1 = select(ay0, select(ay0 + 2u, ay0, ay0 + 2u >= render.height), dy != 0u && py > 0u);
                let anchors = array<u32, 4>(
                    ay0 * render.width + ax0,
                    ay0 * render.width + ax1,
                    ay1 * render.width + ax0,
                    ay1 * render.width + ax1,
                );
                let wants_sh = env_shade_wants_shadow(i);
                let wants_rf = env_shade_wants_reflect(i);
                var waiting = false;
                var sh_compat = wants_sh;
                var rf_compat = wants_rf;
                var lit_count = 0u;
                var lit_anchor = 0u;
                var has_lit_anchor = false;
                var ai_arr = array<u32, 4>(0u, 0u, 0u, 0u);
                for (var k = 0u; k < 4u; k++) {
                    let ap = anchors[k];
                    if (ap < batch.offset || ap - batch.offset >= batch.count) {
                        sh_compat = false;
                        rf_compat = false;
                        break;
                    }
                    let ai = ap - batch.offset;
                    ai_arr[k] = ai;
                    let ast = rays[ai].status;
                    let is_active = (ast & STATUS_CLASS_MASK) == CLASS_ACTIVE && (ast & STATUS_SHADOW_WAIT) == 0u;
                    var geom_ok = false;
                    var geom_checked = false;
                    if (wants_sh) {
                        if ((ast & STATUS_SHADOW_DONE) != 0u) {
                            geom_ok = env_shade_compatible(i, ai);
                            geom_checked = true;
                            if (!geom_ok) {
                                sh_compat = false;
                            } else if ((ast & STATUS_SHADOW_LIT) != 0u) {
                                lit_count += 1u;
                                lit_anchor = ai;
                                has_lit_anchor = true;
                            }
                        } else if (is_active) {
                            waiting = true;
                        } else {
                            sh_compat = false;
                        }
                    }
                    if (wants_rf) {
                        if ((ast & STATUS_REFLECT_DONE) != 0u) {
                            if (!geom_checked) {
                                geom_ok = env_shade_compatible(i, ai);
                            }
                            if (!geom_ok) {
                                rf_compat = false;
                            }
                        } else if (is_active) {
                            waiting = true;
                        } else {
                            rf_compat = false;
                        }
                    }
                }
                if (waiting && (sh_compat || rf_compat)) {
                    stay_wait = true;
                } else {
                    ray.status &= ~STATUS_SHADOW_WAIT;
                    if (wants_sh) {
                        if (!waiting && sh_compat && (lit_count == 0u || lit_count == 4u)) {
                            env_shade_set_shadow(i, lit_count == 4u);
                        } else if (has_lit_anchor) {
                            env_shade_seed_aim(i, lit_anchor);
                        }
                    }
                    if (wants_rf && !waiting && rf_compat) {
                        let fx = select(0.0, 0.5, dx != 0u && ax1 != ax0);
                        let fy = select(0.0, 0.5, dy != 0u && ay1 != ay0);
                        _ = env_shade_try_bilinear_reflect(i, ai_arr[0], ai_arr[1], ai_arr[2], ai_arr[3], fx, fy);
                    }
                    let step = env_shade_finish_if_done(i);
                    if (step.done) {
                        ray.status &= ~STATUS_SHADING;
                        ray.status = finish_with(i, ray, step.code, step.colour);
                    } else {
                        go_shade = true;
                    }
                }
                rays[i] = ray;
            }
        }
    }

    var s_local = 0u;
    var w_local = 0u;
    if (lid.x == 0u) {
        atomicStore(&wg_s_count, 0u);
        atomicStore(&wg_w_count, 0u);
    }
    workgroupBarrier();
    if (go_shade) {
        s_local = atomicAdd(&wg_s_count, 1u);
    }
    if (stay_wait) {
        w_local = atomicAdd(&wg_w_count, 1u);
    }
    workgroupBarrier();
    if (lid.x == 0u) {
        let ns = atomicLoad(&wg_s_count);
        if (ns > 0u) {
            wg_s_base = atomicAdd(&qstate.shade_out_count, ns);
        }
        let nw = atomicLoad(&wg_w_count);
        if (nw > 0u) {
            wg_w_base = atomicAdd(&qstate.wait_out_count, nw);
        }
    }
    workgroupBarrier();
    let write_side = qstate.parity;
    if (go_shade) {
        queue[(2u + write_side) * stride + wg_s_base + s_local] = i;
    }
    if (stay_wait) {
        queue[(4u + write_side) * stride + wg_w_base + w_local] = i;
    }
}

// Publishes the compacted queue counts as indirect dispatch workgroup counts
// for the next round, resets the output counters and flips ping-pong parity.
@compute @workgroup_size(64)
fn prepare_queues(@builtin(global_invocation_id) gid: vec3u) {
    if (gid.x != 0u) {
        return;
    }
    let p = atomicLoad(&qstate.prim_out_count);
    let s = atomicLoad(&qstate.shade_out_count);
    let w = atomicLoad(&qstate.wait_out_count);
    qstate.prim_in_count = p;
    qstate.shade_in_count = s;
    qstate.wait_in_count = w;
    qstate.prim_wg_x = (p + 63u) / 64u;
    qstate.prim_wg_y = 1u;
    qstate.prim_wg_z = 1u;
    qstate.shade_wg_x = (s + 63u) / 64u;
    qstate.shade_wg_y = 1u;
    qstate.shade_wg_z = 1u;
    qstate.wait_wg_x = (w + 63u) / 64u;
    qstate.wait_wg_y = 1u;
    qstate.wait_wg_z = 1u;
    atomicStore(&qstate.prim_out_count, 0u);
    atomicStore(&qstate.shade_out_count, 0u);
    atomicStore(&qstate.wait_out_count, 0u);
    qstate.parity ^= 1u;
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
    ray.status = finish_with(i, ray, CLASS_CANCELLED, class_color(CLASS_CANCELLED) / 255.0);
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
