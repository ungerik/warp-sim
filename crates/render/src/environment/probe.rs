//! `env_probe`: the desert module's own WGSL run on chosen inputs, local GPU
//! tests (`WARP_GPU_TESTS=1`, decision D7 B) against analytic answers and
//! the Rust terrain (`docs/designs/s4-demo.md`, decision R7, D18 A: no Rust
//! copy of `env_hit`). The entry points are appended to the desert's
//! integrator module for the test only, as `star_cells`' are to the stars'.

use std::sync::Arc;

use wgpu::util::DeviceExt;

use super::terrain::{Layer, PLANET_RADIUS, Terrain};
use super::{Desert, GpuTerrain, HullPose, Site, sun_direction};
use crate::layout::RenderParams;
use crate::{Renderer, shader};

const ENTRIES: &str = r#"
struct ProbeCase {
    a: vec4f,
    b: vec4f,
}
@group(0) @binding(20) var<storage, read> probe_cases: array<ProbeCase>;
@group(0) @binding(21) var<storage, read_write> probe_out: array<vec4f>;

@compute @workgroup_size(1)
fn probe_hit(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    let h = env_hit(c.a.xyz, c.b.xyz);
    probe_out[2u * gid.x] = vec4f(h.s, f32(h.status), f32(h.code), f32(h.material));
    probe_out[2u * gid.x + 1u] = vec4f(h.normal, f32(h.work));
}

// A step of size 1 from a.xyz to b.xyz bent by B = (a.w, 0, b.w): its
// Hermite interpolant is the chord plus 4s(1 − s)B (a = 4B, b = −4B in
// chord_pieces' terms), through the integrator's own chord_pieces and
// step_hit, as a curved step in a warp bubble is tested.
@compute @workgroup_size(1)
fn probe_step(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    let delta = c.b.xyz - c.a.xyz;
    let bend = vec3f(c.a.w, 0.0, c.b.w);
    let k = vec4f(-1.0, normalize(delta));
    let y0 = Y(vec4f(0.0, c.a.xyz), k);
    let y1 = Y(vec4f(1.0, c.b.xyz), k);
    let f0 = Y(vec4f(1.0, delta + 4.0 * bend), vec4f(0.0));
    let f1 = Y(vec4f(1.0, delta - 4.0 * bend), vec4f(0.0));
    var mask = 0u;
    let pieces = chord_pieces(y0, f0, y1, f1, 1.0, &mask);
    var chord: vec3f;
    let h = step_hit(y0, f0, y1, f1, 1.0, pieces, mask, &chord);
    probe_out[2u * gid.x] = vec4f(h.s, f32(h.status), f32(h.code), f32(pieces));
    probe_out[2u * gid.x + 1u] = vec4f(h.normal, f32(h.work));
}

@compute @workgroup_size(1)
fn probe_height(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    probe_out[2u * gid.x] = vec4f(terrain_height(c.a.x, c.a.y), 0.0, 0.0, 0.0);
}

@compute @workgroup_size(1)
fn probe_sky(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    probe_out[2u * gid.x] = vec4f(sky_radiance(normalize(c.a.xyz)), 0.0);
}

// The sun's light at a ground point a.xyz facing the sun, through the
// resumable shading run to its end in dispatches of the default budget:
// its visibility, the straight shadow ray's, whether a bubble bends it, and
// the dispatches it took.
@compute @workgroup_size(1)
fn probe_sun(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    let sun = desert.sun.xyz;
    let p = c.a.xyz - 0.05 * sun;
    let hit = EnvHit(1.0, ENV_SURFACE, CLASS_GROUND, MATERIAL_GROUND, sun, 0u);
    var s = shade_new(hit, p, -sun);
    var rounds = 0u;
    var visible = s.n.w;
    if (shade_phase(&s) != SHADE_DONE) {
        while (shade_phase(&s) != SHADE_DONE && rounds < 10000u) {
            shade_run(&s, 224u);
            rounds += 1u;
        }
        visible = s.n.w;
    } else {
        visible = straight_visible(c.a.xyz, sun);
    }
    let bent = select(0.0, 1.0, bends_light(c.a.xyz, sun));
    probe_out[2u * gid.x] = vec4f(visible, straight_visible(c.a.xyz, sun), bent, f32(rounds));
}

// A secondary ray from a.xyz along b.xyz to its end: (status, end) and the
// end's direction and the trials it took.
@compute @workgroup_size(1)
fn probe_secondary(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    var s: Shade;
    var step = SecStep(SEC_LOST, EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0), 0u), c.a.xyz, vec3f(0.0), 0u);
    var trials = 0u;
    if (sec_start(&s, c.a.xyz, normalize(c.b.xyz))) {
        loop {
            step = sec_trial(&s);
            trials += 1u;
            if (step.status != SEC_GOING) {
                break;
            }
        }
    }
    probe_out[2u * gid.x] = vec4f(f32(step.status), step.x);
    probe_out[2u * gid.x + 1u] = vec4f(step.dir, f32(trials));
}

@compute @workgroup_size(1)
fn probe_plant(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    let p = plant_candidate(vec2i(c.a.xy), c.a.z > 0.5);
    probe_out[2u * gid.x] = vec4f(p.base, p.radius);
    probe_out[2u * gid.x + 1u] = vec4f(p.height, 0.0, 0.0, 0.0);
}

@compute @workgroup_size(1)
fn probe_procedural_plant(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    let ij = vec2i(c.a.xy);
    let tree = c.a.z > 0.5;
    var p = plant_candidate(ij, tree);
    var exists = false;
    if (p.base.z > -1e8) {
        let ground = terrain_height(p.base.x, p.base.y);
        let level = ground + curvature(p.base.x, p.base.y);
        if (!((desert.site == SITE_PAPOOSE && level < -5.0)
            || door_spot(vec3f(p.base.xy, ground)).kind != SPOT_NONE)) {
            p.base.z = ground - 0.05;
            exists = true;
        }
    }
    if (!exists) {
        p.base = vec3f(0.0, 0.0, -1e9);
        p.radius = 0.0;
    }
    probe_out[2u * gid.x] = vec4f(p.base, p.radius);
    probe_out[2u * gid.x + 1u] = vec4f(p.height, 0.0, 0.0, 0.0);
}

@compute @workgroup_size(1)
fn probe_baked_plant(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    let ij = vec2i(c.a.xy);
    let tree = c.a.z > 0.5;
    let origin = select(desert.plant_origin.xy, desert.plant_origin.zw, tree);
    let local = ij - origin;
    let layer = select(0, 1, tree);
    let tex = textureLoad(plant_cells, local, layer, 0);
    let blk = textureLoad(plant_blocks, local / 4, layer, 0);
    let bit = u32((local.y & 3) * 4 + (local.x & 3));
    let occ = (u32(blk.z) & (1u << bit)) != 0u;
    let p = plant_from_baked(ij, tree, tex);
    probe_out[2u * gid.x] = vec4f(p.base, p.radius);
    probe_out[2u * gid.x + 1u] = vec4f(p.height, select(0.0, 1.0, occ), blk.x, blk.y);
}

