//! The desert's GPU resources: its bind group layout and the terrain's
//! textures.
//!
//! The heights of every layer share one `r32float` 2D array, a layer per
//! grid, read with `textureLoad` and a hand-written bilinear rule (WebGPU
//! core filters no 32-bit float texture); the maximum pyramids share a
//! second array with mip levels, level k of a layer's pyramid in mip k. Its
//! base size is a power of two, so every mip holds its level's texels, which
//! round up.

use std::num::NonZeroU64;

use super::terrain::{self, Terrain};
use crate::layout::DesertParams;

/// `@group(2)` of the desert pipelines: the revision's parameters, the
/// heights and the pyramids, the session's running means of the
/// anti-aliasing samples, and the sky's tables (transmittance,
/// multi-scattering, the revision's sky view) with their sampler.
pub(crate) fn desert_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    // The sky's tables, filtered.
    let table = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let texture = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("warp-sim desert"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(size_of::<DesertParams>() as u64),
                },
                count: None,
            },
            texture(1),
            texture(2),
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(8),
                },
                count: None,
            },
            table(4),
            table(5),
            table(6),
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            // The resumable shadings, one Shade per ray slot.
            wgpu::BindGroupLayoutEntry {
                binding: 8,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(super::SHADE_BYTES),
                },
                count: None,
            },
        ],
    })
}

/// A terrain on the GPU.
#[derive(Clone)]
pub(crate) struct GpuTerrain {
    pub heights: wgpu::TextureView,
    pub pyramid: wgpu::TextureView,
    textures: [wgpu::Texture; 2],
}

impl GpuTerrain {
    pub(crate) fn upload(device: &wgpu::Device, queue: &wgpu::Queue, terrain: &Terrain) -> Self {
        let layers = terrain.layers();
        let count = layers.len() as u32;
        let width = layers.iter().map(|l| l.columns).max().unwrap_or(1);
        let height = layers.iter().map(|l| l.rows).max().unwrap_or(1);
        let side = layers
            .iter()
            .map(|l| (l.columns - 1).max(l.rows - 1))
            .max()
            .unwrap_or(1)
            .next_power_of_two();
        let mips = 1 + side.trailing_zeros();
        let array = |label, (w, h), mips| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: count,
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let heights = array("warp-sim terrain heights", (width, height), 1);
        let pyramid = array("warp-sim terrain pyramid", (side, side), mips);
        let write = |texture: &wgpu::Texture, layer: u32, mip: u32, (w, h), texels: &[f32]| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(texels),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * w),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        };
        for (l, layer) in layers.iter().enumerate() {
            let l32 = l as u32;
            write(
                &heights,
                l32,
                0,
                (layer.columns, layer.rows),
                &layer.heights,
            );
            let levels = terrain.pyramid(l);
            debug_assert_eq!(levels.len() as u32, terrain::levels(layer));
            for (mip, level) in levels.iter().enumerate() {
                write(
                    &pyramid,
                    l32,
                    mip as u32,
                    (level.width, level.height),
                    &level.texels,
                );
            }
        }
        let view = |texture: &wgpu::Texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        Self {
            heights: view(&heights),
            pyramid: view(&pyramid),
            textures: [heights, pyramid],
        }
    }

    /// Frees the textures now (wgpu's WebGPU backend frees nothing on
    /// drop); work already submitted with them still finishes.
    pub(crate) fn destroy(&self) {
        self.textures.iter().for_each(wgpu::Texture::destroy);
    }
}
