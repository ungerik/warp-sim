// warp-sim metric module: Minkowski, Schwarzschild in Cartesian Kerr-Schild
// coordinates (milestone 1) or warp bubbles on a flat slice (Showcase Demo
// 6), f32. A hand-written mirror of crates/metric/src/schwarzschild.rs and
// crates/metric/src/flat_slice.rs. Its interface and buffer layout are
// checked on the CPU via naga (crates/metric/tests/wgsl_interface.rs); its
// numeric drift from the f64 Rust copy is bounded by the GPU probe harnesses
// (crates/render/tests/gpu.rs, relative 1e-5; the bubbles'
// crates/render/tests/gpu_flat_slice.rs, 1e-5 plus what f32 cannot resolve
// of a point's place in a wall; both local only) and the diff ladder (task
// T5).
//
// Provider interface (decision D8). The render pipeline concatenates this
// module with an integrator module; the milestone-2 compiler emits modules
// with exactly these declarations:
//
//   struct Metric { g: mat4x4f, g_inv: mat4x4f }
//   fn metric_at(x: vec4f) -> Metric                // g_μν and g^μν
//   fn geodesic_accel(x: vec4f, k: vec4f) -> vec4f  // −Γ^μ_αβ k^α k^β
//   fn metric_valid(x: vec4f) -> bool               // INVALID_METRIC test
//   fn metric_in_domain(x: vec4f) -> bool           // OUT_OF_DOMAIN test
//   fn metric_inside_horizon(x: vec4f) -> bool      // CAPTURED rule r < r_h(1 − δ)
//   fn metric_step_cap(x: vec4f, motion: vec3f) -> f32
//                    // largest |Δt| from x moving by motion = dx⃗/d|t|;
//                    // negative: the integrator's own cap
//   fn metric_trap_budget() -> f32                  // TRAPPED rule, part one;
//                                                   // 0 without a trap region
//   fn metric_in_trap_region(x: vec4f) -> bool
//   fn metric_trapped_at_horizon(x: vec4f, k: vec4f, energy: f32) -> bool
//                    // part two; energy = the Killing energy k_t at the
//                    // ray's start
//   @group(1) @binding(0) var<uniform> scene: SceneParams;
//
// The last four mirror MetricProvider's step_cap, trap_budget,
// in_trap_region and trapped_at_horizon (crates/metric/src/lib.rs).
//
// Coordinates x = (t, x, y, z), with t relative to the caller's time origin:
// the render integrator passes τ = t − t_camera (crates/render/shaders/
// integrator.wgsl), so a time-dependent metric must add its origin from its
// scene parameters. The matrices are symmetric, so column μ of g is row μ.

const MAX_ENTITIES: u32 = 8u;
const ENTITY_NONE: u32 = 0u;
const ENTITY_SCHWARZSCHILD: u32 = 1u;
const ENTITY_WARP_BUBBLE: u32 = 2u;

// One metric source. Schwarzschild: p0.x = mass (position fixed at the
// origin in milestone 1). Warp bubble (metric::wgsl::SceneParams::new):
// p0 = (centre, R), p1 = (v ê, σ), p2 = (1 − α₀, q = e^{−2σR}, (1 + q)²,
// support radius), p3 = (the shape's axis −ê, its k: 0 for a sphere, or
// the heart's HEART_DIMPLE).
struct EntityParams {
    kind: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    p0: vec4f,
    p1: vec4f,
    p2: vec4f,
    p3: vec4f,
}

// The scene-parameter buffer, pinned per revision (decision D10). Mirrored
// byte for byte by metric::wgsl::SceneParams; a CPU test checks the offsets.
struct SceneParams {
    // First 128 bits of the BLAKE3 scene revision id, for the diagnostics.
    revision: vec4u,
    r_sky: f32,
    capture_delta: f32,
    // Kerr-Schild orientation of the chart for this tracing direction:
    // +1 ingoing, −1 outgoing (backward null rays, decision D15).
    ks_sign: f32,
    entity_count: u32,
    entities: array<EntityParams, MAX_ENTITIES>,
}

@group(1) @binding(0) var<uniform> scene: SceneParams;

struct Metric {
    g: mat4x4f,
    g_inv: mat4x4f,
}

