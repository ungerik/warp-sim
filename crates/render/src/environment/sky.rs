//! The light the desert's sky gives, per revision on the CPU: the sunlight
//! that reaches the scene and the sky's light on a level surface, and the
//! exposure that puts a sunlit ground in the middle of the tone curve. It
//! is the CPU's own estimate, single scattering (Rayleigh and Mie in
//! exponential layers over the planet, Hillaire's 2020 coefficients,
//! doi:10.1111/cgf.14050, without ozone) with `SKY_GAIN` and `BOUNCE`
//! standing in for the higher orders. The sky the camera sees comes from
//! the GPU's Hillaire tables instead (`atmosphere.wgsl`), so the two differ
//! a little (TODOS.md: "Sky light for the S4 demo from the GPU's sky
//! tables").
//!
//! Units: the sunlight above the atmosphere is 1 (irradiance on a surface
//! facing the sun).

use std::sync::Mutex;

use super::PLANET_RADIUS;

const ATMOSPHERE_TOP: f64 = 6_460_000.0;
const RAYLEIGH_SCATTERING: [f64; 3] = [5.802e-6, 13.558e-6, 33.1e-6];
const RAYLEIGH_HEIGHT: f64 = 8000.0;
const MIE_SCATTERING: f64 = 3.996e-6;
const MIE_EXTINCTION: f64 = 4.44e-6;
const MIE_HEIGHT: f64 = 1200.0;
const MIE_G: f64 = 0.8;
/// Multiple scattering's share of the sky light, roughly.
const SKY_GAIN: f64 = 1.6;
/// Share of the sunlight on level ground that comes back down as sky light
/// from the ground and higher orders of scattering.
const BOUNCE: f64 = 0.08;
/// The night sky's light on a level surface, starlight and airglow, bluish:
/// about 10⁴ times what they give (a moonless night is some 10⁻⁸ of the
/// sunlight), so that the scene exposed for the stars at the exposure's
/// limit shows the ground as a dark grey, as a long exposure would. It fades
/// in between the sun at 2° (`NIGHT_SUN_Z`) and 6° below the horizon, as the
/// stars do.
const NIGHT_LIGHT: [f64; 3] = [3.0e-4, 4.0e-4, 6.5e-4];
/// The sine of the sun's elevation where the night is full, −6°.
const DEEP_NIGHT_SUN_Z: f64 = -0.104_528_463_267_653_47;

/// What the sky gives a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Sunlight reaching z = 0, on a surface facing the sun.
    pub sun: [f64; 3],
    /// The sky's light on a level surface (irradiance from the upper
    /// hemisphere, the sun's disc excluded).
    pub sky: [f64; 3],
    /// Radiance scale before the tone curve: a ground of albedo 0.3 in this
    /// light maps to the curve's middle.
    pub exposure: f64,
}

/// The light for a sun along the unit vector `sun`, at `altitude` metres
/// above the planet's surface; the last answer is kept, as most revisions
/// move only the camera.
pub fn light(sun: [f64; 3], altitude: f64) -> Light {
    static LAST: Mutex<Option<([f64; 4], Light)>> = Mutex::new(None);
    let key = [sun[0], sun[1], sun[2], altitude];
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, light)) = *last
        && k == key
    {
        return light;
    }
    let light = compute(sun, altitude);
    *last = Some((key, light));
    light
}

