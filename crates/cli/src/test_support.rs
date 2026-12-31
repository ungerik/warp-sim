//! Helpers for the unit tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use geodesic::TerminationClass;
use oracle::{PixelRecord, Tile};
use render::{AdapterSummary, Frame, GpuJob, GpuRay, RenderError};

use crate::adapter::GpuColumn;
use crate::pipeline::{TileRender, TileSource};

/// A fresh directory under the system temp dir, removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "warp-sim-unit-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `fixtures/scenes/<name>`.
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/scenes")
        .join(name)
}

/// The tile files under a checkpoint directory, summed over its render
/// subdirectories.
pub fn tile_files(checkpoint_dir: &Path) -> usize {
    fs::read_dir(checkpoint_dir)
        .unwrap()
        .map(|entry| fs::read_dir(entry.unwrap().path()).unwrap().count())
        .sum()
}

/// A distinct, deterministic record for pixel (px, py), covering every
/// termination class and a −0.0.
pub fn record_for(px: u32, py: u32) -> PixelRecord {
    let f = f64::from(px) + f64::from(py) / 1000.0;
    PixelRecord {
        class: TerminationClass::ALL[(px + py) as usize % TerminationClass::ALL.len()],
        steps: px * 7 + py,
        rhs_evaluations: px * 13 + py,
        exit_direction: [f, -f, 1.0 / (f + 1.0)],
        travel_time: f * 1e3 + 0.1,
        frequency_ratio: 1.0 + f * 1e-9,
        max_null_drift: f * 1e-14,
        min_radius: 3.0 + f,
        final_position: [-f, f, 2.0 * f, 1e4],
        final_momentum: [-1.0, f.sin(), f.cos(), -0.0],
        disk_crossing_radius: None,
    }
}

/// Deterministic fake oracle: colour and record are functions of the
/// pixel coordinates. Counts the tiles it renders.
pub struct FakeSource {
    pub revision: [u8; 32],
    pub rendered: AtomicUsize,
}

impl FakeSource {
    pub fn new(revision: [u8; 32]) -> Self {
        Self {
            revision,
            rendered: AtomicUsize::new(0),
        }
    }
}

/// The colour [`FakeSource`] gives pixel (px, py).
pub fn colour(px: u32, py: u32) -> [u8; 4] {
    [px as u8, py as u8, (px * 3 + py * 5) as u8, 255]
}

impl TileSource for FakeSource {
    fn render_tile(&self, tile: Tile, probes: &[(u32, u32)]) -> TileRender {
        self.rendered.fetch_add(1, Ordering::SeqCst);
        let mut rgba = Vec::new();
        for py in tile.y..tile.y + tile.height {
            for px in tile.x..tile.x + tile.width {
                rgba.push(colour(px, py));
            }
        }
        TileRender {
            tile,
            revision: self.revision,
            rgba,
            probes: probes.iter().map(|&(px, py)| record_for(px, py)).collect(),
        }
    }
}

/// Deterministic fake GPU column: [`gpu_colour`] pixels, SKY rays exiting
/// along +y, or `fail` as its error.
#[derive(Clone, Debug, Default)]
pub struct FakeGpu {
    pub fail: Option<RenderError>,
    /// Status word of every probe ray (a class code); SKY by default.
    pub probe_status: Option<u32>,
    /// Return one pixel too few.
    pub short_frame: bool,
    /// Report a CPU (software) adapter.
    pub software: bool,
    /// Panic while rendering.
    pub panic: bool,
}

/// The colour [`FakeGpu`] gives pixel (px, py).
pub fn gpu_colour(px: u32, py: u32) -> [u8; 4] {
    [255 - px as u8, py as u8, 7, 255]
}

impl GpuColumn for FakeGpu {
    fn adapter(&self) -> AdapterSummary {
        AdapterSummary {
            name: "Test GPU".into(),
            backend: "Metal".into(),
            device_type: if self.software {
                "Cpu"
            } else {
                "IntegratedGpu"
            }
            .into(),
        }
    }

    fn render(&self, job: &GpuJob, probes: &[(u32, u32)]) -> Result<Frame, RenderError> {
        if let Some(err) = &self.fail {
            return Err(err.clone());
        }
        assert!(!self.panic, "a GPU that panics while rendering");
        let (width, height) = (job.camera.width, job.camera.height);
        let mut rgba = Vec::new();
        for py in 0..height {
            for px in 0..width {
                rgba.extend(gpu_colour(px, py));
            }
        }
        if self.short_frame {
            rgba.truncate(rgba.len() - 4);
        }
        let sky = TerminationClass::Sky.code();
        let ray = GpuRay {
            x: [-1e4, 0.0, 1e4, 0.0],
            k: [-1.0, 0.0, 1.0, 0.0],
            min_radius: 30.0,
            steps: 3,
            rhs: 20,
            status: sky,
            revision: job.revision_word(),
            ..Default::default()
        };
        Ok(Frame {
            width,
            height,
            rgba,
            diagnostics: vec![[sky, 3, 20, job.revision_word()]; (width * height) as usize],
            probes: vec![
                GpuRay {
                    status: self.probe_status.unwrap_or(sky),
                    ..ray
                };
                probes.len()
            ],
        })
    }
}
