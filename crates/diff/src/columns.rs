//! A scene's columns of the validation ladder: the oracle job (column one)
//! and the GPU job (column three), mapped the one way `warp-sim render` and
//! the evidence page both use. The mapping lives here, inside the evidence
//! fingerprint (decision D18), so a change to it cannot leave the page's
//! claim "every scene file renders on its own with `warp-sim render`" true
//! only by hand.

use std::sync::Arc;

use metric::Analytic;
use oracle::{Camera, Job, JobError, PixelRecord, Settings};
use render::environment::{
    AssetBytes, Desert, DoorRow, GridSpec, HullPose, Site, Terrain, TerrainError, arizona,
    papoose_terrain, sun_direction,
};
use render::{
    Beacon, CameraRays, Destination, Disk, GpuJob, GpuRay, GpuSettings, Lattice, LatticeFlowMode,
    LatticeWave, Passing, Sky, SkyImage, SkyProjection, Voyage,
};
use scene::{Doors, RevisionId, Scene, SkyPattern, WormholeDestination};

use crate::acceptance::Geometry;

/// Everything `oracle::Job::new` takes besides the revision, and what the
/// GPU column paints on the sky and the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct JobInputs {
    pub metric: Analytic,
    pub camera: Camera,
    /// Optional camera observer coordinate 3-velocity `v = dx⃗/dt` (`u ∝ (1, v)`).
    /// `None` uses the metric's static observer; `Some(-v_bubble)` places an
    /// outside voyage camera at rest in external coordinates.
    pub observer_velocity: Option<[f64; 3]>,
    pub settings: Settings,
    /// The GPU column's sky; the oracle always paints the numbered grid.
    pub sky: Sky,
    /// The scene's environment and hull, which only the GPU column renders
    /// (`docs/designs/s4-demo.md`, decision D10 A: the oracle knows no
    /// surfaces).
    pub desert: Option<DesertInputs>,
    /// Interstellar voyage surroundings (3D foreground stars, approaching
    /// spiral galaxy, Doppler shift), painted by the GPU column.
    pub voyage: Option<Voyage>,
    /// The black hole's accretion disk (Showcase Demo 2): both columns detect
    /// equatorial crossings as `TerminationClass::Disk`; the GPU column also
    /// paints the glowing sheet's emission and colour grade.
    pub disk: Option<Disk>,
    /// 3D cubic space-lattice overlay, painted by the GPU column only.
    pub lattice: Option<Lattice>,
    /// What waits on a wormhole's far side, shown by the GPU column only: the
    /// oracle traces the wormhole alone.
    pub destination: Destination,
    /// A lamp falling into a black bounce, shown by the GPU column only.
    pub beacon: Option<Beacon>,
}

/// A scene's desert environment as the GPU column renders it, its terrain
/// loaded by [`load_terrain`].
#[derive(Clone, Debug, PartialEq)]
pub struct DesertInputs {
    /// The environment entity's path, for errors (`entities[i] (id)`).
    pub path: String,
    pub site: Site,
    /// The measured site's grids (empty for a procedural one).
    pub grids: Vec<GridSpec>,
    pub elevation_origin: f64,
    pub sun: [f64; 3],
    pub hull: Option<HullPose>,
    pub seed: u32,
    pub doors_open: bool,
    /// The ground, once loaded.
    pub terrain: Option<Arc<Terrain>>,
}

impl DesertInputs {
    /// Whether `other` is built from the same terrain as this one: then a
    /// loaded terrain serves both.
    pub fn same_terrain(&self, other: &Self) -> bool {
        (self.site, &self.grids, self.elevation_origin, self.seed)
            == (other.site, &other.grids, other.elevation_origin, other.seed)
    }
}

