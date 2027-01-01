//! A render that follows edits: the scene on a live canvas changes (the
//! camera moves, a toggle swaps the metric) and the picture follows, fast
//! while the edits come and sharp once they stop.
//!
//! ```text
//!  edit (a new revision) ──► a free preview session: the revision at reduced
//!                            resolution (the edit's own size), traced to its
//!                            end, then copied to the front texture and
//!                            shown, stretched. Two sessions take turns: one
//!                            starts the newest edit while the other's
//!                            completion is read back (a frame later in a
//!                            browser); an edit with both busy waits (a
//!                            stall), and the newest edit wins, the ones
//!                            between are skipped
//!  REST_MS without an edit ──► full session: the shown revision at full
//!                              resolution, retraced (rays in flight CANCELLED,
//!                            image cleared) and drawn over the preview as
//!                            its rays finish
//!  present: [front preview, smooth] then [full image, nearest], either
//!           left out where it does not hold the revision shown
//! ```
//!
//! The preview is shown only once complete, so the canvas never mixes two
//! cameras; the full image only ever holds one revision's pixels, over the
//! preview of that same revision. A render without a preview tier (a
//! figure nobody steers) traces every revision at full resolution at once.
//! Nothing here waits for the GPU: each frame takes a bounded number of
//! session steps, so the same code drives a browser canvas and native tests.
//! How large the previews are is the caller's choice, edit by edit: the live
//! canvas sizes them so that new ones arrive at its target rate
//! ([`LiveRender::stalls`] says when edits wait for them).

use crate::present::Filter;
use crate::{GpuJob, RenderError, Renderer, Session, SessionOptions};

/// Milliseconds without an edit before the full resolution is traced, so a
/// drag that pauses briefly does not start it: a time, not a frame count, so
/// a 120 Hz display rests as long as a 60 Hz one.
pub const REST_MS: f64 = 100.0;

/// Preview sessions that trace at once: while one's completion is read back
/// (the counter maps a frame after the work is submitted, in a browser), the
/// next edit starts on the other, so a preview can arrive every frame.
pub const PREVIEW_SESSIONS: usize = 2;

/// The most rays of the batch a preview's budget is for
/// ([`preview_budget_batch`]). An image of a million rays and more (a canvas
/// on a screen of two device pixels a CSS pixel) would otherwise give its
/// previews a reference Chrome cannot present around; at half a million rays
/// a 421×237 preview finishes its primary pass in one dispatch while keeping
/// browser frame times smooth (`docs/performance.md`).
pub const PREVIEW_BUDGET_BATCH: u32 = 1 << 19;

/// The batch a preview's budget is for
/// ([`crate::SessionOptions::budget_batch`]) when the image it previews
/// traces in batches of `image_batch` rays: that batch, at most
/// [`PREVIEW_BUDGET_BATCH`] rays. A preview's dispatch then does at most the
/// work of one of the image's.
pub fn preview_budget_batch(image_batch: u32) -> u32 {
    image_batch.min(PREVIEW_BUDGET_BATCH)
}

/// The preview's image size for a `width`×`height` image: the image itself
/// when it holds at most `max_pixels` pixels, otherwise both sides scaled by
/// one factor and rounded down to whole pixels (at least one), so the
/// preview keeps the image's shape to within a pixel and holds at most
/// `max_pixels` pixels.
pub fn preview_size(width: u32, height: u32, max_pixels: u64) -> (u32, u32) {
    let max_pixels = max_pixels.max(1);
    let pixels = |w: u32, h: u32| u64::from(w) * u64::from(h);
    if pixels(width, height) <= max_pixels {
        return (width, height);
    }
    let scale = (max_pixels as f64 / pixels(width, height) as f64).sqrt();
    let side = |full: u32| ((f64::from(full) * scale).floor() as u32).clamp(1, full);
    let (mut w, mut h) = (side(width), side(height));
    // The square root may round up: take a pixel off the side that is
    // longer than the shape asks for.
    while pixels(w, h) > max_pixels && (w > 1 || h > 1) {
        if h == 1 || (w > 1 && pixels(w, height) >= pixels(h, width)) {
            w -= 1;
        } else {
            h -= 1;
        }
    }
    (w, h)
}

/// One preview session.
struct Preview {
    session: Session,
    /// The edit the session traces, or traced last.
    edit: u64,
    /// Its job at the full image's size.
    full: GpuJob,
    /// Whether every ray of `edit` has been traced.
    traced: bool,
    /// Whether a step this frame could only wait for the GPU: the session
    /// takes no more steps until the next frame.
    waiting: bool,
}

/// The preview shown.
struct Front {
    /// Its edit's job at the full image's size.
    job: GpuJob,
    image: wgpu::Texture,
    /// Its rays' numbers, copied with the image, when its session kept them.
    diagnostics: Option<wgpu::Texture>,
    edit: u64,
}

/// The reduced-resolution tier.
struct Previews {
    /// The latest edit's preview job (taken up by the next free session).
    job: GpuJob,
    /// The newest edit a session has taken up.
    taken: Option<u64>,
    /// At most [`PREVIEW_SESSIONS`], made as they are needed.
    sessions: Vec<Preview>,
    options: SessionOptions,
    /// The last complete preview.
    front: Option<Front>,
    /// Shared eye-adaptation state for voyage preview sessions.
    exposure: Option<wgpu::Buffer>,
}

/// A scene rendered while it is being edited.
pub struct LiveRender {
    renderer: Renderer,
    full: Session,
    /// Shared eye-adaptation state across preview resizes and full-res
    /// refinement for voyage scenes.
    exposure: Option<wgpu::Buffer>,
    /// Timestamp of the previous `frame_at` call for smooth eye adaptation.
    last_frame_ms: Option<f64>,
    /// The latest edit's full-resolution job.
    job: GpuJob,
    /// The edit the full session traces; `None` before it starts.
    full_edit: Option<u64>,
    /// That edit's job.
    full_job: GpuJob,
    full_traced: bool,
    preview: Option<Previews>,
    /// The newest edit; the first revision is edit 0.
    latest: u64,
    /// The time of the latest frame: the tests' 60 Hz clock steps from it.
    #[cfg(test)]
    now_ms: f64,
    /// The time of the first frame after the newest edit; `None` until that
    /// frame.
    edit_ms: Option<f64>,
    /// Whether the sessions keep their rays' numbers
    /// ([`LiveRender::keep_diagnostics`]).
    diagnostics: bool,
    /// Pictures completed: previews shown and full images traced.
    pictures: u64,
    /// Frames in which the newest edit waited for a free preview session.
    stalls: u64,
}

impl LiveRender {
    /// Starts rendering `full`. With a `preview` job (the same scene at a
    /// smaller size, [`preview_size`]) every later edit is previewed first,
    /// and with `preview_first` the first revision too (a canvas whose
    /// poster shows another camera); otherwise the first revision is traced
    /// at full resolution at once, drawn over the poster as its rays finish.
    pub fn new(
        renderer: &Renderer,
        full: &GpuJob,
        preview: Option<&GpuJob>,
        preview_first: bool,
        options: SessionOptions,
    ) -> Result<Self, RenderError> {
        let preview_first = preview_first && preview.is_some();
        let diagnostics = options.read_diagnostics;
        let exposure = (full.voyage.is_some() || preview.is_some_and(|p| p.voyage.is_some()))
            .then(|| crate::post::create_exposure_state(&renderer.device));
        let full_session =
            renderer.session_with_exposure(full, options.clone(), exposure.clone())?;
        let preview = match preview {
            Some(job) => {
                job.validate()?;
                Some(Previews {
                    job: job.clone(),
                    // The first revision, traced now or never: without the
                    // preview first it goes to the full image alone.
                    taken: (!preview_first).then_some(0),
                    sessions: Vec::new(),
                    // The caller's options: more advance rounds a submission
                    // finish a preview sooner but cost every preview the
                    // rounds its rays no longer need (an M5 Pro's previews
                    // settled 23% smaller at 8 than at the default 2). The
                    // budget is the full image's batch's, counted as at most
                    // PREVIEW_BUDGET_BATCH rays: a preview spends as many
                    // times more per ray as it has fewer rays, so its
                    // slowest rays end in a few dispatches, and its dispatch
                    // does at most the work of one of the image's
                    // (SessionOptions::budget_batch).
                    options: SessionOptions {
                        budget_batch: Some(preview_budget_batch(full_session.batch_size())),
                        ..options
                    },
                    front: None,
                    exposure: exposure.clone(),
                })
            }
            None => None,
        };
        Ok(Self {
            renderer: renderer.clone(),
            full: full_session,
            exposure,
            last_frame_ms: None,
            job: full.clone(),
            full_edit: (!preview_first).then_some(0),
            full_job: full.clone(),
            full_traced: false,
            preview,
            latest: 0,
            #[cfg(test)]
            now_ms: 0.0,
            edit_ms: None,
            diagnostics,
            pictures: 0,
            stalls: 0,
        })
    }

    /// The full-resolution image size.
    pub fn size(&self) -> (u32, u32) {
        self.full.size()
    }

    /// The preview's image size, if there is a preview tier: the preview
    /// shown, or before there is one, the size the next one is traced at.
    pub fn preview_size(&self) -> Option<(u32, u32)> {
        self.preview.as_ref().map(|p| match &p.front {
            Some(front) => (front.image.width(), front.image.height()),
            None => (p.job.camera.width, p.job.camera.height),
        })
    }

    /// The newest edit's jobs: the full image's, and the preview's when
    /// there is a preview tier.
    pub fn jobs(&self) -> (&GpuJob, Option<&GpuJob>) {
        (&self.job, self.preview.as_ref().map(|p| &p.job))
    }

