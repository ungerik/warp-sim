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

use wgpu::util::DeviceExt;

use super::terrain::{self, Terrain};
use crate::layout::DesertParams;
use crate::shader;

/// Side length of the baked plant cell grids (320×320 cells: 800 m for
/// shrubs, 4480 m for trees) and their 4×4 coarse blocks (80×80).
pub(crate) const PLANT_GRID_CELLS: u32 = 320;
pub(crate) const PLANT_BLOCK_SIDE: u32 = 4;
pub(crate) const PLANT_GRID_BLOCKS: u32 = PLANT_GRID_CELLS / PLANT_BLOCK_SIDE;
pub(crate) const SHRUB_CELL_M: f64 = 2.5;
pub(crate) const TREE_CELL_M: f64 = 14.0;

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
            // Baked 320×320 plant cells and 80×80 coarse 4×4 blocks (two layers: shrubs, trees).
            texture(9),
            texture(10),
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

/// What a cached baked plant grid depends on.
#[derive(Clone, Debug)]
pub(crate) struct PlantKey {
    /// The terrain the grid was baked on. A `Weak` rather than the raw
    /// address, so a new terrain that the allocator places where a dropped
    /// one was is not mistaken for it: a dead `Weak` never matches.
    pub terrain: std::sync::Weak<Terrain>,
    pub site: u32,
    pub seed: u32,
    pub doors_flags: u32,
    pub door_bits: [u32; 12],
    pub origin: [i32; 4],
}

/// The compute pipeline that bakes a desert's plant cell & block textures.
pub(crate) struct PlantBaker {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl PlantBaker {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let storage_tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format: wgpu::TextureFormat::Rgba32Float,
                view_dimension: wgpu::TextureViewDimension::D2Array,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim plant bake"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                storage_tex(2),
                storage_tex(3),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim plant bake"),
            source: wgpu::ShaderSource::Wgsl(shader::PLANT_BAKE_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("warp-sim plant bake"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(shader::BAKE_PLANTS),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some(shader::BAKE_PLANTS),
            compilation_options: Default::default(),
            cache: None,
        });
        Self { layout, pipeline }
    }

    pub(crate) fn bake(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        params: &DesertParams,
        terrain: &GpuTerrain,
    ) -> GpuPlants {
        let make_tex = |label, side| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 2,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
        };
        let cells_tex = make_tex("warp-sim plant cells", PLANT_GRID_CELLS);
        let blocks_tex = make_tex("warp-sim plant blocks", PLANT_GRID_BLOCKS);
        let view = |tex: &wgpu::Texture| {
            tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let cells = view(&cells_tex);
        let blocks = view(&blocks_tex);
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("warp-sim plant bake params"),
            contents: bytemuck::bytes_of(params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warp-sim plant bake"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&terrain.heights),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&cells),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&blocks),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("warp-sim plant bake"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(PLANT_GRID_BLOCKS, PLANT_GRID_BLOCKS, 2);
        }
        queue.submit([encoder.finish()]);
        uniform.destroy();
        GpuPlants {
            cells,
            blocks,
            textures: [cells_tex, blocks_tex],
        }
    }
}

/// Baked plant cell & 4×4 coarse block textures on the GPU.
pub(crate) struct GpuPlants {
    pub cells: wgpu::TextureView,
    pub blocks: wgpu::TextureView,
    textures: [wgpu::Texture; 2],
}

