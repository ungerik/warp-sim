//! WGSL validation, Naga IR instruction-count analysis, and local Metal GPU
//! probe + throughput spike (Milestone 2, task T13, R3-21).
//!
//! - CI (no GPU): validates every emitted WGSL module with `naga` (standalone,
//!   with `probe.wgsl`, and with `integrator.wgsl`), verifies the `SceneParams`
//!   buffer layout byte for byte, and reports Naga IR expression/local counts
//!   comparing compiled vs hand-written Schwarzschild, Kerr, and FlatSlice.
//! - Local GPU (`WARP_GPU_TESTS=1`): verifies compiled Schwarzschild, Kerr, and
//!   N-entity FlatSlice WGSL on the real GPU against `f64` to relative `1e-5`,
//!   and measures `wgpu` pipeline compile time and GPU evaluation throughput
//!   (compiled vs hand-written Schwarzschild and Kerr).

use std::mem::{offset_of, size_of};
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use metric::wgsl::{
    ENTITY_KERR, ENTITY_SCHWARZSCHILD, ENTITY_WARP_BUBBLE, EntityParams, METRIC_HELPERS_WGSL,
    METRIC_WGSL, SceneParams,
};
use metric::{
    Analytic, BubbleShape, FlatSlice, KerrSchildOrientation, MetricProvider, Schwarzschild,
    TracingDirection, WarpBubble,
};
use metric_compiler::{
    CompileLimits, WGSL_LONE_SOURCE_DEFAULTS, WGSL_PROVIDER_HEADER, compile_flat_slice,
    compile_kerr, compile_schwarzschild, emit_wgsl_provider_module, emit_wgsl_single_provider,
};
use naga::{Module, TypeInner};
use render::layout::{ProbeIn, ProbeOut};
use render::shader;

/// Hand-written milestone-1 Schwarzschild WGSL baseline for the compiler spike
/// (now that `metric::wgsl::METRIC_WGSL` itself is compiler-generated).
fn hand_schwarzschild_wgsl() -> String {
    format!(
        "{WGSL_PROVIDER_HEADER}\n{}{WGSL_LONE_SOURCE_DEFAULTS}",
        r#"
fn outer4(a: vec4f, b: vec4f) -> mat4x4f {
    return mat4x4f(a * b.x, a * b.y, a * b.z, a * b.w);
}
fn has_black_hole() -> bool {
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_SCHWARZSCHILD;
}
fn metric_at(x: vec4f) -> Metric {
    if (!has_black_hole()) { return Metric(ETA, ETA); }
    let mass = scene.entities[0].p0.x;
    let s = scene.ks_sign;
    let r = length(x.yzw);
    let n = x.yzw / r;
    let f = 2.0f * mass / r;
    let l = vec4f(1.0f, s * n);
    let l_up = vec4f(-1.0f, s * n);
    return Metric(ETA + f * outer4(l, l), ETA - f * outer4(l_up, l_up));
}
fn geodesic_accel(x: vec4f, k: vec4f) -> vec4f {
    if (!has_black_hole()) { return vec4f(0.0f); }
    let mass = scene.entities[0].p0.x;
    let s = scene.ks_sign;
    let r = length(x.yzw);
    let n = x.yzw / r;
    let f = 2.0f * mass / r;
    let m_r2 = mass / (r * r);
    let nk = dot(n, k.yzw);
    let kk = dot(k.yzw, k.yzw);
    let l = k.x + s * nk;
    let t = 2.0f * m_r2 * (s * (kk - nk * nk) - nk * l);
    let q = s * t + m_r2 * l * l;
    let radial = -((1.0f - f) * q + s * f * t);
    return vec4f((1.0f + f) * t - s * f * q, radial * n);
}
fn metric_valid(x: vec4f) -> bool {
    let exponent = bitcast<vec4u>(x) & vec4u(0x7f800000u);
    let finite = all(exponent != vec4u(0x7f800000u));
    if (!has_black_hole()) { return finite; }
    return finite && length(x.yzw) > 0.0f;
}
fn metric_inside_horizon(x: vec4f) -> bool {
    if (!has_black_hole()) { return false; }
    return length(x.yzw) < 2.0f * scene.entities[0].p0.x * (1.0f - scene.capture_delta);
}
fn metric_flat_step(x: vec4f, motion: vec3f) -> f32 {
    if (has_black_hole()) { return -1.0f; }
    return NO_STEP_CAP;
}
"#
    )
}

