// Provider dispatch, validity, horizon, step-cap, and trap-rule helpers
// concatenated after the compiler-emitted metric kernels in `build.rs`.
//
// The metric tensor, inverse, and geodesic acceleration for Schwarzschild,
// Kerr, and N-entity FlatSlice warp bubbles are emitted by `metric-compiler`.
// This file provides the navigation/termination contract (`metric_at`,
// `geodesic_accel`, `metric_valid`, `metric_in_domain`,
// `metric_inside_horizon`, `metric_flat_step`, `metric_step_cap`,
// `metric_integrator_step_cap`, `metric_trap_budget`,
// `metric_in_trap_region`, `metric_trapped_at_horizon`,
// `metric_starts_far`, `metric_leaves_sheet`, `metric_change_sheet`,
// `metric_leaves_region`, `metric_change_region`, `metric_off_the_circle`), and
// the wormhole's metric, written by hand.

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

// Whether this module serves a wormhole scene (Showcase Demo 5), and then no
// other metric: metric::wgsl::wormhole_metric_wgsl sets it to true. A
// constant, so that the compiler drops the wormhole's code from every other
// scene's pipelines and theirs from the wormhole's.
const WORMHOLE: bool = false;

// Whether that wormhole is the black bounce (metric::black_bounce):
// metric::wgsl::black_bounce_metric_wgsl sets it to true. A constant for the
// same reason.
const BOUNCE: bool = false;

// Whether a Kerr black hole waits on the wormhole's far side (the scene's
// destination `black_hole`): metric::wgsl::wormhole_to_hole_metric_wgsl sets
// it to true. Then entity 0 is the hole and entity 1 the wormhole, and the
// far side has two regions, the ball around the wormhole's mouth, where only
// the wormhole curves space, and all the rest, where only the hole does:
//
//   near side ──► wormhole ──► its far ball │ handed over │ Kerr ──► far sky
//                                           └─ |x| = p1.z ┘
//
// Both are flat there but for a few per cent, and a ray is handed over with
// its place and its direction as an observer at rest sees them
// (metric_change_region). Neither metric knows of the other: the hole's
// pull inside the ball and the wormhole's bending outside are left out.
const FAR_HOLE: bool = false;
const WORMHOLE_SLOT: u32 = 0u;

// Whether the ray this invocation traces is in the hole's region, where x is
// counted from the hole's centre.
var<private> at_hole: bool = false;

// Whether the wormhole's metric holds where the ray is.
fn in_wormhole() -> bool {
    return WORMHOLE && !(FAR_HOLE && at_hole);
}

fn has_black_hole() -> bool {
    if (WORMHOLE) {
        return false;
    }
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_SCHWARZSCHILD;
}

fn has_kerr() -> bool {
    if (in_wormhole()) {
        return false;
    }
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_KERR;
}

fn has_bubbles() -> bool {
    if (WORMHOLE) {
        return false;
    }
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_WARP_BUBBLE;
}

fn has_bg_shift() -> bool {
    if (WORMHOLE) {
        return false;
    }
    return any(scene.bg_shift.xyz != vec3f(0.0));
}

// The wormhole of metric::wormhole (Showcase Demo 5), its entity's p0 =
// (throat radius ρ, half length a of the tunnel, opening length M, shape: 0
// Ellis, 1 the film's, 2 the black bounce of mass M), p1 = (1 when the camera
// is on the far side, the destination's code, and with a hole there the far
// ball's radius |x| and its circumference radius) and p2.xyz the place of the
// destination's body, seen from the mouth's centre.
//
// The circumference radius r and dr/dl at the distance l from the throat.
fn wormhole_profile(l: f32) -> vec2f {
    let p = scene.entities[WORMHOLE_SLOT].p0;
    if (BOUNCE || p.w == 0.0) {
        let r = length(vec2f(p.x, l));
        return vec2f(r, l / r);
    }
    let beyond = abs(l) - p.y;
    if (beyond <= 0.0) {
        return vec2f(p.x, 0.0);
    }
    let x = beyond * 0.63661977 / p.z;
    let angle = atan(x);
    return vec2f(
        p.x + p.z * (x * angle - 0.5 * log(1.0 + x * x)),
        0.63661977 * angle * sign(l),
    );
}

