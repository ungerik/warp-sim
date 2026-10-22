// The one-page shell of the component (task T8): the black-hole scene and,
// further down, the camera on the photon sphere, each the oracle's still
// until it scrolls into view and the GPU renders it live. Explainer page 1
// (task T10) grows from here.

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { Renderer } from './components/Renderer';
import './page.css';

function Page() {
  return (
    <main>
      <p className="product">warp-sim</p>
      <h1>A black hole, rendered live</h1>
      <p>
        Every pixel below is a light ray traced backwards from the camera through the curved
        spacetime of a black hole of mass M, until it reaches the sky (a numbered grid of 10°
        cells) or falls in. The picture first shown is the <strong>f64 oracle's</strong> still,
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
      <p className="spacer">
        Only one figure on a page renders live at a time; the others show the oracle's still until
        you scroll to them.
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
 * `?scene=sizes/black-hole-1920x1080.json` shows that scene alone, for
 * qualifying the live canvas on a browser (tests/e2e/webgpu.spec.ts); its
 * poster is `?poster=` when given. Only the site's own files qualify: a
 * scene under scenes/ and a still under images/, so a link cannot put
 * another site's image under the label "f64 oracle still".
 */
function Single({ scene, poster }: { scene: string; poster: string }) {
  return (
    <main>
      <Renderer scene={scene} poster={poster} alt={`The scene ${scene}`} />
    </main>
  );
}

const SCENE_PATH = /^[a-z0-9-]+(?:\/[a-z0-9-]+)*\.json$/;
const POSTER_PATH = /^images\/[a-z0-9-]+\.png$/;

const query = new URLSearchParams(location.search);
const scene = query.get('scene');
const poster = query.get('poster') ?? '';
const root = document.getElementById('root');
if (!root) throw new Error('index.html has no #root');
createRoot(root).render(
  <StrictMode>
    {scene && SCENE_PATH.test(scene) ? (
      <Single scene={`scenes/${scene}`} poster={POSTER_PATH.test(poster) ? poster : ''} />
    ) : (
      <Page />
    )}
  </StrictMode>,
);