/// Compact hand-written closed-form Kerr-Schild WGSL provider used as the
/// Milestone-2 spike baseline against compiler-emitted Kerr (R3-21).
fn hand_kerr_wgsl() -> String {
    format!(
        "{WGSL_PROVIDER_HEADER}\n{}{WGSL_LONE_SOURCE_DEFAULTS}",
        r#"
fn outer4(a: vec4f, b: vec4f) -> mat4x4f {
    return mat4x4f(a * b.x, a * b.y, a * b.z, a * b.w);
}

fn has_kerr() -> bool {
    return scene.entity_count > 0u && scene.entities[0].kind == ENTITY_KERR;
}

fn metric_at(x: vec4f) -> Metric {
    if (!has_kerr()) { return Metric(ETA, ETA); }
    let m = scene.entities[0].p0.x;
    let a = scene.entities[0].p0.y;
    let s = scene.ks_sign;
    let r = kerr_radius(x, a);
    let r2 = r * r;
    let a2 = a * a;
    let z = x.w;
    let inv_r2_a2 = 1.0f / (r2 + a2);
    let f = (2.0f * m * r * r2) / (r2 * r2 + a2 * z * z);
    let l = vec4f(
        1.0f,
        (s * r * x.y + a * x.z) * inv_r2_a2,
        (s * r * x.z - a * x.y) * inv_r2_a2,
        s * z / r,
    );
    let l_up = vec4f(-1.0f, l.yzw);
    return Metric(ETA + f * outer4(l, l), ETA - f * outer4(l_up, l_up));
}

// Hand-written contracted Kerr-Schild acceleration via:
//   B_ν = ½ (l·k)² ∂_ν f + f (l·k) ∂_ν(l·k) - D_k(f (l·k) l_ν)
//   a^μ = η^μν B_ν - f (l^ν B_ν) l^μ.
fn geodesic_accel(x: vec4f, k: vec4f) -> vec4f {
    if (!has_kerr()) { return vec4f(0.0f); }
    let m = scene.entities[0].p0.x;
    let a = scene.entities[0].p0.y;
    let s = scene.ks_sign;
    let r = kerr_radius(x, a);
    let r2 = r * r;
    let r3 = r * r2;
    let a2 = a * a;
    let z = x.w;
    let denom = r2 * r2 + a2 * z * z;
    let inv_denom = 1.0f / denom;
    let inv_r2_a2 = 1.0f / (r2 + a2);
    let f = 2.0f * m * r3 * inv_denom;

    let lx = (s * r * x.y + a * x.z) * inv_r2_a2;
    let ly = (s * r * x.z - a * x.y) * inv_r2_a2;
    let lz = s * z / r;
    let l = vec4f(1.0f, lx, ly, lz);
    let lk = dot(l, k);
    let flk = f * lk;

    // ∇r = (r^3 x, r^3 y, r z (r^2 + a^2)) / (r^4 + a^2 z^2)
    let dr = vec3f(r3 * x.y, r3 * x.z, r * z * (r2 + a2)) * inv_denom;
    let dk_r = dot(dr, k.yzw);

    // ∇f = [2M r^2 (3 denom - 4 r^4) ∇r - 4M r^3 a^2 z e_z] / denom^2
    let df_dr = 2.0f * m * r2 * (3.0f * denom - 4.0f * r2 * r2) * inv_denom * inv_denom;
    let df = df_dr * dr + vec3f(0.0f, 0.0f, -4.0f * m * r3 * a2 * z * inv_denom * inv_denom);
    let dk_f = dot(df, k.yzw);

    // ∂_i l_x, ∂_i l_y, ∂_i l_z:
    //   dl_x/dr = (s x - 2 r lx) / (r^2 + a^2)
    //   dl_y/dr = (s y - 2 r ly) / (r^2 + a^2)
    //   dl_z/dr = -s z / r^2
    let dlx_dr = (s * x.y - 2.0f * r * lx) * inv_r2_a2;
    let dly_dr = (s * x.z - 2.0f * r * ly) * inv_r2_a2;
    let dlz_dr = -lz / r;

    let grad_lx = dlx_dr * dr + vec3f(s * r * inv_r2_a2, a * inv_r2_a2, 0.0f);
    let grad_ly = dly_dr * dr + vec3f(-a * inv_r2_a2, s * r * inv_r2_a2, 0.0f);
    let grad_lz = dlz_dr * dr + vec3f(0.0f, 0.0f, s / r);

    let grad_lk = k.y * grad_lx + k.z * grad_ly + k.w * grad_lz;
    let dk_l = vec4f(0.0f, dot(grad_lx, k.yzw), dot(grad_ly, k.yzw), dot(grad_lz, k.yzw));
    let dk_lk = dot(dk_l, k);
    let dk_flk = dk_f * lk + f * dk_lk;

    let half_grad_lag = vec4f(0.0f, 0.5f * lk * lk * df + flk * grad_lk);
    let dk_p = dk_flk * l + flk * dk_l;
    let b = half_grad_lag - dk_p;

    let l_up = vec4f(-1.0f, lx, ly, lz);
    let flb = f * dot(l_up, b);
    let eta_b = vec4f(-b.x, b.yzw);
    return eta_b - flb * l_up;
}

fn metric_valid(x: vec4f) -> bool {
    let exponent = bitcast<vec4u>(x) & vec4u(0x7f800000u);
    let finite = all(exponent != vec4u(0x7f800000u));
    if (!has_kerr()) { return finite; }
    return finite && kerr_radius(x, scene.entities[0].p0.y) > 0.0f;
}

fn metric_inside_horizon(x: vec4f) -> bool {
    if (!has_kerr()) { return false; }
    let m = scene.entities[0].p0.x;
    let a = scene.entities[0].p0.y;
    let r_h = m + sqrt(max(m * m - a * a, 0.0f));
    return kerr_radius(x, a) < r_h * (1.0f - scene.capture_delta);
}

fn metric_flat_step(x: vec4f, motion: vec3f) -> f32 {
    if (has_kerr()) { return -1.0f; }
    return NO_STEP_CAP;
}
"#
    )
}

