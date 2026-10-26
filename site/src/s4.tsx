// Showcase Demo 6, the S4 hover test (docs/designs/s4-demo.md): the desert
// in front of the S4 hangar doors at Papoose Lake as Bob Lazar describes
// them, and his "Sport Model" hovering above it. The reader walks around it
// or orbits it, and moves the sun, the craft's height and its tilt. The
// warp bubble and its dials come with task T21.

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
        hovering a few metres above the ground. No public source confirms the site or the craft:
        this is his account, rendered. Every pixel is a light ray traced backwards from the camera
        until it reaches the sky, the ground, a plant or the hull. Fly around the craft, walk up
        to it and stand under it, and drag the sun through the day.
      </p>
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={prepareStart}
        preparingNote="loading the terrain, 2.7 MB"
        alt="A metal disc hovering a few metres above a desert floor with low shrubs and Joshua trees, a row of hangar doors cut into a hill behind it on the right."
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
      <p>
        So far the spacetime here is flat: light runs in straight lines. Next, the craft gets the warp
        bubble Lazar describes, and dials for its size, its wall, how fast space streams through it
        and how slowly its clocks run.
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
