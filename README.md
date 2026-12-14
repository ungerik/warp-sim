# warp-sim

A curved-spacetime renderer and inverse-engineering lab: a real-time WebGPU ray
tracer (**the GPU column**, f32) paired with an offline double-precision CPU
reference renderer (**the oracle**, f64) that serves as the precision authority.

- **Validation & evidence:** [`docs/validation.md`](docs/validation.md) (standalone HTML: [`docs/validation.html`](docs/validation.html))
- **GPU performance:** [`docs/performance.md`](docs/performance.md)
- **Developer setup:** [`docs/dev-setup.md`](docs/dev-setup.md)
- **Design:** [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md) and [`docs/designs/s4-demo.md`](docs/designs/s4-demo.md)

## Demos

The interactive demos run in the browser on your own GPU. Each figure shows a
rendered still at once and, in a browser with WebGPU, switches to the live f32
GPU renderer once it scrolls into view (one figure renders live at a time).

### Demo 1: Fly around a black hole

A Schwarzschild black hole in front of a procedural star field and Milky Way
(`"pattern": "stars"`, painted by the GPU column only). You can orbit the hole,
move towards the horizon (never across it), jump to preset views, toggle flat
space for comparison, or switch to the numbered 10° grid sky used in the
validation figures.

![A black hole 20 M away in front of a procedural star field: its shadow, and the Milky Way bent into a ring around it](site/public/demo/black-hole.png)

The still is the GPU column of [`site/public/demo/black-hole.json`](site/public/demo/black-hole.json),
rendered with `warp-sim render` (regeneration steps in [`docs/dev-setup.md`](docs/dev-setup.md#site-the-live-component-and-the-explainer-pages);
checked by [`crates/web/tests/demo_files.rs`](crates/web/tests/demo_files.rs) and
[`crates/cli/tests/demo_posters.rs`](crates/cli/tests/demo_posters.rs)).

### Demo 6: The S4 hover test

Bob Lazar's "Sport Model" hovering in a warp bubble over the desert in front of
the S4 hangar doors at Papoose Lake, Nevada ([`site/s4.html`](site/s4.html);
tasks T20–T22 of [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md), planned
in [`docs/designs/s4-demo.md`](docs/designs/s4-demo.md)).

- **Spacetime:** Alcubierre's top-hat warp bubble
  ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)) with its centre
  held still, space streaming through it, and clocks inside running at their
  own rate. Every camera ray, shadow ray towards the sun, and reflection off
  the hull is traced through the bubble. It is labelled a *preview* until the
  validation ladder has run on it.
