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

// Value: protects=the accretion disk's bounds (Showcase Demo 2); fails_when=a disk
// inside the horizon, inverted radii, a disk beyond the sky or a temperature the GPU
// cannot colour slips through, or the ISCO default is not applied; why_new=the disk
// field is new; seam=scene::parse; no_claim=the disk's image.
#[test]
fn accretion_disk_must_lie_between_the_horizon_and_the_sky() {
    let disk = |edit: fn(&mut serde_json::Value)| {
        with(|v| {
            v["entities"][0]["spin"] = json!(0.6);
            v["entities"][0]["disk"] = json!({"outer_radius": 20.0, "temperature": 4500.0});
            edit(&mut v["entities"][0]["disk"]);
        })
    };
    // The default inner edge is the prograde ISCO, 3.83 M at a = 0.6 M.
    let parsed = scene::parse(&disk(|_| {})).expect("a valid disk");
    let inner = parsed.black_hole().and_then(|bh| bh.disk_inner_radius());
    assert!((inner.unwrap() - 3.829_069).abs() < 1e-5, "{inner:?}");
    assert!(scene::parse(&disk(|d| d["film_look"] = json!(true))).is_ok());
    // At a = 0.6 M the horizon is at 1.8 M and the prograde photon orbit at
    // 2.19 M: an inner edge between them has no circular orbit to put gas
    // on (code review: the shifted look drew nothing there, the film look
    // did), so it is refused like one inside the horizon.
    assert_only_issue(
        &disk(|d| d["inner_radius"] = json!(1.5)),
        "entities[0] (bh).disk.inner_radius",
        "outside the prograde photon orbit",
    );
    assert_only_issue(
        &disk(|d| d["inner_radius"] = json!(2.1)),
        "entities[0] (bh).disk.inner_radius",
        "outside the prograde photon orbit",
    );
    assert!(scene::parse(&disk(|d| d["inner_radius"] = json!(2.3))).is_ok());
    assert_only_issue(
        &disk(|d| d["outer_radius"] = json!(3.0)),
        "entities[0] (bh).disk.outer_radius",
        "beyond the inner edge",
    );
    assert_only_issue(
        &disk(|d| d["outer_radius"] = json!(2e4)),
        "entities[0] (bh).disk.outer_radius",
        "inside the sky sphere",
    );
    // Inside the sky in r but not at √(r² + a²), where the edge lies on the
    // plane (adversarial review: the disk vanished without an error).
    assert_only_issue(
        &disk(|d| d["outer_radius"] = json!(1e4 - 1e-5)),
        "entities[0] (bh).disk.outer_radius",
        "inside the sky sphere",
    );
    // Distinct in f64, one value in the GPU's f32.
    assert_only_issue(
        &disk(|d| {
            d["inner_radius"] = json!(6.0);
            d["outer_radius"] = json!(6.0 * (1.0 + 1e-9));
        }),
        "entities[0] (bh).disk.outer_radius",
        "also in f32",
    );
    assert_only_issue(
        &disk(|d| d["temperature"] = json!(500.0)),
        "entities[0] (bh).disk.temperature",
        "kelvin",
    );
}

// Value: protects=the telescope view's bounds; fails_when=a scene without an angular
// scale, with a beam that is negative or wider than MAX_TELESCOPE_BEAM_RADII, or with the
// film look beside it slips through; why_new=the telescope field is new;
// seam=scene::parse; no_claim=the picture.
#[test]
fn a_telescope_needs_a_scale_and_a_beam_it_can_blur_with() {
    let telescope = |edit: fn(&mut serde_json::Value)| {
        with(|v| {
            v["entities"][0]["disk"] = json!({
                "outer_radius": 20.0, "temperature": 4500.0,
                "telescope": {"gravitational_radius_uas": 3.8, "beam_fwhm_uas": 20.0}
            });
            edit(&mut v["entities"][0]["disk"]);
        })
    };
    let canonical = scene::canonical_json(&telescope(|_| {})).expect("a valid telescope");
    assert!(!canonical.contains("scale_bar_uas"), "{canonical}");
    assert!(scene::parse(&telescope(|d| d["telescope"]["beam_fwhm_uas"] = json!(0.0))).is_ok());
    let path = "entities[0] (bh).disk.telescope";
    assert_only_issue(
        &telescope(|d| d["telescope"]["gravitational_radius_uas"] = json!(0.0)),
        &format!("{path}.gravitational_radius_uas"),
        "must be finite, positive and representable in f32",
    );
    assert_only_issue(
        &telescope(|d| d["telescope"]["gravitational_radius_uas"] = json!(1e308)),
        &format!("{path}.gravitational_radius_uas"),
        "must be finite, positive and representable in f32",
    );
    let bad_both = scene::parse(&telescope(|d| {
        d["telescope"]["gravitational_radius_uas"] = json!(0.0);
        d["telescope"]["beam_fwhm_uas"] = json!(-1.0);
    }))
    .unwrap_err()
    .to_string();
    assert!(!bad_both.contains("inf"), "{bad_both}");
    assert!(bad_both.contains("must be finite and >= 0"), "{bad_both}");
    // 30 gravitational radii of 3.8 µas are 114 µas.
    for beam in [-1.0, 115.0] {
        assert_only_issue(
            &telescope(if beam < 0.0 {
                |d| d["telescope"]["beam_fwhm_uas"] = json!(-1.0)
            } else {
                |d| d["telescope"]["beam_fwhm_uas"] = json!(115.0)
            }),
            &format!("{path}.beam_fwhm_uas"),
            "must be finite and in [0, 114.0]",
        );
    }
    assert_only_issue(
        &telescope(|d| d["telescope"]["scale_bar_uas"] = json!(0.0)),
        &format!("{path}.scale_bar_uas"),
        "must be finite, positive and representable in f32",
    );
    assert_only_issue(
        &telescope(|d| d["film_look"] = json!(true)),
        path,
        "cannot be combined with film_look",
    );
    // Camera-dependent telescope limits match GpuJob::validate so `warp-sim validate`
    // and MCP `validate_scene` never accept a scene the GPU rejects.
    let m87 = include_str!("../../../site/public/demo/telescope-m87.json");
    let mut wide_bar: serde_json::Value = serde_json::from_str(m87).unwrap();
    wide_bar["entities"][0]["disk"]["telescope"]["scale_bar_uas"] = json!(200.0);
    assert_only_issue(
        &wide_bar.to_string(),
        &format!("{path}.scale_bar_uas"),
        "wider than the picture",
    );
    let mut narrow_fov: serde_json::Value = serde_json::from_str(m87).unwrap();
    narrow_fov["camera"]["vertical_fov_deg"] = json!(0.5);
    narrow_fov["entities"][0]["disk"]["telescope"]["scale_bar_uas"] = json!(1.0);
    assert_only_issue(
        &narrow_fov.to_string(),
        &format!("{path}.beam_fwhm_uas"),
        "blurs over more than 1024 pixels",
    );
    let mut huge_blur: serde_json::Value = serde_json::from_str(m87).unwrap();
    huge_blur["camera"]["width"] = json!(4096);
    huge_blur["camera"]["height"] = json!(4096);
    assert_only_issue(
        &huge_blur.to_string(),
        &format!("{path}.beam_fwhm_uas"),
        "texture reads",
    );
}

// Value: protects=the revision ids of every scene saved before the disk existed;
// fails_when=an absent disk or a film_look of false is written to the canonical form;
// why_new=new optional fields; seam=scene::canonical_json; no_claim=-.
#[test]
fn a_disk_left_out_or_off_keeps_the_canonical_form() {
    let canonical = scene::canonical_json(&with(|_| {})).expect("valid");
    assert!(!canonical.contains("disk"), "{canonical}");
    let canonical = scene::canonical_json(&with(|v| {
        v["entities"][0]["disk"] =
            json!({"outer_radius": 20.0, "temperature": 4500.0, "film_look": false});
    }))
    .expect("valid");
    assert!(canonical.contains("\"disk\""), "{canonical}");
    assert!(!canonical.contains("film_look"), "{canonical}");
    assert!(!canonical.contains("inner_radius"), "{canonical}");
    assert!(!canonical.contains("telescope"), "{canonical}");
}

