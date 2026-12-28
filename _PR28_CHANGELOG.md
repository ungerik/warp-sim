<!-- ship-request: {"bump": "minor", "reason": "Adds the ray-tracing explainer page and live debug view across all steerable demos"} -->
## Unreleased (feat/rendering-engine-visualization)

### Added

- **How a picture is traced** explainer page (`raytracing.html`): five animated figures driven by Rust/WASM in a Web Worker showing adaptive Dormand–Prince ray stepping and flat-space leaps, single-ray accepted and rejected trial steps, a terrain height-pyramid march, GPU 32-thread wavefront occupancy, and a translucent comparison octree explicitly labelled as a structure the live renderer does not use.
- **Live debug view — ray-colouring layers** inside **Renderer and keys** on every steerable WebGPU demo (Black hole, Interstellar view, Two black holes, Flowing space, Gravitational waves, Wormhole, Warp voyage, and S4 hover): colour pixels by accepted steps, geodesic evaluations, or ray termination class (including `other universe` for wormhole far-sky rays) with an opacity slider, without altering the underlying picture or paying any cost when off.
- **Live debug view — click to draw 3D light rays** inside **Renderer and keys** on every steerable WebGPU demo: click one or more pixels (or press `Enter` for the centre pixel) to trace their exact GPU paths step by step and overlay them as curved 3D lines, then drag, scroll, or Shift-drag to orbit and inspect the bent rays from the side around the last ray's hit, disk crossing, throat entry, or bend. Where no camera can stand (inside a horizon or outside a superluminal warp bubble), rays are drawn alone over horizon, capture-sphere, wormhole-throat, or bubble outlines.
- Direct URL shortcuts to open any steerable demo with a debug mode active: `?debug=steps`, `?debug=evaluations`, `?debug=ending`, and `?debug=rays`.