// g_ij = a δ_ij + (1 − a) n_i n_j with n⃗ = x⃗/R: a = (r/R)², its inverse for
// the inverse metric.
fn wormhole_block(n: vec3f, a: f32) -> mat4x4f {
    let b = (1.0 - a) * n;
    return mat4x4f(
        vec4f(-1.0, 0.0, 0.0, 0.0),
        vec4f(0.0, a + b.x * n.x, b.x * n.y, b.x * n.z),
        vec4f(0.0, b.y * n.x, a + b.y * n.y, b.y * n.z),
        vec4f(0.0, b.z * n.x, b.z * n.y, a + b.z * n.z),
    );
}

// ---- The black bounce (metric::black_bounce): Ellis's shape with the pull of
// a mass m, a black hole while the throat's radius is at most 2m ----

fn is_bounce() -> bool {
    return BOUNCE;
}

// Whether a lamp is falling in (SceneParams::with_beacon).
fn has_beacon() -> bool {
    return BOUNCE && scene.entities[1].kind == ENTITY_BEACON;
}

fn bounce_has_horizon() -> bool {
    let p = scene.entities[WORMHOLE_SLOT].p0;
    return p.x <= 2.0 * p.z;
}

// f = 1 − 2m/r at l, written without the difference of nearly equal numbers.
fn bounce_f(l: f32, r: f32) -> f32 {
    let p = scene.entities[WORMHOLE_SLOT].p0;
    let m2 = 2.0 * p.z;
    return (l * l + (p.x - m2) * (p.x + m2)) / (r * (r + m2));
}

// (f, P, Q) of g_tt = −f, g_tl = P, g_ll = Q: Kerr-Schild time with a horizon,
// the time of the clocks at rest without one.
fn bounce_potential(l: f32, r: f32) -> vec3f {
    let f = bounce_f(l, r);
    if (bounce_has_horizon()) {
        let h = 2.0 * scene.entities[WORMHOLE_SLOT].p0.z / r;
        return vec3f(f, scene.ks_sign * h, 1.0 + h);
    }
    return vec3f(f, 0.0, 1.0 / f);
}

// The metric with the block (tt, tl, ll) and the sphere's `a` = (r/R)², or
// its inverse with theirs.
fn bounce_block(n: vec3f, tt: f32, tl: f32, ll: f32, a: f32) -> mat4x4f {
    let b = (ll - a) * n;
    let t = tl * n;
    return mat4x4f(
        vec4f(tt, t),
        vec4f(t.x, a + b.x * n.x, b.x * n.y, b.x * n.z),
        vec4f(t.y, b.y * n.x, a + b.y * n.y, b.y * n.z),
        vec4f(t.z, b.z * n.x, b.z * n.y, a + b.z * n.z),
    );
}

// metric::BlackBounce::pull and the centrifugal terms.
fn bounce_geodesic_accel(x: vec4f, k: vec4f) -> vec4f {
    let radius = length(x.yzw);
    let e = scene.entities[WORMHOLE_SLOT].p0;
    let l = radius - e.x;
    let r = length(vec2f(e.x, l));
    let n = x.yzw / radius;
    let v = dot(n, k.yzw);
    let across = k.yzw - v * n;
    let spin2 = dot(across, across) / (radius * radius);
    let w = k.x;
    let p = bounce_potential(l, r);
    let h = 2.0 * e.z / r;
    let df = h * l / (r * r);
    var dp = 0.0;
    var dq = -df * p.z * p.z;
    if (bounce_has_horizon()) {
        dp = -scene.ks_sign * df;
        dq = -df;
    }
    let along_t = df * v * w - dp * v * v;
    let along_l = -0.5 * (df * w * w + dq * v * v);
    let time = p.y * (along_l + l * spin2) - p.z * along_t;
    let radial = p.x * along_l + p.y * along_t - (e.x + h * l) * spin2;
    let coriolis = e.x * (2.0 * e.x - radius) / (r * r);
    return vec4f(time, radial * n + 2.0 * v * coriolis / radius * across);
}

// The scene's one length the black bounce's rays never come back from below:
// their impact parameter, 3√3 m, or √(a³/(a − 2m)) once light circles at the
// throat; and the factor c of how they wind there, by c ln(1/δ) for an impact
// parameter off by the share δ (1 for Schwarzschild and Ellis; it grows
// without bound where the two rings meet, a = 3m, and is cut off there).
fn bounce_critical() -> vec2f {
    let p = scene.entities[WORMHOLE_SLOT].p0;
    let r = max(p.x, 3.0 * p.z);
    let ratio = min(p.x, 3.0 * p.z) / r;
    let slack = select(1.0 - ratio * ratio, 1.0 - ratio, p.x > 3.0 * p.z);
    return vec2f(r / sqrt(1.0 - 2.0 * p.z / r), inverseSqrt(max(slack, 0.02)));
}