const ETA = mat4x4f(
    vec4f(-1.0, 0.0, 0.0, 0.0),
    vec4f(0.0, 1.0, 0.0, 0.0),
    vec4f(0.0, 0.0, 1.0, 0.0),
    vec4f(0.0, 0.0, 0.0, 1.0),
);

fn outer4(a: vec4f, b: vec4f) -> mat4x4f {
    return mat4x4f(a * b.x, a * b.y, a * b.z, a * b.w);
}

fn has_black_hole() -> bool {
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_SCHWARZSCHILD;
}

fn metric_at(x: vec4f) -> Metric {
    if (has_bubbles()) {
        return bubble_metric(x);
    }
    if (!has_black_hole()) {
        return Metric(ETA, ETA);
    }
    let mass = scene.entities[0].p0.x;
    let s = scene.ks_sign;
    let r = length(x.yzw);
    let n = x.yzw / r;
    let f = 2.0 * mass / r;
    let l = vec4f(1.0, s * n);
    let l_up = vec4f(-1.0, s * n);
    return Metric(ETA + f * outer4(l, l), ETA - f * outer4(l_up, l_up));
}

// Closed form, as in schwarzschild.rs: with L = k^t + s n·k,
// T = (2M/r²)[s(|k|² − (n·k)²) − (n·k) L], Q = s T + (M/r²) L²,
// a^t = (1 + f) T − s f Q, a^i = −n^i [(1 − f) Q + s f T].
fn geodesic_accel(x: vec4f, k: vec4f) -> vec4f {
    if (has_bubbles()) {
        return bubble_accel(x, k);
    }
    if (!has_black_hole()) {
        return vec4f(0.0);
    }
    let mass = scene.entities[0].p0.x;
    let s = scene.ks_sign;
    let r = length(x.yzw);
    let n = x.yzw / r;
    let f = 2.0 * mass / r;
    let m_r2 = mass / (r * r);
    let nk = dot(n, k.yzw);
    let kk = dot(k.yzw, k.yzw);
    let l = k.x + s * nk;
    let t = 2.0 * m_r2 * (s * (kk - nk * nk) - nk * l);
    let q = s * t + m_r2 * l * l;
    let radial = -((1.0 - f) * q + s * f * t);
    return vec4f((1.0 + f) * t - s * f * q, radial * n);
}

fn metric_valid(x: vec4f) -> bool {
    // Finite by bit pattern (exponent not all ones): wgpu compiles Metal
    // shaders with fast math, under which NaN need not fail a comparison.
    let exponent = bitcast<vec4u>(x) & vec4u(0x7f800000u);
    let finite = all(exponent != vec4u(0x7f800000u));
    if (has_bubbles()) {
        // A non-finite position gives no fields worth testing.
        return finite && bubble_alpha_beta(x).x > 0.0;
    }
    if (!has_black_hole()) {
        return finite;
    }
    return finite && length(x.yzw) > 0.0;
}

// Analytic milestone-1 metrics cover all of spacetime; sampled backends
// (milestone 2) report their root domain here.
fn metric_in_domain(x: vec4f) -> bool {
    return true;
}

fn metric_inside_horizon(x: vec4f) -> bool {
    if (!has_black_hole()) {
        return false;
    }
    let r_h = 2.0 * scene.entities[0].p0.x;
    return length(x.yzw) < r_h * (1.0 - scene.capture_delta);
}

// No cap (an f32 infinity, which fast math does not keep).
const NO_STEP_CAP: f32 = 3.0e38;

// Largest |Δt| from x moving along motion = dx⃗/d|t| across exact flat space
// (Minkowski, or outside every warp bubble's support sphere before entering
// one): NO_STEP_CAP when the line never meets a support sphere, or -1.0 when
// spacetime at x is curved (a black hole, inside a support sphere, or on its
// boundary moving inward).
fn metric_flat_step(x: vec4f, motion: vec3f) -> f32 {
    if (has_black_hole()) {
        return -1.0;
    }
    if (!has_bubbles()) {
        return NO_STEP_CAP;
    }
    var cap = NO_STEP_CAP;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind != ENTITY_WARP_BUBBLE) {
            continue;
        }
        let d = x.yzw - e.p0.xyz;
        let sup = e.p2.w;
        if (dot(d, d) < sup * sup) {
            return -1.0;
        }
        let t = time_to_sphere(d, motion, sup, false);
        if (t < NO_STEP_CAP) {
            let chord = WALL_CHORD / (e.p1.w * bubble_steepness(e));
            if (t <= chord) {
                return -1.0;
            }
            cap = min(cap, t - chord * 0.5);
        }
    }
    return cap;
}

