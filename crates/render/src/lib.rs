//! The real-time wgpu compute renderer (f32, WGSL): the GPU column of the
//! validation ladder and the engine of the live canvas.
//!
//! One invocation per pixel; the ray state lives in a persistent storage
//! buffer across dispatches, sized per batch of pixels, and each dispatch
//! advances every active ray by at most a fixed budget of right-hand-side
//! evaluations, so dispatch time is bounded whatever the scene (decision
//! D10, Codex #6). The shader is the metric module (`metric.wgsl`, the
//! provider interface of decision D8), then an environment module (the star
//! sky, or the S4 desert's ground, hull and sky; [`shader`]), then
//! `shaders/integrator.wgsl`, a hand-written f32 port of the oracle's
//! integrator that also re-projects
//! the momentum onto the light cone after every accepted step (f32 cannot
//! hold the constraint near a horizon otherwise); its drift from the oracle
//! is what the `diff` ladder measures. Scene parameters are pinned per
//! revision: rays finish on the revision they started on or end CANCELLED.
//!
//! The same session drives the CLI's stills and the browser's live canvas:
//! natively a [`Renderer`] blocks until its device exists ([`Renderer::new`])
//! and a still is read back with [`Session::finish`]; in a browser it is
//! awaited ([`Renderer::create`] on a canvas's surface), nothing ever waits
//! (map callbacks fire between frames), and a [`Presenter`] draws the image
//! as traced so far onto the canvas each frame; a [`LiveRender`] follows a
//! scene that changes, previewing each edit at reduced resolution.
//!
//! GPU tests run locally only (decision D7 B): `WARP_GPU_TESTS=1 cargo test
//! -p render`. Without a GPU, `tests/shader.rs` still validates the assembled
//! shaders and their buffer layouts with naga.

mod binding;
pub mod debug_layer;
mod device;
mod dispatch;
pub mod environment;
mod job;
pub mod layout;
pub mod live;
pub mod path;
pub mod post;
mod present;
mod probe;
pub mod schedule;
pub mod shader;
pub mod sky_image;
mod staging;
pub mod telescope;

pub use debug_layer::{DEBUG_LAYER_WGSL, DebugLayer, DebugView};
pub use device::{
    DENSITY_MAP_SIZE, DIAGNOSTICS_FORMAT, IMAGE_FORMAT, RenderError, Renderer, surface_choice,
    surface_choice_hdr,
};
pub use dispatch::{
    BatchReadback, DEFAULT_MAX_BATCH, DEFAULT_RHS_BUDGET, Frame, MAX_BUDGET_SCALE,
    MAX_ROUNDS_PER_SUBMIT, Progress, Session, SessionOptions, TRIAL_COST,
};
pub use job::{
    Beacon, CAMERA_DISTANCE_RANGE, CameraRays, DISK_TEMPERATURE_RANGE, Destination, Disk, GpuJob,
    GpuSettings, JobError, LATTICE_CYCLE_T, Lattice, LatticeFlowMode, LatticeWave, MIN_TOLERANCE,
    Passing, Sky, TELESCOPE_SAMPLES, TRACK_MARK, Telescope, VOYAGE_SAMPLES, Voyage,
};
pub use layout::{GpuRay, STATUS_AT_HOLE, STATUS_DISK_SKY, STATUS_FAR_SIDE, STATUS_HIT_DISK};
pub use live::{LiveRender, PREVIEW_BUDGET_BATCH, preview_budget_batch};
pub use path::{PathLine, PathRecorder, RayPath};
pub use present::{Filter, PRESENT_FRAGMENT, PRESENT_VERTEX, PRESENT_WGSL, Presenter};
pub use probe::MetricSample;
pub use schedule::{Assignment, EditPolicy, Generation};
pub use sky_image::{SkyImage, SkyPixels, SkyProjection};

/// What the CLI and the diff harness record about the GPU they ran on.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AdapterSummary {
    /// Adapter name as reported by the driver.
    pub name: String,
    /// Graphics backend (Metal, Vulkan, Dx12, ...).
    pub backend: String,
    /// Device type (integrated, discrete, CPU, ...).
    pub device_type: String,
}

/// "name (backend, device type)", as the posters' PNG chunk and the
/// validation page name the adapter.
impl std::fmt::Display for AdapterSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}, {})", self.name, self.backend, self.device_type)
    }
}

impl AdapterSummary {
    /// Whether the adapter runs on the CPU (a software rasteriser such as
    /// llvmpipe, lavapipe or WARP).
    pub fn is_software(&self) -> bool {
        self.device_type == format!("{:?}", wgpu::DeviceType::Cpu)
    }
}
