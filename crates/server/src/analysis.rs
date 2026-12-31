//! Pure-GR physics diagnostics, 2D scalar slices, coarse bounds, and geodesic
//! tracing over `crates/layers` (CPU-only, no GPU required).

use geodesic::{Limits, Tolerances};
use layers::{
    BoundsSliceOverlay, GrOverlayField, ModeAReport, NullBundleSpec, NullGeodesicTrace,
    OverlaySliceGrid, ParticleSetTrace, PhysicalScale, SliceGrid, SliceOverlay, SlicePlane,
    compute_bounds_slice, compute_slice_overlay, evaluate_mode_a, forward_metric_for_scene,
    trace_null_bundle, trace_particle_set,
};
use metric::{AnalyticProvider, TracingDirection};
use scene::{ParticleMedium, Scene, TestParticleSet};
use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::image_io::{encode_png, render_geodesics_rgba, render_slice_rgba};

/// Canonical snake_case names of every pure-GR 2D slice overlay field (single
/// source of truth for CLI parsing, schema JSON, and MCP tool definitions).
pub const OVERLAY_FIELD_NAMES: &[&str] = &[
    "kretschmann",
    "ricci_scalar",
    "weyl_scalar",
    "eulerian_energy_density",
    "wec_min_margin",
    "tidal_max_eigenvalue",
    "clock_rate",
    "horizon_temperature",
    "lapse",
    "shift_speed",
];

/// Parses a snake_case [`GrOverlayField`] name.
pub fn parse_overlay_field(name: &str) -> Result<GrOverlayField, EngineError> {
    match name.trim().to_ascii_lowercase().as_str() {
        "kretschmann" => Ok(GrOverlayField::Kretschmann),
        "ricci" | "ricci_scalar" => Ok(GrOverlayField::RicciScalar),
        "weyl" | "weyl_scalar" => Ok(GrOverlayField::WeylScalar),
        "energy_density" | "eulerian_energy_density" => Ok(GrOverlayField::EulerianEnergyDensity),
        "wec" | "wec_min_margin" => Ok(GrOverlayField::WecMinMargin),
        "tidal" | "tidal_max_eigenvalue" => Ok(GrOverlayField::TidalMaxEigenvalue),
        "clock_rate" => Ok(GrOverlayField::ClockRate),
        "horizon_temperature" => Ok(GrOverlayField::HorizonTemperature),
        "lapse" => Ok(GrOverlayField::Lapse),
        "shift_speed" | "shift" => Ok(GrOverlayField::ShiftSpeed),
        other => Err(EngineError::Usage(format!(
            "unknown GR overlay field {other:?}; expected one of: {}",
            OVERLAY_FIELD_NAMES.join(", ")
        ))),
    }
}

/// Parses a coordinate plane name (`xy`, `xz`, `yz`).
pub fn parse_slice_plane(name: &str) -> Result<SlicePlane, EngineError> {
    match name.trim().to_ascii_lowercase().as_str() {
        "xy" => Ok(SlicePlane::Xy),
        "xz" => Ok(SlicePlane::Xz),
        "yz" => Ok(SlicePlane::Yz),
        other => Err(EngineError::Usage(format!(
            "unknown slice plane {other:?}; expected one of: xy, xz, yz"
        ))),
    }
}

/// Builds the backward-null analytic metric provider for a validated scene via
/// `diff::columns::inputs` (single source of truth for scene -> metric mapping).
pub fn backward_provider_for_scene(scene: &Scene) -> AnalyticProvider {
    diff::columns::inputs(scene)
        .metric
        .provider(TracingDirection::BackwardNull)
}

/// Heuristic diagnostic half-extent inferred from the scene's entities when the
/// caller does not supply one.
pub fn default_half_extent(scene: &Scene) -> f64 {
    if let Some(bh) = scene.black_hole() {
        return (bh.mass * 12.0).clamp(4.0, 500.0);
    }
    if let Some(reach) = scene
        .charged_black_holes()
        .map(|hole| hole.position.iter().map(|c| c * c).sum::<f64>().sqrt() + 12.0 * hole.mass)
        .reduce(f64::max)
    {
        return reach.clamp(4.0, 500.0);
    }
    if let Some(w) = scene.wormhole() {
        // Out to where the mouth has opened: no point of the scene's side
        // lies nearer than the throat. The largest box the analyses take
        // (1e4) still holds a throat of thousands of units.
        let metric = w.metric();
        let scale = w.throat_radius.max(metric.length_unit());
        let reach = w.throat_radius + metric.half_length() + 12.0 * scale;
        return reach.clamp(4.0, 1e4);
    }
    let lobes = scene.flat_slice_lobes();
    if !lobes.is_empty() {
        let max_reach = lobes
            .iter()
            .map(|b| {
                let c = (b.centre[0] * b.centre[0]
                    + b.centre[1] * b.centre[1]
                    + b.centre[2] * b.centre[2])
                    .sqrt();
                c + b.radius * 1.6 + 4.0 / b.sigma.max(1e-6)
            })
            .fold(0.0_f64, f64::max);
        return max_reach.clamp(4.0, 2000.0);
    }
    20.0
}

