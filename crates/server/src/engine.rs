//! Persistent warm rendering engine shared by the CLI and the local MCP server.
//!
//! Keeps one [`render::Renderer`] (wgpu device + `OnceLock`-cached WGSL compute
//! pipelines + atmosphere LUTs + baked plant grids) and a bounded LRU terrain
//! cache (holding strong `Arc<Terrain>` handles so `Renderer`'s internal `Weak`
//! GPU texture cache stays resident without unbounded memory growth) alive
//! across calls, eliminating shader compilation and terrain-reload latency.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use diff::acceptance::{self, Column, Comparison};
use diff::columns::{self, JobInputs};
use diff::heatmap;
use oracle::PixelRecord;
use rayon::prelude::*;
use render::environment::{Site, Terrain};
use render::{
    AdapterSummary, Frame, GpuJob, GpuRay, GpuSettings, RenderError, Renderer, SessionOptions, Sky,
    SkyImage,
};
use scene::{RevisionId, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::diagnostics::{
    FrameDiagnostics, SceneHonesty, from_gpu_diagnostics, from_oracle_records, scene_honesty,
};
use crate::error::EngineError;
use crate::image_io::{SheetTile, compose_contact_sheet, encode_png};
use crate::io_util::{
    read_scene_file, read_sky_image, read_terrain_assets, strip_utf8_bom, write_atomic_durable,
};
use crate::patch::{
    CameraOverride, MAX_GPU_COLUMN_PIXELS, PatchList, apply_camera_override, apply_patches,
    strip_warp_entities,
};
use crate::presets::{find_repo_root, load_preset};

/// Maximum number of decoded terrains kept resident in host/GPU memory.
const MAX_CACHED_TERRAINS: usize = 8;

/// Which renderer columns to execute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderMode {
    /// Fast GPU f32 column only (milliseconds once warm; skips CPU oracle).
    #[default]
    GpuOnly,
    /// Double-precision CPU f64 oracle only.
    OracleOnly,
    /// Both GPU column and CPU f64 oracle.
    Both,
}

impl RenderMode {
    pub fn parse(raw: &str) -> Result<Self, EngineError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gpu" | "gpu_only" => Ok(Self::GpuOnly),
            "oracle" | "oracle_only" => Ok(Self::OracleOnly),
            "both" => Ok(Self::Both),
            other => Err(EngineError::Usage(format!(
                "invalid mode {other:?}; expected gpu, oracle, or both"
            ))),
        }
    }
}

/// Which WGSL compute pipeline families can be warmed up eagerly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarmupTarget {
    Stars,
    Desert,
    Voyage,
    /// A voyage's `outside` camera, with the passing ship and track lights.
    VoyageOutside,
    Lattice,
    Wormhole,
    /// A wormhole with a black hole on the far side.
    WormholeToHole,
    /// A wormhole of the `black_bounce` shape.
    BlackBounce,
}

impl WarmupTarget {
    pub fn parse(name: &str) -> Result<Self, EngineError> {
        match name.trim().to_ascii_lowercase().as_str() {
            "stars" | "grid" | "black_hole" => Ok(Self::Stars),
            "desert" | "s4" | "papoose" | "arizona" => Ok(Self::Desert),
            "voyage" => Ok(Self::Voyage),
            "voyage_outside" => Ok(Self::VoyageOutside),
            "lattice" => Ok(Self::Lattice),
            "wormhole" => Ok(Self::Wormhole),
            "wormhole_to_hole" => Ok(Self::WormholeToHole),
            "black_bounce" => Ok(Self::BlackBounce),
            other => Err(EngineError::Usage(format!(
                "unknown warmup target {other:?}; expected stars, desert, voyage, voyage_outside, lattice, wormhole, wormhole_to_hole, or black_bounce"
            ))),
        }
    }
}

/// How a caller supplies a scene to any engine/MCP operation.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneInput {
    /// Bundled preset name (`papoose`, `arizona`, `warp-bubble`, `voyage`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Path to a scene JSON file on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_path: Option<PathBuf>,
    /// Inline scene JSON object or string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_json: Option<Value>,
    /// Optional explicit directory holding `assets/<hash>.png` (or the `assets`
    /// directory itself) for Papoose terrain grids and sky pictures (these
    /// also as `.jpg` or `.jpeg`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets_dir: Option<PathBuf>,
    /// Ordered dotted/bracketed patches applied before validation.
    #[serde(default, skip_serializing_if = "PatchList::is_empty")]
    pub patches: PatchList,
    /// Optional camera / resolution overrides applied before validation.
    #[serde(default, skip_serializing_if = "CameraOverride::is_empty")]
    pub camera: CameraOverride,
}

/// Resolved and validated scene ready for rendering or physics analysis.
pub struct ResolvedScene {
    pub label: String,
    pub source_path: PathBuf,
    pub scene_value: Value,
    pub scene: Scene,
    pub revision: RevisionId,
    pub inputs: JobInputs,
    pub honesty: SceneHonesty,
    pub assets_dir: Option<PathBuf>,
}

/// Configuration for [`Engine`].
#[derive(Clone, Debug, Default)]
pub struct EngineConfig {
    /// Repository root for presets, default terrain assets, and doc resources.
    pub repo_root: Option<PathBuf>,
    /// Allow software GPU adapters (e.g. llvapipe / SwiftShader).
    pub allow_software_gpu: bool,
    /// Disable GPU completely (oracle-only mode).
    pub no_gpu: bool,
}

/// Key for caching loaded `Arc<Terrain>` instances in host memory.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TerrainCacheKey {
    assets_dir: Option<PathBuf>,
    site: String,
    grids: Vec<(String, u64, u32)>,
    elevation_origin_bits: u64,
    seed: u32,
}

/// Bounded LRU cache of decoded `Arc<Terrain>` objects.
#[derive(Default)]
struct TerrainCache {
    entries: VecDeque<(TerrainCacheKey, Arc<Terrain>)>,
}

impl TerrainCache {
    fn get(&mut self, key: &TerrainCacheKey) -> Option<Arc<Terrain>> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        let (k, v) = self.entries.remove(pos)?;
        let cloned = Arc::clone(&v);
        self.entries.push_back((k, v));
        Some(cloned)
    }

    fn insert(&mut self, key: TerrainCacheKey, terrain: Arc<Terrain>) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        while self.entries.len() >= MAX_CACHED_TERRAINS {
            self.entries.pop_front();
        }
        self.entries.push_back((key, terrain));
    }

    fn len(&self) -> usize {
        self.entries.len()
    }
}

enum CachedRenderer {
    Ready(Box<Renderer>),
    NoAdapter,
    Unavailable(String),
}

#[derive(Default)]
struct GpuState {
    renderer: Option<CachedRenderer>,
    warm_pipelines: BTreeSet<WarmupTarget>,
    gpu_renders: u64,
    warm_gpu_renders: u64,
    total_warm_render_ms: f64,
    last_render_ms: Option<f64>,
}

/// Live status of the persistent engine, GPU adapter, and shader caches.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EngineStatus {
    pub gpu_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adapter: Option<AdapterSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_unavailable_reason: Option<String>,
    pub warm_pipelines: Vec<WarmupTarget>,
    pub cached_terrains: usize,
    pub gpu_renders: u64,
    pub warm_gpu_renders: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_warm_render_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_render_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo_root: Option<String>,
}

/// Validation result returned by [`Engine::validate`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    pub issues: Vec<ValidationIssue>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub path: String,
    pub message: String,
}

/// Parameters for [`Engine::render_scene`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RenderRequest {
    #[serde(flatten)]
    pub input: SceneInput,
    #[serde(default)]
    pub mode: RenderMode,
    /// Override anti-aliasing sample count on desert/voyage/telescope GPU scenes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u32>,
    /// Also trace the flat-space baseline (all warp/black-hole entities
    /// stripped) to report `hull_visible_fraction_vs_flat`.
    #[serde(default)]
    pub compare_flat: bool,
    /// Collect 257-ray probe records for caller output.
    #[serde(default)]
    pub include_probes: bool,
    /// Oracle tile edge in pixels (defaults to 32).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_size: Option<u32>,
    /// Oracle worker thread count (defaults to rayon's global pool).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<u32>,
    /// Optional `warp-sim:beside` PNG chunk value (name of oracle PNG).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside_name: Option<String>,
}

