//! Linear-HDR post-processing for voyage star-sky scenes:
//! sub-pixel jitter accumulation, stratified auto-exposure (eye adaptation),
//! hierarchical Karis (2013) / Jimenez (2014) bloom pyramid, 6-point hexagonal
//! diffraction spikes, optional `cos⁴` lens vignette, and final SDR /
//! Extended-sRGB tone mapping (`shaders/post_voyage.wgsl`).
//!
//! Runs after each finished voyage batch on `rgba16float` linear HDR targets,
//! keeping all non-GR camera-optics layers outside the geodesic integrator and
//! leaving non-voyage / black-hole / desert pipelines untouched.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::device::IMAGE_FORMAT;
use crate::dispatch::clear_texture;
use crate::shader::{
    ACCUM_SAMPLE, BLOOM_DOWNSAMPLE, BLOOM_PREFILTER, BLOOM_UPSAMPLE, DIFFRACTION_SPIKES,
    EXPOSURE_REDUCE, POST_COMPOSITE, POST_VOYAGE_WGSL,
};

/// Number of mip levels in the Karis/Jimenez bloom pyramid (`W/2 .. W/32`).
pub const BLOOM_LEVELS: usize = 5;

/// Conservative linear-HDR bloom weight so halos glow naturally without
/// washing out dark space.
pub const DEFAULT_BLOOM_WEIGHT: f32 = 0.16;

/// Subtle 6-point diffraction spike weight on intensely bright / blueshifted
/// stars and the spiral galaxy core.
pub const DEFAULT_SPIKE_WEIGHT: f32 = 0.14;

/// Subtle `cos⁴` photographic lens vignette strength (when `vignette: true`).
pub const DEFAULT_VIGNETTE_STRENGTH: f32 = 0.42;

const VOYAGE_BLOOM: u32 = 32;

/// Per-run post-process uniforms, mirrored by WGSL `PostParams` (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct PostParams {
    pub offset: u32,
    pub count: u32,
    pub sample: u32,
    pub flags: u32,
    pub dt_sec: f32,
    pub bloom_weight: f32,
    pub spike_weight: f32,
    pub vignette_str: f32,
}

/// Persistent 16-byte eye-adaptation state, mirrored by WGSL `ExposureState`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ExposureState {
    pub current_ev: f32,
    pub target_ev: f32,
    pub avg_lum: f32,
    pub initialized: u32,
}

impl Default for ExposureState {
    fn default() -> Self {
        Self {
            current_ev: 1.0,
            target_ev: 1.0,
            avg_lum: 0.085,
            initialized: 0,
        }
    }
}

/// Creates a persistent 16-byte eye-adaptation state buffer (`STORAGE | COPY_DST`)
/// that [`crate::LiveRender`] can share across preview resizes and full-res
/// sessions so exposure glides smoothly without popping on resize.
pub(crate) fn create_exposure_state(device: &wgpu::Device) -> wgpu::Buffer {
    let init = ExposureState::default();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("warp-sim voyage exposure state"),
        contents: bytemuck::bytes_of(&init),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

/// Compiled compute pipelines and bind-group layouts for `post_voyage.wgsl`.
#[derive(Clone)]
pub(crate) struct VoyagePostPipelines {
    pub accum_layout: wgpu::BindGroupLayout,
    pub exposure_layout: wgpu::BindGroupLayout,
    pub filter_layout: wgpu::BindGroupLayout,
    pub accum_sample: wgpu::ComputePipeline,
    pub exposure_reduce: wgpu::ComputePipeline,
    pub bloom_prefilter: wgpu::ComputePipeline,
    pub bloom_downsample: wgpu::ComputePipeline,
    pub bloom_upsample: wgpu::ComputePipeline,
    pub diffraction_spikes: wgpu::ComputePipeline,
    pub post_composite: wgpu::ComputePipeline,
    pub linear_sampler: wgpu::Sampler,
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn storage_tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: IMAGE_FORMAT,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

fn storage_buf_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

impl VoyagePostPipelines {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let accum_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim voyage post accum layout"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                storage_tex_entry(6),
                storage_buf_entry(7, false),
            ],
        });
        let exposure_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim voyage post exposure layout"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                storage_buf_entry(8, false),
            ],
        });
        let filter_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim voyage post filter layout"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                storage_buf_entry(5, true),
                storage_tex_entry(6),
            ],
        });

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim post_voyage"),
            source: wgpu::ShaderSource::Wgsl(POST_VOYAGE_WGSL.into()),
        });

        let make_pipeline = |label: &str, entry: &str, bgl: &wgpu::BindGroupLayout| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(bgl)],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("warp-sim voyage post linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        Self {
            accum_sample: make_pipeline("voyage accum_sample", ACCUM_SAMPLE, &accum_layout),
            exposure_reduce: make_pipeline(
                "voyage exposure_reduce",
                EXPOSURE_REDUCE,
                &exposure_layout,
            ),
            bloom_prefilter: make_pipeline(
                "voyage bloom_prefilter",
                BLOOM_PREFILTER,
                &filter_layout,
            ),
            bloom_downsample: make_pipeline(
                "voyage bloom_downsample",
                BLOOM_DOWNSAMPLE,
                &filter_layout,
            ),
            bloom_upsample: make_pipeline("voyage bloom_upsample", BLOOM_UPSAMPLE, &filter_layout),
            diffraction_spikes: make_pipeline(
                "voyage diffraction_spikes",
                DIFFRACTION_SPIKES,
                &filter_layout,
            ),
            post_composite: make_pipeline("voyage post_composite", POST_COMPOSITE, &filter_layout),
            accum_layout,
            exposure_layout,
            filter_layout,
            linear_sampler,
        }
    }
}

