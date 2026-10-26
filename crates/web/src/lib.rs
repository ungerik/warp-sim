//! WASM bindings for warp-sim: the live WebGPU canvas ([`LiveView`], in a
//! browser only), the oracle in web workers (milestone 2) and the scene
//! revision id shared with the editor.
//!
//! The embeddable component and the explainer pages live in `site/` (task
//! T8); `site/scripts/wasm.mjs` builds this crate with wasm-bindgen for them.

mod jobs;
#[cfg(target_arch = "wasm32")]
mod live;

pub use jobs::{LiveJobs, MAX_LIVE_HEIGHT, MAX_LIVE_WIDTH, PREVIEW_PIXELS, live_jobs};
#[cfg(target_arch = "wasm32")]
pub use live::{LiveView, STEPS_PER_FRAME};
use wasm_bindgen::prelude::*;

/// The revision id of a scene file, as 64 lowercase hex digits.
///
/// Calls `scene::revision_id`, the one id function the CLI also uses, so the
/// editor never computes an id itself (decision D12). A rejected scene
/// throws an `Error` whose message lists every issue as `path: message`, one
/// per line.
#[wasm_bindgen]
pub fn scene_revision_id(json: &str) -> Result<String, JsError> {
    scene::revision_id(json)
        .map(|id| id.to_string())
        .map_err(|err| JsError::new(&err.to_string()))
}

/// The previews' pixel budget of an interactive view until the page sets
/// one ([`PREVIEW_PIXELS`]): the site's preview policy starts there.
#[wasm_bindgen]
pub fn default_preview_pixels() -> f64 {
    PREVIEW_PIXELS as f64
}

/// The camera distances from a black hole, in units of its mass, that the
/// live canvas renders: `[nearest, farthest]`
/// ([`render::CAMERA_DISTANCE_RANGE`]). The site's camera controls stop
/// there.
#[wasm_bindgen]
pub fn camera_distance_range() -> Vec<f64> {
    let (near, far) = render::CAMERA_DISTANCE_RANGE;
    vec![near, far]
}
