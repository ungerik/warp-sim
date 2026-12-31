//! The committed evidence of `docs/validation.md` stays consistent (runs in
//! CI, no GPU): every scene file is still a valid scene and is the one the
//! evidence was rendered from, every generated block and chart is what
//! `diff::evidence` makes of the committed `docs/validation/data.json`, the
//! data meets the claims the page makes, every image and relative link on
//! the page resolves, and `docs/validation.html` is the page's current
//! rendering. The GPU-side numbers are measured by `validation_page.rs`
//! (local, `WARP_GPU_TESTS=1`).
//!
//! After editing the page's prose, re-render the HTML without a GPU:
//!
//! ```sh
//! WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_files
//! ```

use std::path::{Path, PathBuf};

use diff::evidence::Evidence;

const PAGE: &str = "docs/validation.md";
const PAGE_HTML: &str = "docs/validation.html";
const DATA: &str = "docs/validation/data.json";
const SCENES: &str = "docs/validation/scenes";
const IMAGES: &str = "docs/validation/images";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_else(|err| panic!("{path}: {err}"))
}

fn evidence() -> Evidence {
    serde_json::from_str(&read(DATA)).unwrap_or_else(|err| panic!("{DATA}: {err}"))
}

/// (name, repository path) of every committed scene file, by name; the name
/// is the path under the scenes directory without `.json`.
fn scenes() -> Vec<(String, String)> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).expect("a scenes directory") {
            let path = entry.expect("a directory entry").path();
            let stem = path
                .file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            if path.is_dir() {
                walk(&path, &format!("{prefix}{stem}/"), out);
            } else if path.extension().is_some_and(|e| e == "json") {
                // Only scene files: not a Finder .DS_Store or an editor's
                // swap file.
                let name = format!("{prefix}{stem}");
                out.push((name.clone(), format!("{SCENES}/{name}.json")));
            }
        }
    }
    let mut out = Vec::new();
    walk(&repo().join(SCENES), "", &mut out);
    out.sort();
    out
}

/// Value: protects=the committed scene files parse under the current schema
/// and are the files the committed evidence came from, one for one;
/// fails_when=a schema change invalidates them, a scene is edited without
/// regenerating, or a file is added or left behind; why_new=nothing else in
/// CI reads docs/validation/scenes; seam=none; no_claim=the GPU numbers
/// themselves (local only).
#[test]
fn scene_files_are_valid_and_match_the_evidence() {
    let recorded = evidence().scene_revisions();
    let files = scenes();
    let names: Vec<&String> = files.iter().map(|(name, _)| name).collect();
    let in_data: Vec<&String> = recorded.iter().map(|(name, _)| name).collect();
    assert_eq!(in_data, names, "{DATA} and {SCENES} list different scenes");
    for ((name, path), (_, revision)) in files.iter().zip(&recorded) {
        let (scene, id) =
            scene::parse_with_revision(&read(path)).unwrap_or_else(|err| panic!("{path}: {err}"));
        assert_eq!(&scene.name, name.rsplit('/').next().unwrap(), "{path}");
        assert_eq!(
            revision,
            &id.to_string(),
            "{path} changed since the evidence was generated: regenerate the page"
        );
    }
}

/// Relative link targets of the markdown: `](target)`, without anchors.
fn relative_links(markdown: &str) -> Vec<String> {
    markdown
        .match_indices("](")
        .filter_map(|(i, m)| {
            let rest = &markdown[i + m.len()..];
            let end = rest.find(')')?;
            let target = rest[..end].split('#').next()?.trim();
            let external = target.is_empty() || target.contains("://");
            (!external).then(|| target.to_owned())
        })
        .collect()
}

/// The inside of block `name` of the page, trimmed.
fn block<'a>(page: &'a str, name: &str) -> &'a str {
    let begin = format!("<!-- generated:begin {name} -->");
    let end = format!("<!-- generated:end {name} -->");
    page.split_once(&begin)
        .and_then(|(_, rest)| rest.split_once(&end))
        .map(|(inside, _)| inside.trim_matches('\n'))
        .unwrap_or_default()
}

