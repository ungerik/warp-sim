//! The CPU f64 oracle: the precision authority of the validation ladder.
//!
//! Exposed as a pure tile function (scene revision, camera, tile in; pixels
//! and diagnostics out) with no threading inside the crate: the `cli` drives
//! it with rayon and `web` drives one instance per worker. Every pixel depends
//! only on the [`Job`] and its own coordinates, so two renders of a tile are
//! bitwise identical and tiles stitch without seams.

mod camera;
pub mod probe;
pub mod referee;
pub mod sky;

use camera::CameraFrame;
pub use camera::CameraTetrad;
use geodesic::{Kind, Limits, RayState, TerminationClass, Tolerances, integrate};
use metric::{
    Analytic, AnalyticProvider, MetricProvider, TracingDirection, WormholeShape, spatial_norm,
};
use serde::{Deserialize, Serialize};

/// Pinhole camera carried by a static observer (the stationarity frame of
/// the metric at the camera event).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// Camera event (t, x, y, z) in the global chart as served for backward
    /// null rays (outgoing Kerr-Schild around a black hole, decision D15). The
    /// ingoing chart's time differs by 4M ln|r/2M − 1|; milestone 1 is
    /// static, so only the spatial position matters yet.
    pub position: [f64; 4],
    /// Look direction in coordinate components; need not be normalised.
    pub forward: [f64; 3],
    /// Approximate up direction; orthogonalised against `forward`.
    pub up: [f64; 3],
    /// Vertical field of view in degrees, in (0, 180).
    pub vertical_fov_deg: f64,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
}

/// Integration and termination settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Radius of the sky sphere (Euclidean coordinate radius in the global
    /// chart); rays crossing it outward terminate SKY.
    pub r_sky: f64,
    /// Relative capture margin δ: CAPTURED when r < r_h(1 − δ).
    pub capture_delta: f64,
    /// Relative tolerance of the Dormand-Prince step control.
    pub rtol: f64,
    /// Absolute tolerance of the Dormand-Prince step control.
    pub atol: f64,
    /// Accepted-step budget per ray; exhausting it terminates MAX_STEPS.
    pub max_steps: u32,
    /// Largest allowed relative null-constraint drift
    /// |g(k,k)| / (α k^t)²; exceeding it terminates NULL_DRIFT_EXCEEDED. The
    /// drift of an accurate ray grows with step count × step tolerance (about
    /// 1e-11 near the photon sphere and 1e-8 from a camera at r = 2.001 M at
    /// 1e-12), so it must be at least [`NULL_TOLERANCE_FACTOR`] × max(rtol, atol).
    pub null_tolerance: f64,
}

impl Settings {
    /// The integration limits these settings imply, in scene units of order
    /// 1 (`length_unit` 1) and without a stop time.
    pub fn limits(&self) -> Limits {
        Limits {
            tolerances: Tolerances {
                rtol: self.rtol,
                atol: self.atol,
            },
            r_sky: self.r_sky,
            capture_delta: self.capture_delta,
            max_steps: self.max_steps,
            null_tolerance: self.null_tolerance,
            t_end: None,
            length_unit: 1.0,
            disk: None,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            r_sky: 1e4,
            capture_delta: 1e-2,
            rtol: 1e-12,
            atol: 1e-12,
            max_steps: 1_000_000,
            null_tolerance: 1e-6,
        }
    }
}

pub use metric::{MAX_SKY_RADIUS, MIN_LENGTH, NULL_TOLERANCE_FACTOR};

/// Why a [`Job`] could not be built.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum JobError {
    #[error("camera: {0}")]
    Camera(String),
    /// `field` names the offending [`Settings`] field.
    #[error("settings.{field}: {message}")]
    Settings {
        field: &'static str,
        message: String,
    },
    #[error("metric: {0}")]
    Metric(String),
}

/// Everything a tile render depends on.
#[derive(Clone, Debug)]
pub struct Job {
    metric: Analytic,
    camera: Camera,
    settings: Settings,
    revision: [u8; 32],
    disk: Option<geodesic::Disk>,
    provider: AnalyticProvider,
    frame: CameraFrame,
}

