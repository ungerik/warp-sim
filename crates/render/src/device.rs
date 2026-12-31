//! The GPU device, its pipelines and its error reporting.

use std::sync::{Arc, Mutex, OnceLock, Weak};

use metric::wgsl::{METRIC_WGSL, SceneParams};

use crate::binding::{array_view, storage, storage_texture, texture, uniform};
use crate::environment::{
    Atmosphere, Desert, GpuPlants, GpuTerrain, PlantBaker, PlantKey, Terrain, desert_layout,
    plant_origin_covers, snap_plant_origin,
};
use crate::layout::{BatchParams, GpuRay, ProbeIn, ProbeOut, RenderParams};
use crate::post::VoyagePostPipelines;
use crate::staging::StagingRing;
use crate::telescope::TelescopePipelines;
use crate::{AdapterSummary, JobError, shader};

/// Why a GPU render failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    /// The machine has no usable GPU adapter.
    #[error("no GPU adapter")]
    NoAdapter,
    /// Device creation failed, the device was lost, or wgpu reported an
    /// error (validation, out of memory, shader compilation, a failed
    /// readback).
    #[error("GPU device: {0}")]
    Device(String),
    /// The job cannot be packed for the GPU.
    #[error("GPU job: {0}")]
    Job(#[from] JobError),
    /// The job exceeds what the device supports.
    #[error("GPU limit: {0}")]
    Limit(String),
    /// The call cannot run here or with these arguments: a call that blocks
    /// until the GPU finishes, in a browser, or an sRGB present target.
    #[error("not supported: {0}")]
    Unsupported(String),
}

/// The integrator's entry points over one environment module.
#[derive(Clone)]
pub(crate) struct Integrator {
    pub init: wgpu::ComputePipeline,
    pub advance: wgpu::ComputePipeline,
    pub advance_shade: wgpu::ComputePipeline,
    pub resolve_waits: wgpu::ComputePipeline,
    pub prepare: wgpu::ComputePipeline,
    pub cancel: wgpu::ComputePipeline,
    pub gather: wgpu::ComputePipeline,
}

/// The integrator module over `metric_wgsl` and `environment_wgsl`.
fn integrator_module(
    device: &wgpu::Device,
    label: &str,
    metric_wgsl: &str,
    environment_wgsl: &str,
) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(
            shader::integrator_source(metric_wgsl, environment_wgsl).into(),
        ),
    })
}

impl Integrator {
    /// The entry points of an integrator `module`, with the bind group
    /// layouts `groups`.
    fn new(
        device: &wgpu::Device,
        label: &str,
        module: &wgpu::ShaderModule,
        groups: &[&wgpu::BindGroupLayout],
    ) -> Self {
        let groups: Vec<Option<&wgpu::BindGroupLayout>> =
            groups.iter().copied().map(Some).collect();
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            init: pipeline(shader::INIT_RAYS),
            advance: pipeline(shader::ADVANCE),
            advance_shade: pipeline(shader::ADVANCE_SHADE),
            resolve_waits: pipeline(shader::RESOLVE_WAITS),
            prepare: pipeline(shader::PREPARE_QUEUES),
            cancel: pipeline(shader::CANCEL),
            gather: pipeline(shader::GATHER_PROBES),
        }
    }
}

/// The compute pipelines and their bind group layouts. The pipelines are
/// built the first time they are needed: each module compiles in a few
/// hundred milliseconds on a cold shader cache, and a page's device is
/// created afresh at every start of its figure, so Demo 1 never builds the
/// desert's and Demo 6 never the stars'.
#[derive(Clone)]
pub(crate) struct Pipelines {
    /// `@group(0)` of the integrator: per-frame resources.
    pub frame_layout: wgpu::BindGroupLayout,
    /// `@group(1)` of the integrator: one revision's parameters.
    pub revision_layout: wgpu::BindGroupLayout,
    /// The integrator over the stars environment (its sky reads the
    /// density map).
    pub stars: Arc<OnceLock<Integrator>>,
    /// The integrator over the stars environment with the voyage sky
    /// (`shader::voyage_environment`), for voyage jobs only.
    pub voyage: Arc<OnceLock<Integrator>>,
    /// The same with what an outside camera sees
    /// (`shader::passing_bubble_environment`), for voyages seen from outside.
    pub passing_bubble: Arc<OnceLock<Integrator>>,
    /// The integrator over the 3D space-lattice environment
    /// (`shader::lattice_environment`), for lattice jobs only.
    pub lattice: Arc<OnceLock<Integrator>>,
    /// The integrator over the wormhole metric and its two skies
    /// (`shader::wormhole_environment`), for wormhole jobs only.
    pub wormhole: Arc<OnceLock<Integrator>>,
    /// The same with the black bounce's metric
    /// (`metric::wgsl::black_bounce_metric_wgsl`).
    pub black_bounce: Arc<OnceLock<Integrator>>,
    /// The same with the black hole beyond the wormhole
    /// (`metric::wgsl::wormhole_to_hole_metric_wgsl`).
    pub wormhole_to_hole: Arc<OnceLock<Integrator>>,
    /// Linear-HDR post-process pipelines (`post_voyage.wgsl`), built lazily on
    /// first voyage star-sky session so non-voyage scenes pay zero compile cost.
    pub voyage_post: Arc<OnceLock<VoyagePostPipelines>>,
    /// The picture pass (`sky_image.wgsl`), built the first time a picture
    /// sky renders.
    pub sky_image: Arc<OnceLock<crate::sky_image::SkyImagePipelines>>,
    /// The telescope view's pipelines (`post_telescope.wgsl`), built lazily
    /// on first use.
    pub telescope: Arc<OnceLock<TelescopePipelines>>,
    /// The Milky Way's density map, filled by its own small module on first
    /// use: by the stars, or by a desert at night.
    pub density_map: Arc<OnceLock<wgpu::TextureView>>,
    /// `@group(2)` of the desert environment, and its integrator.
    pub desert_layout: wgpu::BindGroupLayout,
    pub desert: Arc<OnceLock<Integrator>>,
    /// The desert's plant-grid baking pass, built on first use.
    pub plant_bake: Arc<OnceLock<PlantBaker>>,
    /// The density map's fill pass's one binding, the map to write.
    pub fill_density_layout: wgpu::BindGroupLayout,
    /// `@group(0)` and `@group(1)` of the probe harness, and its pipeline.
    pub probe_io_layout: wgpu::BindGroupLayout,
    pub probe_scene_layout: wgpu::BindGroupLayout,
    pub probe: Arc<OnceLock<wgpu::ComputePipeline>>,
    /// The probe harness over the wormhole's metric module.
    pub probe_wormhole: Arc<OnceLock<wgpu::ComputePipeline>>,
    pub probe_black_bounce: Arc<OnceLock<wgpu::ComputePipeline>>,
}

/// A GPU device whose pipelines are built when a scene first needs them:
/// headless for the CLI and the diff harness, or created for a canvas on
/// the web ([`Renderer::create`]). Cloning is cheap and shares the device, its
/// pipelines and its error reporting (wgpu's handles are reference
/// counted), so a [`crate::Session`] owns a clone and can outlive the
/// borrow it was started from.
#[derive(Clone)]
pub struct Renderer {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) pipelines: Pipelines,
    /// What a desert's sessions bind in place of the stars' density map,
    /// which their shader does not read: one texel a face.
    pub(crate) no_density_map: wgpu::TextureView,
    /// What a desert's sessions bind as their resumable shadings when the
    /// revision has no warp bubble, which never starts one
    /// (env_desert.wgsl's env_shade_begin): one Shade.
    pub(crate) no_shades: wgpu::Buffer,
    /// Terrains on the GPU, by the terrain they hold, while it lives: as
    /// many as the jobs hold (a page's `Grounds` keeps two).
    terrains: Arc<Mutex<Vec<KeptTerrain>>>,
    /// Sky pictures on the GPU, by the pixels they hold, while those live
    /// ([`Renderer::sky_picture`]).
    pub(crate) sky_pictures: Arc<Mutex<Vec<crate::sky_image::KeptPicture>>>,
    /// Most recently baked plant grid (reused while camera stays within its
    /// margin and terrain/seed/doors match).
    plants: Arc<Mutex<Option<KeptPlants>>>,
    /// Hillaire's transmittance and multi-scattering tables.
    atmosphere: Arc<OnceLock<Atmosphere>>,
    /// The adapter itself, for the capabilities of a surface to present to.
    handle: wgpu::Adapter,
    adapter: Arc<AdapterSummary>,
    /// Why the device was lost: every later call fails with it.
    lost: Arc<Mutex<Option<String>>>,
    /// The first error wgpu reported outside every error scope, reported
    /// once by the next [`Renderer::check`]. This crate's own GPU work runs
    /// in [`Renderer::scoped`], so its errors fail only the call (and the
    /// session) that caused them.
    stray: Arc<Mutex<Option<String>>>,
}

