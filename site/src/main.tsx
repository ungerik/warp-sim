// The site's landing page: what warp-sim shows, its topics with a card for
// each page (siteMap.ts), and how we know the pictures are right.
//
// Also keeps the `?scene=sizes/...json` single-figure qualification route
// used by the browser test suite.

import { type ReactNode, StrictMode } from 'react';

import { Renderer } from './components/Renderer';
import { SitePage } from './components/SitePage';
import { mount } from './mount';
import { EDITOR, REPOSITORY, type SiteEntry, type SiteTopic, TOPICS } from './siteMap';
import './page.css';
import './landing.css';

function Card({ entry }: { entry: SiteEntry }) {
  return (
    <article className="card">
      <img src={`art/${entry.image}.webp`} alt="" width={960} height={540} loading="lazy" />
      <h3>
        <a href={entry.href}>{entry.label}</a>
      </h3>
      <p>{entry.line}</p>
    </article>
  );
}

function Topic({ topic, entries = topic.entries, children }: { topic: SiteTopic; entries?: readonly SiteEntry[]; children?: ReactNode }) {
  const heading = `topic-${topic.id}`;
  return (
    <section className="topic" aria-labelledby={heading}>
      <h2 id={heading}>{topic.label}</h2>
      <p>{topic.lead}</p>
      <div className="cards" data-cards={entries.length}>
        {entries.map((e) => (
          <Card key={e.href} entry={e} />
        ))}
      </div>
      {children}
    </section>
  );
}

/** The headline over the black hole: in a wide window that is the sky behind every page, which only this page leaves clear (landing.css). */
function Hero() {
  return (
    <div className="hero">
      <div
        className="hero-picture"
        role="img"
        aria-label="A black hole’s shadow with a glowing disk of gas across it, before stars and glowing clouds. Gravity bends the disk’s far side up over the top of the shadow and down under it; the side turning towards us blazes white, the other fades to dark orange."
      />
      <div className="hero-text">
        <h1>See what bent space looks like</h1>
        <p>
          Fly around black holes, through wormholes and past the speed of light. Your graphics card
          traces every pixel&rsquo;s light ray through curved spacetime, live.
        </p>
        <a href="black-hole.html">Fly around a black hole</a>
      </div>
    </div>
  );
}

function LandingPage() {
  const demos = TOPICS.slice(0, -1);
  const explainer = TOPICS[TOPICS.length - 1];
  return (
    <SitePage page="home" className="landing" lead={<Hero />}>
      <p className="landing-note">
        The scenes run live in browsers with WebGPU (Chrome, Edge, or Safari and Firefox with WebGPU
        enabled) and show the project&rsquo;s own stills everywhere else.
      </p>
      {demos.map((t) => (
        <Topic key={t.id} topic={t} />
      ))}
      <Topic topic={explainer} entries={[...explainer.entries, EDITOR]}>
        <p>
          <code>warp-sim</code> is a General Relativity ray tracer. Its formulas are checked by computer
          algebra, and its test pictures pixel by pixel against a slower program that computes with
          twice as many digits; pictures not checked that way yet are labelled as previews. It is
          written in Rust and WGSL, and the source is on{' '}
          <a href={REPOSITORY}>GitHub</a>.
        </p>
      </Topic>
    </SitePage>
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
