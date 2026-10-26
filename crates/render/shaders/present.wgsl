// warp-sim present pass: draws a session's progressive image (the integrator's
// rgba16float output) onto a target, the live canvas's surface texture on the
// web, one layer after another. One triangle covers the target; each fragment
// samples the image under it with the layer's sampler (nearest, so a target
// of the image's size gets the texels exactly; bilinear for a live render's
// preview, stretched over the target).
//
// The image holds sRGB values with alpha 1 where a ray has finished and the
// texture's zeroed (0, 0, 0, 0) where none has yet; the target is a non-sRGB
// format, so the values pass through unconverted. The output is
// premultiplied and blended over what is drawn already, so every pixel not
// traced yet shows the layer below, or, on a canvas composited over the
// figure's poster, the poster.

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

struct Varyings {
    @builtin(position) position: vec4f,
    // (0, 0) at the image's top-left corner, (1, 1) at its bottom-right.
    @location(0) uv: vec2f,
}

@vertex
fn present_vertex(@builtin(vertex_index) index: u32) -> Varyings {
    // Vertices (0, 0), (2, 0), (0, 2) in uv: a triangle covering the target.
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn present_fragment(in: Varyings) -> @location(0) vec4f {
    let texel = textureSample(image, image_sampler, in.uv);
    return vec4f(texel.rgb * texel.a, texel.a);
}
