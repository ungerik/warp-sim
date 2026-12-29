// warp-sim accretion-disk piece: the glowing sheet in a black hole's equatorial
// plane, shared by the environments whose holes have one (env_stars.wgsl,
// env_wormhole.wgsl): their env_glow and env_add_glow call disk_glow and
// disk_over. The environment also declares
//
//   fn env_pixel_width(p: vec3f) -> f32  how wide one pixel is at the point p
//
// Needs the metric module's metric_at around the hole and the star-sky
// piece's noise and blackbody (sky_stars.wgsl).
//
// The accretion disk (Showcase Demo 2). A black hole's disk is a glowing
// sheet in its equatorial plane z = 0, between the Boyer-Lindquist radii
// render.disk.x and render.disk.y: a ray collects its light where a step
// crosses the plane, and keeps going, so the far side of the disk, lensed
// over and under the shadow, and its images that circle the hole once and
// more (James et al. 2015, arXiv:1502.03808, section 4.1.1) all show.
//
//   step from x0 to x1 crosses z = 0 at p ──► r(p) in the disk?
//     ──► emission S(r, φ): brightest at the inner edge, streaked along
//         the orbits (noise on the cylinder (cos φ, sin φ, r), fading to
//         its mean where a pixel covers more than a streak's width)
//     ──► shift g = (k·u)_camera / (k·u)_gas, u the gas's circular orbit
//         turning with the hole: g = 1 in the film look (DISK_FILM)
//     ──► light S·B(g)·τ, B(g) = how much brighter the gas's blackbody
//         looks at g·T than at T, τ = exp(−κ·D) what the crossings in
//         front of this one let through (D their summed emission, the
//         sheet's optical depth so far, κ = DISK_OPACITY)
//
// Rays run backwards from the camera, so a ray meets the crossings nearest
// the camera first: the far side of the disk, or an image that circled the
// hole, seen through the near side is dimmed by it. Each ray keeps three
// sums: the light (Ray.glow), and in Ray.glow_shift as two bfloat16 halves the
// emission the camera sees, S·τ summed, and the optical depth D, S summed
// without τ (disk_sums_unpack). Two would not do: the colour needs the
// light per emission seen, the dimming of what lies behind needs D.
//
// At the end (disk_over) the summed light is coloured as a blackbody at
// the shifted temperature g·T whose B(g) is the crossings' mean, weighted
// by the emission seen, tone mapped, and laid over what the ray ended on,
// which the sheet dims by exp(−κ·D) (the disk is marginally optically
// thick, James et al. 2015 section 4.1.1): gas redshifted dark still hides
// what lies behind it. The gas glows at one temperature everywhere, as the
// film's disk did; colour and brightness change only by the shift.
//
// Why g needs no frequency at the camera: a camera ray starts as
// k = d − u_camera, so (k·u)_camera = 1 and g = 1 / (k·u)_gas, k the ray's
// momentum where it crosses (past-directed, so k·u > 0 for future-directed u).
// The specific intensity I_ν/ν³ is invariant along the ray, so a blackbody of
// temperature T seen with shift g is a blackbody of temperature g·T.

