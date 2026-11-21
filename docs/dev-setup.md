# Developer setup

Everything below was run on macOS (Apple Silicon); Linux differs only in the
package manager.

## Rust

`rust-toolchain.toml` pins the toolchain (1.99.1 with rustfmt, clippy and the
`wasm32-unknown-unknown` target). rustup installs it on first use; to do it
explicitly:

```sh
rustup toolchain install          # reads rust-toolchain.toml
cargo check --workspace
cargo test --workspace
```

## WASM

The `web` crate pins `wasm-bindgen` to an exact version, and the CLI must
match it:

```sh
cargo install wasm-bindgen-cli --version 0.2.129 --locked
cargo build --target wasm32-unknown-unknown -p web
```

`cargo test --target wasm32-unknown-unknown -p web` runs the Rust/WASM
revision-id parity test in Node through `wasm-bindgen-test-runner`
(`.cargo/config.toml`).

When bumping `wasm-bindgen` (root `Cargo.toml`, together with
`wasm-bindgen-test`, and `wasm-bindgen-futures`, `web-sys` and `js-sys`,
which require it exactly), bump the CLI version in the same commit
everywhere it is named: this file, `.github/workflows/ci.yml`,
`.cargo/config.toml`, `AGENTS.md` and `.gstack/pregate.json`.

## SymPy referee

The symbolic referee (`referee/`) runs in its own virtual environment:

```sh
uv venv referee/.venv --python 3.13
uv pip install --python referee/.venv/bin/python -r referee/requirements.txt
referee/.venv/bin/python -c "import sympy; print(sympy.__version__)"
referee/.venv/bin/python referee/sympy_referee.py --check
```

`referee/requirements.txt` is a hashed lock compiled from
`referee/requirements.in`; after changing a pin there, recompile it:

```sh
cd referee && uv pip compile requirements.in --generate-hashes --python-version 3.13 -o requirements.txt
```

How the referee chain works and when to regenerate fixtures: `referee/README.md`.

## GPU tests

GPU tests and the validation ladder's GPU column run locally only (decision
D7 B): GitHub-hosted runners have no GPU. They are gated by
`WARP_GPU_TESTS=1`; without it they return at once, and with it a missing
adapter fails the run:

```sh
WARP_GPU_TESTS=1 cargo test -p render -p cli -p diff
```

They check the WGSL metric module against the f64 metric (relative 1e-5),
that neither the dispatch budget nor the batch size changes any ray, the
revision rules of an edit mid-flight and of a live view's retrace,
near-horizon cameras, that no ray ends in a failure class anywhere in the
live canvas's camera range, that the star sky changes no ray and a preview
shows the same stars as the full image, as bright and in the same places,
Demo 6's ground, hull, plants and sky tables against analytic answers and
the Rust terrain, and shadow rays that find the sun through a lens and stay
blocked by the hull (`env_probe`, `crates/render/src/environment/probe.rs`),
curved steps that find the hull's rim and a trunk their chords miss, the
WGSL warp bubbles (the heart-shaped one too), their step caps and their
horizon rule against f64, the extreme bubbles
ending every ray SKY or TRAPPED within 2,000 steps from near and far, rays
through bubble walls against the oracle
(`crates/render/tests/gpu_flat_slice.rs`), the null bubble and bubbles
around the craft in the desert (`crates/cli/tests/bubble_scenes.rs`), that
the demo posters are today's GPU stills, and the GPU image and the CLI's
GPU probe dump against the oracle. Run them before
merging any change to `crates/render`, `crates/metric/shaders` or the
camera code. Without a GPU, `cargo test -p render` still validates the
assembled shaders and their buffer layouts with naga.

