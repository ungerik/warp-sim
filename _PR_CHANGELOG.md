<!-- ship-request: {"bump": "minor", "reason": "adds picture skies to Demo 1, the scene format, the CLI and the MCP server"} -->
## Unreleased (feat/photo-sky)

### Added

- Put your own photo, 360° panorama or webcam behind the black hole in Demo 1 (`black-hole.html`), or try one of two built-in desert renders, with automatic 2:1 panorama detection and a manual switch. Your picture is decoded and rendered in the browser's own memory and never leaves your device.
- **Save picture** button in Demo 1 to download the finished view as a PNG file.
- Picture skies in scene files (`"sky": { "pattern": { "image": { "asset": "<BLAKE3 hash>", "projection": "panorama" | "mirrored" } } }`), read from `assets/<hash>.png`, `.jpg` or `.jpeg` beside the scene file (or `--assets-dir` / `assets_dir`) by `warp-sim validate`, `warp-sim render` (GPU column only) and the MCP server.

### Changed

- Demo 1 (`black-hole.html` and `site/public/demo/black-hole.json`) now opens at a 75° vertical field of view instead of 60°.
