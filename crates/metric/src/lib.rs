//! Metric providers for warp-sim.
//!
//! Tier 1 (needed by both integrators): metric tensor and inverse at a
//! 4-position, the geodesic acceleration (Christoffel symbols already
//! contracted with the ray momentum), stationarity frame and validity flag.
//! The full Christoffel tensor is a separate test-and-diagnostics entry point
//! ([`Christoffel`]); a unit test asserts the acceleration equals its
//! contraction. Tier 2 (second derivatives, for `layers::curvature`) arrives
//! with the milestone-2 metric compiler; milestone 1 has no tier-2 consumer.
//!
//! Units are geometric (G = c = 1), signature (−,+,+,+), coordinates
//! x^μ = (t, x, y, z) in one global chart (a wormhole's has two sheets, one
//! per side of its throat).
//!
//! Backends: [`Analytic`] (milestone 1 and the showcase's closed-form
//! metrics), `Sampled` (milestone 2 onwards).

pub mod beacon;
pub mod binary_wave;
pub mod black_bounce;
pub mod bounds;
pub mod destination;
pub mod flat_slice;
mod kerr;
mod majumdar_papapetrou;
mod minkowski;
pub mod sampled;
mod schwarzschild;
pub mod wgsl;
mod wormhole;

pub use binary_wave::BinaryWave;
pub use black_bounce::BlackBounce;
pub use bounds::{BoundedProvider, BoundsGrid, CellBounds, DET_G_MARGIN, DomainBox};
pub use flat_slice::{BubbleError, BubbleShape, FlatSlice, HEART_DIMPLE, WarpBubble};
pub use kerr::{
    Kerr, kerr_outer_photon_orbit_radius, kerr_prograde_isco_radius,
    kerr_prograde_photon_orbit_radius, kerr_radius,
};
pub use majumdar_papapetrou::{
    CAPTURE_FRACTION, ChargedHole, ChargedHolesError, MAX_CHARGED_HOLES, MajumdarPapapetrou,
};
pub use minkowski::Minkowski;
pub use sampled::{
    AdmLayout, BRICK_CELLS, BRICK_CTRL, BRICK_EMPTY, BRICK_INVALID, ExteriorPolicy,
    GpuMemoryLayout, SampledConfig, SampledMetric, WEBGPU_STORAGE_BINDING_LIMIT_BYTES,
    morton_decode3, morton_encode3,
};
pub use schwarzschild::Schwarzschild;
pub use wgsl::{MAX_SKY_RADIUS, MIN_LENGTH};
pub use wormhole::{LENSING_WIDTH_OVER_M, Wormhole, WormholeShape, WormholeSide};

/// A null tolerance (how far `g(k, k)` may drift from 0) must be at least
/// this multiple of the step tolerance, max(rtol, atol): the scene validator
/// and the oracle's `Job::new` enforce the same rule.
pub const NULL_TOLERANCE_FACTOR: f64 = 1e3;

/// A 4-vector (contravariant components unless stated otherwise).
pub type Vec4 = [f64; 4];
/// A 4×4 matrix, `m[μ][ν]`.
pub type Mat4 = [[f64; 4]; 4];
/// Christoffel symbols of the second kind, `gamma[μ][α][β]` = Γ^μ_{αβ}.
pub type ChristoffelSymbols = [[[f64; 4]; 4]; 4];

/// The direction in which an integrator traces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TracingDirection {
    /// Null rays traced backward in time from a camera.
    BackwardNull,
    /// Timelike test particles evolved forward in time.
    ForwardTimelike,
}

/// Orientation of a Kerr-Schild chart.
///
/// Ingoing Kerr-Schild covers the future horizon; outgoing (time-reversed)
/// Kerr-Schild covers the past horizon, which is the one backward null rays
/// reach (decision D15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KerrSchildOrientation {
    Ingoing,
    Outgoing,
}

impl KerrSchildOrientation {
    /// The horizon-penetrating orientation for a tracing direction.
    pub fn for_direction(direction: TracingDirection) -> Self {
        match direction {
            TracingDirection::BackwardNull => Self::Outgoing,
            TracingDirection::ForwardTimelike => Self::Ingoing,
        }
    }

