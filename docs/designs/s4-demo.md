# Design: Showcase Demo 6, the S4 hover test

Status: ENG REVIEWED (2026-10-26, `/plan-eng-review`, decisions D1–D29 answered, report at the end); folded into `docs/designs/warp-sim.md` on 2026-10-26 ("go"; decision R16 there, tasks T20–T22). The research moved to `docs/research/s4-site-and-scene.md` and the catalog's corrections were applied the same day.
Branch: ungerik/bob-lazar-s4-plan
Parent design: `docs/designs/warp-sim.md` (premises 2, 3, 5, 6, 11; milestone 3 and 3b; the showcase; decision R15).

**Goal (user, 2026-10-26).** A visual demo of some warp with a wow effect: "this iteration is about a nice visualization demo, not to figure out real physics". The metric is real and every pixel is traced through it, but where physics and pictures compete, pictures win and the physics is labelled as a preview.

## What the reader gets

A desert floor in front of the S4 hangar doors cut into the side of a ridge near Papoose Lake, Nevada, as Bob Lazar describes the site, and a generic Arizona desert as a second environment. A "Sport Model" disc, 16 m across and 5 m tall, hovers a few metres above the ground. Around it sits a warp bubble the reader tunes with sliders: its radius and wall, how fast space streams through it and in which direction, and how slowly clocks run inside. Every pixel is a light ray traced backwards from the camera through that spacetime until it reaches the sky, the ground, the hangar, a plant or the hull. The reader walks across the apron, stands under the craft and looks up, or orbits it; drags the sun through the day; and switches between presets.

The scene ships as a labelled preview (premise 11): the bubble's metric passes the SymPy referee before it renders, and the scene carries the "preview" label until it passes the validation ladder in milestone 3.

## Where it sits in the plan

- **The showcase, not milestone 3.** Milestone 3 is the inverse lab for the Lazar case: lobes, the routing shell, observation targets T1–T5, the `fit` crate and the predicted second viewpoint. Milestone 3b is the desert scene. This demo pulls 3b (terrain, sky, physically based shading at hit points) and the disc hull forward into the showcase and adds a closed-form bubble the reader steers. It does not fit anything: the targets, the fit and the routing shell stay in milestone 3, which then starts from a finished environment.
- **Built next, ahead of Demos 2 to 5** (D1 A). It becomes Demo 6 by number so the existing T15–T19 references stay valid; its tasks are T20–T22.
- **What it shares with the other demos.** Demo 4 (T17, Alcubierre) shrinks: the flat-slice bubble metric built here is Alcubierre's with a fixed centre, so T17 adds only a moving centre, scene time and the cockpit camera. Demo 2 (T15, accretion disk) reuses the hit-surface termination, the environment module (as a second environment), tone mapping and the anti-aliasing that refines while the camera rests, all of which this demo builds first. OrbitView gains a ground mode and becomes usable for any scene, which the gallery (T19) needs anyway (TODO "OrbitView for any scene", folded into T20).
- **Premise 2 is amended** (D2 A): closed-form lobes with a fixed profile count as closed-form metrics and ship as previews under the SymPy guard; painted and sampled fields stay gated.

## The scene

Sources: `docs/research/lazar-s4-optical-claims.md` (the craft and the optical claims) and `docs/research/s4-site-and-scene.md` (the site, the doors, the documentary, terrain data and asset licences). Local reference not in the repository (third-party imagery, the film's captions): `.context/research/`. Every element shown is labelled with the account it follows; where Lazar's tellings disagree the preset says which telling it shows.

### The site

Sources: `docs/research/s4-site-and-scene.md`; the Google Earth views and the documentary's frames and captions were visual reference only and stay out of the repository.

- **Where.** The foot of a dark volcanic hill on the east shore of Papoose Lake, about 37.116 N, 115.839 W, where Google Earth carries a place label "Area S-4" and where the documentary places the doors, from Gabe Zeifman's 2020 aerial photograph with its contrast raised. Lazar, Huff and Lear put S4 on the east side of the lake in 1989–90 (Tom Mahood, Bluefire). Two other spots pinned online, 13 km south-west and 8 km west-north-west, have no dry lake beside them and do not fit the account. No public source confirms any site; the scene says "as Lazar describes it".
- **The ground.** The playa at 1,381 m (USGS 3DEP), flat to about 2 m over 4.9 km by 2.4 km, a light buff (Sentinel-2 reflectance, sRGB about 190, 164, 134); east of it an apron of blackbrush scrub (LANDFIRE: 14–25 % shrub cover, shrubs 0.2–0.4 m tall, occasional Joshua trees in this association; the playa barren) rising to knobby dark greyish-brown hills (sRGB about 105, 90, 80) 100–140 m above the playa within 0.7–2 km; the Papoose Range to 1,868 m, the Pintwater Range and Badger Mountain on the horizon. The hill's face above the shore slopes about 18° and faces west (276°), so the doors face west to north-west across the lake, a few hundred metres from the playa's edge. Details and sources: `docs/research/s4-site-and-scene.md`, section 3.
- **The doors.** Nine hangars in a row, connected inside, the first one wider (the "big hangar"); the doors set at the angle of the slope and covered with a sand-textured coating that blends with the hill and the desert floor; "about 60°" in the 1991 tape and Good's book, roll-up per Huff (secondhand); the natural slope is about 18°, so the doors sit in a cut face. Closed, they read as one sloped, ribbed panel at the hill's foot, in the hill's own colour, divided by faint seams (the documentary's render); no seam shows in Google Earth's 2022 imagery at that spot. A small personnel door with a security camera above it, round the corner of the ridge. The documentary's reconstruction shows a long low band of dark bays between pale piers at the hill's foot.
- **The test flight.** The craft already out on the lakebed in front of the open hangar, people at the hangar opening; it lifts off silently with a small hiss and a bluish-purple glow at the bottom that fades as it rises; Lazar walks out under it, sees only sky, steps on and sees it again (documentary, 2026; B7). A poster at S4 showed it about three feet above the dry lake. The time of day is not stated; the documentary's recreations use clear midday light and golden-hour light, with Joshua trees, low shrubs and dust under the craft.

### The second environment: a generic Arizona desert (D5 C)

A procedural Sonoran-style desert with no geographic claim: red-brown rocky ranges and a terraced mesa from noise and terracing, a gravel flat, saguaros, creosote and bursage as hashed instances, the same sky, sun and craft. It exists for the "Nevada or Arizona" look and as the first proof that an environment is a swappable preset; it carries no S4 doors.

### The craft

- Sport Model as Lazar gives it in 2019 and in the documentary: 16.08 m diameter, 4.88 m tall (52 ft 9 in by 16 ft, D1); 12.2 m and 9–10.7 m as size variants (D2).
- Exterior: unpolished stainless steel, pewter grey (D3; documentary); ridged thin rim (D3); hatch on the upper half, its lower edge wrapping round the centre lip (D4); "porthole-like" ring on the upper level (D5); a small antenna-like waveguide on top (documentary); the lowest ripple of the hull a black, non-metal "insulation ring", above it a band of very dark porthole-like "planar arrays", a hand-sized reversed US flag beside the hatch (`docs/research/s4-site-and-scene.md`, section 4). It sits on its belly when not energised, not on tripod legs (documentary, D3b, contradicting the 1989 telling in D3a), so the hull has no legs at all.
- The hull is a solid of revolution built from a 2D profile (lower dish, rim, upper dome) with the ridges, ring and hatch as surface detail: an original model from published dimensions, so it is licence-safe by construction (Constraints: "Hull meshes for recognisable craft must be original or licence-safe").
- Hover height: "a few metres" (premise 3); the glow and hiss end between 1.5–3 m (2019) and 6–9 m (1989) of climb (A1, A2). Default: the hull's lowest point 3 m above the ground, slider 0.5–20 m, plus a tilt for the wobble (A4) as a static angle.
- The blue corona on the underside (A1, A2, A5, A7) is a labelled non-GR layer, off by default (premises 5 and 6).

### The bubble

One flat-slice bubble entity in the design's ADM composition rule ("Metric composition rule for sculpted lobes"): on the Minkowski background

ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)²,  α = 1 − (1 − α₀) f(r),  β = v f(r) ê,

with r the distance from the bubble's centre and f Alcubierre's top hat, f = [tanh(σ(r + R)) − tanh(σ(r − R))] / [2 tanh(σR)] ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)), treated as flat where f falls below the f32 resolution (D4 A). The reader's dials (D3 A):