const DISK_NONE: u32 = 0u;
const DISK_SHIFTED: u32 = 1u;
const DISK_FILM: u32 = 2u;
// The telescope view's gas (render::telescope, scene::Telescope): transparent
// gas on the same orbits, glowing in radio light. Each crossing of the plane
// at radius r adds (r_in / r)⁴ · g⁴ to Ray.glow, nothing dims it, and the
// ray's sum is written as it is, a linear intensity that post_telescope.wgsl
// blurs and colours; the sky behind is black. g⁴ is how the brightness of
// gas summed over all frequencies changes with its shift g (I_ν / ν³ is
// invariant along a ray), and the sum over crossings is the thin-disk toy
// model of Gralla, Holz & Wald (2019, arXiv:1906.00873, section III).
const DISK_RADIO: u32 = 3u;
// How steeply the radio gas fades outwards: its brightness falls as
// (r_in / r)^DISK_RADIO_FALLOFF.
const DISK_RADIO_FALLOFF: f32 = 4.0;
// The disk's emission S at its inner edge is about 1; this exposure takes it
// well onto the shoulder of the tone curve, so the inner disk burns to cream
// white and only the outer disk keeps its colour, as in the film's frames.
const DISK_EXPOSURE: f32 = 3.0;
// Optical depth per unit of unshifted emission.
const DISK_OPACITY: f32 = 2.5;
// hc / (λ k) at λ = 550 nm, in kelvin: Planck's law at the middle of the
// visible band, B(T) ∝ 1 / (exp(DISK_PLANCK_T / T) − 1).
const DISK_PLANCK_T: f32 = 26160.0;
// The colour grade: saturation relative to the blackbody's own, from the
// faintest gas to gas that burns at the top of the tone curve; the fall
// starts at the displayed luminance DISK_SATURATION_FADE.
const DISK_SATURATION_FAINT: f32 = 2.6;
const DISK_SATURATION_BRIGHT: f32 = 0.25;
const DISK_SATURATION_FADE: f32 = 0.2;
// Rec. 709 luminance weights of linear sRGB.
const DISK_LUMA: vec3f = vec3f(0.2126, 0.7152, 0.0722);

// The hole's mass M and spin a (length units), from RenderParams rather than
// the metric module, so any metric provider can carry a disk.
fn disk_hole() -> vec2f {
    return render.disk_hole.xy;
}

// The emission seen and the optical depth a ray has collected, packed in
// Ray.glow_shift as two bfloat16 halves, each the upper 16 bits of its f32
// rounded to nearest (the depth in the upper half, so the packed f32 reads
// as about the depth itself; 0.0, a new ray's, is (0, 0)). Integer
// operations only, unlike pack2x16float, which wgpu does not offer on
// every adapter; bfloat16 keeps f32's range and 2⁻⁸ of relative precision,
// plenty for light tone mapped to 8 bits.
fn disk_sums_unpack(bits: f32) -> vec2f {
    let u = bitcast<u32>(bits);
    return vec2f(bitcast<f32>(u << 16u), bitcast<f32>(u & 0xffff0000u));
}

fn disk_bfloat16(v: f32) -> u32 {
    let u = bitcast<u32>(v);
    return (u + 0x7fffu + ((u >> 16u) & 1u)) >> 16u;
}

fn disk_sums_pack(seen_depth: vec2f) -> f32 {
    return bitcast<f32>(disk_bfloat16(seen_depth.x) | (disk_bfloat16(seen_depth.y) << 16u));
}

// How much brighter, in the middle of the visible band, a blackbody of the
// disk's temperature looks shifted by g: B(g·T) / B(T).
fn disk_brightness(g: f32) -> f32 {
    let t = render.disk.z;
    let shifted = DISK_PLANCK_T / (g * t);
    if (shifted > 80.0) {
        return 0.0;
    }
    return (exp(DISK_PLANCK_T / t) - 1.0) / (exp(shifted) - 1.0);
}

// The shift g whose disk_brightness is b > 0, its inverse.
fn disk_shift_of_brightness(b: f32) -> f32 {
    let t = render.disk.z;
    return DISK_PLANCK_T / (t * log(1.0 + (exp(DISK_PLANCK_T / t) - 1.0) / b));
}

