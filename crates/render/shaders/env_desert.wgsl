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
//   fn env_glow(x0, k0, x1, k1, sums)   the ray's sums with Lazar's
//       -> vec2f                         corona along a chord added
//   fn env_add_glow(code, c, glow)       a ray's colour with its corona
//   fn env_shade_begin(i, hit, p, d)     a shading a bubble bends, resumable
//   fn env_shade_continue(i, budget)     its next dispatch's worth
//
// Colours are sRGB values / 255 like the stars' (the image texture's
// contract), from linear radiance through an exposure and a filmic curve.
//
// Coordinates are metres, x east, y north, z up, the origin on the ground
// under the craft. Everything this module draws is at rest, and its
// secondary rays (the shadow ray towards the sun, the hull's reflection)
// are straight lines where no warp bubble bends them and geodesics where
// one does (decision D8 A, T22: "Lensed light" below).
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
// one that runs out counts as shadowed; the hull's straight reflection
// marches within env_hit's caps (the shadow ray's left grazing reflections
// of the far ground showing sky): a shading, the ray's last act, is bounded
// by them.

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
// PI and srgb_encode are the star-sky piece's (sky_stars.wgsl).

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
    // How far the ground beside a node may rise above the node's highest
    // before a shrub there reaches into it, in metres (shrub_reach).
    shrub_rise: f32,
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
    // Cell origins of the baked 320×320 plant grids: (shrub_ix, shrub_iy,
    // tree_ix, tree_iy), or 0x7fffffff when no grid is baked.
    plant_origin: vec4i,
}

@group(2) @binding(0) var<uniform> desert: DesertParams;
@group(2) @binding(1) var terrain_heights: texture_2d_array<f32>;
@group(2) @binding(2) var terrain_max: texture_2d_array<f32>;

// Anti-aliasing: the mean of each pixel's samples so far, linear RGB in
// [0, 1] as 16-bit fractions; the sample a batch traces is the
// integrator's batch.sample.
@group(2) @binding(3) var<storage, read_write> accumulated: array<vec2u>;
// Baked 320×320 plant cells and 80×80 coarse 4×4 blocks (0 = shrubs, 1 = trees).
@group(2) @binding(9) var plant_cells: texture_2d_array<f32>;
@group(2) @binding(10) var plant_blocks: texture_2d_array<f32>;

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

fn env_pixel_alpha(code: u32) -> f32 {
    return 1.0;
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
    // The stretch that may come within a shrub's reach of the ground
    // (shrub_reach), where shrubs can stand.
    low: vec2f,
}

// How far above the ground a chord may meet a plant (the tallest, with room).
const PLANT_REACH: f32 = 16.5;
// A shrub's size (plant_candidate): SHRUB_BASE_HEIGHT plus up to
// SHRUB_HEIGHT_RANGE tall, and up to 1 + SHRUB_SPREAD times as wide as it is
// tall (render::environment::SHRUB_MAX_RADIUS mirrors the widest).
const SHRUB_BASE_HEIGHT: f32 = 0.22;
const SHRUB_HEIGHT_RANGE: f32 = 0.5;
const SHRUB_SPREAD: f32 = 0.7;
// Room over a shrub's nominal height: its clumps, lumps and twigs reach to
// 1.43 times it (plant_sdf: a clump's centre at 0.4, its radius 0.7, the
// smooth union 0.1, lumps and twigs 0.23), 0.31 m for the tallest, and the
// rest is for the curvature and rounding.
const SHRUB_ROOM: f32 = 0.5;

// How far above layer l's ground a chord may meet a shrub: the tallest
// shrub's height over ground that rises from the node the chord crosses to
// a shrub's foot beside it (layer.shrub_rise, render::environment::
// Terrain::shrub_rise, from the steepest ground of the layer and the layers
// next to it). Higher above the ground only the trees' cells are walked, a
// sixth as many a metre (Demo 6's full images 12% faster,
// docs/performance.md). Above every hill no ground rises beside a node.
// Never beyond PLANT_REACH: the shrubs' stretch lies within the plants'
// (plants_hit), whose fixed reach assumes ground less steep than a cliff,
// for trees as for shrubs (docs/performance.md, "What would help next").
fn shrub_reach(rise: f32) -> f32 {
    return min(SHRUB_BASE_HEIGHT + SHRUB_HEIGHT_RANGE + rise + SHRUB_ROOM, PLANT_REACH);
}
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
    var low = NEAR_NONE;
    let shrubs = shrub_reach(layer.shrub_rise);
    loop {
        if (t >= t_end) {
            break;
        }
        if (*work >= cap) {
            return March(t, false, false, near, low);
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
            if (z_low - bound < shrubs) {
                low = near_with(low, t, t_exit);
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
        low = near_with(low, t, t_exit);
        let crossing = cell_crossing(l, p0, d, t, t_exit);
        if (crossing <= t_exit) {
            return March(crossing, true, true, near, low);
        }
        t = t_exit;
        level = min(level + 1u, top);
    }
    return March(t_end, false, true, near, low);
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
        let whole = vec2f(0.0, 1.0);
        return March(
            1.0, false, true,
            select(NEAR_NONE, whole, z_low - desert.top < PLANT_REACH),
            select(NEAR_NONE, whole, z_low - desert.top < shrub_reach(0.0)),
        );
    }
    var near = NEAR_NONE;
    var low = NEAR_NONE;
    let n = desert.layer_count;
    // A chord with both ends inside the finest grid lies in it whole (its
    // box is convex): the one march the stretches below come to, without
    // cutting the chord at every grid's box first. Most chords are such, a
    // step through a bubble's wall or the first of a ray from the craft's
    // side (5% faster on Demo 6, docs/performance.md).
    if (n > 0u) {
        let p1 = p0 + d;
        if (layer_inset(0u, p0.x, p0.y) > 0.0 && layer_inset(0u, p1.x, p1.y) > 0.0) {
            return march_layer(0u, p0, d, 0.0, 1.0, work, cap);
        }
    }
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
            low = near_with(low, t0, t1);
            *work += 1u;
            let t = plain_crossing(p0, d, t0, t1);
            if (t <= t1) {
                return March(t, true, true, near, low);
            }
            continue;
        }
        let m = march_layer(l, p0, d, t0, t1, work, cap);
        near = near_with(near, m.near.x, m.near.y);
        low = near_with(low, m.low.x, m.low.y);
        if (m.hit || !m.done) {
            return March(m.t, m.hit, m.done, near, low);
        }
    }
    return March(1.0, false, true, near, low);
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

// Tight hull bounds in its own frame (with HULL_ROUNDING margin):
// ρ ≤ 8.07, z ∈ [−0.03, 4.91] (vs the 8.45 m sphere, which spans z ∈ [−6.0, 10.9]).
const HULL_MAX_RHO: f32 = 8.10;
const HULL_MIN_Z: f32 = -0.05;
const HULL_MAX_Z: f32 = 4.94;

// The chord against the hull, in at most 80 steps, clipped to its tight
// bounding cylinder (ρ ≤ 8.10, z ∈ [−0.05, 4.94]).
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
    // Clip to z ∈ [HULL_MIN_Z, HULL_MAX_Z].
    var s = 0.0;
    var s_end = len;
    if (abs(u.z) > 1e-12) {
        let tz0 = (HULL_MIN_Z - q0.z) / u.z;
        let tz1 = (HULL_MAX_Z - q0.z) / u.z;
        s = max(s, min(tz0, tz1));
        s_end = min(s_end, max(tz0, tz1));
    } else if (q0.z < HULL_MIN_Z || q0.z > HULL_MAX_Z) {
        return miss;
    }
    if (s > s_end) {
        return miss;
    }
    // Clip to cylinder x² + y² ≤ HULL_MAX_RHO².
    let a = dot(u.xy, u.xy);
    let r2 = HULL_MAX_RHO * HULL_MAX_RHO;
    if (a > 1e-12) {
        let half_b = dot(q0.xy, u.xy);
        let c = dot(q0.xy, q0.xy) - r2;
        let disc = half_b * half_b - a * c;
        if (disc < 0.0) {
            return miss;
        }
        let root = sqrt(disc);
        s = max(s, (-half_b - root) / a);
        s_end = min(s_end, (-half_b + root) / a);
    } else if (dot(q0.xy, q0.xy) > r2) {
        return miss;
    }
    if (s > s_end) {
        return miss;
    }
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

// ---- Lazar's corona (a non-GR layer, off by default) ----
//
// The blue glow Lazar describes at the bottom of the craft (docs/research/
// lazar-s4-optical-claims.md, A1, A2, A5, A7): not general relativity but
// air made to glow, painted only when the hull asks for it (DESERT_CORONA)
// and labelled so on the page. A flat layer of glowing air under the belly,
// an oblate Gaussian in the hull's frame, CORONA_RADIUS across and
// CORONA_THICKNESS thick about CORONA_Z, whose light each step's chord
// collects in closed form (env_glow); the belly's own skin glows too
// (corona_skin), and the layer lights the ground below it as a lamp would
// (corona_lamp), with straight light and no shadow.
//
// The one thing general relativity adds: light emitted where clocks run
// otherwise reaches the camera shifted. A static source's light arrives at
// a static camera with its frequency scaled by g = N_source / N_camera,
// N = √(−g_tt) = √(α² − |β|²), its radiance by g⁴. The glow is a line at
// CORONA_WAVELENGTH, seen at CORONA_WAVELENGTH / g: in a slow-clock lobe it
// reddens, dims and leaves the visible; where space streams faster than
// light (N imaginary) nothing at rest can glow.

const DESERT_CORONA: u32 = 8u;
// The layer in the hull's frame (metres at scale 1): its radius and half
// thickness (1/e), and its middle's height, just under the belly.
const CORONA_RADIUS: f32 = 4.2;
const CORONA_THICKNESS: f32 = 0.45;
const CORONA_Z: f32 = -0.3;
// Radiance per metre of layer at its middle, in the sky's units: faint by
// day against the shaded belly, the brightest thing in the scene at night.
const CORONA_EMISSION: f32 = 0.006;
// The skin's radiance and the lamp's intensity (irradiance at 1 m).
const CORONA_SKIN: f32 = 0.005;
const CORONA_LAMP: f32 = 0.5;
// Bluish purple, nm (A5: "bluish-purple"; air's nitrogen lines at 391 and
// 428 nm, and violet-blue, are what a corona discharge shows).
const CORONA_WAVELENGTH: f32 = 450.0;

fn corona_on() -> bool {
    return (desert.flags & (DESERT_HULL | DESERT_CORONA)) == (DESERT_HULL | DESERT_CORONA);
}

// erf(x), Abramowitz and Stegun 7.1.26 (error below 1.5e-7).
fn erf_approx(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.3275911 * abs(x));
    let poly = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    return sign(x) * (1.0 - poly * exp(-x * x));
}

// √(−g_tt) at p: the rate of a clock at rest there; 0 where nothing can
// stay at rest.
fn static_rate(p: vec3f) -> f32 {
    return sqrt(max(-metric_at(vec4f(0.0, p)).g[0][0], 0.0));
}

// The shift g = N_source / N_camera of light from a source at rest at p.
fn shift_from(p: vec3f) -> f32 {
    let camera = static_rate(render.origin.yzw);
    if (!(camera > 0.0)) {
        return 1.0;
    }
    return static_rate(p) / camera;
}