| Dial | Parameter | Range (draft) | What the reader sees |
|---|---|---|---|
| Radius | R | 5–40 m | which part of the hull, the ground and the hangar the bubble holds |
| Wall | 1/σ | 0.2–10 m | a thin wall bends light sharply at its edge, a thick one smears it |
| Flow speed | v | 0–2 c | space streams through the bubble: the scene behind is dragged and displaced along the flow; at v f ≥ α a horizon pair forms in the wall (black on the upstream side, white downstream) |
| Flow direction | ê | down (hover) to sideways (travel) | Lazar's "belly towards the target" (C5, C6) |
| Clock rate inside | α₀ | 0.02–3 | below 1 the bubble is a converging lens of index n = 1/α (Fermat's principle in a static metric): the hull magnified, the hangar behind it ringed and inverted; towards 0 a dark core forms, Lazar's "small black disk" (B8); above 1 a diverging lens |

Why the bubble needs flow or slow clocks to be seen while it hovers: Alcubierre's bubble at rest (v = 0) is flat spacetime and bends no light; it only distorts the view while it carries the ship. So the hover bubble holds its centre fixed and lets space stream through it (a shift lobe aimed along ê) or slows its clocks (a lapse lobe), or both; with α₀ = 1 and a centre moving at v it is exactly Alcubierre's bubble, which T17 adds. Lazar's three emitter lobes (Omicron, Delta) are the next improvement in line: several such bubbles composed, first item of T22 (D3 A, user note).

Notes for the page text, kept short (the goal is the picture, not a physics lesson):
- **Colours of sunlit surfaces do not shift.** The metric is stationary and the ground, the hangar and the hull are at rest, so sunlight blueshifted into the bubble is redshifted by the same factor on its way out to a camera at rest outside; what changes is where things appear. Only light emitted inside (the corona layer) arrives shifted, by √(α² − |β|²) at its source.
- **Where one cannot stand.** Where |β| ≥ α no observer can stay at rest; the walking camera stops at that boundary and says why.
- **What it does not reproduce.** Lazar's "the craft just turned into sky" from directly below (B6, B7) needs a cloaking-type geometry, the routing shell of milestone 3. The page says so instead of faking it.

## Engineering

### Code layout (D11 B)

```text
 scene JSON ─► scene (entities: warp_bubble, hull, environment) ─► render::GpuJob
                                                                     │
 pipeline module = metric.wgsl ⊕ environment module ⊕ integrator.wgsl
                   (provider:      (env_hit, env_shade,   (Dormand-Prince on
                    metric_at,      env_sky, @group(2):    rays; calls env_hit
                    geodesic_accel) heightfield, LUTs)     on each step's chord)
                                         ▲
   environments: stars (Demo 1, no textures) · desert (sites papoose, arizona) · (T15: disk)
                                         │
 render::environment (Rust): height textures and their max pyramid, Hillaire
 LUT passes when the sun moves, the environment's bind group
```

The environment module is a third shader piece, glued between the metric module and the integrator like the metric module is today (decision D8, `crates/render/src/shader.rs`): it owns every surface, the sky and the shading behind a fixed interface, `env_hit(chord)`, `env_shade(hit, ray)`, `env_sky(direction)`, plus its own bind group. Demo 1 uses the stars environment with no extra bindings; T15's disk becomes another environment. A pipeline is built per environment. OrbitView gains a ground mode instead of a sibling component.

### Scene format

New entity kinds, values of the existing `kind` field (allowed in schema version 1 before the format's first release, `crates/scene/src/model.rs`):
- `warp_bubble`: centre, R, σ, v, ê, α₀; up to `MAX_ENTITIES` (8) per scene, composed by the ADM rule (shifts add, lapse deficits add; the summed lapse must stay positive, checked at load with the entity path in the error).
- `hull`: `"shape": "sport_model"`, position, orientation, scale; later shapes join as values.
- `environment`: the site (`papoose` or `arizona`), the terrain asset hash and placement (Papoose) or a seed (Arizona), the sun's elevation and azimuth, the door state; at most one per scene; schema version 1, so existing ids are unchanged (R4, D15 A).

Assets (R3, D14 A): 16-bit greyscale PNGs named by their BLAKE3 hash in an `assets/` folder beside the scene file, each with a provenance JSON. The page fetches them, checking the HTTP status and the content type (vite answers a missing file with `index.html`), and passes the bytes to `LiveView.start_interactive(canvas, scene, assets)`; Rust decodes them with `png` and checks the hash, which the revision id covers. The CLI and the poster test resolve the same folder relative to the scene file. A missing asset keeps the figure's poster with a "terrain missing" label; a hash mismatch is a scene error.

Units: metres with c = 1 (`length_unit` 1 m); time in metres of light travel.

### Metric

- A flat-slice ADM provider in `crates/metric`: f64 Rust and WGSL, hand-written like Schwarzschild, generic over the bubble entities: it evaluates α, ∇α, β and ∂_jβ^i per entity, sums them, and forms g, g⁻¹ and the geodesic acceleration from these in closed form (the spatial metric is δ_ij, so every Christoffel symbol is a product of α, β and their first derivatives). This is the shape the milestone-2 compiler emits for lobes, so the hand-written copy is short-lived and bounded by the SymPy referee like Kerr's.
- SymPy referee: fixtures for one bubble with flow only, one with clocks only, both, and two overlapping bubbles, at 1e-10 (`referee/sympy_referee.py`, hash-keyed fixtures).
- Composition with the black hole: out of scope; a bubble on a Minkowski background only (as the routing shell).

### Integrator and surfaces

- **Support spheres as step caps.** The integrator's step cap `MAX_STEP_OVER_R · max(r, L)` is measured from the origin, where milestone 1 keeps its hole. With a bubble it must be measured from the bubble: outside every bubble's support sphere (the radius where f falls below the f32 resolution) a step may go at most to that sphere; inside it, small steps are needed only in the wall shell, abs(r − R) < 4/σ, where the chord may be at most 0.25/σ long in space, converted to Δt with the ray's coordinate speed (so near a horizon, where the ray barely moves, coordinate time races ahead and TRAPPED fires early); elsewhere inside the sphere a step may reach the shell. A test in both integrators shows rays at R = 40 m, wall 0.2 m, v = 2 c and α₀ = 0.02 ending TRAPPED or SKY within 2,000 accepted steps (R9, D20 A). This is the smallest piece of milestone 2's bounds structure: one sphere per entity, no bricks. In flat space a Dormand-Prince step is exact for any length (the momentum is constant, the error estimate zero), so a ray that never meets a bubble reaches the sky in a handful of steps.
- **Surfaces on chords.** Each accepted step's chord (straight from x₀ to x₁) goes to `env_hit`, inflated by a closed-form bound on the step's Hermite cubic's distance from it; in flat space the bound is zero and the chord is the ray. Candidate hits are refined on the interpolant (as `sky_fraction` refines the sky crossing), so a bent step that grazes the hull rim or a branch while its chord misses still finds it (R10, D21 A). Surfaces: the hull, analytically as a solid of revolution (ray against profile, or sphere tracing its signed distance); the terrain, a heightfield marched along the chord through a maximum mip pyramid (Tevs, Ihrke, Seidel 2008, [doi:10.1145/1342250.1342279](https://doi.org/10.1145/1342250.1342279)); plants, hashed instances tested only where the chord runs within their height band above the ground; the camera stops at the boundary where no static observer exists through a WASM helper the controller calls, instead of sending updates the validator refuses.
- **Classes.** HULL (code 3, reserved since milestone 1), TRAPPED (code 10, R1) and GROUND (code 11), assigned now so T20 and T21 can be built in parallel without a clash; codes are never renumbered. A ray whose coordinate time inside any bubble's support sphere exceeds 50 bubble-crossing times, 50 · 2(R + 4/σ), ends TRAPPED and is painted black, in the GPU integrator and the oracle: rays creeping towards a flow horizon or caught in a slow-clock core end in a few hundred steps instead of the 100,000-step cap (R1, D12 A).
- **Camera frame.** The camera stays a static observer; inside a bubble its tetrad comes from the stationarity frame, and where |β| ≥ α the scene validator rejects the camera. The site checks every edit (camera move, slider, preset) with a WASM helper before sending it; when an edit would leave the camera where no static observer exists, the camera moves in the same revision to the nearest valid point on the line away from the bubble's centre, with a short note, so the same edit always gives the same view (R14, D25 A).

### Shading (WGSL only, in the environment module)

- Sky, sun and haze: Hillaire's 2020 sky (D7 A), ported from the MIT WebGPU implementation [webgpu-sky-atmosphere](https://github.com/JolifantoBambla/webgpu-sky-atmosphere) with Epic's MIT reference [UnrealEngineSkyAtmosphere](https://github.com/sebh/UnrealEngineSkyAtmosphere) ([Hillaire 2020, doi:10.1111/cgf.14050](https://doi.org/10.1111/cgf.14050)): transmittance, multiple-scattering and sky-view lookup tables recomputed when the sun moves, aerial perspective along the segment from the camera to each hit; the time-of-day slider moves the sun; Demo 1's star sky at night.
- At a hit: albedo from the environment's material palette (playa, gravel, rock, the hangar's sand coating, plants, pewter hull), sunlight with a shadow test, sky light from the sky's irradiance; tone mapping with an exposure, built here once and reused by Demo 2.
- Secondary rays (shadows, sky light) are straight lines in T20 and T21 and labelled "lighting: flat space" in the honesty layer; geodesic shadow rays (the craft's shadow lensed by the bubble) and one geodesic reflection bounce off the hull come in T22 (D8 A). A geodesic shadow ray starts towards the sun; when it crosses a bubble its start direction is corrected with up to three secant iterations until its exit direction lies inside the solar disk (0.27° radius); the point is lit when the ray converges unblocked and shadowed when it is blocked or does not converge; only the sun's primary image is found, and the label says so (R12, D23 A).
- Anti-aliasing that refines while the camera rests (jittered samples accumulated per revision), built here and reused by Demo 2.

### What we reuse, and what we write

Every pixel is a geodesic traced in our own wgpu compute pipeline, so a raster terrain engine cannot draw the picture: a rasterised mesh shows straight-line visibility, and the rays through the bubble are bent. A three.js renderer also owns its own WebGL or WebGPU device, which cannot share textures with the `LiveView` device. Checked on 2026-10-26:

- **three.js terrain libraries** (THREE.Terrain, MIT, procedural heightmaps and texture blending for a three.js mesh; lod-terrain, CDLOD meshes): raster only and tied to three.js. Their useful part, heightmap generators, is a few hundred lines of noise we write in Rust and WGSL. Not used.
- **burisu** (Rust, wgpu and WGSL terrain generator with erosion, our stack): no licence file and rasterised; a reference to read, not a dependency.
- **Hillaire 2020 sky** (D7 A): the MIT WGSL port above, adapted to our bind groups. Considered and not chosen: Bruneton's 2017 precomputed scattering ([github.com/ebruneton/precomputed_atmospheric_scattering](https://github.com/ebruneton/precomputed_atmospheric_scattering), BSD; a GLSL port with an 8 MB 4D table) and Takram's MIT three.js port of it.
- **Already in the workspace:** `png` (decodes the 16-bit height assets in Rust, natively and in WASM, so the browser's 8-bit image decoding never touches them) and `blake3` (asset content hashes).
- **Written here:** the maximum-mip heightfield march along a chord, the hull's ray-versus-profile intersection, the plant instances, the materials. Each is small, and each has to work on the chords of a curved ray, which no library offers.

A later optimisation, not this plan: rasterise the terrain in our own pipeline for the pixels whose rays never meet a bubble (there the ray is straight and a z-buffer is exact), and trace only the bubble's screen footprint.

### Terrain data

- **Elevation (D5 C, Papoose).** USGS 3DEP elevation (public domain) around the east shore of Papoose Lake: three nested grids (R8, D19 A): 1/3 arc-second (about 10 m) over 6 km × 6 km around the doors, 1 arc-second (about 30 m) over 24 km × 24 km, and the 1 arc-second data resampled to 90 m over 80 km × 80 km out to the ranges on the horizon; the march walks the finest grid covering each point; the coarser grids are resampled from the same source and heights blend linearly across a band two coarse cells wide at each boundary, the door patch is baked on its parent's bilinear surface so its border matches exactly, each grid's pyramid bounds the blended surface, and `terrain_height` uses the same blend, so the ground has no seams and the walking camera never hops (R15, D26 A); about 2.5 MB to download and 10 MB on the GPU with the pyramids [estimated]. Both sources derive from a 1968 survey (no lidar, no 1 m data there), so the surface is smooth; near-field detail (gravel, cracks, gullies) is procedural shading only, normals and colour, so the geometry stays the elevation data and the march can never tunnel through added detail (R2, D13 B); the same 1968 photographs underlie the 1989 USGS map the documentary's team built its landscape from. A script in `scripts/` fetches and crops the tiles and writes 16-bit heightmaps with a provenance file (source tile ids, dates, crop, vertical datum); the 1989 USGS 1:24,000 "Papoose Lake" provisional quadrangle (public domain) cross-checks the shoreline and the hill.
- **Elevation (D5 C, Arizona).** Procedural, from a seed: no data, no pipeline.
- **Albedo.** Procedural from height, slope and distance to the playa, anchored to Sentinel-2 reflectance at the Papoose site (playa light buff, hill dark greyish brown) and tuned by eye against the Google Earth views and the documentary's frames; a red-brown palette for Arizona. No imagery is shipped in this plan: Google's is all rights reserved, NAIP does not cover the range, and Landsat (no restrictions) and Sentinel-2 (open, with an attribution notice) stay a later option for a draped colour map.
- **Vegetation (D6 A).** Papoose: blackbrush shrubs at LANDFIRE's cover and height, creosote and bursage on the lower fan, occasional Joshua trees; Arizona: saguaros, creosote, bursage. Procedural instances on a jittered grid, thinning towards the playa: per grid cell a hash decides whether a plant stands there, its kind, size and rotation, and the ray tests only the instances of the cells its chord crosses within the plants' height band, each a handful of signed-distance primitives (trunk and branch capsules, a spiky leaf cluster, a shrub's rounded clump, a saguaro's ribbed column and arms). Nothing is stored, so the same seed gives the same desert on every machine.
- **The doors.** One long sloped panel set into the foot of the hill, as the documentary renders it: a straight horizontal cut into the slope at the top, a narrow flat strip at ground level at the bottom, the face at the slope's own angle (Lazar; Huff's 60° as a variant), ribbed with horizontal roll-up slats in the slope's sand colour and divided by seams a few centimetres wide into nine bays, the first wider. The ribs and seams are shading detail; the cut is baked at 0.5 m into a local high-resolution patch of the height asset, so the walking camera and the GPU read the same ground (R2, D13 B). One open-door preset: the height asset marks the open bay as an opening the rays pass through, and `env_hit` adds a bounded analytic interior box behind the door plane (floor, walls, roof, lamp light); the pyramids ignore the masked cells, and the walking camera stops at the door plane (R11, D22 A). The personnel door round the corner of the ridge.

### Oracle and validation guards (premise 11, D10 A)

- The f64 Rust copy of the bubble metric exists for the SymPy referee and the WGSL probe harness (relative 1e-5 on probe rays ending SKY, local GPU test).
- The surfaces and the shading are GPU-only, like the star sky; the oracle paints its numbered grid and knows no surfaces. Milestone 3, which needs the oracle to score hull visibility, adds the hull and the ground to the oracle.
- Cheap guards: SymPy fixtures at 1e-10; a bubble with v = 0 and α₀ = 1 gives zero geodesic acceleration and the same image as no bubble (identical class map, every sRGB channel within 1/255); the support-sphere cap never lets a probe ray skip a wall (probe rays aimed through the wall agree with the oracle).
- Every PR that touches `crates/{metric,geodesic,render,scene}` regenerates `docs/validation.md` with a GPU run before CI passes (evidence fingerprint, parent design R14).

### Site

- Its own page, `site/s4.html`, a second vite entry with the live figure and the text around it, linked from the front page; the gallery (T19) lists both demos later (R5, D16 A).
- Camera: OrbitView's ground mode walks at eye height (1.7 m above the rendered ground; drag to look, keys or wheel to walk) and orbits the craft (Demo 1's controls, re-centred); presets: "Outside the hangar" (where Lazar says he stood, A10), "Under the craft looking up" (B6, B7), "Side view at 50 m", "From the ridge".
- Sliders: the five bubble dials, hover height, tilt, time of day, environment (Papoose, Arizona); presets for the bubble (Off, Hover, Travel, Time distortion) and, in T22, Lazar's configurations.
- Every slider or camera change is a new scene revision through `LiveView.update`, previewed at reduced resolution and traced in full once the reader stops, exactly as Demo 1.

### Performance

Target: the showcase criterion, interactive rates on the M5 Pro in Chrome and an estimate for an average laptop GPU. Budget per pixel: rays that miss the bubble take the flat path (a handful of steps plus one heightfield march and one shadow march); rays through the bubble integrate inside its support sphere only. The dispatch budget, which today counts right-hand-side evaluations, also counts the environment's work: every `env_hit` march has a fixed iteration cap and is charged in right-hand-side units, the shading's shadow ray, a ray's last act, is bounded by caps of its own (so a dispatch runs at most one shading past its budget), flat-space steps are capped at 2 km so one chord's march stays bounded, and a march that reaches its cap resumes on the next dispatch from the chord's last point known to be clear; the longest dispatch on grazing ground views is measured before T20 closes (R13, D24 A). The poster is the CLI's GPU column, as Demo 1's.

## Implementation Tasks

Synthesized from this plan and its eng review (2026-10-26); each task names the findings and decisions it carries. Effort ratios as in the parent design (features ~30x, tests ~50x, human ÷ CC). Each task ships as one PR, ticks its box and regenerates `docs/validation.md` with a GPU run (parent design R14). When the plan is folded into `docs/designs/warp-sim.md`, these become its T20–T22 and `python3 scripts/plan_treemap.py` regenerates the treemap.

- [x] **T20 (P1, human: ~4 weeks / CC: ~5 h)** — scene + render + web + site + scripts — Showcase Demo 6, part 1, the S4 site in flat space: the `hull` and `environment` entity kinds, the environment module (`env_hit`, `env_shade`, `env_sky`) between metric and integrator with the stars, Papoose and Arizona environments, surfaces on chords with the GROUND and HULL classes, the Sport Model hull, the Papoose elevation as three nested grids with blended seams and its fetch script and provenance, the `assets/` loading path, the nine doors baked into a 0.5 m patch with the open bay's mask and interior box, plants as hashed instances, the environment's work charged to the dispatch budget, Hillaire's sky with time of day and aerial perspective on the planet sphere, sun and sky light with straight shadow rays, materials, tone mapping, 16-sample deterministic anti-aliasing, OrbitView's ground mode with the "OrbitView for any scene" TODO, presets, the `s4.html` page with poster
  - Surfaced by: D1 A, D5 C, D6 A, D7 A, D11 B; R2 (D13 B), R3 (D14 A), R4 (D15 A), R5 (D16 A), R7 (D18 A), R8 (D19 A), R11 (D22 A), R13 (D24 A), R15 (D26 A); C2, C3; Section 2 and 4 definitions
  - Files: crates/scene/src/{model,validate}.rs, crates/render/shaders/ (new environment modules, integrator.wgsl), crates/render/src/{shader,environment,layout,job,live,present}.rs, crates/web/src/{live,jobs}.rs, crates/cli/src/ and tests/demo_posters.rs, site/s4.html, site/src/ (OrbitView ground mode, s4 page, live/view.ts), site/vite.config.ts, site/public/demo/s4/ (scene, assets, poster), scripts/ (elevation fetch), docs/validation.md
  - Verify: `env_probe` GPU tests (local) for a plane, the hull profile, a known pyramid, a seeded plant cell, grid crossings and the sky tables; CI tests for the PNG decoder and hash check, the pyramid builder and blend, `terrain_height`, the new scene kinds; Playwright: poster and "terrain missing" fallback (CI), same camera same frame and a slider change gives a new revision id (local); the longest dispatch on grazing views measured; Demo 1's regression contract (R6, D17 C); `docs/validation.md` regenerated
- [x] **T21 (P1, human: ~1.5 weeks / CC: ~1.5 h)** — metric + geodesic + render + site — Showcase Demo 6, part 2, the bubble: flat-slice ADM provider (f64 and WGSL, a branch of `metric.wgsl`) for up to eight `warp_bubble` entities, SymPy fixtures, support-sphere step caps with the wall-shell spatial cap, chord tests padded for curved steps, the TRAPPED class (code 10) in both integrators, the camera's static frame inside a bubble and edits that move an invalidated camera outwards, the five dials and the bubble presets, "preview" label
  - Surfaced by: D2 A, D3 A, D4 A, D10 A; R1 (D12 A), R9 (D20 A), R10 (D21 A), R14 (D25 A); Section 2 definitions (centre limit, metric module arrangement)
  - Files: crates/metric/src/ (flat-slice provider), crates/metric/shaders/metric.wgsl, crates/metric/tests/, referee/sympy_referee.py and fixtures, crates/geodesic/src/{lib,integrate}.rs, crates/render/shaders/integrator.wgsl, crates/render/tests/gpu.rs, crates/web/src/ (camera helper), site/src/
  - Verify: SymPy at 1e-10; contraction and centre (r → 0) unit tests; the null bubble against no bubble (identical class map, every channel within 1/255); probe harness at 1e-5 on rays through the wall; R = 40 m, wall 0.2 m, v = 2 c and α₀ = 0.02 rays end TRAPPED or SKY within 2,000 steps in both integrators; grazing curved steps in `env_probe`; Playwright (local): flow past the horizon renders black without stalling; Demo 1's regression contract (R6, D17 C); `docs/validation.md` regenerated
- [x] **T22 (P2, human: ~1.5 weeks / CC: ~1.5 h)** — metric + render + site — Showcase Demo 6, part 3, Lazar's configurations and lensed light: first Lazar's three emitter lobes, Omicron (one lobe aimed down) and Delta (three lobes focused on a point), as presets of several bubbles; geodesic shadow rays found by secant shooting at the solar disk and one geodesic reflection bounce off the hull; the heart-shaped envelope (B5) as a bubble shape; the corona as a labelled non-GR layer, off by default; the night preset with Demo 1's star sky; the page's text with every claim sourced
  - Surfaced by: D3 A (user note), D8 A, R12 (D23 A)
  - Files: crates/render/shaders/ (environment shading), crates/scene/src/model.rs (bubble shape), site/src/ (presets, page text)
  - Verify: each preset loads and renders live (Playwright, local); shadow rays converge on the solar disk for a test point next to a strong bubble and stay shadowed when blocked (`env_probe`); the corona layer is off by default and labelled; `docs/validation.md` regenerated

## Implementation notes (T20, 2026-10-26)

Where the build settled what the plan left open, or departs from it:

- **The doors' face.** In the 10 m elevation the hill's foot rises at about 13°, so a door at the slope's own angle would be a 40 m sloped panel, not the documentary's band of bays. The face is cut at 60° (Huff and Good's variant) where the hill stands about 10 m above the yard, about 40 m in from its foot, with a level yard dug in front of it out to where the ground falls below it (`render::environment::doors`). The cut lowers the ground only; the 0.5 m patch's samples lie on the near grid's sample lines, so away from the cut it is the near grid's own surface and its band has no seam.
- **The open hangar.** The opening mask is a rule, not a stored mask: with the doors open, the big bay's hangar (50 m deep, the door's height) reads as air in the ground's height test, so the march finds its floor, walls and roof where the air ends. Taking material away keeps every pyramid maximum a bound.
- **Hillaire's sky** is written from the paper ([doi:10.1111/cgf.14050](https://doi.org/10.1111/cgf.14050)) with Bruneton's table mappings, not ported from webgpu-sky-atmosphere, so no third-party code or notice is in the repository. The sky the camera sees and the haze in front of surfaces use the tables; the light the sky throws on surfaces in shadow and the exposure are still the CPU's single-scattering estimate with a fixed share of bounced light (TODO "Sky light for the S4 demo from the GPU's sky tables").
- **Anti-aliasing** traces the k-th sample through the k-th point of the R2 sequence started at the pixel's centre, the same for every pixel, and each texel shows the running mean in linear light (16-bit fractions per channel).
- **Batches with immutable parameters.** The anti-aliasing passes exposed a race in the dispatch loop: a batch's parameters and the finished counter were rewritten through the queue between batches, and on Metal the next pass sometimes read them before the write landed (whole SIMD groups averaged a sample with the wrong weight; renders differed run to run). Since T20 each batch's parameters are written once, into a buffer of their own, and the finished counter counts up across the session (a batch is done when it has grown by the batch's size, wrapping), so nothing between two batches rewrites what the GPU may still read. Demo 1's poster and the validation page's GPU evidence are unchanged by it (R6, D17 C).
- **Work caps everywhere (R13, after /ship's review).** Every march, sphere trace and plant walk stops at a cap (the ground ENV_MARCH_CAP, each plant walk PLANT_WALK_CAP, the hull 80 steps) and then reports how far the chord is known clear, so the integrator cuts the step there and resumes; none reports a miss it has not proved. The shadow ray marches its hull and ground within SHADOW_MARCH_CAP and each plant walk within SHADOW_PLANT_CAP, and counts as shadowed when one runs out; a shading, the ray's last act, is bounded by them, so a dispatch runs at most one past its budget. Plants are walked wherever the ground's march found the chord within reach of the ground, not judged from the chord's two ends, and a cell's crossing also catches a dip of the ground between its samples (the bilinear surface is a parabola along the chord). A hull hit ends the ground's march there.
- **Long steps above the ground.** `env_max_step(x, v)`: once a ray climbs above every hill, plant and the hull, nothing lies ahead in flat space, and the 2 km cap gives way to the integrator's own, so a sky ray takes about a dozen steps instead of a hundred.
- **Probes and failures under anti-aliasing.** The probe dump and the ray readback are the first sample's, through the pixels' centres where the oracle's dump puts them; a sample that fails keeps its flag colour and diagnostics whatever the other samples do.
- **Scene limits for the GPU.** A Papoose grid too small (or too coarse) for the door patch is an error at that grid, not a panic; grids are at most 2048 samples a side, an environment's origin lies 0 to 9000 m above the planet's surface, a hull within 100 km of the origin at scale 0.01 to 10, so every number the GPU packs as f32 stays finite. The CLI reads an asset only as a regular file no larger than its grid's PNG can be.
- **`env_probe`** is a set of test entry points appended to the desert's module in the render crate's GPU tests (`render::environment::probe`), as `star_cells` is for the stars; no production code exists for tests only.
- **Measured** (R13, Chrome on the M5 Pro, `site/tests/e2e/webgpu.spec.ts`): looking along the ground from the hangar yard for 3 s, the page painted every frame (longest 16.8 ms) and put 60 previews a second on a 748×421 canvas at 736×414; the 16-sample still of the poster's view takes about 0.5 s with the CLI.
- **The hull's pose.** A `hull` has a position (the centre of its lowest point), a scale in [0.01, 10] and one tilt about the x axis (`tilt_deg`, in [−90, 90], the wobble as a static angle) instead of a free orientation (`crates/scene/src/lib.rs`).
- **Left for later.** T20 shipped without the personnel door and without the terrain's cross-check against the 1989 USGS map, and the "OrbitView for any scene" TODO stays open: OrbitView gained camera models (`site/src/live/camera.ts`), which the ground mode needed, but its four items (per-scene state reset, canvas limits, a small sky sphere, a scene camera's roll) remain for the gallery (TODOS.md: "The personnel door at the S4 site", "Cross-check the Papoose terrain against the 1989 USGS map", "OrbitView for any scene").

## Implementation notes (T21, 2026-10-26 and 27)

Where the build settled what the plan left open, or departs from it. The metric part was built beside T20 (lane B), the render and site part on top of both.

- **The profile** is Alcubierre's top hat in the overflow-free form (1 + q)²/(1 + q² + e^{2σ(r−R)} + e^{−2σ(r+R)}), q = e^{−2σR}, lowered and rescaled by C = 2⁻²⁴, (top hat − C)/(1 − C), so it reaches zero at the support radius, where the top hat equals C (`metric::flat_slice`, mirrored in WGSL and SymPy). D4 A's hard cut there made every ray crossing the sphere leave with its null constraint broken by about 2C(v + |1 − α₀|), which a 2c flow amplified past the oracle's null tolerance.
- **The bubble's centre.** f′(r)/r is rewritten exactly instead of by a series below r = 10⁻³ R: with u = 2σr the difference of the top hat's exponentials over r is 4σq sinh(u)/u, summed in WGSL from its series to u⁶ below u = 0.5 (where WGSL's sinh may cancel). The WGSL probe's bound is relative 10⁻⁵ plus what f32 cannot resolve in a wall, 2σ r ε₃₂ (1 + v + |1 − α₀|), as the shader rounds the distance r to f32 (`crates/render/tests/gpu_flat_slice.rs`).
- **The scene's dials** are the entity's fields: `centre`, `radius`, `wall` (1/σ, metres), `speed`, `direction` and `clock_rate` (`scene::WarpBubble`); the validator refuses each out of range at its own field, refuses a bubble beside a black hole and more than eight, and applies the summed-lapse rule through `metric::FlatSlice::new` (the design's third named scene error, which could not fail before), holding the lapse the overlaps leave at 10⁻³ or more, the slowest clock rate, as f32 rounds a smaller one to zero (two concentric bubbles at 0.5 and 0.50000001 leave 10⁻⁸: the GPU ended rays INVALID_METRIC where the oracle traced them). Each wall must be at least `FlatSlice::thinnest_wall`, where a quarter-wall chord at light's fastest coordinate speed (at most 1 + Σ max(α₀ − 1, 0) + Σ v) takes eight GPU step floors measured in the wall's distance from the origin, |c| + R: that chord caps a step in the wall shell, the step control cuts steps well below it, and a step must move f32 coordinates that far out (Codex's case: 100 km out an f32 ulp is 7.8 mm, and a 1 mm wall around a 1 m bubble passed the first bound). Measured from 120 m on a 20 m bubble in a 100c flow, a wall where the chord takes two floors ends hundreds of rays STEP_UNDERFLOW where the oracle goes on, one where it takes eight none at the default tolerance; rays settling onto a horizon in a slow core, and tolerances near f32's resolution, can still end STEP_UNDERFLOW in thicker walls (the page's dials keep every wall at 1.1 times the bound or more; the closest, a 0.2 m wall around a 40 m bubble with a 2c flow and clocks at 3 over a craft hovering 100 m up and tilted about 80°, has a bound of 0.181 m; `site/tests/unit/revision-id.test.ts` validates every corner of the dials through the WASM build). The sky sphere must enclose every bubble's support sphere.
- **Step caps from the provider.** `MetricProvider::step_cap` (WGSL `metric_step_cap`) replaces the integrators' cap around the origin; the bubble's rule follows D20 A, with the sphere a ray heads for found on its straight line and never less than the chord's time, and a step that lands on a sphere counts as there. Beyond D20 A, inside the support sphere no step is longer than its gap to the wall shell: a ray that passes beside the shell never meets it on its line, yet the profile's tail there bends light by a few milliradians, and the GPU's long f32 steps strode over it (a ring of pixels 0.4 to 1.1 px off the oracle's).
- **The trap rule has two parts.** The time budget of D12 A catches slow-clock cores; it counts the accepted steps that start and end in a support sphere, not those that start or end there, since the step entering the sphere from a distant camera and the one leaving towards the sky can each be kilometres long (from 2.5 km the first counting trapped 2.5 % of the rays through a slow core). At a flow horizon a traced ray settles onto the horizon while its momentum grows exponentially, and overflows long before the budget (about 180 m of coordinate time against 4,080 m), so part two ends a ray TRAPPED once the frequency the slice's normal observer measures exceeds 10³ times the Killing energy the ray started with, α kᵗ > 10³ |k_t|. Both integrators take k_t at the ray's start: recomputed from an f32 state whose momentum has grown a thousandfold it is mostly rounding. The threshold is 10³, not the 10⁴ first chosen: on the GPU a ray settling onto a horizon has its steps cut by rounding in the step control as its momentum grows, and from a ratio of about 2,000 they no longer advance it (STEP_UNDERFLOW). The ratio is 1/(α + β·n̂), at most 1/(α − |β|) where a static observer exists (100 in a core with α₀ = 0.01 and no flow).
- **The GPU's own limits.** Its step floor is 64 ulps of the length unit, not of max(|τ|, L) as in the oracle (every metric so far is static, so τ is bookkeeping): the floor that grew with the time since the camera ended rays through a 0.2 m wall seen from 600 m STEP_UNDERFLOW. It also lets black-hole cameras out to 10⁶ M end no ray in a failure class; the live range keeps 3 × 10⁴ M until the error atlas measures beyond it (TODOS.md, "A GPU step floor for distant cameras"). Its drift check allows the null tolerance plus f32's rounding of g(k, k) where space flows faster than light, 64 ε₃₂ max(|β|²/α² − 1, 0) = 64 ε₃₂ max(−g_tt g^tt, 0): where space flows 100 times faster than the lapse (2c through a core whose clocks run at 0.02) that rounding alone reaches 10⁻³; in flat space and around a black hole the check is the null tolerance alone, as before. Added, not multiplied: a first version multiplied the tolerance by 1 + |β|²/α², which let a ray drift by 10 in that core and grows without bound with the flow. The ray state grew to 112 bytes for the trap clock and the start energy.
- **Surfaces on curved steps (R10).** Instead of a padded chord, a curved step is tested on as many sub-chords of its cubic Hermite interpolant as keep each within the environment's tolerance (`env_sag`, 5 mm in the desert) of the curve, by the closed-form bound M/(8n²) with M the interpolant's largest second derivative, at most 16: a step that grazes the hull's rim or a Joshua tree's trunk while its chord misses finds it (`env_probe`'s `probe_step`). A curved step cut at a surface is taken again to that fraction (six more evaluations): neither the end's momentum nor the interpolant's lies on the light cone there, by up to a percent across a wall, and the drift check ended such rays where the bubble meets the ground. A step whose momentum did not change keeps the chord cut, so Demo 1's poster, T20's and the validation page's black-hole evidence are unchanged.
- **The camera (R14).** The camera's static frame inside a bubble is the oracle's (∂_t normalised); the validator refuses a camera where |β| ≥ α. The page asks `web::static_point` with every edit: where |β| > 0.9 α the camera moves along the line away from the nearest bubble's centre (level for a walker, who then stands on the ground there) to the nearest point with |β| ≤ 0.9 α, to a millimetre (an orbiting camera then a metre above the ground at least), and a note says so; the reader's own place stays in the view, so lowering the flow brings the camera back. The helper is a function of the numbers alone (`web::camera_static_point`, which the engine offers once the renderer has loaded), not of a live view: a figure that scrolls away and back builds its start scene before its view exists, and a helper on the view left the camera in the flow, so the validator refused the restart.
- **The craft's dials (after the review, at the owner's request).** Hover 0.5 to 100 m and tilt −90° to 90°, wider than the plan's 0.5–20 m and the wobble's ±20°. The hull tilts about its belly's centre (the scene's hull position), so the page lifts that point by the tilt's drop, the hull profile's lowest ring below it (`tiltDrop`: 1.34 m at 20°, the 8.04 m radius on its side), and the hover stays the craft's lowest point; the orbit and the bubble centre on the tilted hull's middle, and a walker under it leaves by the shortest of three moves at eye height (out past the rim, sideways along the tilt's axis, or past a face). With Orbit the craft on, moving or tilting the craft leaves the camera where it stands and turns it to the craft's middle, looking up or down after it (`moveCraft`); the orbit reaches down to −89° for that, nearly under the craft, kept a metre above the ground (the origin's until the renderer knows it) and out of the hull. Min FPS starts at 30, where the M5 Pro's desert previews hold 30 a second at about 490×275 (at 60 they fell to 133×75 and reached about 50).
- **The page.** Four bubble presets: Off; Hover (R = 16 m, wall 1.5 m, 0.6c down, clocks at 0.7, the craft in a lens of dragged light); Travel (0.85c sideways, towards the west, below the 0.9 α a walker may stand in); Time distortion (no flow, clocks at 0.3, the craft magnified as by a glass sphere). The figure opens with Time distortion, whose picture reads at once; the poster is its GPU still. The wall and the clock rate are logarithmic dials; the flow's direction tilts from straight down (hovering) to sideways (travelling). A "preview" label sits beside the presets. The page names Alcubierre's paper and says what the bubble does and does not show.
- **Measured.** f64 integrator, camera 120 m away, R = 40 m, wall 0.2 m: v = 2c with α₀ = 0.02, v = 2c alone and α₀ = 0.02 alone end every ray SKY or TRAPPED within 1,543 accepted steps at the oracle's tolerances. The f32 GPU, the same bubbles from 120 m, 600 m and 2.5 km: within 973. Rays bent through walls (thin and thick, flow, slow clocks, both) leave in the oracle's exit direction to 0.011 px of start direction (the exit direction itself up to 1.7 px off where the wall guides grazing rays along itself and magnifies a hundredfold). SymPy at 120 digits for the bubbles: SymPy differentiates tanh as 1 − tanh², which cancels at 40 digits deep in a thin-walled core. Chrome on the M5 Pro: a flow of 2c through the Hover bubble renders to done in 1.3 s, 8.7 % of the picture black, the page painting every frame (longest 16.8 ms).
- **The null bubble's guard.** With v = 0 and α₀ = 1 the class map equals the scene without a bubble; 0.23 % of the pixels miss the planned 1/255 (by at most 20/255): the bubble's caps chop each straight ray into wall chords, whose positions round differently by about 10⁻⁵ m, and that tips one of a pixel's 16 samples past a plant's twigs or a shadow's edge. The test asserts the class map, 99.5 % of the pixels within 1/255 and none beyond 24/255 (`crates/cli/tests/bubble_scenes.rs`).
- **Observed, not changed.** Slow clocks make no dark core around the craft: the bubble focuses the rays entering it onto the hull at its centre, which then fills the bubble (at α₀ = 0.01 too), so Lazar's "small black disk" needs a bubble that does not hold the hull (T22's lobes). The metric part had found that at α₀ = 0.02 a core crossing takes 4,068 of the 4,080 budget, so rays crossing an empty core escape by a margin of 0.3 %; the dial keeps the design's 0.02 to 3. With the hull inside, no ray crosses the core unhindered, and the margin does not show.
- **Fixtures and tests.** `fixtures/scenes/warp-bubble.json` (a lens with flow on flat space, for the revision ids and the CLI); `crates/render/tests/gpu_flat_slice.rs` (the WGSL bubbles and horizon rule against f64, the extremes within 2,000 steps, rays through walls against the oracle), `crates/cli/tests/bubble_scenes.rs` (the null bubble, every preset-like bubble from beside and under the craft without a failure class), `env_probe`'s curved steps, the scene and page unit tests, and the WebGPU browser test of a flow past the horizon. Each GPU guard was checked by planting the fault it names.

## Implementation notes (T22, 2026-11-21)

Where the build settled what the plan left open, or departs from it.

- **Lazar's configurations** are presets of several bubbles, in a group of their own beside the bubble presets ("Lazar's amplifiers"); each lifts the craft so its lobes clear the ground. Omicron: one lobe on the craft's axis under the belly (R 2.2 m, wall 0.3 m, 0.8c down, clocks at 0.3), whose flow outruns its slowed light: a horizon, black, under the craft, Lazar's "small black disk" (B8) on his "pedestal of gravity" (C7). Delta: three lobes 120° apart on a 3.5 m ring under the belly (R 1.6 m), each flowing at one focus 8 m below them; the flow dial tilts that focus towards the west, as it tilts the single bubble's flow. The lobes ride the craft's tilt. The dials keep their meaning per lobe, on ranges of their own (`dialRanges`): a lobe is 1 to 8 m across; Delta's three may overlap, and where they do their clock deficits add, so its clocks stay between 0.67 and 1.5 and its flows below 1c, which keeps the summed lapse at 0.01 or more and the 0.2 m wall at 1.2 times the validator's bound with the craft 100 m up and tilted 90° (the dial-corner test in `site/tests/unit/revision-id.test.ts` validates every corner through the WASM build).
- **The heart (B5)** is a third Lazar preset and a bubble shape, `"shape": "heart"` (left out of the canonical form for a sphere, so every earlier revision id stands): Alcubierre's top hat of a shaped radius r_s = (1 + k) r²/(r − k z), z along −ê, k = 0.6 (`metric::HEART_DIMPLE`). Its level sets are limaçons of revolution, as wide as the sphere opposite the axis and a quarter of it on the axis, where they dimple: the field surrounds the craft and folds over its top. As r_s ≥ r it lies inside the sphere's support, so the support sphere, the lapse rule and the trap rule are the sphere's; its wall is (1 + k)/(1 − k) = 4 times as steep on the axis, so its wall-shell spheres, its chord cap and the validator's wall bound grow by that factor (and the page's heart wall starts at 0.8 m). The chord cap holds in the wall shell |r_s − R| < 4/σ alone; elsewhere inside the support sphere a step goes at most the gap to the shell, its distance in r_s over |∇r_s|'s largest value, 4.06 just off the axis (`BubbleShape::gradient_bound`): capping all the spheres hold between them took about 400 steps of 9 cm across the page's heart. SymPy checks it at 1e-10 beside a sphere (`referee/metrics/flat_slice_heart.json`), the GPU probe against f64. With slow clocks and a flow past them its whole core is a horizon; the preset gives it fast clocks (×2.5, no flow) instead, a diverging lens that shrinks the craft almost out of sight and draws the sky into the heart's outline: what Lazar's "the disc can't be seen from any vantage point" looks like in a bubble that does not cloak.
- **Lensed light (D8 A, R12 D23 A).** Where a bubble bends it (the metric's step cap is finite on its line: the desert reads only the provider interface), the shadow ray and the hull's reflection are geodesics, traced with the integrator's own Dormand-Prince step, its caps and surfaces on its sub-chords, from the static observer's frame at the point, until they leave every support sphere; beyond, they are straight. The shadow ray is aimed by Broyden's method, the secant method in two dimensions, on the exit's miss in the plane across the sun. Departure from D23 A: up to **eight** corrections, not three. On the Time distortion bubble seen from above, three left 7.5 % of the picture's shading points unconverged, wrongly in shadow, five 1.7 %, eight 0.07 % (most converge in two). Behind a strong converging bubble most of the ground has no primary image of the sun at all: the lens squeezes the sunlight through it into a narrower beam, and the ground around stands in its shadow ring, crossed by thin lit lines (the poster shows it; TODOS.md: "Lensed light's brightness and the bubbles' sky light"). The reflection is mirrored in the static frame; a straight reflected ray now also meets the surfaces within 2 km (before, the hull mirrored the sky alone), within env_hit's caps (the shadow ray's smaller ones left grazing reflections of the far ground showing sky on the poster's rim) and, when it ends a resumed shading, charged the work its marches did, so a bubble that bends nothing reflects what no bubble does (the null bubble's guard holds).
- **Resumable shading.** One lensed shading takes 150 to 600 trials, and a dispatch gives each ray 32 (R13's budget): done in one go, as first built, the page's longest frame rose from 16.8 ms to 550 ms, and with the secondary rays' trials capped to keep within a few budgets it still reached 100 to 200 ms and the lens test's points did not converge. So a camera ray that meets a surface whose shadow ray or reflection a bubble bends hands its shading to the environment (`env_shade_begin`), which keeps it in a 160-byte `Shade` per ray slot (`@group(2) @binding(8)`; a desert's batches are sized so that buffer fits one binding, `render::environment::SHADE_BYTES`) and advances it within each later dispatch's budget (`env_shade_continue`); a revision without a bubble binds a one-`Shade` stand-in instead; the ray stays ACTIVE with `STATUS_SHADING` until the colour is known. Every other surface is shaded at once, with straight secondary rays. A secondary ray's steps are judged against a tolerance of 3 × 10⁻⁴ (it needs its exit to a fraction of the sun's 0.27°) and may be four times the camera ray's cap, with its own null re-projection (1 % drift), at most 400 trials a trace: about 30 trials a trace on the lens test. Measured in Chrome on the M5 Pro: looking along the ground from the hangar yard with the Time distortion bubble, the longest frame is 16.8 ms again; a 2c flow through the Hover bubble renders to done in 1.9 s (6.9 s non-resumable).
- **The corona** is the hull's `"corona": true` (left out when off), a labelled non-GR layer: an oblate Gaussian layer of glowing air under the belly (4.2 m across, 0.45 m thick) whose light each step's chord collects in closed form (erf) and the ray carries in the two words its state had spare (`Ray.glow`, `glow_shift`; the environment interface gained `env_glow` and `env_add_glow`), the belly's skin glowing below its insulation ring, and straight light on the ground under it. The line is 450 nm (bluish purple, A5), coloured through Wyman, Sloan and Shirley's fit of the CIE observer; light from a source at rest reaches the camera shifted by g = √(−g_tt) at the source over the camera's, its radiance by g⁴, so inside the Omicron lobe's wall the glow runs through the spectrum to the red before the horizon takes it. The glow's brightest channel goes through the tone curve and the others in proportion, so an overexposed glow keeps its hue.
- **Night.** The star sky moved out of the stars environment into a piece both environments read (`sky_stars.wgsl`); the desert adds it above the horizon, dimmed by the air's transmittance, as the sun sets from 2° above to 6° below the horizon, and binds the Milky Way's density map only then (`Desert::night`). The map is filled by a small module of its own (`density_map.wgsl`), not the stars' integrator: on a cold shader cache the first night scene built that integrator and stalled the page for 617 ms. Starlight and airglow light the ground at about 10⁴ times their real strength (`sky::NIGHT_LIGHT`), the scene exposed as a long exposure would be. The time of day runs through the whole day; a Night button sets 23:00.
- **Left for later.** Sky light and the corona's light on the ground stay straight; only the sun's primary image is found, so a caustic's second image of the sun is not.

## Approach decisions (answered 2026-10-26)

The user's answers to the review's scope briefs D1–D11; the briefs are in the conversation, the scope record in the Decision ledger below.

- **D1 Order:** A. Demo 6 next, ahead of T15–T18, in three PRs (T20–T22).
- **D2 Premise 2:** A. Closed-form lobes with a fixed profile count as closed-form metrics and ship as previews under the SymPy guard.
- **D3 Bubble physics:** A. One flat-slice bubble entity with flow and clock dials; Lazar's three emitter lobes are the next improvement in line (first item of T22).
- **D4 Profile:** A. Alcubierre's tanh top hat, flat where f is below the f32 resolution. User note: the goal is a visual demo of some warp; the physics need not be right on the first try.
- **D5 Terrain:** C. Papoose's real elevation with the doors, and a procedural Arizona desert, both as environment presets now.
- **D6 Vegetation:** A. Plants as hashed procedural instances in T20.
- **D7 Sky:** A. Hillaire 2020 from the MIT WGSL port.
- **D8 Secondary rays:** A. Straight and labelled in T20–T21; geodesic shadows and the hull reflection in T22.
- **D9 Energy readout:** B. No cost readout in this demo; cost diagnostics stay in milestone 2.
- **D10 Oracle:** A. GPU-only surfaces; the oracle and probe harness cover the metric on rays ending SKY.
- **D11 Code layout:** B. An environment module between metric and integrator, `render::environment`, OrbitView's ground mode.

## Corrections to the existing research, with this plan

`docs/research/lazar-s4-optical-claims.md`: row D3 merges the 1989 "tripod legs" with the 1991 tape's and the documentary's "sits on its belly … not the stereotypical tripod legs"; split them and list the contradiction. Debriefed #83's host is Chris Ramsay, not Corbell and Knapp. The documentary is by Luigi Vendittelli and Christopher Matteau (Motivo, Prime Video, 3 April 2026).

## Not in this plan

Observation targets T1–T5 and the `fit` crate; the routing shell; timelike test particles (air parcels); scene time (lift-off, wobble, the bubble switching on; Demo 4 brings play and scrub); a black hole plus a bubble; meshes; the bubble's energy or cost readout (D9 B: milestone 2's cost diagnostics); explainer page 3.

## Open questions

- No public source confirms the site or the doors; the doors' size and slope come from Lazar and Huff (secondhand), the location from the documentary's reading of one aerial photograph. The scene's label says so.
- The time of day of the test flight Lazar describes is not stated; the presets offer morning (door face in shadow, as in the documentary's frame), afternoon, golden hour and night.
- Which shots of "S4: The Bob Lazar Story" (2026) have a known camera and witness geometry (open in the parent design); this demo's presets are the first candidates to send the documentary team (the parent's "Assignment").

## Decision ledger

### Scope record (Scope Challenge B, 2026-10-26)
feature answers: D1 A, D2 A, D3 A (user note: Lazar's three emitter lobes are the next improvement in line), D4 A (user note: the goal is a visual demo of some warp with a wow effect, the physics need not be right on the first try), D5 C, D6 A, D7 A, D8 A, D9 B, D10 A (user reply 2026-10-26, plus the general steering "this iteration is about a nice visualization demo, not to figure out real physics"); structure: D11 B (same reply); accepted scope: the plan above as amended on 2026-10-26 (Arizona environment added, energy readout removed, Hillaire's sky, the environment module arrangement, Lazar's emitter lobes first in T22); pending remedies: R1–R5 (Section 1).
Scope Challenge result: scope accepted with the user's changes (D5 C adds the Arizona environment, D9 B removes the energy readout); MODE: FULL_REVIEW.

### Scope Challenge C: findings and dispositions
- C1 [INFORMATIONAL] (confidence: 9/10) search check: an MIT WebGPU/WGSL implementation of Hillaire 2020 exists (github.com/JolifantoBambla/webgpu-sky-atmosphere) beside Epic's MIT HLSL reference. Disposition: accepted through D7 A.
- C2 [INFORMATIONAL] (confidence: 8/10) TODOS.md:385 "OrbitView for any scene (the demo gallery, T19)": per-scene state reset, canvas size limits, `limitsFor` with a small sky sphere, a scene camera's roll; the S4 scene is the second scene in OrbitView and hits them. Disposition: necessary implementation of D11 B (OrbitView's ground mode), folded into T20; the TODO moves to Completed with T20.
- C3 [INFORMATIONAL] (confidence: 9/10) prior learning evidence-fingerprint-covers-docs-in-fixtures (2026-10-20): every PR that touches `crates/{metric,geodesic,render,scene}` must regenerate `docs/validation.md` with a GPU run before CI passes. Disposition: factual process requirement, added to each task's Verify; no behavior choice.

### Section 1 (architecture): definitions recorded without a question
- (confidence: 8/10) crates/render/shaders/integrator.wgsl:972 `ray.x = render.origin;` — ray positions are absolute f32 scene coordinates. The S4 scenes put the origin on the ground under the disc, x east, y north, z up, in metres, with the terrain inside ±40 km, where f32 spacing is at most 4 mm. Necessary definition for D5 C.
- (confidence: 8/10) WebGPU core filters neither r32float (optional feature `float32-filterable`) nor offers r16unorm; r16float holds a 1,400 m height only to about 1 m. Height textures are r32float, read with `textureLoad` and a hand-written bilinear rule. Necessary implementation of D5 C.
- (confidence: 7/10) D11 B's ground mode needs the rendered ground height on the CPU: the web crate exports `terrain_height(x, y)` with the same Rust decoder and bilinear rule as the GPU, so the eye stays 1.7 m above the ground the reader sees (exact when the geometry is the height data alone, R2 B). Necessary implementation of D11 B.
- (confidence: 7/10) crates/render/shaders/integrator.wgsl:122-131 — the integrator pipeline binds 3 storage textures (`image`, `diagnostics`, `density_map_out`) of WebGPU's default 4 per stage; the environment's bind group adds sampled textures only (default limit 16), and Hillaire's lookup-table passes are separate compute pipelines. No change needed; recorded so the environment module never adds a storage texture to the integrator stage.

### R1: Rays caught at a flow horizon
Finding: A1, [CRITICAL] (confidence: 8/10), crates/render/src/job.rs:51 `max_steps: 100_000,` with docs/designs/s4-demo.md (The bubble, flow-speed row) "at v f ≥ α a horizon pair forms in the wall"; reviewer Claude (plan-eng-review Section 1).
Plan baseline: "rays caught at a flow horizon: decision R1 below" (Integrator and surfaces, Classes); originally "needs a class of its own that paints it black (eng review: reuse CAPTURED with a horizon rule, or add TRAPPED)". No approval.
Runtime evidence: no bubble metric exists yet; today a ray that never terminates runs to `max_steps` (100,000 accepted steps on the GPU, `GpuSettings::default`) and is painted magenta (integrator.wgsl:919 `case CLASS_MAX_STEPS: { return vec3f(255.0, 0.0, 255.0); }`). Behaviour near a flow horizon is unverified (no metric to probe).
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R1 termination of rays at a horizon or in a dark core | none: MAX_STEPS after 100,000 steps, magenta | coordinate time spent inside any bubble's support sphere above K = 50 crossing times (50 · 2(R + 4/σ)) ends the ray TRAPPED, a new class code 10, painted black, same rule in the oracle | the same rule ends the ray CAPTURED (code 2) | no rule; the flow dial is capped so v·f < α everywhere (no horizons form) |
| Flow dial range (D3 A) | 0–2 c | 0–2 c | 0–2 c | below the horizon, about 0–0.95 α₀ |
| Diagnostics class codes | 0–9 | 0–10 | 0–9 | 0–9 |
Question D12:
D12 — Rays caught at a flow horizon. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T21). ELI10: when space streams through the bubble faster than light can cross it, some rays traced back from the camera creep towards the bubble wall forever, and slow-clock bubbles trap rays in their dark core the same way. Today such a ray only stops after 100,000 steps and shows up magenta. Stakes if we pick wrong: every slider move into the dramatic range stalls the full image for seconds and paints magenta speckles where the black horizon should be. Recommendation: A because a time budget inside the bubble ends these rays in a few hundred steps, paints them black like a black hole's shadow, and keeps the horizons, the most striking look of the demo. Note: options differ in kind, not coverage. A) TRAPPED class (recommended): a ray whose coordinate time inside a bubble exceeds 50 bubble-crossing times, 50 · 2(R + 4/σ), ends TRAPPED (new code 10, never renumbered), black, in both integrators. Effort human ~1 day / CC ~20 min. Keeps the full flow range and makes stalled rays visible as their own class in the diagnostics. Costs one more code in the shared diagnostics contract. B) Same rule, but the ray ends CAPTURED (code 2). No new code, already black; but CAPTURED then means two different things and the diagnostics cannot tell a black hole's shadow from a bubble's trap. C) Cap the flow below the horizon. No rule at all; but the horizon pair and the dark trapped regions, the demo's wow moment, are gone. Net: one small rule and one new code buys the dramatic range without stalls.
Header: Horizon rays
Options:
A) TRAPPED class (recommended)
A ray whose coordinate time inside any bubble's support sphere exceeds 50 bubble-crossing times, 50 · 2(R + 4/σ), ends TRAPPED (code 10), painted black, in the GPU integrator and the oracle; the flow dial keeps 0–2 c; diagnostics gain one code. Effort human ~1 day / CC ~20 min.
B) Reuse CAPTURED
The same time rule ends the ray CAPTURED (code 2), painted black; no new code; CAPTURED then covers both a horizon crossing and a bubble trap.
C) Cap the flow
No termination rule; the flow dial is limited so v·f < α everywhere, so no horizon forms; slow-clock cores still need a cap on α₀.

State: approved
Actual answer: D12 A (user reply 2026-10-26: "D12: A")
Accepted scope: A ray whose coordinate time inside any bubble's support sphere exceeds 50 bubble-crossing times, 50 · 2(R + 4/σ), ends TRAPPED (new class code 10, never renumbered), painted black, in the GPU integrator and the oracle; the flow dial keeps 0–2 c; the diagnostics contract gains code 10, with its test.
History: none

### R2: Ground detail and the door cut against the height pyramid
Finding: A2, [CRITICAL] (confidence: 8/10), docs/designs/s4-demo.md (Terrain data) "the surface is smooth and the near field needs detail (how: decision R2 below)" and (The doors) "how the cut enters the height data is decision R2"; reviewer Claude.
Plan baseline: originally "Below 10 m the near field gets procedural detail: gravel and gullies on the apron, the playa's polygon cracks, the doors' cut in the slope" with "one analytic sloped plane cut into the heightfield". No approval.
Runtime evidence: no terrain code exists; the bound requirement follows from the maximum-mip method (Tevs, Ihrke, Seidel 2008): a pyramid level may skip a cell only if no surface point in it rises above the stored maximum.
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R2 near-field detail | procedural geometry on the 10 m elevation, bound unspecified | procedural geometry; every pyramid level stores the elevation maximum plus the detail's amplitude bound; the exact height function refines at the finest level | procedural shading only (normals and colour); geometry is the elevation data | none |
| R2 door cut | analytic plane cut into the heightfield, bound unspecified | analytic override, its maximum baked into the pyramid | baked at 0.5 m into a local high-resolution patch of the height asset | none; the doors are a texture on the 18° slope |
| Walking height on the CPU (definition above) | n/a | Rust mirror of elevation plus detail, with a CPU-GPU parity test | elevation and patch, bilinear, the same rule as the GPU | elevation, bilinear |
Question D13:
D13 — Ground detail and the door cut. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the real elevation data is a 10 m grid, so up close the ground is smooth and the hangar's cut into the hill is too small to show. The terrain march skips empty space using a pyramid of maximum heights; anything we add on top must be counted in that pyramid, or rays slip through it and leave holes. Stakes if we pick wrong: holes and sparkles along hilltops and the door edge, or a march slow enough to cost frame rate. Recommendation: B because shading-only detail plus a baked door patch makes holes impossible by construction, keeps the march fast and the walking height exact, and the plants already give the near ground its silhouette. Completeness: A=10/10, B=8/10, C=5/10. A) Geometric detail with a padded pyramid: gravel and gullies change the shape; every pyramid level is padded by the detail's maximum height; the door cut is an exact plane. Effort human ~3 days / CC ~45 min. Most realistic silhouettes up close, but the march takes more small steps near the ground and the walking camera needs a Rust copy of the detail function with a parity test. B) Shading-only detail and a baked door patch (recommended): gravel, cracks and gullies are in the lighting and colour, not the shape; the door cut is baked at 0.5 m into a small high-resolution patch of the height data. Effort human ~1.5 days / CC ~25 min. No hole is possible and CPU and GPU heights match exactly; near-ground silhouettes stay at 10 m smoothness except where plants stand. C) Elevation only, doors painted on the slope: smallest, but there is no visible cut and the near ground looks like a smooth model. Net: B trades close-up silhouette detail for zero holes, speed and an exact walking height.
Header: Ground detail
Options:
A) Geometric detail, padded pyramid
Procedural geometry on top of the elevation; every pyramid level stores the elevation maximum plus the detail's amplitude bound; the door cut is an analytic override with its maximum baked in; the walking camera uses a Rust mirror of elevation plus detail with a CPU-GPU parity test. Effort human ~3 days / CC ~45 min.
B) Shading detail, baked doors (recommended)
Near-field detail is procedural shading only (normals and colour); geometry is the elevation data; the door cut is baked at 0.5 m into a local high-resolution patch of the height asset; the walking camera reads elevation and patch with the GPU's bilinear rule. Effort human ~1.5 days / CC ~25 min.
C) Elevation only
No near-field detail; the doors are a texture on the natural 18° slope with no cut; the walking camera reads the elevation.

