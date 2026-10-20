//! The assembled shaders checked on the CPU (no GPU needed, so this runs in
//! CI): both modules parse and validate with naga, declare the entry points
//! the pipelines name, bind what the bind group layouts provide, and their
//! structs match the Rust mirrors byte for byte. The termination-class codes
//! match `geodesic::TerminationClass`, the diagnostics-texture contract.

use std::mem::{offset_of, size_of};

use geodesic::TerminationClass;
use metric::wgsl::METRIC_WGSL;
use naga::{Module, TypeInner};
use render::layout::{
    BatchParams, GpuRay, ProbeIn, ProbeOut, RenderParams, STATUS_CLASS_MASK, STATUS_REJECTED,
};
use render::shader;

fn validated(source: &str) -> Module {
    let module = naga::front::wgsl::parse_str(source).expect("module parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("module validates");
    module
}

fn integrator() -> Module {
    validated(&shader::integrator_source(METRIC_WGSL))
}

fn probe() -> Module {
    validated(&shader::probe_source(METRIC_WGSL))
}

/// (member name, offset) of a struct and its size.
fn layout(module: &Module, name: &str) -> (Vec<(String, u32)>, u32) {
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

#[track_caller]
fn assert_layout(module: &Module, name: &str, size: usize, expected: &[(&str, usize)]) {
    let (members, span) = layout(module, name);
    assert_eq!(span as usize, size, "{name} size");
    let got: Vec<(&str, usize)> = members
        .iter()
        .map(|(n, o)| (n.as_str(), *o as usize))
        .collect();
    assert_eq!(got, expected, "{name} members");
}

#[test]
fn ray_layout_matches_rust() {
    assert_layout(
        &integrator(),
        "Ray",
        size_of::<GpuRay>(),
        &[
            ("x", offset_of!(GpuRay, x)),
            ("k", offset_of!(GpuRay, k)),
            ("fx", offset_of!(GpuRay, fx)),
            ("fk", offset_of!(GpuRay, fk)),
            ("h", offset_of!(GpuRay, h)),
            ("ln_facold", offset_of!(GpuRay, ln_facold)),
            ("min_radius", offset_of!(GpuRay, min_radius)),
            ("max_drift", offset_of!(GpuRay, max_drift)),
            ("steps", offset_of!(GpuRay, steps)),
            ("rhs", offset_of!(GpuRay, rhs)),
            ("status", offset_of!(GpuRay, status)),
            ("revision", offset_of!(GpuRay, revision)),
        ],
    );
}

#[test]
fn render_and_batch_params_layouts_match_rust() {
    let m = integrator();
    assert_layout(
        &m,
        "RenderParams",
        size_of::<RenderParams>(),
        &[
            ("origin", offset_of!(RenderParams, origin)),
            ("u", offset_of!(RenderParams, u)),
            ("forward", offset_of!(RenderParams, forward)),
            ("right", offset_of!(RenderParams, right)),
            ("up", offset_of!(RenderParams, up)),
            ("width", offset_of!(RenderParams, width)),
            ("height", offset_of!(RenderParams, height)),
            ("max_steps", offset_of!(RenderParams, max_steps)),
            ("_pad0", offset_of!(RenderParams, _pad0)),
            ("tan_half_fov", offset_of!(RenderParams, tan_half_fov)),
            ("aspect", offset_of!(RenderParams, aspect)),
            ("rtol", offset_of!(RenderParams, rtol)),
            ("atol", offset_of!(RenderParams, atol)),
            ("null_tolerance", offset_of!(RenderParams, null_tolerance)),
            ("length_unit", offset_of!(RenderParams, length_unit)),
            ("_pad1", offset_of!(RenderParams, _pad1)),
            ("_pad2", offset_of!(RenderParams, _pad2)),
        ],
    );
    assert_layout(
        &m,
        "BatchParams",
        size_of::<BatchParams>(),
        &[
            ("offset", offset_of!(BatchParams, offset)),
            ("count", offset_of!(BatchParams, count)),
            ("rhs_budget", offset_of!(BatchParams, rhs_budget)),
            ("probe_count", offset_of!(BatchParams, probe_count)),
        ],
    );
}

#[test]
fn probe_layouts_match_rust() {
    let m = probe();
    assert_layout(
        &m,
        "ProbeIn",
        size_of::<ProbeIn>(),
        &[("x", offset_of!(ProbeIn, x)), ("k", offset_of!(ProbeIn, k))],
    );
    assert_layout(
        &m,
        "ProbeOut",
        size_of::<ProbeOut>(),
        &[
            ("g", offset_of!(ProbeOut, g)),
            ("g_inv", offset_of!(ProbeOut, g_inv)),
            ("accel", offset_of!(ProbeOut, accel)),
            ("flags", offset_of!(ProbeOut, flags)),
        ],
    );
}

fn entry_points(module: &Module) -> Vec<(String, [u32; 3])> {
    module
        .entry_points
        .iter()
        .map(|e| (e.name.clone(), e.workgroup_size))
        .collect()
}

#[test]
fn entry_points_are_the_ones_the_pipelines_name() {
    let wg = [shader::WORKGROUP_SIZE, 1, 1];
    let mut got = entry_points(&integrator());
    got.sort();
    let mut want: Vec<_> = [
        shader::ADVANCE,
        shader::CANCEL,
        shader::GATHER_PROBES,
        shader::INIT_RAYS,
    ]
    .iter()
    .map(|n| (n.to_string(), wg))
    .collect();
    want.sort();
    assert_eq!(got, want);
    assert_eq!(
        entry_points(&probe()),
        vec![(shader::PROBE_METRIC.to_string(), wg)]
    );
}

/// The (group, binding) of every resource the module declares, by name.
fn bindings(module: &Module) -> Vec<(String, u32, u32)> {
    let mut out: Vec<_> = module
        .global_variables
        .iter()
        .filter_map(|(_, v)| {
            let b = v.binding.as_ref()?;
            Some((v.name.clone().unwrap_or_default(), b.group, b.binding))
        })
        .collect();
    out.sort_by_key(|(_, g, b)| (*g, *b));
    out
}

/// The bind group layouts in `device.rs` provide exactly these bindings.
#[test]
fn bindings_match_the_bind_group_layouts() {
    let named = |list: &[(&str, u32, u32)]| -> Vec<(String, u32, u32)> {
        list.iter()
            .map(|(n, g, b)| (n.to_string(), *g, *b))
            .collect()
    };
    assert_eq!(
        bindings(&integrator()),
        named(&[
            ("rays", 0, 0),
            ("image", 0, 1),
            ("diagnostics", 0, 2),
            ("batch", 0, 3),
            ("finished", 0, 4),
            ("probe_pixels", 0, 5),
            ("probe_rays", 0, 6),
            ("scene", 1, 0),
            ("render", 1, 1),
        ])
    );
    assert_eq!(
        bindings(&probe()),
        named(&[("probe_in", 0, 0), ("probe_out", 0, 1), ("scene", 1, 0)])
    );
}

fn u32_constant(module: &Module, name: &str) -> u32 {
    let (_, constant) = module
        .constants
        .iter()
        .find(|(_, c)| c.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("const {name} not found"));
    match module.global_expressions[constant.init] {
        naga::Expression::Literal(naga::Literal::U32(v)) => v,
        ref other => panic!("const {name} is not a u32 literal: {other:?}"),
    }
}

/// The shader writes these codes into the diagnostics texture; renumbering
/// one side would misreport every ray.
#[test]
fn class_codes_match_the_termination_classes() {
    let m = integrator();
    let names = [
        (TerminationClass::Active, "CLASS_ACTIVE"),
        (TerminationClass::Sky, "CLASS_SKY"),
        (TerminationClass::Captured, "CLASS_CAPTURED"),
        (TerminationClass::Hull, "CLASS_HULL"),
        (TerminationClass::MaxSteps, "CLASS_MAX_STEPS"),
        (TerminationClass::StepUnderflow, "CLASS_STEP_UNDERFLOW"),
        (
            TerminationClass::NullDriftExceeded,
            "CLASS_NULL_DRIFT_EXCEEDED",
        ),
        (TerminationClass::OutOfDomain, "CLASS_OUT_OF_DOMAIN"),
        (TerminationClass::InvalidMetric, "CLASS_INVALID_METRIC"),
        (TerminationClass::Cancelled, "CLASS_CANCELLED"),
    ];
    assert_eq!(names.len(), TerminationClass::ALL.len());
    for (class, name) in names {
        assert_eq!(u32_constant(&m, name), class.code(), "{name}");
    }
    assert_eq!(u32_constant(&m, "STATUS_CLASS_MASK"), STATUS_CLASS_MASK);
    assert_eq!(u32_constant(&m, "STATUS_REJECTED"), STATUS_REJECTED);
    assert_eq!(u32_constant(&m, "TRIAL_COST"), render::TRIAL_COST);
}

// Value: protects=the shader's flag colours equal the oracle palette for every non-sky class, so both stills and the D17 colour comparison agree on failure rays; fails_when=a colour in integrator.wgsl class_color or oracle::sky::class_color changes on one side only; why_new=only CAPTURED and MAX_STEPS were compared, and only on a local GPU; seam=none; no_claim=sky colours (compared on the GPU)
#[test]
fn shader_flag_colours_match_the_oracle_palette() {
    let src = shader::INTEGRATOR_WGSL;
    let body = &src[src.find("fn class_color").expect("class_color")..];
    let classes = [
        (TerminationClass::Captured, "CLASS_CAPTURED"),
        (TerminationClass::Hull, "CLASS_HULL"),
        (TerminationClass::MaxSteps, "CLASS_MAX_STEPS"),
        (TerminationClass::StepUnderflow, "CLASS_STEP_UNDERFLOW"),
        (
            TerminationClass::NullDriftExceeded,
            "CLASS_NULL_DRIFT_EXCEEDED",
        ),
        (TerminationClass::OutOfDomain, "CLASS_OUT_OF_DOMAIN"),
        (TerminationClass::InvalidMetric, "CLASS_INVALID_METRIC"),
    ];
    for (class, name) in classes {
        let case = format!("case {name}: {{ return vec3f(");
        let at = body.find(&case).unwrap_or_else(|| panic!("{name}")) + case.len();
        let end = at + body[at..].find(')').expect("closing parenthesis");
        let rgb: Vec<u8> = body[at..end]
            .split(',')
            .map(|v| v.trim().parse::<f32>().expect("a number") as u8)
            .collect();
        assert_eq!(rgb, oracle::sky::class_color(class)[..3], "{name}");
    }
    // Everything else (ACTIVE, CANCELLED) takes the default colour.
    let default = body.find("default: { return vec3f(").expect("default arm");
    assert!(body[default..].starts_with("default: { return vec3f(0.0, 0.0, 96.0)"));
    assert_eq!(
        oracle::sky::class_color(TerminationClass::Cancelled),
        [0, 0, 96, 255]
    );
}
