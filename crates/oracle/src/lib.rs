//! The CPU f64 oracle: the precision authority of the validation ladder.
//!
//! Exposed as a pure tile function (scene revision, camera, tile in; pixels
//! and diagnostics out) with no threading inside the crate: the `cli` drives
//! it with rayon and `web` drives one instance per worker. Every pixel depends
//! only on the [`Job`] and its own coordinates, so two renders of a tile are
//! bitwise identical and tiles stitch without seams.

use geodesic::TerminationClass;
use metric::Analytic;
use serde::{Deserialize, Serialize};

/// Pinhole camera carried by a static observer (the stationarity frame of
/// the metric at the camera event).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// Camera event (t, x, y, z) in the global chart.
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
    /// |g(k,k)| / (α k^t)²; exceeding it terminates NULL_DRIFT_EXCEEDED.
    pub null_tolerance: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            r_sky: 1e4,
            capture_delta: 1e-2,
            rtol: 1e-12,
            atol: 1e-12,
            max_steps: 1_000_000,
            null_tolerance: 1e-9,
        }
    }
}

/// Why a [`Job`] could not be built.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum JobError {
    #[error("camera: {0}")]
    Camera(String),
    #[error("settings: {0}")]
    Settings(String),
}

/// Everything a tile render depends on.
#[derive(Clone, Debug)]
pub struct Job {
    metric: Analytic,
    camera: Camera,
    settings: Settings,
    revision: [u8; 32],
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
        let _ = (&metric, &camera, &settings, &revision);
        todo!("oracle: Job::new (lane A, task T3)")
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
    /// the sky sphere (SKY only; zero otherwise).
    pub exit_direction: [f64; 3],
    /// Coordinate travel time t_camera − t_end.
    pub travel_time: f64,
    /// ν_camera / ν_sky between the camera's static observer and a static
    /// observer at the sky crossing (SKY only; zero otherwise).
    pub frequency_ratio: f64,
    /// Largest relative null-constraint drift seen along the ray.
    pub max_null_drift: f64,
    /// Smallest Euclidean coordinate radius reached (the photon-sphere mask
    /// of the acceptance definition uses it).
    pub min_radius: f64,
    /// Final position x^μ.
    pub final_position: [f64; 4],
    /// Final momentum k^μ (past-directed for camera rays).
    pub final_momentum: [f64; 4],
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
    let mut rgba = Vec::with_capacity((tile.width * tile.height) as usize);
    let mut pixels = Vec::with_capacity(rgba.capacity());
    for py in tile.y..tile.y + tile.height {
        for px in tile.x..tile.x + tile.width {
            let record = trace_pixel(job, px, py);
            rgba.push(pixel_color(&record));
            pixels.push(record);
        }
    }
    TileOutput {
        tile,
        revision: job.revision,
        rgba,
        pixels,
    }
}

/// Traces the ray through the centre of pixel (`px`, `py`); (0, 0) is the
/// top-left pixel.
pub fn trace_pixel(job: &Job, px: u32, py: u32) -> PixelRecord {
    let _ = (job, px, py);
    todo!("oracle: trace_pixel (lane A, task T3)")
}

/// The sRGB colour of a traced pixel: the numbered sky grid for SKY rays,
/// black for CAPTURED, and a distinct flag colour for every failure class.
pub fn pixel_color(record: &PixelRecord) -> [u8; 4] {
    let _ = record;
    todo!("oracle: pixel_color (lane A, task T3)")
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
    fn probe_pixels_are_inside_the_image() {
        for (w, h) in [(1, 1), (64, 48), (1920, 1080)] {
            let probes = probe_pixels(w, h);
            assert_eq!(probes.len(), 257);
            assert!(probes.iter().all(|&(x, y)| x < w && y < h));
        }
    }
}
