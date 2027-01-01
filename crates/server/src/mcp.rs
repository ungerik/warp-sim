//! Local, zero-auth Model Context Protocol (MCP) JSON-RPC 2.0 server wrapping
//! all `warp-sim` operations and information sources over a persistent warm
//! [`Engine`] (no repeated WGSL shader compilation or terrain reloads).

use std::io::{self, BufRead, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use oracle::PixelRecord;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::analysis::{
    OVERLAY_FIELD_NAMES, compute_bounds, compute_slice, inspect_physics, parse_overlay_field,
    parse_slice_plane, trace_geodesics,
};
use crate::engine::{
    BatchRequest, BatchVariant, Engine, RenderMode, RenderRequest, SceneInput, WarmupTarget,
    round2, sibling_with_suffix,
};
use crate::error::EngineError;
use crate::http;
use crate::image_io::{base64_encode, inline_preview_png};
use crate::io_util::write_atomic_durable;
use crate::patch::{CameraOverride, PatchList, apply_patches};
use crate::presets::{list_presets, load_preset, preset_names_csv, scene_schema_json};
use crate::resources::{list_resource_templates, list_resources, read_resource};

pub const SERVER_NAME: &str = "warp-sim";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";

/// MCP server wrapper around a shared warm [`Engine`].
pub struct McpServer {
    engine: Arc<Engine>,
}

impl McpServer {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self { engine }
    }

    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// Runs the MCP server over stdio (newline-delimited JSON-RPC 2.0).
    pub fn run_stdio(&self) -> io::Result<()> {
        let stdin = io::stdin();
        let stdout = io::stdout();
        self.serve_io(stdin.lock(), stdout.lock())
    }

    /// Runs the MCP protocol over arbitrary reader/writer streams.
    pub fn serve_io<R: BufRead, W: Write>(&self, mut reader: R, mut writer: W) -> io::Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line)?;
            if n == 0 {
                break;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(response) = self.handle_json_str(trimmed) {
                let encoded = serde_json::to_string(&response)
                    .map_err(|e| io::Error::other(format!("serializing JSON-RPC response: {e}")))?;
                writeln!(writer, "{encoded}")?;
                writer.flush()?;
            }
        }
        Ok(())
    }

    /// Runs a local, loopback-only Streamable HTTP MCP server on `addr`.
    pub fn run_http(&self, addr: SocketAddr) -> io::Result<()> {
        http::run_http(self, addr)
    }

    /// Parses and dispatches a single JSON-RPC 2.0 message or batch array.
    pub fn handle_json_str(&self, raw: &str) -> Option<Value> {
        let parsed: Value = match serde_json::from_str(raw) {
            Ok(v) => v,
            Err(err) => {
                return Some(jsonrpc_error(
                    Value::Null,
                    -32700,
                    format!("Parse error: {err}"),
                ));
            }
        };
        if let Some(batch) = parsed.as_array() {
            if batch.is_empty() {
                return Some(jsonrpc_error(Value::Null, -32600, "Empty batch".to_owned()));
            }
            let responses: Vec<Value> = batch
                .iter()
                .filter_map(|item| self.handle_message(item))
                .collect();
            if responses.is_empty() {
                None
            } else {
                Some(Value::Array(responses))
            }
        } else {
            self.handle_message(&parsed)
        }
    }

    /// Dispatches one JSON-RPC 2.0 request/notification object.
    pub fn handle_message(&self, msg: &Value) -> Option<Value> {
        let obj = match msg.as_object() {
            Some(o) => o,
            None => {
                return Some(jsonrpc_error(
                    Value::Null,
                    -32600,
                    "Invalid Request: expected JSON object".to_owned(),
                ));
            }
        };
        let id = obj.get("id").cloned();
        let method = match obj.get("method").and_then(Value::as_str) {
            Some(m) => m,
            None => {
                return id.map(|req_id| {
                    jsonrpc_error(req_id, -32600, "Invalid Request: missing method".to_owned())
                });
            }
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);

        let req_id = id?;

        let result = match method {
            "initialize" => Ok(self.handle_initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_definitions() })),
            "tools/call" => self.handle_tool_call(&params),
            "resources/list" => {
                let resources = list_resources(self.engine.repo_root());
                Ok(json!({ "resources": resources }))
            }
            "resources/templates/list" => {
                let templates = list_resource_templates();
                Ok(json!({ "resourceTemplates": templates }))
            }
            "resources/read" => self.handle_resource_read(&params),
            "prompts/list" => Ok(json!({ "prompts": prompt_definitions() })),
            "prompts/get" => self.handle_prompt_get(&params),
            other => Err((-32601, format!("Method not found: {other}"))),
        };

        Some(match result {
            Ok(val) => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": val,
            }),
            Err((code, message)) => jsonrpc_error(req_id, code, message),
        })
    }

    fn handle_initialize(&self, params: &Value) -> Value {
        let client_version = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT_PROTOCOL_VERSION);
        let protocol_version = match client_version {
            "2024-11-05" | "2025-03-26" | "2025-06-18" => client_version,
            _ => DEFAULT_PROTOCOL_VERSION,
        };
        json!({
            "protocolVersion": protocol_version,
            "capabilities": {
                "tools": {},
                "resources": {},
                "prompts": {}
            },
            "serverInfo": {
                "name": SERVER_NAME,
                "version": SERVER_VERSION
            },
            "instructions": "warp-sim local curved-spacetime renderer & UAP inverse-engineering lab. \
                Keeps one persistent warm GPU device, compiled WGSL shader pipelines, and cached USGS terrains alive across tool calls. \
                Start with `get_scene_preset` / `list_presets` / `get_scene_schema` (or read `warp-sim://schema/scene`), \
                iterate rapidly with `render_scene` (GPU-only by default, low res + samples=1) or `render_batch` (sweeps + contact sheet), \
                check physical cost/curvature via `inspect_physics` / `render_slice` / `trace_geodesics`, \
                and verify final candidates against the f64 CPU oracle via `diff_oracle`."
        })
    }

    fn handle_resource_read(&self, params: &Value) -> Result<Value, (i32, String)> {
        let uri = params.get("uri").and_then(Value::as_str).ok_or_else(|| {
            (
                -32602,
                "resources/read requires string parameter `uri`".to_owned(),
            )
        })?;
        let status_json = serde_json::to_value(self.engine.status(false)).unwrap_or(json!({}));
        let content = read_resource(uri, self.engine.repo_root(), status_json)
            .map_err(|err| (-32002, err.to_string()))?;
        Ok(json!({ "contents": [content] }))
    }

    fn handle_prompt_get(&self, params: &Value) -> Result<Value, (i32, String)> {
        let name = params.get("name").and_then(Value::as_str).ok_or_else(|| {
            (
                -32602,
                "prompts/get requires string parameter `name`".to_owned(),
            )
        })?;
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        match name {
            "uap-metric-exploration" => {
                let target = args
                    .get("sighting_description")
                    .and_then(Value::as_str)
                    .unwrap_or("a metallic disc hovering over desert terrain with optical distortion and partial underside invisibility");
                Ok(json!({
                    "description": "Iterative UAP spacetime metric exploration workflow",
                    "messages": [{
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Investigate flat-slice ADM warp metric configurations (warp_bubble, shift_lobe, lapse_lobe) \
                                that approach this UAP sighting description: {target}.\n\n\
                                Recommended loop:\n\
                                1. Call `get_scene_schema` (or read `warp-sim://schema/scene`) and `warp-sim://research/lazar-s4-optical-claims` if needed.\n\
                                2. Run `render_batch` starting from preset `papoose` (or `arizona` for faster desert sweeps) at `width: 320, height: 180, samples: 1, compare_flat: true, contact_sheet: true` to sweep bubble radius, wall, speed, direction, clock_rate, and shape (`sphere` vs `heart`) across multiple camera angles.\n\
                                3. Use both the returned contact sheet image and the quantitative diagnostics (`hull_visible_fraction_vs_flat`, `hull_image_count`, `hull_angular_extent_deg`, `trapped_fraction`, `failure_pixels`, `null_drift`) to refine parameters.\n\
                                4. Check physical plausibility & geometry with `inspect_physics`, `render_slice` (`clock_rate`, `wec_min_margin`, `shift_speed`), and `trace_geodesics`.\n\
                                5. Render the best candidate at higher resolution (`width: 960, height: 540, samples: 8`) and verify spacetime geodesic precision with `diff_oracle`."
                            )
                        }
                    }]
                }))
            }
            "lazar-s4-visibility-test" => {
                let preset = args
                    .get("preset")
                    .and_then(Value::as_str)
                    .unwrap_or("papoose");
                Ok(json!({
                    "description": "Test Bob Lazar S4 visibility claims from side vs underside cameras",
                    "messages": [{
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Read `warp-sim://research/lazar-s4-optical-claims` and test whether a composed flat-slice warp metric \
                                on preset `{preset}` can reproduce underside invisibility (`hull_visible_fraction_vs_flat < 0.1` from directly beneath `[0, 0, 0.5]` looking up at `[0, 0, 5]`) \
                                while keeping the craft visible from the side (`[-55, -18, 1.7]`). \
                                Use `render_batch` with `compare_flat: true` and `contact_sheet: true` to compare both cameras side-by-side across Omicron, Delta, heart-shaped, and multi-lobe configurations, \
                                then report the physical cost with `inspect_physics`."
                            )
                        }
                    }]
                }))
            }
            other => Err((-32602, format!("unknown prompt {other:?}"))),
        }
    }

    fn handle_tool_call(&self, params: &Value) -> Result<Value, (i32, String)> {
        let name = params.get("name").and_then(Value::as_str).ok_or_else(|| {
            (
                -32602,
                "tools/call requires string parameter `name`".to_owned(),
            )
        })?;
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        let outcome = match name {
            "validate_scene" => self.tool_validate_scene(args),
            "render_scene" => self.tool_render_scene(args),
            "render_batch" => self.tool_render_batch(args),
            "inspect_physics" => self.tool_inspect_physics(args),
            "render_slice" => self.tool_render_slice(args),
            "trace_geodesics" => self.tool_trace_geodesics(args),
            "diff_oracle" => self.tool_diff_oracle(args),
            "get_scene_preset" => self.tool_get_scene_preset(args),
            "list_presets" => self.tool_list_presets(args),
            "get_scene_schema" => self.tool_get_scene_schema(args),
            "server_status" => self.tool_server_status(args),
            other => return Err((-32602, format!("unknown tool {other:?}"))),
        };

        match outcome {
            Ok(content) => Ok(json!({
                "content": content,
                "isError": false
            })),
            Err(err) => Ok(json!({
                "content": [{ "type": "text", "text": err.to_string() }],
                "isError": true
            })),
        }
    }

    fn tool_validate_scene(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: SceneArgs = decode_args(args)?;
        let report = self.engine.validate(&parsed.into_scene_input())?;
        Ok(vec![text_content(&report)?])
    }

    fn tool_render_scene(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: RenderToolArgs = decode_args(args)?;
        let mode = match parsed.mode.as_deref() {
            None => RenderMode::GpuOnly,
            Some(m) => RenderMode::parse(m)?,
        };
        if let Some(s) = parsed.samples
            && !(1..=64).contains(&s)
        {
            return Err(EngineError::Usage(format!(
                "samples must be between 1 and 64, got {s}"
            )));
        }
        let beside_name = (mode == RenderMode::Both)
            .then(|| {
                parsed
                    .output_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .flatten();

        let out = self.engine.render_scene(&RenderRequest {
            input: parsed.scene.into_scene_input(),
            mode,
            samples: parsed.samples,
            compare_flat: parsed.compare_flat,
            include_probes: parsed.include_probes,
            tile_size: None,
            threads: None,
            beside_name,
        })?;

        let mut written_paths = Vec::new();
        if let Some(path) = &parsed.output_path {
            match out.mode {
                RenderMode::GpuOnly => {
                    if let Some(png) = &out.gpu_png {
                        write_atomic_durable(path, png)?;
                        written_paths.push(path.to_string_lossy().into_owned());
                    }
                }
                RenderMode::OracleOnly => {
                    if let Some(png) = &out.oracle_png {
                        write_atomic_durable(path, png)?;
                        written_paths.push(path.to_string_lossy().into_owned());
                    }
                }
                RenderMode::Both => {
                    // Match CLI convention: `output_path` = oracle PNG, `<stem>.gpu.png` = GPU PNG.
                    if let Some(oracle_png) = &out.oracle_png {
                        write_atomic_durable(path, oracle_png)?;
                        written_paths.push(path.to_string_lossy().into_owned());
                    }
                    if let Some(gpu_png) = &out.gpu_png {
                        let gpu_path = sibling_with_suffix(path, ".gpu.png");
                        write_atomic_durable(&gpu_path, gpu_png)?;
                        written_paths.push(gpu_path.to_string_lossy().into_owned());
                    }
                }
            }
        }

        let primary_png = out.gpu_png.as_ref().or(out.oracle_png.as_ref());
        let mut summary = json!({
            "label": out.label,
            "revision": out.revision.to_string(),
            "width": out.width,
            "height": out.height,
            "mode": out.mode,
            "elapsed_ms": round2(out.elapsed_ms),
            "pipeline_was_warm": out.pipeline_was_warm,
            "adapter": out.adapter,
            "honesty": out.honesty,
            "written_paths": written_paths,
            "gpu_diagnostics": out.gpu_diagnostics,
            "oracle_diagnostics": out.oracle_diagnostics,
            "gpu_warning": out.gpu_warning,
        });

        if parsed.include_probes {
            if let Some(probes) = &out.gpu_probes {
                summary["gpu_probes"] = serialize_probes(probes);
            }
            if let Some(probes) = &out.oracle_probes {
                summary["oracle_probes"] = serialize_probes(probes);
            }
        }

        let mut content = vec![text_content(&summary)?];
        if parsed.include_image
            && let Some(png) = primary_png
        {
            content.push(image_content(png));
        }
        Ok(content)
    }

    fn tool_render_batch(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: BatchToolArgs = decode_args(args)?;
        let mode = match parsed.mode.as_deref() {
            None => RenderMode::GpuOnly,
            Some(m) => RenderMode::parse(m)?,
        };
        if let Some(s) = parsed.samples
            && !(1..=64).contains(&s)
        {
            return Err(EngineError::Usage(format!(
                "samples must be between 1 and 64, got {s}"
            )));
        }
        if let Some(cols) = parsed.contact_sheet_columns
            && cols == 0
        {
            return Err(EngineError::Usage(
                "contact_sheet_columns must be >= 1".to_owned(),
            ));
        }

        let batch = self.engine.render_batch(&BatchRequest {
            base: parsed.scene.into_scene_input(),
            mode,
            samples: parsed.samples,
            compare_flat: parsed.compare_flat,
            contact_sheet: parsed.contact_sheet,
            contact_sheet_columns: parsed.contact_sheet_columns,
            contact_sheet_path: parsed.contact_sheet_path.clone(),
            output_dir: parsed.output_dir,
            variants: parsed.variants,
        })?;

        let summary = json!({
            "total_elapsed_ms": round2(batch.total_elapsed_ms),
            "failed_count": batch.failed_count,
            "adapter": batch.adapter,
            "contact_sheet_path": parsed.contact_sheet_path.map(|p| p.to_string_lossy().into_owned()),
            "contact_sheet_size": batch.contact_sheet_png.as_ref().map(|(w, h, _)| [*w, *h]),
            "variants": batch.variants,
        });

        let mut content = vec![text_content(&summary)?];
        if parsed.include_images {
            if let Some((_, _, png)) = &batch.contact_sheet_png {
                content.push(image_content(png));
            } else {
                for (_, png) in &batch.variant_pngs {
                    content.push(image_content(png));
                }
            }
        }
        Ok(content)
    }

    fn tool_inspect_physics(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: InspectToolArgs = decode_args(args)?;
        let resolved = self
            .engine
            .resolve_scene(&parsed.scene.into_scene_input())?;
        let report = inspect_physics(
            &resolved.scene,
            &resolved.revision.to_string(),
            parsed.half_extent,
            parsed.grid_n,
        )?;
        let mut out = serde_json::to_value(&report)
            .map_err(|e| EngineError::Runtime(format!("serializing physics report: {e}")))?;
        out["honesty"] = serde_json::to_value(&resolved.honesty)
            .map_err(|e| EngineError::Runtime(format!("serializing honesty: {e}")))?;
        if parsed.include_bounds {
            let plane = parse_slice_plane(&parsed.plane)?;
            let bounds = compute_bounds(
                &resolved.scene,
                plane,
                parsed.offset,
                parsed.half_extent,
                10,
            )?;
            out["bounds_slice"] = serde_json::to_value(&bounds)
                .map_err(|e| EngineError::Runtime(format!("serializing bounds: {e}")))?;
        }
        Ok(vec![text_content(&out)?])
    }

    fn tool_render_slice(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: SliceToolArgs = decode_args(args)?;
        let resolved = self
            .engine
            .resolve_scene(&parsed.scene.into_scene_input())?;
        let field = parse_overlay_field(&parsed.field)?;
        let plane = parse_slice_plane(&parsed.plane)?;
        let result = compute_slice(
            &resolved.scene,
            field,
            plane,
            parsed.offset,
            parsed.half_extent,
            parsed.size,
        )?;

        if let Some(path) = &parsed.output_path {
            write_atomic_durable(path, &result.png_bytes)?;
        }

        let mut summary = json!({
            "revision": resolved.revision.to_string(),
            "field": result.overlay.field,
            "title": result.overlay.title,
            "formula": result.overlay.formula,
            "units": result.overlay.units,
            "plane": result.overlay.plane,
            "offset": result.overlay.offset,
            "half_extent": result.overlay.half_extent,
            "grid_size": [result.overlay.width, result.overlay.height],
            "png_size": [result.png_width, result.png_height],
            "min_value": result.overlay.min,
            "max_value": result.overlay.max,
            "abs_p95": result.overlay.abs_p95,
            "negative_fraction": result.overlay.negative_fraction,
            "invalid_count": result.overlay.valid.iter().filter(|&&v| !v).count(),
            "output_path": parsed.output_path.map(|p| p.to_string_lossy().into_owned()),
        });
        if parsed.include_values {
            summary["values"] = json!(result.overlay.values);
        }

        let mut content = vec![text_content(&summary)?];
        if parsed.include_image {
            content.push(image_content(&result.png_bytes));
        }
        Ok(content)
    }

    fn tool_trace_geodesics(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: GeodesicsToolArgs = decode_args(args)?;
        let resolved = self
            .engine
            .resolve_scene(&parsed.scene.into_scene_input())?;
        let result = trace_geodesics(
            &resolved.scene,
            &resolved.revision.to_string(),
            parsed.max_impact,
            parsed.ray_count,
            parsed.z_plane,
            parsed.include_samples,
        )?;
        if let Some(path) = &parsed.output_path {
            write_atomic_durable(path, &result.plot_png)?;
        }
        let mut content = vec![text_content(&result.report)?];
        if parsed.include_image {
            content.push(image_content(&result.plot_png));
        }
        Ok(content)
    }

    fn tool_diff_oracle(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: DiffToolArgs = decode_args(args)?;
        let out = self.engine.diff_oracle(&parsed.scene.into_scene_input())?;
        if let Some(path) = &parsed.heatmap_path {
            write_atomic_durable(path, &out.heatmap_png)?;
        }
        let summary = json!({
            "revision": out.revision.to_string(),
            "width": out.width,
            "height": out.height,
            "accepted": out.accepted,
            "note": out.note,
            "gpu_elapsed_ms": round2(out.gpu_elapsed_ms),
            "oracle_elapsed_ms": round2(out.oracle_elapsed_ms),
            "adapter": out.adapter,
            "heatmap_path": parsed.heatmap_path.map(|p| p.to_string_lossy().into_owned()),
            "comparison": out.comparison,
        });
        let mut content = vec![text_content(&summary)?];
        if parsed.include_image {
            content.push(image_content(&out.heatmap_png));
        }
        Ok(content)
    }

    fn tool_get_scene_preset(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: PresetToolArgs = decode_args(args)?;
        let (path, text) = load_preset(&parsed.name, self.engine.repo_root())?;
        let mut val: Value = serde_json::from_str(&text)
            .map_err(|e| EngineError::Runtime(format!("parsing preset {}: {e}", parsed.name)))?;
        if !parsed.patches.is_empty() {
            apply_patches(&mut val, &parsed.patches)?;
        }
        let payload = json!({
            "name": parsed.name,
            "path": path.to_string_lossy(),
            "scene": val,
        });
        Ok(vec![text_content(&payload)?])
    }

    fn tool_list_presets(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let _: EmptyArgs = decode_args(args)?;
        let presets = list_presets(self.engine.repo_root());
        Ok(vec![text_content(&presets)?])
    }

    fn tool_get_scene_schema(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let _: EmptyArgs = decode_args(args)?;
        Ok(vec![text_content(&scene_schema_json())?])
    }

    fn tool_server_status(&self, args: Value) -> Result<Vec<Value>, EngineError> {
        let parsed: StatusToolArgs = decode_args(args)?;
        let mut warmed = Vec::new();
        if !parsed.warmup.is_empty() {
            let mut targets = Vec::with_capacity(parsed.warmup.len());
            for s in &parsed.warmup {
                targets.push(WarmupTarget::parse(s)?);
            }
            for (t, ms) in self.engine.warmup(&targets)? {
                warmed.push(json!({ "pipeline": t, "elapsed_ms": round2(ms) }));
            }
        }
        let status = self.engine.status(parsed.probe_gpu);
        let payload = json!({
            "status": status,
            "warmed_now": warmed,
        });
        Ok(vec![text_content(&payload)?])
    }
}

// --- Strict typed MCP tool argument structs ---

fn default_true() -> bool {
    true
}

fn default_grid_n() -> usize {
    9
}

fn default_plane() -> String {
    "xy".to_owned()
}

fn default_slice_field() -> String {
    "clock_rate".to_owned()
}

fn default_slice_size() -> u32 {
    64
}

fn default_ray_count() -> usize {
    15
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Default, Deserialize)]
struct SceneArgs {
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    scene_path: Option<PathBuf>,
    #[serde(default)]
    scene_json: Option<Value>,
    #[serde(default)]
    assets_dir: Option<PathBuf>,
    #[serde(default)]
    patches: PatchList,
    #[serde(default)]
    camera: CameraOverride,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

impl SceneArgs {
    fn into_scene_input(mut self) -> SceneInput {
        if let Some(w) = self.width {
            self.camera.width = Some(w);
        }
        if let Some(h) = self.height {
            self.camera.height = Some(h);
        }
        SceneInput {
            preset: self.preset,
            scene_path: self.scene_path,
            scene_json: self.scene_json,
            assets_dir: self.assets_dir,
            patches: self.patches,
            camera: self.camera,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenderToolArgs {
    #[serde(flatten)]
    scene: SceneArgs,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    samples: Option<u32>,
    #[serde(default)]
    compare_flat: bool,
    #[serde(default)]
    include_probes: bool,
    #[serde(default = "default_true")]
    include_image: bool,
    #[serde(default)]
    output_path: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchToolArgs {
    #[serde(flatten)]
    scene: SceneArgs,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    samples: Option<u32>,
    #[serde(default)]
    compare_flat: bool,
    #[serde(default = "default_true")]
    contact_sheet: bool,
    #[serde(default)]
    contact_sheet_columns: Option<u32>,
    #[serde(default)]
    contact_sheet_path: Option<PathBuf>,
    #[serde(default)]
    output_dir: Option<PathBuf>,
    #[serde(default = "default_true")]
    include_images: bool,
    variants: Vec<BatchVariant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InspectToolArgs {
    #[serde(flatten)]
    scene: SceneArgs,
    #[serde(default)]
    half_extent: Option<f64>,
    #[serde(default = "default_grid_n")]
    grid_n: usize,
    #[serde(default)]
    include_bounds: bool,
    #[serde(default = "default_plane")]
    plane: String,
    #[serde(default)]
    offset: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SliceToolArgs {
    #[serde(flatten)]
    scene: SceneArgs,
    #[serde(default = "default_slice_field")]
    field: String,
    #[serde(default = "default_plane")]
    plane: String,
    #[serde(default)]
    offset: f64,
    #[serde(default)]
    half_extent: Option<f64>,
    #[serde(default = "default_slice_size")]
    size: u32,
    #[serde(default)]
    include_values: bool,
    #[serde(default = "default_true")]
    include_image: bool,
    #[serde(default)]
    output_path: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GeodesicsToolArgs {
    #[serde(flatten)]
    scene: SceneArgs,
    #[serde(default)]
    max_impact: Option<f64>,
    #[serde(default = "default_ray_count")]
    ray_count: usize,
    #[serde(default)]
    z_plane: f64,
    #[serde(default)]
    include_samples: bool,
    #[serde(default = "default_true")]
    include_image: bool,
    #[serde(default)]
    output_path: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiffToolArgs {
    #[serde(flatten)]
    scene: SceneArgs,
    #[serde(default = "default_true")]
    include_image: bool,
    #[serde(default)]
    heatmap_path: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetToolArgs {
    name: String,
    #[serde(default)]
    patches: PatchList,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusToolArgs {
    #[serde(default = "default_true")]
    probe_gpu: bool,
    #[serde(default)]
    warmup: Vec<String>,
}

fn decode_args<T: for<'de> Deserialize<'de>>(args: Value) -> Result<T, EngineError> {
    let val = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(val)
        .map_err(|e| EngineError::Usage(format!("invalid tool arguments: {e}")))
}

#[derive(Serialize)]
struct FlatProbe<'a> {
    px: u32,
    py: u32,
    #[serde(flatten)]
    record: &'a PixelRecord,
}

fn serialize_probes(probes: &[(u32, u32, PixelRecord)]) -> Value {
    let flat: Vec<FlatProbe<'_>> = probes
        .iter()
        .map(|(px, py, record)| FlatProbe {
            px: *px,
            py: *py,
            record,
        })
        .collect();
    serde_json::to_value(flat).unwrap_or(Value::Array(Vec::new()))
}

fn text_content<T: Serialize>(value: &T) -> Result<Value, EngineError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| EngineError::Runtime(format!("serializing JSON: {e}")))?;
    Ok(json!({ "type": "text", "text": text }))
}

/// An inline image block, downscaled to
/// [`INLINE_MAX_SIDE`](crate::image_io::INLINE_MAX_SIDE) when larger.
fn image_content(png_bytes: &[u8]) -> Value {
    // A PNG this crate encoded always decodes; should one not, the original
    // bytes go out rather than no image.
    let preview = inline_preview_png(png_bytes).unwrap_or(std::borrow::Cow::Borrowed(png_bytes));
    json!({
        "type": "image",
        "mimeType": "image/png",
        "data": base64_encode(&preview),
    })
}

fn jsonrpc_error(id: Value, code: i32, message: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

fn scene_input_properties() -> Value {
    let presets_desc = format!(
        "Bundled scene preset name ({}). Supply one of preset, scene_path, or scene_json.",
        preset_names_csv()
    );
    json!({
        "preset": { "type": "string", "description": presets_desc },
        "scene_path": {
            "type": "string",
            "description": "Path to a scene JSON file on disk."
        },
        "scene_json": {
            "description": "Inline scene JSON object or JSON string."
        },
        "assets_dir": {
            "type": "string",
            "description": "Optional directory holding the scene's assets: Papoose terrain (<hash>.png) or a sky picture (<hash>.png, .jpg or .jpeg)."
        },
        "patches": {
            "description": "Object of path->value patches or ordered array of [path, value] pairs applied before validation (e.g. {\"entities[bubble].clock_rate\": 0.25}). Set a key/element to null to remove it."
        },
        "camera": {
            "type": "object",
            "description": "Optional camera overrides: { time, position: [x,y,z], look_at: [x,y,z], up: [x,y,z], vertical_fov_deg, width, height }."
        },
        "width": { "type": "integer", "description": "Shortcut override for camera.width." },
        "height": { "type": "integer", "description": "Shortcut override for camera.height." }
    })
}

fn merge_props(extra: Value) -> Value {
    let mut base = scene_input_properties();
    if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

fn tool_definitions() -> Value {
    let presets_list = preset_names_csv();
    json!([
        {
            "name": "validate_scene",
            "description": "Validate a warp-sim scene (preset, file, or inline JSON with optional patches) and return its BLAKE3 revision ID, metric kind, and any entity-path validation issues.",
            "inputSchema": {
                "type": "object",
                "properties": scene_input_properties()
            }
        },
        {
            "name": "render_scene",
            "description": "Render a curved-spacetime still using the server's persistent warm GPU device and compiled WGSL shader pipelines (no shader recompile delay). Defaults to fast GPU-only mode and returns structured optical & null-drift diagnostics, honesty-layer flags, and the rendered PNG inline.",
            "inputSchema": {
                "type": "object",
                "properties": merge_props(json!({
                    "mode": {
                        "type": "string",
                        "enum": ["gpu", "oracle", "both"],
                        "default": "gpu",
                        "description": "Which columns to render: 'gpu' (fastest, default), 'oracle' (f64 CPU), or 'both' (writes oracle to output_path and GPU to <stem>.gpu.png)."
                    },
                    "samples": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 64,
                        "description": "Override AA sample count on desert/voyage/telescope GPU scenes (1 for fast exploration, 16 for final)."
                    },
                    "compare_flat": {
                        "type": "boolean",
                        "default": false,
                        "description": "Also measure flat-space baseline (warp entities stripped) to report exact hull_visible_fraction_vs_flat."
                    },
                    "include_probes": {
                        "type": "boolean",
                        "default": false,
                        "description": "Include the 257-ray probe records in the JSON summary."
                    },
                    "include_image": {
                        "type": "boolean",
                        "default": true,
                        "description": "Include the rendered PNG as an inline MCP image content block."
                    },
                    "output_path": {
                        "type": "string",
                        "description": "Optional disk path to atomically save the rendered PNG."
                    }
                }))
            }
        },
        {
            "name": "render_batch",
            "description": "Render a multi-view or parameter-sweep batch in one warm-GPU call (zero shader recompilation or terrain reload between variants). Composites an optional labelled contact sheet PNG and returns per-variant optical diagnostics.",
            "inputSchema": {
                "type": "object",
                "required": ["variants"],
                "properties": merge_props(json!({
                    "mode": { "type": "string", "enum": ["gpu", "oracle", "both"], "default": "gpu" },
                    "samples": { "type": "integer", "minimum": 1, "maximum": 64 },
                    "compare_flat": { "type": "boolean", "default": false },
                    "contact_sheet": { "type": "boolean", "default": true },
                    "contact_sheet_columns": { "type": "integer", "minimum": 1 },
                    "contact_sheet_path": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "include_images": { "type": "boolean", "default": true },
                    "variants": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["label"],
                            "properties": {
                                "label": { "type": "string" },
                                "patches": {},
                                "camera": { "type": "object" },
                                "samples": { "type": "integer" },
                                "output": { "type": "string" }
                            }
                        }
                    }
                }))
            }
        },
        {
            "name": "inspect_physics",
            "description": "Evaluate Mode A ('unknown classical source') GR curvature & quantum-plausibility diagnostics: exotic energy budget, WEC/NEC/SEC/DEC violation fractions, ADM identity check, horizon & Hawking readout, chronology checks, semiclassical reliability gauge, and Casimir source-gap meter.",
            "inputSchema": {
                "type": "object",
                "properties": merge_props(json!({
                    "half_extent": { "type": "number" },
                    "grid_n": { "type": "integer", "minimum": 5, "maximum": 19, "default": 9 },
                    "include_bounds": { "type": "boolean", "default": false },
                    "plane": { "type": "string", "enum": ["xy", "xz", "yz"], "default": "xy" },
                    "offset": { "type": "number", "default": 0.0 }
                }))
            }
        },
        {
            "name": "render_slice",
            "description": "Compute a 2D pure-GR scalar field slice and return both stats JSON and a colourmapped PNG image.",
            "inputSchema": {
                "type": "object",
                "properties": merge_props(json!({
                    "field": {
                        "type": "string",
                        "enum": OVERLAY_FIELD_NAMES,
                        "default": "clock_rate"
                    },
                    "plane": { "type": "string", "enum": ["xy", "xz", "yz"], "default": "xy" },
                    "offset": { "type": "number", "default": 0.0 },
                    "half_extent": { "type": "number" },
                    "size": { "type": "integer", "minimum": 8, "maximum": 256, "default": 64 },
                    "include_values": { "type": "boolean", "default": false },
                    "include_image": { "type": "boolean", "default": true },
                    "output_path": { "type": "string" }
                }))
            }
        },
        {
            "name": "trace_geodesics",
            "description": "Trace an equatorial null geodesic bundle and timelike test-particle rakes through the scene spacetime, returning deflection angles, clock rates, compression ratios, and a 2D trajectory plot PNG.",
            "inputSchema": {
                "type": "object",
                "properties": merge_props(json!({
                    "max_impact": { "type": "number" },
                    "ray_count": { "type": "integer", "minimum": 3, "maximum": 33, "default": 15 },
                    "z_plane": { "type": "number", "default": 0.0 },
                    "include_samples": { "type": "boolean", "default": false },
                    "include_image": { "type": "boolean", "default": true },
                    "output_path": { "type": "string" }
                }))
            }
        },
        {
            "name": "diff_oracle",
            "description": "Compare the warm f32 GPU column against the double-precision f64 CPU oracle pixel-by-pixel over the scene's spacetime and numbered-grid validation sky, returning displacement stats, class flips, acceptance verdict, and a displacement heatmap PNG.",
            "inputSchema": {
                "type": "object",
                "properties": merge_props(json!({
                    "include_image": { "type": "boolean", "default": true },
                    "heatmap_path": { "type": "string" }
                }))
            }
        },
        {
            "name": "get_scene_preset",
            "description": "Return the full JSON of a bundled starter or demo scene preset (optionally with patches applied).",
            "inputSchema": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": {
                        "type": "string",
                        "description": format!("Preset name: {presets_list}.")
                    },
                    "patches": {
                        "description": "Optional dotted-path patches to apply to the preset JSON."
                    }
                }
            }
        },
        {
            "name": "list_presets",
            "description": "List all available bundled starter and demo scene presets with descriptions.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "get_scene_schema",
            "description": "Return the complete machine-readable warp-sim scene JSON schema, entity constraints, honesty labels, GR overlay fields, and patch syntax.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "server_status",
            "description": "Inspect GPU adapter status, warm compiled shader pipelines, cached terrains, and render latency stats; optionally pre-compile shader pipelines via `warmup`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "probe_gpu": { "type": "boolean", "default": true },
                    "warmup": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["stars", "desert", "voyage", "voyage_outside", "lattice", "wormhole", "wormhole_to_hole", "black_bounce"] }
                    }
                }
            }
        }
    ])
}

