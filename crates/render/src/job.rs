//! What one GPU render depends on, validated and packed into the f32
//! parameter buffers.

use metric::wgsl::SceneParams;
use metric::{
    Analytic, BinaryWave, MAX_SKY_RADIUS, MIN_LENGTH, TracingDirection, WormholeShape, spatial_norm,
};

use crate::environment::{Desert, HullPose};
use crate::layout::{
    RenderParams, VOYAGE_ACTIVE, VOYAGE_AUTO_EXPOSURE, VOYAGE_BLOOM, VOYAGE_DOPPLER, VOYAGE_GALAXY,
    VOYAGE_HDR, VOYAGE_OUTSIDE, VOYAGE_STARFIELD, VOYAGE_VIGNETTE,
};
use crate::sky_image::SkyImage;
use crate::telescope::{MAX_BLUR_RADIUS, MAX_BLUR_TAPS};

/// The camera's backward pixel rays: the event and the orthonormal tetrad of
/// its static observer, computed in f64 on the CPU (the oracle's camera
/// frame, so both columns of the validation ladder start every pixel's ray
/// from the same tetrad), and the pinhole projection.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraRays {
    /// Camera event (t, x, y, z) in the chart backward null rays use.
    pub position: [f64; 4],
    /// The static observer's 4-velocity.
    pub u: [f64; 4],
    /// Unit spatial vectors of the observer's rest space.
    pub forward: [f64; 4],
    pub right: [f64; 4],
    pub up: [f64; 4],
    /// tan(vertical field of view / 2).
    pub tan_half_fov: f64,
    /// width / height.
    pub aspect: f64,
    pub width: u32,
    pub height: u32,
}

/// Integration settings of the f32 integrator. Separate from the oracle's:
/// f32 resolves about 1.2e-7, so the oracle's 1e-12 tolerances cannot be met
/// on the GPU.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct GpuSettings {
    /// Relative and absolute tolerance of the Dormand-Prince step control.
    pub rtol: f64,
    pub atol: f64,
    /// Largest allowed relative null-constraint drift |g(k,k)| / (α k^t)².
    pub null_tolerance: f64,
    /// Accepted-step budget per ray.
    pub max_steps: u32,
}

impl Default for GpuSettings {
    fn default() -> Self {
        Self {
            rtol: 1e-6,
            atol: 1e-6,
            null_tolerance: 1e-3,
            max_steps: 100_000,
        }
    }
}

/// The camera distances from a black hole, in units of its mass, between
/// which the GPU column ends no ray in a failure class, with a margin on
/// both sides (`tests/gpu.rs`, `the_camera_range_ends_no_ray_in_a_failure_class`).
/// Closer to the horizon, f32 cannot hold the light cone: a camera at
/// 2.000001 M ends rays STEP_UNDERFLOW at the smallest tolerance, one at
/// 2.0000001 M ends them NULL_DRIFT_EXCEEDED. At the far end, since T21's
/// length-unit step floor, cameras out to and past 10⁶ M end no ray in a
/// failure class; in the error atlas's 0.03° long-path row, weak-field rays
/// (r_min ≥ 10 M) stay below the 0.5 px line with a 2× margin at 10⁵ M
/// (0.25 px, crossing 0.5 px near 2 × 10⁵ M from f32's ~7 × 10⁻⁷ rad
/// angular floor). That 2× margin holds only for rays beyond 10 M: next to
/// the photon ring (r_min ≥ 3.3 M), the f32 floor (4.9 × 10⁻⁵ rad in the
/// 100000 M row; up to 7.4 × 10⁻⁵ rad in the photon-ring row at the same
/// 1.2 × 10⁻⁷ tolerance) reaches 16.8 px at 0.03° FOV. In the black-hole
/// controls' 30° minimum FOV (and landscape frames up to 4K, 3840×2160),
/// 4.9 × 10⁻⁵ rad is 0.26 px at a corner (0.20 px at the centre) and even
/// 7.4 × 10⁻⁵ rad stays at 0.39 px; 30° portrait 4K (2160×3840) reaches
/// 0.38 px for 4.9 × 10⁻⁵ rad and 0.58 px at 7.4 × 10⁻⁵ rad. `live_checks`
/// does not enforce a FOV floor, so custom or narrower-FOV scenes (e.g. the
/// 10° disk view if paired with `r_sky` > 10⁴ M) cross 0.5 px near the
/// photon ring just as the atlas shows.
pub const CAMERA_DISTANCE_RANGE: (f64, f64) = (2.001, 1e5);

/// The smallest accepted tolerance: one f32 ulp at 1. Below it the step
/// control cannot be satisfied and every ray ends STEP_UNDERFLOW.
pub const MIN_TOLERANCE: f64 = f32::EPSILON as f64;

/// What a ray that ends SKY shows: the shader paints its exit direction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Sky {
    /// The numbered grid of `oracle::sky`, the validation sky, in the
    /// oracle's colours.
    #[default]
    NumberedGrid,
    /// The showcase's procedural star field and Milky Way
    /// (`shaders/env_stars.wgsl`, `star_sky`), shaded on the GPU only.
    Stars,
    /// The star field, and a captured ray in the colour of the hole that
    /// swallowed it (`oracle::sky::captor_color`).
    Captor,
    /// A picture wrapped around the sky sphere ([`crate::sky_image`]),
    /// painted on the GPU only, by a pass of its own after the rays end.
    Image(SkyImage),
}

impl Sky {
    /// `RenderParams.sky`: WGSL `SKY_GRID`, `SKY_STARS`, `SKY_CAPTOR` or
    /// `SKY_IMAGE`.
    pub fn code(&self) -> u32 {
        match self {
            Self::NumberedGrid => 0,
            Self::Stars => 1,
            Self::Captor => 2,
            Self::Image(_) => 3,
        }
    }

    /// The sky's picture, if it is one.
    pub fn image(&self) -> Option<&SkyImage> {
        match self {
            Self::Image(image) => Some(image),
            _ => None,
        }
    }
}

/// Anti-aliasing sub-pixel jitter samples traced for resting full-resolution
/// voyage frames and CLI stills; live previews trace 1 sample at pixel centre.
pub const VOYAGE_SAMPLES: u32 = 4;

/// Interstellar voyage surroundings packed into [`RenderParams`] for the
/// spaceship-cockpit relativistic / superluminal demo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voyage {
    /// Ship position in external interstellar units (along the flight track).
    pub ship_position: [f64; 3],
    /// Ship speed |v⃗| in units of c.
    pub speed: f64,
    /// Spiral galaxy centre in external interstellar units.
    pub galaxy_position: [f64; 3],
    /// Spiral galaxy disk radius in interstellar units.
    pub galaxy_radius: f64,
    /// Apply physical Doppler colour shift and Planck beaming.
    pub doppler: bool,
    /// Render the approaching spiral galaxy.
    pub galaxy: bool,
    /// Render the 3D foreground starfield streaming past.
    pub starfield: bool,
    /// Output extended-range HDR colours (`ExtendedSrgb`) for HDR displays.
    pub hdr: bool,
    /// Non-GR camera-optics layer: linear-HDR bloom + diffraction spikes.
    pub bloom: bool,
    /// Non-GR camera-optics layer: HDR auto-exposure / eye adaptation.
    pub auto_exposure: bool,
    /// Non-GR camera-optics layer: optional subtle optical lens vignette.
    pub vignette: bool,
    /// Outside camera at rest in external coordinates (`u' = (1, -v)` in
    /// comoving coordinates) watching the bubble pass across the view.
    pub outside: bool,
    /// What an outside camera sees besides the sky ([`Passing`]).
    pub passing: Passing,
    /// Sub-pixel jitter accumulation samples (1 for previews, [`VOYAGE_SAMPLES`]
    /// for resting full-resolution frames and stills).
    pub samples: u32,
}

/// What stands in the way of an outside camera's rays: the ship in the
/// bubble and the lights along its track, painted by the voyage's outside
/// environment (`shaders/env_voyage_outside.wgsl`). Nothing by default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Passing {
    /// Half the length of the ship at the bubble's centre; 0 for no ship.
    pub ship_half_length: f64,
    /// Radius and spacing of the rows of lights along the track, if any.
    pub lights: Option<[f64; 2]>,
    /// How far along the track the bubble's centre is at the camera's time.
    pub track_offset: f64,
}

/// Every so many lights of a row one is a marker (`TRACK_MARK` in
/// `shaders/env_voyage_outside.wgsl`).
pub const TRACK_MARK: f64 = 5.0;

impl Passing {
    /// `track_offset` within one period of the lights' pattern, so that f32 keeps its last digits however
    /// far the bubble has flown.
    fn phase(&self) -> f64 {
        self.lights.map_or(0.0, |[_, spacing]| {
            self.track_offset.rem_euclid(TRACK_MARK * spacing)
        })
    }
}