// The first shrub on the chord a.xyz → b.xyz, walking every cell it
// crosses: no stretch of the ground's march, and work enough for all.
@compute @workgroup_size(1)
fn probe_shrubs(@builtin(global_invocation_id) gid: vec3u) {
    let c = probe_cases[gid.x];
    var work = 0u;
    let h = plant_walk(c.a.xyz, c.b.xyz - c.a.xyz, 0.0, 1.0, false, &work, 1000000u);
    probe_out[2u * gid.x] = vec4f(h.t, f32(h.material), 0.0, 0.0);
    probe_out[2u * gid.x + 1u] = vec4f(0.0);
}
"#;

/// A desert on the GPU with the probe entry points.
struct Probe {
    renderer: Renderer,
    module: wgpu::ShaderModule,
    desert: Desert,
    terrain: GpuTerrain,
    camera: [f32; 3],
    /// The metric's parameters: flat space, or warp bubbles.
    scene: metric::wgsl::SceneParams,
}

impl Probe {
    fn new(renderer: Renderer, desert: Desert, camera: [f32; 3]) -> Self {
        let scope = renderer
            .device
            .push_error_scope(wgpu::ErrorFilter::Validation);
        let source = format!(
            "{}\n{ENTRIES}",
            shader::integrator_source(metric::wgsl::METRIC_WGSL, &shader::desert_environment())
        );
        let module = renderer
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("warp-sim env_probe"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        if let Some(err) = pollster::block_on(scope.pop()) {
            panic!("the probe module: {err}");
        }
        let terrain = GpuTerrain::upload(&renderer.device, &renderer.queue, &desert.terrain);
        Self {
            renderer,
            module,
            desert,
            terrain,
            camera,
            scene: bytemuck::Zeroable::zeroed(),
        }
    }

    /// The probe with warp bubbles bending its light.
    fn with_bubbles(mut self, bubbles: &[metric::WarpBubble]) -> Self {
        let slice = metric::FlatSlice::new(bubbles).expect("valid bubbles");
        self.scene = metric::wgsl::SceneParams::new(
            &metric::Analytic::FlatSlice(slice),
            metric::TracingDirection::BackwardNull,
            1e5,
            0.01,
            [0; 32],
        );
        self
    }

    /// Runs `entry` on `cases` (two vec4 each), returning two vec4 each.
    fn run(&self, entry: &str, cases: &[[[f32; 4]; 2]]) -> Vec<[[f32; 4]; 2]> {
        let r = &self.renderer;
        let device = &r.device;
        let io = |binding, read_only| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let io_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim env_probe io"),
            entries: &[io(20, true), io(21, false)],
        });
        // The desert pipeline's own groups 1 and 2.
        let p = &r.pipelines;
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("warp-sim env_probe"),
            bind_group_layouts: &[
                Some(&io_layout),
                Some(&p.revision_layout),
                Some(&p.desert_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: Some(&layout),
            module: &self.module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        });
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("warp-sim env_probe"),
                contents,
                usage,
            })
        };
        use wgpu::BufferUsages as U;
        let input = buffer(bytemuck::cast_slice(cases), U::STORAGE);
        let out_bytes = (cases.len() * 32) as u64;
        let output = buffer(&vec![0u8; out_bytes as usize], U::STORAGE | U::COPY_SRC);
        // The GPU column's default tolerances (GpuSettings), which the
        // secondary rays' steps use.
        let render = RenderParams {
            origin: [0.0, self.camera[0], self.camera[1], self.camera[2]],
            width: 1,
            height: 1,
            tan_half_fov: 0.5,
            rtol: 1e-6,
            atol: 1e-6,
            null_tolerance: 1e-3,
            length_unit: 1.0,
            ..Default::default()
        };
        let scene = buffer(bytemuck::bytes_of(&self.scene), U::UNIFORM);
        let render = buffer(bytemuck::bytes_of(&render), U::UNIFORM);
        let (plants, plant_origin) = r.plants(
            &self.desert,
            &self.terrain,
            [
                f64::from(self.camera[0]),
                f64::from(self.camera[1]),
                f64::from(self.camera[2]),
            ],
        );
        let params = buffer(
            bytemuck::bytes_of(&self.desert.params_with_plants(plant_origin)),
            U::UNIFORM,
        );
        let means = buffer(&[0u8; 8], U::STORAGE);
        let shades = buffer(&[0u8; super::SHADE_BYTES as usize], U::STORAGE);
        let atmosphere = r.atmosphere();
        let camera_z = f64::from(self.camera[2]);
        let (_sky_table, sky_view) = atmosphere.sky_view(
            device,
            &r.queue,
            self.desert.sun,
            self.desert.camera_r(camera_z),
        );
        let group = |layout: &wgpu::BindGroupLayout,
                     resources: Vec<(u32, wgpu::BindingResource)>| {
            let entries: Vec<wgpu::BindGroupEntry> = resources
                .into_iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("warp-sim env_probe"),
                layout,
                entries: &entries,
            })
        };
        let groups = [
            group(
                &io_layout,
                vec![
                    (20, input.as_entire_binding()),
                    (21, output.as_entire_binding()),
                ],
            ),
            group(
                &p.revision_layout,
                vec![
                    (0, scene.as_entire_binding()),
                    (1, render.as_entire_binding()),
                ],
            ),
            group(
                &p.desert_layout,
                vec![
                    (0, params.as_entire_binding()),
                    (1, wgpu::BindingResource::TextureView(&self.terrain.heights)),
                    (2, wgpu::BindingResource::TextureView(&self.terrain.pyramid)),
                    (3, means.as_entire_binding()),
                    (
                        4,
                        wgpu::BindingResource::TextureView(&atmosphere.transmittance),
                    ),
                    (5, wgpu::BindingResource::TextureView(&atmosphere.multi)),
                    (6, wgpu::BindingResource::TextureView(&sky_view)),
                    (7, wgpu::BindingResource::Sampler(&atmosphere.sampler)),
                    (8, shades.as_entire_binding()),
                    (9, wgpu::BindingResource::TextureView(&plants.cells)),
                    (10, wgpu::BindingResource::TextureView(&plants.blocks)),
                ],
            ),
        ];
        let floats: Vec<[f32; 4]> = r
            .scoped(|| {
                r.read_via_staging(
                    out_bytes,
                    |encoder, buffer| {
                        {
                            let mut pass = encoder.begin_compute_pass(&Default::default());
                            pass.set_pipeline(&pipeline);
                            for (k, group) in groups.iter().enumerate() {
                                pass.set_bind_group(k as u32, group, &[]);
                            }
                            pass.dispatch_workgroups(cases.len() as u32, 1, 1);
                        }
                        encoder.copy_buffer_to_buffer(&output, 0, buffer, 0, out_bytes);
                    },
                    |bytes| bytemuck::cast_slice(bytes).to_vec(),
                )
            })
            .expect("run the probe");
        floats
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| [pair[0], pair[1]])
            .collect()
    }

    /// `env_hit` on chords: (s, status, class code, material) and the normal.
    fn hits(&self, chords: &[([f64; 3], [f64; 3])]) -> Vec<Hit> {
        let cases: Vec<[[f32; 4]; 2]> = chords.iter().map(|(a, b)| [v4(*a), v4(*b)]).collect();
        self.run("probe_hit", &cases)
            .into_iter()
            .map(|[a, b]| Hit {
                s: f64::from(a[0]),
                status: a[1] as u32,
                code: a[2] as u32,
                material: a[3] as u32,
                normal: [b[0], b[1], b[2]].map(f64::from),
                work: b[3] as u32,
            })
            .collect()
    }
}

