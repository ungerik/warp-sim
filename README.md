# warp-sim

A curved-spacetime renderer and inverse-engineering lab: a real-time WebGPU
ray tracer for curved spacetime plus an offline f64 reference renderer (the
oracle) that is the precision authority. Design: `docs/designs/warp-sim.md`.

## Install

The `warp-sim` command-line renderer is published for macOS (Apple silicon),
Linux (x86-64, glibc 2.35 or newer) and Windows (x86-64) on the
[releases page](https://github.com/ungerik/warp-sim/releases). Each archive
holds the binary, this README, both licences and the third-party notices.

The binaries are not code-signed. On macOS, Gatekeeper refuses to run a
binary downloaded with a browser: remove the download's quarantine flag with
`xattr -d com.apple.quarantine warp-sim`, or run it once and then allow it
under System Settings → Privacy & Security → Open Anyway. On Windows,
SmartScreen may warn about an unrecognised app: More info → Run anyway.

From source, with the Rust toolchain installed (`docs/dev-setup.md`):
`cargo install --locked --path crates/cli`.

```sh
warp-sim validate scene.json            # check a scene, print its revision id
warp-sim render scene.json -o out.png   # the oracle's still, and the GPU column with a GPU
```

Scene files to start from: `fixtures/scenes/`.

## Run the demos

The demos run in the browser, on your own GPU. They need a browser with
WebGPU: Google Chrome or Edge; Safari and Firefox only where their WebGPU is
enabled. Without it the page shows each demo's still image with a note, and
no controls.

Build the site and start its development server from a checkout, with the
Rust toolchain, wasm-bindgen-cli and Node 24 installed (`docs/dev-setup.md`,
WASM and Site):

```sh
cd site
npm ci           # once, and after package-lock.json changes
npm run wasm     # the renderer for the browser; again after changing Rust code
npm run dev      # serves the site at http://localhost:5173/
```

Open http://localhost:5173/. The first figure is Demo 1, a black hole to fly
around; it goes live once it scrolls into view, and only one figure on a
page renders live at a time. Demo 6, the S4 hover test, is at
http://localhost:5173/s4.html: Bob Lazar's "Sport Model" in a warp bubble
over the desert in front of the S4 hangar doors at Papoose Lake, on the real
USGS elevation, to orbit (it opens orbiting: drag to fly around the craft,
the wheel to come closer) or to walk around (Orbit the craft off: drag to
look, the wheel, the arrows or W, A, S, D to walk), with the time of day
(into the night, and a Night button), the craft's height and tilt, the
hangar door, a second, made-up Arizona desert, the bubble (its presets,
radius, wall, flow and clock rate), Lazar's configurations (Omicron, Delta
and the heart-shaped bubble) and his corona under the craft (a labelled
non-GR layer) as dials.

