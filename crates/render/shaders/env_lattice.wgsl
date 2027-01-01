// warp-sim environment module "lattice": a 3D cubic lattice subdividing space
// around a black hole (or flat space for comparison), whose edges are marked
// with luminous dot particles that stream into gravity at the exact
// Gullstrand–Painlevé river speed v(r) = √(2M/r) (Hamilton & Lisle 2008,
// arXiv:gr-qc/0411060).
//
// Concatenated after sky_stars.wgsl and before env_lattice_wave.wgsl by
// render::shader::lattice_environment, compiled only for lattice jobs so other
// scenes pay zero register or compile cost.
//
// Four flow modes (RenderParams.lattice_meta.z):
//   0 (River): continuous 2-phase Gullstrand–Painlevé inflow — cubes start
//              straight and bend dynamically inward as space falls into the
//              event horizon at v = c, seamlessly replenished.
//   1 (Fall):  single pure wave falling dynamically from a straight starting
//              cubic grid at phase = 0 (no double-grid overlap).
//   2 (Edge):  fixed straight 3D cubic lattice (so 100% of visible bending is
//              pure GR light-ray lensing), with dot particles streaming along
//              every cube edge toward the black hole at v(r) = √(2M/r).
//   3 (Wave):  the gravitational wave of an orbiting pair, in flat space
//              (env_lattice_wave.wgsl).

const LATTICE_MODE_RIVER: u32 = 0u;
const LATTICE_MODE_FALL: u32 = 1u;
const LATTICE_MODE_EDGE: u32 = 2u;

// Duration (in units of M) of one Gullstrand–Painlevé cube-infall wave.
const LATTICE_CYCLE_T: f32 = 18.0;
const LATTICE_PI: f32 = 3.14159265359;
const EDGE_FLOW_C0: f32 = 0.8739552;

fn env_sky(d: vec3f, g: f32, pixel: f32) -> vec3f {
    if (render.sky == SKY_STARS) {
        let s = star_sky(d, pixel);
        let lin = lattice_srgb_decode(s) * 0.28;
        return srgb_encode(lin);
    }
    return sky_color(d) / 255.0;
}

// No wormhole in this environment's scenes.
fn env_wormhole_sky(ray: ptr<function, Ray>, far: bool, pixel: f32) -> vec3f {
    return vec3f(0.0);
}
fn env_wormhole_footprint(ray: ptr<function, Ray>) -> f32 { return 0.0; }

fn env_hit(x0: vec3f, x1: vec3f) -> EnvHit {
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
}

fn env_hit_masked(x0: vec3f, x1: vec3f, mask: u32) -> EnvHit {
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
}

fn env_shade(hit: EnvHit, p: vec3f, d: vec3f) -> vec3f {
    return class_color(hit.code) / 255.0;
}

// Never throttle DOPRI5's adaptive steps: env_glow subdivides long river
// chords internally so geodesic integration stays as fast as black-hole.json.
fn env_max_step(x: vec3f, v: vec3f) -> f32 {
    return 3.0e38;
}

fn lattice_bfloat16(v: f32) -> u32 {
    let u = bitcast<u32>(v);
    return (u + 0x7fffu + ((u >> 16u) & 1u)) >> 16u;
}

fn lattice_pack2(v: vec2f) -> f32 {
    return bitcast<f32>(lattice_bfloat16(v.x) | (lattice_bfloat16(v.y) << 16u));
}

fn lattice_unpack2(bits: f32) -> vec2f {
    let u = bitcast<u32>(bits);
    return vec2f(bitcast<f32>(u << 16u), bitcast<f32>(u & 0xffff0000u));
}

fn lattice_srgb_decode(c: vec3f) -> vec3f {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3f(2.4));
    return select(hi, lo, c <= vec3f(0.04045));
}