    /// The sign s in l_μ = (1, s·x/r, s·y/r, s·z/r): +1 ingoing, −1 outgoing.
    pub fn sign(self) -> f64 {
        match self {
            Self::Ingoing => 1.0,
            Self::Outgoing => -1.0,
        }
    }
}

/// The global chart a provider serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chart {
    /// Inertial Cartesian coordinates of flat spacetime.
    Cartesian,
    /// Cartesian Kerr-Schild coordinates in the given orientation.
    KerrSchild(KerrSchildOrientation),
}

/// Tier-1 metric provider contract, used on the integrators' hot path.
pub trait MetricProvider {
    /// The chart in which positions and momenta are expressed.
    fn chart(&self) -> Chart;

    /// Metric tensor g_μν at `x`.
    fn metric(&self, x: &Vec4) -> Mat4;

    /// Inverse metric g^μν at `x`.
    fn inverse_metric(&self, x: &Vec4) -> Mat4;

    /// Geodesic acceleration a^μ = −Γ^μ_{αβ} k^α k^β at `x` for momentum `k`.
    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4;

    /// Whether the metric is valid (Lorentzian, finite) at `x`. Rays at an
    /// invalid point terminate with class INVALID_METRIC.
    fn valid(&self, x: &Vec4) -> bool;

    /// Whether `x` lies inside the provider's declared spacetime domain. Rays
    /// leaving it terminate with class OUT_OF_DOMAIN.
    fn in_domain(&self, _x: &Vec4) -> bool {
        true
    }

    /// The stationarity frame at `x`: the timelike Killing vector (contravariant
    /// components) if the metric is stationary and the Killing vector is
    /// timelike there, `None` otherwise (for example inside an ergoregion or
    /// horizon).
    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4>;

    /// The capture rule: whether `x` lies inside a horizon by more than the
    /// relative margin `delta`, that is r < r_h(1 − δ) in the provider's
    /// horizon-penetrating radial coordinate. Providers without a horizon
    /// return `false`.
    fn inside_horizon(&self, _x: &Vec4, _delta: f64) -> bool {
        false
    }

    /// The largest coordinate-time step |Δt| the provider allows from `x`
    /// for a ray whose spatial position moves by `motion` = dx⃗/d|t| (per
    /// unit of coordinate time in the tracing direction). `None` keeps the
    /// integrator's own cap, a multiple of the distance from the origin
    /// where milestone 1 keeps its black hole; a provider with thin
    /// features away from the origin returns its own, which replaces it, so
    /// that no step's stages jump over them. Infinity means no cap.
    fn step_cap(&self, _x: &Vec4, _motion: &[f64; 3]) -> Option<f64> {
        None
    }

    /// The trap rule, part one: the coordinate time a ray may spend in the
    /// provider's trap region ([`MetricProvider::in_trap_region`]) before it
    /// ends TRAPPED, so rays caught in a region they leave only after a very
    /// long time (a warp bubble's slow-clock core) end in a few hundred
    /// steps. The integrators count the steps that start and end in the
    /// region: the step that enters it and the one that leaves it may be
    /// long, from a distant camera or towards the sky. `None` when the
    /// provider has no trap region.
    fn trap_budget(&self) -> Option<f64> {
        None
    }

    /// Whether `x` lies in the trap region of [`MetricProvider::trap_budget`].
    fn in_trap_region(&self, _x: &Vec4) -> bool {
        false
    }

    /// The trap rule, part two: whether a ray at `x` with momentum `k` hugs
    /// a horizon it never crosses and ends TRAPPED now. Traced towards such
    /// a horizon a ray creeps ever closer while its momentum grows without
    /// bound, so it would overflow long before part one's budget is spent.
    /// `energy` is the ray's Killing energy k_t = g_tμ k^μ at its start,
    /// which it conserves in a static metric: the integrators pass that
    /// rather than the value at `x`, which f32 rounding of a momentum grown
    /// a millionfold swamps near a horizon.
    ///
    /// A black bounce without a horizon has a cage instead, between the rings
    /// on which light circles on either side of its throat; a ray that cannot
    /// leave it ends TRAPPED here too.
    fn trapped_at_horizon(&self, _x: &Vec4, _k: &Vec4, _energy: f64) -> bool {
        false
    }