State: approved
Actual answer: D13 B (user reply 2026-10-26: "D13: B")
Accepted scope: Near-field detail is procedural shading only (normals and colour); geometry is the elevation data; the door cut is baked at 0.5 m into a local high-resolution patch of the height asset; the walking camera reads elevation and patch with the GPU's bilinear rule; geometric detail is not built.
History: none

### R3: How terrain files reach the renderer
Finding: A3, [INFORMATIONAL] (confidence: 8/10), crates/web/src/live.rs:180 `pub fn update(&mut self, scene_json: String) -> Result<String, JsValue> {` and site/vite.config.ts:12-15 (`TYPES` lists only `.json` and `.png`); reviewer Claude.
Plan baseline: Scene format: the terrain is "a heightfield asset referenced by its BLAKE3 content hash (so the revision id covers the asset)"; no loading path. No approval.
Runtime evidence: `LiveView` takes scene JSON only; the CLI reads one scene file; the poster test renders scene files from `site/public/demo`; `png` and `blake3` are workspace dependencies (Cargo.toml:39, 50; `crates/web/Cargo.toml:32` has `png`).
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R3 asset format | unspecified | 16-bit greyscale PNG named by its BLAKE3 hash in `assets/` beside the scene file, with a provenance JSON | the same | base64 inside the scene JSON |
| R3 who loads it in the browser | n/a | the page fetches (checks HTTP status and content type), passes bytes to `LiveView.start_interactive(canvas, scene, assets)`; Rust decodes with `png` and checks the hash | the web crate fetches through web-sys from a base URL | nobody; it is in the JSON |
| R3 CLI and poster test | n/a | resolve `assets/<hash>.png` relative to the scene file | the same | nothing to resolve |
| R3 failed or wrong asset | n/a | the figure keeps its poster with a "terrain missing" label; a hash mismatch is a scene error | the same, raised inside Rust | n/a |
Question D14:
D14 — How terrain files reach the renderer. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the Papoose scene needs a few megabytes of height data next to its small scene file. The scene names the file by a fingerprint of its contents, so a scene's id changes whenever the data does. Something has to fetch the file in the browser and find it on disk for the command-line renderer and the poster test. Stakes if we pick wrong: the browser and the command line load different data, a missing file shows a broken figure, or every slider move re-reads megabytes. Recommendation: A because the page already fetches the scene and poster, the Rust side already has the PNG decoder and the hash function, and the same folder rule serves the browser, the CLI and the poster test. Completeness: A=10/10, B=9/10, C=6/10. A) Page fetches, Rust checks (recommended): 16-bit PNGs named by their hash in an `assets/` folder beside the scene; the page fetches them, rejecting an HTML fallback page (the vite lesson), and hands the bytes to the live view; Rust decodes and checks the hash; the CLI and poster test use the same folder. Effort human ~1 day / CC ~20 min. B) The WASM side fetches: same files, but the Rust code learns URLs and does the network error handling, which the page does today. C) Embed the data in the scene JSON: no loader at all, but scene files become megabytes and each slider change re-parses and re-hashes them. Net: one folder convention used everywhere, with fetching left where it already lives.
Header: Asset loading
Options:
A) Page fetches, Rust checks (recommended)
16-bit greyscale PNGs named by BLAKE3 hash in `assets/` beside the scene file, with provenance JSON; the page fetches them (HTTP status and content type checked) and passes bytes to `LiveView.start_interactive(canvas, scene, assets)`; Rust decodes with `png` and checks the hash; the CLI and the poster test resolve the same folder relative to the scene file; a missing asset keeps the poster with a "terrain missing" label, a mismatch is a scene error. Effort human ~1 day / CC ~20 min.
B) WASM fetches
The same files and folder; the web crate fetches them itself through web-sys from a base URL and raises fetch errors from Rust.
C) Embed in the JSON
The height data is base64 inside the scene file; no loader; scene files grow to megabytes and each edit re-parses and re-hashes them.

