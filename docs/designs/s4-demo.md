# Design: Showcase Demo 6, the S4 hover test

Demo 6 is a visual demo of a warp bubble with a wow effect. The metric is real and every pixel is traced through it, but where physics and pictures compete, pictures win and the physics is labelled as a preview. It is live at [`s4.html`](https://warp-sim.unger.software/s4.html).

This document holds what the code builds on: the scene, the engineering, what the build settled, and the numbered decisions. It was built in three parts, tasks T20 (the site in flat space), T21 (the bubble) and T22 (Lazar's configurations and lensed light). The parent design is [`warp-sim.md`](warp-sim.md); what is still open is in [`TODOS.md`](../../TODOS.md); the facts about the site and the craft are in [`s4-site-and-scene.md`](../research/s4-site-and-scene.md) and [`lazar-s4-optical-claims.md`](../research/lazar-s4-optical-claims.md). Labels such as A1, B7, C5 or D3b beside one of Lazar's statements are rows of that claims catalog, not decisions of this document.

## What the reader gets

A desert floor in front of the S4 hangar doors, cut into the side of a ridge near Papoose Lake, Nevada, as Bob Lazar describes the site, and a generic Arizona desert as a second environment. A "Sport Model" disc, 16 m across and 5 m tall, hovers a few metres above the ground. Around it sits a warp bubble the reader tunes with sliders: its radius and wall, how fast space streams through it and in which direction, and how slowly clocks run inside. Every pixel is a light ray traced backwards from the camera through that spacetime until it reaches the sky, the ground, the hangar, a plant or the hull. The reader walks across the apron, stands under the craft and looks up, or orbits it; drags the sun through the day and night; and switches between presets.

The scene is a labelled preview (premise 11 of the parent design: pictures may come first if they are labelled). The bubble's metric passes its SymPy check, and the label stays until the scene passes the validation ladder.

## The scene

Every element shown follows a named account. Where Lazar's tellings disagree, the preset says which telling it shows.

### The site

- **Where.** The foot of a dark volcanic hill on the east shore of Papoose Lake, about 37.116 N, 115.839 W. The documentary "S4: The Bob Lazar Story" (2026) places the doors there, and so does a place label in Google Earth. No public source confirms any site; the scene says "as Lazar describes it".
- **The ground.** A flat, light buff playa at 1,381 m; east of it an apron of blackbrush scrub with occasional Joshua trees, rising to dark greyish-brown hills 100–140 m above the playa; the Papoose and Pintwater ranges on the horizon. The hill's face above the shore looks west (276°) across the lake.
- **The test flight.** The craft stands on the lakebed in front of the open hangar, lifts off silently with a small hiss and a bluish-purple glow at the bottom that fades as it rises. Lazar walks out under it, sees only sky, steps on and sees it again (B7). He does not say what time of day it was, so the page offers the whole day.

### The doors

Nine hangar bays in a row at the hill's foot, the first one wider (the "big hangar"). The doors are ribbed roll-up panels covered in a sand-textured coating, in the hill's own colour, divided by faint seams. Their size and slope come from Lazar and, secondhand, from Huff. One door state opens the big bay: a lit, box-shaped hangar behind the door plane. The ribs and seams are shading; the cut into the hill is geometry (decision R2). How the face is cut is in "Implementation notes (T20)" below.

A small personnel door round the corner of the ridge belongs to the account and is not built (`TODOS.md`, "The personnel door at the S4 site").

### The second environment: a generic Arizona desert (D5 C)

A procedural Sonoran-style desert with no geographic claim: red-brown rocky ranges and a terraced mesa from noise, a gravel flat, saguaros, creosote and bursage, with the same sky, sun and craft. It shows that an environment is a swappable preset, and it has no S4 doors.

### The craft

- The Sport Model as Lazar gives it in 2019 and in the documentary: 16.08 m across, 4.88 m tall (D1 of the claims catalog), in unpolished, pewter-grey steel.
- The hull is a solid of revolution built from a 2D profile: a flat belly, a black insulation ring on the lowest ripple, a band of very dark panels above it, a cone out to a thin rim, two ripples, a dome and a small waveguide on top. It is an original model from published dimensions, so it is free of third-party rights. It has no legs: in the documentary it sits on its belly.
- It hovers 3 m above the ground by default. Sliders set the hover height and a static tilt, which stands for the wobble Lazar describes (A4).
- The blue corona on the underside (A1, A2, A5, A7) is a labelled layer outside general relativity, off by default (premises 5 and 6 of the parent design).

### The bubble

On flat space, one bubble is the metric

ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)²,  α = 1 − (1 − α₀) f(r),  β = v f(r) ê,

with r the distance from the bubble's centre and f Alcubierre's top hat, f = [tanh(σ(r + R)) − tanh(σ(r − R))] / [2 tanh(σR)] ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)). It is lowered so that it reaches exactly zero where it falls below what the GPU's 32-bit numbers (f32) can resolve (D4 A; the formula is in "Implementation notes (T21)"). The radius where that happens is the bubble's support sphere: outside it space is flat and light is straight. Several bubbles add: their shifts β add, and so do their lapse deficits 1 − α.

