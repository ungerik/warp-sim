//! The real-time wgpu compute renderer (f32, WGSL).
//!
//! One invocation per pixel, persistent ray-state buffer across dispatches,
//! a fixed budget of right-hand-side evaluations per dispatch, per-revision
//! parameter pinning (task T4).
