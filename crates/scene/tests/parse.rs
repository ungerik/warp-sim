//! Parse-stage rejections: JSON syntax, non-finite numbers, unknown fields,
//! schema version, entity kinds and types, each with its path.

mod common;

use common::{assert_has_issue, assert_only_issue, default_text, issues, with};
use serde_json::json;

/// Replaces the first occurrence of `from` in the default fixture text.
fn text_with(from: &str, to: &str) -> String {
    let text = default_text();
    assert!(text.contains(from), "fixture lacks {from:?}");
    text.replacen(from, to, 1)
}

#[test]
fn nan_literal_is_rejected_with_its_path() {
    assert_only_issue(
        &text_with(r#""time": 0.0"#, r#""time": NaN"#),
        "camera.time",
        "expected value",
    );
}

#[test]
fn infinity_literals_are_rejected_with_their_path() {
    assert_only_issue(
        &text_with(
            r#""vertical_fov_deg": 60.0"#,
            r#""vertical_fov_deg": Infinity"#,
        ),
        "camera.vertical_fov_deg",
        "expected value",
    );
    assert_only_issue(
        &text_with(r#""r_sky": 10000.0"#, r#""r_sky": -Infinity"#),
        "sky.r_sky",
        "invalid number",
    );
}

#[test]
fn out_of_range_literal_is_rejected_with_its_path() {
    // 1e999 overflows f64; serde_json refuses it instead of producing inf.
    // Syntax errors are found before entities are read, so the path has no
    // entity id.
    assert_only_issue(
        &text_with(r#""mass": 1.0"#, r#""mass": 1e999"#),
        "entities[0].mass",
        "number out of range",
    );
    assert_only_issue(
        &text_with(r#""rtol": 1e-12"#, r#""rtol": -1e999"#),
        "oracle.rtol",
        "number out of range",
    );
}

#[test]
fn invalid_json_is_rejected_with_line_and_column() {
    let found = issues(&text_with(r#""height": 180"#, r#""height": 180,"#));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].message.contains("line"), "{found:#?}");
}

#[test]
fn duplicate_keys_are_rejected() {
    let found = issues(&text_with(
        r#""time": 0.0,"#,
        r#""time": 0.0, "time": 1.0,"#,
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].path.starts_with("camera"), "{found:#?}");
    assert!(
        found[0].message.contains("duplicate key `time`"),
        "{found:#?}"
    );
}

#[test]
fn unknown_fields_are_rejected_at_every_level() {
    assert_only_issue(
        &with(|v| v["colour"] = json!("red")),
        "colour",
        "unknown field `colour`",
    );
    assert_only_issue(
        &with(|v| v["camera"]["focus"] = json!(1.0)),
        "camera.focus",
        "unknown field `focus`",
    );
    assert_only_issue(
        &with(|v| v["entities"][0]["charge"] = json!(0.5)),
        "entities[0] (bh).charge",
        "unknown field `charge`",
    );
    assert_only_issue(
        &with(|v| v["sky"]["stars"] = json!(true)),
        "sky.stars",
        "unknown field `stars`",
    );
    assert_only_issue(
        &with(|v| v["oracle"]["order"] = json!(8)),
        "oracle.order",
        "unknown field `order`",
    );
}

#[test]
fn wrong_schema_version_is_rejected_alone() {
    // A different version means the rest would be read under the wrong
    // rules, so nothing else is reported (here: also an unknown field).
    let json = with(|v| {
        v["schema_version"] = json!(2);
        v["colour"] = json!("red");
    });
    assert_only_issue(&json, "schema_version", "unsupported schema_version 2");
    assert_only_issue(
        &with(|v| v["schema_version"] = json!("1")),
        "schema_version",
        "unsupported schema_version \"1\"",
    );
    assert_only_issue(
        &with(|v| v["schema_version"] = json!(1.0)),
        "schema_version",
        "unsupported schema_version 1.0",
    );
    assert_only_issue(
        &with(|v| {
            v.as_object_mut().unwrap().remove("schema_version");
        }),
        "schema_version",
        "missing field `schema_version`",
    );
}

#[test]
fn unknown_entity_kind_names_the_path_and_known_kinds() {
    let json = with(|v| v["entities"][0]["kind"] = json!("white_hole"));
    assert_only_issue(
        &json,
        "entities[0] (bh).kind",
        "unknown entity kind `white_hole`",
    );
    assert_only_issue(&json, "entities[0] (bh).kind", "known kinds: `black_hole`");

    let json = with(|v| {
        v["entities"][0].as_object_mut().unwrap().remove("id");
        v["entities"][0]["kind"] = json!("cosmic_string");
    });
    assert_only_issue(
        &json,
        "entities[0].kind",
        "unknown entity kind `cosmic_string`",
    );
}

#[test]
fn malformed_entities_are_rejected() {
    assert_only_issue(
        &with(|v| {
            v["entities"][0].as_object_mut().unwrap().remove("kind");
        }),
        "entities[0] (bh)",
        "missing field `kind`",
    );
    assert_only_issue(
        &with(|v| v["entities"][0]["kind"] = json!(3)),
        "entities[0] (bh).kind",
        "expected a string",
    );
    assert_only_issue(
        &with(|v| v["entities"] = json!([42])),
        "entities[0]",
        "expected an object",
    );
    assert_only_issue(
        &with(|v| v["entities"] = json!({})),
        "entities",
        "expected an array",
    );
    assert_only_issue(
        &with(|v| {
            v["entities"][0].as_object_mut().unwrap().remove("mass");
        }),
        "entities[0] (bh)",
        "missing field `mass`",
    );
    assert_only_issue(
        &with(|v| v["entities"][0]["position"] = json!([0.0, 0.0])),
        "entities[0] (bh).position",
        "invalid length 2",
    );
}

#[test]
fn wrong_types_are_rejected_with_their_path() {
    assert_only_issue(
        &with(|v| v["camera"]["width"] = json!("320")),
        "camera.width",
        "invalid type",
    );
    assert_only_issue(
        &with(|v| v["camera"]["width"] = json!(320.5)),
        "camera.width",
        "invalid type",
    );
    assert_only_issue(
        &with(|v| v["camera"]["width"] = json!(-1)),
        "camera.width",
        "invalid value",
    );
    assert_only_issue(
        &with(|v| v["entities"][0]["mass"] = json!("1")),
        "entities[0] (bh).mass",
        "invalid type",
    );
    assert_only_issue(
        &with(|v| v["camera"]["position"][1] = json!(null)),
        "camera.position[1]",
        "invalid type",
    );
    assert_only_issue(
        &with(|v| v["camera"]["model"] = json!("fisheye")),
        "camera.model",
        "unknown variant `fisheye`",
    );
    assert_only_issue(
        &with(|v| v["sky"]["pattern"] = json!("milky_way")),
        "sky.pattern",
        "unknown variant `milky_way`",
    );
    assert_only_issue(&with(|v| v["name"] = json!(7)), "name", "invalid type");
}

#[test]
fn null_is_not_an_omitted_block() {
    assert_only_issue(
        &with(|v| v["sky"] = json!(null)),
        "sky",
        "invalid type: null",
    );
    assert_only_issue(
        &with(|v| v["oracle"] = json!(null)),
        "oracle",
        "invalid type: null",
    );
}

#[test]
fn missing_required_fields_are_named() {
    assert_only_issue(
        &with(|v| {
            v.as_object_mut().unwrap().remove("camera");
        }),
        "camera",
        "missing field `camera`",
    );
    assert_only_issue(
        &with(|v| {
            v["camera"].as_object_mut().unwrap().remove("time");
        }),
        "camera",
        "missing field `time`",
    );
    assert_only_issue(
        &with(|v| {
            v.as_object_mut().unwrap().remove("entities");
        }),
        "entities",
        "missing field `entities`",
    );
}

#[test]
fn errors_in_separate_blocks_are_all_reported() {
    let json = with(|v| {
        v["entities"][0]["kind"] = json!("white_hole");
        v["camera"]["focus"] = json!(1.0);
        v["oracle"]["order"] = json!(8);
        v["colour"] = json!("red");
    });
    let found = issues(&json);
    let paths: Vec<&str> = found.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "colour",
            "entities[0] (bh).kind",
            "camera.focus",
            "oracle.order"
        ],
        "{found:#?}"
    );
}

#[test]
fn parse_errors_and_validation_errors_are_reported_together() {
    // The camera fails to parse; the black hole parses and fails validation.
    let json = with(|v| {
        v["camera"]["focus"] = json!(1.0);
        v["entities"][0]["mass"] = json!(-1.0);
    });
    assert_has_issue(&json, "camera.focus", "unknown field");
    assert_has_issue(&json, "entities[0] (bh).mass", "must be finite and > 0");
}

#[test]
fn non_object_documents_are_rejected() {
    assert_only_issue("[]", "(root)", "expected a JSON object");
    assert_only_issue("", "(root)", "EOF");
    assert_only_issue("{} {}", "(root)", "trailing characters");
}

/// The showcase's star sky is a pattern of its own: it parses, and a scene
/// that differs only in its sky is another revision.
#[test]
fn star_sky_is_accepted_as_its_own_revision() {
    let stars = with(|v| v["sky"]["pattern"] = json!("stars"));
    let scene = scene::parse(&stars).expect("stars is a sky pattern");
    assert_eq!(scene.sky.pattern, scene::SkyPattern::Stars);
    assert_ne!(
        scene::revision_id(&stars).unwrap(),
        scene::revision_id(&default_text()).unwrap()
    );
}

/// A picture sky names its picture by hash inside the pattern, so the
/// picture is part of the revision id, while scenes without one keep the
/// canonical form (and so the ids) they had before the picture sky existed.
#[test]
fn a_picture_sky_is_a_pattern_value_and_its_hash_is_in_the_revision() {
    let picture = |asset: &str, projection: &str| {
        with(|v| {
            v["sky"]["pattern"] = json!({"image": {"asset": asset, "projection": projection}});
        })
    };
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let scene = scene::parse(&picture(&a, "panorama")).expect("a picture is a sky pattern");
    assert_eq!(
        scene.sky.pattern,
        scene::SkyPattern::Image(scene::SkyImage {
            asset: a.clone(),
            projection: scene::SkyProjection::Panorama,
        })
    );
    let id = |text: &str| scene::revision_id(text).unwrap();
    assert_ne!(id(&picture(&a, "panorama")), id(&picture(&b, "panorama")));
    assert_ne!(id(&picture(&a, "panorama")), id(&picture(&a, "mirrored")));
    // The canonical form of a scene without a picture has no trace of it.
    let canonical = scene::canonical_json(&default_text()).unwrap();
    assert!(
        canonical.contains(r#""pattern":"numbered_grid""#),
        "{canonical}"
    );
    assert!(!canonical.contains("image"), "{canonical}");

    assert_only_issue(
        &picture("XYZ", "panorama"),
        "sky.pattern.image.asset",
        "BLAKE3",
    );
    assert!(scene::parse(&picture(&a, "fisheye")).is_err());
    assert!(
        scene::parse(&with(
            |v| v["sky"]["pattern"] = json!({"image": {"asset": a}})
        ))
        .is_err(),
        "the projection is required"
    );
}
