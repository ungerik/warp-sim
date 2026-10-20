# TODOS

## Infrastructure

### Release workflow for the warp-sim binary (task T9)

**What:** `.github/workflows/release.yml` that builds the `warp-sim` CLI for macOS, Linux and Windows on a version tag and attaches the binaries to a GitHub Release.

**Why:** The oracle/scene/cli PR ships a distributable CLI with CI but no release pipeline; users can only build from source (deferred at /ship, decision D1 B, 2026-10-18).

**Context:** Distribution Plan in docs/designs/warp-sim.md (GitHub Releases); task T9 in the eng-review task list. The release profile already uses fat LTO. Pairs with the unsigned-macOS note below.

**Effort:** M
**Priority:** P1
**Depends on:** None.

### Move the GPU column of the validation ladder into CI on Mesa lavapipe

**What:** A Linux CI job with mesa-vulkan-drivers that runs the wgpu tests and the diff ladder's GPU column at reduced resolution, recording a "software adapter" row in the error atlas.

**Why:** GPU tests are local-only by decision D7 B (plan-eng-review, 2026-10-18); the committed posters plus the fingerprint check are the only automated guard. This is the recorded upgrade path.

**Context:** See the CI paragraph in docs/designs/warp-sim.md (Distribution Plan) and the decision log entry for D7 B. Trigger: a second contributor joins, or a shader regression reaches a published page. Start from the existing ci.yml; lavapipe f32 results differ from real GPUs, so they get their own atlas row and never replace the Metal row.

**Effort:** M
**Priority:** P2
**Depends on:** The milestone-1 diff harness and atlas rows existing.

### Document unsigned macOS release binaries, then notarise

**What:** First a release-notes line ("unsigned: right-click, Open") in the tag workflow; later Apple signing and notarisation in the release job.

**Why:** Gatekeeper blocks unsigned CLI binaries; a podcast host should not need a support call to run a render.

**Context:** Distribution Plan in docs/designs/warp-sim.md names GitHub Releases for macOS, Linux and Windows. The release workflow (task T9) adds the note; notarisation needs a paid developer account and a signing identity in CI secrets.

**Effort:** S (note) / M (notarisation)
**Priority:** P3
**Depends on:** First tagged release.

## Oracle

### Sparse-probe-first rendering for the browser oracle (milestone 2)

**What:** The in-browser f64 oracle renders every 8th pixel first, then fills in, so a 1 Mpx still shows structure within seconds instead of tens of seconds.

**Why:** Section 4 P2 of the eng review: a 1 Mpx f64 still at 1e-12 tolerance is roughly 4e11 flops [estimated], tens of seconds across 8 workers.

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

**Why:** The GPU column always runs at `render::GpuSettings::default()` (rtol = atol = 1e-6, null tolerance 1e-3); an error-atlas row that sweeps the f32 tolerance needs to vary them without a rebuild.

**Context:** `crates/cli/src/render_cmd.rs` `gpu_column`, `crates/render/src/job.rs` `GpuSettings`. The scene schema is part of the revision id, so a scene section needs `schema_version` 2; CLI flags do not.

**Effort:** S
**Priority:** P3
**Depends on:** The diff harness (task T5) deciding which sweeps the atlas needs.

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

### Active-ray compaction between dispatches

**What:** Compact the indices of still-active rays after each round (prefix sum or an atomic append list) so advance dispatches cover active rays only.

**Why:** A batch keeps dispatching one invocation per ray until its slowest ray terminates; near-photon-ring rays take many more steps than the rest, so late rounds run mostly idle threads (noted as the cost of decision D10).

**Context:** `crates/render/shaders/integrator.wgsl` `advance` and `crates/render/src/dispatch.rs` `submit_rounds`. Measure first: the default scene renders 320×180 in about 4 ms and 3840×2160 in about 85 ms on an M5 Pro (docs/validation.md, Speed), so compaction matters once scenes have long-lived rays (milestone 2 lobes, Van Den Broeck necks).