State: approved
Actual answer: D14 A (user reply 2026-10-26: "D14: A")
Accepted scope: 16-bit greyscale PNGs named by BLAKE3 hash in `assets/` beside the scene file, with provenance JSON; the page fetches them (HTTP status and content type checked) and passes bytes to `LiveView.start_interactive(canvas, scene, assets)`; Rust decodes with `png` and checks the hash; the CLI and the poster test resolve the same folder relative to the scene file; a missing asset keeps the poster with a "terrain missing" label, a mismatch is a scene error.
History: none

### R4: Where the environment and the sun live in the scene file
Finding: A4, [INFORMATIONAL] (confidence: 8/10), crates/scene/src/model.rs:5-7 "Every field is part of the canonical form, so adding one changes the id of every scene and needs a schema version bump"; reviewer Claude.
Plan baseline: originally "Sun and time of day need a field the schema does not have (`sky.sun` or a `daylight` pattern with parameters): either a schema version 2 or a `sun` entity (eng review)"; Scene format now defers to R4. No approval.
Runtime evidence: `SCHEMA_VERSION` is 1 (model.rs:16); entities are a tagged enum (`#[serde(tag = "kind")]`), and model.rs:7-11 allows new values of an existing field before the format's first release.
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R4 where site, terrain, sun and door state live | nowhere | one new entity kind `environment` (site `papoose` or `arizona`, terrain asset hash and placement or a seed, sun elevation and azimuth, door state), at most one per scene, schema version 1 | a top-level `environment` object, schema version 2 | `sky.pattern: "daylight"` with a `sky.sun` field for the sun and an `environment` entity for the ground, schema version 2 |
| Existing fixtures' revision ids | unchanged | unchanged | all change; fixtures, `revision-ids.json` and the validation page regenerate | all change |
Question D15:
D15 — Where the environment and the sun go in the scene file. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the scene file has a fixed shape, and adding a new top-level field changes every scene's id and forces a version bump. Adding a new kind of entity does not. The desert, its terrain file, the sun and the door state need a home. Stakes if we pick wrong: either a pre-release version bump that rewrites every fixture and the evidence page, or an entity list holding something that is not a body. Recommendation: A because one `environment` entity needs no version bump and no id churn, and the format is not released yet. Note: options differ in kind, not coverage. A) An `environment` entity (recommended): site, terrain file or seed, sun angles and door state in one entity, at most one per scene, schema 1. Effort human ~0.5 day / CC ~10 min. Every existing scene keeps its id; the cost is that "entities" now holds a setting as well as bodies. B) Schema 2 with a top-level `environment`: the cleanest shape, but every fixture's id changes, and the revision-id fixtures, the WASM parity test and the validation page are regenerated in T20. C) Sun in `sky`, ground as an entity: splits one thing across two places and still needs schema 2. Net: no id churn now against a slightly impure entity list.
Header: Schema placement
Options:
A) Environment entity (recommended)
A new entity kind `environment` holds the site (`papoose` or `arizona`), the terrain asset hash and placement or a seed, the sun's elevation and azimuth, and the door state; at most one per scene; schema version 1; existing ids unchanged. Effort human ~0.5 day / CC ~10 min.
B) Schema 2, top-level object
A top-level `environment` object with the sun inside it; `SCHEMA_VERSION` becomes 2; every fixture's id changes and the revision-id fixtures, WASM parity test and validation page are regenerated.
C) Sun in sky, ground entity
`sky.pattern: "daylight"` with a `sky.sun` field, plus an `environment` entity for the ground; schema version 2 with the same regeneration as B.

