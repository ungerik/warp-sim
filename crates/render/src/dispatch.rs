//! The dispatch loop: persistent ray-state batches advanced by a fixed budget
//! of right-hand-side evaluations per dispatch, per-revision parameter
//! pinning, progressive output and non-blocking readback.
//!
//! ```text
//! GpuJob (revision R) ──► params[R]: SceneParams + RenderParams, one bind group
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
//!   class ∈ {SKY, CAPTURED, MAX_STEPS, STEP_UNDERFLOW, NULL_DRIFT_EXCEEDED,     │
//!            OUT_OF_DOMAIN, INVALID_METRIC}?                                   │
//!         │ yes: image + diagnostics texel (class, steps, rhs, rev),           │ no: ACTIVE,
//!         │      finished += 1                                                 │ state kept
//!         └────────────────────────────────────────────────────────────────────┘
//!   after each submission: finished ──copy──► counter ring ──map──► CPU
//!   finished == batch size ──► copy rays ──► ray ring (optional), gather probes,
//!                              next batch
//!   publish(R') ──► params[R'], every batch queued again on R';
//!                   batch in flight finishes on R (Finish) or is CANCELLED (Cancel)
//!   device lost / uncaptured error ──► RenderError::Device on the next step
//! ```

use std::collections::VecDeque;
use std::ops::Range;

use crate::device::{DIAGNOSTICS_FORMAT, IMAGE_FORMAT};
use crate::layout::{BatchParams, GpuRay};
use crate::schedule::{self, Assignment, EditPolicy, Generation, Schedule};
use crate::shader::WORKGROUP_SIZE;
use crate::staging::StagingRing;
use crate::{GpuJob, RenderError, Renderer};

/// Largest default batch: about 100 MB of ray state.
pub const DEFAULT_MAX_BATCH: u32 = 1 << 20;

/// Right-hand-side evaluations one trial step costs at most: six stages
/// (FSAL) and the re-evaluation after an accepted step's null re-projection
/// (WGSL `TRIAL_COST`).
pub const TRIAL_COST: u32 = 7;

/// Default right-hand-side budget per ray and dispatch: 32 trial steps.
pub const DEFAULT_RHS_BUDGET: u32 = TRIAL_COST * 32;

/// How a session uses the device; the batch size and the budget are qualified
/// together on the target device (they bound one dispatch's duration).
#[derive(Clone, Debug, PartialEq)]
pub struct SessionOptions {
    /// Rays per batch (the ray-state buffer's length); `None` takes as many
    /// as the device's storage-binding limit allows, at most
    /// [`DEFAULT_MAX_BATCH`].
    pub batch_size: Option<u32>,
    /// Right-hand-side evaluations one advance dispatch may spend per ray
    /// (an attempted step costs at most [`TRIAL_COST`], rejected ones
    /// included); at least one trial is made whatever the budget.
    pub rhs_budget: u32,
    /// Advance dispatches per queue submission.
    pub rounds_per_submit: u32,
    /// Read every finished batch's rays back ([`Progress::batches`]).
    pub read_back_rays: bool,
    /// Pixels (x, y) whose final rays [`Session::read_probes`] returns, in
    /// this order; duplicates allowed.
    pub probes: Vec<(u32, u32)>,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            batch_size: None,
            rhs_budget: DEFAULT_RHS_BUDGET,
            rounds_per_submit: 4,
            read_back_rays: false,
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
}

/// The finished image of a session.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Row-major 8-bit sRGB RGBA, `width·height·4` bytes.
    pub rgba: Vec<u8>,
    /// Row-major diagnostics texels: (class, steps, right-hand-side
    /// evaluations, revision word).
    pub diagnostics: Vec<[u32; 4]>,
    /// The rays of [`SessionOptions::probes`], in that order.
    pub probes: Vec<GpuRay>,
}

/// One published revision's GPU parameters.
struct Pinned {
    generation: Generation,
    job: GpuJob,
    group: wgpu::BindGroup,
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
}

