//! Colouring a live picture by its rays: how many steps each pixel's ray
//! took, how often it evaluated the geodesic equation, or how it ended.
//!
//! ```text
//!  Session diagnostics (rgba32uint: class, steps, evaluations, revision)
//!        │ read at each target pixel, over the picture it belongs to
//!        ▼
//!  shaders/debug_layer.wgsl ──► log scale + ramp, or one colour a class,
//!                               blended over the picture by `opacity`
//! ```
//!
//! The numbers are the ones the integrator writes anyway, so no ray is
//! traced differently: a session only keeps the texture instead of writing
//! into a 1×1 stand-in ([`crate::SessionOptions::read_diagnostics`]). The
//! pipeline is made when a layer is first shown and is no branch in the
//! present shader, so a canvas that never shows one pays nothing.

use geodesic::TerminationClass;

use crate::{RenderError, Renderer};

/// The debug layer's shader.
pub const DEBUG_LAYER_WGSL: &str = include_str!("../shaders/debug_layer.wgsl");

/// Anchors of the colour ramp (viridis at 0, ¼, ½, ¾, 1), sRGB: the
/// validation page's heatmaps take theirs from here.
pub const RAMP: [[u8; 3]; 5] = [
    [68, 1, 84],
    [59, 82, 139],
    [33, 145, 140],
    [94, 201, 98],
    [253, 231, 37],
];

/// What a debug layer shows of each pixel's ray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugLayer {
    /// Accepted integration steps.
    Steps,
    /// Evaluations of the geodesic equation, rejected steps and a surface's
    /// shading included.
    Evaluations,
    /// The ray's termination class.
    Ending,
}

impl DebugLayer {
    /// Every layer, in the shader's order (`LAYER_*`).
    pub const ALL: [Self; 3] = [Self::Steps, Self::Evaluations, Self::Ending];

    /// The layer's name, as a page's `?debug=` gives it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Steps => "steps",
            Self::Evaluations => "evaluations",
            Self::Ending => "ending",
        }
    }

    /// The layer of that name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layer| layer.name() == name)
    }

    /// The ends of the layer's logarithmic scale; none for the endings.
    /// Fixed, not fitted to the picture, so one colour means one number in
    /// every scene and from every camera. An accepted step costs six
    /// evaluations, and around a black hole a seventh once its end is back on
    /// the light cone, hence the tenfold wider scale.
    pub fn scale(self) -> Option<(f32, f32)> {
        match self {
            Self::Steps => Some((1.0, 1000.0)),
            Self::Evaluations => Some((10.0, 10_000.0)),
            Self::Ending => None,
        }
    }
}

/// A debug layer over the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugView {
    pub layer: DebugLayer,
    /// How far the layer covers the picture: 0 not at all, 1 fully.
    pub opacity: f32,
}

/// The colour of an ending: the oracle's flag colours
/// (`oracle::sky::class_color`), and for the two skies, which have no flag
/// because a ray that reached them shows the sky itself, light blue (`Sky`)
/// and sage green (`FarSky`).
pub fn ending_colour(class: TerminationClass) -> [u8; 3] {
    match class {
        TerminationClass::Sky => [110, 170, 230],
        TerminationClass::FarSky => [130, 200, 155],
        TerminationClass::Captured | TerminationClass::Trapped => [0, 0, 0],
        TerminationClass::Hull => [128, 128, 128],
        TerminationClass::MaxSteps => [255, 0, 255],
        TerminationClass::StepUnderflow => [255, 255, 0],
        TerminationClass::NullDriftExceeded => [255, 128, 0],
        TerminationClass::OutOfDomain => [0, 255, 255],
        TerminationClass::InvalidMetric => [255, 0, 0],
        TerminationClass::Ground => [139, 90, 43],
        TerminationClass::Disk => [235, 160, 45],
        TerminationClass::Active | TerminationClass::Cancelled => [0, 0, 96],
    }
}

/// debug_layer.wgsl's uniform.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    layer: u32,
    opacity: f32,
    low: f32,
    high: f32,
    ramp: [[f32; 4]; RAMP.len()],
    endings: [[f32; 4]; TerminationClass::ALL.len()],
}

impl Uniform {
    fn new(view: DebugView) -> Self {
        let colour = |[r, g, b]: [u8; 3]| [r, g, b, 255].map(|c| f32::from(c) / 255.0);
        let (low, high) = view.layer.scale().unwrap_or((1.0, 2.0));
        Self {
            layer: view.layer as u32,
            opacity: view.opacity.clamp(0.0, 1.0),
            low,
            high,
            ramp: RAMP.map(colour),
            endings: TerminationClass::ALL.map(|class| colour(ending_colour(class))),
        }
    }
}

/// The debug layer's pipeline for one target format.
pub(crate) struct DebugPipeline {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    /// The bind groups of the textures last drawn, as the presenter keeps
    /// its own.
    groups: Vec<(wgpu::Texture, wgpu::BindGroup)>,
}

impl DebugPipeline {
    pub(crate) fn new(
        renderer: &Renderer,
        format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError> {
        renderer.scoped(|| {
            let device = &renderer.device;
            let label = Some("warp-sim debug layer");
            let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty,
                count: None,
            };
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label,
                entries: &[
                    entry(
                        0,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Uint,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(
                        1,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                    ),
                ],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label,
                source: wgpu::ShaderSource::Wgsl(DEBUG_LAYER_WGSL.into()),
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label,
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("debug_vertex"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("debug_fragment"),
                    compilation_options: Default::default(),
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
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label,
                size: size_of::<Uniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            Ok(Self {
                layout,
                pipeline,
                uniform,
                groups: Vec::new(),
            })
        })
    }

    /// Readies `view` and the bind groups of `textures`, and drops those of
    /// any other texture. Call it before the pass that draws them.
    pub(crate) fn prepare<'a>(
        &mut self,
        renderer: &Renderer,
        view: DebugView,
        textures: impl Iterator<Item = &'a wgpu::Texture>,
    ) {
        renderer
            .queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&Uniform::new(view)));
        let mut kept = std::mem::take(&mut self.groups);
        for texture in textures {
            if let Some(i) = kept.iter().position(|(t, _)| t == texture) {
                self.groups.push(kept.swap_remove(i));
                continue;
            }
            let group = renderer
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("warp-sim debug layer"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(
                                &texture.create_view(&Default::default()),
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: self.uniform.as_entire_binding(),
                        },
                    ],
                });
            self.groups.push((texture.clone(), group));
        }
    }

    /// Drops all cached bind groups and texture handles when no debug layer is
    /// active, so destroyed diagnostics textures are not held on the host heap.
    pub(crate) fn clear(&mut self) {
        self.groups.clear();
    }

    /// Draws `texture`, one of those [`DebugPipeline::prepare`] was given,
    /// over what `pass` has drawn.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, texture: &wgpu::Texture) {
        let Some((_, group)) = self.groups.iter().find(|(t, _)| t == texture) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl Drop for DebugPipeline {
    /// wgpu's WebGPU backend frees no buffer when it is dropped.
    fn drop(&mut self) {
        self.uniform.destroy();
    }
}
