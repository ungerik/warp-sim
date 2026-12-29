//! The telescope view of a black hole's glowing gas: the beam's blur and
//! the false-colour scale (`shaders/post_telescope.wgsl`), run on the GPU
//! each time every pixel of a job whose disk has a [`Telescope`] has one more
//! anti-aliasing sample. Not after every batch: the blur mixes neighbouring
//! pixels and the colours depend on the brightest one, so a partly traced
//! picture would show neither.
//!
//! ```text
//! integrator ──► raw (linear intensity) ──► mean of the samples ──blur──►
//!     blurred ──► brightest pixel
//!        └──colour scale, normalised to it──► image
//! ```
//!
//! The rays of such a job collect the light of transparent gas
//! (`shaders/accretion_disk.wgsl`, `DISK_RADIO`) and write it unencoded into
//! [`TelescopeTarget`]'s raw texture; these passes blur it to the telescope's
//! resolution, find its brightest pixel and write the false-colour picture,
//! with its scale bar, into the session's image. Everything a still, a live
//! canvas and a documentation figure show therefore comes from the renderer.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::binding::{storage, storage_texture, texture, uniform};
use crate::device::IMAGE_FORMAT;
use crate::dispatch::clear_texture;
use crate::job::{GpuJob, Telescope};
use crate::shader::{
    POST_TELESCOPE_WGSL, TELESCOPE_ACCUMULATE, TELESCOPE_BLUR_X, TELESCOPE_BLUR_Y,
    TELESCOPE_COLOURISE, TELESCOPE_IMAGE_PEAK, TELESCOPE_ROW_PEAKS,
};

/// A Gaussian's full width at half maximum over its standard deviation,
/// 2·√(2·ln 2).
pub const FWHM_PER_SIGMA: f64 = 2.354_820_045_030_949_3;

/// The widest blur kernel, in taps on each side of its centre, so one blur
/// pass stays a short piece of GPU work. [`GpuJob::validate`] refuses a beam
/// that needs more (a standard deviation above a third of this in pixels).
pub const MAX_BLUR_RADIUS: u32 = 1024;

/// Maximum 1-D blur texture reads (`width * height * (2 * radius + 1)`) per
/// blur pass, preventing huge multi-megapixel blurred stills from exceeding
/// GPU driver watchdog timeouts while allowing full-resolution live canvases
/// (up to 1920×1920 at 40 µas).
pub const MAX_BLUR_TAPS: u64 = 6_000_000_000;

/// The passes' uniforms, mirrored by WGSL `TelescopeParams` (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct TelescopeParams {
    pub width: u32,
    pub height: u32,
    /// Taps on each side of the kernel's centre: ⌈3σ⌉, 0 without a beam.
    pub radius: u32,
    /// The scale bar's thickness in pixels.
    pub bar_thickness: u32,
    /// The beam's standard deviation in pixels.
    pub sigma: f32,
    /// The scale bar's length in pixels; 0 for none.
    pub bar_length: f32,
    /// The scale bar's distance from the left and bottom edges in pixels.
    pub bar_margin: f32,
    /// The anti-aliasing sample the raw texture holds, from 0.
    pub sample: u32,
}

impl Telescope {
    /// The angle one pixel of `job`'s picture spans on the telescope's sky,
    /// in microarcseconds, at the picture's centre; `None` for a job without
    /// a hole.
    ///
    /// The camera, at a distance D from the hole, stands in for a far
    /// observer: a pixel an angle δ from the hole's direction sees light of
    /// impact parameter b = D·sin δ / √(1 − 2M/D) (exact without spin for a
    /// static camera, Synge 1966, doi:10.1093/mnras/131.3.463), which a far
    /// observer sees b/M gravitational radii from the hole. Small angles are
    /// assumed: a camera hundreds of M away.
    pub fn microarcseconds_per_pixel(&self, job: &GpuJob) -> Option<f64> {
        let mass = job.hole_mass()?;
        let c = &job.camera;
        let distance = c.position[1..].iter().map(|x| x * x).sum::<f64>().sqrt();
        let pixel = 2.0 * c.tan_half_fov / f64::from(c.height);
        // For any static observer outside the ergosphere (Schwarzschild or
        // Kerr, including on a spinning hole's spin axis inside 2M),
        // √(−g_tt) = 1 / u^t; fall back to the Schwarzschild expression for
        // unit tests that construct a flat-space tetrad (u^t = 1).
        let redshift = if c.u[0].is_finite() && c.u[0] > 1.0 {
            1.0 / c.u[0]
        } else {
            (1.0 - 2.0 * mass / distance).max(1e-6).sqrt()
        };
        Some(self.gravitational_radius_uas * distance * pixel / (mass * redshift))
    }