fn v4(v: [f64; 3]) -> [f32; 4] {
    [v[0] as f32, v[1] as f32, v[2] as f32, 0.0]
}

#[derive(Debug)]
struct Hit {
    s: f64,
    status: u32,
    code: u32,
    material: u32,
    normal: [f64; 3],
    /// March iterations spent.
    work: u32,
}

const SURFACE: u32 = 1;
const GROUND: u32 = 11;
const HULL: u32 = 3;

/// A layer of `side` samples `cell` apart centred on the origin, heights
/// `f(x, y)`.
fn layer(side: u32, cell: f64, f: impl Fn(f64, f64) -> f64) -> Layer {
    let half = f64::from(side - 1) / 2.0 * cell;
    let heights = (0..side)
        .flat_map(|j| (0..side).map(move |i| (i, j)))
        .map(|(i, j)| f(-half + f64::from(i) * cell, half - f64::from(j) * cell) as f32)
        .collect();
    Layer {
        west: -half,
        north: half,
        cell,
        columns: side,
        rows: side,
        heights,
    }
}

fn desert(terrain: Terrain, hull: Option<HullPose>) -> Desert {
    Desert {
        site: Site::Papoose,
        terrain: Arc::new(terrain),
        sun: sun_direction(30.0, 200.0),
        hull,
        seed: 7,
        doors: None,
        doors_open: false,
        altitude: 1000.0,
        samples: 1,
    }
}

/// The first parameter s of the chord a → b at which it is at or below the
/// ground, by steps of 1 cm (the Rust terrain's height rule).
fn first_crossing(terrain: &Terrain, a: [f64; 3], b: [f64; 3]) -> Option<f64> {
    let len = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt();
    let steps = (len / 0.01).ceil() as u32;
    (0..=steps)
        .map(|k| f64::from(k) / f64::from(steps))
        .find(|&s| {
            let p: [f64; 3] = std::array::from_fn(|k| a[k] + s * (b[k] - a[k]));
            p[2] <= terrain.height(p[0], p[1])
        })
}

fn probe(desert: Desert, camera: [f32; 3]) -> Option<Probe> {
    let renderer = crate::present::tests::renderer()?;
    Some(Probe::new(renderer, desert, camera))
}

// Value: protects=a ray meets level ground where geometry says, on the planet's curve, and grazes past it when above; fails_when=the march skips cells it should test (a pyramid bound too low, a node exit miscomputed), bisects to the wrong side, or loses the curvature; why_new=env_hit is new (T20); seam=env_probe on the real WGSL; no_claim=the shading
#[test]
fn chords_meet_level_ground_where_geometry_says() {
    // At −10 m, playa level, where no plant grows.
    let flat = Terrain::new(vec![layer(65, 10.0, |_, _| -10.0)], -10.0);
    let Some(p) = probe(desert(flat, None), [0.0, 0.0, 10.0]) else {
        return;
    };
    let mut chords = Vec::new();
    let mut expected = Vec::new();
    for k in 0..24 {
        let a = f64::from(k) * 15f64.to_radians();
        let dip = 0.02 + 0.03 * f64::from(k % 5);
        let start = [5.0 * a.cos(), 5.0 * a.sin(), 10.0];
        let end = [
            start[0] + 2000.0 * a.cos(),
            start[1] + 2000.0 * a.sin(),
            10.0 - 2000.0 * dip,
        ];
        // z(s) = 10 − 2000 dip s meets −10 − r²/2R: solve by iteration.
        let mut s = 20.0 / (2000.0 * dip);
        for _ in 0..8 {
            let r = 5.0 + 2000.0 * s;
            s = (20.0 + r * r / (2.0 * PLANET_RADIUS)) / (2000.0 * dip);
        }
        chords.push((start, end));
        expected.push(Some(s));
    }
    // Level, 30 cm above the ground: no hit within 300 m (the curve drops
    // 7 mm there).
    chords.push(([-150.0, 0.0, -9.7], [150.0, 0.0, -9.7]));
    expected.push(None);
    for ((hit, want), chord) in p.hits(&chords).iter().zip(&expected).zip(&chords) {
        match want {
            Some(s) => {
                assert_eq!(
                    (hit.status, hit.code),
                    (SURFACE, GROUND),
                    "{chord:?}: {hit:?}"
                );
                // 2 cm along a 2 km chord.
                assert!(
                    (hit.s - s).abs() * 2000.0 < 0.02,
                    "{chord:?}: {} against {s}",
                    hit.s
                );
                assert!(hit.normal[2] > 0.999, "{hit:?}");
            }
            None => assert_eq!(hit.status, 0, "{chord:?}: {hit:?}"),
        }
    }
}

// Value: protects=a chord whose ground bulges above it between two of a cell's sample points (the bilinear surface is a parabola along the chord) meets it there, and one clearing the bulge does not; fails_when=cell_crossing tests only its quarter samples, or its parabola's vertex, curvature sign or bracket is wrong; why_new=review finding (no test reached the dip branch); seam=env_probe against Terrain::height; no_claim=the hangar's air, which is not a parabola
#[test]
fn a_chord_meets_ground_bulging_between_the_samples() {
    // A saddle in the cell [0, 10] × [0, 10] at playa level: along the chord
    // (10 t, 3 + 5 t) the ground rises to 1.005 m over the floor at t = 0.45,
    // between the quarter samples, which reach 1.0 at most.
    let saddle = |x: f64, y: f64| {
        if (x, y) == (10.0, 0.0) || (x, y) == (0.0, 10.0) {
            -18.0
        } else {
            -20.0
        }
    };
    let terrain = Terrain::new(vec![layer(9, 10.0, saddle)], -20.0);
    let chord = |z: f64| ([0.01, 3.005, z], [9.99, 7.995, z]);
    let below = chord(-20.0 + 1.002);
    let above = chord(-20.0 + 1.008);
    let want = first_crossing(&terrain, below.0, below.1).expect("the bulge reaches the chord");
    assert!(first_crossing(&terrain, above.0, above.1).is_none());
    let Some(p) = probe(desert(terrain, None), [0.0, -20.0, -10.0]) else {
        return;
    };
    let hits = p.hits(&[below, above]);
    assert_eq!(
        (hits[0].status, hits[0].code),
        (SURFACE, GROUND),
        "{:?}",
        hits[0]
    );
    assert!(
        (hits[0].s - want).abs() < 2e-3,
        "{} against {want}",
        hits[0].s
    );
    assert_eq!(hits[1].status, 0, "{:?}", hits[1]);
}

