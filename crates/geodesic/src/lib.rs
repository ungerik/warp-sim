//! Geodesic integration for warp-sim.
//!
//! Ray state is the 4-position x^μ and the affine 4-momentum k^μ; the
//! integrator advances in coordinate time t with dλ/dt = 1/k^t (Müller and
//! Weiskopf, arXiv:1107.5650, appendix B). Termination classes are shared
//! with the WGSL integrator and the diagnostics texture.
