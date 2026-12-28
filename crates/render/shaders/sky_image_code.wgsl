// warp-sim sky piece "picture sky, the code": how a ray that ends on a
// picture sky (render::Sky::Image) hands its exit direction to the pass that
// paints the picture (sky_image.wgsl). Both sides read this file: the stars
// environment writes the code into the image texel, the picture pass reads
// it back (render::shader).
//
// Why a code and not a colour. A photo has to be filtered over the patch of
// sky a pixel covers, and that patch is known only from the pixel's
// neighbours: near the edge of the shadow one pixel covers the whole sky
// many times over, elsewhere a fraction of a texel. A compute kernel has no
// screen-space derivatives, and its rays end in different dispatches, so a
// ray cannot ask its neighbours when it ends. It stores where it went
// instead, and a pass over the finished pixels does the asking.
//
// The image texture is rgba16float. Its three colour channels hold the unit
// direction as 36 bits: the octahedral map takes the sphere to the square
// [0, 1]², each coordinate is rounded to 18 bits, and the 36 bits are cut
// into three 12-bit numbers stored as the integers −2048 … 2047, which a
// 16-bit float holds exactly. The direction comes back to about 1e-5 rad,
// a hundredth of a texel of an 8192-texel panorama. Alpha tells the texel
// apart from a colour (SKY_IMAGE_PENDING).

// The alpha of a texel that holds a direction, not a colour. A finished
// colour has alpha 1, an untraced texel alpha 0.
const SKY_IMAGE_PENDING: f32 = 0.75;

// Steps of each octahedral coordinate: 2¹⁸ − 1.
const SKY_IMAGE_STEPS: f32 = 262143.0;

fn sky_image_sign(v: vec2f) -> vec2f {
    return select(vec2f(-1.0), vec2f(1.0), v >= vec2f(0.0));
}

// The code of the unit direction d.
fn sky_image_encode(d: vec3f) -> vec3f {
    var p = d.xy / (abs(d.x) + abs(d.y) + abs(d.z));
    if (d.z < 0.0) {
        p = (vec2f(1.0) - abs(p.yx)) * sky_image_sign(p);
    }
    let q = vec2u(round(clamp(p * 0.5 + vec2f(0.5), vec2f(0.0), vec2f(1.0)) * SKY_IMAGE_STEPS));
    let a = q.x >> 6u;
    let b = ((q.x & 63u) << 6u) | (q.y >> 12u);
    let c = q.y & 4095u;
    return vec3f(f32(a), f32(b), f32(c)) - vec3f(2048.0);
}

// The unit direction a code stands for.
fn sky_image_decode(code: vec3f) -> vec3f {
    let n = vec3u(round(code + vec3f(2048.0)));
    let q = vec2u((n.x << 6u) | (n.y >> 6u), ((n.y & 63u) << 12u) | n.z);
    let p = vec2f(q) / SKY_IMAGE_STEPS * 2.0 - vec2f(1.0);
    let z = 1.0 - abs(p.x) - abs(p.y);
    let fold = max(-z, 0.0);
    return normalize(vec3f(p - sky_image_sign(p) * fold, z));
}
