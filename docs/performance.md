# Where the GPU's time goes

This page records what costs time when warp-sim draws a picture on the GPU,
how to measure it, and what made it faster (or did not). Its measurements come
from Showcase Demo 6, the S4 hover test ([`site/s4.html`](../site/s4.html),
[`docs/designs/s4-demo.md`](designs/s4-demo.md)): the most expensive scene
the site renders live, exercising every part of the GPU column (geodesic
integration in a warp bubble's curved spacetime, the ground height field,
plants, hull, and sky). The GPU lessons apply to every scene.

All native numbers were measured on an Apple M5 Pro (Metal, native `wgpu`) on
2026-10-27 and, for the second round of changes, on 2026-11-21 (before T22's
lensed light landed and again on top of it), alongside the two T22 lessons in
Chrome on 2026-11-21. For the black-hole scenes and the live canvas in Chrome,
see [`validation.md`](validation.md#speed).

- [Measuring](#measuring)
- [What a frame costs](#what-a-frame-costs)
- [Lessons for the GPU column](#lessons-for-the-gpu-column)
- [Starting a figure, and each edit](#starting-a-figure-and-each-edit)
- [Results](#results)
- [What would help next](#what-would-help-next)
- [Sources](#sources)

## Measuring

```sh
cargo run --release -p web --example s4_profile                    # six views, previews
cargo run --release -p web --example s4_profile -- --full          # and the full image
cargo run --release -p web --example s4_profile -- --save DIR      # keep the frames
cargo run --release -p web --example s4_profile -- --compare DIR   # pixels against them
cargo run --release -p web --example s4_profile -- --figures docs/performance
cargo run --release -p web --example s4_profile -- --scene FILE    # another scene's view too
```

The profile ([`crates/web/examples/s4_profile.rs`](../crates/web/examples/s4_profile.rs))
traces the S4 scene in six views exactly as the live canvas does
(`web::live_jobs`): the scene file's view with its "Time distortion" bubble,
the same without a bubble and with the "Hover" bubble, the page's "Outside
the hangar" view with and without the bubble, and "Under the craft". It
times each at the preview size, 421×237 (and with `--full` at 1280×720, one
anti-aliasing sample of the sixteen the finished image takes) as the fastest
of several renders, and prints the rays' mean steps and right-hand-side
evaluations (RHS: one evaluation of the geodesic equation, the integrator's
unit of work) from the diagnostics texture. The six views are all of the
Papoose site: `--scene FILE` adds the view of another scene file, the
Arizona site's for a change to the ground or the plants, a black hole's for
one to the integrator.

Five habits made the measurements below trustworthy:

- **Keep the pixels.** `--save` before a change and `--compare` after it say
  whether an optimisation changed the picture. The changes below changed no
  pixel, in all six views, preview and full image.
- **Interleave.** The GPU is shared with the desktop, and the same build
  varies by a few per cent from run to run. Compare the old build and the
  new one run after run, A B A B, and take the fastest of several renders
  each time.
- **Mind the shader cache.** The first run after a shader change compiles
  every pipeline afresh, about a second for the desert's integrator; macOS
  caches the result, and later runs take tens of milliseconds.
- **Switch a part off to price it, carefully.** Replacing a function by a
  stub that returns "nothing here" prices that function, but the compiler
  then deletes everything that only fed it. Stubbing the plants' sphere trace
  saved 32%, and stubbing either the trees' or the shrubs' trace alone saved
  3 and 6%: the first stub had also deleted the work of finding the plants,
  which the trace's result was the only use of.
- **Run a part twice to price it, and expect less.** A second call of a
  function on almost the same arguments, its result used only in a test the
  compiler cannot decide, prices the function and deletes nothing. The price
  comes out high: run twice, the search for the ground inside one terrain
  cell (`cell_crossing`) cost 14%, and a closed form that replaced nearly all
  of it gained 2%. A doubled part says where to look, the change itself what
  it is worth.

## What a frame costs

![The S4 scene's opening view: a metal disc hovering over the desert, magnified inside a dome of bent light, shrubs and Joshua trees around it](performance/s4-start.png)

![The same view coloured by the right-hand-side evaluations each pixel's ray took, on a logarithmic scale from 10 (dark purple) through about 100 (blue) to 3000 (yellow): the ground blue, the sky teal, the bubble's sphere green, brightest in a thin yellow-green ring at its wall](performance/s4-start-rhs.png)

![The same view without the bubble, coloured the same way: the ground blue, the sky teal, a little greener just above the horizon](performance/s4-start-no-bubble-rhs.png)

The opening view, and how much integration each of its rays took, with the
bubble and without it (640×360, generated by the profile's `--figures`, on
the validation page's logarithmic viridis ramp, `diff::heatmap`). A
ray that misses the bubble takes about 14 steps of 7 RHS each, a hundred
evaluations: a few steps that double in length out to 2 km chords until it
reaches the ground or climbs above every hill. Inside the bubble's support
sphere steps are short (half a metre in its wall, decision D20 A), so
every ray through it costs several hundred evaluations, and the rays that
graze the wall, the thin bright ring, two thousand and more.

Which part of the GPU column costs what, from switching parts off one at a
time (the six views' previews together, 132 ms before the changes below):

| Part switched off | Previews | Share |
|---|---:|---:|
| none | 132 ms | |
| the plants (walking their cells, finding them, tracing them) | 80 ms | 39% |
| the curved steps' sub-chords (decision R10) | 121 ms | 8% |
| the sun's shadow ray | 124 ms | 7% |
| the dispatch budget (each preview traced in one dispatch) | 128 of 150 ms¹ | 15% |
| three of a bilinear height lookup's four texture loads | 132 ms | none |
| three of the bubble metric's ten evaluations per step | 129 ms | 3% |

¹ Measured while the desktop kept the GPU busier: the same previews took
150 ms with the budget.

Priced the other way, each part run twice (the previews at 106 ms, after
the first round of changes below, and high as such prices are): the
ground's march 27%, the plants 31%, the hull 5%, and all of them for the
steps inside a bubble 29% of a bubble view. The dispatch budget's share
grew as the rest got faster: those previews took 110 ms with the budget
and 79 ms in one dispatch, 28%, which the second round's change to the
budget takes a part of ("A budget is for a dispatch, not for a ray").

The bubble makes a view about five times dearer (the opening view's preview,
35 ms against 7 ms without it) although its rays take only 2.3 times the
evaluations on average (230 against 101). The difference is the tail: the
slowest rays, 2233 evaluations against 253 without the bubble, decide how
long everyone waits, as the next section explains.

## Lessons for the GPU column

**The GPU runs threads 32 at a time, in lockstep.** A group of 32 threads
executes one instruction for all of them; where their paths differ it runs
each path in turn with the others idle, and it finishes when its slowest
thread does ([Aila & Laine 2009](#sources)). Three consequences:

- *Neighbouring pixels belong together.* The integrator used to give a group
  32 pixels of one row; rays through an 8 × 4 tile of pixels take more similar
  paths (into the bubble or past it, onto a shrub or the ground), so a group
  waits less for its slowest ray. `ray_slot` in
  [`integrator.wgsl`](../crates/render/shaders/integrator.wgsl) assigns
  threads to pixels that way, without moving the ray state: 10% faster.
- *An early exit pays only when the whole group takes it.* Walking a ray's
  plant cells, each cell runs the union of what its 32 threads need: if one
  thread's cell holds a plant, all 32 wait while it is found, placed on the
  ground and traced. Making the empty cells cheaper for the thread that has
  one gained 2% (`plant_candidate` rolls its dice before the costlier
  cluster noise); the plants still take two fifths of the frame. Fewer cells
  walked, or cells that cost the same for every thread, is what would help.
- *What every ray does once belongs after the loop.* A ray's last act is
  the shading of the surface it ends on: a shadow ray towards the sun, the
  haze, the ground's noise. Inside the integration loop a group ran it once
  for every iteration at which one of its rays arrived, the other threads
  idle each time. `advance` now keeps the hit and shades it after the loop,
  once for all the group's rays that arrived in this dispatch: 4% faster.

**What stays live costs everywhere.** A GPU thread's registers are shared
out among the threads a core keeps in flight; a kernel that keeps more
values live keeps fewer threads in flight to hide memory latency. The hull's
profile was a module-scope `var<private>` array, sixteen points the compiler
had to keep for the whole `advance` kernel; as a constant copied inside the
one function that loops over it, it costs nothing outside it: 6% faster for
every view, not only those with the hull in sight. One `advance` kernel holds
the integrator, the ground, the plants, the hull and the shading at once (a
"megakernel", [Laine, Karras & Aila 2013](#sources)), so its heaviest part sets the
cost of all of them.

**Start a hierarchy where the query's size calls for.** The ground's march
skips empty space with a maximum pyramid ([Tevs, Ihrke & Seidel 2008](#sources)) and
started every chord at the pyramid's top, the whole grid. In the bubble's
wall a step is half a metre, and every step descended ten levels, a texture
load each, to reach the cells it crosses. Starting at the level whose nodes
are a few times the chord's length finds the same crossings: 7% faster.
(The stretch of a chord marked as near enough to the ground for the plants
gets tighter with finer nodes, still within the margin `PLANT_REACH` keeps
over the tallest plant.)

**Walk only what can be hit.** The ground's march marks the stretch of a
chord that comes within reach of the ground, and the plants' cells are
walked there. One reach served both kinds of plant, 16.5 m for a saguaro of
10 m, though a shrub is 0.72 m tall and its cells are the many, 2.5 m wide
against the trees' 14 m: a ray coming down to the ground at a shallow angle
walked up to a hundred shrub cells it passed metres above. The march now
marks a second stretch for the shrubs, within a shrub's height of the
ground and the most the ground beside a node can rise to a shrub's foot
(`shrub_reach`; `Terrain::shrub_rise` measures the steepest ground of each
grid, 4.65 m at Papoose, whose slopes reach 72°): the previews are 14%
faster for it and the full images 12%, most where rays cross a bubble above
the ground or come down to it from above. A first version cut the stretch at
a fixed 4 m, which assumed slopes under 69° and dropped the shrubs on
steeper ground; the measured reach costs nothing measurable and changes no
pixel of the six views.

**Give the common case its own path.** The ground is three nested grids,
and every chord was cut at each grid's box and its pieces marched in turn.
A chord with both ends inside the finest grid, the 6 km around the craft,
lies in it whole, and nearly every chord is such: each step through a
bubble, the first steps of every ray. `terrain_hit` tests that first and
marches the one grid: 5% faster.

**Texture loads and the metric's arithmetic are not the bottleneck.** Three
fewer loads per bilinear height and three fewer bubble-metric evaluations
per step changed the time within noise. A lookup table or a cache for either
would buy nothing.

**The tail sets the pace.** An `advance` dispatch spends a budget of RHS per
ray (`SessionOptions::rhs_budget`, 224), so no dispatch runs long enough for
a browser to give up on the GPU (decision R13). At 224 a ray that needs
2233 evaluations needs ten dispatches or more, and a preview is done when
its last ray is. Natively that cost 15% at first (traced in one dispatch,
the previews took 128 ms instead of 150) and 28% once the rest was faster.
In the browser it cost more, because the renderer cannot wait for the GPU:
each animation frame it submits at most three times two dispatches per
session (the counter readbacks that say a preview is done arrive a frame
later), so a bubble preview took several frames whatever its size. That is
why smaller previews bought little rate in bubble views: at Min FPS 60 the
desert's previews fell to the smallest size, 133×75, and still reached
about 50 a second ([s4-demo.md](designs/s4-demo.md), "The craft's dials").

**A budget is for a dispatch, not for a ray.** What has to stay bounded is
a dispatch's work, rays times budget, and a preview has a third to a
thirtieth of the rays of the image it previews. A live view's previews now
spend as many times 224 per ray as they have fewer rays than that image's
batch, at most 8 times, and the batch counts for at most 262,144 rays
(`SessionOptions::budget_batch`, `batch_budget`; `render::LiveRender` sets
it through `preview_budget_batch`). A preview's dispatch does at most the
work of one of the full image's dispatches, which the page ran before, and
its slowest rays end in a few dispatches instead of ten and more. The full
image keeps 224, as does any session traced alone. No pixel depends on the
budget.

Two looser rules were tried first, and both dropped frames. The first took
a million rays (`DEFAULT_MAX_BATCH`, the batch 224 was qualified on with a
black hole) as every session's reference. Where a bubble bends the shadow
rays (T22) a ray's shading takes thousands of evaluations, and a preview of
150,000 rays at six times the budget, or one of 300,000 at three times,
puts more work into one dispatch than the page can present around. With
the previews' size held fixed in Chrome, looking around from the hangar
yard: at 100,000 rays every frame took 16.8 ms, at 150,000 one run in six
had a frame of 33 ms, at 300,000 every run had frames of 33 to 100 ms. The
preview policy ([`site/src/live/budget.ts`](../site/src/live/budget.ts)) judges the pictures' rate, not
the frames', so it grew the previews into that range and most three-second
looks around dropped a frame. The second rule took the previewed image's
own batch without a cap: right on a canvas of 748×421, and the first rule
again on a screen of two device pixels a CSS pixel, where the same figure
is 1496×842 and its batch a million rays (a frame of 33 ms in five looks
around of five). The cap is a quarter of that, under the 315,000 rays of
the canvas the rule was first measured on.

Measured in Chrome on top of T22 with the site's WebGPU tests
([`site/tests/e2e/webgpu.spec.ts`](../site/tests/e2e/webgpu.spec.ts)),
alternating `main` and this round. The canvas is 748×421 at 1× scale and
1496×842 at a device scale factor of 2 (five to ten looks around per cell at
Min FPS 30, three to six at Min FPS 60, and three to six flows):

| Canvas | Scenario (with the bubble) | Before | After |
|---|---|---|---|
| 748×421 | Hangar yard, Min FPS 30 — preview size | 135×76 to 224×126 | 368×207 to 447×251 |
| 748×421 | Hangar yard, Min FPS 30 — new pictures/s (FPS readout) | 28 to 32 | 33 to 36 |
| 748×421 | Hangar yard, Min FPS 60 — preview size | 133×75 (minimum) | 247×139 to 276×155 |
| 748×421 | Hangar yard, Min FPS 60 — new pictures/s | 34 to 37 | 51 to 53 |
| 748×421 | 2c flow through Hover bubble, rendered to done | 1.85 s | 1.35 s (1.86 s once in four) |
| 748×421 | Longest frame | 16.8 ms | 16.8 ms |
| 1496×842 | Hangar yard, Min FPS 30 — preview size | 156×88 to 217×122 | 336×189 to 429×241 |
| 1496×842 | Hangar yard, Min FPS 30 — new pictures/s | 28 to 31 | 32 to 39 |
| 1496×842 | Hangar yard, Min FPS 60 — preview size | 133×75 | 200×112 to 260×146 |
| 1496×842 | Hangar yard, Min FPS 60 — new pictures/s | 34 to 36 | 46 to 52 |
| 1496×842 | Longest frame while looking around | 16.8 ms | 16.8 ms |
| 1496×842 | 2c flow, rendered to done | 2.84 s | 2.34 s |
| 1496×842 | 2c flow — longest frame | 67 ms | 50 ms |

The previews have about four times the pixels at a higher rate, and no
frame is longer than before. The flow's full image keeps its budget; the
shader's changes alone bring it under the next frame boundary. The last two
rows are not this round's doing and are not good: since T22 the full image
of a canvas of a million rays holds frames of 50 ms and more while it
traces, on main and here ("What would help next").

Measured on one GPU. What a preview's dispatch may cost is bounded by the
full image's, but on a slower GPU the previews are small, and a small
preview's dispatch is now up to eight times what it was: the page may
paint at a lower rate there while the reader steers, where before it kept
its rate and took more frames a preview. `max_budget_scale` and
`PREVIEW_BUDGET_BATCH` are the two dials ([`TODOS.md`](../TODOS.md), "Measure the preview
budget at the presets on a slow GPU").

Two guesses at where the budget's time went were wrong. It is not the
round trips to the CPU: queueing more dispatches a submission once nine
rays in ten had finished gained nothing natively. And it is not the
finished rays' threads: telling a finished ray by its status word alone,
instead of loading its 112 bytes first, gained 2% (kept, in `advance`).

**A ray's last act must fit a dispatch too.** A dispatch gives each ray 32
trials, and surface shading—a ray's last act—used to run in one go
beyond that. With T22's lensed light, shading traces its shadow ray
through a bubble up to nine times (Broyden's corrections towards the sun)
and its reflection once, 150 to 600 trials, and the longest frame looking
along the ground rose from 16.8 ms to 550 ms; capping those trials at a few
budgets still left 100 to 200 ms frames, and the shadows wrong. Shading
is resumable now: the ray hands it to the environment, which keeps
its state in a 160-byte record per ray slot and continues within each later
dispatch's budget (`env_shade_begin`, `env_shade_continue` in
[`env_desert.wgsl`](../crates/render/shaders/env_desert.wgsl)). The longest
frame is 16.8 ms again, and the work is no more than before: a 2c flow
through the Hover bubble renders to done in 1.9 s instead of 6.9 s, as the
other rays of a group no longer wait for the slow shadings
([s4-demo.md](designs/s4-demo.md), Implementation notes, T22).

**Compile only what a scene shows.** The first night scene filled the Milky
Way's density map with the stars' integrator, built for it: 617 ms of a
frame on a cold shader cache. The map has a module of its own now
([`density_map.wgsl`](../crates/render/shaders/density_map.wgsl)).

## Starting a figure, and each edit

A figure's WebGPU device lives as long as the figure is live: scrolled out
of view, it is destroyed, because wgpu's WebGPU objects release nothing
when dropped, and scrolled back, the figure starts on a new device. What a
start builds therefore matters as much as what it traces:

| At every start | Before | Now |
|---|---|---|
| the black-hole scenes' integrator, their star map and the metric probe's pipeline, which Demo 6 does not use by day (at night, since T22, it fills the star map with a module of its own) | built with the device: 869 ms on a cold shader cache, 15 ms warm | built when a scene first needs them; the device takes 9 to 14 ms |
| the terrain: hashing and decoding 2.7 MB of height PNGs | 18 to 38 ms of the page's main thread (WASM in Node) | once a page: the view freed hands its terrains to the next (`Grounds::with_built`) |
| the terrain's maximum pyramids | 6 to 9 ms (WASM) at every upload | once a terrain (`Terrain::pyramid`), kept with it: about 9.5 MB of the page's memory beside the terrain's 7 MB of heights, for each of the two terrains a page keeps |
| the desert's integrator, the sky's tables, the terrain's textures | about 1.2 s on a cold shader cache, 29 ms warm | unchanged: a new device needs them |

Keeping one device for the page across starts would remove the last row
too; it is a larger change, to the device's lifecycle and to how the page
frees GPU memory.

An edit (a camera move, a dial) costs the CPU about 24 µs: parsing the
scene, its revision id, the full and the preview job. Each revision also
fills its own sky-view table on the GPU, again when neither the sun nor the
camera's height changed; at 192 × 108 texels it is a small pass, not
measured on its own, and a cache for it would not show in the times above.

## Results

### The first round (2026-10-27)

The tiles, the march's starting level, the plant roll before its noise and
the hull's profile as a local constant. The six views before and after
them, each preview the fastest of nine renders and each full image of
three, the two builds run in turn twice (one anti-aliasing sample; the
finished image takes sixteen):

| View | Preview 421×237 before | after | Full 1280×720 before | after |
|---|---:|---:|---:|---:|
| opening view, "Time distortion" bubble | 35.3 ms | 29.1 ms | 168.3 ms | 123.8 ms |
| opening view, no bubble | 7.0 ms | 5.9 ms | 46.2 ms | 41.3 ms |
| opening view, "Hover" bubble | 41.0 ms | 32.1 ms | 190.8 ms | 144.9 ms |
| outside the hangar | 34.8 ms | 26.1 ms | 171.4 ms | 122.1 ms |
| outside the hangar, no bubble | 7.0 ms | 5.9 ms | 47.0 ms | 40.1 ms |
| under the craft | 8.0 ms | 5.7 ms | 46.7 ms | 36.5 ms |
| all six | 133.0 ms | 104.7 ms | 670.5 ms | 508.7 ms |

The previews are 21% faster and the full images 24%, with every pixel as
before. In Chrome the page spends the gain on larger previews: in the
site's WebGPU test that looks around from the hangar yard for three
seconds at Min FPS 30 ([`site/tests/e2e/webgpu.spec.ts`](../site/tests/e2e/webgpu.spec.ts)), the previews
settled at 571×321 and 607×341 against 447×251 and 499×281 before, about
1.5 times the pixels, at up to 40 new pictures a second against 37, the
page painting at 60 Hz throughout (two runs of each build, in turn).

The black-hole scenes of the [validation page](validation.md#speed),
regenerated with these changes, kept every pixel and their times (within
1%): the tiles pay where neighbouring rays part ways, at a warp bubble's
wall and among the plants.

### The second round (2026-11-21)

A preview's budget by its share of its image's rays, the shrubs' own
reach, the chord inside the finest grid, the shading after the loop and the
finished ray told by its status. The same six views, measured the same way
on top of T22's lensed light (which made a bubble's views about twice as
dear: the shadow ray and the hull's reflection are traced through the
bubble), main and this round run in turn three times:

| View | Preview 421×237 before | after | Full 1280×720 before | after |
|---|---:|---:|---:|---:|
| opening view, "Time distortion" bubble | 56.5 ms | 37.8 ms | 228.7 ms | 174.2 ms |
| opening view, no bubble | 6.7 ms | 5.7 ms | 42.5 ms | 36.7 ms |
| opening view, "Hover" bubble | 61.0 ms | 40.5 ms | 242.3 ms | 183.4 ms |
| outside the hangar | 61.4 ms | 40.2 ms | 234.4 ms | 178.0 ms |
| outside the hangar, no bubble | 6.2 ms | 5.3 ms | 41.4 ms | 35.7 ms |
| under the craft | 12.2 ms | 10.7 ms | 81.5 ms | 72.9 ms |
| all six | 203.8 ms | 140.2 ms | 870.8 ms | 680.9 ms |

The previews are 31% faster and the full images 22%, with every pixel as
before in these six views and in four of the Arizona site (the scene
file's, from the ground, from 45 m up and from 470 m away; `--scene`),
preview and full image. A full image of 1280×720 is one batch of nearly a
million rays and keeps its budget, so its gain is the shader's alone; a
421×237 preview of it spends twice the budget a ray (the profile traces
its previews as the live canvas does), and with the first rule's ten times
the previews were 40% faster. What the page makes of it in Chrome is in the
table under "A budget is for a dispatch, not for a ray": the bubble's
previews have about four times the pixels at a higher rate.

The black-hole scenes of the [validation page](validation.md#speed),
regenerated, kept every pixel, and their times: traced with the old build
and the new in turn (`--scene`, the validation page's black hole), an image
takes 1.4 ms at 320×180, 7.8 ms at 960×540 and 31.6 ms at 1920×1080 with
either. Its rays need 526 evaluations at most, three dispatches at the old
budget. (The page's
own times are of whole stills with the readback, taken a month apart: up
to 8% apart from 960×540 up, and 1.4 ms against 3.7 at 320×180.)

**On an average laptop.** The [validation page](validation.md#speed)
scales the M5 Pro's times to typical laptop GPUs by a cross-vendor compute
benchmark: they are 2.7 to 5.1 times slower. By those ratios the opening
view's 421×237 preview would take roughly 100 to 195 ms there instead of
38 ms. In Chrome at Min FPS 30 the M5 Pro holds about 35 previews a second
of the bubble at about 400×225; a GPU 2.7 to 5.1 times slower would hold 30
a second at a quarter to a half of those pixels, roughly 190×110 to
265×150. This is an estimate from the benchmark ratios, not a measurement:
the benchmark is not this shader.

## What would help next

- **A plant grid per revision.** The plants are hashed instances, nothing
  stored (decision D6 A): every cell a ray crosses is hashed, its cluster
  noise and ground height computed, again for every ray and every step. A
  compute pass per revision could write the plants within range of the
  camera into a grid, each cell its plant's footprint, height and foot, and
  a coarser level marking empty blocks, as the ground's pyramid does. A
  cell would cost one load for every thread, and the walk could skip empty
  blocks: still the largest lever left, though the shrubs' reach took the
  cells walked far above the ground out of it.
- **A straight ray's first step.** A ray starts with the step controller's
  cautious first guess and grows it tenfold a step at most: about seven of
  a straight ray's fourteen steps, each with its tests against the ground,
  the plants and the hull, are spent before the first chord of full length
  (starting at the cap, the opening view without its bubble takes 54
  evaluations a ray instead of 101). Where the ray has no acceleration at
  its start (flat
  space, or outside every bubble's support sphere) it is straight as far as
  the step cap reaches and could start there. Measured as a prototype on
  top of the second round: the previews 9.5% faster, the full images 13%,
  the views without a bubble 22 to 34%. It moves where chords begin and
  end, so pixels change: 0.1 to 0.5% of them, most by 1/255, up to a
  hundred a view at the plants' edges by more (a plant's hit tolerance grows
  with the distance from its chord's start, `plant_cell_hit`; it should
  grow with the distance from the camera first). The posters and the
  validation page would be rendered again.
- **The full image on a canvas of a million rays.** Since T22 a full image
  whose batches hold a million rays (a figure 1496×842 on a screen of two
  device pixels a CSS pixel) holds frames of 50 to 67 ms while a bubble's
  view traces: its dispatches spend 224 a ray on a million rays, and a
  lensed shading makes each of those evaluations dearer than the black
  hole's the pair was qualified on. A smaller batch for a desert with a
  bubble, or the budget scaled down for a large one as it is scaled up for
  a small one, would bound it; the picture's rate while steering does not
  depend on it.
- **Trees on steep ground.** The trees' reach is a fixed 16.5 m
  (`PLANT_REACH`), which assumes ground under about 63° beside a Joshua
  tree of 7 m and 4.9 m in radius; Papoose reaches 72°. A tree on a cliff's
  edge can be missed from below, as a shrub could before `shrub_rise`. The
  same bound from `Terrain::steepest` would fix it, at the cost of more
  tree cells walked, and would lift the cap `PLANT_REACH` puts on the
  shrubs' reach.
- **One device per page**, kept across starts (above).
- **The sub-chords and the shadow ray**, 8% and 7%: smaller, and each
  bounded by a decision (R10, R13) that a change would have to keep.

### Measured and set aside

Prototypes of 2026-11-21 that did not earn their place:

- **Compacting the active rays between dispatches** ([`TODOS.md`](../TODOS.md), "Active-ray
  compaction between dispatches"). From the right-hand-side evaluations of
  every ray: the 8 × 4 tiles keep a thread group 89 to 96% busy in the six
  views (a group's work is its slowest ray's; rows of 32 pixels gave 70 to
  92%). Perfectly packed groups would save a tenth of the integration at
  most, before the cost of packing them.
- **More dispatches a submission in the tail**, eight or sixteen times as
  many once nine rays in ten have finished: no gain natively, 4% slower at
  sixteen.
- **Longer chords near the ground**, 16 or 64 km instead of 2 km
  (`ENV_MAX_STEP`): no gain; the steps a straight ray takes are its first,
  short ones (above).
- **The ground's crossing in a cell in closed form** (along a chord the
  bilinear ground is a parabola): 2% faster, and a tenth of a per cent of
  the pixels change by 1/255.
- **A lower reach for Papoose's trees**, 12.5 m for Joshua trees of 7 m
  instead of the 16.5 m a saguaro needs: 1%, within the noise.

## Sources

- Aila, T., & Laine, S. (2009). Understanding the efficiency of ray
  traversal on GPUs. *Proceedings of High Performance Graphics 2009*,
  145–149. [doi:10.1145/1572769.1572792](https://doi.org/10.1145/1572769.1572792)
- Laine, S., Karras, T., & Aila, T. (2013). Megakernels considered harmful:
  wavefront path tracing on GPUs. *Proceedings of High-Performance Graphics
  2013*, 137–143. [doi:10.1145/2492045.2492060](https://doi.org/10.1145/2492045.2492060)
- Tevs, A., Ihrke, I., & Seidel, H.-P. (2008). Maximum mipmaps for fast,
  accurate, and scalable dynamic height field rendering. *Proceedings of the
  2008 Symposium on Interactive 3D Graphics and Games*, 183–190.
  [doi:10.1145/1342250.1342279](https://doi.org/10.1145/1342250.1342279)
