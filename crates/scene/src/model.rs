//! The typed scene, schema version 1 (milestone 1).
//!
//! Field order here is irrelevant to the revision id: the canonical form
//! sorts keys. Every field is part of the canonical form, so adding one
//! changes the id of every scene and needs a schema version bump.
//!
//! Until the format's first release a version may gain values of an
//! existing field (the `stars` sky pattern joined version 1 with the
//! showcase, the `image` one with the photo sky): a build rejects a value
//! it does not know, as it rejects an unknown field, so a scene that uses a new value needs a build that has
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

    /// The scene's extremally charged black holes, in file order: the holes
    /// of a Majumdar–Papapetrou spacetime.
    pub fn charged_black_holes(&self) -> impl Iterator<Item = &ChargedBlackHole> {
        self.entities.iter().filter_map(|entity| match entity {
            Entity::ChargedBlackHole(hole) => Some(hole),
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

    /// The scene's interstellar voyage settings, if it has one (at most one).
    pub fn voyage(&self) -> Option<&Voyage> {
        self.entities.iter().find_map(|entity| match entity {
            Entity::Voyage(voyage) => Some(voyage),
            _ => None,
        })
    }

    /// The scene's wormhole, if it has one (at most one).
    pub fn wormhole(&self) -> Option<&Wormhole> {
        self.entities.iter().find_map(|entity| match entity {
            Entity::Wormhole(wormhole) => Some(wormhole),
            _ => None,
        })
    }

    /// The scene's 3D space-lattice overlay, if it has one (at most one).
    pub fn lattice(&self) -> Option<&Lattice> {
        self.entities.iter().find_map(|entity| match entity {
            Entity::Lattice(lattice) => Some(lattice),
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

    /// The scene's shift-vector lobes, in file order.
    pub fn shift_lobes(&self) -> impl Iterator<Item = &ShiftLobe> {
        self.entities.iter().filter_map(|entity| match entity {
            Entity::ShiftLobe(lobe) => Some(lobe),
            _ => None,
        })
    }

    /// The scene's lapse lobes, in file order.
    pub fn lapse_lobes(&self) -> impl Iterator<Item = &LapseLobe> {
        self.entities.iter().filter_map(|entity| match entity {
            Entity::LapseLobe(lobe) => Some(lobe),
            _ => None,
        })
    }

    /// The scene's timelike test-particle sets, in file order.
    pub fn test_particle_sets(&self) -> impl Iterator<Item = &TestParticleSet> {
        self.entities.iter().filter_map(|entity| match entity {
            Entity::TestParticleSet(set) => Some(set),
            _ => None,
        })
    }

    /// Every flat-slice ADM contributor (warp bubbles, shift-vector lobes and
    /// lapse lobes) converted to its `metric::WarpBubble` slot in file order.
    pub fn flat_slice_lobes(&self) -> Vec<metric::WarpBubble> {
        self.entities
            .iter()
            .filter_map(|entity| match entity {
                Entity::WarpBubble(b) => Some(b.metric()),
                Entity::ShiftLobe(s) => Some(s.metric()),
                Entity::LapseLobe(l) => Some(l.metric()),
                _ => None,
            })
            .collect()
    }

    /// The spacetime of the scene's warp bubbles, sculpted lobes, and/or
    /// comoving voyage frame, if it has any. Validation has built it once
    /// already, so it cannot fail here.
    pub fn flat_slice(&self) -> Option<metric::FlatSlice> {
        let bubbles = self.flat_slice_lobes();
        let bg = self.voyage().map_or([0.0; 3], Voyage::background_shift);
        (!bubbles.is_empty() || bg != [0.0; 3]).then(|| {
            metric::FlatSlice::with_background_shift(&bubbles, bg)
                .expect("the validator built this flat slice")
        })
    }

    /// The scene's analytic spacetime: a black hole is Schwarzschild at
    /// spin 0 and Kerr (physical spin `spin × mass`) otherwise, warp bubbles
    /// and lobes (or a voyage's comoving frame) a flat slice, charged black
    /// holes the Majumdar–Papapetrou spacetime, and nothing Minkowski.
    pub fn analytic(&self) -> metric::Analytic {
        let charged: Vec<metric::ChargedHole> = self
            .charged_black_holes()
            .map(ChargedBlackHole::metric)
            .collect();
        if !charged.is_empty() {
            return metric::Analytic::ChargedHoles(
                metric::MajumdarPapapetrou::new(&charged)
                    .expect("the validator built this spacetime"),
            );
        }
        if let Some(wormhole) = self.wormhole() {
            return metric::Analytic::Wormhole(wormhole.metric());
        }
        match (self.black_hole(), self.flat_slice()) {
            (Some(bh), _) if bh.spin == 0.0 => metric::Analytic::Schwarzschild { mass: bh.mass },
            (Some(bh), _) => metric::Analytic::Kerr {
                mass: bh.mass,
                spin: bh.spin * bh.mass,
            },
            (None, Some(slice)) => metric::Analytic::FlatSlice(slice),
            (None, None) => metric::Analytic::Minkowski,
        }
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
    /// `"kind": "voyage"`: interstellar flight surroundings (ship velocity
    /// relative to the stars, distance travelled, 3D foreground starfield,
    /// approaching spiral galaxy, and Doppler shift toggle).
    Voyage(Voyage),
    /// `"kind": "shift_lobe"`: a sculpted shift-vector lobe on flat spacetime
    /// with unit lapse (`α₀ = 1`, no time-rate control; milestone 2).
    ShiftLobe(ShiftLobe),
    /// `"kind": "lapse_lobe"`: a sculpted lapse lobe on flat spacetime with
    /// zero shift (`β = 0`, valid while the summed lapse stays positive;
    /// milestone 2).
    LapseLobe(LapseLobe),
    /// `"kind": "test_particle_set"`: a rake of timelike test particles
    /// integrated forward in coordinate time (milestone 2).
    TestParticleSet(TestParticleSet),
    /// `"kind": "lattice"`: a 3D cubic lattice of dot particles subdividing
    /// space around a black hole (or flat space), with particles flowing into
    /// gravity at the Gullstrand–Painlevé river speed `v = √(2M/r)`, or moved
    /// by the gravitational wave of an orbiting pair.
    Lattice(Lattice),
    /// `"kind": "charged_black_hole"`: one of up to four black holes that
    /// each carry as much electric charge as their mass allows and so stay
    /// at rest at any positions (the Majumdar–Papapetrou solution,
    /// `metric::MajumdarPapapetrou`). A scene with one holds nothing else
    /// but more of them.
    ChargedBlackHole(ChargedBlackHole),
    /// `"kind": "wormhole"`: a throat at the origin that joins the scene's
    /// universe to a second one (Showcase Demo 5).
    Wormhole(Wormhole),
}

impl Entity {
    /// Every `kind` value this build knows, in documentation order.
    pub const KINDS: &[&str] = &[
        "black_hole",
        "hull",
        "environment",
        "warp_bubble",
        "voyage",
        "shift_lobe",
        "lapse_lobe",
        "test_particle_set",
        "lattice",
        "charged_black_hole",
        "wormhole",
    ];

    /// The optional, scene-unique `id`.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::BlackHole(bh) => bh.id.as_deref(),
            Self::Hull(hull) => hull.id.as_deref(),
            Self::Environment(environment) => environment.id.as_deref(),
            Self::WarpBubble(bubble) => bubble.id.as_deref(),
            Self::Voyage(voyage) => voyage.id.as_deref(),
            Self::ShiftLobe(lobe) => lobe.id.as_deref(),
            Self::LapseLobe(lobe) => lobe.id.as_deref(),
            Self::TestParticleSet(set) => set.id.as_deref(),
            Self::Lattice(lattice) => lattice.id.as_deref(),
            Self::ChargedBlackHole(hole) => hole.id.as_deref(),
            Self::Wormhole(wormhole) => wormhole.id.as_deref(),
        }
    }
}

fn default_true() -> bool {
    true
}

// The site's defaults (DEFAULT_GALAXY_DISTANCE and DEFAULT_GALAXY_RADIUS in
// site/src/live/voyage.ts): a scene file without these fields renders the
// same galaxy in `warp-sim render` as on the live canvas.
fn default_galaxy_distance() -> f64 {
    72.0
}

fn default_galaxy_radius() -> f64 {
    12.5
}

fn default_lattice_spacing() -> f64 {
    8.0
}

fn default_lattice_extent() -> f64 {
    36.0
}

fn default_lattice_dots_per_edge() -> u32 {
    20
}

fn default_wave_mass() -> f64 {
    1.0
}

fn default_wave_separation() -> f64 {
    10.0
}

fn default_wave_magnification() -> f64 {
    60.0
}

/// What moves the 3D cubic lattice: gravitational inflow, or a passing wave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LatticeFlowMode {
    /// Continuous Gullstrand–Painlevé river of space: 3D cubes start straight
    /// and bend dynamically inward into the black hole at `v = √(2M/r)` in a
    /// seamless two-phase cycle so space flows endlessly into the horizon.
    #[default]
    River,
    /// Single-wave dynamic fall from a starting cubic grid: one pure 3D cubic
    /// lattice begins ruler-straight at `phase = 0` and dynamically bends
    /// inward as gravity pulls every edge into the black hole.
    Fall,
    /// Fixed straight 3D cubic edges (bent purely by GR light-ray curvature),
    /// with dot particles streaming along each edge toward the black hole at
    /// the Gullstrand–Painlevé river speed `v = √(2M/r)`.
    Edge,
    /// The gravitational wave of two orbiting black holes, travelling outward
    /// through the lattice in flat space; the lattice's `wave` block describes
    /// the pair.
    Wave,
}

/// Two equal black holes on a circular orbit in the x-y plane around the
/// origin, and how the wave they send out is drawn in the lattice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LatticeWave {
    /// The pair's total mass M in scene units (default 1.0).
    #[serde(default = "default_wave_mass")]
    pub total_mass: f64,
    /// The distance between the holes at `phase = 0`, at least 6 M
    /// (default 10.0).
    #[serde(default = "default_wave_separation")]
    pub separation: f64,
    /// How many times larger than it is the wave is drawn (default 60.0).
    #[serde(default = "default_wave_magnification")]
    pub magnification: f64,
    /// Half the thickness of the layer of lattice drawn around the orbital
    /// plane, or 0 (default) for the whole sphere. A layer's horizontal sheets
    /// lie half a `spacing` above and below the plane and then every `spacing`,
    /// so a layer thinner than half a `spacing` shows only upright edges.
    #[serde(default)]
    pub slab: f64,
    /// Draw the undisturbed lattice faintly beside the moving one (default
    /// true).
    #[serde(default = "default_true")]
    pub reference: bool,
    /// Let the orbit shrink as the wave carries energy away, stopping at a
    /// separation of 6 M (default false).
    #[serde(default)]
    pub inspiral: bool,
}

impl LatticeWave {
    /// The pair and its wave.
    pub fn source(&self) -> metric::BinaryWave {
        metric::BinaryWave {
            total_mass: self.total_mass,
            separation: self.separation,
            inspiral: self.inspiral,
        }
    }
}

/// 3D cubic lattice of glowing dot particles around a black hole (or flat
/// space for comparison), painted by the GPU column only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lattice {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Cube edge length L in scene units (default 8.0).
    #[serde(default = "default_lattice_spacing")]
    pub spacing: f64,
    /// Outer spherical radius of the cubic lattice in scene units (default 36.0).
    #[serde(default = "default_lattice_extent")]
    pub extent: f64,
    /// Flow time coordinate t (in units of M) driving particle motion along
    /// edges or radial river infall, or in the wave mode the time t in scene
    /// units (default 0.0).
    #[serde(default)]
    pub phase: f64,
    /// Particle motion mode: `river` (default), `fall`, `edge` or `wave`.
    #[serde(default)]
    pub flow_mode: LatticeFlowMode,
    /// Colour particles by local Gullstrand–Painlevé inflow speed
    /// `v/c = √(2M/r)`, or in the wave mode each place by how much the wave
    /// stretches (warm) or squeezes (cool) distances around the pair there
    /// (default true).
    #[serde(default = "default_true")]
    pub speed_color: bool,
    /// Nominal dot particle count per cube edge (default 20, range 4..=48).
    #[serde(default = "default_lattice_dots_per_edge")]
    pub dots_per_edge: u32,
    /// The orbiting pair of the `wave` flow mode, which needs it; no other
    /// mode has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wave: Option<LatticeWave>,
}

/// How a [`Wormhole`]'s mouth opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WormholeShape {
    /// Ellis's wormhole: the circumference radius is r = √(ρ² + l²) at the
    /// distance l from the throat, whose radius ρ sets everything.
    Ellis,
    /// The wormhole of the film *Interstellar*: a tunnel of constant radius
    /// (`tunnel_length`) with a mouth that opens over `lensing_width`
    /// ([James et al. 2015](https://arxiv.org/abs/1502.03809)).
    Interstellar,
    /// Ellis's r(l) with the pull of a `mass` m, the black bounce of
    /// [Simpson and Visser 2019](https://arxiv.org/abs/1812.07114): a black
    /// hole while the throat's radius is at most 2m, a wormhole one can fly
    /// through and back beyond.
    BlackBounce,
}

