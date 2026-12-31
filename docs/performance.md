# Where the GPU's time goes

This page records what costs time when warp-sim draws a picture on the GPU,
how to measure it, and what made it faster (or did not). Its measurements come
from Showcase Demo 6, the S4 hover test ([`site/s4.html`](../site/s4.html),
[`docs/designs/s4-demo.md`](designs/s4-demo.md)): the most expensive scene
the site renders live, exercising every part of the GPU column (geodesic
integration in a warp bubble's curved spacetime, the ground height field,
plants, hull, and sky). The GPU lessons apply to every scene.

All native numbers were measured on an Apple M5 Pro (Metal, native `wgpu`) on
2026-10-27, on 2026-11-21 (second round, before and on top of T22's lensed
light), and on 2026-12-12 (third round: wavefront compaction, baked plant
grid, adaptive 2×2 lensed shading, and metric/integrator fast paths). For the
black-hole scenes and the live canvas in Chrome, see
[`validation.md`](validation.md#speed).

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
  whether an optimisation changed the picture. The first and second rounds'
  changes changed no pixel, in all six views, preview and full image; the third
  round's approximations keep full-resolution PSNR at 27–39 dB (MAE 0.3–1.4/255)
  with every black-hole and validation claim unchanged.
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
batch, at most 8 times, and the batch counts for at most 262,144 rays in the second round—raised to
524,288 (`1 << 19`) in the third round below (`SessionOptions::budget_batch`,
`batch_budget`; `render::LiveRender` sets it through `preview_budget_batch`). A preview's dispatch does at most the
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

**Code a scene never runs still costs it.** The warp voyage's sky (spectral
tables, the spiral galaxy, the foreground stars) first went into the stars
environment behind a `voyage_flags` branch no other scene takes. The
black-hole benchmark still slowed down by 8 to 12% at 960×540 and above
(1920×1080: 32.2 ms on `main`, 34.7 to 35.7 ms with the voyage sky inlined;
3840×2160: 118 to 121 ms against 129 to 136 ms; fastest of nine runs each,
alternating the two builds on the same machine). The likely cause is that
the compiler reserves registers for the largest path in `finish`, which
lowers the occupancy of every kernel that inlines it. The voyage sky now
lives in its own piece,
[`env_voyage.wgsl`](../crates/render/shaders/env_voyage.wgsl), which only
voyage jobs compile (`shader::voyage_environment`,
`Renderer::voyage_integrator`). With that split the benchmark is back
within noise of `main` (1920×1080: 33.6 ms against 33.1 to 33.6 ms). The
regenerated speed table first showed a jump from 32.2 to 41.6 ms, but the
CPU oracle in the same table slowed by 5 to 9% as well. A shader change
cannot do that, so the machine was busier during that run: compare builds
side by side, never against an old table.