/// Value: protects=every image, chart and file the page links to exists, and
/// the generated blocks are filled; fails_when=an image is renamed or not
/// committed, or the page is committed without its evidence;
/// why_new=a broken figure on the evidence page is invisible to every other
/// test; seam=none; no_claim=external links (DOIs, arXiv) resolving.
#[test]
fn page_links_and_blocks_resolve() {
    let page = read(PAGE);
    let base = repo().join("docs");
    let links = relative_links(&page);
    assert!(links.len() > 20, "only {} relative links", links.len());
    for link in links {
        assert!(base.join(&link).exists(), "{PAGE} links to missing {link}");
    }
    for name in diff::page::block_names(&page) {
        assert!(
            !block(&page, &name).trim().is_empty(),
            "block {name} was never generated"
        );
    }
}

// Value: protects=every number, table and sentence in the page's generated blocks is what diff::evidence makes of the committed data.json, so the page states the data's measurements, commit, D18 trees and scene revisions; fails_when=a block is edited by hand, a regeneration commits only the page or only the data, a merge mixes two runs, or a formatter changes without regenerating; why_new=the earlier check compared only the provenance and the scene revisions, not the measured numbers (TODOS.md, cycle-3 red team Q3 A); seam=Evidence::blocks; no_claim=the images, which need a GPU
#[test]
fn page_blocks_are_the_rendering_of_the_data() {
    let page = read(PAGE);
    let blocks = evidence().blocks();
    let mut names: Vec<String> = blocks.iter().map(|(name, _)| name.clone()).collect();
    let mut on_page = diff::page::block_names(&page);
    names.sort();
    on_page.sort();
    assert_eq!(on_page, names, "{PAGE} and {DATA} have different blocks");
    for (name, content) in &blocks {
        assert!(
            block(&page, name) == content.trim_matches('\n'),
            "block {name} of {PAGE} is not the rendering of {DATA}: regenerate the page"
        );
    }
}

// Value: protects=the committed SVG charts and legends are what diff::evidence draws from the committed data, so a chart cannot show other numbers than its tables; fails_when=a chart is edited or left stale, or a chart's drawing code changes without regenerating; why_new=the charts were checked only for existing; seam=Evidence::charts; no_claim=the PNG stills and heatmaps (GPU)
#[test]
fn charts_are_the_rendering_of_the_data() {
    for (name, svg) in evidence().charts() {
        let path = format!("{IMAGES}/{name}");
        assert!(
            read(&path) == svg,
            "{path} is not the rendering of {DATA}: regenerate the page"
        );
    }
}

// Value: protects=the committed numbers meet every claim the page makes (gallery accepted, referee gates, the error atlas's law, the tolerance promise, weak-field and stability verdicts, the sky-radius gate), checked without a GPU; fails_when=a regeneration with failing numbers is committed, or a claim's check is weakened in one place only; why_new=the GPU test asserts these on fresh measurements only; seam=Evidence::failed_claims; no_claim=that another adapter measures the same
#[test]
fn committed_data_meets_its_claims() {
    let failed = evidence().failed_claims();
    assert!(failed.is_empty(), "{failed:#?}");
}