State: approved
Actual answer: D15 A (user reply 2026-10-26: "D15: A")
Accepted scope: A new entity kind `environment` holds the site (`papoose` or `arizona`), the terrain asset hash and placement or a seed, the sun's elevation and azimuth, and the door state; at most one per scene; schema version 1; existing ids unchanged.
History: none

### R5: Where the S4 figure lives on the site
Finding: A5, [INFORMATIONAL] (confidence: 6/10), site/vite.config.ts:62-66 (one `index.html` entry, `publicDir: '../docs/validation'`) and docs/designs/s4-demo.md (Site) "Where the figure lives: decision R5 below"; reviewer Claude.
Plan baseline: originally "Its own page (`/s4/`) ... the front page links to it until the gallery (T19) lists every demo (eng review: own page or a second figure on the front page)". No approval.
Runtime evidence: the site builds one page (`site/index.html`, `site/src/main.tsx`); one live canvas at a time per page (`site/src/live/slot.ts`).
Comparison grid:
| Choice | Current | A | B |
|---|---|---|---|
| R5 page for Demo 6 | none | its own page `s4.html` (vite multi-page input), linked from the front page; the gallery (T19) later lists both demos | a second live figure on the front page below Demo 1 |
Question D16:
D16 — Own page or a second figure. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the site is one page today, with Demo 1's black hole on top. The S4 scene can get its own page with its own story, or sit below the black hole. Only one figure renders live at a time, so a second figure on the same page waits until you scroll to it. Stakes if we pick wrong: a host opens the link and lands on a black hole instead of the desert, or the site grows a page the gallery later replaces. Recommendation: A because a host should open one URL and land on the desert, with the story around it, and the gallery links both pages later. Note: options differ in kind, not coverage. A) Its own page (recommended): `s4.html`, a second vite entry, linked from the front page. Effort human ~0.5 day / CC ~10 min. A direct link for hosts and the documentary team, and room for the sourced text. B) Below Demo 1: no build change, but the S4 scene is a scroll away and shares the page's single live slot with the black hole. Net: a shareable desert URL against one less page.
Header: Demo page
Options:
A) Own page (recommended)
`site/s4.html` as a second vite entry with its own live figure and text, linked from the front page; the gallery (T19) lists both demos later. Effort human ~0.5 day / CC ~10 min.
B) Second figure on the front page
The S4 figure sits below Demo 1 on `index.html`; no build change; the two figures share the page's single live slot.

State: approved
Actual answer: D16 A (user reply 2026-10-26: "D16: A")
Accepted scope: `site/s4.html` as a second vite entry with its own live figure and text, linked from the front page; the gallery (T19) lists both demos later.
History: none

### Section 2 (code quality): definitions recorded without a question
- (confidence: 7/10) Metric module arrangement. The flat-slice provider extends `crates/metric/shaders/metric.wgsl` with a branch that sums over the `warp_bubble` entities in the parameter buffer (Minkowski is the case with none), rather than a second metric module. Necessary consistency with the parent design (`docs/designs/warp-sim.md`, metric-compiler bullet: "Composed scenes with N entities are evaluated in WGSL by a loop over a parameter buffer with a fixed maximum entity count, not one shader per entity count"). A bubble and a black hole in one scene stay out of scope.
- (confidence: 8/10) The bubble's centre. ∇f = f′(r) x/r is 0/0 at r = 0, and the hull sits at the bubble's centre, so rays through it are common. Both copies evaluate f′(r)/r through its finite limit (a short series below r = 1e-3 · R), and a unit test checks finiteness and continuity there.
- (confidence: 7/10) Terrain on Hillaire's planet. D7 A's sky models the ground as a sphere of radius 6,360 km. The terrain heights sit on that sphere (a drop of d²/2R, 125 m at 40 km), and a ray leaving the elevation model's extent below the horizon hits the sphere with the far-field palette, so no below-horizon ray reaches the sky and the horizon matches the sky tables. Necessary implementation of D7 A.
- (confidence: 7/10) crates/scene/src/model.rs:43-50 `Scene::black_hole()` maps every entity through a one-arm `match`; with new kinds it filters instead. Part of the scene change.
- (confidence: 7/10) Camera limit without refused updates. `LiveView.update` keeps the shown revision when a scene fails validation (crates/web/src/live.rs, module comment), and TODOS.md:409 "Roll back a refused update that waited for a start" is still open; so the ground-mode controller asks a WASM helper whether a static observer exists at the next position and stops there with a short note, instead of sending a scene the validator refuses.
- (confidence: 7/10) Diagrams that change with the code: the termination diagram in `crates/geodesic/src/lib.rs` (lines 27-37) gains GROUND and TRAPPED; the header comments of `integrator.wgsl` (step cap, budget) describe the per-entity caps; `shader.rs`'s module comment describes the three-piece assembly.

### Section 3 (tests): coverage diagram
Framework: AGENTS.md "Testing" (cargo test, `WARP_GPU_TESTS=1` local GPU tests, SymPy referee, vitest, Playwright with WebGPU cases local). Existing tests read for this map: crates/cli/tests/demo_posters.rs, crates/render/tests/gpu.rs, crates/render/tests/shader.rs, crates/metric/tests/{contraction,sympy_referee,wgsl_interface}.rs, crates/geodesic/tests/{integrate,dop853_referee}.rs, crates/scene/tests/{parse,canonical,revision,validate}.rs, crates/web/tests/{demo_files,revision_id}.rs, site/tests/e2e/{webgpu,fallback}.spec.ts.

```text
CODE PATHS                                                   USER FLOWS
[+] scene: warp_bubble, hull, environment                    [+] s4.html
  ├── parse/canonical/id for the new kinds   [GAP] extend      ├── poster first, then live          [GAP] [→E2E] CI (poster), local (live)
  │     tests/{parse,canonical,revision}.rs tables             ├── preset "Under the craft"         [GAP] [→E2E] local
  ├── environment: one per scene, site fields  [GAP]           ├── flow past the horizon: black,    [GAP] [→E2E] local
  ├── bubble ranges, |ê| = 1, summed lapse > 0 [GAP]           │     no stall, page responsive
  └── camera where |β| ≥ α refused            [GAP]            ├── Papoose ↔ Arizona               [GAP] [→E2E] local
[+] metric: flat-slice provider (f64)                          ├── time of day                      [GAP] [→E2E] local
  ├── vs SymPy, 4 fixtures                    [GAP] extend      ├── same camera and sliders,         [GAP] [→E2E] local, extends
  ├── acceleration = contraction              [GAP] extend      │     same frame                           Demo 1's case
  ├── centre r → 0 finite and continuous      [GAP]            └── terrain asset missing: poster    [GAP] [→E2E] CI (fallback)
  ├── null bubble: zero acceleration          [GAP]                  and "terrain missing"
  └── WGSL parameter layout for bubbles       [GAP] extend wgsl_interface.rs
[+] geodesic + render integrators
  ├── step cap never skips a wall             [GAP] probe rays through the wall vs the oracle
  ├── TRAPPED after 50 crossing times         [GAP] both integrators
  ├── GROUND, HULL, TRAPPED in diagnostics    [GAP] extend gpu.rs class table
  ├── WGSL bubble vs f64 on probe rays, 1e-5  [GAP] extend gpu.rs probe harness
  └── black-hole scenes unchanged             [★★★ TESTED] demo_posters.rs (bytes), validation page; contract: R6
[+] environment module (WGSL)
  ├── stars = today's Demo 1 sky              [★★★ TESTED] demo_posters.rs; contract: R6
  ├── env_hit: chord vs hull profile          [GAP] how: R7
  ├── env_hit: chord vs height pyramid        [GAP] how: R7
  ├── env_hit: plants on the hashed grid      [GAP] how: R7
  ├── Hillaire tables: finite, follow the sun [GAP] how: R7
  └── anti-aliasing: N samples, same bytes    [GAP] extend demo_posters.rs + Playwright same-frame
[+] terrain assets (Rust, CI)
  ├── 16-bit PNG decode, hash check, mismatch [GAP]
  ├── pyramid build: every level ≥ children   [GAP]
  ├── terrain_height == GPU bilinear          [GAP] local GPU parity
  └── fetch script provenance file            [GAP] provenance JSON matches the committed asset's hash (CI)
[+] site
  ├── asset fetch: status, content type       [GAP] vitest (engine)
  ├── ground mode: eye 1.7 m above terrain,   [GAP] vitest (view.ts)
  │     stops at the static-observer boundary
  └── slider → new revision id                [GAP] vitest + Playwright local

COVERAGE: 2/34 paths protected today (both by the Demo 1 regression contract) | GAPS: 32 (7 E2E)
Legend: ★★★ behaviour + edge + error | [GAP] no test yet | [→E2E] integration test
```

Required proof recorded without a question (it makes an approved guard precise): the null-bubble guard passes when the class map equals the no-bubble image's and every sRGB channel is within 1/255; anti-aliasing is deterministic: "done" is 16 samples, the jitter hashed from the pixel and the sample index, the same for the live canvas, the CLI and the posters.

### R6: Regression contract for Demo 1 and the validation evidence
Finding: T1, [CRITICAL] (confidence: 8/10), crates/cli/tests/demo_posters.rs:1-4 "tracing each demo scene as `warp-sim render` does gives its poster's pixels, byte for byte, on the adapter the poster records" with the plan's D11 B move of the star sky and shading into a stars environment and the integrator's per-entity step caps; reviewer Claude (Section 3, IRON RULE).
Plan baseline: no regression contract stated; the plan changes `integrator.wgsl`, `shader.rs` and the pipeline assembly that Demo 1 and the validation page run on. No approval.
Runtime evidence: demo_posters.rs asserts byte equality with Demo 1's poster on the recording adapter; docs/validation.md's GPU column, probe values and error-atlas rows are stamped with the evidence fingerprint and regenerated on any change to the render crates (parent design, decisions R10 and R14).
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R6 Demo 1 poster after T20 and T21 | byte-equal to the committed poster (demo_posters.rs) | byte-equal, unchanged poster | within the acceptance line (0.5 px, same class map); posters re-rendered | byte-equal expected; a changed byte is allowed only with an identical class map and displacement at most 0.05 px against the old image, recorded in the PR, then posters re-rendered |
| R6 validation page GPU images, probe values, atlas rows | regenerated on every render change, compared by eye | byte-equal and value-equal before and after | within the acceptance line | as C above, plus probe values within 1e-6 relative |
| R6 intentional changes to black-hole scenes | n/a | none | none | none |
Question D17:
D17 — Regression contract for Demo 1 and the evidence page. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20, T21). ELI10: this plan rebuilds the shader that draws Demo 1's black hole: the star sky moves into the new environment piece, and the step-length rules gain bubble limits. None of that should change a single black-hole pixel. We need a written test of "nothing changed" before the refactor starts. Stakes if we pick wrong: a too-loose contract lets a real regression in the black hole slip through; a too-strict one fails on harmless compiler reordering and blocks the PR. Recommendation: C because it expects identical bytes and still has a precise, recorded escape for compiler-only noise that cannot hide a real change. Completeness: A=9/10, B=7/10, C=10/10. A) Byte-identical: Demo 1's poster and the evidence page's GPU images, probe values and atlas rows stay exactly the same; any changed byte fails. Simple and strict, but a moved function the Metal compiler optimises differently can fail it with no real change. B) Within the acceptance line: images may change within 0.5 px with the same class map, and posters are re-rendered. Tolerant, but it would let a real step-length bug for black holes pass unnoticed. C) Byte-identical expected, a narrow recorded escape (recommended): a changed byte is accepted only with an identical class map, at most 0.05 px displacement and probe values within 1e-6, all recorded in the PR, then the posters are re-rendered. Effort human ~0.5 day / CC ~10 min on top of the existing tests. Net: C keeps the strictness of A without letting compiler noise block a PR.
Header: Demo 1 regression
Options:
A) Byte-identical
Demo 1's poster, the validation page's GPU images, probe values and error-atlas rows are unchanged byte for byte and value for value after T20 and T21; any difference fails; intentional changes: none.
B) Within the acceptance line
Demo 1 and the validation page's GPU images may change within the 0.5 px acceptance line with an identical class map; posters and evidence are re-rendered; intentional changes: none.
C) Bytes expected, recorded escape (recommended)
Byte equality is expected; a changed byte is accepted only with an identical class map, displacement at most 0.05 px against the old image and probe values within 1e-6 relative, recorded in the PR, after which posters and evidence are re-rendered; intentional changes: none. Effort human ~0.5 day / CC ~10 min.