fn validate_wgsl(label: &str, source: &str) -> (Module, f64) {
    let t0 = Instant::now();
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{label} failed to parse:\n{}", e.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap_or_else(|e| panic!("{label} failed naga validation: {e:?}"));
    (module, t0.elapsed().as_secs_f64() * 1e3)
}

#[derive(Debug)]
struct FnIrMetrics {
    expressions: usize,
    locals: usize,
    stmts: usize,
}

fn count_stmts(block: &naga::Block) -> usize {
    let mut n = 0;
    for stmt in block.iter() {
        n += 1;
        match stmt {
            naga::Statement::Block(b) => n += count_stmts(b),
            naga::Statement::If { accept, reject, .. } => {
                n += count_stmts(accept) + count_stmts(reject);
            }
            naga::Statement::Loop {
                body, continuing, ..
            } => {
                n += count_stmts(body) + count_stmts(continuing);
            }
            naga::Statement::Switch { cases, .. } => {
                for c in cases {
                    n += count_stmts(&c.body);
                }
            }
            _ => {}
        }
    }
    n
}

fn fn_ir_metrics(module: &Module, name: &str) -> FnIrMetrics {
    let (_, func) = module
        .functions
        .iter()
        .find(|(_, f)| f.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("fn `{name}` missing"));
    FnIrMetrics {
        expressions: func.expressions.len(),
        locals: func.local_variables.len(),
        stmts: count_stmts(&func.body),
    }
}

#[test]
fn emitted_wgsl_validates_with_naga_and_matches_provider_layout() {
    let schw = compile_schwarzschild(CompileLimits::default()).unwrap();
    let kerr = compile_kerr(CompileLimits::default()).unwrap();
    let flat = compile_flat_slice(CompileLimits::default()).unwrap();

    let full_wgsl = emit_wgsl_provider_module(&schw, &kerr, &flat, METRIC_HELPERS_WGSL);
    // The spike measures the shader that ships, step caps and trap rules
    // included, not a stubbed copy of it.
    assert!(
        full_wgsl == METRIC_WGSL,
        "emit_wgsl_provider_module drifted from the METRIC_WGSL build.rs ships"
    );
    let (module, _) = validate_wgsl("full compiled provider", &full_wgsl);

    // Check SceneParams & EntityParams byte offsets match Rust byte for byte.
    let struct_layout = |name: &str| {
        let ty = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("struct {name} missing"))
            .1;
        match &ty.inner {
            TypeInner::Struct { members, span } => (
                members
                    .iter()
                    .map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize))
                    .collect::<Vec<_>>(),
                *span as usize,
            ),
            other => panic!("{name} is not a struct: {other:?}"),
        }
    };

    let (members, span) = struct_layout("SceneParams");
    assert_eq!(span, size_of::<SceneParams>());
    assert_eq!(
        members,
        vec![
            ("revision".to_owned(), offset_of!(SceneParams, revision)),
            ("r_sky".to_owned(), offset_of!(SceneParams, r_sky)),
            (
                "capture_delta".to_owned(),
                offset_of!(SceneParams, capture_delta)
            ),
            ("ks_sign".to_owned(), offset_of!(SceneParams, ks_sign)),
            (
                "entity_count".to_owned(),
                offset_of!(SceneParams, entity_count)
            ),
            ("bg_shift".to_owned(), offset_of!(SceneParams, bg_shift)),
            ("entities".to_owned(), offset_of!(SceneParams, entities)),
        ]
    );

    let (_, ep_span) = struct_layout("EntityParams");
    assert_eq!(ep_span, size_of::<EntityParams>());

    // Must assemble cleanly with BOTH probe.wgsl and integrator.wgsl + stars!
    let _ = validate_wgsl("compiled probe module", &shader::probe_source(&full_wgsl));
    let _ = validate_wgsl(
        "compiled integrator+stars module",
        &shader::integrator_source(&full_wgsl, &shader::stars_environment()),
    );
}

// The GPU spike below traces with these modules, but only on request; a function
// the integrator has come to ask of the metric is missed here first, in CI.
// Value: protects=the single-metric providers, compiled and hand-written, still satisfy the integrator's provider contract; fails_when=integrator.wgsl or probe.wgsl calls a metric function that WGSL_LONE_SOURCE_DEFAULTS lacks; why_new=only the shipped module was assembled without a GPU, and the spike went stale unnoticed; seam=none; no_claim=the numbers they compute
#[test]
fn single_metric_providers_assemble_with_the_integrator() {
    let schw = compile_schwarzschild(CompileLimits::default()).unwrap();
    let kerr = compile_kerr(CompileLimits::default()).unwrap();
    for (label, provider) in [
        ("hand schwarzschild", hand_schwarzschild_wgsl()),
        ("hand kerr", hand_kerr_wgsl()),
        (
            "compiled schwarzschild",
            emit_wgsl_single_provider(&schw, "ENTITY_SCHWARZSCHILD", false),
        ),
        (
            "compiled kerr",
            emit_wgsl_single_provider(&kerr, "ENTITY_KERR", true),
        ),
    ] {
        validate_wgsl(
            &format!("{label} with the probe"),
            &shader::probe_source(&provider),
        );
        validate_wgsl(
            &format!("{label} with the integrator and stars"),
            &shader::integrator_source(&provider, &shader::stars_environment()),
        );
    }
}

