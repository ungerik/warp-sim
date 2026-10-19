//! Validation rules: one failing case per rule (and the boundary values
//! that pass), every failure reported with its path.

mod common;

use common::{assert_has_issue, assert_only_issue, fixture, issues, with};
use serde_json::json;

#[test]
fn committed_fixtures_are_valid() {
    for name in ["schwarzschild-default.json", "minkowski.json"] {
        if let Err(err) = scene::parse(&fixture(name)) {
            panic!("{name}: {err}");
        }
    }
}

#[test]
fn entity_id_must_not_be_empty() {
    assert_only_issue(
        &with(|v| v["entities"][0]["id"] = json!("")),
        "entities[0].id",
        "must not be empty",
    );
}

#[test]
fn entity_ids_must_be_unique() {
    let json = with(|v| {
        let bh = v["entities"][0].clone();
        v["entities"].as_array_mut().unwrap().push(bh);
    });
    assert_has_issue(
        &json,
        "entities[1] (bh).id",
        "duplicate id `bh`, already used by entities[0]",
    );
}

#[test]
fn at_most_one_black_hole() {
    let json = with(|v| {
        let mut second = v["entities"][0].clone();
        second["id"] = json!("bh2");
        v["entities"].as_array_mut().unwrap().push(second);
    });
    assert_only_issue(
        &json,
        "entities[1] (bh2)",
        "at most one black_hole per scene in milestone 1, already have entities[0] (bh)",
    );
}

#[test]
fn black_hole_mass_must_be_positive() {
    for mass in [0.0, -1.0] {
        assert_only_issue(
            &with(|v| v["entities"][0]["mass"] = json!(mass)),
            "entities[0] (bh).mass",
            "must be finite and > 0",
        );
    }
}

/// Lengths far below 1 are fine (the integrator scales with the scene) down
/// to scene::MIN_LENGTH, below which squared coordinates underflow in f32.
#[test]
fn lengths_must_not_underflow() {
    let scaled = |s: f64| {
        with(|v| {
            v["entities"][0]["mass"] = json!(s);
            v["camera"]["position"] = json!([0.0, -30.0 * s, 0.0]);
            v["sky"]["r_sky"] = json!(1e4 * s);
        })
    };
    assert!(scene::parse(&scaled(scene::MIN_LENGTH)).is_ok());
    let found = issues(&scaled(1e-21));
    let paths: Vec<&str> = found.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(paths, ["entities[0] (bh).mass", "sky.r_sky"], "{found:#?}");
    assert!(
        found
            .iter()
            .all(|i| i.message.contains("must be at least 1e-16")),
        "{found:#?}"
    );
}

#[test]
fn black_hole_spin_must_be_zero() {
    assert_only_issue(
        &with(|v| v["entities"][0]["spin"] = json!(0.5)),
        "entities[0] (bh).spin",
        "must be 0 in milestone 1",
    );
    // −0.0 is zero.
    assert!(scene::parse(&with(|v| v["entities"][0]["spin"] = json!(-0.0))).is_ok());
}

#[test]
fn black_hole_must_sit_at_the_origin() {
    assert_only_issue(
        &with(|v| v["entities"][0]["position"] = json!([1.0, 0.0, 0.0])),
        "entities[0] (bh).position",
        "must be the origin",
    );
}

#[test]
fn vertical_fov_must_be_in_open_interval() {
    for fov in [0.0, -10.0, 180.0, 200.0] {
        assert_only_issue(
            &with(|v| v["camera"]["vertical_fov_deg"] = json!(fov)),
            "camera.vertical_fov_deg",
            "must be in (0, 180)",
        );
    }
}

#[test]
fn image_size_must_be_in_range() {
    assert_only_issue(
        &with(|v| v["camera"]["width"] = json!(0)),
        "camera.width",
        "must be in 1..=16384",
    );
    assert_only_issue(
        &with(|v| v["camera"]["width"] = json!(16385)),
        "camera.width",
        "must be in 1..=16384",
    );
    assert_only_issue(
        &with(|v| v["camera"]["height"] = json!(0)),
        "camera.height",
        "must be in 1..=16384",
    );
}

