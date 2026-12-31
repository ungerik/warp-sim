//! The live canvas: a scene rendered by the f32 GPU column onto an HTML
//! canvas, progressively and without ever blocking the page, and, for a
//! view the reader steers, re-rendered on every edit.
//!
//! ```text
//!  scene JSON ──► crate::jobs (the live canvas's checks; the CLI's mapping
//!                 at the tolerance the pixel size calls for; a preview job
//!                 for an interactive view)
//!  canvas ──► wgpu instance (WebGPU) ──► surface ──► Renderer::create
//!
//!  update(scene JSON) ──► a new revision for the same device, pipelines and
//!                         surface: previewed at reduced resolution (at most
//!                         setPreviewPixels pixels, which the page adapts so
//!                         that previews arrive at its target rate), then
//!                         traced at full resolution once the edits stop
//!                         (render::LiveRender); an invalid one keeps the
//!                         revision shown
//!
//!  each animation frame: frame(now)
//!     up to STEPS_PER_FRAME session steps; the full image waits until no
//!     edit came for render::live::REST_MS of that clock (each submits bounded work:
//!     a batch start, advance rounds, or a batch end; never a wait)
//!     present: the preview and the full image as traced so far, untraced
//!     pixels transparent
//!     check: a lost device or an uncaptured GPU error fails the frame
//!
//!  recordRay(u, v) ──► the job of the picture shown, one pixel of it, in line
//!  takeRay(), once a frame ──► render::PathRecorder, one ray at a time ──►
//!                         the ray with every step, as JSON
//! ```
//!
//! The counter readbacks the sessions need map between frames, on the
//! browser's event loop, so stepping more often than that only finds the
//! staging ring full: a few steps per frame are enough.
//!
//! A view owns its GPU device: freeing it (the figure left the viewport,
//! lost the live slot or failed) destroys the device, because wgpu's WebGPU
//! objects release nothing when dropped. The terrains it built outlive it:
//! the page's next view takes them over (`BUILT`).

use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};

use diff::columns::DesertInputs;
use render::{
    DebugLayer, DebugView, GpuJob, LiveRender, PathRecorder, Presenter, RenderError, Renderer,
    SessionOptions,
};
use scene::RevisionId;
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

use crate::jobs::{Grounds, LiveJobs, PREVIEW_PIXELS, keep_built, live_jobs, preview_budget};

/// Session steps one animation frame may take: the two previews' and the
/// full image's (a session that can only wait for its readbacks takes no
/// more).
pub const STEPS_PER_FRAME: u32 = 12;

/// Frames in a row the canvas may give no texture before the view fails,
/// about a second at 60 Hz.
pub const MAX_FRAMES_WITHOUT_TEXTURE: u32 = 60;

#[wasm_bindgen(inline_js = r#"
// One record per view start: begin_device_capture returns it, the
// requestDevice wrapper fills in the device, and end_device_capture takes
// Single-capture device/layout shim: captures wgpu's GPUDevice and exact
// GPUBindGroupLayout objects during Renderer::create without opening a second
// WebGPU adapter/device. Only `label === 'warp-sim'` requestDevice calls are
// claimed, any overlapping start immediately disarms and restores prototypes so
// two starts can never cross-wire devices, originals stay bound in local
// closures, teardown detaches references, and prewarm pops its validation error
// scope before awaiting async pipeline promises.
let inFlight = 0;
let activeRecord = null;

function disarmActive() {
  if (!activeRecord) return;
  const r = activeRecord;
  activeRecord = null;
  r.restore();
  r.device = null;
  r.layouts = null;
}

export function begin_device_capture() {
  inFlight += 1;
  if (inFlight > 1) {
    // Disarm any earlier capture so overlapping starts never cross-wire devices.
    disarmActive();
    return { overlapping: true };
  }
  if (typeof GPUAdapter === 'undefined' || !GPUAdapter.prototype) {
    return { overlapping: true };
  }
  let origReq = null;
  let origBgl = null;
  let installedReq = null;
  let installedBgl = null;
  const record = {
    device: null,
    layouts: new Map(),
    restore() {
      try {
        if (origReq && installedReq && GPUAdapter.prototype.requestDevice === installedReq) {
          GPUAdapter.prototype.requestDevice = origReq;
        }
      } catch {}
      try {
        if (
          origBgl &&
          installedBgl &&
          typeof GPUDevice !== 'undefined' &&
          GPUDevice.prototype &&
          GPUDevice.prototype.createBindGroupLayout === installedBgl
        ) {
          GPUDevice.prototype.createBindGroupLayout = origBgl;
        }
      } catch {}
    },
  };
  try {
    origReq = GPUAdapter.prototype.requestDevice;
    if (typeof origReq !== 'function') return { overlapping: true };
    installedReq = function (...args) {
      const p = origReq.apply(this, args);
      const label = args[0] && args[0].label;
      if (label !== 'warp-sim' || activeRecord !== record || record.device !== null) return p;
      record.device = 'pending';
      return p.then(
        (dev) => {
          if (activeRecord === record) {
            record.device = dev;
          } else if (record.device === 'pending') {
            record.device = null;
          }
          return dev;
        },
        (err) => {
          if (record.device === 'pending') record.device = null;
          throw err;
        },
      );
    };
    GPUAdapter.prototype.requestDevice = installedReq;
    if (typeof GPUDevice !== 'undefined' && GPUDevice.prototype) {
      origBgl = GPUDevice.prototype.createBindGroupLayout;
      if (typeof origBgl === 'function') {
        installedBgl = function (desc) {
          const bgl = origBgl.call(this, desc);
          if (activeRecord === record && record.device === this && desc && desc.label) {
            record.layouts.set(desc.label, bgl);
          }
          return bgl;
        };
        GPUDevice.prototype.createBindGroupLayout = installedBgl;
      }
    }
  } catch {
    record.restore();
    record.device = null;
    record.layouts = null;
    return { overlapping: true };
  }
  activeRecord = record;
  return record;
}

