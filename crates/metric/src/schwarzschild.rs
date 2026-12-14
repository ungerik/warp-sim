//! Schwarzschild in Cartesian Kerr-Schild coordinates, both orientations.
//!
//! `g_μν = η_μν + f l_μ l_ν` with `f = 2M/r` and `l_μ = (1, s·x/r, s·y/r, s·z/r)`,
//! where `s = +1` is ingoing Kerr-Schild (regular on the future horizon) and
//! `s = −1` is outgoing, time-reversed Kerr-Schild (regular on the past
//! horizon, used for backward null rays, decision D15).
//!
//! Since milestone 2, `metric`, `inverse_metric`, `geodesic_acceleration`, and
//! `christoffel` are generated at build time by `metric-compiler` from the
//! single symbolic definition shared with the WGSL module.

use crate::{
    Chart, Christoffel, ChristoffelSymbols, KerrSchildOrientation, Mat4, MetricDerivatives,
    MetricJet2, MetricProvider, Vec4, spatial_norm,
};

// diff-guard-ok: build.rs generated metric module exposes optional helper fns
#[allow(clippy::all, dead_code, unused_variables)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/compiled_schwarzschild.rs"));
}

/// A Schwarzschild black hole of mass `mass` at the spatial origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schwarzschild {
    mass: f64,
    orientation: KerrSchildOrientation,
}

impl Schwarzschild {
    /// Panics if `mass` is not finite and positive; scene validation rejects
    /// such values before they reach a provider.
    pub fn new(mass: f64, orientation: KerrSchildOrientation) -> Self {
        assert!(
            mass.is_finite() && mass > 0.0,
            "Schwarzschild mass must be finite and positive, got {mass}"
        );
        Self { mass, orientation }
    }

    pub fn mass(&self) -> f64 {
        self.mass
    }

    pub fn orientation(&self) -> KerrSchildOrientation {
        self.orientation
    }

    /// Horizon radius r_h = 2M.
    pub fn horizon_radius(&self) -> f64 {
        2.0 * self.mass
    }
}

impl MetricProvider for Schwarzschild {
    fn chart(&self) -> Chart {
        Chart::KerrSchild(self.orientation)
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        generated::metric(x, self.mass, self.orientation.sign())
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        generated::inverse_metric(x, self.mass, self.orientation.sign())
    }

    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        generated::geodesic_acceleration(x, k, self.mass, self.orientation.sign())
    }

    fn valid(&self, x: &Vec4) -> bool {
        let r = spatial_norm(x);
        x[0].is_finite() && r.is_finite() && r > 0.0
    }

    /// ∂_t is a Killing vector in both orientations; it is timelike for r > 2M.
    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        (spatial_norm(x) > self.horizon_radius()).then_some([1.0, 0.0, 0.0, 0.0])
    }

    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        spatial_norm(x) < self.horizon_radius() * (1.0 - delta)
    }
}

impl Christoffel for Schwarzschild {
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        generated::christoffel(x, self.mass, self.orientation.sign())
    }
}

impl MetricDerivatives for Schwarzschild {
    fn metric_jet2(&self, x: &Vec4) -> MetricJet2 {
        let (g, g_inv, dg, d2g) = generated::metric_jet2(x, self.mass, self.orientation.sign());
        MetricJet2 { g, g_inv, dg, d2g }
    }
}