#[test]
fn wgsl_instruction_count_and_naga_compile_report() {
    let schw = compile_schwarzschild(CompileLimits::default()).unwrap();
    let kerr = compile_kerr(CompileLimits::default()).unwrap();
    let flat = compile_flat_slice(CompileLimits::default()).unwrap();

    let schw_wgsl = emit_wgsl_single_provider(&schw, "ENTITY_SCHWARZSCHILD", false);
    let kerr_wgsl = emit_wgsl_single_provider(&kerr, "ENTITY_KERR", true);
    let hand_kerr = hand_kerr_wgsl();
    let full_wgsl = emit_wgsl_provider_module(&schw, &kerr, &flat, METRIC_HELPERS_WGSL);

    let hand_schw = hand_schwarzschild_wgsl();
    let (m_hand_schw, t_hand_schw) = validate_wgsl("hand schwarzschild", &hand_schw);
    let (m_live_metric, t_live_metric) = validate_wgsl("live metric.wgsl", METRIC_WGSL);
    let (m_schw, t_schw) = validate_wgsl("compiled schwarzschild", &schw_wgsl);
    let (m_hand_kerr, t_hand_kerr) = validate_wgsl("hand kerr", &hand_kerr);
    let (m_kerr, t_kerr) = validate_wgsl("compiled kerr", &kerr_wgsl);
    let (m_full, t_full) = validate_wgsl("compiled full", &full_wgsl);

    let hand_schw_acc = fn_ir_metrics(&m_hand_schw, "geodesic_accel");
    let _ = m_live_metric;
    let comp_schw_acc = fn_ir_metrics(&m_schw, "compiled_geodesic_accel");
    let hand_kerr_acc = fn_ir_metrics(&m_hand_kerr, "geodesic_accel");
    let comp_kerr_acc = fn_ir_metrics(&m_kerr, "compiled_geodesic_accel");
    let comp_kerr_met = fn_ir_metrics(&m_kerr, "compiled_metric_at");
    let hand_kerr_met = fn_ir_metrics(&m_hand_kerr, "metric_at");
    let comp_flat_acc = fn_ir_metrics(&m_full, "bubble_geodesic_accel");
    let comp_flat_fld = fn_ir_metrics(&m_full, "bubble_entity_fields");

    eprintln!("\n=== Milestone 2 Metric Compiler Spike: Naga IR & Static Ops ===");
    eprintln!(
        "Schwarzschild accel: hand={hand_schw_acc:?} vs compiled={comp_schw_acc:?} (stats={:?})",
        schw.geodesic_accel.stats()
    );
    eprintln!(
        "Kerr metric_at:      hand={hand_kerr_met:?} vs compiled={comp_kerr_met:?} (stats={:?})",
        kerr.metric_and_inverse.stats()
    );
    eprintln!(
        "Kerr accel:          hand={hand_kerr_acc:?} vs compiled={comp_kerr_acc:?} (stats={:?})",
        kerr.geodesic_accel.stats()
    );
    eprintln!(
        "FlatSlice N-entity:  loop={comp_flat_acc:?}, entity_fields={comp_flat_fld:?} (stats={:?})",
        flat.entity_fields.stats()
    );
    eprintln!(
        "Naga parse+validate: hand_schw={t_hand_schw:.2}ms, live_metric={t_live_metric:.2}ms, \
         comp_schw={t_schw:.2}ms, hand_kerr={t_hand_kerr:.2}ms, comp_kerr={t_kerr:.2}ms, \
         comp_full={t_full:.2}ms"
    );

    // Guard against AD expression blowup: compiled Kerr accel stays compact.
    assert!(
        comp_kerr_acc.expressions < 600,
        "compiled Kerr geodesic_accel blew up: {} Naga expressions",
        comp_kerr_acc.expressions
    );
    assert!(
        comp_schw_acc.expressions < 300,
        "compiled Schwarzschild geodesic_accel blew up: {} Naga expressions",
        comp_schw_acc.expressions
    );
    assert!(comp_kerr_acc.stmts > 0 && comp_kerr_acc.locals < 200);
}

// ---------------------------------------------------------------------------
// Local-only GPU verification & throughput spike (WARP_GPU_TESTS=1)
// ---------------------------------------------------------------------------

struct GpuCtx {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_name: String,
}

fn gpu_ctx() -> Option<GpuCtx> {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU compiler spike");
        return None;
    }
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .expect("WARP_GPU_TESTS=1 needs a GPU adapter");
        let adapter_name = adapter.get_info().name;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .expect("request_device");
        Some(GpuCtx {
            device,
            queue,
            adapter_name,
        })
    })
}