State: approved
Actual answer: D17 C (user reply 2026-10-26: "D17: C")
Accepted scope: Byte equality is expected for Demo 1's poster and the validation page's GPU images, probe values and error-atlas rows after T20 and T21; a changed byte is accepted only with an identical class map, displacement at most 0.05 px against the old image and probe values within 1e-6 relative, recorded in the PR, after which posters and evidence are re-rendered; intentional changes to black-hole scenes: none.
History: none

### R7: How the environment's WGSL code is tested
Finding: T2, [INFORMATIONAL] (confidence: 7/10), docs/designs/s4-demo.md (Tasks, T20 Verify) "chord-versus-heightfield and chord-versus-hull intersection tests (CPU mirror of the WGSL)" with D10 A (the oracle knows no surfaces); reviewer Claude (Section 3).
Plan baseline: a CPU mirror of the WGSL intersection code, tested in CI. No approval of the method.
Runtime evidence: the metric's WGSL is tested by a GPU probe harness, `crates/render/shaders/probe.wgsl` with `crates/render/tests/gpu.rs` (local only, decision D7 B), against the f64 Rust copy; with D10 A no production Rust code intersects surfaces, so a CPU mirror would exist only for tests.
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R7 where env_hit, plants and the sky tables are tested | not planned beyond a CPU mirror | a GPU probe entry point (`env_probe`, like `probe_metric`) runs env_hit on given chords; local GPU tests against analytic answers (a plane, the hull profile, a known pyramid, a seeded plant cell, sky finite and following the sun) | a Rust mirror of env_hit tested in CI, plus a local GPU parity test against it | only through images: posters and Playwright frames |
| R7 CI coverage of Rust production code (decoder, pyramid, terrain_height, validation) | planned | CI unit tests | CI unit tests | CI unit tests |
| R7 test-only production code | none | one WGSL entry point, like `probe_metric` | a Rust copy of the WGSL intersection code | none |
Question D18:
D18 — How the environment's GPU code is tested. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the ground, hull and plant hit tests and the sky live only in GPU code. The plan proposed a CPU copy of them, just for tests, but nothing else on the CPU uses that code, so the copy could drift from the real one. The metric already has a better pattern: a small GPU entry point that runs the real code on chosen inputs, checked in local GPU tests. Stakes if we pick wrong: tests that pass against a copy while the real shader is wrong, or no direct tests of hit points at all. Recommendation: A because it tests the code that actually runs, follows the metric's proven probe pattern, and keeps CI for the Rust code that production uses. Completeness: A=9/10, B=8/10, C=5/10. A) GPU probe entry point (recommended): `env_probe` runs env_hit on given chords; local GPU tests compare with exact answers; CI tests cover the decoder, the pyramid, terrain height and validation. Effort human ~2 days / CC ~30 min. Hit tests stay out of CI, as all GPU tests do today. B) Rust mirror plus parity: CI catches logic bugs in the mirror, and a local test checks the WGSL against it; it doubles the code to keep in step. C) Images only: no extra code, but a wrong hit point shows up only as an odd picture. Net: test the real shader locally, in the pattern the metric already uses.
Header: Environment tests
Options:
A) GPU probe entry point (recommended)
An `env_probe` compute entry point runs env_hit on given chords; local GPU tests (`WARP_GPU_TESTS=1`) compare with analytic answers for a plane, the hull profile, a known height pyramid and a seeded plant cell, and check the sky tables are finite and follow the sun; CI unit tests cover the PNG decoder, the pyramid builder, `terrain_height` and validation. Effort human ~2 days / CC ~30 min.
B) Rust mirror plus parity
A Rust copy of env_hit with CI unit tests, and a local GPU test that the WGSL matches the copy on random chords; CI tests for the decoder, pyramid, `terrain_height` and validation as in A.
C) Images only
No hit-point tests; the environment is covered by the posters and Playwright frames; CI tests for the Rust production code as in A.

State: approved
Actual answer: D18 A (user reply 2026-10-26: "D18: A")
Accepted scope: An `env_probe` compute entry point runs env_hit on given chords; local GPU tests (`WARP_GPU_TESTS=1`) compare with analytic answers for a plane, the hull profile, a known height pyramid and a seeded plant cell, and check the sky tables are finite and follow the sun; CI unit tests cover the PNG decoder, the pyramid builder, `terrain_height` and validation; no Rust mirror of env_hit.
History: none

Test plan artifact: `~/.gstack/projects/ungerik-warp-sim/erik-ungerik-bob-lazar-s4-plan-eng-review-test-plan-20261026-113838.md` (for `/qa` and `/qa-only`).

### Section 4 (performance): definitions recorded without a question
- (confidence: 7/10) TRAPPED without a larger ray. A ray is 96 bytes (`Ray` in integrator.wgsl:59-84, mirrored by `render::layout::GpuRay`), and a batch of 2^20 rays already takes about 100 MB. Instead of a new "time inside" field, the trap test compares the elapsed coordinate time |τ| with the ray's flat approach time to the bubble's support sphere (the straight-line distance from the camera, exact because space outside the sphere is flat) plus the 50-crossing budget. That equals R1's rule for a ray that enters one bubble once; a ray that leaves and re-enters also counts the flat stretch between visits, which can only end it earlier. Implementation of R1 (D12 A); the ray stays 96 bytes.
- (confidence: 6/10) Plants are geometry within 2 km of the camera, tested only while the chord runs inside the environment's plant band above the ground (blackbrush 0.4 m, Joshua trees about 5 m, saguaros about 12 m); beyond 2 km a density-weighted albedo term stands in for them.
- (confidence: 7/10) Hillaire's tables are recomputed only when the sun or the atmosphere changes (a revision with another sun), not per frame. The paper reports well under a millisecond for them on current GPUs [estimated: not measured here].
- (confidence: 6/10) Anti-aliasing samples 2 to 16 run only while the camera rests, after the first full image, on the existing session machinery; a camera or slider change cancels them like the rays in flight.
- (confidence: 7/10) Measurement, not a new gate (premise 11). T20 and T21 measure previews per second, the preview's share of the canvas and the longest frame on the M5 Pro with Demo 1's harness (`site/tests/e2e/webgpu.spec.ts`, "the page stays responsive while the reader drags") and scale to an average laptop GPU with the compute benchmark, as the showcase criterion says; the numbers go into the PR and the page. Baseline [measured: TODOS.md, Completed, T14]: Demo 1 kept 59 to 60 previews a second at about four fifths of a 1496 × 842 canvas.

### R8: Terrain resolution and download size
Finding: P1, [INFORMATIONAL] (confidence: 7/10), docs/designs/s4-demo.md (Terrain data) "1/3 arc-second (about 10 m) for a near field of about 6 km × 6 km around the doors, 1 arc-second (about 30 m) out to the ranges on the horizon, about 40 km"; reviewer Claude (Section 4).
Plan baseline: near field 10 m over 6 km × 6 km; far field 30 m out to about 40 km (an 80 km square); the doors' 0.5 m patch (R2). No approval of the far field's resolution.
Runtime evidence: none (no terrain code); sizes [estimated]: 30 m over 80 km is 2,667² samples, 28 MB as r32float and about 38 MB with the pyramid, about 14 MB raw as 16-bit and roughly 8–10 MB as PNG. The page loads all of it before the figure goes live.
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R8 near field | 10 m over 6 km × 6 km | the same | the same | the same |
| R8 mid field | none | 30 m over 24 km × 24 km | none | none |
| R8 far field | 30 m over 80 km × 80 km | 90 m over 80 km × 80 km | 30 m over 80 km × 80 km | 30 m over 40 km × 40 km; beyond it the planet sphere |
| R8 GPU memory with pyramids [estimated] | about 40 MB | about 10 MB | about 40 MB | about 10 MB |
| R8 download [estimated] | about 9 MB | about 2.5 MB | about 9 MB | about 2.5 MB |
| R8 march | one fine grid plus the near field | three nested grids, the finest covering each point | one fine grid plus the near field | one fine grid plus the near field |
Question D19:
D19 — Terrain resolution and download size. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the plan loads the whole 80 km landscape at 30 m spacing. That is about 9 MB to download and 40 MB of graphics memory before the figure can go live, most of it for mountains so far away that a 90 m grid looks the same through the haze. Stakes if we pick wrong: a host on hotel Wi-Fi waits for megabytes of distant hills, or the horizon looks flat. Recommendation: A because three nested grids keep the near hills sharp and the horizon real at about a quarter of the download and memory. Completeness: A=10/10, B=9/10, C=7/10. A) Three nested grids (recommended): 10 m near the doors, 30 m out to 12 km, 90 m out to 40 km. About 2.5 MB to download and 10 MB on the GPU. Effort human ~1 day / CC ~20 min more in the terrain march, which switches grids at their edges. B) As planned: one 30 m far grid. Simplest march, but about 9 MB to download and 40 MB of memory. C) 30 m out to 20 km only, the planet sphere beyond: small and simple, but the Pintwater Range and other far ridges vanish from the horizon. Net: a slightly smarter march buys a fast page load with the real horizon.
Header: Terrain size
Options:
A) Three nested grids (recommended)
Near field 10 m over 6 km × 6 km, mid field 30 m over 24 km × 24 km, far field 90 m over 80 km × 80 km, plus the 0.5 m door patch; the march walks the finest grid covering each point; about 2.5 MB download and 10 MB GPU memory [estimated]. Effort human ~1 day / CC ~20 min.
B) One 30 m far grid
Near field 10 m over 6 km × 6 km and far field 30 m over 80 km × 80 km, plus the door patch, as planned; about 9 MB download and 40 MB GPU memory [estimated].
C) 30 m out to 20 km
Near field 10 m over 6 km × 6 km and a 30 m field over 40 km × 40 km, plus the door patch; beyond it the planet sphere with the far-field palette; ridges past 20 km are missing; about 2.5 MB download and 10 MB GPU memory [estimated].

State: approved
Actual answer: D19 A (user reply 2026-10-26: "D19: A")
Accepted scope: Near field 10 m over 6 km × 6 km, mid field 30 m over 24 km × 24 km, far field 90 m over 80 km × 80 km, plus the 0.5 m door patch; the march walks the finest grid covering each point; about 2.5 MB download and 10 MB GPU memory [estimated].
History: none

### Outside voice (Codex, gpt-6-astra, plan-review, 2026-10-26): completed, 7 findings
Full output shown to the user in the review conversation; each finding is a record below (R9–R15), reviewer Codex.

### R9: The step cap inside the bubble and the TRAPPED budget
Finding: O1, High (Codex), [CRITICAL] (confidence: 8/10), docs/designs/s4-demo.md (Integrator and surfaces) "inside it at most a fraction of the wall 1/σ"; with R = 40 m and a 0.2 m wall, a wall-fraction cap applied to Δt across the whole support sphere needs 20,400 to 204,000 steps per crossing, beyond the 100,000-step cap before TRAPPED's 50-crossing budget is spent.
Plan baseline: the wall cap applies everywhere inside the support sphere; TRAPPED approved as R1 (D12 A).
Runtime evidence: the integrator steps in coordinate time (integrator.wgsl:1056 `let h_try = min(abs(ray.h), step_cap(r0)) * direction;`); no bubble metric exists to measure step counts.
Comparison grid:
| Choice | Current | A | B | C | D |
|---|---|---|---|---|---|
| R9 where the wall cap applies and in what unit | everywhere inside the support sphere, as a coordinate-time step | only in the wall shell, abs(r − R) < 4/σ, as a spatial chord length of at most 0.25/σ converted to Δt with the ray's coordinate speed; elsewhere inside the sphere steps reach to the shell | unchanged | unchanged until a bounded investigation (one afternoon, step counts on the extremes) reports | unchanged, the row stays open |
| R9 proof | none | a test: R = 40 m, wall 0.2 m, v = 2 c and α₀ = 0.02 rays end TRAPPED or SKY within 2,000 accepted steps, in both integrators | none | pending | none |
| R1 TRAPPED rule (approved, D12 A) | approved | unchanged | unchanged | unchanged | unchanged |
Question D20:
D20 — The step cap inside the bubble. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T21). ELI10: inside the bubble the plan forces tiny steps everywhere, sized to the wall. A 40 m bubble with a 0.2 m wall then needs tens of thousands of steps to cross, more than the step limit, so TRAPPED's time budget is never reached and the stall D12 fixed comes back. The wall only needs small steps where the wall actually is, and near a horizon a spatial step limit lets time race ahead, which ends trapped rays fast. Stakes if we pick wrong: thin-wall or large bubbles stall and show magenta again. Recommendation: A because limiting small steps to the wall shell, measured in space, keeps crossings to a few hundred steps and makes TRAPPED fire quickly. Completeness: A=10/10, B=4/10; C and D postpone the choice. A) Apply (recommended): small steps only in the wall shell, as a spatial length converted to time; a test proves the extremes end within 2,000 steps. Effort human ~0.5 day / CC ~15 min. B) Keep: the cap stays everywhere inside the bubble, in time; thin walls stall. C) Investigate first: measure step counts on the extremes once the metric exists, then decide. D) Defer this change only; the row stays open. Net: put the small steps where the wall is.
Header: Wall step cap
Options:
A) Apply this change (recommended)
The wall cap applies only in the wall shell, abs(r − R) < 4/σ, as a spatial chord length of at most 0.25/σ converted to Δt with the ray's coordinate speed; elsewhere inside the support sphere steps may reach the shell; a test in both integrators shows R = 40 m, wall 0.2 m, v = 2 c and α₀ = 0.02 rays ending TRAPPED or SKY within 2,000 accepted steps. Effort human ~0.5 day / CC ~15 min.
B) Keep this row's current value
The wall-fraction cap applies everywhere inside the support sphere as a coordinate-time step; no step-count test.
C) Investigate before choosing
Measure accepted-step counts for the extreme dials once the flat-slice metric runs (bounded to one afternoon), then return to this row; nothing changes meanwhile.
D) Defer this proposed change only
The proposal stays unresolved and the plan keeps its current cap; other rows are unchanged.

State: approved
Actual answer: D20 A (user reply 2026-10-26: "D20: A")
Accepted scope: The wall cap applies only in the wall shell, abs(r − R) < 4/σ, as a spatial chord length of at most 0.25/σ converted to Δt with the ray's coordinate speed; elsewhere inside the support sphere steps may reach the shell; a test in both integrators shows R = 40 m, wall 0.2 m, v = 2 c and α₀ = 0.02 rays ending TRAPPED or SKY within 2,000 accepted steps. Effort human ~0.5 day / CC ~15 min.
History: none

### R10: Surfaces on curved steps
Finding: O2, High (Codex), [CRITICAL] (confidence: 7/10), docs/designs/s4-demo.md (Integrator and surfaces) "the hit point is refined on the interpolant": a curved step can graze the hull or a branch while its straight chord misses, and refining only chord hits never finds that surface; a wall-based cap gives no pixel bound across distances and resolutions.
Plan baseline: surfaces tested on each step's chord; hits refined on the Hermite interpolant.
Runtime evidence: none (no surface code); the integrator already builds a Hermite interpolant per step for the sky crossing (integrator.wgsl:326 `fn hermite_at`).
Comparison grid:
| Choice | Current | A | B | C | D |
|---|---|---|---|---|---|
| R10 surface test on a curved step | the chord only | the chord inflated by a closed-form bound on the Hermite cubic's distance from it (zero in flat space), candidates refined on the interpolant | the chord only | unchanged until investigated | unchanged, row open |
| R10 proof | none | env_probe grazing cases: curved steps that touch the hull rim and a plant while their chords miss | none | pending | none |
Question D21:
D21 — Surfaces on curved steps. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T21). ELI10: inside the bubble a ray bends, but the hit test checks the straight line between two steps. A bent ray can just touch the hull's rim or a branch while the straight line misses, so the picture loses thin parts exactly where the bubble bends light. Padding the test by how far the curve can stray from the line catches those, and costs nothing in flat space where the curve is the line. Stakes if we pick wrong: flickering rims and missing branches in the most interesting part of the picture. Recommendation: A because a padded test with refinement finds every grazing hit and is free for straight rays. Completeness: A=10/10, B=6/10; C and D postpone the choice. A) Apply (recommended): pad the straight-line test by the curve's maximum distance from it, then refine on the curve; add grazing cases to env_probe. Effort human ~1 day / CC ~25 min. B) Keep: straight-line test only. C) Investigate first. D) Defer this change only. Net: a padded test keeps thin things visible where light bends.
Header: Curved-step hits
Options:
A) Apply this change (recommended)
Each step's chord is inflated by a closed-form bound on its Hermite cubic's distance from it (zero in flat space) when tested against the hull, plants and terrain; candidates are refined on the interpolant; env_probe gains curved steps that graze the hull rim and a plant while their chords miss. Effort human ~1 day / CC ~25 min.
B) Keep this row's current value
Surfaces are tested on the chord only and only chord hits are refined.
C) Investigate before choosing
Render grazing views once T21's metric runs (bounded to one afternoon) and compare chord-only against padded tests; nothing changes meanwhile.
D) Defer this proposed change only
The proposal stays unresolved; the plan keeps the chord-only test.

