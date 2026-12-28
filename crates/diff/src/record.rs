//! Column three's rays in column one's record format.

use metric::{Analytic, TracingDirection};
use oracle::PixelRecord;
use render::GpuRay;

/// A GPU ray as an oracle record, so the two columns compare field by field:
/// the f32 final state widened to f64 with the camera time `t_camera` added
/// back to τ, and the SKY observables evaluated on that state by
/// `oracle::sky_observables`, the oracle's own definition. One field differs
/// in meaning: the GPU re-projects the momentum onto the light cone after
/// every step, so its `max_null_drift` is the largest drift one step
/// introduced, where the oracle's is the drift accumulated along the ray.
/// A ray that ends in the space of the black hole a wormhole leads to, which
/// the oracle does not trace, is recorded in that space: its position counted
/// from the hole's centre, its observables those of the hole's metric.
pub fn gpu_record(ray: &GpuRay, metric: &Analytic, t_camera: f64) -> Result<PixelRecord, String> {
    let class = ray
        .class()
        .ok_or_else(|| format!("unknown termination class code {}", ray.status & 0xff))?;
    let tau = f64::from(ray.x[0]);
    let x = [
        t_camera + tau,
        f64::from(ray.x[1]),
        f64::from(ray.x[2]),
        f64::from(ray.x[3]),
    ];
    let k = ray.k.map(f64::from);
    let (exit_direction, frequency_ratio) = if class.is_sky() {
        let hole = match metric {
            Analytic::Wormhole(w) if ray.at_far_hole() => Some(w.far_hole()),
            _ => None,
        };
        let provider = hole
            .as_ref()
            .unwrap_or(metric)
            .provider(TracingDirection::BackwardNull);
        oracle::sky_observables(&provider, &x, &k)
    } else {
        ([0.0; 3], 0.0)
    };
    Ok(PixelRecord {
        class,
        steps: ray.steps,
        rhs_evaluations: ray.rhs,
        exit_direction,
        travel_time: -tau,
        frequency_ratio,
        max_null_drift: f64::from(ray.max_drift),
        min_radius: f64::from(ray.min_radius),
        final_position: x,
        final_momentum: k,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use geodesic::TerminationClass;
    use metric::{Wormhole, WormholeShape, WormholeSide};
    use render::STATUS_AT_HOLE;

    /// A ray that ends in the space of the black hole beyond a wormhole is
    /// measured there: light climbs out of the hole's well, and none out of
    /// the wormhole's.
    #[test]
    fn a_ray_at_the_far_hole_is_measured_by_the_holes_metric() {
        let w = Analytic::Wormhole(Wormhole {
            throat_radius: 2.0,
            shape: WormholeShape::Ellis,
            side: WormholeSide::Near,
        });
        let mut ray = GpuRay {
            x: [0.0, 0.0, 40.0, 0.0],
            k: [-1.0, 0.0, 1.0, 0.0],
            status: TerminationClass::FarSky.code(),
            ..GpuRay::default()
        };
        let by_mouth = gpu_record(&ray, &w, 0.0).unwrap().frequency_ratio;
        ray.status |= STATUS_AT_HOLE;
        let by_hole = gpu_record(&ray, &w, 0.0).unwrap().frequency_ratio;
        assert!((by_mouth - 1.0).abs() < 1e-6, "{by_mouth}");
        assert!((by_hole - 1.0).abs() > 0.02, "{by_hole}");
    }
}
