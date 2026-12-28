// warp-sim environment module "stars": everything a ray that leaves the
// scene sees, for the scenes without ground (Demo 1, the validation scenes):
// the numbered grid of the validation figures and the showcase's star sky.
// Concatenated between the metric module and the integrator module by
// render::shader::integrator_source (docs/designs/s4-demo.md, decision D11 B).
//
// Environment interface. Every environment module declares
//
//   fn env_sky(d: vec3f, g: f32) -> vec3f
//                                        the colour of a ray that ends SKY
//                                        leaving along the unit direction d
//                                        with frequency shift g = ω_obs/ω_emit
//   fn env_hit(x0, x1: vec3f) -> EnvHit  the first surface on the chord
//                                        from x0 to x1, if any (EnvHit and
//                                        its codes are the integrator's)
//   fn env_shade(hit, p, d) -> vec3f     the colour of a surface hit at p by
//                                        a ray travelling along d (its work
//                                        bounded by the module's caps)
//   fn env_max_step(x, v: vec3f) -> f32  the longest chord a step from x
//                                        moving along v may take
//   fn env_sag() -> f32                  how far a chord env_hit tests may
//                                        stray from a curved step's path
//   fn env_pixel(px, py: u32) -> vec2f   where in pixel (px, py) its ray
//                                        goes, (0.5, 0.5) its centre
//   fn env_resolve(p, code: u32,         the texel colour of pixel p (row-
//       c: vec3f) -> vec3f               major) whose ray ended in class
//                                        `code` with colour c: c itself, or
//                                        the mean of the samples so far
//   fn env_glow(x0, k0, x1, k1, sums)   the ray's glow sums (Ray.glow,
//       -> vec2f                         Ray.glow_shift) after the step from
//                                        event x0 to x1 (momenta k0, k1):
//                                        the light glowing air (or a glowing
//                                        sheet) adds there, dimmed by what
//                                        lies in front of it
//   fn env_add_glow(code, c, glow)       colour c with a ray's summed glow
//       -> vec3f
//   fn env_shade_begin(i, hit, p, d)     true when the surface's shading
//       -> bool                          goes on in later dispatches, for
//                                        ray slot i (instead of env_shade)
//   fn env_shade_continue(i, budget)     that shading, within `budget`
//       -> ShadeStep                     right-hand-side evaluations
//
// and may read the integrator's `render` parameters (RenderParams). This
// one has no surfaces; the desert environment of Demo 6 (env_desert.wgsl)
// adds the ground, the hull and the sun behind the same interface. Its sky
// is the star-sky piece (sky_stars.wgsl), which render::shader puts before
// it; the Milky Way's density map is filled by a module of its own
// (density_map.wgsl). Its star sky goes through `stars_sky(d, g)`, which
// render::shader supplies: the plain star sky for still scenes, or the
// voyage piece (env_voyage.wgsl), compiled only for voyage jobs so its
// code costs the other scenes no registers.

// The environment interface: what a ray ending SKY shows, by RenderParams.sky.
fn env_sky(d: vec3f, g: f32) -> vec3f {
    if (render.sky == SKY_STARS || render.sky == SKY_CAPTOR) {
        return stars_sky(d, g);
    }
    return sky_color(d) / 255.0;
}

// No surfaces: every chord is clear, and steps are as long as the
// integrator's own cap allows.
fn env_hit(x0: vec3f, x1: vec3f) -> EnvHit {
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
}

fn env_hit_masked(x0: vec3f, x1: vec3f, mask: u32) -> EnvHit {
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
}

fn env_shade(hit: EnvHit, p: vec3f, d: vec3f) -> vec3f {
    return class_color(hit.code) / 255.0;
}

fn env_max_step(x: vec3f, v: vec3f) -> f32 {
    return 3.0e38;
}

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
// At the end (env_add_glow) the summed light is coloured as a blackbody at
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

fn env_glow(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, sums: vec2f) -> vec2f {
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
    // A pixel's footprint on the plane, in M: its angle at the camera's
    // distance, stretched by how obliquely the step meets the plane.
    let chord = x1.yzw - x0.yzw;
    let slope = abs(chord.z) / max(length(chord), 1e-30);
    let pixel = 2.0 * render.tan_half_fov / f32(render.height);
    let blur = length(p - render.origin.yzw) * pixel / max(slope, 1e-3) / hole.x;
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
fn env_add_glow(code: u32, c: vec3f, glow: vec2f) -> vec3f {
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

// No surfaces to shade later.
fn env_shade_begin(i: u32, hit: EnvHit, p: vec3f, d: vec3f) -> bool {
    return false;
}

fn env_shade_continue(i: u32, budget: u32) -> ShadeStep {
    return ShadeStep(true, CLASS_ACTIVE, vec3f(0.0), 0u);
}

fn env_shade_can_wait(i: u32) -> bool { return false; }
fn env_shade_wants_shadow(i: u32) -> bool { return false; }
fn env_shade_wants_reflect(i: u32) -> bool { return false; }
fn env_shade_shadow_done(i: u32) -> bool { return true; }
fn env_shade_shadow_lit(i: u32) -> bool { return false; }
fn env_shade_reflect_done(i: u32) -> bool { return true; }
fn env_shade_compatible(i: u32, anchor: u32) -> bool { return false; }
fn env_shade_seed_aim(i: u32, anchor: u32) {}
fn env_shade_set_shadow(i: u32, lit: bool) {}
fn env_shade_try_bilinear_reflect(i: u32, a00: u32, a10: u32, a01: u32, a11: u32, fx: f32, fy: f32) -> bool { return false; }
fn env_shade_finish_if_done(i: u32) -> ShadeStep {
    return ShadeStep(true, CLASS_ACTIVE, vec3f(0.0), 0u);
}

// Nothing to miss: a curved step is tested as one chord.
fn env_sag() -> f32 {
    return 3.0e38;
}

fn env_sag_at(p: vec3f) -> f32 {
    return 3.0e38;
}

fn env_step_can_hit_mask(x0: vec3f, x1: vec3f, sag: f32) -> u32 {
    return 0u;
}

fn env_step_can_hit(x0: vec3f, x1: vec3f, sag: f32) -> bool {
    return false;
}

// Where in pixel (px, py) its ray goes; still scenes trace the centre
// (0.5, 0.5) while voyage jobs apply R2 sub-pixel jitter across samples.
fn env_pixel(px: u32, py: u32) -> vec2f {
    return stars_pixel(px, py);
}

fn env_pixel_alpha(code: u32) -> f32 {
    return stars_pixel_alpha(code);
}

fn env_resolve(p: u32, code: u32, colour: vec3f) -> vec3f {
    return colour;
}