State: approved
Actual answer: D21 A (user reply 2026-10-26: "D21: A")
Accepted scope: Each step's chord is inflated by a closed-form bound on its Hermite cubic's distance from it (zero in flat space) when tested against the hull, plants and terrain; candidates are refined on the interpolant; env_probe gains curved steps that graze the hull rim and a plant while their chords miss. Effort human ~1 day / CC ~25 min.
History: none

### R11: The open hangar's geometry
Finding: O3, High (Codex), [INFORMATIONAL] (confidence: 8/10), docs/designs/s4-demo.md (The doors) "One open-door preset with a dark, lamp-lit interior": a heightfield cannot hold an interior under the hill, so with the door panel removed the terrain still blocks the opening.
Plan baseline: the cut is baked into a 0.5 m patch (R2, D13 B); an open-door preset with a lamp-lit interior.
Runtime evidence: none; a heightfield is single-valued in z, so a hangar floor under a hill roof cannot be represented in it.
Comparison grid:
| Choice | Current | A | B | C | D |
|---|---|---|---|---|---|
| R11 open bay | a "lamp-lit interior" with no representable geometry | an opening mask in the height asset for the open bay (rays pass through), and a bounded analytic interior box behind the door plane (floor, walls, roof, lamps) in env_hit; pyramids ignore masked cells; the walking camera stops at the door plane | the open bay is painted as a dark, lamp-lit panel on the door plane, no depth | unchanged until investigated | unchanged, row open |
| R2 door patch (approved, D13 B) | approved | unchanged | unchanged | unchanged | unchanged |
Question D22:
D22 — The open hangar's geometry. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the ground is a height map, one height per spot, so it cannot have a room under a hill. An open hangar door would show more hillside, not a hangar. We can cut a hole in the height map for the open bay and put a simple box room with lamps behind it, or just paint a dark lit panel where the door is. Stakes if we pick wrong: the open-door shot, a likely favourite, looks like a painted wall, or T20 grows by a small room. Recommendation: A because a real opening with a box interior gives the shot depth and parallax as the reader walks past, at modest cost. Completeness: A=10/10, B=6/10; C and D postpone the choice. A) Apply (recommended): an opening mask for the open bay and an analytic box interior with lamps. Effort human ~1.5 days / CC ~30 min. B) Keep: a dark lit panel painted on the door, no depth. C) Investigate first. D) Defer this change only. Net: a small box room buys the open-hangar shot real depth.
Header: Open hangar
Options:
A) Apply this change (recommended)
The height asset carries an opening mask for the open bay (rays pass through those cells); env_hit adds a bounded analytic interior box behind the door plane (floor, walls, roof, lamp lights); pyramids ignore masked cells; the walking camera stops at the door plane. Effort human ~1.5 days / CC ~30 min.
B) Keep this row's current value
The open bay is a dark, lamp-lit panel painted on the door plane, with no depth.
C) Investigate before choosing
Prototype the panel and the box on one still (bounded to one afternoon), then return to this row; nothing changes meanwhile.
D) Defer this proposed change only
The proposal stays unresolved; the plan keeps its current wording.

State: approved
Actual answer: D22 A (user reply 2026-10-26: "D22: A")
Accepted scope: The height asset carries an opening mask for the open bay (rays pass through those cells); env_hit adds a bounded analytic interior box behind the door plane (floor, walls, roof, lamp lights); pyramids ignore masked cells; the walking camera stops at the door plane. Effort human ~1.5 days / CC ~30 min.
History: none

### R12: How a geodesic shadow ray finds the sun (T22)
Finding: O4, High (Codex), [INFORMATIONAL] (confidence: 7/10), docs/designs/s4-demo.md (Shading) "geodesic shadow rays (the craft's shadow lensed by the bubble)": a ray launched towards the sun and bent by the bubble leaves for some other part of the sky, so "unblocked" does not mean "lit".
Plan baseline: D8 A (geodesic shadow rays and one hull reflection bounce in T22); the method is unspecified.
Runtime evidence: none.
Comparison grid:
| Choice | Current | A | B | C | D |
|---|---|---|---|---|---|
| R12 sun connection for a geodesic shadow ray | unspecified | shoot from the shaded point towards the sun; when the ray crosses a bubble, correct its start direction with up to three secant iterations until its exit direction lies inside the solar disk (0.27° radius); lit when it converges unblocked, shadowed when blocked or not converged; the sun's primary image only; labelled | unspecified, decided when T22 starts | unchanged until investigated | unchanged, row open |
| D8 A schedule (approved) | geodesic shadows in T22 | unchanged | unchanged | unchanged | unchanged |
Question D23:
D23 — How a bent shadow ray finds the sun (T22). Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T22). ELI10: to know whether a spot on the ground is lit, we trace a ray from it towards the sun. If the bubble bends that ray, it leaves for another part of the sky, so "nothing in the way" no longer means "the sun shines here". The fix is to aim, check where the ray ends up, and correct the aim a few times until it lands on the sun. Stakes if we pick wrong: the lensed shadow, T22's headline image, shows light and shadow in the wrong places. Recommendation: A because a few aiming corrections find the sun's main image cheaply, and a spot that cannot reach the sun is honestly dark. Completeness: A=9/10, B=5/10; C and D postpone the choice. A) Apply (recommended): aim, measure the miss, correct up to three times; lit only when the corrected ray reaches the sun's disk unblocked; the sun's main image only. Effort human ~1 day / CC ~20 min, in T22. B) Keep: decide the method when T22 starts. C) Investigate first. D) Defer this change only. Net: aim-and-correct makes the lensed shadow right.
Header: Sun connection
Options:
A) Apply this change (recommended)
In T22 a geodesic shadow ray starts towards the sun; when it crosses a bubble its start direction is corrected with up to three secant iterations until its exit direction lies inside the solar disk (0.27° radius); lit when it converges unblocked, shadowed when blocked or not converged; the sun's primary image only; labelled. Effort human ~1 day / CC ~20 min.
B) Keep this row's current value
The method stays unspecified until T22 starts.
C) Investigate before choosing
Trace shadow rays for a few ground points through a strong bubble once T21 runs (bounded to one afternoon), then return to this row.
D) Defer this proposed change only
The proposal stays unresolved; T22 keeps its current wording.

State: approved
Actual answer: D23 A (user reply 2026-10-26: "D23: A")
Accepted scope: In T22 a geodesic shadow ray starts towards the sun; when it crosses a bubble its start direction is corrected with up to three secant iterations until its exit direction lies inside the solar disk (0.27° radius); lit when it converges unblocked, shadowed when blocked or not converged; the sun's primary image only; labelled. Effort human ~1 day / CC ~20 min.
History: none

### R13: A work budget for the environment's traversal
Finding: O5, High (Codex), [CRITICAL] (confidence: 8/10), docs/designs/s4-demo.md (Performance) "a handful of steps plus one heightfield march and one shadow march" with integrator.wgsl:1049-1051 (`if (used > 0u && (used >= batch.rhs_budget || ...)) { break; }`): the dispatch budget counts right-hand-side evaluations only, so terrain, plant and shadow marches inside env_hit and env_shade are unbounded per dispatch.
Plan baseline: the existing per-dispatch budget (Codex #6 in the parent design) bounds integration only.
Runtime evidence: `advance` counts `used` in right-hand-side evaluations (integrator.wgsl:1049-1062); the browser's GPU watchdog kills long dispatches (parent design, Constraints).
Comparison grid:
| Choice | Current | A | B | C | D |
|---|---|---|---|---|---|
| R13 bound on environment work per dispatch | none | every env_hit and shadow march has a fixed iteration cap and counts its iterations against the dispatch budget in right-hand-side units; flat-space steps are capped at 2 km so one chord's march stays bounded; a march that reaches its cap resumes on the next dispatch from the chord's last point known to be clear | none | unchanged until investigated | unchanged, row open |
| R13 measurement | performance measured as Demo 1 | plus the longest dispatch on grazing ground views, before T20 closes | as current | pending | as current |
Question D24:
D24 — A work budget for terrain and shadow marches. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the renderer keeps the browser responsive by giving each GPU batch a fixed amount of work, but it only counts the bending-light math. Marching across the terrain, through plants and towards the sun is new work it does not count, so a low view along the ground could make one batch run long enough for the browser to kill the GPU. Counting that work in the same budget, with a cap per march and a resume point, keeps every batch short. Stakes if we pick wrong: frame drops or a lost GPU on low, grazing views, exactly the "walk under the craft" shots. Recommendation: A because it extends the budget the renderer already relies on to the new work. Completeness: A=10/10, B=4/10; C and D postpone the choice. A) Apply (recommended): cap each march, count it in the budget, cap flat steps at 2 km, resume capped marches next batch; measure the longest batch on grazing views. Effort human ~1 day / CC ~25 min. B) Keep: count only the light-bending math. C) Investigate first. D) Defer this change only. Net: the same budget that keeps Demo 1 smooth must cover the desert.
Header: Environment budget
Options:
A) Apply this change (recommended)
Every env_hit and shadow march has a fixed iteration cap and counts its iterations against the dispatch budget in right-hand-side units; flat-space steps are capped at 2 km; a march that reaches its cap resumes on the next dispatch from the chord's last point known to be clear; the longest dispatch on grazing ground views is measured before T20 closes. Effort human ~1 day / CC ~25 min.
B) Keep this row's current value
The dispatch budget counts right-hand-side evaluations only.
C) Investigate before choosing
Measure dispatch lengths on grazing views with uncapped marches once T20's terrain runs (bounded to one afternoon), then return to this row.
D) Defer this proposed change only
The proposal stays unresolved; the budget stays as it is.

State: approved
Actual answer: D24 A (user reply 2026-10-26: "D24: A")
Accepted scope: Every env_hit and shadow march has a fixed iteration cap and counts its iterations against the dispatch budget in right-hand-side units; flat-space steps are capped at 2 km; a march that reaches its cap resumes on the next dispatch from the chord's last point known to be clear; the longest dispatch on grazing ground views is measured before T20 closes. Effort human ~1 day / CC ~25 min.
History: none

### R14: The camera when a slider makes it invalid
Finding: O6, Medium (Codex), [INFORMATIONAL] (confidence: 8/10), docs/designs/s4-demo.md (Camera frame; Section 2 definition) "the ground-mode controller asks a WASM helper whether a static observer exists at the next position": a reader standing under the craft can raise the flow, lower the clock rate or grow the bubble until their camera becomes invalid; `LiveView.update` then refuses the revision and keeps the old image.
Plan baseline: the controller checks camera moves only.
Runtime evidence: `LiveView.update` keeps the shown revision when a scene fails validation (crates/web/src/live.rs, module comment).
Comparison grid:
| Choice | Current | A | B | C | D |
|---|---|---|---|---|---|
| R14 an edit that invalidates the camera | camera moves are checked; slider and preset edits are not | every edit (slider, preset, camera) is checked with the WASM helper first; when it would invalidate the camera, the camera moves in the same revision to the nearest valid point on the line away from the bubble's centre, a fixed rule, with a short note | slider edits are refused by the validator and the old image stays | unchanged until investigated | unchanged, row open |
Question D25:
D25 — The camera when a slider makes it invalid. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T21). ELI10: if you stand under the craft and turn the flow up, the bubble can grow around you until no one could stand still there. Today the renderer would refuse that scene and freeze the picture with no explanation. Instead, every slider change can be checked first, and if it would put you somewhere impossible, you are moved straight out of the bubble in the same step, with a short note. Stakes if we pick wrong: the slider seems broken exactly when the effect gets interesting. Recommendation: A because one fixed rule keeps every edit working and the same edit always gives the same view. Completeness: A=10/10, B=5/10; C and D postpone the choice. A) Apply (recommended): check every edit first; move the camera outwards to the nearest valid point in the same revision. Effort human ~0.5 day / CC ~10 min. B) Keep: such slider edits are refused and the picture freezes. C) Investigate first. D) Defer this change only. Net: move the reader, never freeze the slider.
Header: Camera safety
Options:
A) Apply this change (recommended)
Every edit (slider, preset, camera) is checked with the WASM helper before it is sent; when it would invalidate the camera, the camera moves in the same revision to the nearest valid point on the line away from the bubble's centre (a fixed rule), with a short note. Effort human ~0.5 day / CC ~10 min.
B) Keep this row's current value
Only camera moves are checked; a slider edit that invalidates the camera is refused and the old image stays.
C) Investigate before choosing
Try the extreme slider moves under the craft once T21 runs (bounded to one afternoon), then return to this row.
D) Defer this proposed change only
The proposal stays unresolved; the plan keeps checking camera moves only.

State: approved
Actual answer: D25 A (user reply 2026-10-26: "D25: A")
Accepted scope: Every edit (slider, preset, camera) is checked with the WASM helper before it is sent; when it would invalidate the camera, the camera moves in the same revision to the nearest valid point on the line away from the bubble's centre (a fixed rule), with a short note. Effort human ~0.5 day / CC ~10 min.
History: none

### R15: Seams between the nested grids and the door patch
Finding: O7, Medium (Codex), [INFORMATIONAL] (confidence: 8/10), docs/designs/s4-demo.md (Terrain data) "the march walks the finest grid covering each point": independently sampled grids disagree at their edges, as does the 0.5 m door patch, which shows as cracks and as jumps in the walking height.
Plan baseline: three nested grids (R8, D19 A) and the door patch (R2, D13 B).
Runtime evidence: none.
Comparison grid:
| Choice | Current | A | B | C | D |
|---|---|---|---|---|---|
| R15 heights at a grid boundary | the finest grid covering the point | the coarser grids are resampled from the same source; heights blend linearly across an overlap band of two coarse cells at each boundary; the door patch is baked on its parent's bilinear surface so its border matches exactly; each grid's pyramid bounds the blended surface; `terrain_height` uses the same blend; tests cross every boundary | the finest grid only | unchanged until investigated | unchanged, row open |
| R8 nested grids (approved, D19 A) | approved | unchanged | unchanged | unchanged | unchanged |
Question D26:
D26 — Seams between the terrain grids. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md (T20). ELI10: the landscape is three grids of different detail plus the small door patch. Where one grid hands over to the next, their heights can differ slightly, which shows as a crack in the ground and makes the walking camera hop. Blending the heights across a narrow band at each edge, and building the door patch on top of its parent, makes the ground continuous. Stakes if we pick wrong: visible cracks in long views and a jolt when walking across a boundary. Recommendation: A because a short blend band removes every seam, and the same rule serves the GPU and the walking camera. Completeness: A=10/10, B=6/10; C and D postpone the choice. A) Apply (recommended): resample from one source, blend across a two-cell band, bake the door patch on its parent, bound the blend in the pyramids, test every crossing. Effort human ~0.5 day / CC ~15 min. B) Keep: finest grid only, seams possible. C) Investigate first. D) Defer this change only. Net: a narrow blend makes three grids one ground.
Header: Grid seams
Options:
A) Apply this change (recommended)
The coarser grids are resampled from the same source; heights blend linearly across an overlap band of two coarse cells at each boundary; the door patch is baked on its parent's bilinear surface so its border matches exactly; each grid's pyramid bounds the blended surface; `terrain_height` uses the same blend; env_probe and CPU tests cross every boundary. Effort human ~0.5 day / CC ~15 min.
B) Keep this row's current value
The march and `terrain_height` read the finest grid covering each point, with no blending.
C) Investigate before choosing
Render a long view across the boundaries once T20's terrain runs (bounded to one afternoon), then return to this row.
D) Defer this proposed change only
The proposal stays unresolved; the plan keeps the finest-grid rule.

State: approved
Actual answer: D26 A (user reply 2026-10-26: "D26: A")
Accepted scope: The coarser grids are resampled from the same source; heights blend linearly across an overlap band of two coarse cells at each boundary; the door patch is baked on its parent's bilinear surface so its border matches exactly; each grid's pyramid bounds the blended surface; `terrain_height` uses the same blend; env_probe and CPU tests cross every boundary. Effort human ~0.5 day / CC ~15 min.
History: none

### TODO proposals
Each proposal is its own choice; options: A) Add to TODOS.md, B) Skip, C) Build it now in this plan.