export function end_device_capture(record) {
  if (!record) return null;
  if (inFlight > 0) inFlight -= 1;
  if (record.overlapping || activeRecord !== record) return null;
  activeRecord = null;
  record.restore();
  const device = record.device;
  const layouts = record.layouts;
  // Detach from the closure-retained record so saved wrappers never pin GPU objects.
  record.device = null;
  record.layouts = null;
  return device && device !== 'pending' ? { device, layouts } : null;
}

export async function prewarm_on_device(captured, specs) {
  if (!captured || !captured.device || typeof captured.device.createComputePipelineAsync !== 'function') {
    return false;
  }
  const { device, layouts } = captured;
  // Require every module's explicit bind-group layouts so prewarm never
  // falls back to layout: 'auto' (which misses Dawn's cache and compiles twice).
  for (const [, layoutLabels] of specs) {
    if (!layoutLabels || layoutLabels.length === 0 || !layoutLabels.every((label) => layouts.has(label))) {
      return false;
    }
  }
  const hasScope =
    typeof device.pushErrorScope === 'function' && typeof device.popErrorScope === 'function';
  let scopePushed = false;
  if (hasScope) {
    try {
      device.pushErrorScope('validation');
      scopePushed = true;
    } catch {
      return false;
    }
  }
  const tasks = [];
  let loopOk = false;
  try {
    for (const [code, layoutLabels, entries] of specs) {
      const module = device.createShaderModule({ code });
      const layout = device.createPipelineLayout({
        bindGroupLayouts: layoutLabels.map((label) => layouts.get(label)),
      });
      for (const entryPoint of entries) {
        tasks.push(
          device.createComputePipelineAsync({
            layout,
            compute: { module, entryPoint },
          }),
        );
      }
    }
    loopOk = true;
  } catch {
    loopOk = false;
  }
  // Pop the LIFO error scope synchronously right after issuing the GPU calls
  // (before any await) so no concurrent caller's scope can ever interleave.
  let scopePromise = null;
  if (scopePushed) {
    try {
      scopePromise = device.popErrorScope();
    } catch {
      loopOk = false;
    }
  }
  const settled = await Promise.allSettled(tasks);
  let scopeErr = null;
  if (scopePromise) {
    try {
      scopeErr = await scopePromise;
    } catch {
      return false;
    }
  }
  return loopOk && !scopeErr && settled.every((r) => r.status === 'fulfilled');
}
"#)]
extern "C" {
    fn begin_device_capture() -> JsValue;
    fn end_device_capture(record: &JsValue) -> JsValue;
    fn prewarm_on_device(captured: &JsValue, specs: js_sys::Array) -> js_sys::Promise;
}

thread_local! {
    /// The terrains the page's views built, kept when a view is freed, a
    /// start fails, or a Web Worker installs a procedural Arizona terrain
    /// ([`keep_built`], [`install_arizona_terrain`]): a figure that starts
    /// again (scrolled back into view, or a Retry) or updates clones their
    /// `Arc` handles instead of emptying the cache so overlapping starts
    /// never lose a prebuilt terrain ([`Grounds::with_built`]).
    static BUILT: RefCell<Vec<DesertInputs>> = const { RefCell::new(Vec::new()) };
    /// Environment shader families already pre-compiled asynchronously into
    /// this page's browser shader cache (keyed by `render::shader::prewarm_modules`).
    static PREWARMED: RefCell<HashSet<&'static str>> = RefCell::new(HashSet::new());
}

fn push_module_spec(specs: &js_sys::Array, code: &str, layouts: &[&str], entries: &[&str]) {
    let tuple = js_sys::Array::new();
    tuple.push(&JsValue::from_str(code));
    let layout_list = js_sys::Array::new();
    for &label in layouts {
        layout_list.push(&JsValue::from_str(label));
    }
    tuple.push(&layout_list);
    let entry_list = js_sys::Array::new();
    for &ep in entries {
        entry_list.push(&JsValue::from_str(ep));
    }
    tuple.push(&entry_list);
    specs.push(&tuple);
}

