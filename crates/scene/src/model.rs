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
    /// Bodies in the scene: a black hole, or (Showcase Demo 6) warp
    /// bubbles, a hull and the environment around them; an empty list is
    /// flat (Minkowski) spacetime under the sky.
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
        self.entities.iter().find_map(|entity| match entity {
            Entity::BlackHole(bh) => Some(bh),
            _ => None,
        })
    }

    /// The scene's hull, if it has one (at most one).
    pub fn hull(&self) -> Option<&Hull> {
        self.entities.iter().find_map(|entity| match entity {
            Entity::Hull(hull) => Some(hull),
            _ => None,
        })
    }

    /// The scene's environment, if it has one (at most one).
    pub fn environment(&self) -> Option<&Environment> {
        self.entities.iter().find_map(|entity| match entity {
            Entity::Environment(environment) => Some(environment),
            _ => None,
        })
    }

    /// The scene's warp bubbles, in file order.
    pub fn warp_bubbles(&self) -> impl Iterator<Item = &WarpBubble> {
        self.entities.iter().filter_map(|entity| match entity {
            Entity::WarpBubble(bubble) => Some(bubble),
            _ => None,
        })
    }

    /// The spacetime of the scene's warp bubbles, if it has any. Validation
    /// has built it once already, so it cannot fail here.
    pub fn flat_slice(&self) -> Option<metric::FlatSlice> {
        let bubbles: Vec<metric::WarpBubble> =
            self.warp_bubbles().map(WarpBubble::metric).collect();
        (!bubbles.is_empty())
            .then(|| metric::FlatSlice::new(&bubbles).expect("the validator built these bubbles"))
    }
}

/// A body in the scene, tagged by `kind` in JSON.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entity {
    /// `"kind": "black_hole"`.
    BlackHole(BlackHole),
    /// `"kind": "hull"`: a craft's hull, a surface rays end on (Showcase
    /// Demo 6).
    Hull(Hull),
    /// `"kind": "environment"`: the ground, the sun and what stands on the
    /// ground around the scene (Showcase Demo 6, `docs/designs/s4-demo.md`,
    /// decision R4). Not a body: it holds the scene's surroundings, so
    /// adding it needed no schema version.
    Environment(Environment),
    /// `"kind": "warp_bubble"`: a warp bubble on flat spacetime (Showcase
    /// Demo 6, `docs/designs/s4-demo.md`, The bubble).
    WarpBubble(WarpBubble),
}

impl Entity {
    /// Every `kind` value this build knows, in documentation order.
    pub const KINDS: &[&str] = &["black_hole", "hull", "environment", "warp_bubble"];

    /// The optional, scene-unique `id`.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::BlackHole(bh) => bh.id.as_deref(),
            Self::Hull(hull) => hull.id.as_deref(),
            Self::Environment(environment) => environment.id.as_deref(),
            Self::WarpBubble(bubble) => bubble.id.as_deref(),
        }
    }
}

/// A warp bubble on flat spacetime: Alcubierre's top hat of radius R and
/// wall thickness 1/σ around a fixed centre, through which space streams
/// at speed v along ê and in which clocks run at the rate α₀
/// ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013);
/// `metric::FlatSlice`). With no flow and a clock rate of 1 it is flat
/// space. Lengths in the scene's unit, metres for the Showcase Demo 6
/// scenes; speeds in units of c.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarpBubble {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The bubble's fixed centre.
    pub centre: [f64; 3],
    /// Radius R of the top hat.
    pub radius: f64,
    /// The wall's thickness 1/σ.
    pub wall: f64,
    /// Speed v at which space streams through the core, at least 0.
    pub speed: f64,
    /// The flow's direction ê; need not be a unit vector, must not be zero.
    pub direction: [f64; 3],
    /// How fast clocks in the core run against clocks far away, α₀ > 0.
    pub clock_rate: f64,
    /// The top hat's shape: `sphere` (Alcubierre's, the default, left out
    /// of the canonical form so the scenes before it keep their revision
    /// ids) or `heart`, Lazar's (`metric::BubbleShape::Heart`).
    #[serde(default, skip_serializing_if = "BubbleShape::is_sphere")]
    pub shape: BubbleShape,
}

/// Warp bubble shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BubbleShape {
    /// Alcubierre's top hat about the centre.
    #[default]
    Sphere,
    /// Lazar's heart-shaped field around the craft
    /// (`docs/research/lazar-s4-optical-claims.md`, B5): the top hat of a
    /// limaçon of revolution dimpled on the axis against the flow.
    Heart,
}

impl BubbleShape {
    /// Whether this is the default, the sphere.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub fn is_sphere(&self) -> bool {
        *self == Self::Sphere
    }
}

