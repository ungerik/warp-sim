//! Rust/WASM revision-id parity: the exported `scene_revision_id` returns
//! the golden ids of the committed fixtures.
//!
//! Runs natively under `cargo test` and as WASM in Node with
//! `cargo test --target wasm32-unknown-unknown -p web` (the runner is
//! `wasm-bindgen-test-runner`, configured in `.cargo/config.toml`). The WASM
//! run is the parity check: same code, different float and hashing target.

use std::collections::BTreeMap;

use wasm_bindgen_test::wasm_bindgen_test;

const GOLDEN: &str = include_str!("../../../fixtures/scenes/revision-ids.json");

/// Every fixture listed in the golden file, embedded (WASM has no file
/// system).
const FIXTURES: &[(&str, &str)] = &[
    (
        "minkowski.json",
        include_str!("../../../fixtures/scenes/minkowski.json"),
    ),
    (
        "s4-arizona.json",
        include_str!("../../../fixtures/scenes/s4-arizona.json"),
    ),
    (
        "schwarzschild-default.json",
        include_str!("../../../fixtures/scenes/schwarzschild-default.json"),
    ),
    (
        "schwarzschild-tiny.json",
        include_str!("../../../fixtures/scenes/schwarzschild-tiny.json"),
    ),
    (
        "warp-bubble.json",
        include_str!("../../../fixtures/scenes/warp-bubble.json"),
    ),
];

#[wasm_bindgen_test(unsupported = test)]
fn fixture_ids_match_the_golden_ids() {
    let golden: BTreeMap<String, String> =
        serde_json::from_str(GOLDEN).expect("golden file parses");
    let embedded: Vec<&str> = FIXTURES.iter().map(|(name, _)| *name).collect();
    let listed: Vec<&str> = golden.keys().map(String::as_str).collect();
    assert_eq!(
        embedded, listed,
        "embed every fixture of the golden file here"
    );
    for (name, json) in FIXTURES {
        let id = match web::scene_revision_id(json) {
            Ok(id) => id,
            Err(_) => panic!("{name}: rejected"),
        };
        assert_eq!(id, golden[*name], "{name}");
    }
}

/// Only under WASM: constructing the `JsError` calls into JavaScript.
#[wasm_bindgen_test]
fn rejected_scene_throws() {
    let (_, text) = FIXTURES
        .iter()
        .find(|(name, _)| *name == "schwarzschild-default.json")
        .expect("fixture present");
    let json = text.replace("\"mass\": 1.0", "\"mass\": -1.0");
    assert_ne!(json, *text, "the edit must change the scene");
    assert!(web::scene_revision_id(&json).is_err());
}