fn compute(sun: [f64; 3], altitude: f64) -> Light {
    let q = [0.0, 0.0, PLANET_RADIUS + altitude];
    let sun_light = extinction(sun_depth(q, sun));
    // The upper hemisphere in cosine-weighted bands of elevation and steps of
    // azimuth: E = ∫ L cos θ dω.
    let (bands, steps) = (8, 16);
    let mut sky = [0.0; 3];
    for i in 0..bands {
        // cos θ uniform in its square: equal shares of the cosine weight.
        let cos2 = (f64::from(i) + 0.5) / f64::from(bands);
        let (cos_t, sin_t) = (cos2.sqrt(), (1.0 - cos2).sqrt());
        for j in 0..steps {
            let phi = (f64::from(j) + 0.5) / f64::from(steps) * std::f64::consts::TAU;
            let d = [sin_t * phi.cos(), sin_t * phi.sin(), cos_t];
            let len = sphere_exit(q, d, ATMOSPHERE_TOP);
            let radiance = scatter(q, d, sun, len, 12);
            for c in 0..3 {
                // Each direction carries π / (bands · steps) of cos θ dω.
                sky[c] += radiance[c] * std::f64::consts::PI / f64::from(bands * steps);
            }
        }
    }
    // Light the sunlit ground throws up and the air scatters back down, and
    // the sky's higher orders of scattering: single scattering alone gives
    // shadows about half the light a clear desert sky does. A neutral share
    // of the sunlight on level ground stands in until the GPU's tables light
    // surfaces (TODOS.md: "Sky light for the S4 demo from the GPU's sky
    // tables").
    let night = smoothstep(super::NIGHT_SUN_Z, DEEP_NIGHT_SUN_Z, sun[2]);
    for ((c, s), n) in sky.iter_mut().zip(sun_light).zip(NIGHT_LIGHT) {
        *c += BOUNCE * s * sun[2].max(0.0) + night * n;
    }
    let luminance = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let lit = luminance(sun_light) * sun[2].max(0.0) + luminance(sky);
    let ground = 0.3 / std::f64::consts::PI * lit;
    // 0.35 before the curve is about sRGB 160.
    let exposure = (0.35 / ground.max(1e-6)).clamp(1.0, 400.0);
    Light {
        sun: sun_light,
        sky,
        exposure,
    }
}

/// Hermite interpolation from 0 at `edge0` to 1 at `edge1`, as WGSL's.
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn along(q: [f64; 3], d: [f64; 3], s: f64) -> [f64; 3] {
    [q[0] + s * d[0], q[1] + s * d[1], q[2] + s * d[2]]
}

/// Distance from q (inside) along the unit d to the sphere of radius r.
fn sphere_exit(q: [f64; 3], d: [f64; 3], r: f64) -> f64 {
    let b = dot(q, d);
    let c = dot(q, q) - r * r;
    -b + (b * b - c).max(0.0).sqrt()
}

/// Whether the ray from q along d meets the planet.
fn meets_planet(q: [f64; 3], d: [f64; 3]) -> bool {
    let b = dot(q, d);
    let c = dot(q, q) - PLANET_RADIUS * PLANET_RADIUS;
    b < 0.0 && b * b - c >= 0.0
}

/// Rayleigh and Mie densities.
fn densities(q: [f64; 3]) -> [f64; 2] {
    let h = (dot(q, q).sqrt() - PLANET_RADIUS).max(0.0);
    [(-h / RAYLEIGH_HEIGHT).exp(), (-h / MIE_HEIGHT).exp()]
}

fn extinction(depth: [f64; 2]) -> [f64; 3] {
    RAYLEIGH_SCATTERING.map(|b| (-(b * depth[0] + MIE_EXTINCTION * depth[1])).exp())
}

/// Optical depths from q to the top of the atmosphere towards the sun.
fn sun_depth(q: [f64; 3], sun: [f64; 3]) -> [f64; 2] {
    if meets_planet(q, sun) {
        return [1e9; 2];
    }
    let len = sphere_exit(q, sun, ATMOSPHERE_TOP);
    let n = 24;
    let ds = len / f64::from(n);
    let mut depth = [0.0; 2];
    for k in 0..n {
        let rho = densities(along(q, sun, (f64::from(k) + 0.5) * ds));
        depth[0] += rho[0] * ds;
        depth[1] += rho[1] * ds;
    }
    depth
}