/// Pre-compiles every compute pipeline `job` needs in parallel on the
/// already-created `GPUDevice` via `createComputePipelineAsync` using the exact
/// `GPUBindGroupLayout` objects `wgpu` created, so Dawn generates identical MSL
/// and hits the warm cache when `wgpu` calls synchronous `createComputePipeline`.
async fn prewarm_pipelines_for(captured: &JsValue, job: &render::GpuJob) {
    if captured.is_null() || captured.is_undefined() {
        return;
    }
    let (key, modules) = render::shader::prewarm_modules(job);
    if PREWARMED.with_borrow(|done| done.contains(key)) {
        return;
    }
    let specs = js_sys::Array::new();
    for module in &modules {
        push_module_spec(&specs, &module.source, module.layouts, module.entries);
    }
    if let Ok(ok) = wasm_bindgen_futures::JsFuture::from(prewarm_on_device(captured, specs)).await
        && ok.as_bool() == Some(true)
    {
        PREWARMED.with_borrow_mut(|done| {
            done.insert(key);
        });
    }
}

/// Keeps `built` for the page's next view (BUILT).
fn hand_back(built: Vec<DesertInputs>) {
    BUILT.with_borrow_mut(|kept| *kept = keep_built(std::mem::take(kept), built));
}

/// Installs a procedural Arizona terrain built in a Web Worker into the page's
/// cache so the next [`LiveView::update`] or [`LiveView::start_interactive`]
/// reuses it directly without rebuilding 1.8 M heights or their pyramids on
/// the browser's main thread.
#[wasm_bindgen]
pub fn install_arizona_terrain(seed: u32, data: &[f32], steepness: &[f64]) -> Result<(), JsError> {
    let terrain = render::environment::arizona::from_packed(data, steepness)
        .ok_or_else(|| JsError::new("invalid packed Arizona terrain payload"))?;
    hand_back(vec![Grounds::arizona_entry(
        seed,
        std::sync::Arc::new(terrain),
    )]);
    Ok(())
}

fn js(err: impl std::fmt::Display) -> JsError {
    JsError::new(&err.to_string())
}

/// A scene the live canvas cannot render, as an `Error` named `SceneError`,
/// so the page tells a bad scene file from a GPU that failed.
fn scene_error(message: &str) -> JsValue {
    let err = js_sys::Error::new(message);
    err.set_name("SceneError");
    err.into()
}

/// Disables HDR voyage shading when the WebGPU surface fell back to 8-bit SDR
/// so extended-range linear values are not hard-clipped on a UNORM swapchain.
fn gate_voyage_hdr(job: &mut render::GpuJob, hdr_surface: bool) {
    if !hdr_surface && let Some(v) = &mut job.voyage {
        v.hdr = false;
    }
}

/// A scene rendering onto a canvas.
#[wasm_bindgen]
pub struct LiveView {
    renderer: Renderer,
    surface: wgpu::Surface<'static>,
    surface_format: wgpu::TextureFormat,
    presenter: Presenter,
    live: LiveRender,
    /// The rays' numbers shown over the picture, if any.
    debug: Option<DebugView>,
    /// The ray being recorded.
    recording: Option<PathRecorder>,
    /// The rays to record after it, one at a time: a recorder holds memory of
    /// the graphics card, a pixel and its scene hardly any.
    asked: VecDeque<(GpuJob, (u32, u32))>,
    /// The most pixels the next edit's preview holds; none for a view
    /// whose edits are not previewed (not interactive).
    preview_pixels: Option<u64>,
    /// The height assets and terrains of the view's scenes.
    grounds: Grounds,
    revision: RevisionId,
    /// The newest revision traced and its complete image presented.
    done: bool,
    /// Whether the WebGPU surface is configured for extended-range HDR (`Rgba16Float`).
    hdr_surface: bool,
    /// Whether at least one frame has successfully presented on this surface.
    presented_once: bool,
    frames_without_texture: u32,
}

#[wasm_bindgen]
impl LiveView {
    /// Starts rendering `scene_json` onto `canvas`, whose drawing buffer
    /// takes the scene's image size (CSS scales it). Throws a `SceneError`
    /// when the scene is invalid (every issue as `path: message`), larger
    /// than [`crate::MAX_LIVE_WIDTH`]×[`crate::MAX_LIVE_HEIGHT`] in either
    /// orientation, or its camera is outside
    /// [`render::CAMERA_DISTANCE_RANGE`], before any adapter is requested,
    /// and an `Error` when there is no WebGPU adapter or the device cannot
    /// be set up.
    pub async fn start(canvas: HtmlCanvasElement, scene_json: String) -> Result<LiveView, JsValue> {
        Self::open(canvas, &scene_json, None, false, &mut Grounds::default()).await
    }

