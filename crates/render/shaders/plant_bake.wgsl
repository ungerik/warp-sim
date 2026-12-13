// Precomputes the desert's procedural plants into a 320×320 cell grid and an
// 80×80 coarse 4×4 block accelerator (two layers: 0 = shrubs, 1 = trees),
// matching env_desert.wgsl's plant_candidate, terrain_height and door_spot
// rules bit for bit.

const SITE_PAPOOSE: u32 = 0u;
const SITE_ARIZONA: u32 = 1u;
const DESERT_DOORS: u32 = 4u;
const MAX_LAYERS: u32 = 4u;
const PLANET_RADIUS: f32 = 6360000.0;

const SHRUB_BASE_HEIGHT: f32 = 0.22;
const SHRUB_HEIGHT_RANGE: f32 = 0.5;
const SHRUB_SPREAD: f32 = 0.7;
const SHRUB_CELL: f32 = 2.5;
const TREE_CELL: f32 = 14.0;

const DOOR_BIG_BAY: f32 = 26.0;
const DOOR_BAY: f32 = 15.0;
const DOOR_PIER: f32 = 2.0;
const DOOR_BAYS: f32 = 9.0;

struct TerrainLayer {
    west: f32,
    north: f32,
    cell: f32,
    band: f32,
    columns: u32,
    rows: u32,
    levels: u32,
    shrub_rise: f32,
}

struct DesertParams {
    layers: array<TerrainLayer, MAX_LAYERS>,
    sun: vec4f,
    sun_light: vec4f,
    sky_light: vec4f,
    hull_origin: vec4f,
    hull_x: vec4f,
    hull_y: vec4f,
    hull_z: vec4f,
    door_start: vec4f,
    door_axes: vec4f,
    door_size: vec4f,
    layer_count: u32,
    site: u32,
    seed: u32,
    flags: u32,
    base: f32,
    top: f32,
    altitude: f32,
    exposure: f32,
    plant_origin: vec4i,
}

@group(0) @binding(0) var<uniform> desert: DesertParams;
@group(0) @binding(1) var terrain_heights: texture_2d_array<f32>;
@group(0) @binding(2) var plant_cells_out: texture_storage_2d_array<rgba32float, write>;
@group(0) @binding(3) var plant_blocks_out: texture_storage_2d_array<rgba32float, write>;

fn hash_u32(v: u32) -> u32 {
    var h = v * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return (h >> 22u) ^ h;
}

fn hash2(i: vec2i, salt: u32) -> f32 {
    let h = hash_u32(bitcast<u32>(i.x) ^ hash_u32(bitcast<u32>(i.y) ^ hash_u32(salt ^ desert.seed)));
    return f32(h >> 8u) / 16777216.0;
}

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

fn layer_texel(l: u32, i: i32, j: i32) -> f32 {
    return textureLoad(terrain_heights, vec2i(i, j), i32(l), 0).x;
}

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

fn layer_inset(l: u32, x: f32, y: f32) -> f32 {
    let layer = desert.layers[l];
    return min(min(x - layer.west, layer_east(layer) - x), min(layer.north - y, y - layer_south(layer)));
}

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

fn terrain_layer(x: f32, y: f32) -> u32 {
    for (var l = 0u; l < desert.layer_count; l++) {
        if (layer_inset(l, x, y) >= 0.0) {
            return l;
        }
    }
    return desert.layer_count;
}

fn terrain_height(x: f32, y: f32) -> f32 {
    let l = terrain_layer(x, y);
    var flat = desert.base;
    if (l < desert.layer_count) {
        flat = layer_height(l, x, y);
    }
    return flat - curvature(x, y);
}

fn in_door_area(p: vec3f) -> bool {
    if ((desert.flags & DESERT_DOORS) == 0u) {
        return false;
    }
    let along = desert.door_axes.xy;
    let inward = vec2f(along.y, -along.x);
    let r = p.xy - desert.door_start.xy;
    let u = dot(r, along);
    let v = dot(r, inward);
    let length = desert.door_size.x;
    if (u < 0.0 || u > length) {
        return false;
    }
    let rise = p.z - desert.door_start.z;
    if (v < -0.3) {
        return v > -desert.door_size.y && rise < 0.2;
    }
    return true;
}

