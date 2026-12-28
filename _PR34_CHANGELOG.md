<!-- ship-request: {"bump": "minor", "reason": "adds a demo page and the black_bounce scene shape"} -->
## Unreleased (feat/black-hole-to-wormhole)

### Added

- New interactive demo page "From black hole to wormhole", using the Simpson–Visser black bounce metric. One tunnel-width slider widens the throat from Schwarzschild's black hole (`a = 0`) past a one-way wormhole hidden behind a horizon (`a <= 2 m`) to a traversable two-way wormhole (`a >= 2.01 m`). You can follow any pixel's light on a tunnel map, drop a flashing beacon, compare side by side with a plain black hole, inspect a table of outside measurements, and watch space flow in a second river figure.
- Scene and renderer support for `"shape": "black_bounce"` on `wormhole` entities with `mass` and an optional falling `beacon`, verified against SymPy and the f64 CPU oracle.
- New `black_bounce` shader warm-up target for `warp-sim mcp --warmup` and the on-demand `warmup` of the MCP `server_status` tool.

### Changed

- `warp-sim inspect` on a wormhole scene now exits with an error when the sampling box is so small that no cell lies beyond the throat (including when `--slice` or `--geodesics` are requested in the same call; the separate MCP tools `render_slice` and `trace_geodesics` still work).
