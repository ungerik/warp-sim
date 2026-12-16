// The site's front page: the showcase's Demo 1, a black hole the
// reader flies around (task T14), then the figures of task T8, each the
// oracle's still until it scrolls into view and the GPU renders it live.
// Explainer page 1 (task T10) and the demo gallery (task T19) grow from here.

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { OrbitView } from './components/OrbitView';
import { Renderer } from './components/Renderer';
import './page.css';

function Page() {
  return (
    <main>
      <p className="product">
        warp-sim <span aria-hidden="true">·</span> <a href="voyage.html">Warp bubble voyage</a>{' '}
        <span aria-hidden="true">·</span> <a href="s4.html">S4 hover test</a>{' '}
        <span aria-hidden="true">·</span> <a href="engine.html">How the engine works</a>{' '}
        <span aria-hidden="true">·</span> <a href="editor.html">Editor</a>
      </p>
      <h1>Fly around a black hole</h1>
      <p>
        Every pixel below is a light ray traced backwards from the camera through the curved
        spacetime of a black hole of mass M, until it reaches the sky or falls in. Your own
        graphics card traces them as you move: a preview while the view changes, as sharp as it
        can trace in time, the full picture once it rests.
      </p>
      <OrbitView
        scene="demo/black-hole.json"
        poster="demo/black-hole.png"
        width={1280}
        height={720}
        alt="A black disc, the shadow of the black hole, inside a ring of stars and a band of the Milky Way bent around it."
        caption={
          <>
            A Schwarzschild black hole in front of a star field. The stars and the Milky Way are
            made up (a procedural sky, the same in every direction you look, not the real one);
            the bending of their light is computed. The still shown until your GPU takes over is
            the same view rendered by <code>warp-sim render</code>.
          </>
        }
      />
      <p>
        Wherever you move it, the camera then hovers at that distance from the hole, which near
        the horizon takes a rocket: light from the whole sky crowds into a shrinking disc
        overhead. The closest view
        allowed, 2.001 M, is where the GPU's single precision still traces every ray to the sky
        or into the hole; the farthest, 5000 M, is half the radius of the sphere the sky is
        painted on.
      </p>
      <p>
        Next door: <a href="voyage.html">inside a warp bubble</a> (accelerating near light speed
        and beyond toward a spiral galaxy, and coming to a stop), and{' '}
        <a href="s4.html">the S4 hover test</a>, a disc over the desert at Papoose Lake as Bob
        Lazar describes it, inside a warp bubble you can tune live.
      </p>
      <h2>How we know the picture is right</h2>
      <p>
        The same black hole with the sky replaced by a numbered grid of 10° cells, so every
        distortion is readable. The picture first shown is the <strong>f64 oracle's</strong> still,
        computed on a CPU in double precision; if your browser offers WebGPU, your own graphics
        card then traces the same scene in single precision and paints it over the still as its
        rays finish. How the two are compared, and how close they come, is on the{' '}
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
        scroll to them and the one rendering live is mostly off the screen.
      </p>
      <h2>On the photon sphere</h2>
      <Renderer
        scene="scenes/photon-sphere.json"
        poster="images/photon-sphere-oracle.png"
        width={320}
        height={180}
        alt="The left half of the image is black, the right half holds the whole sky, smeared into stripes near the dividing line."
        caption="The camera on the photon sphere, r = 3M, looking along the orbit light could circle: the shadow fills half the sky."
      />
    </main>
  );
}

/**
 * `?scene=sizes/black-hole-1920x1080.json` shows that scene alone, without
 * a poster, for qualifying the live canvas on a browser
 * (tests/e2e/webgpu.spec.ts). Only a scene under scenes/ qualifies, and no
 * still is shown, so a link cannot put another image under the label
 * "f64 oracle still".
 */
function Single({ scene }: { scene: string }) {
  return (
    <main>
      <Renderer scene={scene} poster="" alt={`The scene ${scene}`} />
    </main>
  );
}

const SCENE_PATH = /^[a-z0-9-]+(?:\/[a-z0-9-]+)*\.json$/;

const scene = new URLSearchParams(location.search).get('scene');
const root = document.getElementById('root');
if (!root) throw new Error('index.html has no #root');
createRoot(root).render(
  <StrictMode>
    {scene && SCENE_PATH.test(scene) ? <Single scene={`scenes/${scene}`} /> : <Page />}
  </StrictMode>,
);
