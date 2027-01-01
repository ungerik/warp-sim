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
//! `pattern` is `numbered_grid` (the default, the validation sky), `stars`
//! (the showcase's star field), `captor` (the same stars, and every shadow
//! in the colour of the `charged_black_hole`, below, that swallowed the
//! light) or a picture; all but the first are painted by the GPU column only:
//!
//! ```json
//! "sky": { "pattern": { "image": { "asset": "<64 hex digits>", "projection": "panorama" } } }
//! ```
//!
//! The picture is the file `assets/<asset>.png` (or `.jpg`, `.jpeg`) beside
//! the scene file, `asset` the BLAKE3 hash of its bytes, so the revision id
//! covers the picture. `projection` is `panorama` (an equirectangular
//! 360° × 180° picture) or `mirrored` (an ordinary photo, repeated mirrored
//! around the sky).
//!
//! Showcase Demo 6 adds two entity kinds, painted by the GPU column only
//! (the oracle traces the scene's spacetime past them: flat, or the warp
//! bubbles' below), in flat spacetime (no black hole beside them), at most
//! one of each, a hull only beside an environment:
//!
//! ```json
//! { "kind": "environment", "id": "site", "site": "papoose",
//!   "terrain": [ { "asset": "<64 hex digits>", "cell": 10.0, "samples": 600 } ],
//!   "elevation_origin": 1388.5, "seed": 1,
//!   "sun": { "elevation_deg": 35.0, "azimuth_deg": 220.0 }, "doors": "closed" }
//! { "kind": "hull", "id": "craft", "shape": "sport_model",
//!   "position": [0.0, 0.0, 3.0], "tilt_deg": 0.0, "scale": 1.0 }
//! ```
//!
//! An environment's `terrain` (default `[]`, which the procedural `arizona`
//! site requires), `elevation_origin` (default 0), `seed` (default 0) and
//! `doors` (default `closed`) may be omitted. A hull's `corona` (default
//! `false`, then left out of the canonical form) paints Lazar's blue glow
//! on its underside, a labelled non-GR layer. Each terrain grid names a
//! 16-bit greyscale PNG of heights in steps of [`TERRAIN_HEIGHT_STEP`]
//! metres, `assets/<hash>.png` beside the scene file, by its BLAKE3 hash.
//!
//! Its third kind bends the light: up to eight warp bubbles, on flat
//! spacetime (no black hole beside them), traced by both columns, with or
//! without an environment. Their flows add and their clock deficits add
//! where they overlap, and the camera needs a static observer, outside
//! wherever space streams faster than light:
//!
//! ```json
//! { "kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 5.44],
//!   "radius": 20.0, "wall": 1.0, "speed": 0.6, "direction": [0.0, 0.0, -1.0],
//!   "clock_rate": 1.0 }
//! ```
//!
//! A bubble's `shape` is `sphere` (the default, then left out of the
//! canonical form) or `heart`, Lazar's heart-shaped field, dimpled on the
//! axis against its flow.
//!
//! Showcase Demo 4 adds `voyage` surroundings: at most one per scene, on flat
//! spacetime or warp bubbles (never beside a black hole, charged black holes,
//! a wormhole, an environment, a lattice or a picture sky). It sets the
//! comoving frame's asymptotic background shift to `-velocity` and paints the
//! Doppler-shifted spiral galaxy and 3D foreground starfield in the GPU column
//! only:
//!
//! ```json
//! { "kind": "voyage", "id": "flight", "velocity": [2.0, 0.0, 0.0],
//!   "distance": 0.0, "doppler": true, "galaxy": true, "starfield": true,
//!   "outside": true, "ship": true,
//!   "track_lights": { "radius": 27.0, "spacing": 20.0 } }
//! ```
//!
//! Only `velocity` is required (in units of c, up to [`MAX_BUBBLE_SPEED`];
//! without a `warp_bubble` it is a Special Relativity rocket and must stay
//! strictly below light speed). `distance` (default `0.0`), `doppler`,
//! `galaxy` and `starfield` (all default `true`), `galaxy_distance` (default
//! `72.0`) and `galaxy_radius` (default `12.5`) may be omitted. `hdr` and the
//! labelled non-GR camera-optics layers `bloom`, `auto_exposure` and
//! `vignette` default to `false` and are left out of the canonical form when
//! `false`. `outside` (default `false`, also omitted when `false`) places the
//! camera at rest in the outside universe rather than in the cockpit; it
//! requires a `warp_bubble` whose speed and direction equal `velocity`, and
//! `camera.position` stays in the bubble's coordinates `x' = x − v t`, so a
//! pass sweeps `camera.time` and `camera.position` together. `ship` (default
//! `false`, omitted when `false`) paints a ship at rest at the bubble's centre
//! and `track_lights` (omitted when absent) paints eight rows of lights at
//! rest along the track, both in the GPU column only; either requires
//! `outside`, exactly one spherical `warp_bubble` and a speed of at least
//! `0.001 c`, with `track_lights.radius` beyond the bubble's support (up to
//! `1e4`), `track_lights.spacing` in `[1, 1e4]` and `|speed * camera.time|`
//! at most `1e9`.
//!
//! In place of a `black_hole`, one to four `charged_black_hole` entities
//! stand at rest wherever they are put: the Majumdar–Papapetrou spacetime of
//! black holes that each carry as much charge as their mass allows, so that
//! electric repulsion balances gravity. No other entity may stand beside
//! them:
//!
//! ```json
//! { "kind": "charged_black_hole", "id": "left", "mass": 0.5,
//!   "position": [-1.2, 0.0, 0.0] }
//! ```
//!
//! Showcase Demo 5 adds a wormhole, alone in its scene and traced by both
//! columns: a throat at the origin that joins two universes, the camera on
//! either side of it, at least its radius from the origin:
//!
//! ```json
//! { "kind": "wormhole", "id": "wormhole", "shape": "interstellar",
//!   "throat_radius": 1.0, "tunnel_length": 0.02, "lensing_width": 0.05,
//!   "camera_side": "near", "destination": "gas_giant" }
//! ```
//!
//! `shape` is `interstellar`, `ellis`, which has neither a `tunnel_length`
//! nor a `lensing_width`, or `black_bounce` (the hole-to-wormhole demo), which has a
//! `mass` instead and is a black hole while the throat's radius is at most
//! twice that. Its throat is 0.005 to 20 masses wide, but not between 2 and
//! 2.01, where light takes too long to get through; `camera_side` (default `near`) is `near` or `far`.
//! `destination` is what waits on the far side, painted by the GPU column only:
//! `deep_sky` (the default), `gas_giant`, `nebula` or `black_hole`, whose rays
//! that column traces on through the hole's curved space. A black bounce has
//! only the two skies, and may have a lamp falling in, seen by the light that
//! reaches the camera: `"beacon": { "from": [8.0, 1.0, 0.0], "time": 12.0 }`.