// Value: protects=the march finds the first crossing of the blended ground across nested grids and their bands, and of a lone peak a pyramid node must not skip; fails_when=a stretch is marched in the wrong grid, the band's blend differs from the Rust rule, a node's maximum is read at the wrong level or texel, or a crossing past the first is reported; why_new=the nested march is new (T20, R8, R15); seam=env_probe against Terrain::height; no_claim=chords that cross the ground twice within one cell
#[test]
fn chords_find_the_first_crossing_across_nested_grids_and_peaks() {
    // Below playa level, where no plant grows.
    let rolling = |x: f64, y: f64| 6.0 * (x / 97.0).sin() * (y / 61.0).cos() + 0.01 * x - 30.0;
    // A fine grid inside a coarse one, and a lone 40 m peak in the coarse
    // grid's band and beyond.
    let fine = layer(41, 5.0, rolling);
    let coarse = layer(41, 20.0, |x, y| {
        rolling(x, y)
            + if (x - 300.0).abs() < 1.0 && y.abs() < 1.0 {
                40.0
            } else {
                0.0
            }
    });
    let terrain = Terrain::new(vec![fine, coarse], -32.0);
    let rust = terrain.clone();
    let Some(p) = probe(desert(terrain, None), [-300.0, -300.0, 0.0]) else {
        return;
    };
    let mut chords = Vec::new();
    for k in 0..40 {
        let a = f64::from(k) * 9f64.to_radians();
        let start = [-250.0 * a.cos(), -250.0 * a.sin(), -16.0 + f64::from(k % 7)];
        let end = [250.0 * a.cos(), 250.0 * a.sin(), -36.0 + f64::from(k % 3)];
        chords.push((start, end));
    }
    // Across the peak at 300 m east, half of it in the coarse grid's outer
    // band: over it, and into its flank.
    chords.push(([250.0, 0.0, 15.0], [350.0, 0.0, 15.0]));
    chords.push(([250.0, 0.0, -5.0], [350.0, 0.0, -5.0]));
    // Value: protects=a chord with both ends inside the finest grid (terrain_hit's one-march fast path) meets the same blended ground as one cut at every grid's box, and a chord that only starts inside still leaves the grid; fails_when=the fast path is taken on one end's inset alone, marches another layer, or skips the band's blend with the coarser grid; why_new=every chord above starts 250 m out, outside the fine grid's ±100 m, so none took the fast path across nested grids; seam=none; no_claim=how much faster the one march is (docs/performance.md)
    // Inside the fine grid whole, band to band, then from inside it out
    // into the coarse grid: all end below every ground.
    let inside = chords.len();
    for k in 0..12 {
        let a = f64::from(k) * 15f64.to_radians();
        let z = -16.0 + f64::from(k % 5);
        chords.push((
            [-95.0 * a.cos(), -95.0 * a.sin(), z],
            [95.0 * a.cos(), 95.0 * a.sin(), -40.0],
        ));
        chords.push((
            [-60.0 * a.cos(), -60.0 * a.sin(), z],
            [220.0 * a.cos(), 220.0 * a.sin(), -40.0],
        ));
    }
    let mut checked = 0;
    let mut from_inside = 0;
    for (n, (hit, (a, b))) in p.hits(&chords).iter().zip(&chords).enumerate() {
        let want = first_crossing(&rust, *a, *b);
        let len = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt();
        match want {
            Some(s) => {
                assert_eq!(hit.status, SURFACE, "{a:?} → {b:?}: {hit:?}, Rust {s}");
                assert!(
                    (hit.s - s).abs() * len < 0.05,
                    "{a:?} → {b:?}: GPU {} against Rust {s}",
                    hit.s
                );
                checked += 1;
                from_inside += u32::from(n >= inside);
            }
            None => assert_eq!(hit.status, 0, "{a:?} → {b:?}: {hit:?}"),
        }
    }
    assert!(checked - from_inside > 30, "{checked} crossings");
    assert_eq!(from_inside, 24, "every chord from inside the fine grid");
}

