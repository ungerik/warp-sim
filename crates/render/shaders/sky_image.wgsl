// warp-sim picture pass: paints a picture sky (render::Sky::Image) onto the
// pixels whose rays ended SKY. It follows sky_image_code.wgsl in a module of
// its own (render::shader::sky_image_source) and runs after each batch of
// rays has finished (render::sky_image).
//
//   integrator ──► pending texel: a colour (alpha 1), nothing yet (alpha 0)
//                  or a ray's exit direction (alpha SKY_IMAGE_PENDING)
//   this pass  ──► image texel: the colour as it is, or the picture where
//                  the direction points, filtered over the pixel's footprint
//
// The level of detail, per ray. A pixel's footprint on the sky is spanned by
// how far the exit direction moves from this pixel to the next one across
// and to the next one down, each the larger of the steps to its two sides
// (or the one side that is sky). The larger one, not their mean: where the
// picture folds back on itself, or where the direction jumps about at the
// edge of the shadow, the two sides' steps cancel in the mean and the pixel
// would be sampled as if it covered nothing.
//
//   a = larger of d(x+1, y) − d(x, y), d(x, y) − d(x−1, y);  b likewise in y
//
// a and b are differences of unit
// vectors in space, not of texture coordinates, so the panorama's seam and
// its poles do not disturb them. The projection's own derivative turns them
// into texture-coordinate gradients, and textureSampleGrad filters the
// picture's mip chain with those: trilinear, with up to 16 anisotropic taps
// along the longer axis. So a squeezed patch of sky is averaged, a stretched
// one is interpolated, and a patch squeezed one way and stretched the other
// (the arcs beside the Einstein ring) keeps its detail along the arc.
//
// Close to the edge of the shadow the direction turns by more than a
// radian from pixel to pixel: the gradients cover the whole picture, the
// sampler lands on the coarsest level, and the pixel shows the picture's
// mean colour. That is the true average of what the pixel sees, and it does
// not flicker when the camera moves.

struct SkyImageParams {
    // The rows this dispatch paints: `rows` of them from row `row`.
    row: u32,
    rows: u32,
    // The image's size in pixels.
    width: u32,
    height: u32,
    // Texture coordinates from panorama coordinates (u along the longitude,
    // v from the pole +z down): uv = (u · scale.x + offset.x,
    // (v − ½) · scale.y + ½). The panorama's are (1, 1) and (0, 0); an
    // ordinary photo spans half the longitudes at its own aspect ratio and
    // is repeated mirrored by its sampler.
    uv_scale: vec2f,
    uv_offset: vec2f,
}

@group(0) @binding(0) var pending: texture_2d<f32>;
@group(0) @binding(1) var resolved: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var picture: texture_2d<f32>;
@group(0) @binding(3) var picture_sampler: sampler;
@group(0) @binding(4) var<uniform> params: SkyImageParams;

const SKY_IMAGE_PI: f32 = 3.14159265;

// The exit direction of the pixel at p, and in .w whether it has one.
fn sky_image_neighbour(p: vec2i) -> vec4f {
    if (p.x < 0 || p.y < 0 || p.x >= i32(params.width) || p.y >= i32(params.height)) {
        return vec4f(0.0);
    }
    let texel = textureLoad(pending, p, 0);
    if (texel.a != SKY_IMAGE_PENDING) {
        return vec4f(0.0);
    }
    return vec4f(sky_image_decode(texel.rgb), 1.0);
}

// How far the direction moves per pixel along one image axis, from the
// neighbours before and after; .w is 0 when neither is sky.
fn sky_image_step(d: vec3f, before: vec4f, after: vec4f) -> vec4f {
    if (before.w > 0.0 && after.w > 0.0) {
        let next = after.xyz - d;
        let last = d - before.xyz;
        return vec4f(select(last, next, dot(next, next) >= dot(last, last)), 1.0);
    }
    if (after.w > 0.0) {
        return vec4f(after.xyz - d, 1.0);
    }
    if (before.w > 0.0) {
        return vec4f(d - before.xyz, 1.0);
    }
    return vec4f(0.0);
}

fn sky_image_srgb(c: vec3f) -> vec3f {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3f(0.0031308));
}

@compute @workgroup_size(8, 8)
fn resolve_sky_image(@builtin(global_invocation_id) gid: vec3u) {
    let at = vec2u(gid.x, params.row + gid.y);
    if (at.x >= params.width || gid.y >= params.rows || at.y >= params.height) {
        return;
    }
    let p = vec2i(at);
    let texel = textureLoad(pending, p, 0);
    if (texel.a == 0.0) {
        // Not traced yet: the image keeps what it shows.
        return;
    }
    if (texel.a != SKY_IMAGE_PENDING) {
        textureStore(resolved, p, texel);
        return;
    }
    let d = sky_image_decode(texel.rgb);
    let a = sky_image_step(d, sky_image_neighbour(p - vec2i(1, 0)), sky_image_neighbour(p + vec2i(1, 0)));
    let b = sky_image_step(d, sky_image_neighbour(p - vec2i(0, 1)), sky_image_neighbour(p + vec2i(0, 1)));

    // Longitude φ from +x towards +y, colatitude θ from +z, and the unit
    // vectors along which they grow. Seen from inside the sphere with +z
    // up, φ grows to the left, so the picture's u runs against it; u = ½,
    // the picture's centre, lies at φ = 90°, the direction +y.
    let sin_theta = max(length(d.xy), 1e-4);
    let phi = atan2(d.y, d.x);
    let theta = acos(clamp(d.z, -1.0, 1.0));
    let e_phi = vec3f(-d.y, d.x, 0.0) / sin_theta;
    let e_theta = vec3f(d.x * d.z, d.y * d.z, -sin_theta * sin_theta) / sin_theta;
    let u = 0.75 - phi / (2.0 * SKY_IMAGE_PI);
    let v = theta / SKY_IMAGE_PI;
    let uv = vec2f(u, v - 0.5) * params.uv_scale + params.uv_offset + vec2f(0.0, 0.5);

    // A pixel with no sky beside it on an axis covers an unknown patch: the
    // whole picture, to be safe.
    var ddx = vec2f(1.0, 0.0);
    var ddy = vec2f(0.0, 1.0);
    if (a.w > 0.0) {
        ddx = vec2f(-dot(a.xyz, e_phi) / (sin_theta * 2.0 * SKY_IMAGE_PI), dot(a.xyz, e_theta) / SKY_IMAGE_PI) * params.uv_scale;
    }
    if (b.w > 0.0) {
        ddy = vec2f(-dot(b.xyz, e_phi) / (sin_theta * 2.0 * SKY_IMAGE_PI), dot(b.xyz, e_theta) / SKY_IMAGE_PI) * params.uv_scale;
    }
    // Beyond one whole picture a gradient chooses the coarsest level
    // anyway; the clamp keeps the pole's 1/sin θ finite.
    ddx = clamp(ddx, vec2f(-4.0), vec2f(4.0));
    ddy = clamp(ddy, vec2f(-4.0), vec2f(4.0));
    let colour = textureSampleGrad(picture, picture_sampler, uv, ddx, ddy).rgb;
    textureStore(resolved, p, vec4f(sky_image_srgb(colour), 1.0));
}