// The layer's light along the chord from x0 to x1: (∫ g⁴ ε ds, ∫ g⁵ ε ds),
// g taken where the chord passes nearest the layer's middle; the
// ray sums it (Ray.glow, Ray.glow_shift), the second over the first being
// the light's mean shift. The corona hides nothing behind it.
fn env_glow(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, sums: vec2f) -> vec2f {
    return sums + corona_glow(x0.yzw, x1.yzw);
}

fn corona_glow(x0: vec3f, x1: vec3f) -> vec2f {
    if (!corona_on()) {
        return vec2f(0.0);
    }
    let q0 = hull_local(x0);
    let dq = hull_local(x1) - q0;
    let inv_a2 = 1.0 / (CORONA_RADIUS * CORONA_RADIUS);
    let inv_b2 = 1.0 / (CORONA_THICKNESS * CORONA_THICKNESS);
    let c0 = vec3f(q0.xy, q0.z - CORONA_Z);
    // The exponent along the chord, A t² + B t + C, t ∈ [0, 1].
    let a = dot(dq.xy, dq.xy) * inv_a2 + dq.z * dq.z * inv_b2;
    let b = 2.0 * (dot(c0.xy, dq.xy) * inv_a2 + c0.z * dq.z * inv_b2);
    let c = dot(c0.xy, c0.xy) * inv_a2 + c0.z * c0.z * inv_b2;
    if (!(a > 1e-12)) {
        return vec2f(0.0);
    }
    let vertex = -b / (2.0 * a);
    let least = c - b * b / (4.0 * a);
    if (least > 30.0) {
        return vec2f(0.0);
    }
    let root = sqrt(a);
    let integral = 0.5 * sqrt(PI) / root * exp(-least)
        * (erf_approx(root * (1.0 - vertex)) - erf_approx(root * (0.0 - vertex)));
    let length_world = length(x1 - x0);
    let light = CORONA_EMISSION * integral * length_world;
    if (!(light > 1e-9)) {
        return vec2f(0.0);
    }
    let g = shift_from(mix(x0, x1, clamp(vertex, 0.0, 1.0)));
    let g4 = g * g * g * g;
    return vec2f(light * g4, light * g4 * g);
}

// Linear sRGB of a spectral line at wavelength nm, from Wyman, Sloan and
// Shirley's fit of the CIE 1931 observer (JCGT 2(2), 2013,
// https://jcgt.org/published/0002/02/01/), negative channels (colours
// outside sRGB) dropped; black outside the visible.
fn line_rgb(nm: f32) -> vec3f {
    let x = 1.056 * lobe(nm, 599.8, 37.9, 31.0) + 0.362 * lobe(nm, 442.0, 16.0, 26.7) - 0.065 * lobe(nm, 501.1, 20.4, 26.2);
    let y = 0.821 * lobe(nm, 568.8, 46.9, 40.5) + 0.286 * lobe(nm, 530.9, 16.3, 31.1);
    let z = 1.217 * lobe(nm, 437.0, 11.8, 36.0) + 0.681 * lobe(nm, 459.0, 26.0, 13.8);
    return max(mat3x3f(
        vec3f(3.2406, -0.9689, 0.0557),
        vec3f(-1.5372, 1.8758, -0.2040),
        vec3f(-0.4986, 0.0415, 1.0570),
    ) * vec3f(x, y, z), vec3f(0.0));
}

// line_rgb scaled so the corona's own line has 1 in its brightest channel:
// the same light shifted to another wavelength keeps its scale.
fn line_colour(nm: f32) -> vec3f {
    let own = line_rgb(CORONA_WAVELENGTH);
    return line_rgb(nm) / max(max(own.r, own.g), own.b);
}

// One lobe of the fit: a Gaussian with its own width either side of mu.
fn lobe(nm: f32, mu: f32, below: f32, above: f32) -> f32 {
    let t = (nm - mu) / select(above, below, nm < mu);
    return exp(-0.5 * t * t);
}

// The corona's colour at shift g, per unit of its light.
fn corona_colour(g: f32) -> vec3f {
    if (!(g > 0.0)) {
        return vec3f(0.0);
    }
    return line_colour(CORONA_WAVELENGTH / g);
}

// A ray's colour c (sRGB) with the glow it collected on its way, (∫ g⁴ ε ds,
// ∫ g⁵ ε ds), added in linear light: its brightest channel through the
// tone curve and the others in proportion, so an overexposed glow stays
// its hue instead of washing out to magenta and white. Failure classes keep
// their flag colours.
fn env_add_glow(code: u32, c: vec3f, glow: vec2f) -> vec3f {
    if (!(glow.x > 0.0) || class_failed(code)) {
        return c;
    }
    let radiance = glow.x * corona_colour(glow.y / glow.x);
    let peak = max(max(radiance.r, radiance.g), radiance.b);
    if (!(peak > 0.0)) {
        return c;
    }
    let added = radiance / peak * srgb_decode(tone_map(vec3f(peak))).r;
    return srgb_encode(min(srgb_decode(c) + added, vec3f(1.0)));
}

// The belly's skin glowing at p (radiance, shifted), fading up the hull.
fn corona_skin(p: vec3f, n: vec3f) -> vec3f {
    if (!corona_on()) {
        return vec3f(0.0);
    }
    let q = hull_local(p);
    let fade = exp(-max(q.z, 0.0) / 0.35) * smoothstep(CORONA_RADIUS + 1.5, CORONA_RADIUS - 0.5, length(q.xy));
    if (fade < 1e-4) {
        return vec3f(0.0);
    }
    let g = shift_from(p);
    return CORONA_SKIN * fade * g * g * g * g * corona_colour(g);
}

