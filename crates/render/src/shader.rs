//! Shader assembly (decision D8): each pipeline's module is a metric module
//! followed by the integrator or probe module, concatenated at pipeline
//! creation. The integrator's module has a third piece between the two, an
//! environment module (`docs/designs/s4-demo.md`, decision D11 B):
//!
//! ```text
//!  integrator pipeline = metric module ⊕ environment module ⊕ integrator.wgsl
//!  probe pipeline      = metric module ⊕ probe.wgsl
//! ```
//!
//! The pieces meet only at fixed interfaces: the metric's provider interface
//! (`metric_at`, `geodesic_accel`, `metric_valid`, `metric_in_domain`,
//! `metric_inside_horizon`, the step cap and the trap rule's
//! `metric_step_cap`, `metric_trap_budget`, `metric_in_trap_region` and
//! `metric_trapped_at_horizon`, `@group(1) @binding(0) scene`, declared in
//! `metric.wgsl`), so the milestone-2 compiler swaps the metric piece alone,
//! and the environment interface (`env_sky`, `env_wormhole_sky`, `env_hit`, `env_shade`,
//! `env_max_step`, `env_sag`, `env_pixel`, `env_resolve`, `env_glow`,
//! `env_add_glow`, `env_shade_begin`, `env_shade_continue`, declared in
//! each environment module), so a scene's surroundings change without touching
//! the integrator.

/// The f32 integrator: entry points [`INIT_RAYS`], [`ADVANCE`], [`CANCEL`]
/// and [`GATHER_PROBES`].
pub const INTEGRATOR_WGSL: &str = include_str!("../shaders/integrator.wgsl");

/// The star-sky piece: the numbered grid and the star sky as functions of a
/// ray's exit direction, reading the Milky Way's density map. Both
/// environment modules read it.
pub const SKY_STARS_WGSL: &str = include_str!("../shaders/sky_stars.wgsl");

/// The "stars" environment: the numbered grid and the star sky, for scenes
/// without ground; it reads the star-sky piece, so it is used as
/// [`stars_environment`].
pub const ENV_STARS_WGSL: &str = include_str!("../shaders/env_stars.wgsl");

/// The accretion disk, shared by the environments whose black holes have one.
pub const ACCRETION_DISK_WGSL: &str = include_str!("../shaders/accretion_disk.wgsl");

/// The "desert" environment of Showcase Demo 6: ground, hull, sun and sky,
/// with its own bind group, `@group(2)` ([`crate::environment`]); it reads
/// the atmosphere module's functions, so it is used as
/// [`desert_environment`].
pub const ENV_DESERT_WGSL: &str = include_str!("../shaders/env_desert.wgsl");

/// The desert's ground as the desert environment and the plant bake both
/// compute it: its parameters, its hashes and its height rule.
pub const DESERT_GROUND_WGSL: &str = include_str!("../shaders/desert_ground.wgsl");

/// Hillaire's sky model, the part the desert and the table passes share.
pub const ATMOSPHERE_WGSL: &str = include_str!("../shaders/atmosphere.wgsl");

/// The passes that fill the sky's tables: entry points
/// [`TRANSMITTANCE_LUT`], [`MULTI_SCATTERING_LUT`] and [`SKY_VIEW_LUT`].
pub const ATMOSPHERE_LUTS_WGSL: &str = include_str!("../shaders/atmosphere_luts.wgsl");

pub const TRANSMITTANCE_LUT: &str = "transmittance_lut";
pub const MULTI_SCATTERING_LUT: &str = "multi_scattering_lut";
pub const SKY_VIEW_LUT: &str = "sky_view_lut";

/// The density map's fill pass, after the star-sky piece: entry point
/// [`FILL_DENSITY_MAP`] ([`density_map_source`]).
pub const DENSITY_MAP_WGSL: &str = include_str!("../shaders/density_map.wgsl");

