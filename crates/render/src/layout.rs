//! Byte-for-byte mirrors of the WGSL structs in `shaders/integrator.wgsl` and
//! `shaders/probe.wgsl`; `tests/shader.rs` checks every offset against naga's
//! layout of the assembled modules.

use bytemuck::{Pod, Zeroable};
use geodesic::TerminationClass;

/// `Ray.status`: the termination class in the low byte.
pub const STATUS_CLASS_MASK: u32 = 0xff;
/// `Ray.status`: the controller's "last trial was rejected" flag.
pub const STATUS_REJECTED: u32 = 0x100;

/// One ray of the persistent ray-state buffer, mirroring WGSL `Ray` (96
/// bytes). The state survives dispatch boundaries whole: position, momentum,
/// the FSAL derivative, the next step size and the step controller, so how
/// many right-hand-side evaluations a dispatch may spend does not change the
/// result.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuRay {
    /// (τ, x, y, z) with τ = t − t_camera: the time origin is the camera
    /// event.
    pub x: [f32; 4],
    /// Affine momentum k^μ, past-directed for camera rays.
    pub k: [f32; 4],
    /// dx/dt at (x, k): (1, k⃗/k^t).
    pub fx: [f32; 4],
    /// dk/dt at (x, k): a/k^t.
    pub fk: [f32; 4],
    /// Next trial step Δt, signed like k^t.
    pub h: f32,
    /// ln of the previous accepted error, floored at 1e-4.
    pub ln_facold: f32,
    /// Smallest Euclidean coordinate radius along the ray.
    pub min_radius: f32,
    /// Largest relative null-constraint drift a single step introduced,
    /// measured before that step's null re-projection (the oracle, which
    /// does not re-project, records the drift accumulated along the ray).
    pub max_drift: f32,
    /// Accepted steps.
    pub steps: u32,
    /// Right-hand-side evaluations, including rejected trials (saturating).
    pub rhs: u32,
    /// Class in the low byte ([`STATUS_CLASS_MASK`]), [`STATUS_REJECTED`].
    pub status: u32,
    /// First word of the revision id the ray was started on.
    pub revision: u32,
}

impl GpuRay {
    /// The ray's termination class (ACTIVE while in flight); `None` for a
    /// code the shader never writes.
    pub fn class(&self) -> Option<TerminationClass> {
        TerminationClass::from_code(self.status & STATUS_CLASS_MASK)
    }

    /// Unit Euclidean direction of the spatial momentum: the exit direction
    /// of a SKY ray, as the oracle records it.
    pub fn direction(&self) -> [f64; 3] {
        let [_, kx, ky, kz] = self.k.map(f64::from);
        let n = (kx * kx + ky * ky + kz * kz).sqrt();
        [kx / n, ky / n, kz / n]
    }
}

/// The per-revision render parameters at `@group(1) @binding(1)`, mirroring
/// WGSL `RenderParams` (128 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct RenderParams {
    /// Camera event with τ = 0: (0, x, y, z).
    pub origin: [f32; 4],
    pub u: [f32; 4],
    pub forward: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub width: u32,
    pub height: u32,
    pub max_steps: u32,
    /// What SKY rays show: [`crate::Sky::code`].
    pub sky: u32,
    pub tan_half_fov: f32,
    pub aspect: f32,
    pub rtol: f32,
    pub atol: f32,
    pub null_tolerance: f32,
    pub length_unit: f32,
    pub _pad1: f32,
    pub _pad2: f32,
}

/// The per-batch parameters at `@group(0) @binding(3)`, mirroring WGSL
/// `BatchParams` (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct BatchParams {
    /// First pixel of the batch, row-major.
    pub offset: u32,
    /// Rays in the batch.
    pub count: u32,
    /// Right-hand-side evaluations one advance dispatch may spend per ray.
    pub rhs_budget: u32,
    /// Entries of the probe-pixel list.
    pub probe_count: u32,
}

/// A query point of the metric probe harness, mirroring WGSL `ProbeIn`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ProbeIn {
    pub x: [f32; 4],
    pub k: [f32; 4],
}

/// The WGSL provider's answers at a query point, mirroring WGSL `ProbeOut`
/// (160 bytes): column-major matrices, as WGSL stores them (the metric is
/// symmetric, so column μ is row μ).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ProbeOut {
    pub g: [[f32; 4]; 4],
    pub g_inv: [[f32; 4]; 4],
    pub accel: [f32; 4],
    /// metric_valid, metric_in_domain, metric_inside_horizon as 0 or 1.
    pub flags: [u32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_multiples_of_sixteen() {
        assert_eq!(size_of::<GpuRay>(), 96);
        assert_eq!(size_of::<RenderParams>(), 128);
        assert_eq!(size_of::<BatchParams>(), 16);
        assert_eq!(size_of::<ProbeIn>(), 32);
        assert_eq!(size_of::<ProbeOut>(), 160);
    }

    #[test]
    fn class_reads_the_low_byte() {
        let ray = GpuRay {
            status: TerminationClass::Sky.code() | STATUS_REJECTED,
            ..Default::default()
        };
        assert_eq!(ray.class(), Some(TerminationClass::Sky));
        let unknown = GpuRay {
            status: 0x42,
            ..Default::default()
        };
        assert_eq!(unknown.class(), None);
    }
}
