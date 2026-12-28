// From black hole to wormhole: the black bounce of Simpson & Visser (2019,
// arXiv:1812.07114), one formula whose one number, the width of a tunnel,
// leads from Schwarzschild's black hole to a wormhole that can be crossed.
// The page's subject is what that changes, where, and who can tell.

import { type ReactNode, StrictMode } from 'react';

import { holeToWormhole } from './components/hole-to-wormhole';
import { OrbitView } from './components/OrbitView';
import { RiverFigure } from './components/river-figure';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { mount } from './mount';
import './page.css';

/** A still of a scene file beside the claim it shows, rendered by `warp-sim render`. */
function Still({ name, alt, children }: { name: string; alt: string; children: ReactNode }) {
  return (
    <figure className="warp-figure">
      <img src={`demo/${name}.png`} width={1280} height={720} loading="lazy" alt={alt} />
      <figcaption className="warp-caption">
        {children} (<a href={`demo/${name}.json`}>scene file</a>)
      </figcaption>
    </figure>
  );
}

function Page() {
  return (
    <main>
      <SiteNav current="hole-to-wormhole" />
      <h1>From black hole to wormhole</h1>
      <p>
        In a black hole, space shrinks to a point. Suppose it stopped just short: instead of the
        point there is a <strong>narrowest place, a throat</strong>, and behind it space widens
        again into another universe. How wide would that throat have to be before you could tell
        from outside? The slider under the picture sets its width, <code>a</code>. The answer is a
        surprise: up to <code>a = 2 m</code> the picture stays the same black disc. One step
        further the disc <strong>becomes a window</strong>.
      </p>
      <OrbitView
        scene="demo/hole-to-wormhole.json"
        poster="demo/hole-to-wormhole.png"
        width={1280}
        height={720}
        model={holeToWormhole}
        previewTarget={30}
        alt="A round window in a starry sky, where a black hole's dark disc would be. In it are the reddish clouds of another sky, repeated in rings towards the edge; around it our own Milky Way is bent into a broad arc beside the warped image of a ringed planet."
        caption={
          <>
            What a camera sees that hovers near the hole. Over the right half of its picture (on a
            narrow screen, below it) lies a map of the space it looks into, with some of the light
            rays that make the dashed middle row of the picture. Lengths are in units of <code>m</code>, the hole&rsquo;s mass as a
            length: 1.5&thinsp;km for the Sun&rsquo;s mass. The camera hovers where a circle round
            the hole is <code>2&pi; &middot; 20 m</code> long. The skies are painted, the light&rsquo;s way
            is computed. This page is a <strong>preview</strong>.
          </>
        }
      />
      <h2>Why it stays black, and then does not</h2>
      <p>
        Every pixel shows the place its light set out from. Point at the picture and the map shows that
        light&rsquo;s way. Outside the disc it comes from our own sky, bent. Inside the disc it
        leads down into the hole, and there everything depends on one circle, the{' '}
        <strong>horizon</strong>, where a circle round the hole is <code>2&pi; &middot; 2 m</code>{' '}
        long. No light climbs out through it. As long as the throat is narrower than that, the throat
        lies <strong>behind</strong> the horizon. The tunnel is there, and it leads
        somewhere, but nothing that happens in it can show.
      </p>
      <Still
        name="hole-to-wormhole-one-way"
        alt="A black disc in a starry sky, edged by thin arcs of light, with the Milky Way bent around it and a ringed planet warped beside it."
      >
        <code>a = 2 m</code>: behind this disc is a tunnel to another universe, exactly as wide
        as the horizon. The disc is as black and as large as an ordinary black hole&rsquo;s.
      </Still>
      <p>
        Make the throat wider than the horizon and there is no longer any place small enough
        for a horizon. It is gone, and light from the far side comes through:
      </p>
      <Still
        name="hole-to-wormhole-open"
        alt="The same view, but the disc is now filled with reddish clouds repeated in many rings, with a small galaxy at its centre."
      >
        <code>a = 2.01 m</code>: half a percent wider. The same disc, the same size, but now it
        holds the entire sky of the far side, again and again in ever thinner rings.
      </Still>
      <p>
        The disc does not grow, because its edge was never the horizon. It is drawn by the{' '}
        <strong>light ring</strong>, the dashed yellow circle on the map, where gravity bends light into a
        circle. Aimed closer than that, light goes in; aimed wider, it comes back
        out. The light ring is <code>2&pi; &middot; 3 m</code> long whatever <code>a</code> is,
        until the throat itself reaches that width. From there on the throat is the light ring, and the
        window grows with it (Tsukamoto 2021,{' '}
        <a href="https://arxiv.org/abs/2011.03932">arXiv:2011.03932</a>):
      </p>
      <Still
        name="hole-to-wormhole-wide"
        alt="The window, a little larger than before, with a larger image of the far side's reddish clouds and a small spiral galaxy in the middle."
      >
        <code>a = 3.6 m</code>: a wide wormhole. The hole&rsquo;s mass still bends the light around it.
      </Still>
      <h2>The river of space</h2>
      <p>
        Why can nothing come back through a horizon? One exact way to describe a black hole&rsquo;s gravity
        is as space itself flowing inwards like a river, carrying everything with it (Hamilton
        &amp; Lisle 2008, <a href="https://arxiv.org/abs/gr-qc/0411060">arXiv:gr-qc/0411060</a>).
        Light swims at light speed through the river, never faster. The narrower the
        tunnel, the faster the river, and the horizon is where it reaches light speed. Drop a beacon
        in, which flashes at a steady beat, and see which flashes make it back to the ship:
      </p>
      <RiverFigure />
      <p>
        With a horizon, the river outruns light, and the beacon&rsquo;s later flashes are carried
        down the tunnel although they are sent <strong>up</strong>. Beyond the throat the river slows down
        again and the beacon is unharmed, but it is on the far side for good. Without a horizon the
        river runs fast through the throat, but slower than light, and all flashes arrive: those
        sent on the way in late and reddened, those sent on the way back bluer and closer together
        than from the same places on the way in, because the beacon flies close behind its own
        light. Between <code>a = 2 m</code> and about <code>2.08 m</code> there is a curious
        gap: light gets back, but the beacon, which flies at 98&thinsp;% of light speed, does
        not.
      </p>
      <p>
        In the camera&rsquo;s picture (<strong>Drop a beacon</strong> in the first figure) the two cases look like
        this:
      </p>
      <Still
        name="hole-to-wormhole-beacon-lost"
        alt="The black disc with a small, dim orange glow on it, close to its middle."
      >
        <code>a = 1.2 m</code>. The beacon has long passed the throat and come out in the other
        universe. What you see is light it sent just before it crossed the horizon: it seems to
        hang there, redder and fainter with every flash.
      </Still>
      <Still
        name="hole-to-wormhole-beacon-through"
        alt="The window with the far side's reddish clouds. Just below the small spiral galaxy at its middle, the beacon is a small bluish-white glow; near the window's left and right edge stand thin golden arcs."
      >
        <code>a = 2.5 m</code>. The same beacon beyond the throat, seen through the window. It
        has turned round and is flying towards you, so its light is bluish. The thin golden arcs
        near the left and right edge are the beacon too, by light that went round the throat.
      </Still>
      <p>
        One thing is touched up in these pictures. Light that climbs out of such a place loses
        so much energy that a real lamp at the throat would be thousands of times dimmer than the
        one you dropped, and you would miss the moment that matters. So the beacon&rsquo;s brightness
        falls off more gently than it should. Its colour also stops at a deep orange, where a real
        lamp would go on to infrared and vanish from sight. Where it is seen, when, its colour up
        to that point and the rhythm of its flashes are the metric&rsquo;s own.
      </p>
      <h2>What can you tell from outside?</h2>
      <p>
        The table under the first figure lists what an observer who stays outside can measure. For
        any <code>a</code> up to <code>2 m</code> almost every entry reads <i>the same</i>. The one
        exception is how strongly light is bent on its way past, and that differs by little. The things
        that do change, the throat and what
        becomes of those who fall in, are hidden behind the horizon. This is a real problem for
        astronomers: a dark disc of the right size, as in the Event Horizon Telescope&rsquo;s
        picture of M87* (2019,{' '}
        <a href="https://doi.org/10.3847/2041-8213/ab0ec7">doi:10.3847/2041-8213/ab0ec7</a>), does
        not by itself prove a singularity. Quite different objects can cast exactly the same
        shadow (Lima Junior et al. 2021,{' '}
        <a href="https://arxiv.org/abs/2102.07034">arXiv:2102.07034</a>). Switch the figure to{' '}
        <strong>Compare with a plain black hole</strong> and drag the line across to see how small the
        difference is.
      </p>
      <h2>One formula for all of it</h2>
      <p>
        Alex Simpson and Matt Visser (2019,{' '}
        <a href="https://arxiv.org/abs/1812.07114">arXiv:1812.07114</a>,{' '}
        <a href="https://doi.org/10.1088/1475-7516/2019/02/042">
          doi:10.1088/1475-7516/2019/02/042
        </a>
        ) changed a single letter in Schwarzschild&rsquo;s black hole. Where he has the radius{' '}
        <code>r</code>, they write <code>&radic;(l&sup2; + a&sup2;)</code>:
      </p>
      <p>
        <code>
          ds&sup2; = &minus;f dt&sup2; + dl&sup2;/f + (l&sup2; + a&sup2;) (d&theta;&sup2; +
          sin&sup2;&theta; d&phi;&sup2;), &nbsp; f = 1 &minus; 2m / &radic;(l&sup2; + a&sup2;)
        </code>
      </p>
      <p>
        <code>l</code> runs from our side (positive) through the throat (zero) to the far side
        (negative), and <code>&radic;(l&sup2; + a&sup2;)</code>, the size of the sphere there, is never less
        than <code>a</code>. With <code>a = 0</code> it is the plain black hole; with no mass,{' '}
        <code>m = 0</code>, it is the Ellis wormhole of the <a href="wormhole.html">wormhole page</a>.
        The horizon is where <code>f = 0</code>, which needs a sphere of size <code>2m</code>, and
        that exists only if <code>a</code> is not larger.
      </p>
      <p>
        <strong>Could it exist?</strong> Nobody has derived it from known matter. Einstein&rsquo;s
        equations say what would have to fill the space to hold it in this shape, and for every{' '}
        <code>a</code> above zero that is matter that some passing light rays would measure to have{' '}
        <strong>negative energy</strong> (Simpson &amp; Visser show it in the same paper). It is
        a thought experiment, and a useful one: the simplest answer to &ldquo;what if there is no
        singularity?&rdquo;.
      </p>
      <h2 id="checks">How we know the picture is right</h2>
      <p>
        The metric matches the published formula symbolically (SymPy). In the <code>f64</code> CPU
        reference, the disc&rsquo;s edge lies where the light ring&rsquo;s formula puts it for
        widths on both sides of <code>2 m</code> and <code>3 m</code>, and rays leave where an independent
        integral says they must. In the test views the GPU sends every pixel&rsquo;s ray to the
        same place as the reference, but for the pixels right at the edge. The beacon is seen
        within a pixel of where separately computed light rays from it arrive, and so is its
        faint second image, by light that went the other way round the throat, within two. It stays a preview until it has its own rows on
        the{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">
          validation page
        </a>
        . The map, the river and the table are computed by the page itself from the same formula.
      </p>
      <p>
        One gap: throats between <code>2 m</code> and <code>2.01 m</code> cannot be rendered.
        There the river comes so close to light speed that light takes almost for ever to get
        through. And <code>a = 0</code>, the plain black hole, is drawn with a throat of{' '}
        <code>0.01 m</code>, far behind the horizon, where no pixel can show it.
      </p>
      <p>
        Next door: fly <a href="wormhole.html">through a wormhole</a> that has no gravity of its
        own, watch <a href="lattice.html">cubes float down the river of space</a>, or{' '}
        <a href="black-hole.html">orbit a black hole</a>.
      </p>
      <SiteFooter />
    </main>
  );
}

mount(
  'hole-to-wormhole.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
