// The desert's ground as both the integrator's desert environment
// (env_desert.wgsl) and the plant grid's bake (plant_bake.wgsl) compute it:
// the per-revision parameters, the hashes and the height rule. The module
// that includes it declares `desert` (DesertParams) and `terrain_heights`
// (the height grids, one layer each) at bindings of its own.

// Height grids at most: three measured grids and the door patch
// (render::environment::MAX_LAYERS).
const MAX_LAYERS: u32 = 4u;

const PLANET_RADIUS: f32 = 6360000.0;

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

fn unit_hash(seed: u32, k: u32) -> f32 {
    return f32(hash_u32(seed ^ (k * 0x9e3779b9u)) >> 8u) / 16777216.0;
}

// ---- The height rule ----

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
