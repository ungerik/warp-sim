<!-- ship-request: {"bump": "minor", "reason": "adds the outside view of the warp bubble, scene fields and a warmup target"} -->
## Unreleased (feat/warp-bubble-outside)

### Added

- **Outside viewpoint on the warp-bubble voyage page (`voyage.html`, preview):** switch **Viewpoint** to **Outside (passing bubble)** to stand at rest beside the track while an Alcubierre warp bubble and its ship pass below, at, or above light speed (0.1 to 20 c).
  - Pull the ship along its track to move scene time, drag the sky to look around, Shift-drag to fly round the ship, press `F` to follow it, and scroll or pinch to change camera distance (up to 120).
  - Toggle the ship, rows of lights along the track, and marks over the picture showing where the ship is seen versus where it really is now; read phase, speed, apparent direction, colour shift, true position, and light delay.
  - A live top-down map shows the ship's light waves coloured by their shift, and the ray reaching the camera now; drag the ship or the camera directly on the map.
  - A new "Seen from outside" explainer section illustrates subluminal and superluminal passes and colour shifts with nine project-rendered stills.
- **Scene format fields on `voyage`:** `outside` (camera at rest in the external universe beside a constant-velocity bubble, keeping `camera.position` in the bubble's coordinates `x' = x − v t`), `ship` (ship at the bubble's centre, GPU column only), and `track_lights` (`{ radius, spacing }`, rows of lights at rest along the track, GPU column only). Existing scenes without these fields keep their revision ids and rendered images.
- **Warmup target `voyage_outside`:** `warp-sim mcp --warmup` and the MCP `server_status` tool now accept `voyage_outside` to pre-compile the passing-bubble GPU pipeline.
- **Moving camera observer in the `f64` oracle:** `oracle::Job::new_with_observer` supports an observer moving in the scene's coordinates, so `warp-sim diff` and the browser's `f64` reference tiles work for outside warp-bubble scenes.

### Fixed

- The `f64` reference integrator no longer hangs on light rays travelling at rest in comoving coordinates beside a warp bubble moving at exactly light speed (`1 c`).
- Long straight flat-space steps past the origin now compute exact segment closest-approach distance instead of letting cubic Hermite interpolation undershoot below zero.
