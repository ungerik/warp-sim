//! Byte-for-byte mirrors of the WGSL structs in `shaders/integrator.wgsl`,
//! `shaders/env_desert.wgsl` and `shaders/probe.wgsl`; `tests/shader.rs`
//! checks every offset against naga's layout of the assembled modules.

use bytemuck::{Pod, Zeroable};
use geodesic::TerminationClass;

/// `Ray.status`: the termination class in the low byte.
pub const STATUS_CLASS_MASK: u32 = 0xff;
/// `Ray.status`: the controller's "last trial was rejected" flag.
pub const STATUS_REJECTED: u32 = 0x100;
/// `GpuRay::status` flag: the ray met its surface and waits, still active,
/// for the environment's resumable shading (WGSL `STATUS_SHADING`).
pub const STATUS_SHADING: u32 = 0x200;
/// Status bit of a ray on the far side of a wormhole's throat
/// (WGSL `STATUS_FAR_SIDE`).
pub const STATUS_FAR_SIDE: u32 = 0x8000;
/// Status bit of a ray in the space of the black hole a wormhole leads to,
/// whose position is counted from the hole's centre (WGSL `STATUS_AT_HOLE`).
pub const STATUS_AT_HOLE: u32 = 0x10000;
/// Status bit of a ray that crossed the black hole's thin equatorial
/// accretion disk (`z = 0`, `r_in <= r <= r_out`; WGSL `STATUS_HIT_DISK`).
pub const STATUS_HIT_DISK: u32 = 0x20000;
/// Status bit of a `CLASS_DISK` ray that continued through the disk and
/// reached the sky sphere (`r_sky`; WGSL `STATUS_DISK_SKY`).
pub const STATUS_DISK_SKY: u32 = 0x40000;

/// One ray of the persistent ray-state buffer, mirroring WGSL `Ray` (112
/// bytes). The state survives dispatch boundaries whole: position, momentum,
/// the FSAL derivative, the next step size, the step controller and the
/// trap rule's clock, so how many right-hand-side evaluations a dispatch may
/// spend does not change the result.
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
    /// Coordinate time of the accepted steps that start and end in the
    /// metric's trap region (`metric::MetricProvider::in_trap_region`):
    /// the ray ends TRAPPED once it exceeds the trap budget. On a black-hole
    /// accretion-disk scene (`STATUS_HIT_DISK` set, no trap region), holds the
    /// Boyer-Lindquist equatorial radius of the first disk crossing.
    pub trapped: f32,
    /// The Killing energy k_t at the camera, which the ray conserves in a
    /// static metric (`metric::MetricProvider::trapped_at_horizon`).
    pub energy: f32,
    /// Light from the environment's glow on the ray's way (WGSL `env_glow`):
    /// Lazar's corona, ∫ g⁴ ε ds, or the accretion disk's shifted light.
    pub glow: f32,
    /// The corona's light weighted by its shift g, ∫ g⁵ ε ds, or, for the
    /// disk, two bfloat16 halves in the f32's bits (WGSL `disk_sums_pack`):
    /// the emission the camera sees through the crossings in front, and in
    /// the upper half the emission without its shift, the optical depth.
    pub glow_shift: f32,
}

impl GpuRay {
    /// The ray's termination class (ACTIVE while in flight); `None` for a
    /// code the shader never writes.
    pub fn class(&self) -> Option<TerminationClass> {
        TerminationClass::from_code(self.status & STATUS_CLASS_MASK)
    }

    /// Whether the ray is on the far side of a wormhole's throat.
    pub fn on_far_side(&self) -> bool {
        self.status & STATUS_FAR_SIDE != 0
    }

    /// Whether the ray is in the space of the black hole a wormhole leads to:
    /// its position is counted from that hole's centre, and its metric is
    /// the hole's.
    pub fn at_far_hole(&self) -> bool {
        self.status & STATUS_AT_HOLE != 0
    }

    /// Whether the ray reached the sky sphere (`SKY`, `FAR_SKY`, or a `DISK`
    /// ray that continued through the disk to `r_sky`).
    pub fn reached_sky(&self) -> bool {
        self.class().is_some_and(TerminationClass::is_sky) || (self.status & STATUS_DISK_SKY) != 0
    }

