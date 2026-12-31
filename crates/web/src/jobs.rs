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

use diff::columns::{DesertInputs, JobInputs};
use render::environment::{AssetBytes, Site, Terrain};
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
    /// The scene's desert with its terrain, for [`Grounds::commit`] once
    /// the canvas renders the revision.
    pub ground: Option<DesertInputs>,
}

/// The ground a live canvas's scenes stand on: the height assets the page
/// fetched for them (`docs/designs/s4-demo.md`, decision R3) and the
/// terrains built from them so far, so an edit that keeps a scene's terrain
/// (a camera move, the sun, the hull) does not decode it again, and the
/// page's next view, a figure that starts again, takes them over
/// ([`Grounds::into_built`], [`Grounds::with_built`]).
#[derive(Default)]
pub struct Grounds {
    assets: AssetBytes,
    /// The desert inputs of the last terrains built, at most
    /// [`GROUNDS_KEPT`], their terrain loaded.
    built: Vec<DesertInputs>,
    /// The terrain of the newest scene mapped.
    current: Option<std::sync::Arc<Terrain>>,
}

/// Terrains a live view keeps built: the two desert sites a page switches
/// between.
pub const GROUNDS_KEPT: usize = 2;

impl Grounds {
    pub fn new(assets: AssetBytes) -> Self {
        Self {
            assets,
            built: Vec::new(),
            current: None,
        }
    }

    /// These grounds with the terrains `built` by an earlier view of the
    /// page (the newest [`GROUNDS_KEPT`]): a scene on one of them finds it
    /// built, as an edit does, instead of decoding its assets again (18 to
    /// 38 ms of the page's main thread for Demo 6's, `docs/performance.md`).
    /// Their terrains are the ones the scene names: an asset's name is the
    /// hash of its bytes.
    pub fn with_built(mut self, mut built: Vec<DesertInputs>) -> Self {
        built.drain(..built.len().saturating_sub(GROUNDS_KEPT));
        self.built = built;
        self
    }

    /// The terrains built so far, oldest first, for sharing or handing back
    /// to the page's cache.
    pub fn built(&self) -> &[DesertInputs] {
        &self.built
    }

    /// The terrains built so far, oldest first, for the page's next view
    /// ([`Grounds::with_built`]).
    pub fn into_built(self) -> Vec<DesertInputs> {
        self.built
    }

    /// Merges terrains built elsewhere (such as a procedural Arizona terrain
    /// built in a Web Worker) into the cache without displacing the current
    /// ground beyond [`GROUNDS_KEPT`].
    pub fn merge_built(&mut self, built: Vec<DesertInputs>) {
        if built.is_empty() {
            return;
        }
        self.built = keep_built(std::mem::take(&mut self.built), built);
    }

    /// Wraps a prebuilt procedural Arizona terrain as a cache entry for
    /// [`Grounds::merge_built`] / [`keep_built`].
    pub fn arizona_entry(seed: u32, terrain: std::sync::Arc<Terrain>) -> DesertInputs {
        DesertInputs {
            path: String::new(),
            site: Site::Arizona,
            grids: Vec::new(),
            elevation_origin: 0.0,
            sun: [0.0, 0.0, 1.0],
            hull: None,
            seed,
            doors_open: false,
            terrain: Some(terrain),
        }
    }

    /// Loads the terrain of `inputs`' desert, if it has one, from a terrain
    /// built before when it is the same. Nothing changes here until
    /// [`Grounds::commit`]: a scene the canvas refuses leaves the walker on
    /// the ground it shows.
    fn attach(&self, inputs: &mut JobInputs) -> Result<(), String> {
        let Some(desert) = &mut inputs.desert else {
            return Ok(());
        };
        if let Some(built) = self.built.iter().find(|b| same_ground(b, desert)) {
            desert.terrain = built.terrain.clone();
            return Ok(());
        }
        diff::columns::load_terrain(inputs, &self.assets).map_err(|issues| issue_lines(&issues))
    }

    /// The canvas renders `jobs`' revision now: its ground is the walker's,
    /// and kept built (at most [`GROUNDS_KEPT`]).
    pub fn commit(&mut self, jobs: &LiveJobs) {
        let Some(desert) = &jobs.ground else {
            self.current = None;
            return;
        };
        self.current = desert.terrain.clone();
        if !self.built.iter().any(|b| same_ground(b, desert)) {
            if self.built.len() >= GROUNDS_KEPT {
                self.built.remove(0);
            }
            self.built.push(desert.clone());
        }
    }

