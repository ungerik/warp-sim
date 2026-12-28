// Provider dispatch, validity, horizon, step-cap, and trap-rule helpers
// concatenated after the compiler-emitted metric kernels in `build.rs`.
//
// The metric tensor, inverse, and geodesic acceleration for Schwarzschild,
// Kerr, and N-entity FlatSlice warp bubbles are emitted by `metric-compiler`.
// This file provides the navigation/termination contract (`metric_at`,
// `geodesic_accel`, `metric_valid`, `metric_in_domain`,
// `metric_inside_horizon`, `metric_flat_step`, `metric_step_cap`,
// `metric_integrator_step_cap`, `metric_trap_budget`,
// `metric_in_trap_region`, `metric_trapped_at_horizon`).

// metric::flat_slice::PROFILE_CUTOFF, 2⁻²⁴.
const PROFILE_CUTOFF: f32 = 0x1p-24f;
// metric::flat_slice::{WALL_SHELL, WALL_CHORD, TRAP_CROSSINGS,
// TRAP_BLUESHIFT}: the wall shell |r − R| < WALL_SHELL/σ, where a step's
// chord is at most WALL_CHORD/σ, and the trap rule's two parts.
const WALL_SHELL: f32 = 4.0;
const WALL_CHORD: f32 = 0.25;
const TRAP_CROSSINGS: f32 = 50.0;
const TRAP_BLUESHIFT: f32 = 1e3;

// Adaptive integrator step caps for warp bubbles (flat_slice.rs & performance.md).
const INTEGRATOR_WALL_CHORD: f32 = 2.5;
const INTEGRATOR_TAIL_CHORD: f32 = 0.5;

fn has_black_hole() -> bool {
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_SCHWARZSCHILD;
}

fn has_kerr() -> bool {
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_KERR;
}

fn has_bubbles() -> bool {
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_WARP_BUBBLE;
}

fn has_bg_shift() -> bool {
    return any(scene.bg_shift.xyz != vec3f(0.0));
}

// Unit exit direction on the distant stars' celestial sphere: in a comoving
// frame with asymptotic shift β_∞, k_ext = k⃗ − β_∞ kᵗ.
fn metric_exit_direction(k: vec4f) -> vec3f {
    if (has_bg_shift()) {
        return normalize(k.yzw - scene.bg_shift.xyz * k.x);
    }
    return normalize(k.yzw);
}

// Frequency shift g = ω_obs / ω_emit = 1 / (−kᵗ) for a distant star at rest
// in the external universe (4-velocity (1, β_∞) in comoving ADM coordinates,
// with ω_obs = g(k, u_cam) = 1).
fn metric_frequency_shift(k: vec4f) -> f32 {
    return 1.0 / max(-k.x, 1e-30);
}

// kerr_radius comes from metric_compiler::WGSL_PROVIDER_HEADER.

fn metric_at(x: vec4f) -> Metric {
    if (has_bubbles() || has_bg_shift()) {
        return bubble_metric_at(x);
    }
    if (has_kerr()) {
        return kerr_metric_at(x);
    }
    if (has_black_hole()) {
        return schwarzschild_metric_at(x);
    }
    if (has_charged_holes()) {
        return charged_metric_at(x);
    }
    return Metric(ETA, ETA);
}

fn geodesic_accel(x: vec4f, k: vec4f) -> vec4f {
    if (has_bubbles()) {
        return bubble_geodesic_accel(x, k);
    }
    if (has_kerr()) {
        return kerr_geodesic_accel(x, k);
    }
    if (has_black_hole()) {
        return schwarzschild_geodesic_accel(x, k);
    }
    if (has_charged_holes()) {
        return charged_geodesic_accel(x, k);
    }
    return vec4f(0.0f);
}

fn metric_valid(x: vec4f) -> bool {
    // Finite by bit pattern (exponent not all ones): wgpu compiles Metal
    // shaders with fast math, under which NaN need not fail a comparison.
    let exponent = bitcast<vec4u>(x) & vec4u(0x7f800000u);
    let finite = all(exponent != vec4u(0x7f800000u));
    if (has_bubbles()) {
        return finite && bubble_alpha_beta(x).x > 0.0f;
    }
    if (has_kerr()) {
        let a = scene.entities[0].p0.y;
        return finite && kerr_radius(x, a) > 0.0f;
    }
    if (has_black_hole()) {
        return finite && length(x.yzw) > 0.0f;
    }
    if (has_charged_holes()) {
        return finite && charged_valid(x);
    }
    return finite;
}

