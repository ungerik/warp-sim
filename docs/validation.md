# How we know the pictures are right

warp-sim draws what a camera would record near curved spacetime. It has two
renderers. The **oracle** is slow, runs on the CPU in double precision (f64)
and is the precision authority. The **GPU column** is fast, runs in single
precision (f32) on the graphics card, and is what the live canvas uses.
The oracle is checked against published exact answers and independent codes;
the GPU column is checked against the oracle, pixel by pixel.

This page shows that evidence. Every image, chart and measured number below
is written by a test run on the development machine
([regenerating this page](#regenerating-this-page)); the provenance is at the
end. The tests that assert the same numbers run in CI (the oracle) or locally
(the GPU, [decision D7 B](designs/warp-sim.md)), and CI checks that every
table and chart on the page is what the committed data makes of it.

- [Reading the pictures](#reading-the-pictures)
- [Two renderers](#two-renderers)
- [How the two are compared](#how-the-two-are-compared)
- [The oracle's referees](#the-oracles-referees)
- [The GPU's metric](#the-gpus-metric)
- [The error atlas](#the-error-atlas): where the f32 renderer is weakest
- [Speed](#speed)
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
| **Travel-time difference** | **Frequency-ratio difference** | |
| ![travel-time difference heatmap](validation/images/flat-travel-time.png) | ![frequency-ratio difference heatmap](validation/images/flat-frequency.png) | |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.3 M): displacement for information |
|---|---|---|
| Pixels | 57600 | none: flat space has no photon sphere |
| Sky displacement: max / 99th percentile / median | 3.2×10⁻⁵ / 1.6×10⁻⁵ / 4.5×10⁻⁶ px | none |
| Travel time / frequency ratio: largest relative difference | 3.2×10⁻⁷ / 1.2×10⁻⁷ | none |
| Pixels whose colour differs | 0 | none |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (0 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 5.9×10⁻¹⁶ / 2.4×10⁻⁷ |
| Mean steps per ray: oracle / GPU | 15 / 1 |
| GPU step tolerance ([chosen from the pixel size](#image-size-and-tolerance)) | 10⁻⁶ |
| Oracle render time (18 CPU threads) | 8.6 ms |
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
| **Travel-time difference** | **Frequency-ratio difference** | |
| ![travel-time difference heatmap](validation/images/black-hole-travel-time.png) | ![frequency-ratio difference heatmap](validation/images/black-hole-frequency.png) | |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.3 M): displacement for information |
|---|---|---|
| Pixels | 55340 | 2260 (3.92 % of the image) |
| Sky displacement: max / 99th percentile / median | 0.0296 / 0.0025 / 3.5×10⁻⁵ px | 0.2672 / 0.2663 / 0.0749 px |
| Travel time / frequency ratio: largest relative difference | 5.3×10⁻⁷ / 6.2×10⁻⁶ | 1.1×10⁻⁶ / 1.4×10⁻⁵ |
| Pixels whose colour differs | 0 | 0 |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (300 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 8.6×10⁻¹² / 3.0×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 348 / 34 |
| GPU step tolerance ([chosen from the pixel size](#image-size-and-tolerance)) | 10⁻⁶ |
| Oracle render time (18 CPU threads) | 427.0 ms |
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
the photon sphere, where a small error grows fastest. The sky-ray portion of
the critical mask ([How the two are compared](#how-the-two-are-compared))—sky
rays that came within 3.3 M of the hole and whose displacement is measured
but not judged—is an annulus only about a third of a pixel wide at this
resolution: it catches several dozen dimmed pixels on the shadow's rim, while
the bright band just outside it is judged. Captured rays come that close too
(accounting for almost all 2,260 masked pixels above), and their class is
still judged so the shadow itself stays black.

### On the photon sphere

<!-- generated:begin scene-photon-sphere -->
| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/photon-sphere-oracle.png) | ![GPU still](validation/images/photon-sphere-gpu.png) | ![displacement heatmap](validation/images/photon-sphere-heatmap.png) |
| **Travel-time difference** | **Frequency-ratio difference** | |
| ![travel-time difference heatmap](validation/images/photon-sphere-travel-time.png) | ![frequency-ratio difference heatmap](validation/images/photon-sphere-frequency.png) | |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.3 M): displacement for information |
|---|---|---|
| Pixels | 0 | 57600 (100.00 % of the image) |
| Sky displacement: max / 99th percentile / median | no sky pixels | 0.2631 / 0.0363 / 1.4×10⁻⁴ px |
| Travel time / frequency ratio: largest relative difference | no sky pixels | 1.1×10⁻⁶ / 1.8×10⁻⁵ |
| Pixels whose colour differs | no pixels | 10 |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (360 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 1.8×10⁻¹¹ / 3.3×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 248 / 24 |
| GPU step tolerance ([chosen from the pixel size](#image-size-and-tolerance)) | 10⁻⁶ |
| Oracle render time (18 CPU threads) | 282.0 ms |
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
| **Travel-time difference** | **Frequency-ratio difference** | |
| ![travel-time difference heatmap](validation/images/near-horizon-travel-time.png) | ![frequency-ratio difference heatmap](validation/images/near-horizon-frequency.png) | |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.3 M): displacement for information |
|---|---|---|
| Pixels | 0 | 57600 (100.00 % of the image) |
| Sky displacement: max / 99th percentile / median | no sky pixels | 0.6977 / 0.0181 / 7.5×10⁻⁴ px |
| Travel time / frequency ratio: largest relative difference | no sky pixels | 5.0×10⁻⁶ / 4.1×10⁻⁵ |
| Pixels whose colour differs | no pixels | 3 |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (380 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 3.2×10⁻¹⁰ / 4.6×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 156 / 15 |
| GPU step tolerance ([chosen from the pixel size](#image-size-and-tolerance)) | 9.0×10⁻⁷ |
| Oracle render time (18 CPU threads) | 198.3 ms |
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

### A spinning black hole with an accretion disk

<!-- generated:begin scene-accretion-disk -->
| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/accretion-disk-oracle.png) | ![GPU still](validation/images/accretion-disk-gpu.png) | ![displacement heatmap](validation/images/accretion-disk-heatmap.png) |
| **Travel-time difference** | **Frequency-ratio difference** | |
| ![travel-time difference heatmap](validation/images/accretion-disk-travel-time.png) | ![frequency-ratio difference heatmap](validation/images/accretion-disk-frequency.png) | |

| Measure | Outside the mask: judged | Critical mask (r < 3.9928 M): for information |
|---|---|---|
| Pixels | 50166 | 7434 (12.91 % of the image) |
| Sky displacement: max / 99th percentile / median | 0.1179 / 0.0101 / 2.1×10⁻⁴ px | 8.1646 / 1.2294 / 0.0213 px |
| First disk crossing radius: max / 99th percentile / median (relative) | 4.1×10⁻⁵ / 2.4×10⁻⁵ / 2.3×10⁻⁶ | 0.0127 / 3.4×10⁻⁴ / 5.1×10⁻⁶ |
| Travel time / frequency ratio: largest relative difference | 5.9×10⁻⁷ / 4.1×10⁻⁶ | 6.4×10⁻⁶ / 1.0×10⁻⁵ |
| Pixels whose colour differs | 17745 | 1844 |

| Whole image | |
|---|---|
| Accretion-disk pixels (`DISK` in both columns) | 19588 (34.01 % of the image) |
| Class flips: judged / where the oracle's class edge moved by less than a pixel (2764 edge pixels) | 0 / 1 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 3.3×10⁻¹¹ / 4.2×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 433 / 41 |
| GPU step tolerance ([chosen from the pixel size](#image-size-and-tolerance)) | 9.1×10⁻⁷ |
| Oracle render time (18 CPU threads) | 531.5 ms |
| Scene file | [`validation/scenes/accretion-disk.json`](validation/scenes/accretion-disk.json), revision `cea123ba16eb` |
<!-- generated:end scene-accretion-disk -->

The Interstellar camera (74.1 M away, 3.44° above the equatorial plane, 16°
field of view; [James et al. 2015](#sources)) looking at a Kerr black hole of
spin a/M = 0.6 with a thin equatorial accretion disk from its prograde
innermost stable circular orbit (r_in ≈ 3.83 M) out to 20 M, against the
numbered sky grid. Both integrators follow each ray past the disk to the sky
or the horizon—so later crossings and the background sky are still collected
and integration failures are never masked—and classify any settled ray that
crossed z = 0 inside [r_in, r_out] as `DISK`. On the GPU, each crossing is
found by bisecting the step's cubic Hermite curve (not the straight chord
between step endpoints); on the oracle, by safeguarded Newton iteration with
DOPRI5 substeps.

Across the whole 320×180 picture, every agreed `DISK` pixel compares the
Boyer-Lindquist radius of its first equatorial crossing between the two
renderers (split by the critical mask just like the sky displacement), and
every `DISK` ray that continues through the disk to the sky also compares its
exit direction, travel time and frequency ratio (near-side disk rays that
fall into the horizon behind the disk have no sky exit; disagreeing on sky vs
captured behind the disk counts as a class flip). The acceptance line on the
first crossing radius outside the critical mask is a relative difference of
10⁻⁴ (0.01 %): the steepest radial feature in `accretion_disk.wgsl` is the
inner-edge rise `smoothstep(r_in, 1.09 r_in, r)` with peak slope
1.5 / 0.09 ≈ 16.67 per unit Δr/r_in, so Δr/r < 10⁻⁴ keeps that emission
change below half an 8-bit step (16.67 × 10⁻⁴ = 1.67 × 10⁻³ < 0.5/255) and
well below half a pixel's projected footprint on the disk.

The oracle still paints `DISK` pixels in warm amber; the GPU still paints its
glowing physical blackbody disk (procedural spiral streaks, optical depth,
Doppler and gravitational frequency shifts and ACES colour grade) over the
numbered sky grid. That is why every disk pixel appears in "Pixels whose
colour differs": this comparison validates one configuration (spin a/M = 0.6
from the film's camera) and its **ray geometry**—which pixels cross the disk,
where their first crossing lands, and where escaping rays reach the sky—not
other spins or cameras and not the GPU-only emission texture, brightness or
colour grade.

## Two renderers

| | Oracle | GPU column |
|---|---|---|
| Precision | f64 (about 16 digits) | f32 (about 7 digits) |
| Runs on | CPU, tiles on every core; later as WASM in web workers | GPU via [wgpu](https://wgpu.rs) and WGSL compute shaders |
| Integrator | Dormand-Prince 5(4) ([Dormand & Prince 1980](#sources)), tolerance 10⁻¹² | the same tableau ported to WGSL, tolerance chosen from the pixel size, 10⁻⁶ down to 1.2×10⁻⁷ ([the error atlas](#image-size-and-tolerance)) |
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
- **Critical mask.** Pixels whose oracle ray came within 3M(1 + ε_crit) of
  the hole (for a spinning Kerr hole, scaled to the retrograde outer photon
  orbit r_ph+(M, a)(1 + ε_crit), giving 3.9928 M at a/M = 0.6), with
  ε_crit = 0.1, have their displacement and first disk-crossing difference
  reported, not judged. Near the photon sphere a ray's error grows exponentially with
  every half orbit: linearising the orbit equation d²u/dφ² + u = 3Mu²
  around u = 1/(3M) gives δ'' = δ, so a deviation δ grows like e^φ, a
  factor e^π ≈ 23 per half orbit. No finite precision renders that region
  exactly, and the mask's size is reported beside every result. ε_crit was
  0.05 until the error atlas showed that f32 rounding alone kept a 4K frame
  and a zoomed view of the shadow's edge over the line next to 3.15 M at
  any tolerance; at 0.1 the masked annulus stays under a pixel wide in the
  gallery's frames ([decision D17](designs/warp-sim.md), amended; [the
  error atlas](#the-photon-ring)). A camera inside 3.3 M (the photon-sphere
  and near-horizon scenes) puts every pixel in the mask: those scenes are
  judged on class flips and failed rays only, and their displacements are
  reported.
- **Disk crossing radius.** For scenes with an accretion disk, every agreed
  `DISK` pixel compares the Boyer-Lindquist radius of its first equatorial
  crossing between the GPU and the oracle, with a provisional acceptance line
  of 10⁻⁴ relative error outside the critical mask. Escaping `DISK` rays also
  have their sky exit direction, travel time and frequency ratio compared, and
  disagreeing on sky vs captured behind the disk counts as a class flip.
- **Class flips and failed rays.** Both renderers must end every ray in the
  same class, inside the mask too, and that class must be a settled one (sky,
  captured or accretion disk): a ray that ends in a failure class (out of steps, step size
  underflow, null drift, invalid metric) fails the comparison even when both
  renderers fail it alike. A flip is excused only when the class edge has
  moved by less than a pixel: the GPU gives the pixel the settled class that
  a neighbouring pixel has in both renderers. A GPU ray that fails on the
  shadow's rim, or two pixels that swap classes across the edge, still fail.
  The mask excuses no flips, because every captured ray also comes within 3M
  of the hole: it would excuse the whole shadow, and a GPU shadow full of
  failed rays would pass. (This amends D17; the reviews of this page found
  the gaps.)
- **Class stability across frames.** Over a sequence of frames, a pixel
  whose class the GPU changes from one frame to the next fails only where
  the oracle's class changes too. It is the third part of D17, measured in
  the error atlas ([frame stability](#frame-stability)).

The displacement heatmap colours each pixel by its displacement:

![Heatmap legend](validation/images/heatmap-legend.svg)

Two more quantities are compared on every sky pixel, reported and not
judged: the **travel time**, the coordinate time the light took from the
sky to the camera, and the **frequency ratio**, by how much its frequency
changed between a static observer at the sky and the camera (gravitational
blueshift on the way in). The second row of each scene shows their relative
difference between the renderers, on one scale:

![Relative-difference legend](validation/images/relative-legend.svg)

f32 resolves a single value to about 10⁻⁷, so both differences sit near
that floor almost everywhere; they rise by a decade or two next to the
photon ring, where the paths themselves differ most. The travel-time map
also shows faint rings around the hole: they follow the pixels where the
GPU's adaptive integrator takes one step more or fewer than its neighbour,
which changes how the f32 rounding of the summed time falls.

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
| Bruneton's deflection table | Δ(e, u) at 432 table nodes | 6.2×10⁻⁸ relative to the mpmath value of each node; 2.5×10⁻⁵ rad from the stored float32 values | 10⁻⁶; 3.0×10⁻⁵ rad | [`external_fixtures.rs`](../crates/oracle/tests/external_fixtures.rs) |
| Thin-disk crossing radius | 9 Schwarzschild probe rays (near side, plunging, far-side arches, n = 1 subring) against the exact elliptic integral | 1.7×10⁻¹² (largest relative difference) | 10⁻⁶ (guard 10⁻⁸) | [`referees.rs`](../crates/oracle/tests/referees.rs) |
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
- **Thin-disk crossing radius** ([Darwin 1959](#sources);
  [Luminet 1979](#sources)). For Schwarzschild meridian probe rays launched
  from 50 M at varied inclinations and impact parameters—crossing the
  equatorial plane z = 0 on the near side, on plunging trajectories (b < b_c),
  on the lensed far-side arches (Δφ = π ± ι), and on the secondary (n = 1)
  photon-ring crossing—the oracle's `DISK` crossing radius is checked against
  the exact elliptic-integral orbit equation. Full thin-disk isoradials of
  Luminet (1979) are a planned follow-up.
- **Dop853**, the 8th-order Dormand-Prince integrator of
  [Hairer, Nørsett & Wanner 1993](#sources) (through the
  [`ode_solvers`](https://crates.io/crates/ode_solvers) crate), integrates
  the same equation: if the oracle and Dop853 agree but a physics referee
  disagrees, the fault is in the physics, not in the stepper.
- **SymPy and the Catalogue of Spacetimes** ([Müller & Grave 2009](#sources);
  [SymPy](https://www.sympy.org)) recompute the metric and its Christoffel
  symbols symbolically from a published source: if they agree, the fault is
  not in the metric kernel (compiled from one symbolic definition for
  Schwarzschild, Kerr, and the flat-slice warp bubbles, or hand-written for
  the charged black holes, wormholes, and black bounce).

## The GPU's metric

The GPU evaluates Schwarzschild, Kerr, and the flat-slice warp bubbles with
f32 WGSL generated from the same symbolic definition as the f64 Rust metric
([`crates/metric/build.rs`](../crates/metric/build.rs)), paired with provider
helpers and hand-written wormhole and charged-hole kernels in
[`crates/metric/shaders/metric.wgsl`](../crates/metric/shaders/metric.wgsl)
and
[`charged_holes.wgsl`](../crates/metric/shaders/charged_holes.wgsl).
A probe harness runs it on the GPU at points from just outside the horizon to
the sky, in both Kerr-Schild orientations, and compares it with the f64 Rust
metric at the same inputs:

<!-- generated:begin metric-probe -->
| Quantity | Largest relative error, 800 points |
|---|---|
| metric g_μν | 1.0×10⁻⁷ |
| inverse g^μν | 7.5×10⁻⁸ |
| geodesic acceleration −Γ^μ_αβ k^α k^β | 5.5×10⁻⁷ |
<!-- generated:end metric-probe -->

### Charged holes at rest

The scenes measured on this page have one uncharged hole or none. The
[two-black-hole demo](../README.md#two-black-holes-at-once) uses the solution
found independently by [Majumdar (1947)](https://doi.org/10.1103/PhysRev.72.390)
and [Papapetrou (1947)](https://inspirehep.net/literature/4126).
[Hartle and Hawking (1972)](https://doi.org/10.1007/BF01645696) showed that
it describes several extremally charged black holes at rest. The following
checks run in the test suite, separately from the measurements on this page.

- **SymPy** ([`referee/`](../referee/README.md)) derives the metric and its
  Christoffel symbols and confirms that it solves the Einstein-Maxwell
  equations. The Rust code matches to 10⁻¹⁰
  ([`sympy_referee.rs`](../crates/metric/tests/sympy_referee.rs)).
- **One hole of mass m.** The light-ring test checks that at circumference
  radius 2m the metric gives a tangential ray just the acceleration it needs
  to stay on a circle. The oracle traces rays to find the boundary between
  capture and escape (critical impact parameter 4m) and compares the bending
  angle of escaping rays with the exact integral
  ([`charged_holes.rs`](../crates/oracle/tests/charged_holes.rs)).
- **The GPU** must agree with the oracle on which hole swallows each ray, or
  that none does, in 13 views of two holes and one of three. Where a pixel
  differs, a ray within one pixel of it must give the GPU's answer
  ([`gpu_charged_holes.rs`](../crates/render/tests/gpu_charged_holes.rs)).

## The error atlas

The comparison above judges five stills. The error atlas asks where the f32
renderer is weakest and how its error behaves there: one row per kind of
stress, each tagged with the milestone that first populates it. Milestone 1
populates five rows; warp-wall gradients and caustics join with the warp
scenes of milestone 4.

<!-- generated:begin atlas-summary -->
| Row | Milestone | What it stresses | Measured | Verdict |
|---|:---:|---|---|---|
| [The photon ring](#the-photon-ring) | 1 | rays passing close to the photon sphere, where an error grows as 1/(b − b_c) | error just outside the mask: 2.7×10⁻⁴ rad at tolerance 10⁻⁶, 7.4×10⁻⁵ rad at 1.2×10⁻⁷; a 3° view of the shadow's edge: 0.2124 px | the law bounds every judged measurement; the zoomed view meets the line |
| [Image size and tolerance](#image-size-and-tolerance) | 1 | smaller pixels at larger sizes | largest judged displacement at the chosen tolerance: 0.0296 px at 320×180, 0.0704 px at 960×540, 0.0844 px at 1920×1080, 0.1549 px at 3840×2160 | the line holds at every size |
| [Long weak-deflection paths](#long-weak-deflection-paths) | 1 | cameras 1000, 5000 and 100000 M away with narrow fields of view | rays that stay beyond 10 M: largest displacement 0.0019 px, 0.0124 px, 0.2466 px | below the line |
| [Frame stability](#frame-stability) | 1 | a camera panning 0.125 px per frame | GPU class changes the oracle does not make: 0 of 104 | stable |
| [Sky radius](#sky-radius) | 1 | the sky sphere at 10³, 10⁴, 10⁵ M (oracle) | residual against Darwin with the tail beyond the sky: worst 1.6×10⁻¹⁰ | below 10⁻⁷ |
| Warp-wall gradients | 4 | steep metric gradients at an Alcubierre bubble's wall | not yet populated | |
| Caustics | 4 | rays focused into caustics behind a lens | not yet populated | |
<!-- generated:end atlas-summary -->

### The photon ring

Near the photon sphere a small error in a ray's path becomes a large error
in where the ray ends. The deflection angle diverges logarithmically as the
impact parameter b approaches b_c, α ≈ −ln(b/b_c − 1) + const
([Bozza 2002](#sources)), so its sensitivity to the impact parameter is
dα/db ≈ 1/(b − b_c). A ray whose closest approach lies d = r_min − 3M above
the photon sphere has b − b_c ≈ (b_c/6M) d², so whatever error the
integrator makes along it is multiplied by about 1/d² by the time the ray
leaves. The chart shows that for the black-hole scene at 1920×1080: each
marker is the largest error among the rays in one band of closest
approach, at three GPU tolerances; the dashed lines are the law,
θ ∝ 1/(b − b_c), with its two constants fitted once, on the atlas's first
run, to the rays just outside that run's mask, r_min = 3.15 M
(ε_crit = 0.05; [`tolerance.rs`](../crates/diff/src/tolerance.rs)).

![Angular error against closest approach](validation/images/atlas-photon-ring.svg)

The error grows by four decades between r_min = 4 M and the rays nearest
the photon sphere and follows the law's shape throughout, inside the mask
too, though not its exact values: a band can sit up to about twice above
its line, near the mask's edge at the smallest tolerance and far from the
ring, where the error levels off near 10⁻⁶ rad, the scale of f32 rounding
over a whole path. The error has two parts: the integration error,
proportional to the step tolerance, and a floor that f32 rounding leaves
however small the tolerance, θ ≈ (A · tol + B) · M / (b − b_c). At the
mask's edge, r_min = 3.3 M, that is θ_edge = K · tol + F, and that is the
bound the page checks and the tolerance policy relies on: every judged
error, in every band outside the mask, in every scene and at every
tolerance, stays under θ_edge, and one above it fails the page's claims.
The measured values and the bound:

<!-- generated:begin atlas-photon-ring -->
| Black-hole scene at 1920×1080 | tolerance 10⁻⁶ | tolerance 3.0×10⁻⁷ | tolerance 1.2×10⁻⁷ |
|---|---|---|---|
| Largest error just outside the mask (r_min ≥ 3.3 M) | 2.7×10⁻⁴ rad | 1.2×10⁻⁴ rad | 7.4×10⁻⁵ rad |
| The law there, K · tol + F | 3.9×10⁻⁴ rad | 1.6×10⁻⁴ rad | 9.6×10⁻⁵ rad |
| Largest error nearest the photon sphere (0.0056 M < r_min − 3M < 0.01 M, 16 rays, inside the mask) | 0.3685 rad | 0.1435 rad | 0.0826 rad |

The law θ ≈ (A · tol + B) · M / (b − b_c) with A = 20.6 rad and B = 3.4×10⁻⁶ rad ([`tolerance.rs`](../crates/diff/src/tolerance.rs)); at the mask's edge, where M / (b − b_c) = 16.2366, that is K = 334.4746 rad per unit of tolerance and F = 5.6×10⁻⁵ rad.

**The shadow's edge through a 3° field of view** (320×180, smallest pixel angle 2.9×10⁻⁴ rad: the law predicts up to 0.3294 px at the smallest tolerance).

| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/photon-ring-zoom-oracle.png) | ![GPU still](validation/images/photon-ring-zoom-gpu.png) | ![displacement heatmap](validation/images/photon-ring-zoom-heatmap.png) |

| Measure | Outside the mask: displacement judged | Critical mask (r < 3.3 M): displacement for information |
|---|---|---|
| Pixels | 24504 | 33096 (57.46 % of the image) |
| Sky displacement: max / 99th percentile / median | 0.2124 / 0.1015 / 0.0067 px | 574.5275 / 9.6189 / 0.2274 px |
| Travel time / frequency ratio: largest relative difference | 4.2×10⁻⁷ / 1.0×10⁻⁶ | 8.6×10⁻⁵ / 2.4×10⁻⁶ |
| Pixels whose colour differs | 2 | 4 |

| Whole image | |
|---|---|
| Class flips: judged / where the oracle's class edge moved by less than a pixel (360 edge pixels) | 0 / 0 |
| Rays that failed in both columns (a failure class, never an agreement) | 0 |
| Null drift: oracle (along the ray) / GPU (largest single step, then re-projected) | 3.1×10⁻¹¹ / 1.7×10⁻⁶ |
| Mean steps per ray: oracle / GPU | 434 / 52 |
| GPU step tolerance ([chosen from the pixel size](#image-size-and-tolerance)) | 1.2×10⁻⁷ |
| Oracle render time (18 CPU threads) | 421.1 ms |
| Scene file | [`validation/scenes/photon-ring-zoom.json`](validation/scenes/photon-ring-zoom.json), revision `3335b0663d6b` |
<!-- generated:end atlas-photon-ring -->

The zoomed view shows why the mask's edge sits at 3.3 M. Through a 3°
field of view a pixel subtends 2.9×10⁻⁴ rad. With the first mask, judged
from 3.15 M, f32's floor there was 2×10⁻⁴ rad, and this view stayed about
three quarters of a pixel off next to the mask whatever the tolerance.
Since b − b_c grows like d², moving the edge to 3.3 M cuts the floor
there by 3.6 times, and the view meets the line; the brightest pixels of
the heatmap still hug the shadow's edge, just outside the mask's annulus.
Views with still smaller pixels reach the floor again, like the 0.6° view
from 5000 M in [the long-path row](#long-weak-deflection-paths); there the
oracle remains the reference.

### Image size and tolerance

The line is measured in pixels, but the error is an angle: a larger image
or a narrower field of view has smaller pixels, and the same angle covers
more of them. The GPU column therefore chooses its step tolerance from the
frame's smallest pixel angle, at its corners: the largest tolerance whose
predicted θ_edge stays at half the line there, between f32's resolution
(1.2×10⁻⁷) and 10⁻⁶ ([`tolerance.rs`](../crates/diff/src/tolerance.rs)).
The gallery above is rendered that way. The black-hole scene at four sizes,
each rendered at every tolerance of the sweep:

![Largest judged error against tolerance](validation/images/atlas-tolerance.svg)

<!-- generated:begin atlas-sizes -->
| Image | Smallest pixel angle | Tolerance chosen | Predicted at the corners | Largest judged displacement: at 10⁻⁶ / chosen | 99th percentile, chosen | Accepted | Scene file |
|---|---:|---:|---:|---:|---:|:---:|---|
| 320×180 | 0.0027 rad | 10⁻⁶ | 0.145 px | 0.0296 / 0.0296 px | 0.0025 px | yes | [`black-hole.json`](validation/scenes/black-hole.json) |
| 960×540 | 9.0×10⁻⁴ rad | 5.0×10⁻⁷ | 0.25 px | 0.1196 / 0.0704 px | 0.0038 px | yes | [`sizes/black-hole-960x540.json`](validation/scenes/sizes/black-hole-960x540.json) |
| 1920×1080 | 4.5×10⁻⁴ rad | 1.7×10⁻⁷ | 0.25 px | 0.2567 / 0.0844 px | 0.0027 px | yes | [`sizes/black-hole-1920x1080.json`](validation/scenes/sizes/black-hole-1920x1080.json) |
| 3840×2160 | 2.2×10⁻⁴ rad | 1.2×10⁻⁷ | 0.4266 px | 0.5097 / 0.1549 px | 0.0045 px | yes | [`sizes/black-hole-3840x2160.json`](validation/scenes/sizes/black-hole-3840x2160.json) |

With the tolerance it chooses, the GPU column meets the line at every size of the row.
<!-- generated:end atlas-sizes -->

Each size's markers fall along the law until they reach the floor; the
coloured dashed lines are half a pixel at the centre of each size, where
this scene's photon ring sits. A size whose half pixel lies below the floor
cannot meet the line next to the photon ring at any tolerance. `warp-sim
render` says so when it renders a GPU column at such a pixel size, and the
oracle still remains the reference.

### Long weak-deflection paths

Far from the hole the deflection is small but the paths are long: from a
camera 10⁵ M away a ray crosses the whole scene to the sky sphere at
2 × 10⁵ M (10⁴ M for the nearer views), and its many steps could accumulate
f32 rounding. A narrow field of view keeps the shadow the same size in the
frame and makes each pixel small, so a weak-field error would show. Rays
that stay beyond 10 M from the hole, bent by less than about half a radian
(the Einstein ring and the sky around it), stay below the line out to
10⁵ M (0.25 px, half the line; they cross 0.5 px near 2 × 10⁵ M because f32
exit-direction rounding leaves an angular floor of about 7 × 10⁻⁷ rad). The
frames' worst pixels are again next to the photon ring: the whole-image
column. A pixel of the 0.6° view from 5000 M already subtends about as much
as the f32 floor at the mask's edge (about 5 × 10⁻⁵ rad), so there the
floor is reached; in the 0.03° view from 100000 M that same angular floor
(4.9 × 10⁻⁵ rad) spans 16.8 px, over 30 times the 0.5 px line. That is
acceptable for the black-hole live canvas because its controls keep the
field of view at 30° or wider, not 0.03°, so each pixel spans a far larger
angle: at 30°, 4.9 × 10⁻⁵ rad is 0.02 px at the 320×180 size of the table
(at tolerance 1.2 × 10⁻⁷; at the 10⁻⁶ tolerance 320×180 actually chooses,
the photon-ring table's 2.7 × 10⁻⁴ rad is 0.12 px), 0.13 px at 1920×1080,
and 0.26 px at a corner of a 4K landscape frame (3840×2160; 0.20 px at its
centre). Even the photon-ring table's worst measurement at 1.2 × 10⁻⁷
(7.4 × 10⁻⁵ rad) stays under the 0.5 px line in 4K landscape (0.39 px at a
corner, 0.30 px at the centre), though a 30° 4K portrait frame (2160×3840)
reaches 0.38 px for the 100000 M measurement and 0.58 px at the photon-ring
table's worst. The live validator itself does not enforce a minimum field
of view (and the accretion-disk view allows 10°, though its shipped scene
caps distance at 5000 M through its 10⁴ M sky), so custom narrow views at
10⁵ M cross 0.5 px next to the photon ring just as the table shows.

<!-- generated:begin atlas-weak-field -->
| Camera | Field of view | Smallest pixel angle | GPU step tolerance | Rays beyond 10 M: count / largest / 99th percentile displacement | Travel time beyond 10 M: largest relative difference | Whole image: largest judged displacement | Scene file |
|---|---:|---:|---:|---:|---:|---:|---|
| 1000 M from the hole | 3° | 2.9×10⁻⁴ rad | 1.2×10⁻⁷ | 52972 / 0.0019 / 7.3×10⁻⁴ px | 4.0×10⁻⁷ | 0.2405 px | [`validation/scenes/far-1000.json`](validation/scenes/far-1000.json), revision `1ffedeb52bf4` |
| 5000 M from the hole | 0.6° | 5.8×10⁻⁵ rad | 1.2×10⁻⁷ | 52964 / 0.0124 / 0.005 px | 4.7×10⁻⁷ | 0.7594 px | [`validation/scenes/far-5000.json`](validation/scenes/far-5000.json), revision `9b52c1d8ea82` |
| 100000 M from the hole | 0.03° | 2.9×10⁻⁶ rad | 1.2×10⁻⁷ | 52964 / 0.2466 / 0.107 px | 5.1×10⁻⁷ | 16.791 px | [`validation/scenes/far-100000.json`](validation/scenes/far-100000.json), revision `3af3c5d4eb01` |

**The view from 100000 M** (0.03° field of view):

| f64 oracle (CPU) | f32 GPU column | Displacement heatmap |
|:---:|:---:|:---:|
| ![oracle still](validation/images/far-100000-oracle.png) | ![GPU still](validation/images/far-100000-gpu.png) | ![displacement heatmap](validation/images/far-100000-heatmap.png) |
<!-- generated:end atlas-weak-field -->

### Frame stability

The live canvas re-renders as the camera moves. Where the oracle's class
edge, here the shadow's rim, moves across a pixel, both renderers change
that pixel's class in the same frame; a GPU column that changes a class on
its own flickers ([decision D17](designs/warp-sim.md), its third part). The
camera of the black-hole scene turns by an eighth of a pixel from one frame
to the next, over nine frames: one pixel in all.

<!-- generated:begin atlas-stability -->
| Frames | Pan per frame | Class changes between frames: oracle / GPU | GPU changes the oracle did not make (judged) | Oracle changes the GPU did not make | Every frame accepted (largest judged displacement) |
|---:|---:|---:|---:|---:|---|
| 9 | 0.125 px | 104 / 104 | 0 | 0 | yes (0.0397 px) |

![Class changes over the pan](validation/images/pan-stability.png)

Scene files: [`validation/scenes/pan/frame-0.json`](validation/scenes/pan/frame-0.json), revision `8f378702425b`, …, [`validation/scenes/pan/frame-8.json`](validation/scenes/pan/frame-8.json), revision `e1000a6b02d8` (GPU step tolerance 10⁻⁶).
<!-- generated:end atlas-stability -->

![Stability map legend](validation/images/stability-legend.svg)

The white ring is the shadow's edge sweeping a pixel to the side: those
pixels changed class in both renderers in the same frame. A magenta pixel
would be the GPU changing alone.

What the check catches depends on the pan step. A GPU class edge that sits
off the oracle's by more than one step (but less than a pixel) is excused in
each individual frame as a moved edge, yet it crosses each pixel a frame or
more after the oracle's and counts as an unmatched change. Conversely, within
one step, a GPU change occurring in the same frame pair as the oracle's is
matched even if it is spurious. Here the two edges coincide in every frame,
so neither case arises; a finer pan would resolve a smaller offset.

### Sky radius

The sky sphere sits at 10⁴ M, not at infinity, while the referees' answers
are for light coming from infinity. The oracle's comparison with Darwin
adds the closed-form remainder of the path beyond the sky
([decision D16](designs/warp-sim.md)); moving the sky shows that the
residual does not depend on where the sky is:

<!-- generated:begin atlas-sky-radius -->
| Sky radius | Rays | Residual: position angles | Residual: exit directions | Gate |
|---:|---:|---:|---:|---:|
| 10³ M | 14 | 1.6×10⁻¹⁰ | 1.6×10⁻¹⁰ | 10⁻⁷ |
| 10⁴ M | 16 | 7.5×10⁻¹¹ | 7.5×10⁻¹¹ | 10⁻⁷ |
| 10⁵ M | 16 | 9.1×10⁻¹¹ | 9.1×10⁻¹¹ | 10⁻⁷ |
<!-- generated:end atlas-sky-radius -->

## Speed

<!-- generated:begin performance -->
| Image | Rays | GPU step tolerance | GPU column (fastest of 5) | GPU rays per second |
|---|---:|---:|---:|---:|
| 320×180 | 57600 | 10⁻⁶ | 3.8 ms | 15.1 million |
| 960×540 | 518400 | 5.0×10⁻⁷ | 13.3 ms | 39.0 million |
| 1920×1080 | 2073600 | 1.7×10⁻⁷ | 50.8 ms | 40.9 million |
| 3840×2160 | 8294400 | 1.2×10⁻⁷ | 201.8 ms | 41.1 million |

The f64 oracle renders the 320×180 image in 427.0 ms on 18 CPU threads (348 steps per ray on average against the GPU's 34: its tolerance is 10⁻¹², the GPU's 10⁻⁶).
<!-- generated:end performance -->

The black-hole render times in the speed table and for the non-disk gallery
scenes were measured for v0.8.0 and kept when the page was regenerated on a
busy machine (for v0.9.0, v1.0.0, v1.0.1, v1.0.2, and after adding the
accretion-disk ray class). Since v0.8.0, `crates/render` changed in precomputed
terrain packing (`arizona::build_packed`/`from_packed`,
`Terrain::with_precomputed`), writing `Session::pin` uniform buffers and
`probe_list` at creation, passing `max_drift` through a local scalar copy in
`integrator.wgsl` to avoid an Apple Metal miscompilation, adding the
accretion-disk ray class (which leaves non-disk scenes on the same equations
and revision IDs), and per-pixel star discs (which alter only star skies,
leave the numbered-grid stills above identical, and showed no measurable
slowdown in an interleaved A/B check in [`performance.md`](performance.md)).
They wait for a quiet machine to be measured again.

Each time is the wall-clock time of a whole still as the CLI renders it:
tracing every ray and reading the colours back to the CPU, at the step
tolerance the image's pixel size calls for
([the error atlas](#image-size-and-tolerance)). The GPU column
traces rays in batches of about a million and spends a fixed budget of
integration work per ray and dispatch (a live view's preview spends more
per ray, at most the work of a dispatch of the image it previews), so no
dispatch runs long
enough for a browser to kill it, whatever the scene.

<!-- generated:begin laptop-estimate -->
**On an average laptop.** These times were measured on the Apple M5 Pro (Metal). A cross-vendor GPU compute benchmark, Geekbench 6 OpenCL, scores it about 87 000 ([Notebookcheck](https://www.notebookcheck.net/Apple-M5-Pro-gets-thrashed-by-Nvidia-RTX-5060-Laptop-in-OpenCL-benchmark-despite-impressive-generational-improvements.1244783.0.html)), AMD's Radeon 780M about 32 000 and Intel's Iris Xe G7 about 17 000 ([NanoReview](https://nanoreview.net/en/gpu-compare/radeon-780m-vs-intel-iris-xe-graphics-g7-96eu)): typical laptop GPUs are 2.7 to 5.1 times slower. Scaled by those ratios, a full-HD frame of this scene would take roughly 140 to 260 ms there (4 to 7 frames per second), and a 960×540 frame roughly 36 to 68 ms (15 to 28 frames per second): on the slower of them even half of full-HD resolution stays below real time (24 frames per second).
<!-- generated:end laptop-estimate -->

This is an estimate of how fast such a GPU traces, not a measurement: the
benchmark is not this shader, and the scaling assumes the integrator is
bound by arithmetic the way the benchmark is. The live canvas adds the
browser's frame pacing on top: in Chrome on the same machine a full-HD
frame takes about 60 ms while the page keeps painting at 60 Hz, no frame
longer than 17 ms (the site's WebGPU tests, measured on 2026-10-21), so the
canvas on a laptop GPU takes longer than these estimates of its tracing.

Demo 1, the black hole the reader flies around ([`site/black-hole.html`](../site/black-hole.html)),
shows the star sky, which costs more than the numbered grid above: the
demo's camera at 1920×1080 takes 53 ms against 39 ms for the grid, and at
3840×2160 174 ms against 125 ms (the CLI's GPU column, fastest of three,
measured on 2026-10-25). The Milky Way's density of faint stars, which
every star near a pixel needs, is a cube map the GPU fills once per
renderer; computing it star by star took 65 ms and 259 ms.

While the reader steers, each new view is traced first as a preview and at
full resolution once no edit arrives for 100 ms. Two preview sessions take
turns so a new preview can start while the previous one's completion is read
back. The page adapts preview resolution to the GPU: growing it while
previews arrive at the reader's chosen minimum rate (**Min FPS**: 30, 60, or
120 pictures per second, 60 by default), and shrinking it when views have to
wait ([`site/src/live/budget.ts`](../site/src/live/budget.ts)).

In Chrome on the M5 Pro, on a 1496×842 canvas at Min FPS 60, 20 seconds of
dragging kept the page at 60 Hz with no frame longer than 17 ms and delivered
59 to 60 new pictures per second (measured on 2026-10-25 via the demo's FPS
readout, at both the opening view and the innermost stable orbit). Previews
settled at roughly one million pixels—four fifths of the canvas—occasionally
probing full resolution, during which the picture rate dips to about 53 for a
quarter of a second. On a laptop GPU 2.7 to 5.1 times slower, the same policy
would settle at roughly a third to a fifth of that size (about 200,000 to
370,000 pixels on that canvas): an estimate from the benchmark ratios above,
not a measurement.

## Regenerating this page

```sh
WARP_GPU_TESTS=1 cargo test -p diff --test validation_page          # measure and check only
WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture
```

The test ([`crates/diff/tests/validation_page.rs`](../crates/diff/tests/validation_page.rs))
renders every scene with both renderers, runs the referee measurements and
the error atlas, and fails if any claim on this page does not hold (the error
atlas's larger sizes, which take most of a minute, are measured only when
writing).

- **Full regeneration (`WARP_SIM_UPDATE_DOCS=1`):** rewrites the scene files,
  images, and charts in [`docs/validation/`](validation/), the numbers in
  [`docs/validation/data.json`](validation/data.json), the generated blocks
  of this page, and its standalone HTML rendering
  ([`docs/validation.html`](validation.html)). Every generated table, sentence,
  and chart is built from `data.json` by
  [`crates/diff/src/evidence.rs`](../crates/diff/src/evidence.rs) and
  [`atlas.rs`](../crates/diff/src/atlas.rs), and CI
  ([`validation_files.rs`](../crates/diff/tests/validation_files.rs))
  rebuilds and verifies them so the page cannot drift from its data.
- **When to regenerate:** after any change to `crates/metric-compiler`,
  `crates/metric`, `crates/geodesic`, `crates/oracle`, `crates/render`,
  `crates/diff`, `crates/scene`, the referee fixtures in `fixtures/gyoto` and
  `fixtures/bruneton`, or `Cargo.lock` (all recorded below as the evidence
  fingerprint).
- **Prose-only edits (no GPU needed):** re-render `docs/validation.html` with:

  ```sh
  WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_files
  ```

Every scene file—including the error atlas scenes in `sizes/` and `pan/`—can
also be rendered on its own with
`warp-sim render docs/validation/scenes/<scene>.json`, which maps it onto
both renderers using the same code as this page
([`crates/diff/src/columns.rs`](../crates/diff/src/columns.rs)).

<!-- generated:begin provenance -->
Generated on 2027-01-01 from commit [`598280f20298`](https://github.com/ungerik/warp-sim/commit/598280f20298dfc16e9f7e0c8adc6e1ae3b09037) on Apple M5 Pro (Metal, IntegratedGpu) with 18 CPU threads, by

```sh
WARP_GPU_TESTS=1 WARP_SIM_UPDATE_DOCS=1 cargo test -p diff --test validation_page -- --nocapture
```

<details><summary>Evidence fingerprint (decision D18)</summary>

| Path | Git tree |
|---|---|
| `crates/metric-compiler` | `e66cdaded8edbbcd414942b5ccfbbdadf66083c5` |
| `crates/metric` | `ee0677f15b148994ddeba694ea7cc9349745bf84` |
| `crates/geodesic` | `065087a3e984c63f76dfa33944d177186225ba14` |
| `crates/oracle` | `e2246f6f79afb42c26c9e237f805aa28c8c49aff` |
| `crates/render` | `a55d86b74bef65562b1008565aa38a4c661378c9` |
| `crates/diff` | `56c4b18b0dfcea428fde116dd7ed39c29dce52f3` |
| `crates/scene` | `bb7e4a4ed36e0a9e824004dc9bc9c7b31e72feff` |
| `fixtures/gyoto` | `5b5eff147b34fb846a3985645d93a141a7353298` |
| `fixtures/bruneton` | `bb264e22bed6f0729d63a9c130b6ed9a73690a16` |
| `Cargo.lock` | `ce8ef26a3a0819162703aeaa42c6858ff227a623` |

</details>
<!-- generated:end provenance -->

## Sources

- Bozza, V. (2002). Gravitational lensing in the strong field limit.
  *Physical Review D* 66, 103001.
  [doi:10.1103/PhysRevD.66.103001](https://doi.org/10.1103/PhysRevD.66.103001),
  [arXiv:gr-qc/0208075](https://arxiv.org/abs/gr-qc/0208075)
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
- Hartle, J. B., & Hawking, S. W. (1972). Solutions of the Einstein-Maxwell
  equations with many black holes. *Communications in Mathematical Physics*
  26, 87–101. [doi:10.1007/BF01645696](https://doi.org/10.1007/BF01645696)
- James, O., von Tunzelmann, E., Franklin, P., & Thorne, K. S. (2015).
  Gravitational lensing by spinning black holes in astrophysics, and in the
  movie *Interstellar*. *Classical and Quantum Gravity* 32, 065001.
  [doi:10.1088/0264-9381/32/6/065001](https://doi.org/10.1088/0264-9381/32/6/065001),
  [arXiv:1502.03808](https://arxiv.org/abs/1502.03808)
- Johnson, M. D., Lupsasca, A., Strominger, A., et al. (2020). Universal
  interferometric signatures of a black hole's photon ring. *Science
  Advances* 6, eaaz1310.
  [doi:10.1126/sciadv.aaz1310](https://doi.org/10.1126/sciadv.aaz1310)
- Luminet, J.-P. (1979). Image of a spherical black hole with thin accretion
  disk. *Astronomy & Astrophysics* 75, 228–235.
  [INSPIRE 1730378](https://inspirehep.net/literature/1730378)
- Majumdar, S. D. (1947). A class of exact solutions of Einstein's field
  equations. *Physical Review* 72, 390–398.
  [doi:10.1103/PhysRev.72.390](https://doi.org/10.1103/PhysRev.72.390)
- Müller, T., & Grave, F. (2009). Catalogue of Spacetimes.
  [arXiv:0904.4184](https://arxiv.org/abs/0904.4184)
- Müller, T., & Weiskopf, D. (2011). Detailed study of null and time-like
  geodesics in the Alcubierre warp spacetime.
  [arXiv:1107.5650](https://arxiv.org/abs/1107.5650)
- Papapetrou, A. (1947). A static solution of the equations of the gravitational
  field for an arbitrary charge-distribution. *Proceedings of the Royal Irish
  Academy A* 51, 191–204. [INSPIRE 4126](https://inspirehep.net/literature/4126)
- Synge, J. L. (1966). The escape of photons from gravitationally intense
  stars. *Monthly Notices of the Royal Astronomical Society* 131, 463–466.
  [doi:10.1093/mnras/131.3.463](https://doi.org/10.1093/mnras/131.3.463)
- Vincent, F. H., Paumard, T., Gourgoulhon, E., & Perrin, G. (2011). GYOTO: a
  new general relativistic ray-tracing code. *Classical and Quantum Gravity*
  28, 225011.
  [doi:10.1088/0264-9381/28/22/225011](https://doi.org/10.1088/0264-9381/28/22/225011),
  [arXiv:1109.4769](https://arxiv.org/abs/1109.4769)
