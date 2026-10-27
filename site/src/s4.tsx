// Showcase Demo 6, the S4 hover test (docs/designs/s4-demo.md): the desert
// in front of the S4 hangar doors at Papoose Lake as Bob Lazar describes
// them, and his "Sport Model" hovering above it in a warp bubble. The reader
// walks around it or orbits it, moves the sun, the craft's height and its
// tilt, and tunes the bubble with its presets and five dials.

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { ground } from './components/ground';
import { OrbitView } from './components/OrbitView';
import { fetchAssets } from './live/assets';
import './page.css';

/**
 * The height assets the scene stands on, fetched once the scene file is;
 * afresh after a start that failed.
 */
async function prepareStart(sceneUrl: string, sceneJson: string, again: boolean) {
  return { assets: await fetchAssets(sceneUrl, sceneJson, again) };
}

function Page() {
  return (
    <main>
      <p className="product">
        <a href="./">warp-sim</a>
      </p>
      <h1>The S4 hover test</h1>
      <p>
        A desert floor in front of the hangar doors cut into a hill at Papoose Lake, Nevada, as Bob
        Lazar describes the site he calls S4, and the disc he calls the Sport Model, 16 m across,
        hovering a few metres above the ground in a warp bubble. No public source confirms the site
        or the craft: this is his account, rendered. Every pixel is a light ray traced backwards
        from the camera through the bubble's curved spacetime until it reaches the sky, the ground,
        a plant or the hull. Fly around the craft, walk up to it and stand under it, drag the sun
        through the day, and tune the bubble.
      </p>
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={prepareStart}
        preparingNote="loading the terrain, 2.7 MB"
        // The desert's previews trace the ground, plants and hull: 30 a
        // second keeps them larger on most GPUs.
        previewTarget={30}
        alt="A metal disc hovering above a desert floor with low shrubs and Joshua trees, magnified inside a dome of bent light that refracts the desert behind it, a row of hangar doors cut into a hill on the right."
        caption={
          <>
            The ground is the real elevation of the east shore of Papoose Lake (USGS 3D Elevation
            Program, public domain); the lakebed's and the hill's colours follow Sentinel-2
            imagery of the site (contains modified Copernicus Sentinel data 2026); the plants and
            the doors are made up after Lazar's account and the 2026 documentary{' '}
            <i>S4: The Bob Lazar Story</i>. The still shown until your GPU takes over is the same
            view rendered by <code>warp-sim render</code>.
          </>
        }
      />
      {/* The bubble's "preview" label links here. */}
      <p id="bubble-preview">
        The bubble is Miguel Alcubierre's warp bubble (
        <a href="https://arxiv.org/abs/gr-qc/0009013">arXiv:gr-qc/0009013</a>) with its centre held
        still: space streams through it instead of carrying it along, and clocks inside may run at
        their own rate. Its radius sets what it holds, its wall how sharply it bends light at its
        edge. Where its clocks run slow, light slows too and the bubble is a lens that magnifies the
        craft; where space streams through it, the scene behind is dragged along the flow, and once
        the flow outruns light a horizon forms, black, where no light gets out. With no flow and
        clocks at their usual rate it is flat space again. The bubble is a <i>preview</i>: its
        spacetime passes its symbolic check, but the validation that checks the renderer pixel by
        pixel against a slow reference has not run on it yet.
      </p>
      <p>
        Sunlit surfaces keep their colours: the ground, the hangar and the hull are at rest, so
        sunlight shifted on its way into the bubble is shifted back on its way out to the camera;
        what changes is where things appear. Where space streams faster than light no one can stand
        still, so the camera stays where it streams at under nine tenths of light&rsquo;s speed. And Lazar's &ldquo;the craft just turned into
        sky&rdquo;, seen from right below it, would need a cloaking shell of bent space, which this
        bubble is not.
      </p>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('s4.html has no #root');
createRoot(root).render(
  <StrictMode>
    <Page />
  </StrictMode>,
);
