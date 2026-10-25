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
//!  REST_FRAMES frames ──────► full session: the shown revision at full
//!  without an edit           resolution, retraced (rays in flight CANCELLED,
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
//! canvas sizes them so that a new one arrives about every frame
//! ([`LiveRender::stalls`] says when they do not).

use crate::present::Filter;
use crate::{GpuJob, RenderError, Renderer, Session, SessionOptions};

/// Frames without an edit before the full resolution is traced: about 0.1 s
/// at 60 Hz, so a drag that pauses briefly does not start it.
pub const REST_FRAMES: u32 = 6;

/// Preview sessions that trace at once: while one's completion is read back
/// (the counter maps a frame after the work is submitted, in a browser), the
/// next edit starts on the other, so a preview can arrive every frame.
pub const PREVIEW_SESSIONS: usize = 2;

/// Advance dispatches per submission of a preview session: enough that a
/// preview's rays usually all end within the frame it starts in (the rays
/// that end early make the remaining dispatches cheap), so the next frame
/// shows it.
pub const PREVIEW_ROUNDS_PER_SUBMIT: u32 = 8;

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
    /// Whether every ray of `edit` has been traced.
    traced: bool,
    /// Whether a step this frame could only wait for the GPU: the session
    /// takes no more steps until the next frame.
    waiting: bool,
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
    /// The last complete preview, and its edit.
    front: Option<(wgpu::Texture, u64)>,
}