/// The desert's plant-grid baking pass, after the desert's ground: entry
/// point [`BAKE_PLANTS`] ([`plant_bake_source`]).
pub const PLANT_BAKE_WGSL: &str = include_str!("../shaders/plant_bake.wgsl");
pub const BAKE_PLANTS: &str = "bake_plants";

/// The plant bake's module: the desert's ground and the bake.
pub fn plant_bake_source() -> String {
    format!("{DESERT_GROUND_WGSL}\n{PLANT_BAKE_WGSL}")
}

/// The density map's own small module: the star-sky piece and its fill
/// pass, so that filling the map compiles no integrator.
pub fn density_map_source() -> String {
    format!("{SKY_STARS_WGSL}\n{DENSITY_MAP_WGSL}")
}

/// The voyage linear-HDR post-processing module: sub-pixel accumulation,
/// auto-exposure, Karis/Jimenez bloom pyramid, 6-point diffraction spikes,
/// optional lens vignette, and SDR/HDR tone mapping.
pub const POST_VOYAGE_WGSL: &str = include_str!("../shaders/post_voyage.wgsl");

pub const ACCUM_SAMPLE: &str = "accum_sample";
pub const EXPOSURE_REDUCE: &str = "exposure_reduce";
pub const BLOOM_PREFILTER: &str = "bloom_prefilter";
pub const BLOOM_DOWNSAMPLE: &str = "bloom_downsample";
pub const BLOOM_UPSAMPLE: &str = "bloom_upsample";
pub const DIFFRACTION_SPIKES: &str = "diffraction_spikes";
pub const POST_COMPOSITE: &str = "post_composite";

/// The telescope view's module: the beam's blur, the brightest pixel and
/// the false-colour scale of a disk seen through a radio telescope
/// (`crate::telescope`).
pub const POST_TELESCOPE_WGSL: &str = include_str!("../shaders/post_telescope.wgsl");

pub const TELESCOPE_ACCUMULATE: &str = "accumulate";
pub const TELESCOPE_BLUR_X: &str = "blur_x";
pub const TELESCOPE_BLUR_Y: &str = "blur_y";
pub const TELESCOPE_ROW_PEAKS: &str = "row_peaks";
pub const TELESCOPE_IMAGE_PEAK: &str = "image_peak";
pub const TELESCOPE_COLOURISE: &str = "colourise";

/// The voyage sky, a piece of the stars environment that only voyage jobs
/// compile ([`voyage_environment`]): its spectral tables, galaxy and
/// foreground stars would otherwise cost every stars scene registers in the
/// integrator's kernels.
pub const ENV_VOYAGE_WGSL: &str = include_str!("../shaders/env_voyage.wgsl");

/// The 3D cubic space-lattice environment ([`lattice_environment`]): glowing
/// dot particles along cube edges flowing into gravity at the Gullstrand–Painlevé
/// river speed, compiled only for lattice jobs.
pub const ENV_LATTICE_WGSL: &str = include_str!("../shaders/env_lattice.wgsl");

/// The lattice's gravitational-wave mode, which [`ENV_LATTICE_WGSL`] hands
/// wave jobs to: part of the same environment.
pub const ENV_LATTICE_WAVE_WGSL: &str = include_str!("../shaders/env_lattice_wave.wgsl");

/// The wormhole environment ([`wormhole_environment`]): the skies of the two
/// universes a wormhole joins (Showcase Demo 5), compiled only for wormhole
/// jobs, over the metric module's wormhole variant
/// ([`metric::wgsl::wormhole_metric_wgsl`]).
pub const ENV_WORMHOLE_WGSL: &str = include_str!("../shaders/env_wormhole.wgsl");

/// The picture sky's code (`sky_image_code.wgsl`): how a ray that ends on a
/// picture sky stores its exit direction in its image texel, and how the
/// picture pass reads it back. The stars environment and the picture pass
/// both read it.
pub const SKY_IMAGE_CODE_WGSL: &str = include_str!("../shaders/sky_image_code.wgsl");

