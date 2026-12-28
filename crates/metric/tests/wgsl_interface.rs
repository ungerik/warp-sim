//! The WGSL provider interface checked on the CPU (no GPU needed, so this runs
//! in CI): the module parses and validates with naga, declares the fixed
//! function set with the contracted signatures, and its `SceneParams` layout
//! matches the Rust mirror byte for byte.

use std::mem::{offset_of, size_of};

use metric::wgsl::{EntityParams, METRIC_WGSL, SceneParams};
use metric::{
    Analytic, FlatSlice, TracingDirection, WarpBubble, Wormhole, WormholeShape, WormholeSide,
};
use naga::{Module, ScalarKind, TypeInner, VectorSize};

fn module() -> Module {
    // The wormholes' variants of the module differ in constants.
    parsed(metric::wgsl::wormhole_metric_wgsl());
    parsed(metric::wgsl::black_bounce_metric_wgsl());
    parsed(METRIC_WGSL)
}

fn parsed(source: &str) -> Module {
    let module = naga::front::wgsl::parse_str(source).expect("metric.wgsl parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("metric.wgsl validates");
    module
}

fn struct_layout(module: &Module, name: &str) -> (Vec<(String, u32)>, u32) {
    let ty = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("struct {name} not found"))
        .1;
    match &ty.inner {
        TypeInner::Struct { members, span } => (
            members
                .iter()
                .map(|m| (m.name.clone().unwrap_or_default(), m.offset))
                .collect(),
            *span,
        ),
        other => panic!("{name} is not a struct: {other:?}"),
    }
}

#[test]
fn scene_params_layout_matches_rust() {
    let m = module();
    let (members, span) = struct_layout(&m, "SceneParams");
    assert_eq!(span as usize, size_of::<SceneParams>());
    let expected = [
        ("revision", offset_of!(SceneParams, revision)),
        ("r_sky", offset_of!(SceneParams, r_sky)),
        ("capture_delta", offset_of!(SceneParams, capture_delta)),
        ("ks_sign", offset_of!(SceneParams, ks_sign)),
        ("entity_count", offset_of!(SceneParams, entity_count)),
        ("bg_shift", offset_of!(SceneParams, bg_shift)),
        ("entities", offset_of!(SceneParams, entities)),
    ];
    assert_eq!(members.len(), expected.len());
    for ((name, offset), (want_name, want_offset)) in members.iter().zip(expected) {
        assert_eq!((name.as_str(), *offset as usize), (want_name, want_offset));
    }

    let (members, span) = struct_layout(&m, "EntityParams");
    assert_eq!(span as usize, size_of::<EntityParams>());
    let offsets: Vec<u32> = members.iter().map(|(_, o)| *o).collect();
    assert_eq!(offsets, vec![0, 4, 8, 12, 16, 32, 48, 64]);
    assert_eq!(offset_of!(EntityParams, p0), 16);
    assert_eq!(offset_of!(EntityParams, p1), 32);
    assert_eq!(offset_of!(EntityParams, p2), 48);
    assert_eq!(offset_of!(EntityParams, p3), 64);
}

fn is_vec4f(m: &Module, ty: naga::Handle<naga::Type>) -> bool {
    matches!(
        m.types[ty].inner,
        TypeInner::Vector { size: VectorSize::Quad, scalar } if scalar.kind == ScalarKind::Float && scalar.width == 4
    )
}

fn is_bool(m: &Module, ty: naga::Handle<naga::Type>) -> bool {
    matches!(m.types[ty].inner, TypeInner::Scalar(s) if s.kind == ScalarKind::Bool)
}

fn is_vec3f(m: &Module, ty: naga::Handle<naga::Type>) -> bool {
    matches!(
        m.types[ty].inner,
        TypeInner::Vector { size: VectorSize::Tri, scalar } if scalar.kind == ScalarKind::Float && scalar.width == 4
    )
}

fn is_f32(m: &Module, ty: naga::Handle<naga::Type>) -> bool {
    matches!(m.types[ty].inner, TypeInner::Scalar(s) if s.kind == ScalarKind::Float && s.width == 4)
}