fn wormhole_metric_at(x: vec4f) -> Metric {
    let radius = length(x.yzw);
    if (is_bounce()) {
        let l = radius - scene.entities[WORMHOLE_SLOT].p0.x;
        let r = wormhole_profile(l).x;
        let p = bounce_potential(l, r);
        let s = r / radius;
        let m = x.yzw / radius;
        return Metric(bounce_block(m, -p.x, p.y, p.z, s * s), bounce_block(m, -p.z, p.y, p.x, 1.0 / (s * s)));
    }
    let u = wormhole_profile(radius - scene.entities[WORMHOLE_SLOT].p0.x).x / radius;
    let n = x.yzw / radius;
    return Metric(wormhole_block(n, u * u), wormhole_block(n, 1.0 / (u * u)));
}

fn wormhole_geodesic_accel(x: vec4f, k: vec4f) -> vec4f {
    if (is_bounce()) {
        return bounce_geodesic_accel(x, k);
    }
    let radius = length(x.yzw);
    let throat = scene.entities[WORMHOLE_SLOT].p0.x;
    let p = wormhole_profile(radius - throat);
    // r r′ − R and 1 − R r′/r, for Ellis without their cancellation far out.
    var centrifugal = p.x * p.y - radius;
    var coriolis = 1.0 - radius * p.y / p.x;
    if (scene.entities[WORMHOLE_SLOT].p0.w == 0.0) {
        centrifugal = -throat;
        coriolis = throat * (2.0 * throat - radius) / (p.x * p.x);
    }
    let n = x.yzw / radius;
    let v = dot(n, k.yzw);
    let across = k.yzw - v * n;
    return vec4f(
        0.0,
        centrifugal * dot(across, across) / (radius * radius) * n + 2.0 * v * coriolis / radius * across,
    );
}

// metric::Wormhole::step_cap.
fn wormhole_step_cap(x: vec4f, motion: vec3f) -> f32 {
    let p = scene.entities[WORMHOLE_SLOT].p0;
    let radius = length(x.yzw);
    if (is_bounce()) {
        return 0.5 * radius;
    }
    let l = radius - p.x;
    let opening = min(p.z, p.x);
    let dive = max(l + 0.5 * p.x, 0.5 * opening);
    let radial_speed = abs(dot(x.yzw, motion)) / radius;
    let feature = 0.5 * (abs(abs(l) - p.y) + opening);
    return min(dive, feature / max(radial_speed, 0.1));
}

// Whether the rays start on the wormhole's far side, the camera's.
fn metric_starts_far() -> bool {
    return WORMHOLE && scene.entities[WORMHOLE_SLOT].p1.x > 0.0;
}

// A camera ray's momentum k at x, turned by a tiny angle so that it leaves the
// tunnel. In a tunnel of constant radius a ray that sets out exactly sideways
// circles for ever, and one that nearly does for a very long time. An angle of
// `least`, a quarter of a pixel, shows in no picture, but it takes the more
// steps the longer the tunnel and the finer the pixels are. So the angle is at
// least the one with which a ray crosses the whole tunnel in 12500 throat
// radii of its path, about 50 000 steps, half of what a ray may take
// (GpuSettings::max_steps): 0.03 degrees in a tunnel of 6 throat radii. The
// ray then ends on one of the two skies that meet at that circle. Not for
// certain where the mouth opens over less than about a tenth of a throat
// radius and the angle is below about 2e-4: there the integration's error at
// the tunnel's end can turn a ray back in, and some run out of steps.
fn metric_off_the_circle(x: vec4f, k: vec4f, least: f32) -> vec4f {
    let p = scene.entities[WORMHOLE_SLOT].p0;
    let radius = length(x.yzw);
    if (!in_wormhole() || is_bounce() || radius - p.x > p.y) {
        return k;
    }
    let n = x.yzw / radius;
    let out = dot(n, k.yzw);
    let wanted = max(least, 2.0 * p.y / (12500.0 * p.x)) * abs(k.x);
    if (abs(out) >= wanted) {
        return k;
    }
    // Unit speed: the radial part is out, of length |kᵗ| in all.
    return vec4f(k.x, k.yzw + (select(wanted, -wanted, out < 0.0) - out) * n);
}