// The shift g of light from gas on a prograde circular orbit at Boyer-
// Lindquist radius r, received with momentum k at event x; −1 where no such
// orbit exists (inside the photon orbit) or the light is not received.
// u ∝ ∂_t + Ω ∂_φ with Bardeen, Press & Teukolsky's (1972, doi:10.1086/
// 151796) Ω = √M / (r^{3/2} + a√M): ∂_t and ∂_φ are the Killing vectors of
// both Boyer-Lindquist and Kerr-Schild coordinates, ∂_φ = −y ∂_x + x ∂_y in
// the Cartesian chart, so u needs only the metric at x. The orbit turns the
// way the hole spins, the sign of a (+φ without spin).
fn disk_shift(x: vec4f, k: vec4f, r: f32, m: f32, a: f32) -> f32 {
    let g = metric_at(x).g;
    let phi = vec4f(0.0, -x.z, x.y, 0.0);
    let t = vec4f(1.0, 0.0, 0.0, 0.0);
    // From the spin's sign, not from g_tφ, which rounds to 0 in f32 for a
    // tiny spin and would turn the gas either way from pixel to pixel.
    let sense = select(1.0, -1.0, a < 0.0);
    let root_m = sqrt(m);
    let omega = sense * root_m / (r * sqrt(r) + abs(a) * root_m);
    let v = t + omega * phi;
    let norm2 = -dot(v, g * v);
    if (!(norm2 > 0.0)) {
        return -1.0;
    }
    let ku = dot(k, g * v) / sqrt(norm2);
    if (!(ku > 0.0)) {
        return -1.0;
    }
    return 1.0 / ku;
}

// The disk's emission at p (radius r), about 1 at its inner edge. `blur` is
// the radial width, in units of M, one pixel covers there: streaks
// narrower than it fade to their mean instead of flickering.
fn disk_emission(p: vec3f, r: f32, m: f32, blur: f32) -> f32 {
    let r_in = render.disk.x;
    let r_out = render.disk.y;
    // Soft edges: the inner one over a few per cent of its radius, outside
    // it (inside lie no orbits the validator allows), the outer one over the
    // disk's outer half, so the disk thins out into space.
    let inner = smoothstep(r_in, r_in * 1.09, r);
    let outer = 1.0 - smoothstep(mix(r_in, r_out, 0.25), r_out, r);
    let profile = pow(r_in / max(r, r_in), 1.8);
    // Streaks sheared along the orbits into a trailing spiral, sampled on a
    // cylinder so they join up all the way round.
    let q = r / m;
    let turn = atan2(p.y, p.x) + 9.0 / sqrt(q);
    let ring = vec2f(cos(turn), sin(turn));
    let lanes = mix(fbm(vec3f(ring * 1.7, q * 1.9)), 0.5, smoothstep(0.15, 0.5, blur));
    let fine = mix(value_noise(vec3f(ring * 3.3, q * 8.0) + vec3f(4.1, 7.7, 2.3)), 0.5, smoothstep(0.04, 0.14, blur));
    let density = 0.15 + 0.85 * smoothstep(0.25, 0.8, 0.62 * lanes + 0.38 * fine);
    return inner * outer * profile * density;
}

fn disk_glow(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, sums: vec2f) -> vec2f {
    if (render.disk_look == DISK_NONE) {
        return sums;
    }
    // Half-open sides, so a step ending exactly on the plane counts once.
    if ((x0.w >= 0.0) == (x1.w >= 0.0)) {
        return sums;
    }
    // A camera exactly in the plane (the "Edge on" preset puts it at z = 0)
    // is not seen crossing it: without this, every ray leaving it downward
    // would count the disk at the camera's own place, and the lower half of
    // the picture would glow evenly. A ray's first step starts at the camera.
    if (x0.w == 0.0 && all(x0.yzw == render.origin.yzw)) {
        return sums;
    }
    let s = x0.w / (x0.w - x1.w);
    let x = mix(x0, x1, s);
    let p = x.yzw;
    let hole = disk_hole();
    // On the plane z = 0 a Kerr-Schild point lies at x² + y² = r² + a².
    let r = sqrt(max(dot(p.xy, p.xy) - hole.y * hole.y, 0.0));
    if (r < render.disk.x || r > render.disk.y) {
        return sums;
    }
    if (render.disk_look == DISK_RADIO) {
        let g = disk_shift(x, mix(k0, k1, s), r, hole.x, hole.y);
        if (!(g > 0.0)) {
            return sums;
        }
        // The same soft inner edge as the blackbody sheet's.
        let r_in = render.disk.x;
        let rise = smoothstep(r_in, r_in * 1.09, r);
        let fade = 1.0 - smoothstep(mix(r_in, render.disk.y, 0.5), render.disk.y, r);
        let g2 = g * g;
        return vec2f(sums.x + rise * fade * pow(r_in / r, DISK_RADIO_FALLOFF) * g2 * g2, sums.y);
    }
    // A pixel's footprint on the plane, in M: its angle at the camera's
    // distance, stretched by how obliquely the step meets the plane.
    let chord = x1.yzw - x0.yzw;
    let slope = abs(chord.z) / max(length(chord), 1e-30);
    let blur = env_pixel_width(p) / max(slope, 1e-3) / hole.x;
    let emission = disk_emission(p, r, hole.x, blur);
    // Light per unit of emission: none where no orbit is received, but the
    // gas still hides what lies behind it.
    var brightness = 1.0;
    if (render.disk_look == DISK_SHIFTED) {
        let g = disk_shift(x, mix(k0, k1, s), r, hole.x, hole.y);
        brightness = select(0.0, disk_brightness(g), g > 0.0);
    }
    let before = disk_sums_unpack(sums.y);
    let through = exp(-DISK_OPACITY * before.y);
    let seen = emission * through;
    return vec2f(sums.x + seen * brightness, disk_sums_pack(before + vec2f(seen, emission)));
}

