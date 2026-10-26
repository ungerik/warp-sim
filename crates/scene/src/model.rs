//! The typed scene, schema version 1 (milestone 1).
//!
//! Field order here is irrelevant to the revision id: the canonical form
//! sorts keys. Every field is part of the canonical form, so adding one
//! changes the id of every scene and needs a schema version bump.
//!
//! Until the format's first release a version may gain values of an
//! existing field (the `stars` sky pattern joined version 1 with the
//! showcase): a build rejects a value it does not know, as it rejects an
//! unknown field, so a scene that uses a new value needs a build that has
//! it.

use serde::{Deserialize, Serialize};

/// The only schema version this build reads.
pub const SCHEMA_VERSION: u32 = 1;

/// A validated scene with every default filled in.
///
/// Obtained from [`crate::parse`]; its values are exactly those of the
/// canonical form (−0.0 is already normalised to 0.0), so two scenes with
/// the same revision id are equal.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Scene {
    /// Always [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Free-form label; empty when the file omits it.
    pub name: String,
    /// Bodies in the scene. Milestone 1 knows only black holes; an empty
    /// list is flat (Minkowski) spacetime.
    pub entities: Vec<Entity>,
    /// The camera the still is rendered from.
    pub camera: Camera,
    /// The sky sphere rays terminate on.
    pub sky: Sky,
    /// Integration and termination settings of the CPU oracle.
    pub oracle: OracleSettings,
}

impl Scene {
    /// The scene's black hole, if it has one (milestone 1 allows at most one).
    pub fn black_hole(&self) -> Option<&BlackHole> {
        self.entities
            .iter()
            .map(|entity| match entity {
                Entity::BlackHole(bh) => bh,
            })
            .next()
    }
}

/// A body in the scene, tagged by `kind` in JSON.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entity {
    /// `"kind": "black_hole"`.
    BlackHole(BlackHole),
}

impl Entity {
    /// Every `kind` value this build knows, in documentation order.
    pub const KINDS: &[&str] = &["black_hole"];

    /// The optional, scene-unique `id`.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::BlackHole(bh) => bh.id.as_deref(),
        }
    }
}

/// A black hole. Milestone 1: Schwarzschild (spin 0) at the spatial origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlackHole {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Mass M in geometric units; finite and positive.
    pub mass: f64,
    /// Dimensionless spin a/M; must be 0 until Kerr arrives (milestone 2).
    pub spin: f64,
    /// Spatial position; must be the origin in milestone 1.
    pub position: [f64; 3],
}

/// A camera carried by a static observer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    /// Projection model.
    pub model: CameraModel,
    /// Coordinate time t of the camera event.
    pub time: f64,
    /// Spatial position (x, y, z) of the camera event.
    pub position: [f64; 3],
    /// Point the camera looks at; the view direction is `look_at − position`.
    pub look_at: [f64; 3],
    /// Approximate up direction; must not be parallel to the view direction.
    pub up: [f64; 3],
    /// Vertical field of view in degrees, in (0, 180).
    pub vertical_fov_deg: f64,
    /// Image width in pixels, 1..=16384.
    pub width: u32,
    /// Image height in pixels, 1..=16384.
    pub height: u32,
}

/// Camera projection models.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraModel {
    /// Ideal pinhole (rectilinear) projection.
    Pinhole,
}

/// The sky sphere: rays crossing r = `r_sky` outward terminate SKY.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Sky {
    /// Euclidean coordinate radius of the sky sphere; default 1e4.
    pub r_sky: f64,
    /// What is painted on the sky sphere.
    pub pattern: SkyPattern,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            r_sky: 1e4,
            pattern: SkyPattern::NumberedGrid,
        }
    }
}

/// Sky textures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyPattern {
    /// The numbered latitude-longitude grid of the validation figures.
    NumberedGrid,
    /// A procedural star field with a Milky Way band, for the showcase's
    /// demo scenes. Only the GPU column paints it; the oracle paints the
    /// numbered grid, its validation sky, whatever the pattern.
    Stars,
}

/// CPU oracle settings. Every field may be omitted; the defaults equal
/// `oracle::Settings::default()` (the `cli` crate tests that they agree).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OracleSettings {
    /// Relative tolerance of the Dormand-Prince step control, in (0, 1e-3].
    pub rtol: f64,
    /// Absolute tolerance of the Dormand-Prince step control, in (0, 1e-3].
    pub atol: f64,
    /// Relative capture margin δ, in (0, 0.5).
    pub capture_delta: f64,
    /// Accepted-step budget per ray, at least 1.
    pub max_steps: u32,
    /// Largest allowed relative null-constraint drift: positive and at least
    /// 1e3 × max(rtol, atol), since drift accumulates with the step count.
    pub null_tolerance: f64,
}

impl Default for OracleSettings {
    fn default() -> Self {
        Self {
            rtol: 1e-12,
            atol: 1e-12,
            capture_delta: 1e-2,
            max_steps: 1_000_000,
            null_tolerance: 1e-6,
        }
    }
}
