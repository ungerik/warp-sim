//! Shader assembly (decision D8): each pipeline's module is a metric module
//! followed by the integrator or probe module, concatenated at pipeline
//! creation. The two halves meet only at the provider interface declared in
//! `metric.wgsl` (`metric_at`, `geodesic_accel`, `metric_valid`,
//! `metric_in_domain`, `metric_inside_horizon`, `@group(1) @binding(0)
//! scene`), so the milestone-2 compiler swaps the metric half alone.

/// The f32 integrator: entry points [`INIT_RAYS`], [`ADVANCE`], [`CANCEL`],
/// [`GATHER_PROBES`] and [`FILL_DENSITY_MAP`].
pub const INTEGRATOR_WGSL: &str = include_str!("../shaders/integrator.wgsl");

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
/// [`metric::wgsl::METRIC_WGSL`]).
pub fn integrator_source(metric: &str) -> String {
    format!("{metric}\n{INTEGRATOR_WGSL}")
}

/// The probe-harness module over `metric`.
pub fn probe_source(metric: &str) -> String {
    format!("{metric}\n{PROBE_WGSL}")
}