// Value: protects=each claim failed_claims checks fails, with its own message, when its measurement breaks: the gallery's acceptance, every referee and metric-probe gate, the tolerance the pixel size calls for (gallery and atlas scenes), the error atlas's law (gallery, size row, zoom, weak-field and pan scenes), the tolerance promise (size row and atlas scenes), the size rows' choice derived again from their geometry, the timings' tolerance, the photon-ring bands under the bound, class flips and failed rays in every atlas measurement (floor-limited ones included), measurements that are not empty and scenes compared on every pixel, the photon-ring chart's vectors matching its tolerances, the weak-field line and its ray count, frame stability with every frame accepted and at least two frames, and the sky-radius gate on both residuals at D16's three radii; fails_when=one of the checks is dropped, inverted or stops naming what failed (committed_data_meets_its_claims alone passes then, and a break that also trips a neighbouring check would hide it); why_new=the claims are new and are otherwise checked only on passing data, and the first version of this table broke 9 of them and asserted only that something failed; seam=Evidence::failed_claims; no_claim=that the committed numbers are right (the GPU test measures them)
#[test]
fn failed_claims_catch_each_broken_measurement() {
    let good = evidence();
    assert!(good.failed_claims().is_empty());
    fn chosen_point(row: &mut diff::atlas::SizeRow) -> &mut diff::atlas::SweepPoint {
        let chosen = row.choice.tolerance;
        row.sweep
            .iter_mut()
            .find(|p| p.tolerance == chosen)
            .expect("the chosen tolerance is swept")
    }
    type Break = fn(&mut Evidence);
    // (what breaks, a fragment of the failure that names it, the break)
    let breaks: [(&str, &str, Break); 54] = [
        (
            "gallery displacement",
            "black-hole: the GPU column misses the acceptance line",
            |e| e.scenes[1].comparison.judged.displacement_max_px = 0.6,
        ),
        (
            "gallery disk crossing radius",
            "accretion-disk: the GPU column misses the acceptance line",
            |e| {
                let disk = e
                    .scenes
                    .iter_mut()
                    .find(|s| s.name == "accretion-disk")
                    .expect("accretion-disk scene")
                    .comparison
                    .judged
                    .disk
                    .as_mut()
                    .expect("judged disk stats");
                disk.crossing_max_rel = diff::acceptance::DISK_CROSSING_LINE_REL;
            },
        ),
        ("Darwin gate", "Darwin: ", |e| {
            e.referees.darwin[0].rel = 1e-5
        }),
        ("b_c gate", "b_c: ", |e| {
            e.referees.critical_impact_parameter.rel = 1e-3
        }),
        ("Synge gate", "Synge: ", |e| {
            e.referees.synge[0].measured_rad *= 1.0 + 1e-7
        }),
        ("Gyoto gate", "Gyoto: ", |e| {
            e.referees.gyoto.worst_rel.exit_kphi = 1e-6
        }),
        ("Bruneton reference gate", "Bruneton reference: ", |e| {
            e.referees.bruneton.worst_rel_reference = 1e-6
        }),
        ("Bruneton stored gate", "Bruneton stored: ", |e| {
            e.referees.bruneton.worst_abs_stored_rad = 3e-5
        }),
        ("disk crossing gate", "disk crossing radius: ", |e| {
            e.referees.disk_crossing.worst_rel = 1e-6
        }),
        (
            "no disk crossing rays",
            "disk crossing rays: none measured",
            |e| e.referees.disk_crossing.rays = 0,
        ),
        ("metric probe g", "metric probe g: ", |e| {
            e.metric_probe.g = 1e-5
        }),
        ("metric probe g_inv", "metric probe g_inv: ", |e| {
            e.metric_probe.g_inv = 1e-5
        }),
        ("metric probe accel", "metric probe accel: ", |e| {
            e.metric_probe.accel = 1e-5
        }),
        (
            "gallery tolerance",
            "black-hole: rendered at tolerance",
            |e| e.scenes[1].gpu_tolerance /= 2.0,
        ),
        (
            "law in the gallery",
            "black-hole: judged angular error",
            |e| e.scenes[1].comparison.judged.angle_max_rad = 1.0,
        ),
        (
            "law in the size row",
            "black-hole at 1e-6: judged angular error",
            |e| e.atlas.sizes[0].sweep[0].angle_max_rad = 1.0,
        ),
        (
            "law in the zoomed view",
            "photon-ring-zoom: judged angular error",
            |e| e.atlas.photon_ring.zoom.comparison.judged.angle_max_rad = 1.0,
        ),
        (
            "law in a weak-field scene",
            "far-5000: judged angular error",
            |e| e.atlas.weak_field[1].scene.comparison.judged.angle_max_rad = 1.0,
        ),
        (
            "law in a pan frame",
            "pan/frame-3: judged angular error",
            |e| e.atlas.stability.frames[3].comparison.judged.angle_max_rad = 1.0,
        ),
        ("tolerance promise", "black-hole: predicted", |e| {
            chosen_point(&mut e.atlas.sizes[0]).displacement_max_px = 0.6
        }),
        (
            "a size row's recorded choice",
            "sizes/black-hole-960x540: chose tolerance",
            |e| e.atlas.sizes[1].choice.tolerance *= 2.0,
        ),
        (
            "a timing's tolerance",
            "the 1920×1080 timing: timed at tolerance",
            |e| {
                let hd = e.performance.rows.iter_mut();
                hd.filter(|t| (t.width, t.height) == (1920, 1080))
                    .for_each(|t| t.gpu_tolerance *= 2.0)
            },
        ),
        ("no Darwin rays", "Darwin rays: none measured", |e| {
            e.referees.darwin.clear()
        }),
        (
            "a sky radius without rays",
            "sky radius 1000: no rays",
            |e| e.atlas.sky_radius[0].rays = 0,
        ),
        (
            "a photon-ring band over the bound",
            "photon-ring band",
            |e| {
                e.atlas
                    .photon_ring
                    .bins
                    .last_mut()
                    .expect("bands")
                    .max_angle_rad[0] = 1.0
            },
        ),
        (
            "a photon-ring band over the bound in a scene of another mass",
            "photon-ring band 0.3162",
            |e| {
                // The bands are in units of M whatever the mass: the first
                // band wholly outside the mask is still checked.
                e.atlas.photon_ring.mass = 2.0;
                let band = e
                    .atlas
                    .photon_ring
                    .bins
                    .iter_mut()
                    .find(|b| b.d_lo > 0.3)
                    .expect("a band outside the mask");
                band.max_angle_rad[0] = 1.0;
            },
        ),
        (
            "a photon-ring edge error over the bound",
            " edge at ",
            |e| e.atlas.photon_ring.edge_angle_rad[0] = 1.0,
        ),
        ("no Synge radii", "Synge radii: none measured", |e| {
            e.referees.synge.clear()
        }),
        ("no gallery scenes", "gallery scenes: none measured", |e| {
            e.scenes.clear()
        }),
        (
            "no weak-field rows",
            "weak-field rows: none measured",
            |e| e.atlas.weak_field.clear(),
        ),
        (
            "no photon-ring bands",
            "photon-ring bands: none measured",
            |e| e.atlas.photon_ring.bins.clear(),
        ),
        (
            "no Gyoto captured rays",
            "Gyoto captured rays: none measured",
            |e| e.referees.gyoto.captured = 0,
        ),
        (
            "no 960×540 timing",
            "the 960×540 timing: none measured",
            |e| e.performance.rows.retain(|t| t.width != 960),
        ),
        ("no timings", "timings: none measured", |e| {
            e.performance.rows.clear()
        }),
        (
            "a gallery scene with pixels missing",
            "black-hole: 57599 pixels compared of the frame's 57600",
            |e| e.scenes[1].comparison.judged.pixels -= 1,
        ),
        (
            "an atlas scene with pixels missing",
            "far-1000: 0 pixels compared",
            |e| {
                let c = &mut e.atlas.weak_field[0].scene.comparison;
                c.judged.pixels = 0;
                c.critical.pixels = 0;
            },
        ),
        (
            "a photon-ring chart measured at other tolerances",
            "photon ring: measured at",
            |e| {
                e.atlas
                    .photon_ring
                    .edge_angle_rad
                    .pop()
                    .map(drop)
                    .unwrap_or(())
            },
        ),
        (
            "a timing at a size that calls for another tolerance",
            "the 320×1234 timing: timed at tolerance",
            |e| e.performance.rows[0].height = 1234,
        ),
        (
            "the chosen tolerance not swept",
            "the chosen tolerance was not rendered",
            |e| {
                let r = &mut e.atlas.sizes[0];
                let t = r.choice.tolerance;
                r.sweep.retain(|p| p.tolerance != t);
            },
        ),
        (
            "tolerance of an atlas scene",
            "far-1000: rendered at tolerance",
            |e| e.atlas.weak_field[0].scene.gpu_tolerance *= 2.0,
        ),
        (
            "tolerance promise in an atlas scene",
            "pan/frame-0: predicted",
            |e| {
                e.atlas.stability.frames[0]
                    .comparison
                    .judged
                    .displacement_max_px = 0.6
            },
        ),
        (
            "every pan frame accepted",
            "pan/frame-0: frame not accepted",
            |e| {
                e.atlas.stability.frames[0]
                    .comparison
                    .judged
                    .displacement_max_px = 0.6
            },
        ),
        ("weak field", "far-1000: weak-field rays reach", |e| {
            e.atlas.weak_field[0].weak.displacement_max_px = 0.6
        }),
        ("weak field without rays", "(0 rays)", |e| {
            e.atlas.weak_field[0].weak.rays = 0
        }),
        ("frame stability", "frame stability: Stability", |e| {
            e.atlas.stability.stability.unmatched = 1
        }),
        (
            "frames compared and recorded differ",
            "frame stability: 8 frames compared, 9 recorded",
            |e| e.atlas.stability.stability.frames = 8,
        ),
        (
            "a single frame",
            "frame stability: 1 frames compared, 1 recorded",
            |e| {
                e.atlas.stability.frames.truncate(1);
                e.atlas.stability.stability.frames = 1;
            },
        ),
        ("sky radius position", "sky radius 1000: ", |e| {
            e.atlas.sky_radius[0].position_rel = 1e-6
        }),
        ("sky radius direction", "sky radius 10000: ", |e| {
            e.atlas.sky_radius[1].direction_rel = 1e-6
        }),
        ("sky radii", "sky radii [1000.0, 10000.0] measured", |e| {
            e.atlas.sky_radius.pop();
        }),
        (
            "a sky radius measured twice",
            "sky radii [10000.0, 10000.0, 100000.0]",
            |e| e.atlas.sky_radius[0].r_sky = 1e4,
        ),
        (
            "a judged flip in a floor-limited scene",
            "far-5000: 1 judged class flips",
            |e| e.atlas.weak_field[1].scene.comparison.flips.judged = 1,
        ),
        (
            "a failed ray in a floor-limited scene",
            "far-5000: 0 judged class flips, 1 rays failed",
            |e| e.atlas.weak_field[1].scene.comparison.failed = 1,
        ),
        (
            "a judged flip in a size row",
            "black-hole: 1 judged class flips",
            |e| chosen_point(&mut e.atlas.sizes[0]).judged_flips = 1,
        ),
    ];
    for (what, names, broken) in breaks {
        let mut e = good.clone();
        broken(&mut e);
        let failed = e.failed_claims();
        assert!(
            failed.iter().any(|f| f.contains(names)),
            "{what}: no failure contains {names:?}: {failed:#?}"
        );
    }
}