fn run_probe_wgsl(
    ctx: &GpuCtx,
    metric_wgsl: &str,
    params: &SceneParams,
    points: &[([f32; 4], [f32; 4])],
) -> Vec<ProbeOut> {
    let source = shader::probe_source(metric_wgsl);
    let module = ctx
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("compiler spike probe"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
    let pipeline = ctx
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("compiler spike probe pipeline"),
            layout: None,
            module: &module,
            entry_point: Some(shader::PROBE_METRIC),
            compilation_options: Default::default(),
            cache: None,
        });

    let input: Vec<ProbeIn> = points.iter().map(|&(x, k)| ProbeIn { x, k }).collect();
    let out_bytes = (points.len() * size_of::<ProbeOut>()) as u64;
    use wgpu::BufferUsages as U;

    let probe_in = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe_in"),
        size: size_of_val(input.as_slice()) as u64,
        usage: U::STORAGE | U::COPY_DST,
        mapped_at_creation: false,
    });
    let probe_out = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe_out"),
        size: out_bytes,
        usage: U::STORAGE | U::COPY_SRC,
        mapped_at_creation: false,
    });
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe_staging"),
        size: out_bytes,
        usage: U::MAP_READ | U::COPY_DST,
        mapped_at_creation: false,
    });
    let scene_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe_scene"),
        size: size_of::<SceneParams>() as u64,
        usage: U::UNIFORM | U::COPY_DST,
        mapped_at_creation: false,
    });
    ctx.queue
        .write_buffer(&probe_in, 0, bytemuck::cast_slice(&input));
    ctx.queue
        .write_buffer(&scene_buf, 0, bytemuck::bytes_of(params));

    let bg0 = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("probe io"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: probe_in.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: probe_out.as_entire_binding(),
            },
        ],
    });
    let bg1 = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("probe scene"),
        layout: &pipeline.get_bind_group_layout(1),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: scene_buf.as_entire_binding(),
        }],
    });

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg0, &[]);
        pass.set_bind_group(1, &bg1, &[]);
        pass.dispatch_workgroups((points.len() as u32).div_ceil(shader::WORKGROUP_SIZE), 1, 1);
    }
    enc.copy_buffer_to_buffer(&probe_out, 0, &staging, 0, out_bytes);
    ctx.queue.submit([enc.finish()]);

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let data = slice.get_mapped_range().unwrap();
    let out: Vec<ProbeOut> = bytemuck::pod_collect_to_vec(&data);
    drop(data);
    staging.unmap();
    out
}

fn rel_err(a: &[f64], b: &[f64], floor: f64) -> f64 {
    let scale = b.iter().fold(floor, |m, v| m.max(v.abs()));
    let diff = a
        .iter()
        .zip(b)
        .fold(0.0_f64, |m, (x, y)| m.max((x - y).abs()));
    if scale == 0.0 { diff } else { diff / scale }
}

struct Lcg(u64);
impl Lcg {
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn dir(&mut self) -> [f64; 3] {
        let z = 2.0 * self.unit() - 1.0;
        let phi = std::f64::consts::TAU * self.unit();
        let s = (1.0 - z * z).sqrt();
        [s * phi.cos(), s * phi.sin(), z]
    }
}

