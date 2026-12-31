//! Warp bubbles on a flat slice: closed-form lapse and shift lobes on
//! Minkowski space (Showcase Demo 6, `docs/designs/s4-demo.md`, The bubble).
//!
//! In ADM form with the flat spatial metric δ_ij, for bubbles b with fixed
//! centres:
//!
//! ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)²,
//! α = 1 − Σ_b (1 − α₀_b) f_b,  β = Σ_b v_b f_b ê_b,
//!
//! so g_tt = −α² + |β|², g_ti = −βⁱ, g_ij = δ_ij, and g^tt = −1/α²,
//! g^ti = −βⁱ/α², g^ij = δ^ij − βⁱβʲ/α². Shifts add and lapse deficits add
//! (the design's composition rule for lobes). The profile f_b is
//! Alcubierre's top hat of radius R and wall steepness σ around the centre
//! ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)),
//!
//! f = [tanh(σ(r + R)) − tanh(σ(r − R))] / [2 tanh(σR)],
//!
//! evaluated in the equal form (1 + q)² / (1 + q² + e^{2σ(r − R)} +
//! e^{−2σ(r + R)}) with q = e^{−2σR}, which neither cancels near the centre
//! nor overflows for thin walls. The bubble ends at its support radius, where
//! the top hat falls to [`PROFILE_CUTOFF`], C = 2⁻²⁴ (f32's resolution):
//! the profile is the top hat lowered by C and rescaled,
//! f = (top hat − C)/(1 − C), which reaches zero there, and zero beyond, where
//! spacetime is exactly flat (decision D4 A). Cutting the top hat off
//! without lowering it would make the metric jump by C at the support
//! sphere, and every ray crossing it would leave with its null constraint
//! broken by about 2C(v + |1 − α₀|). With every α₀ = 1 and the centre moving
//! at v this would be Alcubierre's bubble; here the centre stays put and
//! space streams through it, so the bubble bends light while it hovers.
//!
//! A bubble's shape is a sphere, or Lazar's heart ([`BubbleShape::Heart`],
//! `docs/research/lazar-s4-optical-claims.md`, B5): the same profile of a
//! shaped radius r_s = (1 + k) r² / (r − k z), z the offset along the axis
//! against the flow, −ê, and k = [`HEART_DIMPLE`]. Its level sets are
//! limaçons of revolution, r = r_s (1 − k cos ψ)/(1 + k) with ψ measured from
//! that axis: as wide as the sphere of the same radius opposite the axis,
//! (1 − k)/(1 + k) of it on the axis, where they dimple (k > ½), so the
//! surface folds over the top into a heart. As r_s ≥ r the heart lies
//! inside its sphere's support. Its wall is [`BubbleShape::steepness`] = 4
//! times as steep as the sphere's on the axis and up to
//! [`BubbleShape::gradient_bound`] = 4.06 times just off it; the wall chord
//! and the validator's wall bound scale by the first, as
//! [`WALL_FLOOR_MARGIN`] holds the 1.5 % between them, and the step cap's gaps
//! to the shell by the second.
//!
//! The metric is static, so ∂_t is a Killing vector; it is timelike, and a
//! static observer exists, where |β| < α. Both
//! [`MetricProvider::geodesic_acceleration`] (the hot path) and
//! [`Christoffel::christoffel`] are generated at build time by
//! `metric-compiler`; the tests hold them to a hand-written closed form.

use std::fmt;

use crate::wgsl::MAX_ENTITIES;
use crate::{
    Chart, Christoffel, ChristoffelSymbols, Mat4, MetricDerivatives, MetricJet2, MetricProvider,
    Vec4,
};

// diff-guard-ok: build.rs generated metric module exposes optional helper fns
#[allow(clippy::all, dead_code, unused_variables)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/compiled_flat_slice.rs"));
}

/// The most bubbles one [`FlatSlice`] holds: the WGSL entity array's size.
pub const MAX_BUBBLES: usize = MAX_ENTITIES;

/// The top-hat value C at which a bubble ends: 2⁻²⁴, the resolution of an
/// f32 next to 1. The profile is (top hat − C)/(1 − C) inside the support
/// radius, where the top hat equals C, and zero beyond.
pub const PROFILE_CUTOFF: f64 = 1.0 / 16_777_216.0;

/// Half-width of a bubble's wall shell, |r − R| < WALL_SHELL/σ, in units of
/// the wall thickness 1/σ: inside it steps are limited to [`WALL_CHORD`]
/// (decision D20 A). The profile changes by less than 0.04 % of its full
/// height beyond it.
pub const WALL_SHELL: f64 = 4.0;

/// The longest spatial chord of a step inside the wall shell, in units of
/// the wall thickness 1/σ (decision D20 A).
pub const WALL_CHORD: f64 = 0.25;

/// How many bubble crossings 2(R + WALL_SHELL/σ), in coordinate time, a ray
/// may spend inside the bubbles' support spheres before it ends TRAPPED
/// (decision D12 A).
pub const TRAP_CROSSINGS: f64 = 50.0;

/// The trap rule at a flow horizon: a ray ends TRAPPED once the frequency
/// the slice's normal observer measures, α kᵗ, exceeds this multiple of its
/// Killing energy |k_t|, which the ray conserves (the integrators take it
/// at the ray's start). For a null ray moving in direction n̂ the ratio is
/// 1/(α + β·n̂): at most 1/(α − |β|) where a static observer exists (100 in
/// a core with α₀ = 0.01 and no flow), unbounded only as a ray settles onto
/// a horizon, where |β| = α and it moves against the flow. A thousand, not
/// more: on the f32 GPU a ray settling onto a horizon has its steps cut by
/// rounding in the step control as its momentum grows, and from about 2,000
/// they no longer advance it (`crates/render/tests/gpu_flat_slice.rs`).
pub const TRAP_BLUESHIFT: f64 = 1e3;

/// The GPU integrator's step floor, in units of the scene's length unit
/// (the smallest bubble radius): a step no longer than this ends its ray
/// STEP_UNDERFLOW (`STEP_FLOOR_ULPS · ε32` in integrator.wgsl). A wall
/// thinner than [`FlatSlice::thinnest_wall`] needs shorter steps.
pub const GPU_STEP_FLOOR: f64 = 64.0 * f32::EPSILON as f64;

/// How many GPU step floors the wall chord at light's fastest speed takes in
/// the thinnest wall ([`FlatSlice::thinnest_wall`]). Measured from 120 m on a
/// 20 m bubble in a 100c flow at the default tolerance: at 2 the step control
/// ends hundreds of rays STEP_UNDERFLOW in the wall, at 8 none
/// (`crates/render/tests/gpu_flat_slice.rs`). Rays settling onto a horizon
/// in a slow core, and tolerances near f32's resolution, can still end
/// STEP_UNDERFLOW in thicker walls.
pub const WALL_FLOOR_MARGIN: f64 = 8.0;

/// The shape of a bubble's top hat (see the module documentation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BubbleShape {
    /// Alcubierre's: a sphere about the centre.
    #[default]
    Sphere,
    /// Lazar's heart (B5): a limaçon of revolution about the axis against
    /// the flow, dimpled there.
    Heart,
}

/// k of the heart's limaçon r = r_s (1 − k cos ψ)/(1 + k): its waist on the
/// axis is (1 − k)/(1 + k) = ¼ of its width opposite, and it dimples there
/// (a cardioid at k = 1 would have a cusp).
pub const HEART_DIMPLE: f64 = 0.6;

impl BubbleShape {
    /// k of the shaped radius: 0 for a sphere.
    pub fn dimple(self) -> f64 {
        match self {
            Self::Sphere => 0.0,
            Self::Heart => HEART_DIMPLE,
        }
    }

    /// |∇r_s| on the axis, (1 + k)/(1 − k): how many times steeper than a
    /// sphere's the wall gets where the heart is narrowest, and its width
    /// over its waist. Off the axis |∇r_s| peaks a little higher
    /// ([`Self::gradient_bound`]).
    pub fn steepness(self) -> f64 {
        steepness_of(self.dimple())
    }

    /// The largest |∇r_s|. With u = 1 − k cos ψ, ψ from the axis, r_s =
    /// (1 + k) r/u and |∇r_s|² = (1 + k)² (2u + k² − 1)/u⁴, which peaks at
    /// u = 2(1 − k²)/3 when that lies in [1 − k, 1 + k] (k ≥ ½) and on the
    /// axis, u = 1 − k, otherwise: 4.0595 for the heart, 1 for a sphere.
    pub fn gradient_bound(self) -> f64 {
        gradient_bound_of(self.dimple())
    }
}

/// [`BubbleShape::steepness`] of a shape with dimple `k`.
fn steepness_of(k: f64) -> f64 {
    (1.0 + k) / (1.0 - k)
}

/// [`BubbleShape::gradient_bound`] of a shape with dimple `k`.
fn gradient_bound_of(k: f64) -> f64 {
    let u = (1.0 - k).max(2.0 * (1.0 - k * k) / 3.0);
    (1.0 + k) * (2.0 * u + k * k - 1.0).sqrt() / (u * u)
}

/// One warp bubble's parameters, the five dials of the design and the
/// bubble's centre. Lengths in the scene's unit (metres in the Showcase
/// Demo 6 scenes), speeds in units of c.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarpBubble {
    /// The fixed centre (x, y, z).
    pub centre: [f64; 3],
    /// Radius R of the top hat, at least [`MIN_LENGTH`](crate::MIN_LENGTH).
    pub radius: f64,
    /// Wall steepness σ; the wall is about 1/σ thick.
    pub sigma: f64,
    /// Flow speed v ≥ 0 of space streaming through the bubble's core.
    pub speed: f64,
    /// Flow direction ê; need not be normalised, but must not be zero.
    pub direction: [f64; 3],
    /// Clock rate α₀ > 0 inside the bubble: the core's lapse.
    pub lapse: f64,
    /// The top hat's shape.
    pub shape: BubbleShape,
}

/// Why a set of bubbles cannot form a [`FlatSlice`].
#[derive(Clone, Debug, PartialEq)]
pub struct BubbleError {
    /// Index of the offending bubble, or `None` for the set as a whole.
    pub bubble: Option<usize>,
    pub message: String,
}

