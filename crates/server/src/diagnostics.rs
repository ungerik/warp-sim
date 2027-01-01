//! Optical and integrator diagnostics extracted from GPU or oracle frames,
//! including hull visibility, connected-component lensed image counts,
//! null-constraint drift statistics, and honesty-layer disclosures.

use std::collections::VecDeque;

use geodesic::TerminationClass;
use oracle::PixelRecord;
use render::GpuRay;
use scene::Scene;
use serde::{Deserialize, Serialize};

/// Pixel bounding box in image coordinates (`[x_min, y_min, x_max, y_max]`,
/// inclusive) and normalised `[0, 1]` coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelBBox {
    pub x_min: u32,
    pub y_min: u32,
    pub x_max: u32,
    pub y_max: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub norm_x_min: f64,
    pub norm_y_min: f64,
    pub norm_x_max: f64,
    pub norm_y_max: f64,
}

/// Per-class pixel counts across a rendered frame.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassCounts {
    pub sky: u64,
    /// The sky beyond a wormhole.
    #[serde(default)]
    pub far_sky: u64,
    pub captured: u64,
    pub hull: u64,
    pub ground: u64,
    #[serde(default)]
    pub disk: u64,
    pub trapped: u64,
    pub max_steps: u64,
    pub step_underflow: u64,
    pub null_drift_exceeded: u64,
    pub out_of_domain: u64,
    pub invalid_metric: u64,
    pub other: u64,
}

impl ClassCounts {
    pub fn failure_total(&self) -> u64 {
        self.max_steps
            + self.step_underflow
            + self.null_drift_exceeded
            + self.out_of_domain
            + self.invalid_metric
    }

    fn record(&mut self, class: Option<TerminationClass>) {
        match class {
            Some(TerminationClass::Sky) => self.sky += 1,
            Some(TerminationClass::FarSky) => self.far_sky += 1,
            Some(TerminationClass::Captured) => self.captured += 1,
            Some(TerminationClass::Hull) => self.hull += 1,
            Some(TerminationClass::Ground) => self.ground += 1,
            Some(TerminationClass::Disk) => self.disk += 1,
            Some(TerminationClass::Trapped) => self.trapped += 1,
            Some(TerminationClass::MaxSteps) => self.max_steps += 1,
            Some(TerminationClass::StepUnderflow) => self.step_underflow += 1,
            Some(TerminationClass::NullDriftExceeded) => self.null_drift_exceeded += 1,
            Some(TerminationClass::OutOfDomain) => self.out_of_domain += 1,
            Some(TerminationClass::InvalidMetric) => self.invalid_metric += 1,
            _ => self.other += 1,
        }
    }
}

/// Null-constraint drift summary over sampled or all pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NullDriftStats {
    /// How many rays contributed to this summary (full frame for oracle,
    /// probe rays for GPU).
    pub sample_count: usize,
    pub max: f64,
    pub mean: f64,
    pub p95: f64,
}

/// Quantitative optical & integrator diagnostics for a rendered frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameDiagnostics {
    pub width: u32,
    pub height: u32,
    pub total_pixels: u64,
    pub classes: ClassCounts,
    pub failure_pixels: u64,
    pub failure_fraction: f64,
    pub hull_fraction: f64,
    /// Number of 4-connected components of `HULL` pixels (detects multiple
    /// gravitationally lensed images or split silhouettes).
    pub hull_image_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull_bbox: Option<PixelBBox>,
    /// Apparent angular extent `[width_deg, height_deg]` of `hull_bbox` in the
    /// camera's pinhole field of view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull_angular_extent_deg: Option<[f64; 2]>,
    /// Ratio `hull_pixels / flat_space_hull_pixels` when flat-space baseline
    /// comparison was requested (`< 0.1` indicates near-total cloaking,
    /// `> 1.0` indicates gravitational magnification).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull_visible_fraction_vs_flat: Option<f64>,
    pub trapped_fraction: f64,
    pub captured_fraction: f64,
    pub max_steps: u32,
    pub mean_steps: f64,
    pub max_rhs_evals: u32,
    pub mean_rhs_evals: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub null_drift: Option<NullDriftStats>,
}

/// Honesty-layer metadata for a scene: distinguishes GPU-only layers and
/// explicitly labelled non-GR visual layers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneHonesty {
    /// Layers painted by the GPU column only (absent from the oracle's
    /// numbered-grid validation render).
    pub gpu_only_layers: Vec<String>,
    /// Active labelled non-GR layers (always off by default).
    pub active_non_gr_layers: Vec<String>,
}