- **Environment:** Nested grids of USGS 3DEP elevation with the hangar doors cut
  into the hill, surface colours after Sentinel-2 imagery of the site (contains
  modified Copernicus Sentinel data 2026), hashed desert plants, Hillaire's sky
  ([doi:10.1111/cgf.14050](https://doi.org/10.1111/cgf.14050)), Demo 1's star
  field by night, and 16 anti-aliasing samples once the view rests. A second,
  procedural Arizona desert is available from the Desert menu.
- **Controls:** Orbit the craft or walk across the ground, move the sun into
  the night (or press **Night**), adjust the craft's hover height and tilt,
  open the hangar door, tune the bubble (presets, radius, wall thickness, flow
  speed and direction, clock rate), try Lazar's amplifier configurations
  (Omicron, Delta, and the heart-shaped bubble), and toggle his blue corona
  under the craft (a labelled non-GR layer).

It opens with clocks inside the bubble running at 30%, turning the bubble into
a lens that magnifies the craft:

![A metal disc hovering above a desert floor with low shrubs and Joshua trees, magnified inside a dome of bent light that refracts the desert behind it, a row of hangar doors cut into a hill on the right](site/public/demo/s4/papoose.png)

The scene file ([`site/public/demo/s4/papoose.json`](site/public/demo/s4/papoose.json))
references its terrain grids by the BLAKE3 hash of each height asset in
[`site/public/demo/s4/assets/`](site/public/demo/s4/assets/) (fetched by
[`scripts/fetch_papoose_terrain.py`](scripts/fetch_papoose_terrain.py), with its
provenance file beside the assets).

## Run the demos

The demos require a browser with WebGPU: Google Chrome or Microsoft Edge; Safari
and Firefox only where WebGPU is enabled. Without WebGPU, each figure shows its
still image with a note and no controls.

From a checkout, with the Rust toolchain, `wasm-bindgen-cli`, and Node 24
installed ([`docs/dev-setup.md`](docs/dev-setup.md#wasm)):

```sh
cd site
npm ci           # once, and after package-lock.json changes
npm run wasm     # build the browser renderer; re-run after changing Rust code
npm run dev      # serve the site at http://localhost:5173/
```

Open `http://localhost:5173/` for Demo 1 (the black hole),
`http://localhost:5173/s4.html` for Demo 6 (the S4 hover test),
`http://localhost:5173/editor.html` for the Spacetime Editor shell, and
`http://localhost:5173/engine.html` for Explainer page 2 ("How the engine works").

To serve the optimised static bundle (`site/dist/`) as it would be published:

```sh
npm run build && npx vite preview
```

### Controls

#### Demo 1 (Black hole)

| Input | Action |
|---|---|
| Drag | Orbit the black hole (middle button keeps browser autoscroll) |
| Shift-drag or right-drag | Look around from the camera's current position |
| Wheel or pinch | Move closer or farther (towards the horizon, never across) |
| Arrow keys (`Shift`: look around) | Orbit in 5° steps once the picture has focus (browser shortcuts with Ctrl, Cmd, or Alt still work) |
| `+` / `-` | Move closer / farther |
| `[` / `]` | Narrower / wider field of view (works with Option/AltGr where the keyboard layout requires it; Ctrl/Cmd keep browser shortcuts) |
| `Home` | Return to the starting view |
| Controls below the picture | Preset views, field of view (30°–150°, whole degrees), **Flat space**, **Numbered grid sky** |

#### Demo 6 (S4 hover test)

| Input | Action |
|---|---|
| Drag | Orbit the craft (when **Orbit the craft** is on, the default) or look around (when off) |
| Wheel or pinch | Move closer/farther while orbiting, or walk forward/backward while walking |
| Arrow keys, `W`/`A`/`S`/`D` | While orbiting: arrows orbit and move closer/farther (`Shift` + arrows raises/lowers), `W`/`S` move closer/farther. While walking: `W`/`A`/`S`/`D` or arrows walk and turn (`Shift` + arrows looks up/down) |
| `+` / `-`, `[` / `]`, `Home` | Move closer/farther, change field of view (20°–110°), return to the starting view |
| Controls below the picture | Camera presets, **Orbit the craft**, **Desert** (Papoose Lake or Arizona), **Hangar door open**, **Time of day** & **Night**, **Hover**, **Tilt**, **Corona under the craft** (not GR), **Warp bubble** presets & dials, **Lazar's amplifiers** presets |

#### Previews and FPS readout

Every change of view is a new scene revision: the canvas shows a preview while
you steer and traces the full image once the view rests. The line below the
picture reports which is shown, along with the scene's revision id.

- **Min FPS** sets the target rate of new preview pictures per second while you
  steer (30, 60, or 120; Demo 1 starts at 60, Demo 6 at 30). The page
  automatically enlarges the preview while your GPU keeps up and shrinks it when
  previews have to wait.
- **Show FPS** toggles a corner readout showing:
  1. New pictures per second from the renderer (the rate governed by **Min FPS**).
  2. The screen's refresh rate (e.g. 120 Hz on a ProMotion display while the page
     keeps up, regardless of **Min FPS**) and the longest frame time.
  3. The resolution currently being drawn.

## Install the CLI

Pre-built `warp-sim` binaries for macOS (Apple silicon), Linux (x86-64, glibc
2.35 or newer), and Windows (x86-64) are published on the
[releases page](https://github.com/ungerik/warp-sim/releases). Each archive
contains the binary, this README, both licences, and the third-party notices.

> **Unsigned binaries:**
> - **macOS:** Gatekeeper blocks binaries downloaded in a browser. Remove the
>   quarantine flag with `xattr -d com.apple.quarantine warp-sim`, or run it
>   once and allow it under **System Settings → Privacy & Security → Open Anyway**.
> - **Windows:** SmartScreen may warn about an unrecognised app; choose
>   **More info → Run anyway**.

To install from source with the Rust toolchain
([`docs/dev-setup.md`](docs/dev-setup.md#rust)):

```sh
cargo install --locked --path crates/cli
```

Basic usage (starter scenes live in [`fixtures/scenes/`](fixtures/scenes/)):

```sh
warp-sim validate scene.json            # check a scene and print its revision id
warp-sim render scene.json -o out.png   # render the oracle still, plus the GPU column when a GPU is present
```

## Layout

| Crate | Role |
|---|---|
| [`metric`](crates/metric) | `MetricProvider` contract, compiled analytic metrics (Schwarzschild, Kerr, flat-slice ADM), coarse bounds, cubic B-spline sampled backend, WGSL function set |
| [`geodesic`](crates/geodesic) | Geodesic integration in coordinate time, brick-face re-projection, termination classes |
| [`oracle`](crates/oracle) | CPU f64 reference renderer (pure tile function) |
| [`render`](crates/render) | wgpu f32 compute renderer (the GPU column) |
| [`scene`](crates/scene) | Canonical JSON scenes (black holes, warp bubbles, shift/lapse lobes, test particles) and BLAKE3 revision ids |
| [`diff`](crates/diff) | Validation ladder, heatmaps, error atlas, sampled-vs-direct proof, evidence stamps |
| [`layers`](crates/layers) | Tier-2 curvature, Mode A quantum-plausibility diagnostics, timelike test particles, pure-GR overlays |
| [`fit`](crates/fit) | Inverse fitting to observation targets (milestone 3) |
| [`metric-compiler`](crates/metric-compiler) | Symbolic expression DAG + AD (`let_implicit` for Kerr-Schild radius) emitting f64 Rust & f32 WGSL |
| [`cli`](crates/cli) | `warp-sim` native renderer and development harness |
| [`server`](crates/server) | Optional render server (later) |
| [`web`](crates/web) | WASM bindings: live WebGPU canvas, Web Worker f64 oracle/diff/diagnostics API, scene revision id |

[`site/`](site/) holds the embeddable renderer component and explainer pages
(Vite, React, TypeScript). [`referee/`](referee/README.md) holds the SymPy
symbolic referee chain.

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. GPL tools (Gyoto and others) are used only as external
validation programs and are never linked; see
[`docs/designs/warp-sim.md`](docs/designs/warp-sim.md).

Exceptions:

- [`fixtures/gyoto/generate_probe_rays.py`](fixtures/gyoto/generate_probe_rays.py)
  is GPL-3.0-or-later because it imports Gyoto's Python bindings. It is a
  stand-alone fixture generator, never built into or linked with `warp-sim`,
  and the probe-ray JSON it writes is data.
- [`fixtures/bruneton/`](fixtures/bruneton/README.md) holds samples of Eric
  Bruneton's precomputed tables under BSD-3-Clause; see
  [`fixtures/bruneton/LICENSE`](fixtures/bruneton/LICENSE).