/// A scene rendered while it is being edited.
pub struct LiveRender {
    renderer: Renderer,
    full: Session,
    /// The latest edit's full-resolution job.
    job: GpuJob,
    /// The edit the full session traces; `None` before it starts.
    full_edit: Option<u64>,
    full_traced: bool,
    preview: Option<Previews>,
    /// The newest edit; the first revision is edit 0.
    latest: u64,
    frames_since_edit: u32,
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
        let full_session = renderer.session(full, options.clone())?;
        let preview = match preview {
            Some(job) => {
                job.validate()?;
                Some(Previews {
                    job: job.clone(),
                    // The first revision, traced now or never: without the
                    // preview first it goes to the full image alone.
                    taken: (!preview_first).then_some(0),
                    sessions: Vec::new(),
                    options: SessionOptions {
                        rounds_per_submit: PREVIEW_ROUNDS_PER_SUBMIT,
                        ..options
                    },
                    front: None,
                })
            }
            None => None,
        };
        Ok(Self {
            renderer: renderer.clone(),
            full: full_session,
            job: full.clone(),
            full_edit: (!preview_first).then_some(0),
            full_traced: false,
            preview,
            latest: 0,
            frames_since_edit: 0,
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
            Some((texture, _)) => (texture.width(), texture.height()),
            None => (p.job.camera.width, p.job.camera.height),
        })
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
        check_size(full, self.full.size(), "the full image")?;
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
        self.frames_since_edit = 0;
        if self.preview.is_none() {
            self.retrace_full()?;
        }
        Ok(self.latest)
    }

    fn retrace_full(&mut self) -> Result<(), RenderError> {
        self.full.retrace(&self.job)?;
        self.full_edit = Some(self.latest);
        self.full_traced = false;
        Ok(())
    }

    /// One animation frame's work: at most `steps` session steps (each
    /// submits bounded work and never waits in a browser), the previews'
    /// first, in turns, the oldest edit's first.
    pub fn frame(&mut self, steps: u32) -> Result<(), RenderError> {
        self.frames_since_edit = self.frames_since_edit.saturating_add(1);
        let mut left = steps;
        let latest = self.latest;
        if let Some(tier) = &mut self.preview {
            for preview in &mut tier.sessions {
                preview.waiting = false;
            }
            let wanted = tier.taken.is_none_or(|taken| taken < latest);
            let started = wanted && tier.take_up(&self.renderer, latest)?;
            self.pictures += tier.step(&self.renderer, &mut left)?;
            if wanted && !started {
                // A session these steps freed takes the edit up at once.
                if tier.take_up(&self.renderer, latest)? {
                    self.pictures += tier.step(&self.renderer, &mut left)?;
                } else {
                    self.stalls += 1;
                }
            }
        }
        let shown = self.shown_edit();
        let resting = self.frames_since_edit >= REST_FRAMES && shown == Some(latest);
        if resting && self.full_edit.is_none_or(|e| e < latest) {
            self.retrace_full()?;
        }
        // Only the newest edit is worth tracing at full resolution.
        if self.full_edit == Some(latest) {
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
        Ok(())
    }

    /// The edit of the preview on the canvas.
    fn shown_edit(&self) -> Option<u64> {
        self.preview
            .as_ref()
            .and_then(|tier| tier.front.as_ref())
            .map(|(_, edit)| *edit)
    }

    /// The textures to draw, bottom first: the last complete preview
    /// (stretched smoothly) unless the full image of the same or a newer
    /// edit is complete, and the full image where it holds the edit shown
    /// (as far as it is traced).
    pub fn layers(&self) -> Vec<(&wgpu::Texture, Filter)> {
        let full = (self.full.image(), Filter::Nearest);
        let front = self.preview.as_ref().and_then(|tier| tier.front.as_ref());
        match front {
            Some((texture, edit)) if !(self.full_traced && self.full_edit >= Some(*edit)) => {
                let mut layers = vec![(texture, Filter::Smooth)];
                if self.full_edit == Some(*edit) {
                    layers.push(full);
                }
                layers
            }
            _ if self.full_edit.is_some() => vec![full],
            _ => Vec::new(),
        }
    }

    /// Whether the canvas shows a preview whose full image has not started:
    /// the view is changing, or has just stopped.
    pub fn previewing(&self) -> bool {
        let front = self.shown_edit();
        front.is_some() && self.full_edit < front
    }

    /// Whether the newest edit has been traced at full resolution.
    pub fn done(&self) -> bool {
        self.full_edit == Some(self.latest) && self.full_traced
    }

    /// How many pictures have been completed: previews put on the canvas
    /// and full images traced. Its rate is how fast the canvas follows the
    /// edits.
    pub fn pictures(&self) -> u64 {
        self.pictures
    }

    /// How many frames the newest edit had to wait because every preview
    /// session was still tracing: while the edits come every frame, a sign
    /// that the previews are too large to arrive every frame.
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

fn check_size(job: &GpuJob, size: (u32, u32), what: &str) -> Result<(), RenderError> {
    let got = (job.camera.width, job.camera.height);
    if got != size {
        return Err(RenderError::Limit(format!(
            "an edit must keep {what}'s size {}x{}, got {}x{}",
            size.0, size.1, got.0, got.1
        )));
    }
    Ok(())
}

impl Previews {
    /// Starts `edit` (the latest job) on a free session: one that has
    /// traced its edit, or traces one older than the preview shown (its
    /// picture would never be shown), or a new one while there are fewer
    /// than [`PREVIEW_SESSIONS`]. A session of another size is replaced.
    /// False when every session is busy.
    fn take_up(&mut self, renderer: &Renderer, edit: u64) -> Result<bool, RenderError> {
        let shown = self.front.as_ref().map(|(_, e)| *e);
        let free = self
            .sessions
            .iter()
            .position(|p| p.traced || shown.is_some_and(|shown| p.edit < shown));
        let size = (self.job.camera.width, self.job.camera.height);
        match free {
            Some(i) if self.sessions[i].session.size() == size => {
                self.sessions[i].session.retrace(&self.job)?;
            }
            Some(i) => {
                self.sessions[i].session = renderer.session(&self.job, self.options.clone())?;
            }
            None if self.sessions.len() < PREVIEW_SESSIONS => {
                self.sessions.push(Preview {
                    session: renderer.session(&self.job, self.options.clone())?,
                    edit,
                    traced: false,
                    waiting: false,
                });
            }
            None => return Ok(false),
        }
        let i = free.unwrap_or(self.sessions.len() - 1);
        self.sessions[i].edit = edit;
        self.sessions[i].traced = false;
        self.sessions[i].waiting = false;
        self.taken = Some(edit);
        Ok(true)
    }

    /// Steps the sessions still tracing, one step each in turn, the oldest
    /// edit's first, until they are traced, wait for the GPU, or `left`
    /// runs out; shows each that completes newer than the preview shown.
    /// Returns how many it showed.
    fn step(&mut self, renderer: &Renderer, left: &mut u32) -> Result<u64, RenderError> {
        let mut order: Vec<usize> = (0..self.sessions.len()).collect();
        order.sort_by_key(|&i| self.sessions[i].edit);
        let mut shown = 0;
        loop {
            let mut stepped = false;
            for &i in &order {
                let preview = &mut self.sessions[i];
                if preview.traced || preview.waiting || *left == 0 {
                    continue;
                }
                *left -= 1;
                stepped = true;
                let progress = preview.session.step()?;
                preview.waiting = progress.waiting;
                if progress.done {
                    preview.traced = true;
                    if self.front.as_ref().is_none_or(|(_, e)| *e < preview.edit) {
                        show(renderer, &preview.session, &mut self.front, preview.edit)?;
                        shown += 1;
                    }
                }
            }
            if !stepped {
                return Ok(shown);
            }
        }
    }
}

/// Copies `session`'s traced image to the front texture, made anew when its
/// size differs: the canvas shows it from now on, as edit `edit`.
fn show(
    renderer: &Renderer,
    session: &Session,
    front: &mut Option<(wgpu::Texture, u64)>,
    edit: u64,
) -> Result<(), RenderError> {
    let (width, height) = session.size();
    let texture = match front.take() {
        Some((texture, _)) if (texture.width(), texture.height()) == (width, height) => texture,
        _ => renderer.scoped(|| {
            // Drawn only once a complete preview has been copied in.
            Ok(renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("warp-sim preview front"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: crate::IMAGE_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            }))
        })?,
    };
    let mut encoder = renderer.encoder();
    encoder.copy_texture_to_texture(
        session.image().as_image_copy(),
        texture.as_image_copy(),
        texture.size(),
    );
    renderer.queue.submit([encoder.finish()]);
    *front = Some((texture, edit));
    Ok(())
}

#[cfg(test)]
mod tests {
    use metric::Analytic;
    use oracle::{Camera, Job, Settings};

    use super::*;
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
            capture_delta: job.settings().capture_delta,
            length_unit: job.length_unit(),
            revision: job.revision(),
            settings: GpuSettings::default(),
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
            frames + rest >= REST_FRAMES,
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
        // Steps enough to finish a preview free its session, which takes
        // the edit up in the same frame: no stall.
        live.frame(64).expect("frame");
        assert_eq!(live.stalls(), 2, "the steps freed a session the same frame");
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

    // Value: protects=an edit is taken in every stage of a live render, and an edit the render refuses changes nothing in any of them: the picture, the edit number and the final image stay; fails_when=a refused edit leaves state behind (the preview job, the edit counter, frames_since_edit) or an edit in some stage is lost (a busy session, a full image half traced); why_new=state-machines review: the edit and refused-edit cells of each LiveRender stage were untested (D6); seam=none; no_claim=the browser's frame timing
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
                let mut frames = 0;
                while !reached(&live) {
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
}