/// Summarises GPU-only and active non-GR layers on a validated [`Scene`].
pub fn scene_honesty(scene: &Scene) -> SceneHonesty {
    let mut gpu_only = Vec::new();
    let mut non_gr = Vec::new();

    if scene.environment().is_some() {
        gpu_only.push("environment (ground, hull, sky)".to_owned());
    } else if scene.sky.pattern == scene::SkyPattern::Stars {
        gpu_only.push("sky.stars".to_owned());
    } else if scene.sky.pattern == scene::SkyPattern::Captor {
        gpu_only.push("sky.captor (stars; shadows in false colours by hole)".to_owned());
    } else if matches!(scene.sky.pattern, scene::SkyPattern::Image(_)) {
        gpu_only.push("sky.image".to_owned());
    }
    if let Some(hull) = scene.hull()
        && hull.corona
    {
        non_gr.push("hull.corona (Lazar underside blue glow)".to_owned());
    }
    if let Some(bh) = scene.black_hole()
        && let Some(disk) = &bh.disk
    {
        gpu_only.push("black_hole.disk (shading: emission, colour grade)".to_owned());
        if disk.film_look {
            non_gr.push("black_hole.disk.film_look (no Doppler/gravitational shift)".to_owned());
        }
        if disk.telescope.is_some() {
            non_gr.push(
                "black_hole.disk.telescope (toy gas, Gaussian beam, false colour)".to_owned(),
            );
        }
    }
    if let Some(lattice) = scene.lattice() {
        gpu_only.push("lattice (dot-particle cube grid)".to_owned());
        if lattice.wave.is_some() {
            non_gr.push(
                "lattice.wave (magnified, light not bent, stand-in holes on a Newtonian orbit)"
                    .to_owned(),
            );
        }
    }
    // The beacon glows before every sky, the numbered grid too.
    if scene.wormhole().is_some_and(|w| w.beacon.is_some()) {
        gpu_only.push("wormhole.beacon".to_owned());
        non_gr.push(
            "wormhole.beacon (brightness follows g^1.1 instead of g^4, colour stops at 1700 K)"
                .to_owned(),
        );
    }
    if let Some(wormhole) = scene.wormhole()
        && scene.sky.pattern == scene::SkyPattern::Stars
    {
        gpu_only.push("wormhole (the painted skies of its two universes)".to_owned());
        match wormhole.destination {
            scene::WormholeDestination::GasGiant => {
                gpu_only.push("wormhole.destination (the gas giant and its moon)".to_owned());
            }
            scene::WormholeDestination::BlackHole => gpu_only.push(
                "wormhole.destination (the black hole's bending of light and its disk)".to_owned(),
            ),
            _ => {}
        }
    }
    if let Some(v) = scene.voyage() {
        gpu_only.push("voyage (starfield, spiral galaxy, Doppler)".to_owned());
        if v.ship {
            gpu_only.push("voyage.ship (lit by its own lamps, no starlight on it)".to_owned());
        }
        if v.track_lights.is_some() {
            gpu_only.push("voyage.track_lights".to_owned());
        }
        if v.bloom {
            non_gr.push("voyage.bloom".to_owned());
        }
        if v.auto_exposure {
            non_gr.push("voyage.auto_exposure".to_owned());
        }
        if v.vignette {
            non_gr.push("voyage.vignette".to_owned());
        }
    }

    SceneHonesty {
        gpu_only_layers: gpu_only,
        active_non_gr_layers: non_gr,
    }
}

/// Shared pixel-level accumulator used by both GPU and oracle diagnostics.
struct DiagnosticsAccumulator {
    width: u32,
    height: u32,
    vertical_fov_deg: f64,
    classes: ClassCounts,
    hull_mask: Vec<bool>,
    max_steps: u32,
    sum_steps: u64,
    max_rhs_evals: u32,
    sum_rhs: u64,
    drifts: Vec<f64>,
}

impl DiagnosticsAccumulator {
    fn new(width: u32, height: u32, vertical_fov_deg: f64, len: usize) -> Self {
        Self {
            width,
            height,
            vertical_fov_deg,
            classes: ClassCounts::default(),
            hull_mask: vec![false; len],
            max_steps: 0,
            sum_steps: 0,
            max_rhs_evals: 0,
            sum_rhs: 0,
            drifts: Vec::new(),
        }
    }