fn disk_srgb_decode(c: vec3f) -> vec3f {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3f(2.4));
    return select(hi, lo, c <= vec3f(0.04045));
}

// The disk's summed light over what the ray ended on (see above).
fn disk_over(code: u32, c: vec3f, glow: vec2f) -> vec3f {
    if (render.disk_look == DISK_RADIO) {
        // Linear and unencoded: the telescope passes make the picture. Remove
        // the static camera's own gravitational blueshift (-g_tt)^2 (uniform
        // across every pixel, so peak normalisation cancels it at large
        // distances while keeping near-horizon cameras well below f16 max)
        // and clamp to finite f16 range. A failed ray has no light, only its
        // mark.
        let g_tt = max(-metric_at(render.origin).g[0][0], 0.0);
        let scaled = min(max(glow.x * g_tt * g_tt, 0.0), 65000.0);
        return select(vec3f(scaled, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), class_failed(code));
    }
    if (render.disk_look == DISK_NONE || class_failed(code)) {
        return c;
    }
    let sums = disk_sums_unpack(glow.y);
    if (!(sums.y > 0.0)) {
        return c;
    }
    let behind = disk_srgb_decode(c) * exp(-DISK_OPACITY * sums.y);
    if (!(glow.x > 0.0) || !(sums.x > 0.0)) {
        return srgb_encode(behind);
    }
    // The film look's gas is unshifted; the physical look's is coloured at
    // the shift whose brightness is the crossings' mean, weighted by the
    // emission the camera sees, exact for one.
    var g = 1.0;
    if (render.disk_look == DISK_SHIFTED) {
        g = disk_shift_of_brightness(glow.x / sums.x);
    }
    let colour = blackbody(clamp(render.disk.z * g, 1700.0, 25000.0));
    // Graded like the film's frames, which run from cream white through
    // peach to orange at one temperature: a 4500 K blackbody is a pale peach
    // on a D65 display, film stock (James et al. 2015 convolve with Kodak
    // 5245) saturates the faint gas to orange and washes the brightest out
    // to white. Narkowicz's fit of the ACES filmic curve on the luminance,
    // then a saturation that falls as the gas burns brighter; scaled, not
    // clipped, at the top, so no channel saturates on its own and turns the
    // orange yellow. The same grade in both looks, so the switch between
    // them shows only the shifts.
    let x = max(glow.x * DISK_EXPOSURE, 0.0);
    let l = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
    let saturation = mix(DISK_SATURATION_FAINT, DISK_SATURATION_BRIGHT, smoothstep(DISK_SATURATION_FADE, 1.0, l));
    let hue = max(mix(vec3f(1.0), colour / max(dot(colour, DISK_LUMA), 1e-6), saturation), vec3f(0.0));
    let lit = hue * l;
    let shown = lit / max(max(lit.r, max(lit.g, lit.b)), 1.0);
    return srgb_encode(min(behind + shown, vec3f(1.0)));
}
