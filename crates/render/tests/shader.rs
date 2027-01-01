//! The assembled shaders checked on the CPU (no GPU needed, so this runs in
//! CI): both modules parse and validate with naga, declare the entry points
//! the pipelines name, bind what the bind group layouts provide, and their
//! structs match the Rust mirrors byte for byte. The termination-class codes
//! match `geodesic::TerminationClass`, the diagnostics-texture contract.

use std::mem::{offset_of, size_of};

use geodesic::TerminationClass;
use metric::wgsl::METRIC_WGSL;
use naga::{Module, TypeInner};
use render::layout::{
    BatchParams, GpuRay, ProbeIn, ProbeOut, RenderParams, STATUS_CLASS_MASK, STATUS_REJECTED,
};
use render::post::{ExposureState, PostParams};
use render::shader;

fn validated(source: &str) -> Module {
    let module = naga::front::wgsl::parse_str(source).expect("module parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("module validates");
    module
}

fn integrator() -> Module {
    validated(&shader::integrator_source(
        METRIC_WGSL,
        &shader::stars_environment(),
    ))
}

fn voyage() -> Module {
    validated(&shader::integrator_source(
        METRIC_WGSL,
        &shader::voyage_environment(),
    ))
}

fn desert() -> Module {
    validated(&shader::integrator_source(
        METRIC_WGSL,
        &shader::desert_environment(),
    ))
}

fn lattice() -> Module {
    validated(&shader::integrator_source(
        METRIC_WGSL,
        &shader::lattice_environment(),
    ))
}

fn wormhole() -> Module {
    validated(&shader::integrator_source(
        metric::wgsl::wormhole_metric_wgsl(),
        &shader::wormhole_environment(),
    ))
}

/// The wormhole's integrator over the black bounce's metric.
fn black_bounce() -> Module {
    validated(&shader::integrator_source(
        metric::wgsl::black_bounce_metric_wgsl(),
        &shader::wormhole_environment(),
    ))
}

/// The wormhole's integrator with a black hole on the far side.
fn wormhole_to_hole() -> Module {
    validated(&shader::integrator_source(
        metric::wgsl::wormhole_to_hole_metric_wgsl(),
        &shader::wormhole_environment(),
    ))
}

fn probe() -> Module {
    validated(&shader::probe_source(METRIC_WGSL))
}

fn present() -> Module {
    validated(render::PRESENT_WGSL)
}

fn debug_layer() -> Module {
    validated(render::DEBUG_LAYER_WGSL)
}

fn post_voyage() -> Module {
    validated(shader::POST_VOYAGE_WGSL)
}

fn post_telescope() -> Module {
    validated(shader::POST_TELESCOPE_WGSL)
}

/// (member name, offset) of a struct and its size.
fn layout(module: &Module, name: &str) -> (Vec<(String, u32)>, u32) {
    let ty = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("struct {name} not found"))
        .1;
    match &ty.inner {
        TypeInner::Struct { members, span } => (
            members
                .iter()
                .map(|m| (m.name.clone().unwrap_or_default(), m.offset))
                .collect(),
            *span,
        ),
        other => panic!("{name} is not a struct: {other:?}"),
    }
}

#[track_caller]
fn assert_layout(module: &Module, name: &str, size: usize, expected: &[(&str, usize)]) {
    let (members, span) = layout(module, name);
    assert_eq!(span as usize, size, "{name} size");
    let got: Vec<(&str, usize)> = members
        .iter()
        .map(|(n, o)| (n.as_str(), *o as usize))
        .collect();
    assert_eq!(got, expected, "{name} members");
}

#[test]
fn ray_layout_matches_rust() {
    assert_layout(
        &integrator(),
        "Ray",
        size_of::<GpuRay>(),
        &[
            ("x", offset_of!(GpuRay, x)),
            ("k", offset_of!(GpuRay, k)),
            ("fx", offset_of!(GpuRay, fx)),
            ("fk", offset_of!(GpuRay, fk)),
            ("h", offset_of!(GpuRay, h)),
            ("ln_facold", offset_of!(GpuRay, ln_facold)),
            ("min_radius", offset_of!(GpuRay, min_radius)),
            ("max_drift", offset_of!(GpuRay, max_drift)),
            ("steps", offset_of!(GpuRay, steps)),
            ("rhs", offset_of!(GpuRay, rhs)),
            ("status", offset_of!(GpuRay, status)),
            ("revision", offset_of!(GpuRay, revision)),
            ("trapped", offset_of!(GpuRay, trapped)),
            ("energy", offset_of!(GpuRay, energy)),
            ("glow", offset_of!(GpuRay, glow)),
            ("glow_shift", offset_of!(GpuRay, glow_shift)),
        ],
    );
}

#[test]
fn render_and_batch_params_layouts_match_rust() {
    let m = integrator();
    assert_layout(
        &m,
        "RenderParams",
        size_of::<RenderParams>(),
        &[
            ("origin", offset_of!(RenderParams, origin)),
            ("u", offset_of!(RenderParams, u)),
            ("forward", offset_of!(RenderParams, forward)),
            ("right", offset_of!(RenderParams, right)),
            ("up", offset_of!(RenderParams, up)),
            ("width", offset_of!(RenderParams, width)),
            ("height", offset_of!(RenderParams, height)),
            ("max_steps", offset_of!(RenderParams, max_steps)),
            ("sky", offset_of!(RenderParams, sky)),
            ("tan_half_fov", offset_of!(RenderParams, tan_half_fov)),
            ("aspect", offset_of!(RenderParams, aspect)),
            ("rtol", offset_of!(RenderParams, rtol)),
            ("atol", offset_of!(RenderParams, atol)),
            ("null_tolerance", offset_of!(RenderParams, null_tolerance)),
            ("length_unit", offset_of!(RenderParams, length_unit)),
            ("voyage_flags", offset_of!(RenderParams, voyage_flags)),
            ("disk_look", offset_of!(RenderParams, disk_look)),
            ("voyage_pos", offset_of!(RenderParams, voyage_pos)),
            ("voyage_gal", offset_of!(RenderParams, voyage_gal)),
            ("disk", offset_of!(RenderParams, disk)),
            ("disk_hole", offset_of!(RenderParams, disk_hole)),
            ("lattice", offset_of!(RenderParams, lattice)),
            ("lattice_meta", offset_of!(RenderParams, lattice_meta)),
            ("lattice_wave", offset_of!(RenderParams, lattice_wave)),
            ("voyage_track", offset_of!(RenderParams, voyage_track)),
        ],
    );
    assert_layout(
        &m,
        "BatchParams",
        size_of::<BatchParams>(),
        &[
            ("offset", offset_of!(BatchParams, offset)),
            ("count", offset_of!(BatchParams, count)),
            ("rhs_budget", offset_of!(BatchParams, rhs_budget)),
            ("probe_count", offset_of!(BatchParams, probe_count)),
            ("base", offset_of!(BatchParams, base)),
            ("sample", offset_of!(BatchParams, sample)),
            ("max_rhs_budget", offset_of!(BatchParams, max_rhs_budget)),
            ("work_budget", offset_of!(BatchParams, work_budget)),
        ],
    );
}

