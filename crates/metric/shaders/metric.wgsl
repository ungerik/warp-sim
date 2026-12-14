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

// Cancellation- and overflow-free Kerr-Schild radius r solving
// r^4 - (x^2 + y^2 + z^2 - a^2) r^2 - a^2 z^2 = 0.
fn kerr_radius(x: vec4f, a: f32) -> f32 {
    let rho2 = dot(x.yzw, x.yzw);
    let a2 = a * a;
    let u = rho2 - a2;
    let z = x.w;
    let two_az = 2.0f * abs(a * z);
    let scale = max(abs(u), two_az);
    let inv_scale = 1.0f / select(1.0f, scale, scale > 0.0f);
    let u_s = u * inv_scale;
    let az_s = two_az * inv_scale;
    let s = scale * sqrt(u_s * u_s + az_s * az_s);
    var r2: f32;
    if (u >= 0.0f) {
        r2 = 0.5f * (u + s);
    } else {
        let den = s - u;
        r2 = select(0.0f, (2.0f * a2 * z * z) / den, den > 0.0f);
    }
    return sqrt(max(r2, 0.0f));
}

fn metric_at(x: vec4f) -> Metric {
    if (has_bubbles()) {
        return bubble_metric_at(x);
    }
    if (has_kerr()) {
        return kerr_metric_at(x);
    }
    if (has_black_hole()) {
        return schwarzschild_metric_at(x);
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
    return false;
}

// Largest |Δt| from x moving along motion = dx⃗/d|t| across exact flat space
// (Minkowski, or outside every warp bubble's support sphere before entering
// one): NO_STEP_CAP when the line never meets a support sphere, or -1.0 when
// spacetime at x is curved.
fn metric_flat_step(x: vec4f, motion: vec3f) -> f32 {
    if (has_black_hole() || has_kerr()) {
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

fn metric_integrator_step_cap(x: vec4f, motion: vec3f) -> f32 {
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

fn metric_trapped_at_horizon(x: vec4f, k: vec4f, energy: f32) -> bool {
    if (!has_bubbles()) {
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