**Effort:** M
**Priority:** P3
**Depends on:** A scene with long-lived rays to measure on.

### Non-blocking probe readback for the live canvas

**What:** A probe readback through a staging ring that the component polls each frame, like the counter and batch-ray rings, instead of the probe read in `Session::read_frame`, which waits for the GPU.

**Why:** The CLI and the diff harness read probes once at the end; the embeddable component (task T8) wants live probe values without stalling a frame.

**Context:** `crates/render/src/staging.rs` `StagingRing`; `crates/render/src/dispatch.rs` `read_probes` (private since the GPU renderer /ship review; the live canvas needs a public non-blocking one, and an accessor for the progressive image texture, removed there as unused). On the web, `device.poll` is a no-op and map callbacks fire from the event loop, so nothing may block there. The same holds for `Session::end_batch` when both ray-readback slots are pending, for `finish`, `read_frame` and `Renderer::wait_until`, and for the error-scope pops in `Renderer::scoped` (`pollster::block_on`): on wasm32 they must defer instead of waiting (or exist only natively).

**Effort:** S
**Priority:** P2
**Depends on:** Task T8 (the web component).

### Convert the image to 8 bits on the GPU before readback

**What:** A final pass that packs the rgba16float image into 8-bit RGBA (`pack4x8unorm`) in a storage buffer, read back instead of the half-float texture.

**Why:** The CPU conversion (one table lookup per channel) is the largest cost of reading a still back: about 6 ms of 84 ms at 4K on an M5 Pro, single-threaded. Packing on the GPU halves the bytes copied and leaves a plain copy on the CPU (cycle-2 performance review at /ship of the GPU renderer, deferred by the user, D10 A).

**Context:** `crates/render/src/dispatch.rs` `read_frame`, `byte_of_half`, `read_texture`. Only CLI stills and the diff harness read the image back; the live canvas samples the texture.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### Qualify batch size and dispatch budget on the target browser

**What:** Measure one advance dispatch's duration in Chrome, Safari and Firefox on a 2024 laptop GPU and choose `SessionOptions::batch_size`, `rhs_budget` and `rounds_per_submit` for the web build so no dispatch nears the browser's GPU watchdog and the page stays responsive.

**Why:** The design says batch size and budget are "qualified together on the target browser"; the GPU renderer /ship review (2026-10-20, D8 A) accepted shipping T4 without it, because the check needs the web component. Today's defaults are qualified on a native M5 Pro only (4K still in about 85 ms).

**Context:** `crates/render/src/dispatch.rs` `SessionOptions`, `DEFAULT_RHS_BUDGET`, `DEFAULT_MAX_BATCH`; the CLI uses the defaults. Record the chosen values and the measurements in docs/validation.md (Speed).

**Effort:** S
**Priority:** P2
**Depends on:** Task T8 (the web component).

### Keep a session consistent after an error mid-step

**What:** In `Session::step`, mark the batch complete only after `end_batch` succeeds (or mark the session failed on any error), so a caller that keeps stepping after an error cannot reach `done` with that batch's probes and ray readback missing.

**Why:** `step` takes the finished batch out of flight and completes it in the schedule before `end_batch`'s fallible wait; a one-off error there leaves the session half-updated (adversarial review at /ship of the GPU renderer, D15 A). It is narrow today: the crate's own calls run in error scopes and callers stop at the first error, but the live canvas (T8) will keep a session running.

**Context:** `crates/render/src/dispatch.rs` `step_scoped`, `end_batch`; `crates/render/src/schedule.rs` `complete_current`.

**Effort:** S
**Priority:** P3
**Depends on:** None.

### A GPU step floor for distant cameras

**What:** Base the integrator's step-size floor on the ray's distance from the hole (or carry τ as a compensated two-float sum) instead of on |τ|, the time since the camera event, for static metrics.