    /// The passes' uniforms for the first sample of `job`'s picture.
    pub fn params(&self, job: &GpuJob) -> Option<TelescopeParams> {
        let per_pixel = self.microarcseconds_per_pixel(job)?;
        let height = job.camera.height;
        let sigma = self.beam_fwhm_uas / FWHM_PER_SIGMA / per_pixel;
        // A beam narrower than a pixel's tenth changes no 8-bit value.
        let radius = if sigma > 0.1 {
            (3.0 * sigma).ceil() as u32
        } else {
            0
        };
        Some(TelescopeParams {
            width: job.camera.width,
            height,
            radius,
            bar_thickness: (height / 160).max(2),
            sigma: sigma as f32,
            bar_length: self
                .scale_bar_uas
                .map_or(0.0, |bar| (bar / per_pixel) as f32),
            bar_margin: (f64::from(height) * 0.05).max(4.0) as f32,
            sample: 0,
        })
    }
}

/// The compute pipelines of `post_telescope.wgsl` and their one bind group
/// layout.
#[derive(Clone)]
pub(crate) struct TelescopePipelines {
    layout: wgpu::BindGroupLayout,
    accumulate: wgpu::ComputePipeline,
    blur_x: wgpu::ComputePipeline,
    blur_y: wgpu::ComputePipeline,
    row_peaks: wgpu::ComputePipeline,
    image_peak: wgpu::ComputePipeline,
    colourise: wgpu::ComputePipeline,
}