### R16: TODO, geometric ground detail
Finding: TODO-1 from R2 (D13 B chose shading-only near-field detail); reviewer Claude.
Plan baseline: near-field detail is shading only; geometric detail "is not built" (R2 accepted scope).
Runtime evidence: none.
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R16 geometric near-field detail | not built, not recorded | a P3 entry in TODOS.md (Renderer): procedural geometry with a pyramid padded by its amplitude and a Rust mirror for the walking camera, trigger: close-up shots where the smooth 10 m ground shows | not recorded | built in T20, which reopens R2 (D13 B) |
Question D27:
D27 — TODO: real shape for the near ground. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md. ELI10: D13 made gravel and gullies a lighting trick, so up close the ground's outline stays as smooth as the 10 m elevation data. A TODO keeps the upgrade path written down for when a close-up shot needs real bumps. Stakes if we pick wrong: the upgrade is forgotten, or T20 grows against your D13 answer. Recommendation: A because it records the path without touching D13's choice. Note: options differ in kind, not coverage. A) Add to TODOS.md (recommended): P3, procedural geometry with a padded pyramid and a Rust mirror for walking, triggered by a close-up shot that needs it. B) Skip: nothing recorded. C) Build it now: reopens D13 and adds about 45 min (CC) to T20. Net: a written upgrade path costs nothing now.
Header: TODO ground shape
Options:
A) Add to TODOS.md (recommended)
A P3 entry under Renderer: procedural ground geometry with a height pyramid padded by its amplitude and a Rust mirror for the walking camera; trigger: a close-up shot where the smooth 10 m ground shows; depends on T20.
B) Skip
Not recorded.
C) Build it now
Geometric near-field detail in T20, reopening R2 (D13 B); effort human ~3 days / CC ~45 min.

State: approved
Actual answer: D27 A (user reply 2026-10-26: "D27: A")
Accepted scope: A P3 entry under Renderer: procedural ground geometry with a height pyramid padded by its amplitude and a Rust mirror for the walking camera; trigger: a close-up shot where the smooth 10 m ground shows; depends on T20. Added to TODOS.md (Renderer).
History: none

### R17: TODO, rasterise the terrain where rays are straight
Finding: TODO-2 from "What we reuse, and what we write" ("A later optimisation, not this plan"); reviewer Claude.
Plan baseline: mentioned as a later optimisation; not recorded in TODOS.md.
Runtime evidence: none; the per-pixel cost of the terrain march is unmeasured until T20 (Section 4 measurement).
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R17 raster pass for straight-ray pixels | a sentence in the plan | a P3 entry in TODOS.md (Renderer): rasterise the terrain with a z-buffer for pixels whose rays never meet a bubble and trace only the bubble's screen footprint; trigger: T20's measurement shows the terrain march below Demo 1's preview rate on the M5 Pro or too slow for the laptop estimate | the sentence stays, no entry | built in T20 |
Question D28:
D28 — TODO: draw the terrain the fast way where rays are straight. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md. ELI10: outside the bubble every ray is straight, so the GPU could draw that part of the picture the ordinary fast way and save the careful tracing for the bubble's area. It is a speed-up we may never need; T20 measures whether we do. Stakes if we pick wrong: a slow laptop experience with the fix forgotten, or a big change built before it is needed. Recommendation: A because the trigger is a number T20 measures anyway. Note: options differ in kind, not coverage. A) Add to TODOS.md (recommended): P3, triggered if T20's measured frame rate is too low. B) Skip: the sentence in the plan stays. C) Build it now: a second render path in T20, human ~1 week / CC ~1.5 h. Net: record it with a measured trigger.
Header: TODO raster pass
Options:
A) Add to TODOS.md (recommended)
A P3 entry under Renderer: rasterise the terrain with a z-buffer for pixels whose rays never meet a bubble and trace only the bubble's screen footprint; trigger: T20's measurement shows the S4 scene below Demo 1's preview rate on the M5 Pro or too slow for the laptop estimate; depends on T20.
B) Skip
Not recorded; the plan's sentence stays.
C) Build it now
A raster path for straight-ray pixels in T20; effort human ~1 week / CC ~1.5 h.

State: approved
Actual answer: D28 A (user reply 2026-10-26: "D28: A")
Accepted scope: A P3 entry under Renderer: rasterise the terrain with a z-buffer for pixels whose rays never meet a bubble and trace only the bubble's screen footprint; trigger: T20's measurement shows the S4 scene below Demo 1's preview rate on the M5 Pro or too slow for the laptop estimate; depends on T20. Added to TODOS.md (Renderer).
History: none

### R18: TODO, a satellite colour map for Papoose
Finding: TODO-3 from Terrain data ("Landsat ... and Sentinel-2 ... stay a later option for a draped colour map"); reviewer Claude.
Plan baseline: procedural albedo anchored to Sentinel-2 reflectance; no imagery shipped.
Runtime evidence: Sentinel-2 L2A covers the site (`docs/research/s4-site-and-scene.md`, section 3.2; open data with an attribution notice); NAIP does not cover the range.
Comparison grid:
| Choice | Current | A | B | C |
|---|---|---|---|---|
| R18 satellite colour map | a later option in the plan | a P3 entry in TODOS.md (Renderer): drape a Sentinel-2 10 m true-colour map over the Papoose terrain beyond the near field, with the attribution notice in the page's credits; trigger: the procedural albedo looks wrong from the ridge preset | the sentence stays, no entry | built in T20 |
Question D29:
D29 — TODO: real satellite colours for the Papoose ground. Project: warp-sim, ungerik/bob-lazar-s4-plan, docs/designs/s4-demo.md. ELI10: the ground's colours are made up by rules (playa buff, hills dark brown), tuned to look right. Free Sentinel-2 satellite pictures could paint the real pattern of drainage channels and shrubs onto the far ground. It is worth doing if the made-up colours look fake from the ridge. Stakes if we pick wrong: a fake-looking ground from high viewpoints, or an imagery pipeline built before it is needed. Recommendation: A because the trigger is visible in T20's first ridge-view image. Note: options differ in kind, not coverage. A) Add to TODOS.md (recommended): P3, triggered by the ridge view. B) Skip. C) Build it now: an imagery fetch and drape in T20, human ~2 days / CC ~30 min. Net: record it and decide from the first ridge image.
Header: TODO satellite colours
Options:
A) Add to TODOS.md (recommended)
A P3 entry under Renderer: drape a Sentinel-2 10 m true-colour map over the Papoose terrain beyond the near field, with the Copernicus attribution notice in the page's credits; trigger: the procedural albedo looks wrong from the ridge preset; depends on T20.
B) Skip
Not recorded; the plan's sentence stays.
C) Build it now
A Sentinel-2 fetch, crop and drape in T20 with the attribution notice; effort human ~2 days / CC ~30 min.

State: approved
Actual answer: D29 A (user reply 2026-10-26: "D29: A")
Accepted scope: A P3 entry under Renderer: drape a Sentinel-2 10 m true-colour map over the Papoose terrain beyond the near field, with the Copernicus attribution notice in the page's credits; trigger: the procedural albedo looks wrong from the ridge preset; depends on T20. Added to TODOS.md (Renderer).
History: none

Approval readiness: PASS. Checked IDs and answers: scope record D1–D11 (user reply 2026-10-26); R1 (D12 A), R2 (D13 B), R3 (D14 A), R4 (D15 A), R5 (D16 A), R6 (D17 C), R7 (D18 A), R8 (D19 A), R9 (D20 A), R10 (D21 A), R11 (D22 A), R12 (D23 A), R13 (D24 A), R14 (D25 A), R15 (D26 A), R16 (D27 A), R17 (D28 A), R18 (D29 A). The definitions recorded without a question (Sections 1–4, the two test rules) are necessary implementation of these answers and cite them; the class-code assignment GROUND = 11 follows from R1's TRAPPED = 10. No remedy is pending.

## Eng review body (2026-10-26)

### NOT in scope
- Observation targets T1–T5, the `fit` crate and the routing shell: milestone 3, the inverse lab; this demo only shows a bubble.
- The bubble's energy or cost readout: D9 B; milestone 2's cost diagnostics.
- Oracle surfaces (hull, ground) and probe-ray hit comparisons: D10 A; milestone 3 adds them when the fit needs them.
- Geometric near-field ground detail: D13 B; TODO "Real shape for the S4 demo's near ground".
- A raster pass for straight-ray pixels: TODO "Rasterise the S4 terrain where rays are straight", triggered by T20's measurement.
- A satellite colour map: TODO "Satellite colours for the S4 demo's Papoose ground", triggered by the ridge view.
- Scene time (lift-off, wobble, the bubble switching on), a moving bubble and the cockpit camera: Demo 4 (T17).
- A black hole and a bubble in one scene: out of the flat-slice provider's scope.
- Secondary images of the sun and caustics in geodesic shadows: D23 A finds the primary image only.

### What already exists
- Reused as is: the f32 Dormand-Prince integrator with persistent ray state and per-dispatch budget (`crates/render/shaders/integrator.wgsl`), the module concatenation of decision D8 (`crates/render/src/shader.rs`, extended to three pieces), `LiveView` with previews and cancellation (`crates/web/src/live.rs`, `crates/render/src/live.rs`), Demo 1's star sky (moves into the stars environment), the preview budget (`site/src/live/budget.ts`), the poster freshness test (`crates/cli/tests/demo_posters.rs`), the SymPy referee and the WGSL probe harness, `png` and `blake3` (workspace dependencies).
- Ported: Hillaire 2020 from the MIT WebGPU implementation (webgpu-sky-atmosphere), with Epic's MIT HLSL as reference.
- Rebuilt here: chord-versus-surface tests, the nested height grids and their pyramids, plants, materials, the flat-slice provider (the milestone-2 compiler's target shape).
- Not used: three.js terrain libraries (raster only, separate device), burisu (no licence), Bruneton 2017 (heavier 4D table).

### Diagrams
A ray's life in the S4 scene (T20 and T21):
```text
camera pixel ─► init_rays (static-observer tetrad from the CPU; the site has already moved an invalid camera)
  │
  ▼
advance  (per dispatch; budget in right-hand-side units, environment work included, R13)
  ├─ step cap: outside every support sphere ─► up to the nearest sphere (flat: exact)
  │            in a wall shell ─► chord ≤ 0.25/σ in space, converted to Δt (R9)
  ├─ Dormand-Prince trial ─► rejected (smaller h) │ accepted
  ├─ env_hit(chord padded by the Hermite bound, R10) ─► hull │ ground │ plant │ open bay interior
  │      └─ refine on the interpolant ─► HULL (3) │ GROUND (11)
  ├─ inside a support sphere and |τ| > approach + 50·2(R + 4/σ) ─► TRAPPED (10), black (R1)
  ├─ below the horizon past the grids ─► planet sphere (far palette); outward past r_sky ─► SKY (1)
  └─ budget spent ─► resume next dispatch from the last clear point
finish ─► env_shade: sun (T20–21 straight shadow march; T22 secant shooting at the solar disk), sky light,
          aerial perspective │ env_sky(direction)
       ─► sample n of 16 (jitter hashed from pixel and n) ─► tone map ─► present
```
An edit and an asset, from the page to the GPU:
```text
reader edit (camera move, slider, preset)
  ─► WASM helper: static observer at the camera? ── no ─► camera moves outwards from the bubble's centre (same edit, R14)
  ─► scene JSON (warp_bubble, hull, environment) ─► LiveView.update ─► revision id
  ─► preview at reduced size ─► full image after 100 ms at rest ─► samples 2–16
page load: fetch assets/<hash>.png (HTTP status, content type) ─► bytes ─► Rust: png decode, BLAKE3 check
  ─► three grids, blend bands, door patch with opening mask ─► pyramids ─► environment bind group (R3, R8, R11, R15)
```
Inline diagrams to keep current in code: `crates/geodesic/src/lib.rs` (termination diagram gains GROUND and TRAPPED), the header of `integrator.wgsl` (step caps, budget), `crates/render/src/shader.rs` (three-piece assembly), the module comment of `render::environment` (the ray's environment interface).

### Failure modes
| Path | Realistic failure | Handling | Test | What the reader sees |
|---|---|---|---|---|
| Asset fetch | 404, or vite's HTML fallback | status and content-type check | Playwright fallback (CI) | poster with "terrain missing" |
| Asset content | stale or wrong file | BLAKE3 mismatch is a scene error | CI unit | the previous revision stays, error label |
| Rays at a horizon or dark core | creep without end | TRAPPED rule, wall-shell cap | both integrators, 2,000-step test | black regions |
| Curved steps | a grazing hit missed | padded chord, refinement | `env_probe` grazing cases | nothing (correct image) |
| Terrain march | tunnelling, seams | shading-only detail, conservative pyramids, blend bands | `env_probe` pyramid and crossings, CI pyramid | nothing |
| Long dispatch | the browser kills the GPU on grazing views | environment work in the budget, resumable marches | longest dispatch measured | nothing; if it still happens, the existing poster and Retry |
| Camera validity | a slider makes the camera invalid | the camera moves outwards in the same edit | vitest | a short note, the view moves |
| Sky tables | NaN or stale after a sun change | recomputed per sun revision | `env_probe` finite and following the sun | nothing |
| Device lost during a table pass | lost device | `LiveView`'s existing recovery | Playwright (local), test plan edge case | poster and Retry |
| Demo 1 regression | the refactor changes black-hole pixels | contract R6 | demo_posters.rs, validation page | nothing |
| Sun connection (T22) | secant shooting does not converge | shadowed, labelled | `env_probe` | a darker spot, labelled |
Critical gaps (no test, no handling, silent): 0.

### Worktree parallelization strategy
| Step | Modules touched | Depends on |
|---|---|---|
| T21, metric part: flat-slice provider, SymPy fixtures, oracle step caps and TRAPPED | crates/metric, referee, crates/geodesic, crates/oracle | — |
| T20: environment module, terrain, sky, hull, plants, page | crates/scene, crates/render, crates/web, crates/cli, site, scripts | — |
| T21, render and site part: the bubble in the GPU integrator, padded chords, camera safety, dials | crates/render, crates/web, site | T20, T21 metric part |
| T22: Lazar's presets, lensed light, corona, research move | crates/render, crates/scene, site, docs/research | T21 |
Lanes: A: T20 (render, scene, web, site). B: T21's metric part (metric, geodesic, oracle, referee), in parallel with A. Then T21's render and site part on top of both, then T22. Execution order: launch A and B; merge T20; finish T21 on top and merge; then T22. Conflict flags: `crates/scene/src/model.rs` (T20 adds `hull` and `environment`, T21 adds `warp_bubble`: keep each kind in its own variant and validation function) and the class codes in `crates/geodesic/src/lib.rs` and `integrator.wgsl` (assigned now: TRAPPED 10, GROUND 11).

### Unresolved decisions that may bite you later
None in this review. Every brief D1–D29 has an actual answer in the ledger.

### Completion summary
- Step 0: Scope Challenge — scope accepted with the user's changes (D5 C adds the Arizona environment, D9 B removes the energy readout); MODE FULL_REVIEW
- Reality rows: 7/7 applicable rows emitted (`PLAN_REALITY: phase=eng rows=7/7 missing=none unverified=2 verdict=complete`), 2 unverified premises (both resolved: R6's null-bubble tolerance, D4 A's flat-below-f32 profile)
- Architecture Review: 9 issues found (5 decisions R1–R5, 4 definitions)
- Code Quality Review: 6 issues found (all definitions)
- Test Review: diagram produced, 32 gaps identified (2 decisions R6–R7, 2 test rules)
- Performance Review: 6 issues found (1 decision R8, 5 definitions)
- NOT in scope: written
- What already exists: written
- TODOS.md updates: 3 items proposed to user, 3 added (R16–R18)
- Failure modes: 0 critical gaps flagged
- Unresolved decisions: 0 in this review
- Outside voice: codex (gpt-6-astra), completed, 7 findings, all 7 applied (D20–D26 A)
- Parallelization: 2 lanes, 1 parallel step pair / 2 sequential steps after them
- Lake Score: 12/20 = answers picking a 10/10 option / answers scored for Completeness

### Suppressed findings (confidence ≤ 4)
None.

## GSTACK REVIEW REPORT

| Review | Trigger | Why | Runs | Status | Findings |
|--------|---------|-----|------|--------|----------|
| CEO Review | `/plan-ceo-review` | Scope & strategy | 0 | — | not run |
| Outside Review | codex (gpt-6-astra) via `/plan-eng-review` | Independent 2nd opinion | 1 | completed | 7 findings, 7 applied (D20–D26 A) |
| Eng Review | `/plan-eng-review` | Architecture & tests (required) | 1 | ISSUES OPEN | 53 issues, 0 critical gaps |
| Design Review | `/plan-design-review` | UI/UX gaps | 0 | — | not run |
| DX Review | `/plan-devex-review` | Developer experience gaps | 0 | — | not run |

- **OUTSIDE COVERAGE:** provider codex, model gpt-6-astra, phase plan-review, host claude, completed 2026-10-26, 7 findings (step cap against TRAPPED's budget, grazing hits on curved steps, the open hangar's geometry, the sun connection of geodesic shadows, the work budget for environment traversal, camera validity after slider edits, seams between nested grids); all 7 applied through D20–D26.
- **CROSS-MODEL:** the native Claude review found 21 findings across the Scope Challenge and Sections 1–4 plus 32 test gaps; Codex (gpt-6-astra) found 7. Overlap: 0 of 7. The native review settled the architecture (environment module, schema, assets, horizon class); Codex found the numerical and budget edges inside it.
- **VERDICT:** ENG review complete with every finding mapped to T20–T22, the plan's definitions and TODOS.md (ISSUES OPEN means mapped work, not failure); no review CLEARED; eng review required.

NO UNRESOLVED DECISIONS
