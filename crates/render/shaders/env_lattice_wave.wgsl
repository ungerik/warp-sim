// warp-sim lattice flow mode "wave": the gravitational wave of two equal
// masses on a circular orbit, drawn in the cubic dot lattice in flat space.
// Concatenated after env_lattice.wgsl (render::shader::lattice_environment),
// whose env_glow hands lattice jobs of this mode to wave_glow.
//
// The wave, to leading order far from the pair (the quadrupole formula;
// Flanagan & Hughes 2005, arXiv:gr-qc/0501041, section 4):
//
//   h_ij = (2/r) [P Q'' P + (1/2) P (n.Q''.n)]_ij   at retarded time t - r,
//
// with n = x/r, P = 1 - n n the projector across the line of travel, and Q''
// the second time derivative of the pair's mass quadrupole. For reduced mass
// mu, total mass M, separation d and orbital phase Phi (Omega^2 = M/d^3),
//
//   Q'' = -q [[cos 2Phi, sin 2Phi], [sin 2Phi, -cos 2Phi]]   in the orbital
//   (x, y) plane, q = 2 mu M / d  (= M^2 / (2 d) for equal masses),
//
// so the strain's amplitude is 2q/r = 4 mu Omega^2 d^2 / r and space is
// squeezed along the line joining the masses (as it was a time r earlier).
//
// What a drawn dot's position means. In the wave's own (transverse-traceless)
// coordinates freely falling dots stay put; only the distances between them
// change. No flat picture shows all those distances at once over more than a
// fraction of a wavelength, because the wave curves space. This mode draws
// each dot at x + G xi(x) with
//
//   xi(x) = Q''(t - r) n + (1/2) (n.Q''.n) n,
//
// for which the stretch between neighbouring dots *along every sphere around
// the pair* is h/2 to first order in the wave (tested in
// crates/metric/src/binary_wave.rs, the f64 reference), magnified G times.
// First order is all the formula gives, but G h is no longer small close to
// the pair, where the drawn distances are therefore rough. The sideways shift between one sphere and the next, the
// ripple seen along the line of travel, is the price of the flat picture and
// not a distance the wave changes. The colour is the true (unmagnified)
// strain around the pair at each place, which no choice of picture alters
// (wave_place_strain).
//
// The lattice is not drawn within a wavelength / 2 pi of the pair, where the
// formula does not hold. The two holes are stand-ins: black balls of each
// hole's horizon radius with a glowing rim, at their positions at time t.
// Light is not bent, and the picture is a snapshot at one time t, not what a
// camera would photograph (light from far dots would be older).
//
// With the inspiral flag the orbit shrinks as the wave carries energy away
// (Peters 1964, doi:10.1103/PhysRev.136.B1224):
//   d(u) = d0 (1 - u/tau)^(1/4),  tau = 5 d0^4 / (256 mu M^2).

const LATTICE_MODE_WAVE: u32 = 3u;

// Bits of RenderParams.lattice_wave.w (render::LatticeWave::flags).
const WAVE_FLAG_REFERENCE: u32 = 1u;
const WAVE_FLAG_INSPIRAL: u32 = 2u;
const WAVE_FLAG_COLOR: u32 = 4u;

// The separation, in units of the total mass, at which a shrinking orbit is
// stopped: the formulas above do not describe the last orbits or the merger.
const WAVE_LAST_SEPARATION: f32 = 6.0;
// The lattice fades in from (wavelength / 2 pi) = 1 / (2 Omega) to this
// multiple of it.
const WAVE_GAP_FADE: f32 = 1.35;
// The true strain at which the colour is nearly full (nine tenths).
const WAVE_COLOR_STRAIN: f32 = 3.0e-4;
const WAVE_SHEET_GAIN: f32 = 0.10;

fn wave_flags() -> u32 {
    return u32(round(render.lattice_wave.w));
}