impl Job {
    /// Validates the camera against the metric (the camera needs a static
    /// observer, so it must sit outside any horizon) and the settings.
    pub fn new(
        metric: Analytic,
        camera: Camera,
        settings: Settings,
        revision: [u8; 32],
    ) -> Result<Self, JobError> {
        Self::new_with_observer(metric, camera, None, settings, revision)
    }

    /// Like [`Job::new`], with an optional observer coordinate 3-velocity
    /// `v = dx⃗/dt` (`u ∝ (1, v)`). When `None`, uses the metric's static
    /// stationarity frame; when `Some(-v_bubble)` in a comoving warp-bubble
    /// chart, places the camera at rest in the external universe.
    pub fn new_with_observer(
        metric: Analytic,
        camera: Camera,
        observer_velocity: Option<[f64; 3]>,
        settings: Settings,
        revision: [u8; 32],
    ) -> Result<Self, JobError> {
        let s = &settings;
        let settings_err = |field, message: &str| {
            Err(JobError::Settings {
                field,
                message: message.to_owned(),
            })
        };
        if !(s.r_sky >= MIN_LENGTH && s.r_sky <= MAX_SKY_RADIUS) {
            return settings_err(
                "r_sky",
                &format!("must be in [{MIN_LENGTH:e}, {MAX_SKY_RADIUS:e}]"),
            );
        }
        if !(s.capture_delta >= 0.0 && s.capture_delta < 1.0) {
            return settings_err("capture_delta", "must be in [0, 1)");
        }
        for (field, tolerance) in [("rtol", s.rtol), ("atol", s.atol)] {
            if !(tolerance > 0.0 && tolerance.is_finite()) {
                return settings_err(field, "must be finite and positive");
            }
        }
        if s.max_steps == 0 {
            return settings_err("max_steps", "must be at least 1");
        }
        if !(s.null_tolerance >= NULL_TOLERANCE_FACTOR * s.rtol.max(s.atol)) {
            return settings_err(
                "null_tolerance",
                &format!("must be at least {NULL_TOLERANCE_FACTOR:e} × max(rtol, atol)"),
            );
        }
        // Exhaustive, so a new metric cannot skip its parameter check.
        match metric {
            Analytic::Schwarzschild { mass } if !(mass.is_finite() && mass >= MIN_LENGTH) => {
                return Err(JobError::Metric(format!(
                    "Schwarzschild mass must be finite and at least {MIN_LENGTH:e}, got {mass}"
                )));
            }
            Analytic::Kerr { mass, spin } => {
                if !(mass.is_finite() && mass >= MIN_LENGTH) {
                    return Err(JobError::Metric(format!(
                        "Kerr mass must be finite and at least {MIN_LENGTH:e}, got {mass}"
                    )));
                }
                if !(spin.is_finite() && spin.abs() < mass) {
                    return Err(JobError::Metric(format!(
                        "Kerr spin |a| must be strictly less than mass M ({mass}), got {spin}"
                    )));
                }
            }
            Analytic::ChargedHoles(holes) => {
                if let Some(hole) = holes.holes().iter().find(|hole| hole.mass < MIN_LENGTH) {
                    return Err(JobError::Metric(format!(
                        "a charged hole's mass must be at least {MIN_LENGTH:e}, got {}",
                        hole.mass
                    )));
                }
            }
            // FlatSlice::new validated the bubbles.
            Analytic::Schwarzschild { .. } | Analytic::Minkowski | Analytic::FlatSlice(_) => {}
            Analytic::Wormhole(w) => {
                let lengths = match w.shape {
                    WormholeShape::Ellis => [w.throat_radius, w.throat_radius],
                    WormholeShape::BlackBounce { mass, .. } => [w.throat_radius, mass],
                    WormholeShape::Interstellar {
                        half_length,
                        lensing_mass,
                    } => {
                        if !(half_length.is_finite() && half_length >= 0.0) {
                            return Err(JobError::Metric(format!(
                                "wormhole half length must be finite and not negative, got {half_length}"
                            )));
                        }
                        [w.throat_radius, lensing_mass]
                    }
                };
                for length in lengths {
                    if !(length.is_finite() && length >= MIN_LENGTH) {
                        return Err(JobError::Metric(format!(
                            "wormhole lengths must be finite and at least {MIN_LENGTH:e}, got {length}"
                        )));
                    }
                }
                if !(spatial_norm(&camera.position) >= w.throat_radius) {
                    return Err(JobError::Camera(
                        "camera must be at least the wormhole's throat radius from the origin"
                            .to_string(),
                    ));
                }
            }
        }
        let provider = metric.provider(TracingDirection::BackwardNull);
        let frame = CameraFrame::new_with_observer(&provider, &camera, observer_velocity)?;
        if spatial_norm(&camera.position) >= s.r_sky {
            return Err(JobError::Camera(
                "camera must be inside the sky sphere".to_string(),
            ));
        }
        Ok(Self {
            metric,
            camera,
            settings,
            revision,
            disk: None,
            provider,
            frame,
        })
    }

