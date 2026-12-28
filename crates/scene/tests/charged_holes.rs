//! `charged_black_hole` entities: the holes of a Majumdar–Papapetrou
//! spacetime, and the `captor` sky that tells them apart.

mod common;

use common::{assert_has_issue, assert_only_issue, with};
use metric::Analytic;
use serde_json::{Value, json};

fn hole(id: &str, mass: f64, position: [f64; 3]) -> Value {
    json!({ "kind": "charged_black_hole", "id": id, "mass": mass, "position": position })
}

/// The default scene with two holes in place of its black hole.
fn pair_with(edit: impl FnOnce(&mut Value)) -> String {
    with(|v| {
        v["entities"] = json!([
            hole("left", 0.5, [-1.2, 0.0, 0.0]),
            hole("right", 0.5, [1.2, 0.0, 0.0])
        ]);
        edit(v);
    })
}

#[test]
fn charged_holes_make_one_spacetime_in_file_order() {
    let json = pair_with(|v| v["entities"][1]["mass"] = json!(0.25));
    let scene = scene::parse(&json).unwrap();
    let Analytic::ChargedHoles(metric) = scene.analytic() else {
        panic!("{:?}", scene.analytic());
    };
    let masses: Vec<f64> = metric.holes().iter().map(|h| h.mass).collect();
    assert_eq!(masses, [0.5, 0.25]);
    assert_eq!(metric.holes()[1].position, [1.2, 0.0, 0.0]);
    // The canonical form keeps the holes, so its revision id is theirs.
    let again = scene::parse(&scene::canonical_json(&json).unwrap()).unwrap();
    assert_eq!(again, scene);
}

#[test]
fn one_to_four_charged_holes() {
    let many = |count: usize| {
        pair_with(|v| {
            v["entities"] = (0..count)
                .map(|i| hole(&format!("h{i}"), 0.3, [2.0 * i as f64, 0.0, 0.0]))
                .collect();
        })
    };
    for count in 1..=scene::MAX_CHARGED_HOLES {
        assert!(scene::parse(&many(count)).is_ok(), "{count} holes");
    }
    assert_only_issue(
        &many(5),
        "entities[4] (h4)",
        "at most 4 charged_black_hole entities per scene",
    );
}