impl GpuPlants {
    /// Minimal 1×1×2 placeholder textures for cameras outside the `i32` plant
    /// grid range (when `plant_origin` is `[i32::MAX; 4]` and shaders fall back
    /// to procedural placement).
    pub(crate) fn empty(device: &wgpu::Device) -> Self {
        let make = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 2,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let cells_tex = make("warp-sim plant cells (empty)");
        let blocks_tex = make("warp-sim plant blocks (empty)");
        let view = |tex: &wgpu::Texture| {
            tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let cells = view(&cells_tex);
        let blocks = view(&blocks_tex);
        Self {
            cells,
            blocks,
            textures: [cells_tex, blocks_tex],
        }
    }
}

impl Drop for GpuPlants {
    fn drop(&mut self) {
        self.textures.iter().for_each(wgpu::Texture::destroy);
    }
}

/// Unbaked sentinel in `DesertParams::plant_origin`: shaders fall back to
/// procedural placement when the camera lies outside the safe `i32` cell range.
pub(crate) const UNBAKED_PLANT_ORIGIN: [i32; 4] = [i32::MAX; 4];

fn cell_i64(v: f64, cell: f64) -> Option<i64> {
    if !v.is_finite() {
        return None;
    }
    let f = (v / cell).floor();
    // Safe margin so origin, origin + PLANT_GRID_CELLS, and rel = c - ox stay
    // well inside i32 without overflowing or colliding with i32::MAX.
    const LIMIT: f64 = 1.0e9;
    if !f.is_finite() || f.abs() > LIMIT {
        return None;
    }
    Some(f as i64)
}

/// Snaps a camera coordinate `(x, y)` to a multiple-of-4 origin for the
/// 320×320 shrub & tree grids, or [`UNBAKED_PLANT_ORIGIN`] when out of range.
pub(crate) fn snap_plant_origin(cam_x: f64, cam_y: f64) -> [i32; 4] {
    let snap = |v: f64, cell: f64| -> Option<i32> {
        let c = cell_i64(v, cell)?;
        let origin = (c - i64::from(PLANT_GRID_CELLS) / 2) & !3;
        i32::try_from(origin).ok().filter(|&o| o != i32::MAX)
    };
    let (Some(sx), Some(sy), Some(tx), Some(ty)) = (
        snap(cam_x, SHRUB_CELL_M),
        snap(cam_y, SHRUB_CELL_M),
        snap(cam_x, TREE_CELL_M),
        snap(cam_y, TREE_CELL_M),
    ) else {
        return UNBAKED_PLANT_ORIGIN;
    };
    [sx, sy, tx, ty]
}

/// Whether `(cam_x, cam_y)` still has the full shrub (300 m) and tree
/// (2000 m) ranges inside the baked grids starting at `origin`.
pub(crate) fn plant_origin_covers(origin: [i32; 4], cam_x: f64, cam_y: f64) -> bool {
    if origin == UNBAKED_PLANT_ORIGIN {
        return false;
    }
    let fits = |v: f64, cell: f64, ox: i32, range_cells: i64| -> bool {
        let Some(c) = cell_i64(v, cell) else {
            return false;
        };
        let rel = c - i64::from(ox);
        rel >= range_cells && rel < i64::from(PLANT_GRID_CELLS) - range_cells
    };
    fits(cam_x, SHRUB_CELL_M, origin[0], 122)
        && fits(cam_y, SHRUB_CELL_M, origin[1], 122)
        && fits(cam_x, TREE_CELL_M, origin[2], 145)
        && fits(cam_y, TREE_CELL_M, origin[3], 145)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Value: protects=snap_plant_origin aligns every baked grid origin to a 4-cell block boundary for positive, negative and fractional coordinates, always covers its own snapped camera position, stays covered inside the 300 m shrub / 2000 m tree margins, and invalidates once either axis crosses either margin; fails_when=the 4-cell alignment mask & !3 breaks (misaligning 4x4 plant_blocks), negative floor rounding drifts, or margin bounds fail to invalidate before visible plants leave the 320x320 grid; why_new=neither snap_plant_origin nor plant_origin_covers had any unit test and GPU tests only render near the origin; seam=none; no_claim=GPU plant_bake.wgsl shader execution (probe.rs)
    #[test]
    fn plant_origin_snaps_to_block_boundary_and_tracks_shrub_and_tree_margins() {
        for &(x, y) in &[
            (0.0, 0.0),
            (-0.01, -0.01),
            (2.49, -2.51),
            (13.99, -14.01),
            (123.4, -567.8),
            (-4321.9, 9876.1),
        ] {
            let origin = snap_plant_origin(x, y);
            for (k, o) in origin.iter().enumerate() {
                assert_eq!(
                    o.rem_euclid(PLANT_BLOCK_SIDE as i32),
                    0,
                    "origin[{k}]={o} for ({x}, {y}) must align to 4-cell blocks"
                );
            }
            assert!(
                plant_origin_covers(origin, x, y),
                "snapped origin {origin:?} must cover ({x}, {y})"
            );
            // Full 300 m shrub and 2000 m tree reach around (x, y) stays inside [origin, origin + 320).
            for &(v, cell, ox, reach) in &[
                (x, SHRUB_CELL_M, origin[0], 300.0),
                (y, SHRUB_CELL_M, origin[1], 300.0),
                (x, TREE_CELL_M, origin[2], 2000.0),
                (y, TREE_CELL_M, origin[3], 2000.0),
            ] {
                let lo = ((v - reach) / cell).floor() as i32;
                let hi = ((v + reach) / cell).floor() as i32;
                assert!(lo >= ox, "low reach {lo} < origin {ox} for v={v}");
                assert!(
                    hi < ox + PLANT_GRID_CELLS as i32,
                    "high reach {hi} >= origin+320 for v={v}"
                );
            }
        }

        // Exact shrub boundary around origin = [-160, -160, -160, -160]:
        // valid shrub cells are [-38, 37] -> [-95.0 m, 95.0 m).
        let origin = snap_plant_origin(0.0, 0.0);
        assert_eq!(origin, [-160, -160, -160, -160]);
        assert!(plant_origin_covers(origin, -95.0, 0.0));
        assert!(plant_origin_covers(origin, 94.9, 0.0));
        assert!(plant_origin_covers(origin, 0.0, -95.0));
        assert!(plant_origin_covers(origin, 0.0, 94.9));
        assert!(!plant_origin_covers(origin, -95.1, 0.0));
        assert!(!plant_origin_covers(origin, 95.0, 0.0));
        assert!(!plant_origin_covers(origin, 0.0, -95.1));
        assert!(!plant_origin_covers(origin, 0.0, 95.0));

        // Tree boundary triggers independently even if shrub origin is kept centered.
        let tree_only_edge = [origin[0], origin[1], -160, -160];
        // Valid tree cells are [-15, 14] -> [-210.0 m, 210.0 m).
        let shifted = [
            snap_plant_origin(209.0, 0.0)[0],
            0 - 160,
            tree_only_edge[2],
            tree_only_edge[3],
        ];
        assert!(plant_origin_covers(shifted, 209.0, 0.0));
        let past_tree = [
            snap_plant_origin(210.0, 0.0)[0],
            0 - 160,
            tree_only_edge[2],
            tree_only_edge[3],
        ];
        assert!(!plant_origin_covers(past_tree, 210.0, 0.0));
        let past_neg_tree = [
            snap_plant_origin(-210.1, 0.0)[0],
            0 - 160,
            tree_only_edge[2],
            tree_only_edge[3],
        ];
        assert!(!plant_origin_covers(past_neg_tree, -210.1, 0.0));

        // Extreme valid camera coordinates outside safe i32 range fall back to
        // UNBAKED_PLANT_ORIGIN without panicking or wrapping.
        for &(x, y) in &[
            (-6.0e9, 0.0),
            (6.0e9, 0.0),
            (0.0, -6.0e9),
            (0.0, 6.0e9),
            (1.0e15, -1.0e15),
            (f64::NAN, 0.0),
            (f64::INFINITY, 0.0),
        ] {
            assert_eq!(
                snap_plant_origin(x, y),
                UNBAKED_PLANT_ORIGIN,
                "expected unbaked fallback for ({x}, {y})"
            );
            assert!(!plant_origin_covers(origin, x, y));
            assert!(!plant_origin_covers(UNBAKED_PLANT_ORIGIN, 0.0, 0.0));
        }
    }
}
