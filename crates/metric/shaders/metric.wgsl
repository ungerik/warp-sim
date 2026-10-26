// warp-sim metric module: Minkowski, Schwarzschild in Cartesian Kerr-Schild
// coordinates (milestone 1) or warp bubbles on a flat slice (Showcase Demo
// 6), f32. A hand-written mirror of crates/metric/src/schwarzschild.rs and
// crates/metric/src/flat_slice.rs. Its interface and buffer layout are
// checked on the CPU via naga (crates/metric/tests/wgsl_interface.rs); its
// numeric drift from the f64 Rust copy is bounded by the GPU probe harness
// (crates/render/tests/gpu.rs, relative 1e-5, local only) and the diff
// ladder (task T5).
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
//   @group(1) @binding(0) var<uniform> scene: SceneParams;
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
// support radius).
struct EntityParams {
    kind: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    p0: vec4f,
    p1: vec4f,
    p2: vec4f,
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
        return finite && bubble_fields(x).alpha > 0.0;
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

// Warp bubbles on a flat slice, as crates/metric/src/flat_slice.rs:
// ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)² with α = 1 − Σ (1 − α₀) f and
// β = Σ v f ê summed over the bubbles, f Alcubierre's top hat in its
// overflow-free form lowered and rescaled by PROFILE_CUTOFF, so it reaches
// zero at the support radius, and zero beyond.

// metric::flat_slice::PROFILE_CUTOFF, 2⁻²⁴.
const PROFILE_CUTOFF: f32 = 0x1p-24f;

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
    let e_minus = exp(-2.0 * s * (r + radius));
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

// α, ∇α, β and the shift's Jacobian J (column j = ∂_j β) at x.
struct BubbleFields {
    alpha: f32,
    grad_alpha: vec3f,
    beta: vec3f,
    jac: mat3x3f,
}

fn bubble_fields(x: vec4f) -> BubbleFields {
    var out = BubbleFields(1.0, vec3f(0.0), vec3f(0.0), mat3x3f(vec3f(0.0), vec3f(0.0), vec3f(0.0)));
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind != ENTITY_WARP_BUBBLE) {
            continue;
        }
        let d = x.yzw - e.p0.xyz;
        let p = bubble_profile(e, length(d));
        if (p.x == 0.0) {
            continue;
        }
        let grad_f = p.y * d;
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
    let b = bubble_fields(x);
    let a2 = b.alpha * b.alpha;
    let g = mat4x4f(
        vec4f(-a2 + dot(b.beta, b.beta), -b.beta),
        vec4f(-b.beta.x, 1.0, 0.0, 0.0),
        vec4f(-b.beta.y, 0.0, 1.0, 0.0),
        vec4f(-b.beta.z, 0.0, 0.0, 1.0),
    );
    let n = vec4f(1.0, b.beta);
    let spatial = mat4x4f(vec4f(0.0), vec4f(0.0, 1.0, 0.0, 0.0), vec4f(0.0, 0.0, 1.0, 0.0), vec4f(0.0, 0.0, 0.0, 1.0));
    return Metric(g, spatial - outer4(n, n) * (1.0 / a2));
}

// Closed form, as in flat_slice.rs: with J k⃗ = (k⃗·∇)β,
// B_t = 2α kᵗ (k⃗·∇α) − 2kᵗ β·(J k⃗) + k⃗·(J k⃗),
// B⃗ = (kᵗ)² (−α∇α + Jᵀβ) − kᵗ Jᵀk⃗ + kᵗ J k⃗,
// W = (B_t + β·B⃗)/α², aᵗ = −W, a⃗ = B⃗ − β W.
fn bubble_accel(x: vec4f, k: vec4f) -> vec4f {
    let b = bubble_fields(x);
    let kt = k.x;
    let kv = k.yzw;
    let jk = b.jac * kv;
    let b_t = 2.0 * b.alpha * kt * dot(kv, b.grad_alpha) - 2.0 * kt * dot(b.beta, jk) + dot(kv, jk);
    let b_s = kt * kt * (-b.alpha * b.grad_alpha + b.beta * b.jac) - kt * (kv * b.jac) + kt * jk;
    let w = (b_t + dot(b.beta, b_s)) / (b.alpha * b.alpha);
    return vec4f(-w, b_s - b.beta * w);
}
