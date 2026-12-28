<!-- ship-request: {"bump": "minor", "reason": "adds a demo page, a metric, a scene entity and a sky pattern"} -->
## Unreleased (feat/two-black-holes)

### Added

- Fly around two black holes, move them apart and together, and shift mass
  between them. Six preset views show how each hole bends the other's shadow.
  Colour the shadows by which hole swallowed the light, see them in black,
  or use a numbered grid to follow the bending. Switch to flat space for
  comparison. In this model electric repulsion balances gravity, so the holes
  stay still. Real black holes carry no such charge.
- Narrow the field of view to 1° in the two-black-hole demo. The look-around
  keys take smaller steps as you zoom in.
- Start from `preset:two-black-holes` or put one to four `charged_black_hole`
  entities in a scene, each with its own mass and position. Set `sky.pattern`
  to `captor` for coloured shadows on the GPU.

### Changed

- The CLI, MCP and browser comparisons now count a ray ending in different
  holes as a mismatch, even inside a shadow. `warp-sim diff` and `diff_oracle`
  adjust the tracing tolerance to the pixel size and report when every ray
  passes too close to a hole to judge displacement.

### Fixed

- The `[` and `]` keys no longer get stuck at narrow fields of view. Each
  press changes the field of view by at least 1° until it reaches its limit.