    /// The job whose rays belong to the pixels on the canvas: the newest
    /// edit's, seen by the camera of the picture shown, which is still an
    /// older one until the newest edit's preview is whole. Where the space
    /// itself changed since, the newest edit's as it is: a ray through a space
    /// that is gone would match no picture to come.
    pub fn job_shown(&self) -> &GpuJob {
        let front = self.preview.as_ref().and_then(|tier| tier.front.as_ref());
        let shown = match front {
            Some(front) if !(self.full_traced && self.full_edit >= Some(front.edit)) => &front.job,
            _ if self.full_edit.is_some() => &self.full_job,
            _ => &self.job,
        };
        if self.job.same_space(shown) {
            shown
        } else {
            &self.job
        }
    }

    /// The newest edit's number (0 for the first revision).
    pub fn edit_number(&self) -> u64 {
        self.latest
    }

    /// Takes a new revision of the scene: `full` at the full image size and
    /// `preview` at any size (required when there is a preview tier,
    /// ignored otherwise). Without a preview tier the full image is retraced
    /// at once; with one, the next free preview session takes the edit up,
    /// and the full image once the edits stop.
    pub fn edit(&mut self, full: &GpuJob, preview: Option<&GpuJob>) -> Result<u64, RenderError> {
        check_size(full, self.full.size())?;
        full.validate()?;
        match (&mut self.preview, preview) {
            (Some(tier), Some(job)) => {
                job.validate()?;
                tier.job = job.clone();
            }
            (Some(_), None) => {
                return Err(RenderError::Unsupported(
                    "a live render with a preview needs a preview job for every edit".into(),
                ));
            }
            (None, _) => {}
        }
        self.latest += 1;
        self.job = full.clone();
        self.edit_ms = None;
        if self.preview.is_none() {
            self.retrace_full()?;
        }
        Ok(self.latest)
    }

    /// Keeps each pixel's ray in numbers from now on (16 bytes a pixel), or
    /// lets go of them: what a debug layer shows
    /// ([`crate::Presenter::present_live`]). Rays traced without them left
    /// none, so keeping them renders the newest revision again, as an edit
    /// that changes nothing: true then. Letting go keeps the picture, and a
    /// session still tracing lets go when it is done.
    pub fn keep_diagnostics(&mut self, keep: bool) -> Result<bool, RenderError> {
        if self.diagnostics == keep {
            return Ok(false);
        }
        self.diagnostics = keep;
        if let Some(tier) = &mut self.preview {
            tier.options.read_diagnostics = keep;
        }
        if keep {
            let (full, preview) = self.jobs();
            let (full, preview) = (full.clone(), preview.cloned());
            self.edit(&full, preview.as_ref())?;
        } else {
            self.release_diagnostics()?;
        }
        Ok(keep)
    }

    /// Lets go of the numbers nobody keeps any more, in the sessions not
    /// tracing right now and under the preview shown.
    fn release_diagnostics(&mut self) -> Result<(), RenderError> {
        self.full.keep_diagnostics(false)?;
        if let Some(tier) = &mut self.preview {
            // One overtaken in the middle takes no more steps, so its batch
            // stays in flight until the next edit, which may never come: it
            // goes with its session, which that edit replaces.
            let shown = tier.front.as_ref().map(|front| front.edit);
            tier.sessions.retain(|p| {
                let overtaken = !p.traced && shown.is_some_and(|shown| p.edit < shown);
                !(overtaken && p.session.diagnostics().is_some())
            });
            for preview in &mut tier.sessions {
                preview.session.keep_diagnostics(false)?;
            }
            if let Some(texture) = tier.front.as_mut().and_then(|f| f.diagnostics.take()) {
                texture.destroy();
            }
        }
        Ok(())
    }

    fn retrace_full(&mut self) -> Result<(), RenderError> {
        self.full.retrace(&self.job)?;
        // Nothing is in flight after a retrace.
        self.full.keep_diagnostics(self.diagnostics)?;
        self.full_edit = Some(self.latest);
        self.full_job = self.job.clone();
        self.full_traced = false;
        Ok(())
    }

    /// One animation frame's work at `now_ms` (any clock in milliseconds):
    /// at most `steps` session steps (each submits bounded work and never
    /// waits in a browser), the previews' first, in turns, the oldest
    /// edit's first.
    pub fn frame_at(&mut self, steps: u32, now_ms: f64) -> Result<(), RenderError> {
        #[cfg(test)]
        {
            self.now_ms = now_ms;
        }
        let dt_sec = self
            .last_frame_ms
            .map_or(0.0, |prev| ((now_ms - prev) * 1e-3).clamp(0.0, 0.25) as f32);
        self.last_frame_ms = Some(now_ms);
        let edit_ms = *self.edit_ms.get_or_insert(now_ms);
        let mut left = steps;
        let latest = self.latest;
        let before = self.shown_edit();
        if let Some(tier) = &mut self.preview {
            for preview in &mut tier.sessions {
                preview.waiting = false;
                preview.session.set_post_dt(dt_sec);
            }
            let wanted = tier.taken.is_none_or(|taken| taken < latest);
            let started = wanted && tier.take_up(&self.renderer, latest, &self.job, dt_sec)?;
            tier.step(&self.renderer, &mut left)?;
            if wanted && !started {
                // A session these steps freed takes the edit up at once.
                if tier.take_up(&self.renderer, latest, &self.job, dt_sec)? {
                    tier.step(&self.renderer, &mut left)?;
                } else {
                    self.stalls += 1;
                }
            }
        }
        let shown = self.shown_edit();
        // The canvas presents once a frame: a preview replaced in the frame
        // it was shown is no picture.
        if shown != before {
            self.pictures += 1;
        }
        let resting = now_ms - edit_ms >= REST_MS && shown == Some(latest);
        if resting && self.full_edit.is_none_or(|e| e < latest) {
            self.retrace_full()?;
        }
        // Only the newest edit is worth tracing at full resolution.
        if self.full_edit == Some(latest) {
            self.full.set_post_dt(dt_sec);
            while !self.full_traced && left > 0 {
                left -= 1;
                let progress = self.full.step()?;
                if progress.done {
                    self.full_traced = true;
                    self.pictures += 1;
                }
                if progress.waiting {
                    break;
                }
            }
        }
        if !self.diagnostics {
            self.release_diagnostics()?;
        }
        Ok(())
    }

    /// The edit of the preview on the canvas.
    fn shown_edit(&self) -> Option<u64> {
        self.preview
            .as_ref()
            .and_then(|tier| tier.front.as_ref())
            .map(|front| front.edit)
    }

    /// The textures to draw, bottom first: the last complete preview
    /// (stretched smoothly) unless the full image of the same or a newer
    /// edit is complete, and the full image where it holds the edit shown
    /// (as far as it is traced).
    pub fn layers(&self) -> Vec<(&wgpu::Texture, Filter)> {
        let full = (self.full.image(), Filter::Nearest);
        let front = self.preview.as_ref().and_then(|tier| tier.front.as_ref());
        match front {
            Some(front) if !(self.full_traced && self.full_edit >= Some(front.edit)) => {
                let mut layers = vec![(&front.image, Filter::Smooth)];
                if self.full_edit == Some(front.edit) {
                    layers.push(full);
                }
                layers
            }
            _ if self.full_edit.is_some() => vec![full],
            _ => Vec::new(),
        }
    }

    /// The rays' numbers behind each of [`LiveRender::layers`], in the same
    /// order: none for a picture traced without them.
    pub(crate) fn diagnostics_layers(&self) -> Vec<Option<&wgpu::Texture>> {
        let front = self.preview.as_ref().and_then(|tier| tier.front.as_ref());
        self.layers()
            .into_iter()
            .map(|(image, _)| match front {
                Some(front) if front.image == *image => front.diagnostics.as_ref(),
                _ => self.full.diagnostics(),
            })
            .collect()
    }

    /// Whether the canvas shows a preview whose full image has not started:
    /// the view is changing, or has just stopped.
    pub fn previewing(&self) -> bool {
        let front = self.shown_edit();
        front.is_some() && self.full_edit < front
    }

    /// Whether an interactive view's newest edit has no full image yet: its
    /// preview is traced or shown, or the rest before its full image runs.
    /// From the edit on, so a page can say the view is changing while the
    /// old picture stays until the preview is whole.
    pub fn changing(&self) -> bool {
        self.preview.is_some() && self.full_edit < Some(self.latest)
    }

    /// Whether the newest edit has been traced at full resolution.
    pub fn done(&self) -> bool {
        self.full_edit == Some(self.latest) && self.full_traced
    }

    /// How many pictures have been completed: previews put on the canvas,
    /// one a frame at most, and full images traced. Its rate is how fast
    /// the canvas follows the edits.
    pub fn pictures(&self) -> u64 {
        self.pictures
    }

    /// How many frames the newest edit had to wait because every preview
    /// session was still tracing: while the edits come faster than the
    /// previews arrive, a sign that they are too large for the rate the
    /// caller wants.
    pub fn stalls(&self) -> u64 {
        self.stalls
    }

    /// The share of the newest edit traced at full resolution.
    pub fn traced_fraction(&self) -> f64 {
        if self.full_edit == Some(self.latest) {
            self.full.traced_fraction()
        } else {
            0.0
        }
    }
}

impl Drop for LiveRender {
    fn drop(&mut self) {
        if let Some(buf) = &self.exposure {
            buf.destroy();
        }
        if let Some(front) = self.preview.as_mut().and_then(|tier| tier.front.take()) {
            front.image.destroy();
            if let Some(diagnostics) = front.diagnostics {
                diagnostics.destroy();
            }
        }
    }
}