/// A lamp dropped towards a black bounce: it falls with the river of space
/// (`metric::beacon`), flashing once in `metric::beacon::FLASH_PERIOD` of its
/// own time, and beyond the throat turns round to fly back.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beacon {
    /// Where it is dropped, on the near side.
    pub from: [f64; 3],
    /// The camera's time since the drop.
    pub time: f64,
}

/// The side of a [`Wormhole`]'s throat the camera is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WormholeSide {
    /// The side whose stars are the scene's `sky`.
    #[default]
    Near,
    /// The other universe.
    Far,
}

/// What waits on a [`Wormhole`]'s far side: the sky there, and the body a
/// flight along x arrives at, painted by the GPU column under star skies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WormholeDestination {
    /// Clouds of thin glowing gas with lanes of dust, and a spiral galaxy.
    Nebula,
    /// A dark sky full of stars, with two small nebulae.
    #[default]
    DeepSky,
    /// A banded gas giant with a moon (`metric::destination`).
    GasGiant,
    /// A spinning black hole with an accretion disk
    /// (`metric::destination`), whose light rays the GPU column traces.
    BlackHole,
}

/// A wormhole with its throat at the origin, traversable unless it is a
/// `BlackBounce` with a horizon.
///
/// Each side of the throat has its own copy of the scene's coordinates, in
/// which the throat is the sphere |x⃗| = `throat_radius` and a point's
/// distance from it is |x⃗| − `throat_radius`; `camera_side` says whose the
/// camera's position is given in. The far side's coordinates are mirrored
/// along x, so a flight along the x axis runs straight on through the throat
/// from (d, 0, 0) on one side to (−d, 0, 0) on the other
/// (`metric::Wormhole`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wormhole {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub shape: WormholeShape,
    /// ρ, the throat's circumference over 2π.
    pub throat_radius: f64,
    /// 2a, the length of the tunnel of constant radius (`interstellar` only,
    /// which requires it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tunnel_length: Option<f64>,
    /// W, how much wider than the throat the mouth is where it leans at 45° in
    /// the embedding diagram, half opened (`interstellar` only,
    /// which requires it): a small one hides the bent starlight in a thin
    /// ring around the mouth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lensing_width: Option<f64>,
    /// m, the mass whose pull the shape has (`black_bounce` only, which
    /// requires it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    /// A lamp falling in (`black_bounce` only), painted by the GPU column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beacon: Option<Beacon>,
    /// The side the camera is on (default `near`).
    #[serde(default)]
    pub camera_side: WormholeSide,
    /// What the far side looks like (default `deep_sky`).
    #[serde(default)]
    pub destination: WormholeDestination,
}

