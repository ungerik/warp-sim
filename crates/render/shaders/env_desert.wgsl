// warp-sim environment module "desert": the ground, the craft's hull, the
// sun and the sky of Showcase Demo 6, the S4 hover test
// (docs/designs/s4-demo.md). Concatenated between the metric module and the
// integrator module by render::shader::integrator_source (decision D11 B),
// in place of the stars environment.
//
// Environment interface (see env_stars.wgsl):
//
//   fn env_sky(d: vec3f) -> vec3f        the colour of a ray that ends SKY
//                                        leaving along the unit direction d
//   fn env_hit(x0, x1: vec3f) -> EnvHit  the first surface on the chord
//                                        from x0 to x1, if any
//   fn env_shade(hit, p, d) -> vec3f     the colour of a surface hit at p by
//                                        a ray travelling along d
//   fn env_max_step(x, v) -> f32         the longest chord a step from x
//                                        moving along v may take
//   fn env_sag() -> f32                  how far a chord env_hit tests may
//                                        stray from a curved step's path
//   fn env_pixel(px, py: u32) -> vec2f   where in the pixel the ray goes
//   fn env_resolve(p, code, c) -> vec3f  the mean of the pixel's samples
//
// Colours are sRGB values / 255 like the stars' (the image texture's
// contract), from linear radiance through an exposure and a filmic curve.
//
// Coordinates are metres, x east, y north, z up, the origin on the ground
// under the craft. Everything this module draws is at rest in flat space,
// and its secondary rays (the shadow ray towards the sun, the hull's
// reflection) are straight lines (decision D8 A: "lighting: flat space").
//
// The ground (render::environment::terrain, whose height rule this module
// mirrors in f32): nested height grids, finest first, each blended into
// the next coarser one across a band at its edge, a plain beyond the
// coarsest, all lowered by the planet's curvature. A chord is split where it
// crosses the grids' boxes and each stretch is marched in the finest grid
// holding it, over that grid's maximum pyramid (Tevs, Ihrke and Seidel
// 2008, doi:10.1145/1342250.1342279), from the level the stretch's length
// calls for: a node whose highest ground lies below the chord inside it is
// skipped whole; in a cell the crossing is bracketed and bisected.
//
// The sky: Hillaire's 2020 model (doi:10.1111/cgf.14050) through its
// tables (atmosphere.wgsl, render::environment::atmosphere): the sky a ray
// leaves into is read from the revision's sky-view table, and the haze
// between the camera and a surface is marched through the transmittance and
// multi-scattering tables (aerial perspective). The sunlight reaching the
// ground, the sky's light on a level surface and the exposure come from the
// CPU per revision (render::environment::sky).
//
// Work. Every march, sphere trace and plant walk counts its iterations in
// `work` and stops at a cap: in env_hit it then reports how far the chord is
// known clear, so the integrator resumes there on its next dispatch
// (decision R13, D24 A); the shadow ray at a hit marches its hull and ground
// within SHADOW_MARCH_CAP and each plant walk within SHADOW_PLANT_CAP, and
// one that runs out counts as shadowed: a shading, the ray's last act, is
// bounded by them.

const SITE_PAPOOSE: u32 = 0u;
const SITE_ARIZONA: u32 = 1u;
// DesertParams.flags.
const DESERT_HULL: u32 = 1u;
const DESERT_DOORS_OPEN: u32 = 2u;
const DESERT_DOORS: u32 = 4u;

// Height grids at most: three measured grids and the door patch
// (render::environment::MAX_LAYERS).
const MAX_LAYERS: u32 = 4u;

const PLANET_RADIUS: f32 = 6360000.0;
const PI: f32 = 3.14159265;

// March iterations env_hit may spend on one chord's ground and on each of
// its two plant walks, and the shadow ray on its hull and ground and on each
// of its plant walks (a few metres high, so a short stretch).
const ENV_MARCH_CAP: u32 = 768u;
const PLANT_WALK_CAP: u32 = 256u;
const SHADOW_MARCH_CAP: u32 = 512u;
const SHADOW_PLANT_CAP: u32 = 96u;
// The longest step near the ground in flat space: one chord's march stays
// bounded.
const ENV_MAX_STEP: f32 = 2000.0;

// One height grid, mirrored by render::layout::TerrainLayer.
struct TerrainLayer {
    // x of the westmost column of samples, y of the northmost row.
    west: f32,
    north: f32,
    cell: f32,
    // Width of the band at the edge across which the heights blend into
    // the next coarser grid's (or the plain's).
    band: f32,
    columns: u32,
    rows: u32,
    // Levels of its maximum pyramid.
    levels: u32,
    _pad: u32,
}

// Per-revision parameters, mirrored by render::layout::DesertParams.
struct DesertParams {
    layers: array<TerrainLayer, MAX_LAYERS>,
    // Unit vector towards the sun.
    sun: vec4f,
    // Sunlight reaching the scene, and the sky's light on a level surface
    // (irradiance), in units of the sunlight above the atmosphere.
    sun_light: vec4f,
    sky_light: vec4f,
    // The hull's frame: its origin (the centre of its lowest point) with
    // 1/scale in w, and its axes.
    hull_origin: vec4f,
    hull_x: vec4f,
    hull_y: vec4f,
    hull_z: vec4f,
    // The door row (render::environment::DoorRow): its south end (x, y),
    // floor and door height; its direction (x, y), the face's slope (tan)
    // and the header's height; its length and the yard's depth.
    door_start: vec4f,
    door_axes: vec4f,
    door_size: vec4f,
    layer_count: u32,
    site: u32,
    seed: u32,
    flags: u32,
    // Height of the plain beyond the grids and of the highest ground, before
    // the curvature, in metres above z = 0.
    base: f32,
    top: f32,
    // Height of z = 0 above the planet's surface, in metres.
    altitude: f32,
    exposure: f32,
}

@group(2) @binding(0) var<uniform> desert: DesertParams;
@group(2) @binding(1) var terrain_heights: texture_2d_array<f32>;
@group(2) @binding(2) var terrain_max: texture_2d_array<f32>;

// Anti-aliasing: the mean of each pixel's samples so far, linear RGB in
// [0, 1] as 16-bit fractions; the sample a batch traces is the
// integrator's batch.sample.
@group(2) @binding(3) var<storage, read_write> accumulated: array<vec2u>;

// ---- Anti-aliasing ----
//
// The image is refined while the camera rests: sample 0 goes through every
// pixel's centre, sample k through the k-th point of the R2 sequence
// (Roberts 2018) started there, the same for every pixel, every run and
// every machine, so a still and the live canvas agree byte for byte. Each
// texel shows the mean of its samples so far, averaged in linear light; a
// sample that failed (a flag class) is kept, beside the mean, and the texel
// shows its flag whatever the other samples did.

fn env_pixel(px: u32, py: u32) -> vec2f {
    return fract(vec2f(0.5) + f32(batch.sample) * vec2f(0.7548776662, 0.5698402910));
}

fn srgb_decode(c: vec3f) -> vec3f {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3f(2.4));
    return select(hi, lo, c <= vec3f(0.04045));
}

fn env_resolve(p: u32, code: u32, colour: vec3f) -> vec3f {
    var mean = srgb_decode(colour);
    // The failed class kept for the pixel, in the high half of y.
    var failed = select(0u, code, class_failed(code));
    if (batch.sample > 0u) {
        let a = accumulated[p];
        let before = vec3f(unpack2x16unorm(a.x), unpack2x16unorm(a.y).x);
        mean = before + (mean - before) / f32(batch.sample + 1u);
        if (failed == 0u) {
            failed = a.y >> 16u;
        }
    }
    accumulated[p] = vec2u(pack2x16unorm(mean.xy), (pack2x16unorm(vec2f(mean.z, 0.0)) & 0xffffu) | (failed << 16u));
    if (failed != 0u) {
        return class_color(failed) / 255.0;
    }
    return srgb_encode(mean);
}

// ---- Noise ----

fn hash_u32(v: u32) -> u32 {
    var h = v * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return (h >> 22u) ^ h;
}

fn hash2(i: vec2i, salt: u32) -> f32 {
    let h = hash_u32(bitcast<u32>(i.x) ^ hash_u32(bitcast<u32>(i.y) ^ hash_u32(salt ^ desert.seed)));
    return f32(h >> 8u) / 16777216.0;
}