// The layer's light on a surface at p with normal n: a lamp at the layer's
// middle, straight light, no shadow.
fn corona_lamp(p: vec3f, n: vec3f) -> vec3f {
    if (!corona_on()) {
        return vec3f(0.0);
    }
    let scale = 1.0 / desert.hull_origin.w;
    let source = desert.hull_origin.xyz + hull_world_direction(vec3f(0.0, 0.0, CORONA_Z)) * scale;
    let to = source - p;
    let d2 = dot(to, to);
    let l = to * inverseSqrt(max(d2, 1e-6));
    // A disc of light: softened inside its radius, facing down the hull.
    let facing = max(dot(-l, -hull_world_direction(vec3f(0.0, 0.0, 1.0))), 0.0);
    let reach = CORONA_RADIUS * scale;
    let irradiance = CORONA_LAMP * scale * scale * max(dot(n, l), 0.0) * (0.3 + 0.7 * facing) / (d2 + reach * reach);
    if (irradiance < 1e-8) {
        return vec3f(0.0);
    }
    let g = shift_from(source);
    return irradiance * g * g * g * g * corona_colour(g);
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
    var height = SHRUB_BASE_HEIGHT + SHRUB_HEIGHT_RANGE * unit_hash(seed, 3u) * unit_hash(seed, 4u);
    var radius = height * (1.0 + SHRUB_SPREAD * unit_hash(seed, 5u));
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

// Hoisted per-plant geometry so the 48-step sphere trace does zero hashing
// or trigonometry for clumps and branches inside its loop.
struct ShrubGeom {
    c0: vec3f,
    r0: f32,
    c1: vec3f,
    r1: f32,
    c2: vec3f,
    r2: f32,
    r: f32,
    inv_r: f32,
    z_scale: f32,
    phase_x: f32,
}

fn shrub_geom(plant: Plant) -> ShrubGeom {
    let s = plant.seed;
    let h = plant.height;
    let r = plant.radius;
    var cs: array<vec3f, 3>;
    var rs: array<f32, 3>;
    for (var k = 0u; k < 3u; k++) {
        let a = 2.0 * PI * (f32(k) / 3.0 + 0.3 * unit_hash(s, k));
        let off = vec2f(cos(a), sin(a)) * (r * 0.4 * unit_hash(s, k + 3u));
        cs[k] = vec3f(off, h * (0.25 + 0.15 * unit_hash(s, k + 6u)));
        rs[k] = r * (0.5 + 0.2 * unit_hash(s, k + 9u));
    }
    return ShrubGeom(cs[0], rs[0], cs[1], rs[1], cs[2], rs[2], r, 1.0 / r, r / h, f32(s & 15u));
}

fn shrub_sdf_fast(q: vec3f, g: ShrubGeom) -> f32 {
    let scale = vec3f(1.0, 1.0, g.z_scale);
    let smooth_k = 0.4 * g.r;
    let inv_k = 0.5 / smooth_k;
    var d = length((q - g.c0) * scale) - g.r0;
    let d1 = length((q - g.c1) * scale) - g.r1;
    let m1 = clamp(0.5 + (d - d1) * inv_k, 0.0, 1.0);
    d = mix(d, d1, m1) - smooth_k * m1 * (1.0 - m1);
    let d2 = length((q - g.c2) * scale) - g.r2;
    let m2 = clamp(0.5 + (d - d2) * inv_k, 0.0, 1.0);
    d = mix(d, d2, m2) - smooth_k * m2 * (1.0 - m2);
    let w = q * g.inv_r;
    let lumps = sin(w.x * 7.0 + g.phase_x) * sin(w.y * 6.0) * sin(w.z * 9.0 + 1.0);
    let twigs = sin(q.x * 53.0) * sin(q.y * 47.0) * sin(q.z * 59.0);
    return d + g.r * (0.16 * lumps + 0.07 * twigs);
}

struct JoshuaGeom {
    fork: f32,
    inv_fork: f32,
    trunk_r: f32,
    arms: u32,
    ab: array<vec3f, 4>,
    inv_ab2: array<f32, 4>,
    leaf_c: array<vec3f, 4>,
    leaf_r: array<f32, 4>,
}

fn joshua_geom(plant: Plant) -> JoshuaGeom {
    let s = plant.seed;
    let h = plant.height;
    let fork = h * (0.42 + 0.15 * unit_hash(s, 1u));
    let trunk_r = 0.16 + 0.06 * unit_hash(s, 2u);
    let arms = 2u + hash_u32(s) % 3u;
    let reach = h - fork - 0.55;
    var ab: array<vec3f, 4>;
    var inv_ab2: array<f32, 4>;
    var leaf_c: array<vec3f, 4>;
    var leaf_r: array<f32, 4>;
    let start = vec3f(0.0, 0.0, fork);
    for (var k = 0u; k < arms; k++) {
        let a = 2.0 * PI * (f32(k) / f32(arms) + 0.25 * unit_hash(s, 10u + k));
        let tilt = 0.35 + 0.5 * unit_hash(s, 20u + k);
        let up = reach * (0.75 + 0.25 * unit_hash(s, 30u + k));
        let st = sin(tilt);
        let ct = cos(tilt);
        let dir = vec3f(cos(a) * st, sin(a) * st, ct);
        let vec_ab = dir * (up / ct);
        ab[k] = vec_ab;
        inv_ab2[k] = 1.0 / dot(vec_ab, vec_ab);
        leaf_c[k] = start + vec_ab + dir * 0.18;
        leaf_r[k] = 0.36 + 0.12 * unit_hash(s, 40u + k);
    }
    return JoshuaGeom(fork, 1.0 / fork, trunk_r, arms, ab, inv_ab2, leaf_c, leaf_r);
}

fn joshua_sdf_fast(q: vec3f, g: JoshuaGeom) -> vec2f {
    let ht = clamp(q.z * g.inv_fork, 0.0, 1.0);
    var trunk = length(vec3f(q.x, q.y, q.z - g.fork * ht)) - g.trunk_r;
    var leaves = 1e9;
    let qf = vec3f(q.x, q.y, q.z - g.fork);
    for (var k = 0u; k < g.arms; k++) {
        let ab = g.ab[k];
        let hk = clamp(dot(qf, ab) * g.inv_ab2[k], 0.0, 1.0);
        trunk = min(trunk, length(qf - ab * hk) - 0.1);
        let v = q - g.leaf_c[k];
        let lr = g.leaf_r[k];
        let base_d = length(v * vec3f(1.0, 1.0, 0.8));
        if (base_d - lr * 1.25 < leaves) {
            let spikes = abs(sin(v.x * 31.0) * sin(v.y * 27.0) * sin(v.z * 29.0));
            leaves = min(leaves, base_d - lr * (0.65 + 0.6 * sqrt(spikes)));
        }
    }
    if (trunk < leaves) {
        return vec2f(trunk, f32(MATERIAL_TRUNK));
    }
    return vec2f(leaves, f32(MATERIAL_LEAVES));
}

// Sphere-traces a known plant (already positioned on the ground) along
// p0 + t d on [ta, tb], using hoisted per-plant geometry.
fn plant_trace(plant: Plant, p0: vec3f, d: vec3f, ta: f32, tb: f32, work: ptr<function, u32>, cap: u32, need_normal: bool) -> PlantHit {
    let miss = plant_miss();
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
    let z0 = p0.z + t0 * d.z;
    let z1 = p0.z + t1 * d.z;
    if (min(z0, z1) > plant.base.z + plant.height || max(z0, z1) < plant.base.z) {
        return miss;
    }
    let len = length(d);
    let inv_len = 0.7 / len;
    let cam_dist = length(plant.base - render.origin.yzw);
    let hit_eps = 2e-3 + 1e-4 * cam_dist;
    var t = t0;
    if (!plant.tree) {
        let g = shrub_geom(plant);
        for (var k = 0u; k < 48u; k++) {
            if (*work >= cap) {
                break;
            }
            *work += 1u;
            let q = p0 + t * d - plant.base;
            let fx = shrub_sdf_fast(q, g);
            if (fx < hit_eps) {
                var n = vec3f(0.0, 0.0, 1.0);
                if (need_normal) {
                    *work += 4u;
                    let e = 0.01;
                    let n1 = vec3f(1.0, -1.0, -1.0) * shrub_sdf_fast(q + vec3f(e, -e, -e), g);
                    let n2 = vec3f(-1.0, -1.0, 1.0) * shrub_sdf_fast(q + vec3f(-e, -e, e), g);
                    let n3 = vec3f(-1.0, 1.0, -1.0) * shrub_sdf_fast(q + vec3f(-e, e, -e), g);
                    let n4 = vec3f(1.0, 1.0, 1.0) * shrub_sdf_fast(q + vec3f(e, e, e), g);
                    n = normalize(n1 + n2 + n3 + n4);
                }
                return PlantHit(t, MATERIAL_SHRUB, n, 3.0e38);
            }
            t += fx * inv_len;
            if (t > t1) {
                return miss;
            }
        }
        return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
    }
    if (desert.site != SITE_ARIZONA) {
        let g = joshua_geom(plant);
        for (var k = 0u; k < 48u; k++) {
            if (*work >= cap) {
                break;
            }
            *work += 1u;
            let q = p0 + t * d - plant.base;
            let f = joshua_sdf_fast(q, g);
            if (f.x < hit_eps) {
                var n = vec3f(0.0, 0.0, 1.0);
                if (need_normal) {
                    *work += 4u;
                    let e = 0.01;
                    let n1 = vec3f(1.0, -1.0, -1.0) * joshua_sdf_fast(q + vec3f(e, -e, -e), g).x;
                    let n2 = vec3f(-1.0, -1.0, 1.0) * joshua_sdf_fast(q + vec3f(-e, -e, e), g).x;
                    let n3 = vec3f(-1.0, 1.0, -1.0) * joshua_sdf_fast(q + vec3f(-e, e, -e), g).x;
                    let n4 = vec3f(1.0, 1.0, 1.0) * joshua_sdf_fast(q + vec3f(e, e, e), g).x;
                    n = normalize(n1 + n2 + n3 + n4);
                }
                return PlantHit(t, u32(f.y), n, 3.0e38);
            }
            t += f.x * inv_len;
            if (t > t1) {
                return miss;
            }
        }
        return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
    }
    // Saguaro (Arizona site).
    for (var k = 0u; k < 48u; k++) {
        if (*work >= cap) {
            break;
        }
        *work += 1u;
        let q = p0 + t * d - plant.base;
        let f = plant_sdf(q, plant);
        if (f.x < hit_eps) {
            var n = vec3f(0.0, 0.0, 1.0);
            if (need_normal) {
                *work += 4u;
                let e = 0.01;
                let n1 = vec3f(1.0, -1.0, -1.0) * plant_sdf(q + vec3f(e, -e, -e), plant).x;
                let n2 = vec3f(-1.0, -1.0, 1.0) * plant_sdf(q + vec3f(-e, -e, e), plant).x;
                let n3 = vec3f(-1.0, 1.0, -1.0) * plant_sdf(q + vec3f(-e, e, -e), plant).x;
                let n4 = vec3f(1.0, 1.0, 1.0) * plant_sdf(q + vec3f(e, e, e), plant).x;
                n = normalize(n1 + n2 + n3 + n4);
            }
            return PlantHit(t, u32(f.y), n, 3.0e38);
        }
        t += f.x * inv_len;
        if (t > t1) {
            return miss;
        }
    }
    return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
}

// Reconstructs a baked plant from cell texel (centre.x, centre.y, base_z, radius).
fn plant_from_baked(ij: vec2i, tree: bool, tex: vec4f) -> Plant {
    let salt = select(101u, 202u, tree);
    let seed = hash_u32(bitcast<u32>(ij.x) ^ hash_u32(bitcast<u32>(ij.y) ^ hash_u32(salt ^ desert.seed)));
    var height: f32;
    if (!tree) {
        height = SHRUB_BASE_HEIGHT + SHRUB_HEIGHT_RANGE * unit_hash(seed, 3u) * unit_hash(seed, 4u);
    } else if (desert.site == SITE_ARIZONA) {
        height = 4.0 + 6.0 * unit_hash(seed, 3u);
    } else {
        height = 3.0 + 4.0 * unit_hash(seed, 3u);
    }
    return Plant(tex.xyz, tex.w, height, seed, tree);
}

// Walks the fine cells inside one 4×4 coarse block `bij` (cell range
// [bij*4, bij*4+3]) along [ta, tb]. When `in_grid` is true, tests only cells
// set in `mask` via the baked `plant_cells` texture; otherwise falls back to
// procedural placement so results never depend on where the cached grid sits.
fn plant_walk_block(
    bij: vec2i,
    origin: vec2i,
    layer: i32,
    mask: u32,
    in_grid: bool,
    cell: f32,
    tree: bool,
    p0: vec3f,
    d: vec3f,
    ta: f32,
    tb: f32,
    work: ptr<function, u32>,
    cap: u32,
    need_normal: bool,
) -> PlantHit {
    let bmin = bij * 4;
    let bmax = bmin + vec2i(3);
    let start = p0.xy + ta * d.xy;
    var ij = clamp(vec2i(floor(start / cell)), bmin, bmax);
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
    // A straight segment crosses at most 7 cells of a 4×4 block.
    for (var k = 0u; k < 8u; k++) {
        if (*work >= cap) {
            return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
        }
        let t_out = min(min(t_next.x, t_next.y), tb);
        var has_plant = false;
        var plant: Plant;
        if (in_grid) {
            let local = ij - origin;
            let bit = u32((local.y & 3) * 4 + (local.x & 3));
            if ((mask & (1u << bit)) != 0u) {
                *work += 1u;
                let tex = textureLoad(plant_cells, local, layer, 0);
                plant = plant_from_baked(ij, tree, tex);
                has_plant = true;
            }
        } else {
            *work += 1u;
            plant = plant_candidate(ij, tree);
            if (plant.base.z > -1e8) {
                let c = plant.base.xy;
                let ground = terrain_height(c.x, c.y);
                let level = ground + curvature(c.x, c.y);
                if (!((desert.site == SITE_PAPOOSE && level < -5.0)
                    || door_spot(vec3f(c, ground)).kind != SPOT_NONE)) {
                    plant.base.z = ground - 0.05;
                    has_plant = true;
                }
            }
        }
        if (has_plant) {
            let hit = plant_trace(plant, p0, d, t, t_out, work, cap, need_normal);
            if (hit.t <= t_out || hit.clear < t_out) {
                return hit;
            }
        }
        if (t_out >= tb) {
            return plant_miss();
        }
        t = t_out;
        if (t_next.x < t_next.y) {
            ij.x += step.x;
            t_next.x += t_step.x;
            if (ij.x < bmin.x || ij.x > bmax.x) {
                return plant_miss();
            }
        } else {
            ij.y += step.y;
            t_next.y += t_step.y;
            if (ij.y < bmin.y || ij.y > bmax.y) {
                return plant_miss();
            }
        }
    }
    return plant_miss();
}

// The cells of a grid `cell` metres wide the chord crosses on [ta, tb], in
// order, until one holds a plant the chord meets, or the work reaches `cap`.
// Walks 4×4 coarse blocks first using the baked plant_blocks texture,
// skipping empty blocks and blocks outside the chord's z range in one load.
fn plant_walk_opt(p0: vec3f, d: vec3f, ta: f32, tb: f32, tree: bool, work: ptr<function, u32>, cap: u32, need_normal: bool) -> PlantHit {
    if (!(tb > ta)) {
        return plant_miss();
    }
    let cell = select(SHRUB_CELL, TREE_CELL, tree);
    let origin = select(desert.plant_origin.xy, desert.plant_origin.zw, tree);
    let baked = origin.x != 0x7fffffff;
    let layer = select(0, 1, tree);
    let block_origin = origin >> vec2u(2u);
    let bcell = 4.0 * cell;
    let start = p0.xy + ta * d.xy;
    // Guard against i32 overflow in bij * 4 at extreme camera coordinates.
    if (!baked && max(abs(start.x), abs(start.y)) > 2.5e8 * bcell) {
        return plant_miss();
    }
    var bij = vec2i(floor(start / bcell));
    let step = vec2i(sign(d.xy));
    var t_next = vec2f(3e38);
    var t_step = vec2f(3e38);
    for (var axis = 0u; axis < 2u; axis++) {
        if (abs(d[axis]) > 1e-12) {
            let edge = (f32(bij[axis]) + select(0.0, 1.0, d[axis] > 0.0)) * bcell;
            t_next[axis] = (edge - p0[axis]) / d[axis];
            t_step[axis] = bcell / abs(d[axis]);
        }
    }
    var t = ta;
    for (var k = 0u; k < PLANT_CELL_CAP; k++) {
        if (*work >= cap) {
            return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
        }
        let t_out = min(min(t_next.x, t_next.y), tb);
        let local_b = bij - block_origin;
        let in_grid = baked && local_b.x >= 0 && local_b.x < 80 && local_b.y >= 0 && local_b.y < 80;
        var test_block = !in_grid;
        var mask = 0xffffu;
        if (in_grid) {
            let blk = textureLoad(plant_blocks, local_b, layer, 0);
            mask = u32(blk.z);
            if (mask != 0u) {
                let za = p0.z + t * d.z;
                let zb = p0.z + t_out * d.z;
                test_block = min(za, zb) <= blk.x && max(za, zb) >= blk.y;
            }
        }
        if (test_block) {
            let hit = plant_walk_block(bij, origin, layer, mask, in_grid, cell, tree, p0, d, t, t_out, work, cap, need_normal);
            if (hit.t <= t_out || hit.clear < t_out) {
                return hit;
            }
        }
        if (t_out >= tb) {
            return plant_miss();
        }
        t = t_out;
        if (t_next.x < t_next.y) {
            bij.x += step.x;
            t_next.x += t_step.x;
        } else {
            bij.y += step.y;
            t_next.y += t_step.y;
        }
    }
    return PlantHit(2.0, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), t);
}