**Why:** The floor is `STEP_FLOOR_ULPS · ε_f32 · max(|τ|, unit)`, so it grows with the camera's distance: from about 7×10⁴ M away the GPU ends shadow rays STEP_UNDERFLOW where the oracle captures them (1×10⁵ M: 23 of 23 captured probes), and a camera at 2.0000001 M ends every probe NULL_DRIFT_EXCEEDED (adversarial review at /ship of the GPU renderer, D14 A). The CLI now warns when GPU probe rays end in a failure class; the scene validator accepts sky radii up to 10¹⁶.

**Context:** `crates/render/shaders/integrator.wgsl` (the `STEP_FLOOR_ULPS` test in `advance`), `crates/geodesic` (the oracle's floor), `crates/scene/src/validate.rs`.

**Effort:** S
**Priority:** P2
**Depends on:** None.

## Metric compiler

### Input caps for user-supplied metric expressions (milestone 2)

**What:** Expression size and depth limits and a compile timeout before the compiler emits WGSL from editor-typed metrics; the optional render server never compiles user expressions to native code.

**Why:** Section 1 A11 of the eng review: a pathological expression can hang shader compilation in the viewer's browser.

**Context:** `metric-compiler` entry point; limits are checked on the expression tree before emission. Record the chosen limits in the engine explainer page.

**Effort:** S
**Priority:** P3
**Depends on:** The milestone-2 compiler.

## Validation evidence

### A GPU tolerance that follows the pixel size

**What:** Choose the GPU column's integration tolerance from the image's pixel angle (or the camera's, for zoomed views) so the displacement stays under the acceptance line at any size, and qualify the f32 noise floor it reaches.

**Why:** At the default 10⁻⁶ the black-hole scene meets the 0.5 px line up to about 960×540 but reaches about 0.85 px at 1920×1080 and 1.75 px at 3840×2160: the error is an angle near the photon ring, and larger images have smaller pixels (adversarial review at /ship of the GPU renderer, D13 A; the page's "Precision at larger sizes" shows it). 3×10⁻⁷ brings full HD to about 0.36 px, close to what f32 resolves.

**Context:** `crates/render/src/job.rs` `GpuSettings::default`, `crates/cli/src/render_cmd.rs` `gpu_column`; the error atlas of task T5 and the provisional 0.5 px line (docs/designs/warp-sim.md, milestone-1 criteria).

**Effort:** M
**Priority:** P1
**Depends on:** Task T5 (error atlas).

### Check the evidence page's numbers against data.json in CI

**What:** Move the generated-block formatters of `crates/diff/tests/validation_page.rs` into the `diff` library, so `validation_files.rs` rebuilds every generated block of docs/validation.md from docs/validation/data.json and compares them byte for byte.

**Why:** CI checks that the page's provenance, fingerprint rows and scene revisions match data.json, but not the measured numbers in the tables; a hand edit or a merge that mixes two generations passes (cycle-3 red team at /ship of the GPU renderer, deferred by the user, Q3 A).

**Context:** `crates/diff/tests/validation_page.rs` (`scene_block`, the referee, metric-probe and performance blocks), `crates/diff/tests/validation_files.rs` `page_and_data_come_from_one_run`.

**Effort:** S
**Priority:** P2
**Depends on:** None.

### Share the scene-to-render mapping between the CLI and the evidence page

**What:** Move the mapping from a scene file to the oracle `Job` and the GPU `GpuJob` (today `crates/cli/src/job.rs` `inputs`/`gpu_job`, copied as `oracle_job`/`gpu_job` in `crates/diff/tests/validation_page.rs`) into a library crate both use.

**Why:** The page says every scene file renders on its own with `warp-sim render`; the copy keeps that true only by hand, and `crates/cli` is not in the evidence fingerprint, so a change to the CLI's mapping would break the claim with CI green (cycle-3 red team, user chose this over fingerprinting the CLI, Q4 B).

**Context:** `crates/cli/src/job.rs`, `crates/diff/tests/validation_page.rs`, `crates/diff/src/stamp.rs` `FINGERPRINT_PATHS` (the shared crate joins it).

**Effort:** S
**Priority:** P2
**Depends on:** None.

## Completed
