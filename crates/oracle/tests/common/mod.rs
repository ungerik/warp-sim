//! Helpers for the oracle's referee tests.

use geodesic::Limits;
use metric::{Analytic, AnalyticProvider, TracingDirection};
use oracle::Settings;

pub const MASS: f64 = 1.0;

pub fn provider() -> AnalyticProvider {
    Analytic::Schwarzschild { mass: MASS }.provider(TracingDirection::BackwardNull)
}

/// Limits at the oracle's design tolerances (premise 9) for a given sky.
pub fn limits(r_sky: f64) -> Limits {
    Limits {
        r_sky,
        ..Settings::default().limits()
    }
}