fn plant_walk(p0: vec3f, d: vec3f, ta: f32, tb: f32, tree: bool, work: ptr<function, u32>, cap: u32) -> PlantHit {
    return plant_walk_opt(p0, d, ta, tb, tree, work, cap, true);
}

// The first plant on the chord p0 + t d, t ∈ [0, t_end], where t_end is the
// ground's hit (or how far the ground is clear). Only the stretch within
// each grid's range of the camera and, by the ground's march, within
// PLANT_REACH of the ground (`near`) is walked for trees, within
// shrub_reach of it (`low`) for shrubs, each walk with `walk_cap` of
// work of its own.
fn plants_hit_opt(
    p0: vec3f,
    d: vec3f,
    t_end: f32,
    near: vec2f,
    low: vec2f,
    work: ptr<function, u32>,
    walk_cap: u32,
    need_normal: bool,
) -> PlantHit {
    let camera = render.origin.yzw;
    let away = length(p0 - camera);
    let len = length(d);
    let lo = max(near.x, 0.0);
    let hi = min(near.y, t_end);
    if (away > TREE_RANGE || !(len > 0.0) || !(hi > lo)) {
        return plant_miss();
    }
    var first = plant_miss();
    for (var kind = 0u; kind < 2u; kind++) {
        let is_tree = kind == 0u;
        let range = select(SHRUB_RANGE, TREE_RANGE, is_tree);
        let p_lo = select(max(lo, low.x), lo, is_tree);
        let p_hi = min(select(min(min(hi, low.y), min(first.t, first.clear)), hi, is_tree), (range - away) / len);
        let h = plant_walk_opt(p0, d, p_lo, p_hi, is_tree, work, *work + walk_cap, need_normal);
        if (h.t < first.t) {
            first = h;
        }
        first.clear = min(first.clear, h.clear);
        if (!need_normal && (first.t <= p_hi || first.clear < p_hi)) {
            return first;
        }
    }
    return first;
}

fn plants_hit(p0: vec3f, d: vec3f, t_end: f32, near: vec2f, low: vec2f, work: ptr<function, u32>) -> PlantHit {
    return plants_hit_opt(p0, d, t_end, near, low, work, PLANT_WALK_CAP, true);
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

// Distance-adaptive Hermite sub-chord sag tolerance: 5 mm near the camera,
// scaling to 1/3rd of a pixel at distance so distant curved steps avoid
// excessive sub-chord splitting while staying sub-pixel accurate.
fn env_sag_at(p: vec3f) -> f32 {
    if (render.height <= 1u) {
        return env_sag();
    }
    let dist = length(p - render.origin.yzw);
    let pixel = dist * 2.0 * render.tan_half_fov / f32(render.height);
    return max(0.005, 0.35 * pixel);
}

// Maximum top z of any baked plant (layer 0 = shrubs, 1 = trees) overlapping
// the 2D box [box_lo, box_hi], or +1e9 if outside the baked grid.
fn plant_box_max_z(box_lo: vec2f, box_hi: vec2f, tree: bool) -> f32 {
    let origin = select(desert.plant_origin.xy, desert.plant_origin.zw, tree);
    if (origin.x == 0x7fffffff) {
        return 1e9;
    }
    let bcell = 4.0 * select(SHRUB_CELL, TREE_CELL, tree);
    let block_origin = origin >> vec2u(2u);
    let b0 = vec2i(floor(box_lo / bcell)) - block_origin;
    let b1 = vec2i(floor(box_hi / bcell)) - block_origin;
    if (b0.x < 0 || b0.y < 0 || b1.x >= 80 || b1.y >= 80) {
        return 1e9;
    }
    // Only fast-check small boxes (steps inside a bubble span 1–2 blocks).
    if (b1.x - b0.x > 1 || b1.y - b0.y > 1) {
        return 1e9;
    }
    let layer = select(0, 1, tree);
    var best = textureLoad(plant_blocks, b0, layer, 0).x;
    if (b1.x != b0.x) {
        best = max(best, textureLoad(plant_blocks, vec2i(b1.x, b0.y), layer, 0).x);
    }
    if (b1.y != b0.y) {
        best = max(best, textureLoad(plant_blocks, vec2i(b0.x, b1.y), layer, 0).x);
        if (b1.x != b0.x) {
            best = max(best, textureLoad(plant_blocks, b1, layer, 0).x);
        }
    }
    return best;
}

const CAN_HULL: u32 = 1u;
const CAN_GROUND: u32 = 2u;
const CAN_PLANTS: u32 = 4u;

// Conservative bitmask of which surfaces (hull, terrain, plants) the curved
// step from x0 to x1, straying at most `sag` from its chord, can come near.
// Uses the tight hull cylinder, terrain maximum pyramid, and baked plant block
// heights so steps in empty air skip sub-chord splitting and env_hit, and
// steps near one surface skip testing the others.
fn env_step_can_hit_mask(x0: vec3f, x1: vec3f, sag: f32) -> u32 {
    var mask = 0u;
    if ((desert.flags & DESERT_HULL) != 0u) {
        let q0 = hull_local(x0);
        let q1 = hull_local(x1);
        let pad_q = sag * desert.hull_origin.w;
        if (min(q0.z, q1.z) <= HULL_MAX_Z + pad_q && max(q0.z, q1.z) >= HULL_MIN_Z - pad_q) {
            let qd = q1.xy - q0.xy;
            let d2 = dot(qd, qd);
            var u = 0.0;
            if (d2 > 0.0) {
                u = clamp(-dot(q0.xy, qd) / d2, 0.0, 1.0);
            }
            let closest = q0.xy + u * qd;
            let r_pad = HULL_MAX_RHO + pad_q;
            if (dot(closest, closest) <= r_pad * r_pad) {
                mask |= CAN_HULL;
            }
        }
    }
    let z_low = min(x0.z, x1.z) - sag;
    if (z_low > desert.top + PLANT_REACH) {
        return mask;
    }
    if (desert.layer_count > 0u) {
        let layer = desert.layers[0];
        let box_lo = min(x0.xy, x1.xy) - vec2f(sag);
        let box_hi = max(x0.xy, x1.xy) + vec2f(sag);
        if (box_lo.x > layer.west + layer.band && box_hi.x < layer_east(layer) - layer.band
            && box_lo.y > layer_south(layer) + layer.band && box_hi.y < layer.north - layer.band) {
            let inv = 1.0 / layer.cell;
            let cells = vec2i(i32(layer.columns) - 1, i32(layer.rows) - 1);
            let g_lo = clamp(vec2i(floor(vec2f((box_lo.x - layer.west) * inv, (layer.north - box_hi.y) * inv))), vec2i(0), cells - vec2i(1));
            let g_hi = clamp(vec2i(floor(vec2f((box_hi.x - layer.west) * inv, (layer.north - box_lo.y) * inv))), vec2i(0), cells - vec2i(1));
            let diff = g_hi - g_lo;
            let span = max(diff.x, diff.y);
            var lvl = 0u;
            if (span > 0) {
                lvl = min(layer.levels - 1u, u32(ceil(log2(f32(span + 1)))));
            }
            let n0 = g_lo >> vec2u(lvl);
            let n1 = g_hi >> vec2u(lvl);
            var highest = textureLoad(terrain_max, n0, 0, i32(lvl)).x;
            if (n1.x != n0.x) {
                highest = max(highest, textureLoad(terrain_max, vec2i(n1.x, n0.y), 0, i32(lvl)).x);
            }
            if (n1.y != n0.y) {
                highest = max(highest, textureLoad(terrain_max, vec2i(n0.x, n1.y), 0, i32(lvl)).x);
                if (n1.x != n0.x) {
                    highest = max(highest, textureLoad(terrain_max, n1, 0, i32(lvl)).x);
                }
            }
            if (z_low <= highest) {
                mask |= CAN_GROUND | CAN_PLANTS;
            } else if (z_low <= highest + PLANT_REACH) {
                let p_top = max(plant_box_max_z(box_lo, box_hi, false), plant_box_max_z(box_lo, box_hi, true));
                if (z_low <= p_top) {
                    mask |= CAN_GROUND | CAN_PLANTS;
                }
            }
            return mask;
        }
    }
    return mask | CAN_GROUND | CAN_PLANTS;
}

fn env_step_can_hit(x0: vec3f, x1: vec3f, sag: f32) -> bool {
    return env_step_can_hit_mask(x0, x1, sag) != 0u;
}

// Unified chord intersection / shadow-occlusion test against the enabled
// surfaces in `mask`. When `need_normal` is false (shadow occlusion), skips
// surface normals, returns early on hull/ground hits, and uses shadow caps.
fn env_hit_core(x0: vec3f, x1: vec3f, mask: u32, need_normal: bool) -> EnvHit {
    let d = x1 - x0;
    var work = 0u;
    var hull = Trace(2.0, 1.0);
    if ((mask & CAN_HULL) != 0u) {
        hull = hull_hit(x0, d, &work);
        if (!need_normal) {
            if (hull.t <= 1.0) {
                return EnvHit(hull.t, ENV_SURFACE, CLASS_HULL, MATERIAL_HULL, vec3f(0.0, 0.0, 1.0), work);
            }
            if (hull.clear < 1.0) {
                return EnvHit(hull.clear, ENV_INCOMPLETE, CLASS_ACTIVE, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), work);
            }
        }
    }
    // Nothing beyond the hull's hit (or how far its trace got) matters: the
    // ground is marched only up to it.
    let end = min(hull.t, hull.clear);
    var ground = March(end, false, true, NEAR_NONE, NEAR_NONE);
    let march_cap = select(SHADOW_MARCH_CAP, ENV_MARCH_CAP, need_normal);
    if ((mask & CAN_GROUND) != 0u && end > 0.0) {
        ground = terrain_hit(x0, d * end, &work, march_cap);
        ground.t *= end;
        ground.near *= end;
        ground.low *= end;
        if (!need_normal) {
            if (ground.hit) {
                return EnvHit(ground.t, ENV_SURFACE, CLASS_GROUND, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), work);
            }
            if (!ground.done) {
                return EnvHit(ground.t, ENV_INCOMPLETE, CLASS_ACTIVE, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), work);
            }
        }
    }
    var plant = plant_miss();
    let plant_cap = select(SHADOW_PLANT_CAP, PLANT_WALK_CAP, need_normal);
    if ((mask & CAN_PLANTS) != 0u) {
        plant = plants_hit_opt(x0, d, ground.t, ground.near, ground.low, &work, plant_cap, need_normal);
    }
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
        if (need_normal) {
            hit.normal = hull_normal(x0 + hull_t * d);
        }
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
        if (need_normal) {
            let inside = hangar_surface(p);
            if (inside.w > 0.0) {
                hit.material = MATERIAL_HANGAR;
                hit.normal = inside.xyz;
            } else {
                hit.normal = terrain_normal(p.x, p.y);
            }
        }
    } else if (clear < 1.0) {
        hit.s = clear;
        hit.status = ENV_INCOMPLETE;
    }
    hit.work = work;
    return hit;
}

fn env_hit_masked(x0: vec3f, x1: vec3f, mask: u32) -> EnvHit {
    return env_hit_core(x0, x1, mask, true);
}

