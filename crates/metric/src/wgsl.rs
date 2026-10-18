//! The WGSL side of the provider contract (decision D8): a fixed function set
//! (`metric_at`, `geodesic_accel`, `metric_valid`) and the `@group(1)` scene
//! parameter layout. The render pipeline is assembled from a metric module and
//! an integrator module at creation time; the milestone-2 compiler emits into
//! this interface.
