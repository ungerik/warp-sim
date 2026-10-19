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
//! x^μ = (t, x, y, z) in one global chart.
//!
//! Backends: [`Analytic`] (milestone 1), `Sampled` (milestone 2 onwards).

mod minkowski;
mod schwarzschild;
pub mod wgsl;

pub use minkowski::Minkowski;
pub use schwarzschild::Schwarzschild;
pub use wgsl::{MAX_SKY_RADIUS, MIN_LENGTH};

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
}

/// The full Christoffel tensor: a test-and-diagnostics entry point, not on
/// the integrators' hot path (decision D9).
pub trait Christoffel {
    /// Γ^μ_{αβ} at `x`, as `gamma[μ][α][β]`.
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols;
}

/// An analytic metric generator. Exposes the chart each tracing direction
/// needs through [`Analytic::provider`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Analytic {
    /// Flat spacetime in inertial Cartesian coordinates.
    Minkowski,
    /// A Schwarzschild black hole of the given mass at the spatial origin.
    Schwarzschild { mass: f64 },
}

impl Analytic {
    /// The provider serving `direction`, in the chart that direction needs.
    pub fn provider(&self, direction: TracingDirection) -> AnalyticProvider {
        match *self {
            Self::Minkowski => AnalyticProvider::Minkowski(Minkowski),
            Self::Schwarzschild { mass } => AnalyticProvider::Schwarzschild(Schwarzschild::new(
                mass,
                KerrSchildOrientation::for_direction(direction),
            )),
        }
    }
}

/// Static dispatch over the analytic providers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnalyticProvider {
    Minkowski(Minkowski),
    Schwarzschild(Schwarzschild),
}

macro_rules! dispatch {
    ($self:ident, $p:ident => $e:expr) => {
        match $self {
            AnalyticProvider::Minkowski($p) => $e,
            AnalyticProvider::Schwarzschild($p) => $e,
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
}

impl Christoffel for AnalyticProvider {
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        dispatch!(self, p => p.christoffel(x))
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