#[test]
fn fixed_function_set_has_the_contracted_signatures() {
    let m = module();
    let find = |name: &str| {
        m.functions
            .iter()
            .find(|(_, f)| f.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("fn {name} missing"))
            .1
    };

    let f = find("metric_at");
    assert_eq!(f.arguments.len(), 1);
    assert!(is_vec4f(&m, f.arguments[0].ty));
    let ret = f.result.as_ref().unwrap().ty;
    assert_eq!(m.types[ret].name.as_deref(), Some("Metric"));

    let f = find("geodesic_accel");
    assert_eq!(f.arguments.len(), 2);
    assert!(is_vec4f(&m, f.arguments[0].ty) && is_vec4f(&m, f.arguments[1].ty));
    assert!(is_vec4f(&m, f.result.as_ref().unwrap().ty));

    for name in [
        "metric_valid",
        "metric_in_domain",
        "metric_inside_horizon",
        "metric_in_trap_region",
    ] {
        let f = find(name);
        assert_eq!(f.arguments.len(), 1, "{name}");
        assert!(is_vec4f(&m, f.arguments[0].ty), "{name}");
        assert!(is_bool(&m, f.result.as_ref().unwrap().ty), "{name}");
    }

    let f = find("metric_step_cap");
    assert_eq!(f.arguments.len(), 2);
    assert!(is_vec4f(&m, f.arguments[0].ty) && is_vec3f(&m, f.arguments[1].ty));
    assert!(is_f32(&m, f.result.as_ref().unwrap().ty));

    let f = find("metric_trap_budget");
    assert!(f.arguments.is_empty());
    assert!(is_f32(&m, f.result.as_ref().unwrap().ty));

    let f = find("metric_trapped_at_horizon");
    assert_eq!(f.arguments.len(), 3);
    assert!(is_vec4f(&m, f.arguments[0].ty) && is_vec4f(&m, f.arguments[1].ty));
    assert!(is_f32(&m, f.arguments[2].ty));
    assert!(is_bool(&m, f.result.as_ref().unwrap().ty));

    let scene = m
        .global_variables
        .iter()
        .find(|(_, v)| v.name.as_deref() == Some("scene"))
        .expect("scene uniform")
        .1;
    let binding = scene.binding.as_ref().expect("scene binding");
    assert_eq!((binding.group, binding.binding), (1, 0));
    assert_eq!(scene.space, naga::AddressSpace::Uniform);
}