/// Output of [`Engine::render_scene`].
pub struct RenderOutput {
    pub label: String,
    pub revision: RevisionId,
    pub width: u32,
    pub height: u32,
    pub mode: RenderMode,
    pub elapsed_ms: f64,
    pub pipeline_was_warm: Option<bool>,
    pub adapter: Option<AdapterSummary>,
    pub honesty: SceneHonesty,
    pub oracle_settings: oracle::Settings,
    pub gpu_settings: Option<GpuSettings>,
    pub gpu_rgba: Option<Vec<u8>>,
    pub gpu_png: Option<Vec<u8>>,
    pub gpu_diagnostics: Option<FrameDiagnostics>,
    pub gpu_probes: Option<Vec<(u32, u32, PixelRecord)>>,
    pub oracle_rgba: Option<Vec<u8>>,
    pub oracle_png: Option<Vec<u8>>,
    pub oracle_diagnostics: Option<FrameDiagnostics>,
    pub oracle_probes: Option<Vec<(u32, u32, PixelRecord)>>,
    pub gpu_no_adapter: bool,
    pub gpu_warning: Option<String>,
}

/// One variant inside a [`BatchRequest`]. Unknown keys are refused, so a
/// misspelled `patches` or `camera` cannot render the unpatched base scene
/// under the variant's label.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchVariant {
    pub label: String,
    #[serde(default, skip_serializing_if = "PatchList::is_empty")]
    pub patches: PatchList,
    #[serde(default, skip_serializing_if = "CameraOverride::is_empty")]
    pub camera: CameraOverride,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<PathBuf>,
}

/// Multi-view / parameter-sweep batch specification.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchRequest {
    #[serde(flatten)]
    pub base: SceneInput,
    #[serde(default)]
    pub mode: RenderMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u32>,
    #[serde(default)]
    pub compare_flat: bool,
    #[serde(default)]
    pub contact_sheet: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_sheet_columns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_sheet_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<PathBuf>,
    pub variants: Vec<BatchVariant>,
}

/// Summary of one rendered batch variant.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BatchVariantReport {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline_was_warm: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<FrameDiagnostics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oracle_diagnostics: Option<FrameDiagnostics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub honesty: Option<SceneHonesty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Output of [`Engine::render_batch`].
pub struct BatchOutput {
    pub total_elapsed_ms: f64,
    pub adapter: Option<AdapterSummary>,
    pub failed_count: usize,
    pub variants: Vec<BatchVariantReport>,
    pub variant_pngs: Vec<(String, Vec<u8>)>,
    pub contact_sheet_png: Option<(u32, u32, Vec<u8>)>,
}

/// Output of [`Engine::diff_oracle`].
pub struct DiffOutput {
    pub revision: RevisionId,
    pub width: u32,
    pub height: u32,
    pub accepted: bool,
    pub comparison: Comparison,
    pub gpu_elapsed_ms: f64,
    pub oracle_elapsed_ms: f64,
    pub adapter: AdapterSummary,
    pub heatmap_png: Vec<u8>,
    pub note: Option<String>,
}

/// Shared warm rendering engine.
pub struct Engine {
    config: EngineConfig,
    repo_root: Option<PathBuf>,
    gpu: Mutex<GpuState>,
    /// Held for a whole GPU render, so renders run one at a time (each can
    /// hold gigabytes of GPU memory and ray read-back) while `gpu` stays
    /// free for `status()`.
    render_lock: Mutex<()>,
    terrains: Mutex<TerrainCache>,
    /// The newest sky picture, decoded.
    sky_picture: Mutex<Option<SkyImage>>,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Self {
        let repo_root = find_repo_root(config.repo_root.as_deref());
        Self {
            config,
            repo_root,
            gpu: Mutex::new(GpuState::default()),
            render_lock: Mutex::new(()),
            terrains: Mutex::new(TerrainCache::default()),
            sky_picture: Mutex::new(None),
        }
    }

    pub fn repo_root(&self) -> Option<&Path> {
        self.repo_root.as_deref()
    }

    /// Returns live engine/GPU/cache status.
    pub fn status(&self, probe_gpu: bool) -> EngineStatus {
        let mut guard = self.gpu.lock().unwrap_or_else(|e| e.into_inner());
        if probe_gpu && guard.renderer.is_none() {
            guard.renderer = Some(self.open_renderer());
        }
        let (gpu_available, adapter, gpu_unavailable_reason) = match &guard.renderer {
            Some(CachedRenderer::Ready(r)) => (true, Some(r.adapter().clone()), None),
            Some(CachedRenderer::NoAdapter) => (false, None, Some("no GPU adapter".to_owned())),
            Some(CachedRenderer::Unavailable(reason)) => (false, None, Some(reason.clone())),
            None if self.config.no_gpu => (false, None, Some("GPU disabled (--no-gpu)".to_owned())),
            None => (false, None, Some("not yet initialized (lazy)".to_owned())),
        };
        let avg_warm_render_ms = (guard.warm_gpu_renders > 0)
            .then(|| guard.total_warm_render_ms / guard.warm_gpu_renders as f64);
        let cached_terrains = self
            .terrains
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len();
        EngineStatus {
            gpu_available,
            adapter,
            gpu_unavailable_reason,
            warm_pipelines: guard.warm_pipelines.iter().copied().collect(),
            cached_terrains,
            gpu_renders: guard.gpu_renders,
            warm_gpu_renders: guard.warm_gpu_renders,
            avg_warm_render_ms,
            last_render_ms: guard.last_render_ms,
            repo_root: self
                .repo_root
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
        }
    }

    /// Pre-compiles one or more WGSL shader pipeline families using tiny 8×8
    /// dummy frames so subsequent tool runs incur zero shader compile delay.
    pub fn warmup(
        &self,
        targets: &[WarmupTarget],
    ) -> Result<Vec<(WarmupTarget, f64)>, EngineError> {
        let mut results = Vec::with_capacity(targets.len());
        for &target in targets {
            let t0 = Instant::now();
            let scene_json = warmup_scene_json(target);
            let req = RenderRequest {
                input: SceneInput {
                    scene_json: Some(scene_json),
                    ..Default::default()
                },
                mode: RenderMode::GpuOnly,
                samples: Some(1),
                ..Default::default()
            };
            let _ = self.render_scene(&req)?;
            results.push((target, t0.elapsed().as_secs_f64() * 1000.0));
        }
        Ok(results)
    }

    /// Resolves a [`SceneInput`], applies patches/overrides, validates strictly
    /// (preserving duplicate-key checks when unpatched), loads/caches terrain
    /// assets, and checks oracle job construction.
    pub fn resolve_scene(&self, input: &SceneInput) -> Result<ResolvedScene, EngineError> {
        let (label, source_path, raw_text, default_assets_dir) = self.load_raw_scene(input)?;

        let has_mutations = !input.patches.is_empty() || !input.camera.is_empty();
        let (final_text, scene_value) = if has_mutations {
            let mut value: Value = serde_json::from_str(&raw_text)
                .map_err(|e| EngineError::invalid_scene_root(&source_path, e.to_string()))?;
            apply_patches(&mut value, &input.patches)?;
            apply_camera_override(&mut value, &input.camera)?;
            let serialized = serde_json::to_string(&value)
                .map_err(|e| EngineError::Runtime(format!("serializing patched scene: {e}")))?;
            (serialized, value)
        } else {
            // Unpatched scenes go straight to `scene::parse_with_revision` first
            // so `StrictValue` catches duplicate keys and reports exact paths.
            let val_preview = serde_json::from_str::<Value>(&raw_text).unwrap_or(Value::Null);
            (raw_text, val_preview)
        };

        let (scene, revision) =
            scene::parse_with_revision(&final_text).map_err(|err| EngineError::InvalidScene {
                file: source_path.clone(),
                issues: err.issues().to_vec(),
            })?;
        let mut inputs = columns::inputs(&scene);

        let assets_dir = self.resolve_assets_dir(input, default_assets_dir.as_deref(), &inputs);
        if inputs.desert.is_some() {
            self.attach_cached_terrain(&mut inputs, assets_dir.as_deref(), &source_path)?;
        }
        self.attach_cached_sky_picture(&mut inputs, assets_dir.as_deref(), &source_path)?;
        columns::oracle_job(&inputs, revision).map_err(|issues| EngineError::InvalidScene {
            file: source_path.clone(),
            issues,
        })?;

        let honesty = scene_honesty(&scene);
        Ok(ResolvedScene {
            label,
            source_path,
            scene_value,
            scene,
            revision,
            inputs,
            honesty,
            assets_dir,
        })
    }

