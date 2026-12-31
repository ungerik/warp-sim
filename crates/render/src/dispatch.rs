//! The dispatch loop: persistent ray-state batches advanced by a fixed budget
//! of right-hand-side evaluations per dispatch, per-revision parameter
//! pinning, progressive output and non-blocking readback.
//!
//! ```text
//! GpuJob (revision R) ──► params[R]: SceneParams + RenderParams, one bind group,
//!                         and a desert's @group(2) (its parameters, terrain,
//!                         sky tables and sample means)
//!                         (pinned while R is the latest or its batch is in flight)
//!                                   │
//!  batch b of pixels ──► init_rays: camera ray, start checks, FSAL stage,
//!  (ray-state buffer)               initial step (class=ACTIVE, rev=R)
//!                                   │
//!         ┌────────── advance: ≤ rhs_budget RHS evaluations per ray ◄──────────┐
//!         │   metric_at / geodesic_accel (@group(1) = params[R])               │
//!         │   step cap, step floor, PI control, sky crossing,                  │
//!         │   state checks with null re-projection, FSAL refresh               │
//!         ▼                                                                    │
//!   class ∈ {SKY, CAPTURED, HULL, GROUND, TRAPPED, MAX_STEPS,                  │
//!            STEP_UNDERFLOW, NULL_DRIFT_EXCEEDED, OUT_OF_DOMAIN,               │
//!            INVALID_METRIC}?                                                  │
//!         │ yes: image + diagnostics texel (class, steps, rhs, rev),           │ no: ACTIVE,
//!         │      finished += 1                                                 │ state kept
//!         └────────────────────────────────────────────────────────────────────┘
//!   after each submission: finished ──copy──► counter ring ──map──► CPU
//!   finished − base == batch size ──► copy rays ──► ray ring (optional), gather
//!     (the counter counts up        probes, next batch; each batch's parameters
//!      across the session)          are written once, at its creation
//!   every batch done on sample k < samples ──► all queued again on sample k + 1
//!     (anti-aliasing: a desert traces 16 samples a pixel, a running mean)
//!   publish(R') ──► params[R'], every batch queued again on R';
//!                   batch in flight finishes on R (Finish) or is CANCELLED (Cancel)
//!   validation / out-of-memory error ──► RenderError::Device from the call that
//!                                        caused it (error scopes per call)
//!   device lost ──► RenderError::Device from every later call
//! ```

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use crate::device::{DIAGNOSTICS_FORMAT, IMAGE_FORMAT, Integrator};
use crate::layout::{BatchParams, GpuRay};
use crate::post::VoyagePostTarget;
use crate::schedule::{self, Assignment, EditPolicy, Generation, Schedule};
use crate::shader::WORKGROUP_SIZE;
use crate::sky_image::SkyImageTarget;
use crate::staging::StagingRing;
use crate::telescope::{TelescopeParams, TelescopeTarget};
use crate::{GpuJob, RenderError, Renderer, Sky};

/// Largest default batch: about 117 MB of ray state (112 bytes a ray).
pub const DEFAULT_MAX_BATCH: u32 = 1 << 20;

/// Right-hand-side evaluations one trial step costs at most: six stages
/// (FSAL) and the re-evaluation after an accepted step's null re-projection
/// (WGSL `TRIAL_COST`).
pub const TRIAL_COST: u32 = 7;

/// Default right-hand-side budget per ray and dispatch: 32 trial steps.
pub const DEFAULT_RHS_BUDGET: u32 = TRIAL_COST * 32;

/// Default for [`SessionOptions::max_budget_scale`]. Beyond it a preview
/// gains nothing: at four times the default budget Showcase Demo 6's
/// previews trace within a tenth of one dispatch's time, at sixteen times
/// as fast (`docs/performance.md`). It bounds what the smallest previews
/// spend a dispatch, the previews of a GPU too slow for larger ones.
pub const MAX_BUDGET_SCALE: u32 = 8;

/// Most advance dispatches one submission may queue: every queued dispatch
/// is recorded on the CPU, and a batch finishes within a handful.
pub const MAX_ROUNDS_PER_SUBMIT: u32 = 64;

/// How a session uses the device; the batch size and the budget are qualified
/// together on the target device (their product bounds one dispatch's
/// duration).
#[derive(Clone, Debug, PartialEq)]
pub struct SessionOptions {
    /// Rays per batch (the ray-state buffer's length); `None` takes as many
    /// as the device's storage-binding limit allows, at most
    /// [`DEFAULT_MAX_BATCH`].
    pub batch_size: Option<u32>,
    /// Right-hand-side evaluations one advance dispatch over a full batch
    /// ([`SessionOptions::budget_batch`] rays) may spend per ray (an
    /// attempted step costs at most [`TRIAL_COST`], rejected ones included);
    /// a smaller batch spends more per ray, the same work a dispatch
    /// ([`SessionOptions::batch_budget`]). At least one trial is made
    /// whatever the budget. `u32::MAX` traces every ray to its end in one
    /// dispatch, with no bound on the dispatch's duration (tests, not a
    /// browser).
    pub rhs_budget: u32,
    /// Rays of the batch [`SessionOptions::rhs_budget`] is for. `None` is
    /// the session's own batch ([`Session::batch_size`]), so none of its
    /// dispatches does more work than a full batch at the budget, and only a
    /// last, shorter batch spends more per ray. A live view gives its
    /// previews the batch of the image they preview, counted as at most
    /// [`crate::PREVIEW_BUDGET_BATCH`] rays ([`crate::LiveRender`],
    /// [`crate::preview_budget_batch`]): a preview's dispatch then does at
    /// most the work of one of that image's, whatever the scene costs. A
    /// reference above that is not safe: with a million rays as the
    /// reference, Showcase Demo 6's previews of 150,000 rays and more held
    /// frames of 33 to 100 ms in Chrome where a bubble bends the shadow rays
    /// (`docs/performance.md`).
    pub budget_batch: Option<u32>,
    /// Most times over [`SessionOptions::rhs_budget`] a smaller batch's
    /// dispatch may spend per ray, at least 1; 1 keeps every dispatch at the
    /// budget whatever its batch's size (tests of one trial per dispatch).
    pub max_budget_scale: u32,
    /// Advance dispatches per queue submission. With the counter ring three
    /// submissions deep, two rounds keep the GPU busy without queuing many
    /// dispatches a finished batch no longer needs (measured on a 4K still:
    /// 84 ms at 2, 88 ms at 4). 1 to [`MAX_ROUNDS_PER_SUBMIT`].
    pub rounds_per_submit: u32,
    /// Read every finished batch's rays back ([`Progress::batches`]): the
    /// first anti-aliasing sample's, through the pixels' centres. It waits
    /// for the staging ring, so a browser session refuses it
    /// ([`RenderError::Unsupported`]).
    pub read_back_rays: bool,
    /// Keep the diagnostics texture (16 bytes per pixel) and read it back
    /// in [`Frame::diagnostics`]. Without it the shader writes into a 1×1
    /// stand-in and the frame's diagnostics are empty: a still that needs
    /// only colours and probes saves a quarter of a gigabyte per 4K frame
    /// on the GPU and in host memory.
    pub read_diagnostics: bool,
    /// Pixels (x, y) whose final rays [`Frame::probes`] holds, in
    /// this order; duplicates allowed.
    pub probes: Vec<(u32, u32)>,
}

impl SessionOptions {
    /// The right-hand-side budget per ray of one advance dispatch over a
    /// batch of `count` rays when the budget is for a batch of `full_batch`
    /// rays ([`SessionOptions::budget_reference`]):
    /// [`SessionOptions::rhs_budget`] for a full batch, and as many times
    /// more as a smaller batch has fewer rays, at most
    /// [`SessionOptions::max_budget_scale`] times.
    ///
    /// The budget bounds a dispatch's work, rays times budget. A preview has
    /// a third to a thirtieth of its image's rays, so its dispatch may spend
    /// as many times the budget on each within the work of one of the
    /// image's dispatches: its slowest rays then end in a few dispatches
    /// instead of ten, which is what a browser's frames wait for
    /// (`docs/performance.md`, "A budget is for a dispatch, not for a ray").
    /// The result does not depend on the budget.
    pub fn batch_budget(&self, full_batch: u32, count: u32) -> u32 {
        let scale = (full_batch / count.max(1)).clamp(1, self.max_budget_scale.max(1));
        self.rhs_budget.saturating_mul(scale)
    }

    /// The batch the budget is for in a session whose batches hold
    /// `batch_size` rays: [`SessionOptions::budget_batch`], or the session's
    /// own.
    pub fn budget_reference(&self, batch_size: u32) -> u32 {
        self.budget_batch.unwrap_or(batch_size)
    }

    /// Refuses settings no session can honour.
    fn check(&self) -> Result<(), RenderError> {
        if self.max_budget_scale == 0 {
            return Err(RenderError::Limit(
                "max_budget_scale must be at least 1".into(),
            ));
        }
        if self.budget_batch == Some(0) {
            return Err(RenderError::Limit(
                "budget_batch must be at least one ray".into(),
            ));
        }
        if !(1..=MAX_ROUNDS_PER_SUBMIT).contains(&self.rounds_per_submit) {
            return Err(RenderError::Limit(format!(
                "rounds_per_submit must be 1 to {MAX_ROUNDS_PER_SUBMIT}, got {}",
                self.rounds_per_submit
            )));
        }
        Ok(())
    }
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            batch_size: None,
            rhs_budget: DEFAULT_RHS_BUDGET,
            budget_batch: None,
            max_budget_scale: MAX_BUDGET_SCALE,
            rounds_per_submit: 2,
            read_back_rays: false,
            read_diagnostics: true,
            probes: Vec::new(),
        }
    }
}

/// The final rays of one batch.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchReadback {
    /// First pixel of the batch (row-major); ray i is pixel `offset + i`.
    pub offset: u32,
    /// The revision the rays were traced on.
    pub generation: Generation,
    pub revision: [u8; 32],
    pub rays: Vec<GpuRay>,
}

/// What one [`Session::step`] produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// Batches whose rays arrived since the previous step (only with
    /// [`SessionOptions::read_back_rays`]), in completion order.
    pub batches: Vec<BatchReadback>,
    /// Whether every batch has been traced on the latest revision and every
    /// readback delivered.
    pub done: bool,
    /// Whether the step could only wait for the GPU: every counter readback
    /// is in flight and none had mapped. Natively the step waits for one;
    /// in a browser readbacks map between frames, so another step this
    /// frame would find the same.
    pub waiting: bool,
}

/// The finished image of a session.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Row-major 8-bit sRGB RGBA, `width·height·4` bytes.
    pub rgba: Vec<u8>,
    /// Row-major diagnostics texels: (class, steps, right-hand-side
    /// evaluations, revision word); empty without
    /// [`SessionOptions::read_diagnostics`].
    pub diagnostics: Vec<[u32; 4]>,
    /// The rays of [`SessionOptions::probes`], in that order.
    pub probes: Vec<GpuRay>,
}