fn env_hit(x0: vec3f, x1: vec3f) -> EnvHit {
    return env_hit_core(x0, x1, CAN_HULL | CAN_GROUND | CAN_PLANTS, true);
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

// Exposure, then a filmic curve (Narkowicz's fit of ACES), then sRGB.
fn tone_map(radiance: vec3f) -> vec3f {
    let x = max(radiance * desert.exposure, vec3f(0.0));
    let mapped = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3f(0.0), vec3f(1.0));
    return srgb_encode(mapped);
}

// The sine of the sun's elevation where the stars start to show, 2°, and
// where the night is full, 6° below the horizon (render::environment::
// NIGHT_SUN_Z: below it the renderer binds the stars' density map).
const NIGHT_SUN_Z: f32 = 0.034899497;
const DEEP_NIGHT_SUN_Z: f32 = -0.104528463;

// How much of the night has fallen: 0 by day, 1 from 6° below the horizon.
fn nightfall() -> f32 {
    return smoothstep(NIGHT_SUN_Z, DEEP_NIGHT_SUN_Z, desert.sun.z);
}

// The sky along d: Hillaire's, and at night Demo 1's star sky
// (sky_stars.wgsl) above the horizon, dimmed by the air it shines through
// and added in linear light, so twilight outshines it. The stars are shown
// at their own exposure, as Demo 1's, not the scene's: a camera exposed for
// a night desert shows them so.
fn env_sky(d: vec3f, g: f32) -> vec3f {
    let _unused_g = g;
    let sky = tone_map(sky_radiance(d));
    let night = nightfall();
    if (night <= 0.0 || d.z <= 0.0) {
        return sky;
    }
    let air = atmo_transmittance_at(length(planet_km(render.origin.yzw)), d.z);
    let stars = srgb_decode(star_sky(d)) * air * night * smoothstep(0.0, 0.03, d.z);
    return srgb_encode(min(srgb_decode(sky) + stars, vec3f(1.0)));
}

fn env_sky_deferred() -> bool { return false; }
fn env_sky_shade(d: vec3f, g: f32) -> vec3f { return env_sky(d, g); }
fn env_use_hamiltonian_bubbles() -> bool { return false; }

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

// ---- Lensed light: secondary rays through the bubbles ----
//
// Decision D8 A, R12 (D23 A): where a bubble bends light, the shadow ray
// towards the sun and the hull's reflection are geodesics too, traced with
// the integrator's own Dormand-Prince step, step caps and surfaces on its
// (sub-)chords. A ray that never meets a bubble's support sphere stays a
// straight line, as before. Only the sun's primary image is looked for: the
// shadow ray starts towards the sun, and while its exit direction misses
// the solar disk its start is corrected by Broyden's method, the secant
// method in two dimensions, at most SUN_CORRECTIONS times; the point is lit
// when the ray converges onto the disk unblocked, shadowed when it meets a
// surface, is trapped or does not converge.
//
// Such a shading takes hundreds of trials, far more than a dispatch's
// budget, so it is resumable: a camera ray that ends on a surface whose
// shadow ray or reflection a bubble bends hands its shading to the
// environment (env_shade_begin), which keeps the state in `shades`, one
// Shade per ray slot, and advances it within each later dispatch's budget
// (env_shade_continue) until the colour is known; only then does the ray
// finish. Every other surface is shaded at once, with straight secondary
// rays (env_shade).
//
// Measured on the Time distortion bubble (R = 16 m, wall 2 m, clocks at
// 0.3) seen from above: the lens maps aims to exits far from the identity
// Broyden starts from: after three corrections (D23 A's plan) 7.5 % of the
// picture's shading points had not converged and stood wrongly in shadow,
// after five 1.7 %, after eight 0.07 % (most converge in two). Behind a
// strong converging bubble most of the ground has no primary image of the
// sun at all, and stands in the lens's shadow ring: the lens squeezes the
// sunlight through it into a narrower beam.

// Trials one secondary ray may take, and the shadow ray's corrections.
const SHADOW_TRIALS: u32 = 128u;
const REFLECT_TRIALS: u32 = 96u;
const SUN_CORRECTIONS: u32 = 7u;
// A secondary ray's step tolerance (the camera's is 10⁻⁶ or finer): shadows
// need exit direction to a fraction of the sun's 0.27°, rough-metal hull
// reflections can use a slightly looser tolerance.
const SECONDARY_TOL: f32 = 4e-4;
const REFLECT_TOL: f32 = 2.5e-3;
const SECONDARY_CAP_SCALE: f32 = 4.0;
// Hermite sub-chord sag tolerance for secondary rays (5 cm vs 5 mm for primary).
const SECONDARY_SAG: f32 = 0.05;
const BS32_COST: u32 = 3u;
// The null drift a secondary ray's step may leave before its momentum is
// put back on the light cone: its looser steps drift more than the
// camera's null tolerance allows.
const SECONDARY_DRIFT: f32 = 1e-2;
// tan 0.27°, the sun's radius.
const SUN_DISK_TAN: f32 = 0.0047124;
// How far a straight reflected ray is tested against the surfaces, metres.
const REFLECTION_REACH: f32 = 2000.0;
// The right-hand-side evaluations a straight shadow ray's marches are
// charged as (SHADOW_MARCH_CAP and two plant walks, ENV_WORK_PER_RHS each).
const STRAIGHT_SHADOW_COST: u32 = 176u;

// How a secondary ray's trial ended.
const SEC_FREE: u32 = 0u;    // left every bubble: straight on from x along dir
const SEC_SKY: u32 = 1u;
const SEC_SURFACE: u32 = 2u; // met a surface at x
const SEC_LOST: u32 = 3u;    // trapped, failed, no static frame, or out of trials
const SEC_GOING: u32 = 4u;   // still in flight

// What a shading does next (Shade.state's low byte).
const SHADE_SHADOW_AIM: u32 = 0u;
const SHADE_SHADOW: u32 = 1u;
const SHADE_REFLECT_AIM: u32 = 2u;
const SHADE_REFLECT: u32 = 3u;
const SHADE_DONE: u32 = 4u;
// Shade.state's flags above the phase and the shadow ray's traces so far.
const SHADE_WANTS_REFLECTION: u32 = 0x10000u;

// A resumable shading, 160 bytes (render::environment::SHADE_BYTES). Its
// integers are u32 members, not bit patterns in an f32: small integers are
// denormal floats, which a backend may flush to zero on a move or a load.
struct Shade {
    // The surface: the hit point, and its class code | material << 8.
    p: vec3f,
    hit: u32,
    // The camera ray's direction there; phase | traces << 8 | flags.
    d: vec3f,
    state: u32,
    // The normal facing the camera ray; the sun's visibility once known.
    n: vec4f,
    // The secondary ray in flight: (x, k), and its step h, ln of the last
    // accepted error and its Killing energy, and trials | rejected << 31.
    x: vec4f,
    k: vec4f,
    ctl: vec3f,
    trials: u32,
    // Broyden's state: the aim a and the previous a_prev, the Jacobian
    // (columns), and the previous miss; the reflection's radiance.
    aim: vec4f,
    jac: vec4f,
    miss: vec4f,
    reflected: vec4f,
}

@group(2) @binding(8) var<storage, read_write> shades: array<Shade>;

// One trial's end: its status, and at a surface the hit and its point; at
// an exit, where and along which direction.
struct SecStep {
    status: u32,
    hit: EnvHit,
    x: vec3f,
    dir: vec3f,
    // Right-hand-side evaluations and marches spent, in RHS units.
    used: u32,
}

// Whether a ray from p along v meets a bubble: the metric's step cap is
// finite inside a support sphere or on a line that reaches one, and
// unlimited (or the integrator's own, negative) elsewhere.
fn bends_light(p: vec3f, v: vec3f) -> bool {
    let cap = metric_step_cap(vec4f(0.0, p), v);
    return cap >= 0.0 && cap < 1e38;
}

// The unit vector along the coordinate direction v in the rest frame of the
// static observer u at a point with metric g: (0, v) made orthogonal to u.
// Its spatial part is v itself, as u has none.
fn static_unit(g: mat4x4f, u: vec4f, v: vec3f) -> vec4f {
    let e = vec4f(0.0, v);
    let n = e + dot(u, g * e) * u;
    return n * inverseSqrt(max(dot(n, g * n), 1e-30));
}

// A secondary ray's state checks: finite, a valid metric, its momentum
// put back on the light cone within SECONDARY_DRIFT. Outputs alpha2 so the
// caller can guard metric_trapped_at_horizon without a second metric_at call.
fn accept_secondary(x: vec4f, k: ptr<function, vec4f>, alpha2_out: ptr<function, f32>) -> bool {
    if (!is_finite4(x) || !is_finite4(*k) || !metric_in_domain(x)) {
        return false;
    }
    if (has_bubbles()) {
        let ab = bubble_alpha_beta(x);
        if (!(ab.x > 0.0)) {
            return false;
        }
        let alpha2 = ab.x * ab.x;
        *alpha2_out = alpha2;
        let kv = (*k).yzw;
        let a = -alpha2 + dot(ab.yzw, ab.yzw);
        let b = -2.0 * dot(ab.yzw, kv);
        let c = dot(kv, kv);
        return project_null_abc(a, b, c, alpha2, SECONDARY_DRIFT, k) >= 0.0;
    }
    if (!metric_valid(x)) {
        return false;
    }
    let m = metric_at(x);
    let alpha2 = -1.0 / m.g_inv[0][0];
    *alpha2_out = alpha2;
    return project_null(m.g, alpha2, SECONDARY_DRIFT, k) >= 0.0;
}

// The static observer's four-velocity at p, ∂_t/N; zero where no observer
// can stay at rest.
fn static_observer(g: mat4x4f) -> vec4f {
    let n2 = -g[0][0];
    if (!(n2 > 1e-6)) {
        return vec4f(0.0);
    }
    return vec4f(inverseSqrt(n2), 0.0, 0.0, 0.0);
}

// Bogacki-Shampine 3(2) step of size h from y with FSAL derivative f0:
// three right-hand-side evaluations (instead of DOPRI5's six) for secondary
// shadow and reflection rays at tolerance `tol`.
fn bs32_step(y: Y, f0: Y, h: f32, tol: f32) -> Trial {
    let k2 = rhs(Y(y.x + h * (0.5 * f0.x), y.k + h * (0.5 * f0.k)));
    let k3 = rhs(Y(y.x + h * (0.75 * k2.x), y.k + h * (0.75 * k2.k)));
    let y1 = Y(
        y.x + h * ((2.0 / 9.0) * f0.x + (1.0 / 3.0) * k2.x + (4.0 / 9.0) * k3.x),
        y.k + h * ((2.0 / 9.0) * f0.k + (1.0 / 3.0) * k2.k + (4.0 / 9.0) * k3.k),
    );
    let k4 = rhs(y1);
    let ex = h * ((-5.0 / 72.0) * f0.x + (1.0 / 12.0) * k2.x + (1.0 / 9.0) * k3.x - (1.0 / 8.0) * k4.x);
    let ek = h * ((-5.0 / 72.0) * f0.k + (1.0 / 12.0) * k2.k + (1.0 / 9.0) * k3.k - (1.0 / 8.0) * k4.k);
    let qx = ex / (tol * (1.0 + max(abs(y.x), abs(y1.x))));
    let qk = ek / (tol * (1.0 + max(abs(y.k), abs(y1.k))));
    let err = sqrt((dot(qx, qx) + dot(qk, qk)) / 8.0);
    let finite = is_finite(err) && is_finite4(y1.x) && is_finite4(y1.k)
        && is_finite4(k4.x) && is_finite4(k4.k);
    return Trial(y1, k4, err, finite);
}