    /// Attaches a thin equatorial accretion disk (`z = 0`, Boyer-Lindquist
    /// radii `inner_radius` to `outer_radius`) to a black-hole job so rays
    /// crossing it terminate with [`TerminationClass::Disk`].
    pub fn with_disk(mut self, inner_radius: f64, outer_radius: f64) -> Result<Self, JobError> {
        let (r_h, spin) = match self.metric {
            Analytic::Schwarzschild { mass } => (2.0 * mass, 0.0),
            Analytic::Kerr { mass, spin } => {
                (mass + (mass * mass - spin * spin).max(0.0).sqrt(), spin)
            }
            _ => {
                return Err(JobError::Metric(
                    "an accretion disk needs a Schwarzschild or Kerr black hole".to_owned(),
                ));
            }
        };
        if !(inner_radius.is_finite() && inner_radius > r_h) {
            return Err(JobError::Metric(format!(
                "disk inner_radius must be finite and outside the horizon ({r_h}), got {inner_radius}"
            )));
        }
        if !(outer_radius.is_finite()
            && outer_radius > inner_radius
            && outer_radius < self.settings.r_sky)
        {
            return Err(JobError::Metric(format!(
                "disk outer_radius must be finite and in ({inner_radius}, {}), got {outer_radius}",
                self.settings.r_sky
            )));
        }
        self.disk = Some(geodesic::Disk {
            inner_radius,
            outer_radius,
            spin,
        });
        Ok(self)
    }

    /// The thin equatorial accretion disk attached to this job, if any.
    pub fn disk(&self) -> Option<geodesic::Disk> {
        self.disk
    }

    /// The integration limits the job's settings imply.
    pub fn limits(&self) -> Limits {
        Limits {
            length_unit: self.length_unit(),
            disk: self.disk,
            ..self.settings.limits()
        }
    }

    /// The scene's unit of length for the integrator's absolute step limits:
    /// the black hole's mass, the smallest warp bubble's radius, the
    /// wormhole's throat radius (a black bounce's mass), or in flat
    /// space the camera's distance from the origin (1 at the origin).
    pub fn length_unit(&self) -> f64 {
        match self.metric {
            Analytic::Schwarzschild { mass } | Analytic::Kerr { mass, .. } => mass,
            Analytic::FlatSlice(bubbles) => bubbles.smallest_radius(),
            Analytic::ChargedHoles(holes) => holes.smallest_mass(),
            Analytic::Wormhole(w) => w.length_unit(),
            Analytic::Minkowski => {
                let r = spatial_norm(&self.camera.position);
                if r > 0.0 { r } else { 1.0 }
            }
        }
    }

    /// The metric provider in the chart backward null rays need (D15).
    pub fn provider(&self) -> &AnalyticProvider {
        &self.provider
    }

    /// The camera's static observer and orthonormal triad: the GPU column
    /// starts its pixel rays from the same f64 frame, so the ladder's columns
    /// differ only by their integration.
    pub fn camera_tetrad(&self) -> CameraTetrad {
        self.frame.tetrad
    }

