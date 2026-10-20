# How we know the pictures are right

warp-sim draws what a camera would record near curved spacetime. It has two
renderers. The **oracle** is slow, runs on the CPU in double precision (f64)
and is the precision authority. The **GPU column** is fast, runs in single
precision (f32) on the graphics card and is what the live canvas will use.
The oracle is checked against published exact answers and independent codes;
the GPU column is checked against the oracle, pixel by pixel.

This page shows that evidence. Every image, chart and measured number below
is written by a test run on the development machine
([regenerating this page](#regenerating-this-page)); the provenance is at the
end. The tests that assert the same numbers run in CI (the oracle) or locally
(the GPU, [decision D7 B](designs/warp-sim.md)).

- [Reading the pictures](#reading-the-pictures)
- [Two renderers](#two-renderers)
- [How the two are compared](#how-the-two-are-compared)
- [The oracle's referees](#the-oracles-referees)
- [The GPU's metric](#the-gpus-metric)
- [Speed](#speed)
- [Precision at larger sizes](#precision-at-larger-sizes)
- [Regenerating this page](#regenerating-this-page)
- [Sources](#sources)

## Reading the pictures

Every scene is traced backwards: from each pixel, a light ray is followed
back in time from the camera until it ends. Rays that reach the **sky**, a
sphere at radius 10⁴ M around the hole, take the colour of a sky at infinity
in the direction they travel as they cross it. Rays that fall into the hole are **captured** and drawn black.
Lengths are in units of the black hole's mass M (G = c = 1), so the horizon
is at r = 2M and the photon sphere, where light can circle the hole, at
r = 3M.

### The numbered sky, without gravity

<!-- generated:begin scene-flat -->
| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/flat-oracle.png) | ![GPU still](validation/images/flat-gpu.png) | ![displacement heatmap](validation/images/flat-heatmap.png) |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.15 M): displacement for information |
|---|---|---|
| Pixels | 57600 | none: flat space has no photon sphere |
| Sky displacement: max / 99th percentile / median | 3.2×10⁻⁵ / 1.6×10⁻⁵ / 4.5×10⁻⁶ px | none |
| Travel time / frequency ratio: largest relative difference | 4.6×10⁻⁷ / 1.2×10⁻⁷ | none |
| Pixels whose colour differs | 0 | none |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (0 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 5.9×10⁻¹⁶ / 3.2×10⁻⁷ |
| Mean steps per ray: oracle / GPU | 15 / 17 |
| Oracle render time (18 CPU threads) | 7.8 ms |
| Scene file | [`validation/scenes/flat.json`](validation/scenes/flat.json), revision `9997e27b1212` |
<!-- generated:end scene-flat -->

The sky is a latitude-longitude grid of 10° × 10° cells: twelve hues by
longitude, a lighter and a darker shade alternating like a chessboard, thin
dark lines on every cell edge. Distinct cells make distortion readable: when
a cell appears stretched, doubled or in the wrong place, light from it was
bent. In flat space (no black hole) the pinhole camera sees the grid
undistorted: meridians are straight lines, circles of latitude curve as they
do in any wide-angle photograph. The camera stands 30 M from the origin and
looks towards it with a 60° vertical field of view; the image is 320 × 180
pixels.

The two stills agree to within rounding, so the heatmap is almost uniformly
at its floor (10⁻⁴ pixel and below).

### A black hole seen from 30 M

<!-- generated:begin scene-black-hole -->
| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/black-hole-oracle.png) | ![GPU still](validation/images/black-hole-gpu.png) | ![displacement heatmap](validation/images/black-hole-heatmap.png) |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.15 M): displacement for information |
|---|---|---|
| Pixels | 55388 | 2212 (3.84 % of the image) |
| Sky displacement: max / 99th percentile / median | 0.0998 / 0.0027 / 3.5×10⁻⁵ px | 0.2783 / 0.2783 / 0.2324 px |
| Travel time / frequency ratio: largest relative difference | 6.0×10⁻⁷ / 9.4×10⁻⁶ | 1.1×10⁻⁶ / 1.3×10⁻⁵ |
| Pixels whose colour differs | 0 | 0 |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (300 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 8.6×10⁻¹² / 2.9×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 348 / 34 |
| Oracle render time (18 CPU threads) | 236.5 ms |
| Scene file | [`validation/scenes/black-hole.json`](validation/scenes/black-hole.json), revision `e418650c8834` |
<!-- generated:end scene-black-hole -->

The same camera, now with a black hole of mass M at the origin.

- **The shadow.** The black disc is the set of directions whose rays end in
  the hole. A static observer at radius r sees its edge at angle α from the
  hole with sin α = (3√3 M / r) √(1 − 2M/r) ([Synge 1966](#sources)): 9.63°
  at r = 30 M, a disc about 26 pixels in radius at this field of view. The edge corresponds
  to rays with the critical impact parameter b_c = 3√3 M ≈ 5.196 M, which
  approach the photon sphere and orbit it.
- **The Einstein ring.** The sky directly behind the hole is magnified into a
  ring around the shadow: the cells in the middle of the image are pulled
  apart and wrapped around the disc.
- **The photon ring.** Just outside the shadow the whole sky appears again,
  squeezed into ever thinner rings: these are rays that went once, twice,
  more times around the hole before escaping ([Johnson et al. 2020](#sources)
  explain why each ring is exponentially thinner than the last).

The heatmap is brightest next to the shadow: there the rays pass closest to
the photon sphere, where a small error grows fastest. The critical mask
(next section), sky rays that came within 3.15 M of the hole and whose
displacement is measured but not judged, is an annulus only about a tenth of
a pixel wide at this resolution: it catches a few dozen dimmed pixels on the
shadow's rim, and the bright band next to the shadow is judged. Captured
rays come that close too, but their class is still judged, so the shadow
itself stays black.

### On the photon sphere

<!-- generated:begin scene-photon-sphere -->
| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/photon-sphere-oracle.png) | ![GPU still](validation/images/photon-sphere-gpu.png) | ![displacement heatmap](validation/images/photon-sphere-heatmap.png) |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.15 M): displacement for information |
|---|---|---|
| Pixels | 0 | 57600 (100.00 % of the image) |
| Sky displacement: max / 99th percentile / median | no sky pixels | 0.2597 / 0.0368 / 1.4×10⁻⁴ px |
| Travel time / frequency ratio: largest relative difference | no sky pixels | 1.1×10⁻⁶ / 1.8×10⁻⁵ |
| Pixels whose colour differs | no pixels | 10 |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (360 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 1.8×10⁻¹¹ / 3.2×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 248 / 24 |
| Oracle render time (18 CPU threads) | 192.0 ms |
| Scene file | [`validation/scenes/photon-sphere.json`](validation/scenes/photon-sphere.json), revision `da3170c262bd` |
<!-- generated:end scene-photon-sphere -->

The camera now sits on the photon sphere, at r = 3M, and looks sideways,
along the direction in which light could circle the hole (100° field of
view). Synge's formula gives sin α = 1 here: the shadow edge lies exactly 90°
from the hole, so the shadow fills the half of the sky facing it. Since the
hole is on the camera's left, the image is split down the middle: black on
the left, the whole sky crowded into the right half. A light ray leaving the
camera exactly along the view direction would circle the hole forever; its
neighbours spiral away, which is why the sky near the dividing line is
smeared into thin stripes.

### Just outside the horizon

<!-- generated:begin scene-near-horizon -->
| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/near-horizon-oracle.png) | ![GPU still](validation/images/near-horizon-gpu.png) | ![displacement heatmap](validation/images/near-horizon-heatmap.png) |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.15 M): displacement for information |
|---|---|---|
| Pixels | 0 | 57600 (100.00 % of the image) |
| Sky displacement: max / 99th percentile / median | no sky pixels | 0.7482 / 0.0256 / 8.1×10⁻⁴ px |
| Travel time / frequency ratio: largest relative difference | no sky pixels | 5.5×10⁻⁶ / 4.6×10⁻⁵ |
| Pixels whose colour differs | no pixels | 4 |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (380 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 3.2×10⁻¹⁰ / 5.4×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 156 / 14 |
| Oracle render time (18 CPU threads) | 104.5 ms |
| Scene file | [`validation/scenes/near-horizon.json`](validation/scenes/near-horizon.json), revision `bb5615b9a913` |
<!-- generated:end scene-near-horizon -->

The camera hovers at r = 2.1 M, five percent outside the horizon, and looks
straight away from the hole (120° field of view). Only rays within the escape
cone, sin ψ = (3√3 M / r) √(1 − 2M/r), so ψ = 32.7° here, ever reach the sky;
every other direction ends in the hole. The whole sky is compressed into a
disc 65° across in the middle of the image. This scene is the hardest for the
f32 renderer: close to the horizon the components of each ray's momentum
change by large factors along the ray, which is where the GPU's null
re-projection ([Two renderers](#two-renderers)) earns its place.

## Two renderers

| | Oracle | GPU column |
|---|---|---|
| Precision | f64 (about 16 digits) | f32 (about 7 digits) |
| Runs on | CPU, tiles on every core; later as WASM in web workers | GPU via [wgpu](https://wgpu.rs) and WGSL compute shaders |
| Integrator | Dormand-Prince 5(4) ([Dormand & Prince 1980](#sources)), tolerance 10⁻¹² | the same tableau ported to WGSL, tolerance 10⁻⁶ |
| Light-cone constraint | monitored: a ray whose g(k, k) drifts beyond 10⁻⁶ is flagged | re-projected after every step: k^t is solved from g(k, k) = 0 |
| Role | precision authority, posters, documentary stills | live canvas, editor, fitting |
| Code | [`crates/oracle`](../crates/oracle), [`crates/geodesic`](../crates/geodesic) | [`crates/render`](../crates/render) |

Both integrate the geodesic equation in **coordinate time** rather than the
affine parameter, which keeps steps finite where the affine form stalls
([Müller & Weiskopf 2011](#sources)), and both use **outgoing Kerr-Schild
coordinates**, which stay regular where backward-traced rays cross the
horizon, so shadow rays end as CAPTURED instead of creeping towards r = 2M
forever ([Bozzola et al. 2023](#sources)). Both start every pixel's ray from
the same camera frame, computed in f64.

Why two? WebGPU's shading language has no double precision, and neither does
Apple's Metal, so no GPU renderer can be the precision authority. The live
renderer is therefore f32, and an f64 renderer measures how far it strays.

## How the two are compared

The comparison follows the milestone-1 acceptance definition
([decision D17](designs/warp-sim.md)), implemented in
[`crates/diff/src/acceptance.rs`](../crates/diff/src/acceptance.rs):

- **Displacement.** For a pixel whose ray reaches the sky in both renderers,
  the angle between the two exit directions, in units of the smallest angle
  that pixel itself subtends. A pinhole camera's pixels shrink towards the
  edges of the frame, most along the line to the image centre: in a 60°
  frame a corner pixel's smallest angle is about 0.42 of a centre one's, so
  a shared unit such as the field of view divided by the height would let a
  whole real pixel of error at a corner pass. In the pixel's smallest angle
  no error of a whole real pixel, in any direction, stays under the line.
  The provisional line is 0.5 pixel.
- **Critical mask.** Pixels whose oracle ray came within 3M(1 + 0.05) of the
  hole have their displacement reported, not judged. Near the photon sphere
  a ray's error grows exponentially with every half orbit: linearising the
  orbit equation d²u/dφ² + u = 3Mu² around u = 1/(3M) gives δ'' = δ, so a
  deviation δ grows like e^φ, a factor e^π ≈ 23 per half orbit. No finite
  precision renders that region exactly, and the mask's size is reported
  beside every result. A camera inside 3.15 M (the photon-sphere and
  near-horizon scenes) puts every pixel in the mask: those scenes are judged
  on class flips and failed rays only, and their displacements are reported.
- **Class flips and failed rays.** Both renderers must end every ray in the
  same class, inside the mask too, and that class must be a settled one (sky
  or captured): a ray that ends in a failure class (out of steps, step size
  underflow, null drift, invalid metric) fails the comparison even when both
  renderers fail it alike. A flip is excused only when the class edge has
  moved by less than a pixel: the GPU gives the pixel the settled class that
  a neighbouring pixel has in both renderers. A GPU ray that fails on the
  shadow's rim, or two pixels that swap classes across the edge, still fail.
  The mask excuses no flips, because every captured ray also comes within 3M
  of the hole: it would excuse the whole shadow, and a GPU shadow full of
  failed rays would pass. (This amends D17; the reviews of this page found
  the gaps.)

The heatmap colours each pixel by its displacement:

![Heatmap legend](validation/images/heatmap-legend.svg)

## The oracle's referees

A referee is an independent source of the right answer: a closed-form
result, or another program built differently. Each one checks a different
part of the oracle, so a failure points at its cause.

<!-- generated:begin referees -->
| Referee | What agrees | Measured | Test gate | Test |
|---|---|---|---|---|
| Darwin's exact deflection | deflection α on 16 rays, b from b_c(1 + 10⁻³) to 1000 M | 7.5×10⁻¹¹ (largest relative difference) | 10⁻⁶ (guard 10⁻⁸) | [`referees.rs`](../crates/oracle/tests/referees.rs) |
| Critical impact parameter b_c = 3√3 M | capture/escape boundary by bisection: 5.1961524227 M vs 5.1961524227 M | 3.1×10⁻¹³ | 10⁻³ (guard 10⁻⁸) | [`referees.rs`](../crates/oracle/tests/referees.rs) |
| Synge's shadow edge | shadow radius seen by a static camera at r = 10, 30, 100 M: 27.6946° at 10 M, 9.6327° at 30 M, 2.9486° at 100 M | 2.1×10⁻¹² | 10⁻⁸ | [`referees.rs`](../crates/oracle/tests/referees.rs) |
| Gyoto probe rays | 46 escaped rays (swept azimuth, travel time, periapsis, exit momentum) and 12 captured rays (class) | 5.6×10⁻⁹ (worst over the five observables) | 10⁻⁶ (guard 10⁻⁸) | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |
| Bruneton's deflection table | Δ(e, u) at 432 table nodes | 6.2×10⁻⁸ relative to the mpmath value of each node; 2.5×10⁻⁵ rad from the stored float32 values | 10⁻⁶; 3×10⁻⁵ rad | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |
| Dop853 (Hairer's 8th-order integrator) | the same geodesic equation integrated independently through periapsis and through the horizon | gate only, not re-measured here | 10⁻¹⁰ | [`dop853_referee.rs`](../crates/geodesic/tests/dop853_referee.rs) |
| SymPy and the Catalogue of Spacetimes | metric, inverse, all 40 Christoffel symbols and the acceleration at sample points | gate only, not re-measured here | 10⁻¹⁰ | [`sympy_referee.rs`](../crates/metric/tests/sympy_referee.rs), [`referee/`](../referee/README.md) |
<!-- generated:end referees -->

- **Darwin's exact deflection** ([Darwin 1959](#sources)). The total angle by
  which a Schwarzschild black hole bends a passing light ray, in closed form
  through elliptic integrals (evaluated with [Carlson 1995](#sources)'s
  algorithm). It is exact from the weak field (α ≈ 4M/b far from the hole)
  to the photon sphere (α → ∞ as b → b_c), so it checks the metric, the
  integrator and the sky geometry together over the whole range the images
  span. The comparison corrects for the sky being at 10⁴ M rather than at
  infinity with the closed-form remainder of the path
  ([decision D16](designs/warp-sim.md)).

  ![Deflection angle against impact parameter](validation/images/darwin-deflection.svg)
  ![Relative difference from Darwin's formula](validation/images/darwin-residual.svg)

- **The critical impact parameter** b_c = 3√3 M. Rays aimed closer than b_c
  fall in, rays aimed farther escape; it sets the size of the shadow. The
  test bisects the boundary between the two outcomes.
- **Synge's shadow edge** ([Synge 1966](#sources)). The angular radius of the
  shadow seen by a static observer. Unlike the probe rays above it involves
  the camera: its frame, its pixel rays and the capture rule.
- **Gyoto** ([Vincent et al. 2011](#sources);
  [website](https://gyoto.obspm.fr), with a gallery of its images;
  [code](https://github.com/gyoto/Gyoto)), an established general-relativistic
  ray tracer from the Observatoire de Paris. It shares nothing with the
  oracle: other coordinates (Boyer-Lindquist), another integrator
  (Runge-Kutta-Fehlberg 7(8)), forward instead of backward tracing. Gyoto is
  GPL-licensed, so it was run once outside the repository and its probe rays
  committed as a fixture ([`fixtures/gyoto`](../fixtures/gyoto/README.md)).
- **Bruneton's tables** ([Bruneton 2020](#sources);
  [live demo with images](https://ebruneton.github.io/black_hole_shader/);
  [code](https://github.com/ebruneton/black_hole_shader)), the precomputed
  deflection tables behind a real-time black hole shader. The stored values
  carry their generator's own first-order error (up to 2.5 × 10⁻⁵ rad), so
  the oracle is also compared with an independent high-precision evaluation
  of each table node ([`fixtures/bruneton`](../fixtures/bruneton/README.md)).
- **Dop853**, the 8th-order Dormand-Prince integrator of
  [Hairer, Nørsett & Wanner](#sources) (through the
  [`ode_solvers`](https://crates.io/crates/ode_solvers) crate), integrates
  the same equation: if the oracle and Dop853 agree but a physics referee
  disagrees, the fault is in the physics, not in the stepper.
- **SymPy and the Catalogue of Spacetimes** ([Müller & Grave 2009](#sources);
  [SymPy](https://www.sympy.org)) recompute the metric and its Christoffel
  symbols symbolically from a published source: if they agree, the fault is
  not in the hand-written metric.

## The GPU's metric

The GPU evaluates the metric with its own hand-written f32 code
([`crates/metric/shaders/metric.wgsl`](../crates/metric/shaders/metric.wgsl)).
A probe harness runs it on the GPU at points from just outside the horizon to
the sky, in both Kerr-Schild orientations, and compares it with the f64 Rust
metric at the same inputs:

<!-- generated:begin metric-probe -->
| Quantity | Largest relative error, 800 points |
|---|---|
| metric g_μν | 7.7×10⁻⁸ |
| inverse g^μν | 7.6×10⁻⁸ |
| geodesic acceleration −Γ^μ_αβ k^α k^β | 3.0×10⁻⁷ |
<!-- generated:end metric-probe -->

## Speed

<!-- generated:begin performance -->
| Image | Rays | GPU column (median of 3) | GPU rays per second |
|---|---:|---:|---:|
| 320×180 | 57600 | 4.1 ms | 14.2 million |
| 1920×1080 | 2073600 | 26.3 ms | 78.7 million |
| 3840×2160 | 8294400 | 90.0 ms | 92.2 million |

The f64 oracle renders the 320×180 image in 236.5 ms on 18 CPU threads (348 steps per ray on average against the GPU's 34: its tolerance is 10⁻¹², the GPU's 10⁻⁶).
<!-- generated:end performance -->

Each time is the wall-clock time of a whole still as the CLI renders it:
tracing every ray and reading the colours back to the CPU. The GPU column
traces rays in batches of about a million and spends a fixed budget of
integration work per ray and dispatch, so no dispatch runs long enough for a
browser to kill it, whatever the scene.


## Precision at larger sizes

The 0.5 px line is measured in pixels, but the GPU's error is an angle, set
by its f32 tolerance and largest next to the photon ring. A larger image has
smaller pixels, so the same angle covers more of them. The black-hole scene
at the sizes of the speed table, judged as above, for information:

<!-- generated:begin resolution -->
| Image | Largest judged displacement | 99th percentile | Accepted |
|---|---:|---:|:---:|
| 320×180 | 0.0998 px | 0.0027 px | yes |
| 960×540 | 0.4187 px | 0.0082 px | yes |
| 1920×1080 | 0.8475 px | 0.0163 px | no |
| 3840×2160 | 1.7544 px | 0.0327 px | no |

With the GPU's default tolerance (10⁻⁶) the line holds up to 960×540 for this scene.
<!-- generated:end resolution -->

Above that size the photon ring's neighbourhood misses the line, so the
acceptance of milestone 1 is shown here at 320×180. A GPU tolerance that
follows the pixel size is on the [TODO list](../TODOS.md) for the error atlas
(task T5), where the provisional 0.5 px line is to be revisited. These rows
are measured only when the page is written: the larger oracle renders take
most of a minute.

## Regenerating this page

```sh
WARP_GPU_TESTS=1 cargo test -p diff --test validation_page          # measure and check only
WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture
```

The test ([`crates/diff/tests/validation_page.rs`](../crates/diff/tests/validation_page.rs))
renders every scene with both renderers, runs the referee measurements, and
fails if any result misses its line; with `WARP_SIM_UPDATE_DOCS=1` it also
rewrites the scene files, images and charts in
[`docs/validation/`](validation/), the numbers in
[`docs/validation/data.json`](validation/data.json), the generated blocks
of this page and its HTML rendering, `docs/validation.html`. Regenerate after
any change to `crates/metric`, `crates/geodesic`, `crates/oracle`,
`crates/render`, `crates/diff`, `crates/scene`, the referee fixtures in
`fixtures/gyoto` and `fixtures/bruneton`, or `Cargo.lock`: those are the
inputs of every figure, recorded below as the evidence fingerprint. After
editing only the prose, `WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test
validation_files` re-renders the HTML without a GPU. Every scene file renders
on its own with `warp-sim render docs/validation/scenes/<scene>.json`.

<!-- generated:begin provenance -->
Generated on 2026-10-20 from commit [`27a9fd622480`](https://github.com/ungerik/warp-sim/commit/27a9fd622480005e42a6274c5a0a4404d0f364e3) on Apple M5 Pro (Metal, IntegratedGpu) with 18 CPU threads, by

```sh
WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture
```

<details><summary>Evidence fingerprint (decision D18)</summary>

| Path | Git tree |
|---|---|
| `crates/metric` | `dca395199eebe8099d4f93e3d3ea1965e28dd21e` |
| `crates/geodesic` | `f8bfce0e83c828039b514a666b00f370f2f8802d` |
| `crates/oracle` | `e88a112a9d6d3bc2ebd049ce6f07145be13749be` |
| `crates/render` | `21ab8431847f13f894ce722a818572c52fed95c5` |
| `crates/diff` | `07619dd51d6d39b339c9139b0ae96b1bf1b28ef0` |
| `crates/scene` | `c4f52e6081206a0a5bcb82480e4310db5f6c9b13` |
| `fixtures/gyoto` | `5b5eff147b34fb846a3985645d93a141a7353298` |
| `fixtures/bruneton` | `bb264e22bed6f0729d63a9c130b6ed9a73690a16` |
| `Cargo.lock` | `b7f207f6e7e92b94b32c304f828760a1331fe5c4` |

</details>
<!-- generated:end provenance -->

## Sources

- Bozzola, G., Chan, C., & Paschalidis, V. (2023). Not all spacetime
  coordinates for general-relativistic ray tracing are created equal.
  *Physical Review D* 108, 084004.
  [doi:10.1103/PhysRevD.108.084004](https://doi.org/10.1103/PhysRevD.108.084004)
- Bruneton, E. (2020). Real-time high-quality rendering of non-rotating black
  holes. [arXiv:2010.08735](https://arxiv.org/abs/2010.08735)
- Carlson, B. C. (1995). Numerical computation of real or complex elliptic
  integrals. *Numerical Algorithms* 10, 13–26.
  [doi:10.1007/BF02198293](https://doi.org/10.1007/BF02198293)
- Darwin, C. (1959). The gravity field of a particle. *Proceedings of the
  Royal Society A* 249, 180–194.
  [doi:10.1098/rspa.1959.0015](https://doi.org/10.1098/rspa.1959.0015)
- Dormand, J. R., & Prince, P. J. (1980). A family of embedded Runge-Kutta
  formulae. *Journal of Computational and Applied Mathematics* 6, 19–26.
  [doi:10.1016/0771-050X(80)90013-3](https://doi.org/10.1016/0771-050X(80)90013-3)
- Hairer, E., Nørsett, S. P., & Wanner, G. (1993). *Solving Ordinary
  Differential Equations I: Nonstiff Problems*. Springer.
  [doi:10.1007/978-3-540-78862-1](https://doi.org/10.1007/978-3-540-78862-1)
- Johnson, M. D., Lupsasca, A., Strominger, A., et al. (2020). Universal
  interferometric signatures of a black hole's photon ring. *Science
  Advances* 6, eaaz1310.
  [doi:10.1126/sciadv.aaz1310](https://doi.org/10.1126/sciadv.aaz1310)
- Müller, T., & Grave, F. (2009). Catalogue of Spacetimes.
  [arXiv:0904.4184](https://arxiv.org/abs/0904.4184)
- Müller, T., & Weiskopf, D. (2011). Detailed study of null and time-like
  geodesics in the Alcubierre warp spacetime.
  [arXiv:1107.5650](https://arxiv.org/abs/1107.5650)
- Synge, J. L. (1966). The escape of photons from gravitationally intense
  stars. *Monthly Notices of the Royal Astronomical Society* 131, 463–466.
  [doi:10.1093/mnras/131.3.463](https://doi.org/10.1093/mnras/131.3.463)
- Vincent, F. H., Paumard, T., Gourgoulhon, E., & Perrin, G. (2011). GYOTO: a
  new general relativistic ray-tracing code. *Classical and Quantum Gravity*
  28, 225011.
  [doi:10.1088/0264-9381/28/22/225011](https://doi.org/10.1088/0264-9381/28/22/225011),
  [arXiv:1109.4769](https://arxiv.org/abs/1109.4769)
