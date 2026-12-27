// The site's landing page: a quick overview of warp-sim and its
// interactive WebGPU demos (DEMOS below), followed by pointers to the two
// explainers (how a picture is traced, the engine), the spacetime editor, and
// validation evidence.
//
// Also keeps the `?scene=sizes/...json` single-figure qualification route
// used by the browser test suite.

import { type ReactNode, StrictMode } from 'react';

import { Renderer } from './components/Renderer';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { mount } from './mount';
import './page.css';
import './landing.css';

interface DemoCardSpec {
  id: string;
  href: string;
  eyebrow: string;
  title: string;
  description: ReactNode;
  cta: string;
  image: string;
  alt: string;
  tags: readonly string[];
  featured?: boolean;
}

const DEMOS: readonly DemoCardSpec[] = [
  {
    id: 'voyage',
    href: 'voyage.html',
    eyebrow: 'Featured demo · Preview · Alcubierre warp bubble',
    title: 'Inside a warp bubble: near light speed and beyond',
    description:
      'Look out from a spaceship cockpit accelerating from rest past the speed of light toward a spiral galaxy through a 3D starfield. Watch full Planck-spectrum blueshift lift cold infrared stars and distant galaxies into view ahead, look back to see a black superluminal horizon tear open at 1\u2009c, and compare directly against a Special-Relativity rocket.',
    cta: 'Launch warp voyage →',
    image: 'demo/voyage.png',
    alt: 'View from inside a spaceship warp bubble traveling faster than light toward a glowing blue-shifted spiral galaxy surrounded by 3D stars and the Milky Way.',
    tags: ['0 → 100 c', 'HDR Planck Doppler', 'Superluminal horizon', 'vs. SR rocket'],
    featured: true,
  },
  {
    id: 'black-hole',
    href: 'black-hole.html',
    eyebrow: 'Schwarzschild & Kerr · Oracle-verified · Interstellar & EHT',
    title: 'Fly around a black hole',
    description:
      'Orbit a Schwarzschild black hole down to 2.001\u2009M near the event horizon, inspect the Einstein ring and photon sphere, put your own photo, 360° panorama or webcam behind the hole, toggle flat space for comparison, or switch to the numbered 10° grid sky verified pixel by pixel against our f64 CPU oracle. Below it: the Interstellar accretion disk (as film and physics show it) and our simulation compared side by side with real Event Horizon Telescope images of M87* and Sagittarius A*.',
    cta: 'Explore the black hole →',
    image: 'demo/interstellar-physics.png',
    alt: "A black shadow with a thin glowing disk across its middle, lopsided as physics says: the side turning towards the camera blazes cream white, the side turning away fades to dim orange; the far side of the disk is bent up over the top of the shadow and down under its bottom.",
    tags: ['Schwarzschild & Kerr', 'f64 oracle proof', 'Interstellar disk', 'EHT real images'],
  },
  {
    id: 'two-black-holes',
    href: 'two-black-holes.html',
    eyebrow: 'Majumdar–Papapetrou metric · Oracle-verified · Mathematical model',
    title: 'Two black holes at once',
    description:
      'Fly around two black holes, move them apart and together, and shift mass from one to the other. Each bends the light on its way to the other, so a thin second shadow of the other hole hangs beside each, with a thinner one outside it, without end. The spacetime is an exact solution for black holes that electric charge holds at rest.',
    cta: 'Fly around the pair →',
    image: 'demo/two-black-holes.png',
    alt: 'Two black-hole shadows side by side in front of stars, one coloured orange and one blue, each flattened towards the other, with a thin crescent of the other colour outside each.',
    tags: ['Which hole took the light', 'Shadows in shadows', 'Separation and mass dials', 'Flat-space toggle'],
  },
  {
    id: 'lattice',
    href: 'lattice.html',
    eyebrow: 'Preview · Gullstrand–Painlevé river model · Schwarzschild & Kerr',
    title: 'Gravity as flowing space: cubes falling into a black hole',
    description: (
      <>
        Subdivide 3D space into cubes whose edges are marked with glowing dot particles, inspired by{' '}
        <a href="https://www.youtube.com/@ScienceClicEN">ScienceClic English</a>. Watch straight
        cube lines bend dynamically inward as gravity pulls space into the event horizon at{' '}
        <code>v = &radic;(2M/r)</code>&mdash;reaching light speed at 2&thinsp;M and exceeding it
        inside&mdash;while every pixel is traced through curved spacetime.
      </>
    ),
    cta: 'Watch space flow in →',
    image: 'demo/lattice.png',
    alt: 'A 3D cubic lattice of glowing dot particles bending and flowing into a pitch-black black hole against starry space.',
    tags: ['3D dot lattice', 'v = c at horizon', 'Dynamic infall', 'Flat-space toggle'],
  },
  {
    id: 'gravitational-wave',
    href: 'gravitational-wave.html',
    eyebrow: 'Preview · Quadrupole formula · Two equal black holes',
    title: 'Gravitational waves from two orbiting black holes',
    description:
      'Two black holes circle each other and send a two-armed spiral of stretched and squeezed space outward through a lattice of cubes, at the speed of light. Move the holes closer, scrub time, or let the orbit shrink and hear the pitch rise.',
    cta: 'Watch the wave travel →',
    image: 'demo/gravitational-wave.png',
    alt: 'A layer of cubes made of glowing lines around two small black holes, coloured in a two-armed spiral of orange and blue.',
    tags: ['Two black holes', 'Stretch and squeeze', 'Shrinking orbit', 'Sound'],
  },
  {
    id: 'wormhole',
    href: 'wormhole.html',
    eyebrow: 'Preview · Interstellar & Ellis wormholes',
    title: 'Through a wormhole, into another universe',
    description:
      'A wormhole’s mouth is a ball hanging in space with another universe’s whole sky inside. Fly in, look around in the throat where half your sky is each universe, and come out where you chose: at a gas giant, under another sky, or before a spinning black hole. Take the film Interstellar’s wormhole, lengthen its tunnel until the far sky repeats in rings, or switch to Ellis’s of 1973.',
    cta: 'Fly through the wormhole →',
    image: 'demo/wormhole.png',
    alt: 'A wormhole’s mouth as a ball in a starry sky beside a ringed gas giant: inside it the sky of another universe with a striped planet and its broad ring, around it the Milky Way bent into a ring.',
    tags: ['Fly through', 'Two skies', 'Interstellar’s metric', 'Einstein rings'],
  },
  {
    id: 'hole-to-wormhole',
    href: 'hole-to-wormhole.html',
    eyebrow: 'Preview · Simpson–Visser black bounce',
    title: 'From black hole to wormhole',
    description:
      'What if space inside a black hole did not shrink to a point, but opened into a tunnel? Widen it with a slider: for a long time nothing shows, and then the dark disc becomes a window. A map beside the picture follows the light of any pixel, a beacon you drop in shows what can come back, and a dividing line compares it with a plain black hole.',
    cta: 'Open the black hole →',
    image: 'demo/hole-to-wormhole.png',
    alt: 'A round window in a starry sky where a black hole’s dark disc would be: in it the reddish clouds of another sky, repeated in rings, around it the Milky Way bent into an arc beside a ringed planet.',
    tags: ['One slider', 'Follow the light', 'Drop a beacon', 'River of space'],
  },
  {
    id: 's4',
    href: 's4.html',
    eyebrow: 'Preview · Papoose Lake, Nevada · Bob Lazar’s account',
    title: 'The S4 hover test',
    description: (
      <>
        Walk and orbit around the 16&thinsp;m &ldquo;Sport Model&rdquo; disc hovering over real USGS
        terrain in front of the S4 hangar doors inside a tunable Alcubierre warp bubble, after Bob
        Lazar&rsquo;s account and the 2026 documentary{' '}
        <a href="https://projectgravitaur.com/">
          <i>S4: The Bob Lazar Story</i>
        </a>{' '}
        (<a href="https://www.imdb.com/title/tt37605896/">IMDb</a>). Adjust bubble radius, flow, and
        clock rate, drag the sun into night, and test Lazar&rsquo;s Omicron, Delta, and Heart
        amplifier presets.
      </>
    ),
    cta: 'Open the S4 hover test →',
    image: 'demo/s4/papoose.png',
    alt: 'A metal disc hovering above a desert floor with Joshua trees and S4 hangar doors cut into a hill, magnified inside a warp-bubble lens.',
    tags: ['USGS 3DEP terrain', 'Lensed shadows', 'Lazar presets'],
  },
];

