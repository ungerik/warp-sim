//! A render that follows edits: the scene on a live canvas changes (the
//! camera moves, a toggle swaps the metric) and the picture follows, fast
//! while the edits come and sharp once they stop.
//!
//! ```text
//!  edit (a new revision) ──► preview session: the revision at reduced
//!                            resolution, traced to its end before the next
//!                            edit is taken up (the newest edit wins, the
//!                            ones between are skipped), then copied to the
//!                            front texture and shown, stretched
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

use crate::present::Filter;
use crate::{GpuJob, RenderError, Renderer, Session, SessionOptions};

/// Frames without an edit before the full resolution is traced: about 0.1 s
/// at 60 Hz, so a drag that pauses briefly does not start it.
pub const REST_FRAMES: u32 = 6;

/// The preview's image size for a `width`×`height` image: each side divided
/// by the smallest whole factor (at least 2) that brings it to at most
/// `max_pixels` pixels, rounded up, so the preview keeps the image's shape.
pub fn preview_size(width: u32, height: u32, max_pixels: u64) -> (u32, u32) {
    let mut factor = 2u32;
    while u64::from(width.div_ceil(factor)) * u64::from(height.div_ceil(factor)) > max_pixels.max(1)
        && factor < width.max(height)
    {
        factor += 1;
    }
    (width.div_ceil(factor), height.div_ceil(factor))
}