    fn push_pixel(&mut self, index: usize, class: Option<TerminationClass>, steps: u32, rhs: u32) {
        self.classes.record(class);
        if class == Some(TerminationClass::Hull) && index < self.hull_mask.len() {
            self.hull_mask[index] = true;
        }
        self.max_steps = self.max_steps.max(steps);
        self.sum_steps += u64::from(steps);
        self.max_rhs_evals = self.max_rhs_evals.max(rhs);
        self.sum_rhs += u64::from(rhs);
    }

    fn push_drift(&mut self, drift: f64) {
        if drift.is_finite() {
            self.drifts.push(drift.abs());
        }
    }

    fn finish(mut self) -> FrameDiagnostics {
        let total_pixels = u64::from(self.width) * u64::from(self.height);
        let denom = total_pixels.max(1) as f64;
        let failure_pixels = self.classes.failure_total();
        let (hull_bbox, hull_image_count) =
            analyze_hull_mask(self.width, self.height, &self.hull_mask);
        let hull_angular_extent_deg = hull_bbox.as_ref().map(|b| {
            let tan_half_v = (0.5 * self.vertical_fov_deg.to_radians()).tan();
            let aspect = f64::from(self.width) / f64::from(self.height.max(1));
            let tan_half_h = tan_half_v * aspect;
            let x0 = (b.norm_x_min * 2.0 - 1.0) * tan_half_h;
            let x1 = (b.norm_x_max * 2.0 - 1.0) * tan_half_h;
            let y0 = (b.norm_y_min * 2.0 - 1.0) * tan_half_v;
            let y1 = (b.norm_y_max * 2.0 - 1.0) * tan_half_v;
            let w_deg = (x1.atan() - x0.atan()).abs().to_degrees();
            let h_deg = (y1.atan() - y0.atan()).abs().to_degrees();
            [w_deg, h_deg]
        });

        let null_drift = summarize_drifts(&mut self.drifts);

        FrameDiagnostics {
            width: self.width,
            height: self.height,
            total_pixels,
            hull_fraction: self.classes.hull as f64 / denom,
            trapped_fraction: self.classes.trapped as f64 / denom,
            captured_fraction: self.classes.captured as f64 / denom,
            failure_pixels,
            failure_fraction: failure_pixels as f64 / denom,
            classes: self.classes,
            hull_image_count,
            hull_bbox,
            hull_angular_extent_deg,
            hull_visible_fraction_vs_flat: None,
            max_steps: self.max_steps,
            mean_steps: self.sum_steps as f64 / denom,
            max_rhs_evals: self.max_rhs_evals,
            mean_rhs_evals: self.sum_rhs as f64 / denom,
            null_drift,
        }
    }
}

fn summarize_drifts(drifts: &mut [f64]) -> Option<NullDriftStats> {
    if drifts.is_empty() {
        return None;
    }
    drifts.sort_by(f64::total_cmp);
    let max = *drifts.last().unwrap_or(&0.0);
    let mean = drifts.iter().sum::<f64>() / drifts.len() as f64;
    let p95_idx = ((drifts.len() - 1) as f64 * 0.95).round() as usize;
    let p95 = drifts[p95_idx];
    Some(NullDriftStats {
        sample_count: drifts.len(),
        max,
        mean,
        p95,
    })
}

/// Computes [`FrameDiagnostics`] from GPU `Frame::diagnostics` texels
/// `(class_code, steps, rhs, rev)` plus optional probe [`GpuRay`]s for
/// null-drift statistics.
pub fn from_gpu_diagnostics(
    width: u32,
    height: u32,
    vertical_fov_deg: f64,
    diagnostics: &[[u32; 4]],
    probes: &[GpuRay],
) -> FrameDiagnostics {
    let mut acc = DiagnosticsAccumulator::new(width, height, vertical_fov_deg, diagnostics.len());
    for (i, d) in diagnostics.iter().enumerate() {
        acc.push_pixel(i, TerminationClass::from_code(d[0]), d[1], d[2]);
    }
    for ray in probes {
        acc.push_drift(f64::from(ray.max_drift));
    }
    acc.finish()
}

/// Computes [`FrameDiagnostics`] from full-frame CPU oracle pixel records.
pub fn from_oracle_records(
    width: u32,
    height: u32,
    vertical_fov_deg: f64,
    records: &[PixelRecord],
) -> FrameDiagnostics {
    let mut acc = DiagnosticsAccumulator::new(width, height, vertical_fov_deg, records.len());
    for (i, r) in records.iter().enumerate() {
        acc.push_pixel(i, Some(r.class), r.steps, r.rhs_evaluations);
        acc.push_drift(r.max_null_drift);
    }
    acc.finish()
}

