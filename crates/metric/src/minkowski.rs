//! Flat spacetime in inertial Cartesian coordinates.

use crate::{
    Chart, Christoffel, ChristoffelSymbols, ETA, Mat4, MetricDerivatives, MetricJet2,
    MetricProvider, Vec4,
};

/// Minkowski spacetime, η = diag(−1, 1, 1, 1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Minkowski;

impl MetricProvider for Minkowski {
    fn chart(&self) -> Chart {
        Chart::Cartesian
    }

    fn metric(&self, _x: &Vec4) -> Mat4 {
        ETA
    }

    fn inverse_metric(&self, _x: &Vec4) -> Mat4 {
        ETA
    }

    fn geodesic_acceleration(&self, _x: &Vec4, _k: &Vec4) -> Vec4 {
        [0.0; 4]
    }

    fn valid(&self, x: &Vec4) -> bool {
        x.iter().all(|c| c.is_finite())
    }

    fn stationarity_frame(&self, _x: &Vec4) -> Option<Vec4> {
        Some([1.0, 0.0, 0.0, 0.0])
    }

    fn flat_in_box(&self, _min: &[f64; 3], _max: &[f64; 3], _time: f64) -> bool {
        true
    }
}

impl Christoffel for Minkowski {
    fn christoffel(&self, _x: &Vec4) -> ChristoffelSymbols {
        [[[0.0; 4]; 4]; 4]
    }
}

impl MetricDerivatives for Minkowski {
    fn metric_jet2(&self, _x: &Vec4) -> MetricJet2 {
        MetricJet2 {
            g: ETA,
            g_inv: ETA,
            dg: [[[0.0; 4]; 4]; 4],
            d2g: [[[[0.0; 4]; 4]; 4]; 4],
        }
    }
}
