// warp-sim atmosphere: Hillaire's 2020 sky model ("A Scalable and
// Production Ready Sky and Atmosphere Rendering Technique",
// doi:10.1111/cgf.14050), the shared part. Concatenated before the desert
// environment module (env_desert.wgsl) and before the lookup-table passes
// (atmosphere_luts.wgsl) by render::shader; no bindings of its own.
//
// The atmosphere: Rayleigh and Mie scattering in exponential layers, an
// ozone layer that only absorbs, over a planet of radius ATMO_BOTTOM with a
// grey ground of albedo GROUND_ALBEDO. Lengths are kilometres here, so f32
// holds the planet's radius to a few millimetres. Three tables carry it:
//
//   transmittance    T(r, μ): what reaches height r along a direction at
//                    cosine μ from the zenith, from the top of the
//                    atmosphere (Bruneton's mapping,
//                    doi:10.1111/j.1467-8659.2008.01245.x)
//   multi-scattering Ψ(r, μs): light scattered twice and more, isotropic,
//                    for a sun at cosine μs (Hillaire's section 5.5)
//   sky view         the sky seen from the camera, by the view's zenith
//                    angle and its azimuth from the sun (per revision)
//
// Units of light: the sunlight above the atmosphere is 1.
//
// The tables are read through `atmo_transmittance`, `atmo_multi` and
// `atmo_sampler`, which every module that includes this one declares at
// its own bindings.

const ATMO_BOTTOM: f32 = 6360.0;
const ATMO_TOP: f32 = 6460.0;
const ATMO_RAYLEIGH: vec3f = vec3f(5.802e-3, 13.558e-3, 33.1e-3);
const ATMO_RAYLEIGH_SCALE: f32 = 8.0;
const ATMO_MIE_SCATTERING: f32 = 3.996e-3;
const ATMO_MIE_EXTINCTION: f32 = 4.44e-3;
const ATMO_MIE_SCALE: f32 = 1.2;
const ATMO_MIE_G: f32 = 0.8;
const ATMO_OZONE: vec3f = vec3f(0.650e-3, 1.881e-3, 0.085e-3);
const GROUND_ALBEDO: vec3f = vec3f(0.3);
const ATMO_PI: f32 = 3.14159265;

const TRANSMITTANCE_SIZE: vec2u = vec2u(256u, 64u);
const MULTI_SCATTERING_SIZE: u32 = 32u;
const SKY_VIEW_SIZE: vec2u = vec2u(192u, 108u);

// The air at `h` km above the ground.
struct Medium {
    scattering: vec3f,
    extinction: vec3f,
    rayleigh: vec3f,
    mie: f32,
}

fn medium(h: f32) -> Medium {
    let rayleigh = ATMO_RAYLEIGH * exp(-h / ATMO_RAYLEIGH_SCALE);
    let mie_density = exp(-h / ATMO_MIE_SCALE);
    // A tent 30 km wide at 25 km.
    let ozone = ATMO_OZONE * max(0.0, 1.0 - abs(h - 25.0) / 15.0);
    let mie = ATMO_MIE_SCATTERING * mie_density;
    return Medium(
        rayleigh + vec3f(mie),
        rayleigh + vec3f(ATMO_MIE_EXTINCTION * mie_density) + ozone,
        rayleigh,
        mie,
    );
}

fn rayleigh_phase(c: f32) -> f32 {
    return 3.0 / (16.0 * ATMO_PI) * (1.0 + c * c);
}

// Cornette and Shanks' Henyey-Greenstein.
fn mie_phase(c: f32) -> f32 {
    let g = ATMO_MIE_G;
    let g2 = g * g;
    return 3.0 / (8.0 * ATMO_PI) * (1.0 - g2) * (1.0 + c * c)
        / ((2.0 + g2) * pow(max(1.0 + g2 - 2.0 * g * c, 1e-4), 1.5));
}

// The nearest distance ≥ 0 along the unit d from o to the sphere of radius
// r around the planet's centre, or −1.
fn sphere_hit(o: vec3f, d: vec3f, r: f32) -> f32 {
    let b = dot(o, d);
    let c = dot(o, o) - r * r;
    let disc = b * b - c;
    if (disc < 0.0) {
        return -1.0;
    }
    let s = sqrt(disc);
    let near = -b - s;
    if (near >= 0.0) {
        return near;
    }
    let far = -b + s;
    if (far >= 0.0) {
        return far;
    }
    return -1.0;
}

// ---- The transmittance table ----

fn transmittance_uv(r: f32, mu: f32) -> vec2f {
    let h = sqrt(ATMO_TOP * ATMO_TOP - ATMO_BOTTOM * ATMO_BOTTOM);
    let rho = sqrt(max(r * r - ATMO_BOTTOM * ATMO_BOTTOM, 0.0));
    let disc = r * r * (mu * mu - 1.0) + ATMO_TOP * ATMO_TOP;
    let d = max(0.0, -r * mu + sqrt(max(disc, 0.0)));
    let d_min = ATMO_TOP - r;
    let d_max = rho + h;
    return vec2f((d - d_min) / (d_max - d_min), rho / h);
}