#[test]
fn probe_layouts_match_rust() {
    let m = probe();
    assert_layout(
        &m,
        "ProbeIn",
        size_of::<ProbeIn>(),
        &[("x", offset_of!(ProbeIn, x)), ("k", offset_of!(ProbeIn, k))],
    );
    assert_layout(
        &m,
        "ProbeOut",
        size_of::<ProbeOut>(),
        &[
            ("g", offset_of!(ProbeOut, g)),
            ("g_inv", offset_of!(ProbeOut, g_inv)),
            ("accel", offset_of!(ProbeOut, accel)),
            ("flags", offset_of!(ProbeOut, flags)),
            ("step_cap", offset_of!(ProbeOut, step_cap)),
        ],
    );
}

fn entry_points(module: &Module) -> Vec<(String, [u32; 3])> {
    module
        .entry_points
        .iter()
        .map(|e| (e.name.clone(), e.workgroup_size))
        .collect()
}

#[test]
fn entry_points_are_the_ones_the_pipelines_name() {
    let wg = [shader::WORKGROUP_SIZE, 1, 1];
    let mut got = entry_points(&integrator());
    got.sort();
    let mut want: Vec<_> = [
        shader::ADVANCE,
        shader::ADVANCE_SHADE,
        shader::CANCEL,
        shader::GATHER_PROBES,
        shader::INIT_RAYS,
        shader::PREPARE_QUEUES,
        shader::RESOLVE_WAITS,
    ]
    .iter()
    .map(|n| (n.to_string(), wg))
    .collect();
    want.sort();
    assert_eq!(got, want);
    // The voyage's integrator differs from the stars' only in its sky.
    let mut voyage = entry_points(&voyage());
    voyage.sort();
    assert_eq!(voyage, want);
    // The lattice's integrator compiles cleanly with the same entry points.
    let mut lat = entry_points(&lattice());
    lat.sort();
    assert_eq!(lat, want);
    // So does the wormhole's, over its own variant of the metric module.
    let mut worm = entry_points(&wormhole());
    worm.sort();
    assert_eq!(worm, want);
    let mut worm = entry_points(&black_bounce());
    worm.sort();
    assert_eq!(worm, want);
    let mut worm = entry_points(&wormhole_to_hole());
    worm.sort();
    assert_eq!(worm, want);
    let mut desert = entry_points(&desert());
    desert.sort();
    let mut want: Vec<_> = [
        shader::ADVANCE,
        shader::ADVANCE_SHADE,
        shader::CANCEL,
        shader::GATHER_PROBES,
        shader::INIT_RAYS,
        shader::PREPARE_QUEUES,
        shader::RESOLVE_WAITS,
    ]
    .iter()
    .map(|n| (n.to_string(), wg))
    .collect();
    want.sort();
    assert_eq!(desert, want);
    assert_eq!(
        entry_points(&probe()),
        vec![(shader::PROBE_METRIC.to_string(), wg)]
    );
    let mut got_post = entry_points(&post_voyage());
    got_post.sort();
    let mut want_post = vec![
        (shader::ACCUM_SAMPLE.to_string(), [64, 1, 1]),
        (shader::BLOOM_DOWNSAMPLE.to_string(), [8, 8, 1]),
        (shader::BLOOM_PREFILTER.to_string(), [8, 8, 1]),
        (shader::BLOOM_UPSAMPLE.to_string(), [8, 8, 1]),
        (shader::DIFFRACTION_SPIKES.to_string(), [8, 8, 1]),
        (shader::EXPOSURE_REDUCE.to_string(), [16, 16, 1]),
        (shader::POST_COMPOSITE.to_string(), [8, 8, 1]),
    ];
    want_post.sort();
    assert_eq!(got_post, want_post);
}

// Value: protects=the telescope passes' uniforms and entry points as render::telescope builds them, and the radio gas's look code; fails_when=a field of TelescopeParams moves on one side only, a pass is renamed or resized (its dispatch then misses pixels), or DISK_RADIO differs from Disk::look_code; why_new=post_telescope.wgsl is new; seam=naga; no_claim=what the passes compute (tests/gpu_telescope.rs)
#[test]
fn post_telescope_layouts_and_entry_points_match_rust() {
    use render::telescope::TelescopeParams;
    let m = post_telescope();
    assert_layout(
        &m,
        "TelescopeParams",
        size_of::<TelescopeParams>(),
        &[
            ("width", offset_of!(TelescopeParams, width)),
            ("height", offset_of!(TelescopeParams, height)),
            ("radius", offset_of!(TelescopeParams, radius)),
            ("bar_thickness", offset_of!(TelescopeParams, bar_thickness)),
            ("sigma", offset_of!(TelescopeParams, sigma)),
            ("bar_length", offset_of!(TelescopeParams, bar_length)),
            ("bar_margin", offset_of!(TelescopeParams, bar_margin)),
            ("sample", offset_of!(TelescopeParams, sample)),
        ],
    );
    let mut got = entry_points(&m);
    got.sort();
    let mut want = vec![
        (shader::TELESCOPE_ACCUMULATE.to_string(), [8, 8, 1]),
        (shader::TELESCOPE_BLUR_X.to_string(), [8, 8, 1]),
        (shader::TELESCOPE_BLUR_Y.to_string(), [8, 8, 1]),
        (shader::TELESCOPE_ROW_PEAKS.to_string(), [64, 1, 1]),
        (shader::TELESCOPE_IMAGE_PEAK.to_string(), [1, 1, 1]),
        (shader::TELESCOPE_COLOURISE.to_string(), [8, 8, 1]),
    ];
    want.sort();
    assert_eq!(got, want);
    assert_eq!(
        bindings(&m),
        vec![
            ("params".to_string(), 0, 0),
            ("src".to_string(), 0, 1),
            ("peaks".to_string(), 0, 2),
            ("dst".to_string(), 0, 3),
            ("means".to_string(), 0, 4),
        ]
    );
    let radio = render::Disk {
        inner_radius: 6.0,
        outer_radius: 20.0,
        temperature: 4500.0,
        film_look: false,
        telescope: Some(render::Telescope {
            gravitational_radius_uas: 3.8,
            beam_fwhm_uas: 20.0,
            scale_bar_uas: None,
            samples: 1,
        }),
    };
    assert_eq!(u32_constant(&integrator(), "DISK_RADIO"), radio.look_code());
}

