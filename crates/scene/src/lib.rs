//! Scene files: entities, camera, sky, oracle settings and revision identity.
//!
//! A scene is JSON (decision D12) with a `schema_version`; unknown fields
//! are rejected everywhere. [`parse`] returns the validated scene with every
//! default filled in, or a [`SceneError`] listing every problem with its
//! path. The canonical form ([`canonical_json`]; rules in the `canonical`
//! module) is the validated scene written with sorted keys, no whitespace
//! and shortest round-trip floats, and the revision id is the BLAKE3 hash of
//! its bytes. [`parse_with_revision`] is the only function that computes
//! ids: the CLI calls it natively and the editor (through [`revision_id`])
//! via the `web` crate's WASM export, so they cannot disagree.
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
//! entity's `id` may be omitted; everything else is required. The sky
//! `pattern` is `numbered_grid` (the default, the validation sky) or `stars`
//! (the showcase's star field, painted by the GPU column only).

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
    parse_canonical(json).map(|(scene, _)| scene)
}

/// [`parse`] and [`revision_id`] in one pass: the validated scene and its
/// revision id, BLAKE3 of its canonical bytes. The one id function shared by
/// the CLI and (through WASM) the editor.
pub fn parse_with_revision(json: &str) -> Result<(Scene, RevisionId), SceneError> {
    let (scene, canonical) = parse_canonical(json)?;
    Ok((
        scene,
        RevisionId(*blake3::hash(canonical.as_bytes()).as_bytes()),
    ))
}

/// The scene's revision id (see [`parse_with_revision`]).
pub fn revision_id(json: &str) -> Result<RevisionId, SceneError> {
    parse_with_revision(json).map(|(_, id)| id)
}

/// The canonical JSON text of a scene: the bytes the revision id hashes.
pub fn canonical_json(json: &str) -> Result<String, SceneError> {
    parse_canonical(json).map(|(_, canonical)| canonical)
}

/// The validated scene, read back from its canonical text, and that text.
/// The canonical form is a fixed point (re-parsing and re-writing it gives
/// the same bytes), so it is written once.
fn parse_canonical(json: &str) -> Result<(Scene, String), SceneError> {
    let scene = parse_and_validate(json)?;
    let canonical = canonical::to_string(&scene).map_err(internal)?;
    let scene = parse_and_validate(&canonical)
        .map_err(|err| internal(format!("canonical form does not re-parse: {err}")))?;
    Ok((scene, canonical))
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