/// One published revision's GPU parameters: its uniform buffers, the bind
/// groups over them and the integrator over its environment.
struct Pinned {
    generation: Generation,
    job: GpuJob,
    group: wgpu::BindGroup,
    /// `@group(2)` of a desert.
    environment: Option<wgpu::BindGroup>,
    integrator: Integrator,
    /// What its batches bind as the stars' density map: the map, or for a
    /// desert by day, which does not read it, the renderer's stand-in.
    density_map: wgpu::TextureView,
    buffers: Vec<wgpu::Buffer>,
    /// A desert's sky-view table.
    textures: Vec<wgpu::Texture>,
    /// A desert's baked plant grid (kept alive while pinned).
    _plants: Option<Arc<crate::environment::GpuPlants>>,
    /// The anti-aliasing samples it takes.
    samples: u32,
    /// A voyage star sky's flags for its post-processing, which only it
    /// has.
    post_flags: Option<u32>,
    /// A telescope view's blur and colour parameters, which only a job
    /// whose disk has a telescope has.
    telescope: Option<TelescopeParams>,
}

impl Pinned {
    /// The revision's sky picture, if its sky is one: its batches trace
    /// into the session's pending texture and the picture pass paints the
    /// image ([`crate::sky_image`]).
    fn sky_image(&self) -> Option<&crate::SkyImage> {
        self.job.sky.image()
    }
}

impl Pinned {
    /// Binds the revision's groups, and its environment's if it has one,
    /// after `frame_group` at `@group(0)`.
    fn bind(&self, compute: &mut wgpu::ComputePass<'_>, frame_group: &wgpu::BindGroup) {
        compute.set_bind_group(0, frame_group, &[]);
        compute.set_bind_group(1, &self.group, &[]);
        if let Some(environment) = &self.environment {
            compute.set_bind_group(2, environment, &[]);
        }
    }
}

/// The batch in flight.
struct InFlight {
    assignment: Assignment,
    range: Range<u32>,
    /// Counter readbacks are tagged with it, so a stale count never counts
    /// for a later batch.
    serial: u64,
    /// The finished-ray count of the latest counter readback.
    finished: u32,
    /// The session's finished counter when the batch began.
    base: u32,
    /// The anti-aliasing sample it traces.
    sample: u32,
    /// Its parameters, written once when it began, and the frame bind
    /// group over them.
    params: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
}

/// One image being rendered, possibly across several revisions. It owns a
/// clone of its renderer, so a live view can keep it beside the renderer.
pub struct Session {
    renderer: Renderer,
    options: SessionOptions,
    width: u32,
    height: u32,
    batches: Vec<Range<u32>>,
    /// Rays of the batch the budget is for
    /// ([`SessionOptions::budget_reference`]).
    full_batch: u32,
    image: wgpu::Texture,
    diagnostics: wgpu::Texture,
    rays: wgpu::Buffer,
    /// Rays finished in the session so far, counted up across batches and
    /// never cleared (wrapping): a batch is done when the count has grown by
    /// its size since it began. Nothing between two batches rewrites a
    /// buffer the GPU may still be reading.
    finished: wgpu::Buffer,
    /// Wavefront active-ray ping-pong queues: 6 × batch_size u32s
    /// (prim A, prim B, shade A, shade B, wait A, wait B), 24 bytes a ray.
    queue: wgpu::Buffer,
    /// Wavefront queue control state (64 bytes, WGSL `QueueState`): indirect
    /// dispatch args for the primary, shading and wait queues, their active
    /// counts, their output atomics and the ping-pong parity.
    qstate: wgpu::Buffer,
    /// Indirect dispatch arguments copied from the first 36 bytes of `qstate`
    /// between compute passes (kept separate from `qstate` so WebGPU never
    /// sees the same buffer as both INDIRECT and STORAGE_READ_WRITE).
    indirect: wgpu::Buffer,
    /// What the session's finished counter stands at once every batch begun
    /// so far is done.
    counted: u32,
    probe_list: wgpu::Buffer,
    probe_rays: wgpu::Buffer,
    probe_count: u32,
    image_view: wgpu::TextureView,
    diagnostics_view: wgpu::TextureView,
    revisions: Vec<Pinned>,
    schedule: Schedule,
    in_flight: Option<InFlight>,
    serial: u64,
    counters: StagingRing,
    ray_ring: Option<StagingRing>,
    /// Ray readbacks submitted: (serial, offset, generation, revision, rays).
    readbacks: VecDeque<(u64, u32, Generation, [u8; 32], u32)>,
    /// Readbacks collected while waiting for a free ray slot, for the next
    /// step's progress.
    held: Vec<BatchReadback>,
    /// The anti-aliasing sample the latest revision is being traced with.
    sample: u32,
    /// A desert's running mean of each pixel's anti-aliasing samples, made
    /// when the first desert revision is pinned.
    means: Option<wgpu::Buffer>,
    /// A desert's resumable shadings, one per ray slot (WGSL `shades`),
    /// made when the first revision with a warp bubble is pinned: only a
    /// bubble starts one.
    shades: Option<wgpu::Buffer>,
    /// Linear-HDR post-processing target (accumulation, auto-exposure, bloom
    /// pyramid, diffraction spikes, tone mapping) for voyage star-sky jobs.
    voyage_post: Option<VoyagePostTarget>,
    /// What a picture sky's rays trace into, made when the first revision
    /// with a picture sky is pinned ([`crate::sky_image`]).
    sky_image: Option<SkyImageTarget>,
    /// The revision whose rays that target holds.
    sky_image_of: Option<Generation>,
    /// The telescope view's targets (raw intensities, blur, brightest
    /// pixel), made when the first revision with a telescope is pinned.
    telescope_post: Option<TelescopeTarget>,
    /// When true (set by `Session::finish` for offline stills), intermediate
    /// telescope samples only accumulate means and skip the blur/colourise
    /// passes until the final sample.
    defer_telescope_colourise: bool,
    /// Optional eye-adaptation buffer shared by [`crate::LiveRender`] across
    /// preview resizes and full-res refinement.
    shared_exposure: Option<wgpu::Buffer>,
    /// Elapsed seconds for smooth live eye adaptation (0.0 for deterministic
    /// stills).
    post_dt_sec: f32,
    /// Ray slots per batch.
    batch_size: u32,
}

fn is_voyage_star_sky(job: &GpuJob) -> bool {
    job.voyage.is_some() && job.sky == Sky::Stars
}

const COUNTER_SLOTS: usize = 3;
const RAY_SLOTS: usize = 2;

fn workgroups(count: u32) -> u32 {
    count.div_ceil(WORKGROUP_SIZE)
}

/// The 8-bit value of every f16 bit pattern of the image texture (which
/// holds 8-bit sRGB values / 255): one table lookup per channel.
fn byte_of_half() -> &'static [u8; 1 << 16] {
    static TABLE: OnceLock<Box<[u8; 1 << 16]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Box::new([0u8; 1 << 16]);
        for (bits, byte) in table.iter_mut().enumerate() {
            let v = half::f16::from_bits(bits as u16).to_f32();
            // NaN saturates to 0.
            *byte = (v * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        table
    })
}

/// Encodes a render pass that clears `texture` (a render attachment) to
/// transparent black.
pub(crate) fn clear_texture(encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture) {
    let view = texture.create_view(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("warp-sim clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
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
}

/// A texture of a session's pixels, which the integrator writes.
fn pixel_texture(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    (width, height): (u32, u32),
) -> wgpu::Texture {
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
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::TEXTURE_BINDING
            // Cleared by a render pass (`Session::retrace`).
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

/// The diagnostics texture of a session of `size`, or, when they are not
/// kept, the 1×1 stand-in: writes outside it are dropped (or clamped onto its
/// one texel), and nothing reads it.
fn diagnostics_texture(device: &wgpu::Device, keep: bool, size: (u32, u32)) -> wgpu::Texture {
    let size = if keep { size } else { (1, 1) };
    pixel_texture(device, "warp-sim diagnostics", DIAGNOSTICS_FORMAT, size)
}

/// Creates a buffer initialised with `contents` at creation, like
/// `wgpu::util::DeviceExt::create_buffer_init`, without panicking when the
/// device is already lost or out of memory: an invalid buffer leaves its
/// error to the enclosing `Renderer::scoped` / `Renderer::check`.
fn buffer_init(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    if contents.is_empty() {
        return device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: 0,
            usage,
            mapped_at_creation: false,
        });
    }
    let unpadded = contents.len() as wgpu::BufferAddress;
    let align_mask = wgpu::COPY_BUFFER_ALIGNMENT - 1;
    let padded = ((unpadded + align_mask) & !align_mask).max(wgpu::COPY_BUFFER_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: padded,
        usage,
        mapped_at_creation: true,
    });
    if let Ok(mut view) = buffer.get_mapped_range_mut(..) {
        view.slice(..contents.len()).copy_from_slice(contents);
        drop(view);
        buffer.unmap();
    }
    buffer
}

impl Renderer {
    /// Starts rendering `job`. Fails before any GPU work when the job does
    /// not pack or exceeds the device's limits, or, in a browser, when it
    /// asks to read rays back.
    pub fn session(&self, job: &GpuJob, options: SessionOptions) -> Result<Session, RenderError> {
        self.session_with_exposure(job, options, None)
    }

    pub(crate) fn session_with_exposure(
        &self,
        job: &GpuJob,
        options: SessionOptions,
        shared_exposure: Option<wgpu::Buffer>,
    ) -> Result<Session, RenderError> {
        // Reading rays back waits for the staging ring to drain.
        if options.read_back_rays {
            crate::device::blocking_allowed()?;
        }
        self.scoped(|| Session::new(self, job, options, shared_exposure, None))
    }

    /// A session that traces only `pixel`'s ray, one trial step a round
    /// ([`Session::encode_round`]), its first round still to come. It draws
    /// nothing: its image is a 1×1 stand-in.
    pub(crate) fn pixel_session(
        &self,
        job: &GpuJob,
        (x, y): (u32, u32),
    ) -> Result<Session, RenderError> {
        let (width, height) = (job.camera.width, job.camera.height);
        if x >= width || y >= height {
            return Err(RenderError::Limit(format!(
                "pixel ({x}, {y}) is outside the {width}x{height} image"
            )));
        }
        let options = SessionOptions {
            batch_size: Some(1),
            rhs_budget: TRIAL_COST,
            max_budget_scale: 1,
            read_diagnostics: false,
            ..Default::default()
        };
        self.scoped(|| {
            let mut session = Session::new(self, job, options, None, Some(y * width + x))?;
            if let Some(assignment) = session.schedule.start_next() {
                session.begin_batch(assignment);
            }
            Ok(session)
        })
    }

    /// Renders `job` to completion, handing each finished batch's rays to
    /// `visit` when `options.read_back_rays` is set. Blocks, so not in a
    /// browser ([`RenderError::Unsupported`]).
    pub fn render(
        &self,
        job: &GpuJob,
        options: SessionOptions,
        visit: impl FnMut(BatchReadback),
    ) -> Result<Frame, RenderError> {
        self.session(job, options)?.finish(visit)
    }
}