| Input | Does |
|---|---|
| drag | orbit the black hole (the middle button keeps the browser's autoscroll) |
| Shift-drag or right-drag | look around from where the camera is |
| wheel, pinch | move closer or farther (towards the horizon, never across) |
| arrow keys (Shift: look around) | orbit in 5° steps, once the picture has focus (with Ctrl, Cmd or Alt the browser's shortcuts keep them) |
| `+` / `-`, `[` / `]` | closer / farther, narrower / wider field of view (typed with Option or AltGr where the layout needs it; with Ctrl or Cmd the browser's shortcuts keep them) |
| `Home` | back to the start view |
| buttons, slider and checkboxes | preset views, field of view (30° to 150°, whole degrees), flat space, the numbered grid sky of the validation figures |
| below the picture | Show FPS: a readout over the picture's corner (the new pictures the renderer puts on the canvas per second, the screen's rate and the longest frame, the resolution drawn); Min FPS: the new pictures a second the previews keep while you steer, 30, 60 or 120 (Demo 1 starts at 60, Demo 6 at 30) |

The canvas shows a preview while the view changes and the full image once
it rests; the line under the picture says which, and the revision id names
the exact scene shown. The preview is as sharp as your GPU can trace at
Min FPS: the page makes it larger while the previews keep up and
smaller when the views have to wait, which the FPS readout's resolution
shows. The readout's fps count the renderer's new pictures, the rate Min
FPS sets; the screen's rate below them is how often the page is drawn, your
display's refresh (120 Hz on a ProMotion screen) while the page keeps up,
whatever Min FPS is. `npm run build && npx vite preview` serves the
optimised static site instead (`site/dist/`), as it would be published.

## Layout

| Crate | Role |
|---|---|
| `metric` | `MetricProvider` contract, analytic metrics, WGSL function set |
| `geodesic` | geodesic integration in coordinate time, termination classes |
| `oracle` | CPU f64 reference renderer (pure tile function) |
| `render` | wgpu f32 compute renderer (the GPU column) |
| `scene` | canonical JSON scenes and BLAKE3 revision ids |
| `diff` | validation ladder, heatmaps, error atlas, evidence stamps |
| `layers` | GR overlays, curvature, labelled non-GR layers (milestone 2+) |
| `fit` | inverse fitting to observation targets (milestone 3) |
| `metric-compiler` | symbolic metrics to Rust and WGSL (milestone 2) |
| `cli` | `warp-sim` native renderer and development harness |
| `server` | optional render server (later) |
| `web` | WASM bindings: the live WebGPU canvas, the scene revision id |

`site/` holds the embeddable renderer component and the explainer pages
(Vite, React, TypeScript): a figure shows a still at once and, in a browser
with WebGPU, the scene rendered live by the f32 GPU column once it scrolls
into view. The site opens with the showcase's first demo, a black hole the
reader flies around: drag to orbit, scroll or pinch to move closer, preset
views, flat space for comparison, and the numbered grid as the debug sky.
Every change of the view is a new scene revision, previewed while it
changes, at the resolution the GPU traces at the chosen rate (60 new
pictures a second at first), and traced in full once it rests. The sky is a
procedural star field with a Milky Way (`"pattern": "stars"` in a scene
file), painted by the GPU column only:

![A black hole 20 M away in front of a procedural star field: its shadow, and the Milky Way bent into a ring around it](site/public/demo/black-hole.png)

The still is the GPU column of `site/public/demo/black-hole.json`, rendered
by `warp-sim render` (how to render it again: `crates/web/tests/demo_files.rs`;
`crates/cli/tests/demo_posters.rs` checks it against today's shader).

Demo 6 (`site/s4.html`, tasks T20 to T22 of `docs/designs/warp-sim.md`,
planned in `docs/designs/s4-demo.md`) puts the craft in a warp bubble:
Alcubierre's top hat ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013))
with its centre held still, space streaming through it and its clocks
running at their own rate, every pixel traced through it by the same
renderer, a preview until the validation ladder has run on it. The desert
is drawn through a second environment module, nested grids of USGS 3DEP
elevation with the doors cut into them, the lakebed's and the hill's colours
after Sentinel-2 imagery of the site (contains modified Copernicus Sentinel
data 2026), plants as hashed instances, Hillaire's sky
([doi:10.1111/cgf.14050](https://doi.org/10.1111/cgf.14050)) and 16
anti-aliasing samples while the view rests. The shadow ray from each point
towards the sun and the hull's reflection are traced through the bubbles
too, and by night the sky is Demo 1's star field. It opens with clocks inside the
bubble running at 30 %, which makes the bubble a lens that magnifies the
craft:

![A metal disc hovering above a desert floor with low shrubs and Joshua trees, magnified inside a dome of bent light that refracts the desert behind it, a row of hangar doors cut into a hill on the right](site/public/demo/s4/papoose.png)

The scene file names its terrain by the BLAKE3 hash of each height asset in
`site/public/demo/s4/assets/` (fetched by `scripts/fetch_papoose_terrain.py`,
with its provenance file there).

How we know the pictures are right, with the test images, the referees
and their sources, precision and speed: [`docs/validation.md`](docs/validation.md)
(also rendered as a standalone page, `docs/validation.html`, to open in a
browser).

Where the GPU's time goes, how to measure it, and what made it faster:
[`docs/performance.md`](docs/performance.md).

Developer setup: `docs/dev-setup.md`.

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. GPL tools (Gyoto and others) are used only as external
validation programs and are never linked; see `docs/designs/warp-sim.md`.

Exceptions: `fixtures/gyoto/generate_probe_rays.py` is GPL-3.0-or-later
because it imports Gyoto's Python bindings; it is a stand-alone fixture
generator, never built into or linked with warp-sim, and the probe-ray JSON
it writes is data. `fixtures/bruneton/` holds samples of Eric Bruneton's
precomputed tables under BSD-3-Clause; see `fixtures/bruneton/LICENSE`.
