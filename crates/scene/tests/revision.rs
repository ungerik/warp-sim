//! Golden revision ids of the committed fixture scenes.
//!
//! `fixtures/scenes/revision-ids.json` maps every fixture file name to its
//! id. A failure here means the canonical form changed (a serde, ryu or
//! schema change), which changes the id of every published figure: fix the
//! cause, or bump `schema_version` and regenerate the golden file on purpose.

mod common;

use std::collections::BTreeMap;

use common::{fixture, fixtures_dir};

const GOLDEN: &str = "revision-ids.json";

#[test]
fn fixture_ids_match_the_golden_file() {
    let golden: BTreeMap<String, String> =
        serde_json::from_str(&fixture(GOLDEN)).expect("golden file is a JSON object of strings");

    let mut computed = BTreeMap::new();
    for entry in std::fs::read_dir(fixtures_dir()).expect("fixtures/scenes exists") {
        let name = entry.expect("readable directory entry").file_name();
        let name = name.to_string_lossy().into_owned();
        if !name.ends_with(".json") || name == GOLDEN {
            continue;
        }
        let id = match scene::revision_id(&fixture(&name)) {
            Ok(id) => id,
            Err(err) => panic!("{name}: {err}"),
        };
        computed.insert(name, id.to_string());
    }

    assert_eq!(
        computed,
        golden,
        "computed ids differ from {GOLDEN}; computed:\n{}",
        serde_json::to_string_pretty(&computed).unwrap()
    );
}

#[test]
fn golden_ids_parse_as_revision_ids() {
    let golden: BTreeMap<String, String> = serde_json::from_str(&fixture(GOLDEN)).unwrap();
    assert!(!golden.is_empty());
    for (name, hex) in golden {
        let id: scene::RevisionId = hex.parse().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(id.to_string(), hex);
    }
}

/// The one-pass entry point the CLI uses gives the scene `parse` gives and
/// the id `revision_id` (the editor's) gives.
#[test]
fn parse_with_revision_is_parse_and_revision_id() {
    let golden: BTreeMap<String, String> = serde_json::from_str(&fixture(GOLDEN)).unwrap();
    for name in golden.keys() {
        let text = fixture(name);
        let (scene, id) = scene::parse_with_revision(&text).unwrap();
        assert_eq!(scene, scene::parse(&text).unwrap(), "{name}");
        assert_eq!(id, scene::revision_id(&text).unwrap(), "{name}");
        assert_eq!(id.to_string(), golden[name], "{name}");
    }
}