/// The accretion disk's temperature range in kelvin, the scene's
/// `DISK_TEMPERATURE_RANGE`, which the shader's f32 blackbody handles: far
/// below it (about 300 K) its Planck factor exp(hc / λkT) overflows, far
/// above it the factors round to 1 and their differences to 0.
pub const DISK_TEMPERATURE_RANGE: (f64, f64) = (1000.0, 10000.0);

/// A thin accretion disk in a black hole's equatorial plane (Showcase
/// Demo 2), painted by the stars environment as a glowing sheet
/// (`shaders/accretion_disk.wgsl`, "The accretion disk"): radii are
/// Boyer-Lindquist radii in the scene's unit of length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    pub inner_radius: f64,
    pub outer_radius: f64,
    /// The gas's rest-frame temperature, in kelvin.
    pub temperature: f64,
    /// The film look (Interstellar): no Doppler and gravitational shifts, a
    /// labelled non-GR layer.
    pub film_look: bool,
    /// The telescope view: the disk as transparent radio-bright gas, blurred
    /// to a telescope's resolution and shown in false colour
    /// (`crate::telescope`), instead of the blackbody sheet.
    pub telescope: Option<Telescope>,
}

/// A radio telescope looking at the disk, the scene's `disk.telescope`
/// (`scene::Telescope` has the model and its simplifications). Angles on the
/// sky are in microarcseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telescope {
    /// The angle the hole's gravitational radius GM/c² spans on the sky.
    pub gravitational_radius_uas: f64,
    /// The full width at half maximum of the beam, a round Gaussian; 0 is a
    /// perfect telescope.
    pub beam_fwhm_uas: f64,
    /// The length of the scale bar drawn into the picture, if any.
    pub scale_bar_uas: Option<f64>,
    /// Rays traced per pixel ([`TELESCOPE_SAMPLES`], 1 for previews): the
    /// images of light that circled the hole are thinner than a pixel, and
    /// one ray a pixel breaks them into dots.
    pub samples: u32,
}

/// Anti-aliasing samples of a telescope view's stills and resting live
/// pictures; previews take 1.
pub const TELESCOPE_SAMPLES: u32 = 16;

impl Disk {
    /// `RenderParams.disk_look`: WGSL `DISK_SHIFTED` (1), `DISK_FILM` (2) or
    /// `DISK_RADIO` (3, the telescope view's gas); 0, `DISK_NONE`, is a job
    /// without a disk.
    pub fn look_code(&self) -> u32 {
        if self.telescope.is_some() {
            3
        } else if self.film_look {
            2
        } else {
            1
        }
    }
}

/// What a wormhole's far side shows under star skies (Showcase Demo 5),
/// painted by `shaders/env_wormhole.wgsl`; [`metric::destination`] places the
/// bodies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Destination {
    Nebula,
    #[default]
    DeepSky,
    GasGiant,
    /// The Kerr black hole with its accretion disk as physics has it: rays
    /// that leave the mouth go on in the Kerr metric.
    BlackHole,
}

impl Destination {
    /// WGSL `DESTINATION_*`.
    pub fn code(self) -> u32 {
        self as u32
    }

    /// Where its body is, in throat radii in the far side's flat coordinates.
    fn body_at(self) -> [f64; 3] {
        match self {
            Self::GasGiant => metric::destination::GAS_GIANT_AT,
            Self::BlackHole => metric::destination::BLACK_HOLE_AT,
            _ => [0.0; 3],
        }
    }
}

/// How particles on the 3D cubic space lattice visualize gravitational inflow
/// (`shaders/env_lattice.wgsl`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LatticeFlowMode {
    /// Continuous 2-phase Gullstrand–Painlevé river of falling cubes.
    #[default]
    River,
    /// Single-wave collapse from a starting straight cubic grid (`phase = 0`).
    Fall,
    /// Fixed straight cubic lattice with dot particles streaming along edges.
    Edge,
    /// The gravitational wave of an orbiting pair ([`LatticeWave`]).
    Wave,
}

impl LatticeFlowMode {
    /// `RenderParams.lattice_meta.z`: WGSL `LATTICE_MODE_*`.
    pub fn code(self) -> f32 {
        match self {
            Self::River => 0.0,
            Self::Fall => 1.0,
            Self::Edge => 2.0,
            Self::Wave => 3.0,
        }
    }
}

/// The orbiting pair whose gravitational wave moves the lattice, and how the
/// wave is drawn (`shaders/env_lattice_wave.wgsl`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticeWave {
    pub source: BinaryWave,
    /// How many times larger than it is the wave is drawn.
    pub magnification: f64,
    /// Half the thickness of the layer of lattice drawn around the orbital
    /// plane; 0 fills the whole sphere.
    pub slab: f64,
    /// Whether the undisturbed lattice is drawn faintly beside the moving one.
    pub reference: bool,
}

impl LatticeWave {
    /// `RenderParams.lattice_wave.w`: the WGSL `WAVE_FLAG_*` bits.
    pub fn flags(&self, strain_color: bool) -> f32 {
        let bit = |on: bool, bit: u8| if on { bit } else { 0 };
        f32::from(bit(self.reference, 1) | bit(self.source.inspiral, 2) | bit(strain_color, 4))
    }
}

/// 3D cubic lattice of glowing dot particles around a black hole (or flat
/// space for comparison), painted by `shaders/env_lattice.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lattice {
    /// Cube edge length L in scene units.
    pub spacing: f64,
    /// Outer spherical radius of the lattice volume in scene units.
    pub extent: f64,
    /// Flow time coordinate t (in units of M).
    pub phase: f64,
    /// Particle motion mode.
    pub flow_mode: LatticeFlowMode,
    /// Colour particles by local river speed `v/c = √(2M/r)`, or in the wave
    /// mode each place by how much the wave stretches distances around the
    /// pair there.
    pub speed_color: bool,
    /// Nominal dot count per cube edge.
    pub dots_per_edge: u32,
    /// The wave mode's source, in that mode only.
    pub wave: Option<LatticeWave>,
}

/// The river's period in units of M: `env_lattice.wgsl`'s `LATTICE_CYCLE_T`,
/// after which a cube has fallen in and the next one takes its place.
pub const LATTICE_CYCLE_T: f64 = 18.0;

impl Lattice {
    /// The flow phase the shader gets, reduced in f64 by the period after
    /// which its mode repeats, so a large phase keeps its f32 precision. The
    /// river repeats every `LATTICE_CYCLE_T · M` and the edge flow every dot
    /// spacing travelled at twice the dot step (`2 · spacing / dots_per_edge`);
    /// the fall happens once, so its phase is only held in `[0, cycle]`, as the
    /// shader clamps it. Flat space (`mass` 0) has no flow and gets 0. A wave
    /// repeats with its pair's orbit ([`BinaryWave::reduced_time`]).
    pub fn gpu_phase(&self, mass: f64) -> f32 {
        if let Some(wave) = &self.wave {
            return wave.source.reduced_time(self.phase) as f32;
        }
        if mass <= 0.0 {
            return 0.0;
        }
        let cycle = LATTICE_CYCLE_T * mass;
        let phase = match self.flow_mode {
            LatticeFlowMode::River => self.phase.rem_euclid(cycle),
            LatticeFlowMode::Fall => self.phase.clamp(0.0, cycle),
            // Reached only by an invalid job, a wave without its source.
            LatticeFlowMode::Wave => 0.0,
            LatticeFlowMode::Edge => self
                .phase
                .rem_euclid(2.0 * self.spacing / f64::from(self.dots_per_edge)),
        };
        phase as f32
    }
}

/// A lamp dropped into a black bounce ([`metric::beacon`]), seen by the light
/// that reaches the camera now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beacon {
    /// Where it was dropped, on the near side.
    pub from: [f64; 3],
    /// The camera's time since then.
    pub time: f64,
}

impl Beacon {
    fn pack(
        &self,
        params: SceneParams,
        bounce: &metric::BlackBounce,
        camera: &CameraRays,
    ) -> SceneParams {
        let from = spatial_norm(&[0.0, self.from[0], self.from[1], self.from[2]]);
        let way = metric::beacon::beacon_way(
            bounce,
            from - bounce.throat,
            spatial_norm(&camera.position) - bounce.throat,
            self.time,
        );
        params.with_beacon(
            &way,
            self.from.map(|v| v / from),
            metric::beacon::CORE_RADIUS * bounce.mass,
        )
    }
}

/// Everything a GPU render depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuJob {
    pub metric: Analytic,
    pub camera: CameraRays,
    /// Sky sphere radius; rays crossing it outward terminate SKY.
    pub r_sky: f64,
    /// What the sky sphere shows, in the stars environment.
    pub sky: Sky,
    /// The desert environment (ground, hull, sun and its sky), if the scene
    /// has one; without it the stars environment renders.
    pub desert: Option<Desert>,
    /// Interstellar voyage surroundings (3D starfield, approaching spiral
    /// galaxy, relativistic Doppler shift), if the scene has one.
    pub voyage: Option<Voyage>,
    /// The black hole's accretion disk, if it has one.
    pub disk: Option<Disk>,
    /// 3D cubic space-lattice overlay, if the scene has one.
    pub lattice: Option<Lattice>,
    /// What waits on a wormhole's far side; other metrics ignore it, and so
    /// does the numbered grid.
    pub destination: Destination,
    /// A lamp falling into a black bounce.
    pub beacon: Option<Beacon>,
    /// Relative capture margin δ: CAPTURED when r < r_h(1 − δ).
    pub capture_delta: f64,
    /// The scene's unit of length (`geodesic::Limits::length_unit`).
    pub length_unit: f64,
    /// The scene revision id; its first word tags every ray and
    /// diagnostics texel.
    pub revision: [u8; 32],
    pub settings: GpuSettings,
}