// Value noise in [0, 1] with a smooth fade.
fn noise2(p: vec2f, salt: u32) -> f32 {
    let i = vec2i(floor(p));
    let f = p - floor(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i, salt);
    let b = hash2(i + vec2i(1, 0), salt);
    let c = hash2(i + vec2i(0, 1), salt);
    let d = hash2(i + vec2i(1, 1), salt);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Three octaves around wavelength 1 / `frequency`, in [0, 1].
fn fbm2(p: vec2f, frequency: f32, salt: u32) -> f32 {
    var sum = 0.0;
    var amplitude = 0.5;
    var q = p * frequency;
    for (var k = 0u; k < 3u; k++) {
        sum += amplitude * noise2(q, salt + k);
        q = q * 2.03 + vec2f(17.0, 31.0);
        amplitude *= 0.5;
    }
    return sum / 0.875;
}

// ---- The ground: the height rule ----

fn layer_texel(l: u32, i: i32, j: i32) -> f32 {
    return textureLoad(terrain_heights, vec2i(i, j), i32(l), 0).x;
}

// Bilinear height of layer l at (x, y), clamped to its edge outside it.
fn layer_bilinear(l: u32, x: f32, y: f32) -> f32 {
    let layer = desert.layers[l];
    let gx = clamp((x - layer.west) / layer.cell, 0.0, f32(layer.columns - 1u));
    let gy = clamp((layer.north - y) / layer.cell, 0.0, f32(layer.rows - 1u));
    let i = min(i32(floor(gx)), i32(layer.columns) - 2);
    let j = min(i32(floor(gy)), i32(layer.rows) - 2);
    let fx = gx - f32(i);
    let fy = gy - f32(j);
    let h00 = layer_texel(l, i, j);
    let h10 = layer_texel(l, i + 1, j);
    let h01 = layer_texel(l, i, j + 1);
    let h11 = layer_texel(l, i + 1, j + 1);
    let top = h00 + (h10 - h00) * fx;
    let bottom = h01 + (h11 - h01) * fx;
    return top + (bottom - top) * fy;
}

fn layer_east(layer: TerrainLayer) -> f32 {
    return layer.west + f32(layer.columns - 1u) * layer.cell;
}

fn layer_south(layer: TerrainLayer) -> f32 {
    return layer.north - f32(layer.rows - 1u) * layer.cell;
}

// Distance from (x, y) to layer l's nearest edge (negative outside).
fn layer_inset(l: u32, x: f32, y: f32) -> f32 {
    let layer = desert.layers[l];
    return min(min(x - layer.west, layer_east(layer) - x), min(layer.north - y, y - layer_south(layer)));
}

// Layer l's height blended across its band, before the curvature.
fn layer_height(l: u32, x: f32, y: f32) -> f32 {
    let fine = layer_bilinear(l, x, y);
    let w = clamp(layer_inset(l, x, y) / desert.layers[l].band, 0.0, 1.0);
    if (w >= 1.0) {
        return fine;
    }
    var coarse = desert.base;
    if (l + 1u < desert.layer_count) {
        coarse = layer_bilinear(l + 1u, x, y);
    }
    return coarse + (fine - coarse) * w;
}

fn curvature(x: f32, y: f32) -> f32 {
    return (x * x + y * y) / (2.0 * PLANET_RADIUS);
}

// The finest layer holding (x, y), or layer_count for the plain.
fn terrain_layer(x: f32, y: f32) -> u32 {
    for (var l = 0u; l < desert.layer_count; l++) {
        if (layer_inset(l, x, y) >= 0.0) {
            return l;
        }
    }
    return desert.layer_count;
}

// The ground's height z at (x, y) (render::environment::Terrain::height).
fn terrain_height(x: f32, y: f32) -> f32 {
    let l = terrain_layer(x, y);
    var flat = desert.base;
    if (l < desert.layer_count) {
        flat = layer_height(l, x, y);
    }
    return flat - curvature(x, y);
}

// The ground's normal at (x, y), from central differences half a cell
// apart: the slope of the elevation data at its own resolution.
fn terrain_normal(x: f32, y: f32) -> vec3f {
    let l = terrain_layer(x, y);
    var e = 2.0;
    if (l < desert.layer_count) {
        e = 0.5 * desert.layers[l].cell;
    }
    let hx = terrain_height(x + e, y) - terrain_height(x - e, y);
    let hy = terrain_height(x, y + e) - terrain_height(x, y - e);
    return normalize(vec3f(-hx, -hy, 2.0 * e));
}

// ---- The ground: the march ----

// How a march over a chord p0 + t d, t ∈ [t_start, t_end], ended.
struct March {
    // Where the chord meets the ground, or how far it is known clear.
    t: f32,
    hit: bool,
    // False when the work cap ran out first.
    done: bool,
    // The stretch of the chord marched so far that may come within
    // PLANT_REACH of the ground, where plants can stand (empty: x > y).
    near: vec2f,
}

// How far above the ground a chord may meet a plant (the tallest, with room).
const PLANT_REACH: f32 = 16.5;
const NEAR_NONE: vec2f = vec2f(3.0e38, -3.0e38);

fn near_with(near: vec2f, ta: f32, tb: f32) -> vec2f {
    return vec2f(min(near.x, ta), max(near.y, tb));
}

// Height of the chord above layer l's ground at t.
fn ground_gap(l: u32, p0: vec3f, d: vec3f, t: f32) -> f32 {
    let p = p0 + t * d;
    if (in_hangar(p)) {
        return 1.0;
    }
    return p.z - (layer_height(l, p.x, p.y) - curvature(p.x, p.y));
}

// The first t in [ta, tb] where the chord reaches layer l's ground inside
// one cell, or 2 (no crossing): bracketed at four sub-steps, then bisected.
// The point returned lies just above the ground. Along a chord the bilinear
// ground is a parabola (and the curvature another), so the gap may dip below
// zero between two samples above it: the parabola through the samples at
// ta, the middle and tb finds the dip.
fn cell_crossing(l: u32, p0: vec3f, d: vec3f, ta: f32, tb: f32) -> f32 {
    var gaps: array<f32, 5>;
    gaps[0] = ground_gap(l, p0, d, ta);
    if (gaps[0] <= 0.0) {
        return ta;
    }
    var lo = ta;
    var hi = ta;
    for (var k = 1u; k <= 4u; k++) {
        let t = mix(ta, tb, f32(k) * 0.25);
        gaps[k] = ground_gap(l, p0, d, t);
        if (gaps[k] <= 0.0) {
            lo = mix(ta, tb, f32(k - 1u) * 0.25);
            hi = t;
            break;
        }
    }
    if (hi == ta) {
        // No sample below: the parabola's lowest point, if inside.
        let curve = gaps[0] - 2.0 * gaps[2] + gaps[4];
        if (curve <= 0.0) {
            return 2.0;
        }
        let u = clamp(0.5 * (gaps[0] - gaps[4]) / curve * 0.5 + 0.5, 0.0, 1.0);
        let t = mix(ta, tb, u);
        if (ground_gap(l, p0, d, t) > 0.0) {
            return 2.0;
        }
        lo = mix(ta, tb, floor(u * 4.0) * 0.25);
        hi = t;
    }
    for (var b = 0u; b < 14u; b++) {
        let mid = 0.5 * (lo + hi);
        if (ground_gap(l, p0, d, mid) > 0.0) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return lo;
}

// Marches the chord over layer l on [t_start, t_end] through its maximum
// pyramid, counting iterations in `work` up to `cap`.
fn march_layer(l: u32, p0: vec3f, d: vec3f, t_start: f32, t_end: f32, work: ptr<function, u32>, cap: u32) -> March {
    let layer = desert.layers[l];
    let inv = 1.0 / layer.cell;
    // The chord in the layer's sample coordinates: sample (i, j) at (i, j).
    let g0 = vec2f((p0.x - layer.west) * inv, (layer.north - p0.y) * inv);
    let gd = vec2f(d.x * inv, -d.y * inv);
    let cells = vec2i(i32(layer.columns) - 1, i32(layer.rows) - 1);
    let top = layer.levels - 1u;
    // A point on a node's edge belongs to the node the chord moves into.
    let bias = sign(gd) * 1e-3;
    // A short stretch (a step through a warp bubble's wall, half a metre)
    // starts at the level whose nodes are a few times its length: from the
    // top it would descend a level an iteration to reach the cells it
    // crosses. Every level bounds the ground, so where the march starts
    // changes no crossing, only the work and how tightly the stretch near
    // the ground is marked for the plants (finer nodes have lower bounds,
    // within the margin PLANT_REACH leaves over the tallest plant; 7% faster
    // on Demo 6, docs/performance.md).
    let span = length(gd) * (t_end - t_start);
    var level = min(top, u32(ceil(log2(max(span, 1.0)))) + 1u);
    var t = t_start;
    var near = NEAR_NONE;
    loop {
        if (t >= t_end) {
            break;
        }
        if (*work >= cap) {
            return March(t, false, false, near);
        }
        *work += 1u;
        let size = f32(1u << level);
        let g = g0 + t * gd + bias;
        let last = (cells - vec2i(1)) >> vec2u(level);
        let node = clamp(vec2i(floor(g / size)), vec2i(0), last);
        let lo = vec2f(node) * size;
        let hi = min(lo + size, vec2f(cells));
        var t_exit = t_end;
        if (gd.x > 0.0) {
            t_exit = min(t_exit, (hi.x - g0.x) / gd.x);
        } else if (gd.x < 0.0) {
            t_exit = min(t_exit, (lo.x - g0.x) / gd.x);
        }
        if (gd.y > 0.0) {
            t_exit = min(t_exit, (hi.y - g0.y) / gd.y);
        } else if (gd.y < 0.0) {
            t_exit = min(t_exit, (lo.y - g0.y) / gd.y);
        }
        if (!(t_exit > t)) {
            // Rounding left the chord on the node's far edge: nudge on.
            t_exit = min(t_end, t + 1e-6);
        }
        // The node's highest ground, lowered by the least curvature in it.
        let nearest = clamp(
            vec2f(0.0),
            vec2f(layer.west + lo.x * layer.cell, layer.north - hi.y * layer.cell),
            vec2f(layer.west + hi.x * layer.cell, layer.north - lo.y * layer.cell),
        );
        let bound = textureLoad(terrain_max, node, i32(l), i32(level)).x - dot(nearest, nearest) / (2.0 * PLANET_RADIUS);
        let z_low = min(p0.z + t * d.z, p0.z + t_exit * d.z);
        if (z_low > bound) {
            if (z_low - bound < PLANT_REACH) {
                near = near_with(near, t, t_exit);
            }
            t = t_exit;
            level = min(level + 1u, top);
            continue;
        }
        if (level > 0u) {
            level -= 1u;
            continue;
        }
        *work += 5u;
        near = near_with(near, t, t_exit);
        let crossing = cell_crossing(l, p0, d, t, t_exit);
        if (crossing <= t_exit) {
            return March(crossing, true, true, near);
        }
        t = t_exit;
        level = min(level + 1u, top);
    }
    return March(t_end, false, true, near);
}

// Where the chord on [ta, tb] reaches the plain z = base − (x² + y²)/2R,
// or 2.
fn plain_crossing(p0: vec3f, d: vec3f, ta: f32, tb: f32) -> f32 {
    let k = 1.0 / (2.0 * PLANET_RADIUS);
    // gap(t) = a t² + b t + c, the chord's height above the plain.
    let a = k * dot(d.xy, d.xy);
    let b = d.z + 2.0 * k * dot(p0.xy, d.xy);
    let c = p0.z - desert.base + k * dot(p0.xy, p0.xy);
    if (a * ta * ta + b * ta + c <= 0.0) {
        return ta;
    }
    let disc = b * b - 4.0 * a * c;
    if (disc < 0.0) {
        return 2.0;
    }
    // The smaller root, from the numerically stable pair q / a, c / q.
    let q = -0.5 * (b + select(-1.0, 1.0, b >= 0.0) * sqrt(disc));
    var t = 2.0;
    if (q != 0.0) {
        let r1 = c / q;
        if (r1 >= ta && r1 <= tb) {
            t = r1;
        }
    }
    if (a > 0.0) {
        let r0 = q / a;
        if (r0 >= ta && r0 <= tb) {
            t = min(t, r0);
        }
    }
    return t;
}

// The chord's interval inside layer l's box, within [lo, hi]; an empty one
// as (lo, lo).
fn box_interval(l: u32, p0: vec3f, d: vec3f, lo: f32, hi: f32) -> vec2f {
    let layer = desert.layers[l];
    let box_lo = vec2f(layer.west, layer_south(layer));
    let box_hi = vec2f(layer_east(layer), layer.north);
    var t0 = lo;
    var t1 = hi;
    for (var axis = 0u; axis < 2u; axis++) {
        if (d[axis] != 0.0) {
            let a = (box_lo[axis] - p0[axis]) / d[axis];
            let b = (box_hi[axis] - p0[axis]) / d[axis];
            t0 = max(t0, min(a, b));
            t1 = min(t1, max(a, b));
        } else if (p0[axis] < box_lo[axis] || p0[axis] > box_hi[axis]) {
            return vec2f(lo, lo);
        }
    }
    if (t0 > t1) {
        return vec2f(lo, lo);
    }
    return vec2f(t0, t1);
}

// The chord p0 + t d, t ∈ [0, 1], against the ground. The grids' boxes are
// nested, so the chord enters them in order and leaves them in reverse:
//
//   plain │ coarsest │ ... │ finest │ ... │ coarsest │ plain
//   0    a[n-1]    a[n-2] a[0]     b[0]  b[n-2]   b[n-1]   1
//
// and each stretch is marched in its own grid.
fn terrain_hit(p0: vec3f, d: vec3f, work: ptr<function, u32>, cap: u32) -> March {
    // Above every hill (the curvature only lowers the ground).
    let z_low = min(p0.z, p0.z + d.z);
    if (z_low > desert.top) {
        return March(1.0, false, true, select(NEAR_NONE, vec2f(0.0, 1.0), z_low - desert.top < PLANT_REACH));
    }
    var near = NEAR_NONE;
    let n = desert.layer_count;
    var a: array<f32, MAX_LAYERS + 1u>;
    var b: array<f32, MAX_LAYERS + 1u>;
    a[n] = 0.0;
    b[n] = 1.0;
    for (var k = 0u; k < n; k++) {
        let l = n - 1u - k;
        let interval = box_interval(l, p0, d, a[l + 1u], b[l + 1u]);
        a[l] = interval.x;
        b[l] = interval.y;
    }
    for (var k = 0u; k <= 2u * n; k++) {
        let l = u32(abs(i32(n) - i32(k)));
        var t0: f32;
        var t1: f32;
        if (k < n) {
            t0 = a[l];
            t1 = a[l - 1u];
        } else if (k == n) {
            t0 = a[0];
            t1 = b[0];
        } else {
            t0 = b[l - 1u];
            t1 = b[l];
        }
        if (!(t1 > t0)) {
            continue;
        }
        if (l == n) {
            // Plants may stand on the plain too (a scene with small grids);
            // the walk keeps to their range of the camera.
            near = near_with(near, t0, t1);
            *work += 1u;
            let t = plain_crossing(p0, d, t0, t1);
            if (t <= t1) {
                return March(t, true, true, near);
            }
            continue;
        }
        let m = march_layer(l, p0, d, t0, t1, work, cap);
        near = near_with(near, m.near.x, m.near.y);
        if (m.hit || !m.done) {
            return March(m.t, m.hit, m.done, near);
        }
    }
    return March(1.0, false, true, near);
}

// ---- The hull: Bob Lazar's Sport Model ----
//
// A solid of revolution about the hull's z axis, 16.08 m across and 4.88 m
// tall at scale 1 (docs/research/lazar-s4-optical-claims.md, D1; the
// documentary's renders for the proportions): a flat belly it rests on, the
// black insulation ring on the lowest ripple, a cone out to a thin rim, two
// ripples on the upper cone, a dome and a small waveguide on top
// (docs/research/s4-site-and-scene.md, section 4). Its distance function is
// the 2D profile's, rotated: sphere tracing finds the first hit.

// The profile (ρ, z) in metres, counter-clockwise from the belly's centre.
const HULL_PROFILE: array<vec2f, 16> = array<vec2f, 16>(
    vec2f(0.0, 0.0),
    vec2f(2.9, 0.0),
    vec2f(3.4, 0.2),
    vec2f(4.55, 0.6),
    vec2f(4.75, 0.82),
    vec2f(5.0, 0.86),
    vec2f(7.85, 1.43),
    vec2f(8.04, 1.53),
    vec2f(8.04, 1.65),
    vec2f(7.8, 1.76),
    vec2f(6.6, 2.12),
    vec2f(6.45, 2.32),
    vec2f(5.15, 2.68),
    vec2f(5.0, 2.88),
    vec2f(4.1, 3.12),
    vec2f(0.0, 3.12),
);
// The dome: a sphere through the profile's top corner (4.1, 3.12) and
// (0, 4.70), above z = 3.0.
const HULL_DOME_Z: f32 = -1.4096;
const HULL_DOME_R: f32 = 6.1096;
const HULL_DOME_FLOOR: f32 = 3.0;
// Edges are rounded by this much.
const HULL_ROUNDING: f32 = 0.03;
// A bounding sphere.
const HULL_CENTRE: vec3f = vec3f(0.0, 0.0, 2.44);
const HULL_RADIUS: f32 = 8.45;

// Signed distance to a closed polygon (the winding rule decides inside).
fn profile_sdf(p: vec2f) -> f32 {
    // A copy of the constant, indexed by the loop; a module-scope private
    // variable would stay live through the whole kernel instead.
    var profile = HULL_PROFILE;
    var d = dot(p - profile[0], p - profile[0]);
    var s = 1.0;
    var j = 15u;
    for (var i = 0u; i < 16u; i++) {
        let vi = profile[i];
        let vj = profile[j];
        let e = vj - vi;
        let w = p - vi;
        let q = w - e * clamp(dot(w, e) / dot(e, e), 0.0, 1.0);
        d = min(d, dot(q, q));
        let above = p.y >= vi.y;
        let below = p.y < vj.y;
        let left = e.x * w.y > e.y * w.x;
        if ((above && below && left) || (!above && !below && !left)) {
            s = -s;
        }
        j = i;
    }
    return s * sqrt(d);
}

// Signed distance to the hull in its own frame (a lower bound).
fn hull_sdf(q: vec3f) -> f32 {
    let p = vec2f(length(q.xy), q.z);
    var d = profile_sdf(p);
    let dome = max(length(p - vec2f(0.0, HULL_DOME_Z)) - HULL_DOME_R, HULL_DOME_FLOOR - p.y);
    d = min(d, dome);
    // The waveguide: a short post on the dome's top.
    let post = abs(p - vec2f(0.0, 4.72)) - vec2f(0.16, 0.16);
    d = min(d, length(max(post, vec2f(0.0))) + min(max(post.x, post.y), 0.0));
    return d - HULL_ROUNDING;
}

// A world point in the hull's frame.
fn hull_local(p: vec3f) -> vec3f {
    let r = p - desert.hull_origin.xyz;
    return vec3f(dot(desert.hull_x.xyz, r), dot(desert.hull_y.xyz, r), dot(desert.hull_z.xyz, r)) * desert.hull_origin.w;
}

// A direction in the hull's frame back in the world's.
fn hull_world_direction(v: vec3f) -> vec3f {
    return desert.hull_x.xyz * v.x + desert.hull_y.xyz * v.y + desert.hull_z.xyz * v.z;
}

// A sphere trace along a chord p0 + t d, t ∈ [0, 1]: where it meets the
// surface (or 2), and how far the chord is known clear (1 when the trace
// finished).
struct Trace {
    t: f32,
    clear: f32,
}

// The chord against the hull, in at most 80 steps.
fn hull_hit(p0: vec3f, d: vec3f, work: ptr<function, u32>) -> Trace {
    let miss = Trace(2.0, 1.0);
    if ((desert.flags & DESERT_HULL) == 0u) {
        return miss;
    }
    let q0 = hull_local(p0);
    let qd = vec3f(dot(desert.hull_x.xyz, d), dot(desert.hull_y.xyz, d), dot(desert.hull_z.xyz, d)) * desert.hull_origin.w;
    let len = length(qd);
    if (!(len > 0.0)) {
        return miss;
    }
    let u = qd / len;
    let c = q0 - HULL_CENTRE;
    let half_b = dot(c, u);
    let disc = half_b * half_b - (dot(c, c) - HULL_RADIUS * HULL_RADIUS);
    if (disc < 0.0) {
        return miss;
    }
    let root = sqrt(disc);
    var s = max(-half_b - root, 0.0);
    let s_end = min(-half_b + root, len);
    for (var k = 0u; k < 80u; k++) {
        if (s > s_end) {
            return miss;
        }
        *work += 1u;
        let dist = hull_sdf(q0 + s * u);
        if (dist < 2e-3) {
            return Trace(s / len, 1.0);
        }
        s += dist;
    }
    if (s > s_end) {
        return miss;
    }
    return Trace(2.0, s / len);
}

// The hull's highest point (its bounding sphere's), z.
fn hull_top() -> f32 {
    if ((desert.flags & DESERT_HULL) == 0u) {
        return -3.0e38;
    }
    let scale = 1.0 / desert.hull_origin.w;
    return desert.hull_origin.z + hull_world_direction(HULL_CENTRE).z * scale + HULL_RADIUS * scale;
}

fn hull_normal(p: vec3f) -> vec3f {
    let q = hull_local(p);
    let e = vec2f(2e-3, 0.0);
    let n = vec3f(
        hull_sdf(q + e.xyy) - hull_sdf(q - e.xyy),
        hull_sdf(q + e.yxy) - hull_sdf(q - e.yxy),
        hull_sdf(q + e.yyx) - hull_sdf(q - e.yyx),
    );
    return normalize(hull_world_direction(n));
}

// ---- Plants ----
//
// Hashed instances on two jittered grids, nothing stored (decision D6 A):
// shrubs (blackbrush, creosote, bursage) on a fine grid near the camera,
// Joshua trees on a coarse one farther out. A cell holds at most one plant,
// wholly inside it, so walking a chord's cells in order (Amanatides and
// Woo's grid traversal) finds the nearest plant first. A plant is looked at
// closely only when the chord passes over its footprint; then its base is
// put on the ground and its distance function sphere-traced. Plants stand
// off the playa, the door yard and the cut face; beyond their range they
// only darken the ground's albedo.

const MATERIAL_GROUND: u32 = 0u;
const MATERIAL_HULL: u32 = 1u;
const MATERIAL_SHRUB: u32 = 2u;
const MATERIAL_TRUNK: u32 = 3u;
const MATERIAL_LEAVES: u32 = 4u;
const MATERIAL_CACTUS: u32 = 5u;
const MATERIAL_HANGAR: u32 = 6u;

const SHRUB_CELL: f32 = 2.5;
const SHRUB_RANGE: f32 = 300.0;
const TREE_CELL: f32 = 14.0;
const TREE_RANGE: f32 = 2000.0;
// The tallest plant (a saguaro): chords higher above the ground pass over
// them all.
const PLANT_BAND: f32 = 11.0;
const PLANT_CELL_CAP: u32 = 200u;

struct Plant {
    // The centre of its foot on the ground.
    base: vec3f,
    // Of its bounding cylinder.
    radius: f32,
    height: f32,
    seed: u32,
    tree: bool,
}

struct PlantHit {
    // Where the chord meets the plant, or 2.
    t: f32,
    material: u32,
    normal: vec3f,
    // How far the chord is known clear of plants (3e38 when the walk
    // finished).
    clear: f32,
}

// No plant on the whole stretch. (A function: Metal refuses a struct
// constant at module scope as a global constructor.)
fn plant_miss() -> PlantHit {
    return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), 3.0e38);
}

