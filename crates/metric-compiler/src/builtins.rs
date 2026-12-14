//! Built-in analytic metrics expressed symbolically and compiled via
//! [`CompiledMetric`] / [`CompiledComposedAdm`]:
//!
//! - **Schwarzschild** in Cartesian Kerr-Schild coordinates (both ingoing
//!   `s = +1` and outgoing `s = -1`).
//! - **Kerr** in Cartesian Kerr-Schild coordinates (both orientations, mass
//!   `M`, spin `a` along `+z`), using task T13's [`ExprGraph::let_implicit`]
//!   for the Kerr-Schild radius `r` solving `r^4 - (x^2+y^2+z^2-a^2) r^2 - a^2 z^2 = 0`.
//! - **FlatSlice** warp bubbles (Showcase Demo 6: up to `MAX_ENTITIES` spheres
//!   or Lazar hearts composed in ADM terms via an N-entity parameter loop).

use crate::expr::{CmpOp, CompileError, CompileLimits, ExprGraph, ExprId};
use crate::metric_spec::{
    CompiledComposedAdm, CompiledMetric, ComposedAdmSpec, MetricForm, MetricSpec,
};

/// Top-hat cutoff `C = 2^-24`, matching `metric::flat_slice::PROFILE_CUTOFF`.
pub const PROFILE_CUTOFF: f64 = 1.0 / 16_777_216.0;

/// Compiles Schwarzschild in Cartesian Kerr-Schild coordinates:
/// `g_μν = η_μν + (2M/r) l_μ l_ν`, `l_μ = (1, s x/r, s y/r, s z/r)`.
///
/// Parameter order: `[mass, ks_sign]`.
pub fn compile_schwarzschild(limits: CompileLimits) -> Result<CompiledMetric, CompileError> {
    compile_schwarzschild_inner(limits, false)
}

/// Compiles Schwarzschild including Tier-2 first and second metric derivatives
/// (`metric_jet2`) for `layers::curvature`.
pub fn compile_schwarzschild_with_jet2(
    limits: CompileLimits,
) -> Result<CompiledMetric, CompileError> {
    compile_schwarzschild_inner(limits, true)
}

fn compile_schwarzschild_inner(
    limits: CompileLimits,
    include_jet2: bool,
) -> Result<CompiledMetric, CompileError> {
    let mut g = ExprGraph::new();
    let [_, x, y, z] = g.coords();
    let mass = g.param_bound("mass", "mass", "scene.entities[0].p0.x");
    let s = g.param_bound("ks_sign", "ks_sign", "scene.ks_sign");

    let r2 = g.dot3([x, y, z], [x, y, z]);
    let r_raw = g.sqrt(r2);
    let r = g.let_explicit("r", r_raw);
    let one = g.one();
    let inv_r_raw = g.div(one, r);
    let inv_r = g.let_explicit("inv_r", inv_r_raw);

    let two = g.constant(2.0);
    let two_m = g.mul(two, mass);
    let f_raw = g.mul(two_m, inv_r);
    let f = g.let_explicit("f", f_raw);

    let s_inv_r_raw = g.mul(s, inv_r);
    let s_inv_r = g.let_explicit("s_inv_r", s_inv_r_raw);
    let l = [one, g.mul(s_inv_r, x), g.mul(s_inv_r, y), g.mul(s_inv_r, z)];

    let spec = MetricSpec {
        name: "schwarzschild_kerr_schild".to_owned(),
        form: MetricForm::KerrSchild { f, l },
    };
    if include_jet2 {
        CompiledMetric::compile_with_jet2(&mut g, &spec, limits)
    } else {
        CompiledMetric::compile(&mut g, &spec, limits)
    }
}

/// Compiles Kerr in Cartesian Kerr-Schild coordinates (both orientations,
/// spin `a` along `+z`) using task T13's implicit let-binding for the
/// Kerr-Schild radius `r`:
///
/// ```text
/// F(r; x, y, z, a) = r^4 - (x^2 + y^2 + z^2 - a^2) r^2 - a^2 z^2 = 0
/// f   = 2 M r^3 / (r^4 + a^2 z^2)
/// l_μ = (1, (s r x + a y)/(r^2 + a^2), (s r y - a x)/(r^2 + a^2), s z / r)
/// ```
///
/// Runtime evaluation of `r` uses the cancellation-free branch
/// `r^2 = ½(u + s)` for `u = ρ^2 - a^2 >= 0` and `2 a^2 z^2 / (s - u)` for
/// `u < 0`; symbolic differentiation uses the Implicit Function Theorem on
/// `F(r) = 0`.
///
/// Parameter order: `[mass, spin, ks_sign]`.
pub fn compile_kerr(limits: CompileLimits) -> Result<CompiledMetric, CompileError> {
    compile_kerr_inner(limits, false)
}

