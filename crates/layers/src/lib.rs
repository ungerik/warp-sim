//! GR overlays, spacetime curvature diagnostics, and quantum-plausibility
//! layers for warp-sim.
//!
//! - [`curvature`]: Riemann, Ricci, Weyl, Einstein, implied stress-energy
//!   `T_{μν}`, ADM decomposition & extrinsic curvature, electric tidal tensor
//!   and eigenvalues, and observer-sampled energy conditions (WEC, NEC, SEC, DEC).
//! - [`plausibility`]: Mode A ("unknown classical source", on by default)
//!   exotic energy budget, ADM & Santiago-Schuster-Visser identities, horizon
//!   and Hawking readout, chronology checks, energy-flux causality,
//!   semiclassical reliability gauge, and informational Casimir source-gap meter.
//!
//! Non-GR visual layers are not in this crate: the ones built so far are
//! painted by `render` (`docs/designs/warp-sim.md`, premises 5 and 6).

pub mod curvature;
pub mod overlays;
pub mod particles;
pub mod plausibility;

pub use curvature::{
    AdmDecomposition, CurvaturePoint, EnergyConditions, Mat3, OrthonormalTetrad, Tensor4,
    TidalTensor, Vec3, adm_decomposition, build_orthonormal_tetrad, sym3_eigenvalues,
};
pub use overlays::{
    BoundsCellInfo, BoundsCellStatus, BoundsSliceOverlay, GrOverlayField, OverlaySliceGrid,
    OverlayTier, SliceOverlay, SlicePlane, compute_bounds_slice, compute_slice_overlay,
};
pub use particles::{
    NullBundleSpec, NullGeodesicTrace, ParticleSetTrace, ParticleTrace, TrajectorySample,
    forward_metric_for_scene, timelike_state, trace_null_bundle, trace_particle_set,
    trace_timelike_particle,
};
pub use plausibility::{
    AdmIdentityCheck, ChronologyCheck, ExoticBudget, HorizonReadout, ModeAReport, PhysicalScale,
    PlausibilityMode, ReliabilityGauge, ReliabilityStatus, SliceGrid, SourceGapMeter, TidalSummary,
    TrustTag, boundary_adm_energy, casimir_energy_density_j_m3, evaluate_mode_a,
    everett_ctc_acceleration_threshold, shoshany_snodgrass_boost_threshold,
};
