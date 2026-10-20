//! The committed evidence of `docs/validation.md` stays consistent (runs in
//! CI, no GPU): every scene file is still a valid scene and is the one the
//! evidence was rendered from, every generated block has been filled, every
//! image and relative link on the page resolves, and `docs/validation.html`
//! is the page's current rendering. The GPU-side numbers are checked by
//! `validation_page.rs` (local, `WARP_GPU_TESTS=1`).
//!
//! After editing the page's prose, re-render the HTML without a GPU:
//!
//! ```sh
//! WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_files
//! ```

use std::path::{Path, PathBuf};

use serde_json::Value;

const PAGE: &str = "docs/validation.md";
const PAGE_HTML: &str = "docs/validation.html";
const DATA: &str = "docs/validation/data.json";
const SCENES: &str = "docs/validation/scenes";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_else(|err| panic!("{path}: {err}"))
}

/// (name, repository path) of every committed scene file, by name.
fn scenes() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(repo().join(SCENES))
        .expect("the scenes directory")
        .map(|entry| entry.expect("a directory entry").path())
        // Only scene files: not a Finder .DS_Store or an editor's swap file.
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .map(|path| {
            let name = path
                .file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            (name.clone(), format!("{SCENES}/{name}.json"))
        })
        .collect();
    out.sort();
    out
}

/// Value: protects=the committed scene files parse under the current schema
/// and are the files the committed evidence came from; fails_when=a schema
/// change invalidates them or a scene is edited without regenerating;
/// why_new=nothing in CI reads docs/validation; seam=none;
/// no_claim=the GPU numbers themselves (local only).
#[test]
fn scene_files_are_valid_and_match_the_evidence() {
    let data: Value = serde_json::from_str(&read(DATA)).expect("data.json parses");
    let files = scenes();
    assert!(files.len() >= 4, "only {} scene files", files.len());
    // Every scene in the data has its file, and every file its data.
    let mut in_data: Vec<&String> = data
        .as_object()
        .expect("an object")
        .iter()
        .filter(|(_, v)| v.get("comparison").is_some())
        .map(|(k, _)| k)
        .collect();
    in_data.sort();
    let names: Vec<&String> = files.iter().map(|(name, _)| name).collect();
    assert_eq!(in_data, names, "{DATA} and {SCENES} list different scenes");
    for (name, path) in &files {
        let (scene, revision) =
            scene::parse_with_revision(&read(path)).unwrap_or_else(|err| panic!("{path}: {err}"));
        assert_eq!(&scene.name, name, "{path}");
        assert_eq!(
            data[name.as_str()]["revision"].as_str(),
            Some(revision.to_string().as_str()),
            "{path} changed since the evidence was generated: regenerate the page"
        );
        assert!(
            data[name.as_str()]["comparison"]["judged"]["pixels"].is_u64(),
            "{name}: no comparison in {DATA}"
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
        let begin = format!("<!-- generated:begin {name} -->");
        let end = format!("<!-- generated:end {name} -->");
        let inside = page
            .split_once(&begin)
            .and_then(|(_, rest)| rest.split_once(&end))
            .map(|(inside, _)| inside.trim())
            .unwrap_or_default();
        assert!(!inside.is_empty(), "block {name} was never generated");
    }
}

// Value: protects=docs/validation.md and docs/validation/data.json come from one generation run, so the page states the committed data's commit, D18 trees and scene revisions; fails_when=after a regeneration only one of the two is committed, or a merge takes each from a different side; why_new=the other checks compare the scene files with data.json and the page with the file system, never the page with data.json, and validation_page reads neither unless it rewrites them; seam=none; no_claim=the images coming from that run, or two runs on one commit and day
#[test]
fn page_and_data_come_from_one_run() {
    let page = read(PAGE);
    let data: Value = serde_json::from_str(&read(DATA)).expect("data.json parses");
    let provenance = &data["provenance"];
    let commit = provenance["fingerprint"]["commit"]
        .as_str()
        .expect("a commit");
    let date = provenance["date"].as_str().expect("a date");
    let stamp = format!(
        "Generated on {date} from commit [`{}`]({}/commit/{commit})",
        &commit[..12],
        diff::html::REPOSITORY
    );
    assert!(page.contains(&stamp), "{PAGE} does not say `{stamp}`");
    let trees = provenance["fingerprint"]["trees"]
        .as_array()
        .expect("trees");
    assert_eq!(trees.len(), diff::stamp::FINGERPRINT_PATHS.len());
    for tree in trees {
        let row = format!(
            "| `{}` | `{}` |",
            tree[0].as_str().unwrap(),
            tree[1].as_str().unwrap()
        );
        assert!(page.contains(&row), "{PAGE} has no fingerprint row `{row}`");
    }
    for (name, _) in scenes() {
        let revision = data[name.as_str()]["revision"]
            .as_str()
            .expect("a revision");
        let cited = format!("revision `{}`", &revision[..12]);
        assert!(
            page.contains(&cited),
            "{name}: {PAGE} does not cite {cited}"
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
    let data: Value = serde_json::from_str(&read(DATA)).expect("data.json parses");
    let recorded = &data["provenance"]["fingerprint"];
    let regenerate =
        "WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page";
    assert_eq!(
        recorded["dirty"], false,
        "{DATA} was generated from uncommitted changes: commit the code, then run {regenerate}"
    );
    let trees = recorded["trees"].as_array().expect("trees");
    assert_eq!(
        trees.len(),
        now.trees.len(),
        "the fingerprinted paths changed: run {regenerate}"
    );
    for ((path, tree), recorded) in now.trees.iter().zip(trees) {
        assert_eq!(recorded[0], path.as_str());
        assert_eq!(
            recorded[1],
            tree.as_str(),
            "{path} changed since {PAGE} was generated: run {regenerate}"
        );
    }
}