fn unit_hash(seed: u32, k: u32) -> f32 {
    return f32(hash_u32(seed ^ (k * 0x9e3779b9u)) >> 8u) / 16777216.0;
}

fn capsule_sdf(q: vec3f, a: vec3f, b: vec3f, r: f32) -> f32 {
    let ab = b - a;
    let h = clamp(dot(q - a, ab) / dot(ab, ab), 0.0, 1.0);
    return length(q - a - ab * h) - r;
}

// Distance to a plant in its own frame (z up from its foot), and the
// material there.
fn plant_sdf(q: vec3f, plant: Plant) -> vec2f {
    let s = plant.seed;
    let h = plant.height;
    if (!plant.tree) {
        // A shrub: three low, overlapping clumps, ragged at their edge and
        // twiggy at their surface.
        let r = plant.radius;
        var d = 1e9;
        for (var k = 0u; k < 3u; k++) {
            let a = 2.0 * PI * (f32(k) / 3.0 + 0.3 * unit_hash(s, k));
            let off = vec3f(cos(a), sin(a), 0.0) * r * 0.4 * unit_hash(s, k + 3u);
            let c = vec3f(off.xy, h * (0.25 + 0.15 * unit_hash(s, k + 6u)));
            let rk = r * (0.5 + 0.2 * unit_hash(s, k + 9u));
            let dk = length((q - c) * vec3f(1.0, 1.0, r / h)) - rk;
            // Smooth union.
            let m = clamp(0.5 + 0.5 * (d - dk) / (0.4 * r), 0.0, 1.0);
            d = mix(d, dk, m) - 0.4 * r * m * (1.0 - m);
        }
        let w = q / r;
        let lumps = sin(w.x * 7.0 + f32(s & 15u)) * sin(w.y * 6.0) * sin(w.z * 9.0 + 1.0);
        let twigs = sin(q.x * 53.0) * sin(q.y * 47.0) * sin(q.z * 59.0);
        return vec2f(d + r * (0.16 * lumps + 0.07 * twigs), f32(MATERIAL_SHRUB));
    }
    if (desert.site == SITE_ARIZONA) {
        // A saguaro: a ribbed column with up to three arms that turn up.
        let r = 0.26 + 0.1 * unit_hash(s, 1u);
        let ribs = 1.0 + 0.07 * cos(atan2(q.y, q.x) * 14.0);
        var d = capsule_sdf(q, vec3f(0.0), vec3f(0.0, 0.0, h - r), r * ribs);
        let arms = hash_u32(s) % 4u;
        for (var k = 0u; k < arms; k++) {
            let a = 2.0 * PI * (f32(k) / 3.0 + 0.2 * unit_hash(s, 10u + k));
            let out = vec3f(cos(a), sin(a), 0.0) * (0.7 + 0.4 * unit_hash(s, 20u + k));
            let low = h * (0.35 + 0.25 * unit_hash(s, 30u + k));
            let elbow = vec3f(out.xy, low + 0.35);
            let top = vec3f(out.xy, min(low + 1.5 + 2.0 * unit_hash(s, 40u + k), h - 0.4));
            let ra = 0.7 * r;
            d = min(d, capsule_sdf(q, vec3f(0.0, 0.0, low), elbow, ra));
            d = min(d, capsule_sdf(q, elbow, top, ra * ribs));
        }
        return vec2f(d, f32(MATERIAL_CACTUS));
    }
    // A Joshua tree: a trunk forking into two to four arms, each ending in
    // a spiky cluster of leaves.
    let fork = h * (0.42 + 0.15 * unit_hash(s, 1u));
    var trunk = capsule_sdf(q, vec3f(0.0), vec3f(0.0, 0.0, fork), 0.16 + 0.06 * unit_hash(s, 2u));
    var leaves = 1e9;
    let arms = 2u + hash_u32(s) % 3u;
    let reach = h - fork - 0.55;
    for (var k = 0u; k < arms; k++) {
        let a = 2.0 * PI * (f32(k) / f32(arms) + 0.25 * unit_hash(s, 10u + k));
        let tilt = 0.35 + 0.5 * unit_hash(s, 20u + k);
        let up = reach * (0.75 + 0.25 * unit_hash(s, 30u + k));
        let dir = vec3f(cos(a) * sin(tilt), sin(a) * sin(tilt), cos(tilt));
        let start = vec3f(0.0, 0.0, fork);
        let end = start + dir * (up / cos(tilt));
        trunk = min(trunk, capsule_sdf(q, start, end, 0.1));
        let c = end + dir * 0.18;
        let v = q - c;
        let lr = 0.36 + 0.12 * unit_hash(s, 40u + k);
        let spikes = abs(sin(v.x * 31.0) * sin(v.y * 27.0) * sin(v.z * 29.0));
        leaves = min(leaves, length(v * vec3f(1.0, 1.0, 0.8)) - lr * (0.65 + 0.6 * sqrt(spikes)));
    }
    if (trunk < leaves) {
        return vec2f(trunk, f32(MATERIAL_TRUNK));
    }
    return vec2f(leaves, f32(MATERIAL_LEAVES));
}