fn metric_in_domain(x: vec4f) -> bool {
    return true;
}

fn metric_inside_horizon(x: vec4f) -> bool {
    if (has_black_hole()) {
        let r_h = 2.0f * scene.entities[0].p0.x;
        return length(x.yzw) < r_h * (1.0f - scene.capture_delta);
    }
    if (has_kerr()) {
        let m = scene.entities[0].p0.x;
        let a = scene.entities[0].p0.y;
        let r_h = m + sqrt(max(m * m - a * a, 0.0f));
        return kerr_radius(x, a) < r_h * (1.0f - scene.capture_delta);
    }
    if (has_charged_holes()) {
        return charged_inside_horizon(x);
    }
    return false;
}

// Largest |Δt| from x moving along motion = dx⃗/d|t| across exact flat space
// (Minkowski, or outside every warp bubble's support sphere before entering
// one): NO_STEP_CAP when the line never meets a support sphere, or -1.0 when
// spacetime at x is curved.
fn metric_flat_step(x: vec4f, motion: vec3f) -> f32 {
    if (has_black_hole() || has_kerr() || has_charged_holes()) {
        return -1.0f;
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
        // A bubble with zero shift and unit clock rate is identically flat Minkowski space.
        if (e.p2.x == 0.0 && all(e.p1.xyz == vec3f(0.0))) {
            continue;
        }
        let d = x.yzw - e.p0.xyz;
        let sup = e.p2.w;
        if (dot(d, d) < sup * sup) {
            return -1.0f;
        }
        let t = time_to_sphere(d, motion, sup, false);
        if (t < NO_STEP_CAP) {
            let chord = WALL_CHORD / (e.p1.w * bubble_steepness(e));
            if (t <= chord) {
                return -1.0f;
            }
            cap = min(cap, t - chord * 0.5f);
        }
    }
    return cap;
}

// The bubbles' caps (flat_slice.rs `step_cap`); black holes and empty
// space keep the integrator's cap around the origin.
fn metric_step_cap(x: vec4f, motion: vec3f) -> f32 {
    if (has_charged_holes()) {
        return charged_step_cap(x, motion);
    }
    if (!has_bubbles()) {
        return -1.0f;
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

// Positive coordinate-speed margin α_min − |β|_max on strictly subluminal
// boosted slices (flat_slice.rs `subluminal_margin`); 0.0 otherwise.
fn metric_subluminal_margin() -> f32 {
    if (!has_bubbles() || !has_bg_shift()) {
        return 0.0;
    }
    var lo = scene.bg_shift.xyz;
    var hi = scene.bg_shift.xyz;
    var min_alpha = 1.0;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind == ENTITY_WARP_BUBBLE) {
            let flow = e.p1.xyz;
            lo += min(flow, vec3f(0.0));
            hi += max(flow, vec3f(0.0));
            min_alpha -= max(e.p2.x, 0.0);
        }
    }
    let worst = max(abs(lo), abs(hi));
    let max_beta = length(worst);
    if (min_alpha > 0.0 && max_beta < min_alpha) {
        return min_alpha - max_beta;
    }
    return 0.0;
}