impl fmt::Display for BubbleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.bubble {
            Some(i) => write!(f, "bubble {i}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for BubbleError {}

/// A bubble with the constants its profile needs, computed once. Its fields
/// lie in the order of [`FlatSlice::entity_params`] (`p0` to `p3`), so the
/// generated kernels read the lobes as they are.
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Lobe {
    centre: [f64; 3],
    radius: f64,
    /// v ê, the core's shift.
    flow: [f64; 3],
    sigma: f64,
    /// 1 − α₀, the core's lapse deficit.
    deficit: f64,
    /// q = e^{−2σR}.
    q: f64,
    /// (1 + q)², the top hat's numerator.
    numerator: f64,
    /// The radius at which the top hat equals PROFILE_CUTOFF and the
    /// profile reaches zero.
    support: f64,
    /// The shape's axis, −ê (unit), and its k (0 for a sphere).
    axis: [f64; 3],
    dimple: f64,
}

/// Warp bubbles on Minkowski space, at most [`MAX_BUBBLES`], in inertial
/// Cartesian coordinates, optionally with a constant asymptotic background
/// shift β_∞ (for comoving Alcubierre warp bubbles β(x) = −v(1 − f(r)) ê or
/// boosted flat-space observers in Special Relativity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatSlice {
    lobes: [Lobe; MAX_BUBBLES],
    count: usize,
    background_shift: [f64; 3],
    /// [`subluminal_margin`], fixed by the bubbles and the shift.
    subluminal_margin: Option<f64>,
}

/// α, ∇α, β and the shift's Jacobian `jac[i][j]` = ∂_j βⁱ at a point.
#[cfg(test)]
struct Fields {
    alpha: f64,
    grad_alpha: [f64; 3],
    beta: [f64; 3],
    jac: [[f64; 3]; 3],
}

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|c| c.is_finite())
}

/// |v|, scaled by its largest component so that neither huge nor tiny
/// components overflow or underflow the squares.
fn length(v: &[f64; 3]) -> f64 {
    let largest = v.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    if largest == 0.0 || !largest.is_finite() {
        return largest;
    }
    largest * v.iter().map(|c| (c / largest).powi(2)).sum::<f64>().sqrt()
}

/// 1 minus the positive clock deficits 1 − α₀ of the bubbles whose support
/// spheres meet `a`'s (`a` itself included): a lower bound on α within
/// `a`'s support sphere.
fn lapse_bound(lobes: &[Lobe], a: &Lobe) -> f64 {
    let deficit: f64 = lobes
        .iter()
        .filter(|b| {
            let d = [
                a.centre[0] - b.centre[0],
                a.centre[1] - b.centre[1],
                a.centre[2] - b.centre[2],
            ];
            dot(&d, &d).sqrt() < a.support + b.support
        })
        .map(|b| b.deficit.max(0.0))
        .sum();
    1.0 - deficit
}

/// When a boosted slice (`background_shift != 0`) with bubbles stays
/// strictly subluminal everywhere (componentwise upper bound on `|β|`
/// strictly below the lapse lower bound `α_min`), returns the positive
/// coordinate-speed margin `α_min − |β|_max > 0`. No flow horizon exists
/// anywhere in such a slice.
fn subluminal_margin(lobes: &[Lobe], background_shift: [f64; 3]) -> Option<f64> {
    if lobes.is_empty() || background_shift == [0.0; 3] {
        return None;
    }
    let mut lo = background_shift;
    let mut hi = background_shift;
    let mut min_alpha = 1.0;
    for lobe in lobes {
        for c in 0..3 {
            if lobe.flow[c] < 0.0 {
                lo[c] += lobe.flow[c];
            } else {
                hi[c] += lobe.flow[c];
            }
        }
        if lobe.deficit > 0.0 {
            min_alpha -= lobe.deficit;
        }
    }
    let max_beta_sq: f64 = (0..3)
        .map(|c| {
            let m = lo[c].abs().max(hi[c].abs());
            m * m
        })
        .sum();
    let max_beta = max_beta_sq.sqrt();
    (min_alpha > 0.0 && max_beta < min_alpha).then_some(min_alpha - max_beta)
}

impl Lobe {
    fn new(b: &WarpBubble) -> Self {
        let n = length(&b.direction);
        let q = libm::exp(-2.0 * b.sigma * b.radius);
        let numerator = (1.0 + q) * (1.0 + q);
        Self {
            centre: b.centre,
            radius: b.radius,
            flow: b.direction.map(|c| b.speed * c / n),
            sigma: b.sigma,
            deficit: 1.0 - b.lapse,
            q,
            numerator,
            support: b.radius + libm::log(support_exp(numerator, q)) / (2.0 * b.sigma),
            axis: b.direction.map(|c| -c / n),
            dimple: b.shape.dimple(),
        }
    }

    /// The shaped radius r_s of the offset d: for a sphere r; for the heart,
    /// with z = axis·d and D = r − k z ≥ (1 − k) r, r_s = (1 + k) r²/D.
    fn shaped_radius(&self, d: &[f64; 3]) -> f64 {
        let r = dot(d, d).sqrt();
        let k = self.dimple;
        if k == 0.0 || r == 0.0 {
            return r;
        }
        let z = dot(&self.axis, d);
        let den = r - k * z;
        (1.0 + k) * r * r / den
    }

    /// The shaped radius r_s of the offset d and r_s ∇r_s, so that ∇f =
    /// (f′(r_s)/r_s) r_s ∇r_s stays finite at the centre: for a sphere r and
    /// d; for the heart, with z = axis·d and D = r − k z ≥ (1 − k) r,
    /// r_s = (1 + k) r²/D and r_s ∇r_s = (1 + k)² r² [d (r − 2kz) + k r² axis]/D³.
    #[cfg(test)]
    fn shaped(&self, d: &[f64; 3]) -> (f64, [f64; 3]) {
        let r = dot(d, d).sqrt();
        let k = self.dimple;
        if k == 0.0 || r == 0.0 {
            return (r, *d);
        }
        let z = dot(&self.axis, d);
        let den = r - k * z;
        let rs = (1.0 + k) * r * r / den;
        let scale = (1.0 + k) * (1.0 + k) * r * r / (den * den * den);
        let along = r - 2.0 * k * z;
        let grad = std::array::from_fn(|i| scale * (d[i] * along + k * r * r * self.axis[i]));
        (rs, grad)
    }

    /// |∇r_s| on the axis, (1 + k)/(1 − k) ([`BubbleShape::steepness`]).
    fn steepness(&self) -> f64 {
        steepness_of(self.dimple)
    }

    /// The largest |∇r_s| ([`BubbleShape::gradient_bound`]): r_s changes by
    /// at most this much per unit of distance.
    fn gradient_bound(&self) -> f64 {
        gradient_bound_of(self.dimple)
    }

    /// The offset x⃗ − c of a position from the centre.
    fn offset(&self, x: &Vec4) -> [f64; 3] {
        [
            x[1] - self.centre[0],
            x[2] - self.centre[1],
            x[3] - self.centre[2],
        ]
    }

    /// f(r) and f′(r)/r, so that ∇f = (f′/r)(x⃗ − c) stays finite at the
    /// centre. With D = 1 + q² + e^{2σ(r − R)} + e^{−2σ(r + R)} the top hat
    /// is (1 + q)²/D and its slope over r is −(1 + q)² 2σ (e^{2σ(r − R)} −
    /// e^{−2σ(r + R)}) / (r D²); near the centre the difference is
    /// 2q sinh(2σr), so the quotient is 4σq sinh(u)/u with u = 2σr. Both are
    /// lowered and rescaled by the cutoff. The hot path needs only f
    /// ([`Self::profile_value`]); the slope is the tests' closed form's.
    #[cfg(test)]
    fn profile(&self, r: f64) -> (f64, f64) {
        if r >= self.support {
            return (0.0, 0.0);
        }
        let s = self.sigma;
        let e_plus = libm::exp(2.0 * s * (r - self.radius));
        let e_minus = libm::exp(-2.0 * s * (r + self.radius));
        let d = 1.0 + self.q * self.q + e_plus + e_minus;
        let u = 2.0 * s * r;
        let difference_over_r = if u < 0.5 {
            let sinhc = if u == 0.0 { 1.0 } else { libm::sinh(u) / u };
            4.0 * s * self.q * sinhc
        } else {
            (e_plus - e_minus) / r
        };
        let rescale = 1.0 / (1.0 - PROFILE_CUTOFF);
        (
            (self.numerator / d - PROFILE_CUTOFF) * rescale,
            -self.numerator * 2.0 * s * difference_over_r / (d * d) * rescale,
        )
    }

    /// The profile f(r) without its slope (see `profile`).
    fn profile_value(&self, r: f64) -> f64 {
        if r >= self.support {
            return 0.0;
        }
        let s = self.sigma;
        let e_plus = libm::exp(2.0 * s * (r - self.radius));
        let e_minus = libm::exp(-2.0 * s * (r + self.radius));
        let d = 1.0 + self.q * self.q + e_plus + e_minus;
        let rescale = 1.0 / (1.0 - PROFILE_CUTOFF);
        (self.numerator / d - PROFILE_CUTOFF) * rescale
    }

    /// The wall shell's half-width WALL_SHELL/σ, in r_s.
    fn shell(&self) -> f64 {
        WALL_SHELL / self.sigma
    }

    /// The spheres about the centre that hold the wall shell |r_s − R| <
    /// WALL_SHELL/σ between them: R ∓ WALL_SHELL/σ for a sphere; for the
    /// heart, whose r ranges from r_s (1 − k)/(1 + k) to r_s, the inner one
    /// shrunk by that factor.
    fn shell_spheres(&self) -> (f64, f64) {
        let w = self.shell();
        ((self.radius - w) / self.steepness(), self.radius + w)
    }