// The plant cell ij of its grid might hold, before its foot is put on the
// ground: whether one stands there at all, and its footprint.
fn plant_candidate(ij: vec2i, tree: bool) -> Plant {
    var cell = SHRUB_CELL;
    var salt = 101u;
    // The chance a plant stands in the densest patch: the patch's own
    // chance below scales it by the cluster's noise.
    var densest = 0.7;
    if (tree) {
        cell = TREE_CELL;
        salt = 202u;
        densest = select(0.12, 0.3, desert.site == SITE_ARIZONA);
    }
    let seed = hash_u32(bitcast<u32>(ij.x) ^ hash_u32(bitcast<u32>(ij.y) ^ hash_u32(salt ^ desert.seed)));
    let roll = unit_hash(seed, 8u);
    // A roll no patch's chance reaches: no plant, before the costlier noise.
    if (roll >= densest) {
        return Plant(vec3f(0.0, 0.0, -1e9), 0.0, 0.0, seed, tree);
    }
    let corner = vec2f(ij) * cell;
    // Denser in patches tens of metres across.
    let cluster = noise2((corner + 0.5 * cell) / 40.0, salt + 7u);
    var chance = densest * smoothstep(0.2, 0.7, cluster);
    var height = 0.22 + 0.5 * unit_hash(seed, 3u) * unit_hash(seed, 4u);
    var radius = height * (1.0 + 0.7 * unit_hash(seed, 5u));
    if (tree && desert.site == SITE_ARIZONA) {
        // Saguaros: columns 4 to 10 m tall, arms out to 1.1 m.
        chance = densest * smoothstep(0.2, 0.7, cluster);
        height = 4.0 + 6.0 * unit_hash(seed, 3u);
        radius = 1.5;
    } else if (tree) {
        chance = densest * smoothstep(0.3, 0.75, cluster);
        height = 3.0 + 4.0 * unit_hash(seed, 3u);
        // Arms tilt at most 0.85 rad: they reach (height − fork) · tan.
        radius = 0.6 * height + 0.7;
    }
    let jitter = vec2f(unit_hash(seed, 6u), unit_hash(seed, 7u));
    let centre = corner + radius + jitter * (cell - 2.0 * radius);
    let exists = roll < chance;
    return Plant(vec3f(centre, select(-1e9, 0.0, exists)), radius, height, seed, tree);
}