/// Computes the bounding box and 4-connected component count of a hull pixel mask.
fn analyze_hull_mask(width: u32, height: u32, mask: &[bool]) -> (Option<PixelBBox>, u32) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || mask.len() != w * h {
        return (None, 0);
    }
    let mut x_min = u32::MAX;
    let mut y_min = u32::MAX;
    let mut x_max = 0u32;
    let mut y_max = 0u32;
    let mut any = false;

    let mut visited = vec![false; mask.len()];
    let mut components = 0u32;
    let mut queue = VecDeque::new();

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !mask[idx] {
                continue;
            }
            any = true;
            x_min = x_min.min(x as u32);
            y_min = y_min.min(y as u32);
            x_max = x_max.max(x as u32);
            y_max = y_max.max(y as u32);

            if visited[idx] {
                continue;
            }
            components += 1;
            visited[idx] = true;
            queue.push_back((x, y));
            while let Some((cx, cy)) = queue.pop_front() {
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < w && ny < h {
                        let nidx = ny * w + nx;
                        if mask[nidx] && !visited[nidx] {
                            visited[nidx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }
        }
    }

    if !any {
        return (None, 0);
    }
    let bbox = PixelBBox {
        x_min,
        y_min,
        x_max,
        y_max,
        width_px: x_max - x_min + 1,
        height_px: y_max - y_min + 1,
        norm_x_min: f64::from(x_min) / f64::from(width),
        norm_y_min: f64::from(y_min) / f64::from(height),
        norm_x_max: f64::from(x_max + 1) / f64::from(width),
        norm_y_max: f64::from(y_max + 1) / f64::from(height),
    };
    (Some(bbox), components)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hull_diagnostics_counts_disjoint_lensed_images_and_null_drift() {
        let (w, h) = (8, 6);
        let mut diag = vec![[TerminationClass::Sky.code(), 10, 40, 0]; (w * h) as usize];
        diag[w as usize + 1][0] = TerminationClass::Hull.code();
        diag[w as usize + 2][0] = TerminationClass::Hull.code();
        diag[4 * w as usize + 5][0] = TerminationClass::Hull.code();
        diag[4 * w as usize + 6][0] = TerminationClass::Hull.code();
        diag[0][0] = TerminationClass::Trapped.code();

        let probes = vec![
            GpuRay {
                max_drift: 1e-6,
                ..Default::default()
            },
            GpuRay {
                max_drift: 3e-6,
                ..Default::default()
            },
        ];

        let summary = from_gpu_diagnostics(w, h, 50.0, &diag, &probes);
        assert_eq!(summary.classes.hull, 4);
        assert_eq!(summary.classes.trapped, 1);
        assert_eq!(summary.failure_pixels, 0);
        assert_eq!(summary.hull_image_count, 2);
        let bbox = summary.hull_bbox.expect("bbox");
        assert_eq!(
            (bbox.x_min, bbox.y_min, bbox.x_max, bbox.y_max),
            (1, 1, 6, 4)
        );
        let extent = summary.hull_angular_extent_deg.expect("angular extent");
        assert!(extent[0] > 0.0 && extent[1] > 0.0);
        let drift = summary.null_drift.expect("null_drift");
        assert_eq!(drift.sample_count, 2);
        assert!((drift.max - 3e-6).abs() < 1e-10);
    }

    // Value: protects=a lattice scene reports the lattice as a GPU-only layer, so agents and MCP clients learn the oracle never checked its pixels; fails_when=scene_honesty loses its lattice case; why_new=the lattice entity is new on this branch and scene_honesty only knew environment, stars, disk and voyage; seam=none; no_claim=the wording agents see in the CLI and MCP replies
    #[test]
    fn a_lattice_is_reported_as_a_gpu_only_layer() {
        let scene = scene::parse(
            r#"{"schema_version": 1, "name": "lattice",
                "entities": [{"kind": "lattice", "id": "grid"}],
                "camera": {"model": "pinhole", "time": 0.0, "position": [0.0, -40.0, 8.0],
                           "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                           "vertical_fov_deg": 50.0, "width": 8, "height": 8},
                "sky": {"r_sky": 1000.0, "pattern": "numbered_grid"}}"#,
        )
        .expect("lattice scene");
        let honesty = scene_honesty(&scene);
        assert_eq!(
            honesty.gpu_only_layers,
            ["lattice (dot-particle cube grid)"]
        );
        assert!(honesty.active_non_gr_layers.is_empty());

        let wave = scene::parse(include_str!(
            "../../../site/public/demo/gravitational-wave.json"
        ))
        .expect("the wave demo");
        let layers = scene_honesty(&wave).active_non_gr_layers;
        assert_eq!(layers.len(), 1);
        assert!(layers[0].starts_with("lattice.wave"), "{layers:?}");
    }

    // Value: protects=the ship and the lights along its track are reported as GPU-only layers, and only where a scene has them; fails_when=scene_honesty loses either case; why_new=both fields are new; seam=none; no_claim=the wording agents see
    #[test]
    fn a_passing_ship_and_its_track_lights_are_gpu_only_layers() {
        let layers = |ship: bool, lights: bool| {
            let mut voyage = serde_json::json!({
                "kind": "voyage", "id": "flight", "velocity": [2.0, 0.0, 0.0], "outside": true
            });
            if ship {
                voyage["ship"] = true.into();
            }
            if lights {
                voyage["track_lights"] = serde_json::json!({"radius": 28.0, "spacing": 20.0});
            }
            let scene = serde_json::json!({
                "schema_version": 1, "name": "passing",
                "entities": [{"kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0],
                              "radius": 10.0, "wall": 1.8, "speed": 2.0, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0}, voyage],
                "camera": {"model": "pinhole", "time": 37.0, "position": [-74.0, -40.0, 0.0],
                           "look_at": [-74.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                           "vertical_fov_deg": 60.0, "width": 8, "height": 8},
                "sky": {"r_sky": 10000.0, "pattern": "stars"}
            });
            scene_honesty(&scene::parse(&scene.to_string()).expect("passing scene")).gpu_only_layers
        };
        let named = |layers: &[String]| {
            ["voyage.ship", "voyage.track_lights"].map(|n| layers.iter().any(|l| l.starts_with(n)))
        };
        assert_eq!(named(&layers(false, false)), [false, false]);
        assert_eq!(named(&layers(true, false)), [true, false]);
        assert_eq!(named(&layers(false, true)), [false, true]);
    }

    /// Only the GPU column has the black hole beyond a wormhole, whose disk
    /// is the physical one: no non-GR layer.
    #[test]
    fn a_wormholes_black_hole_is_reported_as_a_gpu_only_layer() {
        let honesty = |destination: &str, pattern: &str| {
            let scene = serde_json::json!({
                "schema_version": 1, "name": "wormhole",
                "entities": [{"kind": "wormhole", "shape": "ellis", "throat_radius": 1.0,
                              "destination": destination}],
                "camera": {"model": "pinhole", "time": 0.0, "position": [5.0, 0.0, 0.0],
                           "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                           "vertical_fov_deg": 60.0, "width": 8, "height": 8},
                "sky": {"r_sky": 1000.0, "pattern": pattern}
            });
            scene_honesty(&scene::parse(&scene.to_string()).expect("wormhole scene"))
        };
        let skies = "wormhole (the painted skies of its two universes)";
        assert_eq!(
            honesty("nebula", "stars").gpu_only_layers,
            ["sky.stars", skies]
        );
        let hole = honesty("black_hole", "stars");
        assert_eq!(
            hole.gpu_only_layers,
            [
                "sky.stars",
                skies,
                "wormhole.destination (the black hole's bending of light and its disk)"
            ]
        );
        assert!(hole.active_non_gr_layers.is_empty());
        // The numbered grids show the wormhole alone.
        assert!(
            honesty("black_hole", "numbered_grid")
                .gpu_only_layers
                .is_empty()
        );
    }

    #[test]
    fn a_telescope_disk_is_reported_as_gpu_only_and_non_gr() {
        let scene = scene::parse(include_str!("../../../site/public/demo/telescope-m87.json"))
            .expect("telescope scene");
        let honesty = scene_honesty(&scene);
        assert!(
            honesty
                .gpu_only_layers
                .iter()
                .any(|l| l.starts_with("black_hole.disk")),
            "{:?}",
            honesty.gpu_only_layers
        );
        assert!(
            honesty
                .active_non_gr_layers
                .iter()
                .any(|l| l.starts_with("black_hole.disk.telescope")),
            "{:?}",
            honesty.active_non_gr_layers
        );
    }
}