fn prompt_definitions() -> Value {
    json!([
        {
            "name": "uap-metric-exploration",
            "description": "Step-by-step workflow for tinkering with flat-slice warp metrics to approach a UAP sighting description.",
            "arguments": [
                {
                    "name": "sighting_description",
                    "description": "Optical appearance of the UAP sighting to match.",
                    "required": false
                }
            ]
        },
        {
            "name": "lazar-s4-visibility-test",
            "description": "Test Bob Lazar's S4 underside-invisibility vs side-visibility claims across multi-lobe warp configurations.",
            "arguments": [
                {
                    "name": "preset",
                    "description": "Base scene preset (default: papoose).",
                    "required": false
                }
            ]
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::EngineConfig;
    use std::io::Cursor;

    fn test_server() -> McpServer {
        McpServer::new(Arc::new(Engine::new(EngineConfig {
            no_gpu: true,
            ..Default::default()
        })))
    }

    #[test]
    fn stdio_protocol_round_trip_and_typed_arg_validation() {
        let server = test_server();
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"warp-sim://schema/scene"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"validate_scene","arguments":{"preset":"minkowski"}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"render_scene","arguments":{"preset":"minkowski","mode":"oracle","width":12,"height":8,"include_probes":true,"include_image":true}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"render_scene","arguments":{"preset":"minkowski","width":"bad_type"}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"get_scene_schema","arguments":{}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"list_presets","arguments":{}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":10,"method":"prompts/list"}"#,
            "\n"
        );
        let mut out = Vec::new();
        server.serve_io(Cursor::new(input), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 10);
        assert_eq!(lines[0]["result"]["serverInfo"]["name"], "warp-sim");
        assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 11);

        // render_scene with include_probes:true actually emits oracle_probes array + image
        assert_eq!(lines[5]["result"]["isError"], false);
        let summary: Value =
            serde_json::from_str(lines[5]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(summary["oracle_probes"].as_array().unwrap().len(), 257);
        assert_eq!(lines[5]["result"]["content"][1]["type"], "image");

        // Wrong-typed argument must return isError: true, not be silently ignored.
        assert_eq!(lines[6]["result"]["isError"], true);

        // get_scene_schema and list_presets work as tools too.
        assert_eq!(lines[7]["result"]["isError"], false);
        assert_eq!(lines[8]["result"]["isError"], false);
        assert_eq!(lines[9]["result"]["prompts"].as_array().unwrap().len(), 2);
    }

    // An agent that misspells an argument or sends one out of range must get
    // a visible tool error rather than a render with the argument silently
    // dropped; protocol-level mistakes must get the JSON-RPC error codes MCP
    // clients branch on, and notifications must stay unanswered.
    // Value: protects=typos, wrong types, out-of-range args give isError; JSON-RPC codes -32700/-32600/-32601/-32602; fails_when=deny_unknown_fields lost under flatten or range check dropped; why_new=only a wrong-typed width was tested; seam=none; no_claim=JSON Schema enforcement by clients
    #[test]
    fn rejects_unknown_and_out_of_range_tool_args_and_maps_jsonrpc_errors() {
        let server = test_server();
        let call = |name: &str, args: Value| {
            server
                .handle_message(&json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": { "name": name, "arguments": args },
                }))
                .unwrap()
        };
        let tool_error = |name: &str, args: Value| {
            let resp = call(name, args.clone());
            assert_eq!(resp["result"]["isError"], true, "{name} {args}: {resp}");
            resp["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_owned()
        };

        // Misspelled field next to the flattened scene arguments.
        let typo = tool_error(
            "render_scene",
            json!({ "preset": "minkowski", "mode": "oracle", "widht": 8 }),
        );
        assert!(typo.contains("widht"), "{typo}");
        tool_error("list_presets", json!({ "verbose": true }));
        tool_error(
            "get_scene_preset",
            json!({ "name": "minkowski", "patch": {} }),
        );
        // Out-of-range and wrong-typed values.
        tool_error(
            "render_scene",
            json!({ "preset": "minkowski", "mode": "oracle", "samples": 0 }),
        );
        tool_error(
            "render_scene",
            json!({ "preset": "minkowski", "mode": "oracle", "samples": 65 }),
        );
        tool_error(
            "render_scene",
            json!({ "preset": "minkowski", "mode": "sideways" }),
        );
        tool_error(
            "render_batch",
            json!({ "preset": "minkowski", "mode": "oracle", "contact_sheet_columns": 0,
                    "variants": [{ "label": "a" }] }),
        );
        tool_error(
            "render_batch",
            json!({ "preset": "minkowski", "variants": "not-a-list" }),
        );
        tool_error("validate_scene", json!({}));
        tool_error(
            "validate_scene",
            json!({ "preset": "minkowski", "scene_json": {} }),
        );
        tool_error("server_status", json!({ "warmup": ["shaders"] }));
        tool_error(
            "render_slice",
            json!({ "preset": "warp-bubble", "field": "curvature" }),
        );

        // Protocol errors.
        let unknown_tool = call("teleport", json!({}));
        assert_eq!(unknown_tool["error"]["code"], -32602, "{unknown_tool}");
        let parse = server.handle_json_str("{not json").unwrap();
        assert_eq!(parse["error"]["code"], -32700);
        assert_eq!(parse["id"], Value::Null);
        let empty_batch = server.handle_json_str("[]").unwrap();
        assert_eq!(empty_batch["error"]["code"], -32600);
        let no_method = server
            .handle_message(&json!({ "jsonrpc": "2.0", "id": 4 }))
            .unwrap();
        assert_eq!(no_method["error"]["code"], -32600);
        assert_eq!(no_method["id"], 4);
        let unknown_method = server
            .handle_message(&json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/run" }))
            .unwrap();
        assert_eq!(unknown_method["error"]["code"], -32601);

        // Notifications (no id) get no response, alone or in a batch; a batch
        // answers only its requests.
        assert!(
            server
                .handle_json_str(r#"{"jsonrpc":"2.0","method":"ping"}"#)
                .is_none()
        );
        assert!(
            server
                .handle_json_str(r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#)
                .is_none()
        );
        let mixed = server
            .handle_json_str(
                r#"[{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":9,"method":"ping"}]"#,
            )
            .unwrap();
        assert_eq!(mixed.as_array().unwrap().len(), 1);
        assert_eq!(mixed[0]["id"], 9);
    }
}
