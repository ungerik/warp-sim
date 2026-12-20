//! What surrounds a scene: the environment module of the integrator's shader
//! and what it reads (`docs/designs/s4-demo.md`, decision D11 B).
//!
//! ```text
//!  integrator pipeline = metric.wgsl ⊕ environment module ⊕ integrator.wgsl
//!
//!  stars   (env_stars.wgsl)   the numbered grid or the star sky; no
//!                             surfaces, no bind group of its own (Demo 1,
//!                             the validation scenes)
//!  desert  (env_desert.wgsl)  the ground, the hull, the sun and the sky
//!                             (Showcase Demo 6): @group(2) holds this
//!                             revision's DesertParams and the terrain's
//!                             heights and maximum pyramids
//!
//!  every accepted step ──► env_hit(chord) ──► miss │ GROUND │ HULL │ clear up to s
//!  a ray that ends     ──► env_shade (surface) or env_sky (SKY)
//! ```
//!
//! A [`crate::GpuJob`] without a [`Desert`] renders with the stars; one with
//! a desert renders with its pipelines, built the first time they are
//! needed. The terrain's textures are uploaded once per [`Terrain`] and
//! shared by every revision and session that renders it.

pub mod arizona;
pub mod atmosphere;
pub mod doors;
mod gpu;
#[cfg(test)]
mod probe;
pub mod sky;
pub mod terrain;

use std::sync::Arc;

pub(crate) use atmosphere::Atmosphere;
pub use doors::{DoorRow, papoose_terrain};
pub(crate) use gpu::{
    GpuPlants, GpuTerrain, PlantBaker, PlantKey, UNBAKED_PLANT_ORIGIN, desert_layout,
    plant_origin_covers, snap_plant_origin,
};
pub use terrain::{
    AssetBytes, AssetError, GridSpec, Layer, MAX_LAYERS, PLANET_RADIUS, SHRUB_MAX_RADIUS, Terrain,
    TerrainError,
};

use crate::layout::{DesertParams, TerrainLayer};

/// The desert's landscapes: what colours the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// The east shore of Papoose Lake, Nevada.
    Papoose,
    /// A procedural Sonoran-style desert.
    Arizona,
}

impl Site {
    /// `DesertParams.site`: WGSL `SITE_PAPOOSE` or `SITE_ARIZONA`.
    pub fn code(self) -> u32 {
        match self {
            Self::Papoose => 0,
            Self::Arizona => 1,
        }
    }
}

/// Bytes of one resumable shading (WGSL `Shade`, env_desert.wgsl): a desert
/// session keeps one per ray slot, so its batches are sized to fit them in
/// one binding too.
pub const SHADE_BYTES: u64 = 160;

/// `DesertParams.flags`: the scene has a hull (WGSL `DESERT_HULL`).
pub const FLAG_HULL: u32 = 1;
/// `DesertParams.flags`: the hangar door is open (WGSL `DESERT_DOORS_OPEN`).
pub const FLAG_DOORS_OPEN: u32 = 2;
/// `DesertParams.flags`: the site has the door row (WGSL `DESERT_DOORS`).
pub const FLAG_DOORS: u32 = 4;
/// `DesertParams.flags`: the hull glows with Lazar's corona, a non-GR layer
/// (WGSL `DESERT_CORONA`).
pub const FLAG_CORONA: u32 = 8;

/// The sine of the sun's elevation below which the desert's sky shows the
/// stars, fading in until the sun is 6° below the horizon (WGSL
/// `NIGHT_SUN_Z`): 2° above it, where Hillaire's sky still outshines them.
pub const NIGHT_SUN_Z: f64 = 0.034_899_496_702_500_97;

/// Where the hull stands.
#[derive(Clone, Debug, PartialEq)]
pub struct HullPose {
    /// The centre of its lowest point, in metres.
    pub position: [f64; 3],
    /// Rotation about the x axis, in degrees.
    pub tilt_deg: f64,
    /// Scale of the Sport Model's nominal 16.08 m by 4.88 m.
    pub scale: f64,
    /// Lazar's blue corona on its underside (a non-GR layer).
    pub corona: bool,
}

/// A desert environment as one revision renders it.
#[derive(Clone, Debug, PartialEq)]
pub struct Desert {
    pub site: Site,
    /// Shared by the revisions of a scene: its GPU textures are uploaded
    /// once.
    pub terrain: Arc<Terrain>,
    /// Unit vector towards the sun (x east, y north, z up).
    pub sun: [f64; 3],
    pub hull: Option<HullPose>,
    /// Seed of the ground's texture and the plants.
    pub seed: u32,
    /// The hangar doors cut into the terrain (Papoose), for their shading.
    pub doors: Option<DoorRow>,
    pub doors_open: bool,
    /// Height of the scene's z = 0 above the planet's surface, in metres:
    /// how much air lies above the scene.
    pub altitude: f64,
    /// Anti-aliasing samples per pixel, at least 1: the image is traced
    /// this many times, each through another point of every pixel, and
    /// shows their mean.
    pub samples: u32,
}