    /// The terrain of the newest scene the canvas renders, for the walking
    /// camera.
    pub fn terrain(&self) -> Option<&Terrain> {
        self.current.as_deref()
    }
}

/// Whether `a` and `b` share the same terrain data. Procedural Arizona grids
/// depend only on their seed (`elevation_origin` only sets atmosphere altitude),
/// so a worker-built terrain serves any Arizona scene with that seed.
fn same_ground(a: &DesertInputs, b: &DesertInputs) -> bool {
    match (a.site, b.site) {
        (Site::Arizona, Site::Arizona) => a.seed == b.seed,
        _ => a.same_terrain(b),
    }
}

/// The terrains a page keeps for its next view: those `kept` and then
/// `built` by a view freed or a start that failed, one per terrain, the
/// newest [`GROUNDS_KEPT`]. A view that built none (one not steered, which
/// takes no assets) leaves the page's terrains as they were.
pub fn keep_built(mut kept: Vec<DesertInputs>, built: Vec<DesertInputs>) -> Vec<DesertInputs> {
    for inputs in built {
        kept.retain(|k| !same_ground(k, &inputs));
        kept.push(inputs);
    }
    kept.drain(..kept.len().saturating_sub(GROUNDS_KEPT));
    kept
}

/// Maps `json` onto the live canvas's jobs, with a preview job of at most
/// `preview` pixels when asked for ([`render::live::preview_size`]), on
/// `grounds` (a scene with a desert environment needs its height assets
/// there). A scene the canvas cannot render gives every issue as
/// `path: message`, one per line.
pub fn live_jobs(json: &str, preview: Option<u64>, grounds: &Grounds) -> Result<LiveJobs, String> {
    let (scene, revision) = scene::parse_with_revision(json).map_err(|err| err.to_string())?;
    live_checks(&scene)?;
    let mut inputs = diff::columns::inputs(&scene);
    grounds.attach(&mut inputs)?;
    crate::sky::attach(&mut inputs, &grounds.assets)?;
    let full = job(&inputs, revision)?;
    full.validate()
        .map_err(|err| format!("{}: {}", err.field, err.message))?;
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
            // A preview is one sample; the full image refines while the
            // view rests.
            if let Some(desert) = &mut preview.desert {
                desert.samples = 1;
            }
            if let Some(voyage) = &mut preview.voyage {
                voyage.samples = 1;
            }
            if let Some(telescope) = preview.disk.as_mut().and_then(|d| d.telescope.as_mut()) {
                telescope.samples = 1;
            }
            preview
                .validate()
                .map_err(|err| format!("{}: {}", err.field, err.message))?;
            Some(preview)
        }
        None => None,
    };
    Ok(LiveJobs {
        revision,
        full,
        preview,
        ground: inputs.desert,
    })
}

/// The GPU column's job at the step tolerance its pixel size calls for.
fn job(inputs: &diff::columns::JobInputs, revision: RevisionId) -> Result<GpuJob, String> {
    diff::columns::chosen_gpu_job(inputs, revision)
        .map(|(job, _)| job)
        .map_err(|issues| issue_lines(&issues))
}

