//! Showing a session's progressive image: a render pass that draws the
//! integrator's image texture onto a target, the live canvas's surface
//! texture on the web (`shaders/present.wgsl`).
//!
//! ```text
//!  Session image (rgba16float, sRGB values; untraced texels 0,0,0,0)
//!        │ sampled at each target pixel (nearest; a live render's
//!        │ preview, stretched, smoothly), layer over layer
//!        ▼
//!  present pass ──► target view (non-sRGB format), cleared transparent,
//!                   premultiplied: untraced pixels let what lies below
//!                   show (the preview, or the poster under the canvas)
//! ```
//!
//! With a debug layer on ([`crate::debug_layer`]) each image is followed by
//! the colours of its own rays, so the full image, opaque where it is traced,
//! covers the preview's colours as it covers the preview.

use std::sync::Mutex;

use crate::debug_layer::{DebugPipeline, DebugView};
use crate::live::LiveRender;
use crate::{RenderError, Renderer};

/// How a layer is sampled where the target's pixels do not fall on its
/// texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// The texel under each target pixel: a target of the image's size
    /// gets its texels exactly.
    Nearest,
    /// Bilinear: a smaller image stretched without blocks.
    Smooth,
}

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
    nearest: wgpu::Sampler,
    smooth: wgpu::Sampler,
    /// The bind groups of the layers last presented: a live canvas presents
    /// the same textures every frame until a session or preview replaces
    /// one.
    groups: Mutex<Vec<(wgpu::Texture, Filter, wgpu::BindGroup)>>,
    /// The debug layer's pipeline, made when one is first drawn.
    debug: Mutex<Option<DebugPipeline>>,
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
                    // Each layer over the ones before it; the first over the
                    // cleared target is itself.
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let sampler = |label, filter| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some(label),
                    mag_filter: filter,
                    min_filter: filter,
                    ..Default::default()
                })
            };
            Ok(Self {
                renderer: renderer.clone(),
                format,
                layout,
                pipeline,
                nearest: sampler("warp-sim present nearest", wgpu::FilterMode::Nearest),
                smooth: sampler("warp-sim present smooth", wgpu::FilterMode::Linear),
                groups: Default::default(),
                debug: Default::default(),
            })
        })
    }

    /// The target format the pipeline draws to.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Draws `live`'s picture ([`LiveRender::layers`]), with `debug` over it
    /// where its rays' numbers are kept ([`LiveRender::keep_diagnostics`]),
    /// onto a surface's current texture (from a surface configured with
    /// [`Renderer::configure_surface`]) and presents it.
    pub fn present_live_surface(
        &self,
        live: &LiveRender,
        debug: Option<DebugView>,
        texture: wgpu::SurfaceTexture,
    ) -> Result<(), RenderError> {
        let view = texture.texture.create_view(&Default::default());
        self.present_live(live, debug, &view)?;
        self.renderer.queue.present(texture);
        Ok(())
    }

    /// [`Presenter::present_live_surface`] onto any target.
    pub fn present_live(
        &self,
        live: &LiveRender,
        debug: Option<DebugView>,
        target: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        let diagnostics = match debug {
            Some(_) => live.diagnostics_layers(),
            None => Vec::new(),
        };
        self.draw(&live.layers(), &diagnostics, debug, target)
    }

    /// Draws `layers` in order, each over the ones before it and stretched
    /// to the target, onto `target` cleared to transparent: an image
    /// texture's untraced (transparent) texels let the layers below show.
    pub fn present_layers(
        &self,
        layers: &[(&wgpu::Texture, Filter)],
        target: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        self.draw(layers, &[], None, target)
    }

    /// Draws `layers`, and `debug` over each from the diagnostics texture in
    /// its place in `diagnostics`, where there is one.
    fn draw(
        &self,
        layers: &[(&wgpu::Texture, Filter)],
        diagnostics: &[Option<&wgpu::Texture>],
        debug: Option<DebugView>,
        target: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        let mut debug_pipeline = self.debug.lock().unwrap_or_else(|e| e.into_inner());
        if debug.is_some() && debug_pipeline.is_none() {
            *debug_pipeline = Some(DebugPipeline::new(&self.renderer, self.format)?);
        }
        self.renderer.scoped(|| {
            let debug_pipeline = match (debug, debug_pipeline.as_mut()) {
                (Some(view), Some(pipeline)) => {
                    pipeline.prepare(&self.renderer, view, diagnostics.iter().copied().flatten());
                    Some(&*pipeline)
                }
                (None, Some(pipeline)) => {
                    pipeline.clear();
                    None
                }
                _ => None,
            };
            let mut kept = self.groups.lock().unwrap_or_else(|e| e.into_inner());
            let groups: Vec<_> = layers
                .iter()
                .map(|&(texture, filter)| {
                    if let Some(i) = kept
                        .iter()
                        .position(|(t, f, _)| t == texture && *f == filter)
                    {
                        return kept.swap_remove(i);
                    }
                    let view = texture.create_view(&Default::default());
                    let sampler = match filter {
                        Filter::Nearest => &self.nearest,
                        Filter::Smooth => &self.smooth,
                    };
                    let group =
                        self.renderer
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
                                        resource: wgpu::BindingResource::Sampler(sampler),
                                    },
                                ],
                            });
                    (texture.clone(), filter, group)
                })
                .collect();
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
                for (i, (_, _, group)) in groups.iter().enumerate() {
                    pass.set_bind_group(0, group, &[]);
                    pass.draw(0..3, 0..1);
                    let numbers = diagnostics.get(i).copied().flatten();
                    if let (Some(debug), Some(numbers)) = (debug_pipeline, numbers) {
                        debug.draw(&mut pass, numbers);
                        pass.set_pipeline(&self.pipeline);
                    }
                }
            }
            self.renderer.queue.submit([encoder.finish()]);
            *kept = groups;
            Ok(())
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Session, SessionOptions};

    /// A renderer for the GPU tests (`WARP_GPU_TESTS=1`), `None` without.
    pub(crate) fn renderer() -> Option<Renderer> {
        if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
            return None;
        }
        Some(Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU"))
    }

    /// Presents `session` into a fresh texture of its size and reads the
    /// texture back as row-major RGBA bytes.
    fn presented(r: &Renderer, presenter: &Presenter, session: &Session) -> Vec<u8> {
        drawn(r, presenter, session.size(), |view| {
            presenter
                .present_layers(&[(session.image(), Filter::Nearest)], view)
                .expect("present")
        })
    }

    /// Lets `draw` draw into a fresh texture of `(width, height)` in the
    /// presenter's format and reads it back as row-major RGBA bytes.
    pub(crate) fn drawn(
        r: &Renderer,
        presenter: &Presenter,
        (width, height): (u32, u32),
        draw: impl FnOnce(&wgpu::TextureView),
    ) -> Vec<u8> {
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
        draw(&target.create_view(&Default::default()));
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

    /// The live canvas's layers composite: where the full image is traced
    /// its pixel replaces the stretched preview below it, and where it is
    /// not traced yet the preview shows through untouched, so the canvas
    /// never has a hole down to the poster mid-trace.
    // Value: protects=present_layers draws each layer over the ones below (premultiplied): a traced texel replaces the layer below, an untraced one leaves it as it was; fails_when=the pipeline loses its blending (untraced texels punch transparent holes through the preview) or draws the layers in another order; why_new=the live.rs tests compare only complete pictures, never the full image over its preview mid-trace; seam=none; no_claim=the bilinear filter's weights; a browser surface (the Playwright Demo 1 tests)
    #[test]
    fn a_layer_shows_the_one_below_where_it_is_not_traced() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let options = || SessionOptions {
            batch_size: Some(200),
            read_diagnostics: false,
            ..Default::default()
        };
        let job = crate::job::tests::job();
        let size = (job.camera.width, job.camera.height);
        // Below: a complete image of half the size, stretched smoothly.
        let small = crate::GpuJob {
            camera: crate::CameraRays {
                width: size.0 / 2,
                height: size.1 / 2,
                ..job.camera.clone()
            },
            ..job.clone()
        };
        let mut below = r.session(&small, options()).expect("session");
        while !below.step().expect("step").done {}
        // Above: the full size, its first batch traced, the others queued.
        let mut above = r.session(&job, options()).expect("session");
        while above.traced_fraction() == 0.0 {
            assert!(!above.step().expect("step").done);
        }
        let traced = above.read_frame().expect("frame").rgba;
        let alone = drawn(&r, &presenter, size, |view| {
            presenter
                .present_layers(&[(below.image(), Filter::Smooth)], view)
                .expect("present")
        });
        let both = drawn(&r, &presenter, size, |view| {
            presenter
                .present_layers(
                    &[
                        (below.image(), Filter::Smooth),
                        (above.image(), Filter::Nearest),
                    ],
                    view,
                )
                .expect("present")
        });
        assert!(
            alone.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
            "the stretched preview covers the target"
        );
        let (mut over, mut through) = (0, 0);
        let pixels = traced
            .as_chunks::<4>()
            .0
            .iter()
            .zip(both.as_chunks::<4>().0);
        for (i, (top, shown)) in pixels.enumerate() {
            match top[3] {
                255 => {
                    assert_eq!(shown, top, "pixel {i}: the traced pixel");
                    over += 1;
                }
                0 => {
                    assert_eq!(
                        shown[..],
                        alone[4 * i..4 * i + 4],
                        "pixel {i}: the layer below"
                    );
                    through += 1;
                }
                alpha => panic!("pixel {i}: alpha {alpha}"),
            }
        }
        assert!(over > 0 && through > 0, "{over} traced, {through} not");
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
