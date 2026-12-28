//! MCP information-source resources (`warp-sim://...` URIs) exposing the
//! scene schema, presets, live engine status, and repository documentation /
//! UAP research catalog.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::EngineError;
use crate::presets::{
    find_repo_root, list_presets, load_preset, preset_names_csv, scene_schema_json,
};

/// Descriptor of an MCP resource.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceDescriptor {
    pub uri: String,
    pub name: String,
    pub description: String,
    pub mime_type: String,
}

/// Descriptor of a parameterized MCP resource template.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceTemplate {
    pub uri_template: String,
    pub name: String,
    pub description: String,
    pub mime_type: String,
}

/// Content returned by `resources/read`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceContent {
    pub uri: String,
    pub mime_type: String,
    pub text: String,
}

/// Static repository docs & UAP research files exposed as MCP resources.
const DOC_RESOURCES: &[(&str, &str, &str, &str)] = &[
    (
        "warp-sim://docs/readme",
        "README",
        "Project overview, interactive demos, CLI usage, and controls.",
        "README.md",
    ),
    (
        "warp-sim://docs/agent-cli-mcp",
        "Agent CLI & Local MCP Guide",
        "Reference for agent-oriented CLI flags, batch sweeps, and the local MCP server.",
        "docs/agent-cli-mcp.md",
    ),
    (
        "warp-sim://docs/design",
        "Design Document",
        "Full warp-sim architecture, crate layout, observation target model, and milestones.",
        "docs/designs/warp-sim.md",
    ),
    (
        "warp-sim://docs/s4-demo",
        "S4 Hover Test Design",
        "Design of Demo 6 (Bob Lazar Sport Model over Papoose Lake S4 terrain and warp bubble).",
        "docs/designs/s4-demo.md",
    ),
    (
        "warp-sim://docs/validation",
        "Validation Evidence",
        "Accuracy evidence: GPU vs f64 oracle, Bruneton/Darwin/Gyoto/SymPy referees.",
        "docs/validation.md",
    ),
    (
        "warp-sim://docs/performance",
        "GPU Performance Notes",
        "GPU shader performance measurements, dispatch budgets, and profiling findings.",
        "docs/performance.md",
    ),
    (
        "warp-sim://research/lazar-s4-optical-claims",
        "Lazar S4 Optical Claims Catalog",
        "Structured catalog of optical claims from Bob Lazar S4 accounts (underside invisibility, heart-shaped bubble, Omicron/Delta modes, lensing, corona).",
        "docs/research/lazar-s4-optical-claims.md",
    ),
    (
        "warp-sim://research/s4-site-and-scene",
        "S4 Site and Scene Notes",
        "Papoose Lake topography, hangar door geometry, and scene dimensions.",
        "docs/research/s4-site-and-scene.md",
    ),
    (
        "warp-sim://research/puthoff-and-knuth-2019",
        "Puthoff & Knuth (2019) Analysis",
        "Research notes on spacetime metric engineering & UAP kinematics/observables.",
        "docs/research/puthoff-and-knuth-2019.md",
    ),
    (
        "warp-sim://research/quantum-limits",
        "Quantum Limits on Spacetime Engineering",
        "Formulas and thresholds for Mode A/B energy conditions, Hawking/Unruh temperatures, and quantum inequalities.",
        "docs/research/quantum-limits-on-spacetime-engineering.md",
    ),
    (
        "warp-sim://research/curvature-environment-effects",
        "Curvature-Environment Effects",
        "Analysis of how curved spacetime interacts with surrounding air, water, terrain, and ambient light.",
        "docs/research/curvature-environment-effects.md",
    ),
];

/// Lists every concrete resource currently available.
pub fn list_resources(repo_root: Option<&Path>) -> Vec<ResourceDescriptor> {
    let mut list = vec![
        ResourceDescriptor {
            uri: "warp-sim://schema/scene".to_owned(),
            name: "Scene JSON Schema & Constraints".to_owned(),
            description: "Complete machine-readable schema for warp-sim scene files, entity kinds (warp_bubble, shift_lobe, lapse_lobe, hull, environment, voyage, black_hole, charged_black_hole, test_particle_set, lattice, wormhole), limits, honesty labels, overlay fields, and patch syntax.".to_owned(),
            mime_type: "application/json".to_owned(),
        },
        ResourceDescriptor {
            uri: "warp-sim://presets".to_owned(),
            name: "Starter & Demo Scene Presets".to_owned(),
            description: "Index of all bundled starter and demo scene files.".to_owned(),
            mime_type: "application/json".to_owned(),
        },
        ResourceDescriptor {
            uri: "warp-sim://status".to_owned(),
            name: "Engine & GPU Warm-Cache Status".to_owned(),
            description: "Live status of the GPU adapter, warm compiled shader pipelines, cached terrains, and render statistics.".to_owned(),
            mime_type: "application/json".to_owned(),
        },
        ResourceDescriptor {
            uri: "warp-sim://docs/index".to_owned(),
            name: "Documentation & Research Index".to_owned(),
            description: "Index of all warp-sim documentation and UAP spacetime research resources.".to_owned(),
            mime_type: "application/json".to_owned(),
        },
    ];

    for preset in list_presets(repo_root) {
        list.push(ResourceDescriptor {
            uri: format!("warp-sim://preset/{}", preset.name),
            name: format!("Preset: {}", preset.name),
            description: preset.description,
            mime_type: "application/json".to_owned(),
        });
    }

    if let Some(root) = find_repo_root(repo_root) {
        for &(uri, name, desc, rel_path) in DOC_RESOURCES {
            if root.join(rel_path).is_file() {
                list.push(ResourceDescriptor {
                    uri: uri.to_owned(),
                    name: name.to_owned(),
                    description: desc.to_owned(),
                    mime_type: "text/markdown".to_owned(),
                });
            }
        }
    }

    list
}