/// Compiles Kerr including Tier-2 first and second metric derivatives
/// (`metric_jet2`) for `layers::curvature`.
pub fn compile_kerr_with_jet2(limits: CompileLimits) -> Result<CompiledMetric, CompileError> {
    compile_kerr_inner(limits, true)
}

fn compile_kerr_inner(
    limits: CompileLimits,
    include_jet2: bool,
) -> Result<CompiledMetric, CompileError> {
    let mut g = ExprGraph::new();
    let [_, x, y, z] = g.coords();
    let mass = g.param_bound("mass", "mass", "scene.entities[0].p0.x");
    let a = g.param_bound("spin", "spin", "scene.entities[0].p0.y");
    let s = g.param_bound("ks_sign", "ks_sign", "scene.ks_sign");

    let rho2_raw = g.dot3([x, y, z], [x, y, z]);
    let rho2 = g.let_explicit("rho2", rho2_raw);
    let a2_raw = g.sqr(a);
    let a2 = g.let_explicit("a2", a2_raw);
    let u_raw = g.sub(rho2, a2);
    let u = g.let_explicit("u", u_raw);
    let z2_raw = g.sqr(z);
    let z2 = g.let_explicit("z2", z2_raw);
    let a2z2_raw = g.mul(a2, z2);
    let a2z2 = g.let_explicit("a2z2", a2z2_raw);

    // Cancellation- and overflow-free closed-form evaluation of r:
    //   s_disc = hypot(u, 2 a z) = m * sqrt((u/m)^2 + (2 a z / m)^2)
    //     with m = max(|u|, 2 |a z|) so u^2 never overflows f32 at large r_sky
    //     or underflows for tiny M.
    //   u >= 0 => r^2 = 0.5 * (u + s_disc)
    //   u <  0 => r^2 = (2 a^2 z^2) / (s_disc - u)
    let zero = g.zero();
    let one = g.one();
    let two = g.constant(2.0);
    let abs_u = g.abs(u);
    let az = g.mul(a, z);
    let abs_az = g.abs(az);
    let two_abs_az = g.mul(two, abs_az);
    let scale_raw = g.max(abs_u, two_abs_az);
    let scale = g.let_explicit("s_scale", scale_raw);
    let scale_safe = g.select(CmpOp::Gt, scale, zero, scale, one);
    let inv_scale_raw = g.div(one, scale_safe);
    let inv_scale = g.let_explicit("inv_s_scale", inv_scale_raw);
    let u_scaled = g.mul(u, inv_scale);
    let az_scaled = g.mul(two_abs_az, inv_scale);
    let u_s2 = g.sqr(u_scaled);
    let az_s2 = g.sqr(az_scaled);
    let disc_scaled = g.add(u_s2, az_s2);
    let sqrt_scaled = g.sqrt(disc_scaled);
    let s_disc_raw = g.mul(scale, sqrt_scaled);
    let s_disc = g.let_explicit("s_disc", s_disc_raw);

    let half = g.constant(0.5);
    let u_plus_s = g.add(u, s_disc);
    let r2_pos = g.mul(half, u_plus_s);

    let num_neg = g.mul(two, a2z2);
    let den_neg = g.sub(s_disc, u);
    let den_neg_safe = g.select(CmpOp::Gt, den_neg, zero, den_neg, one);
    let r2_neg = g.div(num_neg, den_neg_safe);

    let r2_val = g.select(CmpOp::Ge, u, zero, r2_pos, r2_neg);
    let r_val = g.sqrt(r2_val);

    // Task T13: implicit let-bound subexpression for the Kerr-Schild radius,
    // scaled by 1/r^2 so neither F nor ∂F/∂r overflows f32 at large r_sky:
    //   F(r) = r^2 - (x^2 + y^2 + z^2 - a^2) - a^2 (z / r)^2 = 0
    // (equivalent to r^4 - (ρ^2 - a^2) r^2 - a^2 z^2 = 0 for r > 0, with
    // |z / r| = |cos θ| <= 1 everywhere).
    let r = g.let_implicit("r", r_val, |g, r| {
        let r2 = g.sqr(r);
        let inv_r = g.div(one, r);
        let cos_t = g.mul(z, inv_r);
        let cos2 = g.sqr(cos_t);
        let a2_cos2 = g.mul(a2, cos2);
        let t = g.sub(r2, u);
        g.sub(t, a2_cos2)
    });

    let inv_r_raw = g.div(one, r);
    let inv_r = g.let_explicit("inv_r", inv_r_raw);
    let r2_raw = g.sqr(r);
    let r2 = g.let_explicit("r2", r2_raw);
    let r2_a2_raw = g.add(r2, a2);
    let r2_a2 = g.let_explicit("r2_a2", r2_a2_raw);
    let inv_r2_a2_raw = g.div(one, r2_a2);
    let inv_r2_a2 = g.let_explicit("inv_r2_a2", inv_r2_a2_raw);

    // f = 2 M r / (r^2 + a^2 cos^2 θ) with cos θ = z / r (overflow-free up to r ~ 1e18 in f32).
    let cos_t_raw = g.mul(z, inv_r);
    let cos_t = g.let_explicit("cos_t", cos_t_raw);
    let cos2 = g.sqr(cos_t);
    let a2_cos2 = g.mul(a2, cos2);
    let sigma_raw = g.add(r2, a2_cos2);
    let sigma = g.let_explicit("sigma", sigma_raw);
    let inv_sigma_raw = g.div(one, sigma);
    let inv_sigma = g.let_explicit("inv_sigma", inv_sigma_raw);

    let two_m = g.mul(two, mass);
    let two_mr = g.mul(two_m, r);
    let f_raw = g.mul(two_mr, inv_sigma);
    let f = g.let_explicit("f", f_raw);

    // l_μ = (1, (s r x + a y)/(r^2 + a^2), (s r y - a x)/(r^2 + a^2), s z / r)
    let sr_raw = g.mul(s, r);
    let sr = g.let_explicit("sr", sr_raw);
    let srx = g.mul(sr, x);
    let ay = g.mul(a, y);
    let lx_num = g.add(srx, ay);
    let lx = g.mul(lx_num, inv_r2_a2);

    let sry = g.mul(sr, y);
    let ax = g.mul(a, x);
    let ly_num = g.sub(sry, ax);
    let ly = g.mul(ly_num, inv_r2_a2);

    let lz = g.mul(s, cos_t);

    let l = [one, lx, ly, lz];

    let spec = MetricSpec {
        name: "kerr_kerr_schild".to_owned(),
        form: MetricForm::KerrSchild { f, l },
    };
    if include_jet2 {
        CompiledMetric::compile_with_jet2(&mut g, &spec, limits)
    } else {
        CompiledMetric::compile(&mut g, &spec, limits)
    }
}