#[test]
fn gpu_compiled_wgsl_matches_f64_for_schwarzschild_kerr_and_flat_slice() {
    let Some(ctx) = gpu_ctx() else { return };

    let schw = compile_schwarzschild(CompileLimits::default()).unwrap();
    let kerr = compile_kerr(CompileLimits::default()).unwrap();
    let flat = compile_flat_slice(CompileLimits::default()).unwrap();
    let full_wgsl = emit_wgsl_provider_module(&schw, &kerr, &flat, METRIC_HELPERS_WGSL);

    let mut rng = Lcg(0x2026_1214);
    let mut points = Vec::new();
    for i in 0..400 {
        let log_r = -0.5 + 4.5 * (i as f64 / 399.0);
        let r = 10.0_f64.powf(log_r);
        let d = rng.dir();
        let x = [
            (20.0 * rng.unit() - 10.0) as f32,
            (r * d[0]) as f32,
            (r * d[1]) as f32,
            (r * d[2]) as f32,
        ];
        let kd = rng.dir();
        let k = [
            -(1.0 + rng.unit()) as f32,
            kd[0] as f32,
            kd[1] as f32,
            kd[2] as f32,
        ];
        points.push((x, k));
    }

    // 1. Compiled Schwarzschild WGSL vs hand-written f64 Schwarzschild
    for dir in [
        TracingDirection::BackwardNull,
        TracingDirection::ForwardTimelike,
    ] {
        let params = SceneParams::new(
            &Analytic::Schwarzschild { mass: 1.0 },
            dir,
            1e4,
            0.01,
            [0; 32],
        );
        let gpu_out = run_probe_wgsl(&ctx, &full_wgsl, &params, &points);
        let hand = Schwarzschild::new(1.0, KerrSchildOrientation::for_direction(dir));
        let (mut wg, mut wgi, mut wa) = (0.0_f64, 0.0_f64, 0.0_f64);
        for (&(x, k), out) in points.iter().zip(&gpu_out) {
            let x64 = x.map(f64::from);
            let k64 = k.map(f64::from);
            let g32: Vec<f64> = out.g.iter().flatten().map(|&v| f64::from(v)).collect();
            let gi32: Vec<f64> = out.g_inv.iter().flatten().map(|&v| f64::from(v)).collect();
            let a32: Vec<f64> = out.accel.iter().map(|&v| f64::from(v)).collect();
            wg = wg.max(rel_err(&g32, hand.metric(&x64).as_flattened(), 0.0));
            wgi = wgi.max(rel_err(
                &gi32,
                hand.inverse_metric(&x64).as_flattened(),
                0.0,
            ));
            wa = wa.max(rel_err(&a32, &hand.geodesic_acceleration(&x64, &k64), 0.0));
        }
        eprintln!(
            "GPU compiled Schwarzschild ({dir:?}): worst g={wg:e}, g_inv={wgi:e}, accel={wa:e}"
        );
        assert!(wg < 1e-5 && wgi < 1e-5 && wa < 1e-5);
    }

    // 2. Compiled Kerr WGSL (T13) vs compiled f64 Kerr across spins 0.0, 0.5, 0.95, 0.998
    for spin in [0.0_f64, 0.5, 0.95, 0.998] {
        for dir in [
            TracingDirection::BackwardNull,
            TracingDirection::ForwardTimelike,
        ] {
            let mut params = SceneParams::new(&Analytic::Minkowski, dir, 1e4, 0.01, [0; 32]);
            params.entity_count = 1;
            params.entities[0] = EntityParams {
                kind: ENTITY_KERR,
                p0: [1.0, spin as f32, 0.0, 0.0],
                ..Default::default()
            };
            let gpu_out = run_probe_wgsl(&ctx, &full_wgsl, &params, &points);
            let s64 = f64::from(params.ks_sign);
            let p64 = [1.0, f64::from(spin as f32), s64];
            let (mut wg, mut wgi, mut wa) = (0.0_f64, 0.0_f64, 0.0_f64);
            for (&(x, k), out) in points.iter().zip(&gpu_out) {
                let x64 = x.map(f64::from);
                let k64 = k.map(f64::from);
                // Skip points right on the ring singularity r -> 0 (only occurs near ρ=a, z=0)
                let rho2 = x64[1] * x64[1] + x64[2] * x64[2] + x64[3] * x64[3];
                if (rho2.sqrt() - p64[1]).abs() < 0.05 && x64[3].abs() < 0.05 {
                    continue;
                }
                let g32: Vec<f64> = out.g.iter().flatten().map(|&v| f64::from(v)).collect();
                let gi32: Vec<f64> = out.g_inv.iter().flatten().map(|&v| f64::from(v)).collect();
                let a32: Vec<f64> = out.accel.iter().map(|&v| f64::from(v)).collect();
                wg = wg.max(rel_err(
                    &g32,
                    kerr.eval_metric(&x64, &p64).as_flattened(),
                    0.0,
                ));
                wgi = wgi.max(rel_err(
                    &gi32,
                    kerr.eval_inverse_metric(&x64, &p64).as_flattened(),
                    0.0,
                ));
                wa = wa.max(rel_err(
                    &a32,
                    &kerr.eval_geodesic_acceleration(&x64, &k64, &p64),
                    0.0,
                ));
            }
            eprintln!(
                "GPU compiled Kerr a={spin} ({dir:?}): worst g={wg:e}, g_inv={wgi:e}, accel={wa:e}"
            );
            assert!(
                wg < 1e-5 && wgi < 1e-5 && wa < 1e-4,
                "Kerr a={spin}: wg={wg:e} wgi={wgi:e} wa={wa:e}"
            );
        }
    }

    // 3. Compiled N-entity FlatSlice WGSL (2 overlapping bubbles: heart + sphere) vs f64 FlatSlice
    let bubbles = FlatSlice::new(&[
        WarpBubble {
            centre: [1.0, -2.0, 3.0],
            radius: 10.0,
            sigma: 0.5,
            speed: 1.2,
            direction: [0.3, -0.4, -1.0],
            lapse: 0.5,
            shape: BubbleShape::Heart,
        },
        WarpBubble {
            centre: [7.0, 0.0, 0.0],
            radius: 6.0,
            sigma: 0.8,
            speed: 0.5,
            direction: [1.0, 0.0, 0.0],
            lapse: 1.4,
            shape: BubbleShape::Sphere,
        },
    ])
    .unwrap();
    let params = SceneParams::new(
        &Analytic::FlatSlice(bubbles),
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
    let mut b_pts = Vec::new();
    for i in 0..300 {
        let d = rng.dir();
        let r = if i == 0 { 0.0 } else { 15.0 * rng.unit() };
        let x = [
            0.0_f32,
            (1.0 + r * d[0]) as f32,
            (-2.0 + r * d[1]) as f32,
            (3.0 + r * d[2]) as f32,
        ];
        let kd = rng.dir();
        let k = [1.0_f32, kd[0] as f32, kd[1] as f32, kd[2] as f32];
        b_pts.push((x, k));
    }
    let gpu_out = run_probe_wgsl(&ctx, &full_wgsl, &params, &b_pts);
    let max_accel_mag = b_pts
        .iter()
        .map(|&(x, k)| {
            bubbles
                .geodesic_acceleration(&x.map(f64::from), &k.map(f64::from))
                .iter()
                .fold(0.0_f64, |m, v| m.max(v.abs()))
        })
        .fold(0.0_f64, f64::max);
    let (mut wg, mut wa) = (0.0_f64, 0.0_f64);
    for (&(x, k), out) in b_pts.iter().zip(&gpu_out) {
        let x64 = x.map(f64::from);
        let k64 = k.map(f64::from);
        let g32: Vec<f64> = out.g.iter().flatten().map(|&v| f64::from(v)).collect();
        let a32: Vec<f64> = out.accel.iter().map(|&v| f64::from(v)).collect();
        wg = wg.max(rel_err(&g32, bubbles.metric(&x64).as_flattened(), 0.0));
        wa = wa.max(rel_err(
            &a32,
            &bubbles.geodesic_acceleration(&x64, &k64),
            max_accel_mag * 1e-3,
        ));
    }
    eprintln!("GPU compiled N-entity FlatSlice (heart+sphere): worst g={wg:e}, accel={wa:e}");
    assert!(wg < 1e-5 && wa < 1e-4, "FlatSlice: wg={wg:e} wa={wa:e}");
    let _ = (ENTITY_SCHWARZSCHILD, ENTITY_WARP_BUBBLE);
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BenchOut {
    acc: [f32; 4],
}

/// GPU benchmark shader: each invocation runs `ITERS` dependent evaluations of
/// `geodesic_accel` (advancing `x` and `k` slightly each iteration so nothing
/// can be hoisted or dead-code-eliminated), measuring pure metric-evaluation
/// throughput and occupancy on the real GPU.
const BENCH_SUFFIX_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read> bench_in: array<vec4f>;
@group(0) @binding(1) var<storage, read_write> bench_out: array<vec4f>;

@compute @workgroup_size(64)
fn bench_accel(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= arrayLength(&bench_in)) { return; }
    var x = bench_in[i];
    var k = vec4f(-1.0f, 0.6f, -0.5f, 0.6244998f);
    var acc = vec4f(0.0f);
    for (var step = 0u; step < 256u; step++) {
        let a = geodesic_accel(x, k);
        acc += a;
        k += 1e-4f * a;
        x += 1e-3f * k;
    }
    bench_out[i] = acc;
}
"#;

fn bench_gpu_metric(
    ctx: &GpuCtx,
    label: &str,
    metric_wgsl: &str,
    params: &SceneParams,
    n_rays: usize,
) -> (f64, f64, Vec<[f32; 4]>) {
    // 1. Measure full integrator pipeline compile time (metric + stars + integrator).
    let integ_src = shader::integrator_source(metric_wgsl, &shader::stars_environment());
    let t_compile = Instant::now();
    let integ_mod = ctx
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(integ_src.into()),
        });
    let _integ_pipe = ctx
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: None,
            module: &integ_mod,
            entry_point: Some(shader::ADVANCE),
            compilation_options: Default::default(),
            cache: None,
        });
    let compile_ms = t_compile.elapsed().as_secs_f64() * 1e3;

    // 2. Build tight geodesic_accel throughput kernel (256 dependent steps/ray).
    let bench_src = format!("{metric_wgsl}\n{BENCH_SUFFIX_WGSL}");
    let bench_mod = ctx
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bench"),
            source: wgpu::ShaderSource::Wgsl(bench_src.into()),
        });
    let bench_pipe = ctx
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("bench_pipe"),
            layout: None,
            module: &bench_mod,
            entry_point: Some("bench_accel"),
            compilation_options: Default::default(),
            cache: None,
        });

    let mut rng = Lcg(0xbe4c_1234);
    let inputs: Vec<[f32; 4]> = (0..n_rays)
        .map(|i| {
            let r = 3.0 + 25.0 * (i as f64 / n_rays as f64);
            let d = rng.dir();
            [0.0, (r * d[0]) as f32, (r * d[1]) as f32, (r * d[2]) as f32]
        })
        .collect();

    use wgpu::BufferUsages as U;
    let bytes = (n_rays * size_of::<[f32; 4]>()) as u64;
    let in_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bench_in"),
        size: bytes,
        usage: U::STORAGE | U::COPY_DST,
        mapped_at_creation: false,
    });
    let out_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bench_out"),
        size: bytes,
        usage: U::STORAGE | U::COPY_SRC,
        mapped_at_creation: false,
    });
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bench_staging"),
        size: bytes,
        usage: U::MAP_READ | U::COPY_DST,
        mapped_at_creation: false,
    });
    let scene_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bench_scene"),
        size: size_of::<SceneParams>() as u64,
        usage: U::UNIFORM | U::COPY_DST,
        mapped_at_creation: false,
    });
    ctx.queue
        .write_buffer(&in_buf, 0, bytemuck::cast_slice(&inputs));
    ctx.queue
        .write_buffer(&scene_buf, 0, bytemuck::bytes_of(params));

    let bg0 = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("bench_bg0"),
        layout: &bench_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: in_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out_buf.as_entire_binding(),
            },
        ],
    });
    let bg1 = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("bench_bg1"),
        layout: &bench_pipe.get_bind_group_layout(1),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: scene_buf.as_entire_binding(),
        }],
    });

    // Warmup + 5 timed runs; take fastest (per docs/performance.md).
    let mut best_ms = f64::INFINITY;
    for run in 0..6 {
        let t0 = Instant::now();
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&bench_pipe);
            pass.set_bind_group(0, &bg0, &[]);
            pass.set_bind_group(1, &bg1, &[]);
            pass.dispatch_workgroups((n_rays as u32).div_ceil(64), 1, 1);
        }
        if run == 5 {
            enc.copy_buffer_to_buffer(&out_buf, 0, &staging, 0, bytes);
        }
        ctx.queue.submit([enc.finish()]);
        let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        if run > 0 {
            best_ms = best_ms.min(ms);
        }
    }

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let data = slice.get_mapped_range().unwrap();
    let out: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&data);
    drop(data);
    staging.unmap();
    (compile_ms, best_ms, out)
}