    /// The backward camera ray through normalised device coordinates
    /// (`ndc_x`, `ndc_y`) ∈ [−1, 1]², +x right and +y up; (0, 0) is the view
    /// direction. Its tangent is past-directed with g(k, u) = 1 for the
    /// camera's static observer u.
    pub fn ray_at(&self, ndc_x: f64, ndc_y: f64) -> RayState {
        self.frame.ray(ndc_x, ndc_y)
    }

    pub fn metric(&self) -> &Analytic {
        &self.metric
    }

    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The scene revision id this job renders, echoed into every output.
    pub fn revision(&self) -> [u8; 32] {
        self.revision
    }
}

/// A rectangle of pixels; `x`, `y` is the top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Tile {
    pub fn pixel_count(self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Whether pixel (`px`, `py`) lies inside the tile.
    pub fn contains(self, px: u32, py: u32) -> bool {
        (self.x..self.x + self.width).contains(&px) && (self.y..self.y + self.height).contains(&py)
    }
}

/// Splits a `width`×`height` image into row-major tiles of at most
/// `tile_size`×`tile_size` pixels.
pub fn tiles(width: u32, height: u32, tile_size: u32) -> Vec<Tile> {
    assert!(tile_size > 0, "tile_size must be positive");
    let mut out = Vec::new();
    let mut y = 0;
    while y < height {
        let h = tile_size.min(height - y);
        let mut x = 0;
        while x < width {
            let w = tile_size.min(width - x);
            out.push(Tile {
                x,
                y,
                width: w,
                height: h,
            });
            x += w;
        }
        y += h;
    }
    out
}

/// Index of the tile holding pixel (`px`, `py`) in [`tiles`]`(width, _,
/// tile_size)` order.
pub fn tile_index(width: u32, tile_size: u32, px: u32, py: u32) -> usize {
    let per_row = width.div_ceil(tile_size) as usize;
    (py / tile_size) as usize * per_row + (px / tile_size) as usize
}

/// The traced result of one pixel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelRecord {
    /// Termination class.
    pub class: TerminationClass,
    /// Accepted integrator steps.
    pub steps: u32,
    /// Right-hand-side evaluations, including rejected trial steps.
    pub rhs_evaluations: u32,
    /// Unit Euclidean direction of the ray's spatial motion when it crossed
    /// the sky sphere (SKY, FAR_SKY, and DISK rays that continued to the sky;
    /// zero otherwise).
    pub exit_direction: [f64; 3],
    /// Coordinate travel time t_camera − t_end.
    pub travel_time: f64,
    /// ν_camera / ν_sky between the camera's static observer and a static
    /// observer at the sky crossing (SKY, FAR_SKY, and DISK rays that
    /// continued to the sky; zero otherwise).
    pub frequency_ratio: f64,
    /// Largest relative null-constraint drift seen along the ray.
    pub max_null_drift: f64,
    /// Smallest Euclidean coordinate radius reached (the photon-sphere mask
    /// of the acceptance definition uses it). Around several charged holes
    /// the oracle's is the smallest distance to the nearest of them, wherever
    /// they are; the GPU column's stays the distance from the origin.
    pub min_radius: f64,
    /// Final position x^μ.
    pub final_position: [f64; 4],
    /// Final momentum k^μ (past-directed for camera rays).
    pub final_momentum: [f64; 4],
    /// Boyer-Lindquist equatorial radius of the first accretion-disk crossing
    /// (`DISK` rays only; omitted from JSON when `None` so non-disk probe
    /// dumps keep their exact layout).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_crossing_radius: Option<f64>,
}

impl PixelRecord {
    /// The number of floats in [`Self::floats`].
    pub const FLOAT_COUNT: usize = 16;

    /// Whether the ray reached the sky sphere (`SKY`, `FAR_SKY`, or a `DISK`
    /// ray that passed through the disk and escaped to `r_sky`).
    pub fn has_sky_exit(&self) -> bool {
        self.class.is_sky()
            || (self.class == TerminationClass::Disk && self.exit_direction != [0.0; 3])
    }