/// Maps a validated scene onto the oracle's inputs: a black hole becomes
/// Schwarzschild of its mass (spin 0 and the origin are guaranteed by
/// validation), warp bubbles a flat slice (validation built it once), no
/// metric entity is Minkowski; the camera event is (time, position) and its
/// forward vector `look_at − position`; the sky pattern is the GPU column's
/// sky.
pub fn inputs(scene: &Scene) -> JobInputs {
    let metric = scene.analytic();
    let c = &scene.camera;
    let camera = Camera {
        position: [c.time, c.position[0], c.position[1], c.position[2]],
        forward: [
            c.look_at[0] - c.position[0],
            c.look_at[1] - c.position[1],
            c.look_at[2] - c.position[2],
        ],
        up: c.up,
        vertical_fov_deg: c.vertical_fov_deg,
        width: c.width,
        height: c.height,
    };
    let o = &scene.oracle;
    let settings = Settings {
        r_sky: scene.sky.r_sky,
        capture_delta: o.capture_delta,
        rtol: o.rtol,
        atol: o.atol,
        max_steps: o.max_steps,
        null_tolerance: o.null_tolerance,
    };
    let sky = match &scene.sky.pattern {
        SkyPattern::NumberedGrid => Sky::NumberedGrid,
        SkyPattern::Stars => Sky::Stars,
        SkyPattern::Captor => Sky::Captor,
        // Named only: [`load_sky_image`] reads the picture.
        SkyPattern::Image(image) => Sky::Image(SkyImage::named(
            image.asset.clone(),
            match image.projection {
                scene::SkyProjection::Panorama => SkyProjection::Panorama,
                scene::SkyProjection::Mirrored => SkyProjection::Mirrored,
            },
        )),
    };
    let voyage = scene.voyage().map(|v| {
        let speed = (v.velocity[0] * v.velocity[0]
            + v.velocity[1] * v.velocity[1]
            + v.velocity[2] * v.velocity[2])
            .sqrt();
        let dir = if speed > 0.0 {
            [
                v.velocity[0] / speed,
                v.velocity[1] / speed,
                v.velocity[2] / speed,
            ]
        } else {
            [1.0, 0.0, 0.0]
        };
        let (ship_position, galaxy_position) = if v.outside {
            // Outside camera watches the bubble cross along `dir`: keep the
            // backdrop origin fixed and place the optional spiral galaxy behind
            // the track along z × dir (+y for a +x track).
            let cross = [-dir[1], dir[0], 0.0];
            let cn = (cross[0] * cross[0] + cross[1] * cross[1]).sqrt();
            let perp = if cn > 1e-9 {
                [cross[0] / cn, cross[1] / cn, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            (
                [0.0; 3],
                [
                    perp[0] * v.galaxy_distance,
                    perp[1] * v.galaxy_distance,
                    perp[2] * v.galaxy_distance - 1.2,
                ],
            )
        } else {
            (
                [
                    dir[0] * v.distance,
                    dir[1] * v.distance,
                    dir[2] * v.distance,
                ],
                [
                    dir[0] * v.galaxy_distance,
                    dir[1] * v.galaxy_distance,
                    dir[2] * v.galaxy_distance - 1.2,
                ],
            )
        };
        Voyage {
            ship_position,
            speed,
            galaxy_position,
            galaxy_radius: v.galaxy_radius,
            doppler: v.doppler,
            galaxy: v.galaxy,
            starfield: v.starfield,
            hdr: v.hdr,
            bloom: v.bloom,
            auto_exposure: v.auto_exposure,
            vignette: v.vignette,
            outside: v.outside,
            passing: Passing {
                ship_half_length: if v.ship {
                    scene.warp_bubbles().next().map_or(0.0, ship_half_length)
                } else {
                    0.0
                },
                lights: v.track_lights.map(|l| [l.radius, l.spacing]),
                // Without lights nothing reads it, and a cockpit's time may
                // be too large to multiply.
                track_offset: v.track_lights.map_or(0.0, |_| speed * c.time),
            },
            samples: render::VOYAGE_SAMPLES,
        }
    });
    let lattice = scene.lattice().map(|l| Lattice {
        spacing: l.spacing,
        extent: l.extent,
        phase: l.phase,
        flow_mode: match l.flow_mode {
            scene::LatticeFlowMode::River => LatticeFlowMode::River,
            scene::LatticeFlowMode::Fall => LatticeFlowMode::Fall,
            scene::LatticeFlowMode::Edge => LatticeFlowMode::Edge,
            scene::LatticeFlowMode::Wave => LatticeFlowMode::Wave,
        },
        speed_color: l.speed_color,
        dots_per_edge: l.dots_per_edge,
        wave: l.wave.as_ref().map(|w| LatticeWave {
            source: w.source(),
            magnification: w.magnification,
            slab: w.slab,
            reference: w.reference,
        }),
    });
    JobInputs {
        metric,
        camera,
        observer_velocity: scene.voyage().and_then(scene::Voyage::observer_velocity),
        settings,
        sky,
        desert: desert_inputs(scene),
        voyage,
        disk: disk_inputs(scene),
        lattice,
        beacon: scene.wormhole().and_then(|w| w.beacon).map(|b| Beacon {
            from: b.from,
            time: b.time,
        }),
        destination: scene
            .wormhole()
            .map_or(Destination::default(), |w| match w.destination {
                WormholeDestination::Nebula => Destination::Nebula,
                WormholeDestination::DeepSky => Destination::DeepSky,
                WormholeDestination::GasGiant => Destination::GasGiant,
                WormholeDestination::BlackHole => Destination::BlackHole,
            }),
    }
}

/// The fastest space may stream past the ship's ends, over what light covers
/// there: the ship hovers at rest in the bubble, which past 1 nothing can.
const SHIP_FLOW: f64 = 0.2;

/// Half the length of the ship in a passing bubble: 0.46 of the bubble's
/// radius, where a wall as thin as the page's leaves space flat to within a
/// few parts in a thousand, and less in a bubble that is mostly wall or so
/// fast that the little left of the wall's flow there tears at the ship.
pub fn ship_half_length(bubble: &scene::WarpBubble) -> f64 {
    let (radius, sigma) = (bubble.radius, 1.0 / bubble.wall);
    let q = (-2.0 * sigma * radius).exp();
    // v (1 − f), with Alcubierre's top hat f as metric::flat_slice writes it.
    let flow = |r: f64| {
        let d =
            1.0 + q * q + (2.0 * sigma * (r - radius)).exp() + (-2.0 * sigma * (r + radius)).exp();
        bubble.speed * (1.0 - (1.0 + q) * (1.0 + q) / d)
    };
    let most = SHIP_FLOW * bubble.clock_rate.min(1.0);
    let wanted = (0.46 * radius).min((radius - 1.5 * bubble.wall).max(0.2 * radius));
    if flow(wanted) <= most {
        return wanted;
    }
    let (mut fits, mut torn) = (0.0, wanted);
    for _ in 0..40 {
        let middle = 0.5 * (fits + torn);
        if flow(middle) <= most {
            fits = middle;
        } else {
            torn = middle;
        }
    }
    fits
}

/// The black hole's accretion disk, its inner edge resolved (the prograde
/// ISCO when the scene leaves it out).
fn disk_inputs(scene: &Scene) -> Option<Disk> {
    let bh = scene.black_hole()?;
    let disk = bh.disk.as_ref()?;
    Some(Disk {
        inner_radius: bh.disk_inner_radius()?,
        outer_radius: disk.outer_radius,
        temperature: disk.temperature,
        film_look: disk.film_look,
        telescope: disk.telescope.as_ref().map(|t| render::Telescope {
            gravitational_radius_uas: t.gravitational_radius_uas,
            beam_fwhm_uas: t.beam_fwhm_uas,
            scale_bar_uas: t.scale_bar_uas,
            samples: render::TELESCOPE_SAMPLES,
        }),
    })
}

/// The environment entity and the hull (validation allows a hull only
/// beside an environment).
fn desert_inputs(scene: &Scene) -> Option<DesertInputs> {
    let (index, environment) = scene
        .entities
        .iter()
        .enumerate()
        .find_map(|(i, e)| match e {
            scene::Entity::Environment(environment) => Some((i, environment)),
            _ => None,
        })?;
    let hull = scene.hull().map(|hull| HullPose {
        position: hull.position,
        tilt_deg: hull.tilt_deg,
        scale: hull.scale,
        corona: hull.corona,
    });
    Some(DesertInputs {
        path: scene::entity_path(index, environment.id.as_deref()),
        site: match environment.site {
            scene::Site::Papoose => Site::Papoose,
            scene::Site::Arizona => Site::Arizona,
        },
        grids: environment
            .terrain
            .iter()
            .map(|g| GridSpec {
                asset: g.asset.clone(),
                cell: g.cell,
                samples: g.samples,
            })
            .collect(),
        elevation_origin: environment.elevation_origin,
        sun: sun_direction(environment.sun.elevation_deg, environment.sun.azimuth_deg),
        hull,
        seed: environment.seed,
        doors_open: environment.doors == Doors::Open,
        terrain: None,
    })
}

/// Builds the ground of the inputs' desert, if they have one: from the
/// height assets of a measured site, or from the seed of a procedural one.
/// An asset that is missing, does not hash to its name or does not decode
/// is a scene error at its grid.
pub fn load_terrain(inputs: &mut JobInputs, assets: &AssetBytes) -> Result<(), Vec<scene::Issue>> {
    let Some(desert) = &mut inputs.desert else {
        return Ok(());
    };
    let terrain = match desert.site {
        Site::Papoose => papoose_terrain(&desert.grids, desert.elevation_origin, assets),
        Site::Arizona => Ok(arizona::terrain(desert.seed)),
    }
    .map_err(|TerrainError { grid, error }| {
        vec![scene::Issue {
            path: format!("{}.terrain[{grid}].asset", desert.path),
            message: error.to_string(),
        }]
    })?;
    desert.terrain = Some(Arc::new(terrain));
    Ok(())
}

/// Loads the picture of the inputs' sky, if the sky is one and the picture
/// is not loaded yet, from the asset the scene names. An asset that is
/// missing, does not hash to its name or is no picture is a scene error at
/// `sky.pattern.image.asset`.
pub fn load_sky_image(
    inputs: &mut JobInputs,
    assets: &AssetBytes,
) -> Result<(), Vec<scene::Issue>> {
    let Sky::Image(image) = &mut inputs.sky else {
        return Ok(());
    };
    if image.pixels.is_some() {
        return Ok(());
    }
    image.load(assets).map_err(|error| {
        vec![scene::Issue {
            path: "sky.pattern.image.asset".to_owned(),
            message: error.to_string(),
        }]
    })
}

/// Builds the oracle job. A `JobError` means the scene validator let
/// through something the oracle rejects; it is reported like a scene error,
/// under `camera`, `entities`, `sky.r_sky` or `oracle.<field>`.
pub fn oracle_job(inputs: &JobInputs, revision: RevisionId) -> Result<Job, Vec<scene::Issue>> {
    let job = Job::new_with_observer(
        inputs.metric,
        inputs.camera.clone(),
        inputs.observer_velocity,
        inputs.settings.clone(),
        *revision.as_bytes(),
    )
    .map_err(|err| vec![job_error_issue(&err)])?;
    match inputs.disk {
        Some(disk) => job
            .with_disk(disk.inner_radius, disk.outer_radius)
            .map_err(|err| vec![job_error_issue(&err)]),
        None => Ok(job),
    }
}

/// [`gpu_job`] at the step tolerance the pixel size calls for
/// ([`crate::tolerance::choose`]), and that choice.
pub fn chosen_gpu_job(
    inputs: &JobInputs,
    revision: RevisionId,
) -> Result<(GpuJob, crate::tolerance::Choice), Vec<scene::Issue>> {
    let choice = crate::tolerance::choose(&geometry(inputs));
    gpu_job(inputs, revision, choice.settings()).map(|job| (job, choice))
}

/// The GPU column's job for the same inputs: the oracle's camera tetrad
/// (both columns start each pixel's ray from the same f64 frame), the
/// scene's sky sphere, sky pattern and capture margin, the oracle's length
/// unit, and the f32 integrator's own `settings` (see [`crate::tolerance`]
/// for the ones the pixel size calls for).
pub fn gpu_job(
    inputs: &JobInputs,
    revision: RevisionId,
    settings: GpuSettings,
) -> Result<GpuJob, Vec<scene::Issue>> {
    let job = oracle_job(inputs, revision)?;
    let desert = match &inputs.desert {
        Some(d) => {
            let terrain = d.terrain.clone().ok_or_else(|| {
                vec![scene::Issue {
                    path: format!("{}.terrain", d.path),
                    message: "the terrain was not loaded".to_owned(),
                }]
            })?;
            Some(Desert {
                site: d.site,
                terrain,
                sun: d.sun,
                hull: d.hull.clone(),
                seed: d.seed,
                doors: (d.site == Site::Papoose).then(DoorRow::papoose),
                doors_open: d.doors_open,
                altitude: d.elevation_origin,
                samples: render::environment::SAMPLES,
            })
        }
        None => None,
    };
    Ok(GpuJob {
        sky: inputs.sky.clone(),
        desert,
        voyage: inputs.voyage,
        disk: inputs.disk,
        lattice: inputs.lattice,
        destination: inputs.destination,
        beacon: inputs.beacon,
        ..gpu_job_for(&job, settings)
    })
}

/// The GPU job of an oracle job, with the f32 integrator's `settings`,
/// painting the oracle's sky (the numbered grid) and matching the oracle's
/// thin equatorial disk geometry when present so `diff_oracle` and the
/// validation harness agree on `TerminationClass::Disk` rays.
pub fn gpu_job_for(job: &Job, settings: GpuSettings) -> GpuJob {
    let t = job.camera_tetrad();
    let camera = CameraRays {
        position: t.position,
        u: t.u,
        forward: t.forward,
        right: t.right,
        up: t.up,
        tan_half_fov: t.tan_half_fov,
        aspect: t.aspect,
        width: job.camera().width,
        height: job.camera().height,
    };
    let disk = job.disk().map(|d| Disk {
        inner_radius: d.inner_radius,
        outer_radius: d.outer_radius,
        temperature: 4500.0,
        film_look: false,
        telescope: None,
    });
    GpuJob {
        metric: *job.metric(),
        camera,
        r_sky: job.settings().r_sky,
        sky: Sky::NumberedGrid,
        desert: None,
        voyage: None,
        disk,
        lattice: None,
        destination: Default::default(),
        beacon: None,
        capture_delta: job.settings().capture_delta,
        length_unit: job.length_unit(),
        revision: job.revision(),
        settings,
    }
}

/// The image the two columns render, as the acceptance measure and the
/// GPU tolerance ([`crate::tolerance::choose`]) see it.
pub fn geometry(inputs: &JobInputs) -> Geometry {
    Geometry {
        width: inputs.camera.width,
        height: inputs.camera.height,
        vertical_fov_deg: inputs.camera.vertical_fov_deg,
        mass: match inputs.metric {
            Analytic::Schwarzschild { mass } => mass,
            // Scale critical radius 3 M (1 + ε_crit) to the outer (retrograde)
            // Kerr photon-orbit radius r_ph+(M, a) (reduces to 3M at a = 0).
            Analytic::Kerr { mass, spin } => {
                metric::kerr_outer_photon_orbit_radius(mass, spin) / 3.0
            }
            // Several holes hold light on rings around each and on paths
            // around them all. One hole's ring lies at ρ = m, a partner draws
            // it closer, and holes that have merged have that of their total
            // mass: the mask is a ball around each centre (the oracle's
            // min_radius is the distance to the nearest) that reaches as
            // much beyond that ring as the error law asks for.
            Analytic::ChargedHoles(holes) => {
                holes.total_mass() * crate::tolerance::charged_mask_radius()
                    / (3.0 * (1.0 + crate::acceptance::EPSILON_CRIT))
            }
            // No photon sphere to mask.
            Analytic::Minkowski | Analytic::FlatSlice(_) => 0.0,
            // Only the one with a mass; its light ring in the coordinates'
            // radius |x|, which the oracle's min_radius is.
            Analytic::Wormhole(w) => w
                .black_bounce()
                .map_or(0.0, |b| (b.throat + b.light_ring()) / 3.0),
        },
    }
}

/// A GPU ray as an oracle record ([`crate::gpu_record`]), so the GPU column
/// compares with the oracle's field by field.
pub fn gpu_record(ray: &GpuRay, inputs: &JobInputs) -> Result<PixelRecord, String> {
    crate::gpu_record(ray, &inputs.metric, inputs.camera.position[0])
}

fn job_error_issue(err: &JobError) -> scene::Issue {
    let (path, message) = match err {
        JobError::Camera(message) => ("camera".to_owned(), message),
        JobError::Settings {
            field: "r_sky",
            message,
        } => ("sky.r_sky".to_owned(), message),
        JobError::Settings { field, message } => (format!("oracle.{field}"), message),
        JobError::Metric(message) => ("entities".to_owned(), message),
    };
    scene::Issue {
        path,
        message: format!("rejected by the oracle: {message}"),
    }
}

#[cfg(test)]
mod tests {
    use geodesic::TerminationClass;
    use metric::TracingDirection;

    use super::*;

    fn fixture(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/scenes")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// A telescope view of two charged holes gets smaller steps than a wide
    /// one, and a mask around each hole.
    #[test]
    fn charged_holes_have_a_mask_and_a_tolerance_that_follows_the_pixel() {
        let demo = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../site/public/demo/two-black-holes/shadows-in-shadows.json"
        );
        let scene = scene::parse(&std::fs::read_to_string(demo).unwrap()).unwrap();
        let g = geometry(&inputs(&scene));
        // One M of mass in all: b − b_c is the Schwarzschild mask edge's.
        let edge = g.critical_radius();
        assert!((edge - 1.2809).abs() < 1e-4, "{edge}");
        let schwarzschild = crate::tolerance::impact_parameter(3.3, 1.0) - 3.0 * 3.0_f64.sqrt();
        assert!((edge + 2.0 + 1.0 / edge - 4.0 - schwarzschild).abs() < 1e-12);
        let chosen = crate::tolerance::choose(&g).tolerance;
        assert!(
            chosen < crate::tolerance::MAX_TOLERANCE,
            "a 4° view at {}×{}: {chosen}",
            g.width,
            g.height
        );
    }

    #[test]
    fn schwarzschild_scene_maps_onto_the_oracle() {
        let scene = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        let inputs = inputs(&scene);
        assert_eq!(inputs.metric, Analytic::Schwarzschild { mass: 1.0 });
        assert_eq!(
            inputs.camera,
            Camera {
                position: [0.0, 0.0, -30.0, 0.0],
                forward: [0.0, 30.0, 0.0],
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 60.0,
                width: 320,
                height: 180,
            }
        );
        assert_eq!(inputs.settings, Settings::default());
        assert_eq!(inputs.sky, Sky::NumberedGrid);
    }

    /// The star sky reaches the GPU job; the oracle's job has no sky to
    /// carry it.
    #[test]
    fn star_sky_scenes_paint_stars_on_the_gpu() {
        let mut value: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        value["sky"]["pattern"] = "stars".into();
        let inputs = inputs(&scene::parse(&value.to_string()).unwrap());
        assert_eq!(inputs.sky, Sky::Stars);
        let revision = RevisionId([3; 32]);
        let gpu = gpu_job(&inputs, revision, GpuSettings::default()).unwrap();
        assert_eq!(gpu.sky, Sky::Stars);
        let job = oracle_job(&inputs, revision).unwrap();
        assert_eq!(
            gpu_job_for(&job, GpuSettings::default()).sky,
            Sky::NumberedGrid
        );
    }

    // Value: protects=one disk temperature range for the scene validator and GpuJob::validate; fails_when=one side moves its bound and a scene the validator accepts fails as a GPU job (or the reverse); why_new=the range is now checked twice, in crates that do not depend on each other; seam=none; no_claim=the bounds' values
    #[test]
    fn scene_and_gpu_job_share_the_disk_temperature_range() {
        assert_eq!(
            scene::DISK_TEMPERATURE_RANGE,
            render::DISK_TEMPERATURE_RANGE
        );
    }

    // Value: protects=a scene's disk reaching the GPU job with its look, its outer edge, and the ISCO of the hole's own mass and spin as the inner edge when left out; fails_when=disk_inputs drops the disk or film_look, or passes the dimensionless spin as a (wrong edge for M != 1); why_new=disk_inputs is new and untested; seam=none; no_claim=the disk's pixels
    /// A scene's accretion disk reaches both the GPU job and the oracle job,
    /// its inner edge resolved to the prograde ISCO of a hole of mass 2 (so a
    /// spin passed in the wrong units shows); `gpu_job_for` mirrors the
    /// oracle's disk radii so `diff_oracle` agrees on `DISK` rays.
    #[test]
    fn a_scene_disk_reaches_the_gpu_job_with_its_inner_edge() {
        let scene = |disk: serde_json::Value| {
            let mut value: serde_json::Value =
                serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
            value["entities"][0]["mass"] = 2.0.into();
            value["entities"][0]["spin"] = 0.6.into();
            value["entities"][0]["disk"] = disk;
            scene::parse(&value.to_string()).unwrap()
        };
        let job_inputs = inputs(&scene(serde_json::json!({
            "outer_radius": 40.0, "temperature": 4500.0, "film_look": true
        })));
        let disk = job_inputs.disk.expect("the scene's disk");
        // The ISCO scales with the mass: 3.829 M at a = 0.6 M.
        assert!(
            (disk.inner_radius - 2.0 * 3.829_069).abs() < 1e-5,
            "{disk:?}"
        );
        assert_eq!(
            (disk.outer_radius, disk.temperature, disk.film_look),
            (40.0, 4500.0, true)
        );
        let revision = RevisionId([5; 32]);
        let gpu = gpu_job(&job_inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        assert_eq!(gpu.disk, Some(disk));
        let job = oracle_job(&job_inputs, revision).unwrap();
        assert_eq!(
            job.disk(),
            Some(geodesic::Disk {
                inner_radius: disk.inner_radius,
                outer_radius: disk.outer_radius,
                spin: 1.2,
            })
        );
        let for_oracle = gpu_job_for(&job, GpuSettings::default());
        let for_disk = for_oracle.disk.expect("gpu_job_for mirrors oracle disk");
        assert_eq!(
            (for_disk.inner_radius, for_disk.outer_radius),
            (disk.inner_radius, disk.outer_radius)
        );

        assert_eq!(disk.telescope, None);
        // Its telescope reaches the job, with the stills' samples.
        let seen = inputs(&scene(serde_json::json!({
            "outer_radius": 40.0, "temperature": 4500.0,
            "telescope": {"gravitational_radius_uas": 3.8, "beam_fwhm_uas": 20.0, "scale_bar_uas": 50.0}
        })))
        .disk
        .and_then(|d| d.telescope)
        .expect("the disk's telescope");
        assert_eq!(
            seen,
            render::Telescope {
                gravitational_radius_uas: 3.8,
                beam_fwhm_uas: 20.0,
                scale_bar_uas: Some(50.0),
                samples: render::TELESCOPE_SAMPLES,
            }
        );

        // A given inner edge wins, and the physical look is the default.
        let given = inputs(&scene(serde_json::json!({
            "inner_radius": 9.0, "outer_radius": 40.0, "temperature": 4500.0
        })))
        .disk
        .expect("the scene's disk");
        assert_eq!((given.inner_radius, given.film_look), (9.0, false));
        // No disk, none in the job.
        let plain = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        assert_eq!(inputs(&plain).disk, None);
    }

    // Value: protects=a scene's lattice reaches the GPU job and its RenderParams (spacing, extent, phase, dots; the hole's mass and spin, the flow mode's code, the speed colour), around a Kerr hole and in flat space; fails_when=inputs drops the lattice or maps a flow mode to another, or render_params swaps a lane or packs the hole's mass for flat space; why_new=the lattice mapping and packing are new and only the local GPU lane reached them; seam=none; no_claim=the lattice's pixels or that the codes match env_lattice.wgsl (render/tests/shader.rs)
    /// A scene's lattice reaches the GPU job's render parameters; the
    /// oracle's job traces the same rays without it.
    #[test]
    fn a_scene_lattice_reaches_the_gpu_render_params() {
        let mut value: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        value["entities"][0]["mass"] = 2.0.into();
        value["entities"][0]["spin"] = 0.6.into();
        value["entities"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "kind": "lattice", "spacing": 6.0, "extent": 40.0, "phase": 4.5,
                "flow_mode": "fall", "speed_color": false, "dots_per_edge": 12
            }));
        let job_inputs = inputs(&scene::parse(&value.to_string()).unwrap());
        let revision = RevisionId([6; 32]);
        let gpu = gpu_job(&job_inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        let p = gpu.render_params();
        assert_eq!(p.lattice, [6.0, 40.0, 4.5, 12.0]);
        // The spin goes out in length units, a = 0.6 · 2 M, as the shader's
        // horizon r_h = M + √(M² − a²) reads it.
        assert_eq!(
            p.lattice_meta,
            [2.0, 1.2, 1.0, 0.0],
            "mass, spin a, fall, no colour"
        );
        let job = oracle_job(&job_inputs, revision).unwrap();
        assert_eq!(gpu_job_for(&job, GpuSettings::default()).lattice, None);

        // Flat space: no hole to pull, the edge mode and its colours kept.
        let mut flat: serde_json::Value = serde_json::from_str(&fixture("minkowski.json")).unwrap();
        flat["entities"] = serde_json::json!([{ "kind": "lattice", "flow_mode": "edge" }]);
        let job_inputs = inputs(&scene::parse(&flat.to_string()).unwrap());
        let gpu = gpu_job(&job_inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        let p = gpu.render_params();
        assert_eq!(p.lattice, [8.0, 36.0, 0.0, 20.0], "the scene defaults");
        assert_eq!(p.lattice_meta, [0.0, 0.0, 2.0, 1.0]);

        // The wave of an orbiting pair: the block's fields, and its mass where
        // the other modes have the hole's.
        flat["entities"] = serde_json::json!([{
            "kind": "lattice", "flow_mode": "wave", "extent": 100.0, "phase": 7.0,
            "wave": { "total_mass": 2.0, "separation": 24.0, "magnification": 20.0,
                      "slab": 4.0, "reference": false }
        }]);
        let job_inputs = inputs(&scene::parse(&flat.to_string()).unwrap());
        let gpu = gpu_job(&job_inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        let p = gpu.render_params();
        assert_eq!(p.lattice, [8.0, 100.0, 7.0, 20.0]);
        assert_eq!(p.lattice_meta, [2.0, 0.0, 3.0, 1.0]);
        assert_eq!(p.lattice_wave, [24.0, 20.0, 4.0, 4.0], "colour is bit 4");

        // No lattice, all zeros: the shader's lattice stays off.
        let plain = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        let gpu = gpu_job(&inputs(&plain), revision, GpuSettings::default()).unwrap();
        let p = gpu.render_params();
        assert_eq!((p.lattice, p.lattice_meta), ([0.0; 4], [0.0; 4]));
    }

    /// The GPU job carries the oracle's tetrad and the scene's sky, and
    /// the camera ray it implies is the oracle's ray (to f64 rounding).
    #[test]
    fn gpu_job_uses_the_oracle_camera_frame() {
        let scene = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        let inputs = inputs(&scene);
        let revision = RevisionId([9; 32]);
        let gpu = gpu_job(&inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        assert_eq!(gpu.metric, inputs.metric);
        assert_eq!((gpu.r_sky, gpu.capture_delta), (1e4, 0.01));
        assert_eq!(gpu.revision, [9; 32]);
        assert_eq!((gpu.camera.width, gpu.camera.height), (320, 180));
        let job = oracle_job(&inputs, revision).unwrap();
        assert_eq!(gpu_job_for(&job, GpuSettings::default()), gpu);
        let c = &gpu.camera;
        let (a, b) = (0.3 * c.tan_half_fov * c.aspect, -0.7 * c.tan_half_fov);
        let inv = 1.0 / (1.0 + a * a + b * b).sqrt();
        let k: Vec<f64> = (0..4)
            .map(|mu| (c.forward[mu] + a * c.right[mu] + b * c.up[mu]) * inv - c.u[mu])
            .collect();
        let oracle_k = job.ray_at(0.3, -0.7).k;
        for mu in 0..4 {
            assert!(
                (k[mu] - oracle_k[mu]).abs() < 1e-15,
                "{k:?} vs {oracle_k:?}"
            );
        }
    }

    /// A GPU ray becomes an oracle record: τ shifted back by the camera
    /// time, travel time −τ, the SKY observables from the shared definition.
    #[test]
    fn gpu_rays_become_oracle_records() {
        let mut value: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        value["camera"]["time"] = 100.0.into();
        let inputs = inputs(&scene::parse(&value.to_string()).unwrap());
        let ray = GpuRay {
            x: [-1e4, 0.0, 1e4, 0.0],
            k: [-1.0, 0.0, 2.0, 0.0],
            min_radius: 3.5,
            max_drift: 1e-5,
            steps: 40,
            rhs: 250,
            status: TerminationClass::Sky.code(),
            ..Default::default()
        };
        let record = gpu_record(&ray, &inputs).unwrap();
        assert_eq!(record.class, TerminationClass::Sky);
        assert_eq!(record.final_position, [100.0 - 1e4, 0.0, 1e4, 0.0]);
        assert_eq!(record.travel_time, 1e4);
        assert_eq!(record.exit_direction, [0.0, 1.0, 0.0]);
        let provider = inputs.metric.provider(TracingDirection::BackwardNull);
        let (_, ratio) =
            oracle::sky_observables(&provider, &record.final_position, &record.final_momentum);
        assert_eq!(record.frequency_ratio, ratio);
        assert_eq!((record.steps, record.rhs_evaluations), (40, 250));
        assert_eq!(record.min_radius, 3.5);

        let captured = GpuRay {
            status: TerminationClass::Captured.code(),
            ..ray
        };
        let record = gpu_record(&captured, &inputs).unwrap();
        assert_eq!(
            (record.exit_direction, record.frequency_ratio),
            ([0.0; 3], 0.0)
        );
        let garbage = GpuRay {
            status: 0x77,
            ..ray
        };
        assert!(gpu_record(&garbage, &inputs).unwrap_err().contains("119"));
    }

    #[test]
    fn empty_scene_is_minkowski() {
        let scene = scene::parse(&fixture("minkowski.json")).unwrap();
        assert_eq!(inputs(&scene).metric, Analytic::Minkowski);
        assert_eq!(geometry(&inputs(&scene)).mass, 0.0);
    }

    #[test]
    fn geometry_is_the_scene_frame() {
        let scene = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        assert_eq!(
            geometry(&inputs(&scene)),
            Geometry {
                width: 320,
                height: 180,
                vertical_fov_deg: 60.0,
                mass: 1.0,
            }
        );
    }

    #[test]
    fn camera_time_and_sky_radius_are_carried() {
        let mut value: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        value["camera"]["time"] = 12.5.into();
        value["camera"]["look_at"] = serde_json::json!([1.0, 2.0, 3.0]);
        value["sky"]["r_sky"] = 500.0.into();
        value["oracle"]["max_steps"] = 77.into();
        let scene = scene::parse(&value.to_string()).unwrap();
        let inputs = inputs(&scene);
        assert_eq!(inputs.camera.position, [12.5, 0.0, -30.0, 0.0]);
        assert_eq!(inputs.camera.forward, [1.0, 32.0, 3.0]);
        assert_eq!(inputs.settings.r_sky, 500.0);
        assert_eq!(inputs.settings.max_steps, 77);
    }

    /// The scene crate hard-codes the oracle defaults (it does not depend on
    /// the oracle); this keeps the two in step.
    #[test]
    fn scene_defaults_equal_oracle_defaults() {
        let defaults = Settings::default();
        let sky = scene::Sky::default();
        let oracle = scene::OracleSettings::default();
        assert_eq!(sky.r_sky, defaults.r_sky);
        assert_eq!(oracle.rtol, defaults.rtol);
        assert_eq!(oracle.atol, defaults.atol);
        assert_eq!(oracle.capture_delta, defaults.capture_delta);
        assert_eq!(oracle.max_steps, defaults.max_steps);
        assert_eq!(oracle.null_tolerance, defaults.null_tolerance);
    }

    /// Scenes at the edges of what the validator accepts still build an
    /// oracle job, so `validate` and `render` agree on them.
    #[test]
    fn every_validated_boundary_scene_builds_a_job() {
        let base: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        type Edit = fn(&mut serde_json::Value);
        let edits: [(&str, Edit); 12] = [
            ("tiny up", |v| {
                v["camera"]["up"] = serde_json::json!([0.0, 0.0, 1e-13])
            }),
            ("subnormal up", |v| {
                v["camera"]["up"] = serde_json::json!([0.0, 0.0, 1e-310])
            }),
            ("subnormal view vector", |v| {
                v["entities"] = serde_json::json!([]);
                v["camera"]["position"] = serde_json::json!([0.0, 0.0, 0.0]);
                v["camera"]["look_at"] = serde_json::json!([0.0, 1e-310, 0.0]);
            }),
            ("huge up", |v| {
                v["camera"]["up"] = serde_json::json!([0.0, 0.0, 1e300])
            }),
            ("tiny view vector", |v| {
                v["camera"]["look_at"] = serde_json::json!([0.0, -29.9999999999999, 0.0])
            }),
            ("huge view vector", |v| {
                v["camera"]["look_at"] = serde_json::json!([0.0, 1e300, 0.0])
            }),
            ("camera just outside the horizon", |v| {
                v["camera"]["position"] = serde_json::json!([0.0, -2.000001, 0.0])
            }),
            ("widest field of view", |v| {
                v["camera"]["vertical_fov_deg"] = serde_json::json!(179.9)
            }),
            ("smallest mass", |v| {
                v["entities"][0]["mass"] = serde_json::json!(scene::MIN_LENGTH)
            }),
            ("largest sky", |v| {
                v["sky"]["r_sky"] = serde_json::json!(scene::MAX_SKY_RADIUS)
            }),
            ("loosest tolerances", |v| {
                v["oracle"]["rtol"] = serde_json::json!(1e-3);
                v["oracle"]["atol"] = serde_json::json!(1e-3);
                v["oracle"]["null_tolerance"] = serde_json::json!(1.0);
            }),
            ("smallest capture margin and budget", |v| {
                v["oracle"]["capture_delta"] = serde_json::json!(1e-9);
                v["oracle"]["max_steps"] = serde_json::json!(1);
            }),
        ];
        for (label, edit) in edits {
            let mut v = base.clone();
            edit(&mut v);
            let text = v.to_string();
            let scene =
                scene::parse(&text).unwrap_or_else(|e| panic!("{label}: validator rejects: {e}"));
            let id = scene::revision_id(&text).unwrap();
            if let Err(issues) = oracle_job(&inputs(&scene), id) {
                panic!("{label}: the oracle rejects a validated scene: {issues:?}");
            }
        }
    }

    /// The validator and the oracle compare the same camera radius, so on
    /// the horizon and the sky sphere, to the last digit, they accept the
    /// same positions: a camera the oracle refuses is the validator's to
    /// report, with its message, and the editor sees it too.
    #[test]
    fn validator_and_oracle_draw_the_horizon_and_the_sky_alike() {
        let base = fixture("schwarzschild-default.json");
        let base_inputs = inputs(&scene::parse(&base).unwrap());
        let mut value: serde_json::Value = serde_json::from_str(&base).unwrap();
        let mut disagreements = Vec::new();
        for boundary in [2.0, base_inputs.settings.r_sky] {
            for i in 0..200 {
                // Directions spread over the sphere (a golden-angle spiral),
                // up perpendicular to each.
                let z = 1.0 - (2 * i + 1) as f64 / 200.0;
                let (sin, cos) = (i as f64 * 2.399_963_229_728_653).sin_cos();
                let s = (1.0 - z * z).sqrt();
                let up = [-s * sin, s * cos, 0.0];
                for ulps in -3..=3 {
                    let r = f64::from_bits(boundary.to_bits().wrapping_add_signed(ulps));
                    let position = [s * cos * r, s * sin * r, z * r];
                    value["camera"]["position"] = serde_json::json!(position);
                    value["camera"]["up"] = serde_json::json!(up);
                    let validated = scene::parse(&value.to_string()).is_ok();
                    let mut job = base_inputs.clone();
                    job.camera.position = [0.0, position[0], position[1], position[2]];
                    job.camera.forward = position.map(|c| -c);
                    job.camera.up = up;
                    let built = oracle_job(&job, RevisionId([0; 32])).is_ok();
                    if validated != built {
                        disagreements.push((position, validated, built));
                    }
                }
            }
        }
        assert!(disagreements.is_empty(), "{disagreements:?}");
    }

    #[test]
    fn job_errors_become_scene_issues_with_a_path() {
        let issue = job_error_issue(&JobError::Camera("inside the horizon".into()));
        assert_eq!(issue.path, "camera");
        assert!(issue.message.contains("inside the horizon"));
        let settings = |field| JobError::Settings {
            field,
            message: "x".into(),
        };
        assert_eq!(job_error_issue(&settings("rtol")).path, "oracle.rtol");
        assert_eq!(job_error_issue(&settings("r_sky")).path, "sky.r_sky");
    }

    /// The oracle's real settings errors land on paths the scene file has:
    /// the field names `Job::new` reports and this mapping agree.
    #[test]
    fn oracle_settings_errors_name_scene_paths() {
        let base = inputs(&scene::parse(&fixture("schwarzschild-default.json")).unwrap());
        type Edit = fn(&mut oracle::Settings);
        let cases: [(&str, Edit); 6] = [
            ("sky.r_sky", |s| s.r_sky = 0.0),
            ("oracle.capture_delta", |s| s.capture_delta = 1.0),
            ("oracle.rtol", |s| s.rtol = 0.0),
            ("oracle.atol", |s| s.atol = 0.0),
            ("oracle.max_steps", |s| s.max_steps = 0),
            ("oracle.null_tolerance", |s| s.null_tolerance = 0.0),
        ];
        for (path, edit) in cases {
            let mut inputs = base.clone();
            edit(&mut inputs.settings);
            let issues = oracle_job(&inputs, RevisionId([0; 32])).unwrap_err();
            assert_eq!(issues[0].path, path, "{issues:?}");
        }
    }

    // Value: protects=the renderer decodes a terrain asset in the height step the scene format defines, so a scene's heights mean what its documentation says; fails_when=either constant changes alone (render does not depend on scene, so nothing else ties them); why_new=the terrain assets are new (T20, decision R3); seam=none; no_claim=the fetch script's copy (scripts/fetch_papoose_terrain.py)
    #[test]
    fn the_renderer_reads_heights_in_the_scene_formats_step() {
        assert_eq!(
            scene::TERRAIN_HEIGHT_STEP,
            render::environment::terrain::HEIGHT_STEP
        );
    }

    // Value: protects=the scene validator measures the procedural arizona site's reach (the sky must lie beyond it) from the grids the renderer builds; fails_when=either list changes alone (scene does not depend on render); why_new=review finding (Arizona scenes skipped the rule); seam=none; no_claim=the grids' heights
    #[test]
    fn the_validator_knows_the_arizona_grids() {
        assert_eq!(scene::ARIZONA_GRIDS, render::environment::arizona::GRIDS);
    }

    // Value: protects=a scene's environment and hull reach the GPU job as written: the door row only at Papoose, the open door, the altitude from elevation_origin, the hull's pose with its scale and tilt, the sun, the seed and every anti-aliasing sample; and the arizona site gets its procedural ground from the seed and no doors; fails_when=desert_inputs or gpu_job drops or swaps a field (a dropped doors_open would close the hangar; a door row on Arizona would cut its hill); why_new=review finding (no test mapped a scene's desert onto the job; the env_probe tests build Desert by hand); seam=none; no_claim=the pixels (demo_posters.rs, GPU)
    #[test]
    fn a_scene_desert_reaches_the_gpu_job() {
        use render::environment::{DoorRow, HullPose, SAMPLES, Site, sun_direction};

        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo/s4");
        let text = std::fs::read_to_string(dir.join("papoose.json")).expect("the S4 scene");
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["entities"][0]["doors"] = "open".into();
        v["entities"][1]["scale"] = 2.0.into();
        v["entities"][1]["tilt_deg"] = 5.0.into();
        let (scene, revision) = scene::parse_with_revision(&v.to_string()).unwrap();
        let mut inputs = inputs(&scene);
        let grids = inputs.desert.as_ref().expect("a desert").grids.clone();
        let assets: AssetBytes = grids
            .iter()
            .map(|g| {
                let bytes =
                    std::fs::read(dir.join("assets").join(format!("{}.png", g.asset))).unwrap();
                (g.asset.clone(), bytes)
            })
            .collect();
        load_terrain(&mut inputs, &assets).unwrap();
        let d = gpu_job(&inputs, revision, GpuSettings::default())
            .unwrap()
            .desert
            .expect("a desert");
        assert_eq!(d.site, Site::Papoose);
        assert!(d.doors_open);
        assert_eq!(d.doors, Some(DoorRow::papoose()));
        assert_eq!(d.altitude, 1388.5);
        assert_eq!(d.seed, 1);
        assert_eq!(d.samples, SAMPLES);
        assert_eq!(d.sun, sun_direction(35.0, 220.0));
        assert_eq!(
            d.hull,
            Some(HullPose {
                position: [0.0, 0.0, 3.0],
                tilt_deg: 5.0,
                scale: 2.0,
                corona: false,
            })
        );

        // The procedural site: its ground from the seed, no door row.
        v["entities"][0]["site"] = "arizona".into();
        v["entities"][0]["terrain"] = serde_json::json!([]);
        v["entities"][0]["doors"] = "closed".into();
        v["entities"][0]["seed"] = 7.into();
        let (scene, revision) = scene::parse_with_revision(&v.to_string()).unwrap();
        let mut arizona = super::inputs(&scene);
        load_terrain(&mut arizona, &AssetBytes::new()).unwrap();
        let d = gpu_job(&arizona, revision, GpuSettings::default())
            .unwrap()
            .desert
            .expect("a desert");
        assert_eq!(
            (d.site, d.seed, d.doors.clone(), d.doors_open),
            (Site::Arizona, 7, None, false)
        );
        assert_eq!(*d.terrain, render::environment::arizona::terrain(7));
    }

    // Value: protects=a scene's warp bubbles reach both columns as the flat slice its dials say (sigma = 1/wall), unmasked, and a desert over them is a valid GPU job; fails_when=inputs() drops the bubbles (flat space, silently), the wall goes in as sigma, geometry masks a bubble, or GpuJob::validate refuses a desert over bubbles; why_new=no CPU test maps a bubble scene: cli's bubble_scenes is GPU-only and passes on flat space too; seam=none; no_claim=the pixels
    #[test]
    fn warp_bubble_scenes_map_onto_a_flat_slice() {
        use metric::{FlatSlice, WarpBubble};

        let mut v: serde_json::Value = serde_json::from_str(&fixture("warp-bubble.json")).unwrap();
        // A half-metre wall: σ = 2, which a wall passed as σ would miss.
        v["entities"][0]["wall"] = 0.5.into();
        let (scene, revision) = scene::parse_with_revision(&v.to_string()).unwrap();
        let inputs = inputs(&scene);
        let expected = FlatSlice::new(&[WarpBubble {
            centre: [0.0; 3],
            radius: 20.0,
            sigma: 2.0,
            speed: 0.3,
            direction: [0.0, 0.0, -1.0],
            lapse: 0.5,
            shape: metric::BubbleShape::Sphere,
        }])
        .unwrap();
        assert_eq!(inputs.metric, Analytic::FlatSlice(expected));
        assert_eq!(geometry(&inputs).mass, 0.0, "no photon sphere to mask");
        assert_eq!(oracle_job(&inputs, revision).unwrap().length_unit(), 20.0);
        let gpu = gpu_job(&inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        let params = gpu.scene_params();
        assert_eq!(params.entity_count, 1);
        assert_eq!(params.entities[0].kind, metric::wgsl::ENTITY_WARP_BUBBLE);

        // Demo 6's scene, its bubble around the craft, on the procedural
        // site: the GPU job holds both the desert and the bubble.
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public/demo/s4");
        let text = std::fs::read_to_string(dir.join("papoose.json")).expect("the S4 scene");
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["entities"][0]["site"] = "arizona".into();
        v["entities"][0]["terrain"] = serde_json::json!([]);
        let (scene, revision) = scene::parse_with_revision(&v.to_string()).unwrap();
        let mut desert = super::inputs(&scene);
        assert!(
            matches!(desert.metric, Analytic::FlatSlice(_)),
            "{:?}",
            desert.metric
        );
        load_terrain(&mut desert, &AssetBytes::new()).unwrap();
        let gpu = gpu_job(&desert, revision, GpuSettings::default()).unwrap();
        assert!(gpu.desert.is_some());
        gpu.validate()
            .unwrap_or_else(|err| panic!("a desert over a bubble is refused: {err}"));
    }

    // Value: protects=voyage scenes map velocity, distance, galaxy geometry and all flag bits through inputs, gpu_job, SceneParams.bg_shift and RenderParams; fails_when=columns::inputs drops a voyage field, bg_shift loses its minus sign, or GpuJob::render_params mispacks voyage_flags/pos/gal; why_new=no CPU test maps a voyage scene through columns::inputs, gpu_job, render_params or scene_params; seam=none; no_claim=WGSL shader consumption of voyage_flags and bg_shift (GPU webgpu.spec.ts)
    #[test]
    fn voyage_scenes_map_onto_comoving_gpu_and_oracle_jobs() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../site/public/demo/voyage.json");
        let text = std::fs::read_to_string(&path).expect("site/public/demo/voyage.json");
        let (scene, revision) = scene::parse_with_revision(&text).expect("valid voyage.json");
        let v_entity = scene.voyage().expect("voyage entity");
        let job_inputs = inputs(&scene);
        let voyage = job_inputs.voyage.expect("mapped voyage");
        assert_eq!(voyage.ship_position, [v_entity.distance, 0.0, 0.0]);
        assert!((voyage.speed - 2.0).abs() < 1e-12);
        assert_eq!(
            voyage.galaxy_position,
            [v_entity.galaxy_distance, 0.0, -1.2]
        );
        assert_eq!(voyage.galaxy_radius, v_entity.galaxy_radius);
        assert!(!voyage.hdr);

        let gpu = gpu_job(&job_inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        let sp = gpu.scene_params();
        assert_eq!(sp.entity_count, 1);
        assert_eq!(sp.bg_shift, [-2.0, 0.0, 0.0, 0.0]);

        let rp = gpu.render_params();
        // voyage.json enables doppler, galaxy, starfield, bloom (bit 5), and auto_exposure (bit 6).
        assert_eq!(rp.voyage_flags, 0b0110_1111);
        assert_eq!(rp.voyage_pos, [v_entity.distance as f32, 0.0, 0.0, 2.0]);
        assert_eq!(
            rp.voyage_gal,
            [
                v_entity.galaxy_distance as f32,
                0.0,
                -1.2,
                v_entity.galaxy_radius as f32,
            ]
        );

        // Each voyage boolean flag packs into its own bit, and pure SR (no bubble)
        // keeps entity_count == 0, length_unit == 1.0, and negative 3D bg_shift.
        let mut raw: serde_json::Value = serde_json::from_str(&text).unwrap();
        raw["entities"]
            .as_array_mut()
            .unwrap()
            .retain(|e| e["kind"] == "voyage");
        raw["entities"][0]["velocity"] = serde_json::json!([0.6, 0.4, 0.0]);
        raw["entities"][0]["distance"] = serde_json::json!(12.5);
        for (doppler, galaxy, starfield, hdr, bloom, auto_exposure, vignette, expected_flags) in [
            (false, false, false, false, false, false, false, 1u32),
            (true, false, false, false, false, false, false, 1 | (1 << 1)),
            (false, true, false, false, false, false, false, 1 | (1 << 2)),
            (false, false, true, false, false, false, false, 1 | (1 << 3)),
            (false, false, false, true, false, false, false, 1 | (1 << 4)),
            (false, false, false, false, true, false, false, 1 | (1 << 5)),
            (false, false, false, false, false, true, false, 1 | (1 << 6)),
            (false, false, false, false, false, false, true, 1 | (1 << 7)),
            (true, true, true, true, true, true, true, 0b1111_1111),
        ] {
            raw["entities"][0]["doppler"] = doppler.into();
            raw["entities"][0]["galaxy"] = galaxy.into();
            raw["entities"][0]["starfield"] = starfield.into();
            raw["entities"][0]["hdr"] = hdr.into();
            raw["entities"][0]["bloom"] = bloom.into();
            raw["entities"][0]["auto_exposure"] = auto_exposure.into();
            raw["entities"][0]["vignette"] = vignette.into();
            let (s, rev) = scene::parse_with_revision(&raw.to_string()).unwrap();
            let inp = inputs(&s);
            let oj = oracle_job(&inp, rev).unwrap();
            assert_eq!(oj.length_unit(), 1.0);
            let gj = gpu_job(&inp, rev, GpuSettings::default()).unwrap();
            gj.validate().unwrap();
            assert_eq!(gj.scene_params().entity_count, 0);
            assert_eq!(gj.scene_params().bg_shift, [-0.6, -0.4, 0.0, 0.0]);
            let p = gj.render_params();
            assert_eq!(p.voyage_flags, expected_flags);
            let sr_speed = 0.52_f64.sqrt();
            assert!((p.voyage_pos[0] - (12.5 * 0.6 / sr_speed) as f32).abs() < 1e-5);
            assert!((p.voyage_pos[1] - (12.5 * 0.4 / sr_speed) as f32).abs() < 1e-5);
            assert!((p.voyage_pos[3] - (sr_speed as f32)).abs() < 1e-6);
        }

        // Outside camera watching a 20c bubble from rest outside its path:
        // validates cleanly, omits `outside` from canonical JSON when false,
        // packs VOYAGE_OUTSIDE (bit 8) and external observer u' = (1, -v), and
        // refuses an outside camera without a bubble or inside a superluminal core.
        let mut outside_raw: serde_json::Value = serde_json::from_str(&text).unwrap();
        outside_raw["entities"][0]["speed"] = serde_json::json!(20.0);
        outside_raw["entities"][1]["velocity"] = serde_json::json!([20.0, 0.0, 0.0]);
        outside_raw["entities"][1]["outside"] = serde_json::json!(true);
        outside_raw["camera"]["position"] = serde_json::json!([-1200.0, -60.0, 0.0]);
        outside_raw["camera"]["look_at"] = serde_json::json!([-1200.0, -59.0, 0.0]);
        let (out_scene, out_rev) =
            scene::parse_with_revision(&outside_raw.to_string()).expect("valid outside 20c scene");
        assert!(out_scene.voyage().unwrap().outside);
        let out_inputs = inputs(&out_scene);
        assert_eq!(out_inputs.observer_velocity, Some([-20.0, 0.0, 0.0]));
        let out_v = out_inputs.voyage.expect("outside voyage");
        assert!(out_v.outside);
        assert_eq!(out_v.ship_position, [0.0, 0.0, 0.0]);
        assert_eq!(out_v.galaxy_position, [0.0, 72.0, -1.2]);
        let out_gpu = gpu_job(&out_inputs, out_rev, GpuSettings::default()).unwrap();
        out_gpu.validate().unwrap();
        assert_eq!(out_gpu.camera.u, [1.0, -20.0, 0.0, 0.0]);
        assert_eq!(out_gpu.camera.forward, [0.0, 0.0, 1.0, 0.0]);
        assert_ne!(
            out_gpu.render_params().voyage_flags & render::layout::VOYAGE_OUTSIDE,
            0
        );

        // A cockpit's time may be too large to multiply: nothing reads how
        // far along the track it is.
        let mut late: serde_json::Value = serde_json::from_str(&text).unwrap();
        late["camera"]["time"] = serde_json::json!(1e308);
        let (late, late_rev) = scene::parse_with_revision(&late.to_string()).expect("late voyage");
        gpu_job(&inputs(&late), late_rev, GpuSettings::default()).expect("a late cockpit's job");

        // Outside camera placed inside a superluminal bubble's core is refused.
        let mut inside_core = outside_raw.clone();
        inside_core["camera"]["position"] = serde_json::json!([0.0, 0.0, 0.0]);
        inside_core["camera"]["look_at"] = serde_json::json!([0.0, 1.0, 0.0]);
        assert!(scene::parse(&inside_core.to_string()).is_err());

        // Outside voyage without a bubble is refused.
        let mut no_bubble = outside_raw;
        no_bubble["entities"]
            .as_array_mut()
            .unwrap()
            .retain(|e| e["kind"] == "voyage");
        no_bubble["entities"][0]["velocity"] = serde_json::json!([0.5, 0.0, 0.0]);
        assert!(scene::parse(&no_bubble.to_string()).is_err());
    }

    // Value: protects=a ship hovers at rest in its bubble wherever a scene puts one, so its light has a frequency at every point of the hull; fails_when=the hull reaches into flow a body cannot rest in (thick walls, 100 c), or the page's bubbles get a smaller ship; why_new=review finding: at 20 c and wall 3.6 space streamed past the bow at 0.6 c; seam=metric::FlatSlice for the shift the renderer uses; no_claim=the hull's shape
    #[test]
    fn a_ship_is_no_longer_than_the_calm_inside_its_bubble() {
        use metric::MetricProvider as _;

        let bubble = |radius: f64, wall: f64, speed: f64, clock_rate: f64| scene::WarpBubble {
            id: None,
            centre: [0.0; 3],
            radius,
            wall,
            speed,
            direction: [1.0, 0.0, 0.0],
            clock_rate,
            shape: scene::BubbleShape::Sphere,
        };
        for (radius, wall) in [(10.0, 1.8), (10.0, 3.6), (24.0, 0.6), (4.0, 5.0)] {
            for speed in [1e-3, 0.5, 2.0, 20.0, 100.0] {
                for clock_rate in [0.5, 1.0, 2.0] {
                    let b = bubble(radius, wall, speed, clock_rate);
                    let half = ship_half_length(&b);
                    let at = format!("R={radius} wall={wall} v={speed} clock={clock_rate}: {half}");
                    assert!(half > 0.0 && half <= 0.46 * radius, "{at}");
                    let slice =
                        metric::FlatSlice::with_background_shift(&[b.metric()], [-speed, 0.0, 0.0])
                            .unwrap();
                    for x in [-half, 0.0, half] {
                        // An observer at rest with the ship has g_tt = β² − α².
                        let g = slice.metric(&[0.0, x, 0.0, 0.0]);
                        let flow: f64 = (1..4).map(|i| g[0][i] * g[0][i]).sum();
                        let light = flow - g[0][0];
                        assert!(flow <= 0.041 * light, "{at}, {x}: {flow} of {light}");
                    }
                }
            }
        }
        // The page's bubble at its speeds has the ship it always had.
        for speed in [0.5, 20.0] {
            assert_eq!(
                ship_half_length(&bubble(10.0, 1.8, speed, 1.0)),
                0.46 * 10.0
            );
        }
    }
}
