// warp-sim telescope view: what an array of radio dishes would show of a
// black hole's glowing gas (render::telescope, scene::Telescope).
//
// A telescope job's rays write the light they collected, a linear intensity
// in the red channel (green is 1 where the ray failed), into a texture of
// their own instead of the session's image. Each time every pixel has one
// more anti-aliasing sample, these passes turn it into the picture:
//
//   raw ──accumulate──► mean                       the mean of the samples
//                                                  so far
//   mean ──blur_x──► half ──blur_y──► blurred      the beam: a round Gaussian
//                                                  of standard deviation
//                                                  params.sigma pixels, as
//                                                  two 1-D passes
//   blurred ──row_peaks──► peaks[0 .. height)      each row's brightest pixel
//   peaks ──image_peak──► peaks[height]            the picture's brightest
//   blurred, peaks[height] ──colourise──► image    brightness / brightest on
//                                                  the false-colour scale,
//                                                  the scale bar on top
//
// The blur stands in for the instrument's resolution only. A real
// interferometer measures a sparse set of the picture's Fourier components
// and reconstructs an image from them (EHT Collaboration 2019, Paper IV,
// doi:10.3847/2041-8213/ab0e85); none of that is modelled.
//
// The colours are the "afmhot" scale radio images are usually shown in
// (black, red, orange, yellow, white), linear in brightness and normalised
// to the brightest pixel after blurring, as the published images are
// normalised to their own peak. Its values are display values, so they go
// into the image as they are, like the sRGB-encoded colours of every other
// scene.

struct TelescopeParams {
    width: u32,
    height: u32,
    // Taps on each side of the centre: ceil(3 sigma), 0 without a beam.
    radius: u32,
    // The scale bar's thickness in pixels.
    bar_thickness: u32,
    // The beam's standard deviation in pixels.
    sigma: f32,
    // The scale bar's length in pixels; 0 for none.
    bar_length: f32,
    // The scale bar's distance from the left and bottom edges in pixels.
    bar_margin: f32,
    // The anti-aliasing sample the raw texture holds, from 0.
    sample: u32,
}

@group(0) @binding(0) var<uniform> params: TelescopeParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> peaks: array<f32>;
@group(0) @binding(3) var dst: texture_storage_2d<rgba16float, write>;
// Each pixel's mean light and whether any of its rays failed: kept in f32,
// because the means of many samples would drift in the textures' f16.
@group(0) @binding(4) var<storage, read_write> means: array<vec2f>;

@compute @workgroup_size(8, 8)
fn accumulate(@builtin(global_invocation_id) id: vec3u) {
    if (id.x >= params.width || id.y >= params.height) {
        return;
    }
    let texel = textureLoad(src, id.xy, 0);
    let i = id.y * params.width + id.x;
    var mean = texel.rg;
    if (params.sample > 0u) {
        let before = means[i];
        mean = vec2f(mix(before.x, mean.x, 1.0 / f32(params.sample + 1u)), max(before.y, mean.y));
    }
    means[i] = mean;
    textureStore(dst, id.xy, vec4f(mean, 0.0, texel.a));
}

// The Gaussian's weight `offset` pixels from its centre (not normalised).
fn beam_weight(offset: i32) -> f32 {
    if (params.radius == 0u) {
        return 1.0;
    }
    let x = f32(offset) / params.sigma;
    return exp(-0.5 * x * x);
}

// One 1-D pass of the beam along `step` at texel p. Pixels outside the
// picture are dark sky; the weights are normalised over the whole kernel,
// so the picture's edge does not brighten. The failure mark (green) and the
// alpha, which marks traced pixels, are the centre's.
fn blur(p: vec2i, step: vec2i) -> vec4f {
    let size = vec2i(i32(params.width), i32(params.height));
    let radius = i32(params.radius);
    var sum = 0.0;
    var weights = 0.0;
    for (var i = -radius; i <= radius; i++) {
        let w = beam_weight(i);
        weights += w;
        let q = p + i * step;
        if (all(q >= vec2i(0)) && all(q < size)) {
            sum += w * textureLoad(src, q, 0).r;
        }
    }
    let centre = textureLoad(src, p, 0);
    return vec4f(sum / weights, centre.g, 0.0, centre.a);
}

@compute @workgroup_size(8, 8)
fn blur_x(@builtin(global_invocation_id) id: vec3u) {
    if (id.x >= params.width || id.y >= params.height) {
        return;
    }
    let p = vec2i(id.xy);
    textureStore(dst, p, blur(p, vec2i(1, 0)));
}

@compute @workgroup_size(8, 8)
fn blur_y(@builtin(global_invocation_id) id: vec3u) {
    if (id.x >= params.width || id.y >= params.height) {
        return;
    }
    let p = vec2i(id.xy);
    textureStore(dst, p, blur(p, vec2i(0, 1)));
}

// Row id.x's brightest pixel.
@compute @workgroup_size(64)
fn row_peaks(@builtin(global_invocation_id) id: vec3u) {
    if (id.x >= params.height) {
        return;
    }
    var peak = 0.0;
    for (var x = 0u; x < params.width; x++) {
        peak = max(peak, textureLoad(src, vec2u(x, id.x), 0).r);
    }
    peaks[id.x] = peak;
}

// The picture's brightest pixel, after the rows'.
@compute @workgroup_size(1)
fn image_peak() {
    var peak = 0.0;
    for (var y = 0u; y < params.height; y++) {
        peak = max(peak, peaks[y]);
    }
    peaks[params.height] = peak;
}

// What a pixel with a failed ray shows (magenta, which the scale lacks).
const TELESCOPE_FAILED: vec3f = vec3f(1.0, 0.0, 1.0);

// The "afmhot" colour scale at v in [0, 1].
fn telescope_colour(v: f32) -> vec3f {
    return clamp(vec3f(2.0 * v, 2.0 * v - 0.5, 2.0 * v - 1.0), vec3f(0.0), vec3f(1.0));
}

@compute @workgroup_size(8, 8)
fn colourise(@builtin(global_invocation_id) id: vec3u) {
    if (id.x >= params.width || id.y >= params.height) {
        return;
    }
    let p = vec2i(id.xy);
    let texel = textureLoad(src, p, 0);
    let peak = peaks[params.height];
    var v = 0.0;
    if (peak > 0.0 && peak < 1e30) {
        v = clamp(texel.r / peak, 0.0, 1.0);
    }
    var colour = telescope_colour(v);
    if (texel.g > 0.0) {
        // A ray that failed stays visible, as in every other scene.
        colour = TELESCOPE_FAILED;
    }
    var alpha = texel.a;
    // The scale bar: a white bar in the lower left corner (row 0 is the
    // picture's top).
    if (params.bar_length > 0.0) {
        let x = f32(id.x) + 0.5;
        let bottom = f32(params.height) - params.bar_margin;
        let y = f32(id.y) + 0.5;
        if (x >= params.bar_margin && x <= params.bar_margin + params.bar_length
            && y <= bottom && y >= bottom - f32(params.bar_thickness)) {
            colour = vec3f(1.0);
            alpha = 1.0;
        }
    }
    textureStore(dst, p, vec4f(colour, alpha));
}
