// Precomputes the desert's procedural plants into a 320×320 cell grid and an
// 80×80 coarse 4×4 block accelerator (two layers: 0 = shrubs, 1 = trees),
// matching env_desert.wgsl's plant_candidate and door_spot rules bit for bit.
// The ground's height and the hashes are desert_ground.wgsl's, which this
// module follows (shader::plant_bake_source).

const SITE_PAPOOSE: u32 = 0u;
const SITE_ARIZONA: u32 = 1u;
const DESERT_DOORS: u32 = 4u;

const SHRUB_BASE_HEIGHT: f32 = 0.22;
const SHRUB_HEIGHT_RANGE: f32 = 0.5;
const SHRUB_SPREAD: f32 = 0.7;
const SHRUB_CELL: f32 = 2.5;
const TREE_CELL: f32 = 14.0;

const DOOR_BIG_BAY: f32 = 26.0;
const DOOR_BAY: f32 = 15.0;
const DOOR_PIER: f32 = 2.0;
const DOOR_BAYS: f32 = 9.0;

@group(0) @binding(0) var<uniform> desert: DesertParams;
@group(0) @binding(1) var terrain_heights: texture_2d_array<f32>;
@group(0) @binding(2) var plant_cells_out: texture_storage_2d_array<rgba32float, write>;
@group(0) @binding(3) var plant_blocks_out: texture_storage_2d_array<rgba32float, write>;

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