    /// This bubble's step cap (see [`FlatSlice`]'s `step_cap`): in the wall
    /// shell |r_s − R| < WALL_SHELL/σ the time a WALL_CHORD/σ chord takes;
    /// elsewhere the time to the next sphere of [`Self::shell_spheres`]
    /// along the straight line (or to the support sphere from outside it)
    /// and, inside the support sphere, at most the time to cover the gap to
    /// the shell, at least the chord's time; `None` when it does not limit
    /// the step. The gap is at least |r − sphere|, and at least the shell's
    /// distance in r_s over the largest |∇r_s| ([`Self::gradient_bound`]),
    /// so the heart's chord holds in its wall alone, not in all the spheres
    /// hold between them.
    fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        let d = self.offset(x);
        let r = dot(&d, &d).sqrt();
        let speed = dot(motion, motion).sqrt();
        // A heart's wall is steepness() times as steep as a sphere's on its
        // axis (up to 1.5 % more off it, inside WALL_FLOOR_MARGIN's slack).
        let steep = self.steepness();
        let chord_time = WALL_CHORD / (self.sigma * steep) / speed;
        if r >= self.support {
            // Spacetime is flat out here, and the line exact.
            let line = time_to_sphere(&d, motion, self.support, false)?;
            return Some(line.max(chord_time));
        }
        let rs = self.shaped_radius(&d);
        let w = self.shell();
        let (inner, outer) = self.shell_spheres();
        // A ray that passes the shell never meets it on its line, but the
        // profile's tail beside the shell still bends it: there no step is
        // longer than its gap to the shell.
        let (line, gap) = if rs >= self.radius + w {
            // Outside the shell, which lies inside the outer sphere.
            let line = if r >= outer {
                time_to_sphere(&d, motion, outer, false)
            } else {
                None
            };
            (line, (r - outer).max((rs - outer) / self.gradient_bound()))
        } else if rs <= self.radius - w {
            // Inside it, and outside the inner sphere for a heart's dimple.
            let line = if r <= inner {
                time_to_sphere(&d, motion, inner, true)
            } else {
                None
            };
            (
                line,
                (inner - r).max((self.radius - w - rs) / self.gradient_bound()),
            )
        } else {
            return Some(chord_time);
        };
        let gap = gap / speed;
        Some(line.map_or(gap, |t| t.min(gap)).max(chord_time))
    }
}

/// e^{2σ(r_s − R)} at the support radius r_s, where the top hat
/// (1 + q)²/(1 + q² + E + q²/E) with E = e^{2σ(r − R)} equals the cutoff C:
/// the larger root of E² − A E + q² = 0 with A = (1 + q)²/C − 1 − q².
fn support_exp(numerator: f64, q: f64) -> f64 {
    let a = numerator / PROFILE_CUTOFF - 1.0 - q * q;
    0.5 * (a + (a * a - 4.0 * q * q).sqrt())
}

/// The first time t ≥ 0 at which the line d⃗ + m⃗ t meets the sphere of
/// radius `rho` about the origin, starting `inside` it or outside; `None`
/// when it never does. A start on the sphere, or one rounding puts on the
/// other side, meets it at once (t = 0), so a step that landed on a sphere
/// still sees it.
fn time_to_sphere(d: &[f64; 3], m: &[f64; 3], rho: f64, inside: bool) -> Option<f64> {
    let a = dot(m, m);
    let b = 2.0 * dot(d, m);
    let c = dot(d, d) - rho * rho;
    if !(a > 0.0) || (!inside && b >= 0.0) {
        return None;
    }
    if (inside && c >= 0.0) || (!inside && c <= 0.0) {
        return Some(0.0);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let root = disc.sqrt();
    // Each root in the form that does not cancel.
    Some(if !inside {
        2.0 * c / (root - b)
    } else if b <= 0.0 {
        (root - b) / (2.0 * a)
    } else {
        -2.0 * c / (b + root)
    })
}

impl FlatSlice {
    /// Bubbles on Minkowski space. Every parameter must be finite, the
    /// radius at least [`MIN_LENGTH`](crate::MIN_LENGTH), σ positive with σR
    /// at most 1e6 (beyond it the wall is a step at any resolution), v ≥ 0,
    /// ê not zero and α₀ positive, and the clock deficits of overlapping
    /// bubbles must leave the lapse positive: for every bubble, 1 minus the
    /// positive deficits 1 − α₀ of the bubbles whose support spheres meet
    /// its own (itself included) stays above 0. Every point lies in the
    /// support of a set of bubbles that all meet one of them, so this bounds
    /// α from below everywhere.
    pub fn new(bubbles: &[WarpBubble]) -> Result<Self, BubbleError> {
        Self::with_background_shift(bubbles, [0.0; 3])
    }

    /// Bubbles on Minkowski space with a constant asymptotic background shift
    /// `background_shift` (β_∞). With `background_shift = -v ê` and one bubble
    /// of speed `v` along `ê` at the origin, the shift is `β = -v (1 - f) ê`
    /// (zero inside the bubble, `-v ê` outside): the comoving frame of an
    /// Alcubierre warp bubble moving at velocity `v ê`. With no bubbles and
    /// `|β_∞| < 1`, this is flat Minkowski space in a boosted ship frame
    /// (Special Relativity).
    pub fn with_background_shift(
        bubbles: &[WarpBubble],
        background_shift: [f64; 3],
    ) -> Result<Self, BubbleError> {
        if !finite(&background_shift) {
            return Err(BubbleError {
                bubble: None,
                message: "background shift must be finite".to_owned(),
            });
        }
        let has_bg = background_shift != [0.0; 3];
        if (bubbles.is_empty() && !has_bg) || bubbles.len() > MAX_BUBBLES {
            return Err(BubbleError {
                bubble: None,
                message: format!("needs 1 to {MAX_BUBBLES} bubbles, got {}", bubbles.len()),
            });
        }
        let err = |i: usize, message: String| {
            Err(BubbleError {
                bubble: Some(i),
                message,
            })
        };
        for (i, b) in bubbles.iter().enumerate() {
            if !finite(&b.centre) || !finite(&b.direction) {
                return err(i, "centre and direction must be finite".to_owned());
            }
            if !(b.radius.is_finite() && b.radius >= crate::MIN_LENGTH) {
                return err(
                    i,
                    format!(
                        "radius must be finite and at least {:e}, got {}",
                        crate::MIN_LENGTH,
                        b.radius
                    ),
                );
            }
            if !(b.sigma > 0.0 && b.sigma * b.radius <= 1e6) {
                return err(
                    i,
                    format!(
                        "sigma must be positive with sigma × radius at most 1e6, got {}",
                        b.sigma
                    ),
                );
            }
            if !(b.speed.is_finite() && b.speed >= 0.0) {
                return err(
                    i,
                    format!("speed must be finite and not negative, got {}", b.speed),
                );
            }
            if length(&b.direction) == 0.0 {
                return err(i, "direction must not be zero".to_owned());
            }
            if !(b.lapse.is_finite() && b.lapse > 0.0) {
                return err(
                    i,
                    format!("lapse must be finite and positive, got {}", b.lapse),
                );
            }
        }
        let fallback = WarpBubble {
            centre: [0.0; 3],
            radius: 1.0,
            sigma: 1.0,
            speed: 0.0,
            direction: [1.0, 0.0, 0.0],
            lapse: 1.0,
            shape: BubbleShape::Sphere,
        };
        // Unused slots repeat the first bubble (or fallback when empty); `count` hides them.
        let lobes: [Lobe; MAX_BUBBLES] = std::array::from_fn(|i| {
            Lobe::new(
                bubbles
                    .get(i)
                    .or_else(|| bubbles.first())
                    .unwrap_or(&fallback),
            )
        });
        let lobes_in_use = &lobes[..bubbles.len()];
        for (i, a) in lobes_in_use.iter().enumerate() {
            let lapse = lapse_bound(lobes_in_use, a);
            if !(lapse > 0.0) {
                return err(
                    i,
                    format!(
                        "the clock rates of the bubbles overlapping this one leave a lapse of \
                         {lapse} where they overlap; it must stay positive"
                    ),
                );
            }
        }
        Ok(Self {
            lobes,
            count: bubbles.len(),
            background_shift,
            subluminal_margin: subluminal_margin(lobes_in_use, background_shift),
        })
    }

    /// Constant asymptotic background shift β_∞ (zero for stationary slices).
    pub fn background_shift(&self) -> [f64; 3] {
        self.background_shift
    }

    fn lobes(&self) -> &[Lobe] {
        &self.lobes[..self.count]
    }

    /// The number of bubbles.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether there are no bubbles, only a background shift.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The bubbles' entity parameters for the WGSL module, in order, before
    /// their conversion to f32: `p0` = (centre, R), `p1` = (v ê, σ), `p2` =
    /// (1 − α₀, q, (1 + q)², the support radius), `p3` = (the shape's axis
    /// −ê, its k: 0 for a sphere). The shader lowers and
    /// rescales the top hat by its own copy of [`PROFILE_CUTOFF`].
    pub fn entity_params(&self) -> impl Iterator<Item = [[f64; 4]; 4]> + '_ {
        self.packed_entities().iter().copied()
    }

    /// The lobes as the generated kernels read them: [`Self::entity_params`].
    fn packed_entities(&self) -> &[[[f64; 4]; 4]] {
        bytemuck::cast_slice(self.lobes())
    }

    /// The least lapse the bubbles' overlaps leave, a lower bound on α
    /// everywhere, and the bubble whose overlaps leave it: [`FlatSlice::new`]
    /// requires it positive, the scene validator at least the slowest clock
    /// rate the f32 GPU resolves.
    pub fn lapse_floor(&self) -> (usize, f64) {
        if self.count == 0 {
            return (0, 1.0);
        }
        self.lobes()
            .iter()
            .enumerate()
            .map(|(i, a)| (i, lapse_bound(self.lobes(), a)))
            .fold(
                (0, f64::INFINITY),
                |low, x| if x.1 < low.1 { x } else { low },
            )
    }

    /// The thinnest wall 1/σ of bubble `i` the f32 GPU steps through: one
    /// whose WALL_CHORD/σ chord (shorter by the shape's steepness for the
    /// heart), at light's fastest coordinate speed α + |β|
    /// ≤ 1 + Σ max(α₀ − 1, 0) + Σ v, takes [`WALL_FLOOR_MARGIN`] times
    /// [`GPU_STEP_FLOOR`] of the wall's distance from the origin, |c| + R.
    /// That is never less than the smallest radius, the unit the GPU's step
    /// floor is measured in, and it is how far out the f32 coordinates lie
    /// that each step must move (one ulp is 7.8 mm 100 km out). The chord
    /// caps a step in the wall shell, and the step control cuts steps well
    /// below it to resolve the wall. Panics if `i` is not a bubble's index.
    pub fn thinnest_wall(&self, i: usize) -> f64 {
        let fastest = 1.0
            + length(&self.background_shift)
            + self
                .lobes()
                .iter()
                .map(|l| (-l.deficit).max(0.0) + length(&l.flow))
                .sum::<f64>();
        let lobe = &self.lobes()[i];
        let reach = length(&lobe.centre) + lobe.radius;
        WALL_FLOOR_MARGIN * GPU_STEP_FLOOR * reach * fastest / WALL_CHORD * lobe.steepness()
    }

    /// The smallest bubble radius: the scene's unit of length for the
    /// integrators' absolute step limits (1.0 when there are no bubbles, only
    /// a constant background shift).
    pub fn smallest_radius(&self) -> f64 {
        if self.count == 0 {
            return 1.0;
        }
        self.lobes()
            .iter()
            .map(|l| l.radius)
            .fold(f64::INFINITY, f64::min)
    }

    /// The support radius of bubble `i`: beyond it the bubble is absent.
    pub fn support_radius(&self, i: usize) -> f64 {
        self.lobes()[i].support
    }

    /// α and β at a point (the tests' `fields` adds their derivatives).
    fn alpha_beta(&self, x: &Vec4) -> (f64, [f64; 3]) {
        let mut alpha = 1.0;
        let mut beta = self.background_shift;
        for lobe in self.lobes() {
            let f = lobe.profile_value(lobe.shaped_radius(&lobe.offset(x)));
            if f == 0.0 {
                continue;
            }
            alpha -= lobe.deficit * f;
            for i in 0..3 {
                beta[i] += lobe.flow[i] * f;
            }
        }
        (alpha, beta)
    }

    #[cfg(test)]
    fn fields(&self, x: &Vec4) -> Fields {
        let mut out = Fields {
            alpha: 1.0,
            grad_alpha: [0.0; 3],
            beta: self.background_shift,
            jac: [[0.0; 3]; 3],
        };
        for lobe in self.lobes() {
            let (rs, rs_grad) = lobe.shaped(&lobe.offset(x));
            let (f, df_over_r) = lobe.profile(rs);
            if f == 0.0 {
                continue;
            }
            let grad_f = rs_grad.map(|c| df_over_r * c);
            out.alpha -= lobe.deficit * f;
            for i in 0..3 {
                out.grad_alpha[i] -= lobe.deficit * grad_f[i];
                out.beta[i] += lobe.flow[i] * f;
                for j in 0..3 {
                    out.jac[i][j] += lobe.flow[i] * grad_f[j];
                }
            }
        }
        out
    }
}

