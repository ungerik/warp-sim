//! WASM bindings for warp-sim: the live WebGPU canvas ([`LiveView`], in a
//! browser only), the oracle in web workers (milestone 2) and the scene
//! revision id shared with the editor.
//!
//! The embeddable component and the explainer pages live in `site/` (task
//! T8); `site/scripts/wasm.mjs` builds this crate with wasm-bindgen for them.

mod flow;
mod jobs;
#[cfg(target_arch = "wasm32")]
mod live;

pub use flow::{BUBBLE_FIELDS, STATIC_MARGIN, static_point};
pub use jobs::{
    GROUNDS_KEPT, Grounds, LiveJobs, MAX_LIVE_HEIGHT, MAX_LIVE_WIDTH, PREVIEW_PIXELS, keep_built,
    live_jobs,
};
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

/// Where a camera at (x, y, z) stands once out of a warp bubble's flow
/// faster than [`STATIC_MARGIN`] of light, moving along the unit vector
/// (dx, dy, dz) away from the bubble's centre: (x, y, z) itself when it is
/// out already ([`static_point`]). `bubbles` holds [`BUBBLE_FIELDS`]
/// numbers per bubble, the scene file's fields: centre, radius, wall,
/// speed, direction and clock rate. A function of the numbers alone, not of
/// a live view: a figure that starts again builds its scene, the camera
/// moved out, before its view exists.
#[wasm_bindgen]
pub fn camera_static_point(
    bubbles: &[f64],
    x: f64,
    y: f64,
    z: f64,
    dx: f64,
    dy: f64,
    dz: f64,
) -> Vec<f64> {
    static_point(bubbles, [x, y, z], [dx, dy, dz]).to_vec()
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

/// The open hangar's door plane at the Papoose site, for the walking camera,
/// which stops there (`docs/designs/s4-demo.md`, decision R11): the door
/// row's south end (x, y), its direction (x, y) and length, the big bay's
/// span along it from the row's north end, and how far the face rises into
/// the hill above the door and its header (beyond it the walker is on the
/// hill above the hangar), in metres
/// ([`render::environment::DoorRow::papoose`]).
#[wasm_bindgen]
pub fn hangar_opening() -> Vec<f64> {
    use render::environment::doors::{BIG_BAY, DoorRow, PIER};
    let row = DoorRow::papoose();
    vec![
        row.start[0],
        row.start[1],
        row.along[0],
        row.along[1],
        row.length,
        PIER,
        PIER + BIG_BAY,
        (row.height + row.header) / row.angle_deg.to_radians().tan(),
    ]
}