/// The density map as the integrator reads it: texels loaded, not sampled.
fn density_map_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    texture(binding, false, wgpu::TextureViewDimension::D2Array)
}

/// A terrain's GPU textures, kept while the terrain lives.
type KeptTerrain = (Weak<Terrain>, GpuTerrain);
/// The most recently baked plant grid and the key it was baked for.
type KeptPlants = (PlantKey, Arc<GpuPlants>);

/// Format of the image texture: 8-bit sRGB values / 255 now, room for the
/// HDR shading of milestone 3.
pub const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Format of the diagnostics texture: (class, steps, right-hand-side
/// evaluations, revision word).
pub const DIAGNOSTICS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;

/// Texels a side of each of the density map's six faces, WGSL
/// `DENSITY_MAP_SIZE`: 24 MiB of `rgba32float` — channel `.r` holds the
/// Milky Way's faint-star density (bit-exact `f32`), `.gba` its linear RGB
/// glow (`tests/shader.rs` checks the size agrees).
pub const DENSITY_MAP_SIZE: u32 = 512;
const DENSITY_MAP_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

impl Pipelines {
    fn new(device: &wgpu::Device) -> Self {
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(shader::FRAME_LAYOUT),
            entries: &[
                storage(0, false, size_of::<GpuRay>()),
                storage_texture(1, IMAGE_FORMAT, wgpu::TextureViewDimension::D2),
                storage_texture(2, DIAGNOSTICS_FORMAT, wgpu::TextureViewDimension::D2),
                uniform(3, size_of::<BatchParams>()),
                storage(4, false, 4),
                storage(5, true, 4),
                storage(6, false, size_of::<GpuRay>()),
                density_map_entry(7),
                // Wavefront active-ray ping-pong queues and queue control state.
                storage(8, false, 24),
                storage(9, false, 64),
            ],
        });
        // The fill pass binds the map it writes alone.
        let fill_density_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(shader::DENSITY_MAP_LAYOUT),
                entries: &[storage_texture(
                    8,
                    DENSITY_MAP_FORMAT,
                    wgpu::TextureViewDimension::D2Array,
                )],
            });
        let revision_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(shader::REVISION_LAYOUT),
            entries: &[
                uniform(0, size_of::<SceneParams>()),
                uniform(1, size_of::<RenderParams>()),
            ],
        });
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
        Self {
            frame_layout,
            revision_layout,
            stars: Default::default(),
            voyage: Default::default(),
            passing_bubble: Default::default(),
            lattice: Default::default(),
            wormhole: Default::default(),
            black_bounce: Default::default(),
            wormhole_to_hole: Default::default(),
            voyage_post: Default::default(),
            sky_image: Default::default(),
            telescope: Default::default(),
            density_map: Default::default(),
            desert_layout: desert_layout(device),
            desert: Default::default(),
            plant_bake: Default::default(),
            fill_density_layout,
            probe_io_layout,
            probe_scene_layout,
            probe: Default::default(),
            probe_wormhole: Default::default(),
            probe_black_bounce: Default::default(),
        }
    }
}