impl Wormhole {
    /// The spacetime both columns trace.
    pub fn metric(&self) -> metric::Wormhole {
        metric::Wormhole {
            throat_radius: self.throat_radius,
            shape: match self.shape {
                WormholeShape::Ellis => metric::WormholeShape::Ellis,
                // The validator requires both lengths.
                WormholeShape::Interstellar => metric::WormholeShape::Interstellar {
                    half_length: 0.5 * self.tunnel_length.unwrap_or_default(),
                    lensing_mass: self.lensing_width.unwrap_or_default()
                        / metric::LENSING_WIDTH_OVER_M,
                },
                WormholeShape::BlackBounce => metric::WormholeShape::BlackBounce {
                    mass: self.mass.unwrap_or_default(),
                    orientation: metric::KerrSchildOrientation::Outgoing,
                },
            },
            side: match self.camera_side {
                WormholeSide::Near => metric::WormholeSide::Near,
                WormholeSide::Far => metric::WormholeSide::Far,
            },
        }
    }
}

/// Interstellar voyage surroundings for the relativistic & superluminal
/// spaceship-cockpit demo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voyage {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Ship velocity vector v⃗ (units of c) relative to the distant stars and
    /// spiral galaxy; sets the asymptotic background shift β_∞ = −v⃗.
    pub velocity: [f64; 3],
    /// Distance travelled along the flight path from the start (interstellar
    /// units; drives 3D star parallax and galaxy approach).
    #[serde(default)]
    pub distance: f64,
    /// Apply physical relativistic Doppler colour shift and Planck beaming.
    #[serde(default = "default_true")]
    pub doppler: bool,
    /// Render the approaching spiral galaxy ahead.
    #[serde(default = "default_true")]
    pub galaxy: bool,
    /// Render the 3D foreground starfield streaming past.
    #[serde(default = "default_true")]
    pub starfield: bool,
    /// Starting distance from the origin to the spiral galaxy centre.
    #[serde(default = "default_galaxy_distance")]
    pub galaxy_distance: f64,
    /// Visual radius of the spiral galaxy disk (interstellar units).
    #[serde(default = "default_galaxy_radius")]
    pub galaxy_radius: f64,
    /// Output extended-range HDR colours (`ExtendedSrgb` > 1.0) for HDR
    /// displays; defaults to `false` (SDR `[0, 1]`) for 8-bit PNG stills.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hdr: bool,
    /// Non-GR camera-optics layer (Premises 5–6): linear-HDR hierarchical
    /// Karis/Jimenez bloom and subtle aperture diffraction spikes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bloom: bool,
    /// Non-GR camera-optics layer (Premises 5–6): smooth HDR auto-exposure /
    /// eye adaptation balancing bright blueshifted forward views and dimmed
    /// redshifted rear views.
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto_exposure: bool,
    /// Non-GR camera-optics layer (Premises 5–6): optional subtle optical
    /// lens vignette (`cos⁴` corner falloff), off by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub vignette: bool,
    /// Camera observer frame: `false` (default, omitted from canonical JSON so
    /// existing cockpit scenes keep their revision ids) places the camera at
    /// rest inside the comoving bubble; `true` places the camera at rest in
    /// the external universe (`u' = (1, -v)` in comoving coordinates) watching
    /// the bubble pass across the view. `camera.position` stays in the
    /// bubble's coordinates x' = x − v t: a camera waiting at x₀ stands at
    /// x₀ − v t at time t, so a pass is a sweep of `camera.time` and
    /// `camera.position` together. On its own `camera.time` moves only the
    /// track lights.
    #[serde(default, skip_serializing_if = "is_false")]
    pub outside: bool,
    /// Only with `outside`: a ship at rest at the bubble's centre, lit by its
    /// own lamps. Painted by the GPU column only, as a desert's hull is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ship: bool,
    /// Only with `outside`: rows of lights at rest in the outside universe
    /// along the bubble's track. Painted by the GPU column only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_lights: Option<TrackLights>,
}