/// The most bytes one storage binding can hold on the device.
fn max_binding_bytes(limits: &wgpu::Limits) -> u64 {
    limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size)
}

/// Refuses a desert whose running means of the samples (8 bytes a pixel,
/// in one binding) would not fit the device's binding limit.
fn check_means(limits: &wgpu::Limits, width: u32, height: u32) -> Result<(), RenderError> {
    let means = 8 * u64::from(width) * u64::from(height);
    let most = max_binding_bytes(limits);
    if means > most {
        return Err(RenderError::Limit(format!(
            "a desert of {width}x{height} pixels needs {means} bytes of sample means, over the device's {most}-byte binding limit"
        )));
    }
    Ok(())
}

/// Whether a job has warp bubbles: only they start a resumable shading
/// (env_desert.wgsl's env_shade_begin).
fn has_bubbles(job: &GpuJob) -> bool {
    matches!(&job.metric, metric::Analytic::FlatSlice(b) if !b.is_empty())
}

/// Refuses resumable shadings (one Shade a ray slot, in one binding) that
/// would not fit the device's binding limit: a session started without a
/// desert sized its batches for its rays alone.
fn check_shades(limits: &wgpu::Limits, batch_size: u32) -> Result<(), RenderError> {
    let shades = crate::environment::SHADE_BYTES * u64::from(batch_size);
    let most = max_binding_bytes(limits);
    if shades > most {
        return Err(RenderError::Limit(format!(
            "batches of {batch_size} rays need {shades} bytes of shadings for a desert's warp bubbles, over the device's {most}-byte binding limit"
        )));
    }
    Ok(())
}

impl Session {
    fn new(
        renderer: &Renderer,
        job: &GpuJob,
        options: SessionOptions,
        shared_exposure: Option<wgpu::Buffer>,
        // The one pixel to trace, of all the image's.
        only: Option<u32>,
    ) -> Result<Self, RenderError> {
        job.validate()?;
        options.check()?;
        let device = &renderer.device;
        let limits = renderer.limits();
        let (width, height) = (job.camera.width, job.camera.height);
        let side = limits.max_texture_dimension_2d;
        if width > side || height > side {
            return Err(RenderError::Limit(format!(
                "{width}x{height} exceeds the device's {side}-pixel texture limit"
            )));
        }
        let pixels = job.pixel_count();
        let pixels = u32::try_from(pixels)
            .map_err(|_| RenderError::Limit(format!("{pixels} pixels exceed u32")))?;
        let ray_bytes = size_of::<GpuRay>() as u64;
        // A desert keeps a resumable shading per ray slot as well, once a
        // revision has a warp bubble; a live view adds one with a publish,
        // so every desert session's batches leave room for them.
        let slot_bytes = if job.desert.is_some() {
            ray_bytes.max(crate::environment::SHADE_BYTES)
        } else {
            ray_bytes
        };
        let by_binding = max_binding_bytes(&limits) / slot_bytes;
        let by_dispatch =
            u64::from(limits.max_compute_workgroups_per_dimension) * u64::from(WORKGROUP_SIZE);
        let device_max = by_binding.min(by_dispatch).min(u64::from(u32::MAX)) as u32;
        let asked = match options.batch_size {
            Some(0) => return Err(RenderError::Limit("batch size must be positive".into())),
            Some(n) if n > device_max => {
                return Err(RenderError::Limit(format!(
                    "batch size {n} exceeds the device's {device_max} rays"
                )));
            }
            Some(n) => n,
            None => device_max.min(DEFAULT_MAX_BATCH),
        };
        let batch_size = asked.min(pixels.max(1));
        let full_batch = options.budget_reference(batch_size);
        let mut probe_pixels = Vec::with_capacity(options.probes.len());
        for &(px, py) in &options.probes {
            if px >= width || py >= height {
                return Err(RenderError::Limit(format!(
                    "probe pixel ({px}, {py}) is outside the {width}x{height} image"
                )));
            }
            probe_pixels.push(py * width + px);
        }
        let probe_count = probe_pixels.len() as u32;
        if probe_pixels.is_empty() {
            // Bindings cannot be empty; no probe slot ever reads it.
            probe_pixels.push(u32::MAX);
        }

        let buffer = |label, size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as U;
        let image_size = only.map_or((width, height), |_| (1, 1));
        let image = pixel_texture(device, "warp-sim image", IMAGE_FORMAT, image_size);
        let diagnostics = diagnostics_texture(device, options.read_diagnostics, (width, height));
        let rays = buffer(
            "warp-sim rays",
            u64::from(batch_size) * ray_bytes,
            U::STORAGE | U::COPY_SRC,
        );
        let finished = buffer(
            "warp-sim finished",
            4,
            U::STORAGE | U::COPY_SRC | U::COPY_DST,
        );
        let queue = buffer(
            "warp-sim active queue",
            24 * u64::from(batch_size),
            U::STORAGE | U::COPY_SRC,
        );
        let qstate = buffer(
            "warp-sim queue state",
            64,
            U::STORAGE | U::COPY_SRC | U::COPY_DST,
        );
        let indirect = buffer("warp-sim indirect args", 36, U::INDIRECT | U::COPY_DST);
        // Written at creation: immutable for the session, no queue write needed
        // (COPY_SRC: the resource test reads it to see it alive).
        let probe_list = buffer_init(
            device,
            "warp-sim probe pixels",
            bytemuck::cast_slice(&probe_pixels),
            U::STORAGE | U::COPY_SRC,
        );
        let probe_rays = buffer(
            "warp-sim probe rays",
            ray_bytes * u64::from(probe_count.max(1)),
            U::STORAGE | U::COPY_SRC,
        );
        let image_view = image.create_view(&Default::default());
        let diagnostics_view = diagnostics.create_view(&Default::default());
        let batches = match only {
            Some(pixel) => std::iter::once(pixel..pixel + 1).collect(),
            None => schedule::batches(pixels, batch_size),
        };
        let mut session = Self {
            renderer: renderer.clone(),
            width,
            height,
            schedule: Schedule::new(batches.len()),
            batches,
            full_batch,
            image,
            diagnostics,
            rays,
            finished,
            queue,
            qstate,
            indirect,
            counted: 0,
            probe_list,
            probe_rays,
            probe_count,
            image_view,
            diagnostics_view,
            revisions: Vec::new(),
            in_flight: None,
            serial: 0,
            counters: StagingRing::new(device, COUNTER_SLOTS, 4, "warp-sim finished readback"),
            ray_ring: options.read_back_rays.then(|| {
                StagingRing::new(
                    device,
                    RAY_SLOTS,
                    u64::from(batch_size) * ray_bytes,
                    "warp-sim ray readback",
                )
            }),
            readbacks: VecDeque::new(),
            held: Vec::new(),
            sample: 0,
            means: None,
            shades: None,
            voyage_post: None,
            sky_image: None,
            sky_image_of: None,
            telescope_post: None,
            defer_telescope_colourise: false,
            shared_exposure,
            post_dt_sec: 0.0,
            batch_size,
            options,
        };
        if job.desert.is_some() || job.telescope().is_some() {
            check_means(&limits, width, height)?;
        }
        session.pin(0, job);
        renderer.check()?;
        Ok(session)
    }

    pub(crate) fn set_post_dt(&mut self, dt_sec: f32) {
        self.post_dt_sec = dt_sec;
    }

    /// The latest published revision.
    pub fn generation(&self) -> Generation {
        self.schedule.latest()
    }

    /// The batch being traced and its revision.
    pub fn in_flight(&self) -> Option<Assignment> {
        self.in_flight.as_ref().map(|f| f.assignment)
    }

    /// The progressive image: texels of finished rays hold their colour
    /// (sRGB bytes / 255) with alpha 1, texels not traced yet are zero.
    pub(crate) fn image(&self) -> &wgpu::Texture {
        &self.image
    }

    /// Each pixel's ray in numbers (class, steps, evaluations, revision
    /// word), zero where none has finished, if the session keeps them.
    pub(crate) fn diagnostics(&self) -> Option<&wgpu::Texture> {
        self.options.read_diagnostics.then_some(&self.diagnostics)
    }

    /// Keeps the diagnostics texture from now on, empty until rays write into
    /// it, or lets go of it. False, and nothing changes, while a batch is in
    /// flight: its dispatches still write into the texture there is.
    pub(crate) fn keep_diagnostics(&mut self, keep: bool) -> Result<bool, RenderError> {
        if self.options.read_diagnostics == keep {
            return Ok(true);
        }
        if self.in_flight.is_some() {
            return Ok(false);
        }
        let renderer = self.renderer.clone();
        renderer.scoped(|| {
            self.diagnostics.destroy();
            self.diagnostics = diagnostics_texture(&renderer.device, keep, self.size());
            self.diagnostics_view = self.diagnostics.create_view(&Default::default());
            self.options.read_diagnostics = keep;
            Ok(true)
        })
    }

    /// The image's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Rays in the session's largest batch: the image's pixels, or the
    /// batch size when the image takes several batches.
    pub fn batch_size(&self) -> u32 {
        self.batch_size
    }

    /// Rays of the batch the session's budget is for
    /// ([`SessionOptions::budget_reference`]).
    pub fn budget_batch(&self) -> u32 {
        self.full_batch
    }

    /// Anti-aliasing samples the latest revision takes.
    fn samples(&self) -> u32 {
        let latest = self.schedule.latest();
        self.revisions
            .iter()
            .find(|p| p.generation == latest)
            .map_or(1, |p| p.samples)
    }

    /// Whether the latest revision has samples left to trace once this
    /// pass is done.
    fn more_samples(&self) -> bool {
        self.sample + 1 < self.samples()
    }

    /// The share of the image traced on the latest revision, from the
    /// finished-ray counts read back so far, all its anti-aliasing samples
    /// counted: 1 when every batch is done with the last.
    pub fn traced_fraction(&self) -> f64 {
        let samples = self.samples();
        (f64::from(self.sample) + self.pass_fraction()) / f64::from(samples)
    }

    /// The share of the image the current pass has traced.
    fn pass_fraction(&self) -> f64 {
        let latest = self.schedule.latest();
        let mut traced: u64 = 0;
        for (batch, range) in self.batches.iter().enumerate() {
            let in_flight = self
                .in_flight
                .as_ref()
                .filter(|f| f.assignment.batch == batch);
            traced += match in_flight {
                Some(f) if f.assignment.generation == latest => {
                    u64::from(f.finished.min(range.end - range.start))
                }
                Some(_) => 0,
                None if self.schedule.is_queued(batch) => 0,
                None => u64::from(range.end - range.start),
            };
        }
        let pixels = u64::from(self.width) * u64::from(self.height);
        traced as f64 / pixels.max(1) as f64
    }