/// Result of Mode A quantum-plausibility and curvature diagnostics.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhysicsInspection {
    pub revision_id: String,
    pub metric_kind: String,
    pub half_extent: f64,
    pub grid_n: usize,
    pub mode_a: ModeAReport,
}

/// Evaluates Mode A ("unknown classical source") quantum-plausibility,
/// stress-energy, energy conditions, horizon/Hawking, and chronology diagnostics.
pub fn inspect_physics(
    scene: &Scene,
    revision_id: &str,
    half_extent: Option<f64>,
    grid_n: usize,
) -> Result<PhysicsInspection, EngineError> {
    let half = half_extent.unwrap_or_else(|| default_half_extent(scene));
    if !half.is_finite() || half <= 0.0 {
        return Err(EngineError::Usage(
            "half_extent must be finite and > 0".to_owned(),
        ));
    }
    let half = half.clamp(1.0, 1e4);
    let n = grid_n.clamp(5, 19);
    let provider = backward_provider_for_scene(scene);
    let grid = SliceGrid::cube(scene.camera.time, half, n);
    let scale = if let Some(bh) = scene.black_hole() {
        PhysicalScale::from_solar_masses(bh.mass)
    } else if scene.charged_black_holes().next().is_some() {
        // The holes' masses are in one unit of mass: take it as the Sun's.
        PhysicalScale::from_solar_masses(1.0)
    } else {
        PhysicalScale::METRES
    };
    let mode_a = evaluate_mode_a(&provider, grid, scale, 10e-9);
    if let Some(w) = scene.wormhole()
        && mode_a.exotic_budget.valid_cells == 0
    {
        return Err(EngineError::Usage(format!(
            "no cell of a box of half_extent {half} lies beyond the wormhole's throat_radius {}: there is nothing to inspect",
            w.throat_radius
        )));
    }
    Ok(PhysicsInspection {
        revision_id: revision_id.to_owned(),
        metric_kind: metric_kind_label(scene),
        half_extent: half,
        grid_n: n,
        mode_a,
    })
}

/// Evaluated 2D GR slice plus its encoded PNG visualisation.
pub struct SliceResult {
    pub overlay: SliceOverlay,
    pub png_width: u32,
    pub png_height: u32,
    pub png_bytes: Vec<u8>,
}

/// Computes a 2D pure-GR scalar slice and renders it to PNG bytes.
pub fn compute_slice(
    scene: &Scene,
    field: GrOverlayField,
    plane: SlicePlane,
    offset: f64,
    half_extent: Option<f64>,
    size: u32,
) -> Result<SliceResult, EngineError> {
    if !offset.is_finite() {
        return Err(EngineError::Usage("offset must be finite".to_owned()));
    }
    let half = half_extent.unwrap_or_else(|| default_half_extent(scene));
    if !half.is_finite() || half <= 0.0 {
        return Err(EngineError::Usage(
            "half_extent must be finite and > 0".to_owned(),
        ));
    }
    let provider = backward_provider_for_scene(scene);
    let dim = size.clamp(8, 256);
    let grid = OverlaySliceGrid {
        plane,
        offset: offset.clamp(-1e4, 1e4),
        time: scene.camera.time,
        half_extent: half.clamp(0.5, 1e4),
        width: dim,
        height: dim,
    };
    let overlay = compute_slice_overlay(&provider, grid, field);
    let (png_width, png_height, rgba) = render_slice_rgba(&overlay, 256);
    let png_bytes = encode_png(&rgba, png_width, png_height, &[])?;
    Ok(SliceResult {
        overlay,
        png_width,
        png_height,
        png_bytes,
    })
}

/// Evaluates a 2D slice through the coarse `BoundsGrid`.
pub fn compute_bounds(
    scene: &Scene,
    plane: SlicePlane,
    offset: f64,
    half_extent: Option<f64>,
    n_per_axis: usize,
) -> Result<BoundsSliceOverlay, EngineError> {
    if !offset.is_finite() {
        return Err(EngineError::Usage("offset must be finite".to_owned()));
    }
    let half = half_extent.unwrap_or_else(|| default_half_extent(scene));
    if !half.is_finite() || half <= 0.0 {
        return Err(EngineError::Usage(
            "half_extent must be finite and > 0".to_owned(),
        ));
    }
    let provider = backward_provider_for_scene(scene);
    Ok(compute_bounds_slice(
        &provider,
        scene.camera.time,
        half.clamp(1.0, 1e4),
        n_per_axis.clamp(4, 24),
        plane,
        offset.clamp(-1e4, 1e4),
    ))
}