/// Why a [`GpuJob`] cannot be rendered.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{field}: {message}")]
pub struct JobError {
    pub field: &'static str,
    pub message: String,
}

fn invalid<T>(field: &'static str, message: impl Into<String>) -> Result<T, JobError> {
    Err(JobError {
        field,
        message: message.into(),
    })
}

/// `v` as an f32 when it converts to a finite one.
fn finite_f32(field: &'static str, v: f64) -> Result<f32, JobError> {
    let f = v as f32;
    if f.is_finite() {
        Ok(f)
    } else {
        invalid(field, format!("{v} has no finite f32 value"))
    }
}

/// `v` as an f32 when it is positive and converts to a normal f32.
fn positive_f32(field: &'static str, v: f64) -> Result<f32, JobError> {
    let f = v as f32;
    if v > 0.0 && f.is_normal() {
        Ok(f)
    } else {
        invalid(
            field,
            format!("{v} must be positive with a normal f32 value"),
        )
    }
}

fn vec4_f32(field: &'static str, v: &[f64; 4]) -> Result<[f32; 4], JobError> {
    let mut out = [0.0; 4];
    for (o, c) in out.iter_mut().zip(v) {
        *o = finite_f32(field, *c)?;
    }
    Ok(out)
}

impl GpuJob {
    /// The black hole's mass M in the scene's unit of length, if the job
    /// has a hole.
    pub fn hole_mass(&self) -> Option<f64> {
        match self.metric {
            Analytic::Schwarzschild { mass } | Analytic::Kerr { mass, .. } => Some(mass),
            _ => None,
        }
    }

    /// The telescope the job's disk is seen through, if any.
    pub fn telescope(&self) -> Option<&Telescope> {
        self.disk.as_ref()?.telescope.as_ref()
    }

    /// Whether a ray runs and ends the same way in both jobs, whatever their
    /// cameras: the same space with the same things in it to end on. What
    /// only colours a picture may differ (the sky, the sun, an accretion disk
    /// or a lattice, whose light a ray collects as it passes).
    pub(crate) fn same_space(&self, other: &Self) -> bool {
        let ground = |job: &Self| {
            job.desert.clone().map(|desert| Desert {
                sun: [0.0; 3],
                samples: 1,
                hull: desert.hull.map(|hull| HullPose {
                    corona: false,
                    ..hull
                }),
                ..desert
            })
        };
        let space = |job: &Self| {
            (
                job.metric,
                job.r_sky,
                job.capture_delta,
                job.length_unit,
                job.leads_to_hole(),
            )
        };
        space(self) == space(other)
            && self.voyage.map(|v| (v.outside, v.passing.ship_half_length))
                == other
                    .voyage
                    .map(|v| (v.outside, v.passing.ship_half_length))
            && ground(self) == ground(other)
    }

    /// The first word of the revision id (little-endian), as the shader
    /// writes it into every ray and diagnostics texel.
    pub fn revision_word(&self) -> u32 {
        u32::from_le_bytes(self.revision.as_chunks::<4>().0[0])
    }