// The chord p0 + t d against the plant of one cell on [ta, tb], until the
// work reaches `cap`.
fn plant_cell_hit(ij: vec2i, tree: bool, p0: vec3f, d: vec3f, ta: f32, tb: f32, work: ptr<function, u32>, cap: u32) -> PlantHit {
    let miss = plant_miss();
    var plant = plant_candidate(ij, tree);
    if (plant.base.z < -1e8) {
        return miss;
    }
    // The chord's stretch over the plant's footprint.
    let c = plant.base.xy;
    let dxy = dot(d.xy, d.xy);
    var t0 = ta;
    var t1 = tb;
    if (dxy > 0.0) {
        let tc = dot(c - p0.xy, d.xy) / dxy;
        let off = p0.xy + tc * d.xy - c;
        let gap = plant.radius * plant.radius - dot(off, off);
        if (gap < 0.0) {
            return miss;
        }
        let half = sqrt(gap / dxy);
        t0 = max(t0, tc - half);
        t1 = min(t1, tc + half);
    } else if (length(p0.xy - c) > plant.radius) {
        return miss;
    }
    if (!(t1 > t0)) {
        return miss;
    }
    // Its foot on the ground, where plants grow.
    let ground = terrain_height(c.x, c.y);
    let level = ground + curvature(c.x, c.y);
    if ((desert.site == SITE_PAPOOSE && level < -5.0) || door_spot(vec3f(c, ground)).kind != SPOT_NONE) {
        return miss;
    }
    plant.base.z = ground - 0.05;
    let z0 = p0.z + t0 * d.z;
    let z1 = p0.z + t1 * d.z;
    if (min(z0, z1) > plant.base.z + plant.height || max(z0, z1) < plant.base.z) {
        return miss;
    }
    // Sphere tracing, in metres along the chord.
    let len = length(d);
    var t = t0;
    for (var k = 0u; k < 48u; k++) {
        if (*work >= cap) {
            break;
        }
        *work += 1u;
        let q = p0 + t * d - plant.base;
        let f = plant_sdf(q, plant);
        if (f.x < 2e-3 + 1e-4 * t * len) {
            *work += 6u;
            let e = vec2f(0.01, 0.0);
            let n = vec3f(
                plant_sdf(q + e.xyy, plant).x - plant_sdf(q - e.xyy, plant).x,
                plant_sdf(q + e.yxy, plant).x - plant_sdf(q - e.yxy, plant).x,
                plant_sdf(q + e.yyx, plant).x - plant_sdf(q - e.yyx, plant).x,
            );
            return PlantHit(t, u32(f.y), normalize(n), 3.0e38);
        }
        // The spikes and twigs bend the distance: step a little short.
        t += 0.7 * f.x / len;
        if (t > t1) {
            return miss;
        }
    }
    // The trace ran out: clear only as far as it got.
    return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
}

// The cells of a grid `cell` metres wide the chord crosses on [ta, tb], in
// order, until one holds a plant the chord meets, or the work reaches `cap`.
fn plant_walk(p0: vec3f, d: vec3f, ta: f32, tb: f32, tree: bool, work: ptr<function, u32>, cap: u32) -> PlantHit {
    var hit = plant_miss();
    if (!(tb > ta)) {
        return hit;
    }
    var cell = SHRUB_CELL;
    if (tree) {
        cell = TREE_CELL;
    }
    let start = p0.xy + ta * d.xy;
    var ij = vec2i(floor(start / cell));
    let step = vec2i(sign(d.xy));
    var t_next = vec2f(3e38);
    var t_step = vec2f(3e38);
    for (var axis = 0u; axis < 2u; axis++) {
        if (abs(d[axis]) > 1e-12) {
            let edge = (f32(ij[axis]) + select(0.0, 1.0, d[axis] > 0.0)) * cell;
            t_next[axis] = (edge - p0[axis]) / d[axis];
            t_step[axis] = cell / abs(d[axis]);
        }
    }
    var t = ta;
    for (var k = 0u; k < PLANT_CELL_CAP; k++) {
        if (*work >= cap) {
            return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
        }
        let t_out = min(min(t_next.x, t_next.y), tb);
        *work += 1u;
        hit = plant_cell_hit(ij, tree, p0, d, t, t_out, work, cap);
        if (hit.t <= t_out || hit.clear < t_out) {
            return hit;
        }
        if (t_out >= tb) {
            return plant_miss();
        }
        t = t_out;
        if (t_next.x < t_next.y) {
            ij.x += step.x;
            t_next.x += t_step.x;
        } else {
            ij.y += step.y;
            t_next.y += t_step.y;
        }
    }
    // Out of cells before tb.
    return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
}