    /// Validates a [`SceneInput`] without rendering.
    ///
    /// Returns `Ok(ValidationReport)` for both valid and invalid scenes;
    /// returns `Err(EngineError)` for I/O or usage errors (e.g. unreadable
    /// file, bad `--set` syntax) so the CLI preserves exit 1 / exit 64.
    pub fn validate(&self, input: &SceneInput) -> Result<ValidationReport, EngineError> {
        match self.resolve_scene(input) {
            Ok(resolved) => Ok(ValidationReport {
                valid: true,
                revision: Some(resolved.revision.to_string()),
                metric_kind: Some(crate::analysis::metric_kind_label(&resolved.scene)),
                width: Some(resolved.scene.camera.width),
                height: Some(resolved.scene.camera.height),
                issues: Vec::new(),
            }),
            Err(EngineError::InvalidScene { issues, .. }) => Ok(ValidationReport {
                valid: false,
                revision: None,
                metric_kind: None,
                width: None,
                height: None,
                issues: issues
                    .into_iter()
                    .map(|i| ValidationIssue {
                        path: i.path,
                        message: i.message,
                    })
                    .collect(),
            }),
            Err(other) => Err(other),
        }
    }

    /// Renders a scene using the warm GPU, the CPU f64 oracle, or both.
    pub fn render_scene(&self, req: &RenderRequest) -> Result<RenderOutput, EngineError> {
        let t_start = Instant::now();
        let resolved = self.resolve_scene(&req.input)?;
        let width = resolved.inputs.camera.width;
        let height = resolved.inputs.camera.height;
        let fov = resolved.inputs.camera.vertical_fov_deg;
        let revision = resolved.revision;
        let rev_hex = revision.to_string();

        let mut gpu_rgba = None;
        let mut gpu_png = None;
        let mut gpu_diagnostics = None;
        let mut gpu_probes = None;
        let mut gpu_settings = None;
        let mut adapter = None;
        let mut pipeline_was_warm = None;
        let mut gpu_no_adapter = false;
        let mut gpu_warning = None;

        if matches!(req.mode, RenderMode::GpuOnly | RenderMode::Both) {
            let settings = diff::tolerance::choose(&columns::geometry(&resolved.inputs)).settings();
            let job = build_gpu_job(&resolved, settings.clone(), req.samples)?;
            // Always collect the 257 probe rays (fast) so `null_drift` stats are
            // available even when the caller did not request a probe dump file.
            let probe_coords = oracle::probe_pixels(width, height);
            match self.run_gpu(&job, probe_coords.clone(), false) {
                Ok((frame, _, used_adapter, was_warm)) => {
                    let mut diag =
                        from_gpu_diagnostics(width, height, fov, &frame.diagnostics, &frame.probes);
                    if req.compare_flat
                        && resolved.scene.hull().is_some()
                        && let Ok(flat_hull_px) =
                            self.measure_flat_hull_pixels(&resolved, req.samples)
                        && flat_hull_px > 0
                    {
                        diag.hull_visible_fraction_vs_flat =
                            Some(diag.classes.hull as f64 / flat_hull_px as f64);
                    }
                    let adapter_label = format_adapter(&used_adapter);
                    let mut chunks: Vec<(&str, &str)> = vec![
                        ("warp-sim:revision", &rev_hex),
                        ("warp-sim:scene", &resolved.label),
                        ("warp-sim:column", "gpu"),
                        ("warp-sim:adapter", &adapter_label),
                    ];
                    if let Some(beside) = req.beside_name.as_deref() {
                        chunks.push(("warp-sim:beside", beside));
                    }
                    let png = encode_png(&frame.rgba, width, height, &chunks)?;
                    if req.include_probes {
                        let mut recs = Vec::with_capacity(probe_coords.len());
                        for ((px, py), ray) in probe_coords.into_iter().zip(&frame.probes) {
                            let rec = columns::gpu_record(ray, &resolved.inputs)
                                .map_err(EngineError::Runtime)?;
                            recs.push((px, py, rec));
                        }
                        gpu_probes = Some(recs);
                    }
                    gpu_rgba = Some(frame.rgba);
                    gpu_png = Some(png);
                    gpu_diagnostics = Some(diag);
                    gpu_settings = Some(settings);
                    adapter = Some(used_adapter);
                    pipeline_was_warm = Some(was_warm);
                }
                Err(err) => {
                    if req.mode == RenderMode::GpuOnly {
                        return Err(err);
                    }
                    if matches!(err, EngineError::NoGpuAdapter) {
                        gpu_no_adapter = true;
                    } else {
                        gpu_warning = Some(err.to_string());
                    }
                }
            }
        }

        let mut oracle_rgba = None;
        let mut oracle_png = None;
        let mut oracle_diagnostics = None;
        let mut oracle_probes = None;

        if matches!(req.mode, RenderMode::OracleOnly | RenderMode::Both) {
            let tile_size = req.tile_size.unwrap_or(32).max(8);
            let (rgba, records) = render_oracle_full(&resolved, tile_size, req.threads)?;
            let diag = from_oracle_records(width, height, fov, &records);
            let png = encode_png(
                &rgba,
                width,
                height,
                &[
                    ("warp-sim:revision", &rev_hex),
                    ("warp-sim:scene", &resolved.label),
                ],
            )?;
            if req.include_probes {
                let probe_coords = oracle::probe_pixels(width, height);
                let mut recs = Vec::with_capacity(probe_coords.len());
                for (px, py) in probe_coords {
                    let idx = (py as usize) * (width as usize) + (px as usize);
                    recs.push((px, py, records[idx].clone()));
                }
                oracle_probes = Some(recs);
            }
            oracle_rgba = Some(rgba);
            oracle_png = Some(png);
            oracle_diagnostics = Some(diag);
        }

        Ok(RenderOutput {
            label: resolved.label,
            revision,
            width,
            height,
            mode: req.mode,
            elapsed_ms: t_start.elapsed().as_secs_f64() * 1000.0,
            pipeline_was_warm,
            adapter,
            honesty: resolved.honesty,
            oracle_settings: resolved.inputs.settings.clone(),
            gpu_settings,
            gpu_rgba,
            gpu_png,
            gpu_diagnostics,
            gpu_probes,
            oracle_rgba,
            oracle_png,
            oracle_diagnostics,
            oracle_probes,
            gpu_no_adapter,
            gpu_warning,
        })
    }

