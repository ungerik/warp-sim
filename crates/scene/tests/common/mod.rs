//! Helpers shared by the scene integration tests.

#![allow(dead_code)]

use std::path::PathBuf;

use scene::Issue;
use serde_json::Value;

/// `fixtures/scenes/` at the repository root.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/scenes")
}

/// The text of a committed fixture scene.
pub fn fixture(name: &str) -> String {
    let path = fixtures_dir().join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The default Schwarzschild fixture as text.
pub fn default_text() -> String {
    fixture("schwarzschild-default.json")
}

/// The default Schwarzschild fixture as a JSON value.
pub fn default_value() -> Value {
    serde_json::from_str(&default_text()).expect("fixture is valid JSON")
}

/// The default fixture with `edit` applied, as JSON text.
pub fn with(edit: impl FnOnce(&mut Value)) -> String {
    let mut value = default_value();
    edit(&mut value);
    serde_json::to_string(&value).expect("serialisable")
}

/// The issues a rejected scene reports.
pub fn issues(json: &str) -> Vec<Issue> {
    match scene::parse(json) {
        Ok(scene) => panic!("scene should be rejected, parsed as {scene:?}"),
        Err(err) => err.issues().to_vec(),
    }
}

/// Asserts that `json` is rejected with exactly one issue, at `path`, whose
/// message contains `fragment`.
pub fn assert_only_issue(json: &str, path: &str, fragment: &str) {
    let found = issues(json);
    assert_eq!(found.len(), 1, "expected one issue, got {found:#?}");
    assert_eq!(found[0].path, path, "{found:#?}");
    assert!(
        found[0].message.contains(fragment),
        "message {:?} lacks {fragment:?}",
        found[0].message
    );
}

/// Asserts that `json` is rejected with (at least) an issue at `path` whose
/// message contains `fragment`.
pub fn assert_has_issue(json: &str, path: &str, fragment: &str) {
    let found = issues(json);
    assert!(
        found
            .iter()
            .any(|i| i.path == path && i.message.contains(fragment)),
        "no issue at {path:?} containing {fragment:?} in {found:#?}"
    );
}