fn rot_z(p: vec3f, theta: f32) -> vec3f {
    if (abs(theta) < 1e-6) {
        return p;
    }
    let c = cos(theta);
    let s = sin(theta);
    return vec3f(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
}

// Fast x^(2/3) for x > 0.
fn pow_two_thirds(x: f32) -> f32 {
    return exp2(log2(x) * 0.6666667);
}

fn inv_river(p: vec3f, flow_k: f32, spin_dt: f32, mass: f32) -> vec3f {
    if (flow_k <= 0.0) {
        return p;
    }
    let r = length(p);
    if (r <= 1e-5) {
        return p;
    }
    let r32 = r * sqrt(r);
    let r0 = pow_two_thirds(r32 + flow_k);
    var q = p * (r0 / r);
    if (abs(spin_dt) > 1e-6) {
        let twist = -spin_dt / (r32 + 2.0 * mass * sqrt(max(mass, 1e-4)));
        q = rot_z(q, twist);
    }
    return q;
}

fn fwd_river(p0: vec3f, flow_k: f32, spin_dt: f32, mass: f32, r_h: f32) -> vec4f {
    let r0 = length(p0);
    if (flow_k <= 0.0) {
        if (mass > 0.0 && r0 <= r_h) {
            return vec4f(0.0);
        }
        return vec4f(p0, r0);
    }
    if (r0 <= 1e-5) {
        return vec4f(0.0);
    }
    let r0_32 = r0 * sqrt(r0);
    let u = r0_32 - flow_k;
    let rh_32 = r_h * sqrt(r_h);
    if (u <= rh_32) {
        return vec4f(0.0);
    }
    let r = pow_two_thirds(u);
    var q = p0 * (r / r0);
    if (abs(spin_dt) > 1e-6) {
        let twist = spin_dt / (u + 2.0 * mass * sqrt(max(mass, 1e-4)));
        q = rot_z(q, twist);
    }
    return vec4f(q, r);
}

// Analytical Jacobian directional derivative (d fwd_river / d p0) * axis_vec,
// avoiding extra pow() calls when computing the world-space edge tangent.
fn fwd_river_tangent(p0: vec3f, r_w: f32, axis_vec: vec3f, flow_k: f32, spin_dt: f32, mass: f32) -> vec3f {
    if (flow_k <= 0.0) {
        return axis_vec;
    }
    let r0 = max(length(p0), 1e-5);
    let p0_hat = p0 / r0;
    let tang_scale = r_w / r0;
    let rad_scale = sqrt(r0 / max(r_w, 1e-5));
    var t = tang_scale * axis_vec + (rad_scale - tang_scale) * dot(p0_hat, axis_vec) * p0_hat;
    if (abs(spin_dt) > 1e-6) {
        let u = r_w * sqrt(r_w);
        let twist = spin_dt / (u + 2.0 * mass * sqrt(max(mass, 1e-4)));
        t = rot_z(t, twist);
    }
    return t;
}

fn edge_flow_F(u: f32) -> f32 {
    if (u <= 2.5) {
        let h = 0.5 * u;
        let x1 = h * 0.22540333;
        let x2 = h;
        let x3 = h * 1.77459667;
        let f1 = sqrt(sqrt(1.0 + x1 * x1));
        let f2 = sqrt(sqrt(1.0 + x2 * x2));
        let f3 = sqrt(sqrt(1.0 + x3 * x3));
        return h * (0.55555556 * f1 + 0.88888889 * f2 + 0.55555556 * f3);
    }
    let su = sqrt(u);
    let inv_u2 = 1.0 / (u * u);
    return (2.0 / 3.0) * u * su + EDGE_FLOW_C0
        - (0.5 / su) * (1.0 - 0.075 * inv_u2 + 0.02430556 * inv_u2 * inv_u2);
}

fn edge_travel_time(ax: f32, b: f32, inv_sqrt_2m: f32) -> f32 {
    if (b <= 1e-4) {
        return (2.0 / 3.0) * ax * sqrt(ax) * inv_sqrt_2m;
    }
    return b * sqrt(b) * inv_sqrt_2m * edge_flow_F(ax / b);
}

fn lattice_color(r_world: f32, mass: f32, speed_color: bool) -> vec3f {
    let base = vec3f(0.86, 0.92, 1.0);
    if (!speed_color || mass <= 0.0) {
        return base;
    }
    let beta = clamp(sqrt(2.0 * mass / max(r_world, 1e-4)), 0.0, 1.15);
    let warm = smoothstep(0.45, 0.80, beta);
    let hot = smoothstep(0.74, 0.98, beta);
    let gold = vec3f(1.0, 0.80, 0.42);
    let crimson = vec3f(1.0, 0.26, 0.12);
    return mix(mix(base, gold, warm), crimson, hot);
}

fn add_sample(
    p_world: vec3f,
    r_world: f32,
    d2: f32,
    a_phys: f32,
    px_scale: f32,
    gain: f32,
    opacity: f32,
    wave_weight: f32,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    let extent = render.lattice.y;
    if (r_world >= extent) {
        return;
    }
    let cam_dist = length(p_world - render.origin.yzw);
    let near_fade = smoothstep(3.2, 8.5, cam_dist);
    if (near_fade <= 0.0) {
        return;
    }
    let pixel_angle = 2.0 * render.tan_half_fov / f32(render.height);
    let phys_clamped = min(a_phys, cam_dist * 0.0048);
    let px_rad = max(cam_dist, 1.0) * pixel_angle * px_scale;
    let rad = max(phys_clamped, px_rad);
    let x2 = d2 / (rad * rad);
    if (x2 >= 5.5) {
        return;
    }
    let outer_fade = 1.0 - smoothstep(extent * 0.68, extent, r_world);
    let depth_fade = clamp(22.0 / (12.0 + cam_dist), 0.22, 1.0);
    let subpx = clamp(phys_clamped / rad, 0.30, 1.0);
    let shape = exp(-3.8 * x2);
    let strength = shape * subpx * outer_fade * near_fade * depth_fade * wave_weight;
    if (strength <= 1e-4) {
        return;
    }
    let col = lattice_color(r_world, render.lattice_meta.x, render.lattice_meta.w > 0.5);
    let through = exp(-(*depth));
    *rgb += col * (strength * gain * through);
    *depth += strength * opacity;
}

// Fast evaluation of one axis edge inside Voronoi cell c0: at most 1–2
// fwd_river calls per hit edge (and 0 for the 95%+ of cells the ray misses).
fn eval_edge(
    axis: u32,
    c0: vec3f,
    a0: vec3f,
    d0: vec3f,
    t_enter: f32,
    t_exit: f32,
    a_w: vec3f,
    d_w: vec3f,
    seg_len: f32,
    flow_k: f32,
    spin_dt: f32,
    r_h: f32,
    wave_weight: f32,
    tube0_max: f32,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    var o2: vec2f;
    var d2_vec: vec2f;
    var a0_ax: f32;
    var d0_ax: f32;
    var c0_ax: f32;
    var b_perp: f32;
    var axis_vec: vec3f;
    if (axis == 0u) {
        o2 = a0.yz - c0.yz;
        d2_vec = d0.yz;
        a0_ax = a0.x;
        d0_ax = d0.x;
        c0_ax = c0.x;
        b_perp = length(c0.yz);
        axis_vec = vec3f(1.0, 0.0, 0.0);
    } else if (axis == 1u) {
        o2 = a0.xz - c0.xz;
        d2_vec = d0.xz;
        a0_ax = a0.y;
        d0_ax = d0.y;
        c0_ax = c0.y;
        b_perp = length(c0.xz);
        axis_vec = vec3f(0.0, 1.0, 0.0);
    } else {
        o2 = a0.xy - c0.xy;
        d2_vec = d0.xy;
        a0_ax = a0.z;
        d0_ax = d0.z;
        c0_ax = c0.z;
        b_perp = length(c0.xy);
        axis_vec = vec3f(0.0, 0.0, 1.0);
    }

    let A = dot(d2_vec, d2_vec);
    var s_best = 0.5 * (t_enter + t_exit);
    if (A > 1e-10) {
        let B = dot(o2, d2_vec);
        s_best = clamp(-B / A, t_enter, t_exit);
    }
    let perp0 = o2 + s_best * d2_vec;
    if (dot(perp0, perp0) >= tube0_max * tube0_max) {
        return;
    }

    let spacing = render.lattice.x;
    let phase = render.lattice.z;
    let dots_per_edge = render.lattice.w;
    let mass = render.lattice_meta.x;
    let mode = u32(round(render.lattice_meta.z));

    let half_l = 0.5 * spacing;
    let cell_lo = c0_ax - half_l;
    let cell_hi = c0_ax + half_l;
    let x_mid = clamp(a0_ax + s_best * d0_ax, cell_lo, cell_hi);
    var e0_mid = c0;
    if (axis == 0u) {
        e0_mid.x = x_mid;
    } else if (axis == 1u) {
        e0_mid.y = x_mid;
    } else {
        e0_mid.z = x_mid;
    }

    // Map the single closest point on this edge forward to world space.
    let p_mid = fwd_river(e0_mid, flow_k, spin_dt, mass, r_h);
    if (p_mid.w <= 0.0) {
        return;
    }
    // Exact analytical world-space tangent at p_mid.
    let tang = fwd_river_tangent(e0_mid, p_mid.w, axis_vec, flow_k, spin_dt, mass);
    let t_len = length(tang);
    if (t_len < 1e-6) {
        return;
    }
    let t_hat = tang / t_len;

    // Closest approach between world ray (a_w + u*d_w) and local edge tangent
    // line (p_mid + v*t_hat): gives both the filament distance and the exact
    // dot-coordinate offset along the edge.
    let w0 = a_w - p_mid.xyz;
    let b_dot = dot(d_w, t_hat);
    let denom = 1.0 - b_dot * b_dot;
    var u_line = 0.0;
    var v_line = 0.0;
    if (denom > 1e-5) {
        let d_w0 = dot(d_w, w0);
        let t_w0 = dot(t_hat, w0);
        u_line = (b_dot * t_w0 - d_w0) / denom;
        v_line = (t_w0 - b_dot * d_w0) / denom;
    } else {
        u_line = -dot(w0, d_w);
    }

    if (u_line >= 0.0 && u_line < seg_len) {
        let p_edge = p_mid.xyz + v_line * t_hat;
        let diff_line = (a_w + u_line * d_w) - p_edge;
        let d2_line = dot(diff_line, diff_line);
        // Subtle crisp connecting filament so bent cube lines stay razor-sharp.
        add_sample(
            p_edge, length(p_edge), d2_line, spacing * 0.0030, 0.65,
            0.32, 0.16, wave_weight, rgb, depth,
        );
    }

    // Refine starting-grid coordinate along the edge to the world closest point.
    let x_closest = clamp(x_mid + v_line / t_len, cell_lo, cell_hi);
    let dot_step = spacing / dots_per_edge;

    if (mode == LATTICE_MODE_EDGE && mass > 0.0) {
        let inv_sqrt_2m = 1.0 / sqrt(2.0 * mass);
        let dt_dot = dot_step * 2.0;
        let phase_shift = phase / dt_dot;
        let ax_c = abs(x_closest);
        let sgn_c = select(-1.0, 1.0, x_closest >= 0.0);
        let r_c = sqrt(ax_c * ax_c + b_perp * b_perp);
        let v_c = sqrt(2.0 * mass / max(r_c, r_h));
        let phi_c = edge_travel_time(ax_c, b_perp, inv_sqrt_2m) / dt_dot + phase_shift;
        let k0 = i32(round(phi_c));
        for (var dk = -1; dk <= 1; dk++) {
            let dphi = f32(k0 + dk) - phi_c;
            let ax_dot = ax_c + dphi * dt_dot * v_c;
            if (ax_dot < 0.0) {
                continue;
            }
            let x_dot = sgn_c * ax_dot;
            if (x_dot < cell_lo || x_dot >= cell_hi) {
                continue;
            }
            var p_dot = c0;
            if (axis == 0u) {
                p_dot.x = x_dot;
            } else if (axis == 1u) {
                p_dot.y = x_dot;
            } else {
                p_dot.z = x_dot;
            }
            let r_dot = length(p_dot);
            if (r_dot <= r_h) {
                continue;
            }
            let rel = p_dot - a_w;
            let u = dot(rel, d_w);
            if (u < 0.0 || u >= seg_len) {
                continue;
            }
            let diff = rel - u * d_w;
            add_sample(
                p_dot, r_dot, dot(diff, diff), spacing * 0.0068, 0.90,
                1.25, 0.45, wave_weight, rgb, depth,
            );
        }
        return;
    }

    // River / Fall / Flat: check the 2 dots bracketing x_closest using the
    // local tangent expansion (p_mid + (pos0 - x_mid) * tang) — zero extra pow()!
    let k_base = i32(floor(x_closest / dot_step));
    let n_per = i32(round(dots_per_edge));
    for (var dk = 0; dk <= 1; dk++) {
        let k = k_base + dk;
        let pos0 = f32(k) * dot_step;
        if (pos0 < cell_lo || pos0 >= cell_hi) {
            continue;
        }
        let is_vertex = (k % n_per) == 0;
        if (is_vertex && axis != 0u) {
            continue;
        }
        let p_dot = p_mid.xyz + (pos0 - x_mid) * tang;
        let r_dot = length(p_dot);
        if (mass > 0.0 && r_dot <= r_h) {
            continue;
        }
        let rel = p_dot - a_w;
        let u = dot(rel, d_w);
        if (u < 0.0 || u >= seg_len) {
            continue;
        }
        let diff = rel - u * d_w;
        let a_phys = spacing * select(0.0068, 0.0088, is_vertex);
        let gain = select(1.20, 1.55, is_vertex);
        add_sample(
            p_dot, r_dot, dot(diff, diff), a_phys, 0.90,
            gain, 0.45, wave_weight, rgb, depth,
        );
    }
}

fn trace_subseg(
    a_w: vec3f,
    b_w: vec3f,
    d_w: vec3f,
    seg_len: f32,
    flow_k: f32,
    spin_dt: f32,
    r_h: f32,
    wave_weight: f32,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    let spacing = render.lattice.x;
    let mass = render.lattice_meta.x;
    let a0 = inv_river(a_w, flow_k, spin_dt, mass);
    let b0 = inv_river(b_w, flow_k, spin_dt, mass);
    let delta0 = b0 - a0;
    let len0 = length(delta0);
    if (len0 < 1e-6) {
        return;
    }
    let d0 = delta0 / len0;

    let r_a = max(length(a_w), max(r_h, 0.5));
    let r_b = max(length(b_w), max(r_h, 0.5));
    let max_stretch = max(length(a0) / r_a, length(b0) / r_b);
    let pixel_angle = 2.0 * render.tan_half_fov / f32(render.height);
    let max_cam = max(length(a_w - render.origin.yzw), length(b_w - render.origin.yzw));
    let world_rad_max = max(spacing * 0.009, max_cam * pixel_angle * 0.95) * 2.5;
    let tube0_max = min(world_rad_max * max_stretch * 1.4, spacing * 0.45);

    let inv_l = 1.0 / spacing;
    let start_grid = a0 * inv_l + vec3f(0.5);
    var cell = vec3i(floor(start_grid));
    let step_dir = vec3i(
        select(-1, 1, d0.x >= 0.0),
        select(-1, 1, d0.y >= 0.0),
        select(-1, 1, d0.z >= 0.0),
    );
    let safe_d = vec3f(
        select(d0.x, 1e-12, abs(d0.x) < 1e-12),
        select(d0.y, 1e-12, abs(d0.y) < 1e-12),
        select(d0.z, 1e-12, abs(d0.z) < 1e-12),
    );
    let t_delta = abs(vec3f(spacing) / safe_d);
    let next_bound = (vec3f(cell) + vec3f(
        select(0.0, 1.0, d0.x >= 0.0),
        select(0.0, 1.0, d0.y >= 0.0),
        select(0.0, 1.0, d0.z >= 0.0),
    ) - vec3f(0.5)) * spacing;
    var t_max = (next_bound - a0) / safe_d;
    t_max = vec3f(
        select(t_max.x, 1e30, abs(d0.x) < 1e-12),
        select(t_max.y, 1e30, abs(d0.y) < 1e-12),
        select(t_max.z, 1e30, abs(d0.z) < 1e-12),
    );

    // A chord of length len0 crosses at most ceil(len0 / spacing) + 1
    // boundaries per axis, so this cap lets the walk reach the chord's end
    // (a fixed 32 cut flat-space chords across the sphere short). The hard
    // ceiling bounds the per-pixel cost of a chord stretched by the river.
    let max_iter = min(3u * u32(ceil(len0 * inv_l)) + 3u, 512u);
    var t_cur = 0.0;
    for (var iter = 0u; iter < max_iter; iter++) {
        let t_next = min(min(t_max.x, t_max.y), min(t_max.z, len0));
        let c0 = vec3f(cell) * spacing;
        eval_edge(0u, c0, a0, d0, t_cur, t_next, a_w, d_w, seg_len, flow_k, spin_dt, r_h, wave_weight, tube0_max, rgb, depth);
        eval_edge(1u, c0, a0, d0, t_cur, t_next, a_w, d_w, seg_len, flow_k, spin_dt, r_h, wave_weight, tube0_max, rgb, depth);
        eval_edge(2u, c0, a0, d0, t_cur, t_next, a_w, d_w, seg_len, flow_k, spin_dt, r_h, wave_weight, tube0_max, rgb, depth);
        if (t_next >= len0 - 1e-5 || *depth > 4.2) {
            break;
        }
        t_cur = t_next;
        if (t_max.x <= t_max.y && t_max.x <= t_max.z) {
            cell.x += step_dir.x;
            t_max.x += t_delta.x;
        } else if (t_max.y <= t_max.z) {
            cell.y += step_dir.y;
            t_max.y += t_delta.y;
        } else {
            cell.z += step_dir.z;
            t_max.z += t_delta.z;
        }
    }
}

fn trace_wave(
    a_w: vec3f,
    b_w: vec3f,
    d_w: vec3f,
    seg_len: f32,
    dt_wave: f32,
    wave_weight: f32,
    r_h: f32,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    let mass = render.lattice_meta.x;
    let spin = render.lattice_meta.y;
    let flow_k = select(0.0, 1.5 * sqrt(2.0 * mass) * dt_wave, mass > 0.0 && dt_wave > 0.0);
    let spin_dt = spin * dt_wave;

    // Subdivide only long river chords so inv_river stays locally linear
    // without throttling DOPRI5's adaptive geodesic step sizes.
    var pieces = 1u;
    if (flow_k > 0.0) {
        let r_min = min(length(a_w), length(b_w));
        let max_piece = max(r_min * 0.45, 2.5);
        pieces = clamp(u32(ceil(seg_len / max_piece)), 1u, 6u);
    }
    let piece_len = seg_len / f32(pieces);
    for (var p = 0u; p < pieces; p++) {
        let pa = a_w + (f32(p) * piece_len) * d_w;
        let pb = pa + piece_len * d_w;
        trace_subseg(pa, pb, d_w, piece_len, flow_k, spin_dt, r_h, wave_weight, rgb, depth);
        if (*depth > 4.2) {
            break;
        }
    }
}

fn env_glow(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, sums: vec2f) -> vec2f {
    let spacing = render.lattice.x;
    let extent = render.lattice.y;
    if (spacing <= 0.0 || extent <= 0.0) {
        return sums;
    }
    let rg = lattice_unpack2(sums.x);
    let bd = lattice_unpack2(sums.y);
    var rgb = vec3f(rg.x, rg.y, bd.x);
    var depth = bd.y;
    if (depth > 4.2) {
        return sums;
    }

    let p0 = x0.yzw;
    let p1 = x1.yzw;
    let chord = p1 - p0;
    let full_len = length(chord);
    if (full_len < 1e-6) {
        return sums;
    }
    let d_w = chord / full_len;
    if (u32(round(render.lattice_meta.z)) == LATTICE_MODE_WAVE) {
        // The gravitational wave of an orbiting pair: env_lattice_wave.wgsl.
        return wave_glow(p0, d_w, full_len, sums);
    }
    let b_sph = dot(p0, d_w);
    let c_sph = dot(p0, p0) - extent * extent;
    let disc = b_sph * b_sph - c_sph;
    if (disc <= 0.0) {
        return sums;
    }
    let sd = sqrt(disc);
    let t0 = max(0.0, -b_sph - sd);
    let t1 = min(full_len, -b_sph + sd);
    if (t0 >= t1) {
        return sums;
    }
    let a_w = p0 + t0 * d_w;
    let b_w = p0 + t1 * d_w;
    let seg_len = t1 - t0;

    let phase = render.lattice.z;
    let mass = render.lattice_meta.x;
    let spin = render.lattice_meta.y;
    let mode = u32(round(render.lattice_meta.z));
    let r_h = select(0.0, mass + sqrt(max(mass * mass - spin * spin, 0.0)), mass > 0.0);

    if (mode == LATTICE_MODE_RIVER && mass > 0.0) {
        let cycle = LATTICE_CYCLE_T * mass;
        let u0 = fract(phase / cycle);
        let u1 = fract(u0 + 0.5);
        let s0 = sin(LATTICE_PI * u0);
        let s1 = sin(LATTICE_PI * u1);
        let w0 = s0 * s0;
        let w1 = s1 * s1;
        if (w0 > 0.004) {
            trace_wave(a_w, b_w, d_w, seg_len, u0 * cycle, w0, r_h, &rgb, &depth);
        }
        if (w1 > 0.004) {
            trace_wave(a_w, b_w, d_w, seg_len, u1 * cycle, w1, r_h, &rgb, &depth);
        }
    } else if (mode == LATTICE_MODE_FALL && mass > 0.0) {
        let cycle = LATTICE_CYCLE_T * mass;
        let dt_wave = clamp(phase, 0.0, cycle);
        trace_wave(a_w, b_w, d_w, seg_len, dt_wave, 1.0, r_h, &rgb, &depth);
    } else {
        trace_wave(a_w, b_w, d_w, seg_len, 0.0, 1.0, r_h, &rgb, &depth);
    }

    return vec2f(lattice_pack2(rgb.xy), lattice_pack2(vec2f(rgb.z, depth)));
}

fn env_add_glow(code: u32, c: vec3f, glow: vec2f) -> vec3f {
    if (class_failed(code)) {
        return c;
    }
    let rg = lattice_unpack2(glow.x);
    let bd = lattice_unpack2(glow.y);
    let rgb = vec3f(rg.x, rg.y, bd.x);
    let depth = bd.y;
    if (!(depth > 0.0) && !any(rgb > vec3f(0.0))) {
        return c;
    }
    let behind = lattice_srgb_decode(c) * exp(-depth);
    let mapped = rgb / (vec3f(1.0) + rgb * 0.60);
    return srgb_encode(min(behind + mapped, vec3f(1.0)));
}

fn env_shade_begin(i: u32, hit: EnvHit, p: vec3f, d: vec3f) -> bool { return false; }
fn env_shade_continue(i: u32, budget: u32) -> ShadeStep {
    return ShadeStep(true, CLASS_ACTIVE, vec3f(0.0), 0u);
}
fn env_shade_can_wait(i: u32) -> bool { return false; }
fn env_shade_wants_shadow(i: u32) -> bool { return false; }
fn env_shade_wants_reflect(i: u32) -> bool { return false; }
fn env_shade_shadow_done(i: u32) -> bool { return true; }
fn env_shade_shadow_lit(i: u32) -> bool { return false; }
fn env_shade_reflect_done(i: u32) -> bool { return true; }
fn env_shade_compatible(i: u32, anchor: u32) -> bool { return false; }
fn env_shade_seed_aim(i: u32, anchor: u32) {}
fn env_shade_set_shadow(i: u32, lit: bool) {}
fn env_shade_try_bilinear_reflect(i: u32, a00: u32, a10: u32, a01: u32, a11: u32, fx: f32, fy: f32) -> bool { return false; }
fn env_shade_finish_if_done(i: u32) -> ShadeStep {
    return ShadeStep(true, CLASS_ACTIVE, vec3f(0.0), 0u);
}

fn env_sag() -> f32 { return 3.0e38; }
fn env_sag_at(p: vec3f) -> f32 { return 3.0e38; }
fn env_step_can_hit_mask(x0: vec3f, x1: vec3f, sag: f32) -> u32 { return 0u; }
fn env_step_can_hit(x0: vec3f, x1: vec3f, sag: f32) -> bool { return false; }

fn env_pixel(px: u32, py: u32) -> vec2f { return vec2f(0.5); }
fn env_pixel_alpha(code: u32) -> f32 { return 1.0; }
fn env_resolve(p: u32, code: u32, colour: vec3f) -> vec3f { return colour; }
fn env_sky_deferred() -> bool { return false; }
fn env_sky_shade(d: vec3f, g: f32, pixel: f32) -> vec3f { return env_sky(d, g, pixel); }
fn env_use_hamiltonian_bubbles() -> bool { return false; }
