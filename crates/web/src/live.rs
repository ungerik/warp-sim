//! The live canvas: a scene rendered by the f32 GPU column onto an HTML
//! canvas, progressively and without ever blocking the page.
//!
//! ```text
//!  scene JSON ──► diff::columns (the CLI's mapping) ──► GpuJob at the
//!                 tolerance the pixel size calls for (diff::tolerance)
//!  canvas ──► wgpu instance (WebGPU) ──► surface ──► Renderer::create
//!
//!  each animation frame: frame()
//!     up to STEPS_PER_FRAME session steps (each submits bounded work:
//!     a batch start, advance rounds, or a batch end; never a wait)
//!     present: the image as traced so far, untraced pixels transparent
//!     check: a lost device or an uncaptured GPU error fails the frame
//! ```
//!
//! The counter readbacks the session needs map between frames, on the
//! browser's event loop, so stepping more often than that only finds the
//! staging ring full: a few steps per frame are enough.

use render::{Presenter, Renderer, Session, SessionOptions};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

/// Session steps one animation frame may take.
pub const STEPS_PER_FRAME: u32 = 8;

fn js(err: impl std::fmt::Display) -> JsError {
    JsError::new(&err.to_string())
}

/// A scene rendering onto a canvas.
#[wasm_bindgen]
pub struct LiveView {
    renderer: Renderer,
    surface: wgpu::Surface<'static>,
    presenter: Presenter,
    session: Session,
    revision: String,
    tolerance: f64,
    done: bool,
}

#[wasm_bindgen]
impl LiveView {
    /// Starts rendering `scene_json` onto `canvas`, whose drawing buffer
    /// takes the scene's image size (CSS scales it). Throws when the scene
    /// is invalid (every issue as `path: message`), when there is no WebGPU
    /// adapter, or when the device cannot be created.
    pub async fn start(canvas: HtmlCanvasElement, scene_json: String) -> Result<LiveView, JsError> {
        let (scene, revision) = scene::parse_with_revision(&scene_json).map_err(js)?;
        let inputs = diff::columns::inputs(&scene);
        let settings = diff::tolerance::choose(&diff::columns::geometry(&inputs)).settings();
        let tolerance = settings.rtol;
        let job = diff::columns::gpu_job(&inputs, revision, settings).map_err(|issues| {
            let lines: Vec<String> = issues.iter().map(ToString::to_string).collect();
            JsError::new(&lines.join("\n"))
        })?;
        let (width, height) = (job.camera.width, job.camera.height);
        canvas.set_width(width);
        canvas.set_height(height);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(js)?;
        let renderer = Renderer::create(&instance, Some(&surface))
            .await
            .map_err(js)?;
        let format = renderer
            .configure_surface(&surface, width, height)
            .map_err(js)?;
        let presenter = Presenter::new(&renderer, format).map_err(js)?;
        let session = renderer
            .session(
                &job,
                SessionOptions {
                    read_diagnostics: false,
                    ..Default::default()
                },
            )
            .map_err(js)?;
        Ok(LiveView {
            renderer,
            surface,
            presenter,
            session,
            revision: revision.to_string(),
            tolerance,
            done: false,
        })
    }

    /// Advances the render by up to [`STEPS_PER_FRAME`] steps and draws the
    /// image as traced so far. Returns the share of the image traced (1
    /// when done). Throws when the device is lost or reported an error.
    pub fn frame(&mut self) -> Result<f64, JsError> {
        if !self.done {
            for _ in 0..STEPS_PER_FRAME {
                if self.session.step().map_err(js)?.done {
                    self.done = true;
                    break;
                }
            }
        }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.presenter
                    .present_surface(&self.session, texture)
                    .map_err(js)?;
            }
            // Nothing to draw into this frame; the next one tries again.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                let (width, height) = self.session.size();
                self.renderer
                    .configure_surface(&self.surface, width, height)
                    .map_err(js)?;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(JsError::new(
                    "the canvas's surface texture failed validation",
                ));
            }
        }
        self.renderer.check().map_err(js)?;
        Ok(self.session.traced_fraction())
    }

    /// Throws when the device has been lost or reported an error since the
    /// last call: for a finished view, which no longer draws frames.
    pub fn check(&self) -> Result<(), JsError> {
        self.renderer.check().map_err(js)
    }

    /// Whether every ray has been traced on the scene.
    #[wasm_bindgen(getter)]
    pub fn done(&self) -> bool {
        self.done
    }

    /// The scene's revision id (64 hex digits).
    #[wasm_bindgen(getter)]
    pub fn revision(&self) -> String {
        self.revision.clone()
    }

    /// The adapter's name, backend and device type.
    #[wasm_bindgen(getter)]
    pub fn adapter(&self) -> String {
        let a = self.renderer.adapter();
        format!("{} ({}, {})", a.name, a.backend, a.device_type)
    }

    /// The GPU step tolerance the pixel size called for.
    #[wasm_bindgen(getter)]
    pub fn tolerance(&self) -> f64 {
        self.tolerance
    }

    /// Destroys the GPU device, as a driver reset would (the device-lost
    /// drill of the component's tests).
    #[wasm_bindgen(js_name = loseDevice)]
    pub fn lose_device(&self) {
        self.renderer.destroy_device();
    }
}
