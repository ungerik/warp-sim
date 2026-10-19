//! The real-time wgpu compute renderer (f32, WGSL).
//!
//! One invocation per pixel, persistent ray-state buffer across dispatches,
//! a fixed budget of right-hand-side evaluations per dispatch, per-revision
//! parameter pinning (task T4).

/// What the CLI and the diff harness record about the GPU they ran on.
#[derive(Clone, Debug, PartialEq, Eq)]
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