    /// Renders a batch of variants sharing one warm GPU and terrain cache.
    pub fn render_batch(&self, req: &BatchRequest) -> Result<BatchOutput, EngineError> {
        if req.variants.is_empty() {
            return Err(EngineError::Usage(
                "batch requires at least one variant".to_owned(),
            ));
        }
        // Every file the batch writes, checked up front: two labels that
        // clean up to one name (`a b`, `a/b`), a label ending in `.gpu` next
        // to its GPU sibling, or the contact sheet naming a variant's PNG
        // would otherwise overwrite an image without an error. Paths are
        // made absolute and case-folded, as the default macOS and Windows
        // file systems ignore case.
        let out_paths: Vec<Option<PathBuf>> = req
            .variants
            .iter()
            .enumerate()
            .map(|(idx, variant)| {
                variant.output.clone().or_else(|| {
                    req.output_dir.as_ref().map(|dir| {
                        dir.join(format!("{}.png", sanitize_filename(&variant.label, idx)))
                    })
                })
            })
            .collect();
        let mut writes: Vec<(String, PathBuf)> = Vec::new();
        for (variant, path) in req.variants.iter().zip(&out_paths) {
            if let Some(path) = path {
                writes.push((format!("variant {:?}", variant.label), path.clone()));
                if req.mode == RenderMode::Both {
                    writes.push((
                        format!("the GPU column of variant {:?}", variant.label),
                        sibling_with_suffix(path, ".gpu.png"),
                    ));
                }
            }
        }
        if let Some(sheet) = &req.contact_sheet_path {
            writes.push(("the contact sheet".to_owned(), sheet.clone()));
        }
        let mut claimed: HashMap<String, &str> = HashMap::new();
        for (who, path) in &writes {
            let key = std::path::absolute(path)
                .unwrap_or_else(|_| path.clone())
                .to_string_lossy()
                .to_lowercase();
            if let Some(earlier) = claimed.insert(key, who) {
                return Err(EngineError::Usage(format!(
                    "{earlier} and {who} would both write {}; \
                     give the variants distinct labels or `output` paths",
                    path.display()
                )));
            }
        }
        let t_total = Instant::now();
        let mut reports = Vec::with_capacity(req.variants.len());
        let mut variant_pngs = Vec::new();
        let mut sheet_frames: Vec<(String, u32, u32, Vec<u8>)> = Vec::new();
        let mut adapter = None;
        let mut failed_count = 0usize;

        for (idx, variant) in req.variants.iter().enumerate() {
            let mut input = req.base.clone();
            input.patches.extend_from(&variant.patches);
            input.camera.merge(&variant.camera);

            let base_out_path = out_paths[idx].clone();
            let beside_name = (req.mode == RenderMode::Both)
                .then(|| {
                    base_out_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .flatten();

            let render_req = RenderRequest {
                input,
                mode: req.mode,
                samples: variant.samples.or(req.samples),
                compare_flat: req.compare_flat,
                include_probes: false,
                tile_size: None,
                threads: None,
                beside_name,
            };

            match self.render_scene(&render_req) {
                Ok(out) => {
                    if adapter.is_none() {
                        adapter = out.adapter.clone();
                    }
                    let mut written_main = None;
                    let mut written_gpu = None;

                    match req.mode {
                        RenderMode::GpuOnly => {
                            if let (Some(path), Some(png)) = (&base_out_path, &out.gpu_png) {
                                write_atomic_durable(path, png)?;
                                written_main = Some(path.to_string_lossy().into_owned());
                            }
                        }
                        RenderMode::OracleOnly => {
                            if let (Some(path), Some(png)) = (&base_out_path, &out.oracle_png) {
                                write_atomic_durable(path, png)?;
                                written_main = Some(path.to_string_lossy().into_owned());
                            }
                        }
                        RenderMode::Both => {
                            if let (Some(path), Some(oracle_png)) =
                                (&base_out_path, &out.oracle_png)
                            {
                                write_atomic_durable(path, oracle_png)?;
                                written_main = Some(path.to_string_lossy().into_owned());
                            }
                            if let (Some(path), Some(gpu_png)) = (&base_out_path, &out.gpu_png) {
                                let gpu_path = sibling_with_suffix(path, ".gpu.png");
                                write_atomic_durable(&gpu_path, gpu_png)?;
                                written_gpu = Some(gpu_path.to_string_lossy().into_owned());
                            }
                        }
                    }

                    let preview_png = out.gpu_png.or(out.oracle_png);
                    let preview_rgba = out.gpu_rgba.or(out.oracle_rgba);
                    if let Some(png_bytes) = preview_png {
                        variant_pngs.push((variant.label.clone(), png_bytes));
                    }
                    if (req.contact_sheet || req.contact_sheet_path.is_some())
                        && let Some(rgba) = preview_rgba
                    {
                        sheet_frames.push((variant.label.clone(), out.width, out.height, rgba));
                    }

                    reports.push(BatchVariantReport {
                        label: variant.label.clone(),
                        revision: Some(out.revision.to_string()),
                        width: Some(out.width),
                        height: Some(out.height),
                        elapsed_ms: Some(round2(out.elapsed_ms)),
                        pipeline_was_warm: out.pipeline_was_warm,
                        output_path: written_main,
                        gpu_output_path: written_gpu,
                        diagnostics: out.gpu_diagnostics.or_else(|| {
                            (req.mode == RenderMode::OracleOnly)
                                .then(|| out.oracle_diagnostics.clone())
                                .flatten()
                        }),
                        oracle_diagnostics: (req.mode == RenderMode::Both)
                            .then_some(out.oracle_diagnostics)
                            .flatten(),
                        honesty: Some(out.honesty),
                        error: None,
                    });
                }
                Err(err) => {
                    failed_count += 1;
                    reports.push(BatchVariantReport {
                        label: variant.label.clone(),
                        revision: None,
                        width: None,
                        height: None,
                        elapsed_ms: None,
                        pipeline_was_warm: None,
                        output_path: None,
                        gpu_output_path: None,
                        diagnostics: None,
                        oracle_diagnostics: None,
                        honesty: None,
                        error: Some(err.to_string()),
                    });
                }
            }
        }

        let contact_sheet_png = if !sheet_frames.is_empty() {
            let tiles: Vec<SheetTile<'_>> = sheet_frames
                .iter()
                .map(|(label, w, h, rgba)| SheetTile {
                    label: label.as_str(),
                    width: *w,
                    height: *h,
                    rgba: rgba.as_slice(),
                })
                .collect();
            let (sw, sh, srgba) = compose_contact_sheet(&tiles, req.contact_sheet_columns)?;
            let spng = encode_png(&srgba, sw, sh, &[])?;
            if let Some(path) = &req.contact_sheet_path {
                write_atomic_durable(path, &spng)?;
            }
            Some((sw, sh, spng))
        } else {
            None
        };

        Ok(BatchOutput {
            total_elapsed_ms: t_total.elapsed().as_secs_f64() * 1000.0,
            adapter,
            failed_count,
            variants: reports,
            variant_pngs,
            contact_sheet_png,
        })
    }

    /// Compares the warm GPU column against the CPU f64 oracle pixel by pixel
    /// over the exact same spacetime and numbered-grid validation sky
    /// (`diff::columns::gpu_job_for`), matching `crates/diff/tests/validation_page.rs`.
    pub fn diff_oracle(&self, input: &SceneInput) -> Result<DiffOutput, EngineError> {
        let resolved = self.resolve_scene(input)?;
        let width = resolved.inputs.camera.width;
        let height = resolved.inputs.camera.height;
        let pixels = (width as usize) * (height as usize);
        let revision = resolved.revision;

        let oracle_job = columns::oracle_job(&resolved.inputs, revision).map_err(|issues| {
            EngineError::InvalidScene {
                file: resolved.source_path.clone(),
                issues,
            }
        })?;
        let settings = diff::tolerance::choose(&columns::geometry(&resolved.inputs)).settings();
        // Use `gpu_job_for(&oracle_job, settings)` so both GPU and oracle trace
        // the exact same spacetime (and equatorial disk geometry, when present)
        // to the numbered-grid sky (no false ClassFlips from GPU-only ground,
        // hull, stars, or voyage layers).
        let gpu_job = columns::gpu_job_for(&oracle_job, settings);

        let layers_note = (!resolved.honesty.gpu_only_layers.is_empty()).then(|| {
            format!(
                "compared spacetime geodesics against the numbered-grid validation sky \
                 (GPU-only layers omitted from diff: {})",
                resolved.honesty.gpu_only_layers.join(", ")
            )
        });

        let t_gpu = Instant::now();
        let (gpu_frame, gpu_rays, adapter, _) = self.run_gpu(&gpu_job, Vec::new(), true)?;
        let gpu_elapsed_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;
        if gpu_rays.len() != pixels {
            return Err(EngineError::Runtime(format!(
                "expected {pixels} GPU rays for diff, got {}",
                gpu_rays.len()
            )));
        }
        let mut gpu_records = Vec::with_capacity(pixels);
        for ray in &gpu_rays {
            gpu_records
                .push(columns::gpu_record(ray, &resolved.inputs).map_err(EngineError::Runtime)?);
        }

        let t_oracle = Instant::now();
        let (oracle_rgba, oracle_records) = render_oracle_full(&resolved, 32, None)?;
        let oracle_elapsed_ms = t_oracle.elapsed().as_secs_f64() * 1000.0;

        let geom = columns::geometry(&resolved.inputs);
        let (comparison, outcomes) = acceptance::compare_in(
            &resolved.inputs.metric,
            &geom,
            Column {
                records: &oracle_records,
                rgba: &oracle_rgba,
            },
            Column {
                records: &gpu_records,
                rgba: &gpu_frame.rgba,
            },
        );
        // Near a black hole the mask can cover the image: the verdict then
        // rests on the flips alone.
        let unjudged_note = (comparison.judged.pixels == 0 && geom.mass > 0.0).then(|| {
            format!(
                "every pixel's ray passes within {:.4} of a black hole, where light can orbit it: \
                 no displacement was judged, only where each ray ends",
                geom.critical_radius()
            )
        });
        let note = [layers_note, unjudged_note]
            .into_iter()
            .flatten()
            .reduce(|a, b| format!("{a}; {b}"));
        let heatmap_rgba = heatmap::rgba(&outcomes);
        let rev_hex = revision.to_string();
        let heatmap_png = encode_png(
            &heatmap_rgba,
            width,
            height,
            &[
                ("warp-sim:revision", &rev_hex),
                ("warp-sim:scene", &resolved.label),
                ("warp-sim:column", "diff-heatmap"),
            ],
        )?;

        Ok(DiffOutput {
            revision,
            width,
            height,
            accepted: comparison.accepted(),
            comparison,
            gpu_elapsed_ms,
            oracle_elapsed_ms,
            adapter,
            heatmap_png,
            note,
        })
    }

    fn measure_flat_hull_pixels(
        &self,
        resolved: &ResolvedScene,
        samples: Option<u32>,
    ) -> Result<u64, EngineError> {
        let flat_val = strip_warp_entities(&resolved.scene_value);
        let flat_input = SceneInput {
            scene_json: Some(flat_val),
            assets_dir: resolved.assets_dir.clone(),
            ..Default::default()
        };
        let flat_resolved = self.resolve_scene(&flat_input)?;
        let settings =
            diff::tolerance::choose(&columns::geometry(&flat_resolved.inputs)).settings();
        let job = build_gpu_job(&flat_resolved, settings, samples.or(Some(1)))?;
        let (frame, _, _, _) = self.run_gpu(&job, Vec::new(), false)?;
        let diag = from_gpu_diagnostics(
            flat_resolved.inputs.camera.width,
            flat_resolved.inputs.camera.height,
            flat_resolved.inputs.camera.vertical_fov_deg,
            &frame.diagnostics,
            &[],
        );
        Ok(diag.classes.hull)
    }

    fn run_gpu(
        &self,
        job: &GpuJob,
        probes: Vec<(u32, u32)>,
        read_back_rays: bool,
    ) -> Result<(Frame, Vec<GpuRay>, AdapterSummary, bool), EngineError> {
        let pixels = u64::from(job.camera.width) * u64::from(job.camera.height);
        if pixels > MAX_GPU_COLUMN_PIXELS {
            return Err(EngineError::GpuUnavailable(format!(
                "{}x{} exceeds the GPU column limit of {} Mpx (8192x8192)",
                job.camera.width,
                job.camera.height,
                MAX_GPU_COLUMN_PIXELS >> 20
            )));
        }

        let target = pipeline_target_for_job(job);
        let options = SessionOptions {
            probes,
            read_diagnostics: true,
            read_back_rays,
            ..Default::default()
        };

        // Taken before the state lock and held until the render is booked:
        // only one render runs, and only a render resets a lost device, so
        // no other render can have reopened it in between.
        let _rendering = self.render_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut guard = self.gpu.lock().unwrap_or_else(|e| e.into_inner());
        if guard.renderer.is_none() {
            guard.renderer = Some(self.open_renderer());
        }
        let renderer = match guard.renderer.as_ref().unwrap() {
            CachedRenderer::Ready(r) => (**r).clone(),
            CachedRenderer::NoAdapter => return Err(EngineError::NoGpuAdapter),
            CachedRenderer::Unavailable(msg) => {
                return Err(EngineError::GpuUnavailable(msg.clone()));
            }
        };
        let was_warm = guard.warm_pipelines.contains(&target);
        let adapter = renderer.adapter().clone();
        // The renderer is a cheap clone of the shared device: render without
        // the state lock, so `status()` (`GET /health`, `server_status`)
        // answers while a long render runs.
        drop(guard);

        let t0 = Instant::now();
        let mut all_rays = if read_back_rays {
            vec![GpuRay::default(); pixels as usize]
        } else {
            Vec::new()
        };
        let render_result = catching_panics("rendering on the GPU", || {
            renderer.render(job, options, |batch| {
                if read_back_rays {
                    let start = batch.offset as usize;
                    let end = (start + batch.rays.len()).min(all_rays.len());
                    all_rays[start..end].copy_from_slice(&batch.rays[..end - start]);
                }
            })
        });
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let mut guard = self.gpu.lock().unwrap_or_else(|e| e.into_inner());
        let frame = match render_result {
            Ok(frame) => frame,
            Err(RenderError::Device(msg)) => {
                // Invalidate a lost/broken device so the next call can recover.
                guard.renderer = None;
                guard.warm_pipelines.clear();
                return Err(EngineError::GpuUnavailable(format!("GPU device: {msg}")));
            }
            Err(RenderError::NoAdapter) => {
                guard.renderer = Some(CachedRenderer::NoAdapter);
                return Err(EngineError::NoGpuAdapter);
            }
            Err(err) => return Err(EngineError::GpuUnavailable(err.to_string())),
        };

        guard.warm_pipelines.insert(target);
        guard.gpu_renders += 1;
        guard.last_render_ms = Some(elapsed_ms);
        if was_warm {
            guard.warm_gpu_renders += 1;
            guard.total_warm_render_ms += elapsed_ms;
        }
        Ok((frame, all_rays, adapter, was_warm))
    }

    fn open_renderer(&self) -> CachedRenderer {
        if self.config.no_gpu {
            return CachedRenderer::NoAdapter;
        }
        match catching_panics("opening the GPU device", Renderer::new) {
            Ok(r) if r.adapter().is_software() && !self.config.allow_software_gpu => {
                CachedRenderer::Unavailable(format!(
                    "{} is a software adapter (pass --software-gpu or WARP_SIM_SOFTWARE_GPU=1)",
                    r.adapter().name
                ))
            }
            Ok(r) => CachedRenderer::Ready(Box::new(r)),
            Err(RenderError::NoAdapter) => CachedRenderer::NoAdapter,
            Err(err) => CachedRenderer::Unavailable(err.to_string()),
        }
    }

    fn load_raw_scene(
        &self,
        input: &SceneInput,
    ) -> Result<(String, PathBuf, String, Option<PathBuf>), EngineError> {
        let count = usize::from(input.preset.is_some())
            + usize::from(input.scene_path.is_some())
            + usize::from(input.scene_json.is_some());
        if count == 0 {
            return Err(EngineError::Usage(
                "supply one of `preset`, `scene_path`, or `scene_json`".to_owned(),
            ));
        }
        if count > 1 {
            return Err(EngineError::Usage(
                "supply only one of `preset`, `scene_path`, or `scene_json`".to_owned(),
            ));
        }
        if let Some(name) = &input.preset {
            let (path, text) = load_preset(name, self.repo_root.as_deref())?;
            let assets = path.parent().map(|p| p.join("assets"));
            return Ok((format!("preset:{name}"), path, text, assets));
        }
        if let Some(path) = &input.scene_path {
            let text = read_scene_file(path)?;
            let label = path.file_name().map_or_else(
                || path.to_string_lossy().into_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            let assets = path.parent().map(|p| p.join("assets"));
            return Ok((label, path.clone(), text, assets));
        }
        let val = input.scene_json.as_ref().unwrap();
        let text = match val {
            Value::String(s) => strip_utf8_bom(s.clone()),
            other => serde_json::to_string(other)
                .map_err(|e| EngineError::Runtime(format!("serializing inline scene_json: {e}")))?,
        };
        Ok(("inline".to_owned(), PathBuf::from("<inline>"), text, None))
    }

    fn resolve_assets_dir(
        &self,
        input: &SceneInput,
        default_assets_dir: Option<&Path>,
        inputs: &JobInputs,
    ) -> Option<PathBuf> {
        if let Some(explicit) = &input.assets_dir {
            let nested = explicit.join("assets");
            if nested.is_dir() {
                return Some(nested);
            }
            return Some(explicit.clone());
        }
        if let Some(def) = default_assets_dir
            && def.is_dir()
        {
            return Some(def.to_path_buf());
        }
        if inputs
            .desert
            .as_ref()
            .is_some_and(|d| d.site == Site::Papoose && !d.grids.is_empty())
            && let Some(root) = &self.repo_root
        {
            let s4_assets = root.join("site/public/demo/s4/assets");
            if s4_assets.is_dir() {
                return Some(s4_assets);
            }
        }
        None
    }

    /// Loads the picture of a picture sky. Its file is read and its hash
    /// checked each time, but the pixels are the ones the scene before used
    /// if it is the same picture: a batch of variants decodes it, and the
    /// renderer uploads it (it knows a picture by its shared pixels), once.
    fn attach_cached_sky_picture(
        &self,
        inputs: &mut JobInputs,
        assets_dir: Option<&Path>,
        source_path: &Path,
    ) -> Result<(), EngineError> {
        let Sky::Image(image) = &mut inputs.sky else {
            return Ok(());
        };
        let assets = read_sky_image(assets_dir, &image.asset)?;
        let mut newest = self.sky_picture.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(kept) = &*newest
            && kept.asset == image.asset
            && assets
                .get(&image.asset)
                .is_some_and(|bytes| blake3::hash(bytes).to_hex().as_str() == image.asset)
        {
            image.pixels = kept.pixels.clone();
            return Ok(());
        }
        columns::load_sky_image(inputs, &assets).map_err(|issues| EngineError::InvalidScene {
            file: source_path.to_owned(),
            issues,
        })?;
        *newest = inputs.sky.image().cloned();
        Ok(())
    }

    fn attach_cached_terrain(
        &self,
        inputs: &mut JobInputs,
        assets_dir: Option<&Path>,
        source_path: &Path,
    ) -> Result<(), EngineError> {
        let Some(desert) = &inputs.desert else {
            return Ok(());
        };
        let key = TerrainCacheKey {
            assets_dir: assets_dir.map(Path::to_path_buf),
            site: format!("{:?}", desert.site),
            grids: desert
                .grids
                .iter()
                .map(|g| (g.asset.clone(), g.cell.to_bits(), g.samples))
                .collect(),
            elevation_origin_bits: desert.elevation_origin.to_bits(),
            seed: desert.seed,
        };
        {
            let mut cache = self.terrains.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(terrain) = cache.get(&key) {
                if let Some(d) = &mut inputs.desert {
                    d.terrain = Some(terrain);
                }
                return Ok(());
            }
        }
        let assets = read_terrain_assets(assets_dir, &desert.grids)?;
        columns::load_terrain(inputs, &assets).map_err(|issues| EngineError::InvalidScene {
            file: source_path.to_owned(),
            issues,
        })?;
        if let Some(terrain) = inputs.desert.as_ref().and_then(|d| d.terrain.clone()) {
            let mut cache = self.terrains.lock().unwrap_or_else(|e| e.into_inner());
            cache.insert(key, terrain);
        }
        Ok(())
    }
}

/// Formats an [`AdapterSummary`] identically to `crates/cli/src/render_cmd.rs`.
pub fn format_adapter(adapter: &AdapterSummary) -> String {
    format!(
        "{} ({}, {})",
        adapter.name, adapter.backend, adapter.device_type
    )
}

/// Rounds a floating-point millisecond duration to 2 decimal places for JSON.
pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Returns `<stem><suffix>` next to `path`.
pub fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_stem().unwrap_or("render".as_ref()).to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

fn pipeline_target_for_job(job: &GpuJob) -> WarmupTarget {
    if job.desert.is_some() {
        WarmupTarget::Desert
    } else if let Some(voyage) = &job.voyage {
        // The outside camera compiles its own integrator
        // (env_voyage_outside.wgsl).
        if voyage.outside {
            WarmupTarget::VoyageOutside
        } else {
            WarmupTarget::Voyage
        }
    } else if job.lattice.is_some() {
        // Lattice jobs compile their own integrator (env_lattice.wgsl).
        WarmupTarget::Lattice
    } else if let metric::Analytic::Wormhole(wormhole) = &job.metric {
        // Wormhole jobs compile their own integrator and metric module, and
        // another pair for a black bounce and when a black hole waits on the
        // far side.
        if wormhole.black_bounce().is_some() {
            WarmupTarget::BlackBounce
        } else if job.leads_to_hole() {
            WarmupTarget::WormholeToHole
        } else {
            WarmupTarget::Wormhole
        }
    } else {
        WarmupTarget::Stars
    }
}

fn build_gpu_job(
    resolved: &ResolvedScene,
    settings: GpuSettings,
    samples_override: Option<u32>,
) -> Result<GpuJob, EngineError> {
    let mut job =
        columns::gpu_job(&resolved.inputs, resolved.revision, settings).map_err(|issues| {
            EngineError::InvalidScene {
                file: resolved.source_path.clone(),
                issues,
            }
        })?;
    if let Some(samples) = samples_override {
        let clamped = samples.clamp(1, 64);
        if let Some(desert) = &mut job.desert {
            desert.samples = clamped;
        }
        if let Some(voyage) = &mut job.voyage {
            voyage.samples = clamped;
        }
        if let Some(telescope) = job.disk.as_mut().and_then(|d| d.telescope.as_mut()) {
            telescope.samples = clamped;
        }
    }
    // 8-bit PNG readback clamps to [0, 255]; match CLI SDR tone mapping for voyage HDR.
    if let Some(v) = &mut job.voyage
        && v.hdr
    {
        v.hdr = false;
    }
    Ok(job)
}

fn render_oracle_full(
    resolved: &ResolvedScene,
    tile_size: u32,
    threads: Option<u32>,
) -> Result<(Vec<u8>, Vec<PixelRecord>), EngineError> {
    let job = columns::oracle_job(&resolved.inputs, resolved.revision).map_err(|issues| {
        EngineError::InvalidScene {
            file: resolved.source_path.clone(),
            issues,
        }
    })?;
    let width = resolved.inputs.camera.width;
    let height = resolved.inputs.camera.height;
    let tiles = oracle::tiles(width, height, tile_size);

    let run = || {
        tiles
            .par_iter()
            .map(|&tile| oracle::render_tile(&job, tile))
            .collect::<Vec<_>>()
    };
    let rendered_tiles = match threads {
        Some(n) => rayon::ThreadPoolBuilder::new()
            .num_threads(n as usize)
            .build()
            .map_err(|e| EngineError::Runtime(format!("starting worker threads: {e}")))?
            .install(run),
        None => run(),
    };

    let pixels = width as usize * height as usize;
    let mut rgba = vec![0u8; pixels * 4];
    let mut records: Vec<Option<PixelRecord>> = vec![None; pixels];
    for rt in rendered_tiles {
        for ty in 0..rt.tile.height {
            for tx in 0..rt.tile.width {
                let src = (ty * rt.tile.width + tx) as usize;
                let gx = rt.tile.x + tx;
                let gy = rt.tile.y + ty;
                let dst = (gy * width + gx) as usize;
                rgba[dst * 4..dst * 4 + 4].copy_from_slice(&rt.rgba[src]);
                records[dst] = Some(rt.pixels[src].clone());
            }
        }
    }
    let records: Vec<PixelRecord> = records
        .into_iter()
        .map(|r| r.expect("every pixel covered by tiles"))
        .collect();
    Ok((rgba, records))
}

fn sanitize_filename(label: &str, idx: usize) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['_', '.']);
    if trimmed.is_empty() {
        format!("variant_{idx:03}")
    } else {
        trimmed.to_owned()
    }
}

fn warmup_scene_json(target: WarmupTarget) -> Value {
    match target {
        WarmupTarget::Stars => json!({
            "schema_version": 1,
            "name": "warmup-stars",
            "entities": [],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [0.0, -20.0, 0.0], "look_at": [0.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0], "vertical_fov_deg": 45.0,
                "width": 8, "height": 8
            },
            "sky": { "r_sky": 1000.0, "pattern": "stars" }
        }),
        WarmupTarget::Desert => json!({
            "schema_version": 1,
            "name": "warmup-desert",
            "entities": [
                {
                    "kind": "environment", "id": "site", "site": "arizona",
                    "terrain": [], "elevation_origin": 0.0, "seed": 1,
                    "sun": { "elevation_deg": 35.0, "azimuth_deg": 220.0 },
                    "doors": "closed"
                },
                {
                    "kind": "hull", "id": "craft", "shape": "sport_model",
                    "position": [0.0, 0.0, 3.0], "tilt_deg": 0.0, "scale": 1.0
                },
                {
                    "kind": "warp_bubble", "id": "bubble",
                    "centre": [0.0, 0.0, 5.44], "radius": 12.0, "wall": 2.0,
                    "speed": 0.1, "direction": [0.0, 0.0, -1.0], "clock_rate": 0.5
                }
            ],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [-40.0, -10.0, 2.0], "look_at": [0.0, 0.0, 4.0],
                "up": [0.0, 0.0, 1.0], "vertical_fov_deg": 50.0,
                "width": 8, "height": 8
            },
            "sky": { "r_sky": 200000.0, "pattern": "stars" }
        }),
        WarmupTarget::Voyage => json!({
            "schema_version": 1,
            "name": "warmup-voyage",
            "entities": [
                {
                    "kind": "voyage", "id": "flight",
                    "velocity": [0.5, 0.0, 0.0], "distance": 0.0,
                    "doppler": true, "galaxy": true, "starfield": true
                },
                {
                    "kind": "warp_bubble", "id": "bubble",
                    "centre": [0.0, 0.0, 0.0], "radius": 4.0, "wall": 1.0,
                    "speed": 0.5, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0
                }
            ],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [0.0, 0.0, 0.0], "look_at": [1.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0], "vertical_fov_deg": 60.0,
                "width": 8, "height": 8
            },
            "sky": { "r_sky": 10000.0, "pattern": "stars" }
        }),
        WarmupTarget::VoyageOutside => json!({
            "schema_version": 1,
            "name": "warmup-voyage-outside",
            "entities": [
                {
                    "kind": "voyage", "id": "flight",
                    "velocity": [0.5, 0.0, 0.0], "distance": 0.0,
                    "doppler": true, "galaxy": true, "starfield": false,
                    "outside": true, "ship": true
                },
                {
                    "kind": "warp_bubble", "id": "bubble",
                    "centre": [0.0, 0.0, 0.0], "radius": 4.0, "wall": 1.0,
                    "speed": 0.5, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0
                }
            ],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [0.0, -30.0, 0.0], "look_at": [0.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0], "vertical_fov_deg": 60.0,
                "width": 8, "height": 8
            },
            "sky": { "r_sky": 10000.0, "pattern": "stars" }
        }),
        WarmupTarget::Lattice => json!({
            "schema_version": 1,
            "name": "warmup-lattice",
            "entities": [
                {
                    "kind": "black_hole", "id": "bh", "mass": 1.0, "spin": 0.0,
                    "position": [0.0, 0.0, 0.0]
                },
                { "kind": "lattice", "id": "grid" }
            ],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [0.0, -40.0, 8.0], "look_at": [0.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0], "vertical_fov_deg": 50.0,
                "width": 8, "height": 8
            },
            "sky": { "r_sky": 1000.0, "pattern": "stars" }
        }),
        WarmupTarget::Wormhole | WarmupTarget::WormholeToHole => json!({
            "schema_version": 1,
            "name": "warmup-wormhole",
            "entities": [
                {
                    "kind": "wormhole", "id": "wormhole", "shape": "ellis", "throat_radius": 1.0,
                    "destination": if target == WarmupTarget::WormholeToHole { "black_hole" } else { "deep_sky" }
                }
            ],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [5.0, 0.0, 0.0], "look_at": [0.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0], "vertical_fov_deg": 60.0,
                "width": 8, "height": 8
            },
            "sky": { "r_sky": 1000.0, "pattern": "stars" }
        }),
        WarmupTarget::BlackBounce => json!({
            "schema_version": 1,
            "name": "warmup-black-bounce",
            "entities": [
                {
                    "kind": "wormhole", "id": "hole", "shape": "black_bounce",
                    "throat_radius": 2.5, "mass": 1.0
                }
            ],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [20.0, 0.0, 0.0], "look_at": [0.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0], "vertical_fov_deg": 60.0,
                "width": 8, "height": 8
            },
            "sky": { "r_sky": 1000.0, "pattern": "stars" }
        }),
    }
}