    /// [`LiveView::start`] for a view the reader steers: every
    /// [`LiveView::update`] is previewed at reduced resolution and traced at
    /// full resolution once the edits stop. With `preview_first` the scene
    /// itself is previewed first too: for a canvas whose poster shows
    /// another camera, which the full image would otherwise uncover pixel by
    /// pixel. `preview_pixels` sizes the previews from the start, as
    /// [`LiveView::set_preview_pixels`] does ([`crate::PREVIEW_PIXELS`] when
    /// absent): a page that learned a size keeps it across starts.
    ///
    /// `assets` maps the BLAKE3 hash of every height asset the view's
    /// scenes name to its bytes (a `Map` of strings to `Uint8Array`s, the
    /// files `assets/<hash>.png` beside the scene file): the scenes with a
    /// desert environment, Showcase Demo 6, need them. A missing asset, or
    /// one whose bytes do not hash to its name, is a `SceneError`.
    #[wasm_bindgen(js_name = startInteractive)]
    pub async fn start_interactive(
        canvas: HtmlCanvasElement,
        scene_json: String,
        preview_first: bool,
        preview_pixels: Option<f64>,
        assets: Option<js_sys::Map>,
    ) -> Result<LiveView, JsValue> {
        let pixels = preview_pixels.map_or(PREVIEW_PIXELS, preview_budget);
        let assets = assets.map(asset_bytes).transpose()?.unwrap_or_default();
        // Clone the Arc-backed cache entries rather than taking them so an
        // overlapping start (scrolling away and back while WebGPU compiles
        // shaders) still sees any installed Arizona or Papoose terrain.
        let mut grounds = Grounds::new(assets).with_built(BUILT.with_borrow(Clone::clone));
        let view = Self::open(
            canvas,
            &scene_json,
            Some(pixels),
            preview_first,
            &mut grounds,
        )
        .await;
        match &view {
            Ok(v) => hand_back(v.grounds.built().to_vec()),
            Err(_) => hand_back(grounds.into_built()),
        }
        view
    }

    /// `preview`: the previews' pixel budget, for an interactive view. The
    /// view takes `grounds` over once it exists; a failed start leaves them,
    /// with the scene's terrain built, to the caller.
    async fn open(
        canvas: HtmlCanvasElement,
        scene_json: &str,
        preview: Option<u64>,
        preview_first: bool,
        grounds: &mut Grounds,
    ) -> Result<LiveView, JsValue> {
        let jobs = live_jobs(scene_json, preview, grounds).map_err(|err| scene_error(&err))?;
        // No view stands on any ground yet: the scene's is the first.
        grounds.commit(&jobs);
        let LiveJobs {
            revision,
            full,
            preview: preview_job,
            ..
        } = &jobs;
        let (revision, mut full, mut preview_job) = (*revision, full.clone(), preview_job.clone());
        let (width, height) = (full.camera.width, full.camera.height);
        canvas.set_width(width);
        canvas.set_height(height);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(js)?;
        let capture = begin_device_capture();
        let created = Renderer::create(&instance, Some(&surface)).await;
        let raw_device = end_device_capture(&capture);
        let renderer = created.map_err(js)?;
        prewarm_pipelines_for(&raw_device, &full).await;
        // The program an edit of this view may switch to compiles while the
        // reader looks at the first one.
        if let Some(other) = render::shader::companion_job(&full) {
            wasm_bindgen_futures::spawn_local(async move {
                prewarm_pipelines_for(&raw_device, &other).await;
            });
        }
        // From here on a device exists: a failed setup destroys it.
        let prefer_hdr = full.voyage.is_some();
        let mut setup =
            || -> Result<(wgpu::TextureFormat, Presenter, LiveRender, bool), RenderError> {
                let (format, hdr_surface) =
                    renderer.configure_surface_hdr(&surface, width, height, prefer_hdr)?;
                gate_voyage_hdr(&mut full, hdr_surface);
                if let Some(preview) = &mut preview_job {
                    gate_voyage_hdr(preview, hdr_surface);
                }
                let presenter = Presenter::new(&renderer, format)?;
                let live = LiveRender::new(
                    &renderer,
                    &full,
                    preview_job.as_ref(),
                    preview_first,
                    SessionOptions {
                        read_diagnostics: false,
                        ..Default::default()
                    },
                )?;
                Ok((format, presenter, live, hdr_surface))
            };
        let (surface_format, presenter, live, hdr_surface) = setup().map_err(|err| {
            renderer.destroy_device();
            js(err)
        })?;
        Ok(LiveView {
            renderer,
            surface,
            surface_format,
            presenter,
            live,
            debug: None,
            recording: None,
            asked: VecDeque::new(),
            preview_pixels: preview,
            grounds: std::mem::take(grounds),
            revision,
            done: false,
            hdr_surface,
            presented_once: false,
            frames_without_texture: 0,
        })
    }