#[test]
fn post_voyage_layouts_match_rust() {
    let m = post_voyage();
    assert_layout(
        &m,
        "PostParams",
        size_of::<PostParams>(),
        &[
            ("offset", offset_of!(PostParams, offset)),
            ("count", offset_of!(PostParams, count)),
            ("sample", offset_of!(PostParams, sample)),
            ("flags", offset_of!(PostParams, flags)),
            ("dt_sec", offset_of!(PostParams, dt_sec)),
            ("bloom_weight", offset_of!(PostParams, bloom_weight)),
            ("spike_weight", offset_of!(PostParams, spike_weight)),
            ("vignette_str", offset_of!(PostParams, vignette_str)),
        ],
    );
    // The voyage's flag bits, in both modules that read them.
    use render::layout::{
        VOYAGE_ACTIVE, VOYAGE_AUTO_EXPOSURE, VOYAGE_BLOOM, VOYAGE_DOPPLER, VOYAGE_GALAXY,
        VOYAGE_HDR, VOYAGE_OUTSIDE, VOYAGE_STARFIELD, VOYAGE_VIGNETTE,
    };
    let env = voyage();
    for (name, flag) in [
        ("VOYAGE_ACTIVE", VOYAGE_ACTIVE),
        ("VOYAGE_DOPPLER", VOYAGE_DOPPLER),
        ("VOYAGE_GALAXY", VOYAGE_GALAXY),
        ("VOYAGE_STARFIELD", VOYAGE_STARFIELD),
        ("VOYAGE_HDR", VOYAGE_HDR),
        ("VOYAGE_BLOOM", VOYAGE_BLOOM),
        ("VOYAGE_AUTO_EXPOSURE", VOYAGE_AUTO_EXPOSURE),
        ("VOYAGE_VIGNETTE", VOYAGE_VIGNETTE),
        // Declared and read by the integrator itself.
        ("VOYAGE_OUTSIDE_BIT", VOYAGE_OUTSIDE),
    ] {
        assert_eq!(u32_constant(&env, name), flag, "env_voyage {name}");
    }
    for (name, flag) in [
        ("VOYAGE_HDR", VOYAGE_HDR),
        ("VOYAGE_BLOOM", VOYAGE_BLOOM),
        ("VOYAGE_AUTO_EXPOSURE", VOYAGE_AUTO_EXPOSURE),
        ("VOYAGE_VIGNETTE", VOYAGE_VIGNETTE),
    ] {
        assert_eq!(u32_constant(&m, name), flag, "post_voyage {name}");
    }
    assert_layout(
        &m,
        "ExposureState",
        size_of::<ExposureState>(),
        &[
            ("current_ev", offset_of!(ExposureState, current_ev)),
            ("target_ev", offset_of!(ExposureState, target_ev)),
            ("avg_lum", offset_of!(ExposureState, avg_lum)),
            ("initialized", offset_of!(ExposureState, initialized)),
        ],
    );
}

/// The (group, binding) of every resource the module declares, by name.
fn bindings(module: &Module) -> Vec<(String, u32, u32)> {
    let mut out: Vec<_> = module
        .global_variables
        .iter()
        .filter_map(|(_, v)| {
            let b = v.binding.as_ref()?;
            Some((v.name.clone().unwrap_or_default(), b.group, b.binding))
        })
        .collect();
    out.sort_by_key(|(_, g, b)| (*g, *b));
    out
}

/// The bind group layouts in `device.rs` provide exactly these bindings.
#[test]
fn bindings_match_the_bind_group_layouts() {
    let named = |list: &[(&str, u32, u32)]| -> Vec<(String, u32, u32)> {
        list.iter()
            .map(|(n, g, b)| (n.to_string(), *g, *b))
            .collect()
    };
    assert_eq!(
        bindings(&integrator()),
        named(&[
            ("rays", 0, 0),
            ("image", 0, 1),
            ("diagnostics", 0, 2),
            ("batch", 0, 3),
            ("finished", 0, 4),
            ("probe_pixels", 0, 5),
            ("probe_rays", 0, 6),
            ("density_map", 0, 7),
            ("queue", 0, 8),
            ("qstate", 0, 9),
            ("scene", 1, 0),
            ("render", 1, 1),
        ])
    );
    // The voyage binds the stars' layouts (Renderer::voyage_integrator).
    assert_eq!(bindings(&voyage()), bindings(&integrator()));
    // Its sky's code stays out of every other integrator.
    for still in [shader::stars_environment(), shader::desert_environment()] {
        assert!(!still.contains("fn voyage_sky"));
    }
    // The density map's own module writes the map, and reads nothing else.
    let fill = validated(&shader::density_map_source());
    assert_eq!(
        entry_points(&fill),
        vec![(
            shader::FILL_DENSITY_MAP.to_string(),
            [shader::WORKGROUP_SIZE, 1, 1]
        )]
    );
    assert!(bindings(&fill).contains(&("density_map_out".to_string(), 0, 8)));
    // The desert reads the density map (its night sky's stars), writes
    // none, and adds its own group.
    assert_eq!(
        bindings(&desert()),
        named(&[
            ("rays", 0, 0),
            ("image", 0, 1),
            ("diagnostics", 0, 2),
            ("batch", 0, 3),
            ("finished", 0, 4),
            ("probe_pixels", 0, 5),
            ("probe_rays", 0, 6),
            ("density_map", 0, 7),
            ("queue", 0, 8),
            ("qstate", 0, 9),
            ("scene", 1, 0),
            ("render", 1, 1),
            ("desert", 2, 0),
            ("terrain_heights", 2, 1),
            ("terrain_max", 2, 2),
            ("accumulated", 2, 3),
            ("atmo_transmittance", 2, 4),
            ("atmo_multi", 2, 5),
            ("sky_view", 2, 6),
            ("atmo_sampler", 2, 7),
            ("shades", 2, 8),
            ("plant_cells", 2, 9),
            ("plant_blocks", 2, 10),
        ])
    );
    assert_eq!(
        bindings(&probe()),
        named(&[("probe_in", 0, 0), ("probe_out", 0, 1), ("scene", 1, 0)])
    );
}

// Value: protects=each flag a ray keeps in its status has a bit of its own, and the lights' pattern the CPU folds the bubble's flight into is the shader's; fails_when=two branches both take the next free status bit (a hull's end then reads as a disk crossing), or TRACK_MARK changes on one side and the marker lights jump as the bubble flies; why_new=the accretion disk and the passing ship took the same two bits; seam=none; no_claim=what each bit means
#[test]
fn status_bits_are_distinct_and_the_track_pattern_matches() {
    let module = validated(&shader::integrator_source(
        METRIC_WGSL,
        &shader::passing_bubble_environment(),
    ));
    let mut taken = u32_constant(&module, "STATUS_CLASS_MASK");
    let mut flags = 0;
    for (_, constant) in module.constants.iter() {
        let Some(name) = constant.name.as_deref() else {
            continue;
        };
        if !name.starts_with("STATUS_") || name == "STATUS_CLASS_MASK" {
            continue;
        }
        let bit = u32_constant(&module, name);
        assert_eq!(bit.count_ones(), 1, "{name} is one bit");
        assert_eq!(taken & bit, 0, "{name} shares its bit");
        taken |= bit;
        flags += 1;
    }
    assert!(flags >= 13, "{flags} status flags found");
    assert_eq!(
        f64::from(f32_constant(&module, "TRACK_MARK")),
        render::TRACK_MARK
    );
}

fn u32_constant(module: &Module, name: &str) -> u32 {
    let (_, constant) = module
        .constants
        .iter()
        .find(|(_, c)| c.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("const {name} not found"));
    match module.global_expressions[constant.init] {
        naga::Expression::Literal(naga::Literal::U32(v)) => v,
        ref other => panic!("const {name} is not a u32 literal: {other:?}"),
    }
}

fn f32_constant(module: &Module, name: &str) -> f32 {
    let (_, constant) = module
        .constants
        .iter()
        .find(|(_, c)| c.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("const {name} not found"));
    match module.global_expressions[constant.init] {
        naga::Expression::Literal(naga::Literal::F32(v)) => v,
        ref other => panic!("const {name} is not an f32 literal: {other:?}"),
    }
}

/// The density map the renderer allocates is the size the shader reads and
/// fills.
#[test]
fn the_density_map_size_matches_rust() {
    assert_eq!(
        u32_constant(&integrator(), "DENSITY_MAP_SIZE"),
        render::DENSITY_MAP_SIZE
    );
}