/// Declares the 16 `EntityParams` lanes for a FlatSlice warp bubble, matching
/// `metric::FlatSlice::entity_params` and `crates/metric/shaders/metric.wgsl`:
///
/// - `p0 = (cx, cy, cz, R)`
/// - `p1 = (fx, fy, fz, sigma)`
/// - `p2 = (deficit, q, numerator, support)`
/// - `p3 = (ax, ay, az, dimple)`
struct BubbleParams {
    c: [ExprId; 3],
    radius: ExprId,
    flow: [ExprId; 3],
    sigma: ExprId,
    deficit: ExprId,
    q: ExprId,
    numerator: ExprId,
    support: ExprId,
    axis: [ExprId; 3],
    dimple: ExprId,
}

fn declare_bubble_params(g: &mut ExprGraph) -> BubbleParams {
    let p = |g: &mut ExprGraph, name: &str, slot: usize, lane: usize, w: &str| {
        g.param_bound(name, format!("e[{slot}][{lane}]"), format!("e.p{slot}.{w}"))
    };
    BubbleParams {
        c: [
            p(g, "cx", 0, 0, "x"),
            p(g, "cy", 0, 1, "y"),
            p(g, "cz", 0, 2, "z"),
        ],
        radius: p(g, "radius", 0, 3, "w"),
        flow: [
            p(g, "fx", 1, 0, "x"),
            p(g, "fy", 1, 1, "y"),
            p(g, "fz", 1, 2, "z"),
        ],
        sigma: p(g, "sigma", 1, 3, "w"),
        deficit: p(g, "deficit", 2, 0, "x"),
        q: p(g, "q", 2, 1, "y"),
        numerator: p(g, "numerator", 2, 2, "z"),
        support: p(g, "support", 2, 3, "w"),
        axis: [
            p(g, "ax", 3, 0, "x"),
            p(g, "ay", 3, 1, "y"),
            p(g, "az", 3, 2, "z"),
        ],
        dimple: p(g, "dimple", 3, 3, "w"),
    }
}