// The bubbles' caps (flat_slice.rs `step_cap`); the black hole and empty
// space keep the integrator's cap around the origin.
fn metric_step_cap(x: vec4f, motion: vec3f) -> f32 {
    if (!has_bubbles()) {
        return -1.0;
    }
    var cap = NO_STEP_CAP;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind == ENTITY_WARP_BUBBLE) {
            cap = min(cap, bubble_step_cap(e, x, motion));
        }
    }
    return cap;
}

fn metric_trap_budget() -> f32 {
    if (!has_bubbles()) {
        return 0.0;
    }
    var widest = 0.0;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind == ENTITY_WARP_BUBBLE) {
            widest = max(widest, 2.0 * (e.p0.w + WALL_SHELL / e.p1.w));
        }
    }
    return TRAP_CROSSINGS * widest;
}

fn metric_in_trap_region(x: vec4f) -> bool {
    if (!has_bubbles()) {
        return false;
    }
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        let d = x.yzw - e.p0.xyz;
        if (e.kind == ENTITY_WARP_BUBBLE && dot(d, d) < e.p2.w * e.p2.w) {
            return true;
        }
    }
    return false;
}

// α|kᵗ| > TRAP_BLUESHIFT |k_t|, the ray's energy k_t from its start: near a
// horizon, where kᵗ has grown a thousandfold and more, k_t recomputed from
// the f32 state, (|β|² − α²) kᵗ − β·k⃗, is mostly rounding.
fn metric_trapped_at_horizon(x: vec4f, k: vec4f, energy: f32) -> bool {
    if (!has_bubbles()) {
        return false;
    }
    return bubble_alpha_beta(x).x * abs(k.x) > TRAP_BLUESHIFT * abs(energy);
}

// Warp bubbles on a flat slice, as crates/metric/src/flat_slice.rs:
// ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)² with α = 1 − Σ (1 − α₀) f and
// β = Σ v f ê summed over the bubbles, f Alcubierre's top hat in its
// overflow-free form lowered and rescaled by PROFILE_CUTOFF, so it reaches
// zero at the support radius, and zero beyond.

// metric::flat_slice::PROFILE_CUTOFF, 2⁻²⁴.
const PROFILE_CUTOFF: f32 = 0x1p-24f;
// metric::flat_slice::{WALL_SHELL, WALL_CHORD, TRAP_CROSSINGS,
// TRAP_BLUESHIFT}: the wall shell |r − R| < WALL_SHELL/σ, where a step's
// chord is at most WALL_CHORD/σ, and the trap rule's two parts.
const WALL_SHELL: f32 = 4.0;
const WALL_CHORD: f32 = 0.25;
const TRAP_CROSSINGS: f32 = 50.0;
const TRAP_BLUESHIFT: f32 = 1e3;

fn has_bubbles() -> bool {
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_WARP_BUBBLE;
}

// f(r) and f′(r)/r of one bubble's profile, as flat_slice.rs `profile`.
fn bubble_profile(e: EntityParams, r: f32) -> vec2f {
    if (r >= e.p2.w) {
        return vec2f(0.0);
    }
    let radius = e.p0.w;
    let s = e.p1.w;
    let q = e.p2.y;
    let numerator = e.p2.z;
    let e_plus = exp(2.0 * s * (r - radius));
    var e_minus = 0.0;
    if (q > 1e-18 && e_plus > 1e-30) {
        e_minus = q * q / e_plus;
    } else {
        e_minus = exp(-2.0 * s * (r + radius));
    }
    let d = 1.0 + q * q + e_plus + e_minus;
    let u = 2.0 * s * r;
    var difference_over_r: f32;
    if (u < 0.5) {
        // sinh(u)/u from its series to u⁶ (error below 1.1e-8): WGSL's
        // sinh may be (eᵘ − e⁻ᵘ)/2, which cancels for small u.
        let u2 = u * u;
        let sinhc = 1.0 + u2 / 6.0 * (1.0 + u2 / 20.0 * (1.0 + u2 / 42.0));
        difference_over_r = 4.0 * s * q * sinhc;
    } else {
        difference_over_r = (e_plus - e_minus) / r;
    }
    let rescale = 1.0 / (1.0 - PROFILE_CUTOFF);
    return vec2f(
        (numerator / d - PROFILE_CUTOFF) * rescale,
        -numerator * 2.0 * s * difference_over_r / (d * d) * rescale,
    );
}