// Value: protects=a scene's sky pattern paints the sky it names: the job's Sky::code and the shader's SKY_GRID and SKY_STARS agree, checked in CI without a GPU; fails_when=either side is renumbered and star scenes paint the grid (or the reverse), which only the local GPU lane would notice; why_new=testing and API-contract review, T14 second pass; seam=naga's constants; no_claim=what each sky looks like (the GPU tests)
/// The shader paints the sky the job's code names.
#[test]
fn sky_codes_match_the_shader() {
    let m = integrator();
    assert_eq!(
        u32_constant(&m, "SKY_GRID"),
        render::Sky::NumberedGrid.code()
    );
    assert_eq!(u32_constant(&m, "SKY_STARS"), render::Sky::Stars.code());
    assert_eq!(u32_constant(&m, "SKY_CAPTOR"), render::Sky::Captor.code());
    let picture = render::SkyImage::named("", render::SkyProjection::Panorama);
    assert_eq!(
        u32_constant(&m, "SKY_IMAGE"),
        render::Sky::Image(picture).code()
    );
}

/// A debug layer colours by the number it names, and leaves pixels without a
/// finished ray alone.
#[test]
fn debug_layer_codes_match_the_shader() {
    let m = validated(render::DEBUG_LAYER_WGSL);
    let code = |layer| {
        let at = render::DebugLayer::ALL.iter().position(|&l| l == layer);
        at.expect("a layer of ALL") as u32
    };
    for (name, layer) in [
        ("LAYER_STEPS", render::DebugLayer::Steps),
        ("LAYER_EVALUATIONS", render::DebugLayer::Evaluations),
    ] {
        assert_eq!(u32_constant(&m, name), code(layer), "{name}");
    }
    let active = TerminationClass::Active.code();
    assert_eq!(u32_constant(&m, "CLASS_ACTIVE"), active);
    assert_eq!(
        u32_constant(&m, "ENDINGS"),
        TerminationClass::ALL.len() as u32
    );
}

// Value: protects=a disk scene paints the look it names (film or shifted) and a scene without one paints none; fails_when=render::Disk::look_code and accretion_disk.wgsl's DISK_* drift apart, so the film look shows the shifts or a job without a disk shows one; why_new=the disk is new; seam=naga's constants; no_claim=what the disk looks like (the GPU tests)
#[test]
fn disk_codes_match_the_shader() {
    let m = integrator();
    let disk = |film_look| render::Disk {
        inner_radius: 6.0,
        outer_radius: 20.0,
        temperature: 4500.0,
        film_look,
        telescope: None,
    };
    assert_eq!(u32_constant(&m, "DISK_NONE"), 0);
    assert_eq!(u32_constant(&m, "DISK_SHIFTED"), disk(false).look_code());
    assert_eq!(u32_constant(&m, "DISK_FILM"), disk(true).look_code());
}

// Value: protects=a lattice scene moves its particles the way its flow_mode names (river, fall, edge): LatticeFlowMode::code and env_lattice.wgsl's LATTICE_MODE_* agree, checked in CI without a GPU; fails_when=either side is renumbered and a fall scene paints the river (or edge), which only the local GPU lane would notice; why_new=the lattice is new; seam=naga's constants; no_claim=what each mode looks like (the GPU tests)
#[test]
fn lattice_mode_codes_match_the_shader() {
    let m = lattice();
    for (mode, name) in [
        (render::LatticeFlowMode::River, "LATTICE_MODE_RIVER"),
        (render::LatticeFlowMode::Fall, "LATTICE_MODE_FALL"),
        (render::LatticeFlowMode::Edge, "LATTICE_MODE_EDGE"),
        (render::LatticeFlowMode::Wave, "LATTICE_MODE_WAVE"),
    ] {
        // The code travels as an f32 lane the shader rounds to u32.
        assert_eq!(mode.code(), u32_constant(&m, name) as f32, "{name}");
    }
}

// The wave's flags travel as an f32 bit set, and the shader stops a shrinking
// orbit where the CPU's end time says it does.
#[test]
fn the_wave_flags_and_last_orbit_match_the_shader() {
    let m = lattice();
    let flags = |reference, inspiral, color| {
        render::LatticeWave {
            source: metric::BinaryWave {
                total_mass: 1.0,
                separation: 10.0,
                inspiral,
            },
            magnification: 60.0,
            slab: 0.0,
            reference,
        }
        .flags(color)
    };
    for (got, name) in [
        (flags(true, false, false), "WAVE_FLAG_REFERENCE"),
        (flags(false, true, false), "WAVE_FLAG_INSPIRAL"),
        (flags(false, false, true), "WAVE_FLAG_COLOR"),
    ] {
        assert_eq!(got, u32_constant(&m, name) as f32, "{name}");
    }
    assert_eq!(
        f64::from(f32_constant(&m, "WAVE_LAST_SEPARATION")),
        metric::binary_wave::LAST_SEPARATION
    );
}

// Value: protects=the lattice's phase reduction on the CPU (Lattice::gpu_phase) uses the river period env_lattice.wgsl repeats with; fails_when=LATTICE_CYCLE_T changes on one side only, so a large river phase lands mid-cycle on another cube; why_new=gpu_phase is new; seam=naga's constants; no_claim=the edge period (job.rs tests)
#[test]
fn the_lattice_cycle_matches_the_shader() {
    assert_eq!(
        f64::from(f32_constant(&lattice(), "LATTICE_CYCLE_T")),
        render::LATTICE_CYCLE_T
    );
}

// Value: protects=the scene validator's thinnest warp-bubble wall rests on the GPU's own step floor: metric::flat_slice::GPU_STEP_FLOOR equals integrator.wgsl's STEP_FLOOR_ULPS · F32_EPSILON; fails_when=the shader's floor is raised without its mirror, so the validator lets through walls whose wall-shell steps end rays STEP_UNDERFLOW; why_new=the thinnest-wall rule is new (T21 review); seam=naga's constants; no_claim=that the floor is the right one (the GPU tests)
#[test]
fn the_step_floor_matches_the_thinnest_wall_rule() {
    let m = integrator();
    let floor =
        f64::from(f32_constant(&m, "STEP_FLOOR_ULPS")) * f64::from(f32_constant(&m, "F32_EPSILON"));
    assert_eq!(floor, metric::flat_slice::GPU_STEP_FLOOR);
}

/// The shader writes these codes into the diagnostics texture; renumbering
/// one side would misreport every ray.
#[test]
fn class_codes_match_the_termination_classes() {
    let m = integrator();
    let names = [
        (TerminationClass::Active, "CLASS_ACTIVE"),
        (TerminationClass::Sky, "CLASS_SKY"),
        (TerminationClass::Captured, "CLASS_CAPTURED"),
        (TerminationClass::Hull, "CLASS_HULL"),
        (TerminationClass::MaxSteps, "CLASS_MAX_STEPS"),
        (TerminationClass::StepUnderflow, "CLASS_STEP_UNDERFLOW"),
        (
            TerminationClass::NullDriftExceeded,
            "CLASS_NULL_DRIFT_EXCEEDED",
        ),
        (TerminationClass::OutOfDomain, "CLASS_OUT_OF_DOMAIN"),
        (TerminationClass::InvalidMetric, "CLASS_INVALID_METRIC"),
        (TerminationClass::Cancelled, "CLASS_CANCELLED"),
        (TerminationClass::Trapped, "CLASS_TRAPPED"),
        (TerminationClass::Ground, "CLASS_GROUND"),
        (TerminationClass::FarSky, "CLASS_FAR_SKY"),
        (TerminationClass::Disk, "CLASS_DISK"),
    ];
    assert_eq!(names.len(), TerminationClass::ALL.len());
    for (class, name) in names {
        assert_eq!(u32_constant(&m, name), class.code(), "{name}");
    }
    assert_eq!(u32_constant(&m, "STATUS_CLASS_MASK"), STATUS_CLASS_MASK);
    assert_eq!(u32_constant(&m, "STATUS_REJECTED"), STATUS_REJECTED);
    assert_eq!(u32_constant(&m, "TRIAL_COST"), render::TRIAL_COST);
    assert_eq!(u32_constant(&m, "STATUS_FAR_SIDE"), render::STATUS_FAR_SIDE);
    assert_eq!(u32_constant(&m, "STATUS_AT_HOLE"), render::STATUS_AT_HOLE);
    assert_eq!(u32_constant(&m, "STATUS_HIT_DISK"), render::STATUS_HIT_DISK);
    assert_eq!(u32_constant(&m, "STATUS_DISK_SKY"), render::STATUS_DISK_SKY);
}

