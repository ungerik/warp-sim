# TODOS

## Infrastructure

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

## Metric compiler

### Input caps for user-supplied metric expressions (milestone 2)

**What:** Expression size and depth limits and a compile timeout before the compiler emits WGSL from editor-typed metrics; the optional render server never compiles user expressions to native code.

**Why:** Section 1 A11 of the eng review: a pathological expression can hang shader compilation in the viewer's browser.

**Context:** `metric-compiler` entry point; limits are checked on the expression tree before emission. Record the chosen limits in the engine explainer page.

**Effort:** S
**Priority:** P3
**Depends on:** The milestone-2 compiler.

## Completed
