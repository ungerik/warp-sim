//! The WGSL provider interface checked on the CPU (no GPU needed, so this runs
//! in CI): the module parses and validates with naga, declares the fixed
//! function set with the contracted signatures, and its `SceneParams` layout
//! matches the Rust mirror byte for byte.

use std::mem::{offset_of, size_of};

use metric::wgsl::{EntityParams, METRIC_WGSL, SceneParams};
use metric::{Analytic, TracingDirection};
use naga::{Module, ScalarKind, TypeInner, VectorSize};

fn module() -> Module {
    let module = naga::front::wgsl::parse_str(METRIC_WGSL).expect("metric.wgsl parses");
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
        ("entities", offset_of!(SceneParams, entities)),
    ];
    assert_eq!(members.len(), expected.len());
    for ((name, offset), (want_name, want_offset)) in members.iter().zip(expected) {
        assert_eq!((name.as_str(), *offset as usize), (want_name, want_offset));
    }

    let (members, span) = struct_layout(&m, "EntityParams");
    assert_eq!(span as usize, size_of::<EntityParams>());
    let offsets: Vec<u32> = members.iter().map(|(_, o)| *o).collect();
    assert_eq!(offsets, vec![0, 4, 8, 12, 16, 32, 48]);
    assert_eq!(offset_of!(EntityParams, p0), 16);
    assert_eq!(offset_of!(EntityParams, p1), 32);
    assert_eq!(offset_of!(EntityParams, p2), 48);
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

    for name in ["metric_valid", "metric_in_domain", "metric_inside_horizon"] {
        let f = find(name);
        assert_eq!(f.arguments.len(), 1, "{name}");
        assert!(is_vec4f(&m, f.arguments[0].ty), "{name}");
        assert!(is_bool(&m, f.result.as_ref().unwrap().ty), "{name}");
    }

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
    assert_eq!(bytemuck::bytes_of(&flat).len(), 544);
}
