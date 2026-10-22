//! Showing a session's progressive image: a render pass that draws the
//! integrator's image texture onto a target, the live canvas's surface
//! texture on the web (`shaders/present.wgsl`).
//!
//! ```text
//!  Session image (rgba16float, sRGB bytes / 255; untraced texels 0,0,0,0)
//!        │ sampled at each target pixel (nearest)
//!        ▼
//!  present pass ──► target view (non-sRGB format), cleared transparent,
//!                   premultiplied: untraced pixels let the poster show
//! ```

use crate::dispatch::Session;
use crate::{RenderError, Renderer};

/// The present shader.
pub const PRESENT_WGSL: &str = include_str!("../shaders/present.wgsl");
pub const PRESENT_VERTEX: &str = "present_vertex";
pub const PRESENT_FRAGMENT: &str = "present_fragment";

/// The present pipeline for one target format.
pub struct Presenter {
    renderer: Renderer,
    format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

impl Presenter {
    /// Builds the pipeline for targets of `format`, which must not be an
    /// sRGB format: the image already holds sRGB-encoded values.
    pub fn new(renderer: &Renderer, format: wgpu::TextureFormat) -> Result<Self, RenderError> {
        if format.is_srgb() {
            return Err(RenderError::Unsupported(format!(
                "the present target {format:?} is an sRGB format; the image holds sRGB values already"
            )));
        }
        renderer.scoped(|| {
            let device = &renderer.device;
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("warp-sim present"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("warp-sim present"),
                source: wgpu::ShaderSource::Wgsl(PRESENT_WGSL.into()),
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("warp-sim present"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("warp-sim present"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(PRESENT_VERTEX),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(PRESENT_FRAGMENT),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("warp-sim present"),
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            });
            Ok(Self {
                renderer: renderer.clone(),
                format,
                layout,
                pipeline,
                sampler,
            })
        })
    }

    /// The target format the pipeline draws to.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Draws `session`'s image onto a surface's current texture (from a
    /// surface configured with [`Renderer::configure_surface`]) and
    /// presents it.
    pub fn present_surface(
        &self,
        session: &Session,
        texture: wgpu::SurfaceTexture,
    ) -> Result<(), RenderError> {
        let view = texture.texture.create_view(&Default::default());
        self.present(session, &view)?;
        self.renderer.queue.present(texture);
        Ok(())
    }

    /// Draws `session`'s image, as far as it is traced, over `target` (a
    /// view of this presenter's format), cleared to transparent first.
    pub fn present(
        &self,
        session: &Session,
        target: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        self.renderer.scoped(|| {
            let view = session.image().create_view(&Default::default());
            let group = self
                .renderer
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("warp-sim present"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                });
            let mut encoder = self.renderer.encoder();
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("warp-sim present"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }
            self.renderer.queue.submit([encoder.finish()]);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SessionOptions;

    fn renderer() -> Option<Renderer> {
        if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
            return None;
        }
        Some(Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU"))
    }

    /// Presents `session` into a fresh texture of its size and reads the
    /// texture back as row-major RGBA bytes.
    fn presented(r: &Renderer, presenter: &Presenter, session: &Session) -> Vec<u8> {
        let (width, height) = session.size();
        let target = r.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("present test target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: presenter.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        presenter
            .present(session, &target.create_view(&Default::default()))
            .expect("present");
        let row = 4 * width;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        r.read_via_staging(
            u64::from(padded) * u64::from(height),
            |encoder, staging| {
                encoder.copy_texture_to_buffer(
                    target.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: staging,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(padded),
                            rows_per_image: Some(height),
                        },
                    },
                    target.size(),
                )
            },
            |data| {
                data.chunks_exact(padded as usize)
                    .flat_map(|r| r[..row as usize].to_vec())
                    .collect()
            },
        )
        .expect("readback")
    }

    // Value: protects=the live canvas shows exactly the GPU column's still: presenting a finished session gives the bytes read_frame gives, and before any ray finishes the target is transparent so the poster shows through; traced_fraction runs from 0 to 1; an sRGB target is refused; fails_when=the present pass samples with an offset or filtering, converts sRGB, writes opaque untraced pixels, or traced_fraction miscounts; why_new=the present pass and the progress readout are new (task T8); seam=none; no_claim=a browser canvas (the site's local Playwright test)
    #[test]
    fn presenting_a_finished_session_shows_its_still() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        assert!(matches!(
            Presenter::new(&r, wgpu::TextureFormat::Rgba8UnormSrgb),
            Err(RenderError::Unsupported(_))
        ));
        let job = crate::job::tests::job();
        let mut session = r
            .session(
                &job,
                SessionOptions {
                    batch_size: Some(200),
                    read_diagnostics: false,
                    ..Default::default()
                },
            )
            .expect("session");
        assert_eq!(session.traced_fraction(), 0.0);
        assert!(
            presented(&r, &presenter, &session).iter().all(|&b| b == 0),
            "nothing traced: transparent"
        );
        let mut fractions = Vec::new();
        loop {
            let progress = session.step().expect("step");
            fractions.push(session.traced_fraction());
            if progress.done {
                break;
            }
        }
        assert!(fractions.windows(2).all(|w| w[0] <= w[1]), "{fractions:?}");
        assert!(
            fractions.iter().any(|&f| f > 0.0 && f < 1.0),
            "{fractions:?}"
        );
        assert_eq!(session.traced_fraction(), 1.0);
        let frame = session.read_frame().expect("frame");
        assert_eq!(presented(&r, &presenter, &session), frame.rgba);
    }

    // Value: protects=after an edit the progress readout counts only rays traced on the latest revision: a batch still finishing on the old revision (EditPolicy::Finish) counts nothing, then the readout climbs again to 1; fails_when=traced_fraction counts the in-flight batch whatever its revision, so the live canvas's label jumps ahead after an edit; why_new=state-machines review (the in-flight-older cell was untested); seam=Session::publish; no_claim=what the presenter shows meanwhile
    #[test]
    fn progress_restarts_at_an_edit_while_a_batch_finishes_on_the_old_revision() {
        let Some(r) = renderer() else { return };
        let job = crate::job::tests::job();
        let mut session = r
            .session(
                &job,
                SessionOptions {
                    batch_size: Some(200),
                    read_diagnostics: false,
                    ..Default::default()
                },
            )
            .expect("session");
        while session.traced_fraction() == 0.0 {
            assert!(!session.step().expect("step").done);
        }
        session
            .publish(&job, crate::EditPolicy::Finish)
            .expect("publish");
        assert_eq!(session.traced_fraction(), 0.0);
        while !session.step().expect("step").done {}
        assert_eq!(session.traced_fraction(), 1.0);
    }
}