The lattice's gravitational-wave mode
([`env_lattice_wave.wgsl`](../crates/render/shaders/env_lattice_wave.wgsl)) is
such a branch: every lattice scene compiles it, and only the wave demo runs it.
It did not slow the Flowing space scene (`lattice.json`) measurably. At
1280×720 the median was 55.6 ms with the wave code and 54.7 ms without, the
lower quartile 52.2 against 53.4 ms, and the previews took 7.7 ms against
7.8 ms (16 samples of each build, alternating; every pixel equal). The machine
was busy and single samples varied by up to 30%, so a slowdown of a few per
cent could hide in this. If a quieter measurement finds one, the wave can move
to an environment of its own, as the voyage sky did.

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
| the procedural Arizona terrain (first switch of Demo 6's Desert menu: 1.8 M heights evaluated in f64 and stored as f32, pyramids and steepness) | built synchronously inside `LiveView.update` on the main thread: 183–200 ms longest frame in Chrome on an idle Apple M5 Pro | built on demand in a one-shot Web Worker (`site/src/live/terrain.ts`, `site/src/workers/oracle.worker.ts`) using the cached WASM binary, transferred zero-copy (`16.7 MB` packed `Float32Array` + `Float64Array`, copied into main-thread `Vec`s in `install_arizona_terrain`), installed into `Grounds`, and the worker terminated immediately (~25–35 MB transient worker heap during the build, 0 MB persistent worker heap; ~4.5 kB gzipped main-bundle delta + ~14 kB gzipped worker JS only on first switch; preferred over a GPU shader because `arizona::height` uses `f64`/`u64` splitmix64 and the CPU needs `Terrain` for `terrainHeight`, and over hash-named PNGs because 16-bit PNGs quantize and lossless `f32` assets add 4–7 MB download per seed): longest frame drops to **16.8 ms** (0 dropped frames across 3 runs) with bit-identical heights, pyramids and revision id |
| the desert's integrator, the sky's tables, the terrain's textures | about 1.2 s on a cold shader cache, 29 ms warm | new devices still build them, while cold compute pipelines now precompile asynchronously via `createComputePipelineAsync` once per environment family per page (`render::shader::prewarm_modules`, `crates/web/src/live.rs`) behind a phase-aware loading overlay (`site/src/components/Renderer.tsx`) so the page stays responsive |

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

### The third round (2026-12-12)

Five groups of changes stacked together to cut the S4 renderer's time by more than half
while keeping oracle geodesic accuracy (`<= 0.05 px` in `gpu_flat_slice`),
null-bubble consistency (`0.066%` > 1/255, max `20/255` in `bubble_scenes`),
and visually indistinguishable frames (PSNR 27.4–39.1 dB, MAE 0.26–1.37 / 255
against the second round):

1. **Exact flat-space stepping and adaptive bubble wall chords**
   ([`metric.wgsl`](../crates/metric/shaders/metric.wgsl),
   [`integrator.wgsl`](../crates/render/shaders/integrator.wgsl)):
   `metric_flat_step` jumps straight across Minkowski space and up to half a
   wall chord outside each bubble's support sphere, skipping DOPRI5, null
   re-projection, and FSAL re-evaluation completely (no-bubble mean RHS falls
   from 101 to 2). Inside the wall shell, `metric_integrator_step_cap` relaxes
   the hard `0.25/σ` cap to `2.5/σ` (`0.5/σ` tail floor) so DOPRI5's 5th-order
   error controller sets the step size while never jumping over a wall. A
   rank-1 single-bubble path in `bubble_accel`, a lightweight
   `bubble_alpha_beta` path for `accept_state`/`accept_secondary`, spherical
   step-cap fast paths, and single-`exp()` `bubble_profile` cut per-RHS cost.
   Distance-adaptive Hermite sag (`env_sag_at`, 5 mm near the camera, 0.35 px
   at distance) and Hermite surface endpoints avoid redundant sub-chords and
   6-RHS `dp_step` cuts on surface hits.
2. **GPU-baked plant grid with 4×4 coarse block accelerator and hoisted SDFs**
   ([`plant_bake.wgsl`](../crates/render/shaders/plant_bake.wgsl),
   [`env_desert.wgsl`](../crates/render/shaders/env_desert.wgsl),
   [`environment/gpu.rs`](../crates/render/src/environment/gpu.rs)):
   A `320×320×2` `Rgba32Float` cell grid and `80×80×2` `4×4` coarse block
   texture (`max_top_z, min_base_z, mask16`) are baked once per camera window
   and cached on `Renderer`, with a procedural fallback outside the window so
   results are bit-identical regardless of cache history. Shrub and Joshua tree
   geometry is hoisted out of the 48-step sphere trace loop, normals use 4-tap
   tetrahedral differences (skipped on shadow rays), `hit_eps` is hoisted to
   camera distance (fixing the chord-length sensitivity noted below), the hull
   uses a tight bounding cylinder, and `env_step_can_hit_mask` returns a
   `CAN_HULL | CAN_GROUND | CAN_PLANTS` bitmask so each step tests only the
   surfaces it can reach.
3. **Bogacki-Shampine RK3(2) secondary rays and fast shadow occlusion**
   ([`env_desert.wgsl`](../crates/render/shaders/env_desert.wgsl)):
   Lensed shadow and hull reflection rays integrate with 3-RHS `bs32_step`
   (cached FSAL across `shade_run` iterations, flat-space jumps outside bubbles,
   guarded horizon checks, Broyden divergence bailout, and normal-free
   `env_hit_core` (`need_normal = false`) for shadows). Rough metallic hull reflections skip
   small desert plants, and aerial perspective (`atmo_scatter`) adapts its
   quadrature steps to span length (1 step under 500 m, up to 8 beyond 20 km).
4. **Wavefront active-ray compaction, separate `advance`/`advance_shade`/`resolve_waits`
   passes, dynamic dispatch budgets, and adaptive 2×2 lensed shading**
   ([`integrator.wgsl`](../crates/render/shaders/integrator.wgsl),
   [`dispatch.rs`](../crates/render/src/dispatch.rs),
   [`live.rs`](../crates/render/src/live.rs)):
   Three ping-pong queues (`prim`, `shade`, `wait`) in one storage buffer keep
   every compute pass at 100% active warp utilization (total 8 storage buffers,
   within WebGPU 1.0 core limits) and allow `prepare_queues` right after
   `advance` so primary rays and anchors execute in the same round. As active
   queues shrink, `dynamic_budget` scales per-ray RHS up to `max_rhs_budget`
   within the dispatch's total work budget (`PREVIEW_BUDGET_BATCH` raised to
   `1 << 19`). Smooth ground and hull pixels reuse agreeing 2×2 anchor shadows
   and smooth bilinear reflections in `resolve_waits` (rotating the 2×2 anchor
   phase across anti-aliasing samples); shadow-edge pixels warm-start Broyden
   from a neighbouring lit anchor's converged aim and Jacobian, and shrubs
   trace directly with anchors.

