//! Hillaire's sky tables on the GPU (`shaders/atmosphere.wgsl`,
//! `shaders/atmosphere_luts.wgsl`; doi:10.1111/cgf.14050): the
//! transmittance and multi-scattering tables, filled once per renderer when
//! the first desert renders, and a sky-view table for each revision, which
//! depends on the sun and the camera's height.
//!
//! ```text
//!   transmittance (256 × 64) ──► multi-scattering (32 × 32)
//!            │                         │
//!            └────────┬────────────────┘
//!                     ▼
//!   per revision: sky view (192 × 108) from the sun and the camera's height
//!                     │
//!   the integrator: env_sky reads the sky view; env_shade marches the haze
//!   in front of a surface through the transmittance and multi-scattering
//! ```

use std::num::NonZeroU64;

use wgpu::util::DeviceExt;

use crate::shader;

/// Texels of the tables (WGSL `TRANSMITTANCE_SIZE`, `MULTI_SCATTERING_SIZE`,
/// `SKY_VIEW_SIZE`).
pub const TRANSMITTANCE_SIZE: [u32; 2] = [256, 64];
pub const MULTI_SCATTERING_SIZE: u32 = 32;
pub const SKY_VIEW_SIZE: [u32; 2] = [192, 108];

/// The planet's radius, km (WGSL `ATMO_BOTTOM`).
pub const ATMO_BOTTOM_KM: f64 = super::PLANET_RADIUS / 1000.0;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The sky-view pass's parameters, mirroring WGSL `SkyViewParams`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct SkyViewParams {
    pub sun: [f32; 4],
    pub camera_r: f32,
    pub _pad: [f32; 3],
}

/// The atmosphere's fixed tables and the passes that fill the sky view.
pub(crate) struct Atmosphere {
    pub transmittance: wgpu::TextureView,
    pub multi: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    sky_view: wgpu::ComputePipeline,
}

fn table(device: &wgpu::Device, label: &str, [width, height]: [u32; 2]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

impl Atmosphere {
    /// Builds the passes and fills the transmittance and multi-scattering
    /// tables (submitted now, ahead of any work that reads them).
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let sampled = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim atmosphere tables"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
                entry(1, sampled),
                entry(2, sampled),
                entry(
                    3,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    4,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<SkyViewParams>() as u64),
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim atmosphere tables"),
            source: wgpu::ShaderSource::Wgsl(shader::atmosphere_luts_source().into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("warp-sim atmosphere tables"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("warp-sim atmosphere"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let transmittance = table(device, "warp-sim transmittance", TRANSMITTANCE_SIZE);
        let multi = table(
            device,
            "warp-sim multi-scattering",
            [MULTI_SCATTERING_SIZE; 2],
        );
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let atmosphere = Self {
            transmittance: view(&transmittance),
            multi: view(&multi),
            sampler,
            layout,
            sky_view: pipeline(shader::SKY_VIEW_LUT),
        };
        // The transmittance pass reads no table; the multi-scattering pass
        // reads the transmittance (a dummy stands in for itself).
        let dummy_table = table(device, "warp-sim atmosphere dummy", [1, 1]);
        let dummy = view(&dummy_table);
        let mut params = Vec::new();
        let mut encoder = device.create_command_encoder(&Default::default());
        for (entry, out, size, multi_in) in [
            (
                shader::TRANSMITTANCE_LUT,
                &atmosphere.transmittance,
                TRANSMITTANCE_SIZE,
                &dummy,
            ),
            (
                shader::MULTI_SCATTERING_LUT,
                &atmosphere.multi,
                [MULTI_SCATTERING_SIZE; 2],
                &dummy,
            ),
        ] {
            let (group, buffer) = atmosphere.group(
                device,
                out,
                multi_in,
                &SkyViewParams::default(),
                entry == shader::TRANSMITTANCE_LUT,
            );
            params.push(buffer);
            let pipeline = pipeline(entry);
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(size[0].div_ceil(8), size[1].div_ceil(8), 1);
        }
        queue.submit([encoder.finish()]);
        // Freed now (wgpu's WebGPU backend frees nothing on drop); the
        // submitted passes still finish.
        dummy_table.destroy();
        params.iter().for_each(wgpu::Buffer::destroy);
        atmosphere
    }

    /// The tables' bind group writing `out`, reading the transmittance (a
    /// dummy while it is `out` itself) and `multi`, and the buffer holding
    /// its `params`, for the caller to destroy once the pass is submitted.
    fn group(
        &self,
        device: &wgpu::Device,
        out: &wgpu::TextureView,
        multi: &wgpu::TextureView,
        params: &SkyViewParams,
        filling_transmittance: bool,
    ) -> (wgpu::BindGroup, wgpu::Buffer) {
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("warp-sim sky view"),
            contents: bytemuck::bytes_of(params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let transmittance = if filling_transmittance {
            multi
        } else {
            &self.transmittance
        };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warp-sim atmosphere tables"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(out),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(transmittance),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(multi),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        (group, params)
    }

    /// A sky-view table for the sun along the unit `sun` (scene frame, z
    /// up) seen from `camera_r` km from the planet's centre, filled by work
    /// submitted now, and its view. The caller destroys the texture when
    /// the revision it belongs to is released.
    pub(crate) fn sky_view(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sun: [f64; 3],
        camera_r: f64,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = table(device, "warp-sim sky view", SKY_VIEW_SIZE);
        let out = texture.create_view(&Default::default());
        let params = SkyViewParams {
            sun: [sun[0] as f32, sun[1] as f32, sun[2] as f32, 0.0],
            camera_r: camera_r as f32,
            _pad: [0.0; 3],
        };
        let (group, params) = self.group(device, &out, &self.multi, &params, false);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.sky_view);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(
                SKY_VIEW_SIZE[0].div_ceil(8),
                SKY_VIEW_SIZE[1].div_ceil(8),
                1,
            );
        }
        queue.submit([encoder.finish()]);
        params.destroy();
        (texture, out)
    }
}