/// Lists parameterized MCP resource templates.
pub fn list_resource_templates() -> Vec<ResourceTemplate> {
    vec![ResourceTemplate {
        uri_template: "warp-sim://preset/{name}".to_owned(),
        name: "Scene Preset by Name".to_owned(),
        description: format!(
            "Full JSON of a bundled scene preset ({}).",
            preset_names_csv()
        ),
        mime_type: "application/json".to_owned(),
    }]
}

/// Reads an MCP resource by URI.
pub fn read_resource(
    uri: &str,
    repo_root: Option<&Path>,
    status_json: serde_json::Value,
) -> Result<ResourceContent, EngineError> {
    match uri {
        "warp-sim://schema/scene" => Ok(ResourceContent {
            uri: uri.to_owned(),
            mime_type: "application/json".to_owned(),
            text: serde_json::to_string_pretty(&scene_schema_json())
                .map_err(|e| EngineError::Runtime(format!("serializing schema: {e}")))?,
        }),
        "warp-sim://presets" => Ok(ResourceContent {
            uri: uri.to_owned(),
            mime_type: "application/json".to_owned(),
            text: serde_json::to_string_pretty(&list_presets(repo_root))
                .map_err(|e| EngineError::Runtime(format!("serializing presets: {e}")))?,
        }),
        "warp-sim://status" => Ok(ResourceContent {
            uri: uri.to_owned(),
            mime_type: "application/json".to_owned(),
            text: serde_json::to_string_pretty(&status_json)
                .map_err(|e| EngineError::Runtime(format!("serializing status: {e}")))?,
        }),
        "warp-sim://docs/index" => {
            let root = find_repo_root(repo_root);
            let entries: Vec<serde_json::Value> = DOC_RESOURCES
                .iter()
                .filter(|(_, _, _, rel)| root.as_ref().is_some_and(|r| r.join(rel).is_file()))
                .map(|(u, name, desc, rel)| {
                    json!({
                        "uri": u,
                        "name": name,
                        "description": desc,
                        "path": rel,
                    })
                })
                .collect();
            Ok(ResourceContent {
                uri: uri.to_owned(),
                mime_type: "application/json".to_owned(),
                text: serde_json::to_string_pretty(&entries)
                    .map_err(|e| EngineError::Runtime(format!("serializing docs index: {e}")))?,
            })
        }
        other => {
            if let Some(name) = other.strip_prefix("warp-sim://preset/") {
                let (_, text) = load_preset(name, repo_root)?;
                return Ok(ResourceContent {
                    uri: uri.to_owned(),
                    mime_type: "application/json".to_owned(),
                    text,
                });
            }
            if let Some(&(_, _, _, rel_path)) =
                DOC_RESOURCES.iter().find(|(u, _, _, _)| *u == other)
            {
                let path = resolve_doc_path(repo_root, rel_path)?;
                let text =
                    fs::read_to_string(&path).map_err(|e| EngineError::io("reading", &path, e))?;
                return Ok(ResourceContent {
                    uri: uri.to_owned(),
                    mime_type: "text/markdown".to_owned(),
                    text,
                });
            }
            Err(EngineError::Usage(format!("unknown resource URI: {uri:?}")))
        }
    }
}

fn resolve_doc_path(repo_root: Option<&Path>, rel_path: &str) -> Result<PathBuf, EngineError> {
    let root = find_repo_root(repo_root).ok_or_else(|| {
        EngineError::Runtime("warp-sim repository root not found for doc resources".to_owned())
    })?;
    let path = root.join(rel_path);
    if !path.is_file() {
        return Err(EngineError::Runtime(format!(
            "document not found: {}",
            path.display()
        )));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_reads_core_resources() {
        let res = list_resources(None);
        assert!(res.iter().any(|r| r.uri == "warp-sim://schema/scene"));
        assert!(res.iter().any(|r| r.uri == "warp-sim://preset/papoose"));
        assert!(
            res.iter()
                .any(|r| r.uri == "warp-sim://research/lazar-s4-optical-claims")
        );

        let schema = read_resource("warp-sim://schema/scene", None, json!({})).unwrap();
        let val: serde_json::Value = serde_json::from_str(&schema.text).unwrap();
        assert_eq!(val["schema_version"], 1);

        let lazar = read_resource(
            "warp-sim://research/lazar-s4-optical-claims",
            None,
            json!({}),
        )
        .unwrap();
        assert!(!lazar.text.is_empty());
    }
}