    /// Boyer-Lindquist equatorial radius of the first accretion-disk crossing
    /// for a ray classed `DISK` (`None` otherwise).
    pub fn disk_crossing_radius(&self) -> Option<f64> {
        (self.class() == Some(TerminationClass::Disk) && (self.status & STATUS_HIT_DISK) != 0)
            .then(|| f64::from(self.trapped))
    }

    /// The accretion disk's sums in [`GpuRay::glow_shift`]: the emission the
    /// camera sees through the crossings in front of each, and the optical
    /// depth, the emission summed (WGSL `disk_sums_unpack`, the low half
    /// first). Meaningless for a ray of a scene without a disk.
    pub fn disk_sums(&self) -> [f32; 2] {
        let bits = self.glow_shift.to_bits();
        [bits << 16, bits & 0xffff_0000].map(f32::from_bits)
    }

    /// Unit Euclidean direction of the spatial momentum: the exit direction
    /// of a SKY ray, as the oracle records it.
    pub fn direction(&self) -> [f64; 3] {
        let [_, kx, ky, kz] = self.k.map(f64::from);
        let n = (kx * kx + ky * ky + kz * kz).sqrt();
        [kx / n, ky / n, kz / n]
    }
}

// The bits of [`RenderParams::voyage_flags`], mirrored by `VOYAGE_*` in
// env_voyage.wgsl and post_voyage.wgsl (tests/shader.rs pins them).
/// A voyage scene.
pub const VOYAGE_ACTIVE: u32 = 1;
/// Doppler shift and beaming.
pub const VOYAGE_DOPPLER: u32 = 2;
/// The approaching spiral galaxy.
pub const VOYAGE_GALAXY: u32 = 4;
/// The 3D foreground stars.
pub const VOYAGE_STARFIELD: u32 = 8;
/// Extended-range HDR output.
pub const VOYAGE_HDR: u32 = 16;
/// Bloom and diffraction spikes.
pub const VOYAGE_BLOOM: u32 = 32;
/// Auto-exposure.
pub const VOYAGE_AUTO_EXPOSURE: u32 = 64;
/// The optical vignette.
pub const VOYAGE_VIGNETTE: u32 = 128;
/// Outside camera at rest in external coordinates (`u' = (1, -v)` in the
/// comoving bubble chart): enables sign-independent Hamiltonian log-frequency
/// integration across the superluminal Mach cone.
pub const VOYAGE_OUTSIDE: u32 = 256;

/// The per-revision render parameters at `@group(1) @binding(1)`, mirroring
/// WGSL `RenderParams` (256 bytes).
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
    /// Voyage flags: 0 for standard scenes, else [`VOYAGE_ACTIVE`] and the
    /// other `VOYAGE_*` bits the voyage turns on.
    pub voyage_flags: u32,
    /// The black hole's accretion disk: [`crate::Disk::look_code`], 0 for
    /// none (`DISK_*` in accretion_disk.wgsl).
    pub disk_look: u32,
    /// Ship position in external interstellar coordinates (x, y, z, speed_c).
    pub voyage_pos: [f32; 4],
    /// Approaching spiral galaxy centre and disk radius (gx, gy, gz, radius).
    pub voyage_gal: [f32; 4],
    /// The accretion disk's inner and outer radius (scene units) and its
    /// temperature (kelvin); unused without a disk.
    pub disk: [f32; 4],
    /// The hole the disk orbits: its mass M and spin a (length units), then
    /// two zeros; all zeros without a disk. The disk's shader reads them here
    /// rather than from the metric module, which may be any provider.
    pub disk_hole: [f32; 4],
    /// 3D cubic lattice parameters: `(spacing, extent, phase, dots_per_edge)`;
    /// all zeros without a lattice.
    pub lattice: [f32; 4],
    /// Lattice gravity & style parameters: `(mass, spin, mode_code, speed_color)`;
    /// `mode_code` is 0 (`River`), 1 (`Fall`), 2 (`Edge`) or 3 (`Wave`, where
    /// the mass is the orbiting pair's).
    pub lattice_meta: [f32; 4],
    /// The lattice's gravitational-wave mode: `(separation, magnification,
    /// slab half thickness or 0, flags)`; all zeros in the other modes.
    pub lattice_wave: [f32; 4],
    /// What an outside camera sees along the bubble's track
    /// ([`crate::Passing`]): `(bubble's place among the lights, spacing of
    /// the lights or 0, radius of their rows, half the ship's length or 0)`.
    pub voyage_track: [f32; 4],
}