impl Renderer {
    /// Opens the high-performance adapter and its device, blocking until it
    /// exists (native only: a browser cannot block; it awaits
    /// [`Renderer::create`]). The pipelines are built on first use.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new() -> Result<Self, RenderError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        pollster::block_on(Self::create(&instance, None))
    }

    /// Opens the high-performance adapter of `instance` (one that can
    /// present to `compatible_surface`, when given) and its device; the
    /// pipelines are built on first use. The surface must come from the
    /// same instance.
    pub async fn create(
        instance: &wgpu::Instance,
        compatible_surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, RenderError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface,
                ..Default::default()
            })
            .await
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
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("warp-sim"),
                required_limits: limits,
                ..Default::default()
            })
            .await
            .map_err(|err| RenderError::Device(err.to_string()))?;

        let record = |slot: &Arc<Mutex<Option<String>>>| {
            let slot = slot.clone();
            move |message: String| {
                let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
                slot.get_or_insert(message);
            }
        };
        let (lost, stray) = Default::default();
        let on_error = record(&stray);
        device.on_uncaptured_error(Arc::new(move |err: wgpu::Error| on_error(err.to_string())));
        let on_lost = record(&lost);
        device.set_device_lost_callback(move |reason, message| {
            on_lost(format!("device lost ({reason:?}): {message}"))
        });

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipelines = Pipelines::new(&device);
        let no_density_map = array_view(&density_map_texture(&device, 1));
        let no_shades = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("warp-sim no shades"),
            size: crate::environment::SHADE_BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        if let Some(err) = scope.pop().await {
            // A browser frees nothing when the device is dropped.
            device.destroy();
            return Err(RenderError::Device(format!(
                "building the bind group layouts: {err}"
            )));
        }
        Ok(Self {
            device,
            queue,
            pipelines,
            no_density_map,
            no_shades,
            terrains: Default::default(),
            sky_pictures: Default::default(),
            plants: Default::default(),
            atmosphere: Default::default(),
            handle: adapter,
            adapter: Arc::new(summary),
            lost,
            stray,
        })
    }

    /// The integrator in `slot` over `metric`'s module in the environment
    /// `environment` builds, built on first use and bound with `layouts`.
    fn integrator<'a>(
        &self,
        slot: &'a OnceLock<Integrator>,
        label: &str,
        metric: &str,
        environment: fn() -> String,
        layouts: &[&wgpu::BindGroupLayout],
    ) -> &'a Integrator {
        slot.get_or_init(|| {
            let module = integrator_module(&self.device, label, metric, &environment());
            Integrator::new(&self.device, label, &module, layouts)
        })
    }

    /// The integrator over the stars environment, built on first use. Its
    /// sky reads [`Renderer::density_map`].
    pub(crate) fn stars_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.stars,
            "warp-sim integrator",
            METRIC_WGSL,
            shader::stars_environment,
            &[&p.frame_layout, &p.revision_layout],
        )
    }

    /// The integrator over the stars environment with the voyage sky, built
    /// on first use. Voyage jobs bind the same density map as the stars.
    pub(crate) fn voyage_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.voyage,
            "warp-sim integrator (voyage)",
            METRIC_WGSL,
            shader::voyage_environment,
            &[&p.frame_layout, &p.revision_layout],
        )
    }

    /// The integrator over the voyage seen from outside its bubble, built on
    /// first use.
    pub(crate) fn passing_bubble_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.passing_bubble,
            "warp-sim integrator (passing bubble)",
            METRIC_WGSL,
            shader::passing_bubble_environment,
            &[&p.frame_layout, &p.revision_layout],
        )
    }

    /// The integrator over the 3D cubic space-lattice environment, built on
    /// first use. Lattice jobs bind the same density map as the stars.
    pub(crate) fn lattice_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.lattice,
            "warp-sim integrator (lattice)",
            METRIC_WGSL,
            shader::lattice_environment,
            &[&p.frame_layout, &p.revision_layout],
        )
    }

    /// The integrator over the wormhole metric and its two skies, built on
    /// first use. Wormhole jobs bind the same density map as the stars.
    pub(crate) fn wormhole_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.wormhole,
            "warp-sim integrator (wormhole)",
            metric::wgsl::wormhole_metric_wgsl(),
            shader::wormhole_environment,
            &[&p.frame_layout, &p.revision_layout],
        )
    }

    /// The integrator over a black bounce, built on first use.
    pub(crate) fn black_bounce_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.black_bounce,
            "warp-sim integrator (black bounce)",
            metric::wgsl::black_bounce_metric_wgsl(),
            shader::wormhole_environment,
            &[&p.frame_layout, &p.revision_layout],
        )
    }

    /// The integrator over a wormhole that leads to a black hole, built on
    /// first use.
    pub(crate) fn wormhole_to_hole_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.wormhole_to_hole,
            "warp-sim integrator (wormhole to a black hole)",
            metric::wgsl::wormhole_to_hole_metric_wgsl(),
            shader::wormhole_environment,
            &[&p.frame_layout, &p.revision_layout],
        )
    }

    /// Linear-HDR post-processing pipelines for voyage star-sky scenes, built
    /// lazily on first use.
    pub(crate) fn voyage_post_pipelines(&self) -> &VoyagePostPipelines {
        self.pipelines
            .voyage_post
            .get_or_init(|| VoyagePostPipelines::new(&self.device))
    }

    /// The telescope view's blur and colour pipelines, built lazily on first
    /// use.
    pub(crate) fn telescope_pipelines(&self) -> &TelescopePipelines {
        self.pipelines
            .telescope
            .get_or_init(|| TelescopePipelines::new(&self.device))
    }

    /// The Milky Way's density map, filled on first use by a module of its
    /// own (`shader::density_map_source`), which compiles no integrator.
    pub(crate) fn density_map(&self) -> &wgpu::TextureView {
        let p = &self.pipelines;
        p.density_map.get_or_init(|| {
            let module = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("warp-sim density map"),
                    source: wgpu::ShaderSource::Wgsl(shader::density_map_source().into()),
                });
            fill_density_map(&self.device, &self.queue, p, &module)
        })
    }

    /// The metric probe harness's pipeline for `params`' metric, built on
    /// first use.
    pub(crate) fn probe_pipeline(&self, params: &SceneParams) -> &wgpu::ComputePipeline {
        let p = &self.pipelines;
        let (slot, metric) = if params.is_black_bounce() {
            (
                &p.probe_black_bounce,
                metric::wgsl::black_bounce_metric_wgsl(),
            )
        } else if params.entities[0].kind == metric::wgsl::ENTITY_WORMHOLE {
            (&p.probe_wormhole, metric::wgsl::wormhole_metric_wgsl())
        } else {
            (&p.probe, METRIC_WGSL)
        };
        slot.get_or_init(|| {
            let label = "warp-sim probe harness";
            let module = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(label),
                    source: wgpu::ShaderSource::Wgsl(shader::probe_source(metric).into()),
                });
            let layout = self
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &[Some(&p.probe_io_layout), Some(&p.probe_scene_layout)],
                    immediate_size: 0,
                });
            self.device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(shader::PROBE_METRIC),
                    layout: Some(&layout),
                    module: &module,
                    entry_point: Some(shader::PROBE_METRIC),
                    compilation_options: Default::default(),
                    cache: None,
                })
        })
    }

    /// The integrator over the desert environment, built on first use.
    pub(crate) fn desert_integrator(&self) -> &Integrator {
        let p = &self.pipelines;
        self.integrator(
            &p.desert,
            "warp-sim integrator (desert)",
            METRIC_WGSL,
            shader::desert_environment,
            &[&p.frame_layout, &p.revision_layout, &p.desert_layout],
        )
    }

    /// The sky's fixed tables, filled the first time a desert renders.
    pub(crate) fn atmosphere(&self) -> &Atmosphere {
        self.atmosphere
            .get_or_init(|| Atmosphere::new(&self.device, &self.queue))
    }

    /// `terrain`'s textures, uploaded the first time it renders.
    pub(crate) fn terrain(&self, terrain: &Arc<Terrain>) -> GpuTerrain {
        let mut kept = self.terrains.lock().unwrap_or_else(|e| e.into_inner());
        // A dropped terrain's textures: no job (so no pinned revision) holds
        // the terrain any more, so nothing binds them again.
        kept.retain(|(weak, gpu)| {
            let alive = weak.strong_count() > 0;
            if !alive {
                gpu.destroy();
            }
            alive
        });
        if let Some((_, gpu)) = kept
            .iter()
            .find(|(weak, _)| std::ptr::eq(weak.as_ptr(), Arc::as_ptr(terrain)))
        {
            return gpu.clone();
        }
        let gpu = GpuTerrain::upload(&self.device, &self.queue, terrain);
        kept.push((Arc::downgrade(terrain), gpu.clone()));
        gpu
    }

    /// The desert's plant-grid textures around `(cam_x, cam_y)`, baked on the
    /// GPU when the camera moves outside the cached grid or the terrain/seed/
    /// doors change.
    pub(crate) fn plants(
        &self,
        desert: &Desert,
        terrain: &GpuTerrain,
        camera: [f64; 3],
    ) -> (Arc<GpuPlants>, [i32; 4]) {
        {
            let guard = self.plants.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((key, gpu)) = guard.as_ref()
                && key.terrain.strong_count() > 0
                && std::ptr::eq(key.terrain.as_ptr(), Arc::as_ptr(&desert.terrain))
                && key.site == desert.site
                && key.seed == desert.seed
                && key.doors == desert.doors
                && plant_origin_covers(key.origin, camera[0], camera[1])
            {
                return (gpu.clone(), key.origin);
            }
        }
        let origin = snap_plant_origin(camera[0], camera[1]);
        if origin == crate::environment::UNBAKED_PLANT_ORIGIN {
            // Camera is outside the safe i32 cell range: fall back to procedural plants.
            #[allow(clippy::arc_with_non_send_sync)]
            return (Arc::new(GpuPlants::empty(&self.device)), origin);
        }
        let params = desert.params_with_plants(origin);
        let baker = self
            .pipelines
            .plant_bake
            .get_or_init(|| PlantBaker::new(&self.device));
        // Renderer is Send + Sync natively while wgpu::Texture is !Send on wasm32.
        #[allow(clippy::arc_with_non_send_sync)]
        let gpu = Arc::new(baker.bake(&self.device, &self.queue, &params, terrain));
        let key = PlantKey {
            terrain: Arc::downgrade(&desert.terrain),
            site: desert.site,
            seed: desert.seed,
            doors: desert.doors.clone(),
            origin,
        };
        *self.plants.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, gpu.clone()));
        (gpu, origin)
    }

    /// The adapter the device was created on.
    pub fn adapter(&self) -> &AdapterSummary {
        &self.adapter
    }

    /// The device's limits.
    pub fn limits(&self) -> wgpu::Limits {
        self.device.limits()
    }

    /// Configures `surface` (from the instance this renderer was created
    /// on) for `width`×`height` frames from a [`crate::Presenter`], in the
    /// format and alpha mode [`surface_choice`] picks from its capabilities.
    /// Returns the format the presenter must draw.
    pub fn configure_surface(
        &self,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
    ) -> Result<wgpu::TextureFormat, RenderError> {
        self.configure_surface_hdr(surface, width, height, false)
            .map(|(format, _)| format)
    }

    /// Like [`Self::configure_surface`], optionally requesting an extended-range
    /// HDR surface (`Rgba16Float` with [`wgpu::SurfaceColorSpace::ExtendedSrgb`])
    /// when `prefer_hdr` is true and the surface advertises it. Returns the
    /// chosen format and whether HDR extended range is active.
    pub fn configure_surface_hdr(
        &self,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
        prefer_hdr: bool,
    ) -> Result<(wgpu::TextureFormat, bool), RenderError> {
        let caps = surface.get_capabilities(&self.handle);
        let browser = self.handle.get_info().backend == wgpu::Backend::BrowserWebGpu;
        let (format, alpha_mode, color_space, hdr) =
            surface_choice_hdr(&caps, browser, prefer_hdr)?;
        self.scoped(|| {
            surface.configure(
                &self.device,
                &wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format,
                    width,
                    height,
                    present_mode: wgpu::PresentMode::Fifo,
                    desired_maximum_frame_latency: 2,
                    alpha_mode,
                    view_formats: vec![],
                    color_space,
                },
            );
            Ok((format, hdr))
        })
    }

    /// Destroys the device, as a driver reset or the browser would: every
    /// later call fails with the device-lost reason. For drills of the
    /// device-lost path (the live canvas's tests).
    pub fn destroy_device(&self) {
        self.device.destroy();
    }

    /// Fails once the device is lost, and once with an error wgpu reported
    /// outside every error scope since the previous check.
    pub fn check(&self) -> Result<(), RenderError> {
        if let Some(message) = &*self.lost.lock().unwrap_or_else(|e| e.into_inner()) {
            return Err(RenderError::Device(message.clone()));
        }
        match self.stray.lock().unwrap_or_else(|e| e.into_inner()).take() {
            Some(message) => Err(RenderError::Device(message)),
            None => Ok(()),
        }
    }

    /// Runs `work` in error scopes of its own: a validation, out-of-memory
    /// or internal error it causes fails this call, and with it the session
    /// it belongs to, without failing later sessions on the same renderer.
    /// Scopes are per thread, so threads sharing the renderer never see each
    /// other's errors.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn scoped<T>(
        &self,
        work: impl FnOnce() -> Result<T, RenderError>,
    ) -> Result<T, RenderError> {
        let scopes = [
            wgpu::ErrorFilter::Internal,
            wgpu::ErrorFilter::OutOfMemory,
            wgpu::ErrorFilter::Validation,
        ]
        .map(|filter| self.device.push_error_scope(filter));
        let result = work();
        let mut caught = None;
        // Popped in reverse order of pushing.
        for scope in scopes.into_iter().rev() {
            if let Some(err) = pollster::block_on(scope.pop()) {
                caught.get_or_insert(err);
            }
        }
        // A lost device makes every later call fail validation; its reason
        // says more than the follow-on error.
        if let Some(message) = &*self.lost.lock().unwrap_or_else(|e| e.into_inner()) {
            return Err(RenderError::Device(message.clone()));
        }
        match caught {
            Some(err) => Err(RenderError::Device(err.to_string())),
            None => result,
        }
    }

    /// In a browser an error scope resolves only on a later turn of the
    /// event loop, and nothing may block until it does: `work` runs without
    /// scopes, and an error it causes reaches the uncaptured-error handler,
    /// so the next [`Renderer::check`] (every call makes one) reports it.
    /// The live view stops at the first error, so an error reported a call
    /// late fails the same view.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn scoped<T>(
        &self,
        work: impl FnOnce() -> Result<T, RenderError>,
    ) -> Result<T, RenderError> {
        let result = work();
        self.check()?;
        result
    }

    pub(crate) fn encoder(&self) -> wgpu::CommandEncoder {
        self.device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("warp-sim"),
            })
    }

    /// Encodes `copy` into a fresh staging buffer of `bytes`, submits it,
    /// waits for the mapping and returns what `read` makes of the mapped
    /// bytes (read in place, not copied out first).
    pub(crate) fn read_via_staging<T>(
        &self,
        bytes: u64,
        copy: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Buffer),
        read: impl FnOnce(&[u8]) -> T,
    ) -> Result<T, RenderError> {
        let mut ring = StagingRing::new(&self.device, 1, bytes, "warp-sim readback");
        let slot = ring.acquire().expect("a fresh ring has a free slot");
        let mut encoder = self.encoder();
        copy(&mut encoder, ring.buffer(slot));
        let submission = self.queue.submit([encoder.finish()]);
        ring.submitted(slot, 0, bytes, submission.clone());
        self.wait_until(Some(submission), || ring.is_settled(slot))?;
        let mut read = Some(read);
        let mut out = None;
        ring.collect(|_, data| out = read.take().map(|read| read(data)))?;
        out.ok_or_else(|| RenderError::Device("a readback did not map".into()))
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
        blocking_allowed()?;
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

/// A density map's texture, `side` texels a face.
fn density_map_texture(device: &wgpu::Device, side: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("warp-sim density map"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 6,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DENSITY_MAP_FORMAT,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// The density map, filled by one compute pass of `module` (the density
/// map's own) the queue runs before any session's work.
fn fill_density_map(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &Pipelines,
    module: &wgpu::ShaderModule,
) -> wgpu::TextureView {
    let fill_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("warp-sim density map"),
        bind_group_layouts: &[Some(&pipelines.fill_density_layout)],
        immediate_size: 0,
    });
    let fill = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(shader::FILL_DENSITY_MAP),
        layout: Some(&fill_layout),
        module,
        entry_point: Some(shader::FILL_DENSITY_MAP),
        compilation_options: Default::default(),
        cache: None,
    });
    let texture = density_map_texture(device, DENSITY_MAP_SIZE);
    let view = array_view(&texture);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("warp-sim density map"),
        layout: &pipelines.fill_density_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 8,
            resource: wgpu::BindingResource::TextureView(&view),
        }],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("warp-sim density map"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("warp-sim density map"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&fill);
        pass.set_bind_group(0, &group, &[]);
        let texels = DENSITY_MAP_SIZE * DENSITY_MAP_SIZE;
        pass.dispatch_workgroups(texels.div_ceil(shader::WORKGROUP_SIZE), 6, 1);
    }
    queue.submit([encoder.finish()]);
    view
}