#[test]
fn scene_params_pack_the_backward_chart() {
    let p = SceneParams::new(
        &Analytic::Schwarzschild { mass: 2.5 },
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        std::array::from_fn(|i| i as u8),
    );
    assert_eq!(p.ks_sign, -1.0);
    assert_eq!((p.r_sky, p.capture_delta), (1e4, 0.01));
    assert_eq!(p.entity_count, 1);
    assert_eq!(p.entities[0].kind, metric::wgsl::ENTITY_SCHWARZSCHILD);
    assert_eq!(p.entities[0].p0[0], 2.5);
    // The first 16 revision bytes as little-endian words, in order.
    assert_eq!(
        p.revision,
        [0x0302_0100, 0x0706_0504, 0x0b0a_0908, 0x0f0e_0d0c]
    );
    let flat = SceneParams::new(
        &Analytic::Minkowski,
        TracingDirection::ForwardTimelike,
        1e4,
        0.01,
        [0; 32],
    );
    assert_eq!((flat.entity_count, flat.ks_sign), (0, 1.0));
    let kerr = SceneParams::new(
        &Analytic::Kerr {
            mass: 2.0,
            spin: 1.8,
        },
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
    assert_eq!(kerr.entity_count, 1);
    assert_eq!(kerr.entities[0].kind, metric::wgsl::ENTITY_KERR);
    assert_eq!(kerr.entities[0].p0, [2.0, 1.8, 0.0, 0.0]);
    assert_eq!(kerr.ks_sign, -1.0);
    assert_eq!(bytemuck::bytes_of(&flat).len(), 688);
}

/// Each bubble fills one entity slot in order: p0 = (centre, R),
/// p1 = (v ê, σ), p2 = (1 − α₀, q = e^{−2σR}, (1 + q)², support radius),
/// p3 = (the shape's axis −ê, its k: 0 for a sphere, HEART_DIMPLE for the
/// heart).
#[test]
fn scene_params_pack_the_bubbles() {
    let bubble = |x: f64, lapse, shape| WarpBubble {
        centre: [x, 2.0, 3.0],
        radius: 10.0,
        sigma: 0.1,
        speed: 1.5,
        direction: [0.0, 0.0, -2.0],
        lapse,
        shape,
    };
    let bubbles = FlatSlice::new(&[
        bubble(1.0, 0.25, metric::BubbleShape::Sphere),
        bubble(200.0, 2.0, metric::BubbleShape::Heart),
    ])
    .unwrap();
    let p = SceneParams::new(
        &Analytic::FlatSlice(bubbles),
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
    assert_eq!(p.entity_count, 2);
    let q = (-2.0f64).exp();
    for (i, x, deficit) in [(0, 1.0, 0.75), (1, 200.0, -1.0)] {
        let e = p.entities[i];
        assert_eq!(e.kind, metric::wgsl::ENTITY_WARP_BUBBLE);
        assert_eq!(e.p0, [x as f32, 2.0, 3.0, 10.0]);
        assert_eq!(e.p1, [0.0, 0.0, -1.5, 0.1]);
        assert_eq!(
            e.p2[..3],
            [deficit, q as f32, ((1.0 + q) * (1.0 + q)) as f32]
        );
        assert_eq!(e.p2[3], bubbles.support_radius(i) as f32);
        // The shape's axis against the flow, and its k.
        assert_eq!(e.p3[..3], [0.0, 0.0, 1.0]);
    }
    assert_eq!(p.entities[0].p3[3], 0.0);
    assert_eq!(p.entities[1].p3[3], metric::HEART_DIMPLE as f32);
    assert_eq!(p.entities[2], EntityParams::default());
}

/// p0 = (throat radius, half the tunnel's length, opening length, shape),
/// p1.x = 1 on the far side; an Ellis wormhole opens over its throat radius.
#[test]
fn scene_params_pack_the_wormhole() {
    let pack = |shape, side| {
        let wormhole = Wormhole {
            throat_radius: 2.0,
            shape,
            side,
        };
        let p = SceneParams::new(
            &Analytic::Wormhole(wormhole),
            TracingDirection::BackwardNull,
            1e4,
            0.01,
            [0; 32],
        );
        assert_eq!(p.entity_count, 1);
        assert_eq!(p.entities[0].kind, metric::wgsl::ENTITY_WORMHOLE);
        (p.entities[0].p0, p.entities[0].p1)
    };
    assert_eq!(
        pack(WormholeShape::Ellis, WormholeSide::Near),
        ([2.0, 0.0, 2.0, 0.0], [0.0; 4])
    );
    let film = WormholeShape::Interstellar {
        half_length: 0.5,
        lensing_mass: 0.25,
    };
    assert_eq!(
        pack(film, WormholeSide::Far),
        ([2.0, 0.5, 0.25, 1.0], [1.0, 0.0, 0.0, 0.0])
    );
    let bounce = WormholeShape::BlackBounce {
        mass: 0.75,
        orientation: metric::KerrSchildOrientation::Outgoing,
    };
    assert_eq!(
        pack(bounce, WormholeSide::Near),
        ([2.0, 0.0, 0.75, 2.0], [0.0; 4])
    );
}

/// The falling lamp's way fills the slots behind the wormhole's, two samples
/// a vector after the two of its head.
#[test]
fn scene_params_pack_the_beacon() {
    let bounce = metric::BlackBounce {
        throat: 2.5,
        mass: 1.0,
        orientation: metric::KerrSchildOrientation::Outgoing,
    };
    let metric = Analytic::Wormhole(Wormhole {
        throat_radius: 2.5,
        shape: WormholeShape::BlackBounce {
            mass: 1.0,
            orientation: metric::KerrSchildOrientation::Outgoing,
        },
        side: WormholeSide::Near,
    });
    let way = metric::beacon::beacon_way(&bounce, 7.0, 9.0, 20.0);
    let p = SceneParams::new(&metric, TracingDirection::BackwardNull, 1e4, 0.01, [0; 32])
        .with_beacon(&way, [0.6, 0.8, 0.0], 5.0, 0.16);
    assert_eq!(p.entity_count, 1);
    assert_eq!(p.entities[0].p0, [2.5, 0.0, 1.0, 2.0]);
    let vectors: Vec<[f32; 4]> = p.entities[1..]
        .iter()
        .flat_map(|e| [e.p0, e.p1, e.p2, e.p3])
        .collect();
    assert_eq!(
        vectors[0],
        [(5.0 + way.start) as f32, way.spacing as f32, -15.0, 1e30]
    );
    assert_eq!(vectors[1], [0.6, 0.8, 0.0, 0.16]);
    assert_eq!(vectors.len(), 2 + metric::beacon::SAMPLES / 2);
    for (i, sample) in way.samples.iter().enumerate() {
        let v = vectors[2 + i / 2];
        let got = if i % 2 == 0 {
            [v[0], v[1]]
        } else {
            [v[2], v[3]]
        };
        assert_eq!(got, sample.map(|c| c as f32), "sample {i}");
    }
}

/// The entity kind codes and the entity capacity are spelled out on both
/// sides; renumbering one side would make the GPU see flat space.
#[test]
fn entity_constants_match_rust() {
    let m = module();
    let value = |name: &str| {
        let (_, constant) = m
            .constants
            .iter()
            .find(|(_, c)| c.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("const {name} not found"));
        match m.global_expressions[constant.init] {
            naga::Expression::Literal(naga::Literal::U32(v)) => v,
            ref other => panic!("const {name} is not a u32 literal: {other:?}"),
        }
    };
    assert_eq!(value("ENTITY_NONE"), metric::wgsl::ENTITY_NONE);
    assert_eq!(
        value("ENTITY_SCHWARZSCHILD"),
        metric::wgsl::ENTITY_SCHWARZSCHILD
    );
    assert_eq!(
        value("ENTITY_WARP_BUBBLE"),
        metric::wgsl::ENTITY_WARP_BUBBLE
    );
    assert_eq!(value("ENTITY_KERR"), metric::wgsl::ENTITY_KERR);
    assert_eq!(
        value("ENTITY_CHARGED_HOLE"),
        metric::wgsl::ENTITY_CHARGED_HOLE
    );
    assert_eq!(value("ENTITY_WORMHOLE"), metric::wgsl::ENTITY_WORMHOLE);
    assert_eq!(value("ENTITY_BEACON"), metric::wgsl::ENTITY_BEACON);
    assert_eq!(value("MAX_ENTITIES") as usize, metric::wgsl::MAX_ENTITIES);

    // The bubble profile's cutoff, which the shader applies itself, and the
    // constants of its step caps and trap rule.
    use metric::flat_slice::{
        PROFILE_CUTOFF, TRAP_BLUESHIFT, TRAP_CROSSINGS, WALL_CHORD, WALL_SHELL,
    };
    for (name, rust) in [
        ("PROFILE_CUTOFF", PROFILE_CUTOFF),
        ("WALL_SHELL", WALL_SHELL),
        ("WALL_CHORD", WALL_CHORD),
        ("TRAP_CROSSINGS", TRAP_CROSSINGS),
        ("TRAP_BLUESHIFT", TRAP_BLUESHIFT),
    ] {
        let (_, constant) = m
            .constants
            .iter()
            .find(|(_, c)| c.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("const {name} not found"));
        match m.global_expressions[constant.init] {
            naga::Expression::Literal(naga::Literal::F32(v)) => {
                assert_eq!(f64::from(v), rust, "{name}");
            }
            ref other => panic!("{name} is not an f32 literal: {other:?}"),
        }
    }
}