// Whether a ray at x has passed the wormhole's throat and goes on in the
// other side's coordinates.
fn metric_leaves_sheet(x: vec4f) -> bool {
    return in_wormhole() && length(x.yzw) < scene.entities[WORMHOLE_SLOT].p0.x
        && !(is_bounce() && bounce_has_horizon());
}

struct Sheet {
    x: vec4f,
    k: vec4f,
}

// The position and momentum there (metric::Wormhole::change_sheet).
fn metric_change_sheet(x: vec4f, k: vec4f) -> Sheet {
    let radius = length(x.yzw);
    let scale = (2.0 * scene.entities[WORMHOLE_SLOT].p0.x - radius) / radius;
    let n = x.yzw / radius;
    let v = dot(n, k.yzw);
    let turned = (k.yzw - v * n) * scale - v * n;
    let mirror = vec3f(-1.0, 1.0, 1.0);
    return Sheet(vec4f(x.x, x.yzw * scale * mirror), vec4f(k.x, turned * mirror));
}

// Whether a ray at x with momentum k leaves its region of the far side for
// the other one: outward through the ball's edge, or inward.
fn metric_leaves_region(x: vec4f, k: vec4f, far: bool) -> bool {
    if (!FAR_HOLE || !far) {
        return false;
    }
    let e = scene.entities[WORMHOLE_SLOT];
    if (at_hole) {
        let p = x.yzw + e.p2.xyz;
        return length(p) <= e.p1.w && dot(p, k.yzw) < 0.0;
    }
    return length(x.yzw) >= e.p1.z && dot(x.yzw, k.yzw) > 0.0;
}

// x and k in the other region, which the ray is in from now on (at_hole).
//
// The place: a point keeps its direction from the mouth's centre and the
// circumference radius of its sphere, which is its distance in the hole's
// nearly flat coordinates. The momentum k = E (d − u): d, the direction the
// light comes from in the frame of the observer at rest u, is kept, and so is
// E, the frequency that observer measures: the shift of the disk's light is
// the one between the gas and the camera. (At rest in the wormhole's own
// space all clocks agree, so there E = |kᵗ|; the hole's pull inside the ball,
// left out, would change E by its potential there, 1/60 at the mouth.)
//
//   wormhole  d = k_∥ + k_⊥ r/R, the sphere being r/R as large as it looks
//   Kerr      the observer at rest sees space stretched by 1/√(1 − f) along
//             l⃗, g = η + f l l the Kerr-Schild form with l = (1, l⃗):
//             d⃗_KS = d + (√(1 − f) − 1)(d·l⃗) l⃗, dᵗ = f (d·l⃗)/√(1 − f)
//             (so far out that f rounds to 0 the space is flat: no 0/0)
fn metric_change_region(x: vec4f, k: vec4f) -> Sheet {
    let e = scene.entities[WORMHOLE_SLOT];
    if (at_hole) {
        let g = metric_at(x).g[0];
        let f = g.x + 1.0;
        let l = g.yzw / select(1.0, f, f > 0.0);
        let d = normalize(k.yzw + (1.0 / sqrt(1.0 - f) - 1.0) * dot(k.yzw, l) * l);
        let energy = abs(dot(g, k)) / sqrt(1.0 - f);
        at_hole = false;
        let p = x.yzw + e.p2.xyz;
        let r = length(p);
        let radius = e.p1.z + (r - e.p1.w) / wormhole_profile(e.p1.z - e.p0.x).y;
        let n = p / r;
        let v = dot(n, d);
        return Sheet(vec4f(x.x, radius * n), energy * vec4f(sign(k.x), v * n + (d - v * n) * radius / r));
    }
    let radius = length(x.yzw);
    let r = wormhole_profile(radius - e.p0.x).x;
    let n = x.yzw / radius;
    let v = dot(n, k.yzw);
    let d = normalize(v * n + (k.yzw - v * n) * r / radius);
    at_hole = true;
    let there = vec4f(x.x, r * n - e.p2.xyz);
    let g = metric_at(there).g[0];
    let f = g.x + 1.0;
    let l = g.yzw / select(1.0, f, f > 0.0);
    let root = sqrt(1.0 - f);
    let along = dot(d, l);
    let energy = abs(k.x);
    return Sheet(there, energy * vec4f((f * along + sign(k.x)) / root, d + (root - 1.0) * along * l));
}