impl MetricProvider for FlatSlice {
    fn chart(&self) -> Chart {
        Chart::Cartesian
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        generated::metric(x, self.packed_entities(), self.background_shift)
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        generated::inverse_metric(x, self.packed_entities(), self.background_shift)
    }

    /// Contracted geodesic acceleration −Γ^μ_{αβ} k^α k^β, generated at build
    /// time by `metric-compiler` over the N-entity parameter loop.
    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        generated::geodesic_acceleration(x, k, self.packed_entities(), self.background_shift)
    }

    /// Finite, with a positive lapse.
    fn valid(&self, x: &Vec4) -> bool {
        finite(x) && {
            let alpha = self.alpha_beta(x).0;
            alpha.is_finite() && alpha > 0.0
        }
    }

    /// ∂_t where it is timelike, |β| < α.
    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        let (alpha, beta) = self.alpha_beta(x);
        (alpha * alpha > dot(&beta, &beta)).then_some([1.0, 0.0, 0.0, 0.0])
    }

    /// Per bubble: outside its support sphere a step may go at most to that
    /// sphere; in its wall shell, |r − R| < WALL_SHELL/σ, at most a chord of
    /// WALL_CHORD/σ; elsewhere inside the sphere at most to the shell, and
    /// no farther than its gap to the shell, so a ray passing beside the
    /// shell resolves the profile's tail there. A
    /// distance becomes a time with the ray's coordinate speed, so where a
    /// ray barely moves (at a flow horizon) its steps race ahead in time and
    /// the trap rule ends it soon (decision D20 A). The sphere a ray heads
    /// for is found on its straight line: exact outside the support sphere,
    /// where spacetime is flat, and a guide inside it, where every cap is at
    /// least the chord's time so steps cannot shrink towards a sphere they
    /// approach. The smallest cap of all bubbles wins; no cap at all
    /// (infinity) once the ray leaves every bubble behind, where a
    /// Dormand-Prince step is exact at any length.
    fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        Some(
            self.lobes()
                .iter()
                .filter_map(|lobe| lobe.step_cap(x, motion))
                .fold(f64::INFINITY, f64::min),
        )
    }

    /// Flat where the box misses every bubble's support sphere: beyond it
    /// the profile is exactly zero, so α = 1 and β = 0. The heart's shaped
    /// radius r_s is never below r, so its support in r_s lies inside the
    /// same sphere in r.
    fn flat_in_box(&self, min: &[f64; 3], max: &[f64; 3], _time: f64) -> bool {
        self.background_shift == [0.0; 3]
            && self.lobes().iter().all(|lobe| {
                let gap: [f64; 3] = std::array::from_fn(|a| {
                    (min[a] - lobe.centre[a])
                        .max(lobe.centre[a] - max[a])
                        .max(0.0)
                });
                length(&gap) >= lobe.support
            })
    }

    /// TRAP_CROSSINGS crossings of the largest bubble, 2(R + WALL_SHELL/σ)
    /// each (decision D12 A); scaled by `1 / (α_min − |β|_max)` on strictly
    /// subluminal boosted slices so escaping rear rays never exhaust the
    /// coordinate-time budget; `None` when there are no bubbles.
    fn trap_budget(&self) -> Option<f64> {
        if self.count == 0 {
            return None;
        }
        let widest = self
            .lobes()
            .iter()
            .map(|l| 2.0 * (l.radius + l.shell()))
            .fold(0.0, f64::max);
        let base = TRAP_CROSSINGS * widest;
        Some(match self.subluminal_margin {
            Some(margin) => base / margin.max(1e-6),
            None => base,
        })
    }

    /// Inside any bubble's support sphere.
    fn in_trap_region(&self, x: &Vec4) -> bool {
        self.lobes().iter().any(|l| {
            let d = l.offset(x);
            dot(&d, &d) < l.support * l.support
        })
    }

    /// α|kᵗ| > TRAP_BLUESHIFT |k_t|, the energy k_t = (|β|² − α²) kᵗ − β·k⃗
    /// taken at the ray's start. Strictly subluminal boosted slices have no
    /// flow horizon anywhere, so finite subluminal rear redshifts are never
    /// classified as trapped.
    ///
    /// On a boosted (comoving) slice with an outside camera watching a
    /// superluminal bubble (|β_∞| ≥ 1), ∂_t' is spacelike outside the bubble,
    /// so the Killing energy k_t = 1 + v·d̂_cam vanishes on the Mach cone
    /// cos θ = −1/v and turns negative behind it; flooring the reference scale
    /// at 1 (the camera's Eulerian frequency α₀|kᵗ₀| = 1) and gating on
    /// `in_trap_region` keeps flat-space and Mach-cone rays from falsely
    /// trapping while leaving cockpit rays (|k_t| = 1 inside the bubble) and
    /// unboosted hovering bubbles (background_shift == 0) unchanged.
    fn trapped_at_horizon(&self, x: &Vec4, k: &Vec4, energy: f64) -> bool {
        if self.count == 0 || self.subluminal_margin.is_some() {
            return false;
        }
        if self.background_shift != [0.0; 3] {
            return self.in_trap_region(x)
                && self.alpha_beta(x).0 * k[0].abs() > TRAP_BLUESHIFT * energy.abs().max(1.0);
        }
        self.alpha_beta(x).0 * k[0].abs() > TRAP_BLUESHIFT * energy.abs()
    }

    /// Sky exit direction in the external star rest frame (where distant stars
    /// have 4-velocity (1, β_∞)): `normalize(k⃗ − β_∞ kᵗ)`.
    fn sky_direction(&self, k: &Vec4) -> [f64; 3] {
        let bg = self.background_shift;
        if bg == [0.0; 3] {
            return crate::spatial_direction(k);
        }
        let v = [
            k[1] - bg[0] * k[0],
            k[2] - bg[1] * k[0],
            k[3] - bg[2] * k[0],
        ];
        let n = length(&v);
        if n > 0.0 && n.is_finite() {
            [v[0] / n, v[1] / n, v[2] / n]
        } else {
            [0.0, 0.0, 0.0]
        }
    }

    /// Distant sky stars sit at rest in the external universe, with 4-velocity
    /// `(1, β_∞)` outside every bubble's support sphere (strictly timelike for
    /// any speed, including superluminal warp bubbles).
    fn sky_frequency_ratio(&self, x: &Vec4, k: &Vec4) -> f64 {
        if self.background_shift != [0.0; 3] {
            let bg = self.background_shift;
            let u_sky = [1.0, bg[0], bg[1], bg[2]];
            let g = self.metric(x);
            let norm2 = -crate::inner(&g, &u_sky, &u_sky);
            let denom = crate::inner(&g, k, &u_sky);
            return if norm2 > 0.0 && denom != 0.0 && denom.is_finite() {
                norm2.sqrt() / denom
            } else {
                0.0
            };
        }
        crate::static_frequency_ratio(self, x, k)
    }
}

impl Christoffel for FlatSlice {
    /// Γ^μ_{αβ}, generated at build time by `metric-compiler` over the
    /// N-entity parameter loop.
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        generated::christoffel(x, self.packed_entities(), self.background_shift)
    }
}