/// The wormhole's shader paints the destination a scene names, and the gas
/// giant as large as the validator takes it for.
#[test]
fn wormhole_destinations_match_rust() {
    use render::Destination;
    let m = wormhole();
    for (destination, name) in [
        (Destination::Nebula, "DESTINATION_NEBULA"),
        (Destination::DeepSky, "DESTINATION_DEEP_SKY"),
        (Destination::GasGiant, "DESTINATION_GAS_GIANT"),
        (Destination::BlackHole, "DESTINATION_BLACK_HOLE"),
    ] {
        assert_eq!(u32_constant(&m, name), destination.code(), "{name}");
    }
    let radius = f64::from(f32_constant(&m, "GIANT_RADIUS"));
    assert_eq!(radius, metric::destination::GAS_GIANT_RADIUS);
}

/// The shader reads the falling lamp's way as `metric::beacon` samples it.
#[test]
fn the_beacons_constants_match_rust() {
    let m = black_bounce();
    assert_eq!(
        u32_constant(&m, "BEACON_SAMPLES") as usize,
        metric::beacon::SAMPLES
    );
    assert_eq!(
        f64::from(f32_constant(&m, "BEACON_FLASH_PERIOD")),
        metric::beacon::FLASH_PERIOD
    );
}

/// The debug layer compiles, has a colour for every class, and paints the
/// endings in the oracle's flag colours. The sky has no flag there; its
/// colour is one no other class has.
#[test]
fn the_debug_layer_paints_endings_in_the_oracle_palette() {
    let (_, bytes) = layout(&debug_layer(), "DebugLayer");
    assert_eq!(
        bytes as usize,
        16 + 16 * (render::debug_layer::RAMP.len() + TerminationClass::ALL.len()),
        "four numbers, the ramp's anchors and a colour a class"
    );
    let colour = render::debug_layer::ending_colour;
    assert_ne!(
        colour(TerminationClass::Sky),
        colour(TerminationClass::FarSky),
        "the two skies share a colour"
    );
    for class in TerminationClass::ALL {
        if class.is_sky() {
            continue;
        }
        assert_eq!(
            colour(class),
            oracle::sky::class_color(class)[..3],
            "{class:?}"
        );
        assert_ne!(colour(class), colour(TerminationClass::Sky), "{class:?}");
        assert_ne!(colour(class), colour(TerminationClass::FarSky), "{class:?}");
    }
}

// Value: protects=the shader's flag colours equal the oracle palette for every non-sky class, so both stills and the D17 colour comparison agree on failure rays; fails_when=a colour in integrator.wgsl class_color or oracle::sky::class_color changes on one side only; why_new=only CAPTURED and MAX_STEPS were compared, and only on a local GPU; seam=none; no_claim=sky colours (compared on the GPU)
#[test]
fn shader_flag_colours_match_the_oracle_palette() {
    let src = shader::INTEGRATOR_WGSL;
    let body = &src[src.find("fn class_color").expect("class_color")..];
    let classes = [
        (TerminationClass::Captured, "CLASS_CAPTURED"),
        (TerminationClass::Trapped, "CLASS_TRAPPED"),
        (TerminationClass::Hull, "CLASS_HULL"),
        (TerminationClass::MaxSteps, "CLASS_MAX_STEPS"),
        (TerminationClass::StepUnderflow, "CLASS_STEP_UNDERFLOW"),
        (
            TerminationClass::NullDriftExceeded,
            "CLASS_NULL_DRIFT_EXCEEDED",
        ),
        (TerminationClass::OutOfDomain, "CLASS_OUT_OF_DOMAIN"),
        (TerminationClass::InvalidMetric, "CLASS_INVALID_METRIC"),
        (TerminationClass::Ground, "CLASS_GROUND"),
        (TerminationClass::Disk, "CLASS_DISK"),
    ];
    for (class, name) in classes {
        let case = format!("case {name}: {{ return vec3f(");
        let at = body.find(&case).unwrap_or_else(|| panic!("{name}")) + case.len();
        let end = at + body[at..].find(')').expect("closing parenthesis");
        let rgb: Vec<u8> = body[at..end]
            .split(',')
            .map(|v| v.trim().parse::<f32>().expect("a number") as u8)
            .collect();
        assert_eq!(rgb, oracle::sky::class_color(class)[..3], "{name}");
    }
    // Everything else (ACTIVE, CANCELLED) takes the default colour.
    let default = body.find("default: { return vec3f(").expect("default arm");
    assert!(body[default..].starts_with("default: { return vec3f(0.0, 0.0, 96.0)"));
    assert_eq!(
        oracle::sky::class_color(TerminationClass::Cancelled),
        [0, 0, 96, 255]
    );
}

// Value: protects=the present pass's shader validates, has the two entry points Presenter names, and binds what its bind group layout provides (the image at 0, the sampler at 1); fails_when=an entry point or binding is renamed or moved; why_new=the present pass is new (task T8) and its pipeline is otherwise built only on a GPU; seam=none; no_claim=what it draws (the local GPU test)
#[test]
fn present_shader_matches_its_pipeline() {
    let module = present();
    let mut names: Vec<String> = module.entry_points.iter().map(|e| e.name.clone()).collect();
    names.sort();
    assert_eq!(names, [render::PRESENT_FRAGMENT, render::PRESENT_VERTEX]);
    assert_eq!(
        bindings(&module),
        [
            ("image".to_string(), 0, 0),
            ("image_sampler".to_string(), 0, 1)
        ]
    );
}

