// warp-sim metric probe harness: evaluates the WGSL provider interface at
// given points so a test can compare it with the f64 Rust metric (task T4).
// Concatenated after the metric module by render::shader::probe_source.

// One query point, mirrored by render::layout::ProbeIn.
struct ProbeIn {
    x: vec4f,
    k: vec4f,
}

// The provider's answers at a query point, mirrored by
// render::layout::ProbeOut: g_μν, g^μν, −Γ^μ_αβ k^α k^β and the four flags
// (metric_valid, metric_in_domain, metric_inside_horizon and
// metric_trapped_at_horizon for a ray of Killing energy 1, a camera ray's
// outside any bubble) as 0 or 1, and metric_step_cap moving by k⃗ (x; the
// rest 0).
struct ProbeOut {
    g: mat4x4f,
    g_inv: mat4x4f,
    accel: vec4f,
    flags: vec4u,
    step_cap: vec4f,
}

@group(0) @binding(0) var<storage, read> probe_in: array<ProbeIn>;
@group(0) @binding(1) var<storage, read_write> probe_out: array<ProbeOut>;

@compute @workgroup_size(64)
fn probe_metric(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= arrayLength(&probe_in)) {
        return;
    }
    let q = probe_in[i];
    let m = metric_at(q.x);
    probe_out[i] = ProbeOut(
        m.g,
        m.g_inv,
        geodesic_accel(q.x, q.k),
        vec4u(
            u32(metric_valid(q.x)),
            u32(metric_in_domain(q.x)),
            u32(metric_inside_horizon(q.x)),
            u32(metric_trapped_at_horizon(q.x, q.k, 1.0)),
        ),
        vec4f(metric_step_cap(q.x, q.k.yzw), 0.0, 0.0, 0.0),
    );
}
