# A debug view for the live scenes

**Status: stage 1 (colour the picture by its rays) and stage 2 (ask one
pixel) are built, stage 3 (structure in the scene) is not.** Written
2026-12-27 beside the page "How it works"
([`site/how-it-works.html`](../../site/how-it-works.html)), whose figures show the
renderer's rays on three small scenes of their own. This document says which
of those figures can be switched on over the real demos (black hole and
Interstellar view, two black holes, warp voyage, flowing space, gravitational
waves, wormhole, from black hole to wormhole, and S4), how, and what the rest
would cost. The spacetime editor's page and the telescope comparison figure have
canvases of their own and none of this.

## What it is for

- **Readers** see that the picture in front of them is made of rays that
  worked unequally hard: the ring around a black hole, a bubble's rim.
- **We** see where a scene spends its steps, and which pixels ended early,
  without rebuilding with a changed shader.

## What is already there

The GPU writes four numbers per finished pixel next to its colour: how the
ray ended, its accepted steps, its evaluations of the geodesic equation, and
the scene's revision (`textureStore(diagnostics, …)` in
[`integrator.wgsl`](../../crates/render/shaders/integrator.wgsl)). The live
canvas used to throw them away: a 1 × 1 stand-in took that texture's place.
So the most useful layers need no change to how rays are traced, and cannot
change a pixel of the picture.

## Three stages

Each is useful alone. The controls are in the fold "Renderer and keys" under
a figure, and a link opens a page with one on: `?debug=steps`,
`?debug=evaluations`, `?debug=ending` or `?debug=rays`.

### Stage 1: colour the picture by its rays (built)

A choice **Picture | Steps | Evaluations | How it ended**, with a slider
that fades between the picture and the layer
([`debug_layer.rs`](../../crates/render/src/debug_layer.rs),
[`debug_layer.wgsl`](../../crates/render/shaders/debug_layer.wgsl)).