/// Rows of lights along a passing bubble's track, at rest in the outside
/// universe: eight rows parallel to the track, evenly spaced around it, with
/// one light each at every whole multiple of `spacing` along the track,
/// counted from where the bubble is at camera time 0.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackLights {
    /// Distance of every row from the track; the bubble must pass inside it.
    pub radius: f64,
    /// Distance between neighbouring lights of a row.
    pub spacing: f64,
}

impl Voyage {
    /// The asymptotic background shift β_∞ = −v⃗ of the ship's comoving
    /// frame.
    pub fn background_shift(&self) -> [f64; 3] {
        [-self.velocity[0], -self.velocity[1], -self.velocity[2]]
    }

    /// Coordinate 3-velocity of the camera observer in the comoving chart:
    /// `None` for the cockpit static observer `(1, 0, 0, 0)`, or
    /// `Some(β_∞) = Some(-v⃗)` for an outside observer at rest in external
    /// coordinates.
    pub fn observer_velocity(&self) -> Option<[f64; 3]> {
        self.outside.then(|| self.background_shift())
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

/// A sculpted shift-vector lobe on flat spacetime (`docs/designs/warp-sim.md`,
/// Editor and explanation views): pure shift vector `β = strength · f(r) · â`
/// with unit lapse (`α₀ = 1`, no time-rate control). Composes additively with
/// other shift lobes and lapse lobes via ADM composition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShiftLobe {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Lobe centre in scene units.
    pub centre: [f64; 3],
    /// Radius R of the lobe's core.
    pub radius: f64,
    /// Wall thickness 1/σ.
    pub wall: f64,
    /// Peak shift magnitude in units of c, `>= 0`.
    pub strength: f64,
    /// Aim vector `â`; need not be normalised, must not be zero.
    pub aim: [f64; 3],
    /// Lobe shape: `sphere` (default, omitted from canonical JSON) or `heart`.
    #[serde(default, skip_serializing_if = "BubbleShape::is_sphere")]
    pub shape: BubbleShape,
}

impl ShiftLobe {
    /// Converts this shift lobe to its flat-slice ADM slot (`lapse = 1.0`).
    pub fn metric(&self) -> metric::WarpBubble {
        metric::WarpBubble {
            centre: self.centre,
            radius: self.radius,
            sigma: 1.0 / self.wall,
            speed: self.strength,
            direction: self.aim,
            lapse: 1.0,
            shape: match self.shape {
                BubbleShape::Sphere => metric::BubbleShape::Sphere,
                BubbleShape::Heart => metric::BubbleShape::Heart,
            },
        }
    }
}

/// A sculpted lapse lobe on flat spacetime (`docs/designs/warp-sim.md`, Editor
/// and explanation views): pure local time-rate modification `α = 1 - (1 -
/// clock_rate) f(r)` with zero shift (`β = 0`). Valid while the summed lapse
/// across overlapping lobes stays strictly positive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LapseLobe {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Lobe centre in scene units.
    pub centre: [f64; 3],
    /// Radius R of the lobe's core.
    pub radius: f64,
    /// Wall thickness 1/σ.
    pub wall: f64,
    /// Local clock rate `α₀ > 0` in the core relative to infinity.
    pub clock_rate: f64,
    /// Lobe shape: `sphere` (default, omitted from canonical JSON) or `heart`.
    #[serde(default, skip_serializing_if = "BubbleShape::is_sphere")]
    pub shape: BubbleShape,
}

