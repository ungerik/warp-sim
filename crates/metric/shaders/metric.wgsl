// warp-sim metric module, milestone 1: Minkowski or Schwarzschild in
// Cartesian Kerr-Schild coordinates, f32. A hand-written mirror of
// crates/metric/src/schwarzschild.rs. Its interface and buffer layout are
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

// One metric source. Schwarzschild: p0.x = mass (position fixed at the
// origin in milestone 1).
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
