//! Kerr in Cartesian Kerr-Schild coordinates, both orientations.
//!
//! `g_μν = η_μν + f l_μ l_ν` with spin `a` along `+z`, `|a| < M`,
//! `r` defined implicitly by `r^4 - (x^2 + y^2 + z^2 - a^2) r^2 - a^2 z^2 = 0`,
//! `f = 2 M r / (r^2 + a^2 (z/r)^2)`, and
//! `l_μ = (1, (s r x + a y)/(r^2 + a^2), (s r y - a x)/(r^2 + a^2), s z/r)`,
//! where `s = +1` is ingoing Kerr-Schild (regular on the future horizon) and
//! `s = -1` is outgoing Kerr-Schild (regular on the past horizon, used for
//! backward null rays, decision D15). Both orientations share the same
//! frame-dragging direction (`g_tφ = -f a sin²θ`) for spin `+a ẑ`.
//!
//! The metric tensor, inverse, contracted geodesic acceleration, and
//! Christoffel symbols are generated at build time by `metric-compiler` using
//! task T13's implicit let-bound subexpression node.

use crate::{
    Chart, Christoffel, ChristoffelSymbols, KerrSchildOrientation, Mat4, MetricDerivatives,
    MetricJet2, MetricProvider, Vec4,
};

// diff-guard-ok: build.rs generated metric module exposes optional helper fns
#[allow(clippy::all, dead_code, unused_variables)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/compiled_kerr.rs"));
}

/// A Kerr black hole of mass `mass` and physical spin `spin` (`|spin| < mass`)
/// at the spatial origin, spinning about `+z`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kerr {
    mass: f64,
    spin: f64,
    orientation: KerrSchildOrientation,
}

impl Kerr {
    /// Panics if `mass` is not finite and positive, or if `|spin| >= mass`.
    /// Scene validation rejects such values before they reach a provider.
    pub fn new(mass: f64, spin: f64, orientation: KerrSchildOrientation) -> Self {
        assert!(
            mass.is_finite() && mass > 0.0,
            "Kerr mass must be finite and positive, got {mass}"
        );
        assert!(
            spin.is_finite() && spin.abs() < mass,
            "Kerr spin |a| must be strictly less than mass M ({mass}), got {spin}"
        );
        Self {
            mass,
            spin,
            orientation,
        }
    }

    pub fn mass(&self) -> f64 {
        self.mass
    }

    /// Physical spin parameter `a` in geometric units (`|a| < M`).
    pub fn spin(&self) -> f64 {
        self.spin
    }

    /// Dimensionless spin `χ = a / M ∈ (-1, 1)`.
    pub fn dimensionless_spin(&self) -> f64 {
        self.spin / self.mass
    }

    pub fn orientation(&self) -> KerrSchildOrientation {
        self.orientation
    }

    /// Outer event horizon radius `r_+ = M + √(M² − a²)`.
    pub fn horizon_radius(&self) -> f64 {
        self.mass + (self.mass * self.mass - self.spin * self.spin).sqrt()
    }

    /// Outer equatorial (retrograde) photon-orbit radius
    /// `r_ph+ = 2M [1 + cos(⅔ arccos(|a|/M))]` (Bardeen, Press & Teukolsky
    /// 1972, doi:10.1086/151796). Reduces to `3M` at `a = 0` and approaches
    /// `4M` as `|a| -> M`.
    pub fn outer_photon_orbit_radius(&self) -> f64 {
        kerr_outer_photon_orbit_radius(self.mass, self.spin)
    }

    /// Kerr-Schild radial coordinate `r` solving
    /// `r^4 - (x^2 + y^2 + z^2 - a^2) r^2 - a^2 z^2 = 0`, evaluated in the
    /// cancellation-free form.
    pub fn radius(&self, x: &Vec4) -> f64 {
        kerr_radius(x, self.spin)
    }
}

/// Outer equatorial (retrograde) photon-orbit radius
/// `2M [1 + cos(⅔ arccos(|a|/M))]`.
pub fn kerr_outer_photon_orbit_radius(mass: f64, spin: f64) -> f64 {
    let chi = (spin.abs() / mass).clamp(0.0, 1.0);
    2.0 * mass * (1.0 + (2.0 / 3.0 * chi.acos()).cos())
}

/// Cancellation-free Kerr-Schild radius `r` at 4-position `x` for spin `a`.
pub fn kerr_radius(x: &Vec4, spin: f64) -> f64 {
    let rho2 = x[1] * x[1] + x[2] * x[2] + x[3] * x[3];
    let a2 = spin * spin;
    let u = rho2 - a2;
    let z = x[3];
    let disc = (u * u + 4.0 * a2 * z * z).sqrt();
    let r2 = if u >= 0.0 {
        0.5 * (u + disc)
    } else {
        (2.0 * a2 * z * z) / (disc - u)
    };
    r2.max(0.0).sqrt()
}

impl MetricProvider for Kerr {
    fn chart(&self) -> Chart {
        Chart::KerrSchild(self.orientation)
    }

    fn metric(&self, x: &Vec4) -> Mat4 {
        generated::metric(x, self.mass, self.spin, self.orientation.sign())
    }

    fn inverse_metric(&self, x: &Vec4) -> Mat4 {
        generated::inverse_metric(x, self.mass, self.spin, self.orientation.sign())
    }

    fn geodesic_acceleration(&self, x: &Vec4, k: &Vec4) -> Vec4 {
        generated::geodesic_acceleration(x, k, self.mass, self.spin, self.orientation.sign())
    }

    fn valid(&self, x: &Vec4) -> bool {
        if !x.iter().all(|c| c.is_finite()) {
            return false;
        }
        let r = self.radius(x);
        r.is_finite() && r > 0.0
    }

    /// `∂_t` is a Killing vector in both orientations; it is timelike strictly
    /// outside the ergosphere, where `g_tt < 0` (`r^2 + a^2 cos²θ > 2 M r`).
    fn stationarity_frame(&self, x: &Vec4) -> Option<Vec4> {
        if !self.valid(x) {
            return None;
        }
        let g = self.metric(x);
        (g[0][0] < 0.0).then_some([1.0, 0.0, 0.0, 0.0])
    }

    fn inside_horizon(&self, x: &Vec4, delta: f64) -> bool {
        self.radius(x) < self.horizon_radius() * (1.0 - delta)
    }
}

impl Christoffel for Kerr {
    fn christoffel(&self, x: &Vec4) -> ChristoffelSymbols {
        generated::christoffel(x, self.mass, self.spin, self.orientation.sign())
    }
}

impl MetricDerivatives for Kerr {
    fn metric_jet2(&self, x: &Vec4) -> MetricJet2 {
        let (g, g_inv, dg, d2g) =
            generated::metric_jet2(x, self.mass, self.spin, self.orientation.sign());
        MetricJet2 { g, g_inv, dg, d2g }
    }
}