impl LapseLobe {
    /// Converts this lapse lobe to its flat-slice ADM slot (`speed = 0.0`).
    pub fn metric(&self) -> metric::WarpBubble {
        metric::WarpBubble {
            centre: self.centre,
            radius: self.radius,
            sigma: 1.0 / self.wall,
            speed: 0.0,
            direction: [0.0, 0.0, 1.0],
            lapse: self.clock_rate,
            shape: match self.shape {
                BubbleShape::Sphere => metric::BubbleShape::Sphere,
                BubbleShape::Heart => metric::BubbleShape::Heart,
            },
        }
    }
}

/// Descriptive medium label for a timelike test-particle rake.
///
/// All test particles follow free-fall timelike geodesics (`g_{μν} u^μ u^ν =
/// -1`) with no hydrodynamic pressure forces; the medium label documents the
/// physical scenario being probed (air parcels, water parcels, or collisionless
/// dust; `docs/designs/warp-sim.md`, Open Questions).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleMedium {
    /// Collisionless test dust (default, omitted from canonical JSON).
    #[default]
    Dust,
    /// Air parcel streamlines (free-fall geodesic approximation).
    Air,
    /// Water parcel streamlines (free-fall geodesic approximation).
    Water,
}

impl ParticleMedium {
    /// Whether this is the default medium (`dust`).
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub fn is_dust(&self) -> bool {
        *self == Self::Dust
    }
}