// Sub-chord surface test for a secondary curved step with sag tolerance
// SECONDARY_SAG and Hermite bounding-volume culling.
fn sec_step_hit(y0: Y, f0: Y, y1: Y, f1: Y, h: f32, shadow_only: bool, chord: ptr<function, vec3f>) -> EnvHit {
    let delta = y1.x.yzw - y0.x.yzw;
    let a = h * f0.x.yzw - delta;
    let b = h * f1.x.yzw - delta;
    let sag = max(length(4.0 * a + 2.0 * b), length(2.0 * a + 4.0 * b)) * 0.125;
    var mask = env_step_can_hit_mask(y0.x.yzw, y1.x.yzw, sag);
    if (!shadow_only) {
        mask &= ~CAN_PLANTS;
    }
    if (mask == 0u) {
        *chord = delta;
        return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
    }
    let n = ceil(sqrt(sag / SECONDARY_SAG));
    var pieces = 1u;
    if (n > 1.0) {
        pieces = u32(min(n, 8.0));
    }
    var p_a = y0.x.yzw;
    var work = 0u;
    for (var i = 1u; i <= pieces; i++) {
        var p_b = y1.x.yzw;
        if (i < pieces) {
            p_b = hermite_at(y0, f0, y1, f1, h, f32(i) / f32(pieces)).x.yzw;
        }
        var hit = env_hit_core(p_a, p_b, mask, !shadow_only);
        work += hit.work;
        if (hit.status != ENV_MISS) {
            *chord = p_b - p_a;
            hit.s = (f32(i - 1u) + hit.s) / f32(pieces);
            hit.work = work;
            return hit;
        }
        p_a = p_b;
    }
    *chord = delta;
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), work);
}

// Starts a secondary ray in s from p towards dir (the light arriving at p
// from dir, a backward ray like the camera's): false where no observer
// can stay at rest or the momentum is not finite.
fn sec_start_cached(s: ptr<function, Shade>, p: vec3f, dir: vec3f, cached_f: ptr<function, Y>, f_valid: ptr<function, bool>) -> bool {
    let x0 = vec4f(0.0, p);
    let m = metric_at(x0);
    let u = static_observer(m.g);
    if (u.x == 0.0) {
        return false;
    }
    var k = static_unit(m.g, u, dir) - u;
    var alpha2 = 1.0;
    if (!accept_secondary(x0, &k, &alpha2)) {
        return false;
    }
    let y = Y(x0, k);
    let f = rhs(y);
    let direction = sign(k.x);
    var h: f32;
    if (metric_flat_step(y.x, f.x.yzw * direction) > 0.0) {
        h = render.length_unit * direction;
    } else {
        var cap = metric_step_cap(y.x, f.x.yzw * direction);
        if (cap < 0.0) {
            cap = MAX_STEP_OVER_R * max(radius(y.x), render.length_unit);
        }
        h = initial_step(y, f, direction, SECONDARY_CAP_SCALE * min(cap, ENV_MAX_STEP), render.length_unit);
    }
    (*s).x = x0;
    (*s).k = k;
    (*s).ctl = vec3f(h, LN_FACOLD_FLOOR, dot(m.g[0], k));
    (*s).trials = 0u;
    *cached_f = f;
    *f_valid = true;
    return true;
}

fn sec_start(s: ptr<function, Shade>, p: vec3f, dir: vec3f) -> bool {
    var cf = Y(vec4f(0.0), vec4f(0.0));
    var fv = false;
    return sec_start_cached(s, p, dir, &cf, &fv);
}

// One trial of the secondary ray in s, reusing cached FSAL derivative when valid.
fn sec_trial_cached(s: ptr<function, Shade>, shadow_only: bool, cached_f: ptr<function, Y>, f_valid: ptr<function, bool>) -> SecStep {
    var res = SecStep(SEC_GOING, EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u), (*s).x.yzw, vec3f(0.0), 0u);
    var y = Y((*s).x, (*s).k);
    let ctl = (*s).ctl;
    let bits = (*s).trials;
    let trials = bits & 0x7fffffffu;
    let rejected = (bits & 0x80000000u) != 0u;
    let v = normalize(y.k.yzw);
    res.dir = v;
    if (!bends_light(y.x.yzw, v)) {
        res.status = SEC_FREE;
        return res;
    }
    let max_trials = select(REFLECT_TRIALS, SHADOW_TRIALS, shadow_only);
    if (trials >= max_trials) {
        res.status = SEC_LOST;
        return res;
    }
    let direction = sign(y.k.x);
    let motion = (y.k.yzw / y.k.x) * direction;
    let flat_cap = metric_flat_step(y.x, motion);
    let is_flat = flat_cap > 0.0;
    var f: Y;
    var y1: Y;
    var f1: Y;
    var h_try = 0.0;
    var next_ctl = ctl;
    if (is_flat) {
        // Exact straight jump to the nearest bubble's support sphere.
        let h_mag = min(flat_cap, ENV_MAX_STEP);
        h_try = h_mag * direction;
        f = Y(vec4f(1.0, y.k.yzw / y.k.x), vec4f(0.0));
        y1 = Y(y.x + h_try * f.x, y.k);
        f1 = f;
        res.used = 1u;
    } else {
        if (*f_valid) {
            f = *cached_f;
        } else {
            f = rhs(y);
            *cached_f = f;
            *f_valid = true;
        }
        var cap = metric_step_cap(y.x, f.x.yzw * direction);
        if (cap < 0.0) {
            cap = MAX_STEP_OVER_R * max(radius(y.x), render.length_unit);
        }
        h_try = min(abs(ctl.x), SECONDARY_CAP_SCALE * min(cap, ENV_MAX_STEP)) * direction;
        res.used += BS32_COST;
        if (abs(h_try) <= STEP_FLOOR_ULPS * F32_EPSILON * render.length_unit) {
            res.status = SEC_LOST;
            return res;
        }
        let tol = select(REFLECT_TOL, SECONDARY_TOL, shadow_only);
        let t = bs32_step(y, f, h_try, tol);
        // A rejected trial keeps the state, with the step it gives.
        (*s).trials = (trials + 1u) | 0x80000000u;
        if (!t.finite) {
            (*s).ctl.x = h_try * FACC2;
            return res;
        }
        let err = t.err;
        let ln_err = log(max(err, ERR_FLOOR));
        if (err > 1.0) {
            (*s).ctl.x = h_try / min(FACC1, exp(0.30 * ln_err) / SAFE);
            return res;
        }
        let fac = clamp(exp(0.30 * ln_err - BETA * ctl.y) / SAFE, FACC2, FACC1);
        var h_next = h_try / fac;
        if (rejected && abs(h_next) > abs(h_try)) {
            h_next = h_try;
        }
        next_ctl = vec3f(h_next, select(LN_FACOLD_FLOOR, ln_err, err > FACOLD_FLOOR), ctl.z);
        y1 = t.y;
        f1 = t.f;
    }
    var chord: vec3f;
    let surface = sec_step_hit(y, f, y1, f1, h_try, shadow_only, &chord);
    res.used += (surface.work + ENV_WORK_PER_RHS - 1u) / ENV_WORK_PER_RHS;
    if (surface.status == ENV_INCOMPLETE) {
        res.status = SEC_LOST;
        return res;
    }
    if (surface.status == ENV_SURFACE) {
        res.status = SEC_SURFACE;
        res.hit = surface;
        if (is_flat) {
            res.x = mix(y.x.yzw, y1.x.yzw, surface.s);
            res.dir = v;
        } else {
            res.x = hermite_at(y, f, y1, f1, h_try, surface.s).x.yzw;
            res.dir = normalize(chord);
        }
        return res;
    }
    if (is_flat) {
        (*s).x = y1.x;
        (*s).trials = trials + 1u;
        *cached_f = f;
        *f_valid = true;
        res.x = y1.x.yzw;
        return res;
    }
    if (radius(y1.x) >= scene.r_sky && dot(y1.x.yzw, y1.k.yzw) > 0.0) {
        res.status = SEC_SKY;
        res.x = y1.x.yzw;
        res.dir = normalize(y1.k.yzw);
        return res;
    }
    var k1 = y1.k;
    var alpha2 = 1.0;
    if (!accept_secondary(y1.x, &k1, &alpha2)
        || (alpha2 * k1.x * k1.x > 1e5 * ctl.z * ctl.z && metric_trapped_at_horizon(y1.x, k1, ctl.z))) {
        res.status = SEC_LOST;
        return res;
    }
    (*s).x = y1.x;
    (*s).k = k1;
    (*s).ctl = next_ctl;
    (*s).trials = trials + 1u;
    // Reuse f1 as FSAL only when projection left k^t unchanged, so secondary
    // integration stays strictly independent of dispatch boundaries.
    if (k1.x == y1.k.x) {
        *cached_f = f1;
        *f_valid = true;
    } else {
        *f_valid = false;
    }
    res.x = y1.x.yzw;
    return res;
}

fn sec_trial(s: ptr<function, Shade>) -> SecStep {
    var cf = Y(vec4f(0.0), vec4f(0.0));
    var fv = false;
    return sec_trial_cached(s, false, &cf, &fv);
}

// The plane across the sun the shadow ray's aim and miss live in.
fn sun_plane(sun: vec3f) -> mat2x3f {
    var side = vec3f(0.0, 0.0, 1.0);
    if (abs(sun.z) > 0.9) {
        side = vec3f(1.0, 0.0, 0.0);
    }
    let t1 = normalize(cross(sun, side));
    return mat2x3f(t1, cross(sun, t1));
}

fn shade_phase(s: ptr<function, Shade>) -> u32 {
    return (*s).state & 0xffu;
}

// Moves s to `phase`, keeping its traces and flags.
fn shade_set_phase(s: ptr<function, Shade>, phase: u32) {
    (*s).state = ((*s).state & ~0xffu) | phase;
}

// The shadow ray's answer is known: on to the reflection or done.
fn shade_lit(s: ptr<function, Shade>, visible: f32) {
    (*s).n.w = visible;
    let wants = ((*s).state & SHADE_WANTS_REFLECTION) != 0u;
    shade_set_phase(s, select(SHADE_DONE, SHADE_REFLECT_AIM, wants));
}

// Updates Broyden's Jacobian and aims the next shadow trial after missing the sun.
fn shade_shadow_correct(s: ptr<function, Shade>, miss: vec2f) {
    let bits = (*s).state;
    let traces = (bits >> 8u) & 0xffu;
    if (traces >= SUN_CORRECTIONS) {
        shade_lit(s, 0.0);
        return;
    }
    let miss_len = length(miss);
    let prev_len = length((*s).miss.xy);
    if (traces >= 3u && miss_len > 0.35 && miss_len >= prev_len) {
        shade_lit(s, 0.0);
        return;
    }
    let a = (*s).aim.xy;
    var jac = mat2x2f((*s).jac.xy, (*s).jac.zw);
    if (traces > 0u) {
        let da = a - (*s).aim.zw;
        let dd = dot(da, da);
        if (dd > 0.0) {
            let c = (miss - (*s).miss.xy - jac * da) / dd;
            jac += mat2x2f(c * da.x, c * da.y);
        }
    }
    let det = determinant(jac);
    if (!(abs(det) > 1e-6)) {
        shade_lit(s, 0.0);
        return;
    }
    let next = a - (mat2x2f(vec2f(jac[1][1], -jac[0][1]), vec2f(-jac[1][0], jac[0][0])) * miss) / det;
    if (dot(next, next) > 16.0) {
        shade_lit(s, 0.0);
        return;
    }
    (*s).aim = vec4f(next, a);
    (*s).jac = vec4f(jac[0], jac[1]);
    (*s).miss = vec4f(miss, 0.0, 0.0);
    (*s).state = (bits & ~0xff00u & ~0xffu) | ((traces + 1u) << 8u) | SHADE_SHADOW_AIM;
}