#[test]
fn look_at_must_differ_from_position() {
    assert_only_issue(
        &with(|v| v["camera"]["look_at"] = json!([0.0, -30.0, 0.0])),
        "camera.look_at",
        "must differ from camera.position",
    );
}

#[test]
fn up_must_not_be_parallel_to_the_view_direction() {
    // The view direction of the fixture is +y.
    for up in [json!([0.0, 1.0, 0.0]), json!([0.0, -2.0, 0.0])] {
        assert_only_issue(
            &with(|v| v["camera"]["up"] = up.clone()),
            "camera.up",
            "must not be parallel to the view direction",
        );
    }
    assert_only_issue(
        &with(|v| v["camera"]["up"] = json!([0.0, 0.0, 0.0])),
        "camera.up",
        "non-zero",
    );
    // Subnormal lengths are lengths: perpendicular vectors stay
    // perpendicular however short they are.
    assert!(scene::parse(&with(|v| v["camera"]["up"] = json!([0.0, 0.0, 1e-310]))).is_ok());
    let tiny_view = with(|v| {
        v["entities"] = json!([]);
        v["camera"]["position"] = json!([0.0, 0.0, 0.0]);
        v["camera"]["look_at"] = json!([0.0, 1e-310, 0.0]);
    });
    assert!(scene::parse(&tiny_view).is_ok());
}

#[test]
fn camera_must_be_strictly_outside_the_horizon() {
    // r = 2M is the horizon itself: no static observer there.
    for y in [-1.5, -2.0] {
        assert_only_issue(
            &with(|v| v["camera"]["position"] = json!([0.0, y, 0.0])),
            "camera.position",
            "must lie strictly outside the horizon r = 2M = 2.0",
        );
    }
    // The plain radius of this position is 2.0, its overflow-safe scaled
    // norm one digit above. The oracle compares the plain radius, so the
    // validator must reject the camera too, not leave it to the oracle.
    assert_only_issue(
        &with(|v| {
            v["camera"]["position"] =
                json!([-1.4490969289235531, 1.3674003844996112, 0.1741673880341651])
        }),
        "camera.position",
        "must lie strictly outside the horizon r = 2M = 2.0, got |position| = 2.0",
    );
    // Flat spacetime has no horizon.
    let flat = with(|v| {
        v["entities"] = json!([]);
        v["camera"]["position"] = json!([0.0, -1.0, 0.0]);
    });
    assert!(scene::parse(&flat).is_ok());
}

#[test]
fn camera_must_be_inside_the_sky() {
    assert_only_issue(
        &with(|v| v["camera"]["position"] = json!([0.0, -20000.0, 0.0])),
        "camera.position",
        "must lie inside the sky sphere r_sky = 10000.0",
    );
    assert_only_issue(
        &with(|v| v["sky"]["r_sky"] = json!(30.0)),
        "camera.position",
        "must lie inside the sky sphere",
    );
}

#[test]
fn sky_must_lie_outside_the_horizon() {
    let json = with(|v| v["sky"]["r_sky"] = json!(1.5));
    assert_has_issue(
        &json,
        "sky.r_sky",
        "must exceed the horizon radius 2M = 2.0",
    );
    assert_has_issue(&json, "camera.position", "inside the sky sphere");

    let flat = with(|v| {
        v["entities"] = json!([]);
        v["sky"]["r_sky"] = json!(0.0);
    });
    assert_has_issue(&flat, "sky.r_sky", "must be in (0, ");
    // The f32 GPU integrator overflows radii near 1.8e19, so the sky sphere
    // is capped far below.
    let huge = with(|v| {
        v["sky"]["r_sky"] = json!(1e20);
    });
    assert_has_issue(&huge, "sky.r_sky", "must be in (0, 1e16]");
}

#[test]
fn tolerances_must_be_in_range() {
    for field in ["rtol", "atol"] {
        for value in [0.0, -1e-12, 1e-2] {
            assert_only_issue(
                &with(|v| v["oracle"][field] = json!(value)),
                &format!("oracle.{field}"),
                "must be in (0, 0.001]",
            );
        }
    }
}

