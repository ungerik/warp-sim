//! Bundled starter/demo scene presets, repository root discovery, and the
//! single-source-of-truth machine-readable scene schema JSON.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::analysis::OVERLAY_FIELD_NAMES;
use crate::error::EngineError;
use crate::io_util::read_scene_file;
use crate::patch::MAX_GPU_COLUMN_PIXELS;

/// Metadata for a bundled starter / demo preset scene.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetInfo {
    pub name: String,
    pub path: String,
    pub description: String,
    pub has_terrain_assets: bool,
}

/// Single source of truth for built-in scene presets relative to the repo root.
pub const PRESET_ENTRIES: &[(&str, &str, &str)] = &[
    (
        "papoose",
        "site/public/demo/s4/papoose.json",
        "Demo 6: Bob Lazar Sport Model hovering in a warp bubble over USGS 3DEP terrain at Papoose Lake (S4 hangar doors).",
    ),
    (
        "arizona",
        "fixtures/scenes/s4-arizona.json",
        "Procedural Sonoran desert with Sport Model hull (fast, no external terrain PNG assets required).",
    ),
    (
        "warp-bubble",
        "fixtures/scenes/warp-bubble.json",
        "Standalone Alcubierre/flat-slice warp bubble against the procedural star field.",
    ),
    (
        "voyage",
        "site/public/demo/voyage.json",
        "Demo 4: Superluminal warp bubble cockpit view approaching a spiral galaxy with Doppler shift.",
    ),
    (
        "black-hole",
        "site/public/demo/black-hole.json",
        "Demo 1: Schwarzschild black hole 20 M away in front of the Milky Way star field.",
    ),
    (
        "interstellar",
        "site/public/demo/interstellar.json",
        "Demo 2: Spinning Kerr black hole (a/M=0.6) with Interstellar film-look accretion disk (labelled non-GR layer).",
    ),
    (
        "interstellar-physics",
        "site/public/demo/interstellar-physics.json",
        "Demo 2: Spinning Kerr black hole (a/M=0.6) with physically Doppler/gravitationally shifted accretion disk.",
    ),
    (
        "two-black-holes",
        "site/public/demo/two-black-holes.json",
        "Two black holes at rest side by side (Majumdar-Papapetrou, extremally charged: a mathematical model, not astrophysical holes) in front of the star field. Each shadow has the false colour of the hole that swallowed the light (sky.pattern captor); set sky.pattern to stars for black shadows.",
    ),
    (
        "schwarzschild-default",
        "fixtures/scenes/schwarzschild-default.json",
        "Milestone-1 validation Schwarzschild black hole with numbered 10-degree grid sky.",
    ),
    (
        "schwarzschild-tiny",
        "fixtures/scenes/schwarzschild-tiny.json",
        "Tiny 32x18 Schwarzschild test scene for rapid oracle/diff sanity checks.",
    ),
    (
        "minkowski",
        "fixtures/scenes/minkowski.json",
        "Flat Minkowski spacetime baseline with numbered grid sky.",
    ),
];