// Advances the shading in s by at most `budget` right-hand-side
// evaluations (at least one action); returns those it spent.
// Straight shadow/reflection tail traces are funneled through a single
// `env_hit_core` call site so Metal compiles only two copies of the ray
// marcher into `advance_shade` instead of five.
fn shade_run(s: ptr<function, Shade>, budget: u32) -> u32 {
    var used = 0u;
    var cached_f = Y(vec4f(0.0), vec4f(0.0));
    var f_valid = false;
    loop {
        let phase = shade_phase(s);
        let p = (*s).p;
        let n = (*s).n.xyz;
        let bits = (*s).hit;
        let is_hull = (bits & 0xffu) == CLASS_HULL;
        let needs_tail_shadow = phase == SHADE_DONE && (*s).n.w < -0.5;
        let needs_tail_reflect = phase == SHADE_DONE && is_hull && (*s).reflected.w == 0.0;
        if ((phase == SHADE_DONE && !needs_tail_shadow && !needs_tail_reflect) || (used > 0u && used + BS32_COST > budget)) {
            break;
        }
        // Straight-ray request (0 = none, 1 = shadow tail, 2 = reflection tail, 3 = straight shadow).
        var straight_kind = 0u;
        var sr_p = vec3f(0.0);
        var sr_dir = vec3f(0.0, 0.0, 1.0);
        if (needs_tail_shadow) {
            straight_kind = 3u;
            sr_p = p + 0.05 * n;
            sr_dir = desert.sun.xyz;
        } else if (needs_tail_reflect) {
            straight_kind = 2u;
            sr_p = p + 0.02 * n;
            sr_dir = reflect((*s).d, n);
        } else {
            switch phase {
                case SHADE_SHADOW_AIM, SHADE_REFLECT_AIM: {
                    let is_shadow = phase == SHADE_SHADOW_AIM;
                    if (!is_shadow && (*s).n.w < -0.5) {
                        straight_kind = 3u;
                        sr_p = p + 0.05 * n;
                        sr_dir = desert.sun.xyz;
                    } else {
                        used += 2u;
                        var start_ok = true;
                        var start_p = p + 0.05 * n;
                        var start_dir = vec3f(0.0, 0.0, 1.0);
                        if (is_shadow) {
                            let sun = desert.sun.xyz;
                            let plane = sun_plane(sun);
                            let a = (*s).aim.xy;
                            start_dir = normalize(sun + a.x * plane[0] + a.y * plane[1]);
                        } else {
                            let m = metric_at(vec4f(0.0, p));
                            let u = static_observer(m.g);
                            if (u.x == 0.0) {
                                start_ok = false;
                            } else {
                                let incoming = static_unit(m.g, u, (*s).d);
                                let normal = static_unit(m.g, u, n);
                                start_p = p + 0.02 * n;
                                start_dir = normalize((incoming - 2.0 * dot(incoming, m.g * normal) * normal).yzw);
                            }
                        }
                        if (start_ok && sec_start_cached(s, start_p, start_dir, &cached_f, &f_valid)) {
                            shade_set_phase(s, select(SHADE_REFLECT, SHADE_SHADOW, is_shadow));
                        } else if (is_shadow) {
                            shade_lit(s, 0.0);
                        } else {
                            (*s).reflected = vec4f(0.0, 0.0, 0.0, 1.0);
                            shade_set_phase(s, SHADE_DONE);
                        }
                    }
                }
                case SHADE_SHADOW, SHADE_REFLECT: {
                    let is_shadow = phase == SHADE_SHADOW;
                    let step = sec_trial_cached(s, is_shadow, &cached_f, &f_valid);
                    used += step.used;
                    if (step.status != SEC_GOING) {
                        f_valid = false;
                        if (is_shadow) {
                            if (step.status != SEC_FREE && step.status != SEC_SKY) {
                                shade_lit(s, 0.0);
                            } else {
                                let sun = desert.sun.xyz;
                                let along = dot(step.dir, sun);
                                if (along <= 0.0) {
                                    shade_lit(s, 0.0);
                                } else {
                                    let plane = sun_plane(sun);
                                    let miss = vec2f(dot(step.dir, plane[0]), dot(step.dir, plane[1])) / along;
                                    if (length(miss) < SUN_DISK_TAN) {
                                        if (step.status == SEC_SKY) {
                                            shade_lit(s, 1.0);
                                        } else {
                                            used += STRAIGHT_SHADOW_COST;
                                            straight_kind = 1u;
                                            sr_p = step.x;
                                            sr_dir = step.dir;
                                        }
                                    } else {
                                        shade_shadow_correct(s, miss);
                                    }
                                }
                            }
                        } else if (step.status == SEC_SURFACE) {
                            (*s).reflected = vec4f(reflected_surface(step.hit, step.x, step.dir), 1.0);
                            shade_set_phase(s, SHADE_DONE);
                        } else if (step.status == SEC_LOST) {
                            (*s).reflected = vec4f(0.0, 0.0, 0.0, 1.0);
                            shade_set_phase(s, SHADE_DONE);
                        } else {
                            straight_kind = 2u;
                            sr_p = step.x;
                            sr_dir = step.dir;
                        }
                    }
                }
                default: {}
            }
        }
        if (straight_kind != 0u) {
            let is_reflect = straight_kind == 2u;
            var vis = 0.0;
            var hit = EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, MATERIAL_GROUND, vec3f(0.0, 0.0, 1.0), 0u);
            let reach = select(
                clamp((max(desert.top, hull_top()) + 10.0 - sr_p.z) / max(sr_dir.z, 1e-6), 1.0, 60000.0),
                1000.0,
                is_reflect,
            );
            if (is_reflect || sr_dir.z > 0.0) {
                let mask = select(CAN_HULL | CAN_GROUND | CAN_PLANTS, CAN_HULL | CAN_GROUND, is_reflect);
                hit = env_hit_core(sr_p, sr_p + reach * sr_dir, mask, is_reflect);
                vis = select(0.0, 1.0, hit.status == ENV_MISS);
            }
            if (straight_kind == 1u) {
                shade_lit(s, vis);
            } else if (straight_kind == 3u) {
                (*s).n.w = vis;
            } else {
                var colour: vec3f;
                if (hit.status == ENV_SURFACE) {
                    colour = reflected_surface(hit, sr_p + hit.s * reach * sr_dir, sr_dir);
                } else {
                    let ground_light = desert.sun_light.rgb * max(desert.sun.z, 0.0) * 0.25 + desert.sky_light.rgb * 0.25;
                    colour = sky_radiance(normalize(vec3f(sr_dir.xy, max(sr_dir.z, 0.02))));
                    if (sr_dir.z < 0.0) {
                        colour = mix(colour, ground_light * 0.3 / PI, smoothstep(0.0, -0.1, sr_dir.z));
                    }
                }
                if (!needs_tail_reflect) {
                    used += (hit.work + ENV_WORK_PER_RHS - 1u) / ENV_WORK_PER_RHS;
                }
                (*s).reflected = vec4f(colour, 1.0);
                shade_set_phase(s, SHADE_DONE);
            }
        }
    }
    return used;
}

// The normal of a hit facing a ray that arrives along d.
fn facing(normal: vec3f, d: vec3f) -> vec3f {
    return select(normal, -normal, dot(normal, d) > 0.0);
}

// A shading for the hit at p of a ray along d, when a bubble bends its
// shadow ray or (on the hull) its reflection; its phase is SHADE_DONE when
// neither bends.
fn shade_new(hit: EnvHit, p: vec3f, d: vec3f) -> Shade {
    let n = facing(hit.normal, d);
    let sun = desert.sun.xyz;
    let lit = sun.z > 0.0 && dot(n, sun) > 0.0;
    let wants_shadow = lit && bends_light(p + 0.05 * n, sun);
    let wants_reflection = hit.code == CLASS_HULL && bends_light(p, reflect(d, n));
    var s: Shade;
    s.p = p;
    s.hit = hit.code | (hit.material << 8u);
    var phase = SHADE_DONE;
    if (wants_shadow) {
        phase = SHADE_SHADOW_AIM;
    } else if (wants_reflection) {
        phase = SHADE_REFLECT_AIM;
    }
    s.d = d;
    s.state = phase | select(0u, SHADE_WANTS_REFLECTION, wants_reflection);
    let visible = select(0.0, -1.0, lit && !wants_shadow && phase != SHADE_DONE);
    s.n = vec4f(n, visible);
    s.aim = vec4f(0.0);
    s.jac = vec4f(1.0, 0.0, 0.0, 1.0);
    s.miss = vec4f(0.0);
    s.reflected = vec4f(0.0);
    return s;
}

// The hit a shading stands for.
fn shade_hit(s: ptr<function, Shade>) -> EnvHit {
    let bits = (*s).hit;
    return EnvHit(1.0, ENV_SURFACE, bits & 0xffu, bits >> 8u, (*s).n.xyz, 0u);
}

// The environment interface's resumable shading (see above): true when the
// hit's shading continues in later dispatches.
fn env_shade_begin(i: u32, hit: EnvHit, p: vec3f, d: vec3f) -> bool {
    if (!has_bubbles()) {
        return false;
    }
    var s = shade_new(hit, p, d);
    if (shade_phase(&s) == SHADE_DONE) {
        return false;
    }
    shades[i] = s;
    return true;
}

fn env_shade_continue(i: u32, budget: u32) -> ShadeStep {
    var s = shades[i];
    let used = shade_run(&s, budget);
    shades[i] = s;
    let hit = shade_hit(&s);
    if (shade_phase(&s) != SHADE_DONE || s.n.w < -0.5 || (hit.code == CLASS_HULL && s.reflected.w == 0.0)) {
        return ShadeStep(false, CLASS_ACTIVE, vec3f(0.0), used);
    }
    return ShadeStep(true, hit.code, shade_surface_resolved(hit, s.p, s.d, s.n.w, s.reflected.rgb), used);
}

// Helpers for adaptive 2×2 coarse-to-fine lensed shadows & reflections.
fn env_shade_can_wait(i: u32) -> bool {
    let phase = shades[i].state & 0xffu;
    if (phase == SHADE_DONE) {
        return false;
    }
    // Plants never reuse neighbour shadows, so trace them immediately with anchors.
    return (shades[i].hit >> 8u) < MATERIAL_SHRUB;
}

fn env_shade_wants_shadow(i: u32) -> bool {
    let phase = shades[i].state & 0xffu;
    return phase == SHADE_SHADOW_AIM || phase == SHADE_SHADOW;
}

fn env_shade_wants_reflect(i: u32) -> bool {
    return (shades[i].state & SHADE_WANTS_REFLECTION) != 0u;
}

fn env_shade_shadow_done(i: u32) -> bool {
    let phase = shades[i].state & 0xffu;
    return phase >= SHADE_REFLECT_AIM;
}

fn env_shade_shadow_lit(i: u32) -> bool {
    return shades[i].n.w > 0.5;
}

fn env_shade_reflect_done(i: u32) -> bool {
    return shades[i].reflected.w > 0.5;
}