/// The picture pass (`sky_image.wgsl`), after the picture sky's code: entry
/// point [`RESOLVE_SKY_IMAGE`] ([`sky_image_source`]).
pub const SKY_IMAGE_WGSL: &str = include_str!("../shaders/sky_image.wgsl");
pub const RESOLVE_SKY_IMAGE: &str = "resolve_sky_image";

/// The picture pass's own small module: it compiles no integrator.
pub fn sky_image_source() -> String {
    format!("{SKY_IMAGE_CODE_WGSL}\n{SKY_IMAGE_WGSL}")
}

/// The stars environment's `stars_sky` and voyage-only hooks for still scenes:
/// the star sky runs inline in `advance`, using the coordinate-time integrator.
const STILL_STARS_SKY_WGSL: &str = "\
fn stars_sky(d: vec3f, g: f32, pixel: f32) -> vec3f {\n\
    return star_sky(d, pixel);\n\
}\n\
fn stars_pixel(px: u32, py: u32) -> vec2f { return vec2f(0.5); }\n\
fn stars_pixel_alpha(code: u32) -> f32 {\n\
    return select(1.0, SKY_IMAGE_PENDING, render.sky == SKY_IMAGE && code == CLASS_SKY);\n\
}\n\
fn env_sky_deferred() -> bool { return false; }\n\
fn env_sky_shade(d: vec3f, g: f32, pixel: f32) -> vec3f { return env_sky(d, g, pixel); }\n\
fn env_use_hamiltonian_bubbles() -> bool { return false; }\n";

/// The voyage seen from outside, after the voyage sky: the ship in the
/// passing bubble and the lights along its track
/// ([`passing_bubble_environment`]). An environment of its own, so that the
/// cockpit's kernels carry none of it.
pub const ENV_VOYAGE_OUTSIDE_WGSL: &str = include_str!("../shaders/env_voyage_outside.wgsl");

/// The hooks of [`ENV_VOYAGE_OUTSIDE_WGSL`] in every other environment: no
/// ship to meet, and only rays that reach the sky are shaded later.
const NO_SHIP_WGSL: &str = "\
fn env_has_ship() -> bool { return false; }\n\
fn env_ship_hit(a: vec3f, b: vec3f) -> f32 { return 2.0; }\n\
fn env_ends_deferred() -> bool { return false; }\n\
fn env_end_shade(p: u32, code: u32, x: vec4f, k: vec4f) -> vec4f { return vec4f(0.0); }\n";

/// The stars environment module: the star-sky piece and the stars' own.
pub fn stars_environment() -> String {
    format!(
        "{SKY_STARS_WGSL}\n{SKY_IMAGE_CODE_WGSL}\n{ACCRETION_DISK_WGSL}\n{ENV_STARS_WGSL}\n{STILL_STARS_SKY_WGSL}\n{NO_SHIP_WGSL}"
    )
}

/// The stars environment of a voyage job: the stars' module with the voyage
/// sky ([`ENV_VOYAGE_WGSL`]) as its `stars_sky`.
pub fn voyage_environment() -> String {
    format!(
        "{SKY_STARS_WGSL}\n{SKY_IMAGE_CODE_WGSL}\n{ACCRETION_DISK_WGSL}\n{ENV_STARS_WGSL}\n{ENV_VOYAGE_WGSL}\n{NO_SHIP_WGSL}"
    )
}

/// The environment of a voyage seen from outside its bubble: the voyage's,
/// with the ship and the track lights ([`ENV_VOYAGE_OUTSIDE_WGSL`]).
pub fn passing_bubble_environment() -> String {
    format!(
        "{SKY_STARS_WGSL}\n{SKY_IMAGE_CODE_WGSL}\n{ACCRETION_DISK_WGSL}\n{ENV_STARS_WGSL}\n{ENV_VOYAGE_WGSL}\n{ENV_VOYAGE_OUTSIDE_WGSL}"
    )
}

