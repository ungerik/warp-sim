//! Pure-Rust (native + WASM) backend for the browser Web Worker oracle,
//! Diff heatmap, GR overlays, curvature/Mode A cost diagnostics, coarse
//! bounds tree cells, null geodesic bundles, and timelike test particles.
//!
//! Compiled both natively (for fast unit tests without a browser) and to
//! `wasm32-unknown-unknown` (loaded by both the main thread and Web Workers).

use diff::acceptance::{angle_between, quantile};
use geodesic::{Limits, TerminationClass, Tolerances};
use layers::{
    BoundsSliceOverlay, GrOverlayField, ModeAReport, NullBundleSpec, NullGeodesicTrace,
    OverlaySliceGrid, ParticleSetTrace, PhysicalScale, SliceGrid, SliceOverlay, SlicePlane,
    compute_bounds_slice, compute_slice_overlay, evaluate_mode_a, trace_null_bundle,
    trace_particle_set,
};
use metric::{Analytic, AnalyticProvider, TracingDirection};
use oracle::{Job, Tile, render_tile, render_tile_with};
use scene::{ParticleMedium, Scene, TestParticleSet, parse_with_revision};
use serde::{Deserialize, Serialize};

/// Per-tile summary diagnostics emitted alongside RGBA pixels from the WASM
/// oracle worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OracleTileDiagnostics {
    pub revision_id: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub sky_count: u32,
    pub captured_count: u32,
    pub trapped_count: u32,
    #[serde(default)]
    pub disk_count: u32,
    pub failure_count: u32,
    pub max_null_drift: f64,
    pub max_steps: u32,
    pub mean_steps: f64,
}

/// Complete output of rendering one oracle tile.
#[derive(Clone, Debug)]
pub struct OracleTilePayload {
    pub diagnostics: OracleTileDiagnostics,
    pub rgba: Vec<u8>,
    pub classes: Vec<u8>,
    pub frequency_ratios: Vec<f32>,
}

/// Per-tile comparison summary between the f64 oracle and a lower-tolerance
/// column (or GPU column) for the Diff view tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiffTileDiagnostics {
    pub revision_id: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub compare_rtol: f64,
    pub max_displacement_px: f64,
    pub p95_displacement_px: f64,
    pub class_flips: u32,
    pub masked_critical_pixels: u32,
    pub failure_pixels: u32,
}

/// Complete output of one Diff tile (heatmap RGBA + metrics).
#[derive(Clone, Debug)]
pub struct DiffTilePayload {
    pub diagnostics: DiffTileDiagnostics,
    pub heatmap_rgba: Vec<u8>,
}

/// Combined null geodesic bundle and timelike test-particle trace payload for
/// the Geodesics and Clocks editor tabs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeodesicsPayload {
    pub revision_id: String,
    pub metric_kind: String,
    pub half_extent: f64,
    pub null_rays: Vec<NullGeodesicTrace>,
    pub particle_sets: Vec<ParticleSetTrace>,
}

/// The oracle's job for a scene, with the scene's observer and disk.
fn oracle_job(
    inputs: &diff::columns::JobInputs,
    revision: scene::RevisionId,
) -> Result<Job, String> {
    diff::columns::oracle_job(inputs, revision).map_err(|issues| {
        let texts: Vec<_> = issues.iter().map(ToString::to_string).collect();
        texts.join("; ")
    })
}