/// Compiles warp bubbles on a flat slice (Showcase Demo 6, sphere and Lazar
/// heart) using **pure automatic differentiation** through the overflow-free
/// `exp` top-hat profile and limaçon shaped radius `r_s`.
///
/// Valid everywhere except the exact bubble centre `r = 0` (where `r = |x - c|`
/// is non-differentiable before cancellation of `f'(r)/r`); used to validate
/// pure AD directly against SymPy's `flat_slice_bubbles` and `flat_slice_heart`
/// fixtures.
pub fn compile_flat_slice_pure_ad(
    limits: CompileLimits,
) -> Result<CompiledComposedAdm, CompileError> {
    let mut g = ExprGraph::new();
    let [_, x, y, z] = g.coords();
    let b = declare_bubble_params(&mut g);

    let d = [g.sub(x, b.c[0]), g.sub(y, b.c[1]), g.sub(z, b.c[2])];
    let r2_raw = g.dot3(d, d);
    let r2 = g.let_explicit("r2", r2_raw);
    let sup2 = g.sqr(b.support);
    let skip_if_nonneg = g.sub(r2, sup2);

    let r_raw = g.sqrt(r2);
    let r = g.let_explicit("r", r_raw);
    let zero = g.zero();
    let one = g.one();

    // Shaped radius: r for sphere (dimple == 0), (1 + k) r^2 / (r - k (axis·d)) for heart.
    let z_ax = g.dot3(b.axis, d);
    let one_plus_k = g.add(one, b.dimple);
    let kz = g.mul(b.dimple, z_ax);
    let den = g.sub(r, kz);
    let num = g.mul(one_plus_k, r2);
    let rs_heart = g.div(num, den);
    let rs_raw = g.select(CmpOp::Eq, b.dimple, zero, r, rs_heart);
    let rs = g.let_explicit("rs", rs_raw);

    // Overflow-free top hat:
    //   e_plus  = exp(2 σ (r_s - R))
    //   e_minus = exp(-2 σ (r_s + R))
    //   D       = 1 + q^2 + e_plus + e_minus
    //   f       = (numerator / D - C) / (1 - C)  for r_s < support, else 0.
    let two = g.constant(2.0);
    let two_s = g.mul(two, b.sigma);
    let rs_minus_r = g.sub(rs, b.radius);
    let rs_plus_r = g.add(rs, b.radius);
    let arg_plus = g.mul(two_s, rs_minus_r);
    let pos_arg_minus = g.mul(two_s, rs_plus_r);
    let arg_minus = g.neg(pos_arg_minus);
    let e_plus_raw = g.exp(arg_plus);
    let e_plus = g.let_explicit("e_plus", e_plus_raw);
    let e_minus_raw = g.exp(arg_minus);
    let e_minus = g.let_explicit("e_minus", e_minus_raw);

    let q2 = g.sqr(b.q);
    let d1 = g.add(one, q2);
    let d2 = g.add(d1, e_plus);
    let denom_raw = g.add(d2, e_minus);
    let denom = g.let_explicit("denom", denom_raw);

    let cutoff = g.constant(PROFILE_CUTOFF);
    let rescale = g.constant(1.0 / (1.0 - PROFILE_CUTOFF));
    let top = g.div(b.numerator, denom);
    let lowered = g.sub(top, cutoff);
    let f_in = g.mul(lowered, rescale);
    let f_raw = g.select(CmpOp::Ge, rs, b.support, zero, f_in);
    let f = g.let_explicit("f", f_raw);

    let neg_def = g.neg(b.deficit);
    let delta_alpha = g.mul(neg_def, f);
    let delta_beta = [
        g.mul(b.flow[0], f),
        g.mul(b.flow[1], f),
        g.mul(b.flow[2], f),
    ];

    let spec = ComposedAdmSpec {
        name: "flat_slice_pure_ad".to_owned(),
        skip_if_nonneg: Some(skip_if_nonneg),
        delta_alpha,
        delta_beta,
    };
    CompiledComposedAdm::compile(&mut g, &spec, limits)
}