#[test]
fn charged_holes_stand_alone() {
    assert_has_issue(
        &pair_with(|v| {
            v["entities"].as_array_mut().unwrap().push(json!(
                { "kind": "black_hole", "id": "bh", "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0] }
            ));
        }),
        "entities[2] (bh)",
        "cannot share a scene with a charged_black_hole (its spacetime is exact only for charged holes alone), have entities[0] (left)",
    );
}

#[test]
fn charged_hole_masses_and_positions_are_checked() {
    for mass in [0.0, -1.0] {
        assert_has_issue(
            &pair_with(|v| v["entities"][0]["mass"] = json!(mass)),
            "entities[0] (left).mass",
            &format!("must be finite and > 0, got {mass:?}"),
        );
    }
    assert_has_issue(
        &pair_with(|v| v["entities"][1]["position"] = json!([-1.2, 0.0, 0.0])),
        "entities[1] (right).position",
        "must differ from the position of entities[0] (left)",
    );
    // A tiny hole far from the origin: f32 could not tell its capture sphere
    // from its centre.
    let far = scene::parse(&pair_with(|v| {
        v["entities"][1] = hole("right", 0.001, [500.0, 0.0, 0.0]);
    }))
    .unwrap_err()
    .to_string();
    assert!(far.contains("too small against its distance"), "{far}");
}

/// Pairs the f32 integrator cannot tell apart, or whose larger capture
/// sphere hides the smaller hole, are issues, never a scene that fails later.
#[test]
fn charged_holes_too_close_to_trace_are_refused() {
    let refused = |a: Value, b: Value, camera: [f64; 3]| {
        scene::parse(&pair_with(|v| {
            v["entities"] = json!([a, b]);
            v["camera"]["position"] = json!(camera);
        }))
        .unwrap_err()
        .to_string()
    };
    let far = [0.0, -14.0, 0.0];
    // So close that the square of the distance underflows even in f64.
    let one_point = refused(
        hole("a", 0.5, [0.0; 3]),
        hole("b", 0.5, [1e-200, 0.0, 0.0]),
        far,
    );
    assert!(one_point.contains("is too close to entities[0] (a) for the f32"));
    let squares_underflow = refused(
        hole("a", 1e-16, [0.0; 3]),
        hole("b", 1e-16, [1e-25, 0.0, 0.0]),
        [-1e-26, 0.0, 0.0],
    );
    assert!(squares_underflow.contains("is too close to entities[0] (a) for the f32"));
    let hidden = refused(
        hole("a", 1.0, [0.0; 3]),
        hole("b", 0.01, [0.0, -0.01, 0.0]),
        far,
    );
    assert!(
        hidden.contains("capture sphere would swallow rays bound for the smaller hole"),
        "{hidden}"
    );
    let tiny = refused(
        hole("a", 1e-16, [0.0; 3]),
        hole("b", 1e-16, [1e-18, 0.0, 0.0]),
        far,
    );
    assert!(tiny.contains("must have a radius of at least"), "{tiny}");
    // Each pair alone is far enough apart, the three together are not.
    let crowded = scene::parse(&pair_with(|v| {
        v["entities"] = json!([
            hole("a", 1.0, [0.0; 3]),
            hole("b", 1.0, [1.5e-4, 0.0, 0.0]),
            hole("c", 1.0, [0.0, 1.5e-4, 0.0])
        ]);
        v["camera"]["position"] = json!(far);
    }))
    .unwrap_err()
    .to_string();
    assert!(
        crowded.contains("is too close to the other charged holes"),
        "{crowded}"
    );
    // A small hole near a large one, whose capture sphere a third hole
    // shrinks: none hides another.
    let three = pair_with(|v| {
        v["entities"] = json!([
            hole("a", 1.0, [0.0; 3]),
            hole("b", 0.01, [0.01, 0.0, 0.0]),
            hole("c", 1.0, [-0.005, 0.0, 0.0])
        ]);
        v["camera"]["position"] = json!(far);
    });
    assert!(scene::parse(&three).is_ok());
    // The demo's closest and most unequal pair.
    let nearest = pair_with(|v| {
        v["entities"] = json!([
            hole("a", 0.9, [0.02, 0.0, 0.0]),
            hole("b", 0.1, [-0.18, 0.0, 0.0])
        ]);
        v["camera"]["position"] = json!(far);
    });
    assert!(scene::parse(&nearest).is_ok());
}

#[test]
fn camera_and_sky_keep_clear_of_the_charged_holes() {
    let inside = scene::parse(&pair_with(|v| {
        v["camera"]["position"] = json!([1.2, -0.001, 0.0]);
    }))
    .unwrap_err()
    .to_string();
    assert!(
        inside.contains("must lie outside the capture sphere of entities[1] (right)"),
        "{inside}"
    );
    let sky = scene::parse(&pair_with(|v| {
        v["camera"]["position"] = json!([0.0, -1.0, 0.0]);
        v["sky"]["r_sky"] = json!(1.5);
    }))
    .unwrap_err()
    .to_string();
    assert!(sky.contains("sky.r_sky"), "{sky}");
}

#[test]
fn the_captor_sky_parses() {
    let json = pair_with(|v| v["sky"]["pattern"] = json!("captor"));
    let scene = scene::parse(&json).unwrap();
    assert_eq!(scene.sky.pattern, scene::SkyPattern::Captor);
    let canonical = scene::canonical_json(&json).unwrap();
    assert!(canonical.contains(r#""pattern":"captor""#));
    assert_only_issue(
        &with(|v| v["sky"]["pattern"] = json!("captor")),
        "sky.pattern",
        "the scene has none",
    );
}

/// The site's demo scene is one this version reads.
#[test]
fn the_demo_scene_is_valid() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../site/public/demo/two-black-holes.json"
    );
    let scene = scene::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(scene.charged_black_holes().count(), 2);
}