    /// Renders a new revision of the scene (a moved camera, a toggled
    /// metric) on the same device, pipelines and surface. An interactive
    /// view previews it on the next frame on a free preview session (when
    /// both are tracing, it waits, counted in [`LiveView::stalls`], and a
    /// newer edit replaces it), and cancels the full image's rays in flight
    /// when the edits stop and it retraces the full image; a view without a
    /// preview retraces at once, cancelling them. Returns its revision id.
    /// Throws a `SceneError` for a scene the canvas cannot render (as
    /// [`LiveView::start`] does), or one of another image size, and the
    /// revision shown stays.
    pub fn update(&mut self, scene_json: String) -> Result<String, JsValue> {
        // Pick up any terrain built off the main thread since this view opened,
        // keeping the Arc handle in BUILT so overlapping starts still see it.
        self.grounds.merge_built(BUILT.with_borrow(Clone::clone));
        let jobs = live_jobs(&scene_json, self.preview_pixels, &self.grounds)
            .map_err(|err| scene_error(&err))?;
        let LiveJobs {
            revision,
            full,
            preview,
            ..
        } = &jobs;
        let size = self.live.size();
        if (full.camera.width, full.camera.height) != size {
            return Err(scene_error(&format!(
                "camera: a revision of a live {}×{} view must keep its size, got {}×{}",
                size.0, size.1, full.camera.width, full.camera.height
            )));
        }
        let mut full = full.clone();
        let mut preview = preview.clone();
        gate_voyage_hdr(&mut full, self.hdr_surface);
        if let Some(p) = &mut preview {
            gate_voyage_hdr(p, self.hdr_surface);
        }
        self.live
            .edit(&full, preview.as_ref())
            .map_err(|err| JsValue::from(js(err)))?;
        self.revision = *revision;
        // The walker stands on the ground the canvas now renders.
        self.grounds.commit(&jobs);
        // The page's cache follows, or the next update's merge would push
        // this ground out for older ones and every edit would rebuild it.
        hand_back(self.grounds.built().to_vec());
        self.done = false;
        Ok(revision.to_string())
    }

    /// How many pixels the previews of the edits from now on hold at most
    /// (rounded, at least 1; [`crate::PREVIEW_PIXELS`] until set, and for
    /// NaN): the page raises it while the previews arrive at its target rate
    /// and lowers it when they stall. A budget the image fits in, Infinity
    /// included, previews at full size. A view started without previews
    /// keeps none.
    #[wasm_bindgen(js_name = setPreviewPixels)]
    pub fn set_preview_pixels(&mut self, pixels: f64) {
        if let Some(budget) = &mut self.preview_pixels {
            *budget = preview_budget(pixels);
        }
    }

    /// Colours the picture by its rays: `layer` is `steps`, `evaluations` or
    /// `ending` ([`render::DebugLayer`]), covering the picture by `opacity`
    /// (0 to 1; NaN is 0), or `picture` for none. The rays' numbers are kept
    /// only while a layer is shown, so showing the first one renders the
    /// newest revision again, previewed as an edit is: true then. Any other
    /// change shows with the next [`LiveView::frame`], and until then the
    /// view is not done. Throws for a layer it does not know.
    #[wasm_bindgen(js_name = setDebugLayer)]
    pub fn set_debug_layer(&mut self, layer: &str, opacity: f64) -> Result<bool, JsError> {
        let opacity = if opacity.is_nan() { 0.0 } else { opacity };
        let debug = match layer {
            "picture" => None,
            name => Some(DebugView {
                layer: DebugLayer::from_name(name)
                    .ok_or_else(|| JsError::new(&format!("no debug layer is named {name:?}")))?,
                opacity: opacity.clamp(0.0, 1.0) as f32,
            }),
        };
        if debug == self.debug {
            return Ok(false);
        }
        let again = self.live.keep_diagnostics(debug.is_some()).map_err(js)?;
        self.debug = debug;
        self.done = false;
        Ok(again)
    }

    /// Records the ray of the pixel at (`u`, `v`) of the picture on the
    /// canvas ([`LiveRender::job_shown`]), from (0, 0) at its top left to
    /// (1, 1) at its bottom right, step by step ([`render::PathRecorder`]);
    /// [`LiveView::take_ray`] gives it a few frames later, after those asked
    /// for before. The ray is the full image's own, and the picture goes on
    /// meanwhile.
    #[wasm_bindgen(js_name = recordRay)]
    pub fn record_ray(&mut self, u: f64, v: f64) {
        let (width, height) = self.live.size();
        let pixel = |share: f64, side: u32| ((share * f64::from(side)) as u32).min(side - 1);
        let at = (pixel(u, width), pixel(v, height));
        self.asked.push_back((self.live.job_shown().clone(), at));
    }

    /// The oldest ray asked for with [`LiveView::record_ray`], once it is
    /// recorded, as JSON ([`crate::ray_line_json`]); until then nothing, and
    /// the recording goes on: call it once a frame. Throws for a ray that
    /// cannot be recorded; the next call goes on with the next.
    #[wasm_bindgen(js_name = takeRay)]
    pub fn take_ray(&mut self) -> Result<Option<String>, JsError> {
        if self.recording.is_none() {
            let Some((job, at)) = self.asked.pop_front() else {
                return Ok(None);
            };
            self.recording = Some(PathRecorder::new(&self.renderer, &job, at).map_err(js)?);
        }
        let Some(recorder) = &mut self.recording else {
            return Ok(None);
        };
        let path = recorder.step();
        if !matches!(path, Ok(None)) {
            self.recording = None;
        }
        Ok(path.map_err(js)?.map(|path| crate::ray_line_json(&path)))
    }

    /// Forgets the rays asked for and not taken yet.
    #[wasm_bindgen(js_name = cancelRays)]
    pub fn cancel_rays(&mut self) {
        self.asked.clear();
        self.recording = None;
    }