// The longest step that does not run past the edge of the ray's region but
// for a hundredth of the throat's radius.
fn region_step_cap(x: vec4f, motion: vec3f) -> f32 {
    let e = scene.entities[WORMHOLE_SLOT];
    if (at_hole) {
        return time_to_sphere(x.yzw + e.p2.xyz, motion, e.p1.w, false) + 0.01 * e.p0.x;
    }
    if (length(x.yzw) >= e.p1.z) {
        // The near side goes on beyond a ball of that size.
        return NO_STEP_CAP;
    }
    return time_to_sphere(x.yzw, motion, e.p1.z, true) + 0.01 * e.p0.x;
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
    if (in_wormhole()) {
        return wormhole_metric_at(x);
    }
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
    if (in_wormhole()) {
        return wormhole_geodesic_accel(x, k);
    }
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
    if (has_black_hole() || WORMHOLE) {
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
    if (in_wormhole()) {
        // metric::Wormhole::inside_horizon.
        let p = scene.entities[WORMHOLE_SLOT].p0;
        return is_bounce() && bounce_has_horizon()
            && length(x.yzw) - p.x < sqrt((2.0 * p.z - p.x) * (2.0 * p.z + p.x)) * (1.0 - scene.capture_delta);
    }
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
    if (has_black_hole() || has_kerr() || has_charged_holes() || WORMHOLE) {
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
    if (FAR_HOLE) {
        let region = region_step_cap(x, motion);
        if (at_hole) {
            // The hole's own cap, geodesic::MAX_STEP_OVER_R = 1.
            return min(region, max(length(x.yzw), scene.entities[0].p0.x));
        }
        return min(region, wormhole_step_cap(x, motion));
    }
    if (WORMHOLE) {
        return wormhole_step_cap(x, motion);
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
    if (FAR_HOLE) {
        let region = region_step_cap(x, motion);
        if (at_hole) {
            // The hole's own cap, geodesic::MAX_STEP_OVER_R = 1.
            return min(region, max(length(x.yzw), scene.entities[0].p0.x));
        }
        return min(region, wormhole_step_cap(x, motion));
    }
    if (WORMHOLE) {
        return wormhole_step_cap(x, motion);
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
    if (BOUNCE) {
        // Light caged between the light rings (BlackBounce::is_caged).
        let p = scene.entities[WORMHOLE_SLOT].p0;
        let radius = length(x.yzw);
        let l = radius - p.x;
        if (bounce_has_horizon() || l * l >= (3.0 * p.z - p.x) * (3.0 * p.z + p.x)) {
            return false;
        }
        // A lamp may still come round: not before the ray is back at its drop.
        if (has_beacon() && x.x > scene.entities[1].p0.z) {
            return false;
        }
        let across = length(k.yzw - dot(x.yzw, k.yzw) / (radius * radius) * x.yzw);
        let turn = (p.x * p.x + l * l) * across / (radius * p.z);
        let a = p.x / p.z;
        let depth = (a - 3.0) * (a - 3.0) * (a + 6.0) / (a - 2.0);
        return turn * turn > (27.0 + min(27e-6, 0.5 * depth)) * energy * energy;
    }
    if (!has_bubbles() || metric_subluminal_margin() > 0.0) {
        return false;
    }
    if (has_bg_shift()) {
        return metric_in_trap_region(x)
            && bubble_alpha_beta(x).x * abs(k.x) > TRAP_BLUESHIFT * max(abs(energy), 1.0);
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
    // d(ln P)/ds = (force · n) / √(|u|² + HAM_EPS2), where P = α|kᵗ| = |p⃗|.
    // Regular everywhere, including across the superluminal Mach cone where
    // the Killing energy k_t = P(α − β·n) crosses zero.
    dln_p: f32,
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
    let fn_dot = dot(force, n);
    let dn = (force - fn_dot * n) * inv_spd;
    let dln_p = fn_dot * inv_spd;
    let denom = alpha - dot(beta, n);
    return HamRHS(vec4f(-inv_spd, u * inv_spd), dn, dln_p, alpha, denom, in_bubble);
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