    /// Where a ray that stepped to `x` with momentum `k` goes on, for a
    /// provider whose chart has two sheets glued along a surface (a
    /// wormhole's two sides, joined at the throat): the position and
    /// momentum on the other sheet once the ray has passed the surface,
    /// `None` while it has not. The integrators ask after every accepted
    /// step and keep count of the side: a ray that leaves on the far one
    /// ends FAR_SKY.
    fn change_sheet(&self, _x: &Vec4, _k: &Vec4) -> Option<(Vec4, Vec4)> {
        None
    }

    /// Whether `x` lies behind a wormhole's throat in the chart of the
    /// scene's side: no point of that side, only of the metric's
    /// continuation, which the stages of a crossing ray's step use.
    fn behind_throat(&self, x: &Vec4) -> bool {
        self.change_sheet(x, &[-1.0, 0.0, 0.0, 0.0]).is_some()
    }

    /// The surface gravity of a horizon the provider knows in closed form, 0
    /// for one that light only just cannot leave; `None` without one, or
    /// where only samples can tell.
    fn horizon_gravity(&self) -> Option<f64> {
        None
    }

    /// Whether the coordinates rays start with (the camera's) are on the far
    /// sheet of a two-sheeted chart.
    fn starts_on_far_side(&self) -> bool {
        false
    }

    /// Unit exit direction on the external celestial sphere for a ray leaving
    /// the sky sphere with 4-momentum `k`. Default is the normalised spatial
    /// part `k⃗ / |k⃗|`; a comoving metric with asymptotic shift β_∞ subtracts
    /// `β_∞ kᵗ` to transform back into the external star rest frame.
    fn sky_direction(&self, k: &Vec4) -> [f64; 3] {
        spatial_direction(k)
    }

    /// Frequency ratio ν_camera / ν_sky at sky event `x` for a backward ray
    /// normalised with g(k, u_camera) = 1. Defaults to the static observer at
    /// `x`; a comoving metric with asymptotic shift β_∞ evaluates against the
    /// external rest frame (1, β_∞), which stays timelike at superluminal
    /// speeds.
    fn sky_frequency_ratio(&self, x: &Vec4, k: &Vec4) -> f64 {
        static_frequency_ratio(self, x, k)
    }

    /// Whether spacetime is exactly flat Minkowski (`g = η` in this chart)
    /// everywhere in the closed box `[min, max]` at coordinate time `time`.
    /// `false` means the provider cannot certify it, not that the box is
    /// curved. [`BoundsGrid::from_analytic`](crate::BoundsGrid::from_analytic)
    /// marks a cell `empty` only when this returns `true`: point samples
    /// cannot see a thin wall that fits between them.
    fn flat_in_box(&self, _min: &[f64; 3], _max: &[f64; 3], _time: f64) -> bool {
        false
    }

    /// Active brick identifier containing `x` for sampled backends (`None` for
    /// analytic backends, which have no brick faces to clip or re-project at).
    fn brick_id(&self, _x: &Vec4) -> Option<u32> {
        None
    }

    /// Coordinate-time distance `|Δt|` from `x` along `motion = dx⃗/d|t|` to
    /// the next brick face for sampled backends (`None` for analytic backends).
    fn next_face_time(&self, _x: &Vec4, _motion: &[f64; 3]) -> Option<f64> {
        None
    }
}

/// The full Christoffel tensor: a test-and-diagnostics entry point, not on
/// the integrators' hot path (decision D9).
pub trait Christoffel {
    /// Γ^μ_{αβ} at `x`, as `gamma[μ][α][β]`.
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols;
}

/// Tier-2 metric jet at a single 4-position: metric tensor, inverse, first
/// partial derivatives `dg[α][μ][ν] = ∂_α g_μν`, and second partial
/// derivatives `d2g[α][β][μ][ν] = ∂_α ∂_β g_μν`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetricJet2 {
    pub g: Mat4,
    pub g_inv: Mat4,
    /// `dg[α][μ][ν] = ∂_α g_μν`.
    pub dg: [[[f64; 4]; 4]; 4],
    /// `d2g[α][β][μ][ν] = ∂_α ∂_β g_μν` (symmetric in `(α, β)` and `(μ, ν)`).
    pub d2g: [[[[f64; 4]; 4]; 4]; 4],
}