// The orbit at (retarded) time u: (orbital phase Phi, separation d).
fn wave_orbit(u: f32) -> vec2f {
    let m = render.lattice_meta.x;
    let d0 = render.lattice_wave.x;
    let omega0 = sqrt(m / (d0 * d0 * d0));
    if ((wave_flags() & WAVE_FLAG_INSPIRAL) == 0u) {
        return vec2f(omega0 * u, d0);
    }
    // Equal masses: mu M^2 = M^3 / 4.
    let tau = 5.0 * d0 * d0 * d0 * d0 / (64.0 * m * m * m);
    let ratio = WAVE_LAST_SEPARATION * m / d0;
    let s_end = min(ratio * ratio * ratio * ratio, 1.0);
    let s = max(1.0 - u / tau, s_end);
    let phase = 1.6 * omega0 * tau * (1.0 - pow(s, 0.625));
    return vec2f(phase, d0 * sqrt(sqrt(s)));
}

// Radius inside which the far-zone formula does not hold and no lattice is
// drawn: the opening orbit's wavelength / 2 pi = 1 / (2 Omega0).
fn wave_gap_radius() -> f32 {
    let m = render.lattice_meta.x;
    let d0 = render.lattice_wave.x;
    return 0.5 * d0 * sqrt(d0 / m);
}

// The largest drawn shift of a dot: G * (3/2) q at the smallest separation.
fn wave_max_shift() -> f32 {
    let m = render.lattice_meta.x;
    var d = render.lattice_wave.x;
    if ((wave_flags() & WAVE_FLAG_INSPIRAL) != 0u) {
        d = min(d, WAVE_LAST_SEPARATION * m);
    }
    return render.lattice_wave.y * 0.75 * m * m / d;
}

// (cos 2Phi, sin 2Phi, q) of the source as the point at radius r sees it.
fn wave_source(r: f32) -> vec3f {
    let o = wave_orbit(render.lattice.z - r);
    let m = render.lattice_meta.x;
    return vec3f(cos(2.0 * o.x), sin(2.0 * o.x), 0.5 * m * m / o.y);
}

// The drawn shift G xi of the lattice point p.
fn wave_shift(p: vec3f) -> vec3f {
    let r = max(length(p), 1e-3);
    let n = p / r;
    let src = wave_source(r);
    let a = src.x * n.x + src.y * n.y;
    let b = src.y * n.x - src.x * n.y;
    let sig = a * n.x + b * n.y;
    return (-render.lattice_wave.y * src.z) * (vec3f(a, b, 0.0) + 0.5 * sig * n);
}

// The lattice point drawn at world point x, the fixed-point inverse of
// p + shift(p), starting from `guess` (a neighbour's answer). Each round
// leaves about max_shear * G <= 0.6 (scene::MAX_WAVE_FOLD) of the error, and
// more of it close to the gap, where the shift also turns along the sphere;
// wave_subseg's slack takes up the rest.
fn wave_unshift(x: vec3f, guess: vec3f, rounds: u32) -> vec3f {
    var p = guess;
    for (var i = 0u; i < rounds; i++) {
        p = x - wave_shift(p);
    }
    return p;
}

// How much the wave stretches distances around the pair at lattice point p,
// along the circle through p about the orbital axis: (1/2) h_ij e_i e_j with e
// that circle's direction. On the orbital plane it is at most q / (2 r), and
// the distance across the plane changes by the opposite amount; one number
// per place, so its pattern is the wave's two arms.
fn wave_place_strain(p: vec3f) -> f32 {
    let r = max(length(p), 1e-3);
    let n = p / r;
    let src = wave_source(r);
    let rho2 = max(n.x * n.x + n.y * n.y, 1e-6);
    let sig = src.x * (n.x * n.x - n.y * n.y) + 2.0 * src.y * n.x * n.y;
    return sig * (1.0 / rho2 - 0.5) * src.z / r;
}

// Silver where nothing changes, warm where the wave stretches, cool where it
// squeezes; `s` is the strain in units of WAVE_COLOR_STRAIN.
fn wave_color(s: f32) -> vec3f {
    let base = vec3f(0.80, 0.86, 0.95);
    let warm = vec3f(1.0, 0.50, 0.14);
    let cool = vec3f(0.16, 0.55, 1.0);
    let sat = 1.0 - exp(-2.4 * abs(s));
    return mix(base, select(cool, warm, s > 0.0), sat);
}