function DemoCard({ demo }: { demo: DemoCardSpec }) {
  return (
    <article className={demo.featured ? 'demo-card demo-card-featured' : 'demo-card'}>
      <div className="demo-media">
        <img
          src={demo.image}
          alt={demo.alt}
          width={1280}
          height={720}
          loading={demo.featured ? undefined : 'lazy'}
        />
      </div>
      <div className="demo-body">
        <p className="demo-eyebrow">{demo.eyebrow}</p>
        <h3 className="demo-title">
          <a className="demo-link" href={demo.href}>
            {demo.title}
          </a>
        </h3>
        <p className="demo-desc">{demo.description}</p>
        <ul className="demo-tags" aria-label="Highlights">
          {demo.tags.map((tag) => (
            <li key={tag}>{tag}</li>
          ))}
        </ul>
        <span className="demo-cta" aria-hidden="true">
          {demo.cta}
        </span>
      </div>
    </article>
  );
}

function LandingPage() {
  const [featured, ...others] = DEMOS;
  return (
    <main className="landing">
      <SiteNav current="home" />
      <h1>A visual exploration of spacetime manipulation</h1>
      <p>
        <code>warp-sim</code> is a General Relativity ray tracer and spacetime laboratory that runs
        live on your GPU in the browser. Every pixel is a light ray traced backwards through curved
        spacetime&mdash;warp bubbles, black holes, and custom metrics&mdash;paired with an offline
        double-precision (<code>f64</code>) CPU reference oracle and symbolic SymPy checks so you
        can see both what bent space looks like and how we know the picture is right.
      </p>
      <p className="landing-note">
        Interactive demos run in real time on browsers with WebGPU (Chrome, Edge, or Safari and
        Firefox with WebGPU enabled) and show project-rendered stills everywhere else.
      </p>

      <section className="landing-section" aria-labelledby="demos-heading">
        <h2 id="demos-heading" className="landing-section-heading">
          Interactive demos
        </h2>
        <DemoCard demo={featured} />
        <div className="demo-grid">
          {others.map((demo) => (
            <DemoCard key={demo.id} demo={demo} />
          ))}
        </div>
      </section>

      <section className="landing-section" aria-labelledby="workbench-heading">
        <h2 id="workbench-heading" className="landing-section-heading">
          Under the hood
        </h2>
        <div className="project-grid">
          <article className="project-card">
            <h3>How a picture is traced</h3>
            <p>
              Watch the renderer follow every pixel&rsquo;s light ray around a black hole and through a
              warp bubble: how a ray is cut into steps, how it skips empty space and terrain, and how
              thousands of rays share the GPU.
            </p>
            <div className="project-card-links">
              <a href="raytracing.html">Watch the rays →</a>
            </div>
          </article>
          <article className="project-card">
            <h3>How the engine works</h3>
            <p>
              An interactive technical walkthrough of the symbolic metric compiler, the rotating
              Kerr gate, Tier-2 curvature and energy-condition diagnostics, and the cubic B-spline
              sampled backend.
            </p>
            <div className="project-card-links">
              <a href="engine.html">Read the explainer →</a>
            </div>
          </article>
          <article className="project-card">
            <h3>Spacetime editor</h3>
            <p>
              Explore Kerr black holes or compose shift and lapse lobes live, then inspect curvature
              slices, weak energy condition margins, null and timelike geodesics, and tile-by-tile{' '}
              <code>f64</code> oracle diffs.
            </p>
            <div className="project-card-links">
              <a href="editor.html">Open the editor →</a>
            </div>
          </article>
          <article className="project-card">
            <h3>Validation &amp; source</h3>
            <p>
              Analytic metrics are checked against SymPy (40–120 digit symbolic evaluation,{' '}
              <code>1e-10</code> tolerance), the GPU renderer is checked pixel by pixel against our{' '}
              <code>f64</code> CPU oracle, and Gyoto cross-checks 58 probe rays against the oracle.
              Written in Rust and WGSL, with a native CLI.
            </p>
            <div className="project-card-links">
              <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">
                Validation report →
              </a>
              <a href="https://github.com/ungerik/warp-sim">GitHub →</a>
            </div>
          </article>
        </div>
      </section>
      <SiteFooter />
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

// The prerendered page is the landing page; a single figure renders afresh.
// Until the script has run, ?scene= shows the landing page: it is a route
// for the tests and for checking one scene, which no page links to, and the
// page's canonical URL keeps crawlers on the landing page.
const scene = import.meta.env.SSR ? null : new URLSearchParams(location.search).get('scene');
const single = scene !== null && SCENE_PATH.test(scene);
mount(
  'index.html',
  <StrictMode>{single ? <Single scene={`scenes/${scene}`} /> : <LandingPage />}</StrictMode>,
  { hydrate: !single },
);