![The black hole's picture coloured by steps: about 30 per ray at the edge of the picture, more towards the edge of the shadow, where a thin bright ring marks the most, and fewer inside it.](../debug-view/steps.jpg)

*Steps per light ray around the black hole. The rays that pass closest to the
hole without falling in work hardest: the thin ring at the shadow's edge. The
ones aimed at its middle are soon done.*

- The diagnostics texture is kept while a layer is shown (16 bytes a pixel:
  33 MB at 1920 × 1080) and let go of when it closes. The first layer
  therefore traces the view once more; changing layers or fading them only
  draws again.
- The present pass ([`present.rs`](../../crates/render/src/present.rs)) draws
  it over the picture with a pipeline of its own, compiled when a layer is
  first asked for: steps and evaluations on the validation page's logarithmic
  colour ramp, endings in the oracle's flag colours plus light blue for this
  universe's sky (`Sky`) and sage green for a wormhole's far sky (`FarSky`).
- While the camera moves, a smaller preview is shown. Its diagnostics come to
  the front together with its image, so the layer never lags behind.

Works in all scenes the reader steers. Where a pixel takes several samples (the
desert, and the voyage's full picture), the numbers are its first sample's,
except where a later one had to be given up: that failure is kept, so no lost
ray stays hidden. The voyage's glow and exposure are added after tracing, so
they have no steps. The interface says what of this concerns its scene.

### Stage 2: ask one pixel (built)

With **Click the picture to draw light rays** on, each click records its
pixel's ray and draws it over the picture, with a dot at every step and how
it ended in a list below. Dragging then turns the camera around the place the
last ray came from (what it hit, or its bend if it came from the sky), so the
rays are seen from the side, bent as the light was.

![Five light rays around a black hole, seen from above, bent, with a dot at every step.](../debug-view/rays.jpg)

*Five clicked pixels of the black-hole demo, seen from above. Two of the rays
fell into the hole (the rings).*

```text
 click ──► one-pixel session of the picture's own shader, one step a dispatch
                │ the ray's state is copied out after each
                ▼
           RayPath ──► line ──► drawn over the picture (SVG)
 drag  ──► the scene's camera, turned as a rigid frame ──► the picture from there
```

- **The ray is the graphics card's own** ([`path.rs`](../../crates/render/src/path.rs)).
  This document first weighed two other ways: the page's recorder
  (`web::ray_steps`), which knows no ground, disc, disk or lattice, and a
  debug build of the shader that writes every step to a buffer. Neither was
  needed. A ray's state survives a dispatch whole, so stopping after every
  step changes no number: a test holds the recorded ray against the picture's,
  bit for bit, around a hole, on the ground, through a bubble and in a ship's
  bubble faster than light. One case is not bit for bit: a camera that was
  turned outside the ship's bubble. A ray that meets the wall from flat space
  changes to another form of its equations at the next dispatch, so where the
  dispatches end shows in the last digits; there the test allows 10⁻⁵ rad and
  finds 3 × 10⁻⁷.
- **The ray belongs to the picture on the canvas**, also while the newest
  camera's preview is still being traced. Rays are recorded one at a time, and
  drags, scrolling and the arrow keys wait for the ray just clicked, because it
  says what to turn around. On a glowing disk, which stops no ray, that is the first
  place the ray crosses it.
- **Rays hold for one moment.** Playback stops while any is drawn, and a change
  of the space (a mass, a speed) clears them; a change of the light or the sky's
  picture does not.
- **Between two steps** the line is the cubic curve that leaves and meets them
  in the ray's own direction, as the integrator's own in-between points are.
- **The lines are drawn by their coordinates**, as if their own light came to
  the camera straight. The picture's light does not, so close to a hole a line
  and the picture around it part. The interface says so.
- **Wormhole coordinate transitions:** when a ray crosses a wormhole's throat
  into the other universe (`STATUS_FAR_SIDE`), the drawn line stops on the
  throat, which the camera then turns around, rather than jumping across
  sheets; the list still counts every step the ray took. From a camera in the
  throat itself such a ray has no line, and the camera turns around the point
  it looks at. On the far side leading to a black hole, rays inside the hole's
  centred chart (`STATUS_AT_HOLE`) are mapped back into the scene's wormhole
  coordinates.
- **Where no camera can stand** there is no picture, and the lines are drawn
  alone with the horizon (or charged black hole capture sphere), wormhole throat
  (and far-side body), or spherical bubble's wall in outline (heart-shaped
  bubbles are omitted). That is so inside a hole, and outside a superluminal
  bubble when the scene's camera moves with the ship (the cockpit view): space
  outside the bubble streams past faster than light in that frame. A camera at
  rest in the outside universe ("Viewpoint: Outside (passing bubble)") can stand
  outside a superluminal bubble at any speed, though not inside its core.

  ![Five light rays leaving a ship at the centre of its round bubble, each bent where it crosses the wall, on a dark background without a picture.](../debug-view/rays-alone.jpg)

  *The cockpit voyage's rays from outside its bubble, where no camera moving
  with the ship could stand: straight inside, bent in the wall, straight again
  beyond it.*
- **No evaluations are listed** for a clicked ray: neighbouring pixels share
  shadow rays in the picture, and a lone pixel has none to share with.

### Stage 3: structure in the scene (not built)

- **Rounds:** colour each pixel by the round it finished in, which shows
  waiting threads directly. Needs one more number per pixel, so a shader
  change.
- **Terrain boxes (S4 only):** outline the boxes a ray asked, as in the
  page's desert figure. Needs a debug build of the shader that writes down
  the boxes one ray asked.
- **Octree overlay:** wire-frame boxes around the hole or bubble, from
  `web`'s `scene_space_tree_json`. It would look good, but shows a structure the renderer
  does not have, so it needs that label, and it says nothing about the
  picture's cost. Last, if at all.

The figures are the live site's own, written by its browser tests on a GPU:
`cd site && npm run wasm && npm run build && WARP_SIM_UPDATE_DOCS=1 WARP_GPU_TESTS=1 npx playwright test webgpu -g "pictures of the debug view"`.

## Costs and risks

| | Picture changed? | Shader changed? | Where |
|---|---|---|---|
| Stage 1 (colours), built | no | a separate pipeline in the present pass | `crates/render`, `crates/web`, the site |
| Stage 2 (clicked rays), built | no | no | `crates/render`, `crates/web`, the site |
| Stage 3, rounds | no | integrator | `crates/render`, `crates/web`, the site |
| Stage 3, terrain boxes | no | a separate debug pipeline | `crates/render`, `crates/web`, the site |
| Stage 3, octree overlay | no | no | the site |

The main risk is speed: `performance.md` records that code a scene never runs
can still slow it down by 8 to 12 %, because the compiler reserves registers
for it. Hence separate pipelines instead of branches, and a comparison
against `main` ([Measuring](../performance.md#measuring)) before merging any
stage that touches `crates/render`.

## Open question

Whether stage 3 (structure in the scene) is worth building. Its rounds view
is the only part that would show something the other two stages do not: which
threads wait for others.