// Value: protects=the walking camera's ground, the Rust terrain's height rule, is the GPU's to within f32 resolution in every grid, every band and on the plain beyond (decision R15: terrain_height uses the same blend); fails_when=either side changes the bilinear rule, the band's weight or the curvature; why_new=the walking camera stands on Terrain::height (T20); seam=env_probe; no_claim=none
#[test]
fn the_ground_the_walker_stands_on_is_the_ground_the_gpu_draws() {
    let rolling = |x: f64, y: f64| 9.0 * (x / 47.0).sin() * (y / 33.0).cos();
    let terrain = Terrain::new(
        vec![
            layer(41, 5.0, rolling),
            layer(41, 20.0, |x, y| rolling(x, y) + 0.02 * y),
        ],
        3.0,
    );
    let rust = terrain.clone();
    let Some(p) = probe(desert(terrain, None), [0.0, 0.0, 10.0]) else {
        return;
    };
    let points: Vec<[f64; 2]> = (0..400)
        .map(|k| {
            let a = f64::from(k) * 0.61;
            let r = f64::from(k) * 1.2;
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    let cases: Vec<[[f32; 4]; 2]> = points
        .iter()
        .map(|&[x, y]| [v4([x, y, 0.0]), [0.0; 4]])
        .collect();
    let gpu = p.run("probe_height", &cases);
    let worst = points
        .iter()
        .zip(&gpu)
        .map(|(&[x, y], out)| (f64::from(out[0][0]) - rust.height(x, y)).abs())
        .fold(0.0, f64::max);
    assert!(worst < 2e-3, "the GPU's ground differs by {worst} m");
}

// Value: protects=the Sport Model's silhouette: its rim at 8.04 m (and the edges' rounding), its waveguide's top at 4.88 m, nothing above it; and the hull wins over the ground behind it; fails_when=the profile's vertices, the dome or the post drift, the hull's frame or scale is applied the wrong way, or the sphere tracer steps past the rim; why_new=the hull is new (T20); seam=env_probe; no_claim=the shading
#[test]
fn the_hull_has_the_sport_models_rim_and_top() {
    let deep = Terrain::new(vec![layer(9, 50.0, |_, _| -100.0)], -100.0);
    let pose = HullPose {
        position: [0.0, 0.0, 0.0],
        tilt_deg: 0.0,
        scale: 1.0,
        corona: false,
    };
    let Some(p) = probe(desert(deep, Some(pose)), [-20.0, 0.0, 1.59]) else {
        return;
    };
    let chords = [
        // Through the axis at the rim's height, from the west.
        ([-20.0, 0.0, 1.59], [20.0, 0.0, 1.59]),
        // Straight down onto the waveguide.
        ([0.0, 0.0, 10.0], [0.0, 0.0, 0.0]),
        // Over the top.
        ([-20.0, 0.0, 5.2], [20.0, 0.0, 5.2]),
    ];
    let hits = p.hits(&chords);
    let rim = 20.0 - (8.04 + 0.03);
    assert_eq!(
        (hits[0].status, hits[0].code),
        (SURFACE, HULL),
        "{:?}",
        hits[0]
    );
    assert!(
        (hits[0].s * 40.0 - rim).abs() < 0.01,
        "rim at {} m",
        20.0 - hits[0].s * 40.0
    );
    assert!(
        hits[0].normal[0] < -0.9,
        "the rim faces the ray: {:?}",
        hits[0].normal
    );
    assert_eq!(hits[1].code, HULL);
    assert!(
        (10.0 - hits[1].s * 10.0 - 4.91).abs() < 0.01,
        "top at {} m",
        10.0 - hits[1].s * 10.0
    );
    assert_eq!(hits[2].status, 0, "{:?}", hits[2]);
}

// Value: protects=a plant stands where its cell's hash puts it, on the ground, and a ray through it meets its trunk; fails_when=the cell walk skips the cell, the candidate's foot is not put on the ground, the bounding cylinder is too narrow for the arms, or the trunk's material code drifts; why_new=plants are new (T20, D6 A); seam=env_probe's plant_candidate and env_hit; no_claim=how the plants look
#[test]
fn a_seeded_plant_stands_in_its_cell_and_rays_meet_it() {
    let flat = Terrain::new(vec![layer(129, 10.0, |_, _| 0.0)], 0.0);
    let Some(p) = probe(desert(flat, None), [0.0, 0.0, 1.0]) else {
        return;
    };
    // The first Joshua tree in the cells around the origin.
    let cells: Vec<[i32; 2]> = (-6..6).flat_map(|i| (-6..6).map(move |j| [i, j])).collect();
    let cases: Vec<[[f32; 4]; 2]> = cells
        .iter()
        .map(|&[i, j]| [[i as f32, j as f32, 1.0, 0.0], [0.0; 4]])
        .collect();
    let candidates = p.run("probe_plant", &cases);
    let [base, _] = candidates
        .iter()
        .find(|out| out[0][2] > -1.0)
        .copied()
        .expect("a tree within 84 m of the origin");
    let centre = [f64::from(base[0]), f64::from(base[1])];
    // From 30 m south-west of it, level at 1 m: through the trunk.
    let start = [centre[0] - 21.2, centre[1] - 21.2, 1.0];
    let end = [centre[0] + 21.2, centre[1] + 21.2, 1.0];
    let hit = &p.hits(&[(start, end)])[0];
    assert_eq!(
        (hit.status, hit.code, hit.material),
        (SURFACE, GROUND, 3),
        "{hit:?}"
    );
    let distance = hit.s * 60.0;
    assert!(
        (29.6..30.0).contains(&distance),
        "the trunk at {distance} m"
    );
}

// Value: protects=the ground's march marks every stretch of a chord a shrub can reach (March.low), on ground as steep as a cliff beside it, within the plants' reach (PLANT_REACH) of the ground below: a shrub on a cliff whose crown hangs over the ground below is met; fails_when=the shrub stretch is cut at a fixed height above a node's highest ground (the 4 m SHRUB_REACH of 5c8a377 drops these shrubs), shrub_rise is not uploaded, march_layer leaves a stretch out of low, or plants_hit starts or ends the shrub walk outside it; why_new=/code-review 2026-11-21 (no test covered the shrub stretch); seam=env_probe's plant_walk against env_hit; no_claim=how the shrubs look, the trees' PLANT_REACH
/// Chords over the foot of a 20:1 cliff, below the crowns of the shrubs
/// standing on its face, meet every shrub a walk of all their cells meets.
#[test]
fn shrubs_on_a_cliff_face_are_met_from_the_ground_below() {
    // Level at 0 m to x = 1, 10 m up from x = 1.5: cells 0.5 m wide.
    let cliff = Terrain::new(
        vec![layer(257, 0.5, |x, _| if x <= 1.0 { 0.0 } else { 10.0 })],
        0.0,
    );
    let rise = cliff.shrub_rise(0);
    assert!(rise > 20.0, "a slope of 20 within 1.22 m: {rise} m");
    let Some(p) = probe(desert(cliff, None), [0.0, 0.0, 1.0]) else {
        return;
    };
    // Along the cliff on its low side, 5 m long, from just above the ground
    // to above the shrubs on the cliff's top.
    let mut chords = Vec::new();
    for x in [0.6, 0.8, 0.95] {
        for k in 1..=44 {
            let z = 0.25 * f64::from(k);
            for y in (-40..40).step_by(5) {
                let y = f64::from(y);
                chords.push(([x, y, z], [x, y + 5.0, z]));
            }
        }
    }
    let cases: Vec<[[f32; 4]; 2]> = chords.iter().map(|(a, b)| [v4(*a), v4(*b)]).collect();
    let shrubs = p.run("probe_shrubs", &cases);
    let hits = p.hits(&chords);
    let mut above = 0;
    for ((chord, shrub), hit) in chords.iter().zip(&shrubs).zip(&hits) {
        let t = f64::from(shrub[0][0]);
        if t > 1.0 {
            continue;
        }
        // The ground below the chord is level at 0 m: a hit more than 4 m
        // over it is one the fixed reach dropped.
        if chord.0[2] > 4.0 {
            above += 1;
        }
        // A tree may stand in front of the shrub; nothing may be missed.
        assert!(
            hit.status == SURFACE && hit.s <= t + 1e-4,
            "the shrub at s = {t} on {chord:?} is missed: {hit:?}"
        );
    }
    assert!(
        above > 0,
        "no shrub crown hangs over the cliff's foot 4 m up"
    );
}

/// A step from `a` to `b` bent by `bend` = (x, 0, z): the point at `s` of
/// its interpolant, the chord plus 4s(1 − s) times the bend.
fn bent_point(a: [f64; 3], b: [f64; 3], bend: [f64; 2], s: f64) -> [f64; 3] {
    let bulge = 4.0 * s * (1.0 - s);
    [
        a[0] + s * (b[0] - a[0]) + bulge * bend[0],
        a[1] + s * (b[1] - a[1]),
        a[2] + s * (b[2] - a[2]) + bulge * bend[1],
    ]
}

impl Probe {
    /// `step_hit` on bent steps: the hit and how many sub-chords it tested.
    fn steps(&self, steps: &[([f64; 3], [f64; 3], [f64; 2])]) -> Vec<(Hit, u32)> {
        let cases: Vec<[[f32; 4]; 2]> = steps
            .iter()
            .map(|(a, b, bend)| {
                let (mut a4, mut b4) = (v4(*a), v4(*b));
                a4[3] = bend[0] as f32;
                b4[3] = bend[1] as f32;
                [a4, b4]
            })
            .collect();
        self.run("probe_step", &cases)
            .into_iter()
            .map(|[a, b]| {
                let hit = Hit {
                    s: f64::from(a[0]),
                    status: a[1] as u32,
                    code: a[2] as u32,
                    material: 0,
                    normal: [b[0], b[1], b[2]].map(f64::from),
                    work: b[3] as u32,
                };
                (hit, a[3] as u32)
            })
            .collect()
    }
}

// Value: protects=decision R10: a curved step (in a warp bubble) finds the hull's rim and a Joshua tree's trunk that its straight chord misses, on sub-chords that keep within env_sag() of its path, and a straight step is still tested as one chord; fails_when=chord_pieces' bound is dropped or too loose, step_hit tests the chord alone, or the hit's fraction is not mapped back from its sub-chord; why_new=curved steps are new (T21's render part); seam=env_probe's probe_step over the integrator's own functions; no_claim=the bound's tightness for real geodesics (the GPU bubble tests)
#[test]
fn curved_steps_find_the_rim_and_a_trunk_their_chords_miss() {
    let deep = Terrain::new(vec![layer(9, 50.0, |_, _| -100.0)], -100.0);
    let pose = HullPose {
        position: [0.0, 0.0, 0.0],
        tilt_deg: 0.0,
        scale: 1.0,
        corona: false,
    };
    let Some(p) = probe(desert(deep, Some(pose)), [8.3, -20.0, 1.59]) else {
        return;
    };
    // Along y past the rim (8.04 m and its 3 cm rounding) at 8.3 m, at the
    // rim's height: straight, the chord misses; bent 0.5 m towards the
    // axis, the path cuts the rim.
    let (a, b) = ([8.3, -20.0, 1.59], [8.3, 20.0, 1.59]);
    // Straight through the axis at the same height, the chord meets the hull.
    let (c, d) = ([0.0, -20.0, 1.59], [0.0, 20.0, 1.59]);
    let found = p.steps(&[(a, b, [0.0, 0.0]), (a, b, [-0.5, 0.0]), (c, d, [0.0, 0.0])]);
    // The straight chord past the rim touches no surface's bounds, so the
    // mask skips it: no chord is tested at all.
    let (straight, pieces) = &found[0];
    assert!(
        straight.status == 0 && *pieces == 0,
        "straight step: {straight:?}, pieces={pieces}"
    );
    // A straight step that can reach a surface is tested as one chord.
    let (through, pieces) = &found[2];
    assert!(
        through.status == SURFACE && through.code == HULL && *pieces == 1,
        "straight step through the hull: {through:?}, pieces={pieces}"
    );
    let (bent, pieces) = &found[1];
    assert_eq!((bent.status, bent.code), (SURFACE, HULL), "{bent:?}");
    // M = 8|B| = 4: ten sub-chords keep within 5 mm of the path.
    assert_eq!(*pieces, 10);
    let rim = 8.04 + 0.03;
    let at = bent_point(a, b, [-0.5, 0.0], bent.s);
    let rho = at[0].hypot(at[1]);
    assert!(
        (rho - rim).abs() < 0.01,
        "the path meets the rim at ρ = {rho}"
    );
    // Before the hit the path stays outside the rim but for the sub-chords'
    // 5 mm (it meets the rim at a grazing angle, so the hit may lie a
    // centimetre or two along the path from the first contact), by steps
    // of 1 mm along it.
    let deepest = (0..40_000)
        .map(|k| f64::from(k) / 40_000.0)
        .take_while(|&s| s < bent.s)
        .map(|s| {
            let q = bent_point(a, b, [-0.5, 0.0], s);
            rim - q[0].hypot(q[1])
        })
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        deepest < 0.006,
        "the path ran {deepest} m inside the rim first"
    );

    // A Joshua tree's trunk, at 1 m (below its fork): a chord level with it
    // 1 m to the side misses; bent back 1 m at the middle it goes through.
    let flat = Terrain::new(vec![layer(129, 10.0, |_, _| 0.0)], 0.0);
    let Some(p) = probe(desert(flat, None), [0.0, 0.0, 1.0]) else {
        return;
    };
    let cells: Vec<[i32; 2]> = (-6..6).flat_map(|i| (-6..6).map(move |j| [i, j])).collect();
    let cases: Vec<[[f32; 4]; 2]> = cells
        .iter()
        .map(|&[i, j]| [[i as f32, j as f32, 1.0, 0.0], [0.0; 4]])
        .collect();
    let [base, _] = p
        .run("probe_plant", &cases)
        .iter()
        .find(|out| out[0][2] > -1.0)
        .copied()
        .expect("a tree within 84 m of the origin");
    let centre = [f64::from(base[0]), f64::from(base[1])];
    // South to north, 1 m east of the trunk; the bend is along x.
    let a = [centre[0] + 1.0, centre[1] - 30.0, 1.0];
    let b = [centre[0] + 1.0, centre[1] + 30.0, 1.0];
    let found = p.steps(&[(a, b, [0.0, 0.0]), (a, b, [-1.0, 0.0])]);
    assert_eq!(found[0].0.status, 0, "{:?}", found[0].0);
    let (bent, pieces) = &found[1];
    assert_eq!((bent.status, bent.code), (SURFACE, GROUND), "{bent:?}");
    assert!(*pieces > 1);
    let at = bent_point(a, b, [-1.0, 0.0], bent.s);
    let off_axis = (at[0] - centre[0]).hypot(at[1] - centre[1]);
    assert!(off_axis < 0.25, "{off_axis} m from the trunk's axis");
}

// Value: protects=the sky is light by day and follows the sun (brighter towards it than away), is finite everywhere, and goes dark once the sun has set; fails_when=a coefficient, the phase functions or the sun's direction is wrong, or a sun below the horizon still lights it; why_new=the desert's sky is new (T20: Hillaire's tables); seam=env_probe's sky_radiance; no_claim=its colours against a reference
#[test]
fn the_sky_follows_the_sun() {
    let flat = || Terrain::new(vec![layer(9, 10.0, |_, _| 0.0)], 0.0);
    let Some(day) = probe(desert(flat(), None), [0.0, 0.0, 2.0]) else {
        return;
    };
    let sun = sun_direction(30.0, 200.0);
    let towards = [sun[0], sun[1], sun[2] + 0.15];
    let away = [-sun[0], -sun[1], sun[2] + 0.15];
    let cases = [[0.0, 0.0, 1.0], towards, away].map(|d| [v4(d), [0.0; 4]]);
    let sky = day.run("probe_sky", &cases);
    let lum = |o: &[[f32; 4]; 2]| 0.2126 * o[0][0] + 0.7152 * o[0][1] + 0.0722 * o[0][2];
    for out in &sky {
        assert!(
            out[0][..3].iter().all(|c| c.is_finite() && *c > 0.0),
            "{out:?}"
        );
    }
    assert!(
        sky[0][0][2] > sky[0][0][0],
        "the zenith is blue: {:?}",
        sky[0]
    );
    assert!(
        lum(&sky[1]) > 1.5 * lum(&sky[2]),
        "towards the sun {:?}, away {:?}",
        sky[1],
        sky[2]
    );

    let mut night = desert(flat(), None);
    night.sun = sun_direction(-12.0, 200.0);
    let renderer = day.renderer.clone();
    let dark = Probe::new(renderer, night, [0.0, 0.0, 2.0]).run("probe_sky", &cases[..1]);
    assert!(
        lum(&dark[0]) < 0.01 * lum(&sky[0]),
        "{:?} at night",
        dark[0]
    );
}

// Value: protects=a march that reaches its work cap reports how far the chord is clear, and marching on from there finds the same first crossing as one unbounded march (decision R13: the environment's work is bounded per dispatch and resumes on the next); fails_when=the cap's clear point lies past ground the march has not tested, a resumed march restarts in the wrong grid stretch, or the cap never fires; why_new=the work cap and its resume are new (T20); seam=env_probe, the resume done by hand as the integrator does it; no_claim=the integrator's own cut of the step
#[test]
fn a_capped_march_resumes_where_it_stopped() {
    // Spikes every metre on the sample row half a metre beside the chord's
    // line, the far corners of the cells it runs along, put a high corner
    // into every pyramid node on its way, so the march goes down to its
    // cells all along (the chord itself passes level along their near edge,
    // where the spikes do not reach); a wall from 80 m east stops it.
    let fine = layer(801, 0.5, |x, y| {
        let spike = (x - x.round()).abs() < 0.1 && (y + 0.5).abs() < 0.1;
        let wall = x > 80.0;
        -10.0 + if spike { 2.0 } else { 0.0 } + if wall { 5.0 } else { 0.0 }
    });
    let terrain = Terrain::new(vec![fine], -10.0);
    let rust = terrain.clone();
    let Some(p) = probe(desert(terrain, None), [-190.0, 0.0, -9.0]) else {
        return;
    };
    let (a, b) = ([-190.0, 0.0, -9.0], [190.0, 0.0, -9.0]);
    let want = first_crossing(&rust, a, b).expect("the wall");
    let mut start = a;
    let mut caps = 0;
    let hit = loop {
        let hit = p.hits(&[(start, b)]).remove(0);
        if hit.status != 2 {
            break hit;
        }
        caps += 1;
        assert!(hit.s > 0.0, "a capped march made progress");
        start = std::array::from_fn(|k| start[k] + hit.s * (b[k] - start[k]));
        assert!(caps < 100, "the march never ends");
    };
    assert!(
        caps > 0,
        "the cap fired: one march took {} iterations",
        hit.work
    );
    assert_eq!((hit.status, hit.code), (SURFACE, GROUND), "{hit:?}");
    let x = start[0] + hit.s * (b[0] - start[0]);
    let want_x = a[0] + want * (b[0] - a[0]);
    assert!(
        (x - want_x).abs() < 0.05,
        "the wall at {x} m, Rust {want_x} m, after {caps} caps"
    );
}

/// A warp bubble of R = 10 m whose slow clocks make it a converging lens.
fn lens(centre: [f64; 3], speed: f64, lapse: f64) -> metric::WarpBubble {
    metric::WarpBubble {
        centre,
        radius: 10.0,
        sigma: 1.0,
        speed,
        direction: [0.0, 0.0, -1.0],
        lapse,
        shape: metric::BubbleShape::Sphere,
    }
}

// Value: protects=decision D8 A and R12 (D23 A): where a bubble bends the shadow ray the shading, resumed across dispatches within each one's budget, aims it at the sun's primary image, a point lit through a lens stays lit (the straight aim leaves the lens well off the solar disk, the corrected one on it), a hull inside the lens on the way shadows it, and a null bubble gives the straight answer; fails_when=the secant (Broyden) correction diverges or stops early, the shading's state is lost between dispatches, the exit's miss is measured in the wrong plane, a blocked ray counts as lit, or the straight path is taken through a bubble; why_new=geodesic shadow rays are new (T22); seam=env_probe on the real WGSL; no_claim=the shading's brightness
#[test]
fn shadow_rays_find_the_sun_through_a_lens_and_stay_blocked_by_the_hull() {
    let deep = Terrain::new(vec![layer(9, 50.0, |_, _| -100.0)], -100.0);
    let mut lit = desert(deep, None);
    lit.sun = sun_direction(40.0, 90.0);
    let sun = lit.sun;
    // A point 30 m west of a lens with clocks at 0.7 whose centre lies 3 m
    // beside its line to the sun, so the ray passes through the lens off
    // its centre and bends by about 11°. (Farther out from the lens's axis
    // than the beam it focuses the sunlight into, a point has no primary
    // image of the sun at all and stands in the lens's shadow ring: with
    // clocks at 0.3 this one does.)
    let p = [-30.0, 0.0, 0.0];
    let along = 30.0 / (sun[0] * sun[0] + sun[1] * sun[1]).sqrt();
    let centre = [
        p[0] + along * sun[0],
        p[1] + along * sun[1] + 3.0,
        p[2] + along * sun[2],
    ];
    let Some(probe) = probe(lit.clone(), [-60.0, 0.0, 10.0]) else {
        return;
    };
    let probe = probe.with_bubbles(&[lens(centre, 0.0, 0.7)]);
    let cases = [[v4(p), [0.0; 4]]];
    let [sun_out, _] = probe.run("probe_sun", &cases)[0];
    assert_eq!(sun_out[2], 1.0, "the lens bends the shadow ray");
    // The straight aim leaves the lens off the solar disk...
    let [end, dir] = probe.run("probe_secondary", &[[v4(p), v4(sun)]])[0];
    assert!(
        end[0] == 0.0 || end[0] == 1.0,
        "left the lens or reached the sky: {end:?}"
    );
    let off = dir[0] as f64 * sun[0] + dir[1] as f64 * sun[1] + dir[2] as f64 * sun[2];
    assert!(
        off.acos() > 3.0 * 0.27f64.to_radians(),
        "bent by {}°",
        off.acos().to_degrees()
    );
    // ...yet the corrected aim reaches it: lit, after a shading resumed
    // over several dispatches of the default budget (one would not hold
    // its secondary rays).
    assert_eq!(sun_out[0], 1.0, "{sun_out:?}");
    assert!(
        sun_out[3] > 2.0 && sun_out[3] < 200.0,
        "{} dispatches",
        sun_out[3]
    );

    // The craft inside the lens, on the way: shadowed, as without the lens.
    let mut blocked = lit.clone();
    blocked.hull = Some(HullPose {
        position: [centre[0], centre[1] - 3.0, centre[2] - 2.44],
        tilt_deg: 0.0,
        scale: 1.0,
        corona: false,
    });
    let Some(probe) = self::probe(blocked, [-60.0, 0.0, 10.0]) else {
        return;
    };
    let probe = probe.with_bubbles(&[lens(centre, 0.0, 0.7)]);
    let [sun_out, _] = probe.run("probe_sun", &cases)[0];
    assert_eq!((sun_out[0], sun_out[1]), (0.0, 0.0), "{sun_out:?}");

    // A null bubble bends nothing: its geodesic shadow ray agrees with the
    // straight one, lit and blocked alike.
    let Some(probe) = self::probe(lit, [-60.0, 0.0, 10.0]) else {
        return;
    };
    let probe = probe.with_bubbles(&[lens(centre, 0.0, 1.0)]);
    let [sun_out, _] = probe.run("probe_sun", &cases)[0];
    assert_eq!(
        (sun_out[0], sun_out[1], sun_out[2]),
        (1.0, 1.0, 1.0),
        "{sun_out:?}"
    );
}

// Value: protects=plant_bake.wgsl bakes the exact same plant existence, base position, radius, height, and 4x4 block vertical/occupancy bounds as env_desert.wgsl's procedural plant_candidate across both Papoose (with its <-5 m playa exclusion and hangar door exclusion) and Arizona for both shrubs and trees; fails_when=any duplicated constant, hash, noise, height sampling, playa cutoff, door exclusion, or block-reduction index drifts between plant_bake.wgsl and env_desert.wgsl (causing plants to pop or vanish when crossing the 320x320 grid edge); why_new=plant_bake.wgsl is a new 253-line shader duplicating plant placement and no existing test compared baked texels/blocks against plant_candidate; seam=none; no_claim=plant SDF ray-marching geometry (a_seeded_plant_stands_in_its_cell_and_rays_meet_it)
#[test]
fn baked_plant_grid_matches_procedural_plants_across_sites_and_doors() {
    use super::DoorRow;

    // Three-band terrain around Papoose's DoorRow (floor -0.6 m, start at x ≈ 57 m):
    //   x < -20 m: -8.0 m (below -5 m playa exclusion)
    //   -20 m <= x < 55 m: -0.6 m (door yard: level > -5 m and rise = 0 < 0.2 m)
    //   x >= 55 m: 2.0 m (hillside behind the hangar doors)
    let sloped = Terrain::new(
        vec![layer(129, 10.0, |x, _| {
            if x < -20.0 {
                -8.0
            } else if x < 55.0 {
                -0.6
            } else {
                2.0
            }
        })],
        0.0,
    );
    let papoose = Desert {
        site: Site::Papoose,
        terrain: Arc::new(sloped),
        sun: sun_direction(35.0, 220.0),
        hull: None,
        seed: 7,
        doors: Some(DoorRow::papoose()),
        doors_open: false,
        altitude: 1000.0,
        samples: 1,
    };
    let arizona = Desert {
        site: Site::Arizona,
        doors: None,
        ..papoose.clone()
    };

    for (name, scene) in [("papoose", papoose), ("arizona", arizona)] {
        let Some(p) = probe(scene, [0.0, 0.0, 2.0]) else {
            return;
        };
        for (kind, tree, cell_m, ix_range, iy_range) in [
            ("shrub", 0.0_f32, 2.5_f32, -16..28_i32, -8..8_i32),
            ("tree", 1.0_f32, 14.0_f32, -8..8_i32, -8..8_i32),
        ] {
            let cases: Vec<[[f32; 4]; 2]> = ix_range
                .flat_map(|ix| {
                    iy_range
                        .clone()
                        .map(move |iy| [[ix as f32, iy as f32, tree, 0.0], [0.0; 4]])
                })
                .collect();
            let procedural = p.run("probe_procedural_plant", &cases);
            let baked = p.run("probe_baked_plant", &cases);
            let mut occupied = 0usize;
            let mut empty = 0usize;
            let mut playa_empty = 0usize;
            let mut yard_empty = 0usize;
            for ((case, proc_out), bake_out) in cases.iter().zip(&procedural).zip(&baked) {
                let proc_exists = proc_out[0][2] > -1e8;
                let bake_exists = bake_out[0][2] > -1e8;
                let blk_occ = bake_out[1][1] > 0.5;
                assert_eq!(
                    (bake_exists, blk_occ),
                    (proc_exists, proc_exists),
                    "{name}/{kind} cell ({}, {}): proc={proc_out:?} bake={bake_out:?}",
                    case[0][0],
                    case[0][1]
                );
                if proc_exists {
                    occupied += 1;
                    for c in 0..4 {
                        assert!(
                            (proc_out[0][c] - bake_out[0][c]).abs() < 1e-4,
                            "{name}/{kind} cell ({}, {}) field {c}: proc={} bake={}",
                            case[0][0],
                            case[0][1],
                            proc_out[0][c],
                            bake_out[0][c]
                        );
                    }
                    assert!(
                        (proc_out[1][0] - bake_out[1][0]).abs() < 1e-4,
                        "{name}/{kind} cell ({}, {}) height: proc={} bake={}",
                        case[0][0],
                        case[0][1],
                        proc_out[1][0],
                        bake_out[1][0]
                    );
                    let base_z = bake_out[0][2];
                    let top_z = base_z + bake_out[1][0];
                    let blk_max = bake_out[1][2];
                    let blk_min = bake_out[1][3];
                    assert!(
                        base_z >= blk_min - 1e-4 && top_z <= blk_max + 1e-4,
                        "{name}/{kind} cell ({}, {}): [{base_z}, {top_z}] outside block [{blk_min}, {blk_max}]",
                        case[0][0],
                        case[0][1]
                    );
                } else {
                    empty += 1;
                    let approx_x = (case[0][0] + 0.5) * cell_m;
                    if approx_x < -25.0 {
                        playa_empty += 1;
                    } else if approx_x > 0.0 && approx_x < 50.0 {
                        yard_empty += 1;
                    }
                }
            }
            assert!(
                occupied > 0 && empty > 0,
                "{name}/{kind}: expected both occupied ({occupied}) and empty ({empty}) cells"
            );
            if name == "papoose" {
                assert!(
                    playa_empty > 0 && yard_empty > 0,
                    "{name}/{kind}: expected playa ({playa_empty}) and door-yard ({yard_empty}) exclusions"
                );
            }
        }
    }
}
