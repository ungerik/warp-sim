//! What the live canvas renders of a scene file: the checks it adds to the
//! scene validator's and the GPU jobs it traces, at full resolution and, for
//! a view the reader steers, as a preview. Compiled natively too, so it is
//! tested without a browser.
//!
//! ```text
//!  scene JSON ──► scene::parse_with_revision ──► the live canvas's checks:
//!                 (validator, revision id)        image at most 4K either way,
//!                                                 camera within CAMERA_DISTANCE_RANGE
//!       ──► diff::columns (the CLI's mapping) ──► full job at the tolerance its
//!                                                 pixel size calls for
//!                                             └─► preview job: the same scene at
//!                                                 preview_size for the pixel
//!                                                 budget, its own tolerance
//! ```

use render::{CAMERA_DISTANCE_RANGE, GpuJob};
use scene::{RevisionId, Scene};

/// The largest image the live canvas renders, 4K in either orientation:
/// the scene format allows sides up to 16384, whose image texture alone
/// would take gigabytes of a reader's GPU memory, or exceed the adapter's
/// largest texture.
pub const MAX_LIVE_WIDTH: u32 = 3840;
pub const MAX_LIVE_HEIGHT: u32 = 2160;

/// The most pixels a preview holds until the page sizes the previews
/// itself (`LiveView::setPreviewPixels`): on an M5 Pro the GPU column traces
/// 100 000 pixels of the black-hole scene in about 2 ms, so the preview of
/// an edit is on the canvas within a frame or two whatever the canvas's
/// size.
pub const PREVIEW_PIXELS: u64 = 100_000;

/// A preview pixel budget from JavaScript (`LiveView.setPreviewPixels`,
/// `startInteractive`): rounded, at least 1, Infinity the largest, NaN the
/// default ([`PREVIEW_PIXELS`]).
#[cfg(any(target_arch = "wasm32", test))]
pub fn preview_budget(pixels: f64) -> u64 {
    if pixels.is_nan() {
        PREVIEW_PIXELS
    } else {
        // `as` saturates: Infinity is u64::MAX.
        pixels.round().max(1.0) as u64
    }
}

/// A scene revision as the live canvas traces it.
#[derive(Clone, Debug)]
pub struct LiveJobs {
    pub revision: RevisionId,
    pub full: GpuJob,
    /// The same revision at the preview's size, when asked for.
    pub preview: Option<GpuJob>,
}

/// Maps `json` onto the live canvas's jobs, with a preview job of at most
/// `preview` pixels when asked for ([`render::live::preview_size`]). A scene
/// the canvas cannot render gives every issue as `path: message`, one per
/// line.
pub fn live_jobs(json: &str, preview: Option<u64>) -> Result<LiveJobs, String> {
    let (scene, revision) = scene::parse_with_revision(json).map_err(|err| err.to_string())?;
    live_checks(&scene)?;
    let inputs = diff::columns::inputs(&scene);
    let full = job(&inputs, revision)?;
    let preview = match preview {
        Some(pixels) => {
            let (width, height) =
                render::live::preview_size(inputs.camera.width, inputs.camera.height, pixels);
            let mut small = inputs.clone();
            small.camera.width = width;
            small.camera.height = height;
            let mut preview = job(&small, revision)?;
            // The full image's view exactly: its sides are rounded to whole
            // pixels, so its own aspect would widen or narrow the view by up
            // to a pixel's worth, and the full image would shift over it.
            preview.camera.aspect = full.camera.aspect;
            Some(preview)
        }
        None => None,
    };
    Ok(LiveJobs {
        revision,
        full,
        preview,
    })
}

/// The GPU column's job at the step tolerance its pixel size calls for.
fn job(inputs: &diff::columns::JobInputs, revision: RevisionId) -> Result<GpuJob, String> {
    let settings = diff::tolerance::choose(&diff::columns::geometry(inputs)).settings();
    diff::columns::gpu_job(inputs, revision, settings).map_err(|issues| {
        let lines: Vec<String> = issues.iter().map(ToString::to_string).collect();
        lines.join("\n")
    })
}