// The shaped radius r_s of the offset d from a bubble's centre and r_s ∇r_s
// (flat_slice.rs `Lobe::shaped`): r and d for a sphere; for the heart, with
// z = axis·d and D = r − k z, r_s = (1 + k) r²/D and r_s ∇r_s =
// (1 + k)² r² [d (r − 2kz) + k r² axis]/D³.
struct Shaped {
    r: f32,
    grad: vec3f,
}

fn bubble_shaped(e: EntityParams, d: vec3f) -> Shaped {
    let r = length(d);
    let k = e.p3.w;
    if (k == 0.0 || r == 0.0) {
        return Shaped(r, d);
    }
    let z = dot(e.p3.xyz, d);
    let den = r - k * z;
    let scale = (1.0 + k) * (1.0 + k) * r * r / (den * den * den);
    return Shaped((1.0 + k) * r * r / den, scale * (d * (r - 2.0 * k * z) + k * r * r * e.p3.xyz));
}

// |∇r_s| of a bubble's shape on its axis, (1 + k)/(1 − k): 1 for a sphere
// (flat_slice.rs `BubbleShape::steepness`).
fn bubble_steepness(e: EntityParams) -> f32 {
    return (1.0 + e.p3.w) / (1.0 - e.p3.w);
}

// The largest |∇r_s| of a bubble's shape (flat_slice.rs
// `BubbleShape::gradient_bound`): 1 for a sphere, 4.06 for the heart.
fn bubble_gradient_bound(e: EntityParams) -> f32 {
    let k = e.p3.w;
    let u = max(1.0 - k, 2.0 * (1.0 - k * k) / 3.0);
    return (1.0 + k) * sqrt(max(2.0 * u + k * k - 1.0, 0.0)) / (u * u);
}

// α, ∇α, β and the shift's Jacobian J (column j = ∂_j β) at x.
struct BubbleFields {
    alpha: f32,
    grad_alpha: vec3f,
    beta: vec3f,
    jac: mat3x3f,
}

// Value f(r) only (no derivative), for metric_at / metric_valid / trap checks.
fn bubble_profile_value(e: EntityParams, r: f32) -> f32 {
    if (r >= e.p2.w) {
        return 0.0;
    }
    let radius = e.p0.w;
    let s = e.p1.w;
    let q = e.p2.y;
    let numerator = e.p2.z;
    let e_plus = exp(2.0 * s * (r - radius));
    var e_minus = 0.0;
    if (q > 1e-18 && e_plus > 1e-30) {
        e_minus = q * q / e_plus;
    } else {
        e_minus = exp(-2.0 * s * (r + radius));
    }
    let d = 1.0 + q * q + e_plus + e_minus;
    let rescale = 1.0 / (1.0 - PROFILE_CUTOFF);
    return (numerator / d - PROFILE_CUTOFF) * rescale;
}

// Shaped radius r_s only (no gradient).
fn bubble_shaped_r(e: EntityParams, d: vec3f) -> f32 {
    let r = length(d);
    let k = e.p3.w;
    if (k == 0.0 || r == 0.0) {
        return r;
    }
    let z = dot(e.p3.xyz, d);
    return (1.0 + k) * r * r / (r - k * z);
}

// Lightweight (alpha, beta) evaluation without gradients or Jacobian.
fn bubble_alpha_beta(x: vec4f) -> vec4f {
    var alpha = 1.0;
    var beta = vec3f(0.0);
    let count = min(scene.entity_count, MAX_ENTITIES);
    for (var i = 0u; i < count; i++) {
        let e = scene.entities[i];
        if (e.kind != ENTITY_WARP_BUBBLE) {
            continue;
        }
        let d = x.yzw - e.p0.xyz;
        if (dot(d, d) >= e.p2.w * e.p2.w) {
            continue;
        }
        let r = bubble_shaped_r(e, d);
        let f = bubble_profile_value(e, r);
        if (f == 0.0) {
            continue;
        }
        alpha -= e.p2.x * f;
        beta += e.p1.xyz * f;
    }
    return vec4f(alpha, beta);
}

