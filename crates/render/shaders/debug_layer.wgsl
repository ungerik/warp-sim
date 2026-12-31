// warp-sim debug layer: draws a session's diagnostics texture (what each
// pixel's ray cost and how it ended, integrator.wgsl's `finish_with`) over the
// picture it belongs to, as colours. A pipeline of its own beside present.wgsl
// (debug_layer.rs), so a canvas that shows only the picture runs none of this.
//
// Steps and evaluations go through a logarithmic scale and the validation
// page's colour ramp; endings through one flat colour each. Texels are read,
// never blended: a class code has no average. A texel whose ray has not
// finished (class ACTIVE, the texture's zero) draws nothing.

@group(0) @binding(0) var diagnostics: texture_2d<u32>;

struct DebugLayer {
    // LAYER_*; which of the texel's numbers is shown.
    layer: u32,
    // How far the layer covers the picture: 0 not at all, 1 fully.
    opacity: f32,
    // The scale's ends: this many or fewer take the ramp's first colour,
    // this many or more its last.
    low: f32,
    high: f32,
    ramp: array<vec4f, RAMP_ANCHORS>,
    // By class code.
    endings: array<vec4f, ENDINGS>,
}
@group(0) @binding(1) var<uniform> debug: DebugLayer;

const RAMP_ANCHORS: u32 = 5u;
const ENDINGS: u32 = 14u;
const LAYER_STEPS: u32 = 0u;
const LAYER_EVALUATIONS: u32 = 1u;
const CLASS_ACTIVE: u32 = 0u;

struct Varyings {
    @builtin(position) position: vec4f,
    // (0, 0) at the image's top-left corner, (1, 1) at its bottom-right.
    @location(0) uv: vec2f,
}

@vertex
fn debug_vertex(@builtin(vertex_index) index: u32) -> Varyings {
    // Vertices (0, 0), (2, 0), (0, 2) in uv: a triangle covering the target.
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn ramp_colour(count: u32) -> vec3f {
    let value = clamp(f32(count), debug.low, debug.high);
    let t = log(value / debug.low) / log(debug.high / debug.low) * f32(RAMP_ANCHORS - 1u);
    let i = min(u32(t), RAMP_ANCHORS - 2u);
    return mix(debug.ramp[i].rgb, debug.ramp[i + 1u].rgb, t - f32(i));
}

@fragment
fn debug_fragment(in: Varyings) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(diagnostics));
    let texel = textureLoad(diagnostics, vec2u(min(in.uv * size, size - 1.0)), 0);
    if (texel.x == CLASS_ACTIVE) {
        discard;
    }
    var colour: vec3f;
    switch debug.layer {
        case LAYER_STEPS: { colour = ramp_colour(texel.y); }
        case LAYER_EVALUATIONS: { colour = ramp_colour(texel.z); }
        default: { colour = debug.endings[min(texel.x, ENDINGS - 1u)].rgb; }
    }
    return vec4f(colour * debug.opacity, debug.opacity);
}