| Dial | Parameter | Range | What the reader sees |
|---|---|---|---|
| Radius | R | 5–40 m | which part of the hull, the ground and the hangar the bubble holds |
| Wall | 1/σ | 0.2–10 m | a thin wall bends light sharply at its edge, a thick one smears it |
| Flow speed | v | 0–2 c | space streams through the bubble and drags the scene behind it along the flow; where v f ≥ α a horizon pair forms in the wall, black on the upstream side |
| Flow direction | ê | down (hover) to sideways (travel) | Lazar's "belly towards the target" (C5, C6) |
| Clock rate inside | α₀ | 0.02–3 | below 1 the bubble is a converging lens of index n = 1/α (Fermat's principle in a static metric), which magnifies the hull; above 1 a diverging lens |

Lazar's lobes and heart have ranges of their own ("Implementation notes (T22)").

**Why it needs flow or slow clocks.** Alcubierre's bubble at rest (v = 0) is flat spacetime and bends no light; it only distorts the view while it carries the ship. So the hovering bubble keeps its centre fixed and lets space stream through it, or slows its clocks, or both. With α₀ = 1 and a centre moving at v it is exactly Alcubierre's bubble.

**Colours of sunlit surfaces do not shift.** The metric does not change in time, and the ground, the hangar and the hull are at rest. Sunlight that is blueshifted on its way into the bubble is redshifted by the same factor on its way out to a camera at rest outside. What changes is where things appear. Only light emitted inside, the corona's, arrives shifted.

**Where one cannot stand.** Where |β| ≥ α no observer can stay at rest, so the camera is kept out of that region and the page says why (R14).

**What it does not reproduce.** Lazar's "the craft just turned into sky" from directly below (B6, B7) needs a geometry that routes light around the hull. The page says so instead of faking it.

## Engineering

### Code layout (D11 B)

```text
 scene JSON ─► scene (entities: warp_bubble, hull, environment) ─► render::GpuJob
                                                                     │
 pipeline module = metric.wgsl ⊕ environment module ⊕ integrator.wgsl
                   (provider:      (env_hit, env_shade,   (Dormand-Prince on
                    metric_at,      env_sky, @group(2):    rays; calls env_hit
                    geodesic_accel) heights, sky tables)   on each step)
                                         ▲
   environments: stars (Demo 1, no textures) · desert (sites papoose, arizona)
                                         │
 render::environment (Rust): height textures and their maximum pyramids,
 the sky's tables when the sun moves, the environment's bind group
```

The environment module is a third shader piece between the metric module and the integrator. It owns every surface, the sky and the shading behind a fixed interface (`env_hit`, `env_shade`, `env_sky` and a few more, declared in `crates/render/shaders/env_stars.wgsl`). One pipeline is built per environment.

### Scene format

Three entity kinds in schema version 1:

- `warp_bubble`: centre, radius, wall, speed, direction, clock rate and shape; up to eight per scene. The summed lapse must stay positive.
- `hull`: shape, position of its lowest point, tilt, scale, corona.
- `environment`: the site (`papoose` or `arizona`), the elevation grids by asset hash, a seed, the sun's elevation and azimuth, and the door state; at most one per scene (R4).

Lengths are metres with c = 1, so time is in metres of light travel. The origin is on the ground under the disc, x east, y north, z up. The terrain reaches 40 km, where f32 coordinates are at most 4 mm apart. How asset files are named, fetched and checked is decision R3.

### Metric

`metric::flat_slice` evaluates α, β and their first derivatives per bubble, sums them, and forms the metric, its inverse and the geodesic acceleration in closed form, in f64 Rust and in WGSL. Both the Rust and WGSL kernels are generated at build time by `metric-compiler` (`crates/metric/build.rs`); a hand-written closed form in `crates/metric/src/flat_slice.rs` remains as a test reference. SymPy checks both the formula and its sums for overlapping bubbles to 1e-10. A bubble and a black hole in one scene are not supported.

### Integrator and surfaces

- **Step caps.** Outside every support sphere a step may go up to the nearest sphere, as flat space is exact for any step length. Small steps are needed only in the wall shell (R9). A ray that never meets a bubble reaches the sky in about a dozen steps.
- **Surfaces.** Each accepted step goes to `env_hit`, which tests the hull (sphere tracing its signed distance), the terrain (a march over a pyramid of maximum heights: Tevs, Ihrke, Seidel 2008, [doi:10.1145/1342250.1342279](https://doi.org/10.1145/1342250.1342279)) and the plants near the chord. A curved step is tested along its curve (R10).
- **How a ray ends.** Besides SKY, a ray can end as HULL (code 3), TRAPPED (code 10, R1) or GROUND (code 11). Codes are never renumbered.
- **Camera.** The camera is an observer at rest, also inside a bubble. The scene validator refuses a camera where |β| ≥ α, and the page moves it out first (R14).

### Shading

All shading is in the environment module, in WGSL.

- **Sky, sun and haze** follow Hillaire's 2020 model ([doi:10.1111/cgf.14050](https://doi.org/10.1111/cgf.14050)): lookup tables for transmittance, multiple scattering and the visible sky, recomputed when the sun moves, and haze between the camera and each surface.
- **Surfaces** take their colour from a material palette, sunlight with a shadow test, and light from the sky.
- **Shadows and the hull's reflection** are bent rays where a bubble bends them (R12) and straight ones elsewhere. Sky light is always straight.
- **Anti-aliasing** takes 16 samples per pixel and refines while the camera rests. The samples' positions are fixed, so the live canvas, the command line and the posters take the same ones.

No library draws this picture: terrain engines rasterise, which shows straight lines of sight, and the rays through the bubble are bent.

### Terrain data

- **Elevation, Papoose.** USGS 3DEP (public domain) as three nested grids: 10 m over 6 km, 30 m over 24 km, 90 m over 80 km (R8), blended at their edges (R15), 2.7 MB in all. The data goes back to a 1968 survey, so the surface is smooth. `scripts/fetch_papoose_terrain.py` fetches it and writes a provenance file. The 1989 USGS "Papoose Lake" map is meant to cross-check the shoreline and the hill; that is open (`TODOS.md`).
- **Elevation, Arizona.** Procedural, from a seed; no height data is downloaded (on the first switch to Arizona in the browser, the page lazily fetches the ~14 kB gzipped worker script to build the 1.8 M heights and pyramids off the main thread).
- **Colours.** Procedural from height, slope and distance to the playa, anchored to Sentinel-2 reflectance at two points of the Papoose site. No imagery is shipped: Google's is all rights reserved, and NAIP does not cover the range.
- **Plants (D6 A).** Blackbrush, creosote, bursage and Joshua trees at Papoose; saguaros and shrubs in Arizona. A hash per grid cell decides whether a plant stands there, its kind, size and rotation, so the same seed gives the same desert on every machine. Shrubs are geometry within 300 m of the camera and trees within 2 km; beyond that plants only darken the ground.

### Terrain on Hillaire's planet

The sky model takes the ground as a sphere of radius 6,360 km, so the terrain's heights sit on that sphere: a drop of d²/2R, 125 m at 40 km. A ray that leaves the elevation data below the horizon hits the sphere, so no such ray reaches the sky and the horizon matches the sky's tables. (Code comments call this a "Section 2 definition", after the review section it was written in.)

### Oracle and validation guards

- The CPU oracle knows the bubble's metric but no surfaces (D10 A). SymPy checks the metric, and local GPU tests compare rays through the bubble with the oracle.
- The null bubble, with v = 0 and α₀ = 1, is flat space, so the picture must come out as without a bubble. How close it comes is in "Implementation notes (T21)".
- Rays aimed through a wall must agree with the oracle, which shows that the step caps never skip a wall.
- `env_probe`, a set of test-only shader entry points, checks the surfaces (R7).

### Site

- `site/s4.html` is a page of its own (R5).
- The camera walks at eye height, 1.7 m above the rendered ground, or orbits the craft. View presets include "Outside the hangar", where Lazar says he stood (A10), "Under the craft", "Side view" and "From the ridge".
- Every slider or camera change is a new scene revision, shown as a smaller preview first and traced in full once the reader stops, as in Demo 1.

### Performance

The target is interactive rates on an M5 Pro in Chrome, and an estimate for an average laptop GPU. A dispatch, one batch of GPU work, has to stay short or the browser drops frames; the desert's marches therefore count against the same budget as the bending of light (R13). Where the time goes today and how to measure a change is in [`docs/performance.md`](../performance.md).

### Diagrams

A ray's life in the S4 scene:

```text
camera pixel ─► init_rays (frame of an observer at rest, from the CPU)
  │
  ▼
advance  (per dispatch; the budget counts the environment's work too, R13)
  ├─ step cap: outside every support sphere ─► up to the nearest sphere
  │            in a wall shell ─► chord ≤ 0.25/σ on f64; ≤ 2.5/σ (0.5/σ tail) on GPU, converted to Δt (R9)
  ├─ Dormand-Prince trial ─► rejected (smaller step) │ accepted
  ├─ env_hit (a curved step as sub-chords, R10) ─► HULL (3) │ GROUND (11)
  ├─ too long inside a support sphere, or settling
  │  onto a flow horizon ─► TRAPPED (10), black (R1)
  ├─ below the horizon past the grids ─► planet sphere; outward past the sky's radius ─► SKY (1)
  └─ budget spent ─► resume in the next dispatch from the last clear point
finish ─► env_shade: sun (shadow ray, R12), sky light, haze │ env_sky(direction)
       ─► mean of up to 16 samples ─► tone map ─► present
```

An edit and an asset, from the page to the GPU:

```text
reader's edit (camera, slider, preset)
  ─► can an observer rest at the camera? ── no ─► camera moves outwards, same edit (R14)
  ─► first switch to Arizona? ── yes ─► one-shot Web Worker (build_arizona_terrain) ─► install_arizona_terrain
  ─► scene JSON ─► LiveView.update ─► revision id
  ─► smaller preview ─► full image at rest ─► samples 2–16
page load: fetch assets/<hash>.png (HTTP status, content type) ─► bytes ─► Rust: decode, BLAKE3 check (R3)
  ─► three grids, blend bands, door patch ─► pyramids ─► environment bind group (R2, R8, R15)
```

### What happens when something fails

| What fails | Handling | What the reader sees |
|---|---|---|
| A terrain file is missing, or the server answers with an HTML page | status and content type are checked | the poster with "terrain missing" |
| A terrain file has the wrong content | its hash does not match: a scene error | the previous picture and an error |
| The Arizona terrain worker fails to fetch or build | the edit rolls back to the previous site and terminates the worker | the previous picture with a status notice; retrying works |
| A ray creeps along a horizon or in a slow core | TRAPPED (R1), step caps in the wall shell (R9) | black regions |
| A march runs long on a grazing view | it counts against the budget and resumes (R13) | nothing |
| A slider puts the camera where nobody can stand | the camera moves outwards in the same edit (R14) | the view moves, with a short note |
| A bent shadow ray does not find the sun | the point counts as shadowed (R12) | a darker spot |
| The GPU device is lost | the live view's own recovery | the poster and Retry |

The three implementation-notes sections below describe what each part settled when it was built; later performance work replaced several of those GPU details (see [`docs/performance.md`](../performance.md)).

## Implementation notes (T20)

What building the site in flat space settled (October 2026):

- **The doors' face.** In the 10 m elevation the hill's foot rises at about 13°, so a door at the slope's own angle would be a 40 m sloped panel, not the documentary's band of bays. The face is cut at 60° (Huff and Good's variant) where the hill stands about 10 m above the yard, about 40 m in from its foot, with a level yard dug in front of it out to where the ground falls below it (`render::environment::doors`). The cut lowers the ground only; the 0.5 m patch's samples lie on the near grid's sample lines, so away from the cut it is the near grid's own surface and its band has no seam.
- **The open hangar.** The opening mask is a rule, not a stored mask: with the doors open, the big bay's hangar (50 m deep, the door's height) reads as air in the ground's height test, so the march finds its floor, walls and roof where the air ends. Taking material away keeps every pyramid maximum a bound.
- **Hillaire's sky** is written from the paper ([doi:10.1111/cgf.14050](https://doi.org/10.1111/cgf.14050)) with Bruneton's table mappings, not ported from webgpu-sky-atmosphere, so no third-party code or notice is in the repository. The sky the camera sees and the haze in front of surfaces use the tables; the light the sky throws on surfaces in shadow and the exposure are still the CPU's single-scattering estimate with a fixed share of bounced light (TODO "Sky light for the S4 demo from the GPU's sky tables").
- **Anti-aliasing** traces the k-th sample through the k-th point of the R2 sequence started at the pixel's centre, the same for every pixel, and each texel shows the running mean in linear light (16-bit fractions per channel).
- **Batches with immutable parameters.** The anti-aliasing passes exposed a race in the dispatch loop: a batch's parameters and the finished counter were rewritten through the queue between batches, and on Metal the next pass sometimes read them before the write landed (whole SIMD groups averaged a sample with the wrong weight; renders differed run to run). Since T20 each batch's parameters are written once, into a buffer of their own, and the finished counter counts up across the session (a batch is done when it has grown by the batch's size, wrapping), so nothing between two batches rewrites what the GPU may still read. Demo 1's poster and the validation page's GPU evidence are unchanged by it (R6, D17 C).
- **Work caps everywhere (R13).** Every march, sphere trace and plant walk stops at a cap (the ground ENV_MARCH_CAP, each plant walk PLANT_WALK_CAP, the hull 80 steps) and then reports how far the chord is known clear, so the integrator cuts the step there and resumes; none reports a miss it has not proved. The shadow ray marches its hull and ground within SHADOW_MARCH_CAP and each plant walk within SHADOW_PLANT_CAP, and counts as shadowed when one runs out; a shading, the ray's last act, is bounded by them, so a dispatch runs at most one past its budget. Plants are walked wherever the ground's march found the chord within reach of the ground, not judged from the chord's two ends, and a cell's crossing also catches a dip of the ground between its samples (the bilinear surface is a parabola along the chord). A hull hit ends the ground's march there.
- **Long steps above the ground.** `env_max_step(x, v)`: once a ray climbs above every hill, plant and the hull, nothing lies ahead in flat space, and the 2 km cap gives way to the integrator's own, so a sky ray takes about a dozen steps instead of a hundred.
- **Probes and failures under anti-aliasing.** The probe dump and the ray readback are the first sample's, through the pixels' centres where the oracle's dump puts them; a sample that fails keeps its flag colour and diagnostics whatever the other samples do.
- **Scene limits for the GPU.** A Papoose grid too small (or too coarse) for the door patch is an error at that grid, not a panic; grids are at most 2048 samples a side, an environment's origin lies 0 to 9000 m above the planet's surface, a hull within 100 km of the origin at scale 0.01 to 10, so every number the GPU packs as f32 stays finite. The CLI reads an asset only as a regular file no larger than its grid's PNG can be.
- **`env_probe`** is a set of test entry points appended to the desert's module in the render crate's GPU tests (`render::environment::probe`), as `star_cells` is for the stars; no production code exists for tests only.
- **Measured** (R13, Chrome on the M5 Pro, `site/tests/e2e/webgpu.spec.ts`): looking along the ground from the hangar yard for 3 s, the page painted every frame (longest 16.8 ms) and put 60 previews a second on a 748×421 canvas at 736×414; the 16-sample still of the poster's view takes about 0.5 s with the CLI.
- **The hull's pose.** A `hull` has a position (the centre of its lowest point), a scale in [0.01, 10] and one tilt about the x axis (`tilt_deg`, in [−90, 90], the wobble as a static angle) instead of a free orientation (`crates/scene/src/lib.rs`).
- **Left for later.** T20 shipped without the personnel door and without the terrain's cross-check against the 1989 USGS map, and the "OrbitView for any scene" TODO stays open: OrbitView gained camera models (`site/src/live/camera.ts`), which the ground mode needed, but its four items (per-scene state reset, canvas limits, a small sky sphere, a scene camera's roll) remain for the gallery (TODOS.md: "The personnel door at the S4 site", "Cross-check the Papoose terrain against the 1989 USGS map", "OrbitView for any scene").

## Implementation notes (T21)

What building the bubble settled (October 2026):

- **The profile** is Alcubierre's top hat in the overflow-free form (1 + q)²/(1 + q² + e^{2σ(r−R)} + e^{−2σ(r+R)}), q = e^{−2σR}, lowered and rescaled by C = 2⁻²⁴, (top hat − C)/(1 − C), so it reaches zero at the support radius, where the top hat equals C (`metric::flat_slice`, mirrored in WGSL and SymPy). D4 A's hard cut there made every ray crossing the sphere leave with its null constraint broken by about 2C(v + |1 − α₀|), which a 2c flow amplified past the oracle's null tolerance.
- **The bubble's centre.** f′(r)/r is rewritten exactly instead of by a series below r = 10⁻³ R: with u = 2σr the difference of the top hat's exponentials over r is 4σq sinh(u)/u, summed in WGSL from its series to u⁶ below u = 0.5 (where WGSL's sinh may cancel). The WGSL probe's bound is relative 10⁻⁵ plus what f32 cannot resolve in a wall, 2σ r ε₃₂ (1 + v + |1 − α₀|), as the shader rounds the distance r to f32 (`crates/render/tests/gpu_flat_slice.rs`).
- **The scene's dials** are the entity's fields: `centre`, `radius`, `wall` (1/σ, metres), `speed`, `direction` and `clock_rate` (`scene::WarpBubble`); the validator refuses each out of range at its own field, refuses a bubble beside a black hole and more than eight, and applies the summed-lapse rule through `metric::FlatSlice::new` holding the lapse the overlaps leave at 10⁻³ or more, the slowest clock rate, as f32 rounds a smaller one to zero (two concentric bubbles at 0.5 and 0.50000001 leave 10⁻⁸: the GPU ended rays INVALID_METRIC where the oracle traced them). Each wall must be at least `FlatSlice::thinnest_wall`, where a quarter-wall chord at light's fastest coordinate speed (at most 1 + Σ max(α₀ − 1, 0) + Σ v) takes eight GPU step floors measured in the wall's distance from the origin, |c| + R: that chord caps a step in the wall shell, the step control cuts steps well below it, and a step must move f32 coordinates that far out (for example, 100 km out an f32 ulp is 7.8 mm, and a 1 mm wall around a 1 m bubble passed the first bound). Measured from 120 m on a 20 m bubble in a 100c flow, a wall where the chord takes two floors ends hundreds of rays STEP_UNDERFLOW where the oracle goes on, one where it takes eight none at the default tolerance; rays settling onto a horizon in a slow core, and tolerances near f32's resolution, can still end STEP_UNDERFLOW in thicker walls (the page's dials keep every wall at 1.1 times the bound or more; the closest, a 0.2 m wall around a 40 m bubble with a 2c flow and clocks at 3 over a craft hovering 100 m up and tilted about 80°, has a bound of 0.181 m; `site/tests/unit/revision-id.test.ts` validates every corner of the dials through the WASM build). The sky sphere must enclose every bubble's support sphere.
- **Step caps from the provider.** `MetricProvider::step_cap` (WGSL `metric_step_cap`) replaces the integrators' cap around the origin; the bubble's rule follows D20 A, with the sphere a ray heads for found on its straight line and never less than the chord's time, and a step that lands on a sphere counts as there. Beyond D20 A, inside the support sphere no step is longer than its gap to the wall shell: a ray that passes beside the shell never meets it on its line, yet the profile's tail there bends light by a few milliradians, and the GPU's long f32 steps strode over it (a ring of pixels 0.4 to 1.1 px off the oracle's).
- **The trap rule has two parts.** The time budget of D12 A catches slow-clock cores; it counts the accepted steps that start and end in a support sphere, not those that start or end there, since the step entering the sphere from a distant camera and the one leaving towards the sky can each be kilometres long (from 2.5 km the first counting trapped 2.5 % of the rays through a slow core). At a flow horizon a traced ray settles onto the horizon while its momentum grows exponentially, and overflows long before the budget (about 180 m of coordinate time against 4,080 m), so part two ends a ray TRAPPED once the frequency the slice's normal observer measures exceeds 10³ times the Killing energy the ray started with, α kᵗ > 10³ |k_t|. Both integrators take k_t at the ray's start: recomputed from an f32 state whose momentum has grown a thousandfold it is mostly rounding. The threshold is 10³, not the 10⁴ first chosen: on the GPU a ray settling onto a horizon has its steps cut by rounding in the step control as its momentum grows, and from a ratio of about 2,000 they no longer advance it (STEP_UNDERFLOW). The ratio is 1/(α + β·n̂), at most 1/(α − |β|) where a static observer exists (100 in a core with α₀ = 0.01 and no flow).
- **The GPU's own limits.** Its step floor is 64 ulps of the length unit, not of max(|τ|, L) as in the oracle (every metric so far is static, so τ is bookkeeping): the floor that grew with the time since the camera ended rays through a 0.2 m wall seen from 600 m STEP_UNDERFLOW. It also lets black-hole cameras out to 10⁶ M end no ray in a failure class; the live range kept 3 × 10⁴ M until the error atlas measured beyond it (later widened to 10⁵ M after measuring 100000 M in the atlas; TODOS.md, "A GPU step floor for distant cameras" keeps the remaining compensated τ work). Its drift check allows the null tolerance plus f32's rounding of g(k, k) where space flows faster than light, 64 ε₃₂ max(|β|²/α² − 1, 0) = 64 ε₃₂ max(−g_tt g^tt, 0): where space flows 100 times faster than the lapse (2c through a core whose clocks run at 0.02) that rounding alone reaches 10⁻³; in flat space and around a black hole the check is the null tolerance alone, as before. Added, not multiplied: a first version multiplied the tolerance by 1 + |β|²/α², which let a ray drift by 10 in that core and grows without bound with the flow. The ray state grew to 112 bytes for the trap clock and the start energy.
- **Surfaces on curved steps (R10).** Instead of a padded chord, a curved step is tested on as many sub-chords of its cubic Hermite interpolant as keep each within the environment's tolerance (`env_sag`, 5 mm in the desert) of the curve, by the closed-form bound M/(8n²) with M the interpolant's largest second derivative, at most 16: a step that grazes the hull's rim or a Joshua tree's trunk while its chord misses finds it (`env_probe`'s `probe_step`). A curved step cut at a surface is taken again to that fraction (six more evaluations): neither the end's momentum nor the interpolant's lies on the light cone there, by up to a percent across a wall, and the drift check ended such rays where the bubble meets the ground. A step whose momentum did not change keeps the chord cut, so Demo 1's poster, T20's and the validation page's black-hole evidence are unchanged.
- **The camera (R14).** The camera's static frame inside a bubble is the oracle's (∂_t normalised); the validator refuses a camera where |β| ≥ α. The page asks `web::static_point` with every edit: where |β| > 0.9 α the camera moves along the line away from the nearest bubble's centre (level for a walker, who then stands on the ground there) to the nearest point with |β| ≤ 0.9 α, to a millimetre (an orbiting camera then a metre above the ground at least), and a note says so; the reader's own place stays in the view, so lowering the flow brings the camera back. The helper is a function of the numbers alone (`web::camera_static_point`, which the engine offers once the renderer has loaded), not of a live view: a figure that scrolls away and back builds its start scene before its view exists, and a helper on the view left the camera in the flow, so the validator refused the restart.
- **The craft's dials.** Hover goes from 0.5 to 100 m and tilt from −90° to 90°. The hull tilts about its belly's centre (the scene's hull position), so the page lifts that point by the tilt's drop, the hull profile's lowest ring below it (`tiltDrop`: 1.34 m at 20°, the 8.04 m radius on its side), and the hover stays the craft's lowest point; the orbit and the bubble centre on the tilted hull's middle, and a walker under it leaves by the shortest of three moves at eye height (out past the rim, sideways along the tilt's axis, or past a face). With Orbit the craft on, moving or tilting the craft leaves the camera where it stands and turns it to the craft's middle, looking up or down after it (`moveCraft`); the orbit reaches down to −89° for that, nearly under the craft, kept a metre above the ground (the origin's until the renderer knows it) and out of the hull. Min FPS starts at 30, where the M5 Pro's desert previews hold 30 a second at about 490×275 (at 60 they fell to 133×75 and reached about 50).
- **The page.** Four bubble presets: Off; Hover (R = 16 m, wall 1.5 m, 0.6c down, clocks at 0.7, the craft in a lens of dragged light); Travel (0.85c sideways, towards the west, below the 0.9 α a walker may stand in); Time distortion (no flow, clocks at 0.3, the craft magnified as by a glass sphere). The figure opens with Time distortion, whose picture reads at once; the poster is its GPU still. The wall and the clock rate are logarithmic dials; the flow's direction tilts from straight down (hovering) to sideways (travelling). A "preview" label sits beside the presets. The page names Alcubierre's paper and says what the bubble does and does not show.
- **Measured.** f64 integrator, camera 120 m away, R = 40 m, wall 0.2 m: v = 2c with α₀ = 0.02, v = 2c alone and α₀ = 0.02 alone end every ray SKY or TRAPPED within 1,543 accepted steps at the oracle's tolerances. The f32 GPU, the same bubbles from 120 m, 600 m and 2.5 km: within 973. Rays bent through walls (thin and thick, flow, slow clocks, both) leave in the oracle's exit direction to 0.011 px of start direction (the exit direction itself up to 1.7 px off where the wall guides grazing rays along itself and magnifies a hundredfold). SymPy at 120 digits for the bubbles: SymPy differentiates tanh as 1 − tanh², which cancels at 40 digits deep in a thin-walled core. Chrome on the M5 Pro: a flow of 2c through the Hover bubble renders to done in 1.3 s, 8.7 % of the picture black, the page painting every frame (longest 16.8 ms).
- **The null bubble's guard.** With v = 0 and α₀ = 1 the class map equals the scene without a bubble; 0.23 % of the pixels miss the planned 1/255 (by at most 20/255): the bubble's caps chop each straight ray into wall chords, whose positions round differently by about 10⁻⁵ m, and that tips one of a pixel's 16 samples past a plant's twigs or a shadow's edge. The test asserts the class map, 99.5 % of the pixels within 1/255 and none beyond 24/255 (`crates/cli/tests/bubble_scenes.rs`).
- **Observed, not changed.** Slow clocks make no dark core around the craft: the bubble focuses the rays entering it onto the hull at its centre, which then fills the bubble (at α₀ = 0.01 too), so Lazar's "small black disk" needs a bubble that does not hold the hull (T22's lobes). The metric part had found that at α₀ = 0.02 a core crossing takes 4,068 of the 4,080 budget, so rays crossing an empty core escape by a margin of 0.3 %; the dial keeps the design's 0.02 to 3. With the hull inside, no ray crosses the core unhindered, and the margin does not show.
- **Fixtures and tests.** `fixtures/scenes/warp-bubble.json` (a lens with flow on flat space, for the revision ids and the CLI); `crates/render/tests/gpu_flat_slice.rs` (the WGSL bubbles and horizon rule against f64, the extremes within 2,000 steps, rays through walls against the oracle), `crates/cli/tests/bubble_scenes.rs` (the null bubble, every preset-like bubble from beside and under the craft without a failure class), `env_probe`'s curved steps, the scene and page unit tests, and the WebGPU browser test of a flow past the horizon. Each GPU guard was checked by planting the fault it names.

## Implementation notes (T22)

What building Lazar's configurations and the lensed light settled (November 2026):

- **Lazar's configurations** are presets of several bubbles, in a group of their own beside the bubble presets ("Lazar's amplifiers"); each lifts the craft so its lobes clear the ground. Omicron: one lobe on the craft's axis under the belly (R 2.2 m, wall 0.3 m, 0.8c down, clocks at 0.3), whose flow outruns its slowed light: a horizon, black, under the craft, Lazar's "small black disk" (B8) on his "pedestal of gravity" (C7). Delta: three lobes 120° apart on a 3.5 m ring under the belly (R 1.6 m), each flowing at one focus 8 m below them; the flow dial tilts that focus towards the west, as it tilts the single bubble's flow. The lobes ride the craft's tilt. The dials keep their meaning per lobe, on ranges of their own (`dialRanges`): a lobe's radius is 1 to 8 m (2 to 16 m across); Delta's three may overlap, and where they do their clock deficits add, so its clocks stay between 0.67 and 1.5 and its flows up to and including 1c, which keeps the summed lapse at 0.01 or more and the 0.2 m wall at 1.2 times the validator's bound with the craft 100 m up and tilted 90° (the dial-corner test in `site/tests/unit/revision-id.test.ts` validates every corner through the WASM build).
- **The heart (B5)** is a third Lazar preset and a bubble shape, `"shape": "heart"` (left out of the canonical form for a sphere, so every earlier revision id stands): Alcubierre's top hat of a shaped radius r_s = (1 + k) r²/(r − k z), z along −ê, k = 0.6 (`metric::HEART_DIMPLE`). Its level sets are limaçons of revolution, as wide as the sphere opposite the axis and a quarter of it on the axis, where they dimple: the field surrounds the craft and folds over its top. As r_s ≥ r it lies inside the sphere's support, so the support sphere, the lapse rule and the trap rule are the sphere's; its wall is (1 + k)/(1 − k) = 4 times as steep on the axis, so its wall-shell spheres, its chord cap and the validator's wall bound grow by that factor (and the page's heart wall starts at 0.8 m). The chord cap holds in the wall shell |r_s − R| < 4/σ alone; elsewhere inside the support sphere a step goes at most the gap to the shell, its distance in r_s over |∇r_s|'s largest value, 4.06 just off the axis (`BubbleShape::gradient_bound`): capping all the spheres hold between them took about 400 steps of 9 cm across the page's heart. SymPy checks it at 1e-10 beside a sphere (`referee/metrics/flat_slice_heart.json`), the GPU probe against f64. With slow clocks and a flow past them its whole core is a horizon; the preset gives it fast clocks (×2.5, no flow) instead, a diverging lens that shrinks the craft almost out of sight and draws the sky into the heart's outline: what Lazar's "the disc can't be seen from any vantage point" looks like in a bubble that does not cloak.
- **Lensed light (D8 A, R12 D23 A).** Where a bubble bends it (the metric's step cap is finite on its line: the desert reads only the provider interface), the shadow ray and the hull's reflection are geodesics, traced with the integrator's own Dormand-Prince step, its caps and surfaces on its sub-chords, from the static observer's frame at the point, until they leave every support sphere; beyond, they are straight. The shadow ray is aimed by Broyden's method, the secant method in two dimensions, on the exit's miss in the plane across the sun. Departure from D23 A: up to **eight** corrections, not three. On the Time distortion bubble seen from above, three left 7.5 % of the picture's shading points unconverged, wrongly in shadow, five 1.7 %, eight 0.07 % (most converge in two). Behind a strong converging bubble most of the ground has no primary image of the sun at all: the lens squeezes the sunlight through it into a narrower beam, and the ground around stands in its shadow ring, crossed by thin lit lines (the poster shows it; TODOS.md: "Lensed light's brightness and the bubbles' sky light"). The reflection is mirrored in the static frame; a straight reflected ray now also meets the surfaces within 2 km (before, the hull mirrored the sky alone), within env_hit's caps (the shadow ray's smaller ones left grazing reflections of the far ground showing sky on the poster's rim) and, when it ends a resumed shading, charged the work its marches did, so a bubble that bends nothing reflects what no bubble does (the null bubble's guard holds).
- **Resumable shading.** One lensed shading takes 150 to 600 trials, and a dispatch gives each ray 32 (R13's budget): done in one go, as first built, the page's longest frame rose from 16.8 ms to 550 ms, and with the secondary rays' trials capped to keep within a few budgets it still reached 100 to 200 ms and the lens test's points did not converge. So a camera ray that meets a surface whose shadow ray or reflection a bubble bends hands its shading to the environment (`env_shade_begin`), which keeps it in a 160-byte `Shade` per ray slot (`@group(2) @binding(8)`; a desert's batches are sized so that buffer fits one binding, `render::environment::SHADE_BYTES`) and advances it within each later dispatch's budget (`env_shade_continue`); a revision without a bubble binds a one-`Shade` stand-in instead; the ray stays ACTIVE with `STATUS_SHADING` until the colour is known. Every other surface is shaded at once, with straight secondary rays. A secondary ray's steps are judged against a tolerance of 3 × 10⁻⁴ (it needs its exit to a fraction of the sun's 0.27°) and may be four times the camera ray's cap, with its own null re-projection (1 % drift), at most 400 trials a trace: about 30 trials a trace on the lens test. Measured in Chrome on the M5 Pro: looking along the ground from the hangar yard with the Time distortion bubble, the longest frame is 16.8 ms again; a 2c flow through the Hover bubble renders to done in 1.9 s (6.9 s non-resumable). Later performance work ([`docs/performance.md`](../performance.md), third round) switched secondary rays to Bogacki-Shampine RK3(2) steps (`bs32_step`), with tolerance 4×10⁻⁴ for shadows (`SECONDARY_TOL`) and 2.5×10⁻³ for reflections (`REFLECT_TOL`), at most 128 shadow trials (`SHADOW_TRIALS`), 96 reflection trials (`REFLECT_TRIALS`), and up to seven sun-aim corrections (`SUN_CORRECTIONS` in `crates/render/shaders/env_desert.wgsl`).
- **The corona** is the hull's `"corona": true` (left out when off), a labelled non-GR layer: an oblate Gaussian layer of glowing air under the belly (4.2 m radius and 0.45 m half-thickness, where its light falls to 1/e) whose light each step's chord collects in closed form (erf) and the ray carries in the two words its state had spare (`Ray.glow`, `glow_shift`; the environment interface gained `env_glow` and `env_add_glow`), the belly's skin glowing below its insulation ring, and straight light on the ground under it. The line is 450 nm (bluish purple, A5), coloured through Wyman, Sloan and Shirley's fit of the CIE observer; light from a source at rest reaches the camera shifted by g = √(−g_tt) at the source over the camera's, its radiance by g⁴, so inside the Omicron lobe's wall the glow runs through the spectrum to the red before the horizon takes it. The glow's brightest channel goes through the tone curve and the others in proportion, so an overexposed glow keeps its hue.
- **Night.** The star sky moved out of the stars environment into a piece both environments read (`sky_stars.wgsl`); the desert adds it above the horizon, dimmed by the air's transmittance, as the sun sets from 2° above to 6° below the horizon, and binds the Milky Way's density map only then (`Desert::night`). The map is filled by a small module of its own (`density_map.wgsl`), not the stars' integrator: on a cold shader cache the first night scene built that integrator and stalled the page for 617 ms. Starlight and airglow light the ground at about 10⁴ times their real strength (`sky::NIGHT_LIGHT`), the scene exposed as a long exposure would be. The time of day runs through the whole day; a Night button sets 23:00.
- **Left for later.** Sky light and the corona's light on the ground stay straight; only the sun's primary image is found, so a caustic's second image of the sun is not.

## Decisions

Each entry says what was decided and why. The letter is the option that was chosen. D1 to D11 set the scope. R1 to R18 came out of the engineering review and carry a D-number as well, so "R1", "D12" and "D12 A" are the same entry. The parent design [`warp-sim.md`](warp-sim.md) has D- and R-numbers of its own; code about Demo 6 means the ones here.

### Scope

- **D1 A: Built ahead of Demos 2 to 5.** It keeps the number 6, so the other demos' numbers stay valid.
- **D2 A: Closed-form bubbles count as closed-form metrics.** Bubbles with a fixed profile may be shown as previews once SymPy has checked them (an amendment to premise 2 of the parent design). Painted and sampled fields may not.
- **D3 A: One bubble with flow and clock dials.** Lazar's three emitter lobes came next, as several such bubbles added up.
- **D4 A: Alcubierre's top hat, flat below what f32 can resolve.** Rays outside the bubble are then exactly straight.
- **D5 C: Two environments.** Papoose with its real elevation and the doors, and a procedural Arizona desert.
- **D6 A: Plants are hashed procedural instances.** The scene stores nothing, so the same seed gives the same desert on every machine; the GPU now bakes the local plant grid and a 4×4 coarse block accelerator into textures at runtime (`crates/render/shaders/plant_bake.wgsl`), with a procedural fallback outside the baked window so the output stays identical.
- **D7 A: Hillaire's 2020 sky.** It needs smaller tables than Bruneton's 2017 model and follows the sun as the reader drags it.
- **D8 A: Shadows and the hull's reflection follow bent light.** They were straight and labelled so until T22.
- **D9 B: No energy readout.** What a bubble would cost belongs to the metric diagnostics, not to this demo.
- **D10 A: The oracle knows no surfaces.** The hull, the ground and the shading exist on the GPU only; the oracle checks the metric. A fit to a witness account (milestone 3) will need the hull and the ground in the oracle.
- **D11 B: The environment is a shader module between metric and integrator.** Every surface, the sky and the shading are behind one interface, so another environment does not touch the integrator.

### R1 / D12 A: Rays caught at a horizon end TRAPPED

A ray traced back towards a flow horizon, or caught in a core with slow clocks, creeps on without end. Once its coordinate time inside a support sphere exceeds 50 crossing times, 50 · 2(R + 4/σ), it ends as TRAPPED (code 10) and is painted black, in both integrators. This keeps the whole flow range of 0–2 c without stalls, and the diagnostics can tell a bubble's trap from a black hole's shadow. The build added a second rule for flow horizons ("Implementation notes (T21)").

### R2 / D13 B: Ground detail is shading; the door cut is baked

Gravel, cracks and gullies are in the lighting and the colour, not in the shape. The door cut is baked at 0.5 m into a small patch of the height data. The march can then never tunnel through detail its pyramid does not know, and the walking camera reads exactly the ground the GPU draws. The cost: close up, the ground's outline stays as smooth as the 10 m grid.

### R3 / D14 A: Terrain files are named by their hash

A terrain file is a 16-bit greyscale PNG named by its BLAKE3 hash, in an `assets/` folder beside the scene file, with a provenance file. The page fetches it and checks the HTTP status and the content type, because a server may answer a missing file with an HTML page. Rust decodes it and checks the hash. The command line and the poster test use the same folder. A missing file keeps the poster; a wrong one is a scene error.

### R4 / D15 A: One `environment` entity

The site, its terrain, the sun and the doors are one entity, at most one per scene. A new entity kind needs no new schema version, so the ids of all earlier scenes stayed the same. The price is that the entity list holds something that is not a body.

### R5 / D16 A: A page of its own

`s4.html` is its own page, so a link leads straight to the desert and not to Demo 1's black hole.

### R6 / D17 C: Demo 1 and the evidence must not change

Work on this demo must leave Demo 1's poster and the validation page's GPU images, probe values and error atlas byte for byte the same. A changed byte is accepted only as compiler noise: with an identical class map, a displacement of at most 0.05 px and probe values within 1e-6, all recorded in the pull request.

### R7 / D18 A: Tests run the real shader

`env_probe` runs the real `env_hit` on given chords in local GPU tests and compares with exact answers. There is no Rust copy of the hit tests, because a copy could be right while the shader is wrong. A finished desert image takes 16 deterministic anti-aliasing samples (`render::environment::SAMPLES`), using the same 16 sample positions on the live canvas, the command line and the posters so all three match. CI covers what runs on the CPU: the PNG decoder, the pyramids, `terrain_height` and the validator.

### R8 / D19 A: Three nested grids

10 m cells over 6 km, 30 m over 24 km and 90 m over 80 km, plus the 0.5 m door patch. Near hills stay sharp and the horizon stays real at about a quarter of the download and memory of one 30 m grid.

### R9 / D20 A: Small steps only in the wall shell

Only where |r − R| < 4/σ is a step's chord limited in space, converted to coordinate time with the ray's own speed. On the f64 oracle path the limit stays 0.25/σ. On the GPU path, later performance work relaxed the adaptive integrator's limit to 2.5/σ in the wall shell and 0.5/σ in its tail (`INTEGRATOR_WALL_CHORD` and `INTEGRATOR_TAIL_CHORD` in `crates/metric/shaders/metric.wgsl`), letting Dormand-Prince's fifth-order error controller choose larger steps where the field is smooth while still preventing steps from jumping over a wall ([`docs/performance.md`](../performance.md), third round). Small steps everywhere inside a large bubble with a thin wall would hit the step limit before decision R1 (rays caught at a horizon end TRAPPED) ends the ray. A test in both integrators holds the extremes (R = 40 m, wall 0.2 m, v = 2 c, α₀ = 0.02) to 2,000 steps.

### R10 / D21 A: Surfaces are tested along the curve

Inside a bubble a ray bends within a step, and the straight chord can miss a rim or a branch the ray touches. The test therefore allows for how far the curve strays from the chord and refines on the curve. As built, a curved primary step is split into sub-chords that stay within 5 mm of the curve near the camera (scaling with distance to 0.35 px, `env_sag_at`), while secondary shadow and reflection rays allow 5 cm (`SECONDARY_SAG` in `crates/render/shaders/env_desert.wgsl`). In flat space the chord is the ray, and nothing is added.

### R11 / D22 A: The open hangar is a room

A height map cannot hold a room under a hill, so the open bay is an opening in the ground with a box behind it: floor, walls, roof and lamps. The walking camera stops at the door plane.

### R12 / D23 A: A shadow ray is aimed at the sun

If a bubble bends a shadow ray, "nothing in the way" no longer means that the sun shines there. The ray's start direction is corrected until it leaves towards the sun's disk (0.27° radius). The point is lit if that ray is free, and shadowed if it is blocked or never converges. Only the sun's primary image is found. The decision allowed three corrections; eight were built at first because three left too many points wrongly dark ("Implementation notes (T22)"), and later performance work tuned the secondary rays to Bogacki-Shampine RK3(2) steps with tolerance 4×10⁻⁴ for shadows and 2.5×10⁻³ for reflections, at most 128 shadow and 96 reflection trials, and up to seven corrections (`SECONDARY_TOL`, `REFLECT_TOL`, `SHADOW_TRIALS`, `REFLECT_TRIALS`, `SUN_CORRECTIONS` in `crates/render/shaders/env_desert.wgsl`).

### R13 / D24 A: The environment's work counts against the budget

Every march over the ground, through plants or towards the sun has a cap and is charged against the dispatch budget. A march that reaches its cap resumes in the next dispatch from the last point known to be clear. Otherwise a low view along the ground could keep the GPU busy long enough for the browser to stop it.

### R14 / D25 A: Move the camera, never freeze the slider

Every edit is checked before it is sent. If it would leave the camera where no observer can rest, the camera moves outwards from the bubble's centre in the same revision, with a short note. The rule is fixed, so the same edit always gives the same view.

### R15 / D26 A: Grids blend into each other

The coarser grids are resampled from the same source, and heights blend across a band two coarse cells wide at each boundary. The door patch is baked on its parent grid's surface, so its border matches exactly. Each pyramid bounds the blended surface, and the walking camera uses the same blend, so the ground has no cracks and the camera does not jump.

### R16 / D27 A, R17 / D28 A, R18 / D29 A: Three ideas kept for later

Each is an entry in [`TODOS.md`](../../TODOS.md) with the observation that would trigger it:

- **R16 / D27 A:** "Real shape for the S4 demo's near ground" (the upgrade R2 leaves out).
- **R17 / D28 A:** "Rasterise the S4 terrain where rays are straight" (a faster path outside the bubble).
- **R18 / D29 A:** "Satellite colours for the S4 demo's Papoose ground".

## Not in this demo

- Fitting a bubble to a witness account, and a geometry that routes light around the hull (milestone 3).
- Scene time: lift-off, the wobble as a motion, a moving bubble.
- A black hole and a bubble in one scene.
- The sun's secondary images and the bright caustics of a lens (`TODOS.md`, "Lensed light's brightness and the bubbles' sky light").