/// Fails in a browser: a call that blocks until the GPU finishes would never
/// return there (the device polls itself between turns of the event loop,
/// so a waiting loop spins and freezes the tab). Browser code steps a
/// session instead and presents it.
pub(crate) fn blocking_allowed() -> Result<(), RenderError> {
    if cfg!(target_arch = "wasm32") {
        return Err(RenderError::Unsupported(
            "this call blocks until the GPU finishes, which a browser cannot: step the session and present it instead".into(),
        ));
    }
    Ok(())
}

/// The format and alpha mode a surface is configured with, from the formats
/// and alpha modes it offers: the first non-sRGB format (the image holds
/// sRGB values already), and premultiplied alpha, so pixels not traced yet
/// let the page (the oracle's still under the live canvas) show through.
/// A browser canvas always supports premultiplied alpha (WebGPU's
/// `GPUCanvasAlphaMode`), although wgpu's WebGPU backend lists only
/// `Opaque`; elsewhere the first mode offered stands in when it is missing.
pub fn surface_choice(
    formats: &[wgpu::TextureFormat],
    alpha_modes: &[wgpu::CompositeAlphaMode],
    browser: bool,
) -> Result<(wgpu::TextureFormat, wgpu::CompositeAlphaMode), RenderError> {
    let format = formats
        .iter()
        .copied()
        .find(|f| !f.is_srgb())
        .ok_or_else(|| {
            RenderError::Device(format!("the surface offers only sRGB formats: {formats:?}"))
        })?;
    let premultiplied = wgpu::CompositeAlphaMode::PreMultiplied;
    let alpha_mode = if browser || alpha_modes.contains(&premultiplied) {
        premultiplied
    } else {
        alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto)
    };
    Ok((format, alpha_mode))
}

/// Like [`surface_choice`], selecting [`wgpu::TextureFormat::Rgba16Float`] with
/// [`wgpu::SurfaceColorSpace::ExtendedSrgb`] when `prefer_hdr` is true and the
/// surface advertises extended-range sRGB support (WebGPU `toneMapping:
/// { mode: "extended" }`). Values in `[0, 1]` stay identical to standard sRGB,
/// while values `> 1` emit HDR peak brightness and `< 0` unlock wider gamut.
pub fn surface_choice_hdr(
    caps: &wgpu::SurfaceCapabilities,
    browser: bool,
    prefer_hdr: bool,
) -> Result<
    (
        wgpu::TextureFormat,
        wgpu::CompositeAlphaMode,
        wgpu::SurfaceColorSpace,
        bool,
    ),
    RenderError,