    /// Advances the render by up to [`STEPS_PER_FRAME`] steps and draws the
    /// picture as traced so far. Returns the share of the newest revision
    /// traced at full resolution (1 once traced). The view is done only
    /// after a frame has presented the whole image. Throws when the device
    /// is lost or reported an error, or the canvas gave no texture for
    /// [`MAX_FRAMES_WITHOUT_TEXTURE`] frames in a row.
    ///
    /// `now` is the frame's time in milliseconds (`performance.now()`),
    /// which times the rest before the full image; one that is not a finite
    /// number throws.
    pub fn frame(&mut self, now: f64) -> Result<f64, JsError> {
        if !now.is_finite() {
            // A rest timed by NaN would never come: the full image would
            // never be traced.
            return Err(JsError::new(
                "frame(now) needs the frame's time in milliseconds",
            ));
        }
        if !self.live.done() {
            self.live.frame_at(STEPS_PER_FRAME, now).map_err(js)?;
        }
        let presented = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.presenter
                    .present_live_surface(&self.live, self.debug, texture)
                    .map_err(js)?;
                self.presented_once = true;
                true
            }
            // Nothing to draw into this frame; the next one tries again.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => false,
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.reconfigure_surface(self.hdr_surface)?;
                false
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                // Retry HDR once on a transient surface loss after a prior good
                // presentation; otherwise drop to SDR so browsers rejecting
                // ExtendedSrgb recover immediately without looping.
                let prefer_hdr =
                    self.hdr_surface && self.presented_once && self.frames_without_texture == 0;
                self.reconfigure_surface(prefer_hdr)?;
                false
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(JsError::new(
                    "the canvas's surface texture failed validation",
                ));
            }
        };
        self.renderer.check().map_err(js)?;
        if presented {
            self.frames_without_texture = 0;
        } else {
            self.frames_without_texture += 1;
            if self.frames_without_texture >= MAX_FRAMES_WITHOUT_TEXTURE {
                return Err(JsError::new(&format!(
                    "the canvas gave no texture for {MAX_FRAMES_WITHOUT_TEXTURE} frames"
                )));
            }
        }
        self.done |= self.live.done() && presented;
        Ok(self.live.traced_fraction())
    }

    /// Throws when the device has been lost or reported an error since the
    /// last call: for a finished view, which no longer draws frames.
    pub fn check(&self) -> Result<(), JsError> {
        self.renderer.check().map_err(js)
    }

    /// Whether the newest revision has been traced and its complete image
    /// presented.
    #[wasm_bindgen(getter)]
    pub fn done(&self) -> bool {
        self.done
    }

    /// Whether the canvas shows a reduced-resolution preview whose full
    /// image has not started (false once the full image traces over it).
    #[wasm_bindgen(getter)]
    pub fn previewing(&self) -> bool {
        self.live.previewing()
    }

    /// Whether the view is changing: from an edit, or a preview-first
    /// start, until its full image starts, the old picture staying until
    /// the preview is whole ([`LiveRender::changing`]).
    #[wasm_bindgen(getter)]
    pub fn changing(&self) -> bool {
        self.live.changing()
    }

    /// Pictures completed so far: previews put on the canvas and full
    /// images traced (the FPS readout's fps).
    #[wasm_bindgen(getter)]
    pub fn pictures(&self) -> f64 {
        self.live.pictures() as f64
    }

    /// Frames so far in which the newest edit waited because both preview
    /// sessions were still tracing ([`render::LiveRender::stalls`]).
    #[wasm_bindgen(getter)]
    pub fn stalls(&self) -> f64 {
        self.live.stalls() as f64
    }

    /// Revisions taken so far after the first ([`LiveView::update`] calls
    /// that were not refused): the page's preview policy weighs the
    /// previews against the edits there were to show.
    #[wasm_bindgen(getter)]
    pub fn edits(&self) -> f64 {
        self.live.edit_number() as f64
    }

    /// The full image's width and height in pixels.
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.live.size().0
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.live.size().1
    }

    /// The preview's width and height in pixels, the one shown (before
    /// there is one, the next); 0 without a preview tier.
    #[wasm_bindgen(getter = previewWidth)]
    pub fn preview_width(&self) -> u32 {
        self.live.preview_size().map_or(0, |(w, _)| w)
    }

    #[wasm_bindgen(getter = previewHeight)]
    pub fn preview_height(&self) -> u32 {
        self.live.preview_size().map_or(0, |(_, h)| h)
    }

    /// The ground's height z at (x, y) in the newest scene with a desert
    /// environment, as the GPU draws it ([`render::environment::Terrain::height`]):
    /// the walking camera keeps its eye above it. NaN without a desert.
    #[wasm_bindgen(js_name = terrainHeight)]
    pub fn terrain_height(&self, x: f64, y: f64) -> f64 {
        self.grounds.terrain().map_or(f64::NAN, |t| t.height(x, y))
    }

    /// The revision id of the newest revision, as 64 lowercase hex digits.
    #[wasm_bindgen(getter)]
    pub fn revision(&self) -> String {
        self.revision.to_string()
    }

    /// The adapter's name, backend and device type.
    #[wasm_bindgen(getter)]
    pub fn adapter(&self) -> String {
        self.renderer.adapter().to_string()
    }

    /// Destroys the GPU device, as a driver reset would (the device-lost
    /// drill of the component's tests).
    #[wasm_bindgen(js_name = loseDevice)]
    pub fn lose_device(&self) {
        self.renderer.destroy_device();
    }
}