    /// How many revisions hold GPU parameters right now (at most two).
    pub fn pinned_revisions(&self) -> usize {
        self.revisions.len()
    }

    fn pin(&mut self, generation: Generation, job: &GpuJob) {
        let device = &self.renderer.device;
        // Written at creation, like BatchParams in begin_batch: no queue write
        // the GPU could race before the revision's first dispatch (COPY_SRC:
        // the resource test reads them to see them alive).
        let uniform = |label, bytes: &[u8]| {
            buffer_init(
                device,
                label,
                bytes,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_SRC,
            )
        };
        let scene = uniform(
            "warp-sim scene params",
            bytemuck::bytes_of(&job.scene_params()),
        );
        let render_params = job.render_params();
        let render = uniform("warp-sim render params", bytemuck::bytes_of(&render_params));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warp-sim revision"),
            layout: &self.renderer.pipelines.revision_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: scene.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: render.as_entire_binding(),
                },
            ],
        });
        let mut buffers = vec![scene, render];
        let mut textures = Vec::new();
        let mut pinned_plants = None;
        let (width, height) = (self.width, self.height);
        let (integrator, environment, density_map) = match &job.desert {
            Some(desert) => {
                let integrator = self.renderer.desert_integrator().clone();
                let terrain = self.renderer.terrain(&desert.terrain);
                let (plants, plant_origin) = self.renderer.plants(
                    desert,
                    &terrain,
                    [
                        job.camera.position[1],
                        job.camera.position[2],
                        job.camera.position[3],
                    ],
                );
                let atmosphere = self.renderer.atmosphere();
                let (sky_table, sky_view) = atmosphere.sky_view(
                    device,
                    &self.renderer.queue,
                    desert.sun,
                    desert.camera_r(job.camera.position[3]),
                );
                let means = self.means.get_or_insert_with(|| {
                    // Each pixel's mean: four 16-bit channels.
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("warp-sim sample means"),
                        size: 8 * u64::from(width) * u64::from(height),
                        usage: wgpu::BufferUsages::STORAGE,
                        mapped_at_creation: false,
                    })
                });
                let slots = u64::from(self.batch_size);
                let shades = if has_bubbles(job) {
                    self.shades.get_or_insert_with(|| {
                        device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("warp-sim shades"),
                            size: crate::environment::SHADE_BYTES * slots,
                            usage: wgpu::BufferUsages::STORAGE,
                            mapped_at_creation: false,
                        })
                    })
                } else {
                    // Without a bubble no shading resumes (env_shade_begin).
                    &self.renderer.no_shades
                };
                let params = uniform(
                    "warp-sim desert params",
                    bytemuck::bytes_of(&desert.params_with_plants(plant_origin)),
                );
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("warp-sim desert"),
                    layout: &self.renderer.pipelines.desert_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&terrain.heights),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&terrain.pyramid),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: means.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::TextureView(&atmosphere.transmittance),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::TextureView(&atmosphere.multi),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: wgpu::BindingResource::TextureView(&sky_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: wgpu::BindingResource::Sampler(&atmosphere.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: shades.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 9,
                            resource: wgpu::BindingResource::TextureView(&plants.cells),
                        },
                        wgpu::BindGroupEntry {
                            binding: 10,
                            resource: wgpu::BindingResource::TextureView(&plants.blocks),
                        },
                    ],
                });
                buffers.push(params);
                textures.push(sky_table);
                pinned_plants = Some(plants);
                // The stars show once the sun has set (env_desert.wgsl,
                // nightfall); by day the stand-in spares filling the map.
                let density_map = if desert.night() {
                    self.renderer.density_map().clone()
                } else {
                    self.renderer.no_density_map.clone()
                };
                (integrator, Some(group), density_map)
            }
            None if job.leads_to_hole() => (
                self.renderer.wormhole_to_hole_integrator().clone(),
                None,
                self.renderer.density_map().clone(),
            ),
            None if matches!(&job.metric, metric::Analytic::Wormhole(w) if w.black_bounce().is_some()) => {
                (
                    self.renderer.black_bounce_integrator().clone(),
                    None,
                    self.renderer.density_map().clone(),
                )
            }
            None if matches!(job.metric, metric::Analytic::Wormhole(_)) => (
                self.renderer.wormhole_integrator().clone(),
                None,
                self.renderer.density_map().clone(),
            ),
            None if job.voyage.is_some_and(|v| v.outside) => (
                self.renderer.passing_bubble_integrator().clone(),
                None,
                self.renderer.density_map().clone(),
            ),
            None if job.voyage.is_some() => (
                self.renderer.voyage_integrator().clone(),
                None,
                self.renderer.density_map().clone(),
            ),
            None if job.lattice.is_some() => (
                self.renderer.lattice_integrator().clone(),
                None,
                self.renderer.density_map().clone(),
            ),
            None => (
                self.renderer.stars_integrator().clone(),
                None,
                self.renderer.density_map().clone(),
            ),
        };
        let post_flags = is_voyage_star_sky(job).then_some(render_params.voyage_flags);
        let samples = if let Some(d) = &job.desert {
            d.samples
        } else if post_flags.is_some() {
            job.voyage.as_ref().map_or(1, |v| v.samples)
        } else if let Some(telescope) = job.telescope() {
            telescope.samples
        } else {
            1
        };
        self.revisions.push(Pinned {
            generation,
            job: job.clone(),
            group,
            environment,
            integrator,
            density_map,
            buffers,
            textures,
            _plants: pinned_plants,
            samples,
            post_flags,
            telescope: job.telescope().and_then(|t| t.params(job)),
        });
        if let Some(image) = job.sky.image() {
            // Uploaded now, not at the first batch's end: a picture the
            // device cannot hold fails the publish, inside its error scope.
            if let Some(pixels) = &image.pixels {
                self.renderer.sky_picture(pixels);
            }
            if self.sky_image.is_none() {
                // One texel where the session traces one pixel, matching
                // `voyage_post`: a single-pixel recorder never resolves a full
                // picture.
                self.sky_image = Some(SkyImageTarget::new(
                    &self.renderer.device,
                    self.image.width(),
                    self.image.height(),
                ));
            }
        }
        if job.telescope().is_some() && self.telescope_post.is_none() {
            // One texel where the session traces one pixel, matching
            // `sky_image` and `voyage_post`.
            self.telescope_post = Some(TelescopeTarget::new(
                &self.renderer.device,
                self.renderer.telescope_pipelines(),
                self.image.width(),
                self.image.height(),
                &self.image_view,
            ));
        }
        if is_voyage_star_sky(job) {
            let want_multi = job.voyage.as_ref().is_some_and(|v| v.samples > 1);
            let needs_new = self
                .voyage_post
                .as_ref()
                .is_none_or(|vp| vp.multi_sample() != want_multi);
            if needs_new {
                if let Some(old) = self.voyage_post.take() {
                    old.destroy();
                }
                let pipelines = self.renderer.voyage_post_pipelines();
                // One texel where the session traces one pixel: a texture drops
                // what is written beside it.
                let (width, height) = (self.image.width(), self.image.height());
                self.voyage_post = Some(VoyagePostTarget::new(
                    &self.renderer.device,
                    pipelines,
                    width,
                    height,
                    want_multi,
                    &self.image_view,
                    self.shared_exposure.clone(),
                ));
            }
        }
    }

    fn pinned(&self, generation: Generation) -> &Pinned {
        self.revisions
            .iter()
            .find(|p| p.generation == generation)
            .expect("an assigned generation is pinned")
    }

    /// Frees the parameters and sky-view tables of revisions nothing traces
    /// on any more: work already submitted with them still runs (WebGPU
    /// destroys a resource once the work queued before the call is done),
    /// and nothing is submitted with them again.
    fn release(&mut self) {
        let schedule = &self.schedule;
        self.revisions.retain(|p| {
            let keep = schedule.is_pinned(p.generation);
            if !keep {
                p.buffers.iter().for_each(wgpu::Buffer::destroy);
                p.textures.iter().for_each(wgpu::Texture::destroy);
            }
            keep
        });
    }

    /// Publishes a new revision of the scene (same image size). Every batch
    /// is traced again on it; the batch in flight finishes on its own
    /// revision or is cancelled, per `policy`.
    pub fn publish(&mut self, job: &GpuJob, policy: EditPolicy) -> Result<Generation, RenderError> {
        let renderer = self.renderer.clone();
        renderer.scoped(|| self.publish_scoped(job, policy))
    }

    fn publish_scoped(
        &mut self,
        job: &GpuJob,
        policy: EditPolicy,
    ) -> Result<Generation, RenderError> {
        job.validate()?;
        if (job.camera.width, job.camera.height) != (self.width, self.height) {
            return Err(RenderError::Limit(format!(
                "a revision of a {}x{} session must keep the image size, got {}x{}",
                self.width, self.height, job.camera.width, job.camera.height
            )));
        }
        if job.desert.is_some() || job.telescope().is_some() {
            check_means(&self.renderer.limits(), self.width, self.height)?;
        }
        if job.desert.is_some() && has_bubbles(job) {
            check_shades(&self.renderer.limits(), self.batch_size)?;
        }
        let (generation, cancelled) = self.schedule.publish(policy);
        self.sample = 0;
        self.pin(generation, job);
        if let Some(assignment) = cancelled {
            let flight = self
                .in_flight
                .take()
                .expect("the cancelled batch was in flight");
            debug_assert_eq!(flight.assignment, assignment);
            let mut encoder = self.renderer.encoder();
            self.pass(
                &mut encoder,
                &flight.frame_group,
                |i| &i.cancel,
                assignment.generation,
                flight.range.end - flight.range.start,
                1,
            );
            self.renderer.queue.submit([encoder.finish()]);
            self.end_batch(flight, false)?;
        }
        self.release();
        self.renderer.check()?;
        Ok(generation)
    }

    /// Publishes `job` with every ray in flight CANCELLED and clears the
    /// image, and the diagnostics where they are kept, so it shows nothing of
    /// an earlier revision: the live canvas's edit, whose picture is replaced
    /// rather than refined. Work already queued for the old revision runs
    /// before the clear.
    pub fn retrace(&mut self, job: &GpuJob) -> Result<Generation, RenderError> {
        let renderer = self.renderer.clone();
        renderer.scoped(|| {
            let generation = self.publish_scoped(job, EditPolicy::Cancel)?;
            let mut encoder = self.renderer.encoder();
            clear_texture(&mut encoder, &self.image);
            if let Some(diagnostics) = self.diagnostics() {
                clear_texture(&mut encoder, diagnostics);
            }
            if let Some(vp) = &self.voyage_post {
                vp.clear(&mut encoder);
            }
            if let Some(telescope) = &self.telescope_post {
                telescope.clear(&mut encoder);
            }
            self.renderer.queue.submit([encoder.finish()]);
            Ok(generation)
        })
    }

    /// Encodes one compute pass of the integrator's `entry` point on
    /// revision `generation`, in its environment: `rounds` dispatches over
    /// `invocations` threads.
    fn pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame_group: &wgpu::BindGroup,
        entry: fn(&Integrator) -> &wgpu::ComputePipeline,
        generation: Generation,
        invocations: u32,
        rounds: u32,
    ) {
        let pinned = self.pinned(generation);
        let mut compute = encoder.begin_compute_pass(&Default::default());
        compute.set_pipeline(entry(&pinned.integrator));
        pinned.bind(&mut compute, frame_group);
        for _ in 0..rounds {
            compute.dispatch_workgroups(workgroups(invocations), 1, 1);
        }
    }

    /// Does one unit of work without waiting for the GPU unless a staging
    /// ring is full: starts a batch, submits advance rounds, or finishes a
    /// batch whose rays have all terminated.
    pub fn step(&mut self) -> Result<Progress, RenderError> {
        let renderer = self.renderer.clone();
        renderer.scoped(|| self.step_scoped())
    }

    fn step_scoped(&mut self) -> Result<Progress, RenderError> {
        self.renderer.poll()?;
        let mut progress = Progress::default();
        self.collect(&mut progress)?;
        match &self.in_flight {
            None => {
                let mut next = self.schedule.start_next();
                if next.is_none() && self.more_samples() {
                    // Every batch has this sample: on to the next one.
                    self.sample += 1;
                    self.schedule.requeue();
                    next = self.schedule.start_next();
                }
                if let Some(assignment) = next {
                    self.begin_batch(assignment);
                }
            }
            Some(flight) if flight.finished >= flight.range.end - flight.range.start => {
                let flight = self.in_flight.take().expect("checked above");
                self.schedule.complete_current();
                self.end_batch(flight, true)?;
                self.release();
            }
            Some(_) => {
                if self.counters.pending() >= COUNTER_SLOTS {
                    let oldest = self.counters.oldest_pending().map(|(_, s)| s);
                    self.renderer.wait(oldest)?;
                    self.collect(&mut progress)?;
                    progress.waiting = self.counters.pending() >= COUNTER_SLOTS;
                } else {
                    self.submit_rounds();
                }
            }
        }
        progress.done = self.schedule.is_done()
            && !self.more_samples()
            && self.in_flight.is_none()
            && self.readbacks.is_empty()
            && self.held.is_empty();
        self.renderer.check()?;
        Ok(progress)
    }

    fn begin_batch(&mut self, assignment: Assignment) {
        let range = self.batches[assignment.batch].clone();
        let count = range.end - range.start;
        self.serial += 1;
        let base = self.counted;
        self.counted = base.wrapping_add(count);
        let params = BatchParams {
            offset: range.start,
            count,
            rhs_budget: self.options.batch_budget(self.full_batch, count),
            probe_count: self.probe_count,
            base,
            sample: self.sample,
            max_rhs_budget: self
                .options
                .rhs_budget
                .saturating_mul(self.options.max_budget_scale.max(1)),
            work_budget: self.full_batch.saturating_mul(self.options.rhs_budget),
        };
        // Written at creation: no queue write the GPU could still race.
        let params = buffer_init(
            &self.renderer.device,
            "warp-sim batch",
            bytemuck::bytes_of(&params),
            // COPY_SRC: the resource test reads it to see it alive.
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_SRC,
        );
        let pinned = self.pinned(assignment.generation);
        let frame_group = self.frame_group(
            &params,
            &pinned.density_map,
            pinned.post_flags.is_some(),
            pinned.sky_image().is_some(),
            pinned.telescope.is_some(),
        );
        let traces_picture = pinned.sky_image().is_some();
        let mut encoder = self.renderer.encoder();
        // The picture pass reads the rows beside a batch: none may hold rays
        // of an earlier revision.
        if traces_picture
            && self.sky_image_of != Some(assignment.generation)
            && let Some(target) = &self.sky_image
        {
            clear_texture(&mut encoder, target.pending());
        }
        encoder.clear_buffer(&self.qstate, 0, None);
        {
            let mut compute = encoder.begin_compute_pass(&Default::default());
            compute.set_pipeline(&pinned.integrator.init);
            pinned.bind(&mut compute, &frame_group);
            compute.dispatch_workgroups(workgroups(count), 1, 1);
            compute.set_pipeline(&pinned.integrator.prepare);
            compute.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&self.qstate, 0, &self.indirect, 0, 36);
        self.renderer.queue.submit([encoder.finish()]);
        if traces_picture {
            self.sky_image_of = Some(assignment.generation);
        }
        self.in_flight = Some(InFlight {
            assignment,
            range,
            serial: self.serial,
            finished: 0,
            base,
            sample: self.sample,
            params,
            frame_group,
        });
    }

    /// The frame bind group of a batch with parameters `params` on a
    /// revision that binds `density_map`.
    fn frame_group(
        &self,
        params: &wgpu::Buffer,
        density_map: &wgpu::TextureView,
        use_voyage_post: bool,
        use_sky_image: bool,
        use_telescope: bool,
    ) -> wgpu::BindGroup {
        let renderer = &self.renderer;
        let target_view = if use_sky_image {
            self.sky_image
                .as_ref()
                .expect("the pending texture is made when a picture sky is pinned")
                .pending_view()
        } else if use_telescope {
            self.telescope_post
                .as_ref()
                .expect("telescope target pinned for a telescope job")
                .raw_view()
        } else if use_voyage_post {
            self.voyage_post
                .as_ref()
                .expect("voyage post target pinned for voyage star-sky job")
                .hdr_sample_view()
        } else {
            &self.image_view
        };
        renderer
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("warp-sim frame"),
                layout: &renderer.pipelines.frame_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.rays.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(target_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.diagnostics_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: self.finished.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: self.probe_list.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: self.probe_rays.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::TextureView(density_map),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: self.queue.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: self.qstate.as_entire_binding(),
                    },
                ],
            })
    }

    fn submit_rounds(&mut self) {
        let flight = self.in_flight.as_ref().expect("a batch is in flight");
        let Some(slot) = self.counters.acquire() else {
            return;
        };
        let mut encoder = self.renderer.encoder();
        for _ in 0..self.options.rounds_per_submit {
            self.encode_round(&mut encoder);
        }
        encoder.copy_buffer_to_buffer(&self.finished, 0, self.counters.buffer(slot), 0, 4);
        let submission = self.renderer.queue.submit([encoder.finish()]);
        self.counters.submitted(slot, flight.serial, 4, submission);
    }

    /// Encodes one round of the batch in flight: every ray still on its way
    /// advances by at most the budget, then every shading that has started.
    pub(crate) fn encode_round(&self, encoder: &mut wgpu::CommandEncoder) {
        let flight = self.in_flight.as_ref().expect("a batch is in flight");
        let pinned = self.pinned(flight.assignment.generation);
        {
            let mut compute = encoder.begin_compute_pass(&Default::default());
            pinned.bind(&mut compute, &flight.frame_group);
            compute.set_pipeline(&pinned.integrator.advance);
            compute.dispatch_workgroups_indirect(&self.indirect, 0);
            compute.set_pipeline(&pinned.integrator.prepare);
            compute.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&self.qstate, 0, &self.indirect, 0, 36);
        {
            let mut compute = encoder.begin_compute_pass(&Default::default());
            pinned.bind(&mut compute, &flight.frame_group);
            compute.set_pipeline(&pinned.integrator.advance_shade);
            compute.dispatch_workgroups_indirect(&self.indirect, 12);
            compute.set_pipeline(&pinned.integrator.resolve_waits);
            compute.dispatch_workgroups_indirect(&self.indirect, 24);
        }
    }

    /// The ray states of the batch in flight.
    pub(crate) fn rays(&self) -> &wgpu::Buffer {
        &self.rays
    }

    /// Reads the batch's rays back (if asked), gathers its probe rays and
    /// frees the ray-state buffer for the next batch. Rays and probes are
    /// the first anti-aliasing sample's, through the pixels' centres, where
    /// the oracle's probe dump puts them; the later samples only refine the
    /// image.
    fn end_batch(&mut self, flight: InFlight, completed: bool) -> Result<(), RenderError> {
        let count = flight.range.end - flight.range.start;
        let bytes = u64::from(count) * size_of::<GpuRay>() as u64;
        let centres = flight.sample == 0;
        let mut slot = None;
        if self.ray_ring.is_some() && centres {
            loop {
                let ring = self.ray_ring.as_mut().expect("checked above");
                if let Some(s) = ring.acquire() {
                    slot = Some(s);
                    break;
                }
                let oldest = ring.oldest_pending().map(|(_, s)| s);
                self.renderer.wait(oldest)?;
                let mut progress = Progress::default();
                self.collect(&mut progress)?;
                // Nothing reads these batches while the ring is full: keep
                // them for the next step.
                self.held.extend(progress.batches);
            }
        }
        let mut encoder = self.renderer.encoder();
        if let (Some(ring), Some(s)) = (&self.ray_ring, slot) {
            encoder.copy_buffer_to_buffer(&self.rays, 0, ring.buffer(s), 0, bytes);
        }
        if self.probe_count > 0 && centres {
            self.pass(
                &mut encoder,
                &flight.frame_group,
                |i| &i.gather,
                flight.assignment.generation,
                self.probe_count,
                1,
            );
        }
        if completed {
            let pinned = self.pinned(flight.assignment.generation);
            if let Some(flags) = pinned.post_flags
                && let Some(vp) = &self.voyage_post
            {
                let dt = self.post_dt_sec;
                self.post_dt_sec = 0.0;
                vp.encode(
                    &self.renderer.queue,
                    &mut encoder,
                    self.renderer.voyage_post_pipelines(),
                    flight.range.start,
                    count,
                    flight.sample,
                    flags,
                    dt,
                );
            }
            // The telescope's blur and its normalisation need every pixel.
            let params = self.pinned(flight.assignment.generation).telescope;
            if self.schedule.is_done()
                && let Some(params) = params
                && let Some(telescope) = &self.telescope_post
            {
                let colourise = !self.defer_telescope_colourise || !self.more_samples();
                telescope.encode(
                    &self.renderer.queue,
                    &mut encoder,
                    self.renderer.telescope_pipelines(),
                    params,
                    flight.sample,
                    colourise,
                );
            }
        }
        // The picture pass, over the batch's rows and the rows beside them.
        let mut picture_params = None;
        if completed
            && let Some(image) = self.pinned(flight.assignment.generation).sky_image()
            && let Some(target) = &self.sky_image
        {
            picture_params = target.encode(
                &self.renderer,
                &mut encoder,
                image,
                &self.image_view,
                flight.range.start,
                count,
            );
        }
        let submission = self.renderer.queue.submit([encoder.finish()]);
        if let Some(params) = picture_params {
            params.destroy();
        }
        if let (Some(ring), Some(s)) = (self.ray_ring.as_mut(), slot) {
            ring.submitted(s, flight.serial, bytes, submission);
            let pinned = self.pinned(flight.assignment.generation);
            let revision = pinned.job.revision;
            self.readbacks.push_back((
                flight.serial,
                flight.range.start,
                flight.assignment.generation,
                revision,
                count,
            ));
        }
        // Its parameters go once the work queued with them is done.
        flight.params.destroy();
        Ok(())
    }

    /// Takes every mapped counter and ray readback.
    fn collect(&mut self, progress: &mut Progress) -> Result<(), RenderError> {
        progress.batches.append(&mut self.held);
        let in_flight = &mut self.in_flight;
        self.counters.collect(|serial, bytes| {
            if let Some(flight) = in_flight
                && flight.serial == serial
            {
                // Rays this batch finished: the session's count since the
                // batch began (wrapping; it never exceeds the batch's size).
                let total = u32::from_le_bytes(bytes[..4].try_into().expect("four bytes"));
                let count = total.wrapping_sub(flight.base);
                flight.finished = flight.finished.max(count);
            }
        })?;
        if let Some(ring) = &mut self.ray_ring {
            let readbacks = &mut self.readbacks;
            ring.collect(|serial, bytes| {
                let position = readbacks
                    .iter()
                    .position(|r| r.0 == serial)
                    .expect("every ray readback is recorded");
                let (_, offset, generation, revision, count) =
                    readbacks.remove(position).expect("found above");
                let rays: Vec<GpuRay> =
                    bytemuck::pod_collect_to_vec(&bytes[..count as usize * size_of::<GpuRay>()]);
                progress.batches.push(BatchReadback {
                    offset,
                    generation,
                    revision,
                    rays,
                });
            })?;
        }
        Ok(())
    }

    /// Steps until every batch is traced on the latest revision, handing
    /// each ray readback to `visit`, then reads the image, the diagnostics
    /// and the probes back. Blocks, so not in a browser.
    pub fn finish(mut self, mut visit: impl FnMut(BatchReadback)) -> Result<Frame, RenderError> {
        crate::device::blocking_allowed()?;
        self.defer_telescope_colourise = true;
        loop {
            let progress = self.step()?;
            progress.batches.into_iter().for_each(&mut visit);
            if progress.done {
                break;
            }
            if self.schedule.is_done() && !self.more_samples() && self.in_flight.is_none() {
                // Only readbacks are left: wait for them instead of spinning.
                let oldest = self.ray_ring.as_ref().and_then(|r| r.oldest_pending());
                self.renderer.wait(oldest.map(|(_, s)| s))?;
            }
        }
        self.read_frame()
    }

    /// Reads the image, the diagnostics and the probe rays back, waiting for
    /// all submitted work. Blocks, so not in a browser
    /// ([`RenderError::Unsupported`]).
    pub fn read_frame(&self) -> Result<Frame, RenderError> {
        self.renderer.scoped(|| self.read_frame_scoped())
    }

    fn read_frame_scoped(&self) -> Result<Frame, RenderError> {
        let width = self.width as usize;
        let pixels = width * self.height as usize;
        let mut rgba = vec![0u8; 4 * pixels];
        let byte_of_half = byte_of_half();
        self.read_texture(&self.image, 8, |y, texels| {
            let row = &mut rgba[4 * width * y as usize..][..4 * width];
            for (byte, half) in row.iter_mut().zip(texels.as_chunks::<2>().0) {
                *byte = byte_of_half[usize::from(u16::from_le_bytes(*half))];
            }
        })?;
        let mut diagnostics = Vec::new();
        if self.options.read_diagnostics {
            diagnostics = vec![[0u32; 4]; pixels];
            self.read_texture(&self.diagnostics, 16, |y, texels| {
                let row = &mut diagnostics[width * y as usize..][..width];
                bytemuck::cast_slice_mut::<[u32; 4], u8>(row).copy_from_slice(texels);
            })?;
        }
        Ok(Frame {
            width: self.width,
            height: self.height,
            rgba,
            diagnostics,
            probes: self.read_probes()?,
        })
    }

    /// The probe rays as of the last finished batch (zeroed, so ACTIVE, for
    /// probes not traced yet). Blocks until submitted work has finished: the
    /// CLI and the diff harness read them once, in the frame; a live view in
    /// a browser reads none.
    fn read_probes(&self) -> Result<Vec<GpuRay>, RenderError> {
        if self.probe_count == 0 {
            return Ok(Vec::new());
        }
        let bytes = u64::from(self.probe_count) * size_of::<GpuRay>() as u64;
        self.renderer.read_via_staging(
            bytes,
            |encoder, staging| {
                encoder.copy_buffer_to_buffer(&self.probe_rays, 0, staging, 0, bytes)
            },
            bytemuck::pod_collect_to_vec,
        )
    }

    /// Copies a texture back in strips of rows, each staging buffer at most
    /// 8 MiB and two of them in turn (the GPU copies one strip while the CPU
    /// reads the other), and hands every row's texels, unpadded, to
    /// `row(y, texels)` straight from the mapping.
    fn read_texture(
        &self,
        texture: &wgpu::Texture,
        texel_bytes: u32,
        mut row: impl FnMut(u32, &[u8]),
    ) -> Result<(), RenderError> {
        // Small enough that a 4K image takes several strips, so copying and
        // converting overlap (measured: 8 MiB strips beat 64 MiB ones by
        // about 2 ms on a 4K still), and staging memory stays bounded.
        const STRIP_BYTES: u32 = 8 << 20;
        let unpadded = self.width * texel_bytes;
        let padded = unpadded.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let rows_per_strip = (STRIP_BYTES / padded).clamp(1, self.height);
        let strips = self.height.div_ceil(rows_per_strip);
        let mut ring = StagingRing::new(
            &self.renderer.device,
            strips.min(2) as usize,
            u64::from(padded) * u64::from(rows_per_strip),
            "warp-sim texture readback",
        );
        // The first row not copied yet.
        let mut next = 0;
        loop {
            while next < self.height
                && let Some(slot) = ring.acquire()
            {
                let rows = rows_per_strip.min(self.height - next);
                let mut encoder = self.renderer.encoder();
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: next,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: ring.buffer(slot),
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(padded),
                            rows_per_image: Some(rows),
                        },
                    },
                    wgpu::Extent3d {
                        width: self.width,
                        height: rows,
                        depth_or_array_layers: 1,
                    },
                );
                let submission = self.renderer.queue.submit([encoder.finish()]);
                let bytes = u64::from(padded) * u64::from(rows);
                ring.submitted(slot, u64::from(next), bytes, submission);
                next += rows;
            }
            if ring.pending() == 0 {
                return Ok(());
            }
            if let Some((slot, submission)) = ring.oldest_pending() {
                self.renderer
                    .wait_until(Some(submission), || ring.is_settled(slot))?;
            }
            ring.collect(|first, data| {
                for (y, texels) in (first as u32..).zip(data.chunks_exact(padded as usize)) {
                    row(y, &texels[..unpadded as usize]);
                }
            })?;
        }
    }
}