/// The reduced-resolution tier.
struct Preview {
    session: Session,
    /// The latest edit's preview job (applied when the session takes it up).
    job: GpuJob,
    /// The edit the session traces, or traced last.
    edit: u64,
    /// Whether every ray of `edit` has been traced.
    traced: bool,
    /// The last complete preview, and its edit.
    front: wgpu::Texture,
    front_edit: Option<u64>,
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
    preview: Option<Preview>,
    /// The newest edit; the first revision is edit 0.
    latest: u64,
    frames_since_edit: u32,
    /// Pictures completed: previews shown and full images traced.
    pictures: u64,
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
            Some(job) => Some(Preview::new(renderer, job, preview_first, &options)?),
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
        })
    }

    /// The full-resolution image size.
    pub fn size(&self) -> (u32, u32) {
        self.full.size()
    }

    /// The preview's image size, if there is a preview tier.
    pub fn preview_size(&self) -> Option<(u32, u32)> {
        self.preview.as_ref().map(|p| p.session.size())
    }

    /// The newest edit's number (0 for the first revision).
    pub fn edit_number(&self) -> u64 {
        self.latest
    }

    /// Takes a new revision of the scene: `full` at the full image size and
    /// `preview` at the preview's (required when there is a preview tier,
    /// ignored otherwise). Without a preview tier the full image is retraced
    /// at once; with one, the preview takes the edit up once its current
    /// one is traced, and the full image once the edits stop.
    pub fn edit(&mut self, full: &GpuJob, preview: Option<&GpuJob>) -> Result<u64, RenderError> {
        check_size(full, self.full.size(), "the full image")?;
        full.validate()?;
        match (&mut self.preview, preview) {
            (Some(tier), Some(job)) => {
                check_size(job, tier.session.size(), "the preview")?;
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
    /// submits bounded work and never waits in a browser), the preview's
    /// first.
    pub fn frame(&mut self, steps: u32) -> Result<(), RenderError> {
        self.frames_since_edit = self.frames_since_edit.saturating_add(1);
        let mut left = steps;
        let latest = self.latest;
        if let Some(tier) = &mut self.preview {
            if tier.traced && tier.edit < latest {
                tier.session.retrace(&tier.job)?;
                tier.edit = latest;
                tier.traced = false;
            }
            while !tier.traced && left > 0 {
                left -= 1;
                if tier.session.step()?.done {
                    tier.traced = true;
                    tier.show(&self.renderer);
                    self.pictures += 1;
                }
            }
        }
        let shown = self.preview.as_ref().and_then(|tier| tier.front_edit);
        let resting = self.frames_since_edit >= REST_FRAMES && shown == Some(latest);
        if resting && self.full_edit.is_none_or(|e| e < latest) {
            self.retrace_full()?;
        }
        // Only the newest edit is worth tracing at full resolution.
        if self.full_edit == Some(latest) {
            while !self.full_traced && left > 0 {
                left -= 1;
                if self.full.step()?.done {
                    self.full_traced = true;
                    self.pictures += 1;
                }
            }
        }
        Ok(())
    }

    /// The textures to draw, bottom first: the last complete preview
    /// (stretched smoothly) unless the full image of the same or a newer
    /// edit is complete, and the full image where it holds the edit shown
    /// (as far as it is traced).
    pub fn layers(&self) -> Vec<(&wgpu::Texture, Filter)> {
        let full = (self.full.image(), Filter::Nearest);
        let front = self
            .preview
            .as_ref()
            .and_then(|tier| Some((tier.front_edit?, &tier.front)));
        match front {
            Some((edit, texture)) if !(self.full_traced && self.full_edit >= Some(edit)) => {
                let mut layers = vec![(texture, Filter::Smooth)];
                if self.full_edit == Some(edit) {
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
        let front = self.preview.as_ref().and_then(|tier| tier.front_edit);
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

impl Preview {
    fn new(
        renderer: &Renderer,
        job: &GpuJob,
        trace_now: bool,
        options: &SessionOptions,
    ) -> Result<Self, RenderError> {
        let session = renderer.session(job, options.clone())?;
        let (width, height) = session.size();
        // Drawn only once a complete preview has been copied in.
        let front = renderer.scoped(|| {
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
        })?;
        Ok(Self {
            session,
            job: job.clone(),
            // The first revision, traced now or never: without the preview
            // first it goes to the full image alone, and the first edit is
            // taken up at once.
            edit: 0,
            traced: !trace_now,
            front,
            front_edit: None,
        })
    }

    /// Copies the traced preview to the front texture: the canvas shows it
    /// from now on.
    fn show(&mut self, renderer: &Renderer) {
        let mut encoder = renderer.encoder();
        encoder.copy_texture_to_texture(
            self.session.image().as_image_copy(),
            self.front.as_image_copy(),
            self.front.size(),
        );
        renderer.queue.submit([encoder.finish()]);
        self.front_edit = Some(self.edit);
    }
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

    /// Edits keep the image sizes and bring a preview job when there is a
    /// preview tier.
    #[test]
    fn edits_of_another_size_are_refused() {
        let Some(r) = renderer() else { return };
        let a = job_at(A, FULL, 1);
        let small = job_at(A, SMALL, 1);
        let mut live = LiveRender::new(&r, &a, Some(&small), false, options()).expect("live");
        for result in [
            live.edit(&small, Some(&small)),
            live.edit(&a, Some(&a)),
            live.edit(&a, None),
        ] {
            assert!(
                matches!(
                    result,
                    Err(RenderError::Limit(_) | RenderError::Unsupported(_))
                ),
                "{result:?}"
            );
        }
        assert_eq!(live.edit_number(), 0);
    }

    #[test]
    fn previews_keep_the_shape_within_the_pixel_budget() {
        assert_eq!(preview_size(1920, 1080, 100_000), (384, 216));
        assert_eq!(preview_size(1408, 792, 100_000), (352, 198));
        // Never the full size: at least half each way.
        assert_eq!(preview_size(320, 180, 1_000_000), (160, 90));
        assert_eq!(preview_size(3840, 2160, 100_000), (384, 216));
        // Odd sizes round up, so no pixel row is lost.
        assert_eq!(preview_size(33, 17, 1_000_000), (17, 9));
        assert_eq!(preview_size(1, 1, 1), (1, 1));
        for (w, h) in [(1920, 1080), (1000, 1000), (7, 4000)] {
            let (pw, ph) = preview_size(w, h, 50_000);
            assert!(
                u64::from(pw) * u64::from(ph) <= 50_000,
                "{w}x{h}: {pw}x{ph}"
            );
        }
    }
}