    /// Every float of the record in declaration order: exit_direction,
    /// travel_time, frequency_ratio, max_null_drift, min_radius,
    /// final_position, final_momentum, disk_crossing_radius (0 when `None`).
    pub fn floats(&self) -> [f64; Self::FLOAT_COUNT] {
        let [d0, d1, d2] = self.exit_direction;
        let [x0, x1, x2, x3] = self.final_position;
        let [k0, k1, k2, k3] = self.final_momentum;
        [
            d0,
            d1,
            d2,
            self.travel_time,
            self.frequency_ratio,
            self.max_null_drift,
            self.min_radius,
            x0,
            x1,
            x2,
            x3,
            k0,
            k1,
            k2,
            k3,
            self.disk_crossing_radius.unwrap_or(0.0),
        ]
    }

    /// The record with these counts and [`Self::floats`].
    pub fn from_floats(
        class: TerminationClass,
        steps: u32,
        rhs_evaluations: u32,
        f: [f64; Self::FLOAT_COUNT],
    ) -> Self {
        Self {
            class,
            steps,
            rhs_evaluations,
            exit_direction: [f[0], f[1], f[2]],
            travel_time: f[3],
            frequency_ratio: f[4],
            max_null_drift: f[5],
            min_radius: f[6],
            final_position: [f[7], f[8], f[9], f[10]],
            final_momentum: [f[11], f[12], f[13], f[14]],
            disk_crossing_radius: (f[15] > 0.0).then_some(f[15]),
        }
    }
}

/// The output of [`render_tile`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TileOutput {
    pub tile: Tile,
    /// The job's scene revision id.
    pub revision: [u8; 32],
    /// 8-bit sRGB pixels, row-major within the tile.
    pub rgba: Vec<[u8; 4]>,
    /// Per-pixel diagnostics, row-major within the tile.
    pub pixels: Vec<PixelRecord>,
}

/// Renders one tile. Pure: depends only on `job` and `tile`.
pub fn render_tile(job: &Job, tile: Tile) -> TileOutput {
    let mut pixels = Vec::with_capacity(tile.pixel_count());
    let rgba = render_tile_with(job, tile, |_, _, record| pixels.push(record));
    TileOutput {
        tile,
        revision: job.revision,
        rgba,
        pixels,
    }
}

/// The colours of [`render_tile`], handing each pixel's coordinates and
/// record to `visit` (row-major, as the colours) instead of keeping them: a
/// caller that needs a few records does not hold one for every pixel.
pub fn render_tile_with(
    job: &Job,
    tile: Tile,
    mut visit: impl FnMut(u32, u32, PixelRecord),
) -> Vec<[u8; 4]> {
    let mut rgba = Vec::with_capacity(tile.pixel_count());
    for py in tile.y..tile.y + tile.height {
        for px in tile.x..tile.x + tile.width {
            let record = trace_pixel(job, px, py);
            rgba.push(pixel_color(&record));
            visit(px, py, record);
        }
    }
    rgba
}

/// Traces the ray through the centre of pixel (`px`, `py`); (0, 0) is the
/// top-left pixel.
pub fn trace_pixel(job: &Job, px: u32, py: u32) -> PixelRecord {
    let (ndc_x, ndc_y) = job.frame.pixel_ndc(px, py);
    trace_ray(job, job.ray_at(ndc_x, ndc_y))
}

/// Traces a backward ray from the camera event and records its result.
pub fn trace_ray(job: &Job, start: RayState) -> PixelRecord {
    let metric = &job.provider;
    let holes = match job.metric() {
        Analytic::ChargedHoles(holes) => Some(holes),
        _ => None,
    };
    let mut last = start.x;
    let mut nearest = f64::INFINITY;
    let trace = integrate(metric, start, Kind::Null, &job.limits(), |state| {
        if let Some(holes) = holes {
            nearest = nearest.min(holes.nearest_approach(&last, &state.x));
            last = state.x;
        }
    });
    let x = trace.state.x;
    let k = trace.state.k;
    let (exit_direction, frequency_ratio) = if trace.reached_sky {
        sky_observables(metric, &x, &k)
    } else {
        ([0.0; 3], 0.0)
    };
    PixelRecord {
        class: trace.class,
        steps: trace.steps,
        rhs_evaluations: trace.rhs_evaluations,
        exit_direction,
        travel_time: -trace.elapsed,
        frequency_ratio,
        max_null_drift: trace.max_null_drift,
        min_radius: if nearest.is_finite() {
            nearest
        } else {
            trace.min_radius
        },
        final_position: x,
        final_momentum: k,
        disk_crossing_radius: trace.disk_crossing.map(|c| c.radius),
    }
}