/// Renders a single tile of `scene_json` with the f64 CPU/WASM oracle.
pub fn render_oracle_tile_core(
    scene_json: &str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<OracleTilePayload, String> {
    let (scene, revision) = parse_with_revision(scene_json).map_err(|e| e.to_string())?;
    let inputs = diff::columns::inputs(&scene);
    let job = oracle_job(&inputs, revision)?;

    let tile = clamp_tile(&scene, x, y, width, height)?;

    // Each pixel's record is folded in as it is traced, not kept.
    let n = tile.pixel_count();
    let mut classes = Vec::with_capacity(n);
    let mut frequency_ratios = Vec::with_capacity(n);

    let mut sky_count = 0u32;
    let mut captured_count = 0u32;
    let mut trapped_count = 0u32;
    let mut disk_count = 0u32;
    let mut failure_count = 0u32;
    let mut max_null_drift = 0.0_f64;
    let mut max_steps = 0u32;
    let mut total_steps = 0u64;

    let rgba = render_tile_with(&job, tile, |_, _, rec| {
        classes.push(rec.class as u8);
        frequency_ratios.push(rec.frequency_ratio as f32);
        max_null_drift = max_null_drift.max(rec.max_null_drift);
        max_steps = max_steps.max(rec.steps);
        total_steps += u64::from(rec.steps);
        match rec.class {
            c if c.is_sky() => sky_count += 1,
            TerminationClass::Captured => captured_count += 1,
            TerminationClass::Trapped => trapped_count += 1,
            TerminationClass::Disk => disk_count += 1,
            c if is_failure(c) => failure_count += 1,
            _ => {}
        }
    });

    Ok(OracleTilePayload {
        diagnostics: OracleTileDiagnostics {
            revision_id: revision.to_string(),
            x: tile.x,
            y: tile.y,
            width: tile.width,
            height: tile.height,
            sky_count,
            captured_count,
            trapped_count,
            disk_count,
            failure_count,
            max_null_drift,
            max_steps,
            mean_steps: if n > 0 {
                total_steps as f64 / n as f64
            } else {
                0.0
            },
        },
        rgba: rgba.into_iter().flatten().collect(),
        classes,
        frequency_ratios,
    })
}

/// Renders a Diff heatmap tile comparing the f64 oracle against an
/// f32-tolerance reference column (`compare_rtol`, clamped to `[1e-8, 1e-3]`),
/// so the Diff view works both with and without WebGPU.
pub fn render_diff_tile_core(
    scene_json: &str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    compare_rtol: f64,
) -> Result<DiffTilePayload, String> {
    let (scene, revision) = parse_with_revision(scene_json).map_err(|e| e.to_string())?;
    let mut inputs = diff::columns::inputs(&scene);
    let tile = clamp_tile(&scene, x, y, width, height)?;
    if !compare_rtol.is_finite() {
        return Err("compare_rtol must be finite".to_owned());
    }

    let ref_job = oracle_job(&inputs, revision)?;

    let coarse_rtol = compare_rtol.clamp(1e-8, 1e-3);
    let coarse = &mut inputs.settings;
    coarse.rtol = coarse_rtol;
    coarse.atol = coarse_rtol;
    coarse.null_tolerance = (coarse_rtol * 1e3).max(coarse.null_tolerance);
    let cmp_job = oracle_job(&inputs, revision)?;

    let ref_tile = render_tile(&ref_job, tile);
    let cmp_tile = render_tile(&cmp_job, tile);

    let pixel_rad = (scene.camera.vertical_fov_deg.to_radians()) / f64::from(scene.camera.height);
    // The photon orbit's region, as the acceptance test masks it (0 in flat
    // space: no pixel is masked).
    let critical_r = diff::columns::geometry(&inputs).critical_radius();

    let n = ref_tile.pixels.len();
    let mut heatmap = Vec::with_capacity(n * 4);
    let mut disps = Vec::with_capacity(n);
    let mut max_disp = 0.0_f64;
    let mut class_flips = 0u32;
    let mut masked = 0u32;
    let mut failures = 0u32;

    for (a, b) in ref_tile.pixels.iter().zip(&cmp_tile.pixels) {
        if is_failure(a.class) || is_failure(b.class) {
            failures += 1;
            heatmap.extend_from_slice(&[255, 0, 128, 255]);
            continue;
        }
        let is_masked = a.min_radius < critical_r;
        if is_masked {
            masked += 1;
        }
        let other_hole = a.class == TerminationClass::Captured
            && inputs.metric.captor(&a.final_position) != inputs.metric.captor(&b.final_position);
        let disk_fate_flip =
            a.class == TerminationClass::Disk && a.has_sky_exit() != b.has_sky_exit();
        if a.class != b.class || other_hole || disk_fate_flip {
            class_flips += 1;
            heatmap.extend_from_slice(&[232, 62, 232, 255]);
            continue;
        }
        if !a.has_sky_exit() {
            // Matching non-sky (captured/trapped/captured-disk) interior: dark slate.
            heatmap.extend_from_slice(&[18, 24, 38, 255]);
            continue;
        }
        let ang = angle_between(&a.exit_direction, &b.exit_direction);
        let px = ang / pixel_rad.max(1e-12);
        if !is_masked {
            max_disp = max_disp.max(px);
            disps.push(px);
        }
        let rgba = displacement_color(px, is_masked);
        heatmap.extend_from_slice(&rgba);
    }

    disps.sort_by(|u, v| u.total_cmp(v));
    let p95 = quantile(&disps, 0.95);

    Ok(DiffTilePayload {
        diagnostics: DiffTileDiagnostics {
            revision_id: revision.to_string(),
            x: tile.x,
            y: tile.y,
            width: tile.width,
            height: tile.height,
            compare_rtol: coarse_rtol,
            max_displacement_px: max_disp,
            p95_displacement_px: p95,
            class_flips,
            masked_critical_pixels: masked,
            failure_pixels: failures,
        },
        heatmap_rgba: heatmap,
    })
}

/// Evaluates a pure-GR 2D slice overlay on the scene's analytic metric.
pub fn curvature_slice_core(
    scene_json: &str,
    field: &str,
    plane: &str,
    offset: f64,
    half_extent: f64,
    size: u32,
) -> Result<SliceOverlay, String> {
    if !offset.is_finite() || !half_extent.is_finite() {
        return Err("offset and half_extent must be finite".to_owned());
    }
    let (scene, _) = parse_with_revision(scene_json).map_err(|e| e.to_string())?;
    let provider = backward_provider_for_scene(&scene);
    let field = parse_overlay_field(field)?;
    let plane = parse_slice_plane(plane)?;
    let dim = size.clamp(8, 128);
    let grid = OverlaySliceGrid {
        plane,
        offset: offset.clamp(-1e4, 1e4),
        time: scene.camera.time,
        half_extent: half_extent.clamp(0.5, 1e4),
        width: dim,
        height: dim,
    };
    Ok(compute_slice_overlay(&provider, grid, field))
}

/// Evaluates Mode A ("unknown classical source") quantum-plausibility and
/// stress-energy cost diagnostics for the scene's analytic metric.
pub fn cost_diagnostics_core(
    scene_json: &str,
    half_extent: f64,
    grid_n: usize,
) -> Result<ModeAReport, String> {
    if !half_extent.is_finite() {
        return Err("half_extent must be finite".to_owned());
    }
    let (scene, _) = parse_with_revision(scene_json).map_err(|e| e.to_string())?;
    let provider = backward_provider_for_scene(&scene);
    let n = grid_n.clamp(5, 19);
    let half = half_extent.clamp(1.0, 1e4);
    let grid = SliceGrid::cube(scene.camera.time, half, n);
    let scale = if let Some(bh) = scene.black_hole() {
        PhysicalScale::from_solar_masses(bh.mass)
    } else if scene.charged_black_holes().next().is_some() {
        // The holes' masses are in one unit of mass: take it as the Sun's.
        PhysicalScale::from_solar_masses(1.0)
    } else {
        PhysicalScale::METRES
    };
    Ok(evaluate_mode_a(&provider, grid, scale, 10e-9))
}

/// Evaluates a 2D slice through the coarse [`metric::bounds::BoundsGrid`] for
/// the Tree cells view tab.
pub fn bounds_slice_core(
    scene_json: &str,
    plane: &str,
    offset: f64,
    half_extent: f64,
    n_per_axis: usize,
) -> Result<BoundsSliceOverlay, String> {
    if !offset.is_finite() || !half_extent.is_finite() {
        return Err("offset and half_extent must be finite".to_owned());
    }
    let (scene, _) = parse_with_revision(scene_json).map_err(|e| e.to_string())?;
    let provider = backward_provider_for_scene(&scene);
    let plane = parse_slice_plane(plane)?;
    let half = half_extent.clamp(1.0, 1e4);
    Ok(compute_bounds_slice(
        &provider,
        scene.camera.time,
        half,
        n_per_axis.clamp(4, 24),
        plane,
        offset.clamp(-1e4, 1e4),
    ))
}

/// Traces an equatorial null geodesic bundle (with adaptive RK45 step points)
/// AND all timelike test-particle sets in the scene (or a default diagnostic
/// rake when none is declared).
pub fn geodesics_and_particles_core(
    scene_json: &str,
    max_impact: f64,
    ray_count: usize,
    z_plane: f64,
) -> Result<GeodesicsPayload, String> {
    if !max_impact.is_finite() || !z_plane.is_finite() {
        return Err("max_impact and z_plane must be finite".to_owned());
    }
    let (scene, revision) = parse_with_revision(scene_json).map_err(|e| e.to_string())?;
    let analytic = scene.analytic();
    let backward = analytic.provider(TracingDirection::BackwardNull);
    let forward = analytic.provider(TracingDirection::ForwardTimelike);

    let length_unit = scene
        .black_hole()
        .map(|bh| bh.mass)
        .or_else(|| scene.wormhole().map(|w| w.metric().length_unit()))
        .or_else(|| {
            scene
                .charged_black_holes()
                .map(|hole| hole.mass)
                .reduce(f64::min)
        })
        .or_else(|| {
            scene
                .flat_slice_lobes()
                .iter()
                .map(|b| b.radius)
                .reduce(f64::min)
        })
        .unwrap_or(1.0);
    let half = max_impact.clamp(2.0, 1e4);
    let z_clamped = z_plane.clamp(-1e4, 1e4);
    let r_sky = scene.sky.r_sky.min(half * 4.0).max(half * 2.0);
    let null_rays = trace_null_bundle(
        &backward,
        NullBundleSpec {
            t0: scene.camera.time,
            start_y: -half * 1.5,
            z_plane: z_clamped,
            max_impact: half,
            count: ray_count.clamp(3, 33),
            r_sky,
            length_unit,
            max_samples_per_ray: 96,
        },
    );

    let limits = Limits {
        tolerances: Tolerances {
            rtol: 1e-10,
            atol: 1e-10,
        },
        r_sky,
        capture_delta: scene.oracle.capture_delta,
        max_steps: 4000,
        null_tolerance: 1e-5,
        t_end: None,
        length_unit,
        disk: None,
    };

    let explicit_sets: Vec<TestParticleSet> = scene.test_particle_sets().cloned().collect();
    let sets_to_trace = if explicit_sets.is_empty() {
        vec![TestParticleSet {
            id: Some("default-rake".to_owned()),
            medium: ParticleMedium::Dust,
            origin: [0.0, -half * 1.2, z_plane],
            span: [half * 0.85, 0.0, 0.0],
            velocity: [0.0, 0.35, 0.0],
            count: 9,
            duration: half * 7.5,
        }]
    } else {
        explicit_sets
    };

    let particle_sets = sets_to_trace
        .iter()
        .map(|set| trace_particle_set(&forward, set, scene.camera.time, &limits, 64))
        .collect();

    let metric_kind = match analytic {
        Analytic::Schwarzschild { .. } => "schwarzschild".to_owned(),
        Analytic::Kerr { mass, spin } => format!("kerr (a/M = {:.3})", spin / mass),
        Analytic::FlatSlice(_) => "flat_slice".to_owned(),
        Analytic::ChargedHoles(holes) => {
            format!("majumdar_papapetrou ({} holes)", holes.holes().len())
        }
        Analytic::Wormhole(w) => w.kind_name().to_owned(),
        Analytic::Minkowski => "minkowski".to_owned(),
    };

    Ok(GeodesicsPayload {
        revision_id: revision.to_string(),
        metric_kind,
        half_extent: half,
        null_rays,
        particle_sets,
    })
}

/// The part of the `width` × `height` tile at (`x`, `y`) inside the scene's
/// image, at most 512 × 512 pixels.
fn clamp_tile(scene: &Scene, x: u32, y: u32, width: u32, height: u32) -> Result<Tile, String> {
    let tile = Tile {
        x,
        y,
        width: width.min(scene.camera.width.saturating_sub(x)),
        height: height.min(scene.camera.height.saturating_sub(y)),
    };
    if tile.width == 0 || tile.height == 0 {
        return Err("tile rectangle is empty or out of image bounds".to_owned());
    }
    const MAX_TILE_PIXELS: u64 = 512 * 512;
    if u64::from(tile.width) * u64::from(tile.height) > MAX_TILE_PIXELS {
        return Err(format!(
            "tile area {}×{} exceeds worker limit of {MAX_TILE_PIXELS} pixels",
            tile.width, tile.height
        ));
    }
    Ok(tile)
}

/// A ray the oracle gave up on. `Active` and `Cancelled` are render-only
/// states, not failures: a ray stopped at a job's `t_end` ends `Active` and is
/// compared like any other.
fn is_failure(class: TerminationClass) -> bool {
    matches!(
        class,
        TerminationClass::MaxSteps
            | TerminationClass::StepUnderflow
            | TerminationClass::NullDriftExceeded
            | TerminationClass::OutOfDomain
            | TerminationClass::InvalidMetric
    )
}

fn backward_provider_for_scene(scene: &Scene) -> AnalyticProvider {
    scene.analytic().provider(TracingDirection::BackwardNull)
}

fn parse_overlay_field(name: &str) -> Result<GrOverlayField, String> {
    match name {
        "kretschmann" => Ok(GrOverlayField::Kretschmann),
        "ricci_scalar" => Ok(GrOverlayField::RicciScalar),
        "weyl_scalar" => Ok(GrOverlayField::WeylScalar),
        "eulerian_energy_density" => Ok(GrOverlayField::EulerianEnergyDensity),
        "wec_min_margin" => Ok(GrOverlayField::WecMinMargin),
        "tidal_max_eigenvalue" => Ok(GrOverlayField::TidalMaxEigenvalue),
        "clock_rate" => Ok(GrOverlayField::ClockRate),
        "horizon_temperature" => Ok(GrOverlayField::HorizonTemperature),
        "lapse" => Ok(GrOverlayField::Lapse),
        "shift_speed" => Ok(GrOverlayField::ShiftSpeed),
        other => Err(format!("unknown GR overlay field `{other}`")),
    }
}

fn parse_slice_plane(name: &str) -> Result<SlicePlane, String> {
    match name {
        "xy" => Ok(SlicePlane::Xy),
        "xz" => Ok(SlicePlane::Xz),
        "yz" => Ok(SlicePlane::Yz),
        other => Err(format!(
            "unknown slice plane `{other}` (expected xy, xz, yz)"
        )),
    }
}

fn displacement_color(px: f64, masked: bool) -> [u8; 4] {
    if masked {
        // Soft slate-blue tint for pixels inside the photon-sphere critical mask.
        return [48, 66, 98, 255];
    }
    // 0 px -> deep navy, 0.25 px -> teal, 0.5 px (acceptance line) -> gold, >=2 px -> crimson.
    let t = (px / 0.5).clamp(0.0, 4.0);
    if t <= 1.0 {
        let r = (12.0 + t * 40.0) as u8;
        let g = (26.0 + t * 184.0) as u8;
        let b = (68.0 + t * 120.0) as u8;
        [r, g, b, 255]
    } else {
        let s = ((t - 1.0) / 3.0).clamp(0.0, 1.0);
        let r = (220.0 + s * 35.0) as u8;
        let g = (195.0 - s * 165.0) as u8;
        let b = (40.0 - s * 20.0) as u8;
        [r, g, b, 255]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KERR_SCENE: &str = r#"{
        "schema_version": 1,
        "name": "kerr-worker-test",
        "entities": [
            { "kind": "black_hole", "id": "bh", "mass": 1.0, "spin": 0.9, "position": [0.0, 0.0, 0.0] }
        ],
        "camera": {
            "model": "pinhole", "time": 0.0,
            "position": [0.0, -20.0, 0.0], "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
            "vertical_fov_deg": 45.0, "width": 32, "height": 18
        }
    }"#;

    const LOBE_SCENE: &str = r#"{
        "schema_version": 1,
        "name": "lobe-worker-test",
        "entities": [
            {
                "kind": "shift_lobe", "id": "s1",
                "centre": [0.0, 0.0, 0.0], "radius": 6.0, "wall": 2.0,
                "strength": 0.5, "aim": [0.0, 0.0, 1.0]
            },
            {
                "kind": "lapse_lobe", "id": "l1",
                "centre": [0.0, 0.0, 0.0], "radius": 6.0, "wall": 2.0,
                "clock_rate": 0.7
            }
        ],
        "camera": {
            "model": "pinhole", "time": 0.0,
            "position": [0.0, -24.0, 0.0], "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
            "vertical_fov_deg": 50.0, "width": 24, "height": 16
        }
    }"#;

    #[test]
    fn oracle_and_diff_tiles_render_kerr_and_lobe_scenes() {
        let tile = render_oracle_tile_core(KERR_SCENE, 0, 0, 16, 18).unwrap();
        assert_eq!(tile.rgba.len(), 16 * 18 * 4);
        assert_eq!(tile.diagnostics.failure_count, 0);
        assert!(tile.diagnostics.captured_count > 0);
        assert!(tile.diagnostics.sky_count > 0);

        let diff = render_diff_tile_core(KERR_SCENE, 0, 0, 16, 18, 1e-6).unwrap();
        assert_eq!(diff.heatmap_rgba.len(), 16 * 18 * 4);
        assert_eq!(diff.diagnostics.failure_pixels, 0);
        assert!(diff.diagnostics.max_displacement_px < 0.5);

        // Beside a bubble at 0.5 c, looking away from it: an observer at rest
        // outside sees that sky unshifted, one at rest with the bubble at
        // √(1 − v²). At 2 c the latter does not exist.
        for speed in [0.5, 2.0] {
            let outside = serde_json::json!({
                "schema_version": 1, "name": "outside",
                "entities": [
                    {"kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0], "radius": 10.0, "wall": 1.8,
                     "speed": speed, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0},
                    {"kind": "voyage", "id": "flight", "velocity": [speed, 0.0, 0.0], "outside": true}
                ],
                "camera": {"model": "pinhole", "time": 0.0, "position": [0.0, -40.0, 0.0],
                           "look_at": [0.0, -41.0, 0.0], "up": [0.0, 0.0, 1.0],
                           "vertical_fov_deg": 10.0, "width": 1, "height": 1},
                "sky": {"r_sky": 10000.0, "pattern": "numbered_grid"}
            })
            .to_string();
            let seen = render_oracle_tile_core(&outside, 0, 0, 1, 1).unwrap();
            assert!((seen.frequency_ratios[0] - 1.0).abs() < 1e-6, "{speed}");
            let diff = render_diff_tile_core(&outside, 0, 0, 1, 1, 1e-6).unwrap();
            assert_eq!(diff.diagnostics.failure_pixels, 0, "{speed}");
        }

        let lobe_tile = render_oracle_tile_core(LOBE_SCENE, 0, 0, 24, 16).unwrap();
        assert_eq!(lobe_tile.diagnostics.failure_count, 0);
        assert_eq!(lobe_tile.diagnostics.sky_count, 24 * 16);
    }

    #[test]
    fn overlays_mode_a_bounds_and_geodesics_work_on_kerr_and_lobes() {
        let slice =
            curvature_slice_core(LOBE_SCENE, "wec_min_margin", "xy", 0.0, 12.0, 17).unwrap();
        assert!(slice.negative_fraction > 0.05);

        let report = cost_diagnostics_core(LOBE_SCENE, 14.0, 9).unwrap();
        assert!(report.exotic_budget.wec_violating_cells > 0);

        let bounds = bounds_slice_core(LOBE_SCENE, "xy", 0.0, 28.0, 8).unwrap();
        assert!(bounds.empty_fraction_3d > 0.1);

        let geo = geodesics_and_particles_core(KERR_SCENE, 10.0, 9, 0.0).unwrap();
        assert_eq!(geo.null_rays.len(), 9);
        assert_eq!(geo.particle_sets.len(), 1);
        assert_eq!(geo.particle_sets[0].particles.len(), 9);
    }

    #[test]
    fn worker_api_rejects_non_finite_parameters_and_masks_full_kerr_photon_orbit() {
        assert!(curvature_slice_core(KERR_SCENE, "kretschmann", "xy", f64::NAN, 10.0, 16).is_err());
        assert!(
            curvature_slice_core(KERR_SCENE, "kretschmann", "xy", 0.0, f64::INFINITY, 16).is_err()
        );
        assert!(cost_diagnostics_core(KERR_SCENE, f64::NAN, 7).is_err());
        assert!(bounds_slice_core(KERR_SCENE, "xy", 0.0, f64::NAN, 8).is_err());
        assert!(geodesics_and_particles_core(KERR_SCENE, f64::NAN, 7, 0.0).is_err());
        assert!(render_diff_tile_core(KERR_SCENE, 0, 0, 8, 8, f64::NAN).is_err());

        // Full-width Kerr Diff tile covers both prograde and retrograde photon
        // orbits; masking uses kerr_outer_photon_orbit_radius (~3.91M for a=0.9M).
        let full_diff = render_diff_tile_core(KERR_SCENE, 0, 0, 32, 18, 1e-6).unwrap();
        assert_eq!(full_diff.diagnostics.failure_pixels, 0);
        assert!(full_diff.diagnostics.max_displacement_px < 0.5);
    }

    #[test]
    fn oracle_and_diff_tiles_count_disk_pixels_and_compare_escaping_disk_rays() {
        let disk_scene = r#"{
            "schema_version": 1,
            "name": "kerr-disk-test",
            "entities": [
                {
                    "kind": "black_hole", "id": "bh",
                    "mass": 1.0, "spin": 0.6, "position": [0.0, 0.0, 0.0],
                    "disk": { "outer_radius": 20.0, "temperature": 4500.0, "film_look": false }
                }
            ],
            "camera": {
                "model": "pinhole", "time": 0.0,
                "position": [0.0, -40.0, 5.0], "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                "vertical_fov_deg": 40.0, "width": 24, "height": 16
            }
        }"#;
        let tile = render_oracle_tile_core(disk_scene, 0, 0, 24, 16).unwrap();
        assert_eq!(tile.diagnostics.failure_count, 0);
        assert!(tile.diagnostics.disk_count > 0, "expected DISK pixels");
        assert_eq!(
            tile.diagnostics.sky_count
                + tile.diagnostics.captured_count
                + tile.diagnostics.trapped_count
                + tile.diagnostics.disk_count
                + tile.diagnostics.failure_count,
            24 * 16
        );

        let diff = render_diff_tile_core(disk_scene, 0, 0, 24, 16, 1e-5).unwrap();
        assert_eq!(diff.diagnostics.failure_pixels, 0);
        assert!(diff.diagnostics.max_displacement_px > 0.0);
        assert!(diff.diagnostics.max_displacement_px < 0.5);
    }
}
