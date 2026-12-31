# Developer setup

Everything below was run on macOS (Apple Silicon); Linux differs only in the
package manager.

- [Rust](#rust)
- [WASM](#wasm)
- [SymPy referee](#sympy-referee)
- [GPU tests](#gpu-tests)
- [Site (the live component and the explainer pages)](#site-the-live-component-and-the-explainer-pages)
- [Releases](#releases)
- [Gyoto (one-time, for the probe-ray fixture)](#gyoto-one-time-for-the-probe-ray-fixture)

## Rust

[`rust-toolchain.toml`](../rust-toolchain.toml) pins the toolchain (1.99.1 with
`rustfmt`, `clippy`, and the `wasm32-unknown-unknown` target). `rustup` installs
it on first use; to install it explicitly:

```sh
rustup toolchain install          # reads rust-toolchain.toml
cargo check --workspace
cargo test --workspace
```

## WASM

The `web` crate pins `wasm-bindgen` to an exact version, and `wasm-bindgen-cli`
must match it:

```sh
cargo install wasm-bindgen-cli --version 0.2.129 --locked
cargo build --target wasm32-unknown-unknown -p web
```

`cargo test --target wasm32-unknown-unknown -p web` runs the Rust/WASM
tests (revision-id parity and the WebGPU prewarm shim) in Node through
`wasm-bindgen-test-runner` (configured in [`.cargo/config.toml`](../.cargo/config.toml)).

When bumping `wasm-bindgen` in the root [`Cargo.toml`](../Cargo.toml) (together
with `wasm-bindgen-test`, `wasm-bindgen-futures`, `web-sys`, and `js-sys`, which
require it to match), update the CLI version in the same commit everywhere it is
pinned:

- this file (`docs/dev-setup.md`)
- [`.github/workflows/ci.yml`](../.github/workflows/ci.yml)
- [`site/scripts/release.mjs`](../site/scripts/release.mjs) (its header comment)
- [`.cargo/config.toml`](../.cargo/config.toml)
- [`AGENTS.md`](../AGENTS.md)
- [`.gstack/pregate.json`](../.gstack/pregate.json)

## SymPy referee

The symbolic referee ([`referee/`](../referee/README.md)) runs in its own
virtual environment:

```sh
uv venv referee/.venv --python 3.13
uv pip install --python referee/.venv/bin/python -r referee/requirements.txt
referee/.venv/bin/python -c "import sympy; print(sympy.__version__)"
referee/.venv/bin/python referee/catalogue/check_catalogue.py
referee/.venv/bin/python referee/sympy_referee.py --check
```

[`referee/requirements.txt`](../referee/requirements.txt) is a hashed lock
compiled from [`referee/requirements.in`](../referee/requirements.in). After
changing a pin there, recompile it:

```sh
cd referee && uv pip compile requirements.in --generate-hashes --python-version 3.13 -o requirements.txt
```

See [`referee/README.md`](../referee/README.md) for how the referee chain works
and when to regenerate fixtures.

## GPU tests

GPU tests and the validation ladder's GPU column run locally only
([decision D7 B](designs/warp-sim.md)), because GitHub-hosted runners have no
GPU. They are gated by `WARP_GPU_TESTS=1`; without it they return immediately,
and with it a missing adapter fails the run:

```sh
WARP_GPU_TESTS=1 cargo test -p render -p cli -p diff -p server -p web
```

Run these before merging any change to `crates/render`, `crates/metric/shaders`,
`crates/server`, `crates/web/src/ray_steps.rs` or the camera code. Without a GPU, `cargo test -p render` still validates the
assembled shaders and their buffer layouts with `naga`.

What the GPU suite covers:

- **Metric and integrator:** the WGSL metric against the f64 metric (relative
  `1e-5`); dispatch-budget and batch-size invariance; revision rules for
  mid-flight edits and live retraces; near-horizon cameras; zero failure-class
  rays across the live canvas's camera range.
- **Star sky:** verifying that the star sky changes no ray, that previews
  show the same stars as the full image at the same brightness and positions,
  and that wide-view corner stars stay pixel-sized.
- **Picture sky (`black-hole.html`):** every sky pixel shows the picture at its ray's exit
  direction for panoramas and mirrored photos (behind one black hole or two
  charged ones), batch boundaries and earlier revisions do not leak into new
  pixels, and the anisotropic mip-chain filter keeps the strip beside the
  shadow close to 64 rays per pixel without shimmering under half-pixel camera
  turns ([`crates/render/tests/gpu_sky_image.rs`](../crates/render/tests/gpu_sky_image.rs));
  the CLI renders picture skies and checks that the two built-in desert
  pictures still match today's desert renders
  ([`crates/cli/tests/sky_pictures.rs`](../crates/cli/tests/sky_pictures.rs)).
- **S4 environment and warp bubbles (`s4.html`):** ground, hull, plants, and sky tables
  against analytic answers and Rust terrain; lensed shadow rays finding the sun
  and staying blocked by the hull (`env_probe` in
  [`crates/render/src/environment/probe.rs`](../crates/render/src/environment/probe.rs));
  curved steps catching the hull's rim and trunks their chords miss; WGSL warp
  bubbles (including the heart-shaped bubble), step caps, and horizon rules
  against f64; extreme bubbles terminating every ray `SKY` or `TRAPPED` within
  2,000 steps; rays through bubble walls against the oracle
  ([`crates/render/tests/gpu_flat_slice.rs`](../crates/render/tests/gpu_flat_slice.rs));
  null and desert bubble scenes
  ([`crates/cli/tests/bubble_scenes.rs`](../crates/cli/tests/bubble_scenes.rs)).
- **Warp voyage and passing bubble (`voyage.html`):** cockpit Hamiltonian
  arc-length integration, dispatch-budget invariance, CMB/bloom/auto-exposure/vignette
  and star brightness stability, plus the outside camera (`VOYAGE_OUTSIDE`) at
  subluminal and superluminal speeds—including rays across and behind the Mach
  cone, moved-edge class-flip checking, dispatch-budget invariance and same-time
  determinism ([`crates/render/tests/gpu_flat_slice.rs`](../crates/render/tests/gpu_flat_slice.rs));
  the passing ship's direction against the CPU light trace
  ([`site/src/live/passing-light.ts`](../site/src/live/passing-light.ts), within
  0.05°), sky displacement against the f64 oracle across 0.5–20 c (99 % within
  0.006 px; largest error below 0.2 px up to 2 c, 0.5 px at 5 and 10 c, 1.5 px
  at 20 c), hull-hit momentum accuracy, light at rest beside a bubble at c, and
  track lights seen from inside bent space
  ([`crates/diff/tests/passing_ship.rs`](../crates/diff/tests/passing_ship.rs)).
- **Accretion disk (the Interstellar view):** the disk paints over rays that
  follow the same paths and end at the same state as without it (crossing rays
  finish classed `DISK`); the physical look makes the approaching side
  outshine the receding one while the film look keeps them even; a camera in
  the disk's plane sees both halves alike
  ([`crates/render/tests/gpu.rs`](../crates/render/tests/gpu.rs)).
- **Telescope view (`black-hole.html`):** angular scale and ring radii match
  an independent Schwarzschild light-bending calculation; the GPU Gaussian
  blur, peak normalisation, and `afmhot` colour scale match a separate `f64`
  CPU implementation; and relativistic beaming makes the approaching side
  brighter ([`crates/render/tests/gpu_telescope.rs`](../crates/render/tests/gpu_telescope.rs)).
- **Gravitational-wave lattice:** GPU colours and drawn dot positions against
  the f64 reference (`metric::binary_wave`), no sky tint from a camera in the
  orbital plane, and rays passing between small distant stand-in holes
  ([`crates/render/tests/gpu_lattice_wave.rs`](../crates/render/tests/gpu_lattice_wave.rs)).
- **Wormhole (`wormhole.html`):** the WGSL metric against the f64 one and images from
  both sides of the throat against the oracle's; rays handed on to the black
  hole beyond against an f64 trace of the two metrics, and its disk against the
  same hole's without a wormhole; no ray lost circling in the tunnel, and no
  edge that jumps or wanders while the camera flies; the black hole that
  becomes a wormhole on both sides of a = 2m, and its falling beacon against
  separately traced light
  ([`crates/render/tests/gpu_wormhole.rs`](../crates/render/tests/gpu_wormhole.rs)).
- **Debug layers and recorded rays:** each pixel of a layer in the colour of
  its own ray, the picture under it unchanged
  ([`crates/render/src/live.rs`](../crates/render/src/live.rs)); the ray
  recorded for a clicked pixel against the picture's own, across black-hole,
  desert, warp-bubble, voyage and wormhole scenes
  ([`crates/render/src/path.rs`](../crates/render/src/path.rs)); the step
  counts of the page "How it works" against the GPU's
  ([`crates/web/tests/ray_steps.rs`](../crates/web/tests/ray_steps.rs)).
- **Posters and CLI parity:** demo posters matching today's GPU stills, and the
  GPU image and CLI GPU probe dump against the oracle.

### Updating the validation page

The GPU test run also checks the evidence page
[`docs/validation.md`](validation.md) and fails if any measured number misses
its threshold. Add `WARP_SIM_UPDATE_DOCS=1` to rewrite its images, charts,
generated blocks, and HTML rendering ([`docs/validation.html`](validation.html)),
and commit them with the code they came from:

```sh
WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture
```

If any image in `docs/validation/images/` changed, also run
`cd site && npm run art -- thumbs` to update the site's card and menu stills
made from them (`site/tests/unit/art.test.ts` fails otherwise).

After editing only the prose of `docs/validation.md`, re-render the HTML without
a GPU (CI fails if the Markdown and HTML disagree):

```sh
WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_files
```

### CLI GPU column behaviour

The CLI renders its GPU column (`<stem>.gpu.png` and `<stem>.gpu.probes.json`)
on a hardware adapter only, up to 64 Mpx. A software adapter (`llvmpipe`,
`lavapipe`, `WARP`) is used only when `WARP_SIM_SOFTWARE_GPU=1` is set. A run
without a GPU column removes any stale GPU files left next to the PNG by an
earlier run.

## Site (the live component and the explainer pages)

[`site/`](../site/) is a Vite, React, and TypeScript project (decision D13:
Vitest and Playwright). It requires Node 24 and the matching `wasm-bindgen-cli`
version from [WASM](#wasm):

```sh
cd site
npm ci
npm run wasm                # build crates/web for wasm32 into src/wasm/
npm run typecheck
npm test                    # Vitest unit tests
npm run dev                 # dev server at http://localhost:5173/
npm run build               # static site into dist/, then the pages' prerender
npx playwright install chromium
npx playwright test         # browser tests without a GPU
```

- `npm test` (Vitest) covers the figure lifecycle and its labels (no WebGPU,
  a slow GPU), the slow-GPU detector, tile queue, the shared slider of the
  widget kit, black-hole controls, preview budget and photo sky (picture sizing,
  panorama detection, built-in scene assets, webcam start/stop and grid rules,
  overtaken choices and save capture), the Interstellar view's spin and look
  dials and the disk's inner edge (the prograde ISCO), S4 page walking
  camera, bubble dials, Lazar's lobes, corona and night mode, terrain fetch and
  off-main-thread Arizona worker lifecycle (cancellation, rollback and off-screen
  joins),
  the telescope view's scenes, orientation on the sky, stills and image credit,
  the two-black-holes demo's sliders, camera limits, presets and their
  stills, the warp voyage's flight modes, cockpit HUD, passing bubble's light
  trace, outside-view controls and map, the flowing-space lattice's river speed, flow phase, clamped ranges and
  presets (each checked by the WASM scene validator), the gravitational wave's
  wavelength, strain and pitch, its shrinking orbit, playback, and controls
  (checked by the WASM scene validator), the wormhole's flight, stops, shapes
  and map (its scenes too), the hole-to-wormhole page's rays, river, beacon,
  table and scenes, the how-it-works page's figures and animation stage, debug
  layers and clicked-ray camera framing, Rust/WASM revision-id and debug-layer
  parity, the pages' head tags, `sitemap.xml` and `llms.txt`, and the
  prerender's mount and hydration.
- `npx playwright test` (without a GPU) checks the built site: poster-first
  loading, WebGPU fallbacks, lazy activation, demo files, black-hole page layout, S4 page
  poster, the missing-terrain fallback, the menu on wide and narrow
  screens, the sky behind the pages and the home page's black hole, the old
  addresses' forwarding, the how-it-works page's figures and WASM-failure
  alerts, and each prerendered page's text and hydration.
- `npm run wasm -- --dev` builds faster without optimisations.
- `npm run release` packs the deployable site from a clean checkout, and
  `npm run check-release` tests it served by Caddy (Docker); CI runs both in
  the `site-release` job. See
  [Deploying the site](../README.md#deploying-the-site) in `README.md`.
- `WARP_SITE_URL=<url> npx playwright test` runs the browser tests against a
  server that is already running instead of `vite preview`;
  `npm run check-release` sets it.

See [Run the demos](../README.md#run-the-demos) in `README.md` for supported
browsers and demo controls.

### Posters and terrain assets

The validation scene files and oracle posters shown on the pages come directly
from [`docs/validation/`](validation/) (Vite's primary `publicDir`), keeping
them checked against the code (decision D18). The showcase's own scenes and GPU
posters live in [`site/public/demo/`](../site/public/demo/) (served at `/demo/`):
`cargo test -p web --test demo_files` checks that each poster matches its scene
file, and the GPU suite's
[`crates/cli/tests/demo_posters.rs`](../crates/cli/tests/demo_posters.rs) checks
it against today's shader on the adapter recorded in the poster. After
re-rendering any poster that has a small copy in
[`site/scripts/art.mjs`](../site/scripts/art.mjs), run
`cd site && npm run art -- thumbs` so the site's card and menu stills match
(`site/tests/unit/art.test.ts` fails otherwise).

After editing the black-hole scene or the star sky shader
([`crates/render/shaders/sky_stars.wgsl`](../crates/render/shaders/sky_stars.wgsl)),
re-render its poster:

```sh
cargo run --release -p cli -- render site/public/demo/black-hole.json -o target/demo/black-hole.png
cp target/demo/black-hole.gpu.png site/public/demo/black-hole.png
```

After editing the scenes with a picture sky or their shaders
([`sky_image.wgsl`](../crates/render/shaders/sky_image.wgsl),
[`sky_image_code.wgsl`](../crates/render/shaders/sky_image_code.wgsl)),
re-render their posters (the CLI reads the picture from `assets/` beside the
scene file):

```sh
for name in panorama photo; do
  cargo run --release -p cli -- render --gpu-only site/public/demo/photo-sky/$name.json -o target/demo/$name.png
  cp target/demo/$name.png site/public/demo/photo-sky/$name.png
done
```

The two pictures themselves are renders of the S4 page's desert. Changing the S4 page's
desert scene or its shaders can make them outdated
(`the_built_in_sky_pictures_are_the_projects_own_renders` in
[`crates/cli/tests/sky_pictures.rs`](../crates/cli/tests/sky_pictures.rs) fails
if they drift). This makes them
again, names each by its BLAKE3 hash and writes the name into its scene file;
then copy the names into `BUILT_IN` in
[`site/src/live/sky-photo.ts`](../site/src/live/sky-photo.ts) (a unit test
compares them) and re-render the posters as above:

```sh
WARP_SIM_UPDATE_DOCS=1 WARP_GPU_TESTS=1 cargo test -p cli --test sky_pictures
```

The close-up of the ring in the README (`docs/photo-sky/ring.png`) comes from
`WARP_SIM_UPDATE_DOCS=1 WARP_GPU_TESTS=1 cargo test -p render --test gpu_sky_image`.

After editing the Interstellar scene, the star sky shader or the accretion disk
([`crates/render/shaders/accretion_disk.wgsl`](../crates/render/shaders/accretion_disk.wgsl)),
re-render its poster:

```sh
cargo run --release -p cli -- render site/public/demo/interstellar.json -o target/demo/interstellar.png
cp target/demo/interstellar.gpu.png site/public/demo/interstellar.png
# The same view as physics says it (used for link previews and the favicon).
cargo run --release -p cli -- render site/public/demo/interstellar-physics.json -o target/demo/interstellar-physics.png
cp target/demo/interstellar-physics.gpu.png site/public/demo/interstellar-physics.png
```

The site's favicon is cut from that last still: a square of it, left of
centre so the disk's bright side shows. After rendering the still again,
cut the icons again too (`favicon.ico`, `icon-192.png` and
`apple-touch-icon.png` in `site/public/`; needs ImageMagick 7, `brew
install imagemagick`):

```sh
scripts/favicon.sh
```

The picture GitHub shows when someone shares a link to the repository
([`docs/social-preview/warp-sim.png`](social-preview/warp-sim.png)) is the same
scene at 2:1, with the hole moved to the right and the title from
[`title.svg`](social-preview/title.svg) laid over it. The title and the disk
stay 80 pixels inside the edges, the margin GitHub's template asks for. This
makes it again (needs ImageMagick 7, `brew install librsvg` and macOS's Avenir
Next font); then upload it by hand under Settings, Social preview, because
GitHub has no API for it:

```sh
cargo run --release -p cli -- render --gpu-only site/public/demo/interstellar-physics.json --width 2560 --height 1280 --fov 20 --camera-look-at=-6,0,0.2 -o target/demo/social-preview.png
rsvg-convert docs/social-preview/title.svg -o target/demo/social-preview-title.png
magick target/demo/social-preview.png -filter Lanczos -resize 1280x640 target/demo/social-preview-title.png -composite -strip -depth 8 PNG24:docs/social-preview/warp-sim.png
```

After editing the telescope view's scenes, the accretion disk
([`accretion_disk.wgsl`](../crates/render/shaders/accretion_disk.wgsl)) or the
blur and colour scale
([`post_telescope.wgsl`](../crates/render/shaders/post_telescope.wgsl)),
re-render its four stills. The numbers in the scene files match those of
[`site/src/live/telescope.ts`](../site/src/live/telescope.ts); a unit test
compares the two:

```sh
for name in m87 m87-sharp sgr-a sgr-a-sharp; do
  cargo run --release -p cli -- render --gpu-only site/public/demo/telescope-$name.json -o target/demo/telescope-$name.png
  cp target/demo/telescope-$name.png site/public/demo/telescope-$name.png
done
```

The published images beside them (`site/public/eht/`) are cut from ESO's files
by [`scripts/eht_images.py`](../scripts/eht_images.py), whose docstring says how;
`CREDITS.txt` there records their source and licence.

After editing a scene of the two-black-holes demo, the star sky shader, the
charged holes' metric
([`crates/metric/shaders/charged_holes.wgsl`](../crates/metric/shaders/charged_holes.wgsl))
or the shadow colours (`captor_color` in
[`crates/render/shaders/integrator.wgsl`](../crates/render/shaders/integrator.wgsl)),
re-render its poster and the stills of its presets:

```sh
for scene in two-black-holes two-black-holes/{as-the-eye-sees-it,along-the-line,shadows-in-shadows,nearly-one}; do
  cargo run --release -p cli -- render site/public/demo/$scene.json --gpu-only -o target/demo/$scene.png
  cp target/demo/$scene.png site/public/demo/$scene.png
done
```
After editing the flowing-space lattice's scene or its shader
([`crates/render/shaders/env_lattice.wgsl`](../crates/render/shaders/env_lattice.wgsl)),
re-render its poster:

```sh
cargo run --release -p cli -- render site/public/demo/lattice.json -o target/demo/lattice.png
cp target/demo/lattice.gpu.png site/public/demo/lattice.png
```

After editing a scene of the wormhole demo, its skies
([`env_wormhole.wgsl`](../crates/render/shaders/env_wormhole.wgsl)), the star
sky shader, the accretion disk's, the wormhole's metric (in
[`metric.wgsl`](../crates/metric/shaders/metric.wgsl)) or the places beyond it
([`crates/metric/src/destination.rs`](../crates/metric/src/destination.rs)),
re-render its stills:

```sh
for scene in site/public/demo/wormhole*.json; do
  cargo run --release -p cli -- render "$scene" --gpu-only -o "${scene%.json}.png"
done
rm -f site/public/demo/wormhole*.probes.json
```

The same goes for the stills of the hole-to-wormhole page, two of which also
change with the beacon's way
([`crates/metric/src/beacon.rs`](../crates/metric/src/beacon.rs)): use
`hole-to-wormhole*` instead of `wormhole*` in both commands. Its
`hole-to-wormhole-plain.png` is also the plain black hole that the page lays
over the live picture to compare, so its camera must stay the page's own
(`site/tests/unit/hole-to-wormhole.test.ts` checks it).

The gravitational-wave demo's three stills come from the same shader and
[`env_lattice_wave.wgsl`](../crates/render/shaders/env_lattice_wave.wgsl):

```sh
for name in gravitational-wave gravitational-wave-above gravitational-wave-inspiral; do
  cargo run --release -p cli -- render --gpu-only site/public/demo/$name.json -o target/demo/$name.png &&
    cp target/demo/$name.png site/public/demo/$name.png
done
```

After editing the warp-bubble scenes on `voyage.html`, the voyage shaders
([`env_voyage.wgsl`](../crates/render/shaders/env_voyage.wgsl),
[`env_voyage_outside.wgsl`](../crates/render/shaders/env_voyage_outside.wgsl),
[`post_voyage.wgsl`](../crates/render/shaders/post_voyage.wgsl)), the star sky
shader or the flat-slice bubble metric in
[`crates/metric/shaders/metric.wgsl`](../crates/metric/shaders/metric.wgsl),
re-render the cockpit poster `voyage.png` and the nine `voyage-outside-*` stills:

```sh
for scene in site/public/demo/voyage.json site/public/demo/voyage-outside-*.json; do
  cargo run --release -p cli -- render "$scene" --gpu-only -o "${scene%.json}.png"
done
rm -f site/public/demo/voyage.probes.json site/public/demo/voyage-outside-*.probes.json
(cd site && npm run art -- thumbs) # the site's cards and menu show the poster
```

What crawlers read without running the pages' JavaScript lives beside the
icons in `site/public/`: `robots.txt`, `sitemap.xml` and
[`llms.txt`](https://llmstxt.org/) (the site summarised for language
models), plus each page's description, canonical URL and link-preview tags
in its `<head>`. A new page needs all of them;
`site/tests/unit/seo.test.ts` fails until it has them. It also needs its entry
in [`site/src/siteMap.ts`](../site/src/siteMap.ts), which the menu, the home
page's cards and the card at the end of each page are made from
(`site/tests/unit/site-header.test.tsx`).

The site's own pictures are renderings and stills of this project too: the
night sky with the black hole behind the pages
([`site/art/background.json`](../site/art/background.json); in windows up to
2560 × 1440 px the page covers the hole everywhere but on the home page, while
in windows narrower than 1280 px no page has the sky behind it and only the
home page shows a crop of the same rendering, `hero.webp`), and the small
stills of the menu and the cards (`THUMBS` in
[`site/scripts/art.mjs`](../site/scripts/art.mjs)). The hole's place in the sky
is set by the camera in `site/art/background.json`; moving it means changing
the crop in `site/scripts/art.mjs`,
[`site/src/page.css`](../site/src/page.css),
[`site/src/landing.css`](../site/src/landing.css) and the test "the sky behind
the pages shows its black hole on the home page only" in
[`site/tests/e2e/fallback.spec.ts`](../site/tests/e2e/fallback.spec.ts) too.
Most of those small stills are scaled down from the demos' posters, and four
come from elsewhere in `docs/`: `rays` from
[`docs/debug-view/rays.jpg`](debug-view/rays.jpg), and `formulas`,
`validation` and `editor` from
[`docs/validation/images/`](validation/images/) (`black-hole-gpu.png`,
`black-hole-heatmap.png` and `black-hole-frequency.png`).

After regenerating the validation page, the debug-view screenshots or any demo
poster whose image changed, make the small stills again (needs `cwebp`,
`brew install webp`):

```sh
cd site
npm run art              # everything; renders the sky on the GPU
npm run art -- thumbs    # the small stills only
```

`site/tests/unit/art.test.ts` fails when any source recorded in
[`site/art/manifest.json`](../site/art/manifest.json) has changed since. The
background and its crop have no test against the renderer itself, so
after a change to how that scene looks, run `cd site && npm run art` by hand.

The build also writes each page's first render into its HTML
([`site/scripts/prerender.mjs`](../site/scripts/prerender.mjs), run by
`npm run build` and the release), so its text is there without JavaScript,
and React hydrates it in the browser
([`site/src/mount.tsx`](../site/src/mount.tsx)). A component's first render
must therefore not read the browser (`navigator.gpu`, `matchMedia`,
`location`): read it with `useBrowserValue`
([`site/src/hydration.ts`](../site/src/hydration.ts)), which gives
hydration the prerendered value and the browser's from the next render.
`site/tests/e2e/prerender.spec.ts` fails on a hydration mismatch, with and
without WebGPU. The editor is not prerendered.

After editing the S4 scene, its terrain, the desert shaders
([`env_desert.wgsl`](../crates/render/shaders/env_desert.wgsl),
[`plant_bake.wgsl`](../crates/render/shaders/plant_bake.wgsl),
[`atmosphere.wgsl`](../crates/render/shaders/atmosphere.wgsl),
[`atmosphere_luts.wgsl`](../crates/render/shaders/atmosphere_luts.wgsl)), or the
flat-slice bubble metric in
[`crates/metric/shaders/metric.wgsl`](../crates/metric/shaders/metric.wgsl),
re-render its poster (the CLI reads height assets from `assets/` beside the
scene file):

```sh
cargo run --release -p cli -- render site/public/demo/s4/papoose.json -o target/demo/s4/papoose.png
cp target/demo/s4/papoose.gpu.png site/public/demo/s4/papoose.png
```

The Papoose terrain assets are fetched by
[`scripts/fetch_papoose_terrain.py`](../scripts/fetch_papoose_terrain.py)
(Python with NumPy); its docstring lists the steps to update the site with a
fresh fetch.

### Live WebGPU browser tests

The WebGPU end-to-end tests run locally only (decision D7 B) in Google Chrome,
which Playwright drives via `channel: 'chrome'`:

```sh
WARP_GPU_TESTS=1 npx playwright test
```

What they verify:

- **Core live canvas:** the black-hole scene renders pixel-for-pixel against the
  oracle still; only one canvas is live at a time; device-lost fallback and
  **Retry** recover cleanly; the page stays responsive while full-HD and 4K
  frames trace.
- **Black hole (`black-hole.html`):** every view change creates a new revision; identical cameras
  produce identical frames; dragging keeps the page painting with more than 45
  new pictures per second.
- **Photo sky (`black-hole.html`):** choosing, dropping or filming a picture (using
  Chrome's simulated camera) replaces the sky while making no network request
  and writing nothing to browser storage; panorama detection and its manual
  switch, **Save picture**, and the webcam's stop rules (page hidden, another
  sky, whole figure out of view, and staying on without reading frames behind
  the numbered grid or when only the picture scrolls away)
  ([`site/tests/e2e/photo-sky.spec.ts`](../site/tests/e2e/photo-sky.spec.ts)).
- **Interstellar view:** the disk renders live; the look switch sits first under the
  picture; switching to physics and moving the spin each create a new revision
  with a new picture, and the film's spin and look give back the first frame
  byte for byte.
- **Warp voyage (`voyage.html`):** the cockpit renders live, opens the rear
  superluminal horizon at 2 c, and switches to the Special Relativity rocket;
  switching **Viewpoint** to **Outside (passing bubble)** hides the cockpit HUD,
  renders cleanly, produces identical frames when scrubbing back to the same
  scene time, drags the ship through time under the pointer, centres it with
  **Follows the ship**, switches to subluminal speeds, and restores the cockpit
  view and HUD intact on return.
- **S4 hover test (`s4.html`):** the desert renders live on its terrain; every preset, site switch,
  and hangar-door toggle creates a new revision while identical views match byte
  for byte; switching to Arizona builds its terrain off the main thread with no
  frame longer than 50 ms (and recovers cleanly from a failed worker fetch);
  looking along the ground keeps frames under 50 ms at Min FPS 30
  (at least 27 new pictures per second); a superluminal flow renders black
  without stalling the page and pushes cameras standing in it outside the flow;
  Lazar's Omicron, Delta, and Heart presets, night sky, and corona each render
  as distinct revisions (with Omicron's horizon black under the craft) with no
  frame longer than 50 ms.
- **Telescope view (`black-hole.html`):** the comparison figure renders live
  once scrolled into view; removing the blur leaves far more of the frame
  black; and changing the viewing angle or switching black holes each creates a
  new revision that renders.
- **Two black holes:** the pair renders live; moving the holes, every preset,
  the uncoloured picture and **Flat space** each create a new revision that
  renders without falling back.
- **Flowing-space lattice:** the lattice renders live; switching to **Flow
  along edges** and toggling **Flat space (no gravity)** each create a new
  revision that renders without falling back.
- **Gravitational wave:** the wave renders live; moving the holes apart
  creates a new revision, and a shrinking orbit plays to its stop at 6 M
  without falling back.
- **Wormhole:** the flight plays through the throat to the far side; the look
  back from there, the Ellis wormhole, and the arrivals at the black hole and
  the gas giant each render as a new revision without falling back.
- **Hole to wormhole:** the disc is black at a = 2m and full of sky at 2.01m;
  pointing at a pixel follows its light without a new picture; the beacon and
  the comparison render without falling back.
- **Debug layers and light rays:** `?debug=ending` across all live figures;
  switching and fading layers while leaving the underlying picture unchanged;
  clicking pixels around the black hole and dragging to view the bent rays from
  the side; drawing rays alone with outlines outside a superluminal warp bubble
  where no camera can stand; and, with `WARP_SIM_UPDATE_DOCS=1`, regenerating
  the documentation screenshots in [`docs/debug-view/`](debug-view/) (run
  `cd site && npm run art -- thumbs` if `rays.jpg` changed).
- **Prerendered pages:** each page but the editor hydrates its prerendered
  HTML without a mismatch while WebGPU is present.

## Releases

Pushing a version tag publishes the `warp-sim` CLI as a GitHub Release via
[`.github/workflows/release.yml`](../.github/workflows/release.yml):

1. Bump the root [`VERSION`](../VERSION) file (e.g. `v0.2.0`) and `version`
   under `[workspace.package]` in the root [`Cargo.toml`](../Cargo.toml)
   (`0.2.0`) together. The CLI takes its version from `Cargo.toml`.
   Run `cargo check --workspace` to update `Cargo.lock`. The evidence
   fingerprint includes `Cargo.lock` (decision D18), so commit the bump and
   lockfile, then [regenerate the evidence page](#updating-the-validation-page)
   and commit it too.
2. Once on `main`, create and push an annotated tag matching `VERSION`.
   Replace `vX.Y.Z` with that file's contents.

   ```sh
   git tag -a vX.Y.Z -m "warp-sim vX.Y.Z"
   git push origin vX.Y.Z
   ```

The workflow builds binaries for macOS (Apple silicon), Linux (x86-64, on the
oldest hosted Ubuntu for glibc 2.35), and Windows (x86-64, static C runtime).
On each platform it checks `--version` against the tag, validates and renders
[`fixtures/scenes/schwarzschild-tiny.json`](../fixtures/scenes/schwarzschild-tiny.json),
and packs the binary with `README.md`, both licences, and the third-party
notices. It publishes the archives with `SHA256SUMS` and release notes stating
that the binaries are unsigned (macOS notarisation is tracked in
[`TODOS.md`](../TODOS.md)).

- A tag with a suffix (e.g. `v0.2.0-rc.1`) is published as a pre-release.
- A pull request modifying the workflow, or a manual run
  (**Actions → Release → Run workflow**), builds and tests the archives without
  publishing.

### Third-party notices

Third-party notices are generated by `cargo-about`, configured in
[`crates/cli/about.toml`](../crates/cli/about.toml) (accepted licences) and
[`crates/cli/about.hbs`](../crates/cli/about.hbs) (output template). CI runs
this check and fails if any dependency uses a licence outside the accepted list:

```sh
cargo install cargo-about --version 0.9.2 --features cli --locked
cargo about generate --locked --fail -m crates/cli/Cargo.toml \
  -c crates/cli/about.toml crates/cli/about.hbs -o /dev/null
```

## Gyoto (one-time, for the probe-ray fixture)

Gyoto is GPL-licensed and never linked; it is built once outside the repository
to generate [`fixtures/gyoto/`](../fixtures/gyoto/README.md). See
[`fixtures/gyoto/BUILD.md`](../fixtures/gyoto/BUILD.md) for the exact build
steps.