fn metric_integrator_step_cap(x: vec4f, motion: vec3f) -> f32 {
    if (has_charged_holes()) {
        return charged_step_cap(x, motion);
    }
    if (!has_bubbles()) {
        return -1.0f;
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

fn metric_trap_budget() -> f32 {
    if (!has_bubbles()) {
        return 0.0f;
    }
    var widest = 0.0f;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind == ENTITY_WARP_BUBBLE) {
            widest = max(widest, 2.0f * (e.p0.w + WALL_SHELL / e.p1.w));
        }
    }
    let base = TRAP_CROSSINGS * widest;
    let margin = metric_subluminal_margin();
    if (margin > 0.0) {
        return base / max(margin, 1e-6);
    }
    return base;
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

fn metric_trapped_at_horizon(x: vec4f, k: vec4f, energy: f32) -> bool {
    if (!has_bubbles() || metric_subluminal_margin() > 0.0) {
        return false;
    }
    return bubble_alpha_beta(x).x * abs(k.x) > TRAP_BLUESHIFT * abs(energy);
}

// Shaped radius r_s only (for step caps).
fn bubble_shaped_r(e: EntityParams, d: vec3f) -> f32 {
    let r = length(d);
    let k = e.p3.w;
    if (k == 0.0f || r == 0.0f) {
        return r;
    }
    let z = dot(e.p3.xyz, d);
    return (1.0f + k) * r * r / (r - k * z);
}

// f(r) and f′(r)/r of one bubble's profile (flat_slice.rs `profile`), used by
// the Hamiltonian regularized arc-length bubble path (`bubble_ham_rhs`).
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

// |∇r_s| of a bubble's shape on its axis, (1 + k)/(1 − k): 1 for a sphere.
fn bubble_steepness(e: EntityParams) -> f32 {
    return (1.0f + e.p3.w) / (1.0f - e.p3.w);
}

// The largest |∇r_s| of a bubble's shape: 1 for a sphere, 4.06 for the heart.
fn bubble_gradient_bound(e: EntityParams) -> f32 {
    let k = e.p3.w;
    let u = max(1.0f - k, 2.0f * (1.0f - k * k) / 3.0f);
    return (1.0f + k) * sqrt(max(2.0f * u + k * k - 1.0f, 0.0f)) / (u * u);
}
fn bubble_integrator_step_cap(e: EntityParams, x: vec4f, motion: vec3f) -> f32 {
    let d = x.yzw - e.p0.xyz;
    let r = length(d);
    let speed = length(motion);
    if (!(speed > 0.0f)) {
        return NO_STEP_CAP;
    }
    if (e.p3.w == 0.0f) {
        let inv_s = 1.0f / (e.p1.w * speed);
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
    let rs = bubble_shaped_r(e, d);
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

fn bubble_step_cap(e: EntityParams, x: vec4f, motion: vec3f) -> f32 {
    let d = x.yzw - e.p0.xyz;
    let r = length(d);
    let speed = length(motion);
    if (!(speed > 0.0f)) {
        return NO_STEP_CAP;
    }
    if (e.p3.w == 0.0f) {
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
    let steep = bubble_steepness(e);
    let chord_time = WALL_CHORD / (e.p1.w * steep) / speed;
    if (r >= e.p2.w) {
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
    let rs = bubble_shaped_r(e, d);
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

// ---- Hamiltonian regularized arc-length RHS for static ADM flat-slice warp bubbles ----
//
// In a static flat slice ds² = −α² dt² + Σ(dxⁱ − βⁱ dt)², the covariant spatial
// wave-normal n = p⃗/|p⃗| (unit vector) evolves by the exact Hamilton equations
//   dx⃗/d(−t) = u = α n − β,   dn/d(−t) = (I − n nᵀ)(−∇α + Jᵀ n),
// with Killing energy E₀ = |p⃗|(α − β·n) and null constraint g(k, k) = 0 exact
// by construction. Parameterising by regularised spatial arc length
//   ds = √(|u|² + HAM_EPS2) d(−t)
// keeps |dx⃗/ds| ≤ 1 across superluminal warp walls (removing the 1/kᵗ stiffness
// of coordinate-time integration at high v) while staying C^∞ smooth at horizon
// stagnation points where u → 0.
const HAM_EPS2: f32 = 0.04;

struct HamRHS {
    // d(τ, x, y, z)/ds, with dτ/ds = −1/√(|u|² + HAM_EPS2).
    dx: vec4f,
    // dn/ds, tangent to the unit sphere |n| = 1.
    dn: vec3f,
    // Metric state at (x, n) for zero-overhead validity, horizon, and trap checks.
    alpha: f32,
    denom: f32,
    in_bubble: bool,
}

fn bubble_ham_rhs(x: vec4f, n: vec3f) -> HamRHS {
    var alpha = 1.0;
    var beta = scene.bg_shift.xyz;
    var force = vec3f(0.0);
    var in_bubble = false;
    if (scene.entity_count == 1u) {
        let e = scene.entities[0];
        let d = x.yzw - e.p0.xyz;
        let r2 = dot(d, d);
        if (r2 < e.p2.w * e.p2.w) {
            in_bubble = true;
            if (e.p3.w == 0.0) {
                let r = sqrt(r2);
                let p = bubble_profile(e, r);
                if (p.x != 0.0) {
                    alpha = 1.0 - e.p2.x * p.x;
                    beta += e.p1.xyz * p.x;
                    force = ((e.p2.x + dot(e.p1.xyz, n)) * p.y) * d;
                }
            } else {
                let shaped = bubble_shaped(e, d);
                let p = bubble_profile(e, shaped.r);
                if (p.x != 0.0) {
                    alpha = 1.0 - e.p2.x * p.x;
                    beta += e.p1.xyz * p.x;
                    force = ((e.p2.x + dot(e.p1.xyz, n)) * p.y) * shaped.grad;
                }
            }
        }
    } else {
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
            in_bubble = true;
            let shaped = bubble_shaped(e, d);
            let p = bubble_profile(e, shaped.r);
            if (p.x == 0.0) {
                continue;
            }
            alpha -= e.p2.x * p.x;
            beta += e.p1.xyz * p.x;
            force += ((e.p2.x + dot(e.p1.xyz, n)) * p.y) * shaped.grad;
        }
    }
    let u = alpha * n - beta;
    let inv_spd = inverseSqrt(dot(u, u) + HAM_EPS2);
    let dn = (force - dot(force, n) * n) * inv_spd;
    let denom = alpha - dot(beta, n);
    return HamRHS(vec4f(-inv_spd, u * inv_spd), dn, alpha, denom, in_bubble);
}

// Step cap in regularised spatial arc length s (where |dx⃗/ds| ≤ 1): mirrors
// bubble_integrator_step_cap without dividing by the coordinate speed |u|.
fn bubble_arc_step_cap(x: vec4f, dx: vec3f) -> f32 {
    var cap = NO_STEP_CAP;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (e.kind != ENTITY_WARP_BUBBLE) {
            continue;
        }
        if (e.p2.x == 0.0 && all(e.p1.xyz == vec3f(0.0))) {
            continue;
        }
        let d = x.yzw - e.p0.xyz;
        let r = length(d);
        if (e.p3.w == 0.0) {
            let inv_s = 1.0 / e.p1.w;
            let tail_s = INTEGRATOR_TAIL_CHORD * inv_s;
            if (r >= e.p2.w) {
                let t = time_to_sphere(d, dx, e.p2.w, false);
                cap = min(cap, select(max(t, tail_s), NO_STEP_CAP, t >= NO_STEP_CAP));
            } else {
                let radius = e.p0.w;
                let w = WALL_SHELL * inv_s;
                let outer = radius + w;
                let inner = radius - w;
                if (r >= outer) {
                    let t = time_to_sphere(d, dx, outer, false);
                    cap = min(cap, max(min(t, r - outer), tail_s));
                } else if (r <= inner) {
                    let t = time_to_sphere(d, dx, inner, true);
                    cap = min(cap, max(min(t, inner - r), tail_s));
                } else {
                    cap = min(cap, INTEGRATOR_WALL_CHORD * inv_s);
                }
            }
        } else {
            let steep = bubble_steepness(e);
            let inv_s = 1.0 / (e.p1.w * steep);
            let tail_s = INTEGRATOR_TAIL_CHORD * inv_s;
            if (r >= e.p2.w) {
                let t = time_to_sphere(d, dx, e.p2.w, false);
                cap = min(cap, select(max(t, tail_s), NO_STEP_CAP, t >= NO_STEP_CAP));
            } else {
                let radius = e.p0.w;
                let w = WALL_SHELL / e.p1.w;
                let inner = (radius - w) / steep;
                let outer = radius + w;
                let rs = bubble_shaped(e, d).r;
                let most = bubble_gradient_bound(e);
                if (rs >= outer) {
                    var t = NO_STEP_CAP;
                    if (r >= outer) {
                        t = time_to_sphere(d, dx, outer, false);
                    }
                    cap = min(cap, max(min(t, max(r - outer, (rs - outer) / most)), tail_s));
                } else if (rs <= radius - w) {
                    var t = NO_STEP_CAP;
                    if (r <= inner) {
                        t = time_to_sphere(d, dx, inner, true);
                    }
                    cap = min(cap, max(min(t, max(inner - r, (radius - w - rs) / most)), tail_s));
                } else {
                    cap = min(cap, INTEGRATOR_WALL_CHORD * inv_s);
                }
            }
        }
    }
    return cap;
}