/// The scene's issues, one per line.
fn issue_lines(issues: &[scene::Issue]) -> String {
    let lines: Vec<String> = issues.iter().map(ToString::to_string).collect();
    lines.join("\n")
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

    /// Showcase Demo 6's scene file, edited.
    fn s4(edit: impl FnOnce(&mut serde_json::Value)) -> String {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../site/public/demo/s4/papoose.json"
        );
        let mut value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        edit(&mut value);
        value.to_string()
    }

    /// The height assets beside Demo 6's scene file, by name, as the page
    /// fetches them.
    fn s4_assets() -> AssetBytes {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../site/public/demo/s4/assets"
        );
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "png"))
            .map(|path| {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read(&path).unwrap())
            })
            .collect()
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
        let jobs = live_jobs(&json, Some(PREVIEW_PIXELS), &Grounds::default()).unwrap();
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
        assert!(
            live_jobs(&json, None, &Grounds::default())
                .unwrap()
                .preview
                .is_none()
        );
        // Another budget, another size, the same shape.
        let larger = live_jobs(&json, Some(400_000), &Grounds::default())
            .unwrap()
            .preview
            .unwrap();
        assert_eq!((larger.camera.width, larger.camera.height), (843, 474));

        // Value: protects=a desert's preview is one anti-aliasing sample on the full image's ground, while the full image takes all of them (decision R7: done is 16 samples; a preview keeps the interactive rate); fails_when=the preview keeps every sample (each preview traced 16 times over), the full image is cut to one with it, or the preview gets a ground of its own; why_new=the desert's samples are new (T20) and only the local WebGPU tests ran a desert preview; seam=none; no_claim=the samples' pixels (GPU tests)
        let grounds = Grounds::new(s4_assets());
        let desert = live_jobs(&s4(|_| {}), Some(PREVIEW_PIXELS), &grounds).unwrap();
        let full = desert.full.desert.as_ref().expect("a desert");
        let small = desert.preview.as_ref().expect("a preview job");
        let small = small.desert.as_ref().expect("a desert preview");
        assert_eq!(
            (full.samples, small.samples),
            (render::environment::SAMPLES, 1)
        );
        assert!(std::sync::Arc::ptr_eq(&full.terrain, &small.terrain));

        // A telescope preview traces 1 sample while the full frame traces all
        // TELESCOPE_SAMPLES; an unrenderable blur radius fails as a scene error.
        let m87 = include_str!("../../../site/public/demo/telescope-m87.json");
        let telescope_jobs = live_jobs(m87, Some(PREVIEW_PIXELS), &Grounds::default()).unwrap();
        assert_eq!(
            (
                telescope_jobs.full.telescope().unwrap().samples,
                telescope_jobs
                    .preview
                    .as_ref()
                    .unwrap()
                    .telescope()
                    .unwrap()
                    .samples,
            ),
            (render::TELESCOPE_SAMPLES, 1)
        );
        let mut narrow: serde_json::Value = serde_json::from_str(m87).unwrap();
        narrow["camera"]["vertical_fov_deg"] = serde_json::json!(0.5);
        let err = live_jobs(&narrow.to_string(), None, &Grounds::default()).unwrap_err();
        assert!(err.contains("beam_fwhm_uas"), "{err}");
    }

    // Value: protects=an edit that keeps a desert's terrain (the camera, the sun) reuses the ground built for it, a switch of site builds the other one, a switch back finds the first again, and the walking camera's ground (terrainHeight) is always the newest scene the canvas renders, never one it refused; fails_when=same_terrain ignores the grids or the seed, a reused terrain is not made the current one (the walker would stand on the other site's ground), building a scene's ground moves the walker before the canvas accepts it, or a scene without ground keeps the old one; why_new=Grounds is new (T20) and no test edits a desert scene; seam=none; no_claim=the GPU's copy of the ground (render's env_probe tests)
    #[test]
    fn a_desert_keeps_its_ground_across_edits_and_the_walker_stands_on_the_newest() {
        use std::sync::Arc;

        let mut grounds = Grounds::new(s4_assets());
        let ground = |json: &str, grounds: &mut Grounds| {
            let jobs = live_jobs(json, None, grounds).unwrap();
            grounds.commit(&jobs);
            jobs.full.desert.expect("a desert").terrain
        };
        let walker = |grounds: &Grounds| grounds.terrain().map(|t| t as *const Terrain);
        let papoose = ground(&s4(|_| {}), &mut grounds);
        assert_eq!(walker(&grounds), Some(Arc::as_ptr(&papoose)));

        // Another camera and another sun stand on the same ground.
        let moved = s4(|v| {
            v["camera"]["position"] = serde_json::json!([-40.0, -10.0, 1.7]);
            v["entities"][0]["sun"]["elevation_deg"] = serde_json::json!(60.0);
        });
        assert!(Arc::ptr_eq(&ground(&moved, &mut grounds), &papoose));

        // The Arizona site, as the page's Desert menu writes it: its own
        // ground, from the scene's seed, and the walker on it.
        let arizona_of = |seed: u32| {
            s4(|v| {
                let site = &mut v["entities"][0];
                site["site"] = serde_json::json!("arizona");
                site["terrain"] = serde_json::json!([]);
                site["elevation_origin"] = serde_json::json!(800.0);
                site["seed"] = serde_json::json!(seed);
            })
        };
        let arizona = ground(&arizona_of(1), &mut grounds);
        assert!(!Arc::ptr_eq(&arizona, &papoose));
        assert_eq!(walker(&grounds), Some(Arc::as_ptr(&arizona)));
        let (x, y) = (300.0, -200.0);
        let curvature = (x * x + y * y) / (2.0 * render::environment::PLANET_RADIUS);
        let field = render::environment::arizona::height(1, x, y);
        assert!(
            (grounds.terrain().unwrap().height(x, y) + curvature - field).abs() < 0.5,
            "the walker's ground is Arizona's of seed 1"
        );

        // An edit the canvas refuses (built, never committed) leaves the
        // walker on the ground it shows.
        let refused = live_jobs(&s4(|_| {}), None, &grounds).unwrap();
        assert!(Arc::ptr_eq(
            &refused.full.desert.expect("a desert").terrain,
            &papoose
        ));
        assert_eq!(walker(&grounds), Some(Arc::as_ptr(&arizona)));

        // Back to Papoose: the ground built first, and the walker back on it.
        assert!(Arc::ptr_eq(&ground(&s4(|_| {}), &mut grounds), &papoose));
        assert_eq!(walker(&grounds), Some(Arc::as_ptr(&papoose)));

        // Another seed is another Arizona.
        let reseeded = ground(&arizona_of(2), &mut grounds);
        assert!(!Arc::ptr_eq(&reseeded, &arizona));
        assert_eq!(walker(&grounds), Some(Arc::as_ptr(&reseeded)));

        // A scene without an environment has no ground to walk on.
        let flat = scene(|v| {
            v["entities"] = serde_json::json!([]);
            v["camera"]["position"] = serde_json::json!([0.0, -1.0, 0.0]);
        });
        let jobs = live_jobs(&flat, None, &grounds).unwrap();
        grounds.commit(&jobs);
        assert!(grounds.terrain().is_none());
    }

    // Value: protects=a figure that starts again (a new view, new Grounds) finds the terrain the page's last view built instead of decoding the assets again, takes over at most GROUNDS_KEPT of them, and the page keeps one per terrain, untouched by a view that built none; fails_when=with_built drops the terrains or attach ignores them (the start decodes again: here, without assets, it fails), into_built loses the newest, more than GROUNDS_KEPT are kept, keep_built keeps a terrain twice or lets an empty hand-back wipe the page's; why_new=the hand-over is new (docs/performance.md: the decode cost 18 to 38 ms at every start); seam=none; no_claim=the hand-over between two LiveViews (web::live, a browser only)
    #[test]
    fn a_new_view_takes_over_the_terrains_the_last_one_built() {
        use std::sync::Arc;

        let mut first = Grounds::new(s4_assets());
        let jobs = live_jobs(&s4(|_| {}), None, &first).unwrap();
        first.commit(&jobs);
        let papoose = jobs.full.desert.expect("a desert").terrain;
        // No assets at all: only the terrain taken over can serve the scene.
        let mut next = Grounds::new(AssetBytes::new()).with_built(first.into_built());
        let jobs = live_jobs(&s4(|_| {}), None, &next).expect("the terrain taken over");
        assert!(Arc::ptr_eq(
            &jobs.full.desert.as_ref().unwrap().terrain,
            &papoose
        ));
        next.commit(&jobs);
        assert_eq!(next.into_built().len(), 1);
        // Taking over more than are kept keeps the newest.
        let arizona = |seed: u32| {
            let json = s4(|v| {
                let site = &mut v["entities"][0];
                site["site"] = serde_json::json!("arizona");
                site["terrain"] = serde_json::json!([]);
                site["elevation_origin"] = serde_json::json!(800.0);
                site["seed"] = serde_json::json!(seed);
            });
            let mut grounds = Grounds::default();
            let jobs = live_jobs(&json, None, &grounds).unwrap();
            grounds.commit(&jobs);
            grounds.into_built().remove(0)
        };
        let built = vec![arizona(1), arizona(2), arizona(3)];
        let kept = Grounds::default().with_built(built).into_built();
        let newest: Vec<u32> = (1..=3).skip(3 - GROUNDS_KEPT).collect();
        assert_eq!(kept.iter().map(|b| b.seed).collect::<Vec<_>>(), newest);

        // What a page keeps: a view that built nothing (not steered) keeps
        // the page's terrains; one that built a terrain kept already moves
        // it to the newest end instead of keeping it twice.
        let seeds = |kept: &[DesertInputs]| kept.iter().map(|b| b.seed).collect::<Vec<_>>();
        let page = keep_built(Vec::new(), vec![arizona(1)]);
        let page = keep_built(page, Vec::new());
        assert_eq!(seeds(&page), [1]);
        let page = keep_built(page, vec![arizona(2), arizona(1)]);
        assert_eq!(seeds(&page), [2, 1]);
        let page = keep_built(page, vec![arizona(3)]);
        assert_eq!(seeds(&page).len(), GROUNDS_KEPT);
        assert_eq!(seeds(&page).last(), Some(&3));
    }

    // Value: protects=an Arizona terrain built off the main thread and merged into Grounds is reused directly (same Arc, no rebuild) regardless of the scene's elevation_origin while keeping Papoose in the cache; fails_when=merge_built evicts Papoose, same_ground compares elevation_origin for Arizona, or live_jobs ignores the prebuilt entry; why_new=off-main-thread Arizona worker installation merges prebuilt terrains into Grounds; seam=none; no_claim=worker messaging
    #[test]
    fn prebuilt_arizona_terrain_is_reused_without_rebuilding_or_evicting_papoose() {
        use std::sync::Arc;

        let mut grounds = Grounds::new(s4_assets());
        let papoose_jobs = live_jobs(&s4(|_| {}), None, &grounds).unwrap();
        grounds.commit(&papoose_jobs);
        let papoose = papoose_jobs.full.desert.unwrap().terrain;
        assert!(
            !grounds
                .built()
                .iter()
                .any(|b| b.site == Site::Arizona && b.seed == 1)
        );

        let (data, steepness) = render::environment::arizona::build_packed(1);
        let prebuilt = Arc::new(
            render::environment::arizona::from_packed(&data, &steepness).expect("unpacked"),
        );
        grounds.merge_built(vec![Grounds::arizona_entry(1, Arc::clone(&prebuilt))]);
        assert!(
            grounds
                .built()
                .iter()
                .any(|b| b.site == Site::Arizona && b.seed == 1)
        );

        let arizona_scene = s4(|v| {
            let site = &mut v["entities"][0];
            site["site"] = serde_json::json!("arizona");
            site["terrain"] = serde_json::json!([]);
            site["elevation_origin"] = serde_json::json!(800.0);
            site["seed"] = serde_json::json!(1);
        });
        let jobs = live_jobs(&arizona_scene, None, &grounds).unwrap();
        assert!(Arc::ptr_eq(
            &jobs.full.desert.as_ref().unwrap().terrain,
            &prebuilt
        ));
        grounds.commit(&jobs);

        // Papoose is still cached beside Arizona (GROUNDS_KEPT == 2).
        let back = live_jobs(&s4(|_| {}), None, &grounds).unwrap();
        assert!(Arc::ptr_eq(&back.full.desert.unwrap().terrain, &papoose));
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
            assert!(live_jobs(&at(near * 1.000_001, mass), None, &Grounds::default()).is_ok());
            assert!(live_jobs(&at(far * 0.999_999, mass), None, &Grounds::default()).is_ok());
            for distance in [near * 0.9999, far * 1.0001] {
                let err = live_jobs(&at(distance, mass), None, &Grounds::default()).unwrap_err();
                assert!(err.starts_with("camera.position: "), "{err}");
                assert!(err.contains("outside the live canvas's range"), "{err}");
            }
        }
        let flat = scene(|v| {
            v["entities"] = serde_json::json!([]);
            v["camera"]["position"] = serde_json::json!([0.0, -1.0, 0.0]);
        });
        assert!(live_jobs(&flat, None, &Grounds::default()).is_ok());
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
            let err = live_jobs(&json, None, &Grounds::default()).unwrap_err();
            assert!(err.contains("larger than the live canvas renders"), "{err}");
        }
        assert!(
            live_jobs(
                &scene(|v| v["camera"]["width"] = 2160.into()),
                None,
                &Grounds::default()
            )
            .is_ok()
        );
        let err = live_jobs(
            &scene(|v| v["entities"][0]["mass"] = (-1.0).into()),
            None,
            &Grounds::default(),
        )
        .unwrap_err();
        assert!(
            err.contains("entities[0] (bh).mass: must be finite and > 0"),
            "{err}"
        );
    }
}