The same run measures the evidence page [`docs/validation.md`](validation.md)
and fails if a number misses its line; adding `WARP_SIM_UPDATE_DOCS=1`
rewrites the page's images, charts and generated blocks and its HTML
rendering `docs/validation.html` (commit them with the code they come from).
After editing only the page's prose, `WARP_SIM_UPDATE_DOCS=1 cargo test -p
diff --test validation_files` re-renders the HTML without a GPU; CI fails
when the two disagree.

The CLI renders its GPU column (`<stem>.gpu.png` and `<stem>.gpu.probes.json`)
on a hardware adapter only, up to 64 Mpx; a software adapter (llvmpipe,
lavapipe, WARP) is used only with `WARP_SIM_SOFTWARE_GPU=1`. A run without a
GPU column removes the GPU files an earlier run left next to the PNG.

## Site (the live component and the explainer pages)

`site/` is a Vite, React and TypeScript project (decision D13: vitest and
Playwright). It needs Node 24 and the same wasm-bindgen-cli as above:

```sh
cd site
npm ci
npm run wasm          # the web crate for wasm32, through wasm-bindgen, into src/wasm/
npm run typecheck
npm test              # vitest: the figure's lifecycle, the tile queue, Demo 1's controls and preview budget, Demo 6's walking camera, bubble dials, Lazar's lobes, corona and night, and terrain fetch, Rust/WASM id parity
npm run dev           # http://localhost:5173/
npm run build         # dist/, the static site
npx playwright install chromium
npx playwright test   # the built site without a GPU: poster first, fallbacks, lazy activation, the demo files, Demo 1's layout, Demo 6's poster and its "terrain missing" fallback
```

How to use the demos once `npm run dev` runs (browsers, controls): the
README's "Run the demos". `npm run wasm -- --dev` builds faster and
unoptimised. The scene files and
posters the pages show are the evidence page's (`docs/validation/` is the
site's public directory), so they stay checked against the code (D18). The
showcase's scenes and their posters are the site's own, in `site/public/demo/`
(served at `demo/`); a poster there is the GPU column's still of its scene
file, which `cargo test -p web --test demo_files` checks, and of today's
shader, which the GPU lane's `crates/cli/tests/demo_posters.rs` checks on the
adapter the poster records. After editing a demo scene or the star sky's
shader (`sky_stars.wgsl`), render its poster again:

```sh
cargo run --release -p cli -- render site/public/demo/black-hole.json -o target/demo/black-hole.png
cp target/demo/black-hole.gpu.png site/public/demo/black-hole.png
```

Demo 6's poster is rendered the same way from `site/public/demo/s4/papoose.json`,
after editing that scene or its terrain, the desert's shaders (`env_desert.wgsl`,
`atmosphere.wgsl`, `atmosphere_luts.wgsl`) or the warp bubble's metric (the
flat slice in `crates/metric/shaders/metric.wgsl`); the CLI reads the
height assets from `assets/` beside the scene file:

```sh
cargo run --release -p cli -- render site/public/demo/s4/papoose.json -o target/demo/s4/papoose.png
cp target/demo/s4/papoose.gpu.png site/public/demo/s4/papoose.png
```

The terrain comes from `scripts/fetch_papoose_terrain.py` (Python with
numpy); its docstring lists the steps that put a new fetch on the site.

The WebGPU cases run locally only (decision D7 B), in Google Chrome, which
Playwright drives with `channel: 'chrome'`:

```sh
WARP_GPU_TESTS=1 npx playwright test
```

They check that the live canvas renders the black-hole scene to the oracle's
still pixel for pixel, that one canvas is live at a time, the device-lost
fallback and its Retry, that the page keeps painting while a full-HD and
a 4K frame render (the batch size and dispatch budget on the browser), and,
for Demo 1, that every change of the view is a new revision, the same camera
gives the same frame, and the page keeps painting while the reader drags,
with more than 45 new pictures a second. For Demo 6 they check that the
desert renders live on its terrain, that every preset, the other site and
the open hangar door are new revisions while the same view gives the same
frame byte for byte, that the page keeps painting (no frame longer than
50 ms) while the reader looks along the ground, with Min FPS at its
starting 30 and at least 27 new pictures a second, that a flow past the
horizon renders black without stalling the page, that a camera
standing in that flow is moved out of it, and that Lazar's Omicron, Delta
and Heart, the night and the corona each render live as a revision of
their own (Omicron's horizon black under the craft) with no frame longer
than 50 ms.

## Releases

A version tag publishes the `warp-sim` CLI as a GitHub Release
(`.github/workflows/release.yml`):

1. Set `version` in the root `Cargo.toml` (`[workspace.package]`) and run
   `cargo check --workspace`, which updates `Cargo.lock`. `Cargo.lock` is
   part of the evidence fingerprint (D18), so after committing the bump,
   regenerate the evidence page (GPU tests above) and commit it too.
2. Once that is on `main`, tag the commit and push the tag:

   ```sh
   git tag -a v0.1.0 -m "warp-sim 0.1.0"
   git push origin v0.1.0
   ```

The workflow builds the binary for macOS (Apple silicon), Linux (x86-64, on
the oldest hosted Ubuntu for glibc 2.35) and Windows (x86-64, static C
runtime). On each platform it checks that the binary reports the tag's
version, validates and renders `fixtures/scenes/schwarzschild-tiny.json`, and
packs the binary with the README, both licences and the third-party notices.
It then publishes the archives with `SHA256SUMS` and release notes saying the
binaries are unsigned (macOS notarisation is a TODO). A tag with a suffix
(`v0.2.0-rc.1`) is published as a pre-release. A pull request that changes
the workflow, or a manual run (Actions → Release → Run workflow), builds and
tests the archives without publishing them.

The third-party notices come from cargo-about, configured in
`crates/cli/about.toml` (accepted licences) and `crates/cli/about.hbs` (the
text file). CI runs the same check, which fails on a dependency under a
licence the list does not accept:

```sh
cargo install cargo-about --version 0.9.2 --features cli --locked
cargo about generate --locked --fail -m crates/cli/Cargo.toml \
  -c crates/cli/about.toml crates/cli/about.hbs -o /dev/null
```

## Gyoto (one-time, for the probe-ray fixture)

Gyoto is GPL and never linked; it is built once, outside the repository, to
generate `fixtures/gyoto/`. Build steps: `fixtures/gyoto/BUILD.md`.