/// What the live canvas refuses although the scene validator accepts it.
fn live_checks(scene: &Scene) -> Result<(), String> {
    let (width, height) = (scene.camera.width, scene.camera.height);
    // Either orientation; each side is checked, not just the area.
    if width.max(height) > MAX_LIVE_WIDTH || width.min(height) > MAX_LIVE_HEIGHT {
        return Err(format!(
            "{width}×{height} is larger than the live canvas renders (at most {MAX_LIVE_WIDTH}×{MAX_LIVE_HEIGHT}, either way round)"
        ));
    }
    if let Some(bh) = scene.black_hole() {
        let [x, y, z] = scene.camera.position;
        let distance = metric::spatial_norm(&[0.0, x, y, z]) / bh.mass;
        let (near, far) = CAMERA_DISTANCE_RANGE;
        if !(near..=far).contains(&distance) {
            return Err(format!(
                "camera.position: {distance} M from the black hole is outside the live canvas's range, {near} M to {far} M, where the f32 GPU column ends no ray in a failure class"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use render::Sky;

    use super::*;

    fn scene(edit: impl FnOnce(&mut serde_json::Value)) -> String {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/scenes/schwarzschild-default.json"
        );
        let mut value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        edit(&mut value);
        value.to_string()
    }

    // Value: protects=a budget from JavaScript becomes a pixel count the live canvas can use: NaN the default, Infinity the full image, anything under one pixel one; fails_when=the conversion panics, wraps, or turns Infinity back into the default; why_new=testing review, T14 third pass (the function lived in the wasm32-only module, untested); seam=none; no_claim=the page's choice of budget
    #[test]
    fn preview_budgets_from_javascript() {
        assert_eq!(preview_budget(f64::NAN), PREVIEW_PIXELS);
        assert_eq!(preview_budget(f64::INFINITY), u64::MAX);
        assert_eq!(preview_budget(f64::NEG_INFINITY), 1);
        assert_eq!(preview_budget(-5.0), 1);
        assert_eq!(preview_budget(0.4), 1);
        assert_eq!(preview_budget(1234.6), 1235);
    }

    /// The preview is the same revision, camera and sky at the preview's
    /// size, with the tolerance its larger pixels allow.
    #[test]
    fn the_preview_is_the_same_scene_smaller() {
        let json = scene(|v| {
            v["camera"]["width"] = 1920.into();
            v["camera"]["height"] = 1080.into();
            v["camera"]["vertical_fov_deg"] = 10.into();
            v["sky"]["pattern"] = "stars".into();
        });
        let jobs = live_jobs(&json, Some(PREVIEW_PIXELS)).unwrap();
        assert_eq!(jobs.revision, scene::revision_id(&json).unwrap());
        let preview = jobs.preview.expect("a preview job");
        assert_eq!(
            (jobs.full.camera.width, jobs.full.camera.height),
            (1920, 1080)
        );
        assert_eq!((preview.camera.width, preview.camera.height), (421, 237));
        assert_eq!(preview.revision, jobs.full.revision);
        assert_eq!(preview.camera.position, jobs.full.camera.position);
        assert_eq!(preview.camera.forward, jobs.full.camera.forward);
        // The same view, not the preview's rounded sides' own aspect.
        assert_eq!(preview.camera.aspect, jobs.full.camera.aspect);
        assert_eq!(preview.camera.tan_half_fov, jobs.full.camera.tan_half_fov);
        assert_eq!((preview.sky, jobs.full.sky), (Sky::Stars, Sky::Stars));
        assert!(preview.settings.rtol > jobs.full.settings.rtol);
        assert!(live_jobs(&json, None).unwrap().preview.is_none());
        // Another budget, another size, the same shape.
        let larger = live_jobs(&json, Some(400_000)).unwrap().preview.unwrap();
        assert_eq!((larger.camera.width, larger.camera.height), (843, 474));
    }

    /// Cameras outside the range the GPU column renders cleanly are the
    /// scene's fault, at both ends; flat space has no such range.
    #[test]
    fn cameras_outside_the_range_are_refused() {
        let (near, far) = CAMERA_DISTANCE_RANGE;
        let at = |distance: f64, mass: f64| {
            scene(|v| {
                v["entities"][0]["mass"] = mass.into();
                v["camera"]["position"] = serde_json::json!([0.0, -distance * mass, 0.0]);
                v["sky"]["r_sky"] = (2.0 * far * mass).into();
            })
        };
        for mass in [1.0, 2.5] {
            assert!(live_jobs(&at(near * 1.000_001, mass), None).is_ok());
            assert!(live_jobs(&at(far * 0.999_999, mass), None).is_ok());
            for distance in [near * 0.9999, far * 1.0001] {
                let err = live_jobs(&at(distance, mass), None).unwrap_err();
                assert!(err.starts_with("camera.position: "), "{err}");
                assert!(err.contains("outside the live canvas's range"), "{err}");
            }
        }
        let flat = scene(|v| {
            v["entities"] = serde_json::json!([]);
            v["camera"]["position"] = serde_json::json!([0.0, -1.0, 0.0]);
        });
        assert!(live_jobs(&flat, None).is_ok());
    }

    /// Each side is capped, not only the area; an invalid scene keeps the
    /// validator's own message.
    #[test]
    fn oversized_and_invalid_scenes_are_refused() {
        for (width, height) in [(3841, 2160), (8000, 500)] {
            let json = scene(|v| {
                v["camera"]["width"] = width.into();
                v["camera"]["height"] = height.into();
            });
            let err = live_jobs(&json, None).unwrap_err();
            assert!(err.contains("larger than the live canvas renders"), "{err}");
        }
        assert!(live_jobs(&scene(|v| v["camera"]["width"] = 2160.into()), None).is_ok());
        let err =
            live_jobs(&scene(|v| v["entities"][0]["mass"] = (-1.0).into()), None).unwrap_err();
        assert!(
            err.contains("entities[0] (bh).mass: must be finite and > 0"),
            "{err}"
        );
    }
}
