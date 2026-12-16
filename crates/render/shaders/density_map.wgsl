// warp-sim's density-map pass: fills the Milky Way's faint-star density
// (sky_stars.wgsl, galaxy) into a cube map once per renderer, in a module
// of its own (render::shader::density_map_source), so that neither the
// stars' integrator nor a desert at night compiles more for it than the
// star-sky piece. That piece's star_sky reads the integrator's camera
// parameters; this module, which never calls it, gives it a stand-in.

struct FillRender {
    tan_half_fov: f32,
    height: u32,
}
var<private> render: FillRender;

// The density map as fill_density_map writes it: .r is faint-star density,
// .gba is linear Milky Way glow (so voyage shading avoids recomputing 5×4-octave
// 3D fbm per pixel while Demo 1 keeps its bit-exact f32 density).
@group(0) @binding(8) var density_map_out: texture_storage_2d_array<rgba32float, write>;

// Fills the density map: invocation x of row y is texel x % SIZE, x / SIZE of
// face y, for a dispatch of SIZE² / 64 workgroups by 6.
@compute @workgroup_size(64)
fn fill_density_map(@builtin(global_invocation_id) gid: vec3u) {
    let n = DENSITY_MAP_SIZE;
    if (gid.x >= n * n || gid.y >= 6u) {
        return;
    }
    let texel = vec2u(gid.x % n, gid.x / n);
    let d = cube_direction(gid.y, vec2f(texel) / f32(n - 1u));
    let g = galaxy(d);
    textureStore(density_map_out, texel, gid.y, vec4f(g.density, g.glow));
}
