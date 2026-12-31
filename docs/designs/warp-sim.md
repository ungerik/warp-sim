# Design: warp-sim — a curved-spacetime renderer and inverse-engineering lab

warp-sim is a real-time GPU ray tracer for curved spacetime plus an offline, high-precision reference renderer. A user takes a spacetime metric, known or sculpted by hand, and sees exactly what it does to light and matter. The long-term goal is the inverse: compare the picture with an observation and search for geometries that reproduce it.

This document holds what the code and the other documents build on: the premises, the architecture, the validation referees and the numbered decisions. Work that is still open is in [`TODOS.md`](../../TODOS.md). Demo 6 has its own design, [`s4-demo.md`](s4-demo.md), and so has the debug view, [`debug-view.md`](debug-view.md).

## Constraints

- It must run in a browser tab, and natively for long renders.
- WGSL has no f64 and Apple Metal has no double precision at all, so no GPU path can be the precision authority on every platform; the CPU f64 oracle is.
- WebGPU has no hardware ray tracing, bindless resources, texel buffers or 64-bit atomics. Compute geodesic marching needs none of them.
- A browser's GPU watchdog kills long dispatches, so frames tile their work and long renders run progressively.
- The affinely parametrised geodesic equation is numerically unstable for warp metrics (Müller and Weiskopf 2011, [arXiv:1107.5650](https://arxiv.org/abs/1107.5650)); the integrator uses the non-affine form.
- Binary mergers have no analytic metric. SXS publishes waveforms and horizon data only, so merger scenes need grid output of a numerical-relativity code (lapse, shift, 3-metric) or a post-Newtonian approximation.
- Hull meshes must be original or licence-safe. The hull is only a surface rays hit; the physics lives in the metric.

## Premises

Code and documents cite these by number.

1. **Metric in, camera image out.** The user supplies or tunes a spacetime metric; the tool renders what a real camera at a given place and time records.
2. **Credibility starts with a known answer.** Schwarzschild is checked against Bruneton's deflection tables, Darwin's formula and a committed Gyoto probe-ray fixture; Kerr against its own referees. Metrics with a closed form, including closed-form lobes with a fixed profile such as Demo 6's bubble, may be shown before they pass the full validation ladder: each passes the SymPy referee before it renders, and its scenes say "preview" until they pass. Painted and sampled fields stay gated by the reconstruction proofs.
3. **The first witness account is the Lazar S4 hover test.** A disc of about 16 m by 5 m hovering a few metres up, seen from directly below and from the side. The three versions of the visibility claim (1989 from the axis only, 1991 a heart-shaped full envelope, 2019 under or not under) are three configurations, not one.
4. **The core is the metric-provider contract and an independent reference path, not a data structure.** The renderer integrates geodesics against a `MetricProvider` whose contract fixes the global chart, the reconstruction rules, the integrator's behaviour at cell faces and the revision semantics. Analytic metrics are evaluated directly in the shader; sampled metrics live in the two structures described under "Sampled backend". How this changed: the first plan made an octree the universal core, in which each cell would carry rays across itself. That is a function of position and direction, far larger than the cell, and octrees add irregular lookups and divergence on a GPU. The second plan was a 4D spacetime tree; three independent reviews (`docs/reviews/spacetime-tree-review.md`) found that it left the reconstruction between samples undefined and was not a tree once refinement varied in time. The contract plus two standard structures replaced it.
5. **Effects that are not curvature are separate, labelled layers.** Plasma glow, heat shimmer, sensor noise and camera optics have their own physics and never blend into the GR image. Overlays that follow from the metric (Doppler shift, tidal gradient, horizon temperature) belong to the GR layer.
6. **Honest optics, open metric space.** Given a metric, the GR layer renders exactly what it does; there is no art-direction knob. Labelled non-GR layers are off by default, with two page-level exceptions: the film look (a disk without its Doppler and gravitational shifts) opens on in the black-hole page's Interstellar figure (decision R17, the Interstellar figure opens in the film look), and the warp voyage page (`voyage.html`) opens with bloom and auto-exposure on (optical vignette stays off). Arbitrary curvature control itself is granted: any metric may be tried, also one with no known source. Energy conditions and exoticness are shown as diagnostics, never used as vetoes. They come in two modes: Mode A, "unknown classical source", shows what no miracle bypasses (energy budget, horizon and Hawking readout, chronology checks, energy-flux causality, a gauge of where semiclassical gravity makes no prediction, an informational comparison with Casimir energy); Mode B, "engineered quantum vacuum" (not built yet), is opt-in and adds the quantum inequalities.
7. **Browser first via WebGPU, delivered as explainer pages.** The deliverable is an embeddable renderer component inside web explainers, with the editor as one page among them. The oracle also runs in the browser, as WASM in web workers. A native CLI from the same code is the development harness.
8. **Open research.** Code, sources and evidence are public in this repository.
9. **The CPU f64 oracle is the reference.** Adaptive Dormand-Prince with absolute and relative tolerance 1e-12 and null-constraint monitoring. It shares the metric definitions with the GPU path, is the first column of the validation ladder, and is itself checked against external referees per scene class.
10. **Metrics are defined once where compiled, and checked by SymPy everywhere.** Schwarzschild, Kerr and the flat-slice warp bubbles are compiled from one symbolic definition to f64 Rust and f32 WGSL, derivatives included, and checked against hand-written forms and SymPy. Charged black holes (Majumdar–Papapetrou), wormholes and the black bounce are hand-written Rust and WGSL pairs; every metric is checked by SymPy.
11. **Impressive images and interactive scenes first, pixel-perfect correctness second** (R15). A new scene ships as a labelled preview and is validated afterwards; the only gates are the cheap ones in premise 2. The milestone-1 harness keeps running in CI, and the oracle stays the authority for every scene that leaves preview.

## Architecture

### Crate dependency graph

```text
┌─────────────────┐
│ metric-compiler │  symbolic expressions + AD, emits f64 Rust & f32 WGSL
└────────┬────────┘
         │ build time ([build-dependencies])
         ▼
┌─────────────────┐                                    ┌─────────────┐
│     metric      │  MetricProvider tier 1/2;          │     fit     │
└────────┬────────┘  Analytic | Sampled                │ placeholder │
         ├─────────────────────────────┐               │ (no deps)   │
         ▼                             ▼               └─────────────┘
┌─────────────────┐           ┌─────────────────┐
│    geodesic     │           │      scene      │  canonical JSON, validation,
└────────┬────────┘           └────────┬────────┘  BLAKE3 revision ids
         ├──────────┬──────────────────┤
         ▼          ▼                  ▼
┌─────────┐  ┌──────────┐       ┌────────────┐
│ oracle  │  │  render  │       │   layers   │  curvature, Mode A,
│ f64 CPU │  │ wgpu f32 │       │            │  particles, GR overlays
└────┬────┘  └────┬─────┘       └─────┬──────┘
     └─────┬──────┘                   │
           ▼                          │
     ┌───────────┐  (also uses scene) │
     │   diff    │  validation ladder │
     └─────┬─────┘                    │
           ├──────────────────────────┤
           ▼                          ▼
     ┌───────────┐              ┌───────────┐
     │  server   │              │    web    │  WASM bindings (live canvas,
     │ warm GPU  │              └───────────┘  oracle workers, editor API)
     │ + MCP     │
     └─────┬─────┘
           ▼
     ┌───────────┐
     │    cli    │  native `warp-sim` binary (also uses diff, oracle, render, scene)
     └───────────┘
```

Every crate below `metric` depends on `metric` (and `geodesic`, except `scene`); `diff`, `server`, `web` and `cli` also depend on `scene`, `oracle` and `render`. Where the lines of `geodesic` and `scene` join, only `layers` uses both: `oracle` and `render` do not depend on `scene`. Only `[dependencies]` and `[build-dependencies]` from `crates/*/Cargo.toml` are shown (`dev-dependencies` are omitted).

### Validation ladder data flow

```
generator f(x) ─┬─► direct f64 eval ──► oracle integrate f64 ──► image A (reference)
                │
                ├─► sample ADM on bricks ──► C1 reconstruct ──┬─► oracle integrate f64 ──► image B
                │   (milestone 2)                             │        Δ1 = B−A  (reconstruction error)
                │                                             └─► GPU integrate f32 ──► image C
                │                                                      Δ2 = C−B  (quantisation + integration)
                └─► (milestone 1: no sampling) ─────────────► GPU integrate f32 ──► image C'
                                                                       Δ = C'−A  (the milestone-1 heatmap)
```

### Render dispatch and revision loop (milestone 1)

```
scene.json ──canonicalise──► revision id R ──► parameter buffer[R] (pinned while rays of R are active)
                                                      │
   camera ──► ray batch (state buffer: x, k, h, rhs_count, class=ACTIVE, rev=R)
                                                      │
        ┌──────────── dispatch: ≤ N RHS evaluations per ray ◄──────────┐
        │   metric_at / geodesic_accel (WGSL, @group(1) = params[R])   │
        │   step clip, null re-projection, class checks                 │
        ▼                                                               │
   class ∈ {SKY, FAR_SKY, CAPTURED, DISK, HULL, GROUND, TRAPPED,        │
            MAX_STEPS, STEP_UNDERFLOW, NULL_DRIFT_EXCEEDED,             │
            OUT_OF_DOMAIN, INVALID_METRIC}?                             │
        │ yes: write image + diagnostics (class, steps, rev)            │ no: ACTIVE, keep state
        └───────────────────────────────────────────────────────────────┘
   edit while active ──► new revision R' ──► params[R'] ; rays of R finish on R or are CANCELLED
   device.lost / uncapturederror ──► poster + "GPU unavailable" label + retry
```

### Stack

- **Rust** for everything shared and heavy: metric core, integrators, oracle renderer, GPU renderer via wgpu, render server. One workspace.
- **WGSL** shaders, identical in browser and native.
- **Browser:** the Rust core compiled to WASM with WebGPU for the real-time path; editor UI in TypeScript and React. The CPU f64 oracle also compiles to WASM unchanged (WASM has native f64) and, from milestone 2, runs in a pool of web workers on the client (one independent WASM instance per worker, tiles in and pixel buffers out via postMessage as transferables, no SharedArrayBuffer, so no COOP/COEP headers are needed on the static host), so the diff heatmap and single reference stills are computed on the reader's own machine and the server carries no per-user render load.
- **Native:** the same crates as a CLI (headless wgpu and the CPU oracle) for development, batch stills, documentary-quality renders and video export; the CLI is the primary development harness in milestone 1. The local server (`warp-sim batch`, `warp-sim mcp`) keeps a warm GPU for agents and batch jobs; the site does not need it.
- Go is not used in the renderer core: the shared core must run in the browser and wgpu is the only mature dual-target path.

### Crate layout

- `metric`: `MetricProvider` trait with two tiers. Tier 1, needed by the integrator: metric tensor and inverse at a 4-position, the geodesic acceleration (the Christoffel symbols already contracted with the ray momentum, so the compiler can simplify the whole expression), stationarity frame, validity flag; the full Christoffel tensor is a separate test-and-diagnostics entry point, and a unit test asserts the acceleration equals its contraction. The same contract exists on the WGSL side as a fixed function set (`metric_at`, `geodesic_accel`, `metric_valid`) plus a fixed scene-parameter buffer layout; the render pipeline is assembled from a metric module and an integrator module at creation time, with an environment module between them since Showcase Demo 6 (the star sky, or the desert's ground, hull and sky; `docs/designs/s4-demo.md`, D11 B), and the milestone-2 compiler emits into that interface. Tier 2, needed by diagnostics and overlays: second derivatives, from which a `curvature` module derives Riemann, Ricci, Einstein tensor and the implied stress-energy, energy-condition checks and tidal tensor. How each backend supplies tier 2: `Analytic` from closed-form second derivatives (compiler-emitted from milestone 2; milestone 1 has no tier-2 consumer and ships tier 1 only); `Sampled` never stores or returns second derivatives: curvature is computed from the generating function by automatic differentiation at the query point when a generator exists, and from finite differences with guard zones at faces for ingested data only, where the cost diagnostics are labelled "sampled, second-order accurate". Backends: `Analytic` (milestone 1), `Sampled` (quasi-static brick grid in milestone 2, Berger-Oliger levels in milestone 4 to 5). `Numerical` is an ingestion path that resamples solver output (lapse, shift, spatial metric, extrinsic curvature on slices and levels) into the Sampled structures, not a separate evaluation path. Schwarzschild, Kerr and the flat-slice warp bubbles are compiled from one symbolic definition to f64 Rust and f32 WGSL by `metric-compiler` at build time (`crates/metric/build.rs`); the charged black holes (Majumdar–Papapetrou), wormholes and black bounce are hand-written Rust and WGSL pairs. Every metric is checked by the SymPy referee.
- **Metric composition rule for sculpted lobes.** Lobes are not superposed metrics. A scene metric is one background (Minkowski, or a black hole) plus a sum of compactly supported perturbations composed in ADM terms in the global chart: lobes add to the background shift vector, lapse lobes add to the background lapse, and the spatial metric is the background's (or the routing shell's in its support). Lorentzian signature follows for any background and any shift as long as the summed lapse stays positive and the spatial metric stays positive-definite. On a Minkowski background the shift-vector lobe family is the Alcubierre form, ds² = −dt² + Σ(dxⁱ − βⁱ dt)², with det g = −1 for any finite β. Free-form sculpted fields are painted as ADM primitives too, never as g_μν components, because interpolating g_μν between valid samples can leave the Lorentzian class (two valid shift metrics with β = +2 and β = −2 average to a positive-definite matrix). Every Sampled cell carries a validity flag that certifies the reconstruction over the whole cell, not only at its samples: positive lapse, positive-definite spatial metric, det g below a negative margin. Rays entering an invalid cell terminate with class INVALID_METRIC, the Tree cells view paints invalid cells, the diagnostics report the invalid volume fraction, and the fit treats any invalid volume as infinite loss.
- `geodesic`: ray state is the 4-position x^μ and the affine 4-momentum k^μ = dx^μ/dλ (never a coordinate velocity), so frequency shifts are g_μν k^μ u^ν against any observer u; the integrator advances in coordinate time t with dλ/dt = 1/k^t (the Müller and Weiskopf reparametrisation, Appendix B of [arXiv:1107.5650](https://arxiv.org/abs/1107.5650)), which adds the corresponding term to the k update and is what keeps the step finite at a bubble wall; null re-projection restores g(k,k) = 0 using the time component. Non-affine geodesic integrator generic over null and timelike, adaptive step driven by per-cell bounds, steps and stages clipped to cell faces with re-evaluation across them, null re-projection at crossings, null-constraint monitoring, termination classes shared by both integrators and written to the diagnostics texture: SKY (code 1), FAR_SKY (code 12, a ray that leaves into a wormhole's other universe), CAPTURED (code 2; crossed the horizon: in horizon-penetrating coordinates a ray is captured when r < r_h(1 − δ) with δ a stated scene parameter, so it never marches toward the singularity), HULL (code 3; on the GPU since Showcase Demo 6, in the oracle from milestone 3), GROUND (code 11; an environment's ground, Showcase Demo 6, render only), TRAPPED (code 10; a ray caught at a warp bubble's flow horizon or in its slow-clock core, in both integrators since Demo 6's T21), DISK (code 13; crossed the thin equatorial accretion disk `z = 0` inside `[r_in, r_out]` before settling on the sky or horizon, in both integrators with first crossing radius compared on `docs/validation.md`), MAX_STEPS (code 4), STEP_UNDERFLOW (code 5), NULL_DRIFT_EXCEEDED (code 6), OUT_OF_DOMAIN (code 7), INVALID_METRIC (code 8), plus the in-flight and cancellation states ACTIVE (code 0) and CANCELLED (code 9); CAPTURED and MAX_STEPS are distinct so a stalling integrator is visible as its own class. The f64 Rust implementation is the reference; the WGSL f32 integrator is a separate hand-written implementation whose drift is bounded by the `diff` harness (the milestone-2 compiler generates the Schwarzschild, Kerr and flat-slice metrics for both, not the integrators).
- `oracle`: CPU f64 renderer, Dormand-Prince with absolute and relative tolerance 1e-12 and null-constraint monitoring (tolerance-bounded, not exact), hand-written so steps can later be clipped to brick faces and mirrored in WGSL, with `ode_solvers::Dop853` as a dev-dependency referee integrating the same right-hand side on the milestone-1 probe rays (agreement to a relative 1e-10 in position and momentum is a CI test); embarrassingly parallel over pixels, exposed as a pure tile function (scene revision, camera, tile in; pixels and diagnostics out) with no threading inside the crate: the `cli` drives it with rayon and `web` drives one instance per worker, so the same function body runs natively and as WASM; produces stills, posters and probe-ray traces.
- `render`: wgpu compute renderer. One invocation per pixel, ray state in registers within a dispatch and in a persistent ray-state storage buffer across dispatches (position, momentum, step size, step count, termination class, revision id); each dispatch advances every active ray by at most a fixed budget of right-hand-side evaluations (attempted steps including rejected trials, not accepted steps; since 2026-11-21 a live view's preview spends as many times more per ray as it has fewer rays than the batch of the image it previews (counted as at most 524,288 rays, raised from 262,144 on 2026-12-12), at most 8 times by default, so its dispatch does at most the work of one of that image's: `SessionOptions::budget_batch`, `docs/performance.md`), and the controller's current step size and last rejection are part of the persisted ray state, so dispatch time is bounded regardless of scene and the watchdog is never the limit; batch size and budget are qualified together on the target browser; finished rays are written to the rgba16float image and rgba32uint diagnostics textures and the image refines progressively; the scene-parameter buffer is pinned per revision until that revision's rays finish or are cancelled; the ray-state buffer is sized per ray batch, not per frame (a ray state is 112 bytes since T21, which added the trap clock and the start energy to T4's 96, so a full 1080p frame would be about 230 MB; batches default to at most 2^20 rays, about 117 MB, within one storage binding), with the batch size a device-qualified parameter; the finished-ray counters and batch-ray readbacks go through rings of staging buffers so no dispatch waits on a map (batch-ray readback is native-only for now: draining its ring blocks, which a browser cannot), while probe rays are read once at the end of a still for now (non-blocking probe readback for a live figure that shows probe values is a milestone-2 TODO; the live canvas of T8 shows the image only).
- `scene`: scene format with observers, cameras (pinhole, modelled FLIR and phone sensor later), hull hit surfaces (analytic shapes, SDFs, later meshes), an environment (the ground from height assets named by their BLAKE3 hash, the sun and the S4 hangar doors; Showcase Demo 6), a thin accretion disk (from the showcase), test-particle sets, observation targets, time range, and the sky: a sphere at a declared radius r_sky (default 1e4 M) on which a ray terminates SKY with its exit direction recorded, painted with the numbered grid (the validation sky), from the showcase a star sky looked up by the exit direction (T14 shipped it as a procedural star field with a Milky Way, `"pattern": "stars"`), or a picture sky (`"pattern": {"image": {"asset": "<hash>", "projection": "panorama" | "mirrored"}}`, GPU column only, backed by `assets/<hash>.png`, `.jpg` or `.jpeg` beside the scene file; an all-sky photo map is now possible through it). Format: JSON via serde with a canonical form (sorted keys, shortest round-trip floats, no NaN or infinity, a `schema_version` field, unknown fields rejected); the revision id is the BLAKE3 hash of the canonical bytes, computed by one Rust function that the editor calls through WASM, so the CLI and the editor can never disagree on an id.
- **Observation target model** (milestone 3, not built yet). A target is an observer pose (position, time, orientation, field of view, camera model) plus a measurable predicate with a target value or range and a tolerance. Every predicate yields one scalar so the loss can score it. Predicate types: `hull_visible_fraction` (fraction of the hull's solid angle whose rays end on the hull rather than the sky); `visibility_map` (root-mean-square distance between that fraction as a function of observer offset from the axis and a target curve); `image_count` (number of disjoint hull images); `apparent_jump_max` (largest angular jump of the apparent position between consecutive frames at a stated frame rate, computed from the apparent-versus-true track); `apparent_jump_count` (number of such jumps above a stated angular threshold over the observation window); `dark_disc_radius` (angular radius of a region receiving no background rays); `background_displacement_max` (largest angular displacement of background rays outside a stated falloff radius, target 0); `apparent_angular_size` (angular extent of the hull's image, or of the pocket neck's lensed image, as seen by the observer); `neck_radiance` (apparent brightness temperature of a pocket neck seen from outside, from emitting interior surfaces carried along geodesics with frequency shift). The five Lazar targets: T1 underside invisibility with edge recovery, two targets sharing one scene: `hull_visible_fraction` below 0.1 for the observer on the axis, and above 0.8 for the observer offset by one hull radius (provisional offset, the 1989 account gives none; listed under Open Questions); T2 crowd visibility, `visibility_map` for Omicron and Delta presets; T3 heart-shaped envelope, `hull_visible_fraction` below 0.1 from a sphere of observers; T4 bench black disc, two targets: `dark_disc_radius` for the dark core, and `background_displacement_max` of 0 within tolerance outside the falloff radius; T5 apparent step motion, `apparent_jump_count` of at least one jump above 1 degree at 30 frames per second over a 10 second window, plus `apparent_jump_max` as a reported value, for a self-luminous craft at kilometre range. The fit minimises the sum over targets of squared residuals normalised by each tolerance, with any invalid-metric volume scored as infinite; an optional cost term (negative energy total) has weight zero by default so cost never vetoes, it only ranks.
- `diff`: the validation ladder. Three columns, two deltas: direct f64 evaluation of the generator (reference), the sampled reconstruction integrated in f64 (delta one is reconstruction error), the sampled reconstruction integrated on the GPU in f32 (delta two is quantisation and integration error). If the oracle rendered from the same sampled reconstruction as the GPU, their agreement would validate nothing about the reconstruction, hence the first column. Outputs, each stamped with scene revision id, the evidence fingerprint (tree hash of `crates/metric-compiler`, `crates/metric`, `crates/geodesic`, `crates/oracle`, `crates/render`, `crates/diff`, `crates/scene`, `fixtures/gyoto`, `fixtures/bruneton` and `Cargo.lock`, decision R14 / D18 A (what the evidence fingerprint covers)), adapter name and commit: pixel displacement heatmap, classification flips, null drift per face crossing, travel-time and frequency-shift deltas, and the error atlas with each row tagged by the milestone that first populates it (photon ring, long weak-deflection paths and temporal stability under sub-pixel camera motion in milestone 1; warp-wall gradients and caustics in milestone 4). For ingested data: source-resolution studies and reported source uncertainty. External referees per scene class are listed under "Validation referees".
- `layers`: GR overlays computed from the metric (frequency shift, tidal gradient, local horizon-temperature proxy, curvature invariants, energy conditions, clock rate; the Unruh wall-temperature overlay and `flux_concentration` of ambient light with an air-breakdown threshold are not built yet); labelled non-GR layers (corona glow from an RF model, heat shimmer, sensor model, kinematic cross-section hulls — not built yet, aside from Demo 6's corona glow, the warp voyage's camera optics and the showcase's film look, the disk without its Doppler and gravitational shifts, as in the film Interstellar) as separate passes, off by default except on two demo pages: the Interstellar figure opens in the film look (decision R17, the Interstellar figure opens in the film look), and the warp voyage page (`voyage.html`, `site/src/components/voyage.tsx` and `site/public/demo/voyage.json`) opens with bloom and auto-exposure on (optical vignette stays off).
- **Quantum-plausibility layer** (in `layers`, computed from `curvature`), two modes, each diagnostic tagged hard (theorem with stated assumptions) or estimate. Mode A, "unknown classical source", on by default: energy-condition maps over all sampled observers shown as an exotic budget; the ADM identities (flat-slice warp metrics have zero ADM energy and non-positive integrated density, so the dominant energy condition fails somewhere); the horizon readout (locus where the bubble shift reaches c, outgoing null expansion, surface gravity, Hawking temperature, instability time, marked "uncontrollable from inside"); chronology checks (positive lapse and positive-definite spatial metric on a global foliation exclude closed timelike curves; superluminal legs flagged CTC-capable by composition); the energy-flux causality test (spacelike T^{0i} means superluminal energy transport is required); the reliability gauge (minimum curvature radius below about 100 Planck lengths or peak density above 10⁻³ of the Planck density renders "no prediction" instead of an image); and the source-gap meter, an informational comparison of the required energy density with Casimir energy. Mode B, "engineered quantum vacuum" (not built yet; only an unused enum variant exists in `crates/layers/src/plausibility.rs`), opt-in with field content as a parameter: worldline and null-contracted quantum inequalities, the smeared null energy condition, the quantum-interest ledger. The classical energy-condition theorems are bypassed by the granted miracle and become specifications; horizon-flux instabilities, the undefined stress tensor at a compactly generated chronology horizon, and the generalized-second-law argument are not bypassed and are shown in Mode A. Formulas, thresholds and sources: `docs/research/quantum-limits-on-spacetime-engineering.md`.
- `fit` (milestone 3, a placeholder so far): observation targets to metric parameters: gradient-free search first (the renderer is deterministic and cheap per candidate), differentiable later. The search scores candidates on the GPU path; every reported candidate, degeneracy map and predicted viewpoint is re-scored by the f64 oracle before it is shown, because the oracle is the precision authority and a candidate that passes only in f32 is a GPU artefact, not a result. Outputs candidate families, degeneracy maps, cost diagnostics, predicted viewpoints.
- `metric-compiler` (milestone 2): metrics as symbolic expressions with automatic differentiation, emitting f64 Rust and WGSL with Christoffels. An in-house expression tree; Symbolica is excluded by its licence and no other Rust or Julia symbolic tensor package exists. SymPy is the referee in CI. Composed scenes with N entities are evaluated in WGSL by a loop over a parameter buffer with a fixed maximum entity count, not one shader per entity count. The expression tree needs a let-bound subexpression node for quantities defined implicitly, because the Kerr-Schild radius solves r⁴ − (x² + y² + z² − a²) r² − a² z² = 0 and is not a closed-form expression in the coordinates. The milestone-2 spike measures WGSL instruction count, compile time and occupancy for compiled Kerr against the hand-written form and names the fallback (common-subexpression elimination, or a compact analytic Christoffel form) if rays per second regress.
- `cli`: native command-line renderer over `oracle` and `render`: scene in, stills or image sequences out; the development harness and the path for long renders. Error paths: a missing GPU adapter is reported as "no adapter, oracle only" and the GPU columns are skipped, never a panic; long oracle renders checkpoint finished tiles to disk and resume; scene-file validation errors name the entity path and the failing constraint (unknown entity, parameter out of range, summed lapse not positive).
- `server`: the warm GPU engine behind `warp-sim batch` and the local MCP server ([`docs/agent-cli-mcp.md`](../agent-cli-mcp.md)); same crates, no separate physics.
- `web`: WASM bindings for the real-time path and for the oracle in web workers; the embeddable renderer component (scene file, camera, timeline position, view mode in; play, pause, scrub, camera control out; deterministic keyframed timelines); from the showcase the component takes pointer, wheel and key input for orbit, zoom and field of view and shows per-scene sliders, renders at reduced resolution while the camera moves and refines when it rests, and treats a camera or slider change as a new scene revision whose predecessor's rays are CANCELLED; the TypeScript and React editor; the explainer pages. Error paths: the component handles `device.lost` and `uncapturederror` by showing the figure's poster with a visible "GPU unavailable" label and a retry; a worker that dies (out of memory, crash) is detected and its tile reassigned; a scene revision that fails validation keeps the previous revision live and reports the entity path.

### Sampled backend: provider contract, two modes, proof gates

This replaces the earlier "4D spacetime tree" design after three independent reviews (Claude, Codex, and a third agent with arithmetic counterexamples); the review record and the disagreement log are in `docs/reviews/spacetime-tree-review.md`. The intuition survives: sampled metrics need an adaptive structure and time resolution must vary by region. The structure that was written down did not: it left the reconstruction between samples undefined, it was not a tree once spatial refinement varied in time, it assumed a stationary frame that composed scenes do not have, and it asked one structure to be two.

**Provider contract (all backends).**
- One global chart with a global time function, guaranteed by positive lapse and a positive-definite spatial metric in ADM form; horizon-penetrating coordinates (Kerr-Schild family) for black-hole backgrounds, in the orientation the tracing direction needs: outgoing (time-reversed) Kerr-Schild for backward null rays, so shadow rays cross the horizon and terminate CAPTURED instead of creeping toward it, and ingoing Kerr-Schild for forward-time timelike particles; the Analytic generator exposes both and the provider declares which chart it serves per tracing direction; a declared root spacetime domain with explicit out-of-range behaviour; direction-independent 4D point location with a cached current cell.
- Reconstruction: a sampled metric is one C1 reconstruction per brick of ADM primitives (lapse, shift, spatial metric). The basis is chosen before any cell layout (recommendation: cubic B-spline on bricks; Hermite cubics can overshoot and need per-cell bounds). Christoffel symbols are obtained by differentiating that reconstruction; there are no separately stored or returned derivative fields, because independently interpolated g and ∂g give a connection that is not metric-compatible and the null condition drifts even under exact integration (the counterexample gives a drift rate of 0.5 on a trivial generator). Fine-face values at hanging nodes come from the coarse reconstruction, so values are not generator-exact there. No second derivatives in the structure.
- Lorentzian by construction: interpolating ADM primitives keeps positive lapse and a positive-definite spatial metric; interpolating g_μν does not. The validity flag certifies the reconstruction over the cell.
- Integrator: ray state is cell-relative (brick id plus local offset, rebased at every crossing, momentum scaled to cell size) in the one global coordinate basis, never a per-cell tetrad; steps and every integrator stage are clipped to the next face, re-evaluated on the far side, and the momentum is re-projected onto the null cone at each crossing; per-cell bounds (maximum Christoffel magnitude, minimum lapse, validity, empty flag) drive step control; cell size is never used as an error bound.
- Revisions and history: scene state is an immutable revision; an edit publishes a new revision atomically; rays and fit evaluations in flight finish on the revision they started or restart; every rendered pixel and fit score carries its revision id. Backward rays need metric and object history, and near-trapped rays need far more of it than distance over c suggests; missing history terminates a ray with class OUT_OF_DOMAIN, never silently as sky or capture. Dependencies between generators and cached data are tracked explicitly. Light-cone pruning is not an invalidation mechanism: it has no consumer in this plan, and in numerical-relativity data gauge modes travel outside the coordinate light cone while constraint changes are elliptic.

**Two structures, not one.**
- A bounds and validity structure for every backend, analytic ones included: coarse bricks holding per-cell bounds so a ray takes one step across flat space and small steps near a wall without trial steps. Built in milestone 2.
- A metric storage structure only for fields with no closed form: painted curvature fields and ingested numerical data. Direct evaluation of the generator is the default for analytic sources. The benchmark question is at what source count storage beats evaluation; the expected answer for three lobes is "it does not".

**Two modes, both standard.**
- Quasi-static mode, for editor scenes. A backward ray crosses the Lazar scene in about 0.1 µs; a slider or hover ramp changes the metric over seconds, so the metric is static to one part in 10⁷ during a ray's flight. One 3D sparse brick grid per frame, rebuilt only where a generator changed. Slow timelike test particles see the metric change over seconds and are served by the per-frame sequence.
- Relativistic mode, for dynamics on light-crossing timescales: mergers, near-c bubble ramp-ups, wormhole dynamics, the horizon-escape stress scene. A Berger-Oliger level hierarchy, the numerical-relativity standard: each spatial refinement level has its own time step and finer levels subcycle. It has unique parents, full coverage and defined prolongation in space and time, and it is the native layout of Einstein Toolkit, GR-Athena++ and AthenaK output, so ingestion is a format match. There is no per-cell independent time axis.
- The scene declares the ratio of light-crossing time to metric-change time; far below one selects quasi-static mode.
- Three distinct things are often bundled under "time", and only one of them needs time levels. (i) A time-dependent metric: the provider is queried at the ray's event, position and time together, so backward rays see every source at its retarded position automatically; this costs nothing. (ii) Parametric motion of a cached source: a prescribed lobe moving at velocity v is β(x − vt), a 3D cache in the source's rest coordinates queried with a time-dependent offset, and two relativistic bubbles at different velocities, or two Kerr holes carried along trajectories as boosted Kerr-Schild fields, are two such caches composed in the global chart by the ADM rule; correct rendering, no 4D storage, no per-frame rebuild. (iii) A field whose shape changes on light-crossing timescales in a way that is not a known transformation of a cached shape: a ramping or accelerating bubble, a throat opening, sources interacting nonlinearly in evolved data, any ingested history. Only (iii) needs the Berger-Oliger levels. The per-frame rebuild of quasi-static mode exists for slow shape changes (a slider) where rebuilding the affected source's cache is cheaper than storing a history. Several relativistic movers therefore force time levels only when they interact (the evolved tier) or when one of them changes shape.
- Frames: one global chart. Every source is an ADM-primitive generator with a worldline in that chart; a lobe moving at velocity v is β(x − vt), a valid time-dependent shift that stays Lorentzian under summation. A per-source cache in comoving coordinates is a storage trick only. Stationarity is a verified property of the composed provider, never declared by a lobe: a single bubble is not stationary once a background or boundary exists.

**GPU shape and budgets.** Leaves are dense bricks (4³ or 8³ samples) in Morton-ordered pages under a shallow index (dense top grid plus one or two levels); each ray caches its current brick; neighbour links on bricks; bounded depth; the full integrator query is benchmarked, not an isolated lookup. Storage is paged across bindings of at most 128 MiB (the WebGPU default storage-binding limit), higher limits are requested at device creation with a fallback, and a guaranteed low profile is defined. The byte-level layout (samples, topology, bounds, flags, double buffers, staging) is computed, not asserted; with ADM primitives and only the components a generator varies, a shift-lobe scene stores 3 to 10 floats per sample instead of 150. Live slider edits resample a fixed topology into a second buffer with a device-qualified target of 100 ms; topology changes rebuild asynchronously in dependent passes (error estimation, split decisions, balancing, allocation, compaction, sampling, certification) and publish atomically; the previous revision stays valid until then.

**Refinement criterion.** Tolerances on the reconstructed primitives and on the connection, conservative per-cell error estimators, 2:1 balance, maximum depth, deterministic degradation when the memory budget is hit.

**Proof gates.**
- Static reconstruction proof (milestone 2, before any scene uses the quasi-static backend): a static analytic field (the first lobe) sampled at several resolutions; convergence of travel time, frequency shift, deflection and classification against direct f64 evaluation at the expected order; null drift per face crossing bounded.
- Time-dependent reconstruction proof (gate before milestone 4): one genuinely time-dependent analytic field (a linearised gravitational-wave pulse or an accelerating bubble) sampled with unequal time levels and coarse-fine crossings; the same convergence measures.
- Adversarial benchmark rows added to the direct-versus-sampled benchmark: independently moving sources, time-dependent refinement, nonconforming time faces, invalid sculpted regions, regridded ingestion, rays repeatedly crossing refinement boundaries; measuring returned metric, connection consistency, null drift, curvature error, traversal divergence and rebuild latency against the f64 oracle.

### Validation referees (external, never linked)

In use so far: SymPy, the Catalogue of Spacetimes, Bruneton, Darwin, b_c, Gyoto probe rays, the Schwarzschild thin-disk crossing-radius elliptic integral, the Gralla-Lupsasca shadow curve, analytic Kerr geodesics (the geokerr integrals) and Tsukamoto's Ellis deflection. The others are candidates for the open milestones.

- Symbolic: a SymPy job in CI recomputes Christoffels, Riemann and Einstein from the same metric strings the compiler consumes and diffs them at sample points against the Rust oracle; the Catalogue of Spacetimes (Müller and Grave, [arXiv:0904.4184](https://arxiv.org/abs/0904.4184)) supplies closed-form Christoffels for Alcubierre with a generic shape function, Morris-Thorne, Schwarzschild in eight charts and Kerr, transcribed once as static fixtures (signature +2, keeps c and G); OGRePy (MIT) as a second symbolic opinion.
- Schwarzschild: Bruneton's deflection and inverse-radius tables (BSD-3), Darwin's exact deflection formula, b_c = 3√3 M, thin-disk isoradial tables from the MIT Luminet re-implementation.
- Kerr: the Gralla-Lupsasca closed-form shadow curve, geokerr and kgeo analytic geodesic tables, Blacklight images (public domain), Gyoto thin-disk FITS, Krang.jl sub-ring maps.
- Alcubierre: Motion4D's geodesic CLI with its built-in Alcubierre metric (GPL, subprocess), PyGRO fed the same line element as a string (GPL, subprocess), Clark-Hiscock-Larson axial photon energies, and Müller and Weiskopf's horizon angles (171.3°, 102.8°, 153.6°, 164.8° at t = 0, 3, 6, 9 for R = 2, σ = 1, v = 2, observer at (0, −4)). Their note that affinely parametrised integration stalls at the bubble rim is why the integrator is non-affine.
- Wormholes: Tsukamoto's exact Ellis deflection α = 2K(a/b) − π and shadow sin²α = a²/(r_O² + a²), Motion4D Morris-Thorne, Gradus.jl, TraceIt (MIT) for the Interstellar Dneg metric, James et al. 2015 figure parameters.
- Stress-energy and energy conditions: closed forms (Alcubierre's eq. 19 energy density, Natário's zero-expansion bubble, the Ellis stress tensor), warpax (MIT, metric as a plain callable) and the MIT Python port of Warp Factory in CI, upstream Warp Factory (MATLAB) run once for golden grids at the published parameters.
- Numerical-relativity producers (milestone 5): NRPy 2 / BlackHoles@Home (BSD-2; a head-on binary runs in seconds on a laptop; initial data are SymPy classes, so an Alcubierre slice with a prescribed stress-energy is a one-class addition; needs a 3D ADM dump), AthenaK (BSD-3; builds on Apple Silicon; native lapse, shift, spatial metric and extrinsic curvature output in a documented binary layout), GR-Athena++ (BSD-3, HDF5). No open solver writes the four-metric or traces photons; the ingestion contract rebuilds g_00 = −α² + β_kβ^k and g_0i = β_i, reconstructs time derivatives from slices with labelled accuracy, and marks invalid zones at temporal and level boundaries. GRChombo holds the only published warp-bubble evolution (Clough, Dietrich and Khan 2024); code and data are unreleased, but the initial-data recipe is recorded in the matrix.
- Licence rule: GPL tools (Gyoto, Motion4D, PyGRO, kgeo, Gradus.jl, Carpet, kuibit) run as separate processes with file exchange; GeoViS has no licence file and Müller's rendered images are all rights reserved, so both are private fixtures only; Symbolica is excluded.
- Full matrix with URLs: `docs/research/integration-matrix-solvers-and-oracles.md`.

### Product surface: explainer pages

- The browser deliverable is the embeddable renderer component, not the editor. The editor is one page that uses the component with every panel open; an explainer is a page that uses it with one figure at a time. Every debug view (curvature slice, geodesic bundle with step points, brick boundaries, time levels, tree cells, clock rates, the validation ladder) is an embeddable widget, so a paragraph about an effect sits next to a live figure of it that the reader can pause, scrub and orbit.
- The site's front page (`site/src/main.tsx`) shows its headline over the black hole—in wide windows part of the sky behind every page, and a crop of it in narrower ones—above topic cards that link to the demo pages. The "preview" labels of scenes that have not yet passed the validation ladder are on the demo pages, not on the cards; `two-black-holes.html` has no label and says in its text what was checked. A live demo-gallery picker on the front page (task T19) is not built yet and remains open in [`TODOS.md`](../../TODOS.md) ("Remaining planned diagnostics, editor painting, benchmark rows and gallery picker").
- The original plan of one page per milestone has been overtaken by the site's topic pages (`site/src/siteMap.ts`). Today the site has dedicated demo pages (`voyage.html`, `s4.html`, `black-hole.html`, `two-black-holes.html`, `space-in-motion.html`, `wormhole.html`, `hole-to-wormhole.html`), the "How it works" explainer (`how-it-works.html`, paired with the engine's developer notes in [`docs/engine.md`](../engine.md)), and the spacetime editor (`editor.html`). The Lazar case page and the warp-drive explainer page remain planned with milestones 3 and 4.
- Performance and fallback: one live WebGPU canvas at a time, lazy activation on scroll, a poster frame for every figure (oracle-rendered; for showcase scenes, whose shading is written in WGSL only, the CLI's GPU column renders it, labelled as such), oracle stills or short pre-rendered sequences where WebGPU is absent.
- The honesty layer ships inside the component: tier, cost readout, quantum-plausibility mode and non-GR layer labels are always visible; non-GR layers are off by default, except for the Interstellar figure's film look (decision R17, the Interstellar figure opens in the film look) and bloom and auto-exposure on `voyage.html` (optical vignette stays off).

### Editor and explanation views

One window, one layout ([wireframe](warp-sim-editor-wireframe.png)). Left: scene tree, entity library, parameters of the selected entity, observation targets. Centre: view tabs that are both debug and explanation layers: Camera, Oracle, Diff, Curvature, Tree cells, Geodesics, Clocks, Non-GR layers; 3-up, single or 2x2. Right: diagnostics (performance, f32 error, validation flags) and "What this metric costs" (energy conditions, minimum energy density, total negative energy, tidal gradient, wall temperature) marked informational. Bottom: always-visible time scrubber showing the scene's mode (quasi-static per-frame, or relativistic with its time levels per refinement level) and the current revision.

Entity library (built kinds in `crates/scene/src/model.rs`, with planned additions marked): black hole (mass, spin), charged black holes (Majumdar–Papapetrou), warp bubble / Alcubierre ship (velocity, radius, wall thickness; Van Den Broeck pocket factor not built yet), wormhole (throat radius, shape function), shift-vector lobe (strength, aim, radius, wall; unit lapse, so no time-rate control), lapse lobe (strength, radius, wall, local time rate; valid while the summed lapse stays positive), a lobe that needs both is composed as one shift-vector lobe plus one lapse lobe and inherits the lapse validity check, routing shell (see below; not built yet), free-form sculpted field (editor-painted, validity-checked; not built yet), hull hit surfaces (the Sport Model saucer is built; tic-tac and original starship hulls are not built yet), environment, voyage surroundings, dot-particle lattice, cameras (additional observer models not built yet), and test-particle sets (dust, air, water).

**Routing shell** (milestone 3, not built yet). A transformation-optics style family included so the T1 search space contains a cloaking-type candidate and the result is a measurement rather than a foregone absence. It is a regularised map, never the perfect cloak: a ball of radius ε > 0 (not a point) is mapped onto the inner surface at radius R₁, and the radial profile is smooth with a bounded anisotropy ratio between the largest and smallest eigenvalue of the spatial 3-metric, so det g stays finite and negative everywhere. The hidden region H is the complement of the map's image: no ray of any direction enters H, so a full spherical shell hides whatever is inside it from every direction, which is not the Lazar claim. The shell is therefore a partial cloak. A weight w that depends on position only (the polar angle from the aim axis, measured at the shell's centre) goes smoothly from 1 inside a cone of half-angle θ_c around the aim axis to 0 outside it, and the spatial 3-metric at each point is the w-blend of the pulled-back cloak metric and the flat metric; a blend of two positive-definite metrics is positive-definite, so validity holds in the blend zone. H is then a cap-shaped region on the aim side of the shell's centre. Hull placement is part of the entity: the hull's lower surface lies inside H and its rim and upper surface lie outside it. Whether that hides the hull from below while leaving it visible from the side is an outcome the T1 fit measures (θ_c, ε, R₁ and the hull offset are fit parameters), not a property the entity claims. Backend: an `Analytic` generator with a closed-form 3-metric, compiler-emitted; in ADM terms the shell replaces the spatial 3-metric in its support, while lobes add to the shift and lapse. The shell pulls back the flat metric, so it is defined for the Minkowski background only (sufficient for the Lazar scene); a shell on a black-hole background is out of scope. The per-cell validity margin is det g ≤ −m·|det g_background| with m = 10⁻⁶, and the anisotropy cap is chosen at scene load so a regularised shell with the user's ε satisfies that margin; a shell that cannot is reported as invalid in the editor before any fit runs, so the family is never excluded silently by the infinite-loss rule. Certification at scene load: the shell's closed-form 3-metric and its eigenvalues are evaluated on every cell of the bounds structure inside its support and certified with the sampled-cell margin, plus the closed-form det g at the inner surface r = R₁ where the regularised cloak's determinant is extremal; the user's ε is kept fixed, the anisotropy cap is adjusted, and the cap required is reported.

## Milestones

Code comments use these names. What is still open is in [`TODOS.md`](../../TODOS.md), "Roadmap".

| Milestone | Content | State |
|---|---|---|
| 1, harness | Schwarzschild, oracle, GPU renderer, `diff`, CLI, validation page | done |
| Showcase | Demos 1 to 6 and the front page | demos 1 to 6 shipped (most as previews); the live gallery picker (T19, under "Remaining planned diagnostics, editor painting, benchmark rows and gallery picker") and other leftovers are open in [`TODOS.md`](../../TODOS.md) |
| 2, spine | Metric compiler, Kerr gate, curvature and Mode A diagnostics, bounds structure, quasi-static sampled backend with its static proof, browser oracle, editor, engine explainer | done |
| 3, Lazar S4 | Observation targets, `fit`, routing shell. Its sub-milestone 3b, the desert scene, shipped early as Demo 6 (R16) | open |
| 4, warp scenes | Validation of the warp and wormhole previews, Van Den Broeck pocket, bubble ramp-up with time levels, further non-GR layers | open |
| 5, evolved spacetimes | Ingested numerical-relativity data, mergers | open |

Showcase demos and the task numbers other files cite for them:

| Demo | Task | Page |
|---|---|---|
| 1, fly around a black hole | T14 | `black-hole.html` |
| 2, accretion disk | T15 | `black-hole.html`, the Interstellar figure |
| 3, spinning black hole | T16 | `black-hole.html` (spin slider) and `editor.html` |
| 4, warp bubble | T17 | `voyage.html` |
| 5, wormhole | T18 | `wormhole.html` |
| 6, S4 hover test | T20 (site in flat space), T21 (bubble), T22 (lobes and lensed light) | `s4.html` |
| Gallery (live picker, open) | T19 | `index.html` (currently static cards linking to the demo pages) |

Other cited tasks: T2 metric and SymPy referee, T4 GPU renderer and its probe harness, T5 `diff`, T8 the browser component and live canvas, T9 the release workflow, T10 the first explainer page, T13 the compiler's let-bound node for the implicit Kerr-Schild radius.

## Acceptance criteria

Code comments and tests cite these gates:

- **Milestone 1:** The GPU Schwarzschild image agrees with the CPU oracle within 0.5 px outside the critical mask (r < 3M(1 + ε_crit) with ε_crit = 0.1, masked fraction reported; decision R13 / D17 A, what "within 0.5 px" measures), with no class flips anywhere (unless the class edge moved by less than a pixel), no failure classes in either column, and no GPU class changes between frames where the oracle does not change class too. The critical impact parameter matches 3√3 M within 0.1 %. Bruneton's tables, Darwin's deflection (with the closed-form weak-field tail beyond r_sky; decision R12 / D16 A, where the sky is) and the committed Gyoto probe-ray fixture agree with the oracle to a relative 1e-6 on probe rays, with an error-atlas convergence row at r_sky = 10³, 10⁴ and 10⁵ M keeping the residual below 10⁻⁷. The SymPy referee matches the metric's Christoffel symbols. A browser tab renders progressively without dropping a 60 Hz frame in Chrome on an Apple M5 Pro (`site/tests/e2e/webgpu.spec.ts`).
- **Showcase:** Each demo runs live with its controls and responds at **interactive rates** on the development machine (an Apple M5 Pro in Chrome), paired with an estimate for an average laptop GPU scaled by a GPU compute benchmark ([`docs/validation.md`](../validation.md), "Speed"). Every metric passes the SymPy referee, every scene that has not passed the validation ladder shows a "preview" label (except the two black holes, whose page says what was checked), and the same camera or scene time produces the same frame.
- **Milestone 2:** Compiler-emitted Schwarzschild and Kerr agree with the hand-written f64 forms and the SymPy referee to a relative 1e-10. The Kerr shadow matches the Gralla–Lupsasca critical curve (Gralla & Lupsasca 2020, [arXiv:1910.12873](https://arxiv.org/abs/1910.12873)), probe rays match `geokerr` (Dexter & Agol 2009, [arXiv:0903.0620](https://arxiv.org/abs/0903.0620)) to a relative 1e-6, and the GPU heatmap is unchanged by the compiler swap. The quasi-static sampled backend converges to direct f64 evaluation at the expected order with bounded null drift per face crossing (`crates/diff/tests/sampled_proof.rs`).
- **Milestones 3 to 5:** The acceptance criteria for the open milestones are recorded in [`TODOS.md`](../../TODOS.md) ("Roadmap").

## Distribution and CI

- The site is static pages (WASM, WebGPU, React) deployed from `main`; the README's "Deploying the site" describes it. The CLI ships as GitHub Releases binaries for macOS, Linux and Windows, built on a tag.
- CI runs the SymPy referee, the closed-form checks, the integrator referee and the committed fixtures. It has no GPU: GPU tests and the ladder's GPU column run locally (D7 B), and a fingerprint check fails when the committed GPU evidence is older than the code (D14, D18).
- When a second contributor joins, or a shader regression reaches a published page, the GPU column moves into CI on Mesa lavapipe (`TODOS.md`).

## Decisions

Each entry says what was decided and why. The letter is the option that was chosen, so "D7 B" and "decision D7" are the same entry. D-numbers and R-numbers start again in `s4-demo.md`: the comments about Demo 6 (tasks T20 to T22) mean that list. Comments that name a "ship review" or "T14 review" mean that review's own questions; the ones that changed a decision here are listed with it.

### C3: The oracle is a pure tile function

The CPU f64 oracle exposes a pure function from a scene revision, camera and tile rectangle to pixels and diagnostics, with no threading inside `crates/oracle`. The native CLI drives it in parallel with `rayon`, and the `web` crate drives one independent WASM instance per web worker (decision R1 / D5 A, oracle workers share no memory), so the same function body runs natively and in the browser.

### D1 to D4: Scope of milestone 1

The sampled-Schwarzschild benchmark row (D1 A) and the oracle in web workers (D3 A) moved to milestone 2. Gyoto is a fixture generated once locally and committed with its conventions, not a CI job (D2 A). All crates were created at the start (D4 A).

### R1 / D5 A: Oracle workers share no memory

Each web worker has its own WASM instance; tiles go in and pixel buffers come out by `postMessage`. The oracle needs no shared state, and shared memory would need COOP and COEP headers that some static hosts cannot send.

### R2 / D6 A: A referee for the integrator

A CI test integrates the milestone-1 probe rays with `ode_solvers::Dop853` too and requires agreement to a relative 1e-10 in position and momentum. The end-to-end checks can say that something is wrong, but not whether it is the stepper or the metric.

### R3 / D7 B: GPU tests run locally only

GitHub's hosted runners have no GPU, and a software adapter's f32 results are not a user's. The committed heatmaps and error-atlas rows from the development machine are the evidence, regenerated before a shader change merges. This is a shortcut with a recorded way out, see "Distribution and CI".

### R4 / D8 A: A fixed set of WGSL functions

Every metric provides `metric_at`, `geodesic_accel`, `metric_valid` and the `@group(1)` parameter layout. The pipeline is assembled from module strings when it is created. So the metric compiler can replace a metric module without touching the integrator.

### R5 / D9 A: The integrator asks for the acceleration

The hot path calls `geodesic_acceleration(x, k)`, the Christoffel symbols already contracted with the momentum, so the compiler can simplify the whole expression and the GPU need not hold 40 numbers. `christoffel(x)` stays for tests and diagnostics, and a test asserts that the two agree.

### R6 / D10 A: Rays survive a dispatch

Ray state lives in a storage buffer, and each dispatch advances every active ray by a fixed budget of right-hand-side evaluations (counting rejected trial steps as well as accepted steps, so a ray stuck in rejections cannot overrun the watchdog; code comments also call this **Codex #6**). Dispatch time therefore does not depend on how long the slowest ray takes. The scene parameters stay pinned to a revision until its rays finish or are cancelled.

### R7 / D11 A: How a routing shell is certified

When a scene loads, the shell's closed-form 3-metric and its eigenvalues are checked on every cell of the bounds structure, with margin 10⁻⁶, and det g at the inner surface, where it is known to be worst. The user's ε is kept; the anisotropy cap is adjusted and reported. The shell itself is not built yet.

### R8 / D12 A: Scene files are canonical JSON

Sorted keys, shortest round-trip floats, no NaN or infinity, a `schema_version`, unknown fields rejected. The revision id is the BLAKE3 hash of the canonical bytes, computed by one Rust function that the browser calls through WASM, so the CLI and the editor cannot disagree on an id.

### R9 / D13 A: Web tests

Vitest for TypeScript units and Playwright against the built site. Cases that need WebGPU run locally only (D7 B); the fallback without WebGPU is tested in CI.

### R10 / D14 A: CI checks that the GPU evidence is current

Every heatmap and atlas row carries the scene revision id, a fingerprint of the code, the adapter name and the commit. CI recomputes the ids and the fingerprint and fails when they differ. D18 defines the fingerprint.

### R11 / D15 A: Outgoing Kerr-Schild for backward light rays

Light traced backwards into a hole approaches the past horizon. Ingoing Kerr-Schild coordinates do not cover it, so in them a shadow ray creeps towards the horizon for ever. Outgoing (time-reversed) Kerr-Schild is regular there, so the ray crosses and ends CAPTURED. Forward-time particles use the ingoing form. The provider declares its chart per tracing direction, and SymPy checks both.

### R12 / D16 A: Where the sky is

The sky is a sphere at a declared radius r_sky (default 10⁴ M); a ray crossing it outwards ends SKY and records its exit direction. The Gyoto fixture uses the same r_sky. Darwin's and Bruneton's answers run from infinity to infinity, so they are compared with the exit direction plus the closed-form weak-field tail. An error-atlas row at r_sky = 10³, 10⁴ and 10⁵ M shows that the remaining difference stays below 10⁻⁷. Without this the oracle and the GPU could agree while both were wrong by the same amount.

<a id="r13"></a>

### R13 / D17 A: What "within 0.5 px" measures

- **Displacement** is the angle on the sky sphere between the GPU's and the oracle's exit directions, in camera pixels.
- **The critical mask** excuses the displacement of pixels whose oracle ray came within r < 3M(1 + ε_crit), and the masked share is reported beside the number.
- **Stability:** a pixel that changes class between frames is a failure only where the oracle does not change class too.

Amended four times:

- **Classes** (ship review D2 B, 2026-10-20). The mask excuses displacements only. A pixel whose class differs between the GPU and the oracle fails anywhere, unless the class edge moved by less than a pixel. A failure class (MAX_STEPS, STEP_UNDERFLOW and the like) always fails, even when both columns fail alike. Otherwise the whole shadow would be excused, because every captured ray passes inside 3M.
- **The mask's width** (2026-10-21). ε_crit went from 0.05 to 0.1. The error atlas measured the GPU's error as θ ≈ (A · tol + B) · M / (b − b_c), with an f32 floor B. At the old edge the floor kept a 4K frame (0.57 px) and a 3° view of the shadow's edge (0.73 px) over the line at any tolerance; at the new edge both pass (0.15 px and 0.21 px). The masked share of the 320×180 frame grows from 3.84 % to 3.92 %.
- **The camera pixel** (ship review D9 B, exact since 2026-10-22). It is the smallest angle the pixel subtends: atan(δ / (1 + r² + r δ)), with δ = 2 tan(fov/2) / height and r = √(a² + b²) the pixel's distance from the image centre. For small pixels that is δ / (1 + a² + b²). Dividing the field of view by the height instead let a whole pixel of error pass at a frame's corner.
- **Accretion disk crossings** (2026-12-31). For a spinning Kerr black hole the critical mask scales from the retrograde outer photon orbit r_ph+(M, a)(1 + ε_crit). Agreed `DISK` pixels compare their first Boyer-Lindquist equatorial crossing radius against a provisional 10⁻⁴ relative line outside the mask (keeping the disk's steepest inner-edge smoothstep gradient under half an 8-bit step), and escaping `DISK` rays also compare their sky exit direction, travel time and frequency ratio.

The 0.5 px line itself is provisional. Views whose pixels subtend about the f32 floor or less still miss it (0.6° from 5000 M: 0.82 px).

### R14 / D18 A: What the evidence fingerprint covers

The git tree hashes of the crates `metric-compiler`, `metric`, `geodesic`, `oracle`, `render`, `diff` and `scene`, of `fixtures/gyoto` and `fixtures/bruneton`, and `Cargo.lock`, plus the scene's revision id (`FINGERPRINT_PATHS` in `crates/diff/src/stamp.rs`). A shader hash alone would miss the metric compiler, the camera setup, the parameter packing and the oracle. The cost: even a changed comment in those crates means regenerating the evidence.

### D19.3 C: SymPy fixtures are keyed by a hash

The fixture's file name carries the hash of the metric's definition, so a changed definition cannot be compared with an old fixture.

### D19.4 A: Input caps for user-supplied metric expressions

The metric compiler enforces graph size and depth caps (`CompileLimits` in `crates/metric-compiler/src/expr.rs`) before lowering or emitting code, so a pathological expression cannot hang compilation. Adding a compile timeout and wiring the caps to editor-typed metrics remains open in [`TODOS.md`](../../TODOS.md) ("Input caps for user-supplied metric expressions").

### R15: Showcase before the spine (2026-10-22)

Demo scenes came before the metric compiler, because the pictures and the interaction matter first (premise 11). The cost was hand-written pairs of Rust and WGSL until the compiler existed, bounded by the SymPy referee, and previews that may be corrected later, which their label says.

### R16: The S4 hover test as Demo 6 (2026-10-26)

The S4 scene moved from milestone 3 into the showcase, right after Demo 1, as a striking picture of some warp rather than a physics result. Closed-form lobes with a fixed profile may ship as previews (premise 2).

### R17: The Interstellar figure opens in the film look (2026-12-16)

It opens "As in the film (no shifts)", with one click to "As physics says", on a Kerr hole of spin 0.6 as in the film, with a spin slider (James et al. 2015, [arXiv:1502.03808](https://arxiv.org/abs/1502.03808)). Together with bloom and auto-exposure on the warp voyage page (`voyage.html`, where optical vignette stays off), this is one of the two page-level exceptions to premise 6. Both integrators detect equatorial disk crossings (`DISK`) and compare them on the opening Interstellar view in `docs/validation.md`; the glowing sheet's emission, streaks, brightness, shifts and colour grade are painted by the GPU column only.

### R3-13: Composed scenes loop over a buffer

A scene with several entities is evaluated in WGSL by a loop over a parameter buffer with a fixed maximum count, not by one shader per entity count, so a slider never recompiles a shader.

### R3-21: The compiler is measured against hand-written code

The compiler spike compares compiled Kerr with the hand-written form. The fallbacks, should it be slower, are common-subexpression elimination or a compact analytic Christoffel form.

### Outside camera for a passing warp bubble (T17)

A single Alcubierre warp bubble moving at constant velocity $\vec{v}$ across flat space has the time-dependent external shift $\vec{\beta}_{\text{ext}}(t, \vec{x}) = \vec{v}\,f(|\vec{x} - \vec{v} t|)$. Under the global Galilean coordinate diffeomorphism $t' = t$, $\vec{x}' = \vec{x} - \vec{v} t$ (invertible for every finite $\vec{v}$, including $v \ge c$), the metric becomes the existing static `FlatSlice::with_background_shift(&[bubble_at_origin], -v)`. A camera at rest outside at external event $(t_{\text{cam}}, \vec{x}_{\text{cam}})$ is then an observer at comoving position $\vec{x}'_{\text{cam}} = \vec{x}_{\text{cam}} - \vec{v} t_{\text{cam}}$ with 4-velocity $u' = (1, -\vec{v})$ (timelike everywhere outside the bubble for all $v \ge 0$) and unmodified orthonormal Euclidean triad $(0, \hat{f}), (0, \hat{r}), (0, \hat{u})$. Because the comoving metric is strictly static, every backward ray automatically meets the bubble at its retarded time without a time-dependent metric or a compensated two-float $\tau$ sum on the GPU. For superluminal speeds ($v \ge 1$), $\partial_{t'}$ is spacelike outside the bubble so the Killing energy $k'_t = 1 + \vec{v}\cdot\hat{d}_{\text{cam}}$ vanishes on the Mach cone $\cos\theta = -1/v$ and turns negative behind it; the GPU Hamiltonian arc-length integrator therefore evolves $\ln P = \ln(\alpha |k^t|)$ directly via $d(\ln P)/ds = (\vec{F}\cdot\hat{n})/\sqrt{|\vec{u}|^2 + \varepsilon^2}$ when `VOYAGE_OUTSIDE` is set, and the horizon trap rule compares $\alpha |k^t|$ against `TRAP_BLUESHIFT * max(|k'_t|, 1)` inside the bubble's support. Proven in f64 against an independent time-dependent external-coordinate integrator across subluminal ($0.5\,c$), luminal ($1\,c$) and superluminal ($2\,c$, $5\,c$) passes in `crates/oracle/tests/tiles.rs` (`outside_observer_comoving_coordinates_match_time_dependent_external_metric`).

**The ship and the track lights are GPU-only layers.** Decision D10 A gives the oracle no surfaces, so `Voyage::ship` and `Voyage::track_lights` appear in the GPU column alone and `scene_honesty` names them. The ship is a signed-distance shape tested along each accepted step inside the bubble, where the page's bubble leaves space flat to a few parts in a thousand (in thicker walls or faster bubbles, `columns::ship_half_length` makes the ship shorter so the flow at its ends stays within $0.2\,c$, scaled by the clock rate when clocks run slow); it is lit by its own lamps. The lights stand outside the bubble's support, where rays are straight, so each row is a closest-approach problem on a line. Both live in `env_voyage_outside.wgsl`, compiled into a pipeline of its own.

**The page traces one more ray.** To take hold of the ship, follow it or mark it, the page must know where its image is, and straight-line retarded time puts it off by up to about 8° at $0.5\,c$ and 34° at $1\,c$ (camera 40 from the track) because light gains ground inside the moving bubble; above $c$, straight-line delay also predicts the first light far too late ($t = 34.6$ instead of $23.1$ at $2\,c$, camera 40 from the track). `site/src/live/passing-light.ts` integrates $\dot{\vec x}' = \hat n + \vec\beta$, $\dot p_i = -v\,\partial_i f\,p_x$ from the ship's centre once per bubble shape and speed for up to 195 directions and reads the wave fronts of the map from that table. The ray that shows the ship at a given moment lies between two of them and is traced itself, for its direction, its colour $g = 1/(1 - v\,n_x)$ and its age. `crates/diff/tests/passing_ship.rs` renders a tiny ship at five speeds and times and finds it within 0.05° of the traced direction. Above light speed the light sent within about 20° of the flight direction leaves together at the Mach angle, so there is a first flash; no light leaves the bubble ahead of that angle, so there is never a second, time-reversed image.

## Open Questions

The list is in [`TODOS.md`](../../TODOS.md), "Open design questions". One of them is cited in code: test particles answer whether a medium is swept up by a field or routed around it, but they feel no pressure, so claims of moving between air and water without a splash may one day need a hydrodynamics layer.