> {
    if prefer_hdr
        && caps.format_capabilities.iter().any(|fc| {
            fc.format == wgpu::TextureFormat::Rgba16Float
                && fc
                    .color_spaces
                    .contains(wgpu::SurfaceColorSpaces::EXTENDED_SRGB)
        })
    {
        let premultiplied = wgpu::CompositeAlphaMode::PreMultiplied;
        let alpha_mode = if browser || caps.alpha_modes.contains(&premultiplied) {
            premultiplied
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };
        return Ok((
            wgpu::TextureFormat::Rgba16Float,
            alpha_mode,
            wgpu::SurfaceColorSpace::ExtendedSrgb,
            true,
        ));
    }
    let (format, alpha_mode) = surface_choice(&caps.formats, &caps.alpha_modes, browser)?;
    Ok((format, alpha_mode, wgpu::SurfaceColorSpace::Auto, false))
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    /// Each face of the shader's equi-angular cube map (`cube_point`): the
    /// axis it faces, its sign, and the axes of its u and v.
    const FACES: [(usize, f64, usize, usize); 6] = [
        (0, 1.0, 1, 2),
        (0, -1.0, 1, 2),
        (1, 1.0, 2, 0),
        (1, -1.0, 2, 0),
        (2, 1.0, 0, 1),
        (2, -1.0, 0, 1),
    ];

    /// The shader's `cube_direction`, in f64.
    fn cube_direction(face: usize, (u, v): (f64, f64)) -> [f64; 3] {
        let (axis, sign, a, b) = FACES[face];
        let mut d = [0.0; 3];
        d[axis] = sign;
        d[a] = ((2.0 * u - 1.0) * PI / 4.0).tan();
        d[b] = ((2.0 * v - 1.0) * PI / 4.0).tan();
        let n = d.iter().map(|c| c * c).sum::<f64>().sqrt();
        d.map(|c| c / n)
    }

    /// Where direction `d` lies on `face`, if it does (its edges included).
    fn uv_on(face: usize, d: [f64; 3]) -> Option<(f64, f64)> {
        let (axis, sign, a, b) = FACES[face];
        let m = sign * d[axis];
        let w = |c: f64| 0.5 * ((c / m).atan() * 4.0 / PI + 1.0);
        let (u, v) = (w(d[a]), w(d[b]));
        let inside = |x: f64| (-1e-9..=1.0 + 1e-9).contains(&x);
        (m > 0.0 && inside(u) && inside(v)).then_some((u, v))
    }

    /// The galactic pole of the shader's Milky Way (`GALACTIC_POLE`).
    const GALACTIC_POLE: [f64; 3] = [-0.54800342, 0.17934658, 0.81702329];

    // Value: protects=the density map the stars read holds the Milky Way's density, oriented on the galactic frame and continuous across the cube's edges, so faint stars follow the band with no seam where faces meet; fails_when=the fill pass does not run, writes texel centres at another uv than the lookup reads (half-texel, or n instead of n − 1), or the galaxy's frame or formula drifts from the glow's; why_new=the map is new (decision D1 B of the T14 review): before it every star evaluated the Milky Way's noise itself; seam=Renderer::create (the GPU fill), read back whole; no_claim=that the stars read the map at the right texel (gpu.rs the_faint_stars_follow_the_milky_way)
    #[test]
    fn the_density_map_is_the_milky_way_continuous_across_the_cube_edges() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let n = DENSITY_MAP_SIZE as usize;
        let row = 16 * DENSITY_MAP_SIZE;
        let texture = r.density_map().texture();
        let map: Vec<[f32; 4]> = r
            .read_via_staging(
                u64::from(row) * u64::from(DENSITY_MAP_SIZE) * 6,
                |encoder, buffer| {
                    encoder.copy_texture_to_buffer(
                        texture.as_image_copy(),
                        wgpu::TexelCopyBufferInfo {
                            buffer,
                            layout: wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(row),
                                rows_per_image: Some(DENSITY_MAP_SIZE),
                            },
                        },
                        texture.size(),
                    );
                },
                |bytes| bytemuck::cast_slice(bytes).to_vec(),
            )
            .expect("read the density map back");
        let at = |face: usize, (i, j): (usize, usize)| map[(face * n + j) * n + i][0];
        let last = (n - 1) as f64;
        let texel = |(i, j): (usize, usize)| (i as f64 / last, j as f64 / last);

        // Every texel on a face's edge holds the direction of a texel on the
        // neighbouring face's edge, and the same density.
        let (mut pairs, mut worst) = (0, 0.0f64);
        for face in 0..6 {
            for k in 0..n {
                for ij in [(k, 0), (k, n - 1), (0, k), (n - 1, k)] {
                    let d = cube_direction(face, texel(ij));
                    for other in (0..6).filter(|&f| f != face) {
                        let Some((u, v)) = uv_on(other, d) else {
                            continue;
                        };
                        let there = ((u * last).round() as usize, (v * last).round() as usize);
                        let (a, b) = (at(face, ij), at(other, there));
                        worst = worst.max(f64::from((a - b).abs() / a.abs().max(b.abs())));
                        pairs += 1;
                    }
                }
            }
        }
        assert!(pairs >= 12 * n * 2, "{pairs} edge pairs");
        assert!(worst < 1e-3, "the faces disagree at an edge by {worst}");

        // Towards the galactic poles only the sky's floor is left, 0.45;
        // the band is denser.
        let (mut pole, mut band) = (Vec::new(), Vec::new());
        for face in 0..6 {
            for j in 0..n {
                for i in 0..n {
                    let d = cube_direction(face, texel((i, j)));
                    let sin_b: f64 = d.iter().zip(GALACTIC_POLE).map(|(a, b)| a * b).sum();
                    let value = f64::from(at(face, (i, j)));
                    if sin_b.abs() > 70f64.to_radians().sin() {
                        pole.push(value);
                    } else if sin_b.abs() < 2f64.to_radians().sin() {
                        band.push(value);
                    }
                }
            }
        }
        assert!(
            pole.iter().all(|v| (v - 0.45).abs() < 1e-3),
            "the poles' density is not the floor"
        );
        band.sort_by(f64::total_cmp);
        let band_mean = band.iter().sum::<f64>() / band.len() as f64;
        let densest = band[band.len() * 9 / 10];
        eprintln!(
            "density map: band mean {band_mean:.3}, 90th percentile {densest:.3}, poles 0.45, edges agree to {worst:.1e}"
        );
        assert!(band_mean > 0.55, "the band's mean density is {band_mean}");
        assert!(densest > 0.9, "the band's 90th percentile is {densest}");
    }

    // Value: protects=each star reads the density map at its own face and place, so the faint stars crowd into the Milky Way where the map says; fails_when=the lookup reads another face, transposes u and v, or mirrors one of them; why_new=the map is new (decision D1 B of the T14 review), and the map's own test reads it back without the lookup; seam=the density map, overwritten with a pattern on a renderer of the test's own; no_claim=that the map holds the Milky Way (the test above)
    /// With a density map that is zero everywhere but the quarter of face +x
    /// where u > 1/2 (towards +y) and v > 1/2 (towards +z), a view along +x
    /// shows the faint stars only in that quarter, the image's top left (its
    /// right is −y, its top +z): the bright stars, which ignore the density,
    /// are all the other quarters keep.
    #[test]
    fn the_stars_read_the_density_map_where_they_lie() {
        use crate::{CameraRays, GpuJob, GpuSettings, SessionOptions, Sky};

        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let n = DENSITY_MAP_SIZE as usize;
        let mut map = vec![[0f32; 4]; 6 * n * n];
        for j in n / 2..n {
            for i in n / 2..n {
                map[j * n + i][0] = 3.0;
            }
        }
        let texture = r.density_map().texture();
        r.queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&map),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(16 * DENSITY_MAP_SIZE),
                rows_per_image: Some(DENSITY_MAP_SIZE),
            },
            texture.size(),
        );
        let size = 200;
        let job = GpuJob {
            metric: metric::Analytic::Minkowski,
            camera: CameraRays {
                position: [0.0, 0.0, 0.0, 0.0],
                u: [1.0, 0.0, 0.0, 0.0],
                forward: [0.0, 1.0, 0.0, 0.0],
                right: [0.0, 0.0, -1.0, 0.0],
                up: [0.0, 0.0, 0.0, 1.0],
                tan_half_fov: 10f64.to_radians().tan(),
                aspect: 1.0,
                width: size,
                height: size,
            },
            r_sky: 1e4,
            sky: Sky::Stars,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon: None,
            capture_delta: 0.01,
            length_unit: 1.0,
            revision: [9; 32],
            settings: GpuSettings::default(),
        };
        let rgba = r
            .render(&job, SessionOptions::default(), |_| {})
            .expect("render")
            .rgba;
        // Stars: pixels brighter than their eight neighbours, by green.
        let size = size as usize;
        let green = |x: usize, y: usize| rgba[4 * (y * size + x) + 1];
        // Stars per quarter of the image: top left, top right, bottom left,
        // bottom right.
        let mut quarters = [0; 4];
        for y in 1..size - 1 {
            for x in 1..size - 1 {
                let v = green(x, y);
                let peak = (0..3).all(|dy| {
                    (0..3).all(|dx| (dx, dy) == (1, 1) || green(x + dx - 1, y + dy - 1) < v)
                });
                if peak && v >= 8 {
                    quarters[usize::from(x >= size / 2) + 2 * usize::from(y >= size / 2)] += 1;
                }
            }
        }
        eprintln!(
            "stars per quarter (top left, top right, bottom left, bottom right): {quarters:?}"
        );
        let others = quarters[1..].iter().copied().max().unwrap_or(0);
        assert!(
            quarters[0] > 4 * others.max(10),
            "{quarters:?}: the dense quarter is the top left"
        );
    }

    // Value: protects=a page's device builds no pipeline, a desert's session builds only the desert's integrator (Demo 6 never compiles the black-hole scenes' integrator, their star map or the metric probe: 869 ms of every start on a cold shader cache, docs/performance.md), and stars built after a desert on the same renderer draw what a fresh renderer's do; fails_when=Renderer::create or Pipelines::new builds a pipeline again, a desert's session by day binds the density map instead of the stand-in, one at night builds the stars' integrator to fill it, or stars built after a desert read an unfilled map or the stand-in; why_new=the pipelines are built on first use since this branch, and every image test passes whether or not a pipeline was built early; seam=none (the pipelines' cells, read in the crate); no_claim=the compile times (docs/performance.md measures them)
    /// A fresh renderer builds no pipeline; a desert builds only its own (at
    /// night also the density map, not the stars' integrator); the stars,
    /// built after it, draw as on a fresh renderer.
    #[test]
    fn a_desert_builds_only_its_own_pipelines() {
        use crate::environment::{Desert, Layer, Site, sun_direction};
        use crate::{CameraRays, GpuJob, SessionOptions, Sky};

        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        // Whether the stars', the desert's and the probe's pipelines exist.
        let built = |r: &Renderer| {
            let p = &r.pipelines;
            [
                p.stars.get().is_some(),
                p.desert.get().is_some(),
                p.probe.get().is_some(),
                p.density_map.get().is_some(),
            ]
        };
        assert_eq!(built(&r), [false; 4], "built with the device");

        // Ten metres above flat ground, looking down at 53°.
        let base = crate::job::tests::job();
        let layer = Layer {
            west: -500.0,
            north: 500.0,
            cell: 1000.0,
            columns: 2,
            rows: 2,
            heights: vec![0.0; 4],
        };
        let ground = GpuJob {
            metric: metric::Analytic::Minkowski,
            camera: CameraRays {
                position: [0.0, 0.0, -30.0, 10.0],
                forward: [0.0, 0.0, 0.6, -0.8],
                up: [0.0, 0.0, 0.8, 0.6],
                ..base.camera.clone()
            },
            desert: Some(Desert {
                site: Site::Papoose,
                terrain: Arc::new(Terrain::new(vec![layer], 0.0)),
                sun: sun_direction(35.0, 220.0),
                hull: None,
                seed: 1,
                doors: None,
                doors_open: false,
                altitude: 1000.0,
                samples: 1,
            }),
            ..base.clone()
        };
        let options = SessionOptions {
            read_diagnostics: false,
            ..Default::default()
        };
        r.render(&ground, options.clone(), |_| {})
            .expect("the desert");
        assert_eq!(built(&r), [false, true, false, false], "after the desert");
        // At night the desert shows the stars: it fills their density map,
        // and builds no stars' integrator for it.
        let mut night = ground.clone();
        night.desert.as_mut().unwrap().sun = sun_direction(-30.0, 220.0);
        r.render(&night, options.clone(), |_| {})
            .expect("the desert at night");
        assert_eq!(built(&r), [false, true, false, true], "after the night");

        // Along the Milky Way, whose faint stars the density map places
        // (with the map zeroed, 5067 bytes of this picture differ): from the
        // renderer that drew the desert first as from a fresh one.
        let (fx, fy) = (0.310, 0.951);
        let sky = GpuJob {
            metric: metric::Analytic::Minkowski,
            camera: CameraRays {
                position: [0.0; 4],
                forward: [0.0, fx, fy, 0.0],
                right: [0.0, fy, -fx, 0.0],
                up: [0.0, 0.0, 0.0, 1.0],
                tan_half_fov: 20f64.to_radians().tan(),
                aspect: 1.0,
                width: 128,
                height: 128,
                ..base.camera
            },
            sky: Sky::Stars,
            ..base
        };
        let after = r.render(&sky, options.clone(), |_| {}).expect("the stars");
        assert_eq!(built(&r), [true, true, false, true], "after the stars");
        let fresh = crate::present::tests::renderer()
            .expect("a second renderer")
            .render(&sky, options, |_| {})
            .expect("the stars");
        assert_eq!(after.rgba, fresh.rgba);
    }

    // Value: protects=Renderer::plants builds PlantBaker lazily on first desert bake, reuses the cached Arc<GpuPlants> while the camera stays within plant_origin_covers (including when doors_open toggles), and invalidates/re-bakes whenever the camera moves past the margin or site, seed, doors, or terrain changes; fails_when=any PlantKey field stops invalidating the cache (stale plants after switching Papoose/Arizona, changing seed, toggling doors, or walking >95 m) or the cache always misses and re-bakes every frame; why_new=no existing test verifies Renderer::plants cache reuse vs invalidation or PlantBaker lazy initialization; seam=none; no_claim=plant geometry accuracy (probe.rs)
    #[test]
    fn plant_grid_cache_reuses_within_margin_and_invalidates_on_key_changes() {
        use crate::environment::{Desert, DoorRow, Layer, Site, sun_direction};

        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        assert!(
            r.pipelines.plant_bake.get().is_none(),
            "plant_bake pipeline must stay unbuilt before first desert bake"
        );
        let make_terrain = || {
            Arc::new(Terrain::new(
                vec![Layer {
                    west: -500.0,
                    north: 500.0,
                    cell: 100.0,
                    columns: 11,
                    rows: 11,
                    heights: vec![0.0; 121],
                }],
                0.0,
            ))
        };
        let terrain_a = make_terrain();
        let gpu_a = r.terrain(&terrain_a);
        let base = Desert {
            site: Site::Papoose,
            terrain: terrain_a.clone(),
            sun: sun_direction(35.0, 220.0),
            hull: None,
            seed: 1,
            doors: None,
            doors_open: false,
            altitude: 1000.0,
            samples: 1,
        };

        let (p0, o0) = r.plants(&base, &gpu_a, [0.0, 0.0, 2.0]);
        assert!(r.pipelines.plant_bake.get().is_some());

        // Camera move within the 95 m shrub margin reuses the exact cached Arc and origin.
        let (p_near, o_near) = r.plants(&base, &gpu_a, [40.0, -30.0, 2.0]);
        assert!(
            Arc::ptr_eq(&p0, &p_near),
            "expected cache hit within margin"
        );
        assert_eq!(o0, o_near);

        // Camera move past the 95 m shrub margin invalidates and re-bakes at a new origin.
        let (p_far, o_far) = r.plants(&base, &gpu_a, [120.0, 0.0, 2.0]);
        assert!(!Arc::ptr_eq(&p0, &p_far), "expected re-bake outside margin");
        assert_ne!(o0, o_far);

        // Site change invalidates even at the same camera position.
        let arizona = Desert {
            site: Site::Arizona,
            ..base.clone()
        };
        let (p_az, _) = r.plants(&arizona, &gpu_a, [120.0, 0.0, 2.0]);
        assert!(
            !Arc::ptr_eq(&p_far, &p_az),
            "expected re-bake on site change"
        );

        // Seed change invalidates.
        let seed2 = Desert {
            seed: 2,
            ..arizona.clone()
        };
        let (p_seed, _) = r.plants(&seed2, &gpu_a, [120.0, 0.0, 2.0]);
        assert!(
            !Arc::ptr_eq(&p_az, &p_seed),
            "expected re-bake on seed change"
        );

        // Adding doors invalidates, while toggling doors_open (same exclusion zone) reuses cache.
        let with_doors = Desert {
            doors: Some(DoorRow::papoose()),
            ..seed2.clone()
        };
        let (p_doors, _) = r.plants(&with_doors, &gpu_a, [120.0, 0.0, 2.0]);
        assert!(
            !Arc::ptr_eq(&p_seed, &p_doors),
            "expected re-bake when doors added"
        );
        let doors_open = Desert {
            doors_open: true,
            ..with_doors.clone()
        };
        let (p_doors_open, _) = r.plants(&doors_open, &gpu_a, [120.0, 0.0, 2.0]);
        assert!(
            Arc::ptr_eq(&p_doors, &p_doors_open),
            "toggling doors_open keeps the same plant exclusion footprint"
        );

        // A different Terrain allocation invalidates (PlantKey keeps a Weak to the baked one).
        let terrain_b = make_terrain();
        let gpu_b = r.terrain(&terrain_b);
        let other_terrain = Desert {
            terrain: terrain_b,
            ..doors_open
        };
        let (p_tb, _) = r.plants(&other_terrain, &gpu_b, [120.0, 0.0, 2.0]);
        assert!(
            !Arc::ptr_eq(&p_doors_open, &p_tb),
            "expected re-bake on new terrain"
        );
    }

    // Value: protects=the live canvas is configured with premultiplied alpha in a browser, so untraced pixels show the oracle's still instead of black, and with a non-sRGB format everywhere; fails_when=the choice goes back to trusting the listed alpha modes (wgpu's WebGPU backend lists only Opaque), or picks an sRGB format and the presenter's sRGB values are encoded twice; why_new=red-team review: the browser test compares pixels only once every ray is traced, when alpha no longer matters; seam=surface_choice (pure); no_claim=what a browser does with the configuration
    #[test]
    fn surfaces_take_a_non_srgb_format_and_premultiplied_alpha() {
        use wgpu::{CompositeAlphaMode as A, TextureFormat as F};
        let srgb_first = [F::Bgra8UnormSrgb, F::Bgra8Unorm];
        // wgpu's WebGPU backend: only Opaque listed, premultiplied chosen.
        assert_eq!(
            surface_choice(&srgb_first, &[A::Opaque], true).unwrap(),
            (F::Bgra8Unorm, A::PreMultiplied)
        );
        assert_eq!(
            surface_choice(&srgb_first, &[A::Opaque, A::PreMultiplied], false).unwrap(),
            (F::Bgra8Unorm, A::PreMultiplied)
        );
        // A native surface without premultiplied alpha keeps its first mode.
        assert_eq!(
            surface_choice(&[F::Rgba8Unorm], &[A::PostMultiplied, A::Opaque], false).unwrap(),
            (F::Rgba8Unorm, A::PostMultiplied)
        );
        assert_eq!(
            surface_choice(&[F::Rgba8Unorm], &[], false).unwrap().1,
            A::Auto
        );
        assert!(matches!(
            surface_choice(&[F::Bgra8UnormSrgb], &[A::Opaque], true),
            Err(RenderError::Device(_))
        ));
    }

    #[test]
    fn hdr_surface_choice_selects_extended_srgb_fp16_when_available() {
        use wgpu::{
            CompositeAlphaMode as A, SurfaceCapabilities, SurfaceColorSpace as CS,
            SurfaceColorSpaces as CSFlags, SurfaceFormatCapabilities as FC, TextureFormat as F,
        };
        let caps = SurfaceCapabilities {
            formats: vec![F::Bgra8Unorm, F::Rgba16Float],
            format_capabilities: vec![
                FC {
                    format: F::Bgra8Unorm,
                    color_spaces: CSFlags::SRGB,
                },
                FC {
                    format: F::Rgba16Float,
                    color_spaces: CSFlags::SRGB | CSFlags::EXTENDED_SRGB,
                },
            ],
            present_modes: vec![],
            alpha_modes: vec![A::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
        };
        assert_eq!(
            surface_choice_hdr(&caps, true, true).unwrap(),
            (F::Rgba16Float, A::PreMultiplied, CS::ExtendedSrgb, true)
        );
        assert_eq!(
            surface_choice_hdr(&caps, true, false).unwrap(),
            (F::Bgra8Unorm, A::PreMultiplied, CS::Auto, false)
        );
    }

    // Value: protects=surface_choice_hdr falls back to SDR when EXTENDED_SRGB is absent, selects native alpha modes cleanly, and errors on sRGB-only surfaces; fails_when=surface_choice_hdr picks Rgba16Float without EXTENDED_SRGB, ignores native alpha modes, or panics when no non-sRGB fallback exists; why_new=existing hdr_surface_choice test covers only browser happy path with EXTENDED_SRGB present; seam=none; no_claim=real browser WebGPU canvas toneMapping negotiation
    #[test]
    fn hdr_surface_choice_falls_back_to_sdr_and_respects_alpha_modes() {
        use wgpu::{
            CompositeAlphaMode as A, SurfaceCapabilities, SurfaceColorSpace as CS,
            SurfaceColorSpaces as CSFlags, SurfaceFormatCapabilities as FC, TextureFormat as F,
        };
        // Rgba16Float present without EXTENDED_SRGB must fall back to SDR.
        let sdr_only_fp16 = SurfaceCapabilities {
            formats: vec![F::Bgra8Unorm, F::Rgba16Float],
            format_capabilities: vec![FC {
                format: F::Rgba16Float,
                color_spaces: CSFlags::SRGB,
            }],
            present_modes: vec![],
            alpha_modes: vec![A::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
        };
        assert_eq!(
            surface_choice_hdr(&sdr_only_fp16, true, true).unwrap(),
            (F::Bgra8Unorm, A::PreMultiplied, CS::Auto, false)
        );

        // Empty format_capabilities falls back to SDR surface_choice.
        let no_caps = SurfaceCapabilities {
            formats: vec![F::Bgra8Unorm, F::Rgba16Float],
            format_capabilities: vec![],
            present_modes: vec![],
            alpha_modes: vec![A::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
        };
        assert_eq!(
            surface_choice_hdr(&no_caps, false, true).unwrap(),
            (F::Bgra8Unorm, A::Opaque, CS::Auto, false)
        );

        // Native (browser=false) HDR honors PreMultiplied, else first offered, else Auto.
        let hdr_native = |alpha_modes: Vec<A>| SurfaceCapabilities {
            formats: vec![F::Bgra8Unorm, F::Rgba16Float],
            format_capabilities: vec![FC {
                format: F::Rgba16Float,
                color_spaces: CSFlags::EXTENDED_SRGB,
            }],
            present_modes: vec![],
            alpha_modes,
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
        };
        assert_eq!(
            surface_choice_hdr(&hdr_native(vec![A::Opaque, A::PreMultiplied]), false, true)
                .unwrap(),
            (F::Rgba16Float, A::PreMultiplied, CS::ExtendedSrgb, true)
        );
        assert_eq!(
            surface_choice_hdr(&hdr_native(vec![A::PostMultiplied, A::Opaque]), false, true)
                .unwrap(),
            (F::Rgba16Float, A::PostMultiplied, CS::ExtendedSrgb, true)
        );
        assert_eq!(
            surface_choice_hdr(&hdr_native(vec![]), false, true).unwrap(),
            (F::Rgba16Float, A::Auto, CS::ExtendedSrgb, true)
        );

        // No HDR support and only sRGB formats propagates RenderError::Device.
        let only_srgb = SurfaceCapabilities {
            formats: vec![F::Bgra8UnormSrgb],
            format_capabilities: vec![],
            present_modes: vec![],
            alpha_modes: vec![A::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
        };
        assert!(matches!(
            surface_choice_hdr(&only_srgb, true, true),
            Err(RenderError::Device(_))
        ));
    }

    // Value: protects=the renderer's clones (a Session and a Presenter hold one each) share the device's lost and stray slots: a stray error is reported once, to the first clone that checks, and a lost device fails every clone, every time; fails_when=a clone copies the slots instead of sharing them, so a Session made before the loss keeps stepping, or a stray error is reported once per clone; why_new=state-machines review (the check-via-clone cells were untested); seam=Renderer::check; no_claim=wasm32's uncaptured-error delivery
    #[test]
    fn clones_share_the_lost_and_stray_errors() {
        if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
            return;
        }
        let r = Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU");
        let clone = r.clone();
        invalid_buffer(&r);
        assert!(matches!(clone.check(), Err(RenderError::Device(_))));
        r.check()
            .expect("the stray error was reported to the clone");
        // Scoped work on a native device keeps its own result.
        invalid_buffer(&r);
        assert_eq!(r.scoped(|| Ok(1)), Ok(1));
        assert!(
            r.check().is_err(),
            "the stray error waits for the next check"
        );

        r.destroy_device();
        let _ = r.device.poll(wgpu::PollType::wait_indefinitely());
        for renderer in [&r, &clone, &r] {
            assert!(
                matches!(renderer.check(), Err(RenderError::Device(m)) if m.contains("device lost")),
                "{:?}",
                renderer.check()
            );
        }
    }

    /// A buffer wgpu rejects: MAP_READ only combines with COPY_DST.
    fn invalid_buffer(r: &Renderer) {
        let _ = r.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("invalid"),
            size: 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
    }

    // Value: protects=a GPU error fails the call that caused it and leaves the renderer usable, and an unscoped error fails one check instead of every later one; fails_when=errors go back to one sticky slot, or scoped work leaks its errors to the uncaptured handler; why_new=decision D5 B gives each session its own error scopes, and no public call can provoke a validation error on purpose; seam=Renderer::scoped; no_claim=device loss (a_lost_device_fails_every_later_call_with_its_reason)
    #[test]
    fn errors_fail_only_their_own_call() {
        if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
            return;
        }
        // Its own Renderer: the unscoped error below must not reach the
        // shared one other tests use.
        let r = Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU");
        let scoped = r.scoped(|| {
            invalid_buffer(&r);
            Ok(())
        });
        assert!(matches!(scoped, Err(RenderError::Device(_))), "{scoped:?}");
        r.check().expect("a scoped error stays in its scope");
        assert_eq!(r.scoped(|| Ok(7)), Ok(7));

        invalid_buffer(&r);
        assert!(matches!(r.check(), Err(RenderError::Device(_))));
        r.check().expect("an unscoped error is reported once");
        let params = crate::job::tests::job().scene_params();
        let probe = r.probe_metric(&params, &[([0.0, 10.0, 0.0, 0.0], [1.0, -1.0, 0.0, 0.0])]);
        assert!(probe.is_ok(), "{probe:?}");
    }

    // Value: protects=device loss stays sticky and names itself: after the device is lost, check() and every later call (a new session, a metric probe) fail with the device-lost reason, not a follow-on validation error; fails_when=the lost slot is cleared like the stray one, or scoped() reports the follow-on error first; why_new=cycle-2 state-machines review (the device-lost cells were untested); seam=none; no_claim=a real driver reset
    #[test]
    fn a_lost_device_fails_every_later_call_with_its_reason() {
        if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
            return;
        }
        let r = Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU");
        r.device.destroy();
        let _ = r.device.poll(wgpu::PollType::wait_indefinitely());
        let lost = |result: Result<(), RenderError>| match result {
            Err(RenderError::Device(message)) => message.contains("device lost"),
            _ => false,
        };
        assert!(lost(r.check()), "{:?}", r.check());
        assert!(lost(r.check()), "sticky");
        let job = crate::job::tests::job();
        assert!(lost(r.session(&job, Default::default()).map(|_| ())));
        let params = job.scene_params();
        let probe = r.probe_metric(&params, &[([0.0, 10.0, 0.0, 0.0], [1.0, -1.0, 0.0, 0.0])]);
        assert!(lost(probe.map(|_| ())));
    }

    /// The shader's `cube_point`: the face a direction lies on, with the
    /// same tie-breaking (x before y before z), and its uv there.
    fn cube_point(d: [f64; 3]) -> (usize, (f64, f64)) {
        let a = d.map(f64::abs);
        let face = if a[0] >= a[1] && a[0] >= a[2] {
            usize::from(d[0] <= 0.0)
        } else if a[1] >= a[2] {
            2 + usize::from(d[1] <= 0.0)
        } else {
            4 + usize::from(d[2] <= 0.0)
        };
        (face, uv_on(face, d).expect("a direction lies on its face"))
    }

    /// `star_cells` in f64: the cells whose stars can light a pixel in cell
    /// `own` of `face`, one deep, each once.
    fn star_cells(face: usize, own: (i64, i64), n: i64) -> Vec<[u32; 3]> {
        let mut near: Vec<[u32; 3]> = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (x, y) = (own.0 + dx, own.1 + dy);
                let key = if (0..n).contains(&x) && (0..n).contains(&y) {
                    [face as u32, x as u32, y as u32]
                } else {
                    let uv = ((x as f64 + 0.5) / n as f64, (y as f64 + 0.5) / n as f64);
                    let (f, (u, v)) = cube_point(cube_direction(face, uv));
                    let cell = |w: f64| ((w * n as f64).floor() as i64).min(n - 1) as u32;
                    [f as u32, cell(u), cell(v)]
                };
                if !near.contains(&key) {
                    near.push(key);
                }
            }
        }
        near
    }

    // Value: protects=each star near a pixel is summed once wherever the pixel lies: the cells its stars come from (star_cells) are the pixel's own, its neighbours on the face, and across a cube edge the next face's cells, each once, so near a corner the cell two neighbours beyond the edges both fall in is not counted twice (a star there would shine twice as bright on one side of the edge); fails_when=the dedupe in star_cells goes (a face corner then sums nine cells, one twice) or the cells across an edge are taken on the wrong face; why_new=testing review, T14 fourth pass (deleting the dedupe passed every render test; a star near a corner is too rare for an image test); seam=a test entry point appended to the integrator module calls star_cells for chosen cells; no_claim=the stars' light itself
    #[test]
    fn the_stars_near_a_pixel_come_from_each_cell_once() {
        use wgpu::util::DeviceExt;

        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let entry = r#"
@group(0) @binding(20) var<storage, read> star_cell_cases: array<vec4f>;
@group(0) @binding(21) var<storage, read_write> star_cell_out: array<vec4u>;

@compute @workgroup_size(1)
fn test_star_cells(@builtin(global_invocation_id) gid: vec3u) {
    let probe = star_cell_cases[gid.x];
    let near = star_cells(u32(probe.x), probe.yz, probe.w, 1);
    star_cell_out[10u * gid.x] = vec4u(near.count, 0u, 0u, 0u);
    for (var k = 0u; k < 9u; k++) {
        star_cell_out[10u * gid.x + 1u + k] = vec4u(near.cells[k], 0u);
    }
}
"#;
        // Every face; each one's corners, an edge's middle and an inside
        // cell, on faces of 1, 2, 5 and 16 cells a side.
        let mut cases: Vec<(usize, (i64, i64), i64)> = Vec::new();
        for face in 0..6 {
            cases.push((face, (0, 0), 1));
            for n in [2, 5, 16] {
                let last = n - 1;
                for own in [
                    (0, 0),
                    (last, 0),
                    (0, last),
                    (last, last),
                    (n / 2, 0),
                    (n / 2, n / 2),
                ] {
                    cases.push((face, own, n));
                }
            }
        }
        let input: Vec<[f32; 4]> = cases
            .iter()
            .map(|&(face, (x, y), n)| [face as f32, x as f32, y as f32, n as f32])
            .collect();
        let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = r.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim star_cells test"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "{}\n{entry}",
                    shader::integrator_source(METRIC_WGSL, &shader::stars_environment())
                )
                .into(),
            ),
        });
        let pipeline = r
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("warp-sim star_cells test"),
                layout: None,
                module: &module,
                entry_point: Some("test_star_cells"),
                compilation_options: Default::default(),
                cache: None,
            });
        if let Some(err) = pollster::block_on(scope.pop()) {
            panic!("the test entry point: {err}");
        }
        let cases_buffer = r
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("warp-sim star_cells cases"),
                contents: bytemuck::cast_slice(&input),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let out_bytes = (cases.len() * 10 * 16) as u64;
        let out = r.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("warp-sim star_cells out"),
            size: out_bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let group = r.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warp-sim star_cells test"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 20,
                    resource: cases_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 21,
                    resource: out.as_entire_binding(),
                },
            ],
        });
        let words: Vec<u32> = r
            .read_via_staging(
                out_bytes,
                |encoder, buffer| {
                    {
                        let mut pass = encoder.begin_compute_pass(&Default::default());
                        pass.set_pipeline(&pipeline);
                        pass.set_bind_group(0, &group, &[]);
                        pass.dispatch_workgroups(cases.len() as u32, 1, 1);
                    }
                    encoder.copy_buffer_to_buffer(&out, 0, buffer, 0, out_bytes);
                },
                |bytes| bytemuck::cast_slice(bytes).to_vec(),
            )
            .expect("run star_cells");
        for (i, &(face, own, n)) in cases.iter().enumerate() {
            let at = |k: usize| &words[4 * (10 * i + k)..4 * (10 * i + k) + 4];
            let count = at(0)[0] as usize;
            let gpu: Vec<[u32; 3]> = (0..count)
                .map(|k| at(1 + k)[..3].try_into().unwrap())
                .collect();
            let what = format!("face {face}, cell {own:?} of {n}");
            let corner = (own.0 == 0 || own.0 == n - 1) && (own.1 == 0 || own.1 == n - 1);
            // A face corner sums its eight cells, the one beyond the corner
            // falling in a neighbour's cell; a one-cell face its own and the
            // four faces around it.
            let expected = match n {
                1 => 5,
                _ if corner => 8,
                _ => 9,
            };
            assert_eq!(count, expected, "{what}: {gpu:?}");
            // As sets: on a face of one cell the neighbours lie at tan(±π/2),
            // where f32 and f64 round to opposite signs, so the order differs.
            let (mut gpu, mut cpu) = (gpu, star_cells(face, own, n));
            gpu.sort_unstable();
            cpu.sort_unstable();
            assert_eq!(gpu, cpu, "{what}");
        }
    }
}
