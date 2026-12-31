//! WASM bindings for warp-sim: the live WebGPU canvas ([`LiveView`], in a
//! browser only), the oracle and procedural Arizona terrain builder in web
//! workers (milestone 2, Showcase Demo 6), what the page "How it works" draws
//! ([`ray_steps`], `space_tree`, `ground_cut`) and the scene revision id
//! shared with the editor.
//!
//! The embeddable component and the explainer pages live in `site/` (task
//! T8); `site/scripts/wasm.mjs` builds this crate with wasm-bindgen for them.

mod flow;
mod ground_cut;
mod jobs;
#[cfg(target_arch = "wasm32")]
mod live;
pub mod ray_steps;
mod sky;
mod space_tree;
pub mod worker_api;

pub use flow::{BUBBLE_FIELDS, STATIC_MARGIN, static_point};
pub use jobs::{
    GROUNDS_KEPT, Grounds, LiveJobs, MAX_LIVE_HEIGHT, MAX_LIVE_WIDTH, PREVIEW_PIXELS, keep_built,
    live_jobs,
};
#[cfg(target_arch = "wasm32")]
pub use live::{LiveView, STEPS_PER_FRAME, install_arizona_terrain};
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

/// A recorded ray as JSON: `points` along it ([x, y, z] in scene units, from
/// the camera to where it ended), `steps`, the points by index at which its
/// integration steps start and end, `taken`, how many steps it took in all
/// (more than are drawn where it went through a wormhole), `ending`, its
/// termination class's code, and `focus`, the point by index to look at it
/// from all sides, or null ([`render::PathLine`]).
pub fn ray_line_json(path: &render::RayPath) -> String {
    let line = path.line();
    serde_json::json!({
        "points": line.points,
        "steps": line.steps,
        "taken": path.last.steps,
        "ending": path.ending().code(),
        "focus": line.focus,
    })
    .to_string()
}

/// The live canvas's debug layers ([`render::debug_layer`]) as JSON, for the
/// site's legend: `scales` holds the ends of each layer's logarithmic scale
/// by its name, `ramp` the scale's colours from low to high at even
/// distances, and `endings` each finished ray's class code and colour.
#[wasm_bindgen]
pub fn debug_layers_json() -> String {
    use render::debug_layer::{DebugLayer, RAMP, ending_colour};
    let scales: serde_json::Map<_, _> = DebugLayer::ALL
        .into_iter()
        .filter_map(|layer| {
            let (low, high) = layer.scale()?;
            Some((layer.name().to_owned(), serde_json::json!([low, high])))
        })
        .collect();
    let endings: Vec<_> = geodesic::TerminationClass::ALL
        .into_iter()
        .filter(|class| class.is_terminal())
        .map(|class| serde_json::json!({"code": class.code(), "colour": ending_colour(class)}))
        .collect();
    serde_json::json!({"scales": scales, "ramp": RAMP, "endings": endings}).to_string()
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
/// cells tab, returning JSON.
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

/// A `columns` × `rows` picture of `scene_json` with the steps behind it:
/// every pixel's step counts and the path of every `path_every`-th pixel
/// both ways ([`ray_steps::Tracer::overview`]), as JSON.
#[wasm_bindgen]
pub fn scene_ray_overview_json(
    scene_json: &str,
    columns: u32,
    rows: u32,
    path_every: u32,
) -> Result<String, JsError> {
    let overview = ray_steps::Tracer::new(scene_json, None)
        .and_then(|tracer| tracer.overview(columns, rows, path_every))
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&overview).map_err(|e| JsError::new(&e.to_string()))
}

/// The ray of `scene_json`'s camera through normalised device coordinates
/// (`ndc_x`, `ndc_y`), every trial of it, at `tolerance` or the one the GPU
/// takes for the scene ([`ray_steps::Tracer::ray`]), as JSON.
#[wasm_bindgen]
pub fn scene_ray_steps_json(
    scene_json: &str,
    ndc_x: f64,
    ndc_y: f64,
    tolerance: Option<f64>,
) -> Result<String, JsError> {
    if !(ndc_x.is_finite() && ndc_y.is_finite()) {
        return Err(JsError::new("ndc_x and ndc_y must be finite"));
    }
    let tracer = ray_steps::Tracer::new(scene_json, tolerance).map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&tracer.ray(ndc_x, ndc_y, true)).map_err(|e| JsError::new(&e.to_string()))
}

/// An octree over the curvature around `scene_json`'s black hole or bubble
/// ([`space_tree::SpaceTree`]), as JSON. The renderer uses none.
#[wasm_bindgen]
pub fn scene_space_tree_json(scene_json: &str) -> Result<String, JsError> {
    let tracer = ray_steps::Tracer::new(scene_json, None).map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&space_tree::SpaceTree::new(tracer.provider()))
        .map_err(|e| JsError::new(&e.to_string()))
}

/// The ground along a cut through the Arizona site, with the pyramid the
/// renderer skips empty space by ([`ground_cut::GroundCut`]), as JSON.
#[wasm_bindgen]
pub fn ground_cut_json() -> Result<String, JsError> {
    serde_json::to_string(&ground_cut::GroundCut::arizona())
        .map_err(|e| JsError::new(&e.to_string()))
}

/// The nodes a ray over that cut asks ([`ground_cut::GroundCut::march`]),
/// from (`x`, `z`) metres climbing `slope` metres a metre, as JSON.
#[wasm_bindgen]
pub fn ground_march_json(x: f64, z: f64, slope: f64) -> Result<String, JsError> {
    if !(x.is_finite() && z.is_finite() && slope.is_finite()) {
        return Err(JsError::new("x, z and slope must be finite"));
    }
    serde_json::to_string(&ground_cut::GroundCut::arizona().march(x, z, slope))
        .map_err(|e| JsError::new(&e.to_string()))
}

/// Packed procedural Arizona terrain (heights, maximum pyramids and per-layer
/// steepness) built inside a Web Worker for zero-copy transfer back to the
/// main thread. Each getter hands its buffer over once, as [`OracleTileResult`]'s.
#[wasm_bindgen]
pub struct ArizonaTerrainResult {
    data: Vec<f32>,
    steepness: Vec<f64>,
}

#[wasm_bindgen]
impl ArizonaTerrainResult {
    pub fn data(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.data)
    }

    pub fn steepness(&mut self) -> Vec<f64> {
        std::mem::take(&mut self.steepness)
    }
}

/// Builds the procedural Arizona terrain for `seed` (1.8 M heights, maximum
/// pyramids and steepest slopes) into flat buffers for transfer from a Web Worker.
#[wasm_bindgen]
pub fn build_arizona_terrain(seed: u32) -> ArizonaTerrainResult {
    let (data, steepness) = render::environment::arizona::build_packed(seed);
    ArizonaTerrainResult { data, steepness }
}