/// One image being rendered, possibly across several revisions.
pub struct Session<'r> {
    renderer: &'r Renderer,
    options: SessionOptions,
    width: u32,
    height: u32,
    batches: Vec<Range<u32>>,
    image: wgpu::Texture,
    diagnostics: wgpu::Texture,
    rays: wgpu::Buffer,
    batch_params: wgpu::Buffer,
    finished: wgpu::Buffer,
    probe_rays: wgpu::Buffer,
    probe_count: u32,
    frame_group: wgpu::BindGroup,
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
}

const COUNTER_SLOTS: usize = 3;
const RAY_SLOTS: usize = 2;

fn workgroups(count: u32) -> u32 {
    count.div_ceil(WORKGROUP_SIZE)
}

/// The f32 value of an IEEE 754 half (f16) bit pattern.
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exponent = u32::from((bits >> 10) & 0x1f);
    let mantissa = u32::from(bits & 0x3ff);
    let magnitude = match (exponent, mantissa) {
        (0, 0) => 0,
        // Subnormal: mantissa · 2^−24.
        (0, m) => {
            // Subnormal: m · 2^−24.
            let v = m as f32 * 2f32.powi(-24);
            return if sign != 0 { -v } else { v };
        }
        (0x1f, m) => 0x7f80_0000 | (m << 13),
        (e, m) => ((e + 127 - 15) << 23) | (m << 13),
    };
    f32::from_bits(sign | magnitude)
}

impl Renderer {
    /// Starts rendering `job`. Fails before any GPU work when the job does
    /// not pack or exceeds the device's limits.
    pub fn session(
        &self,
        job: &GpuJob,
        options: SessionOptions,
    ) -> Result<Session<'_>, RenderError> {
        let session = Session::new(self, job, options)?;
        Ok(session)
    }

    /// Renders `job` to completion, handing each finished batch's rays to
    /// `visit` when `options.read_back_rays` is set.
    pub fn render(
        &self,
        job: &GpuJob,
        options: SessionOptions,
        visit: impl FnMut(BatchReadback),
    ) -> Result<Frame, RenderError> {
        self.session(job, options)?.finish(visit)
    }
}

impl<'r> Session<'r> {
    fn new(
        renderer: &'r Renderer,
        job: &GpuJob,
        options: SessionOptions,
    ) -> Result<Self, RenderError> {
        job.validate()?;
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
        let by_binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size)
            / ray_bytes;
        let by_dispatch =
            u64::from(limits.max_compute_workgroups_per_dimension) * u64::from(WORKGROUP_SIZE);
        let device_max = by_binding.min(by_dispatch).min(u64::from(u32::MAX)) as u32;
        let batch_size = match options.batch_size {
            Some(0) => return Err(RenderError::Limit("batch size must be positive".into())),
            Some(n) if n > device_max => {
                return Err(RenderError::Limit(format!(
                    "batch size {n} exceeds the device's {device_max} rays"
                )));
            }
            Some(n) => n,
            None => device_max.min(DEFAULT_MAX_BATCH),
        }
        .min(pixels.max(1));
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