var<workgroup> wg_top: array<f32, 16>;
var<workgroup> wg_bot: array<f32, 16>;
var<workgroup> wg_occ: array<u32, 16>;

@compute @workgroup_size(4, 4, 1)
fn bake_plants(
    @builtin(global_invocation_id) gid: vec3u,
    @builtin(local_invocation_id) lid: vec3u,
    @builtin(workgroup_id) wid: vec3u,
) {
    let tree = gid.z != 0u;
    let origin = select(desert.plant_origin.xy, desert.plant_origin.zw, tree);
    let ij = origin + vec2i(gid.xy);
    var cell = SHRUB_CELL;
    var salt = 101u;
    var densest = 0.7;
    if (tree) {
        cell = TREE_CELL;
        salt = 202u;
        densest = select(0.12, 0.3, desert.site == SITE_ARIZONA);
    }
    let seed = hash_u32(bitcast<u32>(ij.x) ^ hash_u32(bitcast<u32>(ij.y) ^ hash_u32(salt ^ desert.seed)));
    let roll = unit_hash(seed, 8u);
    var exists = false;
    var centre = vec2f(0.0);
    var base_z = -1e9;
    var radius = 0.0;
    var height = 0.0;
    if (roll < densest) {
        let corner = vec2f(ij) * cell;
        let cluster = noise2((corner + 0.5 * cell) / 40.0, salt + 7u);
        var chance = densest * smoothstep(0.2, 0.7, cluster);
        height = SHRUB_BASE_HEIGHT + SHRUB_HEIGHT_RANGE * unit_hash(seed, 3u) * unit_hash(seed, 4u);
        radius = height * (1.0 + SHRUB_SPREAD * unit_hash(seed, 5u));
        if (tree && desert.site == SITE_ARIZONA) {
            chance = densest * smoothstep(0.2, 0.7, cluster);
            height = 4.0 + 6.0 * unit_hash(seed, 3u);
            radius = 1.5;
        } else if (tree) {
            chance = densest * smoothstep(0.3, 0.75, cluster);
            height = 3.0 + 4.0 * unit_hash(seed, 3u);
            radius = 0.6 * height + 0.7;
        }
        if (roll < chance) {
            let jitter = vec2f(unit_hash(seed, 6u), unit_hash(seed, 7u));
            centre = corner + radius + jitter * (cell - 2.0 * radius);
            let ground = terrain_height(centre.x, centre.y);
            let level = ground + curvature(centre.x, centre.y);
            if (!(desert.site == SITE_PAPOOSE && level < -5.0) && !in_door_area(vec3f(centre, ground))) {
                exists = true;
                base_z = ground - 0.05;
            }
        }
    }
    let texel = select(vec4f(0.0, 0.0, -1e9, 0.0), vec4f(centre, base_z, radius), exists);
    textureStore(plant_cells_out, vec2i(gid.xy), i32(gid.z), texel);

    let idx = lid.y * 4u + lid.x;
    wg_top[idx] = select(-1e9, base_z + height, exists);
    wg_bot[idx] = select(1e9, base_z, exists);
    wg_occ[idx] = select(0u, 1u, exists);
    workgroupBarrier();

    if (idx == 0u) {
        var max_z = -1e9;
        var min_z = 1e9;
        var mask = 0u;
        for (var k = 0u; k < 16u; k++) {
            if (wg_occ[k] != 0u) {
                max_z = max(max_z, wg_top[k]);
                min_z = min(min_z, wg_bot[k]);
                mask |= (1u << k);
            }
        }
        textureStore(plant_blocks_out, vec2i(wid.xy), i32(wid.z), vec4f(max_z, min_z, f32(mask), 0.0));
    }
}
