// Showcase Demo 1 (a black hole the reader flies around, task T14),
// Showcase Demo 2 (the Interstellar accretion disk, task T15), the Event
// Horizon Telescope comparison, and then the validation figures of task T8,
// each showing its still until it scrolls into view and the GPU renders it live.

import { StrictMode } from 'react';

import { InterstellarSection } from './components/InterstellarView';
import { OrbitView } from './components/OrbitView';
import { photoBlackHole, photoEngine } from './components/photo-sky';
import { Renderer } from './components/Renderer';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { TelescopeSection } from './components/TelescopeView';
import { mount } from './mount';
import './page.css';

function Page() {
  return (
    <main>
      <SiteNav current="black-hole" />
      <h1>Fly around a black hole</h1>
      <p>
        Every pixel below is a light ray traced backwards from the camera through the curved
        spacetime of a black hole of mass M, until it reaches the sky or falls in.{' '}
        <strong>Drag the picture</strong> to fly around the hole (Shift-drag looks around), and
        scroll or pinch to move closer: your graphics card traces a preview as you move, then
        refines to the full picture once the camera rests.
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
      <p>
        Further down this page: <a href="#interstellar">the Interstellar view</a> (a spinning black
        hole with a glowing accretion disk, as the film showed it and as physics predicts) and{' '}
        <a href="#telescope">our black hole beside the real image</a> (compared at the same angular
        scale with the Event Horizon Telescope&rsquo;s images of M87* and Sagittarius A*). Next
        door: <a href="two-black-holes.html">two black holes at once</a> (each bending the
        other&rsquo;s shadow), <a href="lattice.html">gravity as flowing space</a> (a 3D cubic
        lattice of dot
        particles bending and streaming into the event horizon at light speed),{' '}
        <a href="gravitational-wave.html">the gravitational wave of two orbiting black holes</a> (a
        spiral of stretching and squeezing through the same lattice),{' '}
        <a href="wormhole.html">through a wormhole</a> (into another universe, and a look back at
        this one), <a href="hole-to-wormhole.html">from black hole to wormhole</a> (one slider
        that opens a tunnel in the hole),{' '}
        <a href="voyage.html">inside a warp bubble</a> (accelerating near light speed and beyond
        toward a spiral galaxy, then coming to a stop), and <a href="s4.html">the S4 hover test</a>
        , a disc over the desert at Papoose Lake as Bob Lazar describes it, inside a warp bubble
        you can tune live.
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
      <h2>On the photon sphere</h2>
      <Renderer
        scene="scenes/photon-sphere.json"
        poster="images/photon-sphere-oracle.png"
        width={320}
        height={180}
        alt="The left half of the image is black, the right half holds the whole sky, smeared into stripes near the dividing line."
        caption="The camera on the photon sphere, r = 3 M, looking tangent to the circular light orbit: the shadow fills half the sky."
      />
      <SiteFooter />
    </main>
  );
}

mount(
  'black-hole.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