impl Drop for Session {
    /// Frees the session's textures and buffers now. wgpu's WebGPU backend
    /// releases nothing when they are dropped, and a live view replaces its
    /// preview sessions whenever the preview size changes; work already
    /// submitted still finishes.
    fn drop(&mut self) {
        self.image.destroy();
        self.diagnostics.destroy();
        if let Some(vp) = &self.voyage_post {
            vp.destroy();
        }
        if let Some(target) = &self.sky_image {
            target.destroy();
        }
        if let Some(telescope) = &self.telescope_post {
            telescope.destroy();
        }
        for buffer in [
            &self.rays,
            &self.finished,
            &self.queue,
            &self.qstate,
            &self.indirect,
            &self.probe_list,
            &self.probe_rays,
        ]
        .into_iter()
        .chain(self.in_flight.as_ref().map(|f| &f.params))
        .chain(&self.means)
        .chain(&self.shades)
        {
            buffer.destroy();
        }
        for pinned in &self.revisions {
            pinned.buffers.iter().for_each(wgpu::Buffer::destroy);
            pinned.textures.iter().for_each(wgpu::Texture::destroy);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bytemuck::Zeroable;

    use super::*;

    // Value: protects=a session dropped with a batch in flight or between batches frees every GPU buffer and texture it held (the rays, the finished counts, the probe rays, the batch parameters, the probe list, every pinned revision's buffers, the image and the diagnostics), and a revision released by a publish frees its buffers, at once (wgpu's WebGPU backend frees nothing on drop, and a live view replaces preview sessions as the preview size changes), while the renderer goes on: the aborted readbacks leave no device error behind; fails_when=Session's Drop or release() stop destroying any one resource, or destroying one with work or maps pending breaks the next render; why_new=state-machines and testing review, T14 third pass, and the fourth pass (the old test probed rays with a write its usage forbids, so it failed whether or not the buffer was destroyed, and its between-batches case dropped in flight); seam=natively a destroyed resource fails validation when used as its usage allows, and each probe is checked to work before the drop; no_claim=the browser's own accounting
    /// What a dropped session or a released revision held is destroyed: each
    /// resource fails validation when used as its usage allows, where it
    /// worked before the drop, and the renderer renders on.
    #[test]
    fn dropped_sessions_and_released_revisions_free_their_resources() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let job = crate::job::tests::job();
        let edited = GpuJob {
            revision: [42; 32],
            ..job.clone()
        };
        let options = SessionOptions {
            batch_size: Some(200),
            read_diagnostics: false,
            ..Default::default()
        };
        let fails = |use_it: &dyn Fn()| {
            let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
            use_it();
            pollster::block_on(scope.pop()).is_some()
        };
        let scratch = r.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("warp-sim test probe"),
            size: 4,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let copy_from = |b: &wgpu::Buffer| {
            let mut encoder = r.encoder();
            encoder.copy_buffer_to_buffer(b, 0, &scratch, 0, 4);
            r.queue.submit([encoder.finish()]);
        };
        let write_to = |b: &wgpu::Buffer| r.queue.write_buffer(b, 0, &[0; 4]);
        let clear = |t: &wgpu::Texture| {
            let mut encoder = r.encoder();
            clear_texture(&mut encoder, t);
            r.queue.submit([encoder.finish()]);
        };
        for in_flight in [true, false] {
            let what = format!("in flight: {in_flight}");
            let mut s = r.session(&job, options.clone()).expect("session");
            while s.traced_fraction() == 0.0 || s.in_flight().is_some() != in_flight {
                s.step().expect("step");
            }
            assert!(
                s.traced_fraction() < 1.0,
                "{what}: the session is still tracing"
            );
            let read: Vec<wgpu::Buffer> = [
                s.rays.clone(),
                s.finished.clone(),
                s.queue.clone(),
                s.qstate.clone(),
                s.probe_list.clone(),
                s.probe_rays.clone(),
            ]
            .into_iter()
            .chain(s.in_flight.as_ref().map(|f| f.params.clone()))
            .chain(s.revisions.iter().flat_map(|p| p.buffers.iter().cloned()))
            .collect();
            let written: Vec<wgpu::Buffer> = vec![s.qstate.clone(), s.indirect.clone()];
            let textures = [s.image.clone(), s.diagnostics.clone()];
            // Controls: every probe works on a live resource.
            for (k, b) in read.iter().enumerate() {
                assert!(
                    !fails(&|| copy_from(b)),
                    "{what}: read buffer {k} before the drop"
                );
            }
            for (k, b) in written.iter().enumerate() {
                assert!(
                    !fails(&|| write_to(b)),
                    "{what}: written buffer {k} before the drop"
                );
            }
            for (k, t) in textures.iter().enumerate() {
                assert!(!fails(&|| clear(t)), "{what}: texture {k} before the drop");
            }
            drop(s);
            for (k, b) in read.iter().enumerate() {
                assert!(fails(&|| copy_from(b)), "{what}: read buffer {k}");
            }
            for (k, b) in written.iter().enumerate() {
                assert!(fails(&|| write_to(b)), "{what}: written buffer {k}");
            }
            for (k, t) in textures.iter().enumerate() {
                assert!(fails(&|| clear(t)), "{what}: texture {k}");
            }
            r.render(&job, options.clone(), |_| {})
                .expect("a render after the drop");
        }
        // A revision released by a publish: the first one's buffers.
        let mut s = r.session(&job, options.clone()).expect("session");
        while s.traced_fraction() == 0.0 || s.in_flight().is_none() {
            s.step().expect("step");
        }
        let first: Vec<wgpu::Buffer> = s.revisions[0].buffers.to_vec();
        s.publish(&edited, EditPolicy::Cancel).expect("publish");
        while s.in_flight().is_none() {
            s.step().expect("step");
        }
        assert!(
            s.revisions.iter().all(|p| p.generation != 0),
            "the first revision was released"
        );
        for (k, b) in first.iter().enumerate() {
            assert!(fails(&|| copy_from(b)), "released revision buffer {k}");
        }
        drop(s);
        r.render(&job, options, |_| {})
            .expect("a render after the drop");
    }

    #[test]
    fn the_half_table_decodes_the_byte_values_exactly() {
        let table = byte_of_half();
        // Every v/255 the shader stores (rounded to the nearest f16) reads
        // back as v.
        for v in 0..=255u8 {
            let bits = half::f16::from_f32(f32::from(v) / 255.0).to_bits();
            assert_eq!(table[usize::from(bits)], v);
        }
        // Out-of-range values saturate; NaN reads as 0.
        assert_eq!(table[usize::from(half::f16::from_f32(-2.0).to_bits())], 0);
        assert_eq!(table[usize::from(half::f16::INFINITY.to_bits())], 255);
        assert_eq!(table[usize::from(half::f16::NAN.to_bits())], 0);
    }

    #[test]
    fn default_budget_is_whole_trials() {
        assert_eq!(DEFAULT_RHS_BUDGET % TRIAL_COST, 0);
        // And every batch's, whatever its size.
        let options = SessionOptions::default();
        for count in [1, 9_975, 99_777, 315_000, DEFAULT_MAX_BATCH] {
            assert_eq!(
                options.batch_budget(DEFAULT_MAX_BATCH, count) % TRIAL_COST,
                0
            );
        }
        assert!(!options.read_back_rays && options.probes.is_empty());
    }

    /// A dispatch's work, rays times budget, is at most a full batch's:
    /// a full batch keeps the budget, a batch of 1/n of its rays gets n
    /// times as much up to the cap, and no budget overflows.
    #[test]
    fn a_smaller_batch_spends_the_same_work_a_dispatch() {
        let options = SessionOptions::default();
        let b = DEFAULT_RHS_BUDGET;
        let budget = |count| options.batch_budget(DEFAULT_MAX_BATCH, count);
        assert_eq!(budget(DEFAULT_MAX_BATCH), b);
        // A 1280×720 image: one batch of nearly a million rays.
        assert_eq!(budget(1280 * 720), b);
        // A third and a quarter of a full batch.
        assert_eq!(budget(748 * 421), 3 * b);
        assert_eq!(budget(1 << 18), 4 * b);
        // The smallest preview, 133×75, and anything smaller: the cap.
        assert_eq!(budget(133 * 75), MAX_BUDGET_SCALE * b);
        assert_eq!(budget(1), MAX_BUDGET_SCALE * b);
        assert_eq!(budget(0), MAX_BUDGET_SCALE * b);
        let full = u64::from(DEFAULT_MAX_BATCH) * u64::from(b);
        for count in [
            1u32,
            4096,
            65_536,
            99_777,
            315_000,
            921_600,
            DEFAULT_MAX_BATCH,
        ] {
            let work = u64::from(count) * u64::from(budget(count));
            assert!(work <= full, "{count} rays spend {work} > {full}");
        }
        // The unbounded budget of the tests stays unbounded.
        let unbounded = SessionOptions {
            rhs_budget: u32::MAX,
            ..Default::default()
        };
        assert_eq!(unbounded.batch_budget(DEFAULT_MAX_BATCH, 100), u32::MAX);
    }

    // Value: protects=a session given a smaller batch for a weaker device keeps the dispatch work its batch size and budget were qualified with; fails_when=the budget scales against DEFAULT_MAX_BATCH instead of the session's own full batch (a 65 536-ray session then gets the scale cap's times its budget on every full batch, and can hit the GPU watchdog); why_new=/code-review 2026-11-21; seam=SessionOptions::batch_budget (Session::begin_batch calls it with the unshortened batch size); no_claim=how a device's limits pick the default batch
    #[test]
    fn the_budget_scales_against_the_sessions_own_batch() {
        let options = SessionOptions {
            batch_size: Some(65_536),
            rhs_budget: 224,
            ..Default::default()
        };
        // A full batch keeps its budget; the last, shorter batch of an image
        // gets only as much more as it has fewer rays.
        assert_eq!(options.batch_budget(65_536, 65_536), 224);
        assert_eq!(options.batch_budget(65_536, 34_241), 224);
        assert_eq!(options.batch_budget(65_536, 16_384), 4 * 224);
        // A cap of 1 keeps every dispatch at the budget: the one-trial tests.
        let one = SessionOptions {
            rhs_budget: 1,
            max_budget_scale: 1,
            ..Default::default()
        };
        assert_eq!(one.batch_budget(DEFAULT_MAX_BATCH, 576), 1);
        assert!(one.check().is_ok());
        assert!(matches!(
            SessionOptions {
                max_budget_scale: 0,
                ..Default::default()
            }
            .check(),
            Err(RenderError::Limit(_))
        ));
    }

    /// A session scales its budget against its own batch unless it is told
    /// the batch the budget is for: alone, an image of a preview's size
    /// keeps the budget; as the preview of a larger image its dispatch
    /// spends more per ray and never more work than one of that image's.
    /// (With a million rays as every session's reference, Demo 6's previews
    /// of 150,000 rays and more held frames of 33 to 100 ms in Chrome.)
    #[test]
    fn a_preview_spends_at_most_its_images_work_a_dispatch() {
        let b = DEFAULT_RHS_BUDGET;
        let alone = SessionOptions::default();
        let preview = 421 * 237;
        assert_eq!(alone.budget_reference(preview), preview);
        assert_eq!(
            alone.batch_budget(alone.budget_reference(preview), preview),
            b
        );
        // Demo 6's canvas in the site's tests and its previews.
        let image = 748 * 421;
        let previewing = SessionOptions {
            budget_batch: Some(image),
            ..Default::default()
        };
        assert_eq!(previewing.budget_reference(preview), image);
        assert_eq!(previewing.batch_budget(image, preview), 3 * b);
        assert_eq!(previewing.batch_budget(image, 282 * 159), 7 * b);
        assert_eq!(
            previewing.batch_budget(image, 133 * 75),
            MAX_BUDGET_SCALE * b
        );
        // A preview as large as its image, or larger, keeps the budget.
        assert_eq!(previewing.batch_budget(image, image), b);
        assert_eq!(previewing.batch_budget(image, 2 * image), b);
        for count in [1u32, 9_975, 44_838, 99_777, 150_000, 300_000, image] {
            let work = u64::from(count) * u64::from(previewing.batch_budget(image, count));
            assert!(work <= u64::from(image) * u64::from(b), "{count} rays");
        }
        assert!(matches!(
            SessionOptions {
                budget_batch: Some(0),
                ..Default::default()
            }
            .check(),
            Err(RenderError::Limit(_))
        ));
    }

    // Value: protects=a session refuses a rounds_per_submit that would record billions of dispatches on the CPU (or none); fails_when=the check is dropped or its bounds move; why_new=adversarial review at /ship, D15 A; seam=SessionOptions::check (Session::new calls it); no_claim=rhs_budget, whose unbounded value tests use on purpose
    #[test]
    fn sessions_refuse_unbounded_rounds() {
        let with = |rounds| SessionOptions {
            rounds_per_submit: rounds,
            ..Default::default()
        };
        assert!(with(1).check().is_ok() && with(MAX_ROUNDS_PER_SUBMIT).check().is_ok());
        for rounds in [0, MAX_ROUNDS_PER_SUBMIT + 1, u32::MAX] {
            assert!(
                matches!(with(rounds).check(), Err(RenderError::Limit(_))),
                "{rounds}"
            );
        }
        assert!(SessionOptions::default().check().is_ok());
    }

    /// A flat desert seen from ten metres up, looking down at 53°: every
    /// ray meets the ground.
    pub(crate) fn flat_desert_job(samples: u32) -> GpuJob {
        use std::sync::Arc;

        use crate::CameraRays;
        use crate::environment::{Desert, Layer, Site, Terrain, sun_direction};

        let layer = Layer {
            west: -500.0,
            north: 500.0,
            cell: 1000.0,
            columns: 2,
            rows: 2,
            heights: vec![0.0; 4],
        };
        let base = crate::job::tests::job();
        GpuJob {
            metric: metric::Analytic::Minkowski,
            camera: CameraRays {
                position: [0.0, 0.0, -30.0, 10.0],
                u: [1.0, 0.0, 0.0, 0.0],
                forward: [0.0, 0.0, 0.6, -0.8],
                right: [0.0, 1.0, 0.0, 0.0],
                up: [0.0, 0.0, 0.8, 0.6],
                ..base.camera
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
                samples,
            }),
            ..base
        }
    }