/// Comma-separated list of all preset names, built dynamically from [`PRESET_ENTRIES`].
pub fn preset_names_csv() -> String {
    PRESET_ENTRIES
        .iter()
        .map(|(n, _, _)| *n)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Locates the warp-sim repository root (contains `Cargo.toml` and
/// `site/public/demo` or `fixtures/scenes`).
pub fn find_repo_root(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit
        && dir.is_dir()
    {
        return Some(dir.to_path_buf());
    }
    if let Ok(env_dir) = std::env::var("WARP_SIM_REPO_ROOT") {
        let p = PathBuf::from(env_dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    let is_root = |p: &Path| {
        p.join("Cargo.toml").is_file()
            && (p.join("site/public/demo").is_dir() || p.join("fixtures/scenes").is_dir())
    };
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if is_root(ancestor) {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            if is_root(ancestor) {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if is_root(&manifest) {
        return manifest.canonicalize().ok().or(Some(manifest));
    }
    None
}

/// Lists available bundled presets found under `repo_root`.
pub fn list_presets(repo_root: Option<&Path>) -> Vec<PresetInfo> {
    let Some(root) = find_repo_root(repo_root) else {
        return Vec::new();
    };
    PRESET_ENTRIES
        .iter()
        .filter_map(|(name, rel, desc)| {
            let full = root.join(rel);
            full.is_file().then(|| {
                let has_assets = full.parent().is_some_and(|p| p.join("assets").is_dir());
                PresetInfo {
                    name: (*name).to_owned(),
                    path: full.to_string_lossy().into_owned(),
                    description: (*desc).to_owned(),
                    has_terrain_assets: has_assets,
                }
            })
        })
        .collect()
}

/// Resolves a preset name to `(scene_path, scene_json_text)`.
pub fn load_preset(name: &str, repo_root: Option<&Path>) -> Result<(PathBuf, String), EngineError> {
    let root = find_repo_root(repo_root).ok_or_else(|| {
        EngineError::Runtime("could not locate warp-sim repository root for presets".to_owned())
    })?;
    let entry = PRESET_ENTRIES
        .iter()
        .find(|(n, _, _)| *n == name)
        .ok_or_else(|| {
            EngineError::Usage(format!(
                "unknown preset {name:?}; available: {}",
                preset_names_csv()
            ))
        })?;
    let path = root.join(entry.1);
    let text = read_scene_file(&path)?;
    Ok((path, text))
}

/// Returns a machine-readable JSON description of the `warp-sim` scene schema,
/// entity kinds, constraints, honesty labels, GR overlay fields, and patch syntax.
pub fn scene_schema_json() -> Value {
    json!({
        "schema_version": scene::SCHEMA_VERSION,
        "limits": {
            "max_flat_slice_entities": scene::MAX_BUBBLES,
            "max_image_side": scene::MAX_IMAGE_SIDE,
            "max_gpu_pixels": MAX_GPU_COLUMN_PIXELS,
            "max_sky_radius": scene::MAX_SKY_RADIUS,
            "min_length": scene::MIN_LENGTH,
            "max_tolerance": scene::MAX_TOLERANCE,
        },
        "top_level_fields": {
            "schema_version": { "type": "integer", "const": scene::SCHEMA_VERSION, "required": true },
            "name": { "type": "string", "required": false, "default": "" },
            "entities": { "type": "array<Entity>", "required": true, "note": "Empty array = Minkowski flat space." },
            "camera": { "type": "Camera", "required": true },
            "sky": { "type": "Sky", "required": false, "default": { "r_sky": 10000.0, "pattern": "numbered_grid" } },
            "oracle": { "type": "OracleSettings", "required": false }
        },
        "entities": {
            "warp_bubble": {
                "description": "Flat-slice ADM warp bubble (Alcubierre top-hat profile) with flow speed and local clock rate. Up to 8 flat-slice entities (warp_bubble + shift_lobe + lapse_lobe) compose additively in ADM form: alpha = 1 - sum((1 - clock_rate_b) f_b), beta = sum(speed_b f_b dir_hat_b). Summed lapse must stay strictly positive everywhere.",
                "fields": {
                    "kind": "warp_bubble",
                    "id": "optional unique string",
                    "centre": "[x, y, z] in scene units (metres in S4 desert)",
                    "radius": "f64 > 0, bubble core radius R",
                    "wall": "f64 > 0, wall thickness 1/sigma (too thin fails GPU step-floor check)",
                    "speed": "f64 >= 0, space flow speed in units of c (0 = pure clock-rate lens)",
                    "direction": "[dx, dy, dz] non-zero flow direction vector",
                    "clock_rate": "f64 > 0, core clock rate alpha_0 relative to infinity (< 1 = slow clocks / magnifying lens, > 1 = fast clocks / demagnifying lens)",
                    "shape": "\"sphere\" (default) | \"heart\" (Lazar heart-shaped limacon envelope)"
                }
            },
            "shift_lobe": {
                "description": "Pure ADM shift-vector lobe with unit lapse (clock_rate = 1). Composes additively with other flat-slice lobes.",
                "fields": {
                    "kind": "shift_lobe",
                    "id": "optional unique string",
                    "centre": "[x, y, z]",
                    "radius": "f64 > 0",
                    "wall": "f64 > 0",
                    "strength": "f64 >= 0, peak shift magnitude in units of c",
                    "aim": "[dx, dy, dz] non-zero aim vector",
                    "shape": "\"sphere\" (default) | \"heart\""
                }
            },
            "lapse_lobe": {
                "description": "Pure ADM lapse lobe with zero shift (speed = 0). Composes additively while summed lapse > 0.",
                "fields": {
                    "kind": "lapse_lobe",
                    "id": "optional unique string",
                    "centre": "[x, y, z]",
                    "radius": "f64 > 0",
                    "wall": "f64 > 0",
                    "clock_rate": "f64 > 0",
                    "shape": "\"sphere\" (default) | \"heart\""
                }
            },
            "environment": {
                "description": "Ground terrain, sun, sky atmosphere, and hangar doors (GPU column only).",
                "fields": {
                    "kind": "environment",
                    "id": "optional unique string",
                    "site": "\"papoose\" (USGS 3DEP terrain + S4 doors, requires terrain assets) | \"arizona\" (procedural desert, no assets needed)",
                    "terrain": "array<{asset: blake3_hex, cell: f64, samples: u32}> (empty for arizona)",
                    "elevation_origin": "f64 metres subtracted from terrain",
                    "seed": "u32",
                    "sun": "{ elevation_deg: [-90, 90], azimuth_deg: [0, 360) }",
                    "doors": "\"closed\" (default) | \"open\" (papoose only)"
                }
            },
            "hull": {
                "description": "Craft hull hit surface (requires an environment entity; GPU column only).",
                "fields": {
                    "kind": "hull",
                    "id": "optional unique string",
                    "shape": "\"sport_model\" (16.08m wide x 4.88m tall disc at scale 1)",
                    "position": "[x, y, z] centre of hull lowest point",
                    "tilt_deg": "f64 in [-90, 90]",
                    "scale": "f64 in [0.01, 10]",
                    "corona": "bool (default false; labelled non-GR layer: Lazar underside blue glow)"
                }
            },
            "voyage": {
                "description": "Interstellar surroundings of a flight: background shift -velocity, 3D starfield, spiral galaxy, Doppler shift (GPU column only). The camera sits in the cockpit, or with `outside` at rest beside the track of the passing bubble.",
                "fields": {
                    "kind": "voyage",
                    "id": "optional unique string",
                    "velocity": "[vx, vy, vz] in units of c",
                    "distance": "f64 (default 0.0)",
                    "doppler": "bool (default true)",
                    "galaxy": "bool (default true)",
                    "starfield": "bool (default true)",
                    "galaxy_distance": "f64 (default 72.0)",
                    "galaxy_radius": "f64 (default 12.5)",
                    "hdr": "bool (default false; clamped to SDR for 8-bit PNG output)",
                    "bloom": "bool (default false; labelled non-GR camera-optics layer)",
                    "auto_exposure": "bool (default false; labelled non-GR camera-optics layer)",
                    "vignette": "bool (default false; labelled non-GR camera-optics layer)",
                    "outside": "bool (default false; true puts the camera at rest in the outside universe, watching the bubble pass; needs a warp_bubble with the same speed and direction as `velocity`. camera.position stays in the bubble's coordinates: a camera waiting at x0 stands at x0 - velocity * camera.time, so step both to let the bubble pass)",
                    "ship": "bool (default false; only with `outside` and exactly one spherical bubble: a ship at rest at the bubble's centre; GPU column only)",
                    "track_lights": "optional { radius: f64 (distance of the rows from the track, beyond the bubble's support and at most 1e4), spacing: f64 in [1, 1e4] } (only with `outside` and exactly one spherical bubble: eight rows of lights at rest along the track, counted from where the bubble is at camera.time 0; GPU column only)"
                }
            },
            "black_hole": {
                "description": "Schwarzschild (spin=0) or Kerr (0 < |spin| < 1) black hole at the origin.",
                "fields": {
                    "kind": "black_hole",
                    "id": "optional unique string",
                    "mass": "f64 > 0",
                    "spin": "f64 in (-1, 1)",
                    "position": "[0, 0, 0]",
                    "disk": "optional { inner_radius?: f64, outer_radius: f64, temperature: f64 (required, [1000, 10000] K even when telescope is set), film_look?: bool (default false; labelled non-GR layer: omits Doppler & gravitational shifts; cannot be combined with telescope), telescope?: { gravitational_radius_uas: f64 (> 0, f32-normal; GM/(c^2 D) in microarcseconds), beam_fwhm_uas: f64 ([0, 30 * gravitational_radius_uas], GPU blur radius <= 1024 px; 0 = none), scale_bar_uas?: f64 (> 0, f32-normal, must fit inside the frame) } (GPU-only labelled non-GR layer: transparent radio-bright toy gas, Gaussian beam blur, false-colour scale; cannot be combined with film_look) }"
                }
            },
            "charged_black_hole": {
                "description": format!("One of up to {} extremally charged black holes (|Q| = M) at rest: the exact Majumdar-Papapetrou solution, isotropic coordinates in which each horizon is a point. Real black holes carry no such charge; the model exists because these holes balance and stay at rest. Needs a scene without a black_hole, flat-slice lobes, environment, hull, voyage, test particles or lattice.", scene::MAX_CHARGED_HOLES),
                "fields": {
                    "kind": "charged_black_hole",
                    "id": "optional unique string",
                    "mass": "f64 > 0 (light ring at isotropic radius m, shadow radius 4 m far away)",
                    "position": "[x, y, z] of the centre. Apart from every other hole: at least 1e-4 times the larger mass, and more for very unequal masses. The camera must be outside each hole's capture sphere (about 0.03 m), and r_sky greater than each hole's distance from the origin plus its mass"
                }
            },
            "test_particle_set": {
                "description": "Rake of timelike free-fall test particles for geodesic analysis (used by inspect --geodesics / trace_geodesics).",
                "fields": {
                    "kind": "test_particle_set",
                    "id": "optional unique string",
                    "medium": "\"dust\" (default) | \"air\" | \"water\"",
                    "origin": "[x, y, z]",
                    "span": "[sx, sy, sz] >= 0",
                    "velocity": "[vx, vy, vz] strictly subluminal",
                    "count": "u32 in 1..=64",
                    "duration": "f64 > 0"
                }
            },
            "lattice": {
                "description": "3D cubic lattice of glowing dot particles that bends with the light rays and shows space flowing into the black hole at the Gullstrand-Painleve speed sqrt(2M/r) (GPU column only; a visual model of the river picture, not a geodesic result). With flow_mode \"wave\" it instead shows, in flat space, the magnified far-zone gravitational wave of two orbiting black holes drawn as stand-ins, without bending light. At most one per scene; needs a black hole without a disk, or flat space; cannot share a scene with an environment, a voyage or flat-slice lobes.",
                "fields": {
                    "kind": "lattice",
                    "id": "optional unique string",
                    "spacing": "f64 in [1, 100], cube edge length (default 8.0); in the wave mode at most the shortest wavelength, pi * d * sqrt(d / total_mass) at the smallest separation d",
                    "extent": format!("f64 > spacing, < min(r_sky, 10000) and <= {} * spacing, outer radius of the lattice sphere (default 36.0); in the wave mode at least separation * sqrt(separation / total_mass)", scene::MAX_LATTICE_CELLS_PER_RADIUS),
                    "phase": "f64 with |phase| <= 1e6, flow time in units of M, or in the wave mode the time t in scene units (default 0.0)",
                    "flow_mode": "\"river\" (default; dots fall in at sqrt(2M/r)) | \"fall\" (grid nodes fall in from rest) | \"edge\" (dots stream along fixed edges) | \"wave\" (the gravitational wave of two orbiting black holes, in flat space only; needs the wave block)",
                    "speed_color": "bool (default true; colour dots by inflow speed, or in the wave mode places by how much the wave stretches (orange) or squeezes (blue) distances around the pair)",
                    "dots_per_edge": "u32 in 4..=48 (default 20)",
                    "wave": "only with flow_mode \"wave\": { total_mass > 0, <= 100 (default 1.0), separation in [6, 100] * total_mass (default 10.0), magnification in [0, 0.4 * (d / total_mass)^2.5] with d the smallest separation, so at most 126 at the default separation but 35 with inspiral (default 60.0, so set it when inspiral is true), slab in [0, 1e4]: half thickness of the drawn layer around the orbital plane, 0 = whole sphere (default 0.0); use at least spacing / 2, where the first horizontal sheets lie, or only upright edges show, reference: bool, faint undisturbed grid (default true), inspiral: bool, let the orbit shrink to 6 * total_mass (default false) }"
                }
            },
            "wormhole": {
                "description": "Static wormhole at the origin joining two universes, each with its own sky: a pixel's class is sky where its light comes from the near side's stars and far_sky where it comes from the far side's. Traversable, except a black_bounce with a horizon: from there no light arrives, and those pixels are captured. Between the light rings on the two sides of a black_bounce's throat of 2.01 to 3 masses some light circles for ever; a camera there sees it as trapped, black pixels. It is the scene's whole spacetime: no other entity may share its scene. Each side has its own copy of the coordinates: |x| = throat_radius is the throat and |x| - throat_radius the distance from it; the far side's are mirrored along x, so a flight along the x axis from (d, 0, 0) on the near side runs straight on to (-d, 0, 0) on the far side. A traced geodesic's samples switch to the other side's coordinates where it crosses the throat.",
                "fields": {
                    "kind": "wormhole",
                    "id": "optional unique string",
                    "shape": "\"ellis\" (Ellis 1973: circumference radius sqrt(throat_radius^2 + distance^2)) | \"interstellar\" (James, von Tunzelmann, Franklin & Thorne 2015: a tunnel of constant radius, then a mouth that opens over lensing_width) | \"black_bounce\" (Simpson & Visser 2019: the ellis shape with the pull of a mass, a black hole while throat_radius <= 2 mass and a wormhole beyond)",
                    "throat_radius": "f64 > 0",
                    "tunnel_length": format!("f64, interstellar only and required there: 0 or {} to {} throat radii", scene::WORMHOLE_PROPORTIONS.start(), scene::WORMHOLE_PROPORTIONS.end()),
                    "lensing_width": format!("f64, interstellar only and required there: {} to {} throat radii; how much wider than the throat the mouth is where its embedding leans at 45 degrees", scene::WORMHOLE_PROPORTIONS.start(), scene::WORMHOLE_PROPORTIONS.end()),
                    "mass": format!("f64 > 0, black_bounce only and required there: throat_radius is {} to 2 masses (horizon at distance sqrt(4 mass^2 - throat_radius^2) from the throat; the camera must be outside) or {} to {} masses (no horizon)", scene::BLACK_BOUNCE_THROATS.start(), scene::BLACK_BOUNCE_OPENS_AT, scene::BLACK_BOUNCE_THROATS.end()),
                    "beacon": format!("optional, black_bounce with camera_side near only: {{ from: [x, y, z], time }}, a lamp dropped at from (near side, outside the horizon) that the camera sees time (0 to {} masses) later; it falls with the river of space, flashes once in {} masses of its own time and turns back {} masses beyond the throat; GPU column only", metric::beacon::LONGEST_TIME, metric::beacon::FLASH_PERIOD, metric::beacon::TURNS_AT),
                    "camera_side": "\"near\" (default) | \"far\", the side camera.position is given on",
                    "destination": format!(
                        "what waits on the far side (deep_sky or nebula beyond a black_bounce), under star skies (GPU column only; the numbered grid and the oracle show the wormhole alone): \"deep_sky\" (default; stars and two small nebulae) | \"gas_giant\" (radius {}, centre {:?}) | \"black_hole\" (Kerr, mass {}, a/M {}, with an accretion disk shifted by the Doppler effect and gravity, centre {:?}) | \"nebula\" (glowing gas and a spiral galaxy); lengths and places in throat radii, in the far side's coordinates",
                        metric::destination::GAS_GIANT_RADIUS, metric::destination::GAS_GIANT_AT,
                        metric::destination::BLACK_HOLE_MASS,
                        metric::destination::BLACK_HOLE_SPIN / metric::destination::BLACK_HOLE_MASS,
                        metric::destination::BLACK_HOLE_AT
                    )
                }
            }
        },
        "camera": {
            "model": "\"pinhole\" (required)",
            "time": "f64 (required; coordinate time t of the camera event)",
            "position": "[x, y, z] (required)",
            "look_at": "[x, y, z] (required)",
            "up": "[x, y, z] (required)",
            "vertical_fov_deg": "f64 in (0, 180) (required)",
            "width": "u32 in 1..=16384 (required)",
            "height": "u32 in 1..=16384 (required)"
        },
        "sky": {
            "r_sky": "f64 > 0 (default 10000.0; 200000.0 for S4 desert)",
            "pattern": "\"numbered_grid\" (default) | \"stars\" (GPU column only) | \"captor\" (GPU column only; the star sky with each shadow in the colour of the charged_black_hole that swallowed the light, false colours; needs a charged_black_hole) | {\"image\": {\"asset\": \"<hash>\", \"projection\": \"panorama\"}} (GPU column only; a picture of your own, its fields under pattern_image_fields)",
            "pattern_image_fields": {
                "asset": "string (required; the picture file's BLAKE3 hash, 64 lowercase hexadecimal digits: the file is <asset>.png, .jpg or .jpeg in the scene's assets directory)",
                "projection": "\"panorama\" (360° equirectangular, 2:1) | \"mirrored\" (an ordinary photo over half the horizon, repeated mirrored) (required)",
                "excludes": "black_hole.disk and the kinds hull, environment, voyage, lattice, wormhole"
            }
        },
        "oracle": {
            "description": "Optional CPU f64 Dormand-Prince integrator settings.",
            "fields": {
                "capture_delta": "f64 in (0, 1) (default 1e-3; horizon capture margin r < r_h(1 - delta))",
                "rtol": "f64 in (0, 1e-3] (default 1e-12)",
                "atol": "f64 in (0, 1e-3] (default 1e-12)",
                "max_steps": "u32 >= 1 (default 100000)",
                "null_tolerance": "f64 >= 1000 * max(rtol, atol) (default 1e-6)"
            }
        },
        "gr_overlay_fields": OVERLAY_FIELD_NAMES,
        "slice_planes": ["xy", "xz", "yz"],
        "presets": PRESET_ENTRIES.iter().map(|(n, _, _)| *n).collect::<Vec<_>>(),
        "patch_syntax": {
            "description": "Dotted paths with numeric indices or entity id lookup in brackets; assigning null removes an object key or array element. Applied in order.",
            "examples": [
                "entities[bubble].clock_rate=0.25",
                "entities[2].speed=0.6",
                "entities[2].shape=heart",
                "entities[craft].position=[0,0,6]",
                "camera.position=[-30,-10,2]",
                "entities[3]={\"kind\":\"shift_lobe\",\"id\":\"emitter1\",\"centre\":[0,0,2],\"radius\":8,\"wall\":1.5,\"strength\":0.4,\"aim\":[0,0,-1]}"
            ]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_repo_presets_and_schema_matches_constants() {
        let presets = list_presets(None);
        assert!(!presets.is_empty(), "expected presets in checkout");
        assert!(presets.iter().any(|p| p.name == "papoose"));
        assert!(presets.iter().any(|p| p.name == "schwarzschild-tiny"));

        let schema = scene_schema_json();
        assert_eq!(schema["top_level_fields"]["sky"]["required"], false);
        assert!(
            schema["camera"]["time"]
                .as_str()
                .unwrap()
                .contains("required")
        );
        assert!(schema["oracle"]["fields"]["null_tolerance"].is_string());
    }

    /// The schema names every sky pattern, and a picture sky as it describes
    /// it is a valid scene, except beside what it says it excludes.
    #[test]
    fn the_schema_describes_the_sky_patterns() {
        let sky = &scene_schema_json()["sky"];
        let patterns = sky["pattern"].as_str().unwrap();
        for name in ["numbered_grid", "stars", "captor", "image"] {
            assert!(patterns.contains(&format!("\"{name}\"")), "{name}");
        }
        let projections = sky["pattern_image_fields"]["projection"].as_str().unwrap();
        let mut scene: Value =
            serde_json::from_str(include_str!("../../../site/public/demo/black-hole.json"))
                .unwrap();
        for projection in ["panorama", "mirrored"] {
            assert!(projections.contains(&format!("\"{projection}\"")));
            let image = json!({"asset": "0".repeat(64), "projection": projection});
            scene["sky"]["pattern"] = json!({ "image": image });
            scene::parse(&scene.to_string()).unwrap();
        }
        let entities = scene["entities"].as_array_mut().unwrap();
        entities.push(json!({"kind": "lattice", "id": "dots"}));
        let err = scene::parse(&scene.to_string()).unwrap_err();
        assert!(
            sky["pattern_image_fields"]["excludes"]
                .as_str()
                .unwrap()
                .contains("lattice")
        );
        assert!(err.issues().iter().any(|i| i.message.contains("a lattice")));
    }

    // Value: protects=agents reading get_scene_schema see every entity kind a scene
    // file may hold; fails_when=a new Entity kind (as the lattice was) ships without
    // a schema entry, or an entry's kind field names another kind; why_new=nothing
    // tied the schema to Entity::KINDS; seam=none; no_claim=the field descriptions.
    #[test]
    fn the_schema_describes_every_entity_kind() {
        let schema = scene_schema_json();
        let entities = schema["entities"].as_object().unwrap();
        for kind in scene::Entity::KINDS {
            let entry = entities
                .get(*kind)
                .unwrap_or_else(|| panic!("schema has no entry for entity kind {kind:?}"));
            assert_eq!(entry["fields"]["kind"], *kind);
        }
        assert_eq!(entities.len(), scene::Entity::KINDS.len());
    }

    // Value: protects=agents can write every field of a voyage from the schema alone; fails_when=a field of the outside view is added to the scene format without a schema entry (as ship and track_lights were), or the schema names one the format refuses; why_new=review finding; seam=none; no_claim=the wording
    #[test]
    fn the_schema_describes_every_field_of_a_voyage() {
        let voyage = scene::Voyage {
            id: Some("flight".into()),
            velocity: [0.0, 2.0, 0.0],
            distance: 1.0,
            doppler: true,
            galaxy: true,
            starfield: true,
            galaxy_distance: 72.0,
            galaxy_radius: 12.5,
            hdr: true,
            bloom: true,
            auto_exposure: true,
            vignette: true,
            outside: true,
            ship: true,
            track_lights: Some(scene::TrackLights {
                radius: 40.0,
                spacing: 10.0,
            }),
        };
        let written = serde_json::to_value(scene::Entity::Voyage(voyage)).unwrap();
        let schema = scene_schema_json();
        let described = schema["entities"]["voyage"]["fields"].as_object().unwrap();
        let mut described: Vec<_> = described.keys().collect();
        let mut written: Vec<_> = written.as_object().unwrap().keys().collect();
        described.sort();
        written.sort();
        assert_eq!(written, described);
    }
}
