<!-- ship-request: {"bump": "patch", "reason": "fixes wide-view corner star blurring and widens the live camera distance limit to 100,000 M"} -->
## Unreleased (fix/star-size-camera-range)

### Fixed

- Wide-angle star skies no longer blur stars toward the frame corners: each star disc is now sized from its own pixel's solid-angle width (`√dΩ`) with matching flux conservation, keeping stars sharp across the 100° "Photon sphere" preset and other wide views without changing non-star renders.

### Changed

- The live canvas camera distance limit (`render::CAMERA_DISTANCE_RANGE`) is widened from 30,000 M to 100,000 M, backed by error-atlas measurements at 100,000 M.