/// Compiles warp bubbles on a flat slice (Showcase Demo 6, sphere and Lazar
/// heart) with stabilized `r = 0` and small-`u` `sinhc` derivatives (matching
/// `crates/metric/src/flat_slice.rs` and `crates/metric/shaders/metric.wgsl`
/// across the full domain including exact bubble centres and f32 thin walls).
pub fn compile_flat_slice(limits: CompileLimits) -> Result<CompiledComposedAdm, CompileError> {
    compile_flat_slice_inner(limits, false)
}

/// Compiles FlatSlice warp bubbles including Tier-2 per-entity second
/// derivatives (`entity_jet2`) for `layers::curvature`.
pub fn compile_flat_slice_with_jet2(
    limits: CompileLimits,
) -> Result<CompiledComposedAdm, CompileError> {
    compile_flat_slice_inner(limits, true)
}

fn compile_flat_slice_inner(
    limits: CompileLimits,
    include_jet2: bool,
) -> Result<CompiledComposedAdm, CompileError> {
    let mut g = ExprGraph::new();
    let [_, x, y, z] = g.coords();
    let b = declare_bubble_params(&mut g);

    let d = [g.sub(x, b.c[0]), g.sub(y, b.c[1]), g.sub(z, b.c[2])];
    let r2_raw = g.dot3(d, d);
    let r2 = g.let_explicit("r2", r2_raw);
    let sup2 = g.sqr(b.support);
    let skip_if_nonneg = g.sub(r2, sup2);

    let zero = g.zero();
    let one = g.one();
    let two = g.constant(2.0);

    // Guarded ∂r/∂x^i = d^i / r (0 at exact r = 0): unused by Tier-1 (where
    // `f` carries its own custom derivative) and keeps Tier-2 second
    // derivatives finite at bubble centres where g'(r) = 0.
    let r_raw = g.sqrt(r2);
    let r = g.let_custom_deriv("r", r_raw, |g, r_ref| {
        let inv_r = g.div(one, r_ref);
        let inv_r_safe = g.select(CmpOp::Eq, r_ref, zero, zero, inv_r);
        [
            zero,
            g.mul(d[0], inv_r_safe),
            g.mul(d[1], inv_r_safe),
            g.mul(d[2], inv_r_safe),
        ]
    });

    // Shaped radius r_s (safe at r == 0).
    let z_ax = g.dot3(b.axis, d);
    let one_plus_k = g.add(one, b.dimple);
    let kz = g.mul(b.dimple, z_ax);
    let den = g.sub(r, kz);
    let num = g.mul(one_plus_k, r2);
    let q_heart = g.div(num, den);
    let rs_heart = g.select(CmpOp::Eq, r, zero, zero, q_heart);
    let rs_raw = g.select(CmpOp::Eq, b.dimple, zero, r, rs_heart);
    let rs = g.let_explicit("rs", rs_raw);

    // Overflow-free top hat f(r_s). Clamp r_s inside the support guard so that
    // shared `exp(2 σ (r_s - R))` hoisted above the two `r_s >= support`
    // selects never overflows in f32 for hearts (where r_s can reach 4 r).
    let two_s = g.mul(two, b.sigma);
    let rs_eff_raw = g.select(CmpOp::Ge, rs, b.support, b.radius, rs);
    let rs_eff = g.let_explicit("rs_eff", rs_eff_raw);
    let rs_minus_r = g.sub(rs_eff, b.radius);
    let rs_plus_r = g.add(rs_eff, b.radius);
    let arg_plus = g.mul(two_s, rs_minus_r);
    let pos_arg_minus = g.mul(two_s, rs_plus_r);
    let arg_minus = g.neg(pos_arg_minus);
    let e_plus_raw = g.exp(arg_plus);
    let e_plus = g.let_explicit("e_plus", e_plus_raw);
    let e_minus_raw = g.exp(arg_minus);
    let e_minus = g.let_explicit("e_minus", e_minus_raw);

    let q2 = g.sqr(b.q);
    let d1 = g.add(one, q2);
    let d2 = g.add(d1, e_plus);
    let denom_raw = g.add(d2, e_minus);
    let denom = g.let_explicit("denom", denom_raw);

    let cutoff = g.constant(PROFILE_CUTOFF);
    let rescale = g.constant(1.0 / (1.0 - PROFILE_CUTOFF));
    let top = g.div(b.numerator, denom);
    let lowered = g.sub(top, cutoff);
    let f_in = g.mul(lowered, rescale);
    let f_nonneg = g.max(f_in, zero);
    let f_val = g.select(CmpOp::Ge, rs, b.support, zero, f_nonneg);

    // Stabilized gradient ∇f = (f'(r_s)/r_s) * (r_s ∇r_s), finite at r = 0 and
    // cancellation-free for u = 2 σ r_s < 0.5 via the sinh(u)/u Taylor series.
    let f = g.let_custom_deriv("f", f_val, |g, _| {
        let u_raw = g.mul(two_s, rs);
        let u = g.let_explicit("u", u_raw);
        let u2 = g.sqr(u);
        // sinh(u)/u ≈ 1 + u^2/6 * (1 + u^2/20 * (1 + u^2/42)), error < 1.1e-8 for u < 0.5.
        let c42 = g.constant(1.0 / 42.0);
        let c20 = g.constant(1.0 / 20.0);
        let c6 = g.constant(1.0 / 6.0);
        let t42 = g.mul(u2, c42);
        let s42 = g.add(one, t42);
        let t20 = g.mul(u2, c20);
        let p20 = g.mul(t20, s42);
        let s20 = g.add(one, p20);
        let t6 = g.mul(u2, c6);
        let p6 = g.mul(t6, s20);
        let sinhc = g.add(one, p6);

        let four = g.constant(4.0);
        let four_s = g.mul(four, b.sigma);
        let four_sq = g.mul(four_s, b.q);
        let diff_small = g.mul(four_sq, sinhc);
        let e_diff = g.sub(e_plus, e_minus);
        let diff_large = g.div(e_diff, rs);
        let half = g.constant(0.5);
        let diff_over_r = g.select(CmpOp::Lt, u, half, diff_small, diff_large);

        let denom2 = g.sqr(denom);
        let neg_num = g.neg(b.numerator);
        let neg_num_2s = g.mul(neg_num, two_s);
        let slope_num = g.mul(neg_num_2s, diff_over_r);
        let slope_div = g.div(slope_num, denom2);
        let df_over_rs_in = g.mul(slope_div, rescale);
        let df_over_rs_raw = g.select(CmpOp::Le, f_val, zero, zero, df_over_rs_in);
        let df_over_rs = g.let_explicit("df_over_rs", df_over_rs_raw);

        // r_s ∇r_s: d for sphere; (1+k)^2 r^2 [d(r - 2kz) + k r^2 axis] / den^3 for heart.
        let one_plus_k2 = g.sqr(one_plus_k);
        let den_safe = g.select(CmpOp::Eq, r, zero, one, den);
        let den3 = g.powi(den_safe, 3);
        let scale_num = g.mul(one_plus_k2, r2);
        let scale_heart = g.div(scale_num, den3);
        let two_kz = g.mul(two, kz);
        let along = g.sub(r, two_kz);
        let kr2 = g.mul(b.dimple, r2);

        let rs_grad: [ExprId; 3] = std::array::from_fn(|i| {
            let t1 = g.mul(d[i], along);
            let t2 = g.mul(kr2, b.axis[i]);
            let inner = g.add(t1, t2);
            let h = g.mul(scale_heart, inner);
            let h_safe = g.select(CmpOp::Eq, r, zero, zero, h);
            g.select(CmpOp::Eq, b.dimple, zero, d[i], h_safe)
        });

        [
            zero,
            g.mul(df_over_rs, rs_grad[0]),
            g.mul(df_over_rs, rs_grad[1]),
            g.mul(df_over_rs, rs_grad[2]),
        ]
    });

    let neg_def = g.neg(b.deficit);
    let delta_alpha = g.mul(neg_def, f);
    let delta_beta = [
        g.mul(b.flow[0], f),
        g.mul(b.flow[1], f),
        g.mul(b.flow[2], f),
    ];

    let spec = ComposedAdmSpec {
        name: "flat_slice".to_owned(),
        skip_if_nonneg: Some(skip_if_nonneg),
        delta_alpha,
        delta_beta,
    };
    if include_jet2 {
        CompiledComposedAdm::compile_with_jet2(&mut g, &spec, limits)
    } else {
        CompiledComposedAdm::compile(&mut g, &spec, limits)
    }
}