        let texture = |label, format| {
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
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let buffer = |label, size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as U;
        let image = texture("warp-sim image", IMAGE_FORMAT);
        let diagnostics = texture("warp-sim diagnostics", DIAGNOSTICS_FORMAT);
        let rays = buffer(
            "warp-sim rays",
            u64::from(batch_size) * ray_bytes,
            U::STORAGE | U::COPY_SRC,
        );
        let batch_params = buffer(
            "warp-sim batch",
            size_of::<BatchParams>() as u64,
            U::UNIFORM | U::COPY_DST,
        );
        let finished = buffer(
            "warp-sim finished",
            4,
            U::STORAGE | U::COPY_SRC | U::COPY_DST,
        );
        let probe_list = buffer(
            "warp-sim probe pixels",
            4 * probe_pixels.len() as u64,
            U::STORAGE | U::COPY_DST,
        );
        renderer
            .queue
            .write_buffer(&probe_list, 0, bytemuck::cast_slice(&probe_pixels));
        let probe_rays = buffer(
            "warp-sim probe rays",
            ray_bytes * u64::from(probe_count.max(1)),
            U::STORAGE | U::COPY_SRC,
        );
        let image_view = image.create_view(&Default::default());
        let diagnostics_view = diagnostics.create_view(&Default::default());
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warp-sim frame"),
            layout: &renderer.pipelines.frame_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: rays.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&image_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&diagnostics_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: batch_params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: finished.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: probe_list.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: probe_rays.as_entire_binding(),
                },
            ],
        });
        let batches = schedule::batches(pixels, batch_size);
        let mut session = Self {
            renderer,
            width,
            height,
            schedule: Schedule::new(batches.len()),
            batches,
            image,
            diagnostics,
            rays,
            batch_params,
            finished,
            probe_rays,
            probe_count,
            frame_group,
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
            options,
        };
        session.pin(0, job);
        renderer.check()?;
        Ok(session)
    }

    /// Image width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Rays per batch.
    pub fn batch_size(&self) -> u32 {
        self.batches.first().map_or(0, |b| b.end - b.start)
    }

    /// The image texture (8-bit sRGB values / 255 in rgba16float); pixels not
    /// finished yet are zero.
    pub fn image(&self) -> &wgpu::Texture {
        &self.image
    }

    /// The latest published revision.
    pub fn generation(&self) -> Generation {
        self.schedule.latest()
    }

    /// The batch being traced and its revision.
    pub fn in_flight(&self) -> Option<Assignment> {
        self.in_flight.as_ref().map(|f| f.assignment)
    }

    /// How many revisions hold GPU parameters right now (at most two).
    pub fn pinned_revisions(&self) -> usize {
        self.revisions.len()
    }

    fn pin(&mut self, generation: Generation, job: &GpuJob) {
        let device = &self.renderer.device;
        let uniform = |label, bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.renderer.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let scene = uniform(
            "warp-sim scene params",
            bytemuck::bytes_of(&job.scene_params()),
        );
        let render = uniform(
            "warp-sim render params",
            bytemuck::bytes_of(&job.render_params()),
        );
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
        self.revisions.push(Pinned {
            generation,
            job: job.clone(),
            group,
        });
    }

    fn pinned(&self, generation: Generation) -> &Pinned {
        self.revisions
            .iter()
            .find(|p| p.generation == generation)
            .expect("an assigned generation is pinned")
    }

    /// Drops the parameters of revisions nothing traces on any more (wgpu
    /// keeps them alive until submitted work using them has finished).
    fn release(&mut self) {
        let schedule = &self.schedule;
        self.revisions.retain(|p| schedule.is_pinned(p.generation));
    }

    /// Publishes a new revision of the scene (same image size). Every batch
    /// is traced again on it; the batch in flight finishes on its own
    /// revision or is cancelled, per `policy`.
    pub fn publish(&mut self, job: &GpuJob, policy: EditPolicy) -> Result<Generation, RenderError> {
        job.validate()?;
        if (job.camera.width, job.camera.height) != (self.width, self.height) {
            return Err(RenderError::Limit(format!(
                "a revision of a {}x{} session must keep the image size, got {}x{}",
                self.width, self.height, job.camera.width, job.camera.height
            )));
        }
        let (generation, cancelled) = self.schedule.publish(policy);
        self.pin(generation, job);
        if let Some(assignment) = cancelled {
            let flight = self
                .in_flight
                .take()
                .expect("the cancelled batch was in flight");
            debug_assert_eq!(flight.assignment, assignment);
            let mut encoder = self.encoder();
            {
                let mut compute = encoder.begin_compute_pass(&Default::default());
                compute.set_pipeline(&self.renderer.pipelines.cancel);
                compute.set_bind_group(0, &self.frame_group, &[]);
                compute.set_bind_group(1, &self.pinned(assignment.generation).group, &[]);
                compute.dispatch_workgroups(
                    workgroups(flight.range.end - flight.range.start),
                    1,
                    1,
                );
            }
            self.renderer.queue.submit([encoder.finish()]);
            self.end_batch(flight)?;
        }
        self.release();
        self.renderer.check()?;
        Ok(generation)
    }

    fn encoder(&self) -> wgpu::CommandEncoder {
        self.renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("warp-sim"),
            })
    }

    /// Does one unit of work without waiting for the GPU unless a staging
    /// ring is full: starts a batch, submits advance rounds, or finishes a
    /// batch whose rays have all terminated.
    pub fn step(&mut self) -> Result<Progress, RenderError> {
        self.renderer.poll()?;
        let mut progress = Progress::default();
        self.collect(&mut progress)?;
        match &self.in_flight {
            None => {
                if let Some(assignment) = self.schedule.start_next() {
                    self.begin_batch(assignment);
                }
            }
            Some(flight) if flight.finished >= flight.range.end - flight.range.start => {
                let flight = self.in_flight.take().expect("checked above");
                self.schedule.complete_current();
                self.end_batch(flight)?;
                self.release();
            }
            Some(_) => {
                if self.counters.pending() >= COUNTER_SLOTS {
                    self.renderer.wait(self.counters.oldest_pending())?;
                    self.collect(&mut progress)?;
                } else {
                    self.submit_rounds();
                }
            }
        }
        progress.done = self.schedule.is_done()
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
        let params = BatchParams {
            offset: range.start,
            count,
            rhs_budget: self.options.rhs_budget,
            probe_count: self.probe_count,
        };
        self.renderer
            .queue
            .write_buffer(&self.batch_params, 0, bytemuck::bytes_of(&params));
        let mut encoder = self.encoder();
        encoder.clear_buffer(&self.finished, 0, None);
        {
            let mut compute = encoder.begin_compute_pass(&Default::default());
            compute.set_pipeline(&self.renderer.pipelines.init);
            compute.set_bind_group(0, &self.frame_group, &[]);
            compute.set_bind_group(1, &self.pinned(assignment.generation).group, &[]);
            compute.dispatch_workgroups(workgroups(count), 1, 1);
        }
        self.renderer.queue.submit([encoder.finish()]);
        self.in_flight = Some(InFlight {
            assignment,
            range,
            serial: self.serial,
            finished: 0,
        });
    }

    fn submit_rounds(&mut self) {
        let flight = self.in_flight.as_ref().expect("a batch is in flight");
        let Some(slot) = self.counters.acquire() else {
            return;
        };
        let mut encoder = self.encoder();
        {
            let mut compute = encoder.begin_compute_pass(&Default::default());
            compute.set_pipeline(&self.renderer.pipelines.advance);
            compute.set_bind_group(0, &self.frame_group, &[]);
            compute.set_bind_group(1, &self.pinned(flight.assignment.generation).group, &[]);
            for _ in 0..self.options.rounds_per_submit.max(1) {
                compute.dispatch_workgroups(
                    workgroups(flight.range.end - flight.range.start),
                    1,
                    1,
                );
            }
        }
        encoder.copy_buffer_to_buffer(&self.finished, 0, self.counters.buffer(slot), 0, 4);
        let submission = self.renderer.queue.submit([encoder.finish()]);
        self.counters.submitted(slot, flight.serial, 4, submission);
    }

    /// Reads the batch's rays back (if asked), gathers its probe rays and
    /// frees the ray-state buffer for the next batch.
    fn end_batch(&mut self, flight: InFlight) -> Result<(), RenderError> {
        let count = flight.range.end - flight.range.start;
        let bytes = u64::from(count) * size_of::<GpuRay>() as u64;
        let mut slot = None;
        if self.ray_ring.is_some() {
            loop {
                let ring = self.ray_ring.as_mut().expect("checked above");
                if let Some(s) = ring.acquire() {
                    slot = Some(s);
                    break;
                }
                let oldest = ring.oldest_pending();
                self.renderer.wait(oldest)?;
                let mut progress = Progress::default();
                self.collect(&mut progress)?;
                // Nothing reads these batches while the ring is full: keep
                // them for the next step.
                self.held.extend(progress.batches);
            }
        }
        let mut encoder = self.encoder();
        if let (Some(ring), Some(s)) = (&self.ray_ring, slot) {
            encoder.copy_buffer_to_buffer(&self.rays, 0, ring.buffer(s), 0, bytes);
        }
        if self.probe_count > 0 {
            let mut compute = encoder.begin_compute_pass(&Default::default());
            compute.set_pipeline(&self.renderer.pipelines.gather);
            compute.set_bind_group(0, &self.frame_group, &[]);
            compute.set_bind_group(1, &self.pinned(flight.assignment.generation).group, &[]);
            compute.dispatch_workgroups(workgroups(self.probe_count), 1, 1);
        }
        let submission = self.renderer.queue.submit([encoder.finish()]);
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
        Ok(())
    }

    /// Takes every mapped counter and ray readback.
    fn collect(&mut self, progress: &mut Progress) -> Result<(), RenderError> {
        progress.batches.append(&mut self.held);
        for (serial, bytes) in self.counters.collect()? {
            if let Some(flight) = &mut self.in_flight
                && flight.serial == serial
            {
                let count = u32::from_le_bytes(bytes[..4].try_into().expect("four bytes"));
                flight.finished = flight.finished.max(count);
            }
        }
        if let Some(ring) = &mut self.ray_ring {
            for (serial, bytes) in ring.collect()? {
                let position = self
                    .readbacks
                    .iter()
                    .position(|r| r.0 == serial)
                    .expect("every ray readback is recorded");
                let (_, offset, generation, revision, count) =
                    self.readbacks.remove(position).expect("found above");
                let rays: Vec<GpuRay> =
                    bytemuck::pod_collect_to_vec(&bytes[..count as usize * size_of::<GpuRay>()]);
                progress.batches.push(BatchReadback {
                    offset,
                    generation,
                    revision,
                    rays,
                });
            }
        }
        Ok(())
    }

    /// Steps until every batch is traced on the latest revision, handing
    /// each ray readback to `visit`, then reads the image, the diagnostics
    /// and the probes back.
    pub fn finish(mut self, mut visit: impl FnMut(BatchReadback)) -> Result<Frame, RenderError> {
        loop {
            let progress = self.step()?;
            progress.batches.into_iter().for_each(&mut visit);
            if progress.done {
                break;
            }
            if self.schedule.is_done() && self.in_flight.is_none() {
                // Only readbacks are left: wait for them instead of spinning.
                let oldest = self.ray_ring.as_ref().and_then(|r| r.oldest_pending());
                self.renderer.wait(oldest)?;
            }
        }
        self.read_frame()
    }

    /// Reads the image, the diagnostics and the probe rays back, waiting for
    /// all submitted work.
    pub fn read_frame(&self) -> Result<Frame, RenderError> {
        let image = self.read_texture(&self.image, 8)?;
        let rgba = image
            .as_chunks::<2>()
            .0
            .iter()
            .map(|half| {
                let v = f16_to_f32(u16::from_le_bytes(*half));
                (v * 255.0).round().clamp(0.0, 255.0) as u8
            })
            .collect();
        let diagnostics = self.read_texture(&self.diagnostics, 16)?;
        let diagnostics = bytemuck::pod_collect_to_vec::<u8, u32>(&diagnostics)
            .as_chunks::<4>()
            .0
            .to_vec();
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
    /// CLI and the diff harness read once at the end; a live view takes rays
    /// from [`Progress::batches`] instead.
    pub fn read_probes(&self) -> Result<Vec<GpuRay>, RenderError> {
        if self.probe_count == 0 {
            return Ok(Vec::new());
        }
        let bytes = u64::from(self.probe_count) * size_of::<GpuRay>() as u64;
        Ok(bytemuck::pod_collect_to_vec(
            &self.read_buffer(&self.probe_rays, bytes)?,
        ))
    }

    /// Copies `bytes` of `source` into a staging buffer and waits for them.
    fn read_buffer(&self, source: &wgpu::Buffer, bytes: u64) -> Result<Vec<u8>, RenderError> {
        self.read_via_staging(bytes, |encoder, staging| {
            encoder.copy_buffer_to_buffer(source, 0, staging, 0, bytes)
        })
    }

    /// Encodes a copy into a fresh staging buffer of `bytes`, submits it and
    /// waits for the mapped bytes.
    fn read_via_staging(
        &self,
        bytes: u64,
        copy: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Buffer),
    ) -> Result<Vec<u8>, RenderError> {
        let mut ring = StagingRing::new(&self.renderer.device, 1, bytes, "warp-sim readback");
        let slot = ring.acquire().expect("a fresh ring has a free slot");
        let mut encoder = self.encoder();
        copy(&mut encoder, ring.buffer(slot));
        let submission = self.renderer.queue.submit([encoder.finish()]);
        ring.submitted(slot, 0, bytes, submission.clone());
        self.renderer
            .wait_until(Some(submission), || ring.is_settled(slot))?;
        let (_, data) = ring
            .collect()?
            .pop()
            .ok_or_else(|| RenderError::Device("a readback did not map".into()))?;
        Ok(data)
    }

    /// Copies a texture back row strip by row strip (each staging buffer at
    /// most 64 MiB), returning tightly packed rows.
    fn read_texture(
        &self,
        texture: &wgpu::Texture,
        texel_bytes: u32,
    ) -> Result<Vec<u8>, RenderError> {
        const STRIP_BYTES: u32 = 64 << 20;
        let unpadded = self.width * texel_bytes;
        let padded = unpadded.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let rows_per_strip = (STRIP_BYTES / padded).clamp(1, self.height);
        let mut out = Vec::with_capacity(unpadded as usize * self.height as usize);
        let mut y = 0;
        while y < self.height {
            let rows = rows_per_strip.min(self.height - y);
            let bytes = u64::from(padded) * u64::from(rows);
            let data = self.read_via_staging(bytes, |encoder, staging| {
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: staging,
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
                )
            })?;
            for row in data.chunks_exact(padded as usize) {
                out.extend_from_slice(&row[..unpadded as usize]);
            }
            y += rows;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use bytemuck::Zeroable;

    use super::*;

    #[test]
    fn f16_decodes_the_byte_values_exactly() {
        // Every v/255 written by the shader round-trips to v.
        for v in 0..=255u32 {
            let x = v as f32 / 255.0;
            let bits = f32_to_f16_round(x);
            let back = (f16_to_f32(bits) * 255.0).round() as u32;
            assert_eq!(back, v);
        }
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert_eq!(f16_to_f32(0x0001), 2f32.powi(-24));
        assert!(f16_to_f32(0x7c00).is_infinite());
        assert!(f16_to_f32(0x7e00).is_nan());
    }

    /// Round-to-nearest f32 → f16 for normal values in [0, 1], as the GPU
    /// stores them.
    fn f32_to_f16_round(x: f32) -> u16 {
        if x == 0.0 {
            return 0;
        }
        let bits = x.to_bits();
        let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
        let mantissa = bits & 0x7f_ffff;
        let mut half = ((exponent as u32) << 10) | (mantissa >> 13);
        let rest = mantissa & 0x1fff;
        if rest > 0x1000 || (rest == 0x1000 && half & 1 == 1) {
            half += 1;
        }
        half as u16
    }

    #[test]
    fn default_budget_is_whole_trials() {
        assert_eq!(DEFAULT_RHS_BUDGET % TRIAL_COST, 0);
        let options = SessionOptions::default();
        assert!(!options.read_back_rays && options.probes.is_empty());
    }

    #[test]
    fn workgroups_round_up() {
        assert_eq!(workgroups(1), 1);
        assert_eq!(workgroups(64), 1);
        assert_eq!(workgroups(65), 2);
        assert_eq!(workgroups(0), 0);
    }

    #[test]
    fn zeroed_ray_is_active() {
        assert_eq!(
            GpuRay::zeroed().class(),
            Some(geodesic::TerminationClass::Active)
        );
    }
}