fn wave_add_sample(
    p_world: vec3f,
    r0: f32,
    d2: f32,
    a_phys: f32,
    px_scale: f32,
    gain: f32,
    opacity: f32,
    fade: f32,
    col: vec3f,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    let spacing = render.lattice.x;
    let extent = render.lattice.y;
    let cam_dist = length(p_world - render.origin.yzw);
    let near_fade = smoothstep(0.4 * spacing, 1.06 * spacing, cam_dist);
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
    let outer_fade = 1.0 - smoothstep(extent * 0.80, extent, r0);
    let depth_fade = clamp(0.9 * extent / (0.4 * extent + cam_dist), 0.30, 1.0);
    let subpx = clamp(phys_clamped / rad, 0.62, 1.0);
    let shape = exp(-3.8 * x2);
    let strength = shape * subpx * outer_fade * near_fade * depth_fade * fade;
    if (strength <= 1e-4) {
        return;
    }
    let through = exp(-(*depth));
    *rgb += col * (strength * gain * through);
    *depth += strength * opacity;
}

// One axis edge of the lattice cell around vertex c0 against the world ray
// a_w + u d_w, u in [0, seg_len); (a0, d0) is the ray in lattice coordinates.
fn wave_edge(
    axis: u32,
    c0: vec3f,
    a0: vec3f,
    d0: vec3f,
    t_enter: f32,
    t_exit: f32,
    a_w: vec3f,
    d_w: vec3f,
    seg_len: f32,
    shifted: bool,
    tube0_max: f32,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    var o2: vec2f;
    var d2_vec: vec2f;
    var a0_ax: f32;
    var d0_ax: f32;
    var c0_ax: f32;
    var axis_vec: vec3f;
    if (axis == 0u) {
        o2 = a0.yz - c0.yz;
        d2_vec = d0.yz;
        a0_ax = a0.x;
        d0_ax = d0.x;
        c0_ax = c0.x;
        axis_vec = vec3f(1.0, 0.0, 0.0);
    } else if (axis == 1u) {
        o2 = a0.xz - c0.xz;
        d2_vec = d0.xz;
        a0_ax = a0.y;
        d0_ax = d0.y;
        c0_ax = c0.y;
        axis_vec = vec3f(0.0, 1.0, 0.0);
    } else {
        o2 = a0.xy - c0.xy;
        d2_vec = d0.xy;
        a0_ax = a0.z;
        d0_ax = d0.z;
        c0_ax = c0.z;
        axis_vec = vec3f(0.0, 0.0, 1.0);
    }

    let A = dot(d2_vec, d2_vec);
    var s_best = 0.5 * (t_enter + t_exit);
    if (A > 1e-10) {
        s_best = clamp(-dot(o2, d2_vec) / A, t_enter, t_exit);
    }
    let perp0 = o2 + s_best * d2_vec;
    if (dot(perp0, perp0) >= tube0_max * tube0_max) {
        return;
    }

    let spacing = render.lattice.x;
    let extent = render.lattice.y;
    let dots_per_edge = render.lattice.w;
    let slab = render.lattice_wave.z;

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

    // Where the lattice is drawn: outside the near zone, inside the outer
    // sphere and, with a slab, within its half thickness of the orbital plane.
    let r0 = length(e0_mid);
    let gap = wave_gap_radius();
    if (r0 <= gap || r0 >= extent) {
        return;
    }
    if (slab > 0.0 && abs(e0_mid.z) > 1.0001 * slab) {
        return;
    }
    let gap_fade = smoothstep(gap, WAVE_GAP_FADE * gap, r0);

    var p_mid = e0_mid;
    var tang = axis_vec;
    if (shifted) {
        let xi = wave_shift(e0_mid);
        p_mid = e0_mid + xi;
        let h = 0.05 * spacing;
        tang = axis_vec + (wave_shift(e0_mid + h * axis_vec) - xi) / h;
    }
    let t_len = length(tang);
    if (t_len < 1e-6) {
        return;
    }
    let t_hat = tang / t_len;

    // Closest approach of the world ray and the edge's tangent line at p_mid.
    let w0 = a_w - p_mid;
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

    var col = vec3f(0.42, 0.50, 0.66);
    var glow = 1.0;
    if (shifted) {
        col = vec3f(0.80, 0.86, 0.95);
        if ((wave_flags() & WAVE_FLAG_COLOR) != 0u) {
            let s = wave_place_strain(e0_mid) / WAVE_COLOR_STRAIN;
            col = wave_color(s);
            glow = 0.22 + 1.9 * (1.0 - exp(-1.3 * abs(s)));
        }
    }

    if (u_line >= 0.0 && u_line < seg_len) {
        let p_edge = p_mid + v_line * t_hat;
        let diff_line = (a_w + u_line * d_w) - p_edge;
        let line_gain = select(0.30, 0.62 * glow, shifted);
        wave_add_sample(
            p_edge, r0, dot(diff_line, diff_line), spacing * 0.0030, 0.65,
            line_gain, select(0.05, 0.16, shifted), gap_fade, col, rgb, depth,
        );
    }
    if (!shifted) {
        // The reference grid is lines only.
        return;
    }

    // The two dots bracketing the closest point, riding on the edge, counted
    // from the edge's vertex c0.
    let x_closest = clamp(x_mid + v_line / t_len, cell_lo, cell_hi);
    let dot_step = spacing / dots_per_edge;
    let k_base = i32(floor((x_closest - c0_ax) / dot_step));
    for (var dk = 0; dk <= 1; dk++) {
        let k = k_base + dk;
        let pos0 = c0_ax + f32(k) * dot_step;
        if (pos0 < cell_lo || pos0 >= cell_hi) {
            continue;
        }
        let is_vertex = k == 0;
        if (is_vertex && axis != 0u) {
            continue;
        }
        let p_dot = p_mid + (pos0 - x_mid) * tang;
        let rel = p_dot - a_w;
        let u = dot(rel, d_w);
        if (u < 0.0 || u >= seg_len) {
            continue;
        }
        let diff = rel - u * d_w;
        let a_phys = spacing * select(0.0068, 0.0100, is_vertex);
        let gain = select(1.20, 1.70, is_vertex) * glow;
        wave_add_sample(
            p_dot, r0, dot(diff, diff), a_phys, 0.90,
            gain, 0.45, gap_fade, col, rgb, depth,
        );
    }
}