#[test]
fn capture_delta_must_be_in_range() {
    for value in [0.0, 0.5, -0.1] {
        assert_only_issue(
            &with(|v| v["oracle"]["capture_delta"] = json!(value)),
            "oracle.capture_delta",
            "must be in (0, 0.5)",
        );
    }
}

#[test]
fn max_steps_must_be_at_least_one() {
    assert_only_issue(
        &with(|v| v["oracle"]["max_steps"] = json!(0)),
        "oracle.max_steps",
        "at least 1",
    );
}

#[test]
fn null_tolerance_must_be_positive() {
    for value in [0.0, -1e-9] {
        assert_only_issue(
            &with(|v| v["oracle"]["null_tolerance"] = json!(value)),
            "oracle.null_tolerance",
            "must be finite and > 0",
        );
    }
}

#[test]
fn null_tolerance_must_leave_room_for_step_error() {
    assert_only_issue(
        &with(|v| v["oracle"]["null_tolerance"] = json!(1e-10)),
        "oracle.null_tolerance",
        "must be at least 1000.0 × max(rtol, atol)",
    );
}

#[test]
fn boundary_values_pass() {
    let json = with(|v| {
        v["camera"]["vertical_fov_deg"] = json!(179.9);
        v["camera"]["width"] = json!(16384);
        v["camera"]["height"] = json!(1);
        v["camera"]["position"] = json!([0.0, -2.000001, 0.0]);
        v["oracle"]["rtol"] = json!(1e-3);
        v["oracle"]["atol"] = json!(5e-324);
        v["oracle"]["null_tolerance"] = json!(1.0);
        v["oracle"]["capture_delta"] = json!(0.499);
        v["oracle"]["max_steps"] = json!(1);
    });
    if let Err(err) = scene::parse(&json) {
        panic!("{err}");
    }
}

#[test]
fn every_failure_is_reported_not_just_the_first() {
    let json = with(|v| {
        v["entities"][0]["mass"] = json!(-1.0);
        v["entities"][0]["spin"] = json!(0.9);
        v["camera"]["vertical_fov_deg"] = json!(0.0);
        v["camera"]["width"] = json!(0);
        v["oracle"]["rtol"] = json!(0.0);
        v["oracle"]["max_steps"] = json!(0);
    });
    let found = issues(&json);
    let paths: Vec<&str> = found.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "entities[0] (bh).mass",
            "entities[0] (bh).spin",
            "camera.vertical_fov_deg",
            "camera.width",
            "oracle.rtol",
            "oracle.max_steps",
        ],
        "{found:#?}"
    );
}

/// "Summed lapse not positive" (the design's third named scene error)
/// cannot occur with milestone-1 entities: the only metric is Schwarzschild
/// in Kerr-Schild form, whose lapse 1/sqrt(1 + 2M/r) is positive everywhere
/// for M > 0. The check arrives with lapse lobes in milestone 3, as one more
/// function in the validator's rule list. Until then a heavy black hole
/// with the camera just outside its horizon validates.
#[test]
fn no_lapse_rule_is_needed_in_milestone_1() {
    let json = with(|v| {
        v["entities"][0]["mass"] = json!(100.0);
        v["camera"]["position"] = json!([0.0, -200.5, 0.0]);
    });
    if let Err(err) = scene::parse(&json) {
        panic!("{err}");
    }
}

/// The error text the CLI prints and the WASM export throws: one
/// `path: message` line per issue, in the order found.
#[test]
fn scene_error_text_is_one_issue_per_line() {
    let json = with(|v| {
        v["entities"][0]["mass"] = json!(-1.0);
        v["camera"]["width"] = json!(0);
    });
    let err = scene::revision_id(&json).unwrap_err();
    let text = err.to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), err.issues().len());
    for (line, issue) in lines.iter().zip(err.issues()) {
        assert_eq!(*line, format!("{}: {}", issue.path, issue.message));
    }
    assert!(lines[0].starts_with("entities[0] (bh).mass: "), "{text}");
    assert!(lines[1].starts_with("camera.width: "), "{text}");
}

