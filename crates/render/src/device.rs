//! The GPU device, its pipelines and its error reporting.

use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use metric::wgsl::{METRIC_WGSL, SceneParams};

use crate::layout::{BatchParams, GpuRay, ProbeIn, ProbeOut, RenderParams};
use crate::{AdapterSummary, JobError, shader};

/// Why a GPU render failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    /// The machine has no usable GPU adapter.
    #[error("no GPU adapter")]
    NoAdapter,
    /// Device creation failed, the device was lost, or wgpu reported an
    /// error (validation, out of memory, shader compilation).
    #[error("GPU device: {0}")]
    Device(String),
    /// The job cannot be packed for the GPU.
    #[error("GPU job: {0}")]
    Job(#[from] JobError),
    /// The job exceeds what the device supports.
    #[error("GPU limit: {0}")]
    Limit(String),
}

/// The compute pipelines and their bind group layouts.
pub(crate) struct Pipelines {
    /// `@group(0)` of the integrator: per-frame resources.
    pub frame_layout: wgpu::BindGroupLayout,
    /// `@group(1)` of the integrator: one revision's parameters.
    pub revision_layout: wgpu::BindGroupLayout,
    pub init: wgpu::ComputePipeline,
    pub advance: wgpu::ComputePipeline,
    pub cancel: wgpu::ComputePipeline,
    pub gather: wgpu::ComputePipeline,
    /// `@group(0)` and `@group(1)` of the probe harness.
    pub probe_io_layout: wgpu::BindGroupLayout,
    pub probe_scene_layout: wgpu::BindGroupLayout,
    pub probe: wgpu::ComputePipeline,
}

/// A headless GPU device with the integrator and probe pipelines built.
pub struct Renderer {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) pipelines: Pipelines,
    adapter: AdapterSummary,
    /// The first error wgpu reported outside an error scope, or the reason
    /// the device was lost.
    failure: Arc<Mutex<Option<String>>>,
}

fn storage(binding: u32, read_only: bool, min_size: usize) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: NonZeroU64::new(min_size as u64),
        },
        count: None,
    }
}

fn uniform(binding: u32, size: usize) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: NonZeroU64::new(size as u64),
        },
        count: None,
    }
}

fn storage_texture(binding: u32, format: wgpu::TextureFormat) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

/// Format of the image texture: 8-bit sRGB values / 255 now, room for the
/// HDR shading of milestone 3.
pub const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Format of the diagnostics texture: (class, steps, right-hand-side
/// evaluations, revision word).
pub const DIAGNOSTICS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;

impl Pipelines {
    fn new(device: &wgpu::Device, metric_wgsl: &str) -> Self {
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim frame"),
            entries: &[
                storage(0, false, size_of::<GpuRay>()),
                storage_texture(1, IMAGE_FORMAT),
                storage_texture(2, DIAGNOSTICS_FORMAT),
                uniform(3, size_of::<BatchParams>()),
                storage(4, false, 4),
                storage(5, true, 4),
                storage(6, false, size_of::<GpuRay>()),
            ],
        });
        let revision_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim revision"),
            entries: &[
                uniform(0, size_of::<SceneParams>()),
                uniform(1, size_of::<RenderParams>()),
            ],
        });
        let integrator = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim integrator"),
            source: wgpu::ShaderSource::Wgsl(shader::integrator_source(metric_wgsl).into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("warp-sim integrator"),
            bind_group_layouts: &[Some(&frame_layout), Some(&revision_layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &integrator,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };

        let probe_io_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim probe io"),
            entries: &[
                storage(0, true, size_of::<ProbeIn>()),
                storage(1, false, size_of::<ProbeOut>()),
            ],
        });
        let probe_scene_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("warp-sim probe scene"),
                entries: &[uniform(0, size_of::<SceneParams>())],
            });
        let probe_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim probe harness"),
            source: wgpu::ShaderSource::Wgsl(shader::probe_source(metric_wgsl).into()),
        });
        let probe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("warp-sim probe harness"),
            bind_group_layouts: &[Some(&probe_io_layout), Some(&probe_scene_layout)],
            immediate_size: 0,
        });
        let probe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(shader::PROBE_METRIC),
            layout: Some(&probe_layout),
            module: &probe_module,
            entry_point: Some(shader::PROBE_METRIC),
            compilation_options: Default::default(),
            cache: None,
        });

        Self {
            init: pipeline(shader::INIT_RAYS),
            advance: pipeline(shader::ADVANCE),
            cancel: pipeline(shader::CANCEL),
            gather: pipeline(shader::GATHER_PROBES),
            frame_layout,
            revision_layout,
            probe_io_layout,
            probe_scene_layout,
            probe,
        }
    }
}