/// The 3D cubic space-lattice environment: the star-sky piece and the lattice
/// modules ([`ENV_LATTICE_WGSL`], [`ENV_LATTICE_WAVE_WGSL`]).
pub fn lattice_environment() -> String {
    format!("{SKY_STARS_WGSL}\n{ENV_LATTICE_WGSL}\n{ENV_LATTICE_WAVE_WGSL}\n{NO_SHIP_WGSL}")
}

/// The wormhole environment: the star-sky piece, the disk of the black hole
/// it may lead to, and the two skies ([`ENV_WORMHOLE_WGSL`]).
pub fn wormhole_environment() -> String {
    format!("{SKY_STARS_WGSL}\n{ACCRETION_DISK_WGSL}\n{ENV_WORMHOLE_WGSL}\n{NO_SHIP_WGSL}")
}

/// The desert environment module: the atmosphere's functions, the star-sky
/// piece (its night sky), the desert's ground and the desert's own.
pub fn desert_environment() -> String {
    format!(
        "{ATMOSPHERE_WGSL}\n{SKY_STARS_WGSL}\n{DESERT_GROUND_WGSL}\n{ENV_DESERT_WGSL}\n{NO_SHIP_WGSL}"
    )
}

/// The module of the sky's table passes.
pub fn atmosphere_luts_source() -> String {
    format!("{ATMOSPHERE_WGSL}\n{ATMOSPHERE_LUTS_WGSL}")
}

/// The metric probe harness: entry point [`PROBE_METRIC`].
pub const PROBE_WGSL: &str = include_str!("../shaders/probe.wgsl");

pub const INIT_RAYS: &str = "init_rays";
pub const ADVANCE: &str = "advance";
pub const ADVANCE_SHADE: &str = "advance_shade";
pub const RESOLVE_WAITS: &str = "resolve_waits";
pub const PREPARE_QUEUES: &str = "prepare_queues";
pub const CANCEL: &str = "cancel";
pub const GATHER_PROBES: &str = "gather_probes";
pub const FILL_DENSITY_MAP: &str = "fill_density_map";
pub const PROBE_METRIC: &str = "probe_metric";

/// Every compute entry point of an assembled integrator module.
pub const INTEGRATOR_ENTRIES: [&str; 7] = [
    INIT_RAYS,
    ADVANCE,
    ADVANCE_SHADE,
    RESOLVE_WAITS,
    PREPARE_QUEUES,
    CANCEL,
    GATHER_PROBES,
];

/// Invocations per workgroup of every entry point (`@workgroup_size(64)`).
pub const WORKGROUP_SIZE: u32 = 64;

/// The integrator module over `metric` (for example
/// [`metric::wgsl::METRIC_WGSL`]) in the surroundings of `environment` (for
/// example [`stars_environment`]).
pub fn integrator_source(metric: &str, environment: &str) -> String {
    format!("{metric}\n{environment}\n{INTEGRATOR_WGSL}")
}

/// The probe-harness module over `metric`.
pub fn probe_source(metric: &str) -> String {
    format!("{metric}\n{PROBE_WGSL}")
}

// The labels of the bind group layouts `Renderer::create` builds: a browser
// prewarm names a module's layouts by them ([`PipelineModule::layouts`]).
/// `@group(0)` of the integrator: per-frame resources.
pub const FRAME_LAYOUT: &str = "warp-sim frame";
/// `@group(1)` of the integrator: one revision's parameters.
pub const REVISION_LAYOUT: &str = "warp-sim revision";
/// `@group(2)` of the desert's integrator.
pub const DESERT_LAYOUT: &str = "warp-sim desert";
/// The density map's fill pass.
pub const DENSITY_MAP_LAYOUT: &str = "warp-sim density map";