// The first plant on the chord p0 + t d, t ∈ [0, t_end], where t_end is the
// ground's hit (or how far the ground is clear). Only the stretch within
// each grid's range of the camera and, by the ground's march, within
// PLANT_REACH of the ground (`near`) is walked, each walk with
// PLANT_WALK_CAP of work of its own.
fn plants_hit(p0: vec3f, d: vec3f, t_end: f32, near: vec2f, work: ptr<function, u32>) -> PlantHit {
    let camera = render.origin.yzw;
    let away = length(p0 - camera);
    let len = length(d);
    let lo = max(near.x, 0.0);
    let hi = min(near.y, t_end);
    if (away > TREE_RANGE || !(len > 0.0) || !(hi > lo)) {
        return plant_miss();
    }
    let trees = plant_walk(p0, d, lo, min(hi, (TREE_RANGE - away) / len), true, work, *work + PLANT_WALK_CAP);
    let shrubs = plant_walk(
        p0, d, lo, min(min(hi, min(trees.t, trees.clear)), (SHRUB_RANGE - away) / len), false, work, *work + PLANT_WALK_CAP,
    );
    var first = trees;
    if (shrubs.t < trees.t) {
        first = shrubs;
    }
    first.clear = min(trees.clear, shrubs.clear);
    return first;
}

// ---- Surfaces on a chord ----

// Near the ground and the hull a step stays a chord the marches can afford;
// climbing above every hill, plant and the hull, nothing lies ahead (in
// flat space), and the integrator's own cap takes the ray to the sky in a
// few steps.
fn env_max_step(x: vec3f, v: vec3f) -> f32 {
    if (v.z >= 0.0 && x.z > max(desert.top + PLANT_REACH, hull_top())) {
        return 3.0e38;
    }
    return ENV_MAX_STEP;
}

// Five millimetres, a pixel's width at 10 m in the narrowest view (20° over
// 720 rows): a curved step's sub-chords keep within it of the step's path
// (decision R10).
fn env_sag() -> f32 {
    return 0.005;
}

fn env_hit(x0: vec3f, x1: vec3f) -> EnvHit {
    let d = x1 - x0;
    var work = 0u;
    let hull = hull_hit(x0, d, &work);
    // Nothing beyond the hull's hit (or how far its trace got) matters: the
    // ground is marched only up to it.
    let end = min(hull.t, hull.clear);
    var ground = March(end, false, true, NEAR_NONE);
    if (end > 0.0) {
        ground = terrain_hit(x0, d * end, &work, ENV_MARCH_CAP);
        ground.t *= end;
        ground.near *= end;
    }
    let plant = plants_hit(x0, d, ground.t, ground.near, &work);
    var hit = EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), work);
    // How far the chord is known clear of everything: a trace that ran out
    // says how far it got.
    var clear = min(hull.clear, plant.clear);
    if (!ground.done) {
        clear = min(clear, ground.t);
    }
    let hull_t = hull.t;
    if (hull_t <= clear && hull_t <= ground.t && hull_t <= plant.t) {
        hit.s = hull_t;
        hit.status = ENV_SURFACE;
        hit.code = CLASS_HULL;
        hit.material = MATERIAL_HULL;
        hit.normal = hull_normal(x0 + hull_t * d);
    } else if (plant.t <= ground.t && plant.t <= clear) {
        hit.s = plant.t;
        hit.status = ENV_SURFACE;
        hit.code = CLASS_GROUND;
        hit.material = plant.material;
        hit.normal = plant.normal;
    } else if (ground.hit && ground.t <= clear) {
        let p = x0 + ground.t * d;
        hit.s = ground.t;
        hit.status = ENV_SURFACE;
        hit.code = CLASS_GROUND;
        let inside = hangar_surface(p);
        if (inside.w > 0.0) {
            hit.material = MATERIAL_HANGAR;
            hit.normal = inside.xyz;
        } else {
            hit.normal = terrain_normal(p.x, p.y);
        }
    } else if (clear < 1.0) {
        hit.s = clear;
        hit.status = ENV_INCOMPLETE;
    }
    hit.work = work;
    return hit;
}

// ---- The sky: Hillaire's tables (atmosphere.wgsl) ----

@group(2) @binding(4) var atmo_transmittance: texture_2d<f32>;
@group(2) @binding(5) var atmo_multi: texture_2d<f32>;
// The sky seen from this revision's camera.
@group(2) @binding(6) var sky_view: texture_2d<f32>;
@group(2) @binding(7) var atmo_sampler: sampler;

// A scene point in the planet's frame, km: the scene's z = 0 lies
// `altitude` above the planet's surface, under the origin. The air starts
// at the surface: a point below it (a camera in a dry lake under sea level)
// sees the sky from a metre above it.
fn planet_km(p: vec3f) -> vec3f {
    return vec3f(p.x * 1e-3, p.y * 1e-3, ATMO_BOTTOM + max(desert.altitude + p.z, 1.0) * 1e-3);
}

// Linear radiance of the sky seen from the camera along the unit d: the
// sky-view table, and the sun's disc, 0.27° in radius, darkened towards its
// limb.
fn sky_radiance(d: vec3f) -> vec3f {
    let o = planet_km(render.origin.yzw);
    let r = length(o);
    let sun = desert.sun.xyz;
    let level = length(d.xy);
    let sun_level = length(sun.xy);
    var azimuth = 1.0;
    if (level > 1e-6 && sun_level > 1e-6) {
        azimuth = dot(d.xy, sun.xy) / (level * sun_level);
    }
    let uv = texel_uv(sky_view_uv(d.z, azimuth, r), vec2f(SKY_VIEW_SIZE));
    var light = textureSampleLevel(sky_view, atmo_sampler, uv, 0.0).rgb;
    let cos_disc = 0.99998890;
    let mu = dot(d, sun);
    if (mu > cos_disc && sphere_hit(o, d, ATMO_BOTTOM) < 0.0) {
        let x = sqrt(max(1.0 - mu * mu, 0.0)) / sqrt(1.0 - cos_disc * cos_disc);
        let limb = 1.0 - 0.6 * (1.0 - sqrt(max(1.0 - x * x, 0.0)));
        // Radiance: the solar constant over the disc's solid angle.
        light += atmo_transmittance_at(r, d.z) * limb / (PI * (1.0 - cos_disc * cos_disc));
    }
    return light;
}

// ---- Shading ----

fn srgb_encode(c: vec3f) -> vec3f {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3f(0.0031308));
}

// Exposure, then a filmic curve (Narkowicz's fit of ACES), then sRGB.
fn tone_map(radiance: vec3f) -> vec3f {
    let x = max(radiance * desert.exposure, vec3f(0.0));
    let mapped = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3f(0.0), vec3f(1.0));
    return srgb_encode(mapped);
}

fn env_sky(d: vec3f) -> vec3f {
    return tone_map(sky_radiance(d));
}

fn linear(srgb: vec3f) -> vec3f {
    return pow(srgb / 255.0, vec3f(2.2));
}

// The ground's albedo at p: playa, gravel apron, rock, varied by noise.
fn ground_albedo(p: vec3f, n: vec3f) -> vec3f {
    let h = p.z + curvature(p.x, p.y);
    let slope = 1.0 - n.z;
    let variation = fbm2(p.xy, 1.0 / 23.0, 11u);
    let fine = noise2(p.xy * 0.9, 29u);
    var playa: vec3f;
    var apron: vec3f;
    var rock: vec3f;
    if (desert.site == SITE_ARIZONA) {
        playa = linear(vec3f(196.0, 164.0, 128.0));
        apron = linear(vec3f(168.0, 128.0, 98.0));
        rock = linear(vec3f(132.0, 78.0, 54.0));
    } else {
        // The playa and the rock from Sentinel-2 at the site
        // (docs/research/s4-site-and-scene.md, 3.1; contains modified
        // Copernicus Sentinel data 2026, credited on the page), the gravel
        // apron between them.
        playa = linear(vec3f(190.0, 164.0, 134.0));
        apron = linear(vec3f(150.0, 132.0, 110.0));
        rock = linear(vec3f(105.0, 90.0, 80.0));
    }
    let rocky = max(smoothstep(0.03, 0.12, slope + 0.04 * (variation - 0.5)), smoothstep(10.0, 45.0, h + 20.0 * (variation - 0.5)));
    var albedo = mix(apron, rock, rocky);
    let lake = smoothstep(-4.5, -6.5, h + 1.5 * (variation - 0.5));
    albedo = mix(albedo, playa, lake);
    let grain = mix(0.8, 1.15, variation) * mix(0.9, 1.08, fine);
    return albedo * mix(grain, 1.0, 0.6 * lake);
}