    /// Checks everything the f32 packing needs; the oracle's `Job::new`
    /// has already checked the physics (camera outside any horizon, inside
    /// the sky).
    pub fn validate(&self) -> Result<(), JobError> {
        let s = &self.settings;
        for (field, tolerance) in [("settings.rtol", s.rtol), ("settings.atol", s.atol)] {
            // `contains` is false for NaN as well.
            if !(MIN_TOLERANCE..=0.1).contains(&tolerance) {
                return invalid(field, format!("must be in [{MIN_TOLERANCE:e}, 0.1]"));
            }
        }
        positive_f32("settings.null_tolerance", s.null_tolerance)?;
        if s.max_steps == 0 {
            return invalid("settings.max_steps", "must be at least 1");
        }
        if !(self.r_sky >= MIN_LENGTH && self.r_sky <= MAX_SKY_RADIUS) {
            return invalid(
                "r_sky",
                format!("must be in [{MIN_LENGTH:e}, {MAX_SKY_RADIUS:e}]"),
            );
        }
        if !(self.capture_delta >= 0.0 && self.capture_delta < 1.0) {
            return invalid("capture_delta", "must be in [0, 1)");
        }
        positive_f32("length_unit", self.length_unit)?;
        match self.metric {
            Analytic::Schwarzschild { mass }
                if !(mass >= MIN_LENGTH && (mass as f32).is_normal()) =>
            {
                return invalid(
                    "metric",
                    format!("Schwarzschild mass {mass} must be at least {MIN_LENGTH:e}"),
                );
            }
            Analytic::Kerr { mass, spin } => {
                if !(mass >= MIN_LENGTH && (mass as f32).is_normal()) {
                    return invalid(
                        "metric",
                        format!("Kerr mass {mass} must be at least {MIN_LENGTH:e}"),
                    );
                }
                if !(spin.is_finite() && spin.abs() < mass && (spin as f32).is_finite()) {
                    return invalid(
                        "metric",
                        format!("Kerr spin {spin} must be finite with |a| < M ({mass})"),
                    );
                }
            }
            // FlatSlice::new validated the bubbles; their f32 packing must
            // stay finite, and their lengths normal.
            Analytic::FlatSlice(bubbles) => {
                if !bubbles
                    .background_shift()
                    .iter()
                    .all(|v| (*v as f32).is_finite())
                {
                    return invalid(
                        "metric",
                        "background shift has a component without a finite f32 value",
                    );
                }
                for (i, [p0, p1, p2, p3]) in bubbles.entity_params().enumerate() {
                    let packed = p0.iter().chain(&p1).chain(&p2).chain(&p3);
                    if !packed.clone().all(|v| (*v as f32).is_finite())
                        || ![p0[3], p1[3], p2[3]]
                            .iter()
                            .all(|v| (*v as f32).is_normal())
                    {
                        return invalid(
                            "metric",
                            format!("warp bubble {i} has parameters without a finite f32 value"),
                        );
                    }
                }
            }
            // MajumdarPapapetrou::new validated the holes; their f32 packing
            // must stay finite, and their masses and capture radii normal.
            Analytic::ChargedHoles(holes) => {
                for (i, hole) in holes.holes().iter().enumerate() {
                    if !hole.position.iter().all(|v| (*v as f32).is_finite())
                        || !(hole.mass >= MIN_LENGTH && (hole.mass as f32).is_normal())
                        || !(holes.capture_radius(i) as f32).is_normal()
                    {
                        return invalid(
                            "metric",
                            format!("charged hole {i} has parameters without a normal f32 value"),
                        );
                    }
                }
            }
            Analytic::Wormhole(w) => {
                let (half_length, mass) = match w.shape {
                    WormholeShape::Ellis => (0.0, w.throat_radius),
                    WormholeShape::BlackBounce { mass, .. } => (0.0, mass),
                    WormholeShape::Interstellar {
                        half_length,
                        lensing_mass,
                    } => (half_length, lensing_mass),
                };
                for length in [w.throat_radius, mass] {
                    if !(length >= MIN_LENGTH && (length as f32).is_normal()) {
                        return invalid(
                            "metric",
                            format!("wormhole length {length} must be at least {MIN_LENGTH:e}"),
                        );
                    }
                }
                if !(half_length >= 0.0 && (half_length as f32).is_finite()) {
                    return invalid(
                        "metric",
                        format!("wormhole half length {half_length} must be finite, not negative"),
                    );
                }
                if !(spatial_norm(&self.camera.position) >= w.throat_radius) {
                    return invalid(
                        "camera.position",
                        "must be at least the wormhole's throat radius from the origin",
                    );
                }
                if let Some(b) = w.black_bounce()
                    && !b.has_horizon()
                    && !(w.throat_radius + b.light_ring() < self.r_sky)
                {
                    return invalid(
                        "r_sky",
                        "must exceed the reach of the black bounce's light rings",
                    );
                }
                if w.black_bounce().is_some() && self.leads_to_hole() {
                    return invalid(
                        "destination",
                        "no black hole waits beyond a black bounce: the metric module that has one knows no mass at the throat",
                    );
                }
                if let Some(beacon) = &self.beacon {
                    let Some(bounce) = w.black_bounce() else {
                        return invalid("beacon", "falls into a black bounce only");
                    };
                    let from = spatial_norm(&[0.0, beacon.from[0], beacon.from[1], beacon.from[2]]);
                    let longest = metric::beacon::LONGEST_TIME * bounce.mass;
                    if !(from - bounce.throat > bounce.horizon().unwrap_or(0.0) && from.is_finite())
                        || !(0.0..=longest).contains(&beacon.time)
                    {
                        return invalid(
                            "beacon",
                            "must be dropped outside the horizon, at a time in range",
                        );
                    }
                }
                if self.desert.is_some()
                    || self.voyage.is_some()
                    || self.disk.is_some()
                    || self.lattice.is_some()
                {
                    return invalid(
                        "metric",
                        "a wormhole cannot share a job with a desert, voyage, accretion disk or lattice",
                    );
                }
            }
            Analytic::Schwarzschild { .. } | Analytic::Minkowski => {}
        }
        let c = &self.camera;
        if c.width == 0 || c.height == 0 {
            return invalid("camera", "width and height must be positive");
        }
        let spatial = [0.0, c.position[1], c.position[2], c.position[3]];
        vec4_f32("camera.position", &spatial)?;
        if !(spatial_norm(&c.position) < self.r_sky) {
            return invalid("camera.position", "must be inside the sky sphere");
        }
        for (field, v) in [
            ("camera.u", &c.u),
            ("camera.forward", &c.forward),
            ("camera.right", &c.right),
            ("camera.up", &c.up),
        ] {
            vec4_f32(field, v)?;
        }
        positive_f32("camera.tan_half_fov", c.tan_half_fov)?;
        positive_f32("camera.aspect", c.aspect)?;
        if let Some(desert) = &self.desert {
            if matches!(
                self.metric,
                Analytic::Schwarzschild { .. } | Analytic::Kerr { .. }
            ) {
                return invalid(
                    "desert",
                    "a desert needs flat spacetime, or warp bubbles on it",
                );
            }
            desert
                .check()
                .or_else(|message| invalid("desert", message))?;
        }
        if let Some(voyage) = &self.voyage {
            if matches!(self.metric, Analytic::Schwarzschild { .. }) {
                return invalid(
                    "voyage",
                    "a voyage needs flat spacetime, or warp bubbles on it",
                );
            }
            if self.desert.is_some() {
                return invalid("voyage", "cannot share a job with a desert environment");
            }
            if !voyage
                .ship_position
                .iter()
                .chain(&voyage.galaxy_position)
                .all(|v| (*v as f32).is_finite())
            {
                return invalid(
                    "voyage",
                    "ship_position and galaxy_position must have finite f32 components",
                );
            }
            if !(voyage.speed >= 0.0 && (voyage.speed as f32).is_finite()) {
                return invalid("voyage", "speed must be non-negative and finite in f32");
            }
            positive_f32("voyage.galaxy_radius", voyage.galaxy_radius)?;
            let passing = &voyage.passing;
            if !(passing.ship_half_length >= 0.0
                && (passing.ship_half_length as f32).is_finite()
                && passing.track_offset.is_finite())
            {
                return invalid("voyage.passing", "must be finite, the ship no less than 0");
            }
            if let Some([radius, spacing]) = passing.lights {
                positive_f32("voyage.track_lights.radius", radius)?;
                positive_f32("voyage.track_lights.spacing", spacing)?;
            }
            if voyage.samples == 0 {
                return invalid("voyage.samples", "must be at least 1");
            }
        }
        if let Sky::Image(image) = &self.sky {
            if image.pixels.is_none() {
                return invalid("sky", "the sky picture was not loaded");
            }
            // The picture pass paints after the rays end, so nothing that
            // lays light over the sky as a ray ends can share the job.
            if self.desert.is_some()
                || self.voyage.is_some()
                || self.disk.is_some()
                || self.lattice.is_some()
                || matches!(self.metric, Analytic::Wormhole(_))
            {
                return invalid(
                    "sky",
                    "a picture sky cannot share a job with a desert, voyage, accretion disk, lattice or wormhole",
                );
            }
        }
        if let Some(disk) = &self.disk {
            if !matches!(
                self.metric,
                Analytic::Schwarzschild { .. } | Analytic::Kerr { .. }
            ) {
                return invalid("disk", "an accretion disk needs a black hole");
            }
            if self.desert.is_some() || self.voyage.is_some() {
                return invalid(
                    "disk",
                    "an accretion disk renders in the stars environment only",
                );
            }
            if let Some(telescope) = &disk.telescope {
                if disk.film_look {
                    return invalid("disk.telescope", "cannot be combined with the film look");
                }
                positive_f32(
                    "disk.telescope.gravitational_radius_uas",
                    telescope.gravitational_radius_uas,
                )?;
                if !(telescope.beam_fwhm_uas >= 0.0 && telescope.beam_fwhm_uas.is_finite()) {
                    return invalid(
                        "disk.telescope.beam_fwhm_uas",
                        "must be finite and not negative",
                    );
                }
                if let Some(bar) = telescope.scale_bar_uas {
                    positive_f32("disk.telescope.scale_bar_uas", bar)?;
                }
                if telescope.samples == 0 {
                    return invalid("disk.telescope.samples", "must be at least 1");
                }
                if let Some(p) = telescope.params(self) {
                    if p.radius > MAX_BLUR_RADIUS {
                        return invalid(
                            "disk.telescope.beam_fwhm_uas",
                            format!(
                                "the beam blurs over more than {MAX_BLUR_RADIUS} pixels each way: widen the field of view, render a smaller picture or narrow the beam"
                            ),
                        );
                    }
                    let taps = u64::from(p.width)
                        .saturating_mul(u64::from(p.height))
                        .saturating_mul(u64::from(p.radius) * 2 + 1);
                    if p.radius > 0 && taps > MAX_BLUR_TAPS {
                        return invalid(
                            "disk.telescope.beam_fwhm_uas",
                            format!(
                                "the blur pass requires {taps} texture reads (limit {MAX_BLUR_TAPS}): render a smaller picture, widen the field of view, or narrow the beam"
                            ),
                        );
                    }
                    if telescope.scale_bar_uas.is_some()
                        && (!p.bar_length.is_finite()
                            || 2.0 * p.bar_margin + p.bar_length > self.camera.width as f32)
                    {
                        return invalid(
                            "disk.telescope.scale_bar_uas",
                            "the scale bar is wider than the picture: shorten it or widen the field of view",
                        );
                    }
                }
            }
            // The scene validator's bounds again (scene::DISK_TEMPERATURE_RANGE
            // and the disk's radii), for jobs built without a scene: outside
            // them the shader's blackbody overflows f32 or paints where no
            // gas can orbit.
            let (mass, spin) = match self.metric {
                Analytic::Schwarzschild { mass } => (mass, 0.0),
                Analytic::Kerr { mass, spin } => (mass, spin),
                _ => unreachable!("checked above"),
            };
            let (lo, hi) = DISK_TEMPERATURE_RANGE;
            if !(disk.temperature >= lo && disk.temperature <= hi) {
                return invalid("disk.temperature", "must be within 1000 to 10000 K");
            }
            positive_f32("disk.inner_radius", disk.inner_radius)?;
            if !(disk.inner_radius > metric::kerr_prograde_photon_orbit_radius(mass, spin)) {
                return invalid(
                    "disk.inner_radius",
                    "must be outside the prograde photon orbit",
                );
            }
            // Compared in f32 as well: the shader fades the disk out between
            // the two radii, which must stay distinct once packed.
            if !(disk.outer_radius > disk.inner_radius
                && (disk.outer_radius as f32) > (disk.inner_radius as f32)
                && disk.outer_radius.hypot(spin) < self.r_sky)
            {
                return invalid(
                    "disk.outer_radius",
                    "must be beyond the inner edge (in f32 too) and inside the sky sphere",
                );
            }
        }
        if let Some(lattice) = &self.lattice {
            if matches!(self.metric, Analytic::FlatSlice(_)) {
                return invalid(
                    "lattice",
                    "a lattice needs a black hole or flat Minkowski spacetime",
                );
            }
            if self.desert.is_some() || self.voyage.is_some() || self.disk.is_some() {
                return invalid(
                    "lattice",
                    "cannot share a job with a desert, voyage or accretion disk",
                );
            }
            positive_f32("lattice.spacing", lattice.spacing)?;
            positive_f32("lattice.extent", lattice.extent)?;
            if !(lattice.extent > lattice.spacing && lattice.extent < self.r_sky) {
                return invalid(
                    "lattice.extent",
                    "must be larger than spacing and inside the sky sphere",
                );
            }
            finite_f32("lattice.phase", lattice.phase)?;
            if !(4..=48).contains(&lattice.dots_per_edge) {
                return invalid("lattice.dots_per_edge", "must be in 4..=48");
            }
            if lattice.wave.is_some() != (lattice.flow_mode == LatticeFlowMode::Wave) {
                return invalid(
                    "lattice.wave",
                    "the wave mode, and only it, needs an orbiting pair",
                );
            }
            if let Some(wave) = &lattice.wave {
                if !matches!(self.metric, Analytic::Minkowski) {
                    return invalid("lattice.wave", "a wave is drawn in flat spacetime");
                }
                positive_f32("lattice.wave.total_mass", wave.source.total_mass)?;
                positive_f32("lattice.wave.separation", wave.source.separation)?;
                finite_f32("lattice.wave.magnification", wave.magnification)?;
                finite_f32("lattice.wave.slab", wave.slab)?;
                // Also keeps the shader's powers of the separation in f32 range.
                if lattice.spacing > wave.source.shortest_wavelength() {
                    return invalid(
                        "lattice.wave.separation",
                        "must give a wave no shorter than the lattice's cubes",
                    );
                }
                // Past 1 the drawn lattice folds over itself and the shader
                // cannot tell which dot a point of the picture belongs to.
                if !(wave.magnification >= 0.0
                    && wave.magnification * wave.source.max_shear() < 1.0)
                {
                    return invalid(
                        "lattice.wave.magnification",
                        "must be at least 0 and not fold the lattice over itself",
                    );
                }
                if wave.slab < 0.0 {
                    return invalid("lattice.wave.slab", "must be at least 0");
                }
            }
        }
        Ok(())
    }