fn mip_extent(size: u32, level: usize) -> u32 {
    (size >> level).max(1)
}

fn create_hdr_tex(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    clearable: bool,
) -> wgpu::Texture {
    let mut usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING;
    if clearable {
        usage |= wgpu::TextureUsages::RENDER_ATTACHMENT;
    }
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
        format: IMAGE_FORMAT,
        usage,
        view_formats: &[],
    })
}

/// Per-session linear-HDR render target, bloom pyramid, diffraction spike map,
/// and eye-adaptation bindings for a voyage star-sky session.
pub(crate) struct VoyagePostTarget {
    width: u32,
    height: u32,
    multi_sample: bool,
    hdr_sample: wgpu::Texture,
    hdr_sample_view: wgpu::TextureView,
    hdr_accum: Option<wgpu::Texture>,
    hdr_means: Option<wgpu::Buffer>,
    down: [wgpu::Texture; BLOOM_LEVELS],
    up: [wgpu::Texture; BLOOM_LEVELS - 1],
    spikes: wgpu::Texture,
    params_buf: wgpu::Buffer,
    exposure_buf: wgpu::Buffer,
    owns_exposure_buf: bool,
    accum_bg: Option<wgpu::BindGroup>,
    exposure_bg: wgpu::BindGroup,
    prefilter_bg: wgpu::BindGroup,
    down_bgs: [wgpu::BindGroup; BLOOM_LEVELS - 1],
    up_bgs: [wgpu::BindGroup; BLOOM_LEVELS - 1],
    spikes_bg: wgpu::BindGroup,
    composite_bg: wgpu::BindGroup,
}