/// The per-batch parameters at `@group(0) @binding(3)`, mirroring WGSL
/// `BatchParams` (32 bytes). Written once, when the batch begins, into a
/// buffer of its own.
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
    /// The session's finished counter when the batch began: the batch is
    /// done when it has grown by `count` (wrapping).
    pub base: u32,
    /// The anti-aliasing sample the batch traces.
    pub sample: u32,
    /// Upper bound for dynamic per-dispatch budget scaling as the compacted
    /// active ray queue shrinks (`rhs_budget * max_budget_scale`).
    pub max_rhs_budget: u32,
    /// Total RHS work budget for one dispatch (`full_batch * rhs_budget`),
    /// divided by the live queue count in `dynamic_budget`.
    pub work_budget: u32,
}

/// One height grid of a desert's terrain, mirroring WGSL `TerrainLayer` (32
/// bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct TerrainLayer {
    pub west: f32,
    pub north: f32,
    pub cell: f32,
    pub band: f32,
    pub columns: u32,
    pub rows: u32,
    pub levels: u32,
    /// [`crate::environment::Terrain::shrub_rise`].
    pub shrub_rise: f32,
}

/// A desert's per-revision parameters at `@group(2) @binding(0)`, mirroring
/// WGSL `DesertParams` (336 bytes); see [`crate::environment::Desert`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct DesertParams {
    pub layers: [TerrainLayer; 4],
    pub sun: [f32; 4],
    pub sun_light: [f32; 4],
    pub sky_light: [f32; 4],
    /// The hull's origin, 1/scale in w.
    pub hull_origin: [f32; 4],
    pub hull_x: [f32; 4],
    pub hull_y: [f32; 4],
    pub hull_z: [f32; 4],
    /// The door row: its south end (x, y), floor and door height; its
    /// direction (x, y), the face's slope and the header's height; its
    /// length and the yard's depth.
    pub door_start: [f32; 4],
    pub door_axes: [f32; 4],
    pub door_size: [f32; 4],
    pub layer_count: u32,
    pub site: u32,
    pub seed: u32,
    /// 1: a hull; 2: the doors open; 4: a door row.
    pub flags: u32,
    pub base: f32,
    pub top: f32,
    pub altitude: f32,
    pub exposure: f32,
    /// Cell origins of the baked 320×320 plant grids: (shrub_ix, shrub_iy,
    /// tree_ix, tree_iy), or i32::MAX when no grid is baked.
    pub plant_origin: [i32; 4],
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
    /// metric_valid, metric_in_domain, metric_inside_horizon and
    /// metric_trapped_at_horizon (for a ray of Killing energy 1) as 0 or 1.
    pub flags: [u32; 4],
    /// metric_step_cap moving by k⃗ (x; the rest 0).
    pub step_cap: [f32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;

    // Value: protects=tests read the disk's sums from ray state the way the shader wrote them; fails_when=disk_sums swaps the halves or decodes them as anything but the upper bits of an f32, so a test checks the depth where the seen emission is; why_new=glow_shift packs two bfloat16 for the disk since the crossings dim each other; seam=GpuRay::disk_sums; no_claim=that the shader packs them (crates/render/tests/gpu.rs)
    #[test]
    fn disk_sums_read_the_low_half_first() {
        // WGSL disk_sums_pack(vec2f(0.5, 2.0)): 0.5 is 0x3f00_0000, 2.0 is
        // 0x4000_0000; the packed f32 reads as about the depth.
        let ray = GpuRay {
            glow_shift: f32::from_bits(0x4000_3f00),
            ..GpuRay::default()
        };
        assert_eq!(ray.disk_sums(), [0.5, 2.0]);
        assert!((ray.glow_shift - 2.0).abs() < 2.0 / 256.0);
        assert_eq!(GpuRay::default().disk_sums(), [0.0, 0.0]);
    }

    #[test]
    fn sizes_are_multiples_of_sixteen() {
        assert_eq!(size_of::<GpuRay>(), 112);
        assert_eq!(size_of::<RenderParams>(), 256);
        assert_eq!(size_of::<BatchParams>(), 32);
        assert_eq!(size_of::<ProbeIn>(), 32);
        assert_eq!(size_of::<ProbeOut>(), 176);
        assert_eq!(size_of::<TerrainLayer>(), 32);
        assert_eq!(size_of::<DesertParams>(), 336);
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