#[test]
fn black_hole_spin_must_be_sub_extremal() {
    for spin in [1.0, -1.0, 1.5, -2.0] {
        assert_only_issue(
            &with(|v| v["entities"][0]["spin"] = json!(spin)),
            "entities[0] (bh).spin",
            "must be finite with |spin| < 1",
        );
    }
    // Zero (−0.0 normalised) and sub-extremal Kerr spins are valid.
    assert!(scene::parse(&with(|v| v["entities"][0]["spin"] = json!(-0.0))).is_ok());
    assert!(scene::parse(&with(|v| v["entities"][0]["spin"] = json!(0.5))).is_ok());
    assert!(scene::parse(&with(|v| v["entities"][0]["spin"] = json!(-0.95))).is_ok());
    // A camera inside the Kerr ergosphere (equator at r = 1.9M for a/M = 0.9) is rejected.
    assert_only_issue(
        &with(|v| {
            v["entities"][0]["spin"] = json!(0.9);
            v["camera"]["position"] = json!([1.9, 0.0, 0.0]);
        }),
        "camera.position",
        "outside the Kerr ergosphere",
    );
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
        v["entities"][0]["spin"] = json!(1.2);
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
/// for M > 0. The check arrived with T21's warp bubbles (`warp_bubbles` in
/// the validator, tested by `overlapping_slow_clocks_must_leave_a_positive_lapse`)
/// and still cannot fire for a black-hole scene: a heavy black hole with
/// the camera just outside its horizon validates.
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

// ---- Showcase Demo 6: hull and environment (docs/designs/s4-demo.md, R4) ----

/// A valid S4 scene: the Papoose environment with three grids, the Sport
/// Model hovering 3 m up, a camera at eye height 60 m away.
fn s4_value() -> serde_json::Value {
    json!({
        "schema_version": 1,
        "name": "s4",
        "entities": [
            {
                "kind": "environment",
                "id": "site",
                "site": "papoose",
                "terrain": [
                    { "asset": "0".repeat(64), "cell": 10.0, "samples": 600 },
                    { "asset": "1".repeat(64), "cell": 30.0, "samples": 800 },
                    { "asset": "2".repeat(64), "cell": 90.0, "samples": 890 }
                ],
                "elevation_origin": 1388.5,
                "seed": 1,
                "sun": { "elevation_deg": 35.0, "azimuth_deg": 120.0 },
                "doors": "closed"
            },
            {
                "kind": "hull",
                "id": "craft",
                "shape": "sport_model",
                "position": [0.0, 0.0, 3.0],
                "tilt_deg": 0.0,
                "scale": 1.0
            }
        ],
        "camera": {
            "model": "pinhole",
            "time": 0.0,
            "position": [0.0, -60.0, 1.7],
            "look_at": [0.0, 0.0, 5.0],
            "up": [0.0, 0.0, 1.0],
            "vertical_fov_deg": 60.0,
            "width": 320,
            "height": 180
        },
        "sky": { "r_sky": 100000.0, "pattern": "stars" }
    })
}

fn s4_with(edit: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut value = s4_value();
    edit(&mut value);
    serde_json::to_string(&value).expect("serialisable")
}

// Value: protects=a Demo 6 scene with a papoose environment and a hull parses, and its accessors find both; fails_when=a kind is not dispatched or an accessor misses its variant; why_new=the kinds are new (T20); seam=none; no_claim=rendering (render crate)
#[test]
fn s4_scene_parses_with_its_hull_and_environment() {
    let scene = scene::parse(&s4_with(|_| {})).expect("valid S4 scene");
    let environment = scene.environment().expect("environment");
    assert_eq!(environment.site, scene::Site::Papoose);
    assert_eq!(environment.terrain.len(), 3);
    assert_eq!(
        scene.hull().expect("hull").shape,
        scene::HullShape::SportModel
    );
    assert!(scene.black_hole().is_none());
}

// Value: protects=the hull's corona (T22) is off by default and left out of the canonical form while off, so every scene from before it keeps its revision id, and turned on it parses and is another revision; fails_when=the field serialises as false, is not optional, or is dropped from the canonical form when on; why_new=the corona joined schema version 1 as an optional field; seam=none; no_claim=what the GPU paints (render crate)
#[test]
fn the_corona_is_off_unless_asked_for_and_keeps_old_revision_ids() {
    let before = s4_with(|_| {});
    let off = s4_with(|v| v["entities"][1]["corona"] = json!(false));
    let on = s4_with(|v| v["entities"][1]["corona"] = json!(true));
    assert!(!scene::parse(&before).unwrap().hull().unwrap().corona);
    assert!(scene::parse(&on).unwrap().hull().unwrap().corona);
    let id = |text: &str| scene::revision_id(text).unwrap();
    assert_eq!(id(&off), id(&before));
    assert_ne!(id(&on), id(&before));
}

// Value: protects=omitted defaults (seed, elevation_origin, doors) give the same revision id as written-out defaults; fails_when=a default is skipped in the canonical form or differs between parse paths; why_new=the environment has the first defaulted entity fields; seam=none; no_claim=ids of other kinds
#[test]
fn environment_defaults_do_not_change_the_revision_id() {
    let explicit = s4_with(|v| {
        v["entities"][0]["seed"] = json!(0);
        v["entities"][0]["elevation_origin"] = json!(0.0);
    });
    let omitted = s4_with(|v| {
        let site = v["entities"][0].as_object_mut().unwrap();
        site.remove("seed");
        site.remove("elevation_origin");
        site.remove("doors");
    });
    assert_eq!(
        scene::revision_id(&explicit).unwrap(),
        scene::revision_id(&omitted).unwrap()
    );
}

#[test]
fn at_most_one_hull_and_one_environment() {
    let json = s4_with(|v| {
        let entities = v["entities"].as_array_mut().unwrap();
        let mut site = entities[0].clone();
        site["id"] = json!("site2");
        let mut craft = entities[1].clone();
        craft["id"] = json!("craft2");
        entities.push(site);
        entities.push(craft);
    });
    assert_has_issue(
        &json,
        "entities[2] (site2)",
        "at most one environment per scene, already have entities[0] (site)",
    );
    assert_has_issue(
        &json,
        "entities[3] (craft2)",
        "at most one hull per scene, already have entities[1] (craft)",
    );
}

#[test]
fn environment_and_hull_need_flat_spacetime() {
    let json = s4_with(|v| {
        v["entities"].as_array_mut().unwrap().push(
            json!({ "kind": "black_hole", "id": "bh", "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0] }),
        );
    });
    assert_has_issue(
        &json,
        "entities[0] (site)",
        "cannot share a scene with a black hole",
    );
    assert_has_issue(
        &json,
        "entities[1] (craft)",
        "cannot share a scene with a black hole",
    );
}

#[test]
fn sun_must_stand_in_range() {
    assert_only_issue(
        &s4_with(|v| v["entities"][0]["sun"]["elevation_deg"] = json!(91.0)),
        "entities[0] (site).sun.elevation_deg",
        "must be in [−90, 90] degrees",
    );
    assert_only_issue(
        &s4_with(|v| v["entities"][0]["sun"]["azimuth_deg"] = json!(360.0)),
        "entities[0] (site).sun.azimuth_deg",
        "must be in [0, 360) degrees",
    );
    assert!(
        scene::parse(&s4_with(
            |v| v["entities"][0]["sun"] = json!({ "elevation_deg": -90.0, "azimuth_deg": 0.0 })
        ))
        .is_ok()
    );
}

#[test]
fn papoose_needs_one_to_three_grids() {
    assert_has_issue(
        &s4_with(|v| v["entities"][0]["terrain"] = json!([])),
        "entities[0] (site).terrain",
        "the papoose site needs 1 to 3 elevation grids, got 0",
    );
}

#[test]
fn arizona_has_no_grids_and_no_doors() {
    let json = s4_with(|v| {
        v["entities"][0]["site"] = json!("arizona");
        v["entities"][0]["doors"] = json!("open");
    });
    assert_has_issue(&json, "entities[0] (site).terrain", "must be empty");
    assert_has_issue(&json, "entities[0] (site).doors", "has no hangar doors");
    let procedural = s4_with(|v| {
        v["entities"][0]["site"] = json!("arizona");
        v["entities"][0]["terrain"] = json!([]);
    });
    assert!(scene::parse(&procedural).is_ok());
}

#[test]
fn terrain_assets_are_blake3_hashes() {
    for bad in ["0".repeat(63), "A".repeat(64), "g".repeat(64)] {
        assert_only_issue(
            &s4_with(|v| v["entities"][0]["terrain"][1]["asset"] = json!(bad)),
            "entities[0] (site).terrain[1].asset",
            "64 lowercase hexadecimal digits",
        );
    }
}

#[test]
fn terrain_grids_nest_finest_first() {
    assert_only_issue(
        &s4_with(|v| v["entities"][0]["terrain"][2]["cell"] = json!(30.0)),
        "entities[0] (site).terrain[2].cell",
        "must exceed the previous grid's 30.0 m",
    );
    assert_only_issue(
        &s4_with(|v| v["entities"][0]["terrain"][0]["samples"] = json!(1)),
        "entities[0] (site).terrain[0].samples",
        "must be in 2..=2048",
    );
}

// Value: protects=each finer grid lies inside the next coarser one with room for the band its heights blend across (two coarse cells, decision R15), so the ground has no seam and the march's nested intervals hold; fails_when=the margin is measured in the finer grid's cells or from the grid's edge instead of its outermost samples; why_new=the blend band is new (T20); seam=none; no_claim=the blend itself (render::environment)
#[test]
fn terrain_grids_leave_room_for_the_blend_band() {
    // The mid grid's samples reach 399.5 × 30 m; the near grid's 299.5 ×
    // 10 m plus two 30 m cells need 3,055 m.
    assert_only_issue(
        &s4_with(|v| v["entities"][0]["terrain"][1]["samples"] = json!(204)),
        "entities[0] (site).terrain[1].samples",
        "must reach at least two cells beyond the previous grid, 3055.0 m from the origin, got 3045.0 m",
    );
    scene::parse(&s4_with(|v| {
        v["entities"][0]["terrain"][1]["samples"] = json!(205)
    }))
    .expect("3,060 m is enough");
}

// Value: protects=a hull is refused where nothing would draw it (only an environment module renders surfaces); fails_when=the rule is dropped; why_new=the hull kind is new (T20); seam=none; no_claim=none
#[test]
fn a_hull_needs_an_environment() {
    assert_only_issue(
        &s4_with(|v| {
            v["entities"].as_array_mut().unwrap().remove(0);
        }),
        "entities[0] (craft)",
        "a hull renders only in an environment",
    );
}

#[test]
fn sky_must_lie_beyond_the_terrain() {
    // The far grid reaches 90 m × 890 / √2 ≈ 56.6 km from the origin.
    assert_only_issue(
        &s4_with(|v| v["sky"]["r_sky"] = json!(50000.0)),
        "sky.r_sky",
        "must exceed the terrain's reach from the origin",
    );
    // The procedural site lists no grids but builds the same ones.
    assert_only_issue(
        &s4_with(|v| {
            v["entities"][0]["site"] = json!("arizona");
            v["entities"][0]["terrain"] = json!([]);
            v["sky"]["r_sky"] = json!(5000.0);
        }),
        "sky.r_sky",
        "must exceed the terrain's reach from the origin",
    );
}

// Value: protects=every environment and hull number the GPU packs as f32 stays finite there (no infinity from a huge origin, offset or a tiny scale's 1/scale), and the origin lies on or above the planet's surface the sky's tables start from; fails_when=a rule checks only that the f64 is finite, or the elevation may be negative; why_new=review finding (both Codex passes: finite f64 values overflowed f32); seam=none; no_claim=the renderer's own guards (Desert::check)
#[test]
fn environment_and_hull_numbers_fit_the_gpu() {
    for (elevation, ok) in [
        (1e300, false),
        (-1.0, false),
        (0.0, true),
        (9000.0, true),
        (9001.0, false),
    ] {
        let json = s4_with(|v| v["entities"][0]["elevation_origin"] = json!(elevation));
        if ok {
            assert!(scene::parse(&json).is_ok(), "elevation {elevation}");
        } else {
            assert_only_issue(
                &json,
                "entities[0] (site).elevation_origin",
                "must be in [0, 9000] metres",
            );
        }
    }
    assert_only_issue(
        &s4_with(|v| v["entities"][1]["position"] = json!([0.0, 1e300, 3.0])),
        "entities[1] (craft).position",
        "must lie within 100000 m of the origin",
    );
    assert_only_issue(
        &s4_with(|v| v["entities"][1]["scale"] = json!(1e-300)),
        "entities[1] (craft).scale",
        "must be in [0.01, 10]",
    );
}

#[test]
fn hull_scale_and_tilt_in_range() {
    assert_only_issue(
        &s4_with(|v| v["entities"][1]["scale"] = json!(0.0)),
        "entities[1] (craft).scale",
        "must be in [0.01, 10]",
    );
    assert_only_issue(
        &s4_with(|v| v["entities"][1]["tilt_deg"] = json!(-91.0)),
        "entities[1] (craft).tilt_deg",
        "must be in [−90, 90] degrees",
    );
}

// ---- Showcase Demo 6: warp bubbles (docs/designs/s4-demo.md, The bubble) ----

/// The S4 scene with a bubble around the craft: R = 20 m, a 1 m wall, space
/// streaming down at 0.6c, clocks at their usual rate, as entities[2].
fn bubble_with(edit: impl FnOnce(&mut serde_json::Value)) -> String {
    s4_with(|v| {
        v["entities"].as_array_mut().unwrap().push(json!({
            "kind": "warp_bubble",
            "id": "bubble",
            "centre": [0.0, 0.0, 5.44],
            "radius": 20.0,
            "wall": 1.0,
            "speed": 0.6,
            "direction": [0.0, 0.0, -1.0],
            "clock_rate": 1.0
        }));
        edit(v);
    })
}

// Value: protects=a warp bubble beside the S4 environment and hull parses, its accessor finds it and its spacetime is the one its dials say (σ = 1/wall); fails_when=the kind is not dispatched, a field is renamed or the wall is passed as σ; why_new=the kind is new (T21); seam=none; no_claim=the bubble's rendering
#[test]
fn a_warp_bubble_parses_beside_the_environment_and_the_hull() {
    // A half-metre wall, σ = 2: a wall passed as σ would give 0.5.
    let json = bubble_with(|v| v["entities"][2]["wall"] = json!(0.5));
    let scene = scene::parse(&json).expect("valid bubble scene");
    let bubbles: Vec<_> = scene.warp_bubbles().collect();
    assert_eq!(bubbles.len(), 1);
    let metric = bubbles[0].metric();
    assert_eq!(
        (metric.radius, metric.sigma, metric.lapse),
        (20.0, 2.0, 1.0)
    );
    let slice = scene.flat_slice().expect("a flat slice");
    assert_eq!(slice.len(), 1);
    assert!(scene.environment().is_some() && scene.hull().is_some());
    assert!(
        scene::parse(&s4_with(|_| {}))
            .unwrap()
            .flat_slice()
            .is_none()
    );
}

// Value: protects=a bubble's shape (T22) is a sphere unless the file says heart, the sphere is left out of the canonical form (so every scene from before it keeps its revision id), the heart reaches the metric, an unknown shape is refused at its field, and the heart's steeper wall raises the validator's wall bound; fails_when=the field serialises when a sphere, the heart is dropped on its way to the metric, or the wall bound ignores the shape; why_new=the shape is new (T22); seam=metric::FlatSlice::thinnest_wall; no_claim=the heart's metric (the SymPy referee)
#[test]
fn a_bubble_is_a_sphere_unless_it_is_a_heart() {
    let before = bubble_with(|_| {});
    let sphere = bubble_with(|v| v["entities"][2]["shape"] = json!("sphere"));
    let heart = bubble_with(|v| v["entities"][2]["shape"] = json!("heart"));
    let id = |text: &str| scene::revision_id(text).unwrap();
    assert_eq!(id(&sphere), id(&before));
    assert_ne!(id(&heart), id(&before));
    let shape = |text: &str| {
        scene::parse(text)
            .unwrap()
            .warp_bubbles()
            .next()
            .unwrap()
            .metric()
            .shape
    };
    assert_eq!(shape(&before), metric::BubbleShape::Sphere);
    assert_eq!(shape(&heart), metric::BubbleShape::Heart);
    let wrong = bubble_with(|v| v["entities"][2]["shape"] = json!("cube"));
    assert_has_issue(&wrong, "entities[2] (bubble).shape", "unknown variant");
    let bound = |text: &str| {
        scene::parse(text)
            .unwrap()
            .flat_slice()
            .unwrap()
            .thinnest_wall(0)
    };
    let steep = metric::BubbleShape::Heart.steepness();
    assert!((bound(&heart) / bound(&before) - steep).abs() < 1e-12);
}

// Value: protects=every dial the GPU packs as f32 is refused out of range at its own field, with the scene's words (wall, clock_rate), before the metric sees it; fails_when=a range check is dropped or reports the metric's σ instead of the wall; why_new=the kind is new (T21); seam=none; no_claim=the summed-lapse rule (next test)
#[test]
fn warp_bubble_dials_must_be_in_range() {
    let cases: [(&str, serde_json::Value, &str); 9] = [
        ("centre", json!([0.0, 2e5, 0.0]), "must lie within 100000 m"),
        ("radius", json!(0.0), "must be in [1e-16, 100000]"),
        ("radius", json!(1e6), "must be in [1e-16, 100000]"),
        ("wall", json!(1e-6), "must be in [radius × 1e-6, 100000]"),
        ("speed", json!(-0.1), "must be in [0, 100]"),
        ("speed", json!(101.0), "must be in [0, 100]"),
        (
            "direction",
            json!([0.0, 0.0, 0.0]),
            "must be a non-zero vector",
        ),
        ("clock_rate", json!(0.0), "must be in [0.001, 100]"),
        ("clock_rate", json!(200.0), "must be in [0.001, 100]"),
    ];
    for (field, value, fragment) in cases {
        assert_only_issue(
            &bubble_with(|v| v["entities"][2][field] = value),
            &format!("entities[2] (bubble).{field}"),
            fragment,
        );
    }
}

// Value: protects=the summed-lapse rule (the design's third named scene error) refuses slow clocks that stop where bubbles overlap, at the bubble whose neighbourhood stops them, and lets far-apart bubbles each keep their own; fails_when=the rule is dropped or reports the wrong entity; why_new=lapse lobes arrive with the bubbles (T21; the milestone-1 test says it could not fail before); seam=metric::FlatSlice::new; no_claim=the metric's own refusals
#[test]
fn overlapping_slow_clocks_must_leave_a_positive_lapse() {
    let slow = |x: f64, id: &str| {
        json!({
            "kind": "warp_bubble", "id": id, "centre": [x, 0.0, 5.0], "radius": 10.0,
            "wall": 1.0, "speed": 0.0, "direction": [0.0, 0.0, -1.0], "clock_rate": 0.4
        })
    };
    let json = s4_with(|v| {
        let entities = v["entities"].as_array_mut().unwrap();
        entities.push(slow(0.0, "a"));
        entities.push(slow(15.0, "b"));
    });
    assert_only_issue(&json, "entities[2] (a)", "lapse of");
    let apart = s4_with(|v| {
        let entities = v["entities"].as_array_mut().unwrap();
        entities.push(slow(0.0, "a"));
        entities.push(slow(500.0, "b"));
    });
    assert!(scene::parse(&apart).is_ok());
}

// Value: protects=the bubbles' overlaps leave a lapse of at least the slowest clock rate (0.001), not just a positive one, and every wall is thick enough for the f32 GPU's steps at the speed light crosses the bubbles, each refused at its own path with the wall it needs; fails_when=the validator stops at FlatSlice::new's positive lapse (two concentric bubbles at 0.5 and 0.50000001 leave 1e-8, which f32 rounds to 0: the GPU ends rays INVALID_METRIC where the oracle traces them) or checks walls only against radius × 1e-6; why_new=red-team review and the QA probe of /ship (exploration-005..007); seam=metric::FlatSlice::{lapse_floor, thinnest_wall}; no_claim=the bounds' derivation (metric's unit tests)
#[test]
fn overlapping_clocks_and_thin_walls_must_suit_the_gpu() {
    let concentric = |second: f64| {
        s4_with(|v| {
            let entities = v["entities"].as_array_mut().unwrap();
            for (id, rate) in [("a", 0.5), ("b", second)] {
                entities.push(json!({
                    "kind": "warp_bubble", "id": id, "centre": [0.0, 0.0, 5.0], "radius": 10.0,
                    "wall": 1.0, "speed": 0.0, "direction": [0.0, 0.0, -1.0], "clock_rate": rate
                }));
            }
        })
    };
    assert_only_issue(
        &concentric(0.500_000_01),
        "entities[2] (a)",
        "must stay at least 0.001, the slowest clock rate",
    );
    assert!(scene::parse(&concentric(0.502)).is_ok());
    // R = 20 m around a centre 5.44 m up, in a 100c flow: the wall reaches
    // 25.44 m from the origin and light crosses at up to 101c, so it needs
    // 8 × 64 ε32 × 25.44 m × 101 / 0.25 ≈ 0.627 m.
    let fast = |wall: f64| {
        bubble_with(|v| {
            v["entities"][2]["speed"] = json!(100.0);
            v["entities"][2]["wall"] = json!(wall);
            v["camera"]["position"] = json!([-60.0, -18.0, 1.7]);
        })
    };
    assert_only_issue(
        &fast(0.6),
        "entities[2] (bubble).wall",
        "must be at least 0.628 m for these bubbles' flows and clocks",
    );
    assert!(scene::parse(&fast(0.628)).is_ok());
}

// Value: protects=a warp bubble shares no scene with a black hole and a scene holds at most the GPU's eight; fails_when=either rule is dropped (the flat-slice provider has no black hole, the WGSL loop no ninth slot); why_new=the kind is new (T21); seam=none; no_claim=none
#[test]
fn warp_bubbles_need_flat_spacetime_and_at_most_eight_slots() {
    let json = bubble_with(|v| {
        v["entities"].as_array_mut().unwrap().push(
            json!({ "kind": "black_hole", "id": "bh", "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0] }),
        );
    });
    assert_has_issue(
        &json,
        "entities[2] (bubble)",
        "cannot share a scene with a black hole",
    );
    let nine = s4_with(|v| {
        let entities = v["entities"].as_array_mut().unwrap();
        for i in 0..9 {
            entities.push(json!({
                "kind": "warp_bubble", "centre": [1000.0 * f64::from(i), 0.0, 5.0], "radius": 5.0,
                "wall": 1.0, "speed": 0.5, "direction": [0.0, 0.0, -1.0], "clock_rate": 1.0
            }));
        }
    });
    assert_only_issue(&nine, "entities[10]", "at most 8 warp_bubble entities");
}

// Value: protects=the scene validator refuses a camera where space streams faster than light (the GPU's tetrad and the oracle's camera frame have no static observer there), and the sky sphere must enclose every bubble's support; fails_when=the camera check is dropped (the oracle refuses the job later with a vaguer message, the live canvas freezes) or the sky may cut a bubble; why_new=the kind is new (T21, decision R14); seam=metric::FlatSlice::stationarity_frame; no_claim=the site's camera helper, which moves the camera out first (web crate)
#[test]
fn the_camera_needs_a_static_observer_and_the_sky_encloses_the_bubbles() {
    // Under the craft, inside the core: 0.6c flows below light, 1.2c above.
    let under = |speed: f64| {
        bubble_with(|v| {
            v["entities"][2]["speed"] = json!(speed);
            v["camera"]["position"] = json!([1.5, -2.5, 1.7]);
            v["camera"]["look_at"] = json!([0.0, 0.0, 5.0]);
        })
    };
    assert!(scene::parse(&under(0.6)).is_ok());
    assert_only_issue(&under(1.2), "camera.position", "has no static observer");
    // Slow clocks alone keep a static observer: α₀ > 0 and no flow.
    let slow = bubble_with(|v| {
        v["entities"][2]["speed"] = json!(0.0);
        v["entities"][2]["clock_rate"] = json!(0.01);
        v["camera"]["position"] = json!([1.5, -2.5, 1.7]);
    });
    assert!(scene::parse(&slow).is_ok());
    assert_has_issue(
        &bubble_with(|v| v["sky"]["r_sky"] = json!(25.0)),
        "sky.r_sky",
        "must exceed every warp bubble's reach",
    );
}

// Value: protects=a passing ship and track lights are accepted only for an outside camera beside one spherical bubble, with lights beyond the space it bends, and leave a scene without them its revision id; fails_when=passing_bubble drops a check or a false/absent field reaches the canonical JSON; why_new=both fields are new; seam=scene::parse; no_claim=what the renderer draws
#[test]
fn a_passing_ship_and_track_lights_need_an_outside_camera_and_one_round_bubble() {
    let scene_with = |edit: &dyn Fn(&mut serde_json::Value)| -> String {
        let mut v = json!({
            "schema_version": 1, "name": "passing",
            "entities": [
                {"kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0],
                 "radius": 10.0, "wall": 1.8, "speed": 2.0, "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0},
                {"kind": "voyage", "id": "flight", "velocity": [2.0, 0.0, 0.0], "outside": true}
            ],
            "camera": {"model": "pinhole", "time": 37.0, "position": [-74.0, -40.0, 0.0],
                       "look_at": [-74.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                       "vertical_fov_deg": 60.0, "width": 8, "height": 8},
            "sky": {"r_sky": 10000.0, "pattern": "stars"}
        });
        edit(&mut v);
        v.to_string()
    };
    let lights = |radius: f64, spacing: f64| json!({"radius": radius, "spacing": spacing});
    let bare = scene::revision_id(&scene_with(&|_| {})).expect("bare");
    let id = |edit: &dyn Fn(&mut serde_json::Value)| {
        scene::revision_id(&scene_with(edit)).expect("valid passing scene")
    };
    assert_eq!(id(&|v| v["entities"][1]["ship"] = json!(false)), bare);
    assert_ne!(id(&|v| v["entities"][1]["ship"] = json!(true)), bare);
    assert_ne!(
        id(&|v| v["entities"][1]["track_lights"] = lights(28.0, 20.0)),
        bare
    );

    let refused = |edit: &dyn Fn(&mut serde_json::Value), field: &str, message: &str| {
        assert_has_issue(
            &scene_with(edit),
            &format!("entities[1] (flight).{field}"),
            message,
        );
    };
    refused(
        &|v| {
            v["entities"][1]["ship"] = json!(true);
            v["entities"][1]["outside"] = json!(false);
            v["camera"]["position"] = json!([0.0, 0.0, 0.0]);
            v["camera"]["look_at"] = json!([1.0, 0.0, 0.0]);
        },
        "ship",
        "only an outside voyage camera sees it",
    );
    refused(
        &|v| {
            v["entities"][1]["ship"] = json!(true);
            let mut second = v["entities"][0].clone();
            second["id"] = json!("second");
            second["centre"] = json!([200.0, 0.0, 0.0]);
            v["entities"].as_array_mut().unwrap().push(second);
        },
        "ship",
        "needs exactly one bubble, a spherical one",
    );
    // The voyage flies with its bubble, which moves, and not too far.
    for velocity in [json!([0.5, 0.0, 0.0]), json!([0.0, 2.0, 0.0])] {
        refused(
            &|v| v["entities"][1]["velocity"] = velocity.clone(),
            "velocity",
            "the voyage flies with its bubble",
        );
    }
    for (field, value) in [("ship", json!(true)), ("track_lights", lights(28.0, 20.0))] {
        refused(
            &|v| {
                v["entities"][1][field] = value.clone();
                v["entities"][0]["speed"] = json!(0.0);
                v["entities"][1]["velocity"] = json!([0.0, 0.0, 0.0]);
            },
            field,
            "needs a bubble that moves",
        );
    }
    refused(
        &|v| {
            v["entities"][1]["track_lights"] = lights(28.0, 20.0);
            v["camera"]["time"] = json!(1e10);
        },
        "track_lights",
        "of the track's start",
    );
    refused(
        &|v| {
            v["entities"][1]["track_lights"] = lights(28.0, 20.0);
            v["camera"]["position"] = json!([0.0, -20.0, 0.0]);
        },
        "track_lights",
        "the camera must be more than 24.97",
    );
    refused(
        &|v| {
            v["entities"][0] = json!({"kind": "lapse_lobe", "id": "slow", "centre": [0.0, 0.0, 0.0],
                                      "radius": 10.0, "wall": 1.8, "clock_rate": 0.9});
        },
        "outside",
        "needs a warp_bubble to watch",
    );
    // A direction need not be a unit vector.
    id(&|v| v["entities"][0]["direction"] = json!([3.0, 0.0, 0.0]));
    // The bubble bends space out to 24.97.
    for (radius, spacing, field) in [
        (24.9, 20.0, "track_lights.radius"),
        (2e4, 20.0, "track_lights.radius"),
        (28.0, 0.5, "track_lights.spacing"),
        (28.0, 2e4, "track_lights.spacing"),
    ] {
        refused(
            &|v| v["entities"][1]["track_lights"] = lights(radius, spacing),
            field,
            "must be",
        );
    }
}

// Value: protects=voyage scenes enforce count, exclusivity, velocity/distance/galaxy bounds, hdr canonical omission, and SR vs comoving static-observer rules; fails_when=any voyage_entities rule is dropped, hdr:false changes revision id, or a voyage without a bubble at or past c passes validation or is reported as a warp bubble's flow; why_new=crates/scene/tests/validate.rs has zero tests for Entity::Voyage or voyage_entities; seam=none; no_claim=GPU voyage shading and Doppler colors (env_voyage.wgsl)
#[test]
fn voyage_entity_validation_defaults_and_comoving_camera_placement() {
    let voyage_scene = |edit: &dyn Fn(&mut serde_json::Value)| -> String {
        let mut v = json!({
            "schema_version": 1,
            "name": "voyage-test",
            "entities": [
                {
                    "kind": "voyage",
                    "id": "flight",
                    "velocity": [0.5, 0.0, 0.0]
                }
            ],
            "camera": {
                "model": "pinhole",
                "time": 0.0,
                "position": [0.0, 0.0, 0.0],
                "look_at": [1.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0],
                "vertical_fov_deg": 75.0,
                "width": 320,
                "height": 180
            },
            "sky": { "r_sky": 10000.0, "pattern": "stars" }
        });
        edit(&mut v);
        serde_json::to_string(&v).expect("serialisable")
    };

    // Defaults and canonical hdr:false omission preserve revision id; hdr:true changes it.
    let base_text = voyage_scene(&|_| {});
    let hdr_false = voyage_scene(&|v| v["entities"][0]["hdr"] = json!(false));
    let hdr_true = voyage_scene(&|v| v["entities"][0]["hdr"] = json!(true));
    let parsed = scene::parse(&base_text).expect("valid SR voyage scene");
    let voyage = parsed.voyage().expect("voyage entity");
    assert_eq!(voyage.distance, 0.0);
    assert!(voyage.doppler && voyage.galaxy && voyage.starfield);
    // The site's defaults (site/src/live/voyage.ts), so the poster and the
    // live canvas place the same galaxy.
    assert_eq!((voyage.galaxy_distance, voyage.galaxy_radius), (72.0, 12.5));
    assert!(!voyage.hdr);
    assert!(!voyage.bloom && !voyage.auto_exposure && !voyage.vignette);
    // Canonical omission of false camera-optics booleans preserves revision id;
    // enabling any one of them changes it.
    for field in ["bloom", "auto_exposure", "vignette"] {
        let with_false = voyage_scene(&|v| v["entities"][0][field] = json!(false));
        let with_true = voyage_scene(&|v| v["entities"][0][field] = json!(true));
        assert_eq!(
            scene::revision_id(&with_false).unwrap(),
            scene::revision_id(&base_text).unwrap(),
            "{field}: false must match omitted revision id"
        );
        assert_ne!(
            scene::revision_id(&with_true).unwrap(),
            scene::revision_id(&base_text).unwrap(),
            "{field}: true must produce a distinct revision id"
        );
    }
    assert_eq!(
        parsed
            .flat_slice()
            .expect("boosted SR slice")
            .background_shift(),
        [-0.5, 0.0, 0.0]
    );
    assert_eq!(
        scene::revision_id(&base_text).unwrap(),
        scene::revision_id(&hdr_false).unwrap()
    );
    assert_ne!(
        scene::revision_id(&base_text).unwrap(),
        scene::revision_id(&hdr_true).unwrap()
    );

    // Zero-velocity voyage without a warp bubble reduces to Minkowski (flat_slice is None).
    let at_rest = scene::parse(&voyage_scene(&|v| {
        v["entities"][0]["velocity"] = json!([0.0, 0.0, 0.0]);
    }))
    .expect("at-rest voyage");
    assert!(at_rest.flat_slice().is_none());

    // Without a warp bubble the ship is a rocket in flat space: at or past c
    // its speed rule says so (not the camera's warp-bubble flow message),
    // whereas a matching comoving warp bubble cancels the shift inside the core.
    for speed in [1.0, 2.0] {
        assert_only_issue(
            &voyage_scene(&|v| v["entities"][0]["velocity"] = json!([speed, 0.0, 0.0])),
            "entities[0] (flight).velocity",
            "a voyage without a warp_bubble is a rocket in flat space and must fly below light speed",
        );
    }
    assert!(
        scene::parse(&voyage_scene(&|v| {
            v["entities"][0]["velocity"] = json!([0.9999, 0.0, 0.0])
        }))
        .is_ok()
    );
    let comoving = voyage_scene(&|v| {
        v["entities"][0]["velocity"] = json!([2.0, 0.0, 0.0]);
        v["entities"].as_array_mut().unwrap().push(json!({
            "kind": "warp_bubble",
            "id": "bubble",
            "centre": [0.0, 0.0, 0.0],
            "radius": 10.0,
            "wall": 1.8,
            "speed": 2.0,
            "direction": [1.0, 0.0, 0.0],
            "clock_rate": 1.0
        }));
    });
    assert!(scene::parse(&comoving).is_ok());

    // At most one voyage per scene.
    assert_only_issue(
        &voyage_scene(&|v| {
            v["entities"].as_array_mut().unwrap().push(json!({
                "kind": "voyage",
                "id": "flight2",
                "velocity": [0.2, 0.0, 0.0]
            }));
        }),
        "entities[1] (flight2)",
        "at most one voyage per scene, already have entities[0] (flight)",
    );

    // Exclusivity with black_hole and environment.
    assert_has_issue(
        &voyage_scene(&|v| {
            v["entities"].as_array_mut().unwrap().push(json!({
                "kind": "black_hole",
                "id": "bh",
                "mass": 1.0,
                "spin": 0.0,
                "position": [0.0, 0.0, 0.0]
            }));
        }),
        "entities[0] (flight)",
        "cannot share a scene with a black hole",
    );
    assert_has_issue(
        &voyage_scene(&|v| {
            v["entities"].as_array_mut().unwrap().push(json!({
                "kind": "environment",
                "id": "site",
                "site": "arizona",
                "terrain": [],
                "sun": { "elevation_deg": 35.0, "azimuth_deg": 120.0 }
            }));
            v["sky"]["r_sky"] = json!(100000.0);
        }),
        "entities[0] (flight)",
        "cannot share a scene with an environment",
    );

    // Numeric parameter bounds.
    let cases: [(&str, serde_json::Value, &str); 9] = [
        (
            "velocity",
            json!([101.0, 0.0, 0.0]),
            "speed must be finite and at most 100 c",
        ),
        (
            "distance",
            json!(1_000_001.0),
            "must be finite and in [-1e6, 1e6]",
        ),
        (
            "distance",
            json!(-1_000_001.0),
            "must be finite and in [-1e6, 1e6]",
        ),
        (
            "galaxy_distance",
            json!(0.0),
            "must be finite and in (0, 1e5]",
        ),
        (
            "galaxy_distance",
            json!(-5.0),
            "must be finite and in (0, 1e5]",
        ),
        (
            "galaxy_distance",
            json!(100_001.0),
            "must be finite and in (0, 1e5]",
        ),
        (
            "galaxy_radius",
            json!(0.0),
            "must be finite and in (0, 1e4]",
        ),
        (
            "galaxy_radius",
            json!(-1.0),
            "must be finite and in (0, 1e4]",
        ),
        (
            "galaxy_radius",
            json!(10_001.0),
            "must be finite and in (0, 1e4]",
        ),
    ];
    for (field, value, fragment) in cases {
        assert_only_issue(
            &voyage_scene(&|v| v["entities"][0][field] = value.clone()),
            &format!("entities[0] (flight).{field}"),
            fragment,
        );
    }

    // Pure-SR velocity too close to 1.0 c rounds |β| to 1.0 in f32 and must be rejected.
    assert_only_issue(
        &voyage_scene(&|v| v["entities"][0]["velocity"] = json!([0.99999999, 0.0, 0.0])),
        "entities[0] (flight).velocity",
        "the f32 GPU's margin",
    );
}

// Value: protects=a voyage scene file without galaxy_distance or galaxy_radius renders the same galaxy in `warp-sim render` (its poster) as on the live canvas; fails_when=the Rust serde defaults in crates/scene/src/model.rs and DEFAULT_GALAXY_DISTANCE / DEFAULT_GALAXY_RADIUS in site/src/live/voyage.ts drift apart; why_new=code review found 34 / 7.5 in Rust against 72 / 12.5 on the site; seam=a textual read of the site's TypeScript constants; no_claim=the galaxy's pixels
#[test]
fn voyage_galaxy_defaults_match_the_site() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/src/live/voyage.ts");
    let source = std::fs::read_to_string(&path).expect("site/src/live/voyage.ts");
    let constant = |name: &str| -> f64 {
        let prefix = format!("export const {name} = ");
        let line = source
            .lines()
            .find_map(|l| l.trim().strip_prefix(prefix.as_str()))
            .unwrap_or_else(|| panic!("{name} in {}", path.display()));
        line.trim_end_matches(';').trim().parse().expect("a number")
    };
    let parsed = scene::parse(
        &json!({
            "schema_version": 1,
            "name": "voyage-defaults",
            "entities": [{ "kind": "voyage", "velocity": [0.5, 0.0, 0.0] }],
            "camera": {
                "model": "pinhole",
                "time": 0.0,
                "position": [0.0, 0.0, 0.0],
                "look_at": [1.0, 0.0, 0.0],
                "up": [0.0, 0.0, 1.0],
                "vertical_fov_deg": 75.0,
                "width": 320,
                "height": 180
            },
            "sky": { "r_sky": 10000.0, "pattern": "stars" }
        })
        .to_string(),
    )
    .expect("valid voyage scene");
    let voyage = parsed.voyage().expect("voyage entity");
    assert_eq!(voyage.galaxy_distance, constant("DEFAULT_GALAXY_DISTANCE"));
    assert_eq!(voyage.galaxy_radius, constant("DEFAULT_GALAXY_RADIUS"));
}

#[test]
fn shift_and_lapse_lobes_compose_and_enforce_lapse_positivity() {
    let composed = with(|v| {
        v["entities"] = json!([
            {
                "kind": "shift_lobe",
                "id": "shift",
                "centre": [0.0, 0.0, 0.0],
                "radius": 6.0,
                "wall": 2.0,
                "strength": 0.5,
                "aim": [0.0, 0.0, 1.0]
            },
            {
                "kind": "lapse_lobe",
                "id": "lapse",
                "centre": [0.0, 0.0, 0.0],
                "radius": 6.0,
                "wall": 2.0,
                "clock_rate": 0.6
            }
        ]);
    });
    let parsed = scene::parse(&composed).expect("valid shift + lapse lobe scene");
    assert_eq!(parsed.shift_lobes().count(), 1);
    assert_eq!(parsed.lapse_lobes().count(), 1);
    let slice = parsed.flat_slice().expect("composed flat slice");
    // At the core, α = 0.6 and β = (0, 0, 0.5) => g_00 = -0.36 + 0.25 = -0.11.
    let g = metric::MetricProvider::metric(&slice, &[0.0, 0.0, 0.0, 0.0]);
    assert!((g[0][0] - (-0.11)).abs() < 1e-3);
    assert!((g[0][3] - (-0.5)).abs() < 1e-3);

    // Two overlapping lapse lobes whose deficits sum to >= 1 fail validation.
    let bad_lapse = with(|v| {
        v["entities"] = json!([
            {
                "kind": "lapse_lobe",
                "id": "l1",
                "centre": [0.0, 0.0, 0.0],
                "radius": 6.0,
                "wall": 2.0,
                "clock_rate": 0.4
            },
            {
                "kind": "lapse_lobe",
                "id": "l2",
                "centre": [0.0, 0.0, 0.0],
                "radius": 6.0,
                "wall": 2.0,
                "clock_rate": 0.4
            }
        ]);
    });
    assert_has_issue(&bad_lapse, "entities[0] (l1)", "lapse");
}

#[test]
fn test_particle_set_parses_and_validates_bounds() {
    let valid = with(|v| {
        v["entities"].as_array_mut().unwrap().push(json!({
            "kind": "test_particle_set",
            "id": "rake",
            "medium": "air",
            "origin": [0.0, -15.0, 0.0],
            "span": [8.0, 0.0, 0.0],
            "velocity": [0.0, 0.2, 0.0],
            "count": 9,
            "duration": 40.0
        }));
    });
    let parsed = scene::parse(&valid).expect("valid test_particle_set");
    assert_eq!(parsed.test_particle_sets().count(), 1);

    let invalid = with(|v| {
        v["entities"].as_array_mut().unwrap().push(json!({
            "kind": "test_particle_set",
            "id": "bad",
            "origin": [0.0, -15.0, 0.0],
            "span": [-1.0, 0.0, 0.0],
            "velocity": [0.0, 0.2, 0.0],
            "count": 0,
            "duration": -5.0
        }));
    });
    assert_has_issue(&invalid, "entities[1] (bad).span", "must be in [0,");
    assert_has_issue(&invalid, "entities[1] (bad).count", "must be in 1..=");
    assert_has_issue(&invalid, "entities[1] (bad).duration", "must be finite");
}

#[test]
fn lattice_parses_and_validates_bounds() {
    let valid = with(|v| {
        v["entities"].as_array_mut().unwrap().push(json!({
            "kind": "lattice",
            "id": "grid",
            "spacing": 8.0,
            "extent": 36.0,
            "phase": 9.0,
            "flow_mode": "river",
            "speed_color": true,
            "dots_per_edge": 20
        }));
    });
    let parsed = scene::parse(&valid).expect("valid lattice");
    let lat = parsed.lattice().expect("lattice entity");
    assert_eq!(lat.spacing, 8.0);
    assert_eq!(lat.flow_mode, scene::LatticeFlowMode::River);

    // Flat space with a lattice is also valid.
    let flat = with(|v| {
        v["entities"] = json!([{
            "kind": "lattice",
            "id": "flat-grid",
            "flow_mode": "edge"
        }]);
    });
    let parsed_flat = scene::parse(&flat).expect("valid flat lattice");
    assert!(parsed_flat.black_hole().is_none());
    assert_eq!(
        parsed_flat.lattice().unwrap().flow_mode,
        scene::LatticeFlowMode::Edge
    );

    let invalid = with(|v| {
        v["entities"].as_array_mut().unwrap().push(json!({
            "kind": "lattice",
            "id": "bad",
            "spacing": 0.2,
            "extent": 0.1,
            "dots_per_edge": 2
        }));
    });
    assert_has_issue(&invalid, "entities[1] (bad).spacing", "must be finite");
    assert_has_issue(&invalid, "entities[1] (bad).extent", "larger than spacing");
    assert_has_issue(
        &invalid,
        "entities[1] (bad).dots_per_edge",
        "must be in [4, 48]",
    );

    // A lattice with more than 32 cells per radius would overrun the
    // shader's bounded grid walk, so its far side would go missing.
    let too_fine = with(|v| {
        v["entities"].as_array_mut().unwrap().push(json!({
            "kind": "lattice",
            "id": "fine",
            "spacing": 1.0,
            "extent": 40.0
        }));
    });
    assert_has_issue(
        &too_fine,
        "entities[1] (fine).extent",
        "at most 32.0 times spacing",
    );
}

// Value: protects=the scene validator refuses a lattice the GPU cannot paint: a second lattice, one beside a voyage, an environment, a warp bubble or an accretion disk, one past the sky, a phase past 1e6; fails_when=a lattice_entities conflict check or bound is dropped, so the scene parses and GpuJob::validate fails later (or the f32 phase loses all precision); why_new=only the single-entity bounds were tested; seam=none; no_claim=what the lattice looks like (GPU tests)
#[test]
fn lattice_refuses_what_it_cannot_share_a_scene_with() {
    let lattice = |id: &str| json!({ "kind": "lattice", "id": id });
    let push = |v: &mut serde_json::Value, e: serde_json::Value| {
        v["entities"].as_array_mut().unwrap().push(e);
    };

    assert_only_issue(
        &with(|v| {
            push(v, lattice("grid"));
            push(v, lattice("grid2"));
        }),
        "entities[2] (grid2)",
        "at most one lattice per scene, already have entities[1] (grid)",
    );
    assert_only_issue(
        &with(|v| {
            v["entities"][0]["disk"] = json!({"outer_radius": 20.0, "temperature": 4500.0});
            push(v, lattice("grid"));
        }),
        "entities[1] (grid)",
        "cannot share a scene with an accretion disk on entities[0] (bh)",
    );
    assert_has_issue(
        &with(|v| {
            v["entities"] = json!([
                { "kind": "voyage", "id": "flight", "velocity": [0.5, 0.0, 0.0] },
                lattice("grid")
            ]);
        }),
        "entities[1] (grid)",
        "cannot share a scene with a voyage, have entities[0] (flight)",
    );
    assert_has_issue(
        &s4_with(|v| push(v, lattice("grid"))),
        "entities[2] (grid)",
        "cannot share a scene with an environment, have entities[0] (site)",
    );
    assert_has_issue(
        &with(|v| {
            v["entities"] = json!([
                {
                    "kind": "warp_bubble", "id": "bubble", "centre": [0.0, 0.0, 0.0],
                    "radius": 10.0, "wall": 1.0, "speed": 0.5,
                    "direction": [1.0, 0.0, 0.0], "clock_rate": 1.0
                },
                lattice("grid")
            ]);
        }),
        "entities[1] (grid)",
        "lattice lives on a black hole or flat spacetime, have entities[0] (bubble)",
    );

    // The outer sphere stays inside the sky; the phase stays where f32 still
    // resolves a fraction of M.
    assert_only_issue(
        &with(|v| {
            v["sky"]["r_sky"] = json!(100.0);
            push(
                v,
                json!({ "kind": "lattice", "id": "grid", "extent": 150.0 }),
            );
        }),
        "entities[1] (grid).extent",
        "smaller than 100",
    );
    assert_only_issue(
        &with(|v| push(v, json!({ "kind": "lattice", "id": "grid", "phase": -2e6 }))),
        "entities[1] (grid).phase",
        "must be finite and in [-1e6, 1e6]",
    );
}

/// The lattice's wave mode takes the pair's block with its defaults, and
/// refuses what the shader cannot draw or the formulas do not describe.
#[test]
fn a_lattice_wave_needs_flat_space_and_a_pair_the_formulas_describe() {
    let lattice = |wave: serde_json::Value| {
        with(|v| {
            v["entities"] = json!([{
                "kind": "lattice", "id": "grid", "flow_mode": "wave", "extent": 100.0,
                "wave": wave
            }]);
        })
    };
    let scene = scene::parse(&lattice(json!({}))).expect("a wave with its defaults");
    let wave = scene.lattice().unwrap().wave.clone().unwrap();
    assert_eq!((wave.total_mass, wave.separation), (1.0, 10.0));
    assert!(wave.reference && !wave.inspiral);
    // Exactly 6 M apart, though 6 * 1.1 is more than 6.6 in f64.
    let closest = json!({ "total_mass": 1.1, "separation": 6.6, "magnification": 30.0 });
    scene::parse(&lattice(closest)).expect("the closest pair");

    for (wave, field, message) in [
        (
            json!({ "total_mass": 0.0 }),
            "wave.total_mass",
            "must be finite and in [",
        ),
        (
            json!({ "separation": 5.0 }),
            "wave.separation",
            "in [6.0, 100] times",
        ),
        (json!({ "slab": -1.0 }), "wave.slab", "in [0, 1e4]"),
        (
            json!({ "magnification": 500.0 }),
            "wave.magnification",
            "folding over itself",
        ),
        // Fine for a steady orbit, but the shrinking one grows steeper.
        (
            json!({ "magnification": 60.0, "inspiral": true }),
            "wave.magnification",
            "folding over itself",
        ),
        // A wave shorter than a cube, whose orbit an f32 shader cannot hold.
        (
            json!({ "total_mass": 1e-12, "separation": 1e-11 }),
            "spacing",
            "its shortest wavelength",
        ),
        (
            json!({ "separation": 30.0 }),
            "extent",
            "must be at least 164.3",
        ),
    ] {
        assert_has_issue(
            &lattice(wave),
            &format!("entities[0] (grid).{field}"),
            message,
        );
    }

    let without = with(|v| {
        v["entities"] = json!([{ "kind": "lattice", "id": "grid", "flow_mode": "wave" }]);
    });
    assert_has_issue(
        &without,
        "entities[0] (grid).wave",
        "needs the orbiting pair",
    );
    let elsewhere = with(|v| {
        v["entities"] = json!([{ "kind": "lattice", "id": "grid", "wave": {} }]);
    });
    assert_has_issue(
        &elsewhere,
        "entities[0] (grid).wave",
        "only the wave flow mode",
    );
    let beside_a_hole = with(|v| {
        v["entities"].as_array_mut().unwrap().push(
            json!({ "kind": "lattice", "id": "grid", "flow_mode": "wave", "extent": 100.0, "wave": {} }),
        );
    });
    assert_has_issue(
        &beside_a_hole,
        "entities[1] (grid).flow_mode",
        "in flat space",
    );
}

/// A scene with one wormhole, edited.
fn wormhole_with(edit: impl FnOnce(&mut serde_json::Value)) -> String {
    with(|v| {
        v["entities"] = json!([{
            "kind": "wormhole", "id": "hole", "shape": "interstellar",
            "throat_radius": 2.0, "tunnel_length": 0.04, "lensing_width": 0.4
        }]);
        v["camera"]["position"] = json!([8.0, 0.0, 0.0]);
        edit(v);
    })
}

#[test]
fn a_wormhole_parses_into_its_metric() {
    let scene = scene::parse(&wormhole_with(|_| {})).expect("valid wormhole");
    let hole = scene.wormhole().expect("a wormhole");
    assert_eq!(hole.camera_side, scene::WormholeSide::Near);
    assert_eq!(hole.destination, scene::WormholeDestination::DeepSky);
    let metric::Analytic::Wormhole(w) = scene.analytic() else {
        panic!("{:?}", scene.analytic());
    };
    assert_eq!((w.throat_radius, w.half_length()), (2.0, 0.02));
    let metric::WormholeShape::Interstellar { lensing_mass, .. } = w.shape else {
        panic!("{w:?}");
    };
    // The mouth is one lensing width wider than the throat where its embedding
    // leans at 45 degrees, r' = 1/sqrt 2: at 2(l - a)/(pi M) = tan(pi/(2 sqrt 2)).
    let r = |l: f64| w.circumference_radius(l);
    let lean = std::f64::consts::PI / 8f64.sqrt();
    let l = 0.02 + 0.5 * std::f64::consts::PI * lensing_mass * lean.tan();
    let slope = (r(l + 1e-5) - r(l - 1e-5)) / 2e-5;
    assert!((slope - 0.5f64.sqrt()).abs() < 1e-6, "{slope}");
    assert!((r(l) - 2.0 - 0.4).abs() < 1e-5, "{}", r(l));

    let ellis = wormhole_with(|v| {
        v["entities"] = json!([{
            "kind": "wormhole", "shape": "ellis", "throat_radius": 1.0, "camera_side": "far"
        }]);
    });
    let metric::Analytic::Wormhole(w) = scene::parse(&ellis).expect("Ellis").analytic() else {
        panic!("not a wormhole");
    };
    assert_eq!(
        (w.shape, w.side),
        (metric::WormholeShape::Ellis, metric::WormholeSide::Far)
    );
}

#[test]
fn a_wormhole_refuses_what_it_cannot_be() {
    let hole = "entities[0] (hole)";
    assert_only_issue(
        &wormhole_with(|v| {
            let entity = json!({ "kind": "black_hole", "id": "bh", "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0] });
            v["entities"].as_array_mut().unwrap().push(entity);
        }),
        "entities[1] (bh)",
        "cannot share a scene with a wormhole, have entities[0] (hole)",
    );
    assert_only_issue(
        &wormhole_with(|v| {
            let twin = v["entities"][0].clone();
            v["entities"].as_array_mut().unwrap().push(twin);
            v["entities"][1]["id"] = json!("twin");
        }),
        "entities[1] (twin)",
        "at most one wormhole per scene",
    );
    // It paints the skies of both its sides itself.
    assert_has_issue(
        &wormhole_with(|v| {
            v["sky"]["pattern"] = json!({
                "image": { "asset": "ab".repeat(32), "projection": "panorama" }
            });
        }),
        hole,
        "a picture sky (sky.pattern.image) cannot share a scene with a wormhole yet",
    );
    for (field, value, message) in [
        ("throat_radius", json!(0.0), "must be in (0,"),
        ("throat_radius", json!(-1.0), "must be in (0,"),
        (
            "lensing_width",
            json!(0.0),
            "must be 0.005 to 20.0 throat radii",
        ),
        (
            "lensing_width",
            json!(null),
            "is required by the interstellar shape",
        ),
        (
            "tunnel_length",
            json!(null),
            "is required by the interstellar shape",
        ),
        (
            "tunnel_length",
            json!(41.0),
            "must be 0 or 0.005 to 20.0 throat radii, got 20.5",
        ),
        ("tunnel_length", json!(-1.0), "must be 0 or 0.005"),
    ] {
        assert_has_issue(
            &wormhole_with(|v| v["entities"][0][field] = value.clone()),
            &format!("{hole}.{field}"),
            message,
        );
    }
    assert_has_issue(
        &wormhole_with(|v| v["entities"][0]["shape"] = json!("ellis")),
        &format!("{hole}.lensing_width"),
        "belongs to the interstellar shape",
    );
    // The camera stands on one side of the throat, at the throat at most.
    scene::parse(&wormhole_with(|v| {
        v["camera"]["position"] = json!([2.0, 0.0, 0.0])
    }))
    .expect("a camera in the throat");
    assert_only_issue(
        &wormhole_with(|v| v["camera"]["position"] = json!([1.9, 0.0, 0.0])),
        "camera.position",
        "must be at least the wormhole's throat_radius 2",
    );
}

/// Places are in throat radii (2 here): the camera keeps out of the gas giant
/// and away from the black hole, on the far side only.
#[test]
fn a_camera_keeps_away_from_what_the_wormhole_leads_to() {
    let at = |destination: &str, side: &str, position: [f64; 3]| {
        wormhole_with(|v| {
            v["entities"][0]["destination"] = json!(destination);
            v["entities"][0]["camera_side"] = json!(side);
            v["camera"]["position"] = json!(position);
        })
    };
    for (destination, inside, outside, message) in [
        (
            "gas_giant",
            [-6.0, 24.0, 2.0],
            [-12.0, 0.0, 0.0],
            "is too near the gas giant's surface: the camera must be at least 13.0 throat radii",
        ),
        (
            "black_hole",
            [-120.0, 0.0, -10.0],
            [-110.0, 0.0, 0.0],
            "is too near the black hole: the camera must be at least 3.0 throat radii",
        ),
    ] {
        assert_only_issue(&at(destination, "far", inside), "camera.position", message);
        scene::parse(&at(destination, "far", outside)).expect("a camera that keeps away");
        scene::parse(&at("nebula", "far", inside)).expect("nothing there");
        let near = inside.map(|c: f64| -c);
        scene::parse(&at(destination, "near", near)).expect("nothing on the near side");
    }
    // The sky sphere holds the black hole and its disk, 82.2 throat radii out.
    let under = |destination: &str, r_sky: f64| {
        wormhole_with(|v| {
            v["entities"][0]["destination"] = json!(destination);
            v["sky"]["r_sky"] = json!(r_sky);
        })
    };
    assert_only_issue(
        &under("black_hole", 164.0),
        "sky.r_sky",
        "must exceed the reach of the black hole's disk beyond the wormhole, 164.4",
    );
    scene::parse(&under("black_hole", 165.0)).expect("a sky beyond the hole");
    scene::parse(&under("nebula", 164.0)).expect("no hole to hold");
    let unknown = scene::parse(&at("andromeda", "near", [8.0, 0.0, 0.0]));
    assert!(unknown.unwrap_err().to_string().contains("andromeda"));
}

/// The wormhole scene with a black bounce of mass 1 instead, edited.
fn bounce_with(throat: f64, edit: impl FnOnce(&mut serde_json::Value)) -> String {
    wormhole_with(|v| {
        v["entities"] = json!([{
            "kind": "wormhole", "id": "hole", "shape": "black_bounce",
            "throat_radius": throat, "mass": 1.0
        }]);
        v["camera"]["position"] = json!([10.0, 0.0, 0.0]);
        edit(v);
    })
}

#[test]
fn a_black_bounce_parses_into_its_metric() {
    for (throat, horizon) in [
        (0.01, true),
        (1.5, true),
        (2.0, true),
        (2.01, false),
        (3.5, false),
    ] {
        let scene = scene::parse(&bounce_with(throat, |_| {})).expect("valid");
        let metric::Analytic::Wormhole(w) = scene.analytic() else {
            panic!("not a wormhole");
        };
        let b = w.black_bounce().expect("a black bounce");
        assert_eq!((b.throat, b.mass, b.has_horizon()), (throat, 1.0, horizon));
    }
    let falling = scene::parse(&bounce_with(1.5, |v| {
        v["entities"][0]["beacon"] = json!({ "from": [8.0, 1.0, 0.0], "time": 12.0 });
    }))
    .expect("a beacon");
    let beacon = falling.wormhole().and_then(|w| w.beacon).expect("a beacon");
    assert_eq!((beacon.from, beacon.time), ([8.0, 1.0, 0.0], 12.0));
}

#[test]
fn a_black_bounce_refuses_what_it_cannot_be() {
    let hole = "entities[0] (hole)";
    let set = |field: &'static str, value: serde_json::Value| {
        bounce_with(1.5, move |v| v["entities"][0][field] = value)
    };
    let beacon =
        |from: f64, time: f64| set("beacon", json!({ "from": [from, 0.0, 0.0], "time": time }));
    for (text, field, message) in [
        (
            set("mass", json!(null)),
            "mass",
            "is required by the black_bounce shape",
        ),
        (
            set("mass", json!(-1.0)),
            "mass",
            "must be finite and positive",
        ),
        (
            set("throat_radius", json!(2.005)),
            "throat_radius",
            "must be 0.005 to 2 masses",
        ),
        (
            set("throat_radius", json!(0.001)),
            "throat_radius",
            "must be 0.005 to 2 masses",
        ),
        (
            set("tunnel_length", json!(1.0)),
            "tunnel_length",
            "belongs to the interstellar shape",
        ),
        (
            set("destination", json!("gas_giant")),
            "destination",
            "must be deep_sky or nebula",
        ),
        // The horizon is at 1.5 + sqrt(4 - 2.25) = 2.82.
        (
            beacon(2.8, 1.0),
            "beacon.from",
            "must lie outside the horizon",
        ),
        (beacon(8.0, -1.0), "beacon.time", "must be in [0, 1000"),
    ] {
        assert_has_issue(&text, &format!("{hole}.{field}"), message);
    }
    assert_has_issue(
        &bounce_with(1.5, |v| {
            v["entities"][0]["beacon"] = json!({ "from": [8.0, 0.0, 0.0], "time": 1.0 });
            v["entities"][0]["camera_side"] = json!("far");
        }),
        &format!("{hole}.beacon"),
        "needs the camera on the near side",
    );
    assert_has_issue(
        &wormhole_with(|v| v["entities"][0]["mass"] = json!(1.0)),
        &format!("{hole}.mass"),
        "belongs to the black_bounce shape",
    );
    let camera_at =
        |x: f64| bounce_with(1.5, move |v| v["camera"]["position"] = json!([x, 0.0, 0.0]));
    assert_only_issue(
        &camera_at(2.8),
        "camera.position",
        "must lie strictly outside the black bounce's horizon, 2.82",
    );
    scene::parse(&camera_at(2.85)).expect("a camera just outside");
    // With a = 2m the horizon is the throat itself.
    let at_throat =
        |x: f64| bounce_with(2.0, move |v| v["camera"]["position"] = json!([x, 0.0, 0.0]));
    assert_only_issue(
        &at_throat(2.0),
        "camera.position",
        "must lie strictly outside the black bounce's horizon, 2",
    );
    scene::parse(&at_throat(2.1)).expect("a camera just outside");
    // The light rings of a = 2.5m reach to 2.5 + sqrt(9 - 6.25) = 4.16.
    let under = |r_sky: f64| {
        bounce_with(2.5, move |v| {
            v["camera"]["position"] = json!([2.6, 0.0, 0.0]);
            v["sky"]["r_sky"] = json!(r_sky);
        })
    };
    assert_only_issue(
        &under(4.1),
        "sky.r_sky",
        "must exceed the reach of the black bounce's light rings, 4.15",
    );
    scene::parse(&under(4.2)).expect("a sky just beyond them");
}