/// The samples a finished desert image takes (decision R7's required
/// proof: "done" is 16 samples).
pub const SAMPLES: u32 = 16;

/// Hermite interpolation from 0 at `edge0` to 1 at `edge1`, as WGSL's
/// (the terrain, the door row and the sky's light share it).
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The unit vector towards a sun `elevation_deg` above the horizon and
/// `azimuth_deg` clockwise from north.
pub fn sun_direction(elevation_deg: f64, azimuth_deg: f64) -> [f64; 3] {
    let (e, a) = (elevation_deg.to_radians(), azimuth_deg.to_radians());
    [a.sin() * e.cos(), a.cos() * e.cos(), e.sin()]
}

impl Desert {
    /// The camera's distance from the planet's centre in km, for the sky's
    /// tables: the planet's radius, the scene's altitude and the camera's
    /// height, at least a metre above the surface (WGSL `planet_km`).
    pub(crate) fn camera_r(&self, camera_z: f64) -> f64 {
        atmosphere::ATMO_BOTTOM_KM + (self.altitude + camera_z).max(1.0) * 1e-3
    }

    /// Why the desert cannot be packed for the GPU, if it cannot.
    pub(crate) fn check(&self) -> Result<(), String> {
        let norm = self.sun.iter().map(|c| c * c).sum::<f64>().sqrt();
        if !((norm - 1.0).abs() < 1e-6) {
            return Err(format!(
                "the sun direction {:?} is not a unit vector",
                self.sun
            ));
        }
        if !self.altitude.is_finite() {
            return Err("the altitude must be finite".into());
        }
        if !(1..=256).contains(&self.samples) {
            return Err(format!("{} samples per pixel, not 1 to 256", self.samples));
        }
        // The scene validator's ranges, so every packed f32 stays finite.
        if let Some(hull) = &self.hull
            && !((0.01..=10.0).contains(&hull.scale)
                && hull.tilt_deg.is_finite()
                && hull.position.iter().all(|c| c.abs() <= 1e5))
        {
            return Err(format!(
                "the hull's pose {hull:?} is not within 100 km of the origin, scaled 0.01 to 10"
            ));
        }
        Ok(())
    }

    /// Whether the sun stands low enough for the stars to show
    /// (env_desert.wgsl's NIGHT_SUN_Z, where its night sky starts to fade
    /// in).
    pub fn night(&self) -> bool {
        self.sun[2] < NIGHT_SUN_Z
    }

    /// The `@group(2) @binding(0)` parameters (with no baked plant grid).
    #[cfg(test)]
    pub(crate) fn params(&self) -> DesertParams {
        self.params_with_plants(UNBAKED_PLANT_ORIGIN)
    }

