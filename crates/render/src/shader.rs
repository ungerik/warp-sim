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
//! and the environment interface (`env_sky`, `env_hit`, `env_shade`,
//! `env_max_step`, `env_sag`, `env_pixel`, `env_resolve`, declared in each
//! environment module), so a scene's surroundings change without touching
//! the integrator.

/// The f32 integrator: entry points [`INIT_RAYS`], [`ADVANCE`], [`CANCEL`]
/// and [`GATHER_PROBES`].
pub const INTEGRATOR_WGSL: &str = include_str!("../shaders/integrator.wgsl");

/// The "stars" environment: the numbered grid and the star sky, for scenes
/// without ground; entry point [`FILL_DENSITY_MAP`].
pub const ENV_STARS_WGSL: &str = include_str!("../shaders/env_stars.wgsl");

/// The "desert" environment of Showcase Demo 6: ground, hull, sun and sky,
/// with its own bind group, `@group(2)` ([`crate::environment`]); it reads
/// the atmosphere module's functions, so it is used as
/// [`desert_environment`].
pub const ENV_DESERT_WGSL: &str = include_str!("../shaders/env_desert.wgsl");

/// Hillaire's sky model, the part the desert and the table passes share.
pub const ATMOSPHERE_WGSL: &str = include_str!("../shaders/atmosphere.wgsl");

/// The passes that fill the sky's tables: entry points
/// [`TRANSMITTANCE_LUT`], [`MULTI_SCATTERING_LUT`] and [`SKY_VIEW_LUT`].
pub const ATMOSPHERE_LUTS_WGSL: &str = include_str!("../shaders/atmosphere_luts.wgsl");

pub const TRANSMITTANCE_LUT: &str = "transmittance_lut";
pub const MULTI_SCATTERING_LUT: &str = "multi_scattering_lut";
pub const SKY_VIEW_LUT: &str = "sky_view_lut";

/// The desert environment module: the atmosphere's functions and the
/// desert's own.
pub fn desert_environment() -> String {
    if let Ok(dir) = std::env::var("ZZ_SHADER_DIR") {
        let read = |f: &str| std::fs::read_to_string(format!("{dir}/{f}")).unwrap();
        return format!("{}\n{}", read("atmosphere.wgsl"), read("env_desert.wgsl"));
    }
    format!("{ATMOSPHERE_WGSL}\n{ENV_DESERT_WGSL}")
}

/// The module of the sky's table passes.
pub fn atmosphere_luts_source() -> String {
    format!("{ATMOSPHERE_WGSL}\n{ATMOSPHERE_LUTS_WGSL}")
}

/// The metric probe harness: entry point [`PROBE_METRIC`].
pub const PROBE_WGSL: &str = include_str!("../shaders/probe.wgsl");

pub const INIT_RAYS: &str = "init_rays";
pub const ADVANCE: &str = "advance";
pub const CANCEL: &str = "cancel";
pub const GATHER_PROBES: &str = "gather_probes";
pub const FILL_DENSITY_MAP: &str = "fill_density_map";
pub const PROBE_METRIC: &str = "probe_metric";

/// Invocations per workgroup of every entry point (`@workgroup_size(64)`).
pub const WORKGROUP_SIZE: u32 = 64;

/// The integrator module over `metric` (for example
/// [`metric::wgsl::METRIC_WGSL`]) in the surroundings of `environment` (for
/// example [`ENV_STARS_WGSL`]).
pub fn integrator_source(metric: &str, environment: &str) -> String {
    if let Ok(dir) = std::env::var("ZZ_SHADER_DIR") {
        let read = |f: &str| std::fs::read_to_string(format!("{dir}/{f}")).unwrap();
        let metric = if metric == metric::wgsl::METRIC_WGSL { read("metric.wgsl") } else { metric.to_owned() };
        return format!("{metric}\n{environment}\n{}", read("integrator.wgsl"));
    }
    format!("{metric}\n{environment}\n{INTEGRATOR_WGSL}")
}

/// The probe-harness module over `metric`.
pub fn probe_source(metric: &str) -> String {
    format!("{metric}\n{PROBE_WGSL}")
}
