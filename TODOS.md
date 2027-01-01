# TODOS

## Roadmap

The larger open pieces of the design ([`docs/designs/warp-sim.md`](docs/designs/warp-sim.md)). Each ships as its own pull request or several.

### Finish the accretion disk (rest of T15)

**What:** Anti-aliasing that refines while the camera rests on the accretion-disk view.

**Why:** One ray per pixel aliases the thin lensed images of the disk (especially the photon-ring sub-image and grazing outer edges) where a pixel is wider than the streak.

**Context:** Shipped 2026-12-16: the disk entity (`black_hole.disk`), the blackbody at the observed temperature g·T and the film look (decision R17, the Interstellar figure opens in the film look). Shipped 2026-12-31 (`feat/oracle-disk-validation`): `TerminationClass::Disk` (code 13) in both integrators (`crates/geodesic`, `crates/oracle`, `crates/render/shaders/integrator.wgsl`), the analytic Schwarzschild disk crossing-radius referee on probe rays, and the `accretion-disk` gallery scene on `docs/validation.md`. Remaining: resting-camera anti-aliasing refinement; the thin-disk isoradials of [Luminet 1979](https://inspirehep.net/literature/1730378) (Astronomy & Astrophysics 75, 228; INSPIRE lists no DOI) remain a follow-up row, not a gate.

**Effort:** S
**Priority:** P2
**Depends on:** None.

### Fit a metric to a witness account (milestone 3)

**What:** The observation targets T1 to T5, the `fit` crate with gradient-free search (CMA-ES or Nelder-Mead over entity parameters), the routing shell as a scene entity, a predicted second viewpoint, and an explainer page for the Lazar case.

**Why:** This is the project's inverse question: which geometry, if any, reproduces what was seen, and what would it cost?

**Context:** The design's "Observation target model", "Routing shell" and decision D11 A (how a routing shell is certified). `crates/fit` is a placeholder. Done when target T1 (hidden from below, visible from one hull radius aside) either returns a candidate family with its cost and a predicted second viewpoint, or reports every searched family (shift, lapse, routing shell) as exhausted with its best residual. The f64 oracle re-scores every candidate before it is shown. Starts from the desert, hull and bubble of "The S4 hover test" (`s4.html`). Two notes from milestone 2's review: reverse-mode differentiation (`crates/metric-compiler/src/ad.rs`) does not guard `Select` branches, and sampled bricks at a domain's edge need one-sided halos (`crates/metric/src/sampled.rs`).

**Effort:** XL
**Priority:** P2
**Depends on:** None.

### Validate the warp and wormhole previews (milestone 4)

**What:** Rows on the validation page, and an oracle still and heatmap for each scene, so they can leave "preview".

**Why:** They pass SymPy and spot checks, not the validation ladder.

**Context:** Two targets already have oracle unit tests: `crates/oracle/tests/tiles.rs` checks Clark, Hiscock and Larson's axial frequency shifts ([arXiv:gr-qc/9907019](https://arxiv.org/abs/gr-qc/9907019)) and `crates/oracle/tests/wormhole.rs` checks Tsukamoto's Ellis deflection ([arXiv:1607.01120](https://arxiv.org/abs/1607.01120)). Validation-page targets: Alcubierre horizon angles within 1° of Müller and Weiskopf ([arXiv:1107.5650](https://arxiv.org/abs/1107.5650)); the bridge view's redshift within a relative 1e-4 of Clark, Hiscock and Larson ([arXiv:gr-qc/9907019](https://arxiv.org/abs/gr-qc/9907019)); Ellis deflection within 1e-6 of Tsukamoto ([arXiv:1607.01120](https://arxiv.org/abs/1607.01120)); and the Interstellar wormhole against the figures of James et al. 2015 ([arXiv:1502.03809](https://arxiv.org/abs/1502.03809)) within the 0.5 px line of decision D17 (what "within 0.5 px" measures).

**Effort:** L
**Priority:** P3
**Depends on:** None.

### Warp scenes that change while light crosses them (milestone 4)

**What:** The time-dependent reconstruction proof, Berger-Oliger time levels, a bubble ramping up, the Van Den Broeck pocket with an orb-to-craft scene (`flux_concentration`, `neck_radiance`, `apparent_angular_size`), and further labelled non-GR layers.

**Why:** Today's scenes take the metric as constant during a ray's flight; these cannot.

**Context:** The design's "Sampled backend", relativistic mode and proof gates. The proof comes first: a time-dependent analytic field with unequal time levels and coarse-fine crossings must converge as the static one did (`crates/diff/tests/sampled_proof.rs`).

**Effort:** XL
**Priority:** P3
**Depends on:** None.

### Evolved spacetimes and mergers (milestone 5)

**What:** Ingest numerical-relativity output (NRPy 2 first, then AthenaK or the Einstein Toolkit), a black-hole merger scene, and a warp bubble escaping between two rotating holes.

**Why:** Two holes that really merge have no closed-form metric.

**Context:** The design's "Validation referees", numerical-relativity producers, and `docs/research/integration-matrix-solvers-and-oracles.md`. Done when a head-on binary from NRPy reproduces its own horizon area and waveform along rendered rays, a merger renders with its invalid zones visible, and the escape scene reports escape class, constraint residual and exotic budget together.

**Effort:** XL
**Priority:** P3
**Depends on:** Warp scenes that change while light crosses them.

### Remaining planned diagnostics, editor painting, benchmark rows and gallery picker

**What:** Five planned features that were never built and have no separate entry yet: quantum-plausibility Mode B ("engineered quantum vacuum", opt-in with field content as a parameter: worldline and null-contracted quantum inequalities, the smeared null energy condition and the quantum-interest ledger; the source-gap meter against Casimir energy already ships in Mode A); the Unruh wall-temperature overlay; a painted (free-form) curvature field in the editor (sculpted as ADM primitives and validity-checked per cell); the moving-bubble row of the direct-versus-sampled benchmark; and the live demo-gallery picker on the front page (task T19, letting readers select and run demo scenes directly on `index.html`).

**Why:** All five are part of the design in [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md) (premises 4 and 6, `layers`, "Product surface: explainer pages", and the editor entity library) and are not covered by the milestone entries above.

**Context:** `crates/layers/src/plausibility.rs` already defines an unused `PlausibilityMode::ModeBEngineeredVacuum` variant, with formulas and sources in [`docs/research/quantum-limits-on-spacetime-engineering.md`](docs/research/quantum-limits-on-spacetime-engineering.md). `crates/layers/src/overlays.rs` currently provides a local horizon-temperature proxy rather than an Unruh wall-temperature overlay. Free-form painted fields must be stored as ADM primitives in the sampled brick grid (`crates/metric/src/sampled.rs`), never as interpolated metric components, so reconstruction keeps Lorentzian signature. The moving-bubble benchmark row belongs to milestone 4, complementing the static Schwarzschild and Kerr benchmark rows recorded in [`docs/engine.md`](docs/engine.md). The front page (`site/src/main.tsx`) currently renders a hero picture and static topic cards linking to each demo page; the live gallery picker also builds on the per-scene `OrbitView` changes tracked under "Site" ("OrbitView for any scene (the demo gallery, T19)").

**Effort:** L
**Priority:** P3
**Depends on:** Warp scenes that change while light crosses them (for the moving-bubble benchmark row and milestone-4 overlays); "OrbitView for any scene (the demo gallery, T19)" under Site (for the live gallery picker).

### Open design questions

**What:** Questions to answer when the work that needs them starts.

- **Lazar configurations.** Which to encode first for the fit, since the 1989, 1991 and 2019 accounts contradict each other? Which class of geometry, if any, shows sky where the hull is? That is routing around the hull, not lensing by a positive or negative mass.
- **Target values.** T1's edge recovery is provisionally one hull radius aside; the 1989 account gives no value. T2 provisionally wants the hull more than 0.8 visible beyond one hull radius. T5 assumes constant velocity.
- **Shots to compare with.** Which shots in the documentary "S4: The Bob Lazar Story" (2026) show a place whose camera and witness positions are known? A fit needs both, and "The S4 hover test" (`s4.html`) already has the site.
- **The f32 acceptance line.** 0.5 px outside the critical mask is provisional; very narrow views still miss it (decision D17, what "within 0.5 px" measures).
- **A photo star map.** A public-domain or CC BY all-sky panorama for the showcase sky, with its licence recorded. A picture sky can already show one.
- **Hull models.** Which original meshes to make for a saucer, a tic-tac and a starship.
- **Moving between media without a splash.** Three competing explanations, none assumed: (H1) a pocket that is tiny outside and large inside, so the medium hardly meets it; (H2) matter routed around the hull, noting that a plain Alcubierre bubble sweeps matter up in front of it instead (McMonigal, Lewis & O'Byrne 2012, [arXiv:1202.5708](https://arxiv.org/abs/1202.5708)); (H3) only the lensed image crosses the surface. When do test particles stop being enough, so that a hydrodynamics layer is needed?
- **Orbs that grow into craft.** (H4) A pocket whose opening neck concentrates ambient light, or lets the inside's heat out; warming of the air near it needs hydrodynamics. (H5) A cross-section of something with more dimensions: the tool has no physics for this and could only show a surface that changes with time, labelled as such.
- **Sources with worldlines.** Three tiers are proposed: prescribed (a formula per source, with the constraint residual shown), superposed with true trajectories, and evolved by an external solver. The fit would then search over sources rather than raw metrics.
- **Later, if asked for:** modelled infrared and phone cameras, a differentiable fit, a render server for several users.

**Why:** They were open in the design document and depend on work that has not started.

**Context:** Carried over from [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md) when the design document was trimmed to what the code builds on; each question belongs to the corresponding Roadmap item above.

**Effort:** S each
**Priority:** P3
**Depends on:** The entries above.

## Infrastructure

### Move the GPU column of the validation ladder into CI on Mesa lavapipe

**What:** A Linux CI job with mesa-vulkan-drivers that runs the wgpu tests and the diff ladder's GPU column at reduced resolution, recording a "software adapter" row in the error atlas.

**Why:** GPU tests are local-only by decision D7 B (plan-eng-review, 2026-10-18); the committed posters plus the fingerprint check are the only automated guard. This is the recorded upgrade path.

**Context:** See docs/designs/warp-sim.md, "Distribution and CI" and decision D7 B. Trigger: a second contributor joins, or a shader regression reaches a published page. Start from the existing ci.yml; lavapipe f32 results differ from real GPUs, so they get their own atlas row and never replace the Metal row.

**Effort:** M
**Priority:** P2
**Depends on:** The milestone-1 diff harness and atlas rows existing.

### Measure the validation page's render times again on a quiet machine

**What:** Regenerate `docs/validation.md` with nothing else running, so its render times are current, and remove the sentence below the speed table that says they were measured for v0.8.0.

**Why:** Other projects' test runs kept the machine busy when the page was regenerated for v0.9.0, v1.0.0 and v1.0.1: the times came out up to 5 times too slow. The v0.8.0 times were kept across those releases and across the per-pixel star-disc change (which alters only star skies and leaves the numbered-grid validation stills identical).

**Context:** `WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page` from a clean, committed tree takes about 6 minutes. The times are the `oracle_seconds` and `gpu_seconds` fields of `docs/validation/data.json`. A full-HD frame should take about 51 ms on an Apple M5 Pro.

**Effort:** S
**Priority:** P2
**Depends on:** An idle Mac.

### Sign and notarise the macOS release binary

**What:** Developer ID signing (hardened runtime, secure timestamp) and notarisation of the `aarch64-apple-darwin` binary in the release job, so Gatekeeper runs a browser download without a workaround.

**Why:** Gatekeeper blocks a quarantined, unsigned CLI binary; a podcast host should not need a support call to run a render. The release notes and README explain the workaround (`xattr -d com.apple.quarantine`, or System Settings → Privacy & Security → Open Anyway; since macOS 15, right-click → Open no longer bypasses Gatekeeper).

**Context:** `.github/workflows/release.yml`, build job on `macos-15`. Needs a paid Apple Developer account, a Developer ID Application certificate and notarytool credentials in CI secrets; `codesign --options runtime --timestamp`, then `xcrun notarytool submit --wait`. A bare Mach-O binary cannot carry a stapled ticket, so Gatekeeper checks it online at first run unless it ships in a signed `.pkg`. Windows Authenticode signing (SmartScreen) is the same kind of work.

**Effort:** M
**Priority:** P3
**Depends on:** A paid Apple Developer account.

## Oracle

### Sparse-probe-first rendering for the browser oracle (milestone 2)

**What:** The in-browser f64 oracle renders every 8th pixel first, then fills in, so a 1 Mpx still shows structure within seconds instead of tens of seconds.

**Why:** A 1 Mpx f64 still at 1e-12 tolerance takes roughly 4e11 flops (estimated), tens of seconds across 8 workers, so without a coarse first pass the user waits with no preview.

**Context:** The oracle is a pure tile function (decision C3); the scheduling lives in the `web` worker driver (decision D5 A: independent instances, postMessage tiles). Add a probe pass before the tile pass; the diff heatmap can display from probes immediately.

**Effort:** M
**Priority:** P3
**Depends on:** D3: oracle in web workers (milestone 2).

### Probe records at extreme camera times

**What:** Keep `final_position[0]` consistent with `travel_time` when the camera time is huge: report it relative to the camera time, or bound `camera.time` in the validator.

**Why:** Codex adversarial review at /ship (2026-10-19): with `camera.time = 1e300` a sky crossing's elapsed time is below one ULP of the start, so the record shows no change in coordinate time beside a positive travel time.

**Context:** `crates/geodesic/src/integrate.rs` reconstructs x^0 as t0 + elapsed; `Trace::elapsed` already keeps full precision.

**Effort:** S
**Priority:** P3
**Depends on:** None.

## CLI

### Resource limits for renders of untrusted scenes

**What:** Caps on what one scene can ask for: image area (today 16384 × 16384 per side, about 268 M rays and a 1 GiB RGBA buffer), `oracle.max_steps` (unbounded up to u32::MAX) and the number of checkpoint files; checked by the validator with clear messages.

**Why:** Codex adversarial review at /ship (2026-10-19): a small valid JSON file can request effectively unbounded CPU, memory and file-system work, which matters once scenes come from the editor or a render server.

**Context:** `crates/scene/src/validate.rs` (MAX_IMAGE_SIDE, oracle settings), `crates/cli/src/render_cmd.rs`. Decide the limits per surface (CLI, browser, server) before adding them. The CLI's GPU column already stops at 64 Mpx (`MAX_GPU_COLUMN_PIXELS`) and skips software adapters unless `WARP_SIM_SOFTWARE_GPU=1` (GPU renderer /ship review, D4 A); the oracle has no such cap yet.

**Effort:** S
**Priority:** P2
**Depends on:** None.

### Bounded scene file reads

**What:** `read_scene` opens only regular files and refuses files above a size cap (a few MiB) before reading.

**Why:** Codex adversarial review at /ship (2026-10-19): `warp-sim validate /dev/zero` grows memory until killed, and a FIFO blocks forever.

**Context:** `crates/cli/src/files.rs` `read_scene`; same pattern as `read_tile_file` in checkpoint.rs (open, fstat, cap, `take`).

**Effort:** S
**Priority:** P2
**Depends on:** None.

### GPU integrator settings from the command line

**What:** `warp-sim render` flags (or a scene section, with a schema bump) for the GPU column's tolerances, null tolerance, step budget and dispatch budget, recorded in the GPU probe dump as today.

**Why:** The GPU column runs at the step tolerance its pixel size calls for (`diff::tolerance::choose`) and otherwise at `render::GpuSettings::default()` (null tolerance 1e-3, step budget); trying another tolerance or null tolerance on one scene needs a rebuild. The error atlas sweeps the tolerance inside its test, so it no longer needs the flag.

**Context:** `crates/cli/src/render_cmd.rs` `gpu_column`, `crates/diff/src/tolerance.rs`, `crates/render/src/job.rs` `GpuSettings`. An override must still be recorded in the GPU probe dump (it is today). The scene schema is part of the revision id, so a scene section needs `schema_version` 2; CLI flags do not.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Stream finished tiles into the image buffer

**What:** Blit each finished tile into the RGBA image as it completes instead of keeping every tile record until the end.

**Why:** Peak memory holds all tile colours twice before assembly (review finding 3.6 at /ship, 2026-10-18, deferred).

**Context:** `crates/cli/src/pipeline.rs` `render`: `fresh` collects every TileRecord; a Mutex-guarded image buffer (or per-row channels) lets workers blit directly. Probe records are already kept per probe pixel only.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Guard the GPU column's files against a concurrent render

**What:** Take the output lock of `<stem>.gpu.png` (or check the file's identity again) before replacing or removing a GPU-column file, and skip the GPU column with a warning when another render holds it.

**Why:** A second render running at the same time whose own PNG is named `<stem>.gpu.png` could have its file replaced or deleted between the CLI's check (`existing()`) and its write or removal (cycle-3 security review at /ship of the GPU renderer, deferred by the user, Q1 A). It needs two simultaneous renders with colliding names.

**Context:** `crates/cli/src/render_cmd.rs` `existing`, `write_gpu_column`, `remove_stale_gpu_column`; `crates/cli/src/files.rs` `lock_output`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

## Renderer

### Lensed light's brightness and the bubbles' sky light

**What:** Scale the sunlight a lensed shadow ray brings by the lens's magnification (the caustics a converging bubble focuses on the ground, and the dimmer light it spreads), look for the sun's secondary images, and trace the sky light and the corona's light on the ground through the bubbles as well.

**Why:** Since T22 the shadow ray finds the sun's primary image through a bubble and the point is lit or not; the light it gets is the sun's unlensed strength. Behind a strong converging bubble (the Time distortion preset) most of the ground lies in the lens's shadow ring, crossed by thin lit lines where a primary image exists, where a real lens would show bright caustics. The sky light and the corona's lamp stay straight.

**Context:** `crates/render/shaders/env_desert.wgsl`, "Lensed light" (`sun_visible`, `trace_secondary`); Broyden's Jacobian at convergence is the inverse magnification, so the first step costs nothing extra. `docs/designs/s4-demo.md`, Implementation notes (T22).

**Effort:** M
**Priority:** P3
**Depends on:** T22.

### Non-blocking probe readback for the live canvas

**What:** A public probe readback through a staging ring that the component polls each frame, like the counter and batch-ray rings, instead of the probe read in `Session::read_frame`, which waits for the GPU.

**Why:** The CLI and the diff harness read probes once at the end; a live figure that shows probe values (a geodesic bundle, a diagnostics panel) needs them without stalling a frame. The live canvas of task T8 shows the image only, so nothing needs it yet.

**Context:** `crates/render/src/staging.rs` `StagingRing`; `crates/render/src/dispatch.rs` `read_probes`. In a browser nothing may block: since task T8, `Renderer::create` is awaited, `Renderer::scoped` runs without error scopes on wasm32 (errors reach the uncaptured-error handler and the next `check`), and the live view calls only `step` (without a ray ring), `retrace` and the presenter; `finish`, `read_frame`, `wait_until` and `end_batch` with a full ray ring still wait and are used natively only.

**Effort:** S
**Priority:** P3
**Depends on:** A live figure that shows probe values (milestone 2).

### Convert the image to 8 bits on the GPU before readback

**What:** A final pass that packs the rgba16float image into 8-bit RGBA (`pack4x8unorm`) in a storage buffer, read back instead of the half-float texture.

**Why:** The CPU conversion (one table lookup per channel) is the largest cost of reading a still back: about 6 ms of 84 ms at 4K on an M5 Pro, single-threaded. Packing on the GPU halves the bytes copied and leaves a plain copy on the CPU (cycle-2 performance review at /ship of the GPU renderer, deferred by the user, D10 A).

**Context:** `crates/render/src/dispatch.rs` `read_frame`, `byte_of_half`, `read_texture`. Only CLI stills and the diff harness read the image back; the live canvas samples the texture.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Qualify batch size and dispatch budget in Safari and Firefox

**What:** Run the site's responsiveness test (`site/tests/e2e/webgpu.spec.ts`, "the page stays responsive") in Safari and Firefox, and change `SessionOptions::batch_size`, `rhs_budget` or `rounds_per_submit` for the web build if a frame there nears the browser's GPU watchdog or the page stops painting. Compile the WGSL with each browser's shader compiler too, in CI where one runs headless (Chrome's SwiftShader WebGPU at least): CI checks the shaders with naga only, and Chrome's Tint rejected aliased pointer arguments naga accepted; the integrator also passes pointers to struct fields, which Safari's support for is unverified.

**Why:** The design says batch size and budget are "qualified together on the target browser". Task T8 qualified the defaults in Chrome on an M5 Pro (2026-10-21): a full-HD frame of the black-hole scene traces in about 60 ms (4 animation frames) and a 4K frame in about 175 ms (11), the longest frame 16.8 ms from the frame before the figure goes live to the frame after it is done, so the page never drops a 60 Hz frame. Playwright drives WebGPU only in Chrome today. Average laptop GPUs are estimated, not measured, at three to five times slower (docs/validation.md, Speed: their GPUs trace 960×540 at about real time, and the browser's frame pacing comes on top: interactive rates, not real time, in the canvas), which the plan accepts (2026-10-21).

**Context:** `crates/render/src/dispatch.rs` `SessionOptions`, `DEFAULT_RHS_BUDGET`, `DEFAULT_MAX_BATCH`; `crates/web/src/live.rs` `STEPS_PER_FRAME`; the site's Playwright config (`channel: 'chrome'`).

**Effort:** S
**Priority:** P3
**Depends on:** WebGPU in Playwright's WebKit or Firefox, or a manual run.

### Lower the f32 floor next to the photon ring

**What:** Find which f32 rounding sets the error atlas's floor B (the position and time sums of each step, the momentum, or the metric evaluated near r = 3M) and remove it where it is cheap, for instance with compensated (two-float) sums in the step update, then re-measure A and B with the atlas.

**Why:** The atlas measures the GPU column's error as θ ≈ (A · tol + B) · M / (b − b_c). With the mask widened to ε_crit = 0.1 (D17, 2026-10-21) the floor at the mask's edge is 5.6 × 10⁻⁵ rad, so frames up to 4K at 60° and a 3° view of the shadow's edge meet the line; views whose pixels subtend about the floor or less still miss it (the 0.6° view from 5000 M: 0.76 px; the 0.03° view from 100000 M: 16.8 px), and a lower floor would also let ε_crit shrink back.

**Context:** `crates/diff/src/tolerance.rs` (A, B and the policy), `crates/diff/src/atlas.rs` (the photon-ring, size and long-path rows), `crates/render/shaders/integrator.wgsl`. The milestone-2 cell-relative ray state may lower B on its own; measure before building anything.

**Effort:** M
**Priority:** P3
**Depends on:** None.

### Check the comparison mask for charged black holes

**What:** Measure the displacement of rays through the gap between two holes 6 M or more apart (M is their total mass). Show small mask radii without rounding them to zero, and record the distance to the nearest hole even when the integrator accepts no step.

**Why:** The gap may amplify errors beyond what the one-hole law used to set the mask predicts, so `warp-sim diff` could reject a good render. This is an inference from the rays' sensitivity, still to be measured.

**Context:** See `charged_mask_radius` in `crates/diff/src/tolerance.rs`. Below a total mass of about 4 × 10⁻⁵ the note “every pixel's ray passes within …” in `crates/server/src/engine.rs` prints `0.0000`. In `crates/oracle/src/lib.rs`, `trace_ray` falls back to the distance from the origin for `min_radius` when no step was accepted.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Resize the live canvas with its figure

**What:** When a live figure's frame changes size (a window resize, a rotated phone), give its canvas the new size in device pixels: new sessions at the new size on the same device, pipelines and surface, the picture previewed first as after an edit.

**Why:** The black-hole figure's canvas (`black-hole.html`) takes the frame's size once, when the figure goes live (`site/src/components/OrbitView.tsx`, `canvasSize`); CSS scales it afterwards, so a window made larger shows a soft picture until the figure leaves the view and comes back.

**Context:** `crates/render/src/live.rs` `LiveRender` keeps its image sizes for life (`edit` refuses another size); a resize is a new `LiveRender` beside the presenter, or a `resize` that rebuilds both sessions. The surface needs `configure_surface` with the new size. A `ResizeObserver` on the frame would trigger it, debounced.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Measure the star sky's dispatch length on a slow GPU

**What:** Time the longest dispatch of a star-sky frame on a laptop GPU 3 to 5 times slower than the M5 Pro, and split the shading off the integrator dispatch if it nears a watchdog.

**Why:** `star_sky` runs inside the integrator dispatch for every ray that reaches the sky; a batch whose rays end together (flat space) can make one long dispatch (Codex, /ship of T14). On the M5 Pro the page's longest frame stays at 17 ms.

**Context:** `crates/render/shaders/sky_stars.wgsl` `star_sky`; the dispatch budget (`rhs_budget`) bounds the integration, not the shading. Measure `star_cells` too: its run-time-indexed array of nine cells costs nothing on the M5 Pro, but may spill to scratch memory on other GPUs; if it does, sum the pixel's own face's cells directly and keep only the cells across an edge in the array (performance review, fifth pass).

**Effort:** M
**Priority:** P3
**Depends on:** A slow GPU to measure on.

### State the preview job's aspect in the render crate

**What:** Document `CameraRays.aspect` as the view's horizontal extent over its vertical one (the full image's for a preview whose rounded sides differ), and have `LiveRender::new` and `edit` take the full job's aspect for the preview, so no caller can bring the shift at the edges back.

**Why:** Only `web::live_jobs` sets the preview's aspect to the full image's today; the field's doc still says width / height (api-contract review, /ship of T14, eighth pass). Any change to `crates/render` regenerates the evidence page, so it waits for the next renderer change.

**Context:** `crates/render/src/job.rs` `CameraRays`, `crates/render/src/live.rs`, `crates/web/src/jobs.rs` `live_jobs`.

**Effort:** S
**Priority:** P4
**Depends on:** None.

### Reuse a preview session of the edit's size

**What:** When an edit takes up a preview session, take a free one of its size first, and replace one of another size only when none fits.

**Why:** `take_up` takes the first free session whatever its size, so after a size change it can destroy and rebuild one while a session of the right size sits idle: an extra allocation, and the slower first trace the budget worries about (Claude adversarial review, /ship of T14).

**Context:** `crates/render/src/live.rs` `Previews::take_up`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Count a picture once it is presented

**What:** Count a completed preview or full image when `LiveView::frame` has presented it, not when the GPU completed it.

**Why:** A surface frame that times out, is occluded or lost still counts its picture, which the FPS readout and the preview budget then read as reaching the canvas (Codex adversarial review, /ship of T14).

**Context:** `crates/render/src/live.rs` `frame_at` (`pictures`), `crates/web/src/live.rs` `frame`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Keep a session consistent after an error mid-step

**What:** In `Session::step`, mark the batch complete only after `end_batch` succeeds (or mark the session failed on any error), so a caller that keeps stepping after an error cannot reach `done` with that batch's probes and ray readback missing.

**Why:** `step` takes the finished batch out of flight and completes it in the schedule before `end_batch`'s fallible wait; a one-off error there leaves the session half-updated (adversarial review at /ship of the GPU renderer, D15 A). It is narrow: the crate's own calls run in error scopes and every caller stops at the first error; the live canvas (T8) drops its session on the first error and shows the poster.

**Context:** `crates/render/src/dispatch.rs` `step_scoped`, `end_batch`; `crates/render/src/schedule.rs` `complete_current`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### A GPU step floor for distant cameras

**What:** Carry the ray time τ as a compensated two-float sum before a time-dependent metric (several warp bubbles moving at different velocities, or one changing shape) reads it. One bubble at constant velocity, as `voyage.html` shows it from outside, does not need it: it stands still in the coordinates that move with it.

**Why:** Since T21 the GPU's step floor is 64 ulps of the length unit, not of max(|τ|, L): every metric so far is static, so τ is bookkeeping, and the floor that grew with the time since the camera ended rays from distant cameras STEP_UNDERFLOW (a warp bubble's wall seen from 600 m; a black hole's shadow from 7 × 10⁴ M). A metric that moves with time needs τ's small increments, which an f32 τ of thousands of metres drops. (The camera-range part of this entry shipped on `fix/star-size-camera-range` on 2026-12-31: after measuring distant cameras with the error atlas, `render::CAMERA_DISTANCE_RANGE` widened from 3 × 10⁴ M to 10⁵ M, where shadow-framed weak-field rays stay at 0.25 px — half the 0.5 px line — before crossing 0.5 px near 2 × 10⁵ M.)

**Context:** `crates/render/shaders/integrator.wgsl` (the `STEP_FLOOR_ULPS` test in `advance` and its comment). The oracle's f64 floor still grows with |τ|, about 10⁻¹¹ at τ = 4,000: no effect yet.

**Effort:** S
**Priority:** P2
**Depends on:** None.

### Real shape for the S4 demo's near ground

**What:** Give the near ground of the S4 demo (`s4.html`) real geometry, gravel and gullies on top of the 10 m elevation data, with every level of the height pyramid padded by the detail's amplitude and a Rust copy of the detail function for the walking camera.

**Why:** The S4 eng review chose shading-only near-field detail (D13 B, `docs/designs/s4-demo.md`, R2) so the terrain march cannot tunnel and the walking height is exact; close up, the ground's outline therefore stays as smooth as the 10 m grid.

**Context:** Trigger: a close-up shot where the smooth ground shows. The padded-pyramid bound follows Tevs, Ihrke and Seidel 2008 ([doi:10.1145/1342250.1342279](https://doi.org/10.1145/1342250.1342279)); the CPU-GPU parity test for `terrain_height` must then cover the detail function too. Start in the environment module's terrain march (`render::environment`, task T20).

**Effort:** M
**Priority:** P3
**Depends on:** T20 (S4 demo, part 1).

### Rasterise the S4 terrain where rays are straight

**What:** In our own wgpu pipeline, rasterise the terrain with a z-buffer for the pixels whose rays never meet a bubble, and trace geodesics only in the bubble's screen footprint.

**Why:** Outside every bubble's support sphere a ray is straight, so a z-buffer gives the exact first hit at a fraction of the cost of the heightfield march; it is the path to an average laptop if the march dominates the frame time (S4 eng review D28, `docs/designs/s4-demo.md`, R17).

**Context:** Trigger: T20's measurement (previews per second on the M5 Pro with the black-hole figure's harness, and the laptop estimate) shows the S4 scene below the black-hole figure's preview rate or too slow for the laptop estimate. The footprint is the projection of each support sphere plus a margin for rays bent into it from outside; shadows and the sky stay in the environment module.

**Effort:** L
**Priority:** P3
**Depends on:** T20 (S4 demo, part 1) and its performance measurement.

### Satellite colours for the S4 demo's Papoose ground

**What:** Drape a Sentinel-2 10 m true-colour map over the Papoose terrain beyond the near field, with the Copernicus attribution notice in the S4 page's credits.

**Why:** The ground's colours are procedural, anchored to Sentinel-2 reflectance at two points; real imagery would add the drainage channels and the shrub pattern seen from high viewpoints (S4 eng review D29, `docs/designs/s4-demo.md`, R18).

**Context:** Trigger: the procedural albedo looks wrong from the "From the ridge" preset in T20's first images. Sentinel-2 L2A covers the site and is open with an attribution notice; NAIP does not cover the range; Google imagery is all rights reserved and is never used (`docs/research/s4-site-and-scene.md`, sections 3.1 and 3.2). The colour map is an asset like the height grids (content hash in the `environment` entity, `assets/` folder, provenance file).

**Effort:** M
**Priority:** P3
**Depends on:** T20 (S4 demo, part 1).

### Sky light for the S4 demo from the GPU's sky tables

**What:** Integrate the sky's light on a level surface, and the exposure that follows from it, from the GPU's Hillaire tables (the sky-view table over the upper hemisphere) instead of the CPU's single-scattering estimate with a fixed share of bounced light (`render::environment::sky`, `BOUNCE`).

**Why:** The sky the camera sees has had multiple scattering since T20 (Hillaire 2020, the transmittance, multi-scattering and sky-view tables), but the light it throws on surfaces in shadow is still the CPU's estimate: 8 % of the sunlight on level ground stands in for the ground's bounce and the higher orders, so shadows at a low sun or under haze can come out darker or bluer than the sky above them suggests.

**Context:** Trigger: shadows that look wrong against the sky at a low sun ("Time of day" at dawn or dusk). A reduction pass after the sky-view pass can write the hemisphere's irradiance into a small buffer the desert's shading reads; the exposure then moves to the GPU too, or the CPU reads the value back once per sun.

**Effort:** S
**Priority:** P3
**Depends on:** T20 (S4 demo, part 1).

### A rare frame difference in the S4 page's same-view browser test

**What:** Find why the S4 page's (`s4.html`) "the same view gives the same frame" check (`site/tests/e2e/webgpu.spec.ts`) once saw a different frame for the same revision after a run of edits, and make the live canvas's anti-aliased frames reproducible there as the CLI's are.

**Why:** In T20 the anti-aliasing exposed a race: a batch's parameters and the finished counter were rewritten through the queue between batches, and Metal let the next pass read them before the write landed, so whole SIMD groups averaged a sample with the wrong weight. Batches now have immutable parameters and a counter that is never cleared, and five CLI renders came out byte-identical; afterwards the browser test failed once (the same revision, about 21 000 bytes of the screenshot different) and passed in nine runs since.

**Context:** `crates/render/src/dispatch.rs` (`begin_batch`, `BatchParams.base`, `pin`), `crates/render/shaders/integrator.wgsl` (`accept_state`), the means of the samples (`env_resolve` in `crates/render/shaders/env_desert.wgsl`), `render::LiveRender` (the full session refines across frames, interleaved with the preview sessions on one queue). Status on branch `fix/s4-frames-arizona-freeze` (2026-12-31): could not reproduce on S4 itself in 25 runs of the exact Demo 6 same-view test sequence plus 62 rapid-edit stress comparisons (50 at `dpr=1` and 12 multi-batch at `dpr=2`, interrupting across preview, `REST_MS`, mid-AA-sample, door-toggle and device-teardown boundaries) under active multi-agent `cargo`/`rustc` load — 87/87 S4 comparisons (and 60/60 native S4 renders) were byte-identical. Two concrete non-determinism hazards were fixed: (1) `Session::pin` (`scene`, `render`, and `desert` uniform buffers) and `Session::new` (`probe_list`) now write at creation via a lost-device-safe `buffer_init` instead of `queue.write_buffer`, ruling out that path; (2) passing `&ray.max_drift` into `accept_state` inside `integrator.wgsl` triggered an Apple Metal miscompilation on multi-dispatch renders that zeroed `ln_facold`/`min_radius`/`max_drift` on whole 32-thread simdgroups (50/50 failures at 320×180 `max_steps=2, budget=1` even with CPU waits between submissions; 0/50 with `MTL_SHADER_VALIDATION=1`), causing intermittent `edits_while_the_cpu_is_behind_the_gpu` and `gpu_image_agrees_with_the_oracle` failures and drift in `docs/validation/data.json`. Passing `max_drift` through a local scalar copy in `init_rays` and `advance` dropped that to 0/450 and is guarded by `multi_dispatch_advance_matches_single_dispatch_across_workgroups`. Whether either hazard caused the single T20 S4 browser mismatch remains unproven until a failing S4 run is captured.

**Effort:** S
**Priority:** P2
**Depends on:** T20 (S4 demo, part 1).

### The personnel door at the S4 site

**What:** Add the small personnel door with a security camera above it, round the corner of the ridge from the hangar doors, to the Papoose site (`docs/designs/s4-demo.md`, The doors).

**Why:** Deferred from plan: docs/designs/s4-demo.md (T20 shipped without it; no preset shows that spot). Lazar's account and the documentary place it there, and a reader walking round the hill would expect it.

**Context:** The door row's cut and shading are `render::environment::doors` and `door_spot`/`env_shade` in `crates/render/shaders/env_desert.wgsl`; a door in the hill's face needs a second, small cut in the door patch (or a patch of its own) and a shading spot. Where exactly "round the corner" lies is not documented: choose it from the elevation and say so.

**Effort:** S
**Priority:** P1
**Depends on:** T20 (S4 demo, part 1).

### Cross-check the Papoose terrain against the 1989 USGS map

**What:** Compare the Papoose elevation grids' shoreline and hill with the 1989 USGS 1:24,000 "Papoose Lake" provisional quadrangle (public domain), and record the result beside the provenance file.

**Why:** The plan names the map as the terrain's cross-check (`docs/designs/s4-demo.md`, Terrain data); T20 shipped without it. The grids come from USGS 3DEP and are pinned by hash and provenance, so the check guards against a crop or datum mistake, not against the data.

**Context:** The map is a scanned GeoPDF on USGS topoView; overlay its contours on `site/public/demo/s4/assets/` (the provenance file has the crop and datum) at the playa's edge (1381 m) and the hill above the doors.

**Effort:** S
**Priority:** P3
**Depends on:** None.

## Site

### A design pass over the S4 page

**What:** Run /design-review on `site/s4.html`: weigh the diagnostics (FPS, revision) below the scene's controls, and compose a stronger poster (the craft larger, less empty sky, a light that shows the doors).

**Why:** Codex's design review in T20's /ship (P1 for a showcase page): the page reads more like a test harness than a guided demo, and the poster, the page's first impression and its fallback, undersells the scene. T20 linked the page from the front page and gave the scene's dials a group of their own; the introduction is now two sentences, with the rest below the picture.

**Context:** `site/src/page.css` (`--above` is the black-hole page's), `site/src/components/OrbitView.tsx` (the rows below the picture), the poster's camera in `site/public/demo/s4/papoose.json` (regenerate the poster with `warp-sim render`, `crates/cli/tests/demo_posters.rs`).

**Effort:** M
**Priority:** P2
**Depends on:** T20 (S4 demo, part 1).

### Coalesce the black-hole figure's pointer moves per animation frame

**What:** Keep the newest view from pointer moves and send one `LiveView.update` per animation frame.

**Why:** Every pointer move serializes the scene, crosses into WASM and builds both jobs at once; a high-rate mouse or stylus can crowd out the frame loop while the reader steers (Codex, /ship of T14).

**Context:** `site/src/components/OrbitView.tsx` `steer`; the controller's frame loop.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Safari's trackpad pinch on the black-hole figure

**What:** Zoom the camera on Safari's `gesturestart`/`gesturechange` over the live view, as Chrome's ctrl+wheel does.

**Why:** Desktop Safari sends trackpad pinches as gesture events, so a pinch over the picture zooms the page there (red team, /ship of T14).

**Context:** `OrbitView.tsx` wheel handler; WebGPU in Safari.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Clamp a scene's opening view to the controls' limits

**What:** Clamp the opening view (`viewOfScene`) with `clampView` and `limitsForScene` once in `loadScene`, or refuse such a scene with a `SceneError`.

**Why:** A scene file with a field of view under 30°, a camera beyond half the sky sphere, or a steep elevation snaps on the first drag, and Reset goes to the clamped view (red team, /ship of T14). Today's demo scene is in range; the demo gallery (T19) will reuse the component.

**Context:** `OrbitView.tsx` `loadScene`, `site/src/live/view.ts`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Show browsers without a GPU adapter as without WebGPU

**What:** Reject `LiveView.start` with a named error when no adapter is found, and show such a figure as `unsupported` (poster, note, no controls, no Retry).

**Why:** A browser that offers `navigator.gpu` but no adapter (hardware acceleration off, a blocklisted GPU, a virtual machine) shows "GPU unavailable", a Retry that cannot succeed and the disabled controls (red team, /ship of T14).

**Context:** `crates/web/src/live.rs` start; `site/src/live/controller.ts` `fail()`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Recover from a failure that follows a steer

**What:** After a failure following a steer, roll the view back (or let Reset work while failed), so Retry does not restart on the view that failed.

**Why:** Only a `SceneError` rolls a view back; any other error from an update fails the figure, and Retry restarts on the same view (Claude adversarial review, /ship of T14).

**Context:** `OrbitView.tsx` `steer`; `controller.ts` `apply`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Min FPS as a floor when the previews slow the page

**What:** Shrink the previews when their own GPU work drags the page below the display's refresh rate, judged against a refresh rate measured while the GPU is idle (the animation frames' intervals while the figure is done), not against the frames a busy window drew.

**Why:** Today the budget caps what a window could reach by the frames that window drew, so previews that slow the page are judged against the slowed rate (performance review, /ship of T14). The fourth pass's attempt, the most frames any window drew, was reverted: it never came down (a 60 Hz monitor, Low Power Mode or Energy Saver collapsed the previews to the minimum), a single dropped frame at 60 Hz shrank them, and a page slowed from the start grew them (five reviewers, fifth pass).

**Context:** `site/src/live/budget.ts`, `site/src/live/controller.ts` (the frame loop's clock); a test page whose frame rate depends on the preview size.

**Effort:** M
**Priority:** P3
**Depends on:** None.

### Judge the window after any change of the preview size

**What:** Skip the window after a shrink too (not only after a growth), and let a window far below the rate shrink by more than half.

**Why:** The previews after a shrink run on new sessions, whose first traces are slower, which can shrink them again at once; a size learned on a cheap view takes several windows to shrink on an expensive one (red team, /ship of T14, confidence 4 of 10).

**Context:** `site/src/live/budget.ts` `settling`, `MAX_SHRINK`.

**Effort:** S
**Priority:** P4
**Depends on:** None.

### A sharper poster for the black-hole figure on wide 2× screens

**What:** Render a 2560×1440 still and offer it through `srcset` and `sizes`, so only wide 2× screens download it.

**Why:** At 64rem a 2× screen scales the 1280×720 poster up 1.7×; readers without WebGPU see nothing else (design review, /ship of T14). The poster stays PNG (decision D16).

**Context:** `site/public/demo/black-hole.png`, `FigureFrame`'s `<img>`, `crates/cli/tests/demo_posters.rs`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### OrbitView for any scene (the demo gallery, T19)

**What:** Reset the component's per-scene state when its `scene` changes; size the canvas within both live limits (a tall scene at 2× is refused today); keep the camera range sane for a small sky sphere (`limitsFor` can invert it); keep a scene camera's roll (`viewOfScene` drops its `up`). Since T20 the component takes a camera model (`site/src/live/camera.ts`: the black-hole figure's by default, the S4 page's ground model in `site/src/components/ground.tsx`), so a gallery scene brings its own; the items above are still open.

**Why:** Codex's adversarial and structured reviews of /ship of T14. The black-hole figure's scene reaches none of these; the gallery will.

**Context:** `site/src/components/OrbitView.tsx` (`loadScene`, `canvasSize`), `site/src/live/view.ts` (`limitsFor`, `viewOfScene`).

**Effort:** M
**Priority:** P3
**Depends on:** T19.

### The revision the black-hole figure names while the reader steers

**What:** Decide what the revision id under the picture names while the view changes: the newest accepted revision (today), or the one on the canvas, labelled as such.

**Why:** While edits stall or are skipped the canvas shows an older preview, so the id names a scene not yet drawn (Claude adversarial review, /ship of T14). At rest both agree.

**Context:** `site/src/live/controller.ts` (`snapshot.revision`), `OrbitView.tsx` diagnostics.

**Effort:** S
**Priority:** P4
**Depends on:** None.

### Roll back a refused update that waited for a start

**What:** When an update held while the figure starts (`pending`) is refused as a scene error, roll the view back as `steer` does for an update refused at once.

**Why:** Today only the notice is set, so the view keeps the refused camera and the next start loads it (Claude adversarial review, /ship of T14). Clamping makes it hard to reach.

**Context:** `site/src/live/controller.ts` `update`/`apply`, `OrbitView.tsx` `steer`.

**Effort:** S
**Priority:** P4
**Depends on:** None.

### Measure the preview budget at the presets on a slow GPU

**What:** Drag the black-hole figure at every preset on a GPU 3 to 5 times slower than the M5 Pro and read the preview's size and rate; if a preset's rate does not follow the size, keep the size there instead of halving it to the smallest.

**Why:** The Claude adversarial review of /ship of T14 (eighth pass) reasons that a session submits at most six rounds of steps a frame (3 counter slots, 2 rounds a submit), so near the photon ring, where the slowest ray's steps barely shrink with the image, the rate could be bound by readbacks rather than pixels; the budget would then shrink the previews to 133×75 for nothing and take about 20 s to grow back. On the M5 Pro every preset holds 60 previews a second at the full 748×421.

**Context:** `site/src/live/budget.ts`, `crates/render/src/dispatch.rs` (counter slots, `rounds_per_submit`), `DEFAULT_RHS_BUDGET`. Since 2026-11-21 a preview spends up to 8 times the budget a ray (`SessionOptions::max_budget_scale`, `render::PREVIEW_BUDGET_BATCH`), qualified on the M5 Pro only: measure the page's frame rate while steering the S4 figure there too, and lower one of the two if frames run long (docs/performance.md, "A budget is for a dispatch, not for a ray").

**Effort:** S
**Priority:** P3
**Depends on:** A slow GPU to measure on.

### Look around on a touch screen

**What:** Let a two-finger drag (the pinch's midpoint moving) look around, beside the pinch's zoom, or word the key legend by input type, so a phone reader is not told to Shift-drag.

**Why:** Looking around needs Shift or the right button, which a touch screen has neither of, yet the legend (the frame's accessible name too) tells every reader to Shift-drag; at "Near the horizon" or "Photon sphere" a phone reader can only turn the camera by choosing another preset (red team, /ship of T14, eighth pass).

**Context:** `site/src/components/OrbitView.tsx` `onPointerMove`, `KEY_LEGEND`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Leave a wheel gesture that starts sideways to the browser

**What:** Decide a trackpad gesture over the black-hole figure by its first wheel event: one that starts sideways (a swipe back, a horizontal scroll) stays the browser's for the whole gesture, one that starts vertical zooms; check it on a Mac trackpad in Chrome, Safari and Firefox.

**Why:** Browsers let the rest of a wheel gesture be cancelled only if its first event was (Chrome), or apply the first event's answer to the whole block (Firefox), so judging each event alone, as the eighth round did, let a gesture that started sideways scroll the page while it zoomed (Claude and Codex adversarial reviews, /ship of T14, ninth pass). The ninth round went back to every wheel event over the live view steering it (the owner's decision), so a swipe back over the picture does nothing there.

**Context:** `site/src/components/OrbitView.tsx` `onWheel`; `WheelEvent.cancelable`.

**Effort:** S
**Priority:** P3
**Depends on:** A Mac trackpad and the three browsers.

### The revision id and the field of view at very large text on narrow phones

**What:** Let the revision line under the black-hole figure wrap (or shorten the id) when even its one line is wider than the column.

**Why:** At a 24 px default font on screens up to about 233 px, and at 32 px up to about 311 px, the monospace `revision` and its id, kept on one line since the sixth round, scroll the page sideways (measured in Chrome during the ninth and tenth passes of /ship of T14). The field of view's slider, at its 4rem floor beside its value, also overflows there once it is under its label (at 32 px text below about 265 px, at 24 px at 200 px): let it give way below 4rem on a line of its own, and add those sizes to the CI layout test (red team, tenth pass).

**Context:** `site/src/components/orbit.css` `.warp-revision`.

**Effort:** S
**Priority:** P4
**Depends on:** None.

### Keep the black-hole figure's controls in reach on a short screen

**What:** Keep the controls below the black-hole figure's picture usable when the picture has scrolled off a short screen: keep the figure live while any of it is on screen (the quarter-of-the-picture rule only for going live), or keep the camera controls enabled on the poster once the scene is loaded (an edit then reaches the next start, previewed first).

**Why:** The figure goes back to its poster once its picture leaves the screen, and the poster disables every control, so on a 390×664 phone, a landscape phone or a 1280×720 window at 200 % zoom the Numbered grid sky toggle is disabled whenever it is on screen, and at 24 px text every camera control is (Claude adversarial review, /ship of T14, tenth pass).

**Context:** `site/src/components/Renderer.tsx` (the visibility observer on the picture), `site/src/live/controller.ts` (`setVisible`, fading), `site/src/components/OrbitView.tsx` (`disabled={!active}` on both fieldsets).

**Effort:** S
**Priority:** P2
**Depends on:** None.

### The black-hole figure's small layout and readout leftovers

**What:** Keep a freeze in the FPS readout for the second after it (trim the samples by the end of the oldest interval, `samples[1]`, not its start); set `margin-inline: 0` on the field-of-view slider (or add Chrome's 2 px margins to the group's basis) and tie the basis to the input's and value's widths with custom properties; derive `READOUT_WIDEST` from the scene's distance limits (it holds while the far limit stays below 10 000 M; the black-hole scene's is 5 000 M) and share the reserved-width CSS with the preset note; set the preset and the drag hint only once the renderer takes a steer; move the `formatDistance` test's Value card back above its test.

Also reserve the source line's place (its longest live label, as the preset note does) or shorten "preview while the view changes", so the row below the picture no longer drops 17 to 34 px at every steer on a narrow phone or at large text.

**Why:** Tenth pass of /ship of T14: the source line wraps to a second line while the reader steers at 280 px, and at 300 to 390 px with 24 px text (red team); a freeze of 1 s or more shows for one 250 ms publish only (testing, state-machines and Claude adversarial reviews); in a 4 px band above the wrap point the field of view's value pokes up to 3.75 px into the gutter (design review, Claude adversarial); a refused steer presses the preset and hides the hint (state-machines; hard to reach with the black-hole figure's clamped controls); the rest is maintainability and simplification review.

**Context:** `site/src/live/controller.ts` `measure`, `site/src/components/orbit.css` (`.warp-fov-slider`, `.warp-readout`, `.warp-preset-note`), `site/src/components/OrbitView.tsx` (`READOUT_WIDEST`, `steer`), `site/tests/unit/orbit-view.test.tsx`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### The black-hole figure's controls for the explainer's design pass (T10)

**What:** Visible labels for the control groups, Reset as an action rather than a pressed preset, a caption that leaves the renderer's provenance to the source line, feedback for assistive technology while the reader steers (a summary of the view once it rests), DOI or arXiv sources for the page's physics (the horizon, the innermost stable orbit, the photon sphere), and the narrow text blocks centred under the wide figure.

Also from the seventh pass: the key legend as `<kbd>` pairs rather than one sentence; the sentence about the live slot moved out of "How we know the picture is right"; the dead space the hidden drag hint and the reserved preset note leave on phones; the first screen of a 1280×720 window (the column-wide picture still pushes the row under it below the fold); the FPS box's share of a 320 px picture (shorter lines would let FPS_LINE_CHARS drop to about 22); only the id of the revision in fixed-width digits.

**Why:** Codex's design reviews of /ship of T14 (decisions D26, D30 and D32: left to T10's design pass, which writes the explainer with its sources).

**Context:** `OrbitView.tsx`, `orbit.css`, `site/src/main.tsx`.

**Effort:** S
**Priority:** P3
**Depends on:** T10.

## Metric compiler

### Input caps for user-supplied metric expressions (milestone 2)

**What:** A compile timeout, and the existing size and depth limits applied to editor-typed metrics, before the compiler emits WGSL from them; the optional render server never compiles user expressions to native code.

**Why:** A pathological user-supplied expression can hang shader compilation in the viewer's browser.

**Context:** `CompileLimits` in `crates/metric-compiler/src/expr.rs` (100,000 nodes, depth 512) is already checked before lowering; the editor does not accept typed metrics yet. Record the chosen limits in `docs/engine.md`.

**Effort:** S
**Priority:** P3
**Depends on:** The milestone-2 compiler.

## Completed

### Star discs of each pixel's own size

**Completed:** branch `fix/star-size-camera-range` (2026-12-31). `pixel_angle(p)` in `crates/render/shaders/integrator.wgsl` computes each pixel's equal-solid-angle angular width `√(dx·dy) cos^(3/2)θ` (the geometric mean of its radial `δ cos²θ` and tangential `δ cos θ` spans) and passes it through `env_sky`, `env_sky_shade`, and `env_wormhole_sky` into `stars_over`/`star_sky` (`crates/render/shaders/sky_stars.wgsl`) and `voyage_sky` (`crates/render/shaders/env_voyage.wgsl`), keeping both the faint-class cutoff and `star_cells`' search span on the centre pixel's reach so discs stay pixel-sized and flux-invariant across wide views with no measurable GPU slowdown (`docs/performance.md`). On a 100° wide view, a corner star's RMS radius drops from 3.19 px (72 lit px) to 1.24 px (10 lit px) against 0.78 px (6 lit px) at the centre (`corner_stars_stay_pixel_sized_on_a_wide_view` in `crates/render/tests/gpu.rs`). Corrected and linked the blackbody Planckian-locus citation in `sky_stars.wgsl` to Kang, Moon, Hong, Lee, Cho & Kim (2002), J. Korean Phys. Soc. 41(6), 865–871 (no CrossRef DOI) and US Patent 7,024,034. Regenerated the star-sky demo posters, the validation page, and the site art and thumbnails.

### The validation-ladder figure on the first explainer page (rest of T10)

**Completed:** branch `feat/oracle-disk-validation` (2026-12-31). The "How we know the picture is right" section of `site/src/black-hole.tsx` now ends with the generated f64 oracle still (`black-hole-oracle.png`), f32 GPU still (`black-hole-gpu.png`), and displacement heatmap (`black-hole-heatmap.png`) side by side (stacking vertically at phone width), paired with `heatmap-legend.svg`, an explanation of the colour scale, and the measured displacement and class-flip numbers from `docs/validation/data.json`.

### Build the procedural Arizona terrain off the browser's main thread

**Completed:** branch `fix/s4-frames-arizona-freeze` (2026-12-31). The first switch of `s4.html`'s Desert menu to Arizona now builds the 1.8 M heights, maximum pyramids and per-layer steepness in a one-shot Web Worker (`site/src/live/terrain.ts`, `site/src/workers/oracle.worker.ts`) running `render::environment::arizona::build_packed`, transfers the 16.7 MB packed `Float32Array`/`Float64Array` back zero-copy, installs the bit-identical `Terrain` into main-thread WASM `Grounds` (`install_arizona_terrain`), and terminates the worker immediately so no worker heap remains resident. `OrbitView`'s `prepareEdit` keeps the live canvas responsive behind the loading card and source note while building, cancels and terminates the worker on a switch back to Papoose, shares the in-flight worker across edits during the build (including off-screen switches joined by `loadScene`), rolls back with a status notice on worker or download failure, and reuses the cached terrain on later switches. In Chrome on an idle Apple M5 Pro the longest frame across the first switch dropped from 183–200 ms to 16.8 ms (covered by `webgpu.spec.ts` and `terrain.test.tsx`).

### A warp bubble seen from outside as it passes (rest of T17)

**Completed:** branch `feat/warp-bubble-outside` (2026-12-31). `site/voyage.html` adds an outside camera ("Viewpoint: Outside (passing bubble)") standing at rest beside the bubble's track while the constant-velocity Alcubierre bubble crosses in front of the Milky Way and spiral galaxy, with play, pause, deterministic scene-time scrubbing, speed presets (0.5 c to 10 c), speed dials (0.1–20 c), and camera distance up to 120 (wheel or pinch too). A ship hangs at the bubble's centre and rows of lights at rest line the track (`scene::Voyage::ship`, `scene::TrackLights`, `crates/render/shaders/env_voyage_outside.wgsl`, a pipeline of its own so the cockpit's shader carries no ship or light code and the demo poster test shows its picture unchanged; `warmup` accepts `voyage_outside`). The reader pulls the ship through time, drags the sky to look around, Shift-drags to fly round it, lets the camera follow it (`F`), toggles the ship, lights along the track and marks over the picture (where the ship is seen vs. where it really is now), reads distance/position, delay and colour shift, and sees the light waves on a live top-down map; the page finds the ship by tracing its light through the wall (`site/src/live/passing-light.ts`), which `crates/diff/tests/passing_ship.rs` holds to the renderer within 0.05°. Plain-language prose with arXiv sources, five generated 1280×720 stills (`voyage-outside-{subluminal,before-boom,first-light,after-boom,after-boom-grid}`) and four 640×640 close-ups of the ship by the shift of its light (`voyage-outside-ship-{arriving,passing,leaving,receding}`), labelled "preview" with measured GPU-vs-oracle sky accuracy on 640×360 frames 60 beside the track (99 % within 0.006 px; largest error below 0.2 px up to 2 c, 0.5 px at 5 and 10 c, 1.5 px at 20 c). Uses the exact global Galilean diffeomorphism `x' = x − v t` onto the existing static `metric::FlatSlice` with external observer `u' = (1, −v)` (`oracle::Job::new_with_observer`, `scene::Voyage::outside`, `VOYAGE_OUTSIDE`, wired into `warp-sim diff` and browser f64 tiles), sign-independent Hamiltonian log-frequency integration `ln P = ln(α|kᵗ|)` across the superluminal Mach cone (`k'_t ≤ 0`), boosted ADM spatial null projection avoiding the Mach-cone quadratic double root, and an early exit so the reference integrator no longer hangs on light at rest beside a bubble at exactly c. Proven in f64 against an independent time-dependent external-coordinate integrator (`crates/oracle/tests/tiles.rs`) across 0.5 c, 1 c, 2 c and 5 c, and verified on the GPU (`crates/render/tests/gpu_flat_slice.rs`, including moved-edge class-flip checking, and `crates/diff/tests/passing_ship.rs`) and live WebGPU canvas (`site/tests/e2e/webgpu.spec.ts`), including identical frames when scrubbing to the same scene time twice and keeping the cockpit view intact.

### Active-ray compaction between dispatches

**Completed:** branch `perf/optimize-s4-lazar-renderer` (2026-12-12). `crates/render/shaders/integrator.wgsl` and `crates/render/src/dispatch.rs` split active rays into three ping-pong indirect-dispatch queues (`prim`, `shade`, `wait` across six queue slots, with entry points `prepare_queues`, `advance`, `advance_shade`, and `resolve_waits`) and scale the per-dispatch budget dynamically as active rays shrink (docs/performance.md). Together with GPU-baked desert plant grids, 2×2 secondary-ray anchor reuse, and shader fast paths, S4 Lazar previews run 2.15–2.25× faster and 1280×720 renders run 2.42–2.50× faster with 0.000% black-hole oracle diff.

### Showcase Demo 6, part 3: Lazar's configurations and lensed light (T22)

**Completed:** branch `ungerik/s4-lazar-lensed-light` (2026-11-21). The S4 page has Lazar's configurations as presets of several bubbles: Omicron, one lobe under the belly whose flow outruns its slowed light (a black disk under the craft), Delta, three lobes whose flows meet below it, and his heart-shaped "maximum distortion", a new bubble shape (`"shape": "heart"`, a limaçon of revolution dimpled against the flow, checked by SymPy at 1e-10 and on the GPU against f64) shown with fast clocks as a diverging lens. Where a bubble bends them, the shadow ray (aimed at the sun's primary image by up to eight Broyden corrections, not D23 A's three: three left 7.5 % of a lens's shading points wrongly dark) and the hull's reflection are geodesics traced with the integrator's own steps, resumable across dispatches so the page keeps 60 frames a second. The hull's `"corona": true` adds Lazar's blue glow under the belly, a labelled non-GR layer whose light is shifted by √(−g_tt) where it is given off. The time of day runs through the night, with Demo 1's star sky (now a piece both environments read). The page says where each claim comes from. Scenes without the new fields keep their revision ids; the S4 poster was rendered again.

### Fill the Milky Way's density map only for star skies

**Completed:** branch `ungerik/s4-warp-bubble` (2026-10-27). The stars' integrator, its density map and the metric probe's pipeline are built the first time a scene needs them (`Renderer::stars`, `Renderer::probe_pipeline`); a desert's sessions bind a one-texel stand-in for the map. Demo 6's renderer is created in 9 to 14 ms instead of 869 ms on a cold shader cache (docs/performance.md). The fill pass keeps its hand-built layout.

### Showcase Demo 6, part 2: the warp bubble (task T21)

**Completed:** branch `ungerik/s4-warp-bubble` (2026-10-27). The S4 page's craft hovers in a warp bubble the reader tunes: Alcubierre's top hat with a fixed centre on flat space (`metric::FlatSlice`, f64 and WGSL, up to eight `warp_bubble` entities, SymPy fixtures at 1e-10), presets Off, Hover, Travel and Time distortion, dials for the radius, the wall, the flow's speed and direction and the clock rate, and a "preview" label. Both integrators cap their steps around each wall (and, inside the support sphere, by the gap to the wall shell), end rays TRAPPED by the time they spend in the bubbles or once blueshifted a thousandfold against the energy they started with, and agree to a hundredth of a pixel of start direction on rays bent through walls. The GPU tests a curved step's surfaces on sub-chords of its interpolant within 5 mm of its path, re-takes a curved step cut at a surface, allows the drift f32 cannot resolve where the flow outruns the lapse, and floors its steps at a multiple of the length unit instead of the time since the camera; the validator holds the lapse where bubbles overlap at the slowest clock rate, 10⁻³, and every wall at the thinnest the GPU's steps get through. A camera a slider edit would leave in a flow past 0.9c moves out along a fixed line in the same revision, with a note, also when the figure starts again (`web::camera_static_point`). Demo 1's poster and the validation page's black-hole evidence are unchanged (R6, D17 C); the S4 poster was rendered again with its bubble. On the M5 Pro a flow of 2c through the Hover bubble renders to done in 1.3 s with the page painting every frame (longest 16.8 ms).

### Showcase Demo 6, part 1: the S4 site in flat space (task T20)

**Completed:** branch `ungerik/s4-hover-demo` (2026-10-26). `site/s4.html` shows Bob Lazar's "Sport Model" hovering in front of the S4 hangar doors at Papoose Lake, rendered live by the same GPU renderer through a second environment module (`crates/render/shaders/env_desert.wgsl`, `render::environment`): the real USGS 3DEP elevation as three nested grids with blended seams and max pyramids, the nine doors cut into a 0.5 m patch with an open bay, hashed shrubs and Joshua trees, the disc's hull, Hillaire's sky with time of day and aerial perspective, straight shadow rays, 16-sample anti-aliasing with batches whose parameters are written once, and a procedural Arizona desert as a second site. Terrain assets are 16-bit PNGs named by their BLAKE3 hash in `assets/` beside the scene, read by the CLI and fetched by the page. The reader walks at eye height or orbits the craft, with the time of day, the hover, the tilt, the site and the hangar door as dials (OrbitView takes a camera model). Demo 1's poster and the validation page's GPU evidence are unchanged (R6, D17 C). On the M5 Pro a grazing ground view keeps 60 previews a second at 736×414 (longest frame 16.8 ms). Left for later: the personnel door, the cross-check against the 1989 USGS map, the Arizona terrain off the main thread and a design pass over the page (above).

### Showcase Demo 1: fly around a black hole (task T14)

**Completed:** branch `ungerik/fly-around-black-hole` (2026-10-25). The site opens with a black hole the reader steers, wider than the prose column on wide screens (at most 64rem, and short enough that the row under it stays on the first screen): drag to orbit, Shift-drag to look around, wheel, pinch and keys to move closer, a field-of-view slider from 30° to 150° in whole degrees, five preset views (Reset, the innermost stable orbit at 6 M, the photon sphere, 2.05 M looking out, 100 M at 30°), flat space and the numbered grid as toggles, an FPS readout over the picture's corner while Show FPS is on, and below the picture the source line, Show FPS and the rate the previews keep at least (Min FPS: 30, 60 or 120 new pictures a second), then the caption; distances are in units of the hole's mass whatever it is. Every change is a new scene revision (`LiveView.update`) on the same device, pipelines and surface: `render::LiveRender` previews it on one of two preview sessions, so a new preview starts while the last one's completion is read back, and retraces the full image once the edits stop, cancelling the rays in flight (`Session::retrace`). The page sizes the previews to the GPU at the reader's Min FPS (`site/src/live/budget.ts`), and the full image waits for 100 ms without an edit: in Chrome on an M5 Pro a drag on a 1496×842 canvas (the 44rem column, measured before the figure grew wider) put 59 to 60 previews a second on the canvas at about four fifths of its pixels, the page painting every frame (longest 17 ms). Preview sessions and textures replaced as the size changes are destroyed at once (wgpu's WebGPU backend frees nothing on drop). The camera stays between 2.001 M and 3 × 10⁴ M (`render::CAMERA_DISTANCE_RANGE`), where no GPU ray ends in a failure class. The sky is a procedural star field with a Milky Way (`"pattern": "stars"`), shaded in WGSL only and exposed for its radiance, so the preview is as bright as the full image; the Milky Way's faint-star density is a cube map the GPU fills once per renderer. The demo's poster is the CLI's GPU column, checked against today's shader by `crates/cli/tests/demo_posters.rs`.

### Keep the live slot for the figure the reader steers

**Completed:** branch `ungerik/fly-around-black-hole` (2026-10-25). A figure in view keeps the page's live slot: one that scrolls into view beside it waits in line on its poster and starts once the holder leaves the view, and a holder with under a quarter of its picture in view gives the slot to a figure that wants it (`site/src/live/slot.ts`). Visibility is the share of the picture in view, not of the figure with its controls and caption. The front page needs no spacer between Demo 1 and the next figure any more.

### Release workflow for the warp-sim binary (task T9)

**Completed:** branch `ungerik/release-workflow` (2026-10-22). A `v*` tag runs `.github/workflows/release.yml`: it builds the CLI for macOS (Apple silicon), Linux (x86-64, glibc 2.35) and Windows (x86-64, static C runtime), checks that the binary reports the tag's version, validates and renders a fixture scene on each platform, and publishes the archives (binary, README, licences, cargo-about third-party notices) with `SHA256SUMS` and the "unsigned" release-notes line. CI checks the dependencies' licences. Signing and notarisation remain, as "Sign and notarise the macOS release binary".

### A GPU tolerance that follows the pixel size

**Completed:** branch `ungerik/error-atlas-live-canvas` (2026-10-20). `diff::tolerance` chooses the step tolerance from the frame's smallest pixel angle with the law the error atlas measures, θ ≈ (A · tol + B) · M / (b − b_c), at the mask's edge; `warp-sim render` and the evidence page use it, and the CLI notes when the f32 floor may reach the line. The floor is the TODO "Lower the f32 floor next to the photon ring".

### Check the evidence page's numbers against data.json in CI

**Completed:** branch `ungerik/error-atlas-live-canvas` (2026-10-20). The page's data is one `diff::evidence::Evidence`; `validation_files.rs` rebuilds every generated block and chart from the committed `data.json`, compares them byte for byte, and checks the page's claims on the committed numbers.

### Share the scene-to-render mapping between the CLI and the evidence page

**Completed:** branch `ungerik/error-atlas-live-canvas` (2026-10-20). `diff::columns` maps a scene onto the oracle job and the GPU job for both, inside the D18 fingerprint.

### Qualify batch size and dispatch budget on the target browser (Chrome)

**Completed:** branch `ungerik/error-atlas-live-canvas` (2026-10-21). The site's local WebGPU test measures the page's longest frame while a full-HD and a 4K frame render in Chrome (16.8 ms at most on an M5 Pro); Safari and Firefox remain, as "Qualify batch size and dispatch budget in Safari and Firefox".
