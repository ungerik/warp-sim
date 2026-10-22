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
//!
//! A view owns its GPU device: freeing it (the figure left the viewport,
//! lost the live slot or failed) destroys the device, because wgpu's WebGPU
//! objects release nothing when dropped.

use render::{Presenter, RenderError, Renderer, Session, SessionOptions};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

/// Session steps one animation frame may take.
pub const STEPS_PER_FRAME: u32 = 8;

/// Frames in a row the canvas may give no texture before the view fails,
/// about a second at 60 Hz.
pub const MAX_FRAMES_WITHOUT_TEXTURE: u32 = 60;

/// The largest image the live canvas renders, 4K in either orientation:
/// the scene format allows sides up to 16384, whose image texture alone
/// would take gigabytes of a reader's GPU memory, or exceed the adapter's
/// largest texture.
pub const MAX_LIVE_WIDTH: u32 = 3840;
pub const MAX_LIVE_HEIGHT: u32 = 2160;
pub const MAX_LIVE_PIXELS: u64 = MAX_LIVE_WIDTH as u64 * MAX_LIVE_HEIGHT as u64;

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
    session: Session,
    /// Every ray traced.
    traced: bool,
    /// Every ray traced and the final image presented.
    done: bool,
    frames_without_texture: u32,
}

#[wasm_bindgen]
impl LiveView {
    /// Starts rendering `scene_json` onto `canvas`, whose drawing buffer
    /// takes the scene's image size (CSS scales it). Throws a `SceneError`
    /// when the scene is invalid (every issue as `path: message`) or larger
    /// than [`MAX_LIVE_WIDTH`]×[`MAX_LIVE_HEIGHT`] in either orientation,
    /// before any adapter is requested, and an
    /// `Error` when there is no WebGPU adapter or the device cannot be set
    /// up.
    pub async fn start(canvas: HtmlCanvasElement, scene_json: String) -> Result<LiveView, JsValue> {
        let (scene, revision) =
            scene::parse_with_revision(&scene_json).map_err(|err| scene_error(&err.to_string()))?;
        let inputs = diff::columns::inputs(&scene);
        let settings = diff::tolerance::choose(&diff::columns::geometry(&inputs)).settings();
        let job = diff::columns::gpu_job(&inputs, revision, settings).map_err(|issues| {
            let lines: Vec<String> = issues.iter().map(ToString::to_string).collect();
            scene_error(&lines.join("\n"))
        })?;
        let (width, height) = (job.camera.width, job.camera.height);
        // Either orientation; each side is checked, not just the area.
        if width.max(height) > MAX_LIVE_WIDTH || width.min(height) > MAX_LIVE_HEIGHT {
            return Err(scene_error(&format!(
                "{width}×{height} is larger than the live canvas renders (at most {MAX_LIVE_WIDTH}×{MAX_LIVE_HEIGHT}, either way round)"
            )));
        }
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
        // From here on a device exists: a failed setup destroys it.
        let setup = || -> Result<(Presenter, Session), RenderError> {
            let format = renderer.configure_surface(&surface, width, height)?;
            let presenter = Presenter::new(&renderer, format)?;
            let session = renderer.session(
                &job,
                SessionOptions {
                    read_diagnostics: false,
                    ..Default::default()
                },
            )?;
            Ok((presenter, session))
        };
        let (presenter, session) = setup().map_err(|err| {
            renderer.destroy_device();
            js(err)
        })?;
        Ok(LiveView {
            renderer,
            surface,
            presenter,
            session,
            traced: false,
            done: false,
            frames_without_texture: 0,
        })
    }

    /// Advances the render by up to [`STEPS_PER_FRAME`] steps and draws the
    /// image as traced so far. Returns the share of the image traced (1
    /// once traced). The view is done only after a frame has presented the
    /// whole image. Throws when the device is lost or reported an error,
    /// or the canvas gave no texture for [`MAX_FRAMES_WITHOUT_TEXTURE`]
    /// frames in a row.
    pub fn frame(&mut self) -> Result<f64, JsError> {
        if !self.traced {
            for _ in 0..STEPS_PER_FRAME {
                if self.session.step().map_err(js)?.done {
                    self.traced = true;
                    break;
                }
            }
        }
        let presented = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.presenter
                    .present_surface(&self.session, texture)
                    .map_err(js)?;
                true
            }
            // Nothing to draw into this frame; the next one tries again.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => false,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                let (width, height) = self.session.size();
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
        self.done |= self.traced && presented;
        Ok(self.session.traced_fraction())
    }

    /// Throws when the device has been lost or reported an error since the
    /// last call: for a finished view, which no longer draws frames.
    pub fn check(&self) -> Result<(), JsError> {
        self.renderer.check().map_err(js)
    }

    /// Whether every ray has been traced and the final image presented.
    #[wasm_bindgen(getter)]
    pub fn done(&self) -> bool {
        self.done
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

impl Drop for LiveView {
    /// Freeing the view (`free()` from JavaScript) destroys its device.
    fn drop(&mut self) {
        self.renderer.destroy_device();
    }
}