#[test]
fn gpu_spike_compile_time_and_throughput_vs_handwritten() {
    let Some(ctx) = gpu_ctx() else { return };

    let schw = compile_schwarzschild(CompileLimits::default()).unwrap();
    let kerr = compile_kerr(CompileLimits::default()).unwrap();
    let flat = compile_flat_slice(CompileLimits::default()).unwrap();
    let schw_wgsl = emit_wgsl_single_provider(&schw, "ENTITY_SCHWARZSCHILD", false);
    let kerr_wgsl = emit_wgsl_single_provider(&kerr, "ENTITY_KERR", true);
    let full_wgsl = emit_wgsl_provider_module(&schw, &kerr, &flat, METRIC_HELPERS_WGSL);
    let hand_kerr = hand_kerr_wgsl();

    let n_rays = 65_536usize;
    let total_evals = (n_rays * 256) as f64;

    let schw_params = SceneParams::new(
        &Analytic::Schwarzschild { mass: 1.0 },
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
    let mut kerr_params = SceneParams::new(
        &Analytic::Minkowski,
        TracingDirection::BackwardNull,
        1e4,
        0.01,
        [0; 32],
    );
    kerr_params.entity_count = 1;
    kerr_params.entities[0] = EntityParams {
        kind: ENTITY_KERR,
        p0: [1.0, 0.9, 0.0, 0.0],
        ..Default::default()
    };

    let hand_schw = hand_schwarzschild_wgsl();
    let (c_hs, t_hs, out_hs) =
        bench_gpu_metric(&ctx, "hand_schwarzschild", &hand_schw, &schw_params, n_rays);
    let (c_cs, t_cs, out_cs) = bench_gpu_metric(
        &ctx,
        "compiled_schwarzschild",
        &schw_wgsl,
        &schw_params,
        n_rays,
    );
    let (c_fs, t_fs, out_fs) =
        bench_gpu_metric(&ctx, "compiled_full_schw", &full_wgsl, &schw_params, n_rays);
    let (c_hk, t_hk, out_hk) =
        bench_gpu_metric(&ctx, "hand_kerr", &hand_kerr, &kerr_params, n_rays);
    let (c_ck, t_ck, out_ck) =
        bench_gpu_metric(&ctx, "compiled_kerr", &kerr_wgsl, &kerr_params, n_rays);
    let (c_fk, t_fk, out_fk) =
        bench_gpu_metric(&ctx, "compiled_full_kerr", &full_wgsl, &kerr_params, n_rays);

    // Check numerical agreement of the 256-step accumulated trajectories between hand & compiled.
    // Over 256 coupled steps starting near r = 3M (photon sphere), single-step f32 rounding
    // (~2e-6) amplifies by ~50-100x, so < 1e-3 verifies identical dynamics.
    let max_diff = |a: &[[f32; 4]], b: &[[f32; 4]]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| {
                let x64 = x.map(f64::from);
                let y64 = y.map(f64::from);
                rel_err(&x64, &y64, 1e-6)
            })
            .fold(0.0_f64, f64::max)
    };
    let schw_diff = max_diff(&out_hs, &out_cs);
    let schw_full_diff = max_diff(&out_hs, &out_fs);
    let kerr_diff = max_diff(&out_hk, &out_ck);
    let kerr_full_diff = max_diff(&out_hk, &out_fk);

    eprintln!(
        "\n=== GPU Throughput & Compile-Time Spike ({}) ===",
        ctx.adapter_name
    );
    eprintln!(
        "Schwarzschild (16.8M evals): hand={t_hs:.2}ms ({:.2} Geval/s, compile {c_hs:.1}ms) | \
         compiled_single={t_cs:.2}ms ({:.2} Geval/s, compile {c_cs:.1}ms, {:.2}x) | \
         compiled_full={t_fs:.2}ms ({:.2} Geval/s, compile {c_fs:.1}ms, {:.2}x) | diff={schw_diff:e}",
        total_evals / (t_hs * 1e6),
        total_evals / (t_cs * 1e6),
        t_cs / t_hs,
        total_evals / (t_fs * 1e6),
        t_fs / t_hs,
    );
    eprintln!(
        "Kerr a=0.9    (16.8M evals): hand={t_hk:.2}ms ({:.2} Geval/s, compile {c_hk:.1}ms) | \
         compiled_single={t_ck:.2}ms ({:.2} Geval/s, compile {c_ck:.1}ms, {:.2}x) | \
         compiled_full={t_fk:.2}ms ({:.2} Geval/s, compile {c_fk:.1}ms, {:.2}x) | diff={kerr_diff:e}",
        total_evals / (t_hk * 1e6),
        total_evals / (t_ck * 1e6),
        t_ck / t_hk,
        total_evals / (t_fk * 1e6),
        t_fk / t_hk,
    );

    assert!(
        schw_diff < 1e-3,
        "Schwarzschild GPU 256-step diff={schw_diff:e}"
    );
    assert!(
        schw_full_diff < 1e-3,
        "Schwarzschild full GPU 256-step diff={schw_full_diff:e}"
    );
    assert!(kerr_diff < 1e-3, "Kerr GPU 256-step diff={kerr_diff:e}");
    assert!(
        kerr_full_diff < 1e-3,
        "Kerr full GPU 256-step diff={kerr_full_diff:e}"
    );
}