5. **Call-site deduplication for Metal/Dawn cold shader compilation**
   ([`env_desert.wgsl`](../crates/render/shaders/env_desert.wgsl),
   [`integrator.wgsl`](../crates/render/shaders/integrator.wgsl)):
   Metal's LLVM backend aggressively inlines helper functions into each compute
   entry point, causing superlinear compile times when multiple entry points
   (`advance`, `advance_shade`, `resolve_waits`) each call `env_hit`,
   `plant_walk`, and `straight_visible` from several sites (initially 17.5 s
   cold in Chrome/Electron WebGPU vs 8.8 s on the second round). Unifying
   `env_hit_masked`, `env_occluded_masked`, and `straight_visible` into one
   `env_hit_core`, collapsing the three `plant_walk_opt` DDA loops and
   trees/shrubs passes, splitting `shade_surface_resolved` so `resolve_waits`
   never references ray marching, and funneling `shade_run` and `env_shade`
   straight-ray tails through a single call site cut cold WebGPU pipeline
   compilation to **4.1 s** (`advance` 2.2 s, `advance_shade` 1.8 s,
   `resolve_waits` 16 ms — over 2× faster than the second round's 8.8 s) and
   lowered register pressure enough to speed up warm 1920×1080 16-AA renders
   in Chrome from 2.14 s to **1.92 s** (and native previews to **63.9 ms**).

Interleaved A/B (`s4_profile --full`, full-LTO `--release`, two alternating
runs each, Apple M5 Pro):

| View | Preview 421×237 before | after | Speedup | Full 1280×720 before | after | Speedup | Full PSNR / MAE |
|---|---:|---:|---:|---:|---:|---:|---|
| opening view, "Time distortion" bubble | 39.0 ms | 18.5 ms | 2.11× | 174.3 ms | 68.5 ms | 2.54× | 32.0 dB / 0.69 |
| opening view, no bubble | 5.8 ms | 3.1 ms | 1.87× | 36.8 ms | 14.3 ms | 2.57× | 33.6 dB / 0.46 |
| opening view, "Hover" bubble | 41.4 ms | 18.4 ms | 2.25× | 186.7 ms | 74.3 ms | 2.51× | 27.4 dB / 1.37 |
| outside the hangar | 41.6 ms | 17.6 ms | 2.36× | 178.3 ms | 68.6 ms | 2.60× | 31.9 dB / 0.52 |
| outside the hangar, no bubble | 5.4 ms | 2.7 ms | 2.00× | 35.8 ms | 12.7 ms | 2.83× | 35.5 dB / 0.26 |
| under the craft | 10.9 ms | 6.6 ms | 1.66× | 73.9 ms | 36.2 ms | 2.04× | 39.1 dB / 0.31 |
| **all six** | **144.0 ms** | **66.8 ms** | **2.15×** | **685.8 ms** | **274.5 ms** | **2.50×** | |

In Google Chrome (`WARP_GPU_TESTS=1 npx playwright test` on the 748×421 canvas),
looking around from the hangar yard at Min FPS 30 now holds **736×414** previews
(near full canvas resolution, up from 368×207–447×251) at **44.1 fps** (up to
**52 pictures/s**) with every frame at **16.8 ms** (180/180 frames at 60 Hz);
the 2c Hover-bubble flow finishes all 16 AA samples in **842 ms** (down from
1.35 s) with longest frame **16.8 ms**, and Demo 1's black-hole canvas remains
`0.000 %` different from the oracle poster.

Two third-round prototypes were measured and discarded:

- **3D pure-metric sun-aim LUT (`32×32×24`)**: saved only 4–5 ms on S4 while
  adding ~450 lines of shader/cache code and dropping Hover-bubble PSNR to
  21.7 dB where pure-metric warm starts steered around the hull differently
  from Broyden starting from `(0, 0)`. Screen-space 2×2 anchor aim seeding
  captured the warm-start benefit with zero extra textures.
- **Mixing waiting 2×2 fill pixels in the same `advance_shade` queue as anchors**:
  reduced mean RHS by ~25% but *increased* wall-clock time (92 → 111 ms preview)
  because 3/4 of every 8×4 tile warp sat idle waiting for its 8 anchor threads
  and serialized anchor and edge rounds. Splitting waiting pixels into a
  separate compacted `wait` queue resolved immediately after `advance_shade`
  by `resolve_waits` restored 100% warp utilization and turned the regression
  into a ~25 ms preview / ~75 ms full win.

**On an average laptop.** The [validation page](validation.md#speed)
scales the M5 Pro's times to typical laptop GPUs by a cross-vendor compute
benchmark: they are 2.7 to 5.1 times slower. By those ratios the opening
view's 421×237 preview now takes roughly 50 to 95 ms there instead of 18.5 ms
(down from 100 to 195 ms after the second round). In Chrome at Min FPS 30 the
M5 Pro holds 44 previews a second of the bubble at 736×414; a GPU 2.7 to 5.1
times slower would hold 30 a second at roughly 380×215 to 520×295. This is an
estimate from the benchmark ratios, not a measurement: the benchmark is not
this shader.

### Warp-bubble voyage (2026-12-14)

At superluminal cruise (`20 c` in `site/voyage.html`), decomposing GPU frame
time via `s4_profile --full --scene` showed ~72% of GPU time went into
coordinate-time geodesic integration (`341–400` RHS evaluations and `42–52`
steps per ray, with ~15 rejected trials per ray as `1/kᵗ` grew 21× across the
bubble wall) and ~28% into `voyage_sky` shading (which was also inlined into
`advance`, increasing register pressure on every integration step). Four
targeted changes cut voyage GPU work by ~2.5×–4× while keeping all non-voyage
scenes (black hole and S4 desert) bit-for-bit identical:

1. **Hamiltonian regularised arc-length DOPRI5 for voyage warp bubbles**
   ([`metric.wgsl`](../crates/metric/shaders/metric.wgsl),
   [`integrator.wgsl`](../crates/render/shaders/integrator.wgsl)):
   In a static flat slice, the covariant unit wave-normal `n = p⃗/|p⃗|` obeys
   `dx⃗/d(−t) = u = α n − β` and `dn/d(−t) = (I − n nᵀ)(−∇α + Jᵀ n)`, with
   Killing energy `E₀ = |p⃗|(α − β·n)` and null constraint `g(k, k) = 0` exact
   by construction. Parameterising by regularised spatial arc length
   `ds = √(|u|² + 0.04) d(−t)` removes the `1/kᵗ` stiffness across high-speed
   walls while staying smooth at rear-horizon stagnation points (`u → 0`),
   cutting `20 c` integration from `341–400` RHS (and `15` rejections) down to
   `122–146` RHS (with `g = 21.0000` exact on the forward axis, zero null
   re-projection, and `STATUS_HAMILTONIAN` carrying `n` bit-exact across
   dispatch pauses). Null bubbles (`v = 0, α₀ = 1`) are skipped in
   `metric_flat_step`, dropping `0 c` rest frames from `76.7` RHS to `0`.
2. **Deferred voyage sky pass in `advance_shade`**
   ([`integrator.wgsl`](../crates/render/shaders/integrator.wgsl),
   [`env_voyage.wgsl`](../crates/render/shaders/env_voyage.wgsl)):
   `advance` hands finished `CLASS_SKY` rays to the already-dispatched
   `advance_shade` pass (`env_sky_deferred = true`), which reads only the
   exit momentum and metadata and writes back only the 4-byte `status` word.
   `advance` compiles without `voyage_sky` or its 1 KiB `BB_LUT` table, and
   sky shading runs at 100% active warp occupancy.
3. **Pre-baked Milky Way glow in `density_map`**
   ([`density_map.wgsl`](../crates/render/shaders/density_map.wgsl),
   [`sky_stars.wgsl`](../crates/render/shaders/sky_stars.wgsl),
   [`device.rs`](../crates/render/src/device.rs)):
   `fill_density_map` already called `galaxy(d)` on every texel of the
   `512×512×6` cube map; upgrading the map from `r32float` to `rgba32float`
   keeps bit-exact `f32` faint-star density in `.r` (0 pixels changed on Demo 1
   and Demo 6) and stores linear RGB glow in `.gba`, replacing five 4-octave 3D
   `fbm` evaluations (160 hashes) per pixel in `voyage_background_sky` with
   four texel loads.
4. **Exact early-rejects in `env_voyage.wgsl`**:
   Equi-angular face-UV bounds reject ~85% of neighbour cells before
   `cube_direction` (`tan` + `normalize`) in `voyage_star_light` and
   `voyage_ir_deep_field`, `voyage_ir_deep_field` uses adaptive `span` (`0` vs
   `1`) and deferred secondary hashes, `foreground_stars` rejects ~99.5% of 3D
   DDA slots on squared angular distance before `exp`, `sqrt`, and `h4`/`h5`,
   `voyage_background_sky` replaces 22 per-pixel `pow(10, ...)` calls with a
   geometric multiply, and `spiral_galaxy` guards `hii_nebula_shifted` with
   `hii > 1e-4`.

`s4_profile --full --runs 7 --scene` on Apple M5 Pro (times include native
session setup and `rgba16float` readback, ~6.9 ms at 1280×720; PSNR/MAE
against the pre-optimization build):

| Voyage view | Preview 421×237 before | after | Speedup | Full 1280×720 before | after | Speedup | Mean RHS before → after | Full PSNR / MAE |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `2 c` forward (`voyage.json`) | 3.99 ms | 2.32 ms | 1.72× | 29.75 ms | 16.55 ms | 1.80× | 175.1 → 85.9 | 62.6 dB / 0.04 |
| `20 c` forward cruise | 5.64 ms | 2.53 ms | 2.23× | 45.93 ms | 18.49 ms | 2.48× | 341.4 → 122.3 | 53.4 dB / 0.20 |
| `20 c` side window (90°) | 5.89 ms | 2.24 ms | 2.63× | 50.58 ms | 17.28 ms | 2.93× | 400.0 → 139.3 | 55.1 dB / 0.12 |
| `20 c` horizon rim (135°) | 5.20 ms | 2.14 ms | 2.43× | 42.45 ms | 15.26 ms | 2.78× | 385.5 → 146.2 | 59.2 dB / 0.04 |
| `0.96 c` SR rocket (no bubble) | 2.00 ms | 1.70 ms | 1.18× | 12.77 ms | 12.35 ms | 1.03× | 0.0 → 0.0 | 69.7 dB / 0.01 |
| `0 c` rest (null bubble) | 2.39 ms | 1.52 ms | 1.57× | 18.67 ms | 12.39 ms | 1.51× | 76.7 → 0.0 | 67.4 dB / 0.01 |

Excluding the ~6.9 ms native allocation/readback floor, pure GPU frame time at
1280×720 dropped ~3.4×–4.3× across the `20 c` warp views, and every `20 c`
forward/side ray now finishes below the 224-RHS single-dispatch budget. In
Google Chrome on `voyage.html` at `20 c` cruise:

- **Retina (`deviceScaleFactor = 2`, `1920×1080` canvas, Min FPS 30):**
  settled preview resolution rose from `1025×576`–`1172×659` at 29–33 fps
  (25–38 ms frame spikes) to **full native `1920×1080`** (2.7×–3.5× the
  pixels) at **38–40 fps** with **16.9–18.0 ms** longest frames.
- **Retina (`deviceScaleFactor = 2`, Min FPS 60):** holds **`1274×716`** at
  **53–57 fps** (sharper than the baseline could hold at 30 fps).
- **Standard (`deviceScaleFactor = 1`, `1088×612` canvas, Min FPS 30):**
  holds **60.0 fps** at full native resolution (up from 38–39 fps).

All six S4 desert views and both Demo 1 / Demo 6 posters stayed at **0 px
differ (0/255)**.

### Voyage linear-HDR post-processing & visual upgrades (2026-12-14)

Moving `voyage_tonemap` out of `env_voyage.wgsl` into a separate compute
post-processing stage ([`post_voyage.wgsl`](../crates/render/shaders/post_voyage.wgsl),
[`post.rs`](../crates/render/src/post.rs)) keeps linear HDR radiance in
`rgba16float` (`hdr_sample` / `hdr_accum`) without adding any register pressure
to the geodesic integrator or compiling any post-process code for non-voyage
scenes:

- **Hierarchical Karis/Jimenez bloom + 6-point diffraction spikes:** 13-tap
  Karis firefly-safe soft-knee prefilter into a 5-level pyramid (`W/2 .. W/32`),
  9-tap tent upsample with conservative `0.72` octave decay, and 3-axis
  hexagonal aperture spikes on intense blueshifted stars and the spiral galaxy
  core. Captured and trapped horizons are tagged via `env_pixel_alpha` (`0.5`)
  and forced to exact `(0, 0, 0)` in `post_composite`.
- **Auto-exposure (eye adaptation) & optional `cos⁴` vignette:** 1-workgroup
  (`16×16`) stratified log-average luminance reduction (`64×48` taps, skipping
  untraced/horizon/flag pixels) with shared 16-byte `ExposureState` in
  `LiveRender` (asymmetric temporal eye adaptation in live canvas, instant
  deterministic settle in CLI stills).
- **CMB blueshift & star temporal stability:** 2.7255 K blackbody CMB evaluated
  at `T_obs = 2.7255 g` in `env_voyage.wgsl` (`g` clamp raised from `120` to
  `10000`), exact `1 / σ²` energy conservation across preview-vs-full pixel
  footprints in all three star layers, and 4-sample R2 sub-pixel jitter
  accumulation at rest (`VOYAGE_SAMPLES = 4`; live previews stay at 1 sample).

Measured on Apple M5 Pro (`s4_profile --full --scene`, single sample, 20 c
cruise at `1920×1080` and `421×237` preview):

| Voyage `20 c` configuration | Preview 421×237 | Full 1920×1080 | Post-process delta (1080p) |
|---|---:|---:|---:|
| Raw linear-HDR tone map (`bloom: false, auto_exposure: false`) | 2.63 ms | 32.61 ms | baseline |
| Bloom + diffraction spikes + auto-exposure (`voyage.json` defaults) | 2.95 ms | 32.78 ms | +0.17 ms (+0.5%) |
| Bloom + diffraction spikes + auto-exposure + `cos⁴` vignette | 3.02 ms | 32.72 ms | +0.11 ms (+0.3%) |

In Google Chrome on `voyage.html` at `20 c` cruise with bloom + diffraction
spikes + auto-exposure active:

- **Retina (`deviceScaleFactor = 2`, `1920×1080` canvas, Min FPS 30):**
  settles at **full native `1920×1080`** at **40.3 fps** with **10.2 ms**
  longest frame.
- **Standard (`deviceScaleFactor = 1`, `1042×586` canvas, Min FPS 30):**
  holds **full native `1042×586`** at **94.7–99.6 fps** with **10.2–10.4 ms**
  longest frame.

All six S4 desert views (`64.6 ms` previews, `287 ms` full) and non-voyage
black-hole scenes remain unaffected.

### Present bind groups kept (2026-12-18)

The live canvas's present pass (`crates/render/src/present.rs`) built a
bind group for each layer it draws, every frame, although a canvas shows
the same textures frame after frame until a session or a preview replaces
one. `Presenter` now keeps the last frame's bind groups, keyed by texture
and filter, and builds one only for a layer that changed. This removes a
texture view and a bind group a layer from each frame's CPU work; the GPU
does the same draw. It was not timed on its own. It keeps every pixel:
the GPU tests and the live WebGPU browser tests pass unchanged.

### The debug view costs nothing while it is off (2026-12-28)

The [debug view](designs/debug-view.md) colours the live picture by how each
pixel's ray was traced, and records the rays of clicked pixels. Neither adds
work to an ordinary picture: the integrator and metric shaders are unchanged,
the tracer's numbers for each pixel are kept only while a debug layer is
shown, a pipeline of its own (`crates/render/shaders/debug_layer.wgsl`)
draws them, and a clicked ray is traced again in a session of one pixel.

Measured against the commit before it, five runs each, A B A B, taking each
view's fastest render: the six S4 previews took 69.0 ms together with the
debug view in the build and 69.7 ms without, a difference smaller than that
between two runs of one build (71.1–73.8 ms without it). All six previews are
bit-identical. Full images were not timed. What a shown layer or a recorded
ray costs was not measured either.

### Per-pixel star discs (2026-12-31)

Sizing each star's disc from its own pixel's solid-angle width
(`pixel_angle(p) = √(dx·dy) cos^(3/2)θ` in
[`integrator.wgsl`](../crates/render/shaders/integrator.wgsl), passed into
`stars_over` in [`sky_stars.wgsl`](../crates/render/shaders/sky_stars.wgsl) and
`voyage_sky` in [`env_voyage.wgsl`](../crates/render/shaders/env_voyage.wgsl))
while keeping both the faint-class cutoff and `star_cells`' search span on the
centre pixel's reach adds no measurable GPU cost: off-axis rays run the same
number of star classes with no warp divergence and reject slightly more
neighbouring cells early on the smaller `reach`.

Measured with `s4_profile --full --runs 5 --scene` on Apple M5 Pro, three
interleaved A/B rounds (taking each view's fastest render; the machine was
shared with other builds and GPU tests during this run, so absolute times are
higher than an idle Mac's and only the before/after comparison holds):

| Scene | Preview 421×237 before | after | Full 1280×720 before | after |
|---|---:|---:|---:|---:|
| Demo 1 (`black-hole.json`, 75° stars) | 4.67 ms | 4.15 ms | 34.63 ms | 34.07 ms |
| Photon sphere (100° stars) | 3.51 ms | 4.07 ms | 27.05 ms | 26.84 ms |
| Voyage (`voyage.json`, 75° stars) | 4.75 ms | 4.59 ms | 23.36 ms | 23.53 ms |
| S4 desert (all six daytime views) | 82.68 ms | 80.50 ms | 358.88 ms | 355.44 ms |

At 1280×720 every star-sky view is within 1.6% of before (at most 0.7% slower,
and slightly faster on `black-hole` and the 100° view). On the 421×237
previews, three scenes were 3–11% faster while the 100° preview rose from
3.51 to 4.07 ms (+16%, within single-run noise on the shared machine). Pictures
without stars (numbered-grid black hole and daytime S4 desert) are bit-for-bit
identical.

## What would help next

(Two items from the second round's list — a GPU-baked plant grid with a coarse
empty-block accelerator, and straight-ray flat-space jumps with camera-distance
plant `hit_eps` — landed in the third round above.)
- **The full image on a canvas of a million rays.** Since T22 a full image
  whose batches hold a million rays (a figure 1496×842 on a screen of two
  device pixels a CSS pixel) holds frames of 50 to 67 ms while a bubble's
  view traces: its dispatches spend 224 a ray on a million rays, and a
  lensed shading makes each of those evaluations dearer than the black
  hole's the pair was qualified on. A smaller batch for a desert with a
  bubble, or the budget scaled down for a large one as it is scaled up for
  a small one, would bound it; the picture's rate while steering does not
  depend on it. The site's slow-GPU warning times such frames
  ([`site/src/live/slow.ts`](../site/src/live/slow.ts)): it skips a full
  image's first two frames, takes the median of the next three frame
  intervals and warns over 250 ms (under 4 frames a second), about four
  times these 50 to 67 ms. A change that lengthens these frames brings
  every GPU closer to that warning.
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
  compaction between dispatches" — later revisited and landed in the third round above using separate `prim`/`shade`/`wait` queues with dynamic budgets). From the right-hand-side evaluations of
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

## A step limit must end where its region does (wormhole, 2026-12-27)

A scene with a black hole beyond a wormhole limits each step so that a ray lands
on the edge of the ball around the mouth, where it changes metrics
(`region_step_cap` in [`metric.wgsl`](../crates/metric/shaders/metric.wgsl)). On
the near side, which has no such edge, rays farther out than the ball's radius
kept a limit of a hundredth of the throat's radius all the way to the sky: up to
99,303 steps for a ray that now takes at most 81. The picture was the same, only
slow, so no image test could see it. `rays_go_on_from_the_wormhole_to_the_black_hole`
([`gpu_wormhole.rs`](../crates/render/tests/gpu_wormhole.rs)) now fails when a
ray takes 1000 steps. Look at the largest step count, not the mean, after adding
a step limit.

The live view compiles the integrator with the black hole in the background after
it has opened (`shader::companion_job`), so choosing that destination costs no
visible pause: the longest gap between frames was 17 ms in Chrome on an Apple
M-series GPU.

## A new metric gets a shader variant, not a branch (black bounce, 2026-12-28)

The black hole that becomes a wormhole was first a branch on the scene's
parameters in the shader the other wormholes use. That kept their physics and
still changed their pictures: the compiler arranged the shared code differently,
and next to the mouth's edge, where neighbouring rays part, the last bit of a
float decides a pixel. In the still from inside the throat 5 % of the pixels
changed. `every_demo_poster_is_todays_gpu_still`
([`demo_posters.rs`](../crates/cli/tests/demo_posters.rs)) caught it. With a
constant of its own (`BOUNCE` in
[`metric.wgsl`](../crates/metric/shaders/metric.wgsl), set by
`metric::wgsl::black_bounce_metric_wgsl`) the compiler drops the new code from
the other scenes, and all nine stills of the wormhole demo are the same to the
last bit.

## A distance field is called from one place (passing bubble, 2026-12-31)

The warp bubble seen from outside shades the end of every ray in the pass that
shades the sky (`env_end_shade` in
[`env_voyage_outside.wgsl`](../crates/render/shaders/env_voyage_outside.wgsl)),
the ship's hull too. At first Chrome did not draw the same picture twice: at the
same scene time a few sky pixels differed from one run to the next, even with
the ship switched off, so the code that caused it never ran. Native renders of
the same scenes were identical however the work was split. Leaving parts out of
the shader, one at a time, and drawing the same scene time 30 times at each of
two camera distances (Chrome, Apple M-series GPU) gave:

| Shading pass | Identical pictures of 30 (distance 40, distance 60) |
|---|---:|
| hull normal from four written-out calls of the ship's distance function, and a fifth for the part | 16, 8 |
| the same without the ship's blackbody colours | 4, 15 |
| the normal left out, the call for the part kept | 30, 30 |
| the normal and the part from one call in a loop (`ship_surface`) | 30, 30 and again 30, 30 |

A function called in five places is probably pasted in five times, and the sky's
code next to it then compiles differently; which step of the compiler goes wrong
was not found. So call a large function from one place, in a loop, and test a new
end of a ray by drawing the same scene time twice in Chrome, as the outside
view's test in [`webgpu.spec.ts`](../site/tests/e2e/webgpu.spec.ts) does: the
native tests cannot see this. The six stills of the outside view are the same to
the last bit with either version.

## Persistent warm engine (`warp-sim batch` and `warp-sim mcp`)

Measured locally on Apple Silicon (Metal) via `WARP_GPU_TESTS=1 cargo test -p server --test warm_gpu -- --nocapture`
([`crates/server/tests/warm_gpu.rs`](../crates/server/tests/warm_gpu.rs)) on `preset:papoose` at `160×90`, `samples=1`:

| Phase | Measured time | What runs |
|---|---:|---|
| Cold desert warmup (`8×8`) | ~321 ms | wgpu device open + `env_desert` WGSL shader compilation + Hillaire atmosphere LUTs |
| First `papoose` render (warm pipeline, cold terrain) | ~116 ms | Decode/hash 3 nested USGS 3DEP PNGs + GPU elevation upload + plant bake + trace |
| Subsequent warm `papoose` render (warped + flat comparison pair) | ~28 ms (~14 ms/frame) | Warm `OnceLock` pipelines + cached `Arc<Terrain>` GPU textures + trace |

Keeping one `render::Renderer` and bounded LRU `TerrainCache` (max 8 entries)
alive in `crates/server` removes both the ~320 ms per-process shader compile
and the ~90 ms Papoose terrain reload from iterative CLI batches and MCP tool
calls.

## Sources

- Aila, T., & Laine, S. (2009). Understanding the efficiency of ray
  traversal on GPUs. *Proceedings of High Performance Graphics 2009*,
  145–149. [doi:10.1145/1572769.1572792](https://doi.org/10.1145/1572769.1572792)
- Laine, S., Karras, T., & Aila, T. (2013). Megakernels considered harmful:
  wavefront path tracing on GPUs. *Proceedings of High-Performance Graphics
  2013*, 137–143. [doi:10.1145/2492045.2492060](https://doi.org/10.1145/2492045.2492060)
- Fixsen, D. J. (2009). The temperature of the cosmic microwave background.
  *The Astrophysical Journal*, 707(2), 916–920.
  [doi:10.1088/0004-637X/707/2/916](https://doi.org/10.1088/0004-637X/707/2/916)
- Jimenez, J. (2014). Next generation post processing in Call of Duty: Advanced
  Warfare. *ACM SIGGRAPH 2014 Courses: Advances in Real-Time Rendering in Games*.
- Tevs, A., Ihrke, I., & Seidel, H.-P. (2008). Maximum mipmaps for fast,
  accurate, and scalable dynamic height field rendering. *Proceedings of the
  2008 Symposium on Interactive 3D Graphics and Games*, 183–190.
  [doi:10.1145/1342250.1342279](https://doi.org/10.1145/1342250.1342279)
