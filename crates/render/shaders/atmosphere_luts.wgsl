// warp-sim atmosphere: the compute passes that fill Hillaire's tables,
// concatenated after atmosphere.wgsl by render::shader. The transmittance
// and multi-scattering tables depend on the atmosphere alone and are filled
// once per renderer; the sky-view table depends on the sun and the camera's
// height and is filled for each revision of a desert scene
// (render::environment::atmosphere).

struct SkyViewParams {
    // Unit vector towards the sun in the camera's frame (z up).
    sun: vec4f,
    // The camera's distance from the planet's centre, km.
    camera_r: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

@group(0) @binding(0) var lut_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(1) var atmo_transmittance: texture_2d<f32>;
@group(0) @binding(2) var atmo_multi: texture_2d<f32>;
@group(0) @binding(3) var atmo_sampler: sampler;
@group(0) @binding(4) var<uniform> view_params: SkyViewParams;

// The texel's own point of [0, 1]², texel centres at the ends.
fn lut_uv(gid: vec2u, size: vec2u) -> vec2f {
    return vec2f(gid) / vec2f(size - 1u);
}

@compute @workgroup_size(8, 8)
fn transmittance_lut(@builtin(global_invocation_id) gid: vec3u) {
    if (any(gid.xy >= TRANSMITTANCE_SIZE)) {
        return;
    }
    let p = transmittance_params(lut_uv(gid.xy, TRANSMITTANCE_SIZE));
    let o = vec3f(0.0, 0.0, p.x);
    let d = vec3f(sqrt(max(1.0 - p.y * p.y, 0.0)), 0.0, p.y);
    let len = max(sphere_hit(o, d, ATMO_TOP), 0.0);
    let steps = 40u;
    let dt = len / f32(steps);
    var depth = vec3f(0.0);
    for (var k = 0u; k < steps; k++) {
        let q = o + d * ((f32(k) + 0.5) * dt);
        depth += medium(length(q) - ATMO_BOTTOM).extinction * dt;
    }
    textureStore(lut_out, gid.xy, vec4f(exp(-depth), 1.0));
}

// Light scattered once towards o along the unit d and what reaches o, with
// an isotropic phase, the sun at `sun` and the ground's reflection: the
// integrand of the multi-scattering table (Hillaire's equations 6 to 9).
struct SecondOrder {
    light: vec3f,
    transfer: vec3f,
}

fn second_order(o: vec3f, d: vec3f, sun: vec3f) -> SecondOrder {
    let ground = sphere_hit(o, d, ATMO_BOTTOM);
    var len = sphere_hit(o, d, ATMO_TOP);
    if (ground > 0.0) {
        len = ground;
    }
    let steps = 20u;
    let dt = max(len, 0.0) / f32(steps);
    let isotropic = 1.0 / (4.0 * ATMO_PI);
    var through = vec3f(1.0);
    var light = vec3f(0.0);
    var transfer = vec3f(0.0);
    for (var k = 0u; k < steps; k++) {
        let q = o + d * ((f32(k) + 0.5) * dt);
        let r = length(q);
        let m = medium(r - ATMO_BOTTOM);
        let mu_sun = dot(q / r, sun);
        var sunlight = atmo_transmittance_at(r, mu_sun);
        if (sphere_hit(q, sun, ATMO_BOTTOM) > 0.0) {
            sunlight = vec3f(0.0);
        }
        let step = exp(-m.extinction * dt);
        let scattered = m.scattering * isotropic * sunlight;
        let e = max(m.extinction, vec3f(1e-9));
        light += through * (scattered - scattered * step) / e;
        transfer += through * (m.scattering - m.scattering * step) / e;
        through *= step;
    }
    if (ground > 0.0) {
        let q = o + d * ground;
        let up = normalize(q);
        let mu_sun = dot(up, sun);
        let sunlight = atmo_transmittance_at(length(q), mu_sun);
        light += through * sunlight * max(mu_sun, 0.0) * GROUND_ALBEDO / ATMO_PI;
    }
    return SecondOrder(light, transfer);
}

@compute @workgroup_size(8, 8)
fn multi_scattering_lut(@builtin(global_invocation_id) gid: vec3u) {
    let size = vec2u(MULTI_SCATTERING_SIZE);
    if (any(gid.xy >= size)) {
        return;
    }
    let uv = lut_uv(gid.xy, size);
    let mu_sun = uv.x * 2.0 - 1.0;
    let r = ATMO_BOTTOM + 0.01 + uv.y * (ATMO_TOP - ATMO_BOTTOM - 0.02);
    let sun = vec3f(0.0, sqrt(max(1.0 - mu_sun * mu_sun, 0.0)), mu_sun);
    let o = vec3f(0.0, 0.0, r);
    // 64 directions over the sphere, each the same share of it.
    let n = 8u;
    var light = vec3f(0.0);
    var transfer = vec3f(0.0);
    for (var i = 0u; i < n; i++) {
        for (var j = 0u; j < n; j++) {
            let theta = 2.0 * ATMO_PI * (f32(i) + 0.5) / f32(n);
            let phi = acos(1.0 - 2.0 * (f32(j) + 0.5) / f32(n));
            let d = vec3f(cos(theta) * sin(phi), sin(theta) * sin(phi), cos(phi));
            let s = second_order(o, d, sun);
            light += s.light;
            transfer += s.transfer;
        }
    }
    light /= f32(n * n);
    transfer /= f32(n * n);
    // The geometric series of all higher orders.
    let psi = light / (1.0 - transfer);
    textureStore(lut_out, gid.xy, vec4f(psi, 1.0));
}

@compute @workgroup_size(8, 8)
fn sky_view_lut(@builtin(global_invocation_id) gid: vec3u) {
    if (any(gid.xy >= SKY_VIEW_SIZE)) {
        return;
    }
    let r = view_params.camera_r;
    let p = sky_view_params(lut_uv(gid.xy, SKY_VIEW_SIZE), r);
    // The camera's frame turned so the sun lies in the xz plane.
    let sun = view_params.sun.xyz;
    let sun_level = vec3f(length(sun.xy), 0.0, sun.z);
    let sin_view = sqrt(max(1.0 - p.x * p.x, 0.0));
    let d = vec3f(sin_view * p.y, sin_view * sqrt(max(1.0 - p.y * p.y, 0.0)), p.x);
    let o = vec3f(0.0, 0.0, r);
    let ground = sphere_hit(o, d, ATMO_BOTTOM);
    var len = sphere_hit(o, d, ATMO_TOP);
    if (ground > 0.0) {
        len = ground;
    }
    let s = atmo_scatter(o, d, max(len, 0.0), 30u, sun_level);
    textureStore(lut_out, gid.xy, vec4f(s.light, 1.0));
}