impl WarpBubble {
    /// The metric's parameters of this bubble.
    pub fn metric(&self) -> metric::WarpBubble {
        metric::WarpBubble {
            centre: self.centre,
            radius: self.radius,
            sigma: 1.0 / self.wall,
            speed: self.speed,
            direction: self.direction,
            lapse: self.clock_rate,
            shape: match self.shape {
                BubbleShape::Sphere => metric::BubbleShape::Sphere,
                BubbleShape::Heart => metric::BubbleShape::Heart,
            },
        }
    }
}

/// A black hole at the spatial origin: Schwarzschild (`spin == 0`) or Kerr
/// (`0 < |spin| < 1`, spinning about `+z`, milestone 2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlackHole {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Mass M in geometric units; finite and positive.
    pub mass: f64,
    /// Dimensionless spin a/M in (−1, 1); 0 is Schwarzschild, non-zero is Kerr.
    pub spin: f64,
    /// Spatial position; must be the origin.
    pub position: [f64; 3],
}

/// A craft's hull: a solid of revolution about its local z axis, a surface
/// rays end on (class HULL). Lengths in the scene's unit, metres for the
/// Showcase Demo 6 scenes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hull {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The hull's profile.
    pub shape: HullShape,
    /// The centre of the hull's lowest point.
    pub position: [f64; 3],
    /// Rotation about the x axis, in degrees, in [−90, 90]: the craft's
    /// wobble as a static angle.
    pub tilt_deg: f64,
    /// Scale of the shape's nominal size, in [0.01, 10].
    pub scale: f64,
    /// The blue corona Lazar describes on the underside
    /// (`docs/research/lazar-s4-optical-claims.md`, A1, A2, A5, A7): a
    /// glow painted by the GPU column, a labelled non-GR layer, off by
    /// default. Left out of the canonical form when off, so the revision ids
    /// of the scenes before it are unchanged.
    #[serde(default, skip_serializing_if = "is_false")]
    pub corona: bool,
}

/// Whether `value` is false: serde's `skip_serializing_if` for flags that
/// joined schema version 1 off by default.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !*value
}

/// Hull profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HullShape {
    /// Bob Lazar's "Sport Model", 16.08 m across and 4.88 m tall at scale 1
    /// (`docs/research/lazar-s4-optical-claims.md`, D1).
    SportModel,
}

/// The surroundings of a Showcase Demo 6 scene: ground, sun and doors.
///
/// Coordinates are metres: x east, y north (UTM grid north for the Papoose
/// site), z up, the origin on the ground under the craft.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Which landscape.
    pub site: Site,
    /// Elevation grids of a measured site, nested, finest first; empty for a
    /// procedural one.
    #[serde(default)]
    pub terrain: Vec<TerrainGrid>,
    /// Height subtracted from the grids' heights, in metres, so the ground
    /// under the craft is at z ≈ 0.
    #[serde(default)]
    pub elevation_origin: f64,
    /// Seed of a procedural site's landscape and of every site's plants.
    #[serde(default)]
    pub seed: u32,
    /// Where the sun stands.
    pub sun: Sun,
    /// The hangar doors (Papoose only).
    #[serde(default)]
    pub doors: Doors,
}

/// Landscapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Site {
    /// The east shore of Papoose Lake, Nevada, from USGS 3DEP elevation
    /// (`docs/research/s4-site-and-scene.md`), with the S4 hangar doors.
    Papoose,
    /// A procedural Sonoran-style desert with no geographic claim.
    Arizona,
}

/// One square elevation grid centred on the origin: `samples` × `samples`
/// heights `cell` metres apart, sample (i, j) at x = (i + ½ − samples/2) ·
/// cell, y = (samples/2 − j − ½) · cell. The asset is a 16-bit greyscale PNG
/// in steps of [`TERRAIN_HEIGHT_STEP`] metres, named by its BLAKE3 hash in
/// the `assets/` folder beside the scene file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainGrid {
    /// Lowercase hexadecimal BLAKE3 hash of the asset file (64 digits).
    pub asset: String,
    /// Sample spacing in metres.
    pub cell: f64,
    /// Samples along each side.
    pub samples: u32,
}

/// Metres per unit of a terrain asset's 16-bit samples.
pub const TERRAIN_HEIGHT_STEP: f64 = 0.05;

/// The sun's direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sun {
    /// Degrees above the horizon, in [−90, 90].
    pub elevation_deg: f64,
    /// Degrees clockwise from north (+y), in [0, 360).
    pub azimuth_deg: f64,
}

/// The state of the S4 hangar doors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doors {
    /// Nine closed doors, one sloped panel with faint seams.
    #[default]
    Closed,
    /// The first, wider door open on a lamp-lit hangar.
    Open,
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