fn check_size(job: &GpuJob, size: (u32, u32)) -> Result<(), RenderError> {
    let got = (job.camera.width, job.camera.height);
    if got != size {
        return Err(RenderError::Limit(format!(
            "an edit must keep the full image's size {}x{}, got {}x{}",
            size.0, size.1, got.0, got.1
        )));
    }
    Ok(())
}

impl Previews {
    /// Starts `edit` (the latest job, `full` at the full image's size) on a
    /// free session: one that has
    /// traced its edit, or traces one older than the preview shown (its
    /// picture would never be shown), or a new one while there are fewer
    /// than [`PREVIEW_SESSIONS`]. A session of another size is replaced.
    /// False when every session is busy.
    fn take_up(
        &mut self,
        renderer: &Renderer,
        edit: u64,
        full: &GpuJob,
        dt_sec: f32,
    ) -> Result<bool, RenderError> {
        let shown = self.front.as_ref().map(|front| front.edit);
        let free = self
            .sessions
            .iter()
            .position(|p| p.traced || shown.is_some_and(|shown| p.edit < shown));
        let size = (self.job.camera.width, self.job.camera.height);
        let new_session = || -> Result<Session, RenderError> {
            let mut session = renderer.session_with_exposure(
                &self.job,
                self.options.clone(),
                self.exposure.clone(),
            )?;
            session.set_post_dt(dt_sec);
            Ok(session)
        };
        match free {
            Some(i) if self.sessions[i].session.size() == size => {
                self.sessions[i].session.retrace(&self.job)?;
                // Nothing is in flight after a retrace.
                self.sessions[i]
                    .session
                    .keep_diagnostics(self.options.read_diagnostics)?;
                self.sessions[i].session.set_post_dt(dt_sec);
            }
            Some(i) => self.sessions[i].session = new_session()?,
            None if self.sessions.len() < PREVIEW_SESSIONS => {
                let session = new_session()?;
                self.sessions.push(Preview {
                    session,
                    edit,
                    full: full.clone(),
                    traced: false,
                    waiting: false,
                });
            }
            None => return Ok(false),
        }
        let i = free.unwrap_or(self.sessions.len() - 1);
        self.sessions[i].edit = edit;
        self.sessions[i].full = full.clone();
        self.sessions[i].traced = false;
        self.sessions[i].waiting = false;
        self.taken = Some(edit);
        Ok(true)
    }

    /// Steps the sessions still tracing, one step each in turn, the oldest
    /// edit's first, until they are traced, wait for the GPU, or `left`
    /// runs out; then shows the newest that completed, if it is newer than
    /// the preview shown. A session tracing an edit older than the preview
    /// shown, or than one completed, takes no steps: its picture would
    /// never be shown, and the next edit takes the session over.
    fn step(&mut self, renderer: &Renderer, left: &mut u32) -> Result<(), RenderError> {
        let mut order: Vec<usize> = (0..self.sessions.len()).collect();
        order.sort_by_key(|&i| self.sessions[i].edit);
        let mut newest = self.front.as_ref().map(|front| front.edit);
        let mut completed = None;
        loop {
            let mut stepped = false;
            for &i in &order {
                let preview = &mut self.sessions[i];
                let obsolete = newest.is_some_and(|e| preview.edit < e);
                if preview.traced || preview.waiting || obsolete || *left == 0 {
                    continue;
                }
                *left -= 1;
                stepped = true;
                let progress = preview.session.step()?;
                preview.waiting = progress.waiting;
                if progress.done {
                    preview.traced = true;
                    if newest.is_none_or(|e| e < preview.edit) {
                        newest = Some(preview.edit);
                        completed = Some(i);
                    }
                }
            }
            if !stepped {
                break;
            }
        }
        if let Some(i) = completed {
            let preview = &self.sessions[i];
            show(renderer, preview, &mut self.front)?;
        }
        Ok(())
    }
}

/// Copies `preview`'s traced image to the front, with its rays' numbers when
/// its session keeps them: the canvas shows it from now on.
fn show(
    renderer: &Renderer,
    preview: &Preview,
    front: &mut Option<Front>,
) -> Result<(), RenderError> {
    let session = &preview.session;
    let (old_image, old_diagnostics) = match front.take() {
        Some(old) => (Some(old.image), old.diagnostics),
        None => (None, None),
    };
    let image = match front_texture(renderer, old_image, session.image()) {
        Ok(texture) => texture,
        Err(err) => {
            if let Some(texture) = old_diagnostics {
                texture.destroy();
            }
            return Err(err);
        }
    };
    let diagnostics = match (session.diagnostics(), old_diagnostics) {
        (Some(numbers), old) => match front_texture(renderer, old, numbers) {
            Ok(texture) => Some(texture),
            Err(err) => {
                image.destroy();
                return Err(err);
            }
        },
        (None, old) => {
            if let Some(texture) = old {
                texture.destroy();
            }
            None
        }
    };
    let mut encoder = renderer.encoder();
    let copies = [
        Some((session.image(), &image)),
        session.diagnostics().zip(diagnostics.as_ref()),
    ];
    for (from, to) in copies.into_iter().flatten() {
        encoder.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), to.size());
    }
    renderer.queue.submit([encoder.finish()]);
    *front = Some(Front {
        job: preview.full.clone(),
        image,
        diagnostics,
        edit: preview.edit,
    });
    Ok(())
}

/// The front's texture for a copy of `source`: `old`, or a new one when the
/// size differs, which is drawn only once the copy is in.
fn front_texture(
    renderer: &Renderer,
    old: Option<wgpu::Texture>,
    source: &wgpu::Texture,
) -> Result<wgpu::Texture, RenderError> {
    if let Some(texture) = old {
        if texture.size() == source.size() {
            return Ok(texture);
        }
        // Freed now, not when the browser's garbage collector finds it.
        texture.destroy();
    }
    renderer.scoped(|| {
        Ok(renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("warp-sim preview front"),
            size: source.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: source.format(),
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        }))
    })
}

#[cfg(test)]
mod tests {
    use metric::Analytic;
    use oracle::{Camera, Job, Settings};

    use super::*;
    use crate::debug_layer::{self, DebugLayer, DebugView};
    use crate::present::tests::{drawn, renderer};
    use crate::{CameraRays, GpuSettings, Presenter, Sky};

    /// The GPU job of a `width`×`height` camera at `position` looking at the
    /// hole, from the oracle's tetrad; `revision` tags it.
    fn job_at(position: [f64; 3], (width, height): (u32, u32), revision: u8) -> GpuJob {
        let job = Job::new(
            Analytic::Schwarzschild { mass: 1.0 },
            Camera {
                position: [0.0, position[0], position[1], position[2]],
                forward: position.map(|c| -c),
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 60.0,
                width,
                height,
            },
            Settings::default(),
            [revision; 32],
        )
        .expect("valid job");
        let t = job.camera_tetrad();
        GpuJob {
            metric: *job.metric(),
            camera: CameraRays {
                position: t.position,
                u: t.u,
                forward: t.forward,
                right: t.right,
                up: t.up,
                tan_half_fov: t.tan_half_fov,
                aspect: t.aspect,
                width,
                height,
            },
            r_sky: job.settings().r_sky,
            sky: Sky::NumberedGrid,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon: None,
            capture_delta: job.settings().capture_delta,
            length_unit: job.length_unit(),
            revision: job.revision(),
            settings: GpuSettings::default(),
        }
    }

    /// The tests' frame interval: 60 Hz.
    const FRAME_MS: f64 = 1000.0 / 60.0;

    impl LiveRender {
        /// [`LiveRender::frame_at`] a 60 Hz frame after the last.
        fn frame(&mut self, steps: u32) -> Result<(), RenderError> {
            self.frame_at(steps, self.now_ms + FRAME_MS)
        }
    }

    const FULL: (u32, u32) = (64, 36);
    const SMALL: (u32, u32) = (32, 18);
    const A: [f64; 3] = [0.0, -30.0, 0.0];
    const B: [f64; 3] = [12.0, -25.0, 6.0];
    const C: [f64; 3] = [-8.0, -12.0, -3.0];

    fn options() -> SessionOptions {
        SessionOptions {
            read_diagnostics: false,
            ..Default::default()
        }
    }

    /// What `live` puts on a canvas of its size, as RGBA bytes.
    fn shown(r: &Renderer, presenter: &Presenter, live: &LiveRender) -> Vec<u8> {
        drawn(r, presenter, live.size(), |view| {
            presenter
                .present_layers(&live.layers(), view)
                .expect("present")
        })
    }

    /// Frames until `live` is done; how many it took.
    fn until_done(live: &mut LiveRender) -> u32 {
        for frame in 1..=10_000 {
            live.frame(8).expect("frame");
            if live.done() {
                return frame;
            }
        }
        panic!("the live render never finished");
    }

    /// The still a plain session renders of `job`.
    fn still(r: &Renderer, job: &GpuJob) -> Vec<u8> {
        r.render(job, options(), |_| {}).expect("render").rgba
    }

