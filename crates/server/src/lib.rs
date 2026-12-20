//! Shared warm rendering engine, pure-GR physics inspection, optical
//! diagnostics, and local zero-auth MCP server for `warp-sim`.
//!
//! Uses the exact same crates (`scene`, `metric`, `geodesic`, `oracle`,
//! `render`, `diff`, `layers`) as the CLI — no separate physics or shading
//! logic. Keeps one GPU `Renderer` (with its `OnceLock`-cached WGSL compute
//! pipelines and atmosphere LUTs) and a bounded LRU `TerrainCache` alive across
//! calls so AI agents can iterate on warp metrics without paying shader
//! compilation or terrain reload overhead on every tool run.

pub mod analysis;
pub mod diagnostics;
pub mod engine;
pub mod error;
pub mod http;
pub mod image_io;
pub mod io_util;
pub mod mcp;
pub mod patch;
pub mod presets;
pub mod resources;

pub use engine::{
    BatchOutput, BatchRequest, BatchVariant, BatchVariantReport, DiffOutput, Engine, EngineConfig,
    EngineStatus, RenderMode, RenderOutput, RenderRequest, ResolvedScene, SceneInput,
    ValidationIssue, ValidationReport, WarmupTarget, format_adapter, round2, sibling_with_suffix,
};
pub use error::EngineError;
pub use mcp::McpServer;
pub use patch::{
    CameraOverride, MAX_GPU_COLUMN_PIXELS, PatchList, apply_camera_override, apply_patch,
    apply_patches, parse_set_arg, parse_vec3,
};
pub use presets::{
    PRESET_ENTRIES, PresetInfo, find_repo_root, list_presets, load_preset, preset_names_csv,
    scene_schema_json,
};
