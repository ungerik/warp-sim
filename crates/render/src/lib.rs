//! The real-time wgpu compute renderer (f32, WGSL): the GPU column of the
//! validation ladder and the engine of the live canvas.
//!
//! One invocation per pixel; the ray state lives in a persistent storage
//! buffer across dispatches, sized per batch of pixels, and each dispatch
//! advances every active ray by at most a fixed budget of right-hand-side
//! evaluations, so dispatch time is bounded whatever the scene (decision
//! D10, Codex #6). The shader is the metric module (`metric.wgsl`, the
//! provider interface of decision D8) followed by `shaders/integrator.wgsl`,
//! a hand-written f32 port of the oracle's integrator that also re-projects
//! the momentum onto the light cone after every accepted step (f32 cannot
//! hold the constraint near a horizon otherwise); its drift from the oracle
//! is what the `diff` ladder measures. Scene parameters are pinned per
//! revision: rays finish on the revision they started on or end CANCELLED.
//!
//! GPU tests run locally only (decision D7 B): `WARP_GPU_TESTS=1 cargo test
//! -p render`. Without a GPU, `tests/shader.rs` still validates the assembled
//! shaders and their buffer layouts with naga.

mod device;
mod dispatch;
mod job;
pub mod layout;
mod probe;
pub mod schedule;
pub mod shader;
mod staging;

pub use device::{DIAGNOSTICS_FORMAT, IMAGE_FORMAT, RenderError, Renderer};
pub use dispatch::{
    BatchReadback, DEFAULT_MAX_BATCH, DEFAULT_RHS_BUDGET, Frame, Progress, Session, SessionOptions,
    TRIAL_COST, f16_to_f32,
};
pub use job::{CameraRays, GpuJob, GpuSettings, JobError, MIN_TOLERANCE};
pub use layout::GpuRay;
pub use probe::MetricSample;
pub use schedule::{Assignment, EditPolicy, Generation};

/// What the CLI and the diff harness record about the GPU they ran on.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AdapterSummary {
    /// Adapter name as reported by the driver.
    pub name: String,
    /// Graphics backend (Metal, Vulkan, Dx12, ...).
    pub backend: String,
    /// Device type (integrated, discrete, CPU, ...).
    pub device_type: String,
}

/// Asks wgpu for a high-performance adapter without creating a device.
/// Returns `None` when the machine has no usable GPU adapter, which callers
/// report as "no adapter, oracle only" instead of failing.
pub fn probe_adapter() -> Option<AdapterSummary> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .ok()?;
    let info = adapter.get_info();
    Some(AdapterSummary {
        name: info.name,
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
    })
}