/// Control characters and the invisible characters that reorder or break
/// lines, carried in ids or keys, are escaped in the error text, so they
/// never reach a terminal or the editor raw.
#[test]
fn error_text_escapes_control_characters() {
    let json = with(|v| {
        v["entities"][0]["id"] = json!("a\u{7}\u{8}\u{1b}[2Jb");
        v["entities"][0]["mass"] = json!(-1.0);
        v["bogus\u{8}key"] = json!(1);
        v["rtl\u{202E}\u{2066}\u{200F}\u{2028}key"] = json!(1);
    });
    let text = scene::revision_id(&json).unwrap_err().to_string();
    let raw = |c: char| {
        (c.is_control() && c != '\n')
            || matches!(c, '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    };
    assert!(!text.chars().any(raw), "raw characters in {text:?}");
    assert!(text.contains("a\\u{7}\\u{8}\\u{1b}[2Jb"), "{text}");
    assert!(
        text.contains("rtl\\u{202e}\\u{2066}\\u{200f}\\u{2028}key"),
        "{text}"
    );
}

/// Every invisible format or separator character (Unicode Cf, Zl, Zp) is
/// escaped: the first and last character of each range, zero-width
/// characters, the byte order mark and tag characters among them.
#[test]
fn error_text_escapes_every_invisible_character() {
    let invisible = [
        '\u{00AD}',
        '\u{0600}',
        '\u{0605}',
        '\u{061C}',
        '\u{06DD}',
        '\u{070F}',
        '\u{0890}',
        '\u{0891}',
        '\u{08E2}',
        '\u{180E}',
        '\u{200B}',
        '\u{200D}',
        '\u{200F}',
        '\u{2028}',
        '\u{202A}',
        '\u{202E}',
        '\u{2060}',
        '\u{2064}',
        '\u{2066}',
        '\u{206F}',
        '\u{FEFF}',
        '\u{FFF9}',
        '\u{FFFB}',
        '\u{110BD}',
        '\u{110CD}',
        '\u{13430}',
        '\u{1343F}',
        '\u{1BCA0}',
        '\u{1BCA3}',
        '\u{1D173}',
        '\u{1D17A}',
        '\u{E0001}',
        '\u{E0020}',
        '\u{E0041}',
        '\u{E007F}',
    ];
    for c in invisible {
        let key = format!("k{c}k");
        let text = scene::revision_id(&with(|v| v[key.as_str()] = json!(1)))
            .unwrap_err()
            .to_string();
        assert!(!text.contains(c), "{c:?} raw in {text:?}");
        assert!(
            text.contains(&format!("k{}k", c.escape_default())),
            "{c:?}: {text}"
        );
    }
    // Visible neighbours stay as they are.
    for c in ['\u{00AC}', '\u{200A}', '\u{2010}', '\u{FEFE}'] {
        assert_eq!(scene::Escaped(&c.to_string()).to_string(), c.to_string());
    }
}

/// The entity list is capped before any per-entity work.
#[test]
fn entity_count_is_capped() {
    // Exactly the cap is accepted: only the black-hole count rule fires.
    let at_cap: Vec<_> = (0..scene::MAX_SCENE_ENTITIES)
        .map(|i| json!({"kind": "black_hole", "id": format!("e{i}"), "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0]}))
        .collect();
    let found = issues(&with(|v| v["entities"] = json!(at_cap)));
    assert!(!found.iter().any(|i| i.path == "entities"), "{found:#?}");

    let many: Vec<_> = (0..=scene::MAX_SCENE_ENTITIES)
        .map(|i| json!({"kind": "black_hole", "id": format!("e{i}"), "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0]}))
        .collect();
    let json = with(|v| v["entities"] = json!(many));
    assert_only_issue(
        &json,
        "entities",
        &format!(
            "at most {} entities, got {}",
            scene::MAX_SCENE_ENTITIES,
            scene::MAX_SCENE_ENTITIES + 1
        ),
    );
}