    /// The `@group(1) @binding(1)` render parameters. Call after
    /// [`Self::validate`].
    pub fn render_params(&self) -> RenderParams {
        let c = &self.camera;
        let f = |v: &[f64; 4]| v.map(|x| x as f32);
        let disk = match self.metric {
            Analytic::Wormhole(w) if self.leads_to_hole() => Some(far_disk(&w)),
            _ => self.disk,
        };
        RenderParams {
            origin: [
                0.0,
                c.position[1] as f32,
                c.position[2] as f32,
                c.position[3] as f32,
            ],
            u: f(&c.u),
            forward: f(&c.forward),
            right: f(&c.right),
            up: f(&c.up),
            width: c.width,
            height: c.height,
            max_steps: self.settings.max_steps,
            sky: self.sky.code(),
            tan_half_fov: c.tan_half_fov as f32,
            aspect: c.aspect as f32,
            rtol: self.settings.rtol as f32,
            atol: self.settings.atol as f32,
            null_tolerance: self.settings.null_tolerance as f32,
            length_unit: self.length_unit as f32,
            voyage_flags: self.voyage.map_or(0, |v| {
                let on = |set: bool, flag: u32| if set { flag } else { 0 };
                VOYAGE_ACTIVE
                    | on(v.doppler, VOYAGE_DOPPLER)
                    | on(v.galaxy, VOYAGE_GALAXY)
                    | on(v.starfield, VOYAGE_STARFIELD)
                    | on(v.hdr, VOYAGE_HDR)
                    | on(v.bloom, VOYAGE_BLOOM)
                    | on(v.auto_exposure, VOYAGE_AUTO_EXPOSURE)
                    | on(v.vignette, VOYAGE_VIGNETTE)
                    | on(v.outside, VOYAGE_OUTSIDE)
            }),
            disk_look: disk.map_or(0, |d| d.look_code()),
            voyage_pos: self.voyage.map_or([0.0; 4], |v| {
                [
                    v.ship_position[0] as f32,
                    v.ship_position[1] as f32,
                    v.ship_position[2] as f32,
                    v.speed as f32,
                ]
            }),
            voyage_gal: self.voyage.map_or([0.0; 4], |v| {
                [
                    v.galaxy_position[0] as f32,
                    v.galaxy_position[1] as f32,
                    v.galaxy_position[2] as f32,
                    v.galaxy_radius as f32,
                ]
            }),
            voyage_track: self.voyage.map_or([0.0; 4], |v| {
                let [radius, spacing] = v.passing.lights.unwrap_or_default();
                [
                    v.passing.phase() as f32,
                    spacing as f32,
                    radius as f32,
                    v.passing.ship_half_length as f32,
                ]
            }),
            disk: disk.map_or([0.0; 4], |d| {
                [
                    d.inner_radius as f32,
                    d.outer_radius as f32,
                    d.temperature as f32,
                    0.0,
                ]
            }),
            disk_hole: match (disk, &self.metric) {
                (Some(_), Analytic::Wormhole(w)) => {
                    let (mass, spin) = far_hole(w);
                    [mass as f32, spin as f32, 0.0, 0.0]
                }
                (Some(_), Analytic::Schwarzschild { mass }) => [*mass as f32, 0.0, 0.0, 0.0],
                (Some(_), Analytic::Kerr { mass, spin }) => [*mass as f32, *spin as f32, 0.0, 0.0],
                _ => [0.0; 4],
            },
            lattice: self.lattice.map_or([0.0; 4], |l| {
                let mass = match &self.metric {
                    Analytic::Schwarzschild { mass } | Analytic::Kerr { mass, .. } => *mass,
                    _ => 0.0,
                };
                [
                    l.spacing as f32,
                    l.extent as f32,
                    l.gpu_phase(mass),
                    l.dots_per_edge as f32,
                ]
            }),
            lattice_wave: self.lattice.and_then(|l| l.wave.map(|w| (l, w))).map_or(
                [0.0; 4],
                |(l, w)| {
                    [
                        w.source.separation as f32,
                        w.magnification as f32,
                        w.slab as f32,
                        w.flags(l.speed_color),
                    ]
                },
            ),
            lattice_meta: match (self.lattice, &self.metric) {
                (Some(l), Analytic::Schwarzschild { mass }) => [
                    *mass as f32,
                    0.0,
                    l.flow_mode.code(),
                    if l.speed_color { 1.0 } else { 0.0 },
                ],
                (Some(l), Analytic::Kerr { mass, spin }) => [
                    *mass as f32,
                    *spin as f32,
                    l.flow_mode.code(),
                    if l.speed_color { 1.0 } else { 0.0 },
                ],
                (Some(l), _) => [
                    l.wave.map_or(0.0, |w| w.source.total_mass as f32),
                    0.0,
                    l.flow_mode.code(),
                    if l.speed_color { 1.0 } else { 0.0 },
                ],
                (None, _) => [0.0; 4],
            },
        }
    }

    /// The metric's `@group(1) @binding(0)` scene parameters for backward
    /// null rays (outgoing Kerr-Schild, decision D15). Call after
    /// [`Self::validate`].
    pub fn scene_params(&self) -> SceneParams {
        let params = SceneParams::new(
            &self.metric,
            TracingDirection::BackwardNull,
            self.r_sky,
            self.capture_delta,
            self.revision,
        );
        let (code, at) = (self.destination.code(), self.destination.body_at());
        match self.metric {
            Analytic::Wormhole(w) if self.leads_to_hole() => {
                let (mass, spin) = far_hole(&w);
                params.with_far_hole(&w, code, at, mass, spin)
            }
            Analytic::Wormhole(w) => {
                let params = params.with_destination(code, at);
                match (self.beacon, w.black_bounce()) {
                    (Some(beacon), Some(bounce)) => beacon.pack(params, &bounce, &self.camera),
                    _ => params,
                }
            }
            _ => params,
        }
    }

    /// Whether the job's rays go on from a wormhole to its black hole, and so
    /// need the metric module that has both. The numbered grid shows the
    /// wormhole alone, as the oracle traces it.
    pub fn leads_to_hole(&self) -> bool {
        matches!(self.metric, Analytic::Wormhole(_))
            && self.destination == Destination::BlackHole
            && self.sky == Sky::Stars
    }

    /// Pixels in the image.
    pub fn pixel_count(&self) -> u64 {
        u64::from(self.camera.width) * u64::from(self.camera.height)
    }
}

/// The mass and spin of the black hole a wormhole leads to, in the scene's
/// unit of length.
fn far_hole(w: &metric::Wormhole) -> (f64, f64) {
    let Analytic::Kerr { mass, spin } = w.far_hole() else {
        unreachable!("the far hole is a Kerr hole")
    };
    (mass, spin)
}

