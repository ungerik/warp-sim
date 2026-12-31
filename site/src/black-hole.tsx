// Showcase Demo 1 (a black hole the reader flies around, task T14),
// Showcase Demo 2 (the Interstellar accretion disk, task T15), the Event
// Horizon Telescope comparison, and then the validation figures of task T8,
// each showing its still until it scrolls into view and the GPU renders it live.

import { StrictMode } from 'react';

import { InterstellarSection } from './components/InterstellarView';
import { OrbitView } from './components/OrbitView';
import { photoBlackHole, photoEngine } from './components/photo-sky';
import { Renderer } from './components/Renderer';
import { SitePage } from './components/SitePage';
import { TelescopeSection } from './components/TelescopeView';
import { mount } from './mount';
import './page.css';

function Page() {
  return (
    <SitePage page="black-hole">
      <h1>Fly around a black hole</h1>
      <p>
        Every pixel is a light ray, followed backwards from the camera until it reaches the sky or falls
        into the hole. <strong>Drag the picture</strong> to fly around, and scroll or pinch to move closer.
      </p>
      <OrbitView
        scene="demo/black-hole.json"
        model={photoBlackHole}
        engine={photoEngine}
        poster="demo/black-hole.png"
        width={1280}
        height={720}
        alt="A black disc, the shadow of the black hole, inside a ring of stars and a band of the Milky Way bent around it."
        caption={
          <>
            A Schwarzschild (non-spinning) black hole in front of a star field. The stars and the
            Milky Way are procedural rather than a real star catalogue; the gravitational bending
            of their light is computed. The still shown until your GPU takes over is the same view
            rendered by <code>warp-sim render</code>.
          </>
        }
      />
      <p>
        Your graphics card traces a preview as you move, then refines it to the full picture once the
        camera rests. Shift-drag looks around instead of flying. Distances are in units of M, the
        hole&rsquo;s mass. Further down this page: <a href="#interstellar">the Interstellar view</a>,
        a spinning black hole with a glowing disk, and{' '}
        <a href="#telescope">our black hole beside the real image</a>.
      </p>
      <p>
        <strong>Put something you know behind the hole.</strong> Under the picture you can swap the
        stars for a photo of your room, your street or your face, and see what gravity does to it.
        Your picture lies on the sky, infinitely far away and all around, so nothing in it is ever
        in front of the hole. A 360° panorama fits the sky exactly; an ordinary photo covers half
        the way round, and its mirror image the rest. The two desert pictures on offer were
        rendered by this project.
      </p>
      <p>
        This is a preview: the colours are the picture&rsquo;s own (close to the hole gravity would
        shift them towards blue, which is left out), and only the fast renderer on the graphics
        card draws picture skies, not yet the double-precision one that checks it.
      </p>
      <p>
        Wherever you place it, the camera hovers at that distance from the hole—which near the
        event horizon would require constant rocket thrust—and light from the entire sky crowds
        into a shrinking bright disc overhead. The closest distance allowed, 2.001 M, is as close
        as the GPU&rsquo;s single precision can get while still tracing every ray cleanly to the
        sky or into the horizon; the farthest, 5000 M, is half the radius of the sky sphere.
      </p>
      <InterstellarSection />
      <TelescopeSection />
      <h2>How we know the picture is right</h2>
      <p>
        The same Schwarzschild black hole from the first figure, without spin or disk, with the sky
        replaced by a numbered grid of 10° cells so every gravitational distortion can be read
        directly. The picture shown first is the <strong>f64 oracle&rsquo;s</strong> still,
        computed on a CPU in double precision; if your browser offers WebGPU, your graphics card
        traces the same scene in single precision and paints it over the still as its rays finish.
        How the two are compared, and how closely they agree, is documented on the{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">
          validation page
        </a>
        .
      </p>
      <Renderer
        scene="scenes/black-hole.json"
        poster="images/black-hole-oracle.png"
        width={320}
        height={180}
        alt="A black disc, the shadow of the black hole, surrounded by the sky's grid cells pulled into rings around it."
        caption="A Schwarzschild black hole seen from 30 M with a 60° field of view: the shadow, the Einstein ring and, just outside the shadow, the thin photon rings."
      />
      <p>
        Only one figure on a page renders live at a time: the others show their still until you
        scroll to them and the active figure is mostly off screen.
      </p>
      <figure className="validation-ladder">
        <div className="validation-triptych">
          <div className="validation-panel">
            <p className="validation-panel-title">f64 oracle (CPU)</p>
            <img
              src="images/black-hole-oracle.png"
              width={320}
              height={180}
              alt="The f64 CPU oracle still of the Schwarzschild black hole in front of the 10-degree sky grid."
            />
          </div>
          <div className="validation-panel">
            <p className="validation-panel-title">f32 GPU column</p>
            <img
              src="images/black-hole-gpu.png"
              width={320}
              height={180}
              alt="The f32 GPU still of the same Schwarzschild black hole scene, matching the oracle still."
            />
          </div>
          <div className="validation-panel">
            <p className="validation-panel-title">Displacement heatmap</p>
            <img
              src="images/black-hole-heatmap.png"
              width={320}
              height={180}
              alt="Displacement heatmap comparing GPU and oracle exit directions: dark purple across most of the sky, brightening to teal and green beside the shadow's edge, dimmed on the rim, and black inside the shadow."
            />
          </div>
        </div>
        <img
          className="validation-legend"
          src="images/heatmap-legend.svg"
          width={640}
          height={112}
          alt="Colour scale for GPU minus oracle sky-direction displacement from 1e-4 to 1 pixel, with the 0.5-pixel acceptance line marked in red, dimmed colours for masked pixels, magenta for class flips, black for matching non-sky classes, and orange for rays failing in both renderers."
        />
        <figcaption>
          The validation ladder on this 320 × 180 scene (GPU step tolerance 10⁻⁶): the f64 oracle still,
          the f32 GPU still and the angular displacement between their sky exit directions, measured in
          units of each pixel&rsquo;s smallest angular width. The heatmap runs on a logarithmic scale from
          dark purple (10⁻⁴ pixel and below) through blue (10⁻³) and teal (10⁻²) to green (10⁻¹) and yellow
          (1 pixel), with the provisional 0.5-pixel acceptance line marked in red. Black marks pixels where
          both renderers agree on a non-sky class (captured rays inside the shadow); dimmed colours mark
          sky rays inside the critical mask (r &lt; 3.3 M, near the photon sphere at r = 3 M, where errors
          grow exponentially and displacement is reported rather than judged); magenta would show a class
          flip and orange a ray that failed in both renderers. Outside the critical mask (55,340 judged
          pixels), the largest displacement is 0.0296 px (99th percentile 0.0025 px, median 3.5×10⁻⁵ px).
          Inside the mask (2,260 pixels, 3.92 % of the image, mostly captured rays plus 72 sky rays on the
          shadow&rsquo;s rim), the largest sky displacement is 0.2672 px (median 0.0749 px). Across the
          whole image there are 0 colour differences, 0 class flips and 0 failed rays. Full tables, referee
          checks and the error atlas live on the{' '}
          <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">
            validation page
          </a>
          .
        </figcaption>
      </figure>
      <h2>On the photon sphere</h2>
      <Renderer
        scene="scenes/photon-sphere.json"
        poster="images/photon-sphere-oracle.png"
        width={320}
        height={180}
        alt="The left half of the image is black, the right half holds the whole sky, smeared into stripes near the dividing line."
        caption="The camera on the photon sphere, r = 3 M, looking tangent to the circular light orbit: the shadow fills half the sky."
      />
    </SitePage>
  );
}

mount(
  'black-hole.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
