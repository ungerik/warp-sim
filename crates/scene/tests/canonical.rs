//! Canonical form: what the revision id is invariant under, and what it is
//! not.

mod common;

use common::{default_text, default_value, fixture, with};
use serde_json::{Value, json};

fn id(json: &str) -> scene::RevisionId {
    match scene::revision_id(json) {
        Ok(id) => id,
        Err(err) => panic!("{err}"),
    }
}

fn canonical(json: &str) -> String {
    match scene::canonical_json(json) {
        Ok(text) => text,
        Err(err) => panic!("{err}"),
    }
}

/// Writes `value` with every object's keys in reverse sorted order (the
/// opposite of the canonical order) and generous whitespace.
fn reversed(value: &Value) -> String {
    match value {
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort();
            keys.reverse();
            let body: Vec<String> = keys
                .into_iter()
                .map(|k| {
                    format!(
                        "\n  {} :  {}",
                        serde_json::to_string(k).unwrap(),
                        reversed(&fields[k])
                    )
                })
                .collect();
            format!("{{{}\n}}", body.join(" ,"))
        }
        Value::Array(items) => {
            let body: Vec<String> = items.iter().map(reversed).collect();
            format!("[ {} ]", body.join(" , "))
        }
        other => serde_json::to_string(other).unwrap(),
    }
}

#[test]
fn canonical_text_of_the_default_scene() {
    assert_eq!(
        canonical(&default_text()),
        concat!(
            r#"{"camera":{"height":180,"look_at":[0.0,0.0,0.0],"model":"pinhole","#,
            r#""position":[0.0,-30.0,0.0],"time":0.0,"up":[0.0,0.0,1.0],"#,
            r#""vertical_fov_deg":60.0,"width":320},"#,
            r#""entities":[{"id":"bh","kind":"black_hole","mass":1.0,"position":[0.0,0.0,0.0],"spin":0.0}],"#,
            r#""name":"schwarzschild-default","#,
            r#""oracle":{"atol":1e-12,"capture_delta":0.01,"max_steps":1000000,"null_tolerance":1e-9,"rtol":1e-12},"#,
            r#""schema_version":1,"sky":{"pattern":"numbered_grid","r_sky":10000.0}}"#,
        )
    );
}

#[test]
fn key_order_and_whitespace_do_not_change_the_id() {
    let original = default_text();
    let reordered = reversed(&default_value());
    assert_ne!(original, reordered);
    assert_eq!(id(&original), id(&reordered));
    let compact = serde_json::to_string(&default_value()).unwrap();
    assert_eq!(id(&original), id(&compact));
}

#[test]
fn float_spelling_does_not_change_the_id() {
    let reference = id(&default_text());
    let spellings = [
        with(|v| v["entities"][0]["mass"] = json!(1)),
        with(|v| v["camera"]["position"] = json!([0, -30, 0])),
        with(|v| v["camera"]["vertical_fov_deg"] = json!(60)),
        with(|v| v["sky"]["r_sky"] = json!(10000)),
        default_text().replace(r#""r_sky": 10000.0"#, r#""r_sky": 1e4"#),
        default_text().replace(r#""r_sky": 10000.0"#, r#""r_sky": 1.0E+4"#),
        default_text().replace(r#""rtol": 1e-12"#, r#""rtol": 0.000000000001"#),
        default_text().replace(r#""rtol": 1e-12"#, r#""rtol": 1.000e-12"#),
        default_text().replace(r#""capture_delta": 0.01"#, r#""capture_delta": 1e-2"#),
    ];
    for spelling in &spellings {
        assert_ne!(spelling, &default_text());
        assert_eq!(id(spelling), reference, "{spelling}");
    }
}

#[test]
fn negative_zero_is_zero() {
    let json = with(|v| {
        v["camera"]["position"][0] = json!(-0.0);
        v["camera"]["time"] = json!(-0.0);
    });
    assert!(json.contains("-0.0"));
    assert_eq!(id(&json), id(&default_text()));
    // The parsed scene is the canonical one: the sign is gone.
    let scene = scene::parse(&json).unwrap();
    assert_eq!(scene.camera.position[0].to_bits(), 0.0f64.to_bits());
    assert_eq!(scene.camera.time.to_bits(), 0.0f64.to_bits());
}

#[test]
fn omitted_defaults_equal_explicit_defaults() {
    let reference = id(&default_text());
    let omitted = with(|v| {
        let root = v.as_object_mut().unwrap();
        root.remove("sky");
        root.remove("oracle");
    });
    assert_eq!(id(&omitted), reference);
    let partial = with(|v| {
        v["sky"] = json!({});
        v["oracle"] = json!({"rtol": 1e-12});
    });
    assert_eq!(id(&partial), reference);

    let unnamed = with(|v| {
        v.as_object_mut().unwrap().remove("name");
    });
    assert_eq!(id(&unnamed), id(&with(|v| v["name"] = json!(""))));
    let no_id = with(|v| {
        v["entities"][0].as_object_mut().unwrap().remove("id");
    });
    assert_eq!(
        id(&no_id),
        id(&with(|v| v["entities"][0]["id"] = json!(null)))
    );
}

#[test]
fn every_value_change_changes_the_id() {
    let reference = id(&default_text());
    let edits: Vec<String> = vec![
        with(|v| v["name"] = json!("renamed")),
        with(|v| v["entities"][0]["mass"] = json!(1.0000000000000002)),
        with(|v| v["entities"][0]["id"] = json!("bh2")),
        with(|v| {
            v["entities"][0].as_object_mut().unwrap().remove("id");
        }),
        with(|v| v["entities"] = json!([])),
        with(|v| v["camera"]["time"] = json!(1.0)),
        with(|v| v["camera"]["width"] = json!(321)),
        with(|v| v["camera"]["up"] = json!([0.0, 0.0, 2.0])),
        with(|v| v["sky"]["r_sky"] = json!(1000.0)),
        with(|v| v["oracle"]["max_steps"] = json!(999_999)),
        with(|v| v["oracle"]["null_tolerance"] = json!(1e-8)),
    ];
    for edit in &edits {
        assert_ne!(id(edit), reference, "{edit}");
    }
}

#[test]
fn canonical_form_is_a_fixed_point() {
    for name in ["schwarzschild-default.json", "minkowski.json"] {
        let once = canonical(&fixture(name));
        assert_eq!(canonical(&once), once, "{name}");
        assert_eq!(
            scene::parse(&once).unwrap(),
            scene::parse(&fixture(name)).unwrap()
        );
        assert_eq!(id(&once), id(&fixture(name)));
    }
}

#[test]
fn strings_are_canonicalised() {
    let json = with(|v| v["name"] = json!("Schwarzschild \"M = 1\"\tà la Darwin"));
    let text = canonical(&json);
    assert!(
        text.contains(r#""name":"Schwarzschild \"M = 1\"\tà la Darwin""#),
        "{text}"
    );
    // A JSON \u escape and the raw character are the same string.
    let escaped = default_text().replace("schwarzschild-default", "\\u0073chwarzschild-default");
    assert_eq!(id(&escaped), id(&default_text()));
}