/// That hole's accretion disk, from the innermost stable orbit outward, as
/// physics has it: shifted by the Doppler effect and gravity.
fn far_disk(w: &metric::Wormhole) -> Disk {
    let (mass, spin) = far_hole(w);
    Disk {
        inner_radius: metric::kerr_prograde_isco_radius(mass, spin),
        outer_radius: metric::destination::BLACK_HOLE_DISK_OUTER_RADIUS * w.throat_radius,
        temperature: metric::destination::BLACK_HOLE_DISK_TEMPERATURE,
        film_look: false,
        telescope: None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A camera at (0, −30, 0) looking at the origin, +z up, 60° vertical
    /// field of view, with the flat-space tetrad (good enough for packing
    /// and validation tests).
    pub(crate) fn job() -> GpuJob {
        GpuJob {
            metric: Analytic::Schwarzschild { mass: 1.0 },
            camera: CameraRays {
                position: [5.0, 0.0, -30.0, 0.0],
                u: [1.0, 0.0, 0.0, 0.0],
                forward: [0.0, 0.0, 1.0, 0.0],
                right: [0.0, 1.0, 0.0, 0.0],
                up: [0.0, 0.0, 0.0, 1.0],
                tan_half_fov: (30f64).to_radians().tan(),
                aspect: 16.0 / 9.0,
                width: 32,
                height: 18,
            },
            r_sky: 1e4,
            sky: Sky::NumberedGrid,
            desert: None,
            voyage: None,
            disk: None,
            lattice: None,
            destination: Default::default(),
            beacon: None,
            capture_delta: 0.01,
            length_unit: 1.0,
            revision: std::array::from_fn(|i| i as u8 + 1),
            settings: GpuSettings::default(),
        }
    }

    #[test]
    fn valid_job_packs_with_tau_zero_at_the_camera() {
        let job = job();
        job.validate().unwrap();
        let p = job.render_params();
        // The camera time is the time origin: τ = 0 whatever t_camera is.
        assert_eq!(p.origin, [0.0, 0.0, -30.0, 0.0]);
        assert_eq!((p.width, p.height, p.max_steps), (32, 18, 100_000));
        assert_eq!((p.rtol, p.atol, p.null_tolerance), (1e-6, 1e-6, 1e-3));
        assert_eq!(job.revision_word(), 0x0403_0201);
        assert_eq!(job.scene_params().revision[0], job.revision_word());
        assert_eq!(job.scene_params().ks_sign, -1.0);

        // Value: protects=the camera tetrad, projection and length unit packed into RenderParams; fails_when=render_params drops or swaps a field (right/up, tan_half_fov/aspect, length_unit); why_new=CI checked only origin, size and tolerances, and the GPU tests run locally only; seam=none; no_claim=the f32 rounding of the tetrad
        let c = &job.camera;
        let f32x4 = |v: &[f64; 4]| v.map(|x| x as f32);
        assert_eq!(
            [p.u, p.forward, p.right, p.up],
            [
                f32x4(&c.u),
                f32x4(&c.forward),
                f32x4(&c.right),
                f32x4(&c.up)
            ]
        );
        assert_eq!(
            (p.tan_half_fov, p.aspect),
            (c.tan_half_fov as f32, c.aspect as f32)
        );
        let scaled = GpuJob {
            length_unit: 2.5,
            ..job.clone()
        };
        assert_eq!(scaled.render_params().length_unit, 2.5);
        assert_eq!(p.sky, 0, "the numbered grid");
        let stars = GpuJob {
            sky: Sky::Stars,
            ..job.clone()
        };
        assert_eq!(stars.render_params().sky, 1);
    }

    /// A flat slice of one bubble with these parameters (no flow, clocks at
    /// 1): valid in f64, and what its f32 packing holds is the question.
    fn bubble_slice(centre: [f64; 3], sigma: f64) -> Analytic {
        Analytic::FlatSlice(
            metric::FlatSlice::new(&[metric::WarpBubble {
                centre,
                radius: 1.0,
                sigma,
                speed: 0.0,
                direction: [0.0, 0.0, 1.0],
                lapse: 1.0,
                shape: metric::BubbleShape::Sphere,
            }])
            .expect("a valid bubble in f64"),
        )
    }

    /// Every rejection names its field.
    #[test]
    fn invalid_jobs_name_the_field() {
        type Edit = fn(&mut GpuJob);
        let cases: [(&str, Edit); 45] = [
            ("settings.rtol", |j| j.settings.rtol = 1e-9),
            ("settings.atol", |j| j.settings.atol = f64::NAN),
            ("settings.null_tolerance", |j| {
                j.settings.null_tolerance = 0.0
            }),
            ("settings.max_steps", |j| j.settings.max_steps = 0),
            ("r_sky", |j| j.r_sky = 1e17),
            ("capture_delta", |j| j.capture_delta = 1.0),
            ("length_unit", |j| j.length_unit = 1e-50),
            ("metric", |j| {
                j.metric = Analytic::Schwarzschild { mass: 1e-20 }
            }),
            // Value: protects=a GpuJob whose warp bubble has no finite f32 packing (a centre past f32's range, a subnormal sigma) is refused under metric, not packed; fails_when=validate's flat-slice check is dropped: SceneParams::new then panics on the sigma or packs an infinite centre; why_new=the bubble branch is new (T21) and GpuJob is public, built by the CLI, the web crate and tests; seam=none; no_claim=the scene validator's ranges
            ("metric", |j| j.metric = bubble_slice([1e39, 0.0, 0.0], 1.0)),
            ("metric", |j| j.metric = bubble_slice([0.0; 3], 1e-39)),
            // Value: protects=GpuJob::validate refuses non-finite f32 background_shift and invalid Voyage fields or Schwarzschild pairing; fails_when=public Rust callers pack Inf/NaN into bg_shift or voyage uniforms; why_new=Step 11 review found background_shift and voyage unvalidated in GpuJob::validate; seam=none; no_claim=scene JSON schema validation (scene::validate)
            ("metric", |j| {
                j.metric = Analytic::FlatSlice(
                    metric::FlatSlice::with_background_shift(&[], [1e39, 0.0, 0.0]).unwrap(),
                );
            }),
            ("voyage", |j| {
                j.voyage = Some(Voyage {
                    ship_position: [0.0; 3],
                    speed: 2.0,
                    galaxy_position: [72.0, 0.0, -1.2],
                    galaxy_radius: 12.5,
                    doppler: true,
                    galaxy: true,
                    starfield: true,
                    hdr: false,
                    bloom: false,
                    auto_exposure: false,
                    vignette: false,
                    outside: false,
                    passing: Default::default(),
                    samples: 1,
                });
            }),
            ("voyage", |j| {
                j.metric = Analytic::Minkowski;
                j.voyage = Some(Voyage {
                    ship_position: [f64::NAN, 0.0, 0.0],
                    speed: 0.5,
                    galaxy_position: [72.0, 0.0, -1.2],
                    galaxy_radius: 12.5,
                    doppler: true,
                    galaxy: true,
                    starfield: true,
                    hdr: false,
                    bloom: false,
                    auto_exposure: false,
                    vignette: false,
                    outside: false,
                    passing: Default::default(),
                    samples: 1,
                });
            }),
            ("voyage", |j| {
                j.metric = Analytic::Minkowski;
                j.voyage = Some(Voyage {
                    ship_position: [0.0; 3],
                    speed: -0.5,
                    galaxy_position: [72.0, 0.0, -1.2],
                    galaxy_radius: 12.5,
                    doppler: true,
                    galaxy: true,
                    starfield: true,
                    hdr: false,
                    bloom: false,
                    auto_exposure: false,
                    vignette: false,
                    outside: false,
                    passing: Default::default(),
                    samples: 1,
                });
            }),
            ("voyage.galaxy_radius", |j| {
                j.metric = Analytic::Minkowski;
                j.voyage = Some(Voyage {
                    ship_position: [0.0; 3],
                    speed: 0.5,
                    galaxy_position: [72.0, 0.0, -1.2],
                    galaxy_radius: 0.0,
                    doppler: true,
                    galaxy: true,
                    starfield: true,
                    hdr: false,
                    bloom: false,
                    auto_exposure: false,
                    vignette: false,
                    outside: false,
                    passing: Default::default(),
                    samples: 1,
                });
            }),
            ("voyage.samples", |j| {
                j.metric = Analytic::Minkowski;
                j.voyage = Some(Voyage {
                    ship_position: [0.0; 3],
                    speed: 0.5,
                    galaxy_position: [72.0, 0.0, -1.2],
                    galaxy_radius: 12.5,
                    doppler: true,
                    galaxy: true,
                    starfield: true,
                    hdr: false,
                    bloom: false,
                    auto_exposure: false,
                    vignette: false,
                    outside: false,
                    passing: Default::default(),
                    samples: 0,
                });
            }),
            // Value: protects=GpuJob::validate refuses an accretion disk the shader cannot paint (no hole, beside a voyage, radii or temperature without a positive f32, an inverted or infinite outer edge); fails_when=a disk check is dropped or reordered, so the GPU divides by a zero temperature or paints a disk around flat space; why_new=the disk branch is new and no test reached it; seam=none; no_claim=the scene validator's disk ranges (scene/tests/validate.rs)
            ("disk", |j| {
                j.metric = Analytic::Minkowski;
                j.disk = Some(DISK);
            }),
            // A voyage may fly past a Kerr hole, but the disk is the stars
            // environment's alone.
            ("disk", |j| {
                j.metric = Analytic::Kerr {
                    mass: 1.0,
                    spin: 0.6,
                };
                j.voyage = Some(Voyage {
                    ship_position: [0.0; 3],
                    speed: 0.5,
                    galaxy_position: [72.0, 0.0, -1.2],
                    galaxy_radius: 12.5,
                    doppler: true,
                    galaxy: true,
                    starfield: true,
                    hdr: false,
                    bloom: false,
                    auto_exposure: false,
                    vignette: false,
                    outside: false,
                    passing: Default::default(),
                    samples: 1,
                });
                j.disk = Some(DISK);
            }),
            ("disk.inner_radius", |j| {
                j.disk = Some(Disk {
                    inner_radius: 0.0,
                    ..DISK
                })
            }),
            ("disk.temperature", |j| {
                j.disk = Some(Disk {
                    temperature: f64::NAN,
                    ..DISK
                })
            }),
            ("disk.outer_radius", |j| {
                j.disk = Some(Disk {
                    outer_radius: DISK.inner_radius,
                    ..DISK
                })
            }),
            ("disk.outer_radius", |j| {
                j.disk = Some(Disk {
                    outer_radius: 1e39,
                    ..DISK
                })
            }),
            // Value: protects=GpuJob::validate holds jobs built without a scene to the scene's disk bounds (temperature range, inner edge outside the photon orbit, radii distinct in f32, outer edge inside the sky at √(r² + a²)); fails_when=a bound is dropped: the shader's Planck factor overflows into NaN pixels, paints gas where no orbit exists, fades over a zero-width interval, or the disk lies beyond the sky and silently vanishes; why_new=the adversarial review found these jobs accepted; seam=none; no_claim=the scene validator's messages (scene/tests/validate.rs)
            ("disk.temperature", |j| {
                j.disk = Some(Disk {
                    temperature: 500.0,
                    ..DISK
                })
            }),
            ("disk.temperature", |j| {
                j.disk = Some(Disk {
                    temperature: 2e4,
                    ..DISK
                })
            }),
            // Inside the photon orbit, 3 M without spin.
            ("disk.inner_radius", |j| {
                j.disk = Some(Disk {
                    inner_radius: 2.9,
                    ..DISK
                })
            }),
            // Distinct in f64, one value in f32.
            ("disk.outer_radius", |j| {
                j.disk = Some(Disk {
                    outer_radius: DISK.inner_radius * (1.0 + 1e-9),
                    ..DISK
                })
            }),
            // Inside the sky in r, beyond it at √(r² + a²).
            ("disk.outer_radius", |j| {
                j.metric = Analytic::Kerr {
                    mass: 1.0,
                    spin: 0.9,
                };
                j.disk = Some(Disk {
                    inner_radius: metric::kerr_prograde_isco_radius(1.0, 0.9),
                    outer_radius: j.r_sky - 1e-5,
                    ..DISK
                })
            }),
            // Value: protects=GpuJob::validate refuses a lattice env_lattice.wgsl cannot paint (on a warp-bubble slice, beside a disk, zero spacing, extent inside a cell or past the sky, NaN phase, dots outside 4..=48); fails_when=a lattice check is dropped or names another field, so a public caller packs it and the GPU walks a zero-size grid or loops past its bound; why_new=the lattice branch is new and no test reached it; seam=none; no_claim=the scene validator's lattice messages (scene/tests/validate.rs)
            ("lattice", |j| {
                j.metric = bubble_slice([0.0; 3], 1.0);
                j.lattice = Some(LATTICE);
            }),
            ("lattice", |j| {
                j.disk = Some(DISK);
                j.lattice = Some(LATTICE);
            }),
            ("lattice.spacing", |j| {
                j.lattice = Some(Lattice {
                    spacing: 0.0,
                    ..LATTICE
                })
            }),
            ("lattice.extent", |j| {
                j.lattice = Some(Lattice {
                    extent: f64::INFINITY,
                    ..LATTICE
                })
            }),
            ("lattice.extent", |j| {
                j.lattice = Some(Lattice {
                    extent: LATTICE.spacing,
                    ..LATTICE
                })
            }),
            ("lattice.extent", |j| {
                j.lattice = Some(Lattice {
                    extent: j.r_sky,
                    ..LATTICE
                })
            }),
            ("lattice.phase", |j| {
                j.lattice = Some(Lattice {
                    phase: f64::NAN,
                    ..LATTICE
                })
            }),
            ("lattice.dots_per_edge", |j| {
                j.lattice = Some(Lattice {
                    dots_per_edge: 49,
                    ..LATTICE
                })
            }),
            // A wave needs its pair, flat space and a lattice that does not fold.
            ("lattice.wave", |j| {
                j.lattice = Some(Lattice {
                    flow_mode: LatticeFlowMode::Wave,
                    ..LATTICE
                })
            }),
            ("lattice.wave", |j| {
                j.lattice = Some(Lattice {
                    wave: Some(WAVE),
                    ..LATTICE
                })
            }),
            ("lattice.wave", |j| {
                j.metric = Analytic::Schwarzschild { mass: 1.0 };
                j.lattice = Some(WAVE_LATTICE);
            }),
            ("lattice.wave.magnification", |j| {
                j.metric = Analytic::Minkowski;
                j.lattice = Some(Lattice {
                    wave: Some(LatticeWave {
                        magnification: 1e3,
                        ..WAVE
                    }),
                    ..WAVE_LATTICE
                });
            }),
            ("lattice.wave.separation", |j| {
                j.metric = Analytic::Minkowski;
                j.lattice = Some(Lattice {
                    spacing: 30.0,
                    wave: Some(LatticeWave {
                        source: BinaryWave {
                            total_mass: 0.1,
                            separation: 1.0,
                            inspiral: false,
                        },
                        ..WAVE
                    }),
                    ..WAVE_LATTICE
                });
            }),
            ("camera", |j| j.camera.height = 0),
            ("camera.position", |j| j.camera.position[2] = -2e4),
            ("camera.position", |j| j.camera.position[1] = 1e39),
            ("camera.forward", |j| j.camera.forward[1] = f64::INFINITY),
            ("camera.tan_half_fov", |j| j.camera.tan_half_fov = -1.0),
        ];
        for (field, edit) in cases {
            let mut j = job();
            edit(&mut j);
            let err = j.validate().unwrap_err();
            assert_eq!(err.field, field, "{err}");
        }
    }

    /// The demo's lattice: 8 M cubes out to 36 M, mid-cycle, 20 dots an edge.
    const LATTICE: Lattice = Lattice {
        spacing: 8.0,
        extent: 36.0,
        phase: 9.0,
        flow_mode: LatticeFlowMode::River,
        speed_color: true,
        dots_per_edge: 20,
        wave: None,
    };

    /// A pair 10 M apart, its wave drawn 60 times larger.
    const WAVE: LatticeWave = LatticeWave {
        source: BinaryWave {
            total_mass: 1.0,
            separation: 10.0,
            inspiral: false,
        },
        magnification: 60.0,
        slab: 4.0,
        reference: true,
    };

    const WAVE_LATTICE: Lattice = Lattice {
        flow_mode: LatticeFlowMode::Wave,
        wave: Some(WAVE),
        ..LATTICE
    };

    /// A wave's time reaches the GPU reduced by its pair's orbit, though flat
    /// space has no hole, and a shrinking orbit's held at its end.
    #[test]
    fn a_wave_keeps_its_time_in_flat_space() {
        let mut j = job();
        j.metric = Analytic::Minkowski;
        let period = std::f64::consts::TAU / WAVE.source.omega();
        j.lattice = Some(Lattice {
            phase: 1000.0 * period + 25.0,
            ..WAVE_LATTICE
        });
        j.validate().unwrap();
        let p = j.render_params();
        assert!((p.lattice[2] - 25.0).abs() < 1e-5, "{}", p.lattice[2]);
        assert_eq!(p.lattice_meta, [1.0, 0.0, 3.0, 1.0]);
        assert_eq!(p.lattice_wave, [10.0, 60.0, 4.0, 5.0]);

        let mut inspiral = WAVE;
        inspiral.source.inspiral = true;
        inspiral.magnification = 30.0;
        j.lattice = Some(Lattice {
            phase: 1e6,
            wave: Some(inspiral),
            ..WAVE_LATTICE
        });
        j.validate().unwrap();
        let end = inspiral.source.end_time();
        assert!((f64::from(j.render_params().lattice[2]) - end).abs() < 1e-3);
    }

    // Value: protects=a lattice's flow stays smooth at any phase the validator
    // accepts (|phase| <= 1e6): the shader's f32 phase is reduced by the mode's own
    // period in f64, so it lands on the same dots and the same river; fails_when=the
    // raw phase reaches the GPU (at 1e6 an f32 resolves about a tenth of a dot step,
    // so edge-mode dots stutter), or the reduction uses another period and shifts
    // the pattern; why_new=render_params packed the raw phase; seam=none;
    // no_claim=the shader's periods themselves (tests/shader.rs checks the cycle).
    #[test]
    fn a_large_lattice_phase_reaches_the_gpu_reduced_by_its_period() {
        let at = |flow_mode, phase| Lattice {
            flow_mode,
            phase,
            ..LATTICE
        };
        // Edge: 2 · 8 / 20 = 0.8 per dot step; 1e6 is 1 250 000 whole steps.
        let edge = at(LatticeFlowMode::Edge, 1e6 + 0.3);
        assert!(
            (edge.gpu_phase(1.0) - 0.3).abs() < 1e-6,
            "{}",
            edge.gpu_phase(1.0)
        );
        assert!((at(LatticeFlowMode::Edge, -0.5).gpu_phase(1.0) - 0.3).abs() < 1e-6);
        // River: 18 M at M = 2 is 36; 1e6 = 27 777 · 36 + 28.
        let river = at(LatticeFlowMode::River, 1e6);
        assert!(
            (river.gpu_phase(2.0) - 28.0).abs() < 1e-4,
            "{}",
            river.gpu_phase(2.0)
        );
        // Fall: held in [0, 18 M], which the shader also clamps to.
        assert_eq!(at(LatticeFlowMode::Fall, 1e6).gpu_phase(1.0), 18.0);
        assert_eq!(at(LatticeFlowMode::Fall, -3.0).gpu_phase(1.0), 0.0);
        assert_eq!(at(LatticeFlowMode::Fall, 9.0).gpu_phase(1.0), 9.0);
        // Flat space has no flow.
        assert_eq!(at(LatticeFlowMode::Edge, 1e6).gpu_phase(0.0), 0.0);
        // And render_params packs it, with the hole's mass.
        let mut j = job();
        j.lattice = Some(at(LatticeFlowMode::Edge, 1e6 + 0.3));
        assert!((j.render_params().lattice[2] - 0.3).abs() < 1e-6);
    }

    /// The film's disk around the test job's hole: from the ISCO of a
    /// Schwarzschild hole out to 20 M, at 4500 K, in the physical look.
    const DISK: Disk = Disk {
        inner_radius: 6.0,
        outer_radius: 20.0,
        temperature: 4500.0,
        film_look: false,
        telescope: None,
    };

    // Value: protects=RenderParams.disk_look, .disk and .disk_hole, which tell accretion_disk.wgsl whether, where and how to paint the disk and how its gas orbits; fails_when=render_params swaps the radii, drops the temperature, or packs a look code for a job without a disk (the shader then paints a disk of radius 0); why_new=no test read the disk's packing; seam=none; no_claim=the codes matching the shader (tests/shader.rs)
    #[test]
    fn a_disk_packs_its_look_radii_and_temperature() {
        // Without a disk the shader's DISK_NONE and zeros.
        let p = job().render_params();
        assert_eq!((p.disk_look, p.disk, p.disk_hole), (0, [0.0; 4], [0.0; 4]));
        for (film_look, code) in [(false, 1), (true, 2)] {
            let mut j = job();
            j.disk = Some(Disk { film_look, ..DISK });
            j.validate().unwrap();
            let p = j.render_params();
            assert_eq!(p.disk_look, code, "film_look {film_look}");
            assert_eq!(p.disk, [6.0, 20.0, 4500.0, 0.0]);
            assert_eq!(p.disk_hole, [1.0, 0.0, 0.0, 0.0]);
        }
        // A spinning hole takes a disk as well as a Schwarzschild one.
        let mut j = job();
        j.metric = Analytic::Kerr {
            mass: 1.0,
            spin: 0.6,
        };
        j.disk = Some(Disk {
            inner_radius: metric::kerr_prograde_isco_radius(1.0, 0.6),
            ..DISK
        });
        j.validate().unwrap();
        assert_eq!(j.render_params().disk_hole, [1.0, 0.6, 0.0, 0.0]);
    }

    /// The beacon's times count from the camera's present, as the rays' τ do,
    /// whatever the scene calls that moment.
    #[test]
    fn a_beacon_is_packed_alike_at_every_camera_time() {
        let mut j = job();
        j.metric = Analytic::Wormhole(metric::Wormhole {
            throat_radius: 2.5,
            shape: metric::WormholeShape::BlackBounce {
                mass: 1.0,
                orientation: metric::KerrSchildOrientation::Outgoing,
            },
            side: metric::WormholeSide::Near,
        });
        j.sky = Sky::Stars;
        j.beacon = Some(Beacon {
            from: [10.0, 2.0, 0.0],
            time: 24.0,
        });
        j.validate().unwrap();
        let packed = j.scene_params();
        // Dropped 24 before the camera's present.
        assert_eq!(packed.entities[1].p0[2], -24.0);
        j.camera.position[0] = 50.0;
        assert_eq!(j.scene_params().entities, packed.entities);
    }

    /// The longest time a scene may ask for is the renderer's longest too,
    /// whatever the mass: 700 / 0.7 is a hair more than 1000.
    #[test]
    fn a_beacon_may_be_watched_as_long_as_a_scene_says() {
        let mut j = job();
        j.metric = Analytic::Wormhole(metric::Wormhole {
            throat_radius: 1.75,
            shape: metric::WormholeShape::BlackBounce {
                mass: 0.7,
                orientation: metric::KerrSchildOrientation::Outgoing,
            },
            side: metric::WormholeSide::Near,
        });
        j.sky = Sky::Stars;
        let at = |time| {
            Some(Beacon {
                from: [7.0, 1.0, 0.0],
                time,
            })
        };
        j.beacon = at(metric::beacon::LONGEST_TIME * 0.7);
        j.validate().unwrap();
        j.beacon = at(700.1);
        assert!(j.validate().is_err());
    }

    /// The module with a hole on the far side would trace a black bounce as
    /// another wormhole.
    #[test]
    fn no_black_hole_waits_beyond_a_black_bounce() {
        let mut j = job();
        j.metric = Analytic::Wormhole(metric::Wormhole {
            throat_radius: 2.5,
            shape: metric::WormholeShape::BlackBounce {
                mass: 1.0,
                orientation: metric::KerrSchildOrientation::Outgoing,
            },
            side: metric::WormholeSide::Near,
        });
        j.sky = Sky::Stars;
        j.validate().unwrap();
        j.destination = Destination::BlackHole;
        assert_eq!(j.validate().unwrap_err().field, "destination");
    }

    // Value: protects=GpuJob::validate refuses a telescope the passes cannot run (no angular scale, no samples, a beam wider than the blur's kernel may reach, the film look beside it), and the look code and blur of one it takes; fails_when=a check is dropped (a beam of thousands of taps then stalls the GPU, zero samples never finish) or the blur's width takes the FWHM for the standard deviation; why_new=the telescope view is new; seam=none; no_claim=the scene validator's messages (scene/tests/validate.rs), the pixels (tests/gpu_telescope.rs)
    #[test]
    fn a_telescope_is_checked_and_sets_the_blur() {
        const TELESCOPE: Telescope = Telescope {
            gravitational_radius_uas: 3.8,
            beam_fwhm_uas: 20.0,
            scale_bar_uas: Some(50.0),
            samples: 16,
        };
        let with = |telescope, film_look| {
            let mut j = job();
            j.disk = Some(Disk {
                film_look,
                telescope: Some(telescope),
                ..DISK
            });
            j
        };
        let j = with(TELESCOPE, false);
        j.validate().unwrap();
        assert_eq!(j.render_params().disk_look, 3);
        let per_pixel = TELESCOPE.microarcseconds_per_pixel(&j).unwrap();
        let p = TELESCOPE.params(&j).unwrap();
        let sigma = 20.0 / (8.0 * 2.0_f64.ln()).sqrt() / per_pixel;
        assert!((f64::from(p.sigma) - sigma).abs() < 1e-5 * sigma);
        assert_eq!(p.radius, (3.0 * sigma).ceil() as u32);
        assert!((f64::from(p.bar_length) - 50.0 / per_pixel).abs() < 1e-3);
        for (telescope, film_look, field) in [
            (TELESCOPE, true, "disk.telescope"),
            (
                Telescope {
                    gravitational_radius_uas: 0.0,
                    ..TELESCOPE
                },
                false,
                "disk.telescope.gravitational_radius_uas",
            ),
            (
                Telescope {
                    beam_fwhm_uas: f64::NAN,
                    ..TELESCOPE
                },
                false,
                "disk.telescope.beam_fwhm_uas",
            ),
            (
                Telescope {
                    beam_fwhm_uas: 1e6 * per_pixel,
                    ..TELESCOPE
                },
                false,
                "disk.telescope.beam_fwhm_uas",
            ),
            (
                Telescope {
                    scale_bar_uas: Some(-1.0),
                    ..TELESCOPE
                },
                false,
                "disk.telescope.scale_bar_uas",
            ),
            (
                Telescope {
                    scale_bar_uas: Some(1e6),
                    ..TELESCOPE
                },
                false,
                "disk.telescope.scale_bar_uas",
            ),
            (
                Telescope {
                    samples: 0,
                    ..TELESCOPE
                },
                false,
                "disk.telescope.samples",
            ),
        ] {
            let err = with(telescope, film_look).validate().unwrap_err();
            assert!(err.to_string().contains(field), "{field}: {err}");
        }
    }

    /// A camera time beyond the f32 range is fine: only τ reaches the GPU.
    #[test]
    fn huge_camera_time_is_accepted() {
        let mut j = job();
        j.camera.position[0] = 1e300;
        j.validate().unwrap();
        assert_eq!(j.render_params().origin[0], 0.0);
    }
}
