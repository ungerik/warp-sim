# warp-sim

[![Live demos](https://img.shields.io/badge/live%20demos-warp--sim.unger.software-2ea44f)](https://warp-sim.unger.software)
[![CI](https://github.com/ungerik/warp-sim/actions/workflows/ci.yml/badge.svg)](https://github.com/ungerik/warp-sim/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ungerik/warp-sim)](https://github.com/ungerik/warp-sim/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#licence)
[![Rust 1.99+](https://img.shields.io/badge/rust-1.99%2B-orange)](Cargo.toml)

**Real-time WebGPU general-relativity ray tracer for black holes, warp bubbles, and wormholes — with its black-hole validation scenes verified pixel-by-pixel against an `f64` CPU oracle, and preview demos checked symbolically.**

![A spinning black hole's black shadow with a thin glowing accretion disk across its middle, brighter and whiter on its left side where the gas turns towards the camera and darker orange on its right, its far side bent over the top and under the bottom of the shadow](site/public/demo/interstellar-physics.png)

Try the interactive demos live in your browser at **[warp-sim.unger.software](https://warp-sim.unger.software)** (needs a WebGPU-capable browser for live rendering; every demo figure falls back to a project-rendered still).

## What it is and why it's interesting

`warp-sim` is a curved-spacetime renderer and metric lab written in Rust, WGSL, and WebGPU. Every pixel traces a light ray backwards through a spacetime metric — around a spinning black hole or two black holes at once, through traversable wormholes, inside a faster-than-light Alcubierre warp bubble, or across sculpted custom geometries.

- **Verified where validated, honestly labelled elsewhere.** Real-time relativity visualizations usually approximate or fake optics. `warp-sim` pairs its live `f32` WebGPU ray tracer (**the GPU column**) with an offline double-precision `f64` CPU reference renderer (**the oracle**). Schwarzschild, Kerr, and the flat-slice warp bubbles are compiled from one symbolic definition to both Rust and WGSL, while the charged black holes, wormholes, and black bounce are hand-written pairs; every metric is checked symbolically with SymPy. The Schwarzschild black-hole validation scenes (one uncharged hole, or none) and the opening Kerr accretion-disk view (spin `a/M = 0.6`, checking ray geometry and first equatorial crossing radius) are verified against Bruneton's deflection tables, Darwin's analytic formula, Gyoto probe rays, and the Schwarzschild thin-disk crossing-radius elliptic integral, and compared pixel-by-pixel between the GPU column and the oracle ([`docs/validation.md`](docs/validation.md)). The warp-bubble, wormhole, black-bounce, and S4 scenes — as well as GPU-only visual layers such as the disk's emission/colour grade, the radio-telescope gas, and the dot lattice — are labelled *previews*: their metrics pass SymPy and selected light rays are compared with the oracle, but they have not passed the full validation ladder yet. The two-black-holes scene is not among the scenes measured on the validation page either; its tests compare where every pixel's ray ends in fourteen images between the GPU column and the oracle.
- **Honest optics, labelled extras.** Given a metric, the general-relativity layer renders what the equations say — no art-direction knobs. Non-GR effects (such as *Interstellar*'s unshifted accretion disk or a glowing corona) are kept in explicit, toggleable layers.
- **Interactive physics you can steer and inspect.** Drop your own photo, 360° panorama, or webcam behind a black hole; compare a simulated Kerr black hole side by side with real Event Horizon Telescope images of M87\* and Sagittarius A\*; watch a black hole open smoothly into a wormhole; or click any pixel to inspect its bent 3D light ray from the side.
- **Built for both humans and AI agents.** The same engine powers the live web lab, a native CLI (`warp-sim render`, `batch`, `inspect`, `diff`), and a local MCP server (`warp-sim mcp`) with a warm GPU for automated parameter sweeps and lensing analysis.

### Quick links

- **Live demos:** [warp-sim.unger.software](https://warp-sim.unger.software)
- **Validation & evidence:** [`docs/validation.md`](docs/validation.md) (standalone HTML: [`docs/validation.html`](docs/validation.html))
- **GPU performance:** [`docs/performance.md`](docs/performance.md)
- **Engine developer notes:** [`docs/engine.md`](docs/engine.md)
- **Agent CLI & MCP server:** [Automate it](#automate-it-agent-cli-and-mcp-server) · [`docs/agent-cli-mcp.md`](docs/agent-cli-mcp.md)
- **Developer setup:** [`docs/dev-setup.md`](docs/dev-setup.md)
- **Design docs:** [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md), [`docs/designs/s4-demo.md`](docs/designs/s4-demo.md), and [`docs/designs/debug-view.md`](docs/designs/debug-view.md)

## Demos

Every interactive demo runs live at **[warp-sim.unger.software](https://warp-sim.unger.software)** on your own GPU. Each figure shows a project-rendered still immediately and, in a browser with WebGPU, switches to the live `f32` GPU renderer once it scrolls into view (one figure renders live at a time).

**Share a view.** Adjust a demo or the spacetime editor, then copy the address.
Only settings that differ from their defaults appear in the link. For example,
switching to the [outside camera on the warp bubble voyage](https://warp-sim.unger.software/voyage.html?viewpoint=outside)
adds `?viewpoint=outside`. Switch back to the cockpit and that parameter disappears.
Pause an animation to share a particular moment. Links can include a built-in
sky. Your own photos, webcam feed, drawn ray paths and the camera used to
inspect those paths stay on your device.

### Fly around a black hole

[Try it live](https://warp-sim.unger.software/black-hole.html) · source: [`site/black-hole.html`](site/black-hole.html)

A Schwarzschild black hole in front of a procedural star field and Milky Way (`"pattern": "stars"`, painted by the GPU column only). It opens at a 75° vertical field of view. You can orbit the hole, move towards the horizon (never across it), jump to preset views, toggle flat space for comparison, or switch to the numbered 10° grid sky used in the validation figures.

![A black hole 20 M away in front of a procedural star field: its shadow, and the Milky Way bent into a ring around it](site/public/demo/black-hole.png)

The still is the GPU column of [`site/public/demo/black-hole.json`](site/public/demo/black-hole.json),
rendered with `warp-sim render` (regeneration steps in [`docs/dev-setup.md`](docs/dev-setup.md#site-the-live-component-and-the-explainer-pages);
checked by [`crates/web/tests/demo_files.rs`](crates/web/tests/demo_files.rs) and
[`crates/cli/tests/demo_posters.rs`](crates/cli/tests/demo_posters.rs)).

#### Your own picture behind the hole

A star field shows that light bends; a place you know shows how. Under the
picture you can swap the stars for a photo or a 360° panorama of your own
(choose a file, or drop one onto the picture), for the webcam, or for one of
two desert pictures this project rendered itself. For your own picture or the
webcam, the camera turns until the middle of the picture is straight behind the
hole (the two desert pictures turn to the same azimuth at elevations −6° and
+9° to frame the saucer and the mesa). What is straight behind the hole reaches
you around every side of it at once, so it is drawn as a ring, the Einstein
ring (Einstein 1936, *Science* 84, 506,
[doi:10.1126/science.84.2188.506](https://doi.org/10.1126/science.84.2188.506));
inside it the whole sky appears once more, mirrored and squeezed towards
the shadow.

![The saucer of the S4 demo standing in the desert straight behind a black hole: its hull is drawn out into a ring around the black shadow, and inside the ring the desert and the sky appear a second time, upside down](site/public/demo/photo-sky/panorama.png)

![A desert photo behind a black hole: cacti lean around the hole, the red mesa closes into a ring, and the desert floor appears a second time above the shadow](site/public/demo/photo-sky/photo.png)

**How a picture covers the sky.** The sky is a sphere far away, and every ray
that escapes the hole ends at one of its points. A 360° panorama
(equirectangular, twice as wide as high) has a pixel for each of them:
`"projection": "panorama"`. An ordinary photo has not. It is laid across half
the horizon, 180° wide at its own proportions, and repeated as in a mirror to
the sides, above and below, so its edges always meet themselves:
`"projection": "mirrored"` (a photo taller than wide therefore loses its top and
bottom past the poles). A transparent picture lies over black. The page takes a
picture for a panorama when its width is twice its height within 2 %, and a
switch corrects the guess.

**Why it does not shimmer.** Next to the shadow a single pixel's rays spread
over a large part of the sky. Reading one point of the picture for each pixel
would pick texels almost at random, and they would flicker with every move of
the camera (left, below). So the renderer keeps the picture at every halved size
down to one pixel. Once a batch of rays has arrived it compares each
pixel's direction with its neighbours', which measures the patch of sky the
pixel covers, long and thin near the ring, and it averages the picture over
that patch (centre; trilinear, with 16× anisotropic filtering, in linear
light). Where neighbours land in unrelated places, at the edge of the shadow,
the pixel takes the average colour of the whole picture.

![A close-up of the desert panorama along the shadow's right edge, three times side by side. Left: speckled with single dark and light pixels. Centre: the same curved bands of blue sky and tan desert, smooth. Right: the same smooth bands, slightly sharper](docs/photo-sky/ring.png)

Left: one point of the picture per pixel. Centre: the renderer. Right: the
average of 64 rays per pixel, the result to aim for. In this region (7,036
pixels) the renderer is 5.6 of 255 brightness levels from the 64-ray picture
(root mean square), one point per pixel 26.0. When the camera turns by half a
pixel, the renderer's picture changes by 12.4 levels, the 64-ray picture by
14.4, one point per pixel by 41.0. The figure and the numbers come from
[`crates/render/tests/gpu_sky_image.rs`](crates/render/tests/gpu_sky_image.rs).

**Privacy.** Your picture stays on your device. The browser decodes it and
hands the pixels to the renderer in the page's own memory; nothing is uploaded
or stored, and the picture is gone when you close the page. The local GPU
browser tests in
[`site/tests/e2e/photo-sky.spec.ts`](site/tests/e2e/photo-sky.spec.ts)
(`WARP_GPU_TESTS=1`, not run in CI) check that choosing, dropping or filming
your own picture makes no network request and leaves the browser's storage
empty (the two desert buttons fetch a JPEG from the site itself). The webcam
starts only when you click its button, shows you mirrored left to right as a
mirror does, and leaves its last frame as the sky when it ends. It ends on the
next click, when you choose another sky or save a picture, when the whole
figure (picture and all its controls) leaves the screen, when the figure fails,
or when you hide or leave the page. If only the picture is scrolled away, or
behind the numbered grid (whose switch sits at the bottom of the figure), it
stays on—its button still says **Stop webcam**—but no frame is read until you
scroll back or switch the grid off. **Save picture** writes what you see to a
PNG file on your device.

**On the command line.** A scene file names its picture by the BLAKE3 hash of
the file, so the scene's revision id stays the identity of the image it makes.
Put the picture (PNG or JPEG) as `<hash>.png`, `<hash>.jpg` or `<hash>.jpeg`
into a folder `assets/` beside the scene file
([`b3sum`](https://github.com/BLAKE3-team/BLAKE3) prints the hash) and name it
in the scene:

```json
"sky": { "pattern": { "image": { "asset": "<hash>", "projection": "panorama" } } }
```

`warp-sim render --gpu-only scene.json -o picture.png` then renders it. The
webcam is a browser control only and has no scene-file equivalent.

**What is simplified** (the picture sky is a *preview*):

- The picture is infinitely far away, so nothing in it is ever in front of
  the hole or gets nearer as you move.
- Its colours are not shifted. Close to the hole gravity would shift
  them towards blue and brighten them.
- `warp-sim render` takes the file's colours as sRGB and ignores a colour
  profile, such as the Display P3 of many phone photos; the page applies it,
  so the two can differ slightly in colour.
- The page scales pictures over 16 million pixels or 8,192 pixels a side down,
  while `warp-sim render` keeps them up to 16,384 pixels a side (and files up
  to 256 MiB), so the two can differ in sharpness although their revision id is
  the same.
- Only the GPU column paints it. The oracle traces the same rays, but draws
  its numbered grid where the picture would be.
- It cannot share a scene with an accretion disk, a desert, a craft, the
  voyage, the dot lattice or a wormhole: the picture is painted in its own pass
  after the rays have ended, so nothing can lie in front of it yet, and a
  wormhole paints its own two skies.

The stills are the GPU column of
[`panorama.json`](site/public/demo/photo-sky/panorama.json) and
[`photo.json`](site/public/demo/photo-sky/photo.json), checked by the same two
demo-file and poster tests as the black-hole still above.

### The Interstellar view

[Try it live](https://warp-sim.unger.software/black-hole.html#interstellar) (second figure on the black-hole page) · source: [`site/black-hole.html`](site/black-hole.html)

A Kerr black hole spinning at the film *Interstellar*'s a/M = 0.6 with a thin
accretion disk glowing as a 4500 K blackbody from its innermost stable circular
orbit out to 20 M, seen from the film's camera position (James et al. 2015,
[arXiv:1502.03808](https://arxiv.org/abs/1502.03808)). It opens in the film
look, without the disk's Doppler and gravitational shifts as the film showed it
(a labelled non-GR layer); one click switches to what physics says. A spin
slider moves the shadow and the disk's inner edge. The disk is a *preview*:
the same ray-tracing and equatorial-crossing code was checked against the f64
oracle on this opening configuration (`a/M = 0.6` from the film's camera,
[`docs/validation.md`](docs/validation.md)), while other spins and cameras and
the disk's emission, colours, procedural streaks and unshifted film look are
unchecked GPU-only layers.

![A black shadow with a thin glowing disk across its middle, cream white where it is brightest and orange where it fades, its far side bent over the top of the shadow and under its bottom](site/public/demo/interstellar.png)

The still is the GPU column of [`site/public/demo/interstellar.json`](site/public/demo/interstellar.json),
checked by the same two demo-file and poster tests.

### Our black hole beside the real image

[Try it live](https://warp-sim.unger.software/black-hole.html#telescope) (third figure on the black-hole page) · source: [`site/black-hole.html`](site/black-hole.html)

The Event Horizon Telescope's (EHT) published radio images of M87\* and
Sagittarius A\*, each shown beside a `warp-sim` Kerr black hole at the same
angular scale and 20 µas resolution:

| Ours, blurred to 20 µas | The real image | Ours, no blur |
|---|---|---|
| ![A soft orange ring around a dark centre, brightest at the bottom](site/public/demo/telescope-m87.png) | ![The published image of M87*: a blurry orange ring with a few knots, brightest at the bottom](site/public/eht/m87.png) | ![A thin bright ring around a black disc, brightest at the bottom](site/public/demo/telescope-m87-sharp.png) |
| ![A soft orange ring around a dark centre, brightest at the bottom](site/public/demo/telescope-sgr-a.png) | ![The published image of Sagittarius A*: a blurry orange ring with three brighter spots](site/public/eht/sgr-a.png) | ![A thin bright ring around a black disc, brightest at the bottom](site/public/demo/telescope-sgr-a-sharp.png) |

Top: M87\*. Bottom: Sagittarius A\*. Every picture spans 128 microarcseconds
(µas) with a 50 µas scale bar, north up and east to the left. Real images: EHT
Collaboration, [M87\*](https://www.eso.org/public/images/eso1907a/) and
[Sagittarius A\*](https://www.eso.org/public/images/eso2208-eht-mwa/), published
by ESO under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), cropped
to 128 µas, resized to 720 × 720, and given the scale bar by
[`scripts/eht_images.py`](scripts/eht_images.py)
([credits](site/public/eht/CREDITS.txt)).

- **What the ring measures:** strong lensing creates a dark shadow of angular
  diameter ≈ 10.4 θ_g (for a non-spinning hole, `2√27 θ_g`, where
  `θ_g = GM/(c²D)` is the angular gravitational radius; spin changes it by only
  a few per cent), framed by a slightly wider bright emission ring. The EHT's
  42 ± 3 µas ring for M87\* gave a mass of (6.5 ± 0.7) × 10⁹ Suns
  ([doi:10.3847/2041-8213/ab1141](https://doi.org/10.3847/2041-8213/ab1141)),
  confirming earlier stellar-dynamics measurements over gas-dynamics ones.
- **How ours compares:** measuring the blurred images identically (twice the
  mean distance from the ring centre to peak brightness) gives 38 µas in ours
  vs. 39 µas in the published image for M87\*, and 53 µas vs. 51 µas for
  Sagittarius A\* (EHT reported 51.8 ± 2.3 µas,
  [doi:10.3847/2041-8213/ac6674](https://doi.org/10.3847/2041-8213/ac6674)). For
  M87\* we feed in `θ_g = 3.8 µas` derived from the EHT ring itself, so the size
  match is partly built in; for Sagittarius A\* we feed in `θ_g = 5.125 µas`
  measured independently from orbiting stars (VLTI/GRAVITY), making it a genuine
  size test. (A 20 µas blur shifts a ring's measured peak slightly inward
  compared with EHT's visibility-domain model fits,
  [doi:10.3847/2041-8213/ab0e85](https://doi.org/10.3847/2041-8213/ab0e85).)
- **Why one side is brighter:** relativistic Doppler beaming boosts gas moving
  towards us and dims gas moving away. In M87\*, the brighter southern side and
  the jet's 17° tilt show that the black hole spins clockwise on the sky with
  its spin axis pointing away from Earth
  ([doi:10.3847/2041-8213/ab0f43](https://doi.org/10.3847/2041-8213/ab0f43));
  matching that geometry lights up our southern side too.
- **What is simplified:** the gas is a thin, flat, optically thin (transparent)
  equatorial sheet that glows uniformly in its own rest frame, fades as `1/r⁴`
  outward from the innermost stable circular orbit, and scales by `g⁴`
  (bolometric relativistic beaming), after the analytic toy models of Gralla,
  Holz & Wald 2019 ([arXiv:1906.00873](https://arxiv.org/abs/1906.00873),
  [doi:10.1103/PhysRevD.100.024018](https://doi.org/10.1103/PhysRevD.100.024018)).
  The instrument is modelled as a plain 20 µas Gaussian blur rather than sparse
  interferometric reconstruction, and the false-colour map (`afmhot`) encodes
  brightness only. Spin (`a/M = 0.80`) for both holes and Sagittarius A\*'s
  viewing angle (10°) and sky orientation are our choices rather than
  measurements. The radio gas is a *preview*: the same ray-tracing and
  disk-crossing code was checked against the f64 oracle on the Interstellar
  view (`a/M = 0.6` from one camera, [`docs/validation.md`](docs/validation.md)),
  not at these spins or cameras, and the optically thin radio brightness,
  Gaussian beam blur and false-colour scale are GPU-only.

Any scene can enable this pass: add a `telescope` block to a black hole's `disk`
with `gravitational_radius_uas` (`GM/(c²D)`), `beam_fwhm_uas` (Gaussian blur
FWHM, 0 for none), and optionally `scale_bar_uas`, and `warp-sim render` writes
the blurred false-colour image. The stills are the GPU column of the scene files
beside them ([`telescope-m87.json`](site/public/demo/telescope-m87.json) and its
siblings).

### Inside a warp bubble (near light speed and beyond)

[Try it live](https://warp-sim.unger.software/voyage.html) · source: [`site/voyage.html`](site/voyage.html)

View from inside a spaceship's cockpit traveling through interstellar space
toward a grand-design spiral galaxy:

- **Spacetime:** Alcubierre's top-hat warp bubble in the spaceship's comoving
  frame ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)), where the
  ship sits in flat space at 0 g while external space streams past at −v (from
  0 c across 1 c, up to 10 c in manual mode and up to 100 c in the warp voyage,
  which opens at a 20 c peak). Forward axial light
  blueshifts by 1 + v and rear light redshifts by 1 − v until a black
  superluminal event horizon opens behind the ship at 1 c
  ([arXiv:gr-qc/9907019](https://arxiv.org/abs/gr-qc/9907019),
  [arXiv:1107.5650](https://arxiv.org/abs/1107.5650)). Labelled a *preview*
  until the validation ladder has run on it.
- **Animation & comparison:** Smoothly accelerates from rest across light speed
  to 20 c through a 3D foreground starfield toward a glowing spiral galaxy,
  cruises superluminally, and decelerates back to a stop right in front of the
  galaxy. Switch to **Relativistic rocket (Special Relativity)** to fly the
  same approach without a bubble and compare Lorentz aberration and Doppler
  beaming side by side.
- **Cockpit HUD:** At the picture's left edge, the speed in c over a bar from
  0 to 20 c with the light barrier (1 c) marked across it. At its right edge,
  the spectrum of the sources straight ahead on a logarithmic frequency scale
  (visible band at the bottom, near and mid infrared above), with a window
  labelled in THz over the source frequencies you currently see as visible
  light. Light from ahead arrives blueshifted by the forward Doppler factor g
  (1 + v in the bubble, √((1 + v)/(1 − v)) in the rocket), so what you see at
  frequency ν left its source at ν / g: as the ship speeds up, the window
  climbs out of the visible band into the infrared, and at 20 c the galaxy you
  see was emitting at 19.3–37.6 THz (8–16 µm). With **Doppler shift &
  beaming** off, g = 1 and the window stays on the visible band. Past 20 c
  (the warp voyage's cruise speed goes up to 100 c) the bar and the window pin
  at the top and pulse (unless the system asks for reduced motion). The HUD
  takes no pointer, so drags over it steer the view; screen readers skip it,
  and the telemetry below the picture gives the speed and forward shift as
  text.
- **Controls:** Drag to look 360° around the cockpit (or jump to **Forward**,
  **Side window**, **Horizon rim**, and **Rear view**), press the play / pause
  button (`Space`) or the restart button beside it, scrub the flight timeline, switch to
  manual speed (0–10 c in warp, 0–0.99 c in SR), set the warp voyage's **Cruise
  speed** (0.1–100 c), tune bubble radius and wall thickness, and toggle
  **Doppler shift & beaming**, **Spiral galaxy**, **3D foreground stars**,
  **Numbered grid sky**, or **HDR output** (for HDR displays). Under **Camera optics
  (non-GR)**, you can toggle **Bloom & diffraction spikes**, **Auto-exposure
  (eye adaptation)**, and **Optical vignette** (post-processing effects outside
  general relativity).

![View from inside a spaceship warp bubble traveling at twice the speed of light toward a glowing blue-shifted spiral galaxy surrounded by 3D stars and the Milky Way](site/public/demo/voyage.png)

**Seen from outside:** switch **Viewpoint** to stand at rest beside the track while
the bubble passes, at 0.1 to 20 c, with its ship at the centre and rows of lights
at rest along the way. Take hold of the ship and pull it through time, hold Shift to
fly round it, or let the camera follow it (`F`). A map under the picture shows the
same moment from above: the ship's light waves in the colours you would see, the Mach
cone they form above light speed, and the one ray that reaches you now, so you can see
why the ship appears where it no longer is.

![A spaceship in a bright-rimmed bubble at twice the speed of light, seen from beside its track, with a wide black wake to its left and the Milky Way bent around the bubble](site/public/demo/voyage-outside-after-boom.png)

### Two black holes at once

[Try it live](https://warp-sim.unger.software/two-black-holes.html) · source: [`site/two-black-holes.html`](site/two-black-holes.html)

Two black holes you can fly around, move apart and together, and shift mass
between. Each bends the light on its way to the other, so their shadows are not
two discs side by side:

- **Eyebrows:** a ray that passes just outside one hole can swing around behind
  it into the other, so beside each shadow hangs a thin second shadow of the hole
  on the far side. Simulations of merging black holes show them too (Bohn et al.
  2015, [arXiv:1410.7775](https://arxiv.org/abs/1410.7775)).
- **Shadows in shadows:** a ray can go back and forth between the holes any
  number of times, so each eyebrow has a thinner one outside it, without end, and
  the smallest nudge decides which hole a ray near them falls into (Shipley and
  Dolan 2016, [arXiv:1603.04469](https://arxiv.org/abs/1603.04469)).

![Two shadows side by side in front of stars, the left one orange and the right one blue, each flattened towards the other, with a thin crescent of the other colour outside each](site/public/demo/two-black-holes.png)

Orange and blue are labels: they say which hole swallowed the light. **As the eye
sees it** paints the shadows black, as they are:

![The same view without the labels: two black shadows, outlined by thin arcs of starlight that also trace the eyebrows](site/public/demo/two-black-holes/as-the-eye-sees-it.png)

From a point on the line through both holes, the far one is a ring around the
near one:

![A blue disc, a broad orange ring around it, and a thin blue ring around the orange one](site/public/demo/two-black-holes/along-the-line.png)

Through a telescope on the edge of the left eyebrow, the next shadow outside it
comes into view, an orange line:

![The orange shadow at the right, the blue eyebrow left of it, and a thin orange line along the eyebrow's outer edge](site/public/demo/two-black-holes/shadows-in-shadows.png)

As the holes come together, the pieces close into the round shadow of one hole
with their total mass:

![An orange and a blue half disc divided by a hair-thin line, surrounded by a ring of a blue and an orange half, and a thinner ring outside that](site/public/demo/two-black-holes/nearly-one.png)

**This is a mathematical model, not a pair that exists in the sky.** No formula
describes two ordinary black holes, which fall together or orbit. The demo uses
the Majumdar–Papapetrou solution (Majumdar 1947,
[doi:10.1103/PhysRev.72.390](https://doi.org/10.1103/PhysRev.72.390); Papapetrou
1947, [Proc. R. Irish Acad. A 51, 191](https://inspirehep.net/literature/4126);
Hartle and Hawking 1972,
[doi:10.1007/BF01645696](https://doi.org/10.1007/BF01645696)): black holes that
carry as much electric charge as their mass allows repel each other exactly as
strongly as they attract, and stay at rest anywhere. Real black holes carry no
such charge; the picture resembles a real pair frozen at one instant in kind, not
in numbers. The distance between the holes is one in the formula's coordinates.

What is checked:

- SymPy confirms that the metric solves the Einstein–Maxwell equations, and
  supplies the values the Rust code is compared with
  ([`referee/`](referee/README.md)).
- One hole of mass m alone has its light ring at the areal radius 2m, swallows
  rays up to the impact parameter 4m, and bends the others by the exact
  integral's angle. Two equal holes hold light on circles halfway between them
  only below the separation Shipley and Dolan give
  ([`crates/oracle/tests/charged_holes.rs`](crates/oracle/tests/charged_holes.rs)).
- The GPU and the f64 oracle send every pixel of fourteen test images to the same
  hole or to the sky, but for a few in the telescope views, whose rays moved by
  less than a pixel
  ([`crates/render/tests/gpu_charged_holes.rs`](crates/render/tests/gpu_charged_holes.rs)).

The stills are the GPU column of
[`site/public/demo/two-black-holes.json`](site/public/demo/two-black-holes.json)
and the scenes in [`site/public/demo/two-black-holes/`](site/public/demo/two-black-holes/),
checked by the same two demo-file and poster tests. A scene file can hold one to four
`charged_black_hole` entities, each with a `mass` and a `position` of the form
`[x, y, z]`. No other kind of entity may share the scene. For coloured shadows, set
`"pattern": "captor"` in `sky`. Only the GPU column paints this pattern. The
validator refuses it without a `charged_black_hole`.

### Gravity as flowing space

[Try it live](https://warp-sim.unger.software/space-in-motion.html) (first figure on the page) · source: [`site/space-in-motion.html`](site/space-in-motion.html)

Space cut into cubes whose edges carry glowing dot particles, around a black
hole. It shows the river model
of black holes (Hamilton & Lisle 2008,
[arXiv:gr-qc/0411060](https://arxiv.org/abs/gr-qc/0411060),
[doi:10.1119/1.2830526](https://doi.org/10.1119/1.2830526)): in
Gullstrand–Painlevé coordinates the Schwarzschild spacetime is flat space
flowing into the hole at the Newtonian escape speed v = √(2M/r). That speed
is 0.82 c at the photon sphere (r = 3M) and reaches c at the horizon (r = 2M),
so inside it even outward-aimed light is swept inward. Two effects bend the
cubes:

- **The flow:** inner dots fall faster than outer ones, so straight edges curve
  inward as they fall. **Continuous river** keeps cubes falling in two staggered
  waves, **Single collapse** follows one grid from straight at t = 0, and
  **Flow along edges** holds the cubes still while the dots stream along them.
  In the last mode every bend you see is lensing.
- **The lensing:** every pixel is a light ray traced back through the
  Schwarzschild (or, with **Spin**, Kerr) metric, which bends the edges again
  around the shadow.

**River-speed colours** shade the dots from silver-white through gold to crimson
as the inflow nears c. **Flat space** straightens the cubes for comparison. The
lattice is a *preview*: only the GPU column paints it, as a picture of the river
model rather than a geodesic result, and the oracle traces the same rays without
it. The look follows [ScienceClic English](https://www.youtube.com/@ScienceClicEN)'s
flowing-space visualization by Alessandro Roussel.

![Cubes of glowing dots around a black shadow, their straight edges curving inward and around the hole, silver-white far out and gold to crimson near the horizon](site/public/demo/lattice.png)

The still is the GPU column of [`site/public/demo/lattice.json`](site/public/demo/lattice.json),
checked by the same two demo-file and poster tests.

### Gravitational waves from two orbiting black holes

[Try it live](https://warp-sim.unger.software/space-in-motion.html#waves) (second figure on the page) · source: [`site/space-in-motion.html`](site/space-in-motion.html)

Two equal black holes circle each other and send a wave of stretched and
squeezed space outward through one layer of the same cubes. Orange marks
places where distances around the pair are stretched, blue where they are
squeezed; the colour shows distances around the pair only, while up-and-down
distances in the layer change the opposite way. The pair looks the same after
half a turn, so the wave has two arms and repeats twice per orbit.

![A layer of cubes made of glowing lines around two small black holes; orange and blue bands wind outward as a two-armed spiral and the cube edges sway with them](site/public/demo/gravitational-wave.png)

The wave is the quadrupole formula (Flanagan & Hughes 2005,
[arXiv:gr-qc/0501041](https://arxiv.org/abs/gr-qc/0501041), equation 4.23), the
leading order far from the pair. For total mass M and separation d the strain
above the orbit at distance r is h = M²/(d r), and the wavelength is π/Ω with
Ω² = M/d³. At d = 10 M that is a wavelength of 99 M and a strain of 0.1 % one
wavelength out. It fades only as 1/r; seen from above, the colour gets paler
outward as the wave weakens, though it is nearly full within about half a
wavelength of the pair and the drawing also fades out the outermost fifth of
the lattice:

![The lattice from above: a two-armed spiral of orange and blue bands, paler towards the rim](site/public/demo/gravitational-wave-above.png)

**Let the orbit shrink** follows the energy the wave carries away (Peters 1964,
[doi:10.1103/PhysRev.136.B1224](https://doi.org/10.1103/PhysRev.136.B1224)) down
to a separation of 6 M, where the page stops: the last orbits and the merger are
beyond these formulas. The bands near the centre were sent out last, by the
fastest orbit, and are the narrowest:

![The lattice from above after the orbit has shrunk to 6 M: many bands, narrowest near the centre](site/public/demo/gravitational-wave-inspiral.png)

The **Sound** switch plays the wave's pitch for two holes of ten suns each while
the orbit runs (about 100 Hz at 10 M apart, rising as a shrinking orbit speeds
up).

The demo is a *preview*, painted by the GPU column only, and simplifies:

- **The wave is drawn larger** than it is, 60 times in the first two stills and
  35 times in the third. The colours do not depend on the factor.
- **The drawn positions are a choice.** Freely floating dots keep their
  coordinates in the wave's simplest description; only distances change, and no
  flat picture shows them all. Here the stretch between dots on the same sphere
  around the pair is half the strain, times the factor: accurate while that
  stretch is small, and rough near the pair, where it is not. The sway from one
  sphere to the next is a side effect: the wave changes no distance along its
  direction of travel.
- **It is a snapshot** at one instant, not what a camera would photograph.
- **The lattice leaves a gap** of one wavelength/2π around the pair, where the
  formula does not hold.
- **The holes are stand-ins**, black balls of each hole's horizon radius with a
  glowing rim so that they can be found, and light is not bent.

The formulas and their tests are in
[`binary_wave.rs`](crates/metric/src/binary_wave.rs): among them, that the energy
the wave carries through a sphere is the energy the shrinking orbit loses. A GPU
test compares the picture's colours and drawn positions with them. The stills
render from [`gravitational-wave.json`](site/public/demo/gravitational-wave.json),
[`-above`](site/public/demo/gravitational-wave-above.json) and
[`-inspiral`](site/public/demo/gravitational-wave-inspiral.json), and are checked
by the same two demo-file and poster tests.

### Through a wormhole

[Try it live](https://warp-sim.unger.software/wormhole.html) · source: [`site/wormhole.html`](site/wormhole.html)

A flight through the throat of a traversable wormhole into another universe,
to a destination of your choice:

![A wormhole's mouth, a ball hanging in a starry sky beside a ringed gas giant; inside it the sky of another universe with a striped planet and its broad ring, around it the Milky Way bent into a ring](site/public/demo/wormhole.png)

- **Spacetime:** ds² = −dt² + dl² + r(l)² dΩ², where l is the distance from the
  throat and 2πr(l) the circumference of the sphere there. It never falls below
  the throat's, 2πρ, and grows again on the other side. Two shapes: the one made
  for the film *Interstellar* (James, von Tunzelmann, Franklin & Thorne 2015,
  [arXiv:1502.03809](https://arxiv.org/abs/1502.03809),
  [doi:10.1119/1.4916949](https://doi.org/10.1119/1.4916949)), with a tunnel and
  a mouth whose lengths you set, and the Ellis wormhole r² = ρ² + l² (Ellis 1973,
  [doi:10.1063/1.1666161](https://doi.org/10.1063/1.1666161)).
- **Why the mouth is a ball:** a ray whose impact parameter is below ρ goes
  through, from any direction, and one above ρ is turned back. From the throat
  itself exactly half the sky is each universe.
- **Why the skies repeat:** light near that limit circles the throat before it
  leaves, so the ball holds the far sky again and again towards its rim. A long
  tunnel spreads the copies into rings.
- **Crossing the throat:** each side has its own Cartesian coordinates, glued
  at the sphere |x⃗| = ρ. A ray that steps across changes to the other side's
  (`metric::Wormhole`), so nothing is singular on the way, and a ray that leaves
  on the far side ends in a class of its own, `far_sky`.
- **Checks:** the metric matches its published line element symbolically
  (SymPy); the f64 oracle's rays leave where a separate quadrature says, and
  their bending around the Ellis wormhole matches Tsukamoto's closed form
  ([arXiv:1607.01120](https://arxiv.org/abs/1607.01120)); the GPU column agrees
  with the oracle ([`crates/render/tests/gpu_wormhole.rs`](crates/render/tests/gpu_wormhole.rs)).
  It is labelled a *preview* until it has rows on the validation page.
  The skies are painted, by the GPU column only.
- **Destinations:** a banded gas giant with a moon, above whose ring the
  wormhole opens, a calm dark sky, a nebula, or a spinning black hole
  (Kerr, a/M = 0.6), whose accretion disk is the physical one: brighter and
  whiter where the gas comes towards you, dim where it recedes, unlike the
  film's (James et al. 2015, [arXiv:1502.03808](https://arxiv.org/abs/1502.03808)).
  Around the mouth (about eight throat radii) rays follow the wormhole's metric,
  beyond it the hole's, handed over with the direction and frequency an observer
  at rest measures there. What each metric leaves out of the other's would turn
  a ray by an estimated two degrees at most with the wormhole of the stills. The
  GPU's rays end within 0.1 pixel of an f64 trace of the two metrics, and the
  disk's light matches the same hole's without a wormhole (same test file). The
  places are in [`metric::destination`](crates/metric/src/destination.rs).

| Through a tunnel four throat radii long | Looking back home from the far side |
|---|---|
| ![A small striped planet and its ring in the middle of the ball, and the same again in ring after ring around them, each thinner than the last](site/public/demo/wormhole-long-tunnel.png) | ![A ball of black starry sky in another dark sky, with a small blue planet, the Milky Way and the ringed gas giant in it](site/public/demo/wormhole-home.png) |

| Destination: a gas giant | Where the flight to the gas giant ends, looking back |
|---|---|
| ![A half-lit moon ahead, its shadow on the edge of a huge striped planet, and the planet's broad grey ring sweeping round behind it](site/public/demo/wormhole-gas-giant.png) | ![The wormhole as a dark ball close above the ring, a small blue planet inside it, the giant's edge with its turquoise storm on the left](site/public/demo/wormhole-over-the-ring.png) |

| Destination: a calm sky | Destination: a nebula |
|---|---|
| ![A dark sky full of small stars with a dim red and a small blue nebula](site/public/demo/wormhole-calm-sky.png) | ![Faint reddish clouds of gas with dark dust lanes, stars shining through, and a spiral galaxy in a gap](site/public/demo/wormhole-nebula.png) |

| Destination: a spinning black hole | In the throat, looking sideways: half the sky is each universe |
|---|---|
| ![A black shadow ringed by a glowing disk, blazing white on the left where it turns towards the camera, dark orange on the right, in a dark sky full of small stars](site/public/demo/wormhole-black-hole.png) | ![A huge striped planet with a turquoise storm on the left half, a black sky full of stars with the Milky Way on the right, both squeezed into thin upright stripes where they meet](site/public/demo/wormhole-in-the-throat.png) |

The stills are the GPU column of the scene files of the same names in
[`site/public/demo`](site/public/demo) (`wormhole*.json`), checked by the same
two demo-file and poster tests.

### From black hole to wormhole

[Try it live](https://warp-sim.unger.software/hole-to-wormhole.html) · source: [`site/hole-to-wormhole.html`](site/hole-to-wormhole.html)

One slider leads from a black hole to a wormhole, and the page explains what
changes on the way, where, and who can tell:

![A round window in a starry sky where a black hole's dark disc would be: in it the reddish clouds of another sky, repeated in rings, around it the Milky Way bent into an arc beside a ringed planet](site/public/demo/hole-to-wormhole.png)

- **Spacetime:** the black bounce of Simpson & Visser (2019,
  [arXiv:1812.07114](https://arxiv.org/abs/1812.07114),
  [doi:10.1088/1475-7516/2019/02/042](https://doi.org/10.1088/1475-7516/2019/02/042)):
  ds² = −f dt² + dl²/f + (l² + a²) dΩ² with f = 1 − 2m/√(l² + a²). It is
  Schwarzschild's black hole with the radius r replaced by √(l² + a²), so space
  narrows to a throat 2πa around instead of a point. With m = 0 it is the Ellis
  wormhole.
- **What the width a does:** up to a = 2m the throat lies behind the horizon:
  the disc stays black and keeps its size, though starlight passing by outside
  is bent slightly differently (the page's table lists it). Above 2m no horizon
  is left, and the dark disc becomes a window on the far side's sky. The disc
  keeps its size until a = 3m, because its edge is set by the ring on which
  light circles, 2π·3m around, and not by the horizon. Beyond 3m the throat
  itself is the light ring and the window grows with a (Tsukamoto 2021,
  [arXiv:2011.03932](https://arxiv.org/abs/2011.03932),
  [doi:10.1103/PhysRevD.103.024033](https://doi.org/10.1103/PhysRevD.103.024033)).

| a = 2m: a tunnel behind the horizon, still a black disc | a = 2.01m: the horizon is gone, same size | a = 3.6m: wide wormhole, the window grows |
|---|---|---|
| ![A black disc in a starry sky, edged by thin arcs of light](site/public/demo/hole-to-wormhole-one-way.png) | ![The same disc, now filled with the reddish clouds of the far side's sky in many rings](site/public/demo/hole-to-wormhole-open.png) | ![The same view, the window a little larger, with a larger image of the far side's reddish clouds and a small spiral galaxy in the middle](site/public/demo/hole-to-wormhole-wide.png) |

- **Three ways to see it, in one figure:** follow the light of any pixel on a
  map of the tunnel; drop in a flashing beacon and watch it on the map and in
  the picture; or drag a line between this hole and a plain black hole. A
  table lists what can and cannot be measured from outside. A second figure
  draws space as a river that flows inwards, faster than light inside a
  horizon (Hamilton & Lisle 2008,
  [arXiv:gr-qc/0411060](https://arxiv.org/abs/gr-qc/0411060)). Both the river
  figure and the beacon play at 4 m of river time per second; experiments
  longer than 144 m (widths just above 2 m) are wound forward so that they end
  within 36 s.
- **The beacon** ([`metric::beacon`](crates/metric/src/beacon.rs)) falls with
  the river, turns round 5 m beyond the throat and tries to fly back at 98 % of
  light speed. It is drawn where a ray meets it in space *and* time, so its
  place, its delay, its colour and the beat of its flashes follow from the
  metric. Brightness and deep-red colour are not to scale: its brightness falls
  as g^1.1 with the frequency shift g instead of g⁴ (or it would be too dim to
  see at the throat), the brightening on the way back stops at g = 2.5, and its
  colour stops at 1700 K (deep orange), where a real lamp would go on into the
  infrared.

| a = 1.2m: the beacon's last light, from just before the horizon | a = 2.5m: the beacon beyond the throat, already flying back |
|---|---|
| ![A dim orange glow close to the middle of the black disc](site/public/demo/hole-to-wormhole-beacon-lost.png) | ![The window with the far side's clouds, a small bluish-white glow below the spiral galaxy, and thin golden arcs near the left and right edges](site/public/demo/hole-to-wormhole-beacon-through.png) |

Left: the dim orange glow close to the middle of the black disc is all that
remains; the beacon itself is long gone. Right: the beacon is the small
bluish-white glow just below the small spiral galaxy, and the thin golden arcs
near the window's left and right edge are the beacon too, by light that went
round the throat.

- **Checks:** the metric matches the published line element symbolically
  (SymPy). The f64 oracle finds the disc's edge where the light ring's formula
  puts it, on both sides of a = 2m and 3m, and its rays leave where a separate
  quadrature says ([`crates/oracle/tests/wormhole.rs`](crates/oracle/tests/wormhole.rs)).
  The GPU column agrees with the oracle, and shows the beacon within a pixel of
  where separately traced light from it arrives (also on its way back), and its
  second image, by light that went the other way round, within two pixels
  ([`crates/render/tests/gpu_wormhole.rs`](crates/render/tests/gpu_wormhole.rs)).
  It is labelled a *preview* until it has rows on the validation page.
- **Not rendered:** throats between 2m and 2.01m, through which light takes
  too long; the scene is refused with that reason. On the page, a = 0 is drawn
  as a throat of 0.01 m, far behind the horizon where no pixel can show it.

In a scene file it is a `wormhole` entity with `"shape": "black_bounce"`, a
`mass`, and optionally a `beacon` (where it is dropped, and the time since). A
camera placed between the light rings of an open black bounce (throat 2.01 to
3 m) sees light that circles for ever as black (trapped) pixels. The stills are
the GPU column of [`site/public/demo`](site/public/demo)
(`hole-to-wormhole*.json`), checked by the same two demo-file and poster tests.

### The S4 hover test

[Try it live](https://warp-sim.unger.software/s4.html) · source: [`site/s4.html`](site/s4.html) · design: [`docs/designs/s4-demo.md`](docs/designs/s4-demo.md)

Bob Lazar's "Sport Model" hovering in a warp bubble over the desert in front of
the S4 hangar doors at Papoose Lake, Nevada.

- **Spacetime:** Alcubierre's top-hat warp bubble
  ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)) with its centre
  held still, space streaming through it, and clocks inside running at their
  own rate. Every camera ray, shadow ray towards the sun, and reflection off
  the hull is traced through the bubble. It is labelled a *preview* until the
  validation ladder has run on it.
- **Environment:** Nested grids of USGS 3DEP elevation with the hangar doors cut
  into the hill, surface colours after Sentinel-2 imagery of the site (contains
  modified Copernicus Sentinel data 2026), hashed desert plants, Hillaire's sky
  ([doi:10.1111/cgf.14050](https://doi.org/10.1111/cgf.14050)), the procedural star
  field by night, and 16 anti-aliasing samples once the view rests. A second,
  procedural Arizona desert is available from the Desert menu.
- **Controls:** Orbit the craft or walk across the ground, move the sun into
  the night (or press **Night**), adjust the craft's hover height and tilt,
  open the hangar door, tune the bubble (presets, radius, wall thickness, flow
  speed and direction, clock rate), try Lazar's amplifier configurations
  (Omicron, Delta, and the heart-shaped bubble), and toggle his blue corona
  under the craft (a labelled non-GR layer).

It opens with clocks inside the bubble running at 30%, turning the bubble into
a lens that magnifies the craft:

![A metal disc hovering above a desert floor with low shrubs and Joshua trees, magnified inside a dome of bent light that refracts the desert behind it, a row of hangar doors cut into a hill on the right](site/public/demo/s4/papoose.png)

The scene file ([`site/public/demo/s4/papoose.json`](site/public/demo/s4/papoose.json))
references its terrain grids by the BLAKE3 hash of each height asset in
[`site/public/demo/s4/assets/`](site/public/demo/s4/assets/) (fetched by
[`scripts/fetch_papoose_terrain.py`](scripts/fetch_papoose_terrain.py), with its
provenance file beside the assets).

## Run the demos

The demos require a browser with WebGPU: Google Chrome or Microsoft Edge; Safari
and Firefox only where WebGPU is enabled. Without WebGPU, each figure shows its
still image with a red "No live rendering" label and no live-rendering controls
(the telescope comparison on `black-hole.html` still lets you switch between its
project-rendered stills). A browser
that draws WebGPU on the CPU (a software adapter such as SwiftShader), or a GPU
that traces a figure's full image at under 4 frames a second, gets an amber
"Slow GPU" warning under the figure, which stays for that figure
([`site/src/live/slow.ts`](site/src/live/slow.ts)).

From a checkout, with the Rust toolchain, `wasm-bindgen-cli`, and Node 24
installed ([`docs/dev-setup.md`](docs/dev-setup.md#wasm)):

```sh
cd site
npm ci           # once, and after package-lock.json changes
npm run wasm     # build the browser renderer; re-run after changing Rust code
npm run dev      # serve the site at http://localhost:5173/
```

Pages served locally at `http://localhost:5173/` (and live at `https://warp-sim.unger.software/`):

| Page | Path | What it shows |
|---|---|---|
| Home | `/` | Project overview and the cards of all demos |
| Past the speed of light | `/voyage.html` | Inside an Alcubierre warp bubble (0 → 100 c) vs. Special-Relativity rocket, or outside beside the track watching it pass (0.1–20 c) |
| The S4 hover test | `/s4.html` | Hovering disc in a tunable warp bubble over Papoose Lake terrain |
| Black holes | `/black-hole.html` | Fly around a black hole (with photo/panorama/webcam sky), the *Interstellar* accretion disk, and EHT M87\* / Sgr A\* comparison |
| Two black holes at once | `/two-black-holes.html` | Two black holes and their shadows in shadows (Majumdar–Papapetrou) |
| Space in motion | `/space-in-motion.html` | River-model dot lattice falling into a black hole, and the gravitational wave of two orbiting ones |
| Through a wormhole | `/wormhole.html` | Fly through a traversable wormhole (*Interstellar* and Ellis metrics) |
| From black hole to wormhole | `/hole-to-wormhole.html` | Simpson–Visser black bounce: one slider from black hole to wormhole |
| How it works | `/how-it-works.html` | The renderer's rays, an octree and the terrain's pyramid, animated, and where the formulas come from |
| Editor | `/editor.html` | Interactive spacetime editor shell |

The bar at the top of every page, the home page's cards and the card at the end
of each page all come from one list, [`site/src/siteMap.ts`](site/src/siteMap.ts).
Pages that were merged into others (`lattice.html`, `gravitational-wave.html`,
`raytracing.html`, `engine.html`) forward to where their text is now. The
engine's notes for developers are in [`docs/engine.md`](docs/engine.md).

To serve the optimised static bundle (`site/dist/`) as it would be published:

```sh
npm run build && npx vite preview
```

### Controls

#### Fly around a black hole

| Input | Action |
|---|---|
| Drag | Orbit the black hole (middle button keeps browser autoscroll) |
| Shift-drag or right-drag | Look around from the camera's current position |
| Wheel or pinch | Move closer or farther (towards the horizon, never across) |
| Arrow keys (`Shift`: look around) | Orbit in 5° steps once the picture has focus (browser shortcuts with Ctrl, Cmd, or Alt still work) |
| `+` / `-` | Move closer / farther |
| `[` / `]` | Narrower / wider field of view (works with Option/AltGr where the keyboard layout requires it; Ctrl/Cmd keep browser shortcuts) |
| `Home` | Return to the starting view |
| Controls below the picture | Preset views, field of view (30°–150°, opening at 75°, whole degrees), **Flat space**, **Numbered grid sky** |
| **Sky**: **Stars**, **Desert panorama**, **Desert photo**, **Your picture…** | What lies behind the hole; choosing your own picture turns the camera to its middle (the two desert pictures open at elevations −6° and +9°). Dropping an image file onto the picture does the same as **Your picture…** |
| **It is a 360° panorama** | Whether your own picture covers the whole sky or is an ordinary photo |
| **Webcam** / **Stop webcam** | Your webcam's picture as the sky, mirrored as in a mirror, until you stop it |
| **Save picture** | Saves the finished picture as a PNG file |

#### The Interstellar view

| Input | Action |
|---|---|
| Drag, wheel, keys | As in the black-hole demo: orbit, look around, move closer or farther (no nearer than just outside the spinning hole's ergosphere) |
| Controls below the picture | **As in the film (no shifts)** or **As physics says (Doppler and gravitational shifts)**, first under the picture; preset views (**The film's camera**, **Edge on**, **From above**, **Close in**), field of view (10°–120°), **Spin a/M** (0–0.99) |

#### Our black hole beside the real image (third figure on `black-hole.html`)

| Input | Action |
|---|---|
| Controls below the pictures | **M87\*** or **Sagittarius A\***, **Show measured ring**, **EHT resolution (20 µas)** or **Perfect telescope**, **Blur (µas)** (0–40 µas), **Viewing angle** (1°–89° from the spin axis), **Spin a/M** (0–0.99). The view is fixed to Earth's vantage point, so dragging does nothing. Without WebGPU, the lead controls still switch between the project-rendered stills |

#### Inside a warp bubble / seen from outside (warp voyage)

| Input | Action |
|---|---|
| Drag or arrow keys (inside) | Look 360° around the spaceship cockpit (forward toward the spiral galaxy, out the side window, or astern at the superluminal rear horizon) |
| Drag the ship (outside) | Pull the ship along its track (moves **Scene time**) |
| Drag the sky or arrow keys (outside) | Look around from beside the track |
| Shift-drag or right-drag (outside, or any drag while following) | Fly round the ship (sideways moves time; up/down swings round the track; `Shift` + arrow keys do the same) |
| `F` (outside) | Switch **Camera** between **Watches the sky** and **Follows the ship** |
| `Space` | Play or pause the flight or pass |
| Wheel or pinch | Inside: change field of view (35°–120°). Outside: move closer or farther from the track (**Camera distance**, up to 120) |
| `[` / `]` | Change field of view (35°–120°) |
| `Home` | Return to the starting view |
| **Viewpoint** | **Inside (cockpit)** or **Outside (passing bubble)** |
| Controls below the picture (inside) | Cockpit view presets, play / pause and restart (from 0 c) buttons, **Flight time** scrubber, **Flight mode** (Warp voyage, Relativistic rocket, Manual warp, Manual rocket), **Cruise speed** (0.1–100 c, warp voyage only), **Bubble radius** & **Wall thickness**, **Doppler shift & beaming**, **Spiral galaxy**, **3D foreground stars**, **Numbered grid sky**, **HDR output**, and under **Camera optics (non-GR)**: **Bloom & diffraction spikes**, **Auto-exposure (eye adaptation)**, **Optical vignette** |
| Controls below the picture (outside) | Look presets (**Broadside (0°)**, **Optical boom** / **Closest pass**, **From above**, **From behind**, **Incoming (−35°)**, **Outgoing (+35°)**), play / pause and **Restart pass** buttons, **Scene time** scrubber, **Bubble speed** presets (0.5 c–10 c) and dial (0.1–20 c), **Camera** (**Watches the sky** or **Follows the ship**), live top-down map (drag the ship through time, or drag yourself nearer or farther from the track), **Camera distance** dial (up to 120), **Bubble radius** & **Wall thickness**, **Doppler shift & beaming**, **Spiral galaxy**, **Ship**, **Lights along the track**, **Marks over the picture**, **Numbered grid sky**, **HDR output**, and under **Camera optics (non-GR)**: **Bloom & diffraction spikes**, **Auto-exposure (eye adaptation)**, **Optical vignette** |

#### Two black holes at once

| Input | Action |
|---|---|
| Drag, wheel, keys | As in the black-hole demo: orbit both holes, look around, move closer or farther (no nearer than just outside the outer hole) |
| Controls below the picture | **Distance between the holes** (0.2–8 M, M their total mass), **Blue hole's share of the mass** (10–90 %), **Colour by hole**, **As the eye sees it** or **Numbered grid**, preset views (**From the side**, **Along the line**, **Shadows in shadows**, **Nearly one**, **Far apart**, **Big and small**), field of view (1°–120°), **Flat space (no black holes)** |

#### Gravity as flowing space

| Input | Action |
|---|---|
| Drag, wheel, keys | As in the black-hole demo: orbit, look around, move closer or farther, down to just outside the horizon (farther out as the spin grows) |
| `Space` | Play or pause the flow |
| Controls below the picture | Play / pause and restart (from the straight grid) buttons, a timeline scrubber (in **Single collapse**), preset views (**3/4 view**, **Grid tunnel**, **Inside the lattice**, **Photon sphere**, **Far overview**), **Continuous river**, **Single collapse** or **Flow along edges**, **Flat space (no gravity)**, **River-speed colours (v/c)**, **Numbered 10° sky grid**, **Cube size** (4–12 M), **Dots per edge** (8–36), **Spin a/M** (0–0.95), **Flow speed** (0–3 M/s), field of view (30°–120°) |

#### Gravitational waves

| Input | Action |
|---|---|
| Drag, wheel, keys | As in the black-hole demo: orbit the pair, look around, move closer or farther (30–1500 M) |
| `Space` | Play or pause the orbit |
| Controls below the picture | Play / pause button, timeline scrubber, preset views (**3/4 view**, **From above**, **Among the cubes**, **The pair**), **Distance between the holes** (6–12 M, or 7–12 M when shrinking), **Wave drawn larger by** (0–120×, lowered where the lattice would come near folding), **Let the orbit shrink as the wave carries energy away**, **Sound while the orbit runs (the pitch of two holes of 10 suns each)**, **Playback speed** (5–120 M/s), **Cube size** (12–30 M), field of view (30°–100°), **Colour by stretch (orange) and squeeze (blue)**, **Undisturbed lattice, faint, for comparison**, **Numbered 10° sky grid** |

#### Through a wormhole

| Input | Action |
|---|---|
| Drag, arrow keys | Look around |
| Wheel or pinch, `+` / `-` | Fly forward and back along the axis, through the throat too |
| `Space` | Play or pause the flight |
| `[` / `]`, `Home` | Change field of view (30°–120°), return to the starting view |
| Controls below the picture | Play / pause and restart buttons, a timeline scrubber, stops on the way (**Approach**, **At the mouth**, **In the throat**, **The other sky**, **Look back home**; **Arrival** at the gas giant and the black hole), destinations (**Gas giant**, **Calm sky**, **Nebula**, **Black hole**), wormholes (**Short tunnel**, **As in Interstellar**, **Long tunnel**, **Ellis**), **Tunnel length** (0–6 ρ), **Mouth width** (0.01–2 ρ), field of view, **Turn round to the mouth once through**, and a map of the wormhole with you on it, a dot to drag along the flight's line |

#### From black hole to wormhole

| Input | Action |
|---|---|
| Pointer over the picture | Follow that pixel's light on the map (**Follow the light**) |
| Drag, arrow keys | Move the pixel followed, the beacon's time, or the dividing line, whichever is shown |
| Wheel or pinch, `+` / `-`, `[` / `]` | Magnify (field of view 20°–70°, up to 50° while comparing) |
| `Space`, `Home` | Play or pause the beacon, return to the plain black hole |
| Controls below the picture | **Follow the light**, **Drop a beacon** (play / pause, drop another, time, flashes sent and seen) or **Compare with a plain black hole**; **Tunnel width a** (0–4 m); **Black hole**, **Tunnel inside**, **One-way wormhole**, **Two-way wormhole**, **Wide wormhole**; field of view |
| Controls below the second figure (space as a river) | Play / pause, **Drop another beacon**, flashes sent and seen, **Tunnel width a** (0–4 m), and the five kinds (**Black hole**, **Tunnel inside**, **One-way wormhole**, **Two-way wormhole**, **Wide wormhole**) |

#### The S4 hover test

| Input | Action |
|---|---|
| Drag | Orbit the craft (when **Orbit the craft** is on, the default) or look around (when off) |
| Wheel or pinch | Move closer/farther while orbiting, or walk forward/backward while walking |
| Arrow keys, `W`/`A`/`S`/`D` | While orbiting: arrows orbit and move closer/farther (`Shift` + arrows raises/lowers), `W`/`S` move closer/farther. While walking: `W`/`A`/`S`/`D` or arrows walk and turn (`Shift` + arrows looks up/down) |
| `+` / `-`, `[` / `]`, `Home` | Move closer/farther, change field of view (20°–110°), return to the starting view |
| Controls below the picture | Camera presets, **Orbit the craft**, **Desert** (Papoose Lake or Arizona), **Hangar door open**, **Time of day** & **Night**, **Hover**, **Tilt**, **Corona under the craft** (not GR), **Warp bubble** presets & dials, **Lazar's amplifiers** presets |

#### Previews and FPS readout

Every change of view is a new scene revision: the canvas shows a preview while
you steer and traces the full image once the view rests. The line below the
picture reports which is shown.

The controls nearest the picture are the ones that change it most (views and
presets); cards of dials follow the caption. What is for checking the renderer
sits in **Renderer and keys**, a fold at the end of each live figure, closed
until opened: **Show FPS**, **Min FPS**, the picture's light rays (below),
**Numbered grid sky** (the black-hole, warp-voyage, wormhole, and
hole-to-wormhole figures, where it is disabled while comparing), the scene's
revision id and the key legend.

- **Min FPS** sets the target rate of new preview pictures per second while you
  steer (30, 60, or 120). The starting rate is 60 for the black-hole,
  Interstellar, and **Two black holes at once** figures, and 30 for the warp
  voyage, wormhole, S4 hover test, **From black hole to wormhole**,
  flowing-space lattice, and gravitational-wave figures. The page
  automatically enlarges the preview while your GPU keeps up and shrinks it when
  previews have to wait.
- **Show FPS** toggles a readout in the picture's top right corner (top
  centre in the warp voyage, clear of its HUD) showing:
  1. New pictures per second from the renderer (the rate governed by **Min FPS**).
  2. The screen's refresh rate (e.g. 120 Hz on a ProMotion display while the page
     keeps up, regardless of **Min FPS**) and the longest frame time.
  3. The resolution currently being drawn.

#### Looking at the light rays

Two controls in **Renderer and keys** show how the picture came about, in
every live figure you can steer (the spacetime editor has a canvas of its own
without them):

- **Colour the picture by its light rays**: each pixel by its ray's steps, its
  evaluations of the geodesic equation, or how it ended, faded over the
  picture as far as you like.
- **Click the picture to draw light rays**: each click draws the ray of that
  pixel, traced by the GPU just as the picture's was. Then drag: the camera
  turns around the place the last ray came from and shows the rays from the
  side, bent. Scroll comes closer, Shift-drag moves sideways, Enter draws the
  ray in the middle of the picture. A playing scene is paused when a ray is
  drawn, because rays hold for one moment only; clear them, then press Play to
  go on.

![Five light rays around a black hole, seen from above: three pass it on different sides and are bent by up to more than a right angle, two end at the horizon, each with a dot at every step.](docs/debug-view/rays.jpg)

*Five pixels of the black-hole demo, clicked, then seen from above. Each dot is
one step of the calculation: long steps far out, short ones where the light
bends. The rays marked with a ring fell into the hole.*

A link opens a page with one on: `black-hole.html?debug=rays`, or `steps`,
`evaluations` or `ending`. How they work:
[`docs/designs/debug-view.md`](docs/designs/debug-view.md).

## Install the CLI

Pre-built `warp-sim` binaries for macOS (Apple silicon), Linux (x86-64, glibc
2.35 or newer), and Windows (x86-64) are published on the
[releases page](https://github.com/ungerik/warp-sim/releases). Each archive
contains the binary, this README, both licences, and the third-party notices.

> **Unsigned binaries:**
> - **macOS:** Gatekeeper blocks binaries downloaded in a browser. Remove the
>   quarantine flag with `xattr -d com.apple.quarantine warp-sim`, or run it
>   once and allow it under **System Settings → Privacy & Security → Open Anyway**.
> - **Windows:** SmartScreen may warn about an unrecognised app; choose
>   **More info → Run anyway**.

To install from source with the Rust toolchain
([`docs/dev-setup.md`](docs/dev-setup.md#rust)):

```sh
cargo install --locked --path crates/cli
```

Basic usage (starter scenes live in [`fixtures/scenes/`](fixtures/scenes/)):

```sh
warp-sim validate scene.json            # check a scene and print its revision id
warp-sim render scene.json -o out.png   # render the oracle still, plus the GPU column when a GPU is present
```

## Automate it: agent CLI and MCP server

warp-sim is built so an AI agent (or a script) can explore warp metrics on its
own: patch a scene, render it, read the numbers, and try again. The loop that
matters is "change one parameter, look at the result": does the hull vanish
when seen from below, does it lens into several images, how much of it stays
visible compared with flat space? Those are the questions to answer when you
compare a metric with a UAP sighting description.

Two ways in, both backed by the same engine in
[`crates/server`](crates/server):

- **The CLI** (`warp-sim render --json`, `batch`, `inspect`, `diff`, `schema`,
  `preset`): every command takes a scene file, `-` for stdin or
  `preset:<name>`, writes images to disk and prints JSON on stdout.
- **A local MCP server** (`warp-sim mcp`): the same operations as MCP tools,
  plus the scene schema, presets, project docs and the research notes as
  resources. It keeps the GPU shader pipelines and the decoded terrain alive
  between calls, so after the first render an agent no longer waits for shader
  compilation (measured in
  [`docs/performance.md`](docs/performance.md#persistent-warm-engine-warp-sim-batch-and-warp-sim-mcp)).

Full reference: [`docs/agent-cli-mcp.md`](docs/agent-cli-mcp.md).

### The CLI loop

```sh
# Patch the scene inline, render only the GPU column, compare with flat space, print JSON
warp-sim render preset:papoose --gpu-only --width 320 --height 180 --samples 1 \
  --set entities[bubble].clock_rate=0.25 --set entities[bubble].shape=heart \
  --compare-flat --json -o out.png

# Many views or parameter values on one warm GPU, tiled into a labelled contact sheet
warp-sim batch sweep.json --contact-sheet sheet.png --output-dir frames/

# Physics cost (Mode A), a 2D curvature/clock slice and a geodesic bundle plot
warp-sim inspect preset:papoose --slice clock_rate --slice-png clock.png --geodesics --geodesics-png rays.png

# GPU (f32) vs f64 oracle, pixel by pixel, with a displacement heatmap
warp-sim diff preset:schwarzschild-tiny --heatmap diff.png

# What a scene may contain, and the starter scenes
warp-sim schema
warp-sim preset
```

`--json` reports what a reader of the image would want to know: how many
pixels hit the hull, how many separate images of it there are, its bounding
box and angular size, the fraction still visible against flat space
(`< 0.1` means nearly cloaked, `> 1` magnified) and how many rays were trapped.

Exit codes let a script tell its own mistakes from the scene's:

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Runtime failure (I/O, GPU, a failed batch variant) |
| 2 | The scene is invalid; the JSON lists each issue with its path |
| 64 | Usage error: a bad flag, a misspelled batch key, an output path that would overwrite an input |

### Connect an MCP client

Stdio, one server per client session (Claude Code, Cursor, Codex and most
other MCP clients):

```json
{
  "mcpServers": {
    "warp-sim": {
      "command": "warp-sim",
      "args": ["mcp", "--warmup", "desert,stars"]
    }
  }
}
```

With Claude Code: `claude mcp add warp-sim -- warp-sim mcp --warmup desert,stars`.

Or one long-lived HTTP server that several agents share:

```sh
warp-sim mcp --http 127.0.0.1:7337 --warmup all   # POST /mcp, GET /health
claude mcp add --transport http warp-sim http://127.0.0.1:7337/mcp
```

`--warmup` accepts any comma-separated combination of `stars`, `desert`,
`voyage`, `voyage_outside`, `lattice`, `wormhole`, `wormhole_to_hole`,
`black_bounce`, or `all`.

The server has **no authentication**. It only binds to loopback addresses and
refuses requests from web pages on other origins, but any program on your
machine can call it, and its tools write files where they are told to. Add
`--no-gpu` on a machine without a GPU and ask `render_scene` for
`"mode": "oracle"` (the CPU renderer) or `"both"`, which falls back to the
oracle when there is no GPU.

The tools: `validate_scene`, `render_scene`, `render_batch`,
`inspect_physics`, `render_slice`, `trace_geodesics`, `diff_oracle`,
`get_scene_preset`, `list_presets`, `get_scene_schema` and `server_status`.
Two prompts start an agent off on a workflow: `uap-metric-exploration` (match
a sighting description) and `lazar-s4-visibility-test` (is the craft invisible
from below but visible from the side?).

## Deploying the site

The site is published at <https://warp-sim.unger.software> as static files:
no process of this project runs on the server. Every push to `main` deploys
the site once CI passes, unless a newer push has reached `main` by then (its
own run deploys that one):

1. **Build.** [`site/scripts/release.mjs`](site/scripts/release.mjs) turns the
   commit into one gzipped tar. Its `public/` holds every page (each
   `site/*.html`; all but the editor with their first render written in by
   [`site/scripts/prerender.mjs`](site/scripts/prerender.mjs) after
   `vite build`), the WASM renderer, the scenes, the images, the icons, and
   `robots.txt`, `sitemap.xml` and `llms.txt`. The same commit
   built with the same toolchain gives the same bytes wherever the checkout
   is: the tar's entries are sorted and carry the commit's time, and the WASM
   build maps the machine's source paths to fixed ones. (The gzip stream comes
   from Node's zlib, so another Node build may compress the same tar
   differently.)
2. **Test.** CI unpacks the tar and serves `public/` with Caddy as a plain
   file server, as the host does.
   [`site/scripts/check-release.mjs`](site/scripts/check-release.mjs) checks
   that every file is served with its own bytes and media type, that a
   missing file is a 404, and runs the browser tests against that server.
3. **Upload.** The `deploy-site` job in
   [`.github/workflows/ci.yml`](.github/workflows/ci.yml) sends the tar to the
   static host over SSH:
   `ssh deploy-warp-sim@<server> release <commit> < release.tar.gz`. The server
   unpacks it next to the earlier releases and switches the site to it.
   `ssh deploy-warp-sim@<server> rollback` switches back.

To build and check a release locally (Docker for Caddy, and Playwright's
Chromium from `npx playwright install chromium` for the browser tests):

```sh
cd site
npm run release -- --out /tmp/warp-sim-site.tar.gz   # default: site/release/warp-sim-site-<commit>.tar.gz
rm -rf /tmp/r && mkdir /tmp/r && tar -xzf /tmp/warp-sim-site.tar.gz -C /tmp/r
docker run --rm -d --name warp-sim-caddy -p 127.0.0.1:8080:8080 -v /tmp/r/public:/srv:ro caddy:2.11 \
  caddy file-server --root /srv --listen :8080
npm run check-release -- /tmp/r/public http://localhost:8080/   # WARP_GPU_TESTS=1 adds the WebGPU specs
docker stop warp-sim-caddy
```

The release refuses a checkout with uncommitted changes: its name is the
commit's. `npm run release -- --allow-dirty` builds one anyway, named
`<commit>-dirty`, for a local try; never deploy it.

**GitHub setup.** The deploy job uses the environment `production` (limit
it to `main`), with three environment secrets (not repository secrets, so
only a job deploying `main` can read them): `SSH_HOST` (the server's address),
`SSH_PRIVATE_KEY` (the key of the `deploy-warp-sim` user, OpenSSH, no
passphrase) and `SSH_KNOWN_HOSTS` (the server's `known_hosts` lines, from
`ssh-keygen -F <server>` on a machine that already trusts it). CI never
fetches the host key itself, and host key checking stays on. The job runs
only once the repository variable `DEPLOY_SITE` is `true`
(`gh variable set DEPLOY_SITE --body true`): until then CI builds and tests
the release on `main` but uploads nothing.

**What the host must provide** (a static file server):

- **Required:**
  - `file_server` serves the release's `public/` at the root of
    `warp-sim.unger.software`, with `index.html` as the index.
  - The site is served over HTTPS: browsers offer WebGPU on secure pages only.
  - Caddy's default media types apply, most importantly `application/wasm`
    for `.wasm`. CI checks every file against Caddy 2.11.
  - A missing file stays a 404. Add no `try_files … /index.html` fallback:
    the pages are separate files, and a scene or terrain file the release
    lacks should be reported missing, not answered with a page (the renderer
    could only refuse that page as the wrong kind of file).
  - The hashed files of the release being replaced stay servable for one
    more release. A page loads the WASM renderer and the terrain only when
    its canvas starts, so a tab opened before a deploy asks for the old
    release's `/assets/warp_sim_bg-<hash>.wasm` afterwards; if that answers
    404, the live canvas fails until the visitor reloads. The server's
    release command copies the replaced release's hashed files (under
    `/assets/`, the `.png` files in `/demo/s4/assets/` and the `.jpg` files in
    `/demo/photo-sky/assets/`) that the new release lacks into it.
- **Not needed:** cross-origin isolation (`Cross-Origin-Opener-Policy`,
  `Cross-Origin-Embedder-Policy`). The site uses no `SharedArrayBuffer`. The
  live demo canvases run on the main thread, while
  `how-it-works.html` and `editor.html` spawn same-origin module Web Workers for
  the `f64` oracle, curvature diagnostics and the ray-tracing figures; if the
  host sets a Content-Security-Policy, allow
  `script-src 'self' 'wasm-unsafe-eval'` and `worker-src 'self'`. If it sends
  a Permissions-Policy, leave `camera=(self)` allowed: the black-hole page
  offers the webcam as a sky.
- **Recommended:** compression, and long caching for the files whose names
  are hashes of their content. This block was tested with Caddy 2.11:

  ```caddyfile
  encode zstd gzip
  @hashed path /assets/* /demo/s4/assets/*.png /demo/photo-sky/assets/*.jpg
  header @hashed Cache-Control "public, max-age=31536000, immutable"
  @unhashed not path /assets/* /demo/s4/assets/*.png /demo/photo-sky/assets/*.jpg
  header @unhashed Cache-Control "no-cache"
  ```

  Vite names `/assets/*` by content hash, and the terrain images in
  `/demo/s4/assets/` and the sky pictures in `/demo/photo-sky/assets/` are
  named by the BLAKE3 hash of their bytes (the provenance file beside the
  terrain is not, so it is revalidated). Pages,
  scenes and images keep their names from release to release, so the browser
  revalidates them (Caddy's ETag changes with each release, because every
  file carries the commit's time). Compression shrinks the WASM module from
  1.0 MB to about 0.4 MB.

## Layout

| Crate | Role |
|---|---|
| [`metric`](crates/metric) | `MetricProvider` contract, compiled analytic metrics (Schwarzschild, Kerr, flat-slice ADM), charged holes at rest (Majumdar–Papapetrou), far-zone wave of an orbiting pair (reference only), wormholes (including the black bounce and its falling beacon's way), coarse bounds, cubic B-spline sampled backend, WGSL function set |
| [`geodesic`](crates/geodesic) | Geodesic integration in coordinate time, brick-face re-projection, termination classes |
| [`oracle`](crates/oracle) | CPU f64 reference renderer (pure tile function) |
| [`render`](crates/render) | wgpu f32 compute renderer (the GPU column) |
| [`scene`](crates/scene) | Canonical JSON scenes (black holes, charged holes at rest, warp bubbles, voyage surroundings, shift/lapse lobes, test particles, the dot-particle lattice, wormholes) and BLAKE3 revision ids |
| [`diff`](crates/diff) | Validation ladder, heatmaps, error atlas, sampled-vs-direct proof, evidence stamps |
| [`layers`](crates/layers) | Tier-2 curvature, Mode A quantum-plausibility diagnostics, timelike test particles, pure-GR overlays |
| [`fit`](crates/fit) | Inverse fitting to observation targets (planned) |
| [`metric-compiler`](crates/metric-compiler) | Symbolic expression DAG + AD (`let_implicit` for Kerr-Schild radius) emitting f64 Rust & f32 WGSL |
| [`cli`](crates/cli) | `warp-sim` native renderer and development harness |
| [`server`](crates/server) | Warm GPU engine behind `warp-sim batch` and the local MCP server (`warp-sim mcp`, [`docs/agent-cli-mcp.md`](docs/agent-cli-mcp.md)) |
| [`web`](crates/web) | WASM bindings: live WebGPU canvas and debug layers, Web Worker f64 oracle/diff/diagnostics API, ray-tracing explainer figures, scene revision id |

[`site/`](site/) holds the embeddable renderer component and explainer pages
(Vite, React, TypeScript). [`referee/`](referee/README.md) holds the SymPy
symbolic referee chain.

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. GPL tools (Gyoto and others) are used only as external
validation programs and are never linked; see
[`docs/designs/warp-sim.md`](docs/designs/warp-sim.md).

Exceptions:

- [`fixtures/gyoto/generate_probe_rays.py`](fixtures/gyoto/generate_probe_rays.py)
  is GPL-3.0-or-later because it imports Gyoto's Python bindings. It is a
  stand-alone fixture generator, never built into or linked with `warp-sim`,
  and the probe-ray JSON it writes is data.
- [`fixtures/bruneton/`](fixtures/bruneton/README.md) holds samples of Eric
  Bruneton's precomputed tables under BSD-3-Clause; see
  [`fixtures/bruneton/LICENSE`](fixtures/bruneton/LICENSE).
- [`site/public/eht/`](site/public/eht/CREDITS.txt) holds two images by the
  Event Horizon Telescope Collaboration, published by ESO under
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); see
  [`CREDITS.txt`](site/public/eht/CREDITS.txt) there for sources and changes.