impl VoyagePostTarget {
    pub(crate) fn new(
        device: &wgpu::Device,
        pipelines: &VoyagePostPipelines,
        width: u32,
        height: u32,
        multi_sample: bool,
        out_view: &wgpu::TextureView,
        shared_exposure: Option<wgpu::Buffer>,
    ) -> Self {
        let hdr_sample = create_hdr_tex(device, "warp-sim voyage hdr sample", width, height, true);
        let hdr_sample_view = hdr_sample.create_view(&Default::default());

        let (hdr_accum, hdr_accum_view, hdr_means) = if multi_sample {
            let tex = create_hdr_tex(device, "warp-sim voyage hdr accum", width, height, true);
            let view = tex.create_view(&Default::default());
            let bytes = u64::from(width) * u64::from(height) * 16;
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("warp-sim voyage hdr means"),
                size: bytes.max(16),
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            });
            (Some(tex), Some(view), Some(buf))
        } else {
            (None, None, None)
        };

        let down: [wgpu::Texture; BLOOM_LEVELS] = std::array::from_fn(|i| {
            let w = mip_extent(width, i + 1);
            let h = mip_extent(height, i + 1);
            create_hdr_tex(device, "warp-sim voyage bloom down", w, h, false)
        });
        let down_views: [wgpu::TextureView; BLOOM_LEVELS] =
            std::array::from_fn(|i| down[i].create_view(&Default::default()));

        let up: [wgpu::Texture; BLOOM_LEVELS - 1] = std::array::from_fn(|i| {
            let w = mip_extent(width, i + 1);
            let h = mip_extent(height, i + 1);
            create_hdr_tex(device, "warp-sim voyage bloom up", w, h, false)
        });
        let up_views: [wgpu::TextureView; BLOOM_LEVELS - 1] =
            std::array::from_fn(|i| up[i].create_view(&Default::default()));

        let spikes = create_hdr_tex(
            device,
            "warp-sim voyage spikes",
            mip_extent(width, 1),
            mip_extent(height, 1),
            false,
        );
        let spikes_view = spikes.create_view(&Default::default());

        let init_params = PostParams {
            offset: 0,
            count: 0,
            sample: 0,
            flags: 0,
            dt_sec: 0.0,
            bloom_weight: DEFAULT_BLOOM_WEIGHT,
            spike_weight: DEFAULT_SPIKE_WEIGHT,
            vignette_str: DEFAULT_VIGNETTE_STRENGTH,
        };
        let params_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("warp-sim voyage post params"),
            contents: bytemuck::bytes_of(&init_params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let (exposure_buf, owns_exposure_buf) = match shared_exposure {
            Some(buf) => (buf, false),
            None => (create_exposure_state(device), true),
        };

        let accum_bg = match (&hdr_accum_view, &hdr_means) {
            (Some(accum_v), Some(means_b)) => {
                Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("warp-sim voyage accum bg"),
                    layout: &pipelines.accum_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&hdr_sample_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: wgpu::BindingResource::TextureView(accum_v),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: means_b.as_entire_binding(),
                        },
                    ],
                }))
            }
            _ => None,
        };

        // Resolved linear HDR view read by exposure, bloom prefilter, and composite.
        let hdr_in_view = hdr_accum_view.as_ref().unwrap_or(&hdr_sample_view);

        let exposure_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warp-sim voyage exposure bg"),
            layout: &pipelines.exposure_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(hdr_in_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: exposure_buf.as_entire_binding(),
                },
            ],
        });

        let make_filter_bg = |label: &str,
                              src_a: &wgpu::TextureView,
                              src_b: &wgpu::TextureView,
                              src_c: &wgpu::TextureView,
                              dst: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &pipelines.filter_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(src_a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(src_b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(src_c),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(&pipelines.linear_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: exposure_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(dst),
                    },
                ],
            })
        };

        let prefilter_bg = make_filter_bg(
            "warp-sim voyage prefilter bg",
            hdr_in_view,
            hdr_in_view,
            hdr_in_view,
            &down_views[0],
        );

        let down_bgs = std::array::from_fn(|k| {
            make_filter_bg(
                "warp-sim voyage down bg",
                &down_views[k],
                &down_views[k],
                &down_views[k],
                &down_views[k + 1],
            )
        });

        // Upsample chain: k = 3 reads down[4] + down[3] -> up[3];
        // k = 2..0 reads up[k+1] + down[k] -> up[k].
        let up_bgs = std::array::from_fn(|k| {
            let coarse = if k == BLOOM_LEVELS - 2 {
                &down_views[BLOOM_LEVELS - 1]
            } else {
                &up_views[k + 1]
            };
            make_filter_bg(
                "warp-sim voyage up bg",
                coarse,
                &down_views[k],
                &down_views[k],
                &up_views[k],
            )
        });

        let spikes_bg = make_filter_bg(
            "warp-sim voyage spikes bg",
            &down_views[0],
            &down_views[0],
            &down_views[0],
            &spikes_view,
        );

        let composite_bg = make_filter_bg(
            "warp-sim voyage composite bg",
            hdr_in_view,
            &up_views[0],
            &spikes_view,
            out_view,
        );

        Self {
            width,
            height,
            multi_sample,
            hdr_sample,
            hdr_sample_view,
            hdr_accum,
            hdr_means,
            down,
            up,
            spikes,
            params_buf,
            exposure_buf,
            owns_exposure_buf,
            accum_bg,
            exposure_bg,
            prefilter_bg,
            down_bgs,
            up_bgs,
            spikes_bg,
            composite_bg,
        }
    }

    pub(crate) fn multi_sample(&self) -> bool {
        self.multi_sample
    }

    pub(crate) fn hdr_sample_view(&self) -> &wgpu::TextureView {
        &self.hdr_sample_view
    }

    /// Clears the linear-HDR targets to transparent black on revision change
    /// so untraced pixels stay `alpha == 0` until their batch completes.
    pub(crate) fn clear(&self, encoder: &mut wgpu::CommandEncoder) {
        clear_texture(encoder, &self.hdr_sample);
        if let Some(accum) = &self.hdr_accum {
            clear_texture(encoder, accum);
        }
    }

    /// Encodes the full voyage linear-HDR post-processing chain into `encoder`
    /// and writes final tone-mapped RGBA into `Session::image`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &VoyagePostPipelines,
        offset: u32,
        count: u32,
        sample: u32,
        flags: u32,
        dt_sec: f32,
    ) {
        let params = PostParams {
            offset,
            count,
            sample,
            flags,
            dt_sec,
            bloom_weight: DEFAULT_BLOOM_WEIGHT,
            spike_weight: DEFAULT_SPIKE_WEIGHT,
            vignette_str: DEFAULT_VIGNETTE_STRENGTH,
        };
        queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&params));

        // 1. Sub-pixel jitter accumulation (only when samples > 1).
        if let Some(accum_bg) = &self.accum_bg {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("warp-sim voyage accum"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipelines.accum_sample);
            pass.set_bind_group(0, accum_bg, &[]);
            pass.dispatch_workgroups(count.div_ceil(64), 1, 1);
        }

        // 2. Stratified auto-exposure reduction (always runs so disabling
        //    VOYAGE_AUTO_EXPOSURE resets exposure_state to 1.0 cleanly).
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("warp-sim voyage exposure"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipelines.exposure_reduce);
            pass.set_bind_group(0, &self.exposure_bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }

        // 3. Optional Karis/Jimenez bloom pyramid + 6-point diffraction spikes.
        if (flags & VOYAGE_BLOOM) != 0 {
            let dispatch_2d = |encoder: &mut wgpu::CommandEncoder,
                               label: &str,
                               pipeline: &wgpu::ComputePipeline,
                               bg: &wgpu::BindGroup,
                               w: u32,
                               h: u32| {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(label),
                    timestamp_writes: None,
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bg, &[]);
                pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            };

            let w0 = mip_extent(self.width, 1);
            let h0 = mip_extent(self.height, 1);
            dispatch_2d(
                encoder,
                "warp-sim voyage bloom prefilter",
                &pipelines.bloom_prefilter,
                &self.prefilter_bg,
                w0,
                h0,
            );
            for k in 0..(BLOOM_LEVELS - 1) {
                dispatch_2d(
                    encoder,
                    "warp-sim voyage bloom downsample",
                    &pipelines.bloom_downsample,
                    &self.down_bgs[k],
                    mip_extent(self.width, k + 2),
                    mip_extent(self.height, k + 2),
                );
            }
            for k in (0..(BLOOM_LEVELS - 1)).rev() {
                dispatch_2d(
                    encoder,
                    "warp-sim voyage bloom upsample",
                    &pipelines.bloom_upsample,
                    &self.up_bgs[k],
                    mip_extent(self.width, k + 1),
                    mip_extent(self.height, k + 1),
                );
            }
            dispatch_2d(
                encoder,
                "warp-sim voyage diffraction spikes",
                &pipelines.diffraction_spikes,
                &self.spikes_bg,
                w0,
                h0,
            );
        }

        // 4. Final linear-HDR composite + optional vignette + SDR/HDR tone map.
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("warp-sim voyage post composite"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipelines.post_composite);
            pass.set_bind_group(0, &self.composite_bg, &[]);
            pass.dispatch_workgroups(self.width.div_ceil(8), self.height.div_ceil(8), 1);
        }
    }

    pub(crate) fn destroy(&self) {
        self.hdr_sample.destroy();
        if let Some(t) = &self.hdr_accum {
            t.destroy();
        }
        if let Some(b) = &self.hdr_means {
            b.destroy();
        }
        for t in &self.down {
            t.destroy();
        }
        for t in &self.up {
            t.destroy();
        }
        self.spikes.destroy();
        self.params_buf.destroy();
        if self.owns_exposure_buf {
            self.exposure_buf.destroy();
        }
    }
}