fn bubble_fields(x: vec4f) -> BubbleFields {
    var out = BubbleFields(1.0, vec3f(0.0), vec3f(0.0), mat3x3f(vec3f(0.0), vec3f(0.0), vec3f(0.0)));
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind != ENTITY_WARP_BUBBLE) {
            continue;
        }
        let d = x.yzw - e.p0.xyz;
        if (dot(d, d) >= e.p2.w * e.p2.w) {
            continue;
        }
        let shaped = bubble_shaped(e, d);
        let p = bubble_profile(e, shaped.r);
        if (p.x == 0.0) {
            continue;
        }
        let grad_f = p.y * shaped.grad;
        let flow = e.p1.xyz;
        out.alpha -= e.p2.x * p.x;
        out.grad_alpha -= e.p2.x * grad_f;
        out.beta += flow * p.x;
        out.jac += mat3x3f(flow * grad_f.x, flow * grad_f.y, flow * grad_f.z);
    }
    return out;
}

// g_tt = −α² + |β|², g_ti = −βⁱ, g_ij = δ_ij; g^μν = diag(0, 1, 1, 1) − n⊗n/α²
// with n = (1, β).
fn bubble_metric(x: vec4f) -> Metric {
    let ab = bubble_alpha_beta(x);
    let alpha = ab.x;
    let beta = ab.yzw;
    let a2 = alpha * alpha;
    let g = mat4x4f(
        vec4f(-a2 + dot(beta, beta), -beta),
        vec4f(-beta.x, 1.0, 0.0, 0.0),
        vec4f(-beta.y, 0.0, 1.0, 0.0),
        vec4f(-beta.z, 0.0, 0.0, 1.0),
    );
    let n = vec4f(1.0, beta);
    let spatial = mat4x4f(vec4f(0.0), vec4f(0.0, 1.0, 0.0, 0.0), vec4f(0.0, 0.0, 1.0, 0.0), vec4f(0.0, 0.0, 0.0, 1.0));
    return Metric(g, spatial - outer4(n, n) * (1.0 / a2));
}

// Closed form, as in flat_slice.rs: with J k⃗ = (k⃗·∇)β,
// B_t = 2α kᵗ (k⃗·∇α) − 2kᵗ β·(J k⃗) + k⃗·(J k⃗),
// B⃗ = (kᵗ)² (−α∇α + Jᵀβ) − kᵗ Jᵀk⃗ + kᵗ J k⃗,
// W = (B_t + β·B⃗)/α², aᵗ = −W, a⃗ = B⃗ − β W.
fn bubble_accel(x: vec4f, k: vec4f) -> vec4f {
    let kt = k.x;
    let kv = k.yzw;
    // Fast rank-1 path for a single warp bubble (avoids building a 3×3 Jacobian).
    if (scene.entity_count == 1u) {
        let e = scene.entities[0];
        let d = x.yzw - e.p0.xyz;
        if (dot(d, d) >= e.p2.w * e.p2.w) {
            return vec4f(0.0);
        }
        let shaped = bubble_shaped(e, d);
        let p = bubble_profile(e, shaped.r);
        if (p.x == 0.0) {
            return vec4f(0.0);
        }
        let alpha = 1.0 - e.p2.x * p.x;
        let grad_f = p.y * shaped.grad;
        let grad_alpha = -e.p2.x * grad_f;
        let flow = e.p1.xyz;
        if (all(flow == vec3f(0.0))) {
            let w = 2.0 * kt * dot(kv, grad_alpha) / alpha;
            return vec4f(-w, -kt * kt * alpha * grad_alpha);
        }
        let beta = flow * p.x;
        let jk = flow * dot(grad_f, kv);
        let jtb = grad_f * dot(flow, beta);
        let jtk = grad_f * dot(flow, kv);
        let b_t = 2.0 * alpha * kt * dot(kv, grad_alpha) - 2.0 * kt * dot(beta, jk) + dot(kv, jk);
        let b_s = kt * kt * (-alpha * grad_alpha + jtb) - kt * jtk + kt * jk;
        let w = (b_t + dot(beta, b_s)) / (alpha * alpha);
        return vec4f(-w, b_s - beta * w);
    }
    let b = bubble_fields(x);
    let jk = b.jac * kv;
    let b_t = 2.0 * b.alpha * kt * dot(kv, b.grad_alpha) - 2.0 * kt * dot(b.beta, jk) + dot(kv, jk);
    let b_s = kt * kt * (-b.alpha * b.grad_alpha + b.beta * b.jac) - kt * (kv * b.jac) + kt * jk;
    let w = (b_t + dot(b.beta, b_s)) / (b.alpha * b.alpha);
    return vec4f(-w, b_s - b.beta * w);
}

