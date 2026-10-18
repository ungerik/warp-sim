# warp-sim

A curved-spacetime renderer and inverse-engineering lab: a real-time WebGPU
ray tracer for curved spacetime plus an offline f64 reference renderer (the
oracle) that is the precision authority. Design: `docs/designs/warp-sim.md`.

## Layout

| Crate | Role |
|---|---|
| `metric` | `MetricProvider` contract, analytic metrics, WGSL function set |
| `geodesic` | geodesic integration in coordinate time, termination classes |
| `oracle` | CPU f64 reference renderer (pure tile function) |
| `render` | wgpu f32 compute renderer |
| `scene` | canonical JSON scenes and BLAKE3 revision ids |
| `diff` | validation ladder, heatmaps, error atlas, evidence stamps |
| `layers` | GR overlays, curvature, labelled non-GR layers (milestone 2+) |
| `fit` | inverse fitting to observation targets (milestone 3) |
| `metric-compiler` | symbolic metrics to Rust and WGSL (milestone 2) |
| `cli` | `warp-sim` native renderer and development harness |
| `server` | optional render server (later) |
| `web` | WASM bindings and the embeddable component |

Developer setup: `docs/dev-setup.md`.

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. GPL tools (Gyoto and others) are used only as external
validation programs and are never linked; see `docs/designs/warp-sim.md`.
