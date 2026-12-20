//! Agent-oriented CLI subcommands (`batch`, `inspect`, `diff`, `schema`,
//! `preset`, `mcp`) and the fast/patched `render` & `validate` paths backed by
//! [`server::Engine`].

use std::fs;
use std::io::{self, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::Args;
use serde_json::{Value, json};
use server::analysis::{
    compute_bounds, compute_slice, inspect_physics, parse_overlay_field, parse_slice_plane,
    trace_geodesics,
};
use server::io_util::{strip_utf8_bom, write_atomic_durable};
use server::{
    BatchRequest, CameraOverride, Engine, EngineConfig, EngineError, McpServer, PatchList,
    RenderMode, RenderRequest, SceneInput, WarmupTarget, apply_patches, list_presets, load_preset,
    parse_set_arg, parse_vec3, round2, scene_schema_json, sibling_with_suffix,
};

use crate::adapter::NO_ADAPTER;
use crate::error::CliError;
use crate::files;
use crate::output::{self, DumpHeader};
use crate::render_cmd::{Env, RenderArgs};
use crate::report::{Reporter, shown};

/// Classification of a CLI scene argument (`-`, `preset:<name>`, or a file path).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneSource<'a> {
    Stdin,
    Preset(&'a str),
    File(&'a Path),
}

impl<'a> SceneSource<'a> {
    pub fn classify(path: &'a Path) -> Self {
        match path.to_str() {
            Some("-") => Self::Stdin,
            Some(s) if s.starts_with("preset:") => Self::Preset(&s["preset:".len()..]),
            _ => Self::File(path),
        }
    }

    pub fn is_virtual(&self) -> bool {
        !matches!(self, Self::File(_))
    }
}

/// Shared scene-override options accepted by `validate`, `inspect`, `diff`, and
/// the fast `render` path.
#[derive(Args, Clone, Debug, Default)]
pub struct SceneOverrides {
    /// Patch a scene field before validation (`PATH=VALUE`, repeatable; e.g.
    /// `--set entities[bubble].clock_rate=0.25`). Applied in CLI order.
    #[arg(long = "set", value_name = "PATH=VALUE")]
    pub set: Vec<String>,
    /// Override camera image width in pixels.
    #[arg(long, value_name = "PIXELS")]
    pub width: Option<u32>,
    /// Override camera image height in pixels.
    #[arg(long, value_name = "PIXELS")]
    pub height: Option<u32>,
    /// Override camera position (`x,y,z`).
    #[arg(long, value_name = "X,Y,Z", value_parser = parse_vec3)]
    pub camera_pos: Option<[f64; 3]>,
    /// Override camera look-at point (`x,y,z`).
    #[arg(long, value_name = "X,Y,Z", value_parser = parse_vec3)]
    pub camera_look_at: Option<[f64; 3]>,
    /// Override camera up vector (`x,y,z`).
    #[arg(long, value_name = "X,Y,Z", value_parser = parse_vec3)]
    pub camera_up: Option<[f64; 3]>,
    /// Override camera vertical field of view in degrees.
    #[arg(long, value_name = "DEG")]
    pub fov: Option<f64>,
    /// Directory containing Papoose terrain assets (`<hash>.png`).
    #[arg(long, value_name = "DIR")]
    pub assets_dir: Option<PathBuf>,
}

impl SceneOverrides {
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
            && self.width.is_none()
            && self.height.is_none()
            && self.camera_pos.is_none()
            && self.camera_look_at.is_none()
            && self.camera_up.is_none()
            && self.fov.is_none()
            && self.assets_dir.is_none()
    }
}

/// Arguments for `warp-sim validate`.
#[derive(Args, Clone, Debug)]
pub struct ValidateArgs {
    /// Scene file (JSON, `-` for stdin, or `preset:<name>`).
    pub scene: PathBuf,
    #[command(flatten)]
    pub overrides: SceneOverrides,
    /// Emit a structured JSON validation report on stdout.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `warp-sim batch`.
#[derive(Args, Clone, Debug)]
pub struct BatchArgs {
    /// Batch specification JSON file (or `-` for stdin).
    pub spec: PathBuf,
    /// Directory to write individual variant PNGs.
    #[arg(long, value_name = "DIR")]
    pub output_dir: Option<PathBuf>,
    /// Write a labelled contact sheet PNG of all variants.
    #[arg(long, value_name = "PNG")]
    pub contact_sheet: Option<PathBuf>,
    /// Columns in the contact sheet grid.
    #[arg(long, value_name = "N")]
    pub columns: Option<u32>,
    /// Override camera width for all variants.
    #[arg(long, value_name = "PIXELS")]
    pub width: Option<u32>,
    /// Override camera height for all variants.
    #[arg(long, value_name = "PIXELS")]
    pub height: Option<u32>,
    /// Override AA sample count on desert/voyage GPU scenes.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=64))]
    pub samples: Option<u32>,
    /// Measure flat-space baseline hull pixels to report
    /// `hull_visible_fraction_vs_flat`.
    #[arg(long)]
    pub compare_flat: bool,
    /// Render variants with the CPU f64 oracle instead of the GPU column.
    #[arg(long)]
    pub oracle_only: bool,
}

/// Arguments for `warp-sim inspect`.
#[derive(Args, Clone, Debug)]
pub struct InspectArgs {
    /// Scene file (JSON, `-` for stdin, or `preset:<name>`).
    pub scene: PathBuf,
    #[command(flatten)]
    pub overrides: SceneOverrides,
    /// Half-width of the 3D sampling cube (auto-inferred if omitted).
    #[arg(long, value_name = "L")]
    pub half_extent: Option<f64>,
    /// Samples per axis of the Mode A 3D cube (5..=19).
    #[arg(long, default_value_t = 9)]
    pub grid_n: usize,
    /// Optional 2D pure-GR scalar slice field (`clock_rate`, `wec_min_margin`,
    /// `shift_speed`, `kretschmann`, `lapse`, ...).
    #[arg(long, value_name = "FIELD")]
    pub slice: Option<String>,
    /// Coordinate plane for `--slice` or `--bounds` (`xy`, `xz`, `yz`).
    #[arg(long, default_value = "xy")]
    pub plane: String,
    /// Plane offset along the normal axis.
    #[arg(long, default_value_t = 0.0)]
    pub offset: f64,
    /// Grid resolution per side for `--slice` (8..=256).
    #[arg(long, default_value_t = 64)]
    pub size: u32,
    /// Write the colourmapped 2D slice visualisation to this PNG path.
    #[arg(long, value_name = "PNG")]
    pub slice_png: Option<PathBuf>,
    /// Include the coarse `BoundsGrid` 2D slice.
    #[arg(long)]
    pub bounds: bool,
    /// Trace an equatorial null geodesic bundle and timelike test-particle rakes.
    #[arg(long)]
    pub geodesics: bool,
    /// Maximum impact parameter for `--geodesics`.
    #[arg(long, value_name = "B")]
    pub max_impact: Option<f64>,
    /// Number of null rays in the bundle (3..=33).
    #[arg(long, default_value_t = 15)]
    pub ray_count: usize,
    /// Z plane for the geodesic bundle.
    #[arg(long, default_value_t = 0.0)]
    pub z_plane: f64,
    /// Include full trajectory point arrays in JSON output.
    #[arg(long)]
    pub include_samples: bool,
    /// Write the 2D geodesic trajectory plot to this PNG path.
    #[arg(long, value_name = "PNG")]
    pub geodesics_png: Option<PathBuf>,
}

/// Arguments for `warp-sim diff`.
#[derive(Args, Clone, Debug)]
pub struct DiffArgs {
    /// Scene file (JSON, `-` for stdin, or `preset:<name>`).
    pub scene: PathBuf,
    #[command(flatten)]
    pub overrides: SceneOverrides,
    /// Write the pixel displacement heatmap to this PNG path.
    #[arg(long, value_name = "PNG")]
    pub heatmap: Option<PathBuf>,
}

/// Arguments for `warp-sim preset`.
#[derive(Args, Clone, Debug)]
pub struct PresetArgs {
    /// Preset name (omit to list all available presets as JSON).
    pub name: Option<String>,
    /// Optional `--set PATH=VALUE` patches applied to the printed preset JSON.
    #[arg(long = "set", value_name = "PATH=VALUE")]
    pub set: Vec<String>,
}

/// Arguments for `warp-sim mcp`.
#[derive(Args, Clone, Debug)]
pub struct McpArgs {
    /// Run as a local loopback-only unauthenticated Streamable HTTP MCP server
    /// on this address (e.g. `127.0.0.1:7337`) instead of stdio.
    #[arg(long, value_name = "HOST:PORT")]
    pub http: Option<SocketAddr>,
    /// Pre-compile WGSL shader pipelines on startup (comma-separated:
    /// `stars`, `desert`, `voyage`, or `all`).
    #[arg(long, value_name = "PIPELINES")]
    pub warmup: Option<String>,
    /// Explicit warp-sim repository root for presets and doc/research resources.
    #[arg(long, value_name = "DIR")]
    pub repo_root: Option<PathBuf>,
    /// Allow software GPU adapters (same as `WARP_SIM_SOFTWARE_GPU=1`).
    #[arg(long)]
    pub software_gpu: bool,
    /// Disable GPU completely (oracle-only MCP server).
    #[arg(long)]
    pub no_gpu: bool,
}

/// Returns true when `RenderArgs` uses any of the new fast/agent features and
/// should execute through [`run_fast_render`] instead of the legacy oracle-first
/// checkpoint pipeline.
pub fn uses_fast_render_path(args: &RenderArgs) -> bool {
    args.gpu_only
        || args.json
        || args.samples.is_some()
        || args.compare_flat
        || !args.overrides.is_empty()
        || SceneSource::classify(&args.scene).is_virtual()
}

/// Executes `warp-sim render` via [`server::Engine`] when agent/GPU-only flags
/// are requested, preserving output locking, atomic durable writes, standard
/// probe-dump formatting, exit codes, and honesty-layer notices.
pub fn run_fast_render(args: &RenderArgs, env: &Env, reporter: &Reporter) -> Result<(), CliError> {
    let png_path = resolve_png_path(args);
    validate_output_target("-o", &png_path)?;
    if let Some(p) = &args.probes {
        validate_output_target("--probes", p)?;
    }
    if let Some(parent) = png_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| CliError::io("creating", parent, err))?;
    }
    let _lock = files::lock_output(&png_path)
        .map_err(|err| CliError::io("locking", &png_path, err))?
        .ok_or_else(|| {
            CliError::Runtime(format!(
                "another warp-sim render is writing {}; wait for it to finish",
                shown(&png_path)
            ))
        })?;

    let engine = build_engine(env, false);
    let input = build_scene_input(&args.scene, &args.overrides)?;
    let mode = if args.gpu_only {
        RenderMode::GpuOnly
    } else if args.oracle_only {
        RenderMode::OracleOnly
    } else {
        RenderMode::Both
    };
    let beside_name = (mode == RenderMode::Both).then(|| {
        png_path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    });

    let out = engine
        .render_scene(&RenderRequest {
            input,
            mode,
            samples: args.samples,
            compare_flat: args.compare_flat,
            include_probes: args.probes.is_some(),
            tile_size: Some(args.tile_size),
            threads: args.threads,
            beside_name: beside_name.clone(),
        })
        .map_err(map_engine_err)?;

    let mut written_paths = Vec::new();
    match mode {
        RenderMode::GpuOnly => {
            let png = out
                .gpu_png
                .as_ref()
                .ok_or_else(|| CliError::Runtime("GPU render produced no image".to_owned()))?;
            files::write_durable(&png_path, png)
                .map_err(|err| CliError::io("writing", &png_path, err))?;
            written_paths.push(png_path.to_string_lossy().into_owned());
            if let (Some(probes_path), Some(probes), Some(settings)) =
                (&args.probes, &out.gpu_probes, &out.gpu_settings)
            {
                let header = DumpHeader {
                    revision: &out.revision,
                    scene_name: &out.label,
                    width: out.width,
                    height: out.height,
                    settings,
                    adapter: out.adapter.as_ref(),
                    beside: None,
                };
                let bytes = output::probe_dump_bytes(&header, probes)
                    .map_err(|e| CliError::runtime("encoding the GPU probe dump", e))?;
                write_atomic_durable(probes_path, &bytes).map_err(map_engine_err)?;
                written_paths.push(probes_path.to_string_lossy().into_owned());
            }
        }
        RenderMode::OracleOnly => {
            let png = out
                .oracle_png
                .as_ref()
                .ok_or_else(|| CliError::Runtime("oracle render produced no image".to_owned()))?;
            files::write_durable(&png_path, png)
                .map_err(|err| CliError::io("writing", &png_path, err))?;
            written_paths.push(png_path.to_string_lossy().into_owned());
            if let (Some(probes_path), Some(probes)) = (&args.probes, &out.oracle_probes) {
                let header = DumpHeader {
                    revision: &out.revision,
                    scene_name: &out.label,
                    width: out.width,
                    height: out.height,
                    settings: &out.oracle_settings,
                    adapter: None,
                    beside: None,
                };
                let bytes = output::probe_dump_bytes(&header, probes)
                    .map_err(|e| CliError::runtime("encoding the probe dump", e))?;
                write_atomic_durable(probes_path, &bytes).map_err(map_engine_err)?;
                written_paths.push(probes_path.to_string_lossy().into_owned());
            }
        }
        RenderMode::Both => {
            if let Some(oracle_png) = &out.oracle_png {
                files::write_durable(&png_path, oracle_png)
                    .map_err(|err| CliError::io("writing", &png_path, err))?;
                written_paths.push(png_path.to_string_lossy().into_owned());
            }
            if let (Some(probes_path), Some(probes)) = (&args.probes, &out.oracle_probes) {
                let header = DumpHeader {
                    revision: &out.revision,
                    scene_name: &out.label,
                    width: out.width,
                    height: out.height,
                    settings: &out.oracle_settings,
                    adapter: None,
                    beside: None,
                };
                let bytes = output::probe_dump_bytes(&header, probes)
                    .map_err(|e| CliError::runtime("encoding the probe dump", e))?;
                write_atomic_durable(probes_path, &bytes).map_err(map_engine_err)?;
                written_paths.push(probes_path.to_string_lossy().into_owned());
            }
            if let Some(gpu_png) = &out.gpu_png {
                let gpu_path = sibling_with_suffix(&png_path, ".gpu.png");
                files::write_durable(&gpu_path, gpu_png)
                    .map_err(|err| CliError::io("writing", &gpu_path, err))?;
                written_paths.push(gpu_path.to_string_lossy().into_owned());
                if let (Some(_), Some(probes), Some(settings)) =
                    (&args.probes, &out.gpu_probes, &out.gpu_settings)
                {
                    let gpu_probes_path = sibling_with_suffix(&png_path, ".gpu.probes.json");
                    let header = DumpHeader {
                        revision: &out.revision,
                        scene_name: &out.label,
                        width: out.width,
                        height: out.height,
                        settings,
                        adapter: out.adapter.as_ref(),
                        beside: beside_name.as_deref(),
                    };
                    let bytes = output::probe_dump_bytes(&header, probes)
                        .map_err(|e| CliError::runtime("encoding the GPU probe dump", e))?;
                    write_atomic_durable(&gpu_probes_path, &bytes).map_err(map_engine_err)?;
                    written_paths.push(gpu_probes_path.to_string_lossy().into_owned());
                }
            }
        }
    }

    if args.json {
        let payload = json!({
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
        write_json_stdout(&payload)?;
    } else {
        reporter.line(format_args!(
            "scene {}, revision {}, {}x{} ({:.1} ms)",
            out.label, out.revision, out.width, out.height, out.elapsed_ms
        ));
        if !out.honesty.gpu_only_layers.is_empty() {
            reporter.line(format_args!(
                "GPU-only layers: {}",
                out.honesty.gpu_only_layers.join(", ")
            ));
        }
        if !out.honesty.active_non_gr_layers.is_empty() {
            reporter.line(format_args!(
                "non-GR layers active: {}",
                out.honesty.active_non_gr_layers.join(", ")
            ));
        }
        if out.gpu_no_adapter {
            reporter.line(NO_ADAPTER);
        } else if let Some(warn) = &out.gpu_warning {
            reporter.line(format_args!("GPU unavailable ({warn}), oracle only"));
        }
        reporter.line(format_args!("wrote {}", written_paths.join(", ")));
    }
    Ok(())
}

/// Runs `warp-sim validate` when overrides, stdin, preset, or `--json` are used.
pub fn run_validate_extended(args: &ValidateArgs) -> Result<(), CliError> {
    let engine = Engine::new(EngineConfig {
        no_gpu: true,
        ..Default::default()
    });
    let input = build_scene_input(&args.scene, &args.overrides)?;
    let report = engine.validate(&input).map_err(map_engine_err)?;
    if args.json {
        write_json_stdout(&report)?;
    }
    if report.valid {
        if !args.json {
            let rev = report.revision.unwrap_or_default();
            writeln!(io::stdout().lock(), "{rev}")
                .map_err(|err| CliError::runtime("writing revision id to stdout", err))?;
        }
        Ok(())
    } else {
        Err(CliError::InvalidScene {
            file: args.scene.clone(),
            issues: report
                .issues
                .into_iter()
                .map(|i| scene::Issue {
                    path: i.path,
                    message: i.message,
                })
                .collect(),
        })
    }
}

/// Runs `warp-sim batch`.
pub fn run_batch(args: &BatchArgs, env: &Env) -> Result<(), CliError> {
    let raw = read_file_or_stdin(&args.spec)?;
    let mut req: BatchRequest = serde_json::from_str(&raw)
        .map_err(|e| CliError::Usage(format!("invalid batch JSON: {e}")))?;

    if let Some(dir) = &args.output_dir {
        req.output_dir = Some(dir.clone());
    }
    if let Some(sheet) = &args.contact_sheet {
        req.contact_sheet = true;
        req.contact_sheet_path = Some(sheet.clone());
    }
    if let Some(cols) = args.columns {
        if cols == 0 {
            return Err(CliError::Usage("--columns must be >= 1".to_owned()));
        }
        req.contact_sheet_columns = Some(cols);
    }
    if let Some(w) = args.width {
        req.base.camera.width = Some(w);
    }
    if let Some(h) = args.height {
        req.base.camera.height = Some(h);
    }
    if let Some(s) = args.samples {
        req.samples = Some(s);
    }
    if args.compare_flat {
        req.compare_flat = true;
    }
    if args.oracle_only {
        req.mode = RenderMode::OracleOnly;
    }

    let engine = build_engine(env, args.oracle_only);
    let out = engine.render_batch(&req).map_err(map_engine_err)?;
    let summary = json!({
        "total_elapsed_ms": round2(out.total_elapsed_ms),
        "failed_count": out.failed_count,
        "adapter": out.adapter,
        "contact_sheet_path": req.contact_sheet_path.map(|p| p.to_string_lossy().into_owned()),
        "contact_sheet_size": out.contact_sheet_png.as_ref().map(|(w, h, _)| [*w, *h]),
        "variants": out.variants,
    });
    write_json_stdout(&summary)?;
    if out.failed_count > 0 {
        return Err(CliError::Runtime(format!(
            "{} of {} batch variant(s) failed",
            out.failed_count,
            out.variants.len()
        )));
    }
    Ok(())
}

/// Runs `warp-sim inspect`.
pub fn run_inspect(args: &InspectArgs) -> Result<(), CliError> {
    let engine = Engine::new(EngineConfig {
        no_gpu: true,
        ..Default::default()
    });
    let input = build_scene_input(&args.scene, &args.overrides)?;
    let resolved = engine.resolve_scene(&input).map_err(map_engine_err)?;
    let rev = resolved.revision.to_string();

    let physics = inspect_physics(&resolved.scene, &rev, args.half_extent, args.grid_n)
        .map_err(map_engine_err)?;
    let mut payload =
        serde_json::to_value(&physics).map_err(|e| CliError::runtime("serializing physics", e))?;
    payload["honesty"] = serde_json::to_value(&resolved.honesty)
        .map_err(|e| CliError::runtime("serializing honesty", e))?;

    let plane = parse_slice_plane(&args.plane).map_err(map_engine_err)?;
    if let Some(field_name) = &args.slice {
        let field = parse_overlay_field(field_name).map_err(map_engine_err)?;
        let res = compute_slice(
            &resolved.scene,
            field,
            plane,
            args.offset,
            args.half_extent,
            args.size,
        )
        .map_err(map_engine_err)?;
        if let Some(png_path) = &args.slice_png {
            write_atomic_durable(png_path, &res.png_bytes).map_err(map_engine_err)?;
        }
        payload["slice"] = json!({
            "field": res.overlay.field,
            "title": res.overlay.title,
            "formula": res.overlay.formula,
            "units": res.overlay.units,
            "plane": res.overlay.plane,
            "offset": res.overlay.offset,
            "half_extent": res.overlay.half_extent,
            "grid_size": [res.overlay.width, res.overlay.height],
            "min_value": res.overlay.min,
            "max_value": res.overlay.max,
            "abs_p95": res.overlay.abs_p95,
            "negative_fraction": res.overlay.negative_fraction,
            "slice_png": args.slice_png.as_ref().map(|p| p.to_string_lossy().into_owned()),
        });
    }

    if args.bounds {
        let bounds = compute_bounds(&resolved.scene, plane, args.offset, args.half_extent, 10)
            .map_err(map_engine_err)?;
        payload["bounds"] = serde_json::to_value(&bounds)
            .map_err(|e| CliError::runtime("serializing bounds", e))?;
    }

    if args.geodesics || args.geodesics_png.is_some() {
        let geo = trace_geodesics(
            &resolved.scene,
            &rev,
            args.max_impact,
            args.ray_count,
            args.z_plane,
            args.include_samples,
        )
        .map_err(map_engine_err)?;
        if let Some(png_path) = &args.geodesics_png {
            write_atomic_durable(png_path, &geo.plot_png).map_err(map_engine_err)?;
        }
        payload["geodesics"] = serde_json::to_value(&geo.report)
            .map_err(|e| CliError::runtime("serializing geodesics", e))?;
        if let Some(png_path) = &args.geodesics_png {
            payload["geodesics_png"] = json!(png_path.to_string_lossy());
        }
    }

    write_json_stdout(&payload)
}

/// Runs `warp-sim diff`.
pub fn run_diff(args: &DiffArgs, env: &Env) -> Result<(), CliError> {
    let engine = build_engine(env, false);
    let input = build_scene_input(&args.scene, &args.overrides)?;
    let out = engine.diff_oracle(&input).map_err(map_engine_err)?;
    if let Some(path) = &args.heatmap {
        write_atomic_durable(path, &out.heatmap_png).map_err(map_engine_err)?;
    }
    let payload = json!({
        "revision": out.revision.to_string(),
        "width": out.width,
        "height": out.height,
        "accepted": out.accepted,
        "note": out.note,
        "gpu_elapsed_ms": round2(out.gpu_elapsed_ms),
        "oracle_elapsed_ms": round2(out.oracle_elapsed_ms),
        "adapter": out.adapter,
        "heatmap_path": args.heatmap.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "comparison": out.comparison,
    });
    write_json_stdout(&payload)
}

/// Runs `warp-sim schema`.
pub fn run_schema() -> Result<(), CliError> {
    write_json_stdout(&scene_schema_json())
}

/// Runs `warp-sim preset`.
pub fn run_preset(args: &PresetArgs) -> Result<(), CliError> {
    match &args.name {
        None => {
            let presets = list_presets(None);
            write_json_stdout(&presets)
        }
        Some(name) => {
            let (_, text) = load_preset(name, None).map_err(map_engine_err)?;
            if args.set.is_empty() {
                let mut stdout = io::stdout().lock();
                stdout
                    .write_all(text.as_bytes())
                    .map_err(|e| CliError::runtime("writing preset JSON", e))?;
                if !text.ends_with('\n') {
                    stdout
                        .write_all(b"\n")
                        .map_err(|e| CliError::runtime("writing newline", e))?;
                }
                Ok(())
            } else {
                let mut val: Value = serde_json::from_str(&text)
                    .map_err(|e| CliError::runtime("parsing preset JSON", e))?;
                let patches = parse_patches(&args.set)?;
                apply_patches(&mut val, &patches).map_err(map_engine_err)?;
                write_json_stdout(&val)
            }
        }
    }
}

/// Runs `warp-sim mcp`.
pub fn run_mcp(args: &McpArgs, env: &Env, reporter: &Reporter) -> Result<(), CliError> {
    let config = EngineConfig {
        repo_root: args.repo_root.clone(),
        allow_software_gpu: args.software_gpu || env.software_gpu,
        no_gpu: args.no_gpu || env.no_adapter,
    };
    let engine = Arc::new(Engine::new(config));

    if let Some(spec) = &args.warmup {
        let targets = parse_warmup_targets(spec)?;
        if !targets.is_empty() {
            reporter.line(format_args!(
                "warming up GPU shader pipelines: {targets:?}..."
            ));
            match engine.warmup(&targets) {
                Ok(times) => {
                    for (t, ms) in times {
                        reporter.line(format_args!("warmed {t:?} in {ms:.1} ms"));
                    }
                }
                Err(err) => {
                    reporter.line(format_args!("warning: warmup failed ({err})"));
                }
            }
        }
    }

    let server = McpServer::new(engine);
    if let Some(addr) = args.http {
        reporter.line(format_args!(
            "warp-sim MCP HTTP server listening on http://{addr}/mcp (loopback-only, no auth; GET /health for status)"
        ));
        server
            .run_http(addr)
            .map_err(|e| CliError::runtime("running MCP HTTP server", e))
    } else {
        server
            .run_stdio()
            .map_err(|e| CliError::runtime("running MCP stdio server", e))
    }
}

fn build_engine(env: &Env, no_gpu: bool) -> Engine {
    Engine::new(EngineConfig {
        repo_root: None,
        allow_software_gpu: env.software_gpu,
        no_gpu: no_gpu || env.no_adapter,
    })
}

fn resolve_png_path(args: &RenderArgs) -> PathBuf {
    args.output.clone().unwrap_or_else(|| {
        let stem = match SceneSource::classify(&args.scene) {
            SceneSource::Stdin => "render".to_owned(),
            SceneSource::Preset(name) => name.to_owned(),
            SceneSource::File(p) => p
                .file_stem()
                .map_or_else(|| "render".to_owned(), |s| s.to_string_lossy().into_owned()),
        };
        PathBuf::from(format!("{stem}.png"))
    })
}

fn validate_output_target(option: &str, path: &Path) -> Result<(), CliError> {
    let raw = path.as_os_str().to_string_lossy();
    let last = raw.rsplit(std::path::is_separator).next().unwrap_or("");
    if matches!(last, "" | "." | "..") || path.is_dir() {
        return Err(CliError::Usage(format!(
            "{option} {} must name a file, not a directory",
            shown(path)
        )));
    }
    if fs::metadata(path).is_ok_and(|meta| !meta.is_file()) {
        return Err(CliError::Usage(format!(
            "{option} {} exists and is not a regular file",
            shown(path)
        )));
    }
    Ok(())
}

fn build_scene_input(path: &Path, overrides: &SceneOverrides) -> Result<SceneInput, CliError> {
    let patches = parse_patches(&overrides.set)?;
    let camera = CameraOverride {
        time: None,
        position: overrides.camera_pos,
        look_at: overrides.camera_look_at,
        up: overrides.camera_up,
        vertical_fov_deg: overrides.fov,
        width: overrides.width,
        height: overrides.height,
    };

    let (preset, scene_path, scene_json) = match SceneSource::classify(path) {
        SceneSource::Stdin => {
            let mut text = String::new();
            io::stdin()
                .read_to_string(&mut text)
                .map_err(|e| CliError::runtime("reading scene from stdin", e))?;
            (None, None, Some(Value::String(strip_utf8_bom(text))))
        }
        SceneSource::Preset(name) => (Some(name.to_owned()), None, None),
        SceneSource::File(file) => (None, Some(file.to_path_buf()), None),
    };

    Ok(SceneInput {
        preset,
        scene_path,
        scene_json,
        assets_dir: overrides.assets_dir.clone(),
        patches,
        camera,
    })
}

fn parse_patches(specs: &[String]) -> Result<PatchList, CliError> {
    let mut list = PatchList::new();
    for spec in specs {
        let (k, v) = parse_set_arg(spec).map_err(map_engine_err)?;
        list.push(k, v);
    }
    Ok(list)
}

fn parse_warmup_targets(spec: &str) -> Result<Vec<WarmupTarget>, CliError> {
    let mut out = Vec::new();
    for token in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if token.eq_ignore_ascii_case("all") {
            return Ok(vec![
                WarmupTarget::Stars,
                WarmupTarget::Desert,
                WarmupTarget::Voyage,
            ]);
        }
        out.push(WarmupTarget::parse(token).map_err(map_engine_err)?);
    }
    Ok(out)
}

fn read_file_or_stdin(path: &Path) -> Result<String, CliError> {
    if matches!(SceneSource::classify(path), SceneSource::Stdin) {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| CliError::runtime("reading stdin", e))?;
        Ok(strip_utf8_bom(text))
    } else {
        fs::read_to_string(path)
            .map(strip_utf8_bom)
            .map_err(|e| CliError::io("reading", path, e))
    }
}

fn write_json_stdout<T: serde::Serialize>(value: &T) -> Result<(), CliError> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|e| CliError::runtime("serializing JSON output", e))?;
    text.push('\n');
    io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(|e| CliError::runtime("writing JSON to stdout", e))
}

fn map_engine_err(err: EngineError) -> CliError {
    match err {
        EngineError::InvalidScene { file, issues } => CliError::InvalidScene { file, issues },
        EngineError::Usage(msg) => CliError::Usage(msg),
        EngineError::Io {
            action,
            path,
            detail,
        } => CliError::io(action, &path, detail),
        EngineError::NoGpuAdapter => CliError::Runtime(NO_ADAPTER.to_owned()),
        EngineError::GpuUnavailable(msg) | EngineError::Runtime(msg) => CliError::Runtime(msg),
    }
}