// The world segment a_w + u d_w, u in [0, seg_len), whose ends are the
// lattice points a0 and b0: walks the lattice cells between them.
fn wave_subseg(
    a_w: vec3f,
    d_w: vec3f,
    seg_len: f32,
    a0: vec3f,
    b0: vec3f,
    shifted: bool,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    let spacing = render.lattice.x;
    let delta0 = b0 - a0;
    let len0 = length(delta0);
    if (len0 < 1e-6) {
        return;
    }
    let d0 = delta0 / len0;

    let b_w = a_w + seg_len * d_w;
    let pixel_angle = 2.0 * render.tan_half_fov / f32(render.height);
    let max_cam = max(length(a_w - render.origin.yzw), length(b_w - render.origin.yzw));
    let world_rad_max = max(spacing * 0.010, max_cam * pixel_angle * 0.95) * 2.5;
    // The slack covers what is left of the inverse's error and the bend of
    // the segment's image in lattice coordinates.
    let slack = select(0.0, 0.05 * spacing, shifted);
    let tube0_max = min(world_rad_max * 1.4 + slack, spacing * 0.45);

    let inv_l = 1.0 / spacing;
    // A slab holds whole layers of cubes around the orbital plane, so its
    // horizontal sheets lie half a cube above and below it.
    let offset = vec3f(0.0, 0.0, select(0.0, 0.5 * spacing, render.lattice_wave.z > 0.0));
    let start_grid = (a0 + offset) * inv_l + vec3f(0.5);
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
    ) - vec3f(0.5)) * spacing - offset;
    var t_max = (next_bound - a0) / safe_d;
    t_max = vec3f(
        select(t_max.x, 1e30, abs(d0.x) < 1e-12),
        select(t_max.y, 1e30, abs(d0.y) < 1e-12),
        select(t_max.z, 1e30, abs(d0.z) < 1e-12),
    );

    let max_iter = min(3u * u32(ceil(len0 * inv_l)) + 3u, 512u);
    var t_cur = 0.0;
    for (var iter = 0u; iter < max_iter; iter++) {
        let t_next = min(min(t_max.x, t_max.y), min(t_max.z, len0));
        let c0 = vec3f(cell) * spacing - offset;
        wave_edge(0u, c0, a0, d0, t_cur, t_next, a_w, d_w, seg_len, shifted, tube0_max, rgb, depth);
        wave_edge(1u, c0, a0, d0, t_cur, t_next, a_w, d_w, seg_len, shifted, tube0_max, rgb, depth);
        wave_edge(2u, c0, a0, d0, t_cur, t_next, a_w, d_w, seg_len, shifted, tube0_max, rgb, depth);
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

// The lattice along the world chord a_w + u d_w, u in [0, seg_len): the
// straight reference grid, or the grid shifted by the wave. The shifted
// grid's chord is cut into pieces short against the wavelength, so each
// piece's image in lattice coordinates is nearly straight.
fn wave_trace(
    a_w: vec3f,
    d_w: vec3f,
    seg_len: f32,
    shifted: bool,
    rgb: ptr<function, vec3f>,
    depth: ptr<function, f32>,
) {
    var pieces = 1u;
    if (shifted) {
        let now = wave_orbit(render.lattice.z);
        let k = 2.0 * sqrt(render.lattice_meta.x / (now.y * now.y * now.y));
        pieces = clamp(u32(ceil(seg_len * 2.0 * k)), 1u, 512u);
    }
    let piece_len = seg_len / f32(pieces);
    var qa = a_w;
    if (shifted) {
        qa = wave_unshift(a_w, a_w, 8u);
    }
    for (var p = 0u; p < pieces; p++) {
        let pa = a_w + (f32(p) * piece_len) * d_w;
        let pb = pa + piece_len * d_w;
        var qb = pb;
        if (shifted) {
            qb = wave_unshift(pb, pb + (qa - pa), 3u);
        }
        wave_subseg(pa, d_w, piece_len, qa, qb, shifted, rgb, depth);
        qa = qb;
        if (*depth > 4.2) {
            break;
        }
    }
}

// The sheet of light in the orbital plane, which shows the wave's arms between
// the lattice's edges: the plane's colour where the ray crosses it. It fades
// out within a cube of the camera, or a camera in the plane would see the
// colour of its own place across the whole sky.
fn wave_sheet(p0: vec3f, d: vec3f, t_stop: f32) -> vec3f {
    if ((wave_flags() & WAVE_FLAG_COLOR) == 0u || abs(d.z) < 1e-5) {
        return vec3f(0.0);
    }
    let t = -p0.z / d.z;
    if (t < 0.0 || t >= t_stop) {
        return vec3f(0.0);
    }
    let x = p0 + t * d;
    let extent = render.lattice.y;
    let gap = wave_gap_radius();
    let r_drawn = length(x);
    if (r_drawn >= extent + wave_max_shift() || r_drawn <= 0.5 * gap) {
        return vec3f(0.0);
    }
    let p = wave_unshift(x, x, 8u);
    let r = length(p);
    let edge = smoothstep(gap, WAVE_GAP_FADE * gap, r) * (1.0 - smoothstep(extent * 0.80, extent, r));
    let s = wave_place_strain(p) / WAVE_COLOR_STRAIN;
    let near = smoothstep(0.0, render.lattice.x, length(x - render.origin.yzw));
    return wave_color(s) * (WAVE_SHEET_GAIN * edge * near * (1.0 - exp(-0.5 * abs(s))));
}

// One stand-in hole against the ray p0 + u d, u in [0, len): returns
// (distance to its surface or -1, rim glow, distance to its nearest point).
fn wave_hole(centre: vec3f, radius: f32, p0: vec3f, d: vec3f, len: f32) -> vec3f {
    let oc = centre - p0;
    let tca = dot(oc, d);
    // Not sqrt(|oc|^2 - tca^2), which cancels to 0 for a small far hole.
    let b = length(oc - tca * d);
    if (b < radius) {
        let half_chord = sqrt(radius * radius - b * b);
        if (tca + half_chord <= 0.0 || tca - half_chord >= len) {
            // The ball lies on another piece of the ray.
            return vec3f(-1.0, 0.0, tca);
        }
        let x = b / radius;
        let x2 = x * x;
        return vec3f(max(tca - half_chord, 0.0), 0.10 + 0.75 * x2 * x2 * x2, tca);
    }
    if (tca < 0.0 || tca >= len) {
        return vec3f(-1.0, 0.0, tca);
    }
    let pixel_angle = 2.0 * render.tan_half_fov / f32(render.height);
    let width = max(0.10 * radius, 1.2 * tca * pixel_angle);
    return vec3f(-1.0, 0.85 * exp(-(b - radius) / width), tca);
}

fn wave_glow(p0: vec3f, d_w: vec3f, full_len: f32, sums: vec2f) -> vec2f {
    let rg = lattice_unpack2(sums.x);
    let bd = lattice_unpack2(sums.y);
    var rgb = vec3f(rg.x, rg.y, bd.x);
    var depth = bd.y;

    let extent = render.lattice.y;
    let mass = render.lattice_meta.x;
    let slab = render.lattice_wave.z;
    let flags = wave_flags();

    // The two holes now: each of mass M/2, so of horizon radius M, on a
    // circle of radius d/2 in the orbital plane.
    let now = wave_orbit(render.lattice.z);
    let arm = 0.5 * now.y * vec3f(cos(now.x), sin(now.x), 0.0);
    let h1 = wave_hole(arm, mass, p0, d_w, full_len);
    let h2 = wave_hole(-arm, mass, p0, d_w, full_len);
    var t_stop = full_len;
    if (h1.x >= 0.0) {
        t_stop = min(t_stop, h1.x);
    }
    if (h2.x >= 0.0) {
        t_stop = min(t_stop, h2.x);
    }

    rgb += wave_sheet(p0, d_w, t_stop);

    // The chord through the lattice's sphere (and slab), widened by the
    // largest shift so no shifted dot is cut off.
    let margin = wave_max_shift();
    let reach = extent + margin;
    let b_sph = dot(p0, d_w);
    let disc = b_sph * b_sph - (dot(p0, p0) - reach * reach);
    if (disc > 0.0) {
        let sd = sqrt(disc);
        var t0 = max(0.0, -b_sph - sd);
        var t1 = min(t_stop, -b_sph + sd);
        if (slab > 0.0) {
            let half_slab = slab + margin;
            if (abs(d_w.z) > 1e-6) {
                let ta = (-half_slab - p0.z) / d_w.z;
                let tb = (half_slab - p0.z) / d_w.z;
                t0 = max(t0, min(ta, tb));
                t1 = min(t1, max(ta, tb));
            } else if (abs(p0.z) > half_slab) {
                t1 = t0;
            }
        }
        if (t1 > t0) {
            let a_w = p0 + t0 * d_w;
            if ((flags & WAVE_FLAG_REFERENCE) != 0u) {
                wave_trace(a_w, d_w, t1 - t0, false, &rgb, &depth);
            }
            wave_trace(a_w, d_w, t1 - t0, true, &rgb, &depth);
        }
    }

    // The holes, behind whatever lattice lies in front of them.
    let rim = vec3f(0.62, 0.80, 1.0);
    let through = exp(-depth);
    // t_stop is the nearer surface hit, if any: a hole is opaque, so of the
    // other one only a rim glow in front of it shows.
    if (h1.x == t_stop || (h1.x < 0.0 && h1.z < t_stop)) {
        rgb += rim * (h1.y * through);
    }
    if (h2.x == t_stop || (h2.x < 0.0 && h2.z < t_stop)) {
        rgb += rim * (h2.y * through);
    }
    if (h1.x >= 0.0 || h2.x >= 0.0) {
        // Nothing behind a hole shows.
        depth = 60.0;
    }
    return vec2f(lattice_pack2(rgb.xy), lattice_pack2(vec2f(rgb.z, depth)));
}