/// Single-scattered radiance along `len` metres from q in direction d.
fn scatter(q: [f64; 3], d: [f64; 3], sun: [f64; 3], len: f64, samples: u32) -> [f64; 3] {
    use std::f64::consts::PI;
    let mu = dot(d, sun);
    let rayleigh_phase = 3.0 / (16.0 * PI) * (1.0 + mu * mu);
    let g2 = MIE_G * MIE_G;
    let mie_phase = 3.0 / (8.0 * PI) * (1.0 - g2) * (1.0 + mu * mu)
        / ((2.0 + g2) * (1.0 + g2 - 2.0 * MIE_G * mu).max(1e-4).powf(1.5));
    let ds = len / f64::from(samples);
    let mut view = [0.0; 2];
    let (mut rayleigh, mut mie) = ([0.0; 3], [0.0; 3]);
    for k in 0..samples {
        let at = along(q, d, (f64::from(k) + 0.5) * ds);
        let rho = densities(at);
        view[0] += 0.5 * rho[0] * ds;
        view[1] += 0.5 * rho[1] * ds;
        let to_sun = sun_depth(at, sun);
        let through = extinction([view[0] + to_sun[0], view[1] + to_sun[1]]);
        for c in 0..3 {
            rayleigh[c] += rho[0] * ds * through[c];
            mie[c] += rho[1] * ds * through[c];
        }
        view[0] += 0.5 * rho[0] * ds;
        view[1] += 0.5 * rho[1] * ds;
    }
    std::array::from_fn(|c| {
        SKY_GAIN
            * (RAYLEIGH_SCATTERING[c] * rayleigh_phase * rayleigh[c]
                + MIE_SCATTERING * mie_phase * mie[c])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::sun_direction;

    // Value: protects=the sunlight and sky light the shader adds to every surface: white-ish and strong at noon, reddened and weaker at a low sun, dark once the sun has set, with the sky bluer than the sun; fails_when=a coefficient or the sun's optical depth is wrong by a factor, or the hemisphere's cosine weight is lost; why_new=the desert's lighting is new (T20); seam=light; no_claim=the shader's own per-pixel copy (env_probe)
    #[test]
    fn noon_is_bright_and_white_and_sunset_is_red_and_dim() {
        let noon = compute(sun_direction(70.0, 180.0), 1388.0);
        let low = compute(sun_direction(4.0, 270.0), 1388.0);
        let night = compute(sun_direction(-10.0, 270.0), 1388.0);
        // About 90 % of the sunlight reaches the ground at noon, the red
        // most.
        assert!(noon.sun[2] > 0.75 && noon.sun[0] > noon.sun[2], "{noon:?}");
        assert!(
            low.sun[1] < noon.sun[1] && low.sun[0] / low.sun[2] > 2.0,
            "{low:?}"
        );
        assert_eq!(night.sun, [0.0; 3]);
        // A blue sky lights a level ground with a tenth or so of the sun's
        // strength.
        assert!(noon.sky[2] > noon.sky[0], "{noon:?}");
        assert!(noon.sky[1] > 0.03 && noon.sky[1] < 0.4, "{noon:?}");
        assert!(night.sky[1] < 0.01 * noon.sky[1], "{night:?}");
        // At night the stars' and the airglow's light, bluish, at the
        // exposure's limit; by day none of it.
        let deep = compute(sun_direction(-30.0, 270.0), 1388.0);
        assert_eq!(deep.sky, NIGHT_LIGHT);
        assert_eq!(deep.exposure, 400.0);
        assert_eq!(
            smoothstep(
                crate::environment::NIGHT_SUN_Z,
                DEEP_NIGHT_SUN_Z,
                sun_direction(2.0, 270.0)[2]
            ),
            0.0
        );
        // The exposure brightens the low sun's darker scene.
        assert!(low.exposure > noon.exposure, "{low:?} {noon:?}");
        // The kept light is the one for its key, not the previous one.
        let low_dir = sun_direction(4.0, 270.0);
        assert_eq!(light(noon_dir(), 1388.0), compute(noon_dir(), 1388.0));
        assert_eq!(light(low_dir, 1388.0), compute(low_dir, 1388.0));
        assert_eq!(light(low_dir, 0.0), compute(low_dir, 0.0));
        assert_eq!(light(noon_dir(), 1388.0), compute(noon_dir(), 1388.0));
    }

    fn noon_dir() -> [f64; 3] {
        sun_direction(70.0, 180.0)
    }
}
