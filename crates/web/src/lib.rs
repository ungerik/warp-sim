//! WASM bindings for warp-sim: the real-time WebGPU path, the oracle in web
//! workers (milestone 2) and the scene revision id shared with the editor.
//!
//! The embeddable component and the explainer pages live in `site/` (task T8).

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