    // Value: protects=a desert's image and diagnostics do not depend on the budget: a ray that meets the ground is shaded once, after advance's loop, with the surface and chord of the step that met it, whether the dispatch made one trial or all of them, and whether the shading is done there or handed on (a bubble's resumable shading); fails_when=the shading after the loop reads a state the loop moved on from, a ray that ends in a later dispatch is shaded twice or not at all, or a scaled budget changes a pixel; why_new=the budget tests render Schwarzschild and bubble jobs without an environment, where nothing is shaded; seam=none; no_claim=that the colours are right (the validation page's references)
    /// One trial a dispatch, four, or every trial in one: the same desert,
    /// byte for byte, without a bubble and with one.
    #[test]
    fn the_budget_does_not_change_a_deserts_image() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let plain = flat_desert_job(1);
        let bubble = GpuJob {
            metric: metric::Analytic::FlatSlice(
                metric::FlatSlice::new(&[metric::WarpBubble {
                    // On the shadow rays of the ground in view (the sun at
                    // azimuth 220°), so their shading is the resumable one.
                    centre: [-15.8, -41.3, 17.2],
                    radius: 5.0,
                    sigma: 1.0,
                    speed: 0.0,
                    direction: [0.0, 0.0, 1.0],
                    lapse: 1.0,
                    shape: metric::BubbleShape::Sphere,
                }])
                .expect("a valid bubble"),
            ),
            revision: [42; 32],
            ..plain.clone()
        };
        let mut most = Vec::new();
        for (name, job) in [("plain", &plain), ("bubble", &bubble)] {
            let pixels = job.pixel_count() as u32;
            let frame = |options: SessionOptions| r.render(job, options, |_| {}).expect("render");
            let whole = frame(SessionOptions {
                rhs_budget: u32::MAX,
                ..Default::default()
            });
            assert!(
                whole.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
                "{name}: every pixel is drawn"
            );
            let one_trial = frame(SessionOptions {
                rhs_budget: TRIAL_COST,
                max_budget_scale: 1,
                ..Default::default()
            });
            let four = frame(SessionOptions {
                rhs_budget: TRIAL_COST,
                budget_batch: Some(4 * pixels),
                ..Default::default()
            });
            for (budget, other) in [("one trial", &one_trial), ("four", &four)] {
                assert!(whole.rgba == other.rgba, "{name}: the image at {budget}");
                assert!(
                    whole.diagnostics == other.diagnostics,
                    "{name}: the diagnostics at {budget}"
                );
            }
            // The camera rays cross flat space (the bubble sits on shadow
            // rays only), where one exact step reaches the ground or the
            // sky. The work that spans dispatches is the bubble's shading,
            // checked by its evaluations below.
            let trials = whole.diagnostics.iter().map(|d| d[1]).max().unwrap();
            assert_eq!(trials, 1, "{name}: {trials} steps at most");
            most.push(whole.diagnostics.iter().map(|d| d[2]).max().unwrap());
        }
        // The bubble's lensed shadow rays spend more RHS evaluations than four
        // trials allow (4 × TRIAL_COST), so they span several dispatches at
        // both the one-trial and four-trial budgets, and far more than the
        // plain desert's exact flat-space steps.
        assert!(
            most[1] > 4 * TRIAL_COST && most[1] > 3 * most[0],
            "{} evaluations at most with the bubble against {} without",
            most[1],
            most[0]
        );
    }

    // Value: protects=a desert session makes its resumable shadings (160 bytes a ray slot) only once a revision with a warp bubble is pinned, binds the renderer's one-Shade stand-in before, and its Drop destroys them (wgpu's WebGPU backend frees nothing on drop, and a live view replaces preview sessions as the preview size changes); fails_when=Session's Drop stops destroying `shades`, a bubble-less desert allocates them, or they are sized for fewer slots than a batch; why_new=review finding (the drop test's Schwarzschild job never made them, and a dropped desert session leaked up to 168 MB); seam=natively a destroyed buffer fails validation when bound, and the probe is checked to work before the drop; no_claim=the browser's own accounting
    /// Only a bubble's revision makes the shadings, and the drop frees them.
    #[test]
    fn a_bubble_makes_the_shadings_and_a_dropped_session_frees_them() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let plain = flat_desert_job(1);
        let bubble = GpuJob {
            metric: metric::Analytic::FlatSlice(
                metric::FlatSlice::new(&[metric::WarpBubble {
                    centre: [0.0, 30.0, 10.0],
                    radius: 5.0,
                    sigma: 1.0,
                    speed: 0.0,
                    direction: [0.0, 0.0, 1.0],
                    lapse: 1.0,
                    shape: metric::BubbleShape::Sphere,
                }])
                .expect("a valid bubble"),
            ),
            revision: [42; 32],
            ..plain.clone()
        };
        let options = SessionOptions {
            batch_size: Some(64),
            read_diagnostics: false,
            ..Default::default()
        };
        let layout = r
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("warp-sim test probe"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let bind_fails = |b: &wgpu::Buffer| {
            let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let _group = r.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("warp-sim test probe"),
                layout: &layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: b.as_entire_binding(),
                }],
            });
            pollster::block_on(scope.pop()).is_some()
        };

        // Without a bubble: the stand-in, and a publish adding one makes
        // them.
        let mut s = r.session(&plain, options.clone()).expect("session");
        assert!(s.shades.is_none(), "a desert without a bubble");
        s.publish(&bubble, EditPolicy::Cancel).expect("publish");
        let shades = s.shades.clone().expect("the bubble's revision");
        assert_eq!(
            shades.size(),
            crate::environment::SHADE_BYTES * u64::from(s.batch_size)
        );
        s.step().expect("step");
        assert!(!bind_fails(&shades), "the shadings before the drop");
        drop(s);
        assert!(bind_fails(&shades), "the shadings after the drop");

        // A session started on the bubble makes them at once.
        let s = r.session(&bubble, options.clone()).expect("session");
        assert!(s.shades.is_some(), "a desert with a bubble");
        drop(s);
        r.render(&plain, options, |_| {})
            .expect("a render after the drop");
    }

    // Value: protects=a desert session traces every anti-aliasing sample before it is done (its traced fraction rising to 1 only on the last), and a publish part way through starts the samples again on the new revision, ending in the image a session with no edit gives, under either edit policy; fails_when=Schedule::requeue or Session::sample stop advancing or resetting, done arrives after the first sample, or a publish keeps the old samples' mean; why_new=review finding (no session-level test of the anti-aliasing passes; the poster test compares the code with itself); seam=none (a flat desert seen from above, every ray on the ground); no_claim=how the samples are placed (env_desert.wgsl's R2 sequence)
    #[test]
    fn a_desert_traces_every_sample_and_starts_them_again_on_a_publish() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let samples = 4;
        let job = flat_desert_job(samples);
        let options = SessionOptions {
            batch_size: Some(64),
            read_diagnostics: false,
            ..Default::default()
        };
        let alone = r.render(&job, options.clone(), |_| {}).expect("render");

        // Each pass raises the traced fraction; done comes with the last.
        let mut s = r.session(&job, options.clone()).expect("session");
        let mut last = 0.0;
        loop {
            let progress = s.step().expect("step");
            let traced = s.traced_fraction();
            assert!(traced >= last, "{traced} after {last}");
            last = traced;
            if traced == 1.0 {
                assert_eq!(s.sample, samples - 1, "whole only on the last sample");
            }
            if progress.done {
                assert_eq!((s.sample, traced), (samples - 1, 1.0));
                break;
            }
        }

        // A publish part way through starts the samples again.
        for policy in [EditPolicy::Cancel, EditPolicy::Finish] {
            let mut s = r.session(&job, options.clone()).expect("session");
            while s.sample < 2 {
                s.step().expect("step");
            }
            let edited = GpuJob {
                revision: [42; 32],
                ..job.clone()
            };
            s.publish(&edited, policy).expect("publish");
            assert_eq!(s.sample, 0, "{policy:?}");
            let frame = s.finish(|_| {}).expect("finish");
            assert!(
                frame.rgba == alone.rgba,
                "{policy:?}: the image differs from an unedited session's"
            );
        }
    }

    // Value: protects=the size rule for a desert's sample means: 8 bytes a pixel against the smaller of the binding and buffer limits, refused as RenderError::Limit; fails_when=check_means compares the wrong size or limit; why_new=review finding (the first revision skipped the check, now called from Session::new and publish_scoped); seam=check_means on chosen limits; no_claim=that both paths call it (no GPU with small limits here), the device's actual limits
    #[test]
    fn oversized_sample_means_are_a_limit_error() {
        let limits = wgpu::Limits {
            max_storage_buffer_binding_size: 1024,
            ..Default::default()
        };
        assert!(matches!(
            check_means(&limits, 16, 16),
            Err(RenderError::Limit(_))
        ));
        assert!(check_means(&limits, 8, 16).is_ok());
    }

    // Value: protects=a desert with warp bubbles published into a session whose batches were sized for its rays alone is refused as RenderError::Limit when one 160-byte Shade a slot passes the binding limit, not left to fail bind-group validation; fails_when=check_shades compares the wrong size or limit; why_new=review finding (/ship p1: a stars session's batches can hold 1<<20 slots, 168 MB of shadings); seam=check_shades on chosen limits; no_claim=that publish calls it (no GPU with small limits here)
    #[test]
    fn oversized_shadings_are_a_limit_error() {
        let limits = wgpu::Limits {
            max_storage_buffer_binding_size: 1600,
            ..Default::default()
        };
        assert!(matches!(
            check_shades(&limits, 11),
            Err(RenderError::Limit(_))
        ));
        assert!(check_shades(&limits, 10).is_ok());
    }

    #[test]
    fn workgroups_round_up() {
        assert_eq!(workgroups(1), 1);
        assert_eq!(workgroups(64), 1);
        assert_eq!(workgroups(65), 2);
        assert_eq!(workgroups(0), 0);
    }

    // Value: protects=1-pixel-wide and 1-pixel-tall multi-sample desert renders with warp bubbles terminate cleanly without deadlocking in resolve_waits on samples where ox=1 or oy=1 leaves no anchor pixel; fails_when=advance places pixels into STATUS_SHADOW_WAIT on 1-pixel strips or resolve_waits waits on another STATUS_SHADOW_WAIT pixel; why_new=review finding (specialist-batched): GpuJob::validate allows width==1 or height==1 and no existing test rendered 1xN or Nx1 multi-sample lensed deserts; seam=none; no_claim=visual accuracy of 1-pixel strips
    #[test]
    fn one_pixel_strip_desert_with_bubble_terminates() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let base = flat_desert_job(4);
        let bubble_metric = metric::Analytic::FlatSlice(
            metric::FlatSlice::new(&[metric::WarpBubble {
                centre: [-15.8, -41.3, 17.2],
                radius: 5.0,
                sigma: 1.0,
                speed: 0.0,
                direction: [0.0, 0.0, 1.0],
                lapse: 1.0,
                shape: metric::BubbleShape::Sphere,
            }])
            .expect("a valid bubble"),
        );
        for (width, height) in [(1, 4), (4, 1)] {
            let mut job = base.clone();
            job.metric = bubble_metric;
            job.camera.width = width;
            job.camera.height = height;
            job.camera.aspect = f64::from(width) / f64::from(height);
            let frame = r
                .render(&job, SessionOptions::default(), |_| {})
                .unwrap_or_else(|e| panic!("{width}x{height}: {e}"));
            assert_eq!(frame.rgba.len(), (width * height * 4) as usize);
        }
    }

    #[test]
    fn zeroed_ray_is_active() {
        assert_eq!(
            GpuRay::zeroed().class(),
            Some(geodesic::TerminationClass::Active)
        );
    }
}