impl LiveView {
    /// Reconfigures the WebGPU surface after `Outdated` or `Lost`, rebuilding
    /// the presenter when the swapchain format changes and re-gating active
    /// HDR voyage jobs onto SDR if extended HDR is no longer active.
    fn reconfigure_surface(&mut self, prefer_hdr: bool) -> Result<(), JsError> {
        let was_hdr = self.hdr_surface;
        let (width, height) = self.live.size();
        let (format, hdr_surface) = self
            .renderer
            .configure_surface_hdr(&self.surface, width, height, prefer_hdr)
            .map_err(js)?;
        self.hdr_surface = hdr_surface;
        if format != self.surface_format {
            self.presenter = Presenter::new(&self.renderer, format).map_err(js)?;
            self.surface_format = format;
        }
        let (full, preview) = self.live.jobs();
        if was_hdr && !hdr_surface && full.voyage.as_ref().is_some_and(|v| v.hdr) {
            let mut full = full.clone();
            let mut preview = preview.cloned();
            gate_voyage_hdr(&mut full, false);
            if let Some(p) = &mut preview {
                gate_voyage_hdr(p, false);
            }
            self.live.edit(&full, preview.as_ref()).map_err(js)?;
            self.done = false;
        }
        Ok(())
    }
}

/// The asset bytes of a `Map` of hashes to `Uint8Array`s.
fn asset_bytes(map: js_sys::Map) -> Result<render::environment::AssetBytes, JsValue> {
    let mut assets = render::environment::AssetBytes::new();
    for entry in map.entries() {
        let pair = js_sys::Array::from(&entry?);
        let name = pair
            .get(0)
            .as_string()
            .ok_or_else(|| scene_error("assets: every key must be an asset's hash"))?;
        let bytes = pair
            .get(1)
            .dyn_into::<js_sys::Uint8Array>()
            .map_err(|_| scene_error(&format!("assets: {name} must be a Uint8Array")))?;
        assets.insert(name, bytes.to_vec());
    }
    Ok(assets)
}

impl Drop for LiveView {
    /// Freeing the view (`free()` from JavaScript) destroys its device and
    /// keeps its terrains for the page's next view.
    fn drop(&mut self) {
        hand_back(std::mem::take(&mut self.grounds).into_built());
        self.renderer.destroy_device();
    }
}

#[cfg(all(target_arch = "wasm32", test))]
mod wasm_tests {
    use super::*;
    use wasm_bindgen_test::wasm_bindgen_test;

    // Value: protects=the WebGPU device-capture and async pipeline prewarm shim restores prototypes cleanly, keeps saved bound requestDevice references working after teardown, rejects overlapping captures without cross-wiring devices, degrades gracefully on frozen prototypes, refuses missing explicit layouts (no 'auto' fallback), and reports validation errors as false instead of throwing; fails_when=teardown nulls a shared original reference, overlapping starts share/swap devices, frozen prototypes throw, missing layouts fall back to 'auto', or validation errors escape prewarm_on_device; why_new=review finding (outside-voice#6, adversarial-native#3, red-team#4, specialist-batched#4); seam=stubbed global GPUAdapter/GPUDevice prototypes in Node wasm-bindgen-test; no_claim=real Chrome Dawn shader cache hit rate
    #[wasm_bindgen_test]
    async fn device_capture_and_prewarm_shim_invariants() {
        let setup = js_sys::Function::new_no_args(
            r#"
            globalThis.__origGPUAdapter = globalThis.GPUAdapter;
            globalThis.__origGPUDevice = globalThis.GPUDevice;
            class FakeGPUDevice {
              constructor() {
                this.layouts = [];
                this.pipelines = [];
                this.failValidation = false;
                this.scopeDepth = 0;
                this.scopePoppedBeforeAwait = false;
              }
              createBindGroupLayout(desc) {
                const obj = { kind: 'bgl', label: desc?.label };
                this.layouts.push(obj);
                return obj;
              }
              createShaderModule({ code }) { return { code }; }
              createPipelineLayout({ bindGroupLayouts }) { return { bindGroupLayouts }; }
              createComputePipelineAsync(desc) {
                this.pipelines.push(desc);
                return Promise.resolve().then(() => {
                  this.scopePoppedBeforeAwait = this.scopeDepth === 0;
                  return { desc };
                });
              }
              pushErrorScope() { this.scopeDepth += 1; }
              popErrorScope() {
                this.scopeDepth -= 1;
                return Promise.resolve(this.failValidation ? { message: 'bad' } : null);
              }
            }
            class FakeGPUAdapter {
              async requestDevice(desc) { return new FakeGPUDevice(); }
            }
            globalThis.GPUDevice = FakeGPUDevice;
            globalThis.GPUAdapter = FakeGPUAdapter;
            return {
              origReq: FakeGPUAdapter.prototype.requestDevice,
              origBgl: FakeGPUDevice.prototype.createBindGroupLayout,
            };
            "#,
        );
        let orig = setup.call0(&JsValue::UNDEFINED).expect("setup");

        // 1. Overlapping capture disarms rec_a and restores prototypes so devices never cross-wire.
        let rec_a = begin_device_capture();
        let rec_b = begin_device_capture();
        assert!(
            end_device_capture(&rec_a).is_null(),
            "disarmed capture must return null"
        );
        assert!(
            end_device_capture(&rec_b).is_null(),
            "overlapping capture must return null"
        );

        // 2. Single capture ignores non-warp-sim requestDevice calls, captures warp-sim, restores prototypes,
        //    detaches references, and keeps saved bound requestDevice working after teardown.
        let rec1 = begin_device_capture();
        let exercise = js_sys::Function::new_no_args(
            r#"
            const adapter = new GPUAdapter();
            const savedBound = GPUAdapter.prototype.requestDevice.bind(adapter);
            return adapter.requestDevice({ label: 'host-app' }).then(() =>
              adapter.requestDevice({ label: 'warp-sim' }).then((dev) => {
                dev.createBindGroupLayout({ label: 'layout-a' });
                return { dev, savedBound };
              })
            );
            "#,
        );
        let res = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::from(
            exercise.call0(&JsValue::UNDEFINED).expect("exercise"),
        ))
        .await
        .expect("requestDevice");