    fn opaque(rgba: &[u8]) -> bool {
        rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255)
    }

    /// An edit keeps the old picture until the new camera's preview is
    /// complete, then shows that preview whole (never two cameras at once),
    /// then, once the edits stop, the full image of the new camera; going
    /// back to the first camera gives its frame again, byte for byte.
    #[test]
    fn each_edit_is_shown_whole_and_a_camera_gives_the_same_frame_again() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let (a, b) = (job_at(A, FULL, 1), job_at(B, FULL, 2));
        let (a_small, b_small) = (job_at(A, SMALL, 1), job_at(B, SMALL, 2));
        let mut live =
            LiveRender::new(&r, &a, Some(&a_small), false, options()).expect("live render");
        assert_eq!(live.preview_size(), Some(SMALL));
        // The first revision goes straight to the full image, drawn over
        // the poster; it is never previewed.
        while !live.done() {
            live.frame(1).expect("frame");
            assert!(!live.previewing());
            assert!(
                live.layers()
                    .iter()
                    .all(|(_, filter)| *filter == Filter::Nearest)
            );
        }
        let first = shown(&r, &presenter, &live);
        assert_eq!(first, still(&r, &a));
        assert!(!live.previewing());
        assert_eq!(live.pictures(), 1, "the full image");

        assert_eq!(live.edit(&b, Some(&b_small)).expect("edit"), 1);
        assert!(!live.done() && live.traced_fraction() == 0.0);
        assert_eq!(shown(&r, &presenter, &live), first, "the old picture stays");
        let mut frames = 0;
        while !live.previewing() {
            live.frame(8).expect("frame");
            frames += 1;
            assert!(frames < 1000, "the preview never arrived");
        }
        let preview = shown(&r, &presenter, &live);
        assert!(opaque(&preview), "a complete preview covers the canvas");
        assert_eq!(live.pictures(), 2, "and the preview of the edit");
        assert_ne!(preview, first);
        // Once the full image starts over the preview, it is no preview.
        let mut rest = 0;
        while live.previewing() {
            live.frame(1).expect("frame");
            rest += 1;
        }
        assert_eq!(live.layers().len(), 2, "the full image over its preview");
        rest += until_done(&mut live);
        assert!(
            f64::from(frames + rest) * FRAME_MS >= REST_MS - 1e-3,
            "the full image waits for the edits to stop"
        );
        assert!(!live.previewing());
        let second = shown(&r, &presenter, &live);
        assert_eq!(second, still(&r, &b));
        assert_eq!(live.pictures(), 3, "and its full image");

        live.edit(&a, Some(&a_small)).expect("edit back");
        until_done(&mut live);
        assert_eq!(shown(&r, &presenter, &live), first);
    }

    /// Edits that come faster than the preview traces: the newest wins and
    /// the ones between are never shown.
    #[test]
    fn the_newest_of_quick_edits_wins() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let a = job_at(A, FULL, 1);
        let mut live = LiveRender::new(&r, &a, Some(&job_at(A, SMALL, 1)), false, options())
            .expect("live render");
        until_done(&mut live);
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, SMALL, 2)))
            .expect("edit");
        live.frame(1).expect("frame");
        live.edit(&job_at(C, FULL, 3), Some(&job_at(C, SMALL, 3)))
            .expect("edit");
        assert_eq!(live.edit_number(), 2);
        until_done(&mut live);
        assert_eq!(shown(&r, &presenter, &live), still(&r, &job_at(C, FULL, 3)));

        // A drag never queues previews: of the edits that arrive while a
        // preview traces, only the newest is taken up, by the free session;
        // the one between is never traced. Had it been, the newest would
        // find both sessions busy and wait.
        // Value: protects=edits that arrive while a preview traces are skipped except the newest, so a drag never lags behind the pointer; fails_when=the preview tier queues edits and traces each in turn; why_new=the B-then-C case above passes with a queue too (B is in flight, so a queue and newest-wins trace the same); seam=frame(0) takes edits up without stepping; no_claim=how long a preview takes (the Playwright drag test)
        let stalls = live.stalls();
        live.edit(&job_at(B, FULL, 4), Some(&job_at(B, SMALL, 4)))
            .expect("edit");
        live.frame(0).expect("frame");
        live.edit(&job_at(C, FULL, 5), Some(&job_at(C, SMALL, 5)))
            .expect("edit");
        live.edit(&job_at(A, FULL, 6), Some(&job_at(A, SMALL, 6)))
            .expect("edit");
        live.frame(0).expect("frame");
        live.frame(0).expect("frame");
        assert_eq!(
            live.stalls(),
            stalls,
            "the newest edit took the free session"
        );
        let before = live.pictures();
        until_done(&mut live);
        // B's preview is shown if it is whole before A's, which replaces it.
        let pictures = live.pictures() - before;
        assert!(
            (2..=3).contains(&pictures),
            "B's preview at most, A's preview and its full image: {pictures}"
        );
        assert_eq!(shown(&r, &presenter, &live), still(&r, &job_at(A, FULL, 6)));
    }

    /// With the preview first, the canvas shows nothing (so the page below)
    /// until the preview is complete; without a preview tier an edit
    /// retraces the full image at once, untraced pixels transparent.
    #[test]
    fn preview_first_and_no_preview() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let b = job_at(B, FULL, 2);
        let mut live = LiveRender::new(&r, &b, Some(&job_at(B, SMALL, 2)), true, options())
            .expect("live render");
        assert!(live.layers().is_empty());
        assert!(shown(&r, &presenter, &live).iter().all(|&byte| byte == 0));
        // Nothing until the preview is whole; the full image may already
        // have started over it when the preview took longer than the rest.
        while live.layers().is_empty() {
            live.frame(1).expect("frame");
        }
        assert_eq!(live.layers()[0].1, Filter::Smooth);
        assert!(opaque(&shown(&r, &presenter, &live)));
        until_done(&mut live);
        assert_eq!(shown(&r, &presenter, &live), still(&r, &b));

        let mut plain =
            LiveRender::new(&r, &job_at(A, FULL, 1), None, false, options()).expect("live render");
        assert_eq!(plain.preview_size(), None);
        until_done(&mut plain);
        // A refused edit (another size) leaves the plain render as it was.
        let small = job_at(B, SMALL, 2);
        assert!(matches!(
            plain.edit(&small, None),
            Err(RenderError::Limit(_))
        ));
        assert!(plain.edit_number() == 0 && plain.done());
        plain.edit(&b, None).expect("edit");
        assert!(shown(&r, &presenter, &plain).iter().all(|&byte| byte == 0));
        until_done(&mut plain);
        assert_eq!(shown(&r, &presenter, &plain), still(&r, &b));
    }

    /// Edits keep the full image's size and bring a preview job when there
    /// is a preview tier; the preview's size is the edit's.
    #[test]
    fn edits_of_another_size_are_refused() {
        let Some(r) = renderer() else { return };
        let a = job_at(A, FULL, 1);
        let small = job_at(A, SMALL, 1);
        let mut live = LiveRender::new(&r, &a, Some(&small), false, options()).expect("live");
        for result in [live.edit(&small, Some(&small)), live.edit(&a, None)] {
            assert!(
                matches!(
                    result,
                    Err(RenderError::Limit(_) | RenderError::Unsupported(_))
                ),
                "{result:?}"
            );
        }
        assert_eq!(live.edit_number(), 0);
        assert_eq!(live.edit(&a, Some(&a)).expect("a full-size preview"), 1);
    }

    // Value: protects=while one preview's completion is read back the next edit traces on the second session, and an edit that finds both busy waits as a stall the live canvas sizes its previews by; fails_when=a single session traces the previews (one every two frames at most in a browser), a busy session is retraced (its preview would never arrive), or stalls go uncounted or are counted while a session is free; why_new=the second session and the stall count are new (adaptive preview resolution, T14 review); seam=frame(0) takes edits up without stepping, so which session is busy is fixed; no_claim=the frame rate in a browser (the Playwright drag test)
    /// Two previews trace at once: the edits after the first each take a
    /// session of their own, and one that finds both still tracing waits,
    /// counted as a stall each frame, until one is free; the newest edit is
    /// the picture in the end.
    #[test]
    fn two_previews_trace_at_once_and_a_third_waits() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            options(),
        )
        .expect("live render");
        until_done(&mut live);
        for (position, revision) in [(B, 2), (C, 3)] {
            live.edit(
                &job_at(position, FULL, revision),
                Some(&job_at(position, SMALL, revision)),
            )
            .expect("edit");
            live.frame(0).expect("frame");
        }
        assert_eq!(live.stalls(), 0, "each took a session of its own");
        live.edit(&job_at(A, FULL, 4), Some(&job_at(A, SMALL, 4)))
            .expect("edit");
        live.frame(0).expect("frame");
        live.frame(0).expect("frame");
        assert_eq!(live.stalls(), 2, "both sessions busy for two frames");
        assert!(live.changing(), "the newest edit waits for a session");
        // While it waits, a refused edit changes nothing, and the rest does
        // not start the full image: the newest edit has no preview yet.
        let edits = live.edit_number();
        let small = job_at(C, SMALL, 9);
        assert!(live.edit(&small, Some(&small)).is_err());
        assert_eq!(live.edit_number(), edits);
        for _ in 0..10 {
            live.frame(0).expect("frame");
        }
        const { assert!(10.0 * FRAME_MS > REST_MS) };
        assert_eq!(live.stalls(), 12, "the newest edit still waits");
        assert_eq!(
            live.full_edit,
            Some(0),
            "no full image while the newest edit waits"
        );
        // Steps enough to finish a preview free its session, which takes
        // the edit up in the same frame: no stall.
        live.frame(64).expect("frame");
        assert_eq!(
            live.stalls(),
            12,
            "the steps freed a session the same frame"
        );
        until_done(&mut live);
        assert_eq!(shown(&r, &presenter, &live), still(&r, &job_at(A, FULL, 4)));
    }

    // Value: protects=the live canvas may change the preview's resolution from one edit to the next: the edit is traced at its own size, the front texture follows, and the full image is unchanged; fails_when=a session of another size is retraced (a size mismatch error) or the front keeps the old size (the copy fails validation); why_new=adaptive preview resolution is new (T14 review); seam=none; no_claim=which size the canvas picks (the site's PreviewBudget tests)
    /// A preview of another size than the last is traced at its own size
    /// and shown whole, stretched; the full image is the same as ever.
    #[test]
    fn a_preview_of_another_size_is_traced_at_its_size() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            options(),
        )
        .expect("live render");
        until_done(&mut live);
        for (position, revision, size) in [
            (B, 2, SMALL),
            (C, 3, (16, 9)),
            (A, 4, (21, 12)),
            (B, 5, (16, 9)),
        ] {
            live.edit(
                &job_at(position, FULL, revision),
                Some(&job_at(position, size, revision)),
            )
            .expect("edit");
            while !live.previewing() {
                live.frame(8).expect("frame");
            }
            assert_eq!(live.preview_size(), Some(size));
            assert!(
                opaque(&shown(&r, &presenter, &live)),
                "a whole preview at {size:?}"
            );
            until_done(&mut live);
            assert_eq!(
                shown(&r, &presenter, &live),
                still(&r, &job_at(position, FULL, revision))
            );
        }
    }

    /// Batches of 256 rays: a 64×36 preview takes a few dozen steps, one of
    /// a pixel a handful.
    fn small_batches() -> SessionOptions {
        SessionOptions {
            batch_size: Some(256),
            ..options()
        }
    }

    // Value: protects=a preview that becomes whole after a newer one is on the canvas is never shown (the canvas never goes back), takes no more GPU steps, and its session is the next edit's; fails_when=the shown-edit guard in step or take_up regresses: the older picture replaces the newer, the full image never starts, or the obsolete preview keeps the GPU busy ahead of the newest; why_new=state-machines review, second pass (the older-than-shown cells and the wrong-row finding); seam=small batches make the older preview slow and the newer one quick; no_claim=browser timing
    /// An older preview that is still tracing when a newer one is shown is
    /// never shown, takes no more steps, and gives its session to the next
    /// edit.
    #[test]
    fn a_preview_older_than_the_one_shown_is_dropped() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            small_batches(),
        )
        .expect("live render");
        until_done(&mut live);
        // B (edit 1) previews at full size, C (edit 2) at one pixel.
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, FULL, 2)))
            .expect("edit");
        live.frame(0).expect("frame");
        live.edit(&job_at(C, FULL, 3), Some(&job_at(C, (1, 1), 3)))
            .expect("edit");
        live.frame(0).expect("frame");
        let before = live.pictures();
        let mut frames = 0;
        while live.shown_edit() != Some(2) {
            live.frame(2).expect("frame");
            assert_ne!(live.shown_edit(), Some(1), "B's preview is never shown");
            frames += 1;
            assert!(frames < 1000, "C's preview never arrived");
        }
        let b = |live: &LiveRender| {
            let tier = live.preview.as_ref().expect("a preview tier");
            let p = tier.sessions.iter().find(|p| p.edit == 1)?;
            Some((p.traced, p.session.traced_fraction()))
        };
        let (traced, fraction) = b(&live).expect("B's session");
        assert!(!traced, "B's preview was still tracing when C's was shown");
        for _ in 0..4 {
            live.frame(2).expect("frame");
            assert_eq!(
                b(&live),
                Some((false, fraction)),
                "an obsolete preview takes no steps"
            );
        }
        let stalls = live.stalls();
        live.edit(&job_at(A, FULL, 4), Some(&job_at(A, SMALL, 4)))
            .expect("edit");
        live.frame(0).expect("frame");
        assert_eq!(live.stalls(), stalls, "B's session took the edit");
        assert!(b(&live).is_none());
        until_done(&mut live);
        assert_eq!(
            live.pictures() - before,
            3,
            "C's preview, A's preview, A's full image"
        );
        assert_eq!(shown(&r, &presenter, &live), still(&r, &job_at(A, FULL, 4)));
    }

    // Value: protects=two previews completed in one frame count as one picture, the newer, so the budget's rate and the FPS readout count only pictures the canvas presents; fails_when=step shows and counts each completion, the older copied in and replaced before the frame is presented; why_new=red team, third pass (pictures counted that never reach the canvas); seam=frame_at(0) takes both edits up without stepping, B's session is traced ahead of the one frame that finishes both, the clock held so the full image waits; no_claim=browser readback timing
    /// Two previews that complete in the same frame are one picture: the
    /// newer edit's.
    #[test]
    fn previews_completed_in_one_frame_are_one_picture() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            options(),
        )
        .expect("live render");
        until_done(&mut live);
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, SMALL, 2)))
            .expect("edit");
        live.frame_at(0, live.now_ms).expect("frame");
        live.edit(&job_at(C, FULL, 3), Some(&job_at(C, SMALL, 3)))
            .expect("edit");
        live.frame_at(0, live.now_ms).expect("frame");
        // B's rays are traced to the end here, unseen by the tier: its next
        // step reports the preview done, while C's first only starts a batch.
        // Left to the GPU's timing, C's could be read back first, which
        // leaves B obsolete and untraced.
        let tier = live.preview.as_mut().expect("a preview tier");
        let older = tier.sessions.iter_mut().find(|p| p.edit == 1);
        let older = &mut older.expect("B's session").session;
        while !older.step().expect("step").done {}
        let before = live.pictures();
        live.frame_at(10_000, live.now_ms).expect("frame");
        assert_eq!(live.shown_edit(), Some(2), "C's preview is on the canvas");
        assert_eq!(live.pictures() - before, 1, "C's preview alone");
        assert!(
            live.preview
                .as_ref()
                .expect("a preview tier")
                .sessions
                .iter()
                .all(|p| p.traced),
            "both previews completed in that frame"
        );
        until_done(&mut live);
        assert_eq!(live.pictures() - before, 2, "and C's full image");
        assert_eq!(shown(&r, &presenter, &live), still(&r, &job_at(C, FULL, 3)));
    }

    // Value: protects=the full image is not retraced (cleared) at rest while the newest edit's preview is still tracing, so the canvas keeps the old picture instead of uncovering the poster; fails_when=the rest stops requiring the newest edit's preview on the canvas; why_new=state-machines review, second pass (preview-tracing x rest): every other test previews faster than the rest; seam=small batches at one step a frame make the preview outlast the rest; no_claim=browser timing
    /// A preview slower than the rest: until it is shown, the old picture
    /// stays and the full image waits.
    #[test]
    fn the_rest_waits_for_the_newest_preview() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            small_batches(),
        )
        .expect("live render");
        until_done(&mut live);
        let old = shown(&r, &presenter, &live);
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, FULL, 2)))
            .expect("edit");
        let mut frames = 0u32;
        while live.shown_edit() != Some(1) {
            assert_eq!(
                live.full_edit,
                Some(0),
                "frame {frames}: the full image waits"
            );
            assert_eq!(
                shown(&r, &presenter, &live),
                old,
                "frame {frames}: the old picture stays"
            );
            live.frame(1).expect("frame");
            frames += 1;
            assert!(frames < 10_000, "the preview never arrived");
        }
        assert!(
            f64::from(frames) * FRAME_MS > REST_MS,
            "the preview outlasted the rest"
        );
        until_done(&mut live);
        assert_eq!(shown(&r, &presenter, &live), still(&r, &job_at(B, FULL, 2)));
    }

    // Value: protects=a traced preview session of the same size is retraced in place and the front texture reused, and the canvas then shows the new edit's preview, not the last one; fails_when=take_up reuses a session without retracing it, or show() keeps the old front's pixels when the size matches; why_new=state-machines review, second pass (traced-same-size x take_up, newer-same-size x complete): the other tests check only the final full image; seam=a fresh preview-first render as the reference; no_claim=none
    /// A reused session and front texture show the new edit's preview, as a
    /// fresh render's preview of it.
    #[test]
    fn a_reused_session_and_front_show_the_new_edit() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let mut fresh = LiveRender::new(
            &r,
            &job_at(B, FULL, 2),
            Some(&job_at(B, SMALL, 2)),
            true,
            options(),
        )
        .expect("live render");
        while fresh.shown_edit().is_none() {
            fresh.frame(8).expect("frame");
        }
        assert_eq!(fresh.layers().len(), 1, "the preview alone");
        let expected = shown(&r, &presenter, &fresh);
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            options(),
        )
        .expect("live render");
        until_done(&mut live);
        // C makes a session and the front at SMALL; B reuses both.
        live.edit(&job_at(C, FULL, 3), Some(&job_at(C, SMALL, 3)))
            .expect("edit");
        until_done(&mut live);
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, SMALL, 2)))
            .expect("edit");
        while live.shown_edit() != Some(2) {
            live.frame(8).expect("frame");
        }
        assert_eq!(live.layers().len(), 1, "the preview alone");
        assert_eq!(shown(&r, &presenter, &live), expected);
    }

    // Value: protects=a preview session and front texture replaced when the preview size changes are freed at once, not left for the browser's garbage collector, which never sees GPU memory: a drag that resizes the previews would otherwise pile up hundreds of megabytes; fails_when=Session's Drop or show() stop destroying what they replace; why_new=performance review, T14 second pass (critical: wgpu's WebGPU backend frees nothing on drop); seam=natively a destroyed texture fails validation when used; no_claim=the browser's own accounting
    /// A preview session and front texture replaced by a preview of another
    /// size are destroyed: using them again fails validation.
    #[test]
    fn replaced_preview_resources_are_destroyed() {
        let Some(r) = renderer() else { return };
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            options(),
        )
        .expect("live render");
        until_done(&mut live);
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, SMALL, 2)))
            .expect("edit");
        until_done(&mut live);
        let tier = live.preview.as_ref().expect("a preview tier");
        let image = tier.sessions[0].session.image().clone();
        let front = tier.front.as_ref().expect("a preview shown").image.clone();
        live.edit(&job_at(C, FULL, 3), Some(&job_at(C, (16, 9), 3)))
            .expect("edit");
        until_done(&mut live);
        let fails = |use_it: &dyn Fn()| {
            let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
            use_it();
            pollster::block_on(scope.pop()).is_some()
        };
        assert!(
            fails(&|| {
                let mut encoder = r.encoder();
                crate::dispatch::clear_texture(&mut encoder, &image);
                r.queue.submit([encoder.finish()]);
            }),
            "the replaced session's image is destroyed"
        );
        assert!(
            fails(&|| {
                r.queue.write_texture(
                    front.as_image_copy(),
                    &vec![0u8; 8 * (SMALL.0 * SMALL.1) as usize],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(8 * SMALL.0),
                        rows_per_image: Some(SMALL.1),
                    },
                    front.size(),
                );
            }),
            "the replaced front texture is destroyed"
        );
        // The render goes on unharmed.
        live.edit(&job_at(A, FULL, 4), Some(&job_at(A, SMALL, 4)))
            .expect("edit");
        until_done(&mut live);
    }

    // Value: protects=an interactive view counts as changing from a preview-first start or an edit, while its preview traces and while it rests on the canvas, until its full image starts, and not while that image traces; a view without previews never is; so the source line says the view changes instead of '0 % traced' over the old picture, and returns to the full image's progress once it starts; fails_when=changing() follows the shown preview, needs a started full image, or follows !done(); why_new=red team, T14 fifth pass, and testing and state-machines review, sixth pass (the first test checked changing only before take-up and at done); seam=frame(8) and frame(1) as in each_edit_is_shown_whole...; no_claim=the label's wording (Renderer.tsx)
    /// A view is changing from a start or an edit until its full image
    /// starts.
    #[test]
    fn a_view_is_changing_until_its_full_image_starts() {
        let Some(r) = renderer() else { return };
        let mut first = LiveRender::new(
            &r,
            &job_at(B, FULL, 2),
            Some(&job_at(B, SMALL, 2)),
            true,
            options(),
        )
        .expect("live render");
        while first.full_edit.is_none() {
            assert!(first.changing(), "a preview-first start");
            first.frame(8).expect("frame");
        }
        assert!(!first.changing(), "its full image started");
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            options(),
        )
        .expect("live render");
        until_done(&mut live);
        assert!(!live.changing());
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, SMALL, 2)))
            .expect("edit");
        assert!(live.changing() && !live.previewing(), "before its preview");
        // frame(0) takes the edit up without stepping: its preview traces
        // over the finished picture.
        live.frame(0).expect("frame");
        assert!(
            live.changing() && !live.previewing(),
            "while its preview traces"
        );
        while !live.previewing() {
            live.frame(8).expect("frame");
        }
        assert!(live.changing(), "the preview shown, resting");
        while live.previewing() {
            live.frame(1).expect("frame");
        }
        assert!(!live.done() && !live.changing(), "the full image traces");
        // An edit over the half-traced full image: changing again until its
        // own full image starts.
        live.edit(&job_at(C, FULL, 3), Some(&job_at(C, SMALL, 3)))
            .expect("edit");
        assert!(
            live.changing() && !live.previewing(),
            "an edit over the half-traced full image"
        );
        until_done(&mut live);
        assert!(!live.changing());
        let mut plain =
            LiveRender::new(&r, &job_at(A, FULL, 1), None, false, options()).expect("live render");
        until_done(&mut plain);
        plain.edit(&job_at(B, FULL, 2), None).expect("edit");
        assert!(!plain.changing(), "a view without previews");
    }

    // Value: protects=the rest before the full image is a time on the caller's clock, so a 120 Hz display rests 100 ms, not six frames (50 ms), and the full image starts at the first frame at or past it once the preview is shown, on any clock: the test judges the start with frame_at's own comparison, from clocks a slower GPU could leave behind, where sums of 1/120 s land a hair under or over the rest; fails_when=frame_at ignores its clock or the rest goes back to counting frames; why_new=testing and state-machines review, T14 third pass: every other test steps a 60 Hz clock, where six frames and 100 ms agree; the fourth pass found the old bound failing at some clock offsets while frame_at was right; seam=frame_at, and the test clock set for each case; no_claim=a browser's frame pacing
    /// At 120 Hz the full image waits REST_MS of the caller's clock: twelve
    /// frames, not six, from whatever time the clock shows.
    #[test]
    fn the_rest_is_a_time_at_any_display_rate() {
        let Some(r) = renderer() else { return };
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            options(),
        )
        .expect("live render");
        until_done(&mut live);
        let step = 1000.0 / 120.0;
        for (k, (position, frames)) in [(B, 1u32), (C, 11), (A, 26)].into_iter().enumerate() {
            // The clock until_done would leave on a GPU that took `frames`
            // frames.
            live.now_ms = (0..frames).fold(0.0, |t, _| t + FRAME_MS);
            let revision = 2 + k as u8;
            live.edit(
                &job_at(position, FULL, revision),
                Some(&job_at(position, SMALL, revision)),
            )
            .expect("edit");
            let n = live.edit_number();
            let mut now = live.now_ms;
            let first = now + step;
            let (mut before, mut shown_at) = (now, None);
            while live.full_edit != Some(n) {
                before = now;
                now += step;
                live.frame_at(8, now).expect("frame");
                if shown_at.is_none() && live.shown_edit() == Some(n) {
                    shown_at = Some(now);
                }
                assert!(
                    now - first < 10.0 * REST_MS,
                    "{frames} frames: the full image never started"
                );
            }
            let shown_at = shown_at.expect("the preview was shown");
            assert!(
                now - first >= REST_MS,
                "{frames} frames: started early at {now}, first frame {first}"
            );
            assert!(
                before - first < REST_MS || before < shown_at,
                "{frames} frames: started a frame late at {now}, first frame {first}"
            );
            until_done(&mut live);
        }
    }

    // Value: protects=an obsolete preview session of the next edit's size is retraced in place for it (cancelled, cleared), and its preview shows nothing of the obsolete edit's rays; fails_when=take_up reuses an obsolete session without retracing it, or the retrace keeps the obsolete edit's pixels; why_new=state-machines review, T14 third pass (the reclaim test replaced a session of another size, so only the replace branch ran); seam=a frozen clock keeps the full image out; no_claim=none
    /// An obsolete session of the same size takes the next edit, and its
    /// preview is that edit's alone.
    #[test]
    fn an_obsolete_session_of_the_same_size_is_retraced_for_the_next_edit() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let mut fresh = LiveRender::new(
            &r,
            &job_at(A, FULL, 4),
            Some(&job_at(A, FULL, 4)),
            true,
            small_batches(),
        )
        .expect("live render");
        while fresh.shown_edit().is_none() {
            fresh.frame_at(8, 0.0).expect("frame");
        }
        let expected = shown(&r, &presenter, &fresh);
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            false,
            small_batches(),
        )
        .expect("live render");
        until_done(&mut live);
        // A frozen clock from here on: no rest, so the previews are compared alone.
        let t = live.now_ms;
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, FULL, 2)))
            .expect("edit");
        live.frame_at(0, t).expect("frame");
        live.edit(&job_at(C, FULL, 3), Some(&job_at(C, (1, 1), 3)))
            .expect("edit");
        while live.shown_edit() != Some(2) {
            live.frame_at(2, t).expect("frame");
        }
        let stalls = live.stalls();
        live.edit(&job_at(A, FULL, 4), Some(&job_at(A, FULL, 4)))
            .expect("edit");
        live.frame_at(0, t).expect("frame");
        assert_eq!(live.stalls(), stalls, "B's obsolete session took the edit");
        while live.shown_edit() != Some(3) {
            live.frame_at(8, t).expect("frame");
        }
        assert_eq!(live.layers().len(), 1);
        assert_eq!(
            shown(&r, &presenter, &live),
            expected,
            "nothing of B's rays"
        );
    }

    /// The stages a live render goes through after an edit, for the edits
    /// that arrive in each.
    #[derive(Clone, Copy, Debug)]
    enum Stage {
        /// With the preview first, before the preview is complete.
        NothingShown,
        PreviewTracing,
        PreviewShown,
        FullTracing,
        Done,
    }

    // Value: protects=an edit is taken in every stage of a live render, and an edit the render refuses changes nothing in any of them: the picture, the edit number and the final image stay; fails_when=a refused edit leaves state behind (the preview job, the edit counter, the edit's time) or an edit in some stage is lost (a busy session, a full image half traced); why_new=state-machines review: the edit and refused-edit cells of each LiveRender stage were untested (D6); seam=none; no_claim=the browser's frame timing
    /// In every stage, a refused edit (another full size) keeps the edit
    /// number and the picture, and the render ends on its own revision; an
    /// accepted edit ends on the new one.
    #[test]
    fn edits_in_every_stage() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let a = job_at(A, FULL, 1);
        let b = job_at(B, FULL, 2);
        let c = job_at(C, FULL, 3);
        let stages = [
            Stage::NothingShown,
            Stage::PreviewTracing,
            Stage::PreviewShown,
            Stage::FullTracing,
            Stage::Done,
        ];
        for stage in stages {
            // A render of `b` in `stage`.
            let at_stage = || {
                let preview_first = matches!(stage, Stage::NothingShown);
                let first = if preview_first { &b } else { &a };
                let first_small =
                    job_at(if preview_first { B } else { A }, SMALL, first.revision[0]);
                let mut live =
                    LiveRender::new(&r, first, Some(&first_small), preview_first, options())
                        .expect("live render");
                if !preview_first {
                    until_done(&mut live);
                    live.edit(&b, Some(&job_at(B, SMALL, 2))).expect("edit");
                }
                let reached = |live: &LiveRender| match stage {
                    Stage::NothingShown => live.layers().is_empty(),
                    Stage::PreviewTracing => !live.previewing() && !live.done(),
                    Stage::PreviewShown => live.previewing(),
                    Stage::FullTracing => !live.previewing() && live.layers().len() == 2,
                    Stage::Done => live.done(),
                };
                // One step a frame finds each stage, but for the preview
                // shown: at one step a frame the rest comes before the
                // preview is whole, and the full image starts with it.
                let steps = if matches!(stage, Stage::PreviewShown) {
                    8
                } else {
                    1
                };
                // At least one frame, so a session has taken the edit up.
                let mut frames = 0;
                while frames == 0 || !reached(&live) {
                    live.frame(steps).expect("frame");
                    frames += 1;
                    assert!(frames < 10_000, "{stage:?} never reached");
                }
                live
            };

            let mut live = at_stage();
            let edits = live.edit_number();
            let before = shown(&r, &presenter, &live);
            let small = job_at(C, SMALL, 3);
            assert!(live.edit(&small, Some(&small)).is_err(), "{stage:?}");
            assert_eq!(live.edit_number(), edits, "{stage:?}");
            assert_eq!(shown(&r, &presenter, &live), before, "{stage:?}");
            until_done(&mut live);
            assert_eq!(
                shown(&r, &presenter, &live),
                still(&r, &b),
                "{stage:?}: refused"
            );

            let mut live = at_stage();
            live.edit(&c, Some(&small)).expect("edit");
            until_done(&mut live);
            assert_eq!(
                shown(&r, &presenter, &live),
                still(&r, &c),
                "{stage:?}: accepted"
            );
        }
    }

    // Value: protects=a preview's budget reference is its image's batch only up to PREVIEW_BUDGET_BATCH, so the previews of a canvas of a million rays and more keep the dispatch work Chrome presented around (no 33 ms frames); fails_when=the cap is dropped or raised to the image's own batch (2^20 on a 1496x842 canvas), or a small image's reference is raised to the cap; why_new=a_previews_budget_is_for_its_images_batch uses images far under the cap; seam=none; no_claim=frame times in a browser (measured in Chrome on one GPU, docs/performance.md)
    /// The batch a preview's budget is for: its image's, up to the cap. With
    /// the default budget a preview of 421×237 on a 720p or larger canvas
    /// spends five times the budget a ray, smaller previews eight times.
    #[test]
    fn a_previews_budget_batch_is_capped() {
        assert_eq!(preview_budget_batch(64 * 36), 64 * 36);
        assert_eq!(preview_budget_batch(748 * 421), 748 * 421);
        assert_eq!(
            preview_budget_batch(PREVIEW_BUDGET_BATCH),
            PREVIEW_BUDGET_BATCH
        );
        // A 720p canvas, the site's 2× DPR canvas (first batch 2^20 rays),
        // and a 4K image's batch.
        for image_batch in [1280 * 720, crate::DEFAULT_MAX_BATCH] {
            assert_eq!(preview_budget_batch(image_batch), PREVIEW_BUDGET_BATCH);
        }
        let options = SessionOptions::default();
        let reference = preview_budget_batch(crate::DEFAULT_MAX_BATCH);
        let budget = |rays| options.batch_budget(reference, rays) / options.rhs_budget;
        assert_eq!(budget(421 * 237), 5);
        assert_eq!(budget(250 * 141), crate::MAX_BUDGET_SCALE);
        assert_eq!(budget(133 * 75), crate::MAX_BUDGET_SCALE);
        assert_eq!(budget(PREVIEW_BUDGET_BATCH), 1);
        assert_eq!(budget(1280 * 720), 1);
    }

    // Value: protects=a live view's preview sessions take the full image's batch as their budget's reference, so a preview spends more per ray and never more work a dispatch than the image; fails_when=LiveRender::new hands the caller's options on unchanged (a preview keeps the plain budget and takes ten dispatches) or gives the image's pixels where the image takes several batches (a preview's dispatch then outweighs the image's); why_new=dispatch.rs tests batch_budget's arithmetic only, nothing checked what LiveRender passes; seam=none; no_claim=the frame times in a browser (the Playwright drag test)
    /// A preview's budget is for the batch of the image it previews: the
    /// image itself when it is one batch, its batch size when it takes
    /// several, also for a session made later for a preview of another size.
    #[test]
    fn a_previews_budget_is_for_its_images_batch() {
        let Some(r) = renderer() else { return };
        let reference = |live: &LiveRender| -> Vec<(u32, u32)> {
            let tier = live.preview.as_ref().expect("a preview tier");
            tier.sessions
                .iter()
                .map(|p| (p.session.batch_size(), p.session.budget_batch()))
                .collect()
        };
        let (image, small) = (FULL.0 * FULL.1, SMALL.0 * SMALL.1);
        let mut live = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            true,
            options(),
        )
        .expect("live render");
        live.frame(0).expect("frame");
        assert_eq!(
            (live.full.batch_size(), live.full.budget_batch()),
            (image, image)
        );
        assert_eq!(reference(&live), [(small, image)]);
        // A quarter of the rays: four times the budget for each.
        let previewing = live
            .preview
            .as_ref()
            .expect("a preview tier")
            .options
            .clone();
        assert_eq!(
            previewing.batch_budget(image, small),
            4 * previewing.rhs_budget
        );
        // A preview of another size replaces the session, same reference.
        until_done(&mut live);
        live.edit(&job_at(B, FULL, 2), Some(&job_at(B, (16, 9), 2)))
            .expect("edit");
        live.frame(0).expect("frame");
        assert_eq!(reference(&live), [(16 * 9, image)]);

        // An image of several batches: its batch, not its pixels.
        let mut batched = LiveRender::new(
            &r,
            &job_at(A, FULL, 1),
            Some(&job_at(A, SMALL, 1)),
            true,
            small_batches(),
        )
        .expect("live render");
        batched.frame(0).expect("frame");
        assert_eq!(batched.full.budget_batch(), 256);
        assert_eq!(reference(&batched), [(256, 256)]);

        // An image of more rays than the cap: the cap, not its batch.
        let large = (960, 560);
        assert!(large.0 * large.1 > PREVIEW_BUDGET_BATCH);
        let mut capped = LiveRender::new(
            &r,
            &job_at(A, large, 1),
            Some(&job_at(A, SMALL, 1)),
            true,
            options(),
        )
        .expect("live render");
        capped.frame(0).expect("frame");
        assert_eq!(capped.full.budget_batch(), large.0 * large.1);
        assert_eq!(reference(&capped), [(small, PREVIEW_BUDGET_BATCH)]);
    }

    #[test]
    fn previews_keep_the_shape_within_the_pixel_budget() {
        assert_eq!(preview_size(1920, 1080, 100_000), (421, 237));
        assert_eq!(preview_size(1920, 1080, 518_400), (960, 540));
        assert_eq!(preview_size(3840, 2160, 100_000), (421, 237));
        // A budget the image fits in is the image itself.
        assert_eq!(preview_size(320, 180, 1_000_000), (320, 180));
        assert_eq!(preview_size(320, 180, 57_600), (320, 180));
        assert_eq!(preview_size(1, 1, 1), (1, 1));
        assert_eq!(preview_size(1, 1, 0), (1, 1));
        for (w, h) in [(1920, 1080), (1000, 1000), (1496, 842), (7, 4000), (33, 17)] {
            for budget in [50, 1_000, 10_000, 50_000, 123_457, 400_000] {
                let (pw, ph) = preview_size(w, h, budget);
                let what = format!("{w}x{h} in {budget}: {pw}x{ph}");
                assert!(u64::from(pw) * u64::from(ph) <= budget, "{what}");
                assert!(pw <= w && ph <= h && pw >= 1 && ph >= 1, "{what}");
                // The shape, to within a pixel either way, but for a side
                // held at its one pixel.
                let shape = f64::from(w) / f64::from(h);
                assert!(
                    pw == 1
                        || ph == 1
                        || (f64::from(pw) / f64::from(ph + 1)..=f64::from(pw + 1) / f64::from(ph))
                            .contains(&shape),
                    "{what}"
                );
            }
        }
    }

    /// What `view` colours a ray of these diagnostics: the shader's rule
    /// (debug_layer.wgsl) again, on the CPU.
    fn debug_colour(layer: DebugLayer, [class, steps, evaluations, _]: [u32; 4]) -> [f64; 3] {
        let count = match layer {
            DebugLayer::Steps => steps,
            DebugLayer::Evaluations => evaluations,
            DebugLayer::Ending => {
                let class = geodesic::TerminationClass::from_code(class).expect("a class");
                return debug_layer::ending_colour(class).map(f64::from);
            }
        };
        let (low, high) = layer.scale().expect("a scale");
        let (low, high) = (f64::from(low), f64::from(high));
        let t = 4.0 * (f64::from(count).clamp(low, high) / low).ln() / (high / low).ln();
        let i = (t as usize).min(3);
        std::array::from_fn(|c| {
            let [a, b] = [i, i + 1].map(|i| f64::from(debug_layer::RAMP[i][c]));
            a + (t - i as f64) * (b - a)
        })
    }

    /// Showing a debug layer renders the picture again with its rays'
    /// numbers kept, through the preview; each pixel then has the colour of
    /// its own ray, faded over the picture by the opacity, and the picture
    /// underneath is the one without a layer, byte for byte. Closing the
    /// layer keeps the picture and frees the numbers.
    #[test]
    fn a_debug_layer_colours_each_pixel_by_its_own_ray() {
        let Some(r) = renderer() else { return };
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let (b, b_small) = (job_at(B, FULL, 2), job_at(B, SMALL, 2));
        let mut live =
            LiveRender::new(&r, &b, Some(&b_small), false, options()).expect("live render");
        until_done(&mut live);
        let picture = shown(&r, &presenter, &live);
        let with_layer = |live: &LiveRender, layer, opacity| {
            drawn(&r, &presenter, live.size(), |view| {
                presenter
                    .present_live(live, Some(DebugView { layer, opacity }), view)
                    .expect("present")
            })
        };
        assert_eq!(
            with_layer(&live, DebugLayer::Steps, 1.0),
            picture,
            "a picture traced without the numbers has no layer"
        );

        assert!(live.keep_diagnostics(true).expect("keep"), "traced again");
        assert!(!live.keep_diagnostics(true).expect("keep"), "only once");
        assert!(live.changing() && !live.done());
        assert_eq!(shown(&r, &presenter, &live), picture, "the picture stays");
        while !live.previewing() {
            live.frame(8).expect("frame");
        }
        let numbers = |job: &GpuJob| {
            let options = SessionOptions::default();
            r.render(job, options, |_| {}).expect("render").diagnostics
        };
        // The preview's rays, each covering two by two pixels of the canvas.
        let small = numbers(&b_small);
        let over_preview = with_layer(&live, DebugLayer::Steps, 1.0);
        for (i, shown) in over_preview.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % FULL.0 as usize, i / FULL.0 as usize);
            let ray = small[y / 2 * SMALL.0 as usize + x / 2];
            for (c, want) in debug_colour(DebugLayer::Steps, ray).into_iter().enumerate() {
                let off = (f64::from(shown[c]) - want).abs();
                assert!(off <= 1.0, "preview pixel {i}: {shown:?}, {want}");
            }
        }
        until_done(&mut live);
        assert_eq!(shown(&r, &presenter, &live), picture, "the same picture");
        let full = numbers(&b);
        let classes: std::collections::BTreeSet<u32> = full.iter().map(|d| d[0]).collect();
        assert!(classes.len() >= 2, "sky and shadow: {classes:?}");
        for layer in DebugLayer::ALL {
            for opacity in [0.0, 0.5, 1.0] {
                let got = with_layer(&live, layer, opacity);
                let pixels = got.as_chunks::<4>().0.iter();
                for (i, (shown, below)) in pixels.zip(picture.as_chunks::<4>().0).enumerate() {
                    let colour = debug_colour(layer, full[i]);
                    for c in 0..3 {
                        let o = f64::from(opacity);
                        let want = o * colour[c] + (1.0 - o) * f64::from(below[c]);
                        let off = (f64::from(shown[c]) - want).abs();
                        assert!(
                            off <= 1.0,
                            "{layer:?} at {opacity}, pixel {i}: {shown:?}, {want}"
                        );
                    }
                    assert_eq!(shown[3], 255, "opaque");
                }
            }
        }

        assert!(!live.keep_diagnostics(false).expect("let go"));
        assert!(live.done(), "closing traces nothing");
        assert_eq!(shown(&r, &presenter, &live), picture);
        assert!(live.full.diagnostics().is_none());
        let tier = live.preview.as_ref().expect("a preview tier");
        assert!(tier.front.as_ref().is_some_and(|f| f.diagnostics.is_none()));
        assert!(
            tier.sessions
                .iter()
                .all(|p| p.session.diagnostics().is_none())
        );
    }

    /// Closing a layer while its rays are traced lets go of the numbers once
    /// they are done; and the numbers of an earlier camera are gone before
    /// the next camera's rays write theirs.
    #[test]
    fn diagnostics_follow_edits_and_a_close_mid_trace() {
        let Some(r) = renderer() else { return };
        let keeping = SessionOptions {
            batch_size: Some(200),
            ..Default::default()
        };
        let mut live =
            LiveRender::new(&r, &job_at(A, FULL, 1), None, false, keeping).expect("live render");
        until_done(&mut live);
        live.edit(&job_at(B, FULL, 2), None).expect("edit");
        let presenter = Presenter::new(&r, wgpu::TextureFormat::Rgba8Unorm).expect("presenter");
        let ending = DebugView {
            layer: DebugLayer::Ending,
            opacity: 1.0,
        };
        let fresh = drawn(&r, &presenter, FULL, |view| {
            presenter
                .present_live(&live, Some(ending), view)
                .expect("present")
        });
        assert!(fresh.iter().all(|&b| b == 0), "nothing of the old camera");
        while live.full.in_flight().is_none() {
            live.frame(1).expect("frame");
        }
        live.keep_diagnostics(false).expect("let go");
        assert!(live.full.diagnostics().is_some(), "still written into");
        until_done(&mut live);
        assert!(live.full.diagnostics().is_none());
    }

    /// A preview overtaken in the middle never finishes, so closing the
    /// layer must not wait for it: its session goes, numbers and all.
    #[test]
    fn closing_a_layer_frees_an_overtaken_previews_numbers() {
        let Some(r) = renderer() else { return };
        let keeping = SessionOptions {
            read_diagnostics: true,
            ..small_batches()
        };
        let (a, a_small) = (job_at(A, FULL, 1), job_at(A, SMALL, 1));
        let mut live = LiveRender::new(&r, &a, Some(&a_small), false, keeping).expect("live");
        until_done(&mut live);
        // B previews slowly, at the full size; C at one pixel overtakes it.
        for (position, size, revision) in [(B, FULL, 2), (C, (1, 1), 3)] {
            let job = |size| job_at(position, size, revision);
            live.edit(&job(FULL), Some(&job(size))).expect("edit");
            live.frame(0).expect("frame");
        }
        while live.shown_edit() != Some(2) {
            live.frame(2).expect("frame");
        }
        let holding = |live: &LiveRender| {
            let tier = live.preview.as_ref().expect("a preview tier");
            let sessions = tier.sessions.iter();
            sessions
                .filter(|p| p.session.diagnostics().is_some())
                .count()
        };
        assert!(holding(&live) > 0);
        live.keep_diagnostics(false).expect("let go");
        until_done(&mut live);
        assert_eq!(holding(&live), 0);
        // The next edits find sessions as before.
        live.edit(&a, Some(&a_small)).expect("edit");
        until_done(&mut live);
    }

    /// A click means the picture on the canvas: until the newest camera's
    /// preview is whole, the camera before it. In another space it means the
    /// newest, whose picture is about to come.
    #[test]
    fn the_job_shown_has_the_camera_of_the_picture() {
        let Some(r) = renderer() else { return };
        let (a, a_small) = (job_at(A, FULL, 1), job_at(A, SMALL, 1));
        let (b, b_small) = (job_at(B, FULL, 2), job_at(B, SMALL, 2));
        let mut live = LiveRender::new(&r, &a, Some(&a_small), false, options()).expect("live");
        assert_eq!(live.job_shown(), &a);
        until_done(&mut live);
        live.edit(&b, Some(&b_small)).expect("edit");
        assert_eq!(live.job_shown(), &a, "A is still on the canvas");
        while !live.previewing() {
            live.frame(2).expect("frame");
        }
        assert_eq!(live.job_shown(), &b, "at the full image's size");
        until_done(&mut live);
        assert_eq!(live.job_shown(), &b);
        let flat = |job: &GpuJob| GpuJob {
            metric: Analytic::Minkowski,
            ..job.clone()
        };
        live.edit(&flat(&a), Some(&flat(&a_small))).expect("edit");
        assert_eq!(live.job_shown(), &flat(&a), "B's ray would run no more");
        // Another sky changes no ray: the picture's camera still counts.
        until_done(&mut live);
        let starry = |job: &GpuJob| GpuJob {
            sky: Sky::Stars,
            ..flat(job)
        };
        live.edit(&starry(&b), Some(&starry(&b_small)))
            .expect("edit");
        assert_eq!(live.job_shown(), &flat(&a));
    }

    // Value: protects=a ray recorded right after the ship is switched on or off runs in the scene the reader now has; fails_when=same_space leaves out something a ray can end on; why_new=review finding: the outside view's ship was left out; seam=none; no_claim=the canvas
    #[test]
    fn a_ship_makes_another_space_and_lights_do_not() {
        let with = |ship_half_length: f64, lights: Option<[f64; 2]>| GpuJob {
            voyage: Some(crate::Voyage {
                ship_position: [0.0; 3],
                speed: 2.0,
                galaxy_position: [0.0, 72.0, 0.0],
                galaxy_radius: 12.5,
                doppler: true,
                galaxy: true,
                starfield: true,
                hdr: false,
                bloom: false,
                auto_exposure: false,
                vignette: false,
                outside: true,
                passing: crate::Passing {
                    ship_half_length,
                    lights,
                    track_offset: 0.0,
                },
                samples: 1,
            }),
            ..job_at(A, SMALL, 1)
        };
        assert!(!with(4.6, None).same_space(&with(0.0, None)));
        assert!(with(4.6, None).same_space(&with(4.6, Some([28.0, 20.0]))));
    }
}
