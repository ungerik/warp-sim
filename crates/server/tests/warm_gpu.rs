//! Local GPU integration tests verifying persistent warm shader pipelines and
//! cached terrains inside [`server::Engine`] and [`server::McpServer`].
//!
//! Local only (decision D7 B): `WARP_GPU_TESTS=1 cargo test -p server`.

use std::sync::Arc;

use serde_json::{Value, json};
use server::{
    BatchRequest, BatchVariant, CameraOverride, Engine, EngineConfig, McpServer, RenderMode,
    RenderRequest, SceneInput, WarmupTarget,
};

#[test]
fn warm_engine_and_mcp_reuse_compiled_shaders_and_terrains() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }

    let engine = Arc::new(Engine::new(EngineConfig::default()));
    let warmed = engine.warmup(&[WarmupTarget::Desert]).unwrap();
    assert_eq!(warmed.len(), 1);
    let cold_ms = warmed[0].1;

    // First real Papoose render hits the warm desert pipeline and caches the USGS terrain.
    let first = engine
        .render_scene(&RenderRequest {
            input: SceneInput {
                preset: Some("papoose".to_owned()),
                camera: CameraOverride {
                    width: Some(160),
                    height: Some(90),
                    ..Default::default()
                },
                ..Default::default()
            },
            mode: RenderMode::GpuOnly,
            samples: Some(1),
            compare_flat: false,
            include_probes: false,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(first.pipeline_was_warm, Some(true));
    assert_eq!(first.gpu_diagnostics.as_ref().unwrap().failure_pixels, 0);

    // Second render reuses BOTH the warm shader pipeline and cached USGS terrain.
    let mut patches = server::PatchList::new();
    patches.push("entities[bubble].clock_rate", json!(0.6));
    let second = engine
        .render_scene(&RenderRequest {
            input: SceneInput {
                preset: Some("papoose".to_owned()),
                patches,
                camera: CameraOverride {
                    width: Some(160),
                    height: Some(90),
                    ..Default::default()
                },
                ..Default::default()
            },
            mode: RenderMode::GpuOnly,
            samples: Some(1),
            compare_flat: true,
            include_probes: false,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(second.pipeline_was_warm, Some(true));
    assert_eq!(second.gpu_diagnostics.as_ref().unwrap().failure_pixels, 0);

    let status = engine.status(false);
    assert!(status.gpu_available);
    assert!(status.warm_pipelines.contains(&WarmupTarget::Desert));
    assert!(status.cached_terrains >= 1);
    eprintln!(
        "desert warmup={cold_ms:.1} ms, first papoose={:.1} ms, warm papoose={:.1} ms, avg_warm={:?}",
        first.elapsed_ms, second.elapsed_ms, status.avg_warm_render_ms
    );

    // Batch sweep over the same warm engine produces a valid contact sheet.
    let batch = engine
        .render_batch(&BatchRequest {
            base: SceneInput {
                preset: Some("papoose".to_owned()),
                camera: CameraOverride {
                    width: Some(128),
                    height: Some(72),
                    ..Default::default()
                },
                ..Default::default()
            },
            mode: RenderMode::GpuOnly,
            samples: Some(1),
            compare_flat: false,
            contact_sheet: true,
            variants: vec![
                BatchVariant {
                    label: "c=0.3".to_owned(),
                    patches: [("entities[bubble].clock_rate".to_owned(), json!(0.3))]
                        .into_iter()
                        .collect(),
                    ..Default::default()
                },
                BatchVariant {
                    label: "c=1.0".to_owned(),
                    patches: [("entities[bubble].clock_rate".to_owned(), json!(1.0))]
                        .into_iter()
                        .collect(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(batch.variants.len(), 2);
    assert!(
        batch
            .variants
            .iter()
            .all(|v| v.pipeline_was_warm == Some(true))
    );
    assert!(batch.contact_sheet_png.is_some());

    // MCP `render_scene` tool uses the exact same warm engine and returns an inline PNG.
    let mcp = McpServer::new(Arc::clone(&engine));
    let resp = mcp
        .handle_message(&json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "render_scene",
                "arguments": {
                    "preset": "papoose",
                    "width": 128,
                    "height": 72,
                    "samples": 1,
                    "patches": { "entities[bubble].shape": "heart" }
                }
            }
        }))
        .unwrap();
    assert_eq!(resp["result"]["isError"], false);
    let summary: Value =
        serde_json::from_str(resp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(summary["pipeline_was_warm"], true);
    assert_eq!(resp["result"]["content"][1]["type"], "image");
    assert_eq!(resp["result"]["content"][1]["mimeType"], "image/png");
}

#[test]
fn diff_oracle_accepts_accretion_disk_scene() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }

    let engine = Engine::new(EngineConfig::default());
    let out = engine
        .diff_oracle(&SceneInput {
            preset: Some("interstellar-physics".to_owned()),
            camera: CameraOverride {
                width: Some(160),
                height: Some(90),
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
    let c = &out.comparison;
    assert!(c.accepted(), "diff_oracle rejected disk scene: {c:?}");
    assert!(c.disk_pixels > 0, "expected DISK pixels in diff_oracle");
    assert_eq!(c.flips.judged, 0, "unexpected judged flips: {:?}", c.flips);
    let jd = c.judged.disk.as_ref().expect("judged disk crossing stats");
    assert!(
        jd.crossing_max_rel < diff::acceptance::DISK_CROSSING_LINE_REL,
        "crossing error {jd:?}"
    );
}
