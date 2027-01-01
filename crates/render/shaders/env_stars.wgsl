// warp-sim environment module "stars": everything a ray that leaves the
// scene sees, for the scenes without ground (Demo 1, the validation scenes):
// the numbered grid of the validation figures and the showcase's star sky.
// Concatenated between the metric module and the integrator module by
// render::shader::integrator_source (docs/designs/s4-demo.md, decision D11 B).
//
// Environment interface. Every environment module declares
//
//   fn env_sky(d: vec3f, g: f32, pixel: f32) -> vec3f
//                                        the colour of a ray that ends SKY
//                                        leaving along the unit direction d
//                                        with frequency shift g = ω_obs/ω_emit
//                                        for a pixel spanning `pixel` radians
//   fn env_wormhole_sky(ray, far, pixel) the colour of a wormhole scene's
//       -> vec3f                         ray that ends SKY, or FAR_SKY when
//                                        `far`, in env_sky's place
//   fn env_wormhole_footprint(ray)       how far apart, in radians, two such
//       -> f32                           rays one pixel apart leave the mouth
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
// (density_map.wgsl). Its star sky goes through `stars_sky(d, g, pixel)`, which
// render::shader supplies: the plain star sky for still scenes, or the
// voyage piece (env_voyage.wgsl), compiled only for voyage jobs so its
// code costs the other scenes no registers.

// The environment interface: what a ray ending SKY shows, by RenderParams.sky.
fn env_sky(d: vec3f, g: f32, pixel: f32) -> vec3f {
    if (render.sky == SKY_STARS || render.sky == SKY_CAPTOR) {
        return stars_sky(d, g, pixel);
    }
    if (render.sky == SKY_IMAGE) {
        // Not a colour: the direction, for the picture pass to paint
        // (sky_image_code.wgsl); stars_pixel_alpha marks the texel.
        return sky_image_encode(d);
    }
    return sky_color(d) / 255.0;
}

// No wormhole in this environment's scenes.
fn env_wormhole_sky(ray: ptr<function, Ray>, far: bool, pixel: f32) -> vec3f {
    return vec3f(0.0);
}
fn env_wormhole_footprint(ray: ptr<function, Ray>) -> f32 { return 0.0; }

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

// The accretion disk (accretion_disk.wgsl), where the scene's hole has one.
fn env_glow(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, sums: vec2f) -> vec2f {
    return disk_glow(x0, k0, x1, k1, sums);
}

fn env_add_glow(code: u32, c: vec3f, glow: vec2f) -> vec3f {
    return disk_over(code, c, glow);
}

// A pixel's angle at the camera's distance.
fn env_pixel_width(p: vec3f) -> f32 {
    let pixel = 2.0 * render.tan_half_fov / f32(render.height);
    return length(p - render.origin.yzw) * pixel;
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
// The telescope view's samples follow the same R2 sequence, the first
// through the centre.
fn env_pixel(px: u32, py: u32) -> vec2f {
    if (render.disk_look == DISK_RADIO) {
        return fract(vec2f(0.5) + f32(batch.sample) * vec2f(0.7548776662, 0.5698402910));
    }
    return stars_pixel(px, py);
}

fn env_pixel_alpha(code: u32) -> f32 {
    return stars_pixel_alpha(code);
}

fn env_resolve(p: u32, code: u32, colour: vec3f) -> vec3f {
    return colour;
}