/// Tier-2 metric provider contract, supplying exact (or AD-evaluated) first
/// and second coordinate derivatives for `layers::curvature` and the
/// quantum-plausibility diagnostics. Not on the integrators' hot path.
pub trait MetricDerivatives: MetricProvider {
    /// Metric tensor, inverse, and first/second coordinate derivatives at `x`.
    fn metric_jet2(&self, x: &Vec4) -> MetricJet2;
}

/// An analytic metric generator. Exposes the chart each tracing direction
/// needs through [`Analytic::provider`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "jobs copy the metric by value; boxing a flat slice's eight bubbles (776 bytes) would cost Analytic its Copy"
)]
pub enum Analytic {
    /// Flat spacetime in inertial Cartesian coordinates.
    Minkowski,
    /// A Schwarzschild black hole of the given mass at the spatial origin.
    Schwarzschild { mass: f64 },
    /// A spinning Kerr black hole of mass `mass` and physical spin `spin`
    /// (`|spin| < mass`) along `+z` at the spatial origin.
    Kerr { mass: f64, spin: f64 },
    /// Warp bubbles on flat space (Showcase Demo 6).
    FlatSlice(FlatSlice),
    /// Extremally charged black holes at rest at any positions (the
    /// Majumdar–Papapetrou solution).
    ChargedHoles(MajumdarPapapetrou),
    /// A wormhole between two flat universes, its throat at the spatial
    /// origin (Showcase Demo 5).
    Wormhole(Wormhole),
}

impl Analytic {
    /// For a ray that ended CAPTURED at `x`: the index of the hole that
    /// swallowed it, in a spacetime with several
    /// ([`MajumdarPapapetrou::captor`]); 0 for the one hole of the others.
    pub fn captor(&self, x: &Vec4) -> usize {
        match self {
            Self::ChargedHoles(holes) => holes.captor(x),
            _ => 0,
        }
    }

    /// The provider serving `direction`, in the chart that direction needs.
    pub fn provider(&self, direction: TracingDirection) -> AnalyticProvider {
        match *self {
            Self::Minkowski => AnalyticProvider::Minkowski(Minkowski),
            Self::Schwarzschild { mass } => AnalyticProvider::Schwarzschild(Schwarzschild::new(
                mass,
                KerrSchildOrientation::for_direction(direction),
            )),
            Self::Kerr { mass, spin } => AnalyticProvider::Kerr(Kerr::new(
                mass,
                spin,
                KerrSchildOrientation::for_direction(direction),
            )),
            // Static and in Cartesian coordinates: one chart for both
            // directions.
            Self::FlatSlice(bubbles) => AnalyticProvider::FlatSlice(bubbles),
            Self::ChargedHoles(holes) => AnalyticProvider::ChargedHoles(holes),
            Self::Wormhole(wormhole) => {
                AnalyticProvider::Wormhole(wormhole.for_direction(direction))
            }
        }
    }
}

/// Static dispatch over the analytic providers.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "a provider is built once per job and passed by reference on the hot path"
)]
pub enum AnalyticProvider {
    Minkowski(Minkowski),
    Schwarzschild(Schwarzschild),
    Kerr(Kerr),
    FlatSlice(FlatSlice),
    ChargedHoles(MajumdarPapapetrou),
    Wormhole(Wormhole),
}

macro_rules! dispatch {
    ($self:ident, $p:ident => $e:expr) => {
        match $self {
            AnalyticProvider::Minkowski($p) => $e,
            AnalyticProvider::Schwarzschild($p) => $e,
            AnalyticProvider::Kerr($p) => $e,
            AnalyticProvider::FlatSlice($p) => $e,
            AnalyticProvider::ChargedHoles($p) => $e,
            AnalyticProvider::Wormhole($p) => $e,
        }
    };
}