// The first time t ≥ 0 at which the line d⃗ + m⃗ t meets the sphere of
// radius rho about the origin, starting inside it or outside; NO_STEP_CAP
// when it never does (flat_slice.rs `time_to_sphere`). A start on the
// sphere, or one rounding puts on the other side, meets it at once.
fn time_to_sphere(d: vec3f, m: vec3f, rho: f32, inside: bool) -> f32 {
    let a = dot(m, m);
    let b = 2.0 * dot(d, m);
    let r2 = dot(d, d);
    let rho2 = rho * rho;
    let c = r2 - rho2;
    if (!(a > 0.0) || (!inside && b >= 0.0)) {
        return NO_STEP_CAP;
    }
    if ((inside && c >= 0.0) || (!inside && c <= 0.0)) {
        return 0.0;
    }
    if (!inside && r2 > 1.0e4 * rho2) {
        // Closest-approach form avoids f32 cancellation in |d|^2 - rho^2 at large |d|.
        // Widen rho by 4e-6 * |d| so f32 rounding of t_ca cannot miss a distant bubble;
        // the ray steps conservatively to the widened sphere and re-tests closer.
        let t_ca = -0.5 * b / a;
        let p = d + t_ca * m;
        let rho_eff = rho + 4.0e-6 * sqrt(r2);
        let h2 = rho_eff * rho_eff - dot(p, p);
        if (h2 < 0.0) {
            return NO_STEP_CAP;
        }
        return max(0.0, t_ca - sqrt(h2 / a));
    }
    let disc = b * b - 4.0 * a * c;
    if (disc < 0.0) {
        return NO_STEP_CAP;
    }
    let root = sqrt(disc);
    // Each root in the form that does not cancel.
    if (!inside) {
        return 2.0 * c / (root - b);
    }
    if (b <= 0.0) {
        return (root - b) / (2.0 * a);
    }
    return -2.0 * c / (b + root);
}

// Adaptive integrator step cap for warp bubbles: keeps the exact support-
// sphere and gap-to-shell caps of bubble_step_cap, but allows DOPRI5's own
// 5th-order error controller to step up to 1.0/σ across the wall shell
// (instead of hard-clamping at 0.25/σ) while never skipping the wall.
const INTEGRATOR_WALL_CHORD: f32 = 2.5;
const INTEGRATOR_TAIL_CHORD: f32 = 0.5;

fn bubble_integrator_step_cap(e: EntityParams, x: vec4f, motion: vec3f) -> f32 {
    let d = x.yzw - e.p0.xyz;
    let r = length(d);
    let speed = length(motion);
    if (!(speed > 0.0)) {
        return NO_STEP_CAP;
    }
    if (e.p3.w == 0.0) {
        let inv_s = 1.0 / (e.p1.w * speed);
        let tail_time = INTEGRATOR_TAIL_CHORD * inv_s;
        if (r >= e.p2.w) {
            let t = time_to_sphere(d, motion, e.p2.w, false);
            return select(max(t, tail_time), NO_STEP_CAP, t >= NO_STEP_CAP);
        }
        let radius = e.p0.w;
        let w = WALL_SHELL / e.p1.w;
        let outer = radius + w;
        if (r >= outer) {
            let t = time_to_sphere(d, motion, outer, false);
            return max(min(t, (r - outer) / speed), tail_time);
        }
        let inner = radius - w;
        if (r <= inner) {
            let t = time_to_sphere(d, motion, inner, true);
            return max(min(t, (inner - r) / speed), tail_time);
        }
        return INTEGRATOR_WALL_CHORD * inv_s;
    }
    let steep = bubble_steepness(e);
    let tail_time = INTEGRATOR_TAIL_CHORD / (e.p1.w * steep) / speed;
    let wall_time = INTEGRATOR_WALL_CHORD / (e.p1.w * steep) / speed;
    if (r >= e.p2.w) {
        let t = time_to_sphere(d, motion, e.p2.w, false);
        if (t >= NO_STEP_CAP) {
            return NO_STEP_CAP;
        }
        return max(t, tail_time);
    }
    let radius = e.p0.w;
    let w = WALL_SHELL / e.p1.w;
    let inner = (radius - w) / steep;
    let outer = radius + w;
    let rs = bubble_shaped(e, d).r;
    let most = bubble_gradient_bound(e);
    var t = NO_STEP_CAP;
    var gap: f32;
    if (rs >= radius + w) {
        if (r >= outer) {
            t = time_to_sphere(d, motion, outer, false);
        }
        gap = max(r - outer, (rs - outer) / most);
    } else if (rs <= radius - w) {
        if (r <= inner) {
            t = time_to_sphere(d, motion, inner, true);
        }
        gap = max(inner - r, (radius - w - rs) / most);
    } else {
        return wall_time;
    }
    return max(min(t, gap / speed), tail_time);
}

