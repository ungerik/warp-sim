// Several extremally charged black holes at rest: the Majumdar–Papapetrou
// spacetime (crates/metric/src/majumdar_papapetrou.rs, the f64 copy of every
// function here):
//
//   ds² = −U⁻² dt² + U² (dx² + dy² + dz²),   U = 1 + Σᵢ mᵢ / |x⃗ − x⃗ᵢ|
//
// Hand-written, not emitted by metric-compiler: the sum over a run-time
// number of centres is a loop. `build.rs` puts this file between the
// compiled kernels and the dispatch helpers of metric.wgsl.
//
// One entity per hole: p0 = (x, y, z, mass), p1.x = the radius of its
// capture sphere (CAPTURE_FRACTION · mᵢ / cᵢ, computed in f64). Masses and
// positions are uniforms, so holes move from frame to frame without a
// shader rebuild.
//
// Single precision near a centre: with the Killing energy E = −k_t the null
// condition gives |k⃗| = E everywhere and k^t = E U², so the momentum's
// spatial part stays of order 1 and its time part reaches about 10³ cᵢ² at the
// capture sphere (cᵢ = 1 + the other holes' potential there, kept near 10⁴ or
// less by the scene validator); ρᵢ = |x⃗ − x⃗ᵢ| there is 0.03 mᵢ/cᵢ, taken as a difference
// of coordinates of order the holes' separation, which leaves it four to
// five digits. The acceleration below forms (k^t/U²)² before it divides by
// U, never (k^t)² or U⁵ alone.

const ENTITY_CHARGED_HOLE: u32 = 4u;
// MajumdarPapapetrou::step_cap's STEP_OVER_DISTANCE.
const CHARGED_STEP_OVER_DISTANCE: f32 = 0.5;

fn has_charged_holes() -> bool {
    if (WORMHOLE) {
        return false;
    }
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_CHARGED_HOLE;
}

// (∇U, U) at the spatial point p.
fn charged_potential(p: vec3f) -> vec4f {
    var u = 1.0;
    var grad = vec3f(0.0);
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        let d = p - e.p0.xyz;
        let inv = inverseSqrt(dot(d, d));
        let m_inv = e.p0.w * inv;
        u += m_inv;
        // Never m/ρ³ alone, which overflows for holes of tiny mass.
        grad -= (m_inv * inv) * (d * inv);
    }
    return vec4f(grad, u);
}

// Distance from p to the nearest centre.
fn charged_nearest(p: vec3f) -> f32 {
    var nearest = NO_STEP_CAP;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        nearest = min(nearest, distance(p, scene.entities[i].p0.xyz));
    }
    return nearest;
}

fn charged_metric_at(x: vec4f) -> Metric {
    let u = charged_potential(x.yzw).w;
    let u2 = u * u;
    let g = mat4x4f(
        vec4f(-1.0 / u2, 0.0, 0.0, 0.0),
        vec4f(0.0, u2, 0.0, 0.0),
        vec4f(0.0, 0.0, u2, 0.0),
        vec4f(0.0, 0.0, 0.0, u2),
    );
    let g_inv = mat4x4f(
        vec4f(-u2, 0.0, 0.0, 0.0),
        vec4f(0.0, 1.0 / u2, 0.0, 0.0),
        vec4f(0.0, 0.0, 1.0 / u2, 0.0),
        vec4f(0.0, 0.0, 0.0, 1.0 / u2),
    );
    return Metric(g, g_inv);
}

// a^t = 2 k^t (k⃗·∇U)/U,  a⃗ = (∇U ((k^t/U²)² + |k⃗|²) − 2 k⃗ (k⃗·∇U))/U.
fn charged_geodesic_accel(x: vec4f, k: vec4f) -> vec4f {
    let p = charged_potential(x.yzw);
    let k_grad = dot(k.yzw, p.xyz);
    let w = k.x / (p.w * p.w);
    let spatial = (p.xyz * (w * w + dot(k.yzw, k.yzw)) - 2.0 * k_grad * k.yzw) / p.w;
    return vec4f(2.0 * k.x * k_grad / p.w, spatial);
}

fn charged_valid(x: vec4f) -> bool {
    return charged_nearest(x.yzw) > 0.0;
}

// Inside a hole's capture sphere, shrunk by the relative margin δ.
fn charged_inside_horizon(x: vec4f) -> bool {
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        if (distance(x.yzw, e.p0.xyz) < e.p1.x * (1.0 - scene.capture_delta)) {
            return true;
        }
    }
    return false;
}

// The hole whose capture sphere x is deepest in, measured in capture radii:
// for a ray that ended CAPTURED, the hole that swallowed it
// (MajumdarPapapetrou::captor). 0 in every other spacetime.
fn metric_captor(x: vec4f) -> u32 {
    if (!has_charged_holes()) {
        return 0u;
    }
    var best = 0u;
    var depth = NO_STEP_CAP;
    for (var i = 0u; i < min(scene.entity_count, MAX_ENTITIES); i++) {
        let e = scene.entities[i];
        let d = distance(x.yzw, e.p0.xyz) / e.p1.x;
        if (d < depth) {
            depth = d;
            best = i;
        }
    }
    return best;
}

// Half the distance to the nearest centre, in coordinate time at the ray's
// coordinate speed, at least light's 1/U² (MajumdarPapapetrou::step_cap).
fn charged_step_cap(x: vec4f, motion: vec3f) -> f32 {
    let u = charged_potential(x.yzw).w;
    let speed = max(length(motion), 1.0 / (u * u));
    return CHARGED_STEP_OVER_DISTANCE * charged_nearest(x.yzw) / speed;
}
