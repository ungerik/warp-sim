//! Geodesic integration for warp-sim.
//!
//! Ray state is the 4-position x^μ and the affine 4-momentum k^μ = dx^μ/dλ,
//! with λ increasing in the tracing direction (so k is past-directed for
//! backward camera rays). The integrator advances in coordinate time t with
//! dλ/dt = 1/k^t (Müller and Weiskopf, arXiv:1107.5650, appendix B), which
//! keeps steps finite where k^t blows up; the step h = Δt carries the sign of
//! k^t. Termination classes are shared with the WGSL integrator and the
//! diagnostics texture.

pub mod dopri5;
mod integrate;

pub use dopri5::Tolerances;
pub use integrate::{
    Kind, Limits, MAX_STEP_OVER_R, RayState, Trace, complete_time_component, constraint_drift,
    integrate, rhs,
};

use serde::{Deserialize, Serialize};

/// How a ray ended, or that it is still in flight.
///
/// The numeric codes are part of the diagnostics-texture contract shared with
/// the WGSL integrator; never renumber them.
///
/// ```text
///            ┌──────── step accepted ────────┐
///            ▼                               │
///  ACTIVE ──checks──► still ACTIVE ──────────┘
///    │  │
///    │  ├─ !valid(x) ............................ INVALID_METRIC
///    │  ├─ !in_domain(x) ........................ OUT_OF_DOMAIN
///    │  ├─ constraint drift > tolerance ......... NULL_DRIFT_EXCEEDED
///    │  ├─ r < r_h(1 − δ) ....................... CAPTURED
///    │  ├─ |x| ≥ r_sky, moving outward .......... SKY (exit direction recorded)
///    │  ├─ |h| below the underflow floor ........ STEP_UNDERFLOW
///    │  ├─ step count ≥ max_steps .............. MAX_STEPS
///    │  ├─ the step's chord meets a hull ........ HULL (render only, an
///    │  │                                         environment's surface)
///    │  └─ the step's chord meets the ground .... GROUND (render only)
///    └─ revision cancelled (render only) ........ CANCELLED
/// ```
///
/// Code 10 is reserved for TRAPPED, a ray caught at a warp bubble's horizon
/// (`docs/designs/s4-demo.md`, decision R1, T21).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[repr(u32)]
pub enum TerminationClass {
    /// In flight (render ray-state buffer only).
    Active = 0,
    /// Crossed the sky sphere r = r_sky outward.
    Sky = 1,
    /// Crossed the horizon: r < r_h(1 − δ).
    Captured = 2,
    /// Hit a hull surface (Showcase Demo 6; the oracle in milestone 3).
    Hull = 3,
    /// Exhausted the step budget without terminating.
    MaxSteps = 4,
    /// The adaptive step size fell below the representable floor.
    StepUnderflow = 5,
    /// The null constraint drifted beyond its tolerance.
    NullDriftExceeded = 6,
    /// Left the provider's declared spacetime domain.
    OutOfDomain = 7,
    /// Reached a point where the metric is not valid.
    InvalidMetric = 8,
    /// Cancelled because its scene revision was superseded (render only).
    Cancelled = 9,
    /// Hit the ground of the scene's environment (render only, Showcase
    /// Demo 6).
    Ground = 11,
}

impl TerminationClass {
    /// All classes, in code order.
    pub const ALL: [Self; 11] = [
        Self::Active,
        Self::Sky,
        Self::Captured,
        Self::Hull,
        Self::MaxSteps,
        Self::StepUnderflow,
        Self::NullDriftExceeded,
        Self::OutOfDomain,
        Self::InvalidMetric,
        Self::Cancelled,
        Self::Ground,
    ];

    /// The diagnostics-texture code.
    pub fn code(self) -> u32 {
        self as u32
    }

    /// The class for a diagnostics-texture code.
    pub fn from_code(code: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.code() == code)
    }

    /// Whether the ray has finished (anything but ACTIVE).
    pub fn is_terminal(self) -> bool {
        self != Self::Active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        for class in TerminationClass::ALL {
            assert_eq!(TerminationClass::from_code(class.code()), Some(class));
        }
        let codes: Vec<u32> = TerminationClass::ALL.iter().map(|c| c.code()).collect();
        assert_eq!(codes, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11]);
        // 10 is reserved for TRAPPED (T21).
        assert_eq!(TerminationClass::from_code(10), None);
        assert_eq!(TerminationClass::from_code(12), None);
    }
}