        let captured = end_device_capture(&rec1);
        assert!(!captured.is_null());

        // Prototypes restored, record detached, and saved bound method still works after teardown.
        let verify_restore = js_sys::Function::new_with_args(
            "orig, res, rec1",
            r#"
            if (GPUAdapter.prototype.requestDevice !== orig.origReq) throw new Error('req not restored');
            if (GPUDevice.prototype.createBindGroupLayout !== orig.origBgl) throw new Error('bgl not restored');
            if (rec1.device !== null || rec1.layouts !== null) throw new Error('record not detached');
            return res.savedBound({ label: 'host-after' });
            "#,
        );
        let after = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::from(
            verify_restore
                .call3(&JsValue::UNDEFINED, &orig, &res, &rec1)
                .expect("verify"),
        ))
        .await;
        assert!(
            after.is_ok(),
            "saved bound requestDevice failed after teardown: {after:?}"
        );

        // 3. Explicit layout present -> prewarm returns true and popped error scope before awaiting pipelines.
        let specs_ok = js_sys::Array::new();
        push_module_spec(&specs_ok, "fn main() {}", &["layout-a"], &["main"]);
        let ok = wasm_bindgen_futures::JsFuture::from(prewarm_on_device(&captured, specs_ok))
            .await
            .expect("prewarm ok");
        assert_eq!(ok.as_bool(), Some(true));
        let check_scope = js_sys::Function::new_with_args(
            "res",
            "if (!res.dev.scopePoppedBeforeAwait || res.dev.scopeDepth !== 0) throw new Error('scope held across await');",
        );
        check_scope
            .call1(&JsValue::UNDEFINED, &res)
            .expect("scope popped before await");

        let specs_missing = js_sys::Array::new();
        push_module_spec(
            &specs_missing,
            "fn main() {}",
            &["layout-missing"],
            &["main"],
        );
        let missing =
            wasm_bindgen_futures::JsFuture::from(prewarm_on_device(&captured, specs_missing))
                .await
                .expect("prewarm missing");
        assert_eq!(missing.as_bool(), Some(false));

        // 4. Validation error scope turns prewarm into false cleanly.
        let trigger_val = js_sys::Function::new_with_args("res", "res.dev.failValidation = true;");
        trigger_val.call1(&JsValue::UNDEFINED, &res).expect("flag");
        let specs_val = js_sys::Array::new();
        push_module_spec(&specs_val, "fn main() {}", &["layout-a"], &["main"]);
        let val_res = wasm_bindgen_futures::JsFuture::from(prewarm_on_device(&captured, specs_val))
            .await
            .expect("prewarm validation");
        assert_eq!(val_res.as_bool(), Some(false));

        // 5. Frozen prototype degrades gracefully to no-op token.
        let freeze = js_sys::Function::new_no_args("Object.freeze(GPUAdapter.prototype);");
        freeze.call0(&JsValue::UNDEFINED).expect("freeze");
        let frozen_rec = begin_device_capture();
        assert!(end_device_capture(&frozen_rec).is_null());

        // Restore globals cleanly.
        let cleanup = js_sys::Function::new_no_args(
            r#"
            globalThis.GPUAdapter = globalThis.__origGPUAdapter;
            globalThis.GPUDevice = globalThis.__origGPUDevice;
            delete globalThis.__origGPUAdapter;
            delete globalThis.__origGPUDevice;
            "#,
        );
        cleanup.call0(&JsValue::UNDEFINED).expect("cleanup");
    }
}