// Whether fill pixel i lies on the same smooth continuous surface as anchor
// pixel a (so uniform 2×2 anchor shadow/reflection reuse is safe).
// Uses a point-to-plane test so flat ground at grazing angles stays compatible
// while silhouettes, depth discontinuities, and shrubs keep exact shading.
fn env_shade_compatible(i: u32, anchor: u32) -> bool {
    let hi = shades[i].hit;
    let ha = shades[anchor].hit;
    if (hi != ha) {
        return false;
    }
    let mat = hi >> 8u;
    if (mat >= MATERIAL_SHRUB) {
        return false;
    }
    let ni = shades[i].n.xyz;
    let na = shades[anchor].n.xyz;
    if (dot(ni, na) < 0.96) {
        return false;
    }
    let dp = shades[i].p - shades[anchor].p;
    if (abs(dot(dp, na)) > 0.15) {
        return false;
    }
    return dot(dp, dp) < 2.25;
}

// Seeds pixel i's Broyden search with a neighbouring lit anchor's converged
// aim and Jacobian so shadow-boundary pixels converge in 1–2 traces.
fn env_shade_seed_aim(i: u32, anchor: u32) {
    shades[i].aim = vec4f(shades[anchor].aim.xy, vec2f(0.0));
    shades[i].jac = shades[anchor].jac;
}

fn env_shade_set_shadow(i: u32, lit: bool) {
    var s = shades[i];
    shade_lit(&s, select(0.0, 1.0, lit));
    shades[i] = s;
}

// Reuses a bilinearly interpolated lensed reflection from 4 surrounding 2×2
// hull anchors when their normals and reflected radiances vary smoothly;
// sharp reflection edges fall back to exact per-pixel reflection tracing.
fn env_shade_try_bilinear_reflect(
    i: u32,
    a00: u32,
    a10: u32,
    a01: u32,
    a11: u32,
    fx: f32,
    fy: f32,
) -> bool {
    let ni = shades[i].n.xyz;
    if (dot(ni, shades[a00].n.xyz) < 0.985 || dot(ni, shades[a10].n.xyz) < 0.985
        || dot(ni, shades[a01].n.xyz) < 0.985 || dot(ni, shades[a11].n.xyz) < 0.985) {
        return false;
    }
    let r00 = shades[a00].reflected.rgb;
    let r10 = shades[a10].reflected.rgb;
    let r01 = shades[a01].reflected.rgb;
    let r11 = shades[a11].reflected.rgb;
    let lo = min(min(r00, r10), min(r01, r11));
    let hi = max(max(r00, r10), max(r01, r11));
    let scale = vec3f(0.03) + 0.08 * (lo + hi) * 0.5;
    if (!all(hi - lo <= scale)) {
        return false;
    }
    let interp = mix(mix(r00, r10, fx), mix(r01, r11, fx), fy);
    var s = shades[i];
    s.reflected = vec4f(interp, 1.0);
    s.state &= ~SHADE_WANTS_REFLECTION;
    let phase = shade_phase(&s);
    if (phase == SHADE_REFLECT_AIM || phase == SHADE_REFLECT) {
        shade_set_phase(&s, SHADE_DONE);
    }
    shades[i] = s;
    return true;
}

fn env_shade_finish_if_done(i: u32) -> ShadeStep {
    var s = shades[i];
    if (shade_phase(&s) != SHADE_DONE || s.n.w < -0.5) {
        return ShadeStep(false, CLASS_ACTIVE, vec3f(0.0), 0u);
    }
    let hit = shade_hit(&s);
    if (hit.code == CLASS_HULL && s.reflected.w == 0.0) {
        // Hand off un-reflected hull hits to advance_shade so resolve_waits
        // stays lightweight and never pulls in straight_reflection / env_hit.
        return ShadeStep(false, CLASS_ACTIVE, vec3f(0.0), 0u);
    }
    return ShadeStep(true, hit.code, shade_surface_resolved(hit, s.p, s.d, s.n.w, s.reflected.rgb), 0u);
}

// The colour of a surface a reflected ray met, shaded simply: its albedo
// in the sun's and the sky's light, no shadow, no reflection of its own.
fn reflected_surface(hit: EnvHit, x: vec3f, d: vec3f) -> vec3f {
    var n = hit.normal;
    if (dot(n, d) > 0.0) {
        n = -n;
    }
    let sun = desert.sun.xyz;
    var albedo: vec3f;
    if (hit.code == CLASS_HULL) {
        albedo = hull_material(x).rgb * 0.6;
    } else if (hit.material == MATERIAL_HANGAR) {
        albedo = linear(vec3f(130.0, 128.0, 122.0));
    } else if (hit.material >= MATERIAL_SHRUB) {
        albedo = linear(vec3f(92.0, 96.0, 70.0));
    } else {
        albedo = ground_albedo(x, n);
    }
    let light = desert.sun_light.rgb * max(dot(n, sun), 0.0) + desert.sky_light.rgb * (0.5 + 0.5 * n.z)
        + corona_lamp(x, n);
    return albedo / PI * light;
}

// The straight reflection from `start` along r: the first surface within
// REFLECTION_REACH, else the sky (and the ground's light below the
// horizon), within env_hit's caps; adds the march's work to `work`.
fn straight_reflection(start: vec3f, r: vec3f, work: ptr<function, u32>) -> vec3f {
    let ground_light = desert.sun_light.rgb * max(desert.sun.z, 0.0) * 0.25 + desert.sky_light.rgb * 0.25;
    // Rough metallic hull reflections skip small desert plants and cap at 1 km.
    let reach = 1000.0;
    let hit = env_hit_masked(start, start + reach * r, CAN_HULL | CAN_GROUND);
    *work += hit.work;
    if (hit.status == ENV_SURFACE) {
        return reflected_surface(hit, start + hit.s * reach * r, r);
    }
    var reflected = sky_radiance(normalize(vec3f(r.xy, max(r.z, 0.02))));
    if (r.z < 0.0) {
        reflected = mix(reflected, ground_light * 0.3 / PI, smoothstep(0.0, -0.1, r.z));
    }
    return reflected;
}

// Whether nothing stands between p and the sky along the unit sun (a
// straight shadow ray, in flat space).
fn straight_visible(p: vec3f, sun: vec3f) -> f32 {
    if (sun.z <= 0.0) {
        return 0.0;
    }
    // Far enough to rise above every hill and the hull, at most 60 km.
    let len = clamp((max(desert.top, hull_top()) + 10.0 - p.z) / sun.z, 1.0, 60000.0);
    let hit = env_hit_core(p, p + sun * len, CAN_HULL | CAN_GROUND | CAN_PLANTS, false);
    return select(0.0, 1.0, hit.status == ENV_MISS);
}

// A surface shaded at once, its shadow ray and reflection straight (no
// bubble bends them, env_shade_begin). Shares one `env_hit_core` call site
// between the straight shadow and hull reflection passes to keep Metal
// shader compile times small.
fn env_shade(hit: EnvHit, p: vec3f, d: vec3f) -> vec3f {
    let n = facing(hit.normal, d);
    let sun = desert.sun.xyz;
    var visible = 0.0;
    var reflected = vec3f(0.0);
    let do_shadow = sun.z > 0.0 && dot(n, sun) > 0.0;
    let do_reflect = hit.code == CLASS_HULL;
    for (var kind = 0u; kind < 2u; kind++) {
        let is_reflect = kind == 1u;
        if ((!is_reflect && !do_shadow) || (is_reflect && !do_reflect)) {
            continue;
        }
        let start = select(p + 0.05 * n, p + 0.02 * n, is_reflect);
        let dir = select(sun, reflect(d, n), is_reflect);
        let reach = select(
            clamp((max(desert.top, hull_top()) + 10.0 - start.z) / max(sun.z, 1e-6), 1.0, 60000.0),
            1000.0,
            is_reflect,
        );
        let mask = select(CAN_HULL | CAN_GROUND | CAN_PLANTS, CAN_HULL | CAN_GROUND, is_reflect);
        let res = env_hit_core(start, start + reach * dir, mask, is_reflect);
        if (!is_reflect) {
            visible = select(0.0, 1.0, res.status == ENV_MISS);
        } else if (res.status == ENV_SURFACE) {
            reflected = reflected_surface(res, start + res.s * reach * dir, dir);
        } else {
            let ground_light = desert.sun_light.rgb * max(sun.z, 0.0) * 0.25 + desert.sky_light.rgb * 0.25;
            reflected = sky_radiance(normalize(vec3f(dir.xy, max(dir.z, 0.02))));
            if (dir.z < 0.0) {
                reflected = mix(reflected, ground_light * 0.3 / PI, smoothstep(0.0, -0.1, dir.z));
            }
        }
    }
    return shade_surface_resolved(hit, p, d, visible, reflected);
}

// The colour of a surface hit at p by a ray along d, with the sun's
// visibility there and the hull's reflection when it is given (w = 1; else
// the straight one).
fn shade_surface(hit: EnvHit, p: vec3f, d: vec3f, visible: f32, given: vec4f) -> vec3f {
    var reflected = given.rgb;
    if (hit.code == CLASS_HULL && given.w == 0.0) {
        let n = facing(hit.normal, d);
        var work = 0u;
        reflected = straight_reflection(p + 0.02 * n, reflect(d, n), &work);
    }
    return shade_surface_resolved(hit, p, d, visible, reflected);
}

// Surface shading once visibility and any hull reflection are already known
// (never traces secondary rays, keeping resolve_waits tiny to compile).
fn shade_surface_resolved(hit: EnvHit, p: vec3f, d: vec3f, visible: f32, reflected: vec3f) -> vec3f {
    var n = facing(hit.normal, d);
    let sun = desert.sun.xyz;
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
        radiance = albedo / PI * (sun_light + ambient * 0.8 + through + corona_lamp(p, n));
    } else if (hit.code == CLASS_HULL) {
        let material = hull_material(p);
        let albedo = material.rgb;
        let metal = material.a;
        let cos_sun = max(dot(n, sun), 0.0);
        let sun_light = desert.sun_light.rgb * cos_sun * visible;
        let ambient = desert.sky_light.rgb * (0.5 + 0.5 * n.z) + ground_light * (0.5 - 0.5 * n.z);
        let diffuse = albedo / PI * (sun_light + ambient + corona_lamp(p, n)) * (1.0 - 0.6 * metal);
        // A rough metal reflects what lies in the mirror direction (traced
        // through the bubbles when one bends it) and a soft highlight of
        // the sun.
        let f0 = mix(0.04, 0.6, metal);
        let fresnel = f0 + (1.0 - f0) * pow(1.0 - max(dot(-d, n), 0.0), 5.0);
        let h = normalize(sun - d);
        let highlight = desert.sun_light.rgb * visible * pow(max(dot(n, h), 0.0), 60.0) * 2.0 * metal;
        radiance = diffuse + fresnel * reflected * 0.7 + highlight * cos_sun + corona_skin(p, n);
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
        radiance = albedo / PI * (sun_light + ambient + corona_lamp(p, n));
    }
    // The haze between the camera and the surface (aerial perspective).
    // Adaptive quadrature: air density varies over ~1.2–8 km scale heights, so
    // short spans need far fewer steps than distant mountains.
    let camera = render.origin.yzw;
    let span = length(p - camera);
    var atmo_steps = 8u;
    if (span < 500.0) {
        atmo_steps = 1u;
    } else if (span < 3000.0) {
        atmo_steps = 2u;
    } else if (span < 20000.0) {
        atmo_steps = 4u;
    }
    let air = atmo_scatter(planet_km(camera), (p - camera) / max(span, 1e-3), span * 1e-3, atmo_steps, sun);
    return tone_map(radiance * air.transmittance + air.light);
}