/// A rake of timelike test particles integrated forward in coordinate time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestParticleSet {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Descriptive medium label (`dust`, `air`, `water`).
    #[serde(default, skip_serializing_if = "ParticleMedium::is_dust")]
    pub medium: ParticleMedium,
    /// Centre of the initial particle rake.
    pub origin: [f64; 3],
    /// Half-extents of the rake along each coordinate axis (`>= 0`).
    pub span: [f64; 3],
    /// Initial coordinate 3-velocity `v^i = dx^i/dt` (must be strictly
    /// subluminal under the scene metric at each launch event).
    pub velocity: [f64; 3],
    /// Number of test particles in the rake (`1..=64`).
    pub count: u32,
    /// Forward coordinate-time duration `Δt > 0` to integrate each particle.
    pub duration: f64,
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
    /// A thin accretion disk in the hole's equatorial plane (Showcase
    /// Demo 2). Left out of the canonical form when absent, so the revision
    /// ids of the scenes before it are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<AccretionDisk>,
}

impl BlackHole {
    /// The disk's inner edge in scene units: its own `inner_radius`, or the
    /// prograde innermost stable circular orbit of this hole (6M without
    /// spin). `None` without a disk.
    pub fn disk_inner_radius(&self) -> Option<f64> {
        let disk = self.disk.as_ref()?;
        Some(
            disk.inner_radius.unwrap_or_else(|| {
                metric::kerr_prograde_isco_radius(self.mass, self.spin * self.mass)
            }),
        )
    }
}