    /// The `@group(2) @binding(0)` parameters with the baked plant grid's cell
    /// origins `(shrub_ix, shrub_iy, tree_ix, tree_iy)`.
    pub(crate) fn params_with_plants(&self, plant_origin: [i32; 4]) -> DesertParams {
        let terrain = &self.terrain;
        let mut layers = [TerrainLayer::default(); MAX_LAYERS];
        for (l, (out, layer)) in layers.iter_mut().zip(terrain.layers()).enumerate() {
            *out = TerrainLayer {
                west: layer.west as f32,
                north: layer.north as f32,
                cell: layer.cell as f32,
                band: terrain.band(l) as f32,
                columns: layer.columns,
                rows: layer.rows,
                levels: terrain::levels(layer),
                shrub_rise: terrain.shrub_rise(l),
            };
        }
        let top = terrain.top();
        let light = sky::light(self.sun, self.altitude);
        let v4 = |v: [f64; 3], w: f64| [v[0] as f32, v[1] as f32, v[2] as f32, w as f32];
        let (mut hull_origin, mut axes, mut flags) = ([0.0; 4], [[0.0; 4]; 3], 0);
        if let Some(hull) = &self.hull {
            let (s, c) = hull.tilt_deg.to_radians().sin_cos();
            hull_origin = v4(hull.position, 1.0 / hull.scale);
            axes = [
                v4([1.0, 0.0, 0.0], 0.0),
                v4([0.0, c, s], 0.0),
                v4([0.0, -s, c], 0.0),
            ];
            flags |= FLAG_HULL;
            if hull.corona {
                flags |= FLAG_CORONA;
            }
        }
        if self.doors_open {
            flags |= FLAG_DOORS_OPEN;
        }
        let (mut door_start, mut door_axes, mut door_size) = ([0.0; 4], [0.0; 4], [0.0; 4]);
        if let Some(row) = &self.doors {
            flags |= FLAG_DOORS;
            door_start = v4([row.start[0], row.start[1], row.floor], row.height);
            door_axes = v4(
                [row.along[0], row.along[1], row.angle_deg.to_radians().tan()],
                row.header,
            );
            door_size = v4([row.length, row.yard, 0.0], 0.0);
        }
        DesertParams {
            layers,
            sun: v4(self.sun, 0.0),
            sun_light: v4(light.sun, 0.0),
            sky_light: v4(light.sky, 0.0),
            hull_origin,
            hull_x: axes[0],
            hull_y: axes[1],
            hull_z: axes[2],
            door_start,
            door_axes,
            door_size,
            layer_count: terrain.layers().len() as u32,
            site: self.site.code(),
            seed: self.seed,
            flags,
            base: terrain.base() as f32,
            top: top + 0.01,
            altitude: self.altitude as f32,
            exposure: light.exposure as f32,
            plant_origin,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A desert on a flat 2 × 2 grid with a hull, the doors and the door
    /// open: every flag set.
    fn desert() -> Desert {
        let layer = Layer {
            west: -10.0,
            north: 10.0,
            cell: 20.0,
            columns: 2,
            rows: 2,
            heights: vec![0.0; 4],
        };
        Desert {
            site: Site::Papoose,
            terrain: std::sync::Arc::new(Terrain::new(vec![layer], 0.0)),
            sun: sun_direction(35.0, 220.0),
            hull: Some(HullPose {
                position: [0.0, 0.0, 3.0],
                tilt_deg: 0.0,
                scale: 2.0,
                corona: false,
            }),
            seed: 1,
            doors: Some(DoorRow::papoose()),
            doors_open: true,
            altitude: 1388.5,
            samples: SAMPLES,
        }
    }

    // Value: protects=a GpuJob's desert is refused before any GPU work when it is curved spacetime, a sun that is not a unit vector, no or too many samples, or a hull pose whose packed f32 would not be finite; fails_when=Desert::check or GpuJob::validate drops a rule (GpuJob is public: the CLI, the web crate and tests build it, not only the scene validator); why_new=review finding (no test reached these guards); seam=none; no_claim=the scene validator's own messages
    #[test]
    fn a_desert_job_is_refused_before_any_gpu_work() {
        let ok = crate::GpuJob {
            metric: metric::Analytic::Minkowski,
            desert: Some(desert()),
            ..crate::job::tests::job()
        };
        ok.validate().expect("a valid desert job");
        type Edit = fn(&mut crate::GpuJob);
        let broken: [(&str, Edit); 7] = [
            ("curved", |j| {
                j.metric = metric::Analytic::Schwarzschild { mass: 1.0 }
            }),
            ("sun", |j| j.desert.as_mut().unwrap().sun = [0.0, 0.0, 2.0]),
            ("no samples", |j| j.desert.as_mut().unwrap().samples = 0),
            ("257 samples", |j| j.desert.as_mut().unwrap().samples = 257),
            ("tiny hull", |j| {
                j.desert.as_mut().unwrap().hull.as_mut().unwrap().scale = 1e-300
            }),
            ("far hull", |j| {
                j.desert.as_mut().unwrap().hull.as_mut().unwrap().position[1] = 1e300
            }),
            ("altitude", |j| {
                j.desert.as_mut().unwrap().altitude = f64::NAN
            }),
        ];
        for (what, edit) in broken {
            let mut job = ok.clone();
            edit(&mut job);
            let err = job.validate().expect_err(what);
            assert_eq!(err.field, "desert", "{what}: {err}");
        }
    }

    // Value: protects=the desert's flags and frames reach the GPU as the shader reads them: the hull bit with 1/scale in hull_origin.w, the door row's bit, the open door's bit and the corona's each set only when the scene has them; fails_when=a flag is set from the wrong field, a bit is dropped, or the hull's scale is packed instead of its inverse; why_new=review finding (no test packed a desert's flags; tests/shader.rs pins the bits' values only); seam=none; no_claim=what the shader does with them (env_probe)
    #[test]
    fn the_desert_packs_its_flags_and_hull_frame() {
        let all = desert().params();
        assert_eq!(all.flags, FLAG_HULL | FLAG_DOORS | FLAG_DOORS_OPEN);
        assert_eq!(all.hull_origin, [0.0, 0.0, 3.0, 0.5]);
        let mut none = desert();
        none.hull = None;
        none.doors = None;
        none.doors_open = false;
        assert_eq!(none.params().flags, 0);
        let mut closed = desert();
        closed.doors_open = false;
        assert_eq!(closed.params().flags, FLAG_HULL | FLAG_DOORS);
        let mut glowing = closed.clone();
        glowing.hull.as_mut().unwrap().corona = true;
        assert_eq!(glowing.params().flags, FLAG_HULL | FLAG_DOORS | FLAG_CORONA);
        // No hull, no corona.
        glowing.hull = None;
        assert_eq!(glowing.params().flags, FLAG_DOORS);
    }

    #[test]
    fn the_sun_stands_where_its_angles_say() {
        let close = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-12);
        assert!(close(sun_direction(90.0, 0.0), [0.0, 0.0, 1.0]));
        assert!(close(sun_direction(0.0, 0.0), [0.0, 1.0, 0.0]), "north");
        assert!(close(sun_direction(0.0, 90.0), [1.0, 0.0, 0.0]), "east");
        let s = 0.5f64.sqrt();
        assert!(
            close(sun_direction(45.0, 270.0), [-s, 0.0, s]),
            "west, 45° up"
        );
    }
}