impl Renderer {
    /// Opens the high-performance adapter and builds the pipelines over the
    /// milestone-1 metric module.
    pub fn new() -> Result<Self, RenderError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|_| RenderError::NoAdapter)?;
        let info = adapter.get_info();
        let summary = AdapterSummary {
            name: info.name,
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
        };
        // The WebGPU defaults, raised to the adapter's limits where the
        // image size and the ray-state batch need it.
        let available = adapter.limits();
        let limits = wgpu::Limits {
            max_texture_dimension_2d: available.max_texture_dimension_2d,
            max_storage_buffer_binding_size: available.max_storage_buffer_binding_size,
            max_buffer_size: available.max_buffer_size,
            ..wgpu::Limits::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("warp-sim"),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|err| RenderError::Device(err.to_string()))?;

        let failure = Arc::new(Mutex::new(None::<String>));
        let record = {
            let failure = failure.clone();
            move |message: String| {
                let mut slot = failure.lock().unwrap_or_else(|e| e.into_inner());
                slot.get_or_insert(message);
            }
        };
        let on_error = record.clone();
        device.on_uncaptured_error(Arc::new(move |err: wgpu::Error| on_error(err.to_string())));
        device.set_device_lost_callback(move |reason, message| {
            record(format!("device lost ({reason:?}): {message}"))
        });

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipelines = Pipelines::new(&device, METRIC_WGSL);
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(RenderError::Device(format!(
                "building the pipelines: {err}"
            )));
        }
        Ok(Self {
            device,
            queue,
            pipelines,
            adapter: summary,
            failure,
        })
    }

    /// The adapter the device was created on.
    pub fn adapter(&self) -> &AdapterSummary {
        &self.adapter
    }

    /// The device's limits.
    pub fn limits(&self) -> wgpu::Limits {
        self.device.limits()
    }

    /// Fails with the first error wgpu reported since the device was
    /// created (an uncaptured error or the device being lost).
    pub fn check(&self) -> Result<(), RenderError> {
        match &*self.failure.lock().unwrap_or_else(|e| e.into_inner()) {
            Some(message) => Err(RenderError::Device(message.clone())),
            None => Ok(()),
        }
    }

    /// Blocks until `submission` (or all work) has finished on the GPU.
    pub(crate) fn wait(
        &self,
        submission: Option<wgpu::SubmissionIndex>,
    ) -> Result<(), RenderError> {
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: submission,
                timeout: None,
            })
            .map_err(|err| RenderError::Device(err.to_string()))?;
        self.check()
    }

    /// Blocks until `submission` has finished and `settled()` holds. A map
    /// callback runs on whichever thread's poll collects it, after that poll
    /// releases the device's locks, so when several threads poll one device
    /// this thread's wait can return before the callback has run; poll until
    /// it has. Bounded by a poll count rather than a clock (no `Instant` on
    /// wasm32).
    pub(crate) fn wait_until(
        &self,
        submission: Option<wgpu::SubmissionIndex>,
        settled: impl Fn() -> bool,
    ) -> Result<(), RenderError> {
        const MAX_POLLS: u32 = 1_000_000;
        self.wait(submission)?;
        for _ in 0..MAX_POLLS {
            if settled() {
                return Ok(());
            }
            self.poll()?;
            std::thread::yield_now();
        }
        Err(RenderError::Device(format!(
            "a readback did not map after {MAX_POLLS} polls"
        )))
    }

    /// Runs map callbacks of finished work without blocking.
    pub(crate) fn poll(&self) -> Result<(), RenderError> {
        self.device
            .poll(wgpu::PollType::Poll)
            .map_err(|err| RenderError::Device(err.to_string()))?;
        self.check()
    }
}