/// The observables of a ray ending on the sky at event `x` with momentum
/// `k` (the camera ray's normalisation, g(k, u) = 1 at the camera): the unit
/// Euclidean direction of the spatial momentum, and ν_camera / ν_sky between
/// the camera's static observer and a static observer at `x` (zero where the
/// metric has no timelike stationarity frame). One definition for every
/// column of the ladder: the GPU column evaluates it on its final f32 state.
pub fn sky_observables<M: MetricProvider + ?Sized>(
    metric: &M,
    x: &metric::Vec4,
    k: &metric::Vec4,
) -> ([f64; 3], f64) {
    let exit_direction = metric.sky_direction(k);
    // ν_camera / ν_sky = g(k,u)_camera / g(k,u)_sky with g(k,u)_camera = 1.
    let frequency_ratio = metric.sky_frequency_ratio(x, k);
    (exit_direction, frequency_ratio)
}

/// The sRGB colour of a traced pixel: the numbered sky grid for SKY rays
/// (another set of colours beyond a wormhole, FAR_SKY),
/// black for CAPTURED and TRAPPED, and a distinct flag colour for every
/// failure class.
pub fn pixel_color(record: &PixelRecord) -> [u8; 4] {
    match record.class {
        TerminationClass::Sky => sky::sky_color(&record.exit_direction),
        TerminationClass::FarSky => sky::far_sky_color(&record.exit_direction),
        class => sky::class_color(class),
    }
}

/// The fixed probe-ray set for a `width`×`height` image: a 16×16 grid of
/// pixels at the centres of a uniform 16×16 partition, plus the centre pixel.
/// Shared by the CLI probe dump, the diff harness and the GPU probe readback.
pub fn probe_pixels(width: u32, height: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::with_capacity(257);
    for j in 0..16u64 {
        for i in 0..16u64 {
            let px = ((2 * i + 1) * width as u64 / 32) as u32;
            let py = ((2 * j + 1) * height as u64 / 32) as u32;
            out.push((px, py));
        }
    }
    out.push((width / 2, height / 2));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_image_exactly_once() {
        let (w, h) = (100, 37);
        let mut seen = vec![0u8; (w * h) as usize];
        for t in tiles(w, h, 16) {
            for y in t.y..t.y + t.height {
                for x in t.x..t.x + t.width {
                    seen[(y * w + x) as usize] += 1;
                }
            }
        }
        assert!(seen.iter().all(|&c| c == 1));
    }

    #[test]
    fn tile_index_matches_tiles() {
        let (w, h, size) = (37, 18, 8);
        let all = tiles(w, h, size);
        for py in 0..h {
            for px in 0..w {
                assert!(all[tile_index(w, size, px, py)].contains(px, py));
            }
        }
    }

    #[test]
    fn floats_round_trip() {
        let f: [f64; PixelRecord::FLOAT_COUNT] = std::array::from_fn(|i| i as f64 + 0.5);
        let record = PixelRecord::from_floats(TerminationClass::Sky, 3, 4, f);
        assert_eq!(record.floats(), f);
        assert_eq!(record.final_momentum, [11.5, 12.5, 13.5, 14.5]);
    }

    #[test]
    fn probe_pixels_are_inside_the_image() {
        for (w, h) in [(1, 1), (64, 48), (1920, 1080)] {
            let probes = probe_pixels(w, h);
            assert_eq!(probes.len(), 257);
            assert!(probes.iter().all(|&(x, y)| x < w && y < h));
        }
    }
}