// The hull's albedo and how metallic it is, by where p lies on it.
fn hull_material(p: vec3f) -> vec4f {
    let q = hull_local(p);
    let rho = length(q.xy);
    // Pewter grey, unpolished.
    var material = vec4f(linear(vec3f(150.0, 150.0, 146.0)), 0.8);
    // The insulation ring on the lowest ripple: black, not metal.
    if (rho > 4.5 && rho < 4.95 && q.z < 0.95) {
        material = vec4f(vec3f(0.015), 0.0);
    }
    // The planar arrays above it: a band of very dark panels.
    let around = atan2(q.y, q.x) * 48.0 / (2.0 * PI);
    let panel = abs(fract(around) - 0.5) < 0.36;
    if (rho > 5.3 && rho < 6.6 && q.z < 1.4 && panel) {
        material = vec4f(vec3f(0.02), 0.3);
    }
    return material;
}

// The door row's bays from its north end: the big hangar, then eight, piers
// between and at both ends (render::environment::doors).
const DOOR_BIG_BAY: f32 = 26.0;
const DOOR_BAY: f32 = 15.0;
const DOOR_PIER: f32 = 2.0;
const DOOR_BAYS: f32 = 9.0;

const SPOT_NONE: u32 = 0u;
const SPOT_YARD: u32 = 1u;
const SPOT_DOOR: u32 = 2u;
const SPOT_PIER: u32 = 3u;
const SPOT_FACE: u32 = 4u;

// Where a ground point lies on the door row.
struct DoorSpot {
    kind: u32,
    // Distance along the row to the nearest edge of a bay.
    edge: f32,
    // Height above the yard's floor.
    rise: f32,
}

fn door_spot(p: vec3f) -> DoorSpot {
    let none = DoorSpot(SPOT_NONE, 1e9, 0.0);
    if ((desert.flags & DESERT_DOORS) == 0u) {
        return none;
    }
    let along = desert.door_axes.xy;
    let inward = vec2f(along.y, -along.x);
    let r = p.xy - desert.door_start.xy;
    let u = dot(r, along);
    let v = dot(r, inward);
    let length = desert.door_size.x;
    if (u < 0.0 || u > length) {
        return none;
    }
    let rise = p.z - desert.door_start.z;
    let height = desert.door_start.w;
    let header = desert.door_axes.w;
    if (v < -0.3) {
        if (v > -desert.door_size.y && rise < 0.2) {
            return DoorSpot(SPOT_YARD, 1e9, rise);
        }
        return none;
    }
    if (rise > height + header) {
        return DoorSpot(SPOT_FACE, 1e9, rise);
    }
    // From the north end: pier, big bay, pier, then a bay and a pier each.
    let n = length - u;
    var in_bay = false;
    var edge = 1e9;
    let first = DOOR_PIER + DOOR_BIG_BAY;
    if (n >= DOOR_PIER && n < first) {
        in_bay = true;
        edge = min(n - DOOR_PIER, first - n);
    } else if (n >= first + DOOR_PIER) {
        let m = n - first - DOOR_PIER;
        let k = floor(m / (DOOR_BAY + DOOR_PIER));
        let local = m - k * (DOOR_BAY + DOOR_PIER);
        if (k < DOOR_BAYS - 1.0 && local < DOOR_BAY) {
            in_bay = true;
            edge = min(local, DOOR_BAY - local);
        }
    }
    if (in_bay && rise < height) {
        return DoorSpot(SPOT_DOOR, edge, rise);
    }
    return DoorSpot(SPOT_PIER, edge, rise);
}

// ---- The open hangar (decision R11, D22 A) ----
//
// With the doors open the big bay's door is gone, and behind it a hangar
// DOOR_DEPTH deep, the bay's width and the door's height is air: a cave in
// the height field. The march needs no box of its own: inside the hangar the
// ground reads as air, so a ray through the opening meets the hangar's
// floor, walls or roof where the air ends. Taking material away keeps every
// pyramid's maximum a bound.

const DOOR_DEPTH: f32 = 50.0;

// Where p lies in the hangar's frame: across the bay from its south wall,
// in from the face's foot, up from the floor; and the bay's width.
fn hangar_local(p: vec3f) -> vec4f {
    let along = desert.door_axes.xy;
    let inward = vec2f(along.y, -along.x);
    let r = p.xy - desert.door_start.xy;
    // The big bay: from the north end, after the end pier.
    let from_north = desert.door_size.x - dot(r, along);
    return vec4f(DOOR_PIER + DOOR_BIG_BAY - from_north, dot(r, inward), p.z - desert.door_start.z, DOOR_BIG_BAY);
}

// Whether p is the open hangar's air.
fn in_hangar(p: vec3f) -> bool {
    if ((desert.flags & DESERT_DOORS_OPEN) == 0u || (desert.flags & DESERT_DOORS) == 0u) {
        return false;
    }
    let h = hangar_local(p);
    return h.x > 0.0 && h.x < h.w && h.y > -0.25 && h.y < DOOR_DEPTH && h.z > 0.0 && h.z < desert.door_start.w;
}

// The normal of the hangar's surface at p, if p lies on one (w = 1).
fn hangar_surface(p: vec3f) -> vec4f {
    if ((desert.flags & DESERT_DOORS_OPEN) == 0u || (desert.flags & DESERT_DOORS) == 0u) {
        return vec4f(0.0);
    }
    let h = hangar_local(p);
    let e = 0.08;
    let height = desert.door_start.w;
    if (h.x < -e || h.x > h.w + e || h.y < -e || h.y > DOOR_DEPTH + e || h.z < -e || h.z > height + e) {
        return vec4f(0.0);
    }
    let along = vec3f(desert.door_axes.xy, 0.0);
    let inward = vec3f(along.y, -along.x, 0.0);
    // The nearest of floor, roof, back wall and side walls.
    var best = abs(h.z);
    var n = vec3f(0.0, 0.0, 1.0);
    if (abs(height - h.z) < best) {
        best = abs(height - h.z);
        n = vec3f(0.0, 0.0, -1.0);
    }
    if (abs(DOOR_DEPTH - h.y) < best) {
        best = abs(DOOR_DEPTH - h.y);
        n = -inward;
    }
    // Across the bay runs from its south wall: the south wall faces north.
    if (abs(h.x) < best) {
        best = abs(h.x);
        n = along;
    }
    if (abs(h.w - h.x) < best) {
        best = abs(h.w - h.x);
        n = -along;
    }
    if (h.y < 0.1 && h.z > 0.05) {
        // The face around the opening.
        return vec4f(0.0);
    }
    return vec4f(n, 1.0);
}

// Whether the sun shines on p (a straight shadow ray towards it).
fn sun_visible(p: vec3f) -> f32 {
    let sun = desert.sun.xyz;
    if (sun.z <= 0.0) {
        return 0.0;
    }
    // Far enough to rise above every hill, at most 60 km.
    let len = clamp((desert.top + 10.0 - p.z) / sun.z, 1.0, 60000.0);
    let d = sun * len;
    // A trace that runs out counts as shadowed (at a low sun the march is
    // long, and light leaking into a hill's shadow shows more than a little
    // shadow too many). The plant walks have budgets of their own, so a long
    // march over the ground leaves them theirs.
    var work = 0u;
    let hull = hull_hit(p, d, &work);
    if (hull.t <= 1.0 || hull.clear < 1.0) {
        return 0.0;
    }
    let ground = terrain_hit(p, d, &work, SHADOW_MARCH_CAP);
    if (ground.hit || !ground.done) {
        return 0.0;
    }
    // Plants, while the shadow ray is low enough to meet them.
    let band = min(1.0, (PLANT_BAND + 1.0) / max(sun.z * len, 1e-3));
    let trees = plant_walk(p, d, 0.0, band, true, &work, work + SHADOW_PLANT_CAP);
    if (trees.t <= band || trees.clear < band) {
        return 0.0;
    }
    let low = min(1.0, 1.5 / max(sun.z * len, 1e-3));
    let shrubs = plant_walk(p, d, 0.0, low, false, &work, work + SHADOW_PLANT_CAP);
    return select(1.0, 0.0, shrubs.t <= low || shrubs.clear < low);
}

