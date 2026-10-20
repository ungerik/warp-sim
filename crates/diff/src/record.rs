//! Column three's rays in column one's record format.

use geodesic::TerminationClass;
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
    let (exit_direction, frequency_ratio) = if class == TerminationClass::Sky {
        let provider = metric.provider(TracingDirection::BackwardNull);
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