impl MetricDerivatives for FlatSlice {
    /// First and second metric derivatives over the N-entity parameter loop,
    /// generated at build time by `metric-compiler`.
    fn metric_jet2(&self, x: &Vec4) -> MetricJet2 {
        let (g, g_inv, dg, d2g) =
            generated::metric_jet2(x, self.packed_entities(), self.background_shift);
        MetricJet2 { g, g_inv, dg, d2g }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bubble(radius: f64, sigma: f64) -> WarpBubble {
        WarpBubble {
            centre: [0.0; 3],
            radius,
            sigma,
            speed: 0.0,
            direction: [0.0, 0.0, 1.0],
            lapse: 1.0,
            shape: BubbleShape::Sphere,
        }
    }

    /// Alcubierre's published tanh form, the referee of the overflow-free
    /// form (where tanh(σR) is not 1 to f64 precision).
    fn tanh_profile(r: f64, radius: f64, sigma: f64) -> f64 {
        (libm::tanh(sigma * (r + radius)) - libm::tanh(sigma * (r - radius)))
            / (2.0 * libm::tanh(sigma * radius))
    }

    /// The top hat lowered and rescaled by the cutoff.
    fn lowered(top_hat: f64) -> f64 {
        (top_hat - PROFILE_CUTOFF) / (1.0 - PROFILE_CUTOFF)
    }

    /// The hand-written closed form of −Γ^μ_{αβ} k^α k^β from the fields, the
    /// milestone-1 hot path before `metric-compiler` generated it: a^μ =
    /// g^μν B_ν with B_ν = ½ ∂_ν g_αβ k^α k^β − k^ρ ∂_ρ g_να k^α. With J the
    /// shift's Jacobian (J k⃗ = (k⃗·∇)β) and the spatial momentum k⃗:
    /// B_t = 2α kᵗ (k⃗·∇α) − 2kᵗ β·(J k⃗) + k⃗·(J k⃗),
    /// B⃗ = (kᵗ)² (−α∇α + Jᵀβ) − kᵗ Jᵀk⃗ + kᵗ J k⃗,
    /// W = (B_t + β·B⃗)/α², aᵗ = −W, a⃗ = B⃗ − β W.
    fn closed_form_acceleration(slice: &FlatSlice, x: &Vec4, k: &Vec4) -> Vec4 {
        let Fields {
            alpha,
            grad_alpha,
            beta,
            jac,
        } = slice.fields(x);
        let kt = k[0];
        let kv = [k[1], k[2], k[3]];
        let jk: [f64; 3] = std::array::from_fn(|i| dot(&jac[i], &kv));
        let column =
            |v: &[f64; 3], i: usize| jac[0][i] * v[0] + jac[1][i] * v[1] + jac[2][i] * v[2];
        let b_t =
            2.0 * alpha * kt * dot(&kv, &grad_alpha) - 2.0 * kt * dot(&beta, &jk) + dot(&kv, &jk);
        let b: [f64; 3] = std::array::from_fn(|i| {
            kt * kt * (-alpha * grad_alpha[i] + column(&beta, i)) - kt * column(&kv, i) + kt * jk[i]
        });
        let w = (b_t + dot(&beta, &b)) / (alpha * alpha);
        [
            -w,
            b[0] - beta[0] * w,
            b[1] - beta[1] * w,
            b[2] - beta[2] * w,
        ]
    }

    // Value: protects=the compiled bubble acceleration against an error in metric-compiler's ADM graph, which the generated Christoffel symbols would share; fails_when=the compiled hot path and the hand-written fields-based closed form disagree in the wall, core or tail; why_new=/code-review finding: the contraction tests compared two outputs of one graph
    #[test]
    fn compiled_acceleration_matches_the_hand_written_closed_form() {
        let tilted = WarpBubble {
            centre: [1.0, -2.0, 3.0],
            speed: 2.0,
            direction: [3.0, 0.0, -4.0],
            lapse: 0.6,
            ..bubble(8.0, 0.8)
        };
        let clocks = WarpBubble {
            centre: [6.0, 0.0, 0.0],
            speed: 0.5,
            direction: [1.0, 1.0, 0.0],
            lapse: 1.4,
            ..bubble(6.0, 1.2)
        };
        let heart = WarpBubble {
            shape: BubbleShape::Heart,
            ..tilted
        };
        for set in [vec![tilted], vec![tilted, clocks], vec![heart, clocks]] {
            let slice = FlatSlice::new(&set).expect("valid bubbles");
            let mut seed = 0x2026_1214_u64;
            let mut uniform = |lo: f64, hi: f64| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                lo + (hi - lo) * ((seed >> 11) as f64 / (1u64 << 53) as f64)
            };
            for _ in 0..600 {
                let x = [
                    0.0,
                    uniform(-14.0, 18.0),
                    uniform(-14.0, 14.0),
                    uniform(-10.0, 16.0),
                ];
                let k = [
                    uniform(-2.0, 2.0),
                    uniform(-2.0, 2.0),
                    uniform(-2.0, 2.0),
                    uniform(-2.0, 2.0),
                ];
                let want = closed_form_acceleration(&slice, &x, &k);
                let got = slice.geodesic_acceleration(&x, &k);
                let scale = want.iter().fold(1e-300_f64, |m, v| m.max(v.abs()));
                for mu in 0..4 {
                    assert!(
                        (got[mu] - want[mu]).abs() <= 1e-12 * scale,
                        "{set:?} x={x:?} k={k:?} mu={mu}: compiled {} vs closed form {}",
                        got[mu],
                        want[mu]
                    );
                }
            }
        }
    }

    #[test]
    fn profile_equals_alcubierres_top_hat() {
        for (radius, sigma) in [(1.0, 1.0), (10.0, 0.3), (5.0, 2.0), (0.5, 0.7)] {
            let lobe = Lobe::new(&bubble(radius, sigma));
            // Up to the support radius, where the cutoff sets f to 0.
            for i in 0..200 {
                let r = lobe.support * i as f64 / 200.0;
                let (f, _) = lobe.profile(r);
                let reference = lowered(tanh_profile(r, radius, sigma));
                assert!(
                    (f - reference).abs() <= 1e-14,
                    "R={radius} σ={sigma} r={r}: {f} vs {reference}"
                );
            }
        }
    }

    /// f′/r against a central difference of f, and the two forms of the
    /// quotient where they meet, u = 2σr = 0.5.
    #[test]
    fn profile_slope_matches_a_difference_quotient() {
        for (radius, sigma) in [(1.0, 1.0), (10.0, 0.3), (5.0, 2.0)] {
            let lobe = Lobe::new(&bubble(radius, sigma));
            for i in 1..400 {
                let r = lobe.support * i as f64 / 400.0;
                let h = 1e-6 * r.max(1.0 / sigma);
                let slope = (lobe.profile(r + h).0 - lobe.profile(r - h).0) / (2.0 * h);
                let (_, df_over_r) = lobe.profile(r);
                let scale = sigma.max(slope.abs());
                assert!(
                    (df_over_r * r - slope).abs() <= 1e-6 * scale,
                    "R={radius} σ={sigma} r={r}: {} vs {slope}",
                    df_over_r * r
                );
            }
            let r = 0.25 / sigma;
            let below = lobe.profile(r * (1.0 - 1e-12)).1;
            let above = lobe.profile(r * (1.0 + 1e-12)).1;
            assert!(
                (below - above).abs() <= 1e-9 * below.abs(),
                "{below} vs {above}"
            );
        }
    }

    /// At the centre f = 1 and ∇f = 0 exactly, and f′/r has the finite limit
    /// −(1 + q)² 8σ² q / (1 + q)⁴ = −8σ²q / (1 + q)², rescaled by the cutoff.
    #[test]
    fn profile_at_the_centre() {
        let (radius, sigma) = (2.0, 0.4);
        let lobe = Lobe::new(&bubble(radius, sigma));
        let (f, df_over_r) = lobe.profile(0.0);
        assert!((f - 1.0).abs() <= 1e-15, "{f}");
        let q = lobe.q;
        let limit = -8.0 * sigma * sigma * q / ((1.0 + q) * (1.0 + q)) / (1.0 - PROFILE_CUTOFF);
        assert!(
            (df_over_r - limit).abs() <= 1e-14 * limit.abs(),
            "{df_over_r} vs {limit}"
        );
        let (_, near) = lobe.profile(1e-9);
        assert!((near - limit).abs() <= 1e-9 * limit.abs());
    }

    /// The top hat equals the cutoff at the support radius, so the profile
    /// reaches zero there without a jump.
    #[test]
    fn profile_reaches_zero_at_the_support() {
        for (radius, sigma) in [(10.0, 2.0), (0.5, 0.7), (40.0, 5.0)] {
            let lobe = Lobe::new(&bubble(radius, sigma));
            let top_hat = tanh_profile(lobe.support, radius, sigma);
            assert!((top_hat / PROFILE_CUTOFF - 1.0).abs() < 1e-6, "{top_hat:e}");
            assert_eq!(lobe.profile(lobe.support), (0.0, 0.0));
            let (f, _) = lobe.profile(lobe.support.next_down());
            assert!(f.abs() <= 1e-20, "R={radius} σ={sigma}: {f:e}");
            let (f, _) = lobe.profile(lobe.support - 1e-3 / sigma);
            assert!(f > 0.0 && f < 1e-3 * PROFILE_CUTOFF * 2.1, "{f:e}");
        }
    }

    #[test]
    fn thin_walls_neither_overflow_nor_cancel() {
        // σR = 2e5: q underflows to 0 and e^{2σ(r − R)} stays bounded.
        let lobe = Lobe::new(&bubble(40.0, 5000.0));
        for r in [0.0, 1e-12, 20.0, 39.999, 40.0, 40.001, lobe.support * 0.999] {
            let (f, df_over_r) = lobe.profile(r);
            assert!(
                f.is_finite() && df_over_r.is_finite(),
                "r={r}: {f} {df_over_r}"
            );
        }
        assert!((lobe.profile(40.0).0 - lowered(0.5)).abs() < 1e-12);
    }