fn catching_panics<T>(
    what: &str,
    work: impl FnOnce() -> Result<T, RenderError>,
) -> Result<T, RenderError> {
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|payload| {
        let detail = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic".to_owned());
        Err(RenderError::Device(format!("{what}: {detail}")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two views of one picture sky share its pixels, so a batch of them
    /// decodes and uploads the picture once; another picture replaces it.
    /// The kept pixels stand in for no file that is missing or was changed.
    #[test]
    fn variants_of_a_scene_share_the_sky_picture() {
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo");
        let engine = Engine::new(EngineConfig::default());
        let pixels = |name: &str, fov: f64| {
            let input = SceneInput {
                scene_path: Some(demo.join(format!("photo-sky/{name}.json"))),
                camera: CameraOverride {
                    vertical_fov_deg: Some(fov),
                    ..Default::default()
                },
                ..Default::default()
            };
            let resolved = engine.resolve_scene(&input).unwrap();
            resolved.inputs.sky.image().unwrap().pixels.clone().unwrap()
        };
        let photo = pixels("photo", 60.0);
        assert!(Arc::ptr_eq(&photo, &pixels("photo", 40.0)));
        assert!(!Arc::ptr_eq(&photo, &pixels("panorama", 40.0)));

        let scene_path = demo.join("photo-sky/panorama.json");
        let scene: Value = serde_json::from_slice(&std::fs::read(&scene_path).unwrap()).unwrap();
        let name = scene["sky"]["pattern"]["image"]["asset"].as_str().unwrap();
        let file = format!("{name}.jpg");
        let assets =
            std::env::temp_dir().join(format!("warp-sim-sky-cache-{}", std::process::id()));
        std::fs::create_dir_all(&assets).unwrap();
        let resolved = || {
            engine.resolve_scene(&SceneInput {
                scene_path: Some(scene_path.clone()),
                assets_dir: Some(assets.clone()),
                ..Default::default()
            })
        };
        let refused = |r: Result<_, _>| matches!(r, Err(EngineError::InvalidScene { .. }));
        assert!(refused(resolved()), "missing");
        std::fs::copy(
            demo.join("photo-sky/assets").join(&file),
            assets.join(&file),
        )
        .unwrap();
        assert!(resolved().is_ok());
        std::fs::write(assets.join(&file), b"another picture").unwrap();
        assert!(refused(resolved()), "changed");
        std::fs::remove_dir_all(&assets).unwrap();
    }

    #[test]
    fn validates_strict_duplicate_keys_and_strips_bom() {
        let engine = Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        });
        // Duplicate key in unpatched inline JSON must be rejected.
        let dup = r#"{"schema_version":1,"schema_version":1,"entities":[],"camera":{"model":"pinhole","time":0,"position":[0,-10,0],"look_at":[0,0,0],"up":[0,0,1],"vertical_fov_deg":45,"width":8,"height":8}}"#;
        let rep = engine
            .validate(&SceneInput {
                scene_json: Some(Value::String(dup.to_owned())),
                ..Default::default()
            })
            .unwrap();
        assert!(!rep.valid, "duplicate keys must fail strict validation");

        // Leading UTF-8 BOM must be accepted.
        let bom = format!(
            "\u{FEFF}{}",
            r#"{"schema_version":1,"entities":[],"camera":{"model":"pinhole","time":0,"position":[0,-10,0],"look_at":[0,0,0],"up":[0,0,1],"vertical_fov_deg":45,"width":8,"height":8}}"#
        );
        let bom_rep = engine
            .validate(&SceneInput {
                scene_json: Some(Value::String(bom)),
                ..Default::default()
            })
            .unwrap();
        assert!(bom_rep.valid, "{bom_rep:?}");
    }

    #[test]
    fn missing_scene_file_is_io_error_not_invalid_scene() {
        let engine = Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        });
        let err = engine
            .validate(&SceneInput {
                scene_path: Some(PathBuf::from("/nonexistent/warp-sim-does-not-exist.json")),
                ..Default::default()
            })
            .unwrap_err();
        assert!(matches!(err, EngineError::Io { .. }), "{err:?}");
    }

    #[test]
    fn validates_and_renders_oracle_with_null_drift_stats() {
        let engine = Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        });
        let mut patches = PatchList::new();
        patches.push("camera.width", json!(16));
        patches.push("camera.height", json!(10));
        let out = engine
            .render_scene(&RenderRequest {
                input: SceneInput {
                    preset: Some("minkowski".to_owned()),
                    patches,
                    ..Default::default()
                },
                mode: RenderMode::OracleOnly,
                include_probes: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!((out.width, out.height), (16, 10));
        let diag = out.oracle_diagnostics.unwrap();
        assert_eq!(diag.classes.sky, 160);
        let drift = diag.null_drift.expect("oracle null_drift stats");
        assert_eq!(drift.sample_count, 160);
        assert!(drift.max < 1e-12);
    }

    fn minkowski(width: u32, height: u32) -> SceneInput {
        SceneInput {
            preset: Some("minkowski".to_owned()),
            camera: CameraOverride {
                width: Some(width),
                height: Some(height),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    // On a machine without a GPU (CI, a headless box, `--no-gpu`) an agent
    // must still get an answer: `gpu` mode fails with the no-adapter error
    // (CLI exit 1, MCP `isError`), `both` mode falls back to the oracle
    // column and says why, and `server_status` reports the reason instead of
    // claiming a GPU.
    // Value: protects=no-adapter gpu-only error, both-mode oracle fallback with gpu_no_adapter, status reason; fails_when=no-adapter is turned into a generic warning, a panic, or an empty both-mode result; why_new=every engine test used oracle mode only; seam=EngineConfig::no_gpu stands in for a machine with no adapter; no_claim=a software adapter refused without --software-gpu
    #[test]
    fn renders_without_a_gpu_adapter_fall_back_to_the_oracle() {
        let engine = Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        });
        let err = engine
            .render_scene(&RenderRequest {
                input: minkowski(8, 6),
                mode: RenderMode::GpuOnly,
                ..Default::default()
            })
            .err()
            .expect("render must fail");
        assert!(matches!(err, EngineError::NoGpuAdapter), "{err:?}");

        let both = engine
            .render_scene(&RenderRequest {
                input: minkowski(8, 6),
                mode: RenderMode::Both,
                ..Default::default()
            })
            .unwrap();
        assert!(both.gpu_no_adapter);
        assert!(both.gpu_warning.is_none(), "{:?}", both.gpu_warning);
        assert!(both.gpu_png.is_none() && both.adapter.is_none());
        assert_eq!(both.oracle_diagnostics.unwrap().classes.sky, 48);
        assert!(both.oracle_png.is_some());

        let status = engine.status(true);
        assert!(!status.gpu_available);
        assert!(status.adapter.is_none());
        assert_eq!(
            status.gpu_unavailable_reason.as_deref(),
            Some("no GPU adapter")
        );
        assert_eq!(status.gpu_renders, 0);
    }

    // The scene schema allows 16384x16384, but one GPU column is capped at
    // 64 Mpx (8192x8192): beyond it the frame and ray buffers no longer fit
    // a device. The cap is checked before the device is opened, so it holds
    // on every machine; exactly 8192x8192 is still allowed through.
    // Value: protects=GPU renders above 8192x8192 pixels are refused before touching the device, the boundary itself is allowed; fails_when=the limit check moves after open_renderer, is removed, or becomes off by one; why_new=no test rendered past the limit; seam=no_gpu engine: the boundary case reaching the device shows as NoGpuAdapter; no_claim=the CLI's own copy of the limit
    #[test]
    fn gpu_renders_above_64_mpx_are_refused_before_the_device() {
        let engine = Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        });
        let render = |width, height| {
            engine
                .render_scene(&RenderRequest {
                    input: minkowski(width, height),
                    mode: RenderMode::GpuOnly,
                    ..Default::default()
                })
                .err()
                .expect("render must fail")
        };
        for (width, height) in [(8193, 8192), (8192, 8193), (16384, 4097)] {
            match render(width, height) {
                EngineError::GpuUnavailable(msg) => {
                    assert!(
                        msg.contains("exceeds the GPU column limit of 64 Mpx"),
                        "{msg}"
                    );
                    assert!(msg.starts_with(&format!("{width}x{height}")), "{msg}");
                }
                other => panic!("{width}x{height}: {other:?}"),
            }
        }
        // 16384x4096 = 8192x8192 = exactly the limit: passes the size check
        // and only then finds no adapter.
        for (width, height) in [(8192, 8192), (16384, 4096)] {
            let err = render(width, height);
            assert!(
                matches!(err, EngineError::NoGpuAdapter),
                "{width}x{height}: {err:?}"
            );
        }
    }

    // A batch writes each variant's PNG, in both mode its `.gpu.png` sibling,
    // and the contact sheet. Any two of them landing on one file would lose
    // an image silently, so the batch is refused before anything renders.
    // Value: protects=batch refuses GPU-sibling, contact-sheet and respelled-path collisions up front; fails_when=only main PNG names are compared; why_new=CLI test covers two labels cleaning to one name only; seam=none; no_claim=symlinked directories
    #[test]
    fn batch_refuses_every_output_collision_before_rendering() {
        let engine = Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        });
        let dir = std::env::temp_dir().join(format!("warp-sim-batch-{}", std::process::id()));
        let variant = |label: &str| BatchVariant {
            label: label.to_owned(),
            ..Default::default()
        };
        let base = BatchRequest {
            base: SceneInput {
                preset: Some("minkowski".to_owned()),
                ..Default::default()
            },
            output_dir: Some(dir.clone()),
            ..Default::default()
        };
        let cases = [
            BatchRequest {
                mode: RenderMode::Both,
                variants: vec![variant("x"), variant("x.gpu")],
                ..base.clone()
            },
            BatchRequest {
                mode: RenderMode::OracleOnly,
                contact_sheet_path: Some(dir.join("a.png")),
                variants: vec![variant("a")],
                ..base.clone()
            },
            BatchRequest {
                mode: RenderMode::OracleOnly,
                variants: vec![
                    variant("a"),
                    BatchVariant {
                        output: Some(dir.join(".").join("A.png")),
                        ..variant("b")
                    },
                ],
                ..base.clone()
            },
        ];
        for req in &cases {
            match engine.render_batch(req) {
                Err(EngineError::Usage(msg)) => assert!(msg.contains("would both write"), "{msg}"),
                Err(other) => panic!("expected a usage error, got {other:?}"),
                Ok(_) => panic!("the colliding batch rendered"),
            }
        }
        assert!(!dir.exists());
    }

    // The cache must stay bounded and evict the least recently *used* terrain,
    // so the scene an agent keeps re-rendering stays warm while it sweeps
    // others; checking only the length would also pass for a cache that
    // evicts the newest entry or ignores lookups.
    // Value: protects=bounded LRU: get() refreshes recency, the least recently used key is evicted; fails_when=eviction pops the newest or get() stops touching; why_new=old test checked only len; seam=none; no_claim=GPU texture residency
    #[test]
    fn terrain_cache_evicts_oldest_beyond_cap() {
        let key = |seed: u32| TerrainCacheKey {
            assets_dir: None,
            site: "Arizona".to_owned(),
            grids: Vec::new(),
            elevation_origin_bits: 0,
            seed,
        };
        let terrain = Arc::new(render::environment::arizona::terrain(0));
        let mut cache = TerrainCache::default();
        for seed in 0..MAX_CACHED_TERRAINS as u32 {
            cache.insert(key(seed), Arc::clone(&terrain));
        }
        // Touch seed 0 so seed 1 becomes the least recently used entry.
        assert!(cache.get(&key(0)).is_some());
        cache.insert(key(100), Arc::clone(&terrain));
        assert_eq!(cache.len(), MAX_CACHED_TERRAINS);
        assert!(cache.get(&key(0)).is_some(), "recently used entry evicted");
        assert!(cache.get(&key(1)).is_none(), "LRU entry kept");
        assert!(cache.get(&key(100)).is_some(), "newest entry evicted");

        // Re-inserting an existing key replaces it instead of growing the cache.
        cache.insert(key(100), Arc::clone(&terrain));
        assert_eq!(cache.len(), MAX_CACHED_TERRAINS);

        for seed in 200..(200 + MAX_CACHED_TERRAINS as u32 + 4) {
            cache.insert(key(seed), Arc::clone(&terrain));
        }
        assert_eq!(cache.len(), MAX_CACHED_TERRAINS);
    }

    #[test]
    fn batch_renders_multiple_oracle_variants_and_contact_sheet() {
        let engine = Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        });
        let batch = engine
            .render_batch(&BatchRequest {
                base: SceneInput {
                    preset: Some("minkowski".to_owned()),
                    camera: CameraOverride {
                        width: Some(16),
                        height: Some(12),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                mode: RenderMode::OracleOnly,
                contact_sheet: true,
                variants: vec![
                    BatchVariant {
                        label: "fov40".to_owned(),
                        camera: CameraOverride {
                            vertical_fov_deg: Some(40.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    BatchVariant {
                        label: "fov80".to_owned(),
                        camera: CameraOverride {
                            vertical_fov_deg: Some(80.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })
            .unwrap();
        assert_eq!(batch.failed_count, 0);
        assert_eq!(batch.variants.len(), 2);
        let (_, _, sheet_png) = batch.contact_sheet_png.expect("contact sheet");
        assert_eq!(&sheet_png[..8], b"\x89PNG\r\n\x1a\n");
    }

    // Value: protects=every warmup target's scene validates and its GPU job is counted against the same target, so a lattice render warms the lattice pipeline and the warm-render timing stays honest; fails_when=pipeline_target_for_job drops a branch (lattice jobs counted as stars) or a warmup scene stops validating; why_new=the lattice integrator is new and no test tied warmup scenes to their pipeline; seam=none; no_claim=the GPU compile itself (needs an adapter)
    #[test]
    fn each_warmup_scene_routes_its_gpu_job_to_its_own_pipeline() {
        for target in [
            WarmupTarget::Stars,
            WarmupTarget::Desert,
            WarmupTarget::Voyage,
            WarmupTarget::VoyageOutside,
            WarmupTarget::Lattice,
            WarmupTarget::Wormhole,
            WarmupTarget::WormholeToHole,
            WarmupTarget::BlackBounce,
        ] {
            let text = warmup_scene_json(target).to_string();
            let (scene, revision) = scene::parse_with_revision(&text)
                .unwrap_or_else(|err| panic!("{target:?} warmup scene: {err:?}"));
            let inputs = columns::inputs(&scene);
            if target == WarmupTarget::Desert {
                // The desert's terrain comes from the engine's cache; its job
                // needs a GPU-side terrain this unit test does not build.
                assert!(inputs.desert.is_some());
                continue;
            }
            let job = columns::gpu_job(&inputs, revision, GpuSettings::default())
                .unwrap_or_else(|issues| panic!("{target:?} job: {issues:?}"));
            assert_eq!(pipeline_target_for_job(&job), target);
        }
        assert_eq!(
            WarmupTarget::parse("Lattice").ok(),
            Some(WarmupTarget::Lattice)
        );
    }
}