/// Combined null geodesic bundle and timelike test-particle trace payload.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeodesicsReport {
    pub revision_id: String,
    pub metric_kind: String,
    pub half_extent: f64,
    pub z_plane: f64,
    pub null_rays: Vec<NullGeodesicTrace>,
    pub particle_sets: Vec<ParticleSetTrace>,
}

/// Geodesic traces plus an optional rendered 2D `(x, y)` trajectory plot PNG.
pub struct GeodesicsResult {
    pub report: GeodesicsReport,
    pub plot_png: Vec<u8>,
    pub plot_size: u32,
}

/// Traces an equatorial null geodesic bundle and all timelike
/// `test_particle_set`s in the scene (or a default diagnostic rake when none
/// are declared).
pub fn trace_geodesics(
    scene: &Scene,
    revision_id: &str,
    max_impact: Option<f64>,
    ray_count: usize,
    z_plane: f64,
    include_samples: bool,
) -> Result<GeodesicsResult, EngineError> {
    if !z_plane.is_finite() {
        return Err(EngineError::Usage("z_plane must be finite".to_owned()));
    }
    let raw_half = max_impact.unwrap_or_else(|| default_half_extent(scene));
    if !raw_half.is_finite() || raw_half <= 0.0 {
        return Err(EngineError::Usage(
            "max_impact must be finite and > 0".to_owned(),
        ));
    }
    let half = raw_half.clamp(2.0, 1e4);
    let backward = backward_provider_for_scene(scene);
    let forward = forward_metric_for_scene(scene);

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
    let z_clamped = z_plane.clamp(-1e4, 1e4);
    let r_sky = scene.sky.r_sky.min(half * 4.0).max(half * 2.0);
    let mut null_rays = trace_null_bundle(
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
            origin: [0.0, -half * 1.2, z_clamped],
            span: [half * 0.85, 0.0, 0.0],
            velocity: [0.0, 0.35, 0.0],
            count: 9,
            duration: half * 7.5,
        }]
    } else {
        explicit_sets
    };

    let mut particle_sets: Vec<ParticleSetTrace> = sets_to_trace
        .iter()
        .map(|set| trace_particle_set(&forward, set, scene.camera.time, &limits, 64))
        .collect();

    let (plot_w, plot_h, plot_rgba) = render_geodesics_rgba(half, &null_rays, &particle_sets, 512);
    let plot_png = encode_png(&plot_rgba, plot_w, plot_h, &[])?;

    if !include_samples {
        for r in &mut null_rays {
            r.samples.clear();
        }
        for set in &mut particle_sets {
            for p in &mut set.particles {
                p.samples.clear();
            }
        }
    }

    Ok(GeodesicsResult {
        report: GeodesicsReport {
            revision_id: revision_id.to_owned(),
            metric_kind: metric_kind_label(scene),
            half_extent: half,
            z_plane: z_clamped,
            null_rays,
            particle_sets,
        },
        plot_png,
        plot_size: plot_w,
    })
}