fn metric_integrator_step_cap(x: vec4f, motion: vec3f) -> f32 {
    if (!has_bubbles()) {
        return -1.0;
    }
    var cap = NO_STEP_CAP;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind == ENTITY_WARP_BUBBLE) {
            cap = min(cap, bubble_integrator_step_cap(e, x, motion));
        }
    }
    return cap;
}

// One bubble's cap (flat_slice.rs `Lobe::step_cap`): outside its support
// sphere at most to it; in its wall shell |r_s − R| < WALL_SHELL/σ at most
// a WALL_CHORD/σ chord;
// elsewhere inside at most to the shell and no farther than the gap to it,
// and never less than the chord's time. A ray at rest is not limited: the
// trap rule ends it.
fn bubble_step_cap(e: EntityParams, x: vec4f, motion: vec3f) -> f32 {
    let d = x.yzw - e.p0.xyz;
    let r = length(d);
    let speed = length(motion);
    if (!(speed > 0.0)) {
        return NO_STEP_CAP;
    }
    if (e.p3.w == 0.0) {
        let chord_time = WALL_CHORD / (e.p1.w * speed);
        if (r >= e.p2.w) {
            let t = time_to_sphere(d, motion, e.p2.w, false);
            return select(max(t, chord_time), NO_STEP_CAP, t >= NO_STEP_CAP);
        }
        let radius = e.p0.w;
        let w = WALL_SHELL / e.p1.w;
        let outer = radius + w;
        if (r >= outer) {
            let t = time_to_sphere(d, motion, outer, false);
            return max(min(t, (r - outer) / speed), chord_time);
        }
        let inner = radius - w;
        if (r <= inner) {
            let t = time_to_sphere(d, motion, inner, true);
            return max(min(t, (inner - r) / speed), chord_time);
        }
        return chord_time;
    }
    // A heart's wall is up to its steepness times as steep, and its wall
    // shell |r_s − R| < w lies between the inner sphere shrunk by that
    // factor and the outer one (flat_slice.rs `Lobe::shell_spheres`).
    let steep = bubble_steepness(e);
    let chord_time = WALL_CHORD / (e.p1.w * steep) / speed;
    if (r >= e.p2.w) {
        // Spacetime is flat out here, and the line exact.
        let t = time_to_sphere(d, motion, e.p2.w, false);
        if (t >= NO_STEP_CAP) {
            return NO_STEP_CAP;
        }
        return max(t, chord_time);
    }
    let radius = e.p0.w;
    let w = WALL_SHELL / e.p1.w;
    let inner = (radius - w) / steep;
    let outer = radius + w;
    let rs = bubble_shaped(e, d).r;
    // Beside the shell the profile's tail still bends a ray that never
    // meets the shell on its line: no step is longer than the gap to the
    // shell, at least |r − sphere| and the shell's distance in r_s over the
    // largest |∇r_s|.
    let most = bubble_gradient_bound(e);
    var t = NO_STEP_CAP;
    var gap: f32;
    if (rs >= radius + w) {
        if (r >= outer) {
            t = time_to_sphere(d, motion, outer, false);
        }
        gap = max(r - outer, (rs - outer) / most);
    } else if (rs <= radius - w) {
        if (r <= inner) {
            t = time_to_sphere(d, motion, inner, true);
        }
        gap = max(inner - r, (radius - w - rs) / most);
    } else {
        return chord_time;
    }
    return max(min(t, gap / speed), chord_time);
}