// Value: protects=docs/validation.html is the rendering of the committed docs/validation.md, so a reader of either sees the same evidence; fails_when=the page is edited (by hand or by validation_page) without re-rendering the HTML, or the renderer changes; why_new=the HTML rendering of the page is new; seam=diff::html::page; no_claim=how a browser lays the HTML out
#[test]
fn html_is_the_rendering_of_the_page() {
    let rendered = diff::html::page(&read(PAGE));
    if std::env::var("WARP_SIM_UPDATE_DOCS").as_deref() == Ok("1") {
        std::fs::write(repo().join(PAGE_HTML), &rendered).expect("write the HTML page");
        return;
    }
    assert!(
        read(PAGE_HTML) == rendered,
        "{PAGE_HTML} is not the rendering of {PAGE}: run WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_files"
    );
}

#[test]
fn relative_links_skip_external_and_anchor_only_targets() {
    let md = "[a](x/y.png) [b](https://doi.org/1) [c](#top) [d](../z.md#part)";
    assert_eq!(relative_links(md), ["x/y.png", "../z.md"]);
}

// Value: protects=the committed evidence was generated from the code at HEAD (decision D18: CI recomputes the fingerprint and fails on mismatch), from a clean tree; fails_when=a fingerprinted crate or Cargo.lock changes without regenerating the page, or the page was generated from uncommitted changes; why_new=the other checks compare the page with itself and the scene files, never with the code; seam=none; no_claim=the GPU numbers being reproducible on another adapter
#[test]
fn committed_evidence_matches_the_code() {
    let root = repo();
    // A source tarball has no git metadata to compare with.
    if !root.join(".git").exists() {
        return;
    }
    let now = diff::stamp::fingerprint(&root).expect("fingerprint");
    let recorded = evidence().provenance.fingerprint;
    let regenerate = diff::evidence::REGENERATE;
    assert!(
        !recorded.dirty,
        "{DATA} was generated from uncommitted changes: commit the code, then run {regenerate}"
    );
    assert_eq!(
        recorded.trees.len(),
        now.trees.len(),
        "the fingerprinted paths changed: run {regenerate}"
    );
    for ((path, tree), (recorded_path, recorded_tree)) in now.trees.iter().zip(&recorded.trees) {
        assert_eq!(recorded_path, path);
        assert_eq!(
            recorded_tree, tree,
            "{path} changed since {PAGE} was generated: run {regenerate}"
        );
    }
}