impl TelescopePipelines {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim telescope layout"),
            entries: &[
                uniform(0, 0),
                texture(1, false, wgpu::TextureViewDimension::D2),
                storage(2, false, 0),
                storage_texture(3, IMAGE_FORMAT, wgpu::TextureViewDimension::D2),
                storage(4, false, 0),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim post_telescope"),
            source: wgpu::ShaderSource::Wgsl(POST_TELESCOPE_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("warp-sim telescope"),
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
        Self {
            accumulate: pipeline(TELESCOPE_ACCUMULATE),
            blur_x: pipeline(TELESCOPE_BLUR_X),
            blur_y: pipeline(TELESCOPE_BLUR_Y),
            row_peaks: pipeline(TELESCOPE_ROW_PEAKS),
            image_peak: pipeline(TELESCOPE_IMAGE_PEAK),
            colourise: pipeline(TELESCOPE_COLOURISE),
            layout,
        }
    }
}

/// A session's telescope textures: the raw intensities its rays write, their
/// mean over the samples, the two blur targets and the brightest-pixel
/// buffer.
pub(crate) struct TelescopeTarget {
    width: u32,
    height: u32,
    raw: wgpu::Texture,
    raw_view: wgpu::TextureView,
    mean: wgpu::Texture,
    half: wgpu::Texture,
    blurred: wgpu::Texture,
    peaks: wgpu::Buffer,
    means: wgpu::Buffer,
    params: wgpu::Buffer,
    /// raw → mean (accumulate).
    accumulate: wgpu::BindGroup,
    /// mean → half (blur_x).
    blur_x: wgpu::BindGroup,
    /// half → blurred (blur_y).
    blur_y: wgpu::BindGroup,
    /// blurred → the session's image (row_peaks, image_peak, colourise).
    colourise: wgpu::BindGroup,
}

impl TelescopeTarget {
    /// The targets of a `width`×`height` session whose image is `image`.
    pub(crate) fn new(
        device: &wgpu::Device,
        pipelines: &TelescopePipelines,
        width: u32,
        height: u32,
        image: &wgpu::TextureView,
    ) -> Self {
        let make = |label| {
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
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        };
        let raw = make("warp-sim telescope raw");
        let mean = make("warp-sim telescope mean");
        let half = make("warp-sim telescope half blurred");
        let blurred = make("warp-sim telescope blurred");
        let raw_view = raw.create_view(&Default::default());
        let mean_view = mean.create_view(&Default::default());
        let half_view = half.create_view(&Default::default());
        let blurred_view = blurred.create_view(&Default::default());
        // One peak per row, then the picture's.
        let peaks = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("warp-sim telescope peaks"),
            size: 4 * (u64::from(height) + 1),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        // A mean and a failure mark per pixel (WGSL vec2f).
        let means = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("warp-sim telescope means"),
            size: 8 * u64::from(width) * u64::from(height),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("warp-sim telescope params"),
            contents: bytemuck::bytes_of(&TelescopeParams::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let group = |label, src: &wgpu::TextureView, dst: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &pipelines.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(src),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: peaks.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(dst),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: means.as_entire_binding(),
                    },
                ],
            })
        };
        Self {
            width,
            height,
            accumulate: group("warp-sim telescope accumulate", &raw_view, &mean_view),
            blur_x: group("warp-sim telescope blur x", &mean_view, &half_view),
            blur_y: group("warp-sim telescope blur y", &half_view, &blurred_view),
            colourise: group("warp-sim telescope colourise", &blurred_view, image),
            raw,
            raw_view,
            mean,
            half,
            blurred,
            peaks,
            means,
            params,
        }
    }

    /// Where a telescope job's rays write their light.
    pub(crate) fn raw_view(&self) -> &wgpu::TextureView {
        &self.raw_view
    }

    /// Clears the raw intensities for a new revision, so its untraced
    /// pixels are dark and transparent until their batch finishes.
    pub(crate) fn clear(&self, encoder: &mut wgpu::CommandEncoder) {
        clear_texture(encoder, &self.raw);
    }

    /// Encodes the passes that add the raw intensities, anti-aliasing sample
    /// `sample` of every pixel, to the means, and (when `colourise` is true)
    /// blur, normalise, and write them into the session's image. Offline
    /// renders (`Session::finish`) skip the blur/colourise passes until the
    /// final sample.
    pub(crate) fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &TelescopePipelines,
        params: TelescopeParams,
        sample: u32,
        colourise: bool,
    ) {
        let params = TelescopeParams { sample, ..params };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        let (w, h) = (self.width.div_ceil(8), self.height.div_ceil(8));
        let mut run = |label, pipeline: &wgpu::ComputePipeline, group, x, y| {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(x, y, 1);
        };
        run(
            "warp-sim telescope accumulate",
            &pipelines.accumulate,
            &self.accumulate,
            w,
            h,
        );
        if !colourise {
            return;
        }
        run(
            "warp-sim telescope blur x",
            &pipelines.blur_x,
            &self.blur_x,
            w,
            h,
        );
        run(
            "warp-sim telescope blur y",
            &pipelines.blur_y,
            &self.blur_y,
            w,
            h,
        );
        run(
            "warp-sim telescope row peaks",
            &pipelines.row_peaks,
            &self.colourise,
            self.height.div_ceil(64),
            1,
        );
        run(
            "warp-sim telescope image peak",
            &pipelines.image_peak,
            &self.colourise,
            1,
            1,
        );
        run(
            "warp-sim telescope colourise",
            &pipelines.colourise,
            &self.colourise,
            w,
            h,
        );
    }

    pub(crate) fn destroy(&self) {
        self.raw.destroy();
        self.mean.destroy();
        self.half.destroy();
        self.blurred.destroy();
        self.peaks.destroy();
        self.means.destroy();
        self.params.destroy();
    }
}
