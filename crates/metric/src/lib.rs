//! Metric providers for warp-sim.
//!
//! Tier 1 (needed by both integrators): metric tensor and inverse at a
//! 4-position, the geodesic acceleration (Christoffel symbols already
//! contracted with the ray momentum), stationarity frame and validity flag.
//! The full Christoffel tensor is a separate test-and-diagnostics entry point.
//! Tier 2 (second derivatives, for `layers::curvature`) arrives with the
//! milestone-2 metric compiler.
//!
//! Backends: `Analytic` (milestone 1), `Sampled` (milestone 2 onwards).
