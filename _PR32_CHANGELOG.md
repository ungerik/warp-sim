<!-- ship-request: {"bump": "minor", "reason": "adds GPU telescope post-process and Event Horizon Telescope comparison on black-hole.html"} -->
## Unreleased (feat/telescope-view)

### Added

- **GPU telescope post-processing and radio-transparent disk emission (`black_hole.disk.telescope`):** scene files, the CLI (`warp-sim render`), the MCP/HTTP server, and the browser WebGPU renderer now support optically thin radio-bright disk emission (`emissivity ~ r^-4`, beamed by `g^4`), separable GPU Gaussian blur to a chosen angular FWHM in microarcseconds, brightness normalisation, false-colour mapping, and a rendered microarcsecond scale bar.
- **Side-by-side Event Horizon Telescope comparison on `black-hole.html`:** compares warp-sim's live WebGPU Kerr black-hole rendering directly alongside the published Event Horizon Telescope images of M87* and Sagittarius A* (ESO / EHT Collaboration, CC BY 4.0) at a matched angular scale, with controls for target selection, telescope resolution ("As blurred as the real image" vs "Perfect telescope" and continuous FWHM slider), viewing angle, spin, and an optional published ring-diameter overlay, plus GPU-rendered still fallbacks when WebGPU is unavailable.
- **Bundled EHT reference assets and reproducibility script:** added cropped, north-up EHT reference stills (`site/public/eht/m87.png`, `site/public/eht/sgr-a.png`), provenance and CC BY 4.0 attribution (`site/public/eht/CREDITS.txt`), and `scripts/eht_images.py` to reproduce them from the ESO originals.

### Changed

- **Black-hole page (`black-hole.html`) and documentation:** added jump links between the Interstellar accretion-disk view (`#interstellar`) and the Event Horizon Telescope comparison (`#telescope`), updated `README.md`, `docs/dev-setup.md`, and `site/public/llms.txt` with CLI-rendered figures and scientific citations, and regenerated `docs/validation.md` / `docs/validation.html` with existing validation figures preserved.