    #[test]
    fn time_to_sphere_from_outside_and_inside() {
        // Head-on from x = 10 towards a unit sphere at speed 2: t = 4.5.
        let t = time_to_sphere(&[10.0, 0.0, 0.0], &[-2.0, 0.0, 0.0], 1.0, false).unwrap();
        assert!((t - 4.5).abs() < 1e-15);
        // Moving away or passing beside it: never.
        assert_eq!(
            time_to_sphere(&[10.0, 0.0, 0.0], &[2.0, 0.0, 0.0], 1.0, false),
            None
        );
        assert_eq!(
            time_to_sphere(&[10.0, 2.0, 0.0], &[-1.0, 0.0, 0.0], 1.0, false),
            None
        );
        // From the centre at speed 0.5 to radius 3: t = 6, either way round.
        for m in [[0.5, 0.0, 0.0], [0.0, -0.5, 0.0]] {
            let t = time_to_sphere(&[0.0; 3], &m, 3.0, true).unwrap();
            assert!((t - 6.0).abs() < 1e-15);
        }
        // Inside, off centre, both signs of d·m.
        let t = time_to_sphere(&[1.0, 0.0, 0.0], &[1.0, 0.0, 0.0], 3.0, true).unwrap();
        assert!((t - 2.0).abs() < 1e-15);
        let t = time_to_sphere(&[1.0, 0.0, 0.0], &[-1.0, 0.0, 0.0], 3.0, true).unwrap();
        assert!((t - 4.0).abs() < 1e-15);
        // Not moving: never.
        assert_eq!(time_to_sphere(&[1.0, 0.0, 0.0], &[0.0; 3], 3.0, true), None);
        // One ulp outside, classed inside by the caller: at once, either
        // way. One ulp inside: at once outwards, across inwards.
        let on = [3.0f64.next_up(), 0.0, 0.0];
        let under = [3.0f64.next_down(), 0.0, 0.0];
        for m in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]] {
            assert_eq!(time_to_sphere(&on, &m, 3.0, true), Some(0.0));
        }
        assert!(time_to_sphere(&under, &[1.0, 0.0, 0.0], 3.0, true).unwrap() <= 1e-15);
        let t = time_to_sphere(&under, &[-1.0, 0.0, 0.0], 3.0, true).unwrap();
        assert!((t - 6.0).abs() < 1e-14, "{t}");
        // Classed outside but one ulp inside, heading in: at once; heading
        // out: never.
        assert_eq!(
            time_to_sphere(&under, &[-1.0, 0.0, 0.0], 3.0, false),
            Some(0.0)
        );
        assert_eq!(time_to_sphere(&under, &[1.0, 0.0, 0.0], 3.0, false), None);
        assert!(time_to_sphere(&on, &[-1.0, 0.0, 0.0], 3.0, false).unwrap() <= 1e-15);
    }

    fn slice(bubbles: &[WarpBubble]) -> FlatSlice {
        FlatSlice::new(bubbles).expect("valid bubbles")
    }

    /// v = 0 and α₀ = 1: flat spacetime, the guard of the null bubble.
    #[test]
    fn a_null_bubble_is_flat() {
        let metric = slice(&[bubble(10.0, 1.0)]);
        for x in [
            [0.0, 0.0, 0.0, 0.0],
            [3.0, 9.5, 0.0, 1.0],
            [0.0, 0.0, 0.0, 40.0],
        ] {
            assert_eq!(metric.metric(&x), crate::ETA);
            assert_eq!(metric.inverse_metric(&x), crate::ETA);
            assert_eq!(
                metric.geodesic_acceleration(&x, &[-1.0, 0.6, 0.0, 0.8]),
                [0.0; 4]
            );
            assert_eq!(metric.stationarity_frame(&x), Some([1.0, 0.0, 0.0, 0.0]));
        }
    }

    /// Shifts add and lapse deficits add where two bubbles overlap.
    #[test]
    fn overlapping_bubbles_compose() {
        let a = WarpBubble {
            speed: 0.5,
            direction: [2.0, 0.0, 0.0],
            lapse: 0.8,
            ..bubble(6.0, 1.0)
        };
        let b = WarpBubble {
            centre: [3.0, 0.0, 0.0],
            speed: 0.25,
            direction: [0.0, 0.0, -1.0],
            lapse: 0.9,
            ..bubble(6.0, 1.0)
        };
        let x = [0.0, 1.0, 0.5, 0.0];
        let (fa, fb) = (
            Lobe::new(&a).profile((1.0f64 + 0.25).sqrt()).0,
            Lobe::new(&b).profile((4.0f64 + 0.25).sqrt()).0,
        );
        let g = slice(&[a, b]).metric(&x);
        let alpha = 1.0 - 0.2 * fa - 0.1 * fb;
        let beta = [0.5 * fa, 0.0, -0.25 * fb];
        assert!((g[0][1] + beta[0]).abs() < 1e-15 && (g[0][3] + beta[2]).abs() < 1e-15);
        assert_eq!(g[0][2], 0.0);
        let g_tt = -alpha * alpha + dot(&beta, &beta);
        assert!((g[0][0] - g_tt).abs() < 1e-15, "{} vs {g_tt}", g[0][0]);
    }

    /// No static observer where space streams faster than light, |β| ≥ α.
    #[test]
    fn the_static_frame_ends_where_the_flow_outruns_light() {
        let fast = WarpBubble {
            speed: 2.0,
            ..bubble(10.0, 2.0)
        };
        let metric = slice(&[fast]);
        assert_eq!(metric.stationarity_frame(&[0.0, 0.0, 0.0, 0.0]), None);
        // Inside the wall's middle f > ½, so |β| > 1 = α.
        assert_eq!(metric.stationarity_frame(&[0.0, 9.5, 0.0, 0.0]), None);
        assert!(metric.stationarity_frame(&[0.0, 10.5, 0.0, 0.0]).is_some());
        assert!(metric.stationarity_frame(&[0.0, 0.0, 30.0, 0.0]).is_some());
        let slow = WarpBubble {
            speed: 0.9,
            ..bubble(10.0, 2.0)
        };
        assert!(slice(&[slow]).stationarity_frame(&[0.0; 4]).is_some());
    }

    #[test]
    fn invalid_bubble_sets_are_refused() {
        let ok = bubble(10.0, 1.0);
        let refused = |bubbles: &[WarpBubble]| FlatSlice::new(bubbles).unwrap_err();
        assert_eq!(refused(&[]).bubble, None);
        assert_eq!(refused(&[ok; 9]).bubble, None);
        assert!(FlatSlice::new(&[ok; 8]).is_ok());
        let cases = [
            WarpBubble { radius: 0.0, ..ok },
            WarpBubble {
                radius: f64::NAN,
                ..ok
            },
            WarpBubble { sigma: 0.0, ..ok },
            WarpBubble { sigma: 1e6, ..ok },
            WarpBubble { speed: -1.0, ..ok },
            WarpBubble {
                speed: f64::INFINITY,
                ..ok
            },
            WarpBubble {
                direction: [0.0; 3],
                ..ok
            },
            WarpBubble {
                direction: [f64::NAN, 0.0, 1.0],
                ..ok
            },
            WarpBubble {
                centre: [0.0, f64::INFINITY, 0.0],
                ..ok
            },
            WarpBubble { lapse: 0.0, ..ok },
            WarpBubble {
                lapse: f64::NAN,
                ..ok
            },
        ];
        for case in cases {
            assert_eq!(refused(&[ok, case]).bubble, Some(1), "{case:?}");
        }
    }

    /// Clock deficits of bubbles whose supports meet must leave α > 0; far
    /// apart, each bubble only needs its own core to stay positive.
    #[test]
    fn overlapping_slow_clocks_must_leave_a_positive_lapse() {
        let slow = |x: f64| WarpBubble {
            centre: [x, 0.0, 0.0],
            lapse: 0.4,
            ..bubble(5.0, 1.0)
        };
        let err = FlatSlice::new(&[slow(0.0), slow(8.0)]).unwrap_err();
        assert_eq!(err.bubble, Some(0));
        assert!(err.to_string().contains("lapse"), "{err}");
        assert!(FlatSlice::new(&[slow(0.0), slow(100.0)]).is_ok());
        // Faster clocks (α₀ > 1) never lower the lapse.
        let fast = WarpBubble {
            lapse: 3.0,
            ..slow(8.0)
        };
        assert!(FlatSlice::new(&[slow(0.0), fast]).is_ok());
    }

    // Value: protects=the lapse floor the validator holds at the slowest clock rate: the least, over the bubbles, of 1 minus the slow clocks' deficits among each one's overlaps, at the bubble whose overlaps leave it, fast clocks counting for nothing; fails_when=lapse_floor takes the first bubble, counts a fast clock's negative deficit, or adds bubbles that do not meet; why_new=review found two concentric slow bubbles leaving α ≈ 1e-8, which FlatSlice::new accepts and f32 rounds to 0; seam=none; no_claim=the validator's message (crates/scene/tests/validate.rs)
    #[test]
    fn the_lapse_floor_is_the_least_overlap() {
        // R = 5, σ = 1: support spheres of about 13.3, so bubbles 20 apart
        // meet and 40 apart do not.
        let at = |x: f64, lapse: f64| WarpBubble {
            centre: [x, 0.0, 0.0],
            lapse,
            ..bubble(5.0, 1.0)
        };
        assert_eq!(slice(&[at(0.0, 0.7)]).lapse_floor(), (0, 0.7));
        // The middle one meets both ends: 1 − 0.3 − 0.2 − 0.4.
        let (i, lapse) = slice(&[at(0.0, 0.7), at(20.0, 0.8), at(40.0, 0.6)]).lapse_floor();
        assert_eq!(i, 1);
        assert!((lapse - 0.1).abs() < 1e-12, "{lapse}");
        // A fast clock in the middle neither lowers nor raises it: 1 − 0.3
        // − 0.4 (its −2 deficit counted would give 2.3).
        let (i, lapse) = slice(&[at(0.0, 0.7), at(20.0, 3.0), at(40.0, 0.6)]).lapse_floor();
        assert_eq!(i, 1);
        assert!((lapse - 0.3).abs() < 1e-12, "{lapse}");
        // Concentric, at 0.5 and 0.5000001: positive, far below 1e-3.
        let (_, lapse) = slice(&[at(0.0, 0.5), at(0.0, 0.5000001)]).lapse_floor();
        assert!(lapse > 0.0 && lapse < 2e-7, "{lapse}");
    }

    // Value: protects=the thinnest wall the validator lets through: WALL_FLOOR_MARGIN times GPU_STEP_FLOOR of the wall's distance from the origin over the quarter-wall chord, at light's fastest coordinate speed 1 + Σ max(α₀ − 1, 0) + Σ v, per bubble; fails_when=the bound drops the flows or the fast clocks, counts slow clocks, uses the unnormalised direction or forgets WALL_CHORD, or measures a bubble far from the origin in its radius (100 km out a 1 mm wall is a fraction of an f32 ulp of its coordinates); why_new=review found walls of radius × 1e-6 accepted, whose wall-shell steps fall below the GPU's floor and end rays STEP_UNDERFLOW where the oracle goes on, and Codex the bubbles far from the origin; seam=none; no_claim=the floor itself (integrator.wgsl's STEP_FLOOR_ULPS, mirrored in crates/render/tests/shader.rs)
    #[test]
    fn the_thinnest_wall_grows_with_the_flows_the_clocks_and_the_distance() {
        let at_rest = slice(&[bubble(10.0, 1.0)]);
        assert_eq!(
            at_rest.thinnest_wall(0),
            WALL_FLOOR_MARGIN * GPU_STEP_FLOOR * 10.0 / WALL_CHORD
        );
        let busy = slice(&[
            WarpBubble {
                speed: 2.0,
                lapse: 3.0,
                ..bubble(10.0, 1.0)
            },
            WarpBubble {
                centre: [100.0, 0.0, 0.0],
                speed: 0.5,
                direction: [3.0, 4.0, 0.0],
                lapse: 0.5,
                ..bubble(4.0, 1.0)
            },
        ]);
        // 1 + (2 + 2) + 0.5: the slow clocks add nothing; the walls reach
        // 10 m and 104 m from the origin.
        for (i, reach) in [(0, 10.0), (1, 104.0)] {
            let expected = WALL_FLOOR_MARGIN * GPU_STEP_FLOOR * reach * 5.5 / WALL_CHORD;
            let got = busy.thinnest_wall(i);
            assert!(
                (got - expected).abs() < 1e-15 * expected,
                "{i}: {got} vs {expected}"
            );
        }
        // 100 km out, the Codex case: a 1 m bubble needs a wall of about
        // 24 m, a 1 mm one is refused by far.
        let far = slice(&[WarpBubble {
            centre: [1e5, 0.0, 0.0],
            ..bubble(1.0, 1.0)
        }]);
        assert!(far.thinnest_wall(0) > 20.0, "{}", far.thinnest_wall(0));
    }

    // Value: protects=a flow direction of huge or tiny components (the validator's scaled norm takes both) streams at the bubble's speed, not 0 or NaN; fails_when=Lobe::new or the zero check squares the components, so 1e300 overflows the length to ∞ (no flow at all) and 1e-200 underflows it to 0 (refused as zero); why_new=red-team review; seam=none; no_claim=the validator's own norm (crates/scene)
    #[test]
    fn huge_and_tiny_directions_keep_the_flow() {
        for scale in [1e300, 1e-200] {
            let b = WarpBubble {
                speed: 0.5,
                direction: [0.0, 3.0 * scale, 4.0 * scale],
                ..bubble(10.0, 1.0)
            };
            let flow = slice(&[b]).lobes[0].flow;
            assert!(
                (flow[1] - 0.3).abs() < 1e-15 && (flow[2] - 0.4).abs() < 1e-15,
                "{scale}: {flow:?}"
            );
        }
    }

    /// The caps of decision D20 A for a bubble at the origin, R = 10,
    /// σ = 2 (shell 8 to 12, chord 0.125).
    #[test]
    fn step_caps_follow_the_bubble() {
        let metric = slice(&[bubble(10.0, 2.0)]);
        let support = metric.support_radius(0);
        let cap = |x: [f64; 3], m: [f64; 3]| metric.step_cap(&[0.0, x[0], x[1], x[2]], &m).unwrap();
        // Outside the support, heading in at speed 2: to the support sphere.
        let t = cap([100.0, 0.0, 0.0], [-2.0, 0.0, 0.0]);
        assert!((t - (100.0 - support) / 2.0).abs() < 1e-12, "{t}");
        // Heading away, or passing by: no cap.
        assert_eq!(cap([100.0, 0.0, 0.0], [2.0, 0.0, 0.0]), f64::INFINITY);
        assert_eq!(cap([100.0, 0.0, 0.0], [0.0, 1.0, 0.0]), f64::INFINITY);
        // In the wall shell: the chord's time.
        assert!((cap([10.5, 0.0, 0.0], [0.0, 0.5, 0.0]) - 0.25).abs() < 1e-15);
        // Between the shell and the support sphere: to the shell.
        let t = cap([13.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        assert!((t - 1.0).abs() < 1e-12, "{t}");
        // In the core: to the inner face of the shell, but no farther than
        // the gap to it (6 m at speed 0.5, less than the line's 15.5 m);
        // heading inwards from 1 m inside the face, the gap's 1 m.
        let t = cap([2.0, 0.0, 0.0], [0.0, 0.0, 0.5]);
        assert!((t - 6.0 / 0.5).abs() < 1e-12, "{t}");
        let t = cap([7.0, 0.0, 0.0], [-0.5, 0.0, 0.0]);
        assert!((t - 1.0 / 0.5).abs() < 1e-12, "{t}");
        // Passing beside the shell's outer face 0.5 m off: no meeting on the
        // line, steps of the gap.
        let t = cap([12.5, -3.0, 0.0], [0.0, 1.0, 0.0]);
        let gap = (12.5f64 * 12.5 + 9.0).sqrt() - 12.0;
        assert!((t - gap).abs() < 1e-12, "{t}");
        // Never below the chord's time next to a sphere.
        let t = cap([7.999_999, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert!((t - 0.125).abs() < 1e-15, "{t}");
        // A ray at rest in the shell is not limited: the trap rule ends it.
        assert_eq!(cap([10.0, 0.0, 0.0], [0.0; 3]), f64::INFINITY);
    }

    // Value: protects=with two bubbles a step is capped by the nearer limit of either: the bubble it is in, or the next one's support sphere ahead; fails_when=step_cap takes only the first bubble's cap, or the largest, so a step from beside one bubble skips the next one's wall; why_new=coverage review: every step-cap test had one bubble, though scenes take eight; seam=none; no_claim=the WGSL loop (gpu_flat_slice's overlapping pair)
    #[test]
    fn the_nearest_bubble_caps_the_step() {
        // R = 10, σ = 2: shell 8 to 12, support about 14.16. From x = 13 at
        // speed 1 along +x, the first bubble allows the 1 m gap to its shell.
        let second = |x: f64| WarpBubble {
            centre: [x, 0.0, 0.0],
            ..bubble(10.0, 2.0)
        };
        let support = slice(&[bubble(10.0, 2.0)]).support_radius(0);
        let cap = |bubbles: &[WarpBubble]| {
            slice(bubbles)
                .step_cap(&[0.0, 13.0, 0.0, 0.0], &[1.0, 0.0, 0.0])
                .unwrap()
        };
        assert!((cap(&[bubble(10.0, 2.0)]) - 1.0).abs() < 1e-12);
        // A second bubble whose support sphere lies 0.84 m ahead caps it
        // there, in either order; one 12.84 m ahead leaves the first's cap.
        let near = 28.0 - support - 13.0;
        for pair in [
            [bubble(10.0, 2.0), second(28.0)],
            [second(28.0), bubble(10.0, 2.0)],
        ] {
            assert!((cap(&pair) - near).abs() < 1e-12, "{}", cap(&pair));
        }
        assert!((cap(&[bubble(10.0, 2.0), second(40.0)]) - 1.0).abs() < 1e-12);
    }

    /// The blueshift ratio α kᵗ/|k_t| = 1/(α + β·n̂) of a null ray: 1 in flat
    /// space, 1/α₀ in a slow core, unbounded only against a flow as fast as
    /// light.
    #[test]
    fn the_horizon_rule_needs_a_ray_held_against_the_flow() {
        // A null ray at x in direction n̂: k = (1, β + α n̂).
        let null = |metric: &FlatSlice, x: Vec4, n: [f64; 3]| {
            let Fields { alpha, beta, .. } = metric.fields(&x);
            [
                1.0,
                beta[0] + alpha * n[0],
                beta[1] + alpha * n[1],
                beta[2] + alpha * n[2],
            ]
        };
        // The rule with the ray's own energy at x (it conserves it).
        let trapped = |metric: &FlatSlice, x: Vec4, k: Vec4| {
            let g = metric.metric(&x);
            let energy: f64 = (0..4).map(|nu| g[0][nu] * k[nu]).sum();
            metric.trapped_at_horizon(&x, &k, energy)
        };
        let slow = slice(&[WarpBubble {
            lapse: 0.02,
            ..bubble(10.0, 2.0)
        }]);
        for x in [[0.0, 50.0, 0.0, 0.0], [0.0; 4], [0.0, 9.9, 0.0, 0.0]] {
            for n in [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]] {
                let k = null(&slow, x, n);
                assert!(!trapped(&slow, x, k) && !trapped(&slow, x, k.map(|c| -c)));
            }
        }
        // Flow 2 along +z: the horizon where v f = α = 1, f = ½, at r = R.
        let fast = slice(&[WarpBubble {
            speed: 2.0,
            ..bubble(10.0, 2.0)
        }]);
        let at_horizon = [0.0, 10.0, 0.0, 0.0];
        let k = null(&fast, at_horizon, [0.0, 0.0, -1.0]);
        assert!(trapped(&fast, at_horizon, k));
        assert!(trapped(&fast, at_horizon, k.map(|c| -c)), "past-directed");
        assert!(!trapped(
            &fast,
            at_horizon,
            null(&fast, at_horizon, [0.0, 0.0, 1.0])
        ));
        assert!(!trapped(&fast, [0.0, 0.0, 30.0, 0.0], [1.0, 0.0, 0.0, 1.0]));
        // The energy the ray started with, not a value rounding swamped:
        // a ray far from any horizon with a millionfold momentum is
        // trapped against an energy of 1.
        let far = [0.0, 0.0, 30.0, 0.0];
        assert!(fast.trapped_at_horizon(&far, &[-1e6, 0.0, 1e6, 0.0], 1.0));
        assert!(!fast.trapped_at_horizon(&far, &[-1e6, 0.0, 1e6, 0.0], 1e6));
    }

    // Value: protects=Lazar's heart (T22) lies inside its sphere's support and reaches it only opposite its axis, its waist on the axis is (1 − k)/(1 + k) of that, its wall shell's spheres and chord and the validator's wall bound grow by its steepness, and a heart with no flow and clocks at 1 is still flat; fails_when=the shaped radius is inverted, the axis points along the flow instead of against it, a cap keeps the sphere's chord in the heart's steeper wall, or the chord holds in all the shell's spheres hold between them instead of the wall alone (a review found steps of 0.09 m through all of the Lazar heart's 1.75 m to 19 m); why_new=the heart is new (T22); seam=none; no_claim=the profile's derivatives (the SymPy referee)
    #[test]
    fn the_heart_is_dimpled_against_the_flow_and_steeper_there() {
        let heart = WarpBubble {
            shape: BubbleShape::Heart,
            speed: 0.5,
            lapse: 0.5,
            ..bubble(10.0, 2.0)
        };
        let sphere = WarpBubble {
            shape: BubbleShape::Sphere,
            ..heart
        };
        let (h, s) = (slice(&[heart]), slice(&[sphere]));
        assert_eq!(h.support_radius(0), s.support_radius(0));
        let lobe = h.lobes()[0];
        // The flow is along +z (bubble()'s direction), so the axis is −z:
        // the heart's surface r_s = R lies at R opposite it (+z), at
        // R(1 − k)/(1 + k) on it (−z), and in between at the sides.
        let k = HEART_DIMPLE;
        for (d, want) in [
            ([0.0, 0.0, 10.0], 10.0),
            ([0.0, 0.0, -10.0 * (1.0 - k) / (1.0 + k)], 10.0),
            ([10.0 / (1.0 + k), 0.0, 0.0], 10.0),
        ] {
            assert!((lobe.shaped(&d).0 - want).abs() < 1e-12, "{d:?}");
        }
        // Never beyond the sphere's radius.
        for d in [[3.0, -4.0, 1.0], [0.1, 0.2, -7.0], [5.0, 5.0, 5.0]] {
            assert!(lobe.shaped(&d).0 >= dot(&d, &d).sqrt() - 1e-12);
        }
        // Its wall shell starts nearer the centre, its chord is shorter and
        // its thinnest wall thicker, by the steepness, 4.
        let steep = BubbleShape::Heart.steepness();
        assert!((steep - 4.0).abs() < 1e-12);
        assert_eq!(lobe.shell_spheres(), ((10.0 - 2.0) / 4.0, 12.0));
        assert!((h.thinnest_wall(0) / s.thinnest_wall(0) - steep).abs() < 1e-12);
        // On its wall at the side, r_s = R where r = R/(1 + k); the sphere's
        // wall at r = 9.
        let cap =
            |m: &FlatSlice, x: f64| m.step_cap(&[0.0, x, 0.0, 0.0], &[1.0, 0.0, 0.0]).unwrap();
        let (sphere_chord, heart_chord) = (cap(&s, 9.0), cap(&h, 10.0 / (1.0 + k)));
        assert!(
            (sphere_chord / heart_chord - steep).abs() < 1e-9,
            "{sphere_chord} {heart_chord}"
        );
        // Only its wall gets the short chord, not all the shell's spheres
        // hold between them: at r = 9 at the side r_s = 9(1 + k) = 14.4, and
        // the step is the gap to the wall over the largest |∇r_s|,
        // (14.4 − 12)/4.06; in its hollow at r = 4, r_s = 6.4, (8 − 6.4)/4.06.
        let most = BubbleShape::Heart.gradient_bound();
        assert!((cap(&h, 9.0) - (9.0 * (1.0 + k) - 12.0) / most).abs() < 1e-9);
        assert!((cap(&h, 4.0) - (8.0 - 4.0 * (1.0 + k)) / most).abs() < 1e-9);
        // That bound is |∇r_s|'s largest value: no direction exceeds it, and
        // one comes within 1e-6 of it; a sphere's is 1.
        assert_eq!(BubbleShape::Sphere.gradient_bound(), 1.0);
        let largest = (0..=100_000)
            .map(|i| {
                let psi = std::f64::consts::PI * f64::from(i) / 100_000.0;
                let d = [psi.sin(), 0.0, -psi.cos()];
                let (rs, rs_grad) = lobe.shaped(&d);
                dot(&rs_grad, &rs_grad).sqrt() / rs
            })
            .fold(0.0, f64::max);
        assert!(
            largest <= most * (1.0 + 1e-12) && largest > most - 1e-6,
            "{largest} {most}"
        );
        // A null heart is flat.
        let null = slice(&[WarpBubble {
            speed: 0.0,
            lapse: 1.0,
            ..heart
        }]);
        let x = [0.0, 1.0, 2.0, -3.0];
        assert_eq!(
            null.geodesic_acceleration(&x, &[1.0, 0.6, 0.8, 0.0]),
            [0.0; 4]
        );
    }

    #[test]
    fn the_trap_region_is_the_support_spheres() {
        let a = bubble(10.0, 2.0);
        let b = WarpBubble {
            centre: [100.0, 0.0, 0.0],
            ..bubble(4.0, 0.5)
        };
        let metric = slice(&[a, b]);
        // Crossings 2(R + 4/σ): 2(10 + 2) = 24 and 2(4 + 8) = 24; with σ = 1
        // the first would be 2(10 + 4) = 28.
        assert_eq!(metric.trap_budget(), Some(50.0 * 24.0));
        let wide = slice(&[a, WarpBubble { sigma: 1.0, ..a }]);
        assert_eq!(wide.trap_budget(), Some(50.0 * 28.0));
        assert!(metric.in_trap_region(&[0.0, 0.0, 0.0, 0.0]));
        assert!(metric.in_trap_region(&[0.0, 100.0, metric.support_radius(1) * 0.99, 0.0]));
        assert!(!metric.in_trap_region(&[0.0, 50.0, 0.0, 0.0]));
        assert!(!metric.in_trap_region(&[0.0, metric.support_radius(0), 0.0, 0.0]));
    }

    // Value: protects=FlatSlice::with_background_shift rejects non-finite shifts, upholds zero-bubble SR invariants, scales thinnest_wall by |bg|, and guards zero k; fails_when=non-finite bg_shift passes, empty boosted slice panics or traps rays, thinnest_wall omits |bg|, or sky_direction returns NaN on zero k; why_new=flat_slice unit tests only construct zero-shift slices and never test non-finite bg_shift or bg-scaled thinnest_wall; seam=none; no_claim=Christoffel/geodesic accuracy (sympy_referee.rs and tiles.rs)
    #[test]
    fn background_shift_errors_zero_bubble_invariants_and_wall_bound() {
        for bad in [
            [f64::NAN, 0.0, 0.0],
            [0.0, f64::INFINITY, 0.0],
            [0.0, 0.0, f64::NEG_INFINITY],
        ] {
            let err = FlatSlice::with_background_shift(&[], bad).unwrap_err();
            assert_eq!(err.bubble, None);
            assert!(
                err.message.contains("background shift must be finite"),
                "{err}"
            );
        }
        assert_eq!(
            FlatSlice::with_background_shift(&[], [0.0; 3])
                .unwrap_err()
                .bubble,
            None
        );

        // Zero-bubble boosted SR slice: no trap region, unit length scale & lapse, never trapped.
        let sr = FlatSlice::with_background_shift(&[], [-0.6, 0.0, 0.0]).unwrap();
        assert_eq!(sr.len(), 0);
        assert!(sr.is_empty());
        assert_eq!(sr.smallest_radius(), 1.0);
        assert_eq!(sr.lapse_floor(), (0, 1.0));
        assert_eq!(sr.trap_budget(), None);
        assert!(!sr.in_trap_region(&[0.0; 4]));
        assert!(!sr.trapped_at_horizon(&[0.0; 4], &[-1e6, 0.0, 0.0, 0.0], 1.0));
        assert_eq!(sr.sky_direction(&[0.0; 4]), [0.0; 3]);
        assert_eq!(sr.sky_frequency_ratio(&[0.0; 4], &[0.0; 4]), 0.0);

        // Near-light-speed subluminal comoving bubble (0.9995 c): no horizon anywhere,
        // so trapped_at_horizon stays false even at |k^t| = 2000 and trap_budget scales by 1/(1-v).
        let sub_b = WarpBubble {
            speed: 0.9995,
            direction: [1.0, 0.0, 0.0],
            ..bubble(10.0, 1.0)
        };
        let sub = FlatSlice::with_background_shift(&[sub_b], [-0.9995, 0.0, 0.0]).unwrap();
        assert!(!sub.trapped_at_horizon(&[0.0; 4], &[2000.0, -1.0, 0.0, 0.0], 1.0));
        assert!(sub.trap_budget().unwrap() > 1e6);

        // Comoving bubble: thinnest_wall scales by 1 + |β_∞| + v.
        let b = WarpBubble {
            speed: 20.0,
            direction: [1.0, 0.0, 0.0],
            ..bubble(10.0, 1.0)
        };
        let stationary = FlatSlice::new(&[b]).unwrap();
        let comoving = FlatSlice::with_background_shift(&[b], [-20.0, 0.0, 0.0]).unwrap();
        let expected = WALL_FLOOR_MARGIN * GPU_STEP_FLOOR * 10.0 * (1.0 + 20.0 + 20.0) / WALL_CHORD;
        assert!(
            (comoving.thinnest_wall(0) - expected).abs() < 1e-15 * expected,
            "{} vs {expected}",
            comoving.thinnest_wall(0)
        );
        assert!(comoving.thinnest_wall(0) > stationary.thinnest_wall(0));
    }
}
