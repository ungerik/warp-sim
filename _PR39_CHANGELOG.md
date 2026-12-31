<!-- ship-request: {"bump": "minor", "reason": "adds DISK ray class, f64 oracle accretion-disk validation, and the validation-ladder triptych on black-hole.html"} -->
## Unreleased (feat/oracle-disk-validation)

### Added

- Validation-ladder triptych on `black-hole.html` showing the f64 CPU oracle still, f32 GPU still, and displacement heatmap side by side (stacked on narrow screens) with colour-scale explanation and measured numbers from `docs/validation/data.json`.
- `TerminationClass::Disk` (code 13) in both the f64 geodesic/oracle integrator and the f32 GPU compute shader for rays crossing a black hole's thin equatorial accretion disk, including full-frame comparison of the first Boyer-Lindquist crossing radius (with a 10⁻⁴ relative acceptance line outside the critical mask) and sky exit direction, travel time, and frequency ratio for escaping disk rays.
- Analytic Schwarzschild thin-disk crossing-radius referee (elliptic integrals on 9 near-side, plunging, far-side arch, and n = 1 photon-ring probe rays) and the `accretion-disk` Kerr (`a/M = 0.6`) gallery scene on `docs/validation.md`.

### Changed

- GPU accretion-disk crossings are now located on each DOPRI5 step's cubic Hermite curve instead of the straight chord between step endpoints, cutting outside-mask first crossing-radius error on the validation scene from 0.651 to 4.1×10⁻⁵ max relative error and eliminating 1 judged and 17 edge-moved class flips.
- Re-rendered the seven disk-affected demo posters (`interstellar`, `interstellar-physics`, `telescope-m87`, `telescope-m87-sharp`, `telescope-sgr-a`, `telescope-sgr-a-sharp`, and `wormhole-black-hole`), the site backdrop art (`background.webp`, `hero.webp`), and the affected card thumbnails.
- Bumped CLI tile checkpoint `FORMAT_VERSION` from 1 to 2 for the added `disk_crossing_radius` probe float, updated `OracleCanvas` and `diff_oracle` to account for `DISK` pixels, and updated preview captions on the Interstellar and telescope views to state clearly what is checked against the oracle versus GPU-only.