/// A black hole with the largest electric charge its mass allows (|Q| = M),
/// at rest anywhere. Several of them repel each other electrically exactly
/// as strongly as they attract each other gravitationally, so they stay
/// where they are, and the spacetime around them is the exact
/// Majumdar–Papapetrou solution (`metric::MajumdarPapapetrou`). Real black
/// holes carry no such charge: this is a model that bends light much like a
/// real pair frozen at one instant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargedBlackHole {
    /// Optional label, unique within the scene; error messages use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Mass M (and charge) in geometric units; finite and positive.
    pub mass: f64,
    /// The point the hole's horizon is squeezed into in the solution's
    /// isotropic coordinates.
    pub position: [f64; 3],
}

impl ChargedBlackHole {
    /// The metric's parameters of this hole.
    pub fn metric(&self) -> metric::ChargedHole {
        metric::ChargedHole {
            position: self.position,
            mass: self.mass,
        }
    }
}

/// A geometrically thin, opaque-ish accretion disk in the black hole's
/// equatorial plane (`z = 0`), its gas on circular orbits turning with the
/// hole. Radii are Boyer-Lindquist radii in the scene's unit of length.
///
/// It glows as a blackbody of `temperature` in its own rest frame; the GPU
/// column sees it at the shifted temperature g·T, g the Doppler and
/// gravitational shift of the light between the orbiting gas and the
/// camera. Both integrators detect equatorial crossings (`DISK`); the emission,
/// streaks, shifts and colour grade are painted by the GPU column only. With a
/// `telescope` it is transparent radio-bright gas seen through a telescope's
/// blur instead ([`Telescope`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccretionDisk {
    /// The inner edge; the prograde innermost stable circular orbit when
    /// absent ([`BlackHole::disk_inner_radius`]). It must lie outside the
    /// prograde photon orbit (3M without spin), inside which no circular
    /// orbit exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner_radius: Option<f64>,
    /// The outer edge.
    pub outer_radius: f64,
    /// The gas's temperature in its rest frame, in kelvin (4500 K for the
    /// disk of the film Interstellar, James et al. 2015, arXiv:1502.03808).
    pub temperature: f64,
    /// The film look: the disk without its Doppler and gravitational shifts
    /// of colour and brightness, as the film Interstellar showed it (James
    /// et al. 2015, section 4.2). A labelled non-GR layer, off by default.
    /// Cannot be combined with `telescope`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub film_look: bool,
    /// The disk as a radio telescope images it, instead of the blackbody
    /// sheet (see [`Telescope`]). Cannot be combined with `film_look: true`.
    /// Left out of the canonical form when absent, so the revision ids of the
    /// scenes before it are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telescope: Option<Telescope>,
}