mod canonical;
mod charged_holes;
mod error;
mod model;
mod parse;
mod revision;
mod validate;

pub(crate) use canonical::format_f64;
pub use charged_holes::{MAX_CHARGED_HOLES, MIN_CAPTURE_OVER_COORDINATE};
pub use error::{Escaped, Issue, ROOT_PATH, SceneError};
pub use model::{
    AccretionDisk, Beacon, BlackHole, BubbleShape, Camera, CameraModel, ChargedBlackHole, Doors,
    Entity, Environment, Hull, HullShape, LapseLobe, Lattice, LatticeFlowMode, LatticeWave,
    OracleSettings, ParticleMedium, SCHEMA_VERSION, Scene, ShiftLobe, Site, Sky, SkyImage,
    SkyPattern, SkyProjection, Sun, TERRAIN_HEIGHT_STEP, Telescope, TerrainGrid, TestParticleSet,
    TrackLights, Voyage, WarpBubble, Wormhole, WormholeDestination, WormholeShape, WormholeSide,
};
pub use parse::{MAX_SCENE_ENTITIES, entity_path};
pub use revision::{ParseRevisionIdError, RevisionId};
pub use validate::{
    ARIZONA_GRIDS, BLACK_BOUNCE_OPENS_AT, BLACK_BOUNCE_THROATS, CLOCK_RATE_RANGE,
    DISK_TEMPERATURE_RANGE, MAX_BUBBLE_EXTENT, MAX_BUBBLE_SPEED, MAX_BUBBLES, MAX_ELEVATION,
    MAX_HULL_OFFSET, MAX_IMAGE_SIDE, MAX_LATTICE_CELLS_PER_RADIUS, MAX_PARTICLE_COUNT,
    MAX_SKY_RADIUS, MAX_TELESCOPE_BEAM_RADII, MAX_TERRAIN_SAMPLES, MAX_TOLERANCE, MAX_WAVE_FOLD,
    MIN_LENGTH, NULL_TOLERANCE_FACTOR, WORMHOLE_PROPORTIONS,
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