fn env_shade(hit: EnvHit, p: vec3f, d: vec3f) -> vec3f {
    var n = hit.normal;
    if (dot(n, d) > 0.0) {
        n = -n;
    }
    let sun = desert.sun.xyz;
    var visible = 0.0;
    if (dot(n, sun) > 0.0) {
        visible = sun_visible(p + 0.05 * n);
    }
    // Sunlight thrown back by the ground lights what faces down.
    let ground_light = desert.sun_light.rgb * max(sun.z, 0.0) * 0.25 + desert.sky_light.rgb * 0.25;
    var radiance: vec3f;
    if (hit.material == MATERIAL_HANGAR) {
        // Concrete, lit by the daylight through the opening (fading with
        // the depth) and by rows of lamps under the roof.
        let h = hangar_local(p);
        let height = desert.door_start.w;
        var albedo = linear(vec3f(150.0, 148.0, 142.0));
        if (n.z < -0.5) {
            albedo = linear(vec3f(70.0, 70.0, 72.0));
        } else if (n.z < 0.5) {
            albedo = linear(vec3f(120.0, 118.0, 112.0));
        }
        let daylight = exp(-max(h.y, 0.0) / 9.0);
        let lamp = vec3f(1.0, 0.86, 0.66) * 0.22;
        let cos_sun = max(dot(n, sun), 0.0);
        radiance = albedo / PI
            * (desert.sun_light.rgb * cos_sun * visible + (desert.sky_light.rgb + ground_light) * daylight + lamp);
        // The lamps themselves: a grid of panels on the roof.
        let cell = vec2f(h.x, h.y) / vec2f(6.5, 8.0);
        let near_lamp = all(abs(fract(cell) - 0.5) < vec2f(0.12, 0.1));
        if (n.z < -0.5 && h.z > height - 0.1 && near_lamp) {
            // Bright whatever the exposure.
            radiance = vec3f(1.0, 0.88, 0.7) * (1.6 / desert.exposure);
        }
    } else if (hit.material >= MATERIAL_SHRUB) {
        // Which plant: the shrub's cell, or the tree's.
        let shade = noise2(p.xy * 4.0, 77u);
        let kind = hash2(vec2i(floor(p.xy / SHRUB_CELL)), 101u);
        // Blackbrush grey, creosote olive, or a dry, golden bunch grass.
        var albedo = linear(vec3f(92.0, 90.0, 78.0));
        if (kind > 0.55) {
            albedo = linear(vec3f(104.0, 106.0, 72.0));
        }
        if (kind > 0.85) {
            albedo = linear(vec3f(158.0, 136.0, 92.0));
        }
        albedo *= 0.75 + 0.5 * shade;
        if (hit.material == MATERIAL_TRUNK) {
            albedo = linear(vec3f(96.0, 86.0, 74.0)) * (0.8 + 0.4 * shade);
        } else if (hit.material == MATERIAL_CACTUS) {
            albedo = linear(vec3f(92.0, 108.0, 80.0)) * (0.85 + 0.3 * shade);
        } else if (hit.material == MATERIAL_LEAVES) {
            albedo = linear(vec3f(92.0, 104.0, 60.0)) * (0.7 + 0.5 * shade);
        }
        let cos_sun = max(dot(n, sun), 0.0);
        let sun_light = desert.sun_light.rgb * cos_sun * visible;
        let ambient = desert.sky_light.rgb * (0.5 + 0.5 * n.z) + ground_light * (0.5 - 0.5 * n.z);
        // Leaves let some sunlight through.
        let through = desert.sun_light.rgb * max(dot(-n, sun), 0.0) * 0.25 * visible;
        radiance = albedo / PI * (sun_light + ambient * 0.8 + through);
    } else if (hit.code == CLASS_HULL) {
        let material = hull_material(p);
        let albedo = material.rgb;
        let metal = material.a;
        let cos_sun = max(dot(n, sun), 0.0);
        let sun_light = desert.sun_light.rgb * cos_sun * visible;
        let ambient = desert.sky_light.rgb * (0.5 + 0.5 * n.z) + ground_light * (0.5 - 0.5 * n.z);
        let diffuse = albedo / PI * (sun_light + ambient) * (1.0 - 0.6 * metal);
        // A rough metal reflects the sky (straight, flat space) and a soft
        // highlight of the sun.
        let r = reflect(d, n);
        let f0 = mix(0.04, 0.6, metal);
        let fresnel = f0 + (1.0 - f0) * pow(1.0 - max(dot(-d, n), 0.0), 5.0);
        var reflected = sky_radiance(normalize(vec3f(r.xy, max(r.z, 0.02))));
        if (r.z < 0.0) {
            reflected = mix(reflected, ground_light * 0.3 / PI, smoothstep(0.0, -0.1, r.z));
        }
        let h = normalize(sun - d);
        let highlight = desert.sun_light.rgb * visible * pow(max(dot(n, h), 0.0), 60.0) * 2.0 * metal;
        radiance = diffuse + fresnel * reflected * 0.7 + highlight * cos_sun;
    } else {
        var albedo = ground_albedo(p, n);
        // Gravel and small stones near the camera (shading only, decision
        // R2 B), faded where a pixel covers more than the detail.
        let footprint = length(p - render.origin.yzw) * 2.0 * render.tan_half_fov / f32(render.height);
        let near = 1.0 - smoothstep(0.02, 0.12, footprint);
        if (near > 0.0) {
            let pebbles = noise2(p.xy * 9.0, 55u);
            let stones = smoothstep(0.72, 0.9, noise2(p.xy * 2.3, 56u));
            albedo *= mix(1.0, (0.82 + 0.36 * pebbles) * (1.0 - 0.35 * stones), near);
            // Small bumps, rotated off the noise's grid so it does not show.
            let q = vec2f(0.8 * p.x - 0.6 * p.y, 0.6 * p.x + 0.8 * p.y) * 4.7;
            let e = 0.04;
            let gx = noise2(q + vec2f(e, 0.0), 57u) - noise2(q - vec2f(e, 0.0), 57u);
            let gy = noise2(q + vec2f(0.0, e), 57u) - noise2(q - vec2f(0.0, e), 57u);
            n = normalize(n - near * 0.04 * vec3f(gx, gy, 0.0) / (2.0 * e));
        }
        let spot = door_spot(p);
        switch spot.kind {
            case SPOT_YARD: {
                albedo = mix(albedo, linear(vec3f(176.0, 160.0, 138.0)), 0.7);
            }
            case SPOT_DOOR: {
                // Roll-up slats in a sand coating the colour of the hill,
                // and faint seams between the doors.
                let tan_face = desert.door_axes.z;
                let along_slope = spot.rise * sqrt(1.0 + 1.0 / (tan_face * tan_face));
                let slat = cos(2.0 * PI * along_slope / 0.32);
                let inward = vec2f(desert.door_axes.y, -desert.door_axes.x);
                let up_slope = normalize(vec3f(inward, tan_face));
                n = normalize(n + 0.3 * slat * up_slope);
                albedo = linear(vec3f(150.0, 130.0, 108.0)) * (0.94 + 0.06 * slat);
                albedo *= mix(0.3, 1.0, smoothstep(0.02, 0.06, spot.edge));
            }
            case SPOT_PIER: {
                albedo = linear(vec3f(168.0, 156.0, 138.0));
            }
            default: {}
        }
        // Beyond the shrubs' range their cover darkens the ground.
        let far = smoothstep(0.5 * SHRUB_RANGE, SHRUB_RANGE, length(p - render.origin.yzw));
        if (spot.kind == SPOT_NONE && (desert.site != SITE_PAPOOSE || p.z + curvature(p.x, p.y) > -5.0)) {
            albedo *= 1.0 - 0.22 * far * smoothstep(0.15, 0.6, noise2(p.xy / 40.0, 108u));
        }
        let cos_sun = max(dot(n, sun), 0.0);
        let sun_light = desert.sun_light.rgb * cos_sun * visible;
        let ambient = desert.sky_light.rgb * (0.5 + 0.5 * n.z) + ground_light * (0.5 - 0.5 * n.z);
        radiance = albedo / PI * (sun_light + ambient);
    }
    // The haze between the camera and the surface (aerial perspective).
    let camera = render.origin.yzw;
    let span = length(p - camera);
    let air = atmo_scatter(planet_km(camera), (p - camera) / max(span, 1e-3), span * 1e-3, 8u, sun);
    return tone_map(radiance * air.transmittance + air.light);
}