/// The telescope view of an accretion disk: what an array of radio dishes
/// such as the Event Horizon Telescope (EHT Collaboration 2019,
/// doi:10.3847/2041-8213/ab0ec7) would show of the hole.
///
/// It changes two things, both labelled simplifications:
///
/// - **The gas.** Instead of an opaque blackbody sheet, the disk is
///   transparent gas in the equatorial plane on circular orbits: each time a
///   ray crosses the plane at radius r it collects (r_in / r)⁴ · g⁴ (with
///   smooth inner and outer radial tapers), g the Doppler and gravitational
///   shift of the light (the thin-disk toy model of Gralla, Holz & Wald 2019,
///   arXiv:1906.00873, section III). The disk's `temperature` is still
///   required and validated to [`crate::DISK_TEMPERATURE_RANGE`], though
///   unused for radio emission, and the sky behind is black.
/// - **The instrument.** The picture is blurred with a round Gaussian beam
///   and shown in false colour, normalised to its brightest pixel. A real
///   interferometer reconstructs its image from sparse measurements; a blur
///   only stands in for its resolution.
///
/// Angles on the sky are in microarcseconds (µas). The camera stands in for
/// a far observer: a pixel that sees the hole's centre plane at a distance b
/// from the hole shows the sky at b / M · `gravitational_radius_uas`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Telescope {
    /// The angle the hole's gravitational radius GM/c² spans on the sky,
    /// θ_g = GM/(c²D) for a hole of mass M at distance D, in µas (3.8 for
    /// M87*, EHT Collaboration 2019, doi:10.3847/2041-8213/ab1141). Must be
    /// finite, positive, and representable as a normal `f32`.
    pub gravitational_radius_uas: f64,
    /// The beam: the full width at half maximum of the Gaussian blur, in
    /// µas (about 20 for the EHT at 1.3 mm); 0 is a perfect telescope. Must
    /// lie in `[0, MAX_TELESCOPE_BEAM_RADII * gravitational_radius_uas]`.
    pub beam_fwhm_uas: f64,
    /// A scale bar of this length in µas, drawn in the picture's lower left
    /// corner; none when absent. When present, must be finite, positive,
    /// representable as a normal `f32`, and fit within the rendered frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_bar_uas: Option<f64>,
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyPattern {
    /// The numbered latitude-longitude grid of the validation figures.
    NumberedGrid,
    /// A procedural star field with a Milky Way band, for the showcase's
    /// demo scenes. Only the GPU column paints it; the oracle paints the
    /// numbered grid, its validation sky, whatever the pattern.
    Stars,
    /// The star field, with each shadow in the colour of the charged black
    /// hole that swallowed the light (`metric::Analytic::captor`,
    /// `oracle::sky::captor_color`): false colours that tell the shadows of
    /// several holes apart. Only the GPU column paints it, like the stars.
    Captor,
    /// A picture wrapped around the sky sphere, written
    /// `{"image": {"asset": "<64 hex digits>", "projection": "panorama"}}`.
    /// Only the GPU column paints it, like the stars.
    Image(SkyImage),
}

/// A picture as a sky. The picture is not in the scene file: the scene
/// names it by the BLAKE3 hash of the image file's bytes, so the revision id
/// tells two pictures apart, and the file lies in the `assets/` folder
/// beside the scene file as `<hash>.png`, `<hash>.jpg` or `<hash>.jpeg`
/// (the convention of [`TerrainGrid`]'s height assets).
///
/// The type stands for one picture on one sphere and holds nothing about
/// which sphere, so a scene with a second sky (the far side of a wormhole)
/// can name a picture for it in the same way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkyImage {
    /// Lowercase hexadecimal BLAKE3 hash of the image file (64 digits).
    pub asset: String,
    /// How the picture lies on the sphere.
    pub projection: SkyProjection,
}

/// How a sky picture lies on the sky sphere. Both put the picture's centre
/// at the direction +y on the equator z = 0, upright with +z up, and seen
/// from inside the sphere unmirrored (its right-hand side towards +x).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyProjection {
    /// An equirectangular 360° × 180° panorama, twice as wide as high: the
    /// picture's columns are longitudes, its rows latitudes.
    Panorama,
    /// An ordinary photo: it spans 180° of longitude at its own aspect
    /// ratio and repeats mirrored in both directions, so it covers the
    /// whole sky without a seam.
    Mirrored,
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
