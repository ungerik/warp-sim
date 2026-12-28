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
mod sky;
pub mod worker_api;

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

/// Output of one WASM oracle tile render, transferable to the main thread from
/// a Web Worker. Each getter hands its part over once (a second call returns
/// it empty): the worker reads each, then frees the result.
#[wasm_bindgen]
pub struct OracleTileResult {
    diagnostics_json: String,
    rgba: Vec<u8>,
    classes: Vec<u8>,
    frequency_ratios: Vec<f32>,
}

#[wasm_bindgen]
impl OracleTileResult {
    pub fn diagnostics_json(&mut self) -> String {
        std::mem::take(&mut self.diagnostics_json)
    }

    pub fn rgba(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.rgba)
    }

    pub fn classes(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.classes)
    }

    pub fn frequency_ratios(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.frequency_ratios)
    }
}

/// Output of one WASM Diff tile render (heatmap RGBA + per-tile metrics JSON).
/// Each getter hands its part over once, as [`OracleTileResult`]'s.
#[wasm_bindgen]
pub struct DiffTileResult {
    diagnostics_json: String,
    heatmap_rgba: Vec<u8>,
}

#[wasm_bindgen]
impl DiffTileResult {
    pub fn diagnostics_json(&mut self) -> String {
        std::mem::take(&mut self.diagnostics_json)
    }

    pub fn heatmap_rgba(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.heatmap_rgba)
    }
}

/// Renders one tile of `scene_json` using the f64 CPU/WASM oracle (called from
/// browser Web Workers for the Oracle tab and frequency-shift overlay).
#[wasm_bindgen]
pub fn oracle_render_tile(
    scene_json: &str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<OracleTileResult, JsError> {
    let payload = worker_api::render_oracle_tile_core(scene_json, x, y, width, height)
        .map_err(|e| JsError::new(&e))?;
    let diagnostics_json =
        serde_json::to_string(&payload.diagnostics).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(OracleTileResult {
        diagnostics_json,
        rgba: payload.rgba,
        classes: payload.classes,
        frequency_ratios: payload.frequency_ratios,
    })
}

/// Renders one Diff heatmap tile comparing the f64 oracle (`scene.oracle.rtol`)
/// against `compare_rtol` (e.g. `1e-5`, f32-equivalent precision) in a worker.
#[wasm_bindgen]
pub fn oracle_render_diff_tile(
    scene_json: &str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    compare_rtol: f64,
) -> Result<DiffTileResult, JsError> {
    let payload = worker_api::render_diff_tile_core(scene_json, x, y, width, height, compare_rtol)
        .map_err(|e| JsError::new(&e))?;
    let diagnostics_json =
        serde_json::to_string(&payload.diagnostics).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(DiffTileResult {
        diagnostics_json,
        heatmap_rgba: payload.heatmap_rgba,
    })
}

/// Computes a 2D pure-GR overlay slice (`kretschmann`, `ricci_scalar`,
/// `weyl_scalar`, `eulerian_energy_density`, `wec_min_margin`,
/// `tidal_max_eigenvalue`, `clock_rate`, `horizon_temperature`, `lapse`,
/// `shift_speed`) and returns JSON.
#[wasm_bindgen]
pub fn scene_curvature_slice_json(
    scene_json: &str,
    field: &str,
    plane: &str,
    offset: f64,
    half_extent: f64,
    size: u32,
) -> Result<String, JsError> {
    let slice =
        worker_api::curvature_slice_core(scene_json, field, plane, offset, half_extent, size)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&slice).map_err(|e| JsError::new(&e.to_string()))
}

/// Evaluates Mode A ("unknown classical source") quantum-plausibility and
/// stress-energy cost diagnostics for `scene_json` and returns JSON.
#[wasm_bindgen]
pub fn scene_cost_diagnostics_json(
    scene_json: &str,
    half_extent: f64,
    grid_n: usize,
) -> Result<String, JsError> {
    let report = worker_api::cost_diagnostics_core(scene_json, half_extent, grid_n)
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&report).map_err(|e| JsError::new(&e.to_string()))
}

/// Evaluates a 2D slice of the coarse bounds grid (`BoundsGrid`) for the Tree
/// cells tab and Explainer page 2, returning JSON.
#[wasm_bindgen]
pub fn scene_bounds_slice_json(
    scene_json: &str,
    plane: &str,
    offset: f64,
    half_extent: f64,
    n_per_axis: usize,
) -> Result<String, JsError> {
    let slice = worker_api::bounds_slice_core(scene_json, plane, offset, half_extent, n_per_axis)
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&slice).map_err(|e| JsError::new(&e.to_string()))
}

/// Traces a null geodesic bundle (with adaptive RK45 step locations) and all
/// timelike test-particle sets in `scene_json`, returning JSON.
#[wasm_bindgen]
pub fn scene_geodesics_json(
    scene_json: &str,
    max_impact: f64,
    ray_count: usize,
    z_plane: f64,
) -> Result<String, JsError> {
    let payload =
        worker_api::geodesics_and_particles_core(scene_json, max_impact, ray_count, z_plane)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&payload).map_err(|e| JsError::new(&e.to_string()))
}