impl MetricProvider for AnalyticProvider {
    fn chart(&self) -> Chart {
        dispatch!(self, p => p.chart())
    }
    fn metric(&self, x: &Vec4) -> Mat4 {
        dispatch!(self, p => p.metric(x))
    }
    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        dispatch!(self, p => p.inverse_metric(x))
    }
    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        dispatch!(self, p => p.geodesic_acceleration(x, k))
    }
    fn valid(&self, x: &Vec4) -> bool {
        dispatch!(self, p => p.valid(x))
    }
    fn in_domain(&self, x: &Vec4) -> bool {
        dispatch!(self, p => p.in_domain(x))
    }
    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        dispatch!(self, p => p.stationarity_frame(x))
    }
    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        dispatch!(self, p => p.inside_horizon(x, delta))
    }
    fn step_cap(&self, x: &Vec4, motion: &[f64; 3]) -> Option<f64> {
        dispatch!(self, p => p.step_cap(x, motion))
    }
    fn trap_budget(&self) -> Option<f64> {
        dispatch!(self, p => p.trap_budget())
    }
    fn in_trap_region(&self, x: &Vec4) -> bool {
        dispatch!(self, p => p.in_trap_region(x))
    }
    fn trapped_at_horizon(&self, x: &Vec4, k: &Vec4, energy: f64) -> bool {
        dispatch!(self, p => p.trapped_at_horizon(x, k, energy))
    }
    fn change_sheet(&self, x: &Vec4, k: &Vec4) -> Option<(Vec4, Vec4)> {
        dispatch!(self, p => p.change_sheet(x, k))
    }
    fn behind_throat(&self, x: &Vec4) -> bool {
        dispatch!(self, p => p.behind_throat(x))
    }
    fn horizon_gravity(&self) -> Option<f64> {
        dispatch!(self, p => p.horizon_gravity())
    }
    fn starts_on_far_side(&self) -> bool {
        dispatch!(self, p => p.starts_on_far_side())
    }
    fn sky_direction(&self, k: &Vec4) -> [f64; 3] {
        dispatch!(self, p => p.sky_direction(k))
    }
    fn sky_frequency_ratio(&self, x: &Vec4, k: &Vec4) -> f64 {
        dispatch!(self, p => p.sky_frequency_ratio(x, k))
    }
    fn flat_in_box(&self, min: &[f64; 3], max: &[f64; 3], time: f64) -> bool {
        dispatch!(self, p => p.flat_in_box(min, max, time))
    }
}

impl Christoffel for AnalyticProvider {
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        dispatch!(self, p => p.christoffel(x))
    }
}

impl MetricDerivatives for AnalyticProvider {
    fn metric_jet2(&self, x: &Vec4) -> MetricJet2 {
        dispatch!(self, p => p.metric_jet2(x))
    }
}

/// The Minkowski metric η = diag(−1, 1, 1, 1).
pub const ETA: Mat4 = [
    [-1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// Euclidean norm √(x² + y² + z²) of the spatial part of a 4-vector. For a
/// position it is the coordinate radius r that every horizon, sky and step
/// check compares, computed by this one expression so that all of them see
/// the same value to the bit.
pub fn spatial_norm(v: &Vec4) -> f64 {
    (v[1] * v[1] + v[2] * v[2] + v[3] * v[3]).sqrt()
}

/// `k⃗ / |k⃗|`, or zero where that is not finite: the default
/// [`MetricProvider::sky_direction`].
pub(crate) fn spatial_direction(k: &Vec4) -> [f64; 3] {
    let n = spatial_norm(k);
    if n > 0.0 && n.is_finite() {
        [k[1] / n, k[2] / n, k[3] / n]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// ν_camera / ν_sky against the static observer at `x`, or zero where there
/// is none: the default [`MetricProvider::sky_frequency_ratio`].
pub(crate) fn static_frequency_ratio<P: MetricProvider + ?Sized>(p: &P, x: &Vec4, k: &Vec4) -> f64 {
    match p.stationarity_frame(x) {
        Some(xi) => {
            let g = p.metric(x);
            let u_norm = (-inner(&g, &xi, &xi)).sqrt();
            u_norm / inner(&g, k, &xi)
        }
        None => 0.0,
    }
}

/// g(a, b) = g_μν a^μ b^ν.
pub fn inner(g: &Mat4, a: &Vec4, b: &Vec4) -> f64 {
    let mut sum = 0.0;
    for mu in 0..4 {
        for nu in 0..4 {
            sum += g[mu][nu] * a[mu] * b[nu];
        }
    }
    sum
}
