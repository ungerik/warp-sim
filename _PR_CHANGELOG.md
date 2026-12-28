<!-- ship-request: {"version": "v0.4.0"} -->
## Unreleased (feat/wormhole-demo)

### Added

- **Through a wormhole** interactive demo (`wormhole.html`, labelled preview): fly through the throat of a traversable wormhole (the three-parameter *Interstellar* shape or Ellis's 1973 wormhole) into another universe, switch among four destinations (a ringed gas giant with a moon, a calm sky, a nebula with a spiral galaxy, or a spinning Kerr black hole with its physically shifted accretion disk), tune tunnel length and mouth width, drag your position along the embedding map, switch to the numbered validation grid sky, or read the companion stills.
- Scene files (schema version 1) now accept `"kind": "wormhole"` entities with `shape` (`ellis` or `interstellar`), `throat_radius`, `tunnel_length`, `lensing_width`, `camera_side` (`near` or `far`), and `destination` (`deep_sky`, `gas_giant`, `nebula`, or `black_hole`), without changing the revision IDs of existing scenes. Rays leaving on the far side end in the new `far_sky` termination class.
- `warp-sim` CLI and local MCP server support for wormhole scenes across validation, GPU and oracle renders (including `--compare-flat` and GPU-only honesty labels), pixel-by-pixel oracle diffs, Mode A physics inspection, 2D scalar slices, coarse bounds, and geodesic tracing, plus `wormhole` and `wormhole_to_hole` warmup targets for `warp-sim mcp --warmup`.

### Changed

- Slightly reduced the site header navigation text size so all ten page links fit on one line on desktop screens.