// The (r, μ) of a texel's uv.
fn transmittance_params(uv: vec2f) -> vec2f {
    let h = sqrt(ATMO_TOP * ATMO_TOP - ATMO_BOTTOM * ATMO_BOTTOM);
    let rho = h * uv.y;
    let r = sqrt(rho * rho + ATMO_BOTTOM * ATMO_BOTTOM);
    let d_min = ATMO_TOP - r;
    let d_max = rho + h;
    let d = d_min + uv.x * (d_max - d_min);
    var mu = 1.0;
    if (d > 0.0) {
        mu = clamp((h * h - rho * rho - d * d) / (2.0 * r * d), -1.0, 1.0);
    }
    return vec2f(r, mu);
}

// ---- The sky-view table: the view's zenith angle, squeezed towards the
// horizon where the sky changes fastest, and its azimuth from the sun ----

// (cos of the view's zenith angle, cos of its azimuth from the sun) of a
// texel's uv, seen from `r` km from the planet's centre.
fn sky_view_params(uv: vec2f, r: f32) -> vec2f {
    let horizon = sqrt(max(r * r - ATMO_BOTTOM * ATMO_BOTTOM, 0.0));
    let beta = acos(clamp(horizon / r, -1.0, 1.0));
    let zenith_horizon = ATMO_PI - beta;
    var zenith: f32;
    if (uv.y < 0.5) {
        var c = 1.0 - 2.0 * uv.y;
        c = 1.0 - c * c;
        zenith = zenith_horizon * c;
    } else {
        var c = 2.0 * uv.y - 1.0;
        c = c * c;
        zenith = zenith_horizon + beta * c;
    }
    let x = uv.x * uv.x;
    return vec2f(cos(zenith), -(2.0 * x - 1.0));
}

// The texel's uv of a view at zenith cosine `view_cos` and azimuth cosine
// from the sun `azimuth_cos`, from `r` km.
fn sky_view_uv(view_cos: f32, azimuth_cos: f32, r: f32) -> vec2f {
    let horizon = sqrt(max(r * r - ATMO_BOTTOM * ATMO_BOTTOM, 0.0));
    let beta = acos(clamp(horizon / r, -1.0, 1.0));
    let zenith_horizon = ATMO_PI - beta;
    let zenith = acos(clamp(view_cos, -1.0, 1.0));
    var v: f32;
    if (zenith < zenith_horizon) {
        var c = zenith / zenith_horizon;
        c = sqrt(max(1.0 - c, 0.0));
        v = (1.0 - c) * 0.5;
    } else {
        let c = sqrt(clamp((zenith - zenith_horizon) / beta, 0.0, 1.0));
        v = c * 0.5 + 0.5;
    }
    let u = sqrt(clamp(-azimuth_cos * 0.5 + 0.5, 0.0, 1.0));
    return vec2f(u, v);
}

// A uv in [0, 1] onto the texel centres of a table of `size` texels.
fn texel_uv(uv: vec2f, size: vec2f) -> vec2f {
    return (uv * (size - 1.0) + 0.5) / size;
}

// ---- Reading the tables ----

fn atmo_transmittance_at(r: f32, mu: f32) -> vec3f {
    let uv = texel_uv(transmittance_uv(r, mu), vec2f(TRANSMITTANCE_SIZE));
    return textureSampleLevel(atmo_transmittance, atmo_sampler, uv, 0.0).rgb;
}

fn atmo_multi_at(r: f32, mu_sun: f32) -> vec3f {
    let uv = vec2f(mu_sun * 0.5 + 0.5, (r - ATMO_BOTTOM) / (ATMO_TOP - ATMO_BOTTOM));
    let size = vec2f(f32(MULTI_SCATTERING_SIZE));
    return textureSampleLevel(atmo_multi, atmo_sampler, texel_uv(clamp(uv, vec2f(0.0), vec2f(1.0)), size), 0.0).rgb;
}

struct AtmoScatter {
    // Light scattered towards o along the segment, and what the segment
    // lets through.
    light: vec3f,
    transmittance: vec3f,
}

// Single scattering from the sun and the multi-scattering table's higher
// orders along `len` km from o (planet frame, km) in the unit direction d,
// in `steps` steps that crowd towards o (Hillaire's integration:
// energy-conserving over each step).
fn atmo_scatter(o: vec3f, d: vec3f, len: f32, steps: u32, sun: vec3f) -> AtmoScatter {
    let c = dot(d, sun);
    let phase_r = rayleigh_phase(c);
    let phase_m = mie_phase(c);
    var through = vec3f(1.0);
    var light = vec3f(0.0);
    var t = 0.0;
    for (var k = 0u; k < steps; k++) {
        let f = (f32(k) + 1.0) / f32(steps);
        let t1 = len * f * f;
        let dt = t1 - t;
        let q = o + d * (t + 0.5 * dt);
        t = t1;
        let r = length(q);
        let m = medium(r - ATMO_BOTTOM);
        let mu_sun = dot(q / r, sun);
        var sunlight = atmo_transmittance_at(r, mu_sun);
        if (sphere_hit(q, sun, ATMO_BOTTOM) > 0.0) {
            sunlight = vec3f(0.0);
        }
        let scattered = (m.rayleigh * phase_r + vec3f(m.mie * phase_m)) * sunlight
            + m.scattering * atmo_multi_at(r, mu_sun);
        let step = exp(-m.extinction * dt);
        let e = max(m.extinction, vec3f(1e-9));
        light += through * (scattered - scattered * step) / e;
        through *= step;
    }
    return AtmoScatter(light, through);
}
