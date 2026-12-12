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
use std::collections::HashSet;

use diff::columns::DesertInputs;
use render::{LiveRender, Presenter, RenderError, Renderer, SessionOptions};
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
// it back. Views can start at overlapping times (two figures scrolled into
// view together), so no capture shares state with another: each
// requestDevice call takes the oldest record still waiting for a device,
// and a bind group layout goes to the record of the device it was made on.
// Two overlapping views may each get the other's device; both are kept
// alive by their views and each record's layouts match its device, so a
// prewarm is still valid and fills the same browser shader cache.
let origRequestDevice = null;
let origCreateBgl = null;
const active = new Set();
const awaitingDevice = [];
const byDevice = new Map();

export function begin_device_capture() {
  if (typeof GPUAdapter === 'undefined' || !GPUAdapter.prototype) return null;
  if (active.size === 0) {
    origRequestDevice = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = function (...args) {
      const p = origRequestDevice.apply(this, args);
      const record = awaitingDevice.shift();
      if (!record) return p;
      return p.then((dev) => {
        if (active.has(record)) {
          record.device = dev;
          byDevice.set(dev, record);
        }
        return dev;
      });
    };
    if (typeof GPUDevice !== 'undefined' && GPUDevice.prototype) {
      origCreateBgl = GPUDevice.prototype.createBindGroupLayout;
      GPUDevice.prototype.createBindGroupLayout = function (desc) {
        const bgl = origCreateBgl.call(this, desc);
        const record = byDevice.get(this);
        if (record && desc && desc.label) {
          record.layouts.set(desc.label, bgl);
        }
        return bgl;
      };
    }
  }
  const record = { device: null, layouts: new Map() };
  active.add(record);
  awaitingDevice.push(record);
  return record;
}

export function end_device_capture(record) {
  if (!record || !active.has(record)) return null;
  active.delete(record);
  const waiting = awaitingDevice.indexOf(record);
  if (waiting >= 0) awaitingDevice.splice(waiting, 1);
  if (record.device) byDevice.delete(record.device);
  if (active.size === 0) {
    if (origRequestDevice) {
      GPUAdapter.prototype.requestDevice = origRequestDevice;
      origRequestDevice = null;
    }
    if (origCreateBgl && typeof GPUDevice !== 'undefined' && GPUDevice.prototype) {
      GPUDevice.prototype.createBindGroupLayout = origCreateBgl;
      origCreateBgl = null;
    }
  }
  return record.device ? { device: record.device, layouts: record.layouts } : null;
}

export async function prewarm_on_device(captured, specs) {
  if (!captured || !captured.device || typeof captured.device.createComputePipelineAsync !== 'function') {
    return false;
  }
  const { device, layouts } = captured;
  const tasks = [];
  for (const [code, layoutLabels, entries] of specs) {
    const module = device.createShaderModule({ code });
    const useExplicit =
      layoutLabels.length > 0 && layoutLabels.every((label) => layouts.has(label));
    const layout = useExplicit
      ? device.createPipelineLayout({
          bindGroupLayouts: layoutLabels.map((label) => layouts.get(label)),
        })
      : 'auto';
    for (const entryPoint of entries) {
      tasks.push(
        device.createComputePipelineAsync({
          layout,
          compute: { module, entryPoint },
        }),
      );
    }
  }
  await Promise.all(tasks);
  return true;
}
"#)]
extern "C" {
    fn begin_device_capture() -> JsValue;
    fn end_device_capture(record: &JsValue) -> JsValue;
    fn prewarm_on_device(captured: &JsValue, specs: js_sys::Array) -> js_sys::Promise;
}

thread_local! {
    /// The terrains the page's views built, kept when a view is freed or a
    /// start fails ([`keep_built`]): a figure that starts again (scrolled
    /// back into view, or a Retry) takes them over instead of decoding its
    /// height assets again ([`Grounds::with_built`]).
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

/// A scene rendering onto a canvas.
#[wasm_bindgen]
pub struct LiveView {
    renderer: Renderer,
    surface: wgpu::Surface<'static>,
    presenter: Presenter,
    live: LiveRender,
    /// The most pixels the next edit's preview holds; none for a view
    /// whose edits are not previewed (not interactive).
    preview_pixels: Option<u64>,
    /// The height assets and terrains of the view's scenes.
    grounds: Grounds,
    revision: RevisionId,
    /// The newest revision traced and its complete image presented.
    done: bool,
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
        let mut grounds = Grounds::new(assets).with_built(BUILT.take());
        let view = Self::open(
            canvas,
            &scene_json,
            Some(pixels),
            preview_first,
            &mut grounds,
        )
        .await;
        if view.is_err() {
            // The terrains it took over, and any it built, wait for the next start.
            hand_back(grounds.into_built());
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
        let (revision, full, preview_job) = (*revision, full.clone(), preview_job.clone());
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
        // From here on a device exists: a failed setup destroys it.
        let setup = || -> Result<(Presenter, LiveRender), RenderError> {
            let format = renderer.configure_surface(&surface, width, height)?;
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
            Ok((presenter, live))
        };
        let (presenter, live) = setup().map_err(|err| {
            renderer.destroy_device();
            js(err)
        })?;
        Ok(LiveView {
            renderer,
            surface,
            presenter,
            live,
            preview_pixels: preview,
            grounds: std::mem::take(grounds),
            revision,
            done: false,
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
        self.live
            .edit(full, preview.as_ref())
            .map_err(|err| JsValue::from(js(err)))?;
        self.revision = *revision;
        // The walker stands on the ground the canvas now renders.
        self.grounds.commit(&jobs);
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
                    .present_live_surface(&self.live, texture)
                    .map_err(js)?;
                true
            }
            // Nothing to draw into this frame; the next one tries again.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => false,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                let (width, height) = self.live.size();
                self.renderer
                    .configure_surface(&self.surface, width, height)
                    .map_err(js)?;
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
        let a = self.renderer.adapter();
        format!("{} ({}, {})", a.name, a.backend, a.device_type)
    }

    /// Destroys the GPU device, as a driver reset would (the device-lost
    /// drill of the component's tests).
    #[wasm_bindgen(js_name = loseDevice)]
    pub fn lose_device(&self) {
        self.renderer.destroy_device();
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
