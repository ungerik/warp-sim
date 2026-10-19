//! Scene files: entities, camera, sky, oracle settings and revision identity.
//!
//! A scene is JSON (decision D12) with a `schema_version`; unknown fields
//! are rejected everywhere. [`parse`] returns the validated scene with every
//! default filled in, or a [`SceneError`] listing every problem with its
//! path. The canonical form ([`canonical_json`]; rules in the `canonical`
//! module) is the validated scene written with sorted keys, no whitespace
//! and shortest round-trip floats, and the revision id is the BLAKE3 hash of
//! its bytes. [`revision_id`] is the only function that computes ids: the
//! CLI calls it natively and the editor through the `web` crate's WASM
//! export, so they cannot disagree.
//!
//! Schema version 1 (milestone 1):
//!
//! ```json
//! {
//!   "schema_version": 1,
//!   "name": "schwarzschild-default",
//!   "entities": [
//!     { "kind": "black_hole", "id": "bh", "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0] }
//!   ],
//!   "camera": { "model": "pinhole", "time": 0.0, "position": [0.0, -30.0, 0.0],
//!               "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
//!               "vertical_fov_deg": 60.0, "width": 320, "height": 180 },
//!   "sky": { "r_sky": 10000.0, "pattern": "numbered_grid" },
//!   "oracle": { "rtol": 1e-12, "atol": 1e-12, "capture_delta": 0.01,
//!               "max_steps": 1000000, "null_tolerance": 1e-6 }
//! }
//! ```
//!
//! `name`, `sky`, `oracle` (and any field inside `sky` and `oracle`) and an
//! entity's `id` may be omitted; everything else is required.

mod canonical;
mod error;
mod model;
mod parse;
mod revision;
mod validate;

pub(crate) use canonical::format_f64;
pub use error::{Escaped, Issue, ROOT_PATH, SceneError};
pub use model::{
    BlackHole, Camera, CameraModel, Entity, OracleSettings, SCHEMA_VERSION, Scene, Sky, SkyPattern,
};
pub use parse::MAX_SCENE_ENTITIES;
pub use revision::{ParseRevisionIdError, RevisionId};
pub use validate::{
    MAX_IMAGE_SIDE, MAX_SKY_RADIUS, MAX_TOLERANCE, MIN_LENGTH, NULL_TOLERANCE_FACTOR,
};

/// Parses and validates a scene, filling in defaults.
///
/// The returned scene is the one the canonical form describes: it is read
/// back from the canonical text, so values such as −0.0 are already
/// normalised and two scenes with the same revision id are equal.
pub fn parse(json: &str) -> Result<Scene, SceneError> {
    let scene = parse_and_validate(json)?;
    let canonical = canonical::to_string(&scene).map_err(internal)?;
    parse_and_validate(&canonical)
        .map_err(|err| internal(format!("canonical form does not re-parse: {err}")))
}

/// The scene's revision id: BLAKE3 of its canonical bytes. The one id
/// function shared by the CLI and (through WASM) the editor.
pub fn revision_id(json: &str) -> Result<RevisionId, SceneError> {
    let canonical = canonical_json(json)?;
    Ok(RevisionId(*blake3::hash(canonical.as_bytes()).as_bytes()))
}

/// The canonical JSON text of a scene: the bytes the revision id hashes.
pub fn canonical_json(json: &str) -> Result<String, SceneError> {
    let scene = parse(json)?;
    canonical::to_string(&scene).map_err(internal)
}

fn parse_and_validate(json: &str) -> Result<Scene, SceneError> {
    let (draft, mut issues) = parse::parse(json).map_err(SceneError::new)?;
    issues.extend(validate::validate(&draft));
    if !issues.is_empty() {
        return Err(SceneError::new(issues));
    }
    draft
        .into_scene()
        .ok_or_else(|| internal("a block failed to parse without reporting an issue"))
}

fn internal(message: impl std::fmt::Display) -> SceneError {
    SceneError::new(vec![Issue::new(
        ROOT_PATH,
        format!("internal error: {message}"),
    )])
}
