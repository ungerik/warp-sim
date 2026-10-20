//! The committed evidence of `docs/validation.md` stays consistent (runs in
//! CI, no GPU): every scene file is still a valid scene and is the one the
//! evidence was rendered from, every generated block has been filled, and
//! every image and relative link on the page resolves. The GPU-side numbers
//! are checked by `validation_page.rs` (local, `WARP_GPU_TESTS=1`).

use std::path::{Path, PathBuf};

use serde_json::Value;

const PAGE: &str = "docs/validation.md";
const DATA: &str = "docs/validation/data.json";
/// The gallery, in page order; `validation_page.rs` writes these files.
const SCENES: [(&str, &str); 4] = [
    ("flat", "docs/validation/scenes/flat.json"),
    ("black-hole", "docs/validation/scenes/black-hole.json"),
    ("photon-sphere", "docs/validation/scenes/photon-sphere.json"),
    ("near-horizon", "docs/validation/scenes/near-horizon.json"),
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_else(|err| panic!("{path}: {err}"))
}

/// Value: protects=the committed scene files parse under the current schema
/// and are the files the committed evidence came from; fails_when=a schema
/// change invalidates them or a scene is edited without regenerating;
/// why_new=nothing in CI reads docs/validation; seam=none;
/// no_claim=the GPU numbers themselves (local only).
#[test]
fn scene_files_are_valid_and_match_the_evidence() {
    let data: Value = serde_json::from_str(&read(DATA)).expect("data.json parses");
    for (name, path) in SCENES {
        let (scene, revision) =
            scene::parse_with_revision(&read(path)).unwrap_or_else(|err| panic!("{path}: {err}"));
        assert_eq!(scene.name, name, "{path}");
        assert_eq!(
            data[name]["revision"].as_str(),
            Some(revision.to_string().as_str()),
            "{path} changed since the evidence was generated: regenerate the page"
        );
        assert!(
            data[name]["comparison"]["judged"]["pixels"].is_u64(),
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
        "Generated on {date} from commit [`{}`](https://github.com/ungerik/warp-sim/commit/{commit})",
        &commit[..12]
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
    for (name, _) in SCENES {
        let revision = data[name]["revision"].as_str().expect("a revision");
        let cited = format!("revision `{}`", &revision[..12]);
        assert!(
            page.contains(&cited),
            "{name}: {PAGE} does not cite {cited}"
        );
    }
}

#[test]
fn relative_links_skip_external_and_anchor_only_targets() {
    let md = "[a](x/y.png) [b](https://doi.org/1) [c](#top) [d](../z.md#part)";
    assert_eq!(relative_links(md), ["x/y.png", "../z.md"]);
}