/// One WGSL module, its bind-group layout labels (matching `Pipelines::new` so
/// Dawn generates identical MSL bindings and hits the exact same cache entry
/// as `wgpu::Device::create_compute_pipeline`), and its compute entry points,
/// returned by [`prewarm_modules`] for asynchronous browser shader compilation.
pub struct PipelineModule {
    pub source: String,
    pub layouts: &'static [&'static str],
    pub entries: &'static [&'static str],
}

/// A job like `job` that needs the other of its scene's two integrators, for
/// a live view to compile ahead, because its reader may switch at any time:
/// a wormhole's (with a black hole on the far side, or without) or a
/// voyage's (from the cockpit, or from outside the bubble).
pub fn companion_job(job: &crate::GpuJob) -> Option<crate::GpuJob> {
    if let Some(voyage) = job.voyage {
        return Some(crate::GpuJob {
            voyage: Some(crate::Voyage {
                outside: !voyage.outside,
                ..voyage
            }),
            ..job.clone()
        });
    }
    // No black hole waits beyond a black bounce.
    matches!(job.metric, metric::Analytic::Wormhole(w) if w.black_bounce().is_none()).then(|| {
        crate::GpuJob {
            destination: if job.leads_to_hole() {
                crate::Destination::default()
            } else {
                crate::Destination::BlackHole
            },
            sky: crate::Sky::Stars,
            ..job.clone()
        }
    })
}

/// Returns the cache key and compute shader modules a [`crate::GpuJob`] needs.
/// Every browser demo goes through this single manifest in `LiveView::open` so
/// new environments automatically inherit parallel `createComputePipelineAsync`
/// compilation and the shared loading overlay.
///
/// Only modules whose bind-group layouts `Renderer::create` builds are listed:
/// the browser prewarm can name only layouts that exist when the device is
/// captured. The atmosphere tables (`Atmosphere::new`) and the plant bake
/// (`PlantBaker::new`) make their layouts lazily on the first desert frame, so
/// a prewarm of theirs would need the 'auto' layout, which is a different
/// Dawn cache entry than the pipeline wgpu later asks for: it would compile
/// them twice and delay the view's start for nothing.
pub fn prewarm_modules(job: &crate::GpuJob) -> (&'static str, Vec<PipelineModule>) {
    if job.desert.is_some() {
        (
            "desert",
            vec![PipelineModule {
                source: integrator_source(metric::wgsl::METRIC_WGSL, &desert_environment()),
                layouts: &[FRAME_LAYOUT, REVISION_LAYOUT, DESERT_LAYOUT],
                entries: &INTEGRATOR_ENTRIES,
            }],
        )
    } else {
        let mut metric = metric::wgsl::METRIC_WGSL;
        let (key, environment) = if let metric::Analytic::Wormhole(w) = job.metric {
            let key = if w.black_bounce().is_some() {
                metric = metric::wgsl::black_bounce_metric_wgsl();
                "black-bounce"
            } else if job.leads_to_hole() {
                metric = metric::wgsl::wormhole_to_hole_metric_wgsl();
                "wormhole-to-hole"
            } else {
                metric = metric::wgsl::wormhole_metric_wgsl();
                "wormhole"
            };
            (key, wormhole_environment())
        } else if let Some(voyage) = &job.voyage {
            if voyage.outside {
                ("voyage-outside", passing_bubble_environment())
            } else {
                ("voyage", voyage_environment())
            }
        } else if job.lattice.is_some() {
            ("lattice", lattice_environment())
        } else {
            ("stars", stars_environment())
        };
        (
            key,
            vec![
                PipelineModule {
                    source: integrator_source(metric, &environment),
                    layouts: &[FRAME_LAYOUT, REVISION_LAYOUT],
                    entries: &INTEGRATOR_ENTRIES,
                },
                PipelineModule {
                    source: density_map_source(),
                    layouts: &[DENSITY_MAP_LAYOUT],
                    entries: &[FILL_DENSITY_MAP],
                },
            ],
        )
    }
}
