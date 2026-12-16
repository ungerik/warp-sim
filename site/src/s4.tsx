// Showcase Demo 6, the S4 hover test (docs/designs/s4-demo.md): the desert
// in front of the S4 hangar doors at Papoose Lake as Bob Lazar describes
// them, and his "Sport Model" hovering above it in a warp bubble. The reader
// walks around it or orbits it, moves the sun (into the night), the craft's
// height and its tilt, turns on the corona, and tunes the bubble with its
// presets, Lazar's configurations and five dials.

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { ground } from './components/ground';
import { OrbitView } from './components/OrbitView';
import { SiteNav } from './components/SiteNav';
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
      <SiteNav current="s4" />
      <h1>The S4 hover test</h1>
      <p>
        A desert floor in front of the hangar doors cut into a hill at Papoose Lake, Nevada, as Bob
        Lazar describes the site he calls S4 &mdash; featured in the 2026 documentary{' '}
        <a href="https://projectgravitaur.com/">
          <i>S4: The Bob Lazar Story</i>
        </a>{' '}
        (<a href="https://www.imdb.com/title/tt37605896/">IMDb</a>) &mdash; and the disc he calls
        the Sport Model, 16 m across, hovering a few metres above the ground in a warp bubble. No
        public source confirms the site or the craft: this is his account, rendered. Every pixel is
        a light ray traced backwards from the camera through the bubble's curved spacetime until it
        reaches the sky, the ground, a plant or the hull. <strong>Drag the picture</strong> to fly
        around the craft and scroll or pinch to come closer; switch off <em>Orbit the craft</em> to
        walk up to it and stand under it, where dragging looks around and scrolling walks. Below the
        picture, move the sun through the day and tune the bubble.
      </p>
      <p className="page-note">
        <strong>A preliminary experiment.</strong> The warp bubble around the craft and its
        parameters (radius, flow, clock rate and the amplifier presets) are first guesses, not yet
        tuned to reproduce what Lazar describes seeing. Expect them to change as we work toward a
        faithful picture of his account.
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
            <a href="https://projectgravitaur.com/">
              <i>S4: The Bob Lazar Story</i>
            </a>{' '}
            (<a href="https://www.imdb.com/title/tt37605896/">IMDb</a>). The still shown until your
            GPU takes over is the same view rendered by <code>warp-sim render</code>.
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
        what changes is where things appear. The light that falls on them bends too: the shadow
        ray from each point towards the sun, and the hull&rsquo;s reflection, are traced through the
        bubble like the camera&rsquo;s rays, so seen through a lens the craft&rsquo;s shadow is the
        lens&rsquo;s image of it (only the sun&rsquo;s main image is looked for). Where space streams
        faster than light no one can stand still, so the camera stays where it streams at under
        nine tenths of light&rsquo;s speed. And Lazar&rsquo;s &ldquo;the craft just turned into
        sky&rdquo;, seen from right below it, would need a cloaking shell of bent space, which no
        bubble here is.
      </p>
      {/* Lazar's presets: every claim with its source (docs/research/lazar-s4-optical-claims.md). */}
      <h2 id="lazar">Lazar&rsquo;s amplifiers</h2>
      <p>
        Lazar says the craft has &ldquo;three gravity amplifiers on the bottom&rdquo; that
        &ldquo;focus &hellip; on the point they want to go to&rdquo; (radio, November 1989,{' '}
        <a href="https://mirror.cyberbits.eu/textfiles.com/ufo/area516.ufo">transcript</a>); with all
        three in use the craft is &ldquo;in the Delta configuration&rdquo;, with one in the Omicron
        (<a href="https://sozai.app/transcript/lazar-tape-government-bible-1991/">The Lazar Tape</a>,
        1991), and to hover it uses one and tucks the other two inside (Omni, 1994, quoted in Tom
        Mahood&rsquo;s{' '}
        <a href="https://otherhand.org/home-page/area-51-and-other-strange-places/bluefire-main/bluefire/the-bob-lazar-corner/the-word-of-bob/">
          The Word of Bob
        </a>
        ). In a lab he saw an &ldquo;intense gravitational area&rdquo; make &ldquo;a small little
        black disk&rdquo;, &ldquo;the bending of the light&rdquo; (KLAS-TV, December 1989, same
        compilation). The presets draw each amplifier&rsquo;s field as a small warp bubble under the
        belly. Omicron&rsquo;s streams down faster than its slowed light can climb, so light that
        enters never leaves: a black disk under the craft. Delta&rsquo;s three flow towards one point
        below it. At &ldquo;maximum distortion&rdquo; he says the field surrounds the disc and
        &ldquo;folds over into almost a heart shape around the top of the disc&rdquo;, so that
        &ldquo;the disc can&rsquo;t be seen from any vantage point&rdquo; (The Lazar Tape; &ldquo;a heart
        shaped gravitational distortion&rdquo; on{' '}
        <a href="https://singjupost.com/transcript-bob-lazar-jeremy-corbell-on-joe-rogan-podcast-1315/">
          Joe Rogan #1315
        </a>
        , 2019). The Heart preset is a bubble of that shape, dimpled above the craft, whose fast
        clocks spread light like a diverging lens: the craft shrinks almost out of sight, but it does
        not vanish. These are pictures of his words, not a model of how his craft would work.
      </p>
      <p id="corona">
        The corona is not general relativity. Lazar says the bottom of the craft &ldquo;glowed blue
        and began to hiss like &hellip; high voltage&rdquo; before it lifted off (KLAS-TV, November
        1989,{' '}
        <a href="https://mirror.cyberbits.eu/textfiles.com/ufo/area512.ufo">transcript</a>), &ldquo;a
        little corona discharge from the bottom&rdquo; that was gone a few metres up (Joe Rogan
        #1315). Turned on, it is a layer of glowing air painted under the belly, with straight
        light on the ground below. The one thing general relativity adds to it: light given off
        where clocks run slow reaches the camera redder and dimmer, so inside the Omicron lobe&rsquo;s
        wall the blue glow runs through the spectrum before the horizon swallows it.
      </p>
      <p>
        By night the sky is Demo 1&rsquo;s star field and Milky Way, made up rather than the real sky,
        shown as a long exposure would show it. The bright light Gene Huff and others watched rise
        over the ridge from Groom Lake Road was seen at night (Mahood&rsquo;s{' '}
        <a href="https://otherhand.org/home-page/area-51-and-other-strange-places/bluefire-main/bluefire/the-bob-lazar-corner/the-lazar-synopsis/">
          Lazar synopsis
        </a>
        ).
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
