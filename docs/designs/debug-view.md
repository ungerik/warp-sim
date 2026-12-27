# A debug view for the live scenes

**Status: stage 1 (colour the picture by its rays) and stage 2 (ask one
pixel) are built, stage 3 (structure in the scene) is not.** Written
2026-12-27 beside the page "How a picture is traced"
([`site/raytracing.html`](../../site/raytracing.html)), whose figures show the
renderer's rays on three small scenes of their own. This document says which
of those figures can be switched on over the real demos (black hole and
Interstellar view, warp voyage, flowing space, S4), how, and what the rest
would cost. The spacetime editor's page has a canvas of its own and none of
this.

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

- The diagnostics texture is kept while a layer is shown (16 bytes a pixel:
  33 MB at 1920 × 1080) and let go of when it closes. The first layer
  therefore traces the view once more; changing layers or fading them only
  draws again.
- The present pass ([`present.rs`](../../crates/render/src/present.rs)) draws
  it over the picture with a pipeline of its own, compiled when a layer is
  first asked for: steps and evaluations on the validation page's logarithmic
  colour ramp, endings in the oracle's flag colours.
- While the camera moves, a smaller preview is shown. Its diagnostics come to
  the front together with its image, so the layer never lags behind.

Works in all scenes. Two notes are in the interface: where a pixel takes
several samples (the desert), the numbers are its first sample's; and the
voyage's glow and exposure are added after tracing, so they have no steps.

### Stage 2: ask one pixel (built)

With **Click the picture to draw light rays** on, each click records its
pixel's ray and draws it over the picture, with a dot at every step and how
it ended in a list below. Dragging then turns the camera around the place the
last ray came from (what it hit, or its bend if it came from the sky), so the
rays are seen from the side, bent as the light was.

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
  bubble faster than light.
- **Between two steps** the line is the cubic curve that leaves and meets them
  in the ray's own direction, as the integrator's own in-between points are.
- **The lines are drawn by their coordinates**, as if their own light came to
  the camera straight. The picture's light does not, so close to a hole a line
  and the picture around it part. The interface says so.
- **Where no camera can stand** there is no picture, and the lines are drawn
  alone with the horizon or the bubble's wall in outline. That is so inside a
  hole, and all around the voyage's ship above 1 c: the scene is at rest with
  the ship, so space outside the bubble streams past faster than light.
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
  `web::space_tree`. It would look good, but shows a structure the renderer
  does not have, so it needs that label, and it says nothing about the
  picture's cost. Last, if at all.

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