/// Every call in `source` that passes two pointer arguments into the same
/// variable (`&a` with `&a.b`, or `&a.b` with `&a.c`: WGSL's alias analysis
/// compares root variables, not members): (line, call).
fn aliased_pointer_calls(source: &str) -> Vec<(usize, String)> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    for (open, _) in source.match_indices('(') {
        // A call: an identifier right before the parenthesis, not a
        // function declaration.
        // (Past the whole character: comments hold non-ASCII ones, f′(r).)
        let name_start = source[..open]
            .char_indices()
            .rev()
            .find(|&(_, c)| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |(i, c)| i + c.len_utf8());
        if name_start == open || source[..name_start].trim_end().ends_with("fn") {
            continue;
        }
        let (mut depth, mut close) = (0, None);
        for (i, &b) in bytes.iter().enumerate().skip(open) {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { continue };
        let inner = &source[open + 1..close];
        let (mut args, mut start, mut depth) = (Vec::new(), 0, 0);
        for (i, c) in inner.char_indices() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    args.push(&inner[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        args.push(&inner[start..]);
        let pointers: Vec<String> = args
            .iter()
            .filter_map(|a| a.trim().strip_prefix('&'))
            .map(|a| a.replace(' ', ""))
            .collect();
        let root = |a: &str| a.split(['.', '[']).next().unwrap_or(a).to_owned();
        let overlaps = |a: &str, b: &str| root(a) == root(b);
        let aliased = pointers
            .iter()
            .enumerate()
            .any(|(i, a)| pointers[i + 1..].iter().any(|b| overlaps(a, b)));
        if aliased {
            let line = source[..open].lines().count();
            found.push((line, source[name_start..=close].to_owned()));
        }
    }
    found
}

// Value: protects=the shaders compile in browsers: WGSL forbids passing a function pointer arguments into one variable when one is written (Chrome's Tint rejected `accept_state(ray.x, &ray.k, &ray, true)`, and then `&ray.k, &ray.max_drift`, when the live canvas first ran; naga accepts both, so no native test saw it); fails_when=a call passes two `&` arguments with the same root variable; why_new=found by the site's WebGPU Playwright test (task T8); seam=a textual scan of the assembled sources; no_claim=aliasing through pointer variables (the shaders pass `&` expressions directly)
#[test]
fn no_call_passes_aliased_pointers() {
    for (name, source) in [
        (
            "integrator",
            shader::integrator_source(METRIC_WGSL, &shader::stars_environment()),
        ),
        (
            "integrator (voyage)",
            shader::integrator_source(METRIC_WGSL, &shader::voyage_environment()),
        ),
        (
            "integrator (passing bubble)",
            shader::integrator_source(METRIC_WGSL, &shader::passing_bubble_environment()),
        ),
        (
            "integrator (desert)",
            shader::integrator_source(METRIC_WGSL, &shader::desert_environment()),
        ),
        (
            "integrator (wormhole)",
            shader::integrator_source(
                metric::wgsl::wormhole_metric_wgsl(),
                &shader::wormhole_environment(),
            ),
        ),
        (
            "integrator (black bounce)",
            shader::integrator_source(
                metric::wgsl::black_bounce_metric_wgsl(),
                &shader::wormhole_environment(),
            ),
        ),
        (
            "integrator (wormhole to a black hole)",
            shader::integrator_source(
                metric::wgsl::wormhole_to_hole_metric_wgsl(),
                &shader::wormhole_environment(),
            ),
        ),
        ("atmosphere tables", shader::atmosphere_luts_source()),
        ("post_telescope", shader::POST_TELESCOPE_WGSL.to_owned()),
        ("probe", shader::probe_source(METRIC_WGSL)),
        ("present", render::PRESENT_WGSL.to_owned()),
        ("debug layer", render::DEBUG_LAYER_WGSL.to_owned()),
    ] {
        let found = aliased_pointer_calls(&source);
        assert!(
            found.is_empty(),
            "{name}: aliased pointer arguments {found:?}"
        );
    }
    // The scan itself.
    let bad = "fn f(a: ptr<function, R>, b: ptr<function, f32>) {}\nfn g() { f(&r, &r.k); f(&r.k, &r.m); f(&v[1], &v); f(&y.k, &r.m); }";
    let found: Vec<String> = aliased_pointer_calls(bad)
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    assert_eq!(found, ["f(&r, &r.k)", "f(&r.k, &r.m)", "f(&v[1], &v)"]);
}

/// The resumable shading's state is as long as the buffer the dispatch
/// allots a ray slot (render::environment::SHADE_BYTES), and keeps its
/// integers in u32 members: a small integer stored as an f32's bits is a
/// denormal, which a backend may flush to zero.
#[test]
fn shade_state_is_its_allotted_size() {
    let (members, span) = layout(&desert(), "Shade");
    assert_eq!(u64::from(span), render::environment::SHADE_BYTES);
    assert_eq!(members.len(), 13);
    let src = include_str!("../shaders/env_desert.wgsl");
    assert!(
        !src.contains("bitcast<f32>"),
        "env_desert.wgsl stores an integer's bits in an f32"
    );
}

// Value: protects=the desert's per-revision parameters reach the shader field by field (terrain layers, sun and sky light, the hull's frame, the door row, flags, exposure); fails_when=a field is added, moved or resized on one side only, which would scramble the terrain's geometry or the lighting with no error; why_new=the desert environment is new (T20); seam=naga's layout of the assembled desert module; no_claim=the values Desert::params computes
#[test]
fn desert_params_layout_matches_rust() {
    use render::layout::{DesertParams, TerrainLayer};
    let m = desert();
    assert_layout(
        &m,
        "TerrainLayer",
        size_of::<TerrainLayer>(),
        &[
            ("west", offset_of!(TerrainLayer, west)),
            ("north", offset_of!(TerrainLayer, north)),
            ("cell", offset_of!(TerrainLayer, cell)),
            ("band", offset_of!(TerrainLayer, band)),
            ("columns", offset_of!(TerrainLayer, columns)),
            ("rows", offset_of!(TerrainLayer, rows)),
            ("levels", offset_of!(TerrainLayer, levels)),
            ("shrub_rise", offset_of!(TerrainLayer, shrub_rise)),
        ],
    );
    assert_layout(
        &m,
        "DesertParams",
        size_of::<DesertParams>(),
        &[
            ("layers", offset_of!(DesertParams, layers)),
            ("sun", offset_of!(DesertParams, sun)),
            ("sun_light", offset_of!(DesertParams, sun_light)),
            ("sky_light", offset_of!(DesertParams, sky_light)),
            ("hull_origin", offset_of!(DesertParams, hull_origin)),
            ("hull_x", offset_of!(DesertParams, hull_x)),
            ("hull_y", offset_of!(DesertParams, hull_y)),
            ("hull_z", offset_of!(DesertParams, hull_z)),
            ("door_start", offset_of!(DesertParams, door_start)),
            ("door_axes", offset_of!(DesertParams, door_axes)),
            ("door_size", offset_of!(DesertParams, door_size)),
            ("layer_count", offset_of!(DesertParams, layer_count)),
            ("site", offset_of!(DesertParams, site)),
            ("seed", offset_of!(DesertParams, seed)),
            ("flags", offset_of!(DesertParams, flags)),
            ("base", offset_of!(DesertParams, base)),
            ("top", offset_of!(DesertParams, top)),
            ("altitude", offset_of!(DesertParams, altitude)),
            ("exposure", offset_of!(DesertParams, exposure)),
            ("plant_origin", offset_of!(DesertParams, plant_origin)),
        ],
    );
    assert_eq!(
        u32_constant(&m, "SITE_PAPOOSE"),
        render::environment::Site::Papoose.code()
    );
    assert_eq!(
        u32_constant(&m, "SITE_ARIZONA"),
        render::environment::Site::Arizona.code()
    );
    assert_eq!(
        u32_constant(&m, "MAX_LAYERS") as usize,
        render::environment::MAX_LAYERS
    );
    assert_eq!(
        f64::from(f32_constant(&m, "PLANET_RADIUS")),
        render::environment::PLANET_RADIUS
    );
    // The widest shrub plant_candidate makes is the one the terrain's
    // shrub_rise is measured with.
    let tallest = f32_constant(&m, "SHRUB_BASE_HEIGHT") + f32_constant(&m, "SHRUB_HEIGHT_RANGE");
    let widest = f64::from(tallest * (1.0 + f32_constant(&m, "SHRUB_SPREAD")));
    assert!(
        (widest - render::environment::SHRUB_MAX_RADIUS).abs() < 1e-6,
        "{widest} m against {}",
        render::environment::SHRUB_MAX_RADIUS
    );
    for (name, flag) in [
        ("DESERT_HULL", render::environment::FLAG_HULL),
        ("DESERT_DOORS_OPEN", render::environment::FLAG_DOORS_OPEN),
        ("DESERT_DOORS", render::environment::FLAG_DOORS),
    ] {
        assert_eq!(u32_constant(&m, name), flag, "{name}");
    }
    // The door row's bays: the shader draws them from its own copies.
    use render::environment::doors::{BAY, BAYS, BIG_BAY, PIER};
    for (name, value) in [
        ("DOOR_BIG_BAY", BIG_BAY),
        ("DOOR_BAY", BAY),
        ("DOOR_PIER", PIER),
        ("DOOR_BAYS", f64::from(BAYS)),
    ] {
        assert_eq!(f64::from(f32_constant(&m, name)), value, "{name}");
    }
}

// Value: protects=the sky's table passes validate, have the entry points the renderer names, bind what their layout provides, and their table sizes and sky-view parameters match the Rust side; fails_when=an entry point, binding, size or field is renamed or moved on one side only; why_new=Hillaire's tables are new (T20, D7 A); seam=naga; no_claim=the tables' values (env_probe's sky test)
#[test]
fn the_sky_table_passes_match_their_pipelines() {
    use render::environment::atmosphere::{
        MULTI_SCATTERING_SIZE, SKY_VIEW_SIZE, TRANSMITTANCE_SIZE,
    };
    let m = validated(&shader::atmosphere_luts_source());
    assert_eq!(
        f64::from(f32_constant(&m, "ATMO_BOTTOM")),
        render::environment::atmosphere::ATMO_BOTTOM_KM
    );
    let wg = [8, 8, 1];
    let mut got = entry_points(&m);
    got.sort();
    let mut want: Vec<_> = [
        shader::MULTI_SCATTERING_LUT,
        shader::SKY_VIEW_LUT,
        shader::TRANSMITTANCE_LUT,
    ]
    .iter()
    .map(|n| (n.to_string(), wg))
    .collect();
    want.sort();
    assert_eq!(got, want);
    let named = |list: &[(&str, u32, u32)]| -> Vec<(String, u32, u32)> {
        list.iter()
            .map(|(n, g, b)| (n.to_string(), *g, *b))
            .collect()
    };
    assert_eq!(
        bindings(&m),
        named(&[
            ("lut_out", 0, 0),
            ("atmo_transmittance", 0, 1),
            ("atmo_multi", 0, 2),
            ("atmo_sampler", 0, 3),
            ("view_params", 0, 4),
        ])
    );
    assert_eq!(
        u32_constant(&m, "MULTI_SCATTERING_SIZE"),
        MULTI_SCATTERING_SIZE
    );
    let vec2 = |name: &str| -> [u32; 2] {
        let (_, constant) = m
            .constants
            .iter()
            .find(|(_, c)| c.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("const {name} not found"));
        let naga::Expression::Compose { ref components, .. } = m.global_expressions[constant.init]
        else {
            panic!("{name} is not a vector");
        };
        components
            .iter()
            .map(|c| match m.global_expressions[*c] {
                naga::Expression::Literal(naga::Literal::U32(v)) => v,
                ref other => panic!("{name}: {other:?}"),
            })
            .collect::<Vec<_>>()
            .try_into()
            .expect("two components")
    };
    assert_eq!(vec2("TRANSMITTANCE_SIZE"), TRANSMITTANCE_SIZE);
    assert_eq!(vec2("SKY_VIEW_SIZE"), SKY_VIEW_SIZE);
}

// Value: protects=prewarm_modules names every entry point and exact bind-group layout label for each prewarmed module (so browser createComputePipelineAsync hits Dawn's cache instead of falling back to 'auto'), and plant_bake.wgsl's DesertParams layout, bindings and 4x4x1 workgroup size match Rust's PlantBaker; fails_when=an entry point is dropped from INTEGRATOR_ENTRIES or prewarm_modules, a layout label drifts from Pipelines::new/desert_layout or the shader's @group indices, or plant_bake.wgsl's DesertParams copy/bindings/workgroup size drifts from PlantBaker; why_new=the existing test parsed WGSL and checked entry point names only without verifying layout labels, bind-group counts, or plant_bake.wgsl's layout and bindings; seam=none; no_claim=Dawn's browser cache hit rate (verified locally in Chrome)
#[test]
fn prewarm_modules_parse_and_name_every_entry_point() {
    use render::environment::{Desert, Layer, Site, Terrain, sun_direction};
    use render::layout::{DesertParams, TerrainLayer};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    // Verify plant_bake.wgsl's struct layouts, bindings and 4×4×1 workgroup size match PlantBaker.
    let bake = validated(&shader::plant_bake_source());
    assert_eq!(
        entry_points(&bake),
        vec![(shader::BAKE_PLANTS.to_string(), [4, 4, 1])]
    );
    assert_eq!(
        bindings(&bake),
        vec![
            ("desert".into(), 0, 0),
            ("terrain_heights".into(), 0, 1),
            ("plant_cells_out".into(), 0, 2),
            ("plant_blocks_out".into(), 0, 3),
        ]
    );
    assert_layout(
        &bake,
        "TerrainLayer",
        size_of::<TerrainLayer>(),
        &[
            ("west", offset_of!(TerrainLayer, west)),
            ("north", offset_of!(TerrainLayer, north)),
            ("cell", offset_of!(TerrainLayer, cell)),
            ("band", offset_of!(TerrainLayer, band)),
            ("columns", offset_of!(TerrainLayer, columns)),
            ("rows", offset_of!(TerrainLayer, rows)),
            ("levels", offset_of!(TerrainLayer, levels)),
            ("shrub_rise", offset_of!(TerrainLayer, shrub_rise)),
        ],
    );
    assert_layout(
        &bake,
        "DesertParams",
        size_of::<DesertParams>(),
        &[
            ("layers", offset_of!(DesertParams, layers)),
            ("sun", offset_of!(DesertParams, sun)),
            ("sun_light", offset_of!(DesertParams, sun_light)),
            ("sky_light", offset_of!(DesertParams, sky_light)),
            ("hull_origin", offset_of!(DesertParams, hull_origin)),
            ("hull_x", offset_of!(DesertParams, hull_x)),
            ("hull_y", offset_of!(DesertParams, hull_y)),
            ("hull_z", offset_of!(DesertParams, hull_z)),
            ("door_start", offset_of!(DesertParams, door_start)),
            ("door_axes", offset_of!(DesertParams, door_axes)),
            ("door_size", offset_of!(DesertParams, door_size)),
            ("layer_count", offset_of!(DesertParams, layer_count)),
            ("site", offset_of!(DesertParams, site)),
            ("seed", offset_of!(DesertParams, seed)),
            ("flags", offset_of!(DesertParams, flags)),
            ("base", offset_of!(DesertParams, base)),
            ("top", offset_of!(DesertParams, top)),
            ("altitude", offset_of!(DesertParams, altitude)),
            ("exposure", offset_of!(DesertParams, exposure)),
            ("plant_origin", offset_of!(DesertParams, plant_origin)),
        ],
    );

    let base = render::GpuJob {
        metric: metric::Analytic::Minkowski,
        camera: render::CameraRays {
            position: [0.0, 0.0, -10.0, 2.0],
            u: [1.0, 0.0, 0.0, 0.0],
            forward: [0.0, 0.0, 1.0, 0.0],
            right: [0.0, 1.0, 0.0, 0.0],
            up: [0.0, 0.0, 0.0, 1.0],
            width: 16,
            height: 9,
            tan_half_fov: 0.5,
            aspect: 16.0 / 9.0,
        },
        r_sky: 100.0,
        capture_delta: 0.01,
        length_unit: 1.0,
        settings: Default::default(),
        sky: render::Sky::Stars,
        desert: None,
        voyage: None,
        disk: None,
        lattice: None,
        destination: Default::default(),
        beacon: None,
        revision: [0; 32],
    };
    let layer = Layer {
        west: -40.0,
        north: 40.0,
        cell: 10.0,
        columns: 9,
        rows: 9,
        heights: vec![0.0; 81],
    };
    let desert_job = render::GpuJob {
        desert: Some(Desert {
            site: Site::Papoose,
            terrain: Arc::new(Terrain::new(vec![layer], 0.0)),
            sun: sun_direction(30.0, 200.0),
            hull: None,
            seed: 0,
            doors: None,
            doors_open: false,
            altitude: 1000.0,
            samples: 1,
        }),
        ..base.clone()
    };
    let wormhole_job = render::GpuJob {
        metric: metric::Analytic::Wormhole(metric::Wormhole {
            throat_radius: 1.0,
            shape: metric::WormholeShape::Ellis,
            side: metric::WormholeSide::Near,
        }),
        ..base.clone()
    };
    // The live view compiles the other wormhole integrator ahead.
    let hole_job = shader::companion_job(&wormhole_job).expect("a companion");
    assert!(hole_job.leads_to_hole() && !wormhole_job.leads_to_hole());
    let back = shader::companion_job(&hole_job).expect("a companion");
    assert_eq!(shader::prewarm_modules(&back).0, "wormhole");
    assert!(shader::companion_job(&base).is_none());
    // Nothing else can wait beyond a black bounce.
    let bounce_job = render::GpuJob {
        metric: metric::Analytic::Wormhole(metric::Wormhole {
            throat_radius: 1.0,
            shape: metric::WormholeShape::BlackBounce {
                mass: 1.0,
                orientation: metric::KerrSchildOrientation::Outgoing,
            },
            side: metric::WormholeSide::Near,
        }),
        ..base.clone()
    };
    assert!(shader::companion_job(&bounce_job).is_none());
    use shader::{DENSITY_MAP_LAYOUT, DESERT_LAYOUT, FRAME_LAYOUT, REVISION_LAYOUT};
    let known_layouts = [
        FRAME_LAYOUT,
        REVISION_LAYOUT,
        DESERT_LAYOUT,
        DENSITY_MAP_LAYOUT,
    ];
    for (expected_key, expected_integrator_layouts, job) in [
        ("stars", &[FRAME_LAYOUT, REVISION_LAYOUT][..], &base),
        (
            "wormhole",
            &[FRAME_LAYOUT, REVISION_LAYOUT][..],
            &wormhole_job,
        ),
        (
            "black-bounce",
            &[FRAME_LAYOUT, REVISION_LAYOUT][..],
            &bounce_job,
        ),
        (
            "wormhole-to-hole",
            &[FRAME_LAYOUT, REVISION_LAYOUT][..],
            &hole_job,
        ),
        (
            "desert",
            &[FRAME_LAYOUT, REVISION_LAYOUT, DESERT_LAYOUT][..],
            &desert_job,
        ),
    ] {
        let (key, modules) = shader::prewarm_modules(job);
        assert_eq!(key, expected_key);
        assert!(!modules.is_empty());
        // The first module is always the integrator with all INTEGRATOR_ENTRIES and exact bind-group layouts.
        assert_eq!(modules[0].layouts, expected_integrator_layouts);
        assert_eq!(modules[0].entries, &shader::INTEGRATOR_ENTRIES);
        for spec in modules {
            let parsed = validated(&spec.source);
            let names: Vec<&str> = parsed
                .entry_points
                .iter()
                .map(|ep| ep.name.as_str())
                .collect();
            for &entry in spec.entries {
                assert!(
                    names.contains(&entry),
                    "{key}: missing entry point {entry} in {names:?}"
                );
            }
            // An empty list would prewarm with the 'auto' layout, a different
            // Dawn cache entry than the pipeline wgpu builds: compiled twice.
            assert!(
                !spec.layouts.is_empty(),
                "{key}: module with entries {:?} prewarms with the 'auto' layout",
                spec.entries
            );
            let groups: BTreeSet<u32> = bindings(&parsed).into_iter().map(|(_, g, _)| g).collect();
            let expected_groups: BTreeSet<u32> = (0..spec.layouts.len() as u32).collect();
            assert_eq!(
                groups, expected_groups,
                "{key}: explicit layout labels {:?} must cover shader groups {groups:?}",
                spec.layouts
            );
            for &label in spec.layouts {
                assert!(
                    known_layouts.contains(&label),
                    "{key}: unknown bind-group layout label {label:?}"
                );
            }
        }
    }
}

/// The picture pass (`render::sky_image`) validates, has the entry point
/// the renderer names, binds what its layout provides, and reads the
/// parameters as Rust writes them; and both of its sides read the same mark
/// for a texel that holds a direction.
#[test]
fn the_picture_pass_matches_its_pipeline() {
    use render::sky_image::SkyImageParams;
    let m = validated(&shader::sky_image_source());
    assert_eq!(
        entry_points(&m),
        [(shader::RESOLVE_SKY_IMAGE.to_owned(), [8, 8, 1])]
    );
    let bound: Vec<_> = bindings(&m);
    let bound: Vec<_> = bound.iter().map(|(n, g, b)| (n.as_str(), *g, *b)).collect();
    assert_eq!(
        bound,
        [
            ("pending", 0, 0),
            ("resolved", 0, 1),
            ("picture", 0, 2),
            ("picture_sampler", 0, 3),
            ("params", 0, 4),
        ]
    );
    assert_layout(
        &m,
        "SkyImageParams",
        size_of::<SkyImageParams>(),
        &[
            ("row", offset_of!(SkyImageParams, row)),
            ("rows", offset_of!(SkyImageParams, rows)),
            ("width", offset_of!(SkyImageParams, width)),
            ("height", offset_of!(SkyImageParams, height)),
            ("uv_scale", offset_of!(SkyImageParams, uv_scale)),
            ("uv_offset", offset_of!(SkyImageParams, uv_offset)),
        ],
    );
    // No finished colour (alpha 1), untraced texel (0) or voyage mark
    // (0.25, 0.5) may read as a direction, and the mark must be exact in
    // the 16-bit float it is stored in.
    let mark = f32_constant(&m, "SKY_IMAGE_PENDING");
    assert!(![0.0, 0.25, 0.5, 1.0].contains(&mark));
    assert_eq!((mark * 1024.0).fract(), 0.0);
}