pub fn metric_kind_label(scene: &Scene) -> String {
    if let Some(bh) = scene.black_hole() {
        if bh.spin == 0.0 {
            "schwarzschild".to_owned()
        } else {
            format!("kerr (a/M = {:.3})", bh.spin)
        }
    } else if scene.charged_black_holes().next().is_some() {
        let holes = scene.charged_black_holes().count();
        format!("majumdar_papapetrou ({holes} holes)")
    } else if let Some(w) = scene.wormhole() {
        w.metric().kind_name().to_owned()
    } else if scene.flat_slice().is_some() {
        "flat_slice".to_owned()
    } else {
        "minkowski".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::load_preset;

    #[test]
    fn inspects_warp_bubble_physics_and_slice() {
        let (_, json) = load_preset("warp-bubble", None).unwrap();
        let (scene, rev) = scene::parse_with_revision(&json).unwrap();
        let report = inspect_physics(&scene, &rev.to_string(), Some(40.0), 7).unwrap();
        assert_eq!(report.metric_kind, "flat_slice");
        assert!(report.mode_a.exotic_budget.valid_cells > 0);

        let slice = compute_slice(
            &scene,
            GrOverlayField::ClockRate,
            SlicePlane::Xy,
            0.0,
            Some(40.0),
            16,
        )
        .unwrap();
        assert_eq!(&slice.png_bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert!(slice.overlay.min < 0.6);

        let geo = trace_geodesics(&scene, &rev.to_string(), Some(40.0), 5, 0.0, false).unwrap();
        assert_eq!(geo.report.null_rays.len(), 5);
        assert_eq!(&geo.plot_png[..8], b"\x89PNG\r\n\x1a\n");

        // Non-finite max_impact must fail rather than clamp silently.
        assert!(
            trace_geodesics(&scene, &rev.to_string(), Some(f64::INFINITY), 5, 0.0, false).is_err()
        );
    }

    /// The horizon of a black bounce is reported whether or not a cell lies
    /// inside it, up to a = 2m, where it is the throat itself; and no cell
    /// behind the throat is counted.
    #[test]
    fn a_black_bounces_horizon_is_reported() {
        let demo = include_str!("../../../site/public/demo/hole-to-wormhole.json");
        for (throat, gravity) in [
            (0.01, Some(0.25)),
            (1.2, Some(0.2)),
            (2.0, Some(0.0)),
            (2.5, None),
        ] {
            let mut json: serde_json::Value = serde_json::from_str(demo).unwrap();
            json["entities"][0]["throat_radius"] = throat.into();
            let (scene, rev) = scene::parse_with_revision(&json.to_string()).unwrap();
            for n in [5, 9] {
                let report = inspect_physics(&scene, &rev.to_string(), None, n).unwrap();
                let horizon = report.mode_a.horizon;
                assert_eq!(horizon.horizon_present, gravity.is_some(), "a = {throat}");
                match (horizon.surface_gravity_geom, gravity) {
                    (Some(got), Some(want)) => assert!((got - want).abs() < 1e-4, "{got}"),
                    (got, want) => assert_eq!(got, want, "a = {throat}"),
                }
            }
            if throat == 2.0 {
                // This box lies wholly behind the throat, the next one's
                // corners do not: cells there count, those behind do not.
                let inside = inspect_physics(&scene, &rev.to_string(), Some(1.0), 5);
                assert!(inside.is_err(), "{inside:?}");
                let around = inspect_physics(&scene, &rev.to_string(), Some(2.1), 5).unwrap();
                let budget = around.mode_a.exotic_budget;
                // Centres at 0, ±0.84 and ±1.68: beyond 2 from the origin
                // are those with two at 1.68, and with one and two at 0.84.
                assert_eq!(budget.valid_cells, 8 + 36 + 24, "{budget:?}");
            }
        }
    }

    /// A wormhole is named, and looked at from beyond its throat whatever
    /// its size: no cell and no ray starts where its side has no point.
    #[test]
    fn inspects_a_wormhole_from_outside_its_throat() {
        let demo = include_str!("../../../site/public/demo/wormhole.json");
        // 9³ cells of 2.9 throat radii: the one at the centre lies in the
        // throat. The largest wormhole fills more of the largest box: its
        // cells are 0.83 radii wide, and the centre's six neighbours lie in
        // the throat too.
        // Of a box as large as the throat the corners are still beyond it.
        let (scene, rev) = scene::parse_with_revision(demo).unwrap();
        let tight = inspect_physics(&scene, &rev.to_string(), Some(1.0), 5).unwrap();
        assert_eq!(tight.mode_a.exotic_budget.valid_cells, 44);
        for (scale, cells) in [(1.0, 728), (100.0, 728), (3000.0, 722)] {
            let mut json: serde_json::Value = serde_json::from_str(demo).unwrap();
            for field in ["throat_radius", "tunnel_length", "lensing_width"] {
                let v = json["entities"][0][field].as_f64().unwrap();
                json["entities"][0][field] = (v * scale).into();
            }
            json["camera"]["position"][0] = (5.0 * scale).into();
            json["sky"]["r_sky"] = (1000.0 * scale).into();
            let (scene, rev) = scene::parse_with_revision(&json.to_string()).unwrap();
            assert_eq!(metric_kind_label(&scene), "wormhole");
            let report = inspect_physics(&scene, &rev.to_string(), None, 9).unwrap();
            assert_eq!(report.mode_a.exotic_budget.valid_cells, cells, "{scale}");
            let bounds = compute_bounds(&scene, SlicePlane::Xy, 0.0, None, 9).unwrap();
            assert_eq!(
                bounds.cells[4 * 9 + 4].status,
                layers::BoundsCellStatus::InvalidOrHorizon,
                "{scale}: the cell in the throat"
            );
            let geo = trace_geodesics(&scene, &rev.to_string(), None, 3, 0.0, true).unwrap();
            for ray in &geo.report.null_rays {
                let from = metric::spatial_norm(&ray.samples[0].x);
                assert!(from > 4.0 * scale, "{scale}: a ray starts at {from}");
                assert!(ray.min_radius > 0.999 * scale, "{scale}: {ray:?}");
            }
        }
    }
}
