// Through a wormhole (showcase Demo 5): a flight along the axis of the
// wormhole of the film Interstellar (James, von Tunzelmann, Franklin & Thorne
// 2015, arXiv:1502.03809) or of Ellis (1973), out of one universe and into
// another, every pixel a light ray traced through the throat.

import { type ReactNode, StrictMode } from 'react';

import { OrbitView } from './components/OrbitView';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { wormhole } from './components/wormhole';
import { mount } from './mount';
import './page.css';

/** A still of a scene file beside the claim it shows, rendered by `warp-sim render`. */
function Still({ name, alt, children }: { name: string; alt: string; children: ReactNode }) {
  return (
    <figure className="warp-figure">
      <img src={`demo/${name}.png`} width={1280} height={720} loading="lazy" alt={alt} />
      <figcaption className="warp-caption">{children}</figcaption>
    </figure>
  );
}

function Page() {
  return (
    <main>
      <SiteNav current="wormhole" />
      <h1>Through a wormhole, into another universe</h1>
      <p>
        A wormhole is a shortcut: two places, here two whole universes, joined by a throat a ship
        can fly through. It looks like no tunnel. Its mouth is a <strong>ball hanging in
        space</strong>, and in the ball you see the entire sky of the other side. Press play, or
        scroll, to fly in; <strong>drag the picture</strong> to look around on the way. There is
        no edge to cross and nothing to feel: the ball grows, opens around you, and once you are
        through, the sky you came from is the one in the ball, the blue planet behind you at the
        start included. Under the picture you choose the <strong>destination</strong>: a gas
        giant, one of two skies, or a spinning black hole.
      </p>
      <OrbitView
        scene="demo/wormhole.json"
        poster="demo/wormhole.png"
        width={1280}
        height={720}
        model={wormhole}
        previewTarget={30}
        alt="A wormhole's mouth, a ball hanging in a starry sky beside a ringed gas giant. Inside the ball is the dark sky of another universe with a striped planet, a turquoise storm on it, and its broad grey ring; around the ball the Milky Way is bent into a ring, and a small second image of the ringed gas giant hugs its right edge."
        caption={
          <>
            Four throat radii from a wormhole of the kind made for the film <i>Interstellar</i>.
            Lengths are in units of <code>&rho;</code>, the throat&rsquo;s radius: one kilometre
            in the film, any size here. The skies are painted (the near one is Demo 1&rsquo;s star
            sky with a gas giant and a blue planet, the far ones are invented); how light gets
            from them to you is computed. This page is a <strong>preview</strong>. The still shown until
            your GPU takes over is rendered by <code>warp-sim render</code>.
          </>
        }
      />
      <h2>Why the way in is a ball</h2>
      <p>
        A door between two rooms is a flat opening in a flat wall. A door in space itself can be
        entered from every direction, so it is a sphere: fly towards it from anywhere and you end
        up inside. Light does the same. A ray aimed closer to the centre than the throat&rsquo;s
        radius <code>&rho;</code> goes through and comes from a star of the other universe; a ray
        aimed wider is bent, and comes back to a star of this one. The border between the two is
        the ball&rsquo;s edge. From the throat itself, exactly half of all directions lead to each
        side: stop there (<strong>In the throat</strong>) and look sideways.
      </p>
      <Still
        name="wormhole-in-the-throat"
        alt="The picture is split down the middle. On the left a huge striped planet with a turquoise storm and the black shadow of its moon; on the right a black sky full of stars with a band of the Milky Way. Where the halves meet, both are squeezed into thin upright stripes."
      >
        In the throat, looking sideways: the other universe on the left half, your own on the
        right. In the strip between them, light that circled the throat shows both skies again and
        again. (<a href="demo/wormhole-in-the-throat.json">scene file</a>)
      </Still>
      <p>
        Close to the edge, light circles the throat before it leaves, once, twice, any number of
        times. So the <strong>whole far sky repeats</strong> towards the rim, each copy thinner
        than the last, and this side&rsquo;s sky repeats outside it: look for the second image of
        the gas giant, pressed against the ball. The Milky Way behind the wormhole is bent into an{' '}
        <strong>Einstein ring</strong>. The longer the tunnel, the more room there is for the
        copies: choose <strong>Long tunnel</strong> and they spread into rings, clearest with something
        bright behind the wormhole, as the <strong>Gas giant</strong> is.
      </p>
      <Still
        name="wormhole-long-tunnel"
        alt="The mouth of a wormhole with a long tunnel. In the middle of the ball hangs a small striped planet with a turquoise storm beside its grey ring; around it lie ring after ring in which the same planet and ring appear again, stretched into arcs, each thinner than the one inside it."
      >
        A tunnel four throat radii long, from the same place as above, with the gas giant behind
        it. In the middle is the far side seen straight through; every ring around it is all of
        that once more, by light that wound along the tunnel&rsquo;s wall. (
        <a href="demo/wormhole-long-tunnel.json">scene file</a>)
      </Still>
      <h2>Where it leads</h2>
      <p>
        Nothing about a wormhole says what lies behind it, so that is yours to choose, before the
        flight or on the way: watch the ball while you switch. Two of the destinations are places
        to arrive at: a planet beside the exit, with which the page opens, and a black hole.
      </p>
      <Still
        name="wormhole-gas-giant"
        alt="The view on coming out of the wormhole: a half-lit moon straight ahead, its black shadow on the edge of a huge striped planet that fills the right of the picture, and below, sweeping round behind the planet, a broad grey ring in fine grooves."
      >
        <strong>Gas giant.</strong> A world of Jupiter&rsquo;s kind, but not Jupiter: a turquoise
        storm instead of the red one, and a broad ring. The wormhole opens two throat radii above
        that ring, and the first thing ahead is a moon and its shadow on the clouds. (
        <a href="demo/wormhole-gas-giant.json">scene file</a>)
      </Still>
      <p>
        The flight drifts down towards the ring while the camera sweeps across the planet, and
        ends with a turn back to the way you came:
      </p>
      <Still
        name="wormhole-over-the-ring"
        alt="The wormhole seen from close above the ring: a ball with a dark starry sky and a small blue planet in it, and along its upper edge a thin grey arc, a bent second image of the ring. Under it the ring sweeps away in fine grooves; the planet's edge with part of the turquoise storm fills the left."
      >
        Where the flight ends. The ball holds the universe you left, with the blue planet in the
        middle. The grey arc along its upper edge is the ring below it once more, by light bent
        round the mouth. (<a href="demo/wormhole-over-the-ring.json">scene file</a>)
      </Still>
      <p>
        The next two are nothing but sky:
      </p>
      <Still
        name="wormhole-calm-sky"
        alt="A dark sky full of small stars, with a dim red nebula at the top left and a smaller blue one at the lower right."
      >
        <strong>Calm sky.</strong> Mostly dark, as space would look to your eyes. (
        <a href="demo/wormhole-calm-sky.json">scene file</a>)
      </Still>
      <Still
        name="wormhole-nebula"
        alt="Faint reddish-brown clouds of gas with dark lanes of dust, paler towards their hearts, stars shining through them, and a bright spiral galaxy in the gap between two of them."
      >
        <strong>Nebula.</strong> Clouds of thin gas, reddish where hydrogen glows and paler around
        their hot stars, with lanes of dust, and a spiral galaxy far behind. (
        <a href="demo/wormhole-nebula.json">scene file</a>)
      </Still>
      <p>
        And one is a place again, farther out, to which the flight goes on:
      </p>
      <Still
        name="wormhole-black-hole"
        alt="A black shadow ringed by a glowing disk. The disk's left side, turning towards the camera, blazes white and wide; its right side, turning away, fades to dark orange. Its far side is bent up over the shadow and down under it. Behind it lies a dark sky full of small stars, with a dim red nebula at the top left and a blue one on the right."
      >
        <strong>Black hole.</strong> The spinning hole of the{' '}
        <a href="black-hole.html">black-hole page</a>, at spin 0.6 and with its disk as physics
        has it: the gas on the left races towards you at half the speed of light, which makes
        it brighter and whiter; the gas on the right races away and fades. Behind it is the calm
        sky from above. (
        <a href="demo/wormhole-black-hole.json">scene file</a>)
      </Still>
      <p>
        <i>Interstellar</i>&rsquo;s black hole looks even on both sides because the film left
        those shifts of colour and brightness out (James et al. 2015,{' '}
        <a href="https://arxiv.org/abs/1502.03808">arXiv:1502.03808</a>); here they stay in.
        Every ray that reaches the hole is traced on through its curved space, the Kerr metric.
        You can see it before you have left home: it hangs in the middle of the ball, tiny,
        bent twice, once by each.
      </p>
      <p>
        What is simplified: the giant bends no light, as a planet&rsquo;s pull would not show, and the light that
        passes between it and the mouth is followed in two straight lines that meet beside the
        mouth, not along the curve. For
        the black hole, two solutions are joined instead of solving for both together. Within
        about eight throat radii of the mouth a ray feels only the wormhole, beyond that only the
        hole, and it is handed over with the direction and colour an observer at rest there would
        see. With the wormhole of these pictures, what that leaves out would turn a ray by an
        estimated two degrees at most.
      </p>
      <h2>The shape of the shortcut</h2>
      <p>
        Everything above follows from one function, <code>r(l)</code>: how large the sphere around
        the wormhole is at the distance <code>l</code> from its throat. In flat space it would
        shrink to nothing at the centre. Here it shrinks to <code>&rho;</code>, and then grows
        again, on the other side:
      </p>
      <p>
        <code>
          ds&sup2; = &minus;dt&sup2; + dl&sup2; + r(l)&sup2; (d&theta;&sup2; + sin&sup2;&theta;
          d&phi;&sup2;)
        </code>
      </p>
      <p>
        <strong>Ellis</strong> (1973,{' '}
        <a href="https://doi.org/10.1063/1.1666161">doi:10.1063/1.1666161</a>) has the simplest
        one, <code>r = &radic;(&rho;&sup2; + l&sup2;)</code>. The <strong>film&rsquo;s</strong>, by
        James, von Tunzelmann, Franklin and Thorne (2015,{' '}
        <a href="https://arxiv.org/abs/1502.03809">arXiv:1502.03809</a>,{' '}
        <a href="https://doi.org/10.1119/1.4916949">doi:10.1119/1.4916949</a>), has two dials more:
        a <strong>tunnel</strong> in which <code>r</code> stays <code>&rho;</code>, and the{' '}
        <strong>mouth width</strong>, how gently its mouths open into flat space (how much wider
        than the throat they are where they lean at 45° on the map). Christopher Nolan chose
        a tunnel of 0.01&thinsp;&rho; and a width of 0.05&thinsp;&rho;, so that the bent stars
        would not distract from the ball. Turn the width up and the sky around the mouth is
        dragged along.
      </p>
      <p>
        The time part of the formula is a plain <code>&minus;dt&sup2;</code>, so this wormhole does
        not pull: a ship at rest beside it stays at rest, its clock agrees with everyone&rsquo;s,
        and light keeps its colour on the way through. Each frame is what a camera at rest there
        sees; a real ship&rsquo;s speed would add the shifts of the{' '}
        <a href="voyage.html">warp voyage</a>&rsquo;s rocket.
      </p>
      <Still
        name="wormhole-home"
        alt="In a dark starry sky, a ball that holds another one: in it a small half-lit blue planet, the Milky Way as a thin arc, and two warped images of the ringed gas giant."
      >
        Looking back from the far side: the ball now holds the sky you left. The blue planet was
        behind you when you set out, so here it is near the middle, and the gas giant, which was
        ahead, hugs the rim. (<a href="demo/wormhole-home.json">scene file</a>)
      </Still>
      <h2>Could it exist?</h2>
      <p>
        Nothing in Einstein&rsquo;s equations forbids the shape, but they say what it takes. Light
        that converges into the throat has to spread again behind it, and ordinary matter only
        ever focuses light. Holding a mouth open needs matter that some passing observers would
        measure to have <strong>negative energy</strong> (Morris &amp; Thorne 1988,{' '}
        <a href="https://doi.org/10.1119/1.15620">doi:10.1119/1.15620</a>). Nobody knows how to
        make it in such amounts, or whether nature allows it.
      </p>
      <h2 id="checks">How we know the picture is right</h2>
      <p>
        The metric matches the published formulas symbolically (SymPy) for both shapes. In the{' '}
        <code>f64</code> CPU reference, light rays through the throat and around it leave where an
        independent integral says they must, and the bending around the Ellis wormhole follows
        Tsukamoto&rsquo;s exact formula (
        <a href="https://arxiv.org/abs/1607.01120">arXiv:1607.01120</a>). In the test views, the
        GPU sends every pixel&rsquo;s ray to the same universe as the reference does, and in the
        same direction to within a tenth of a pixel, but for the pixels right at the ball&rsquo;s
        edge, where one pixel holds many copies of the sky. Rays that go on to the black hole were
        traced a second time in <code>f64</code> through both metrics, and end within a tenth of
        a pixel of the GPU&rsquo;s; the light of its disk matches the same hole&rsquo;s without a
        wormhole. It stays a preview until it has its own rows
        on the{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">
          validation page
        </a>
        . To check it by eye, switch on the numbered grid skies under <i>Renderer and keys</i>.
      </p>
      <p>
        Next door: <a href="black-hole.html">fly around the black hole</a> itself, spin it up and
        compare its disk with the film&rsquo;s, watch{' '}
        <a href="hole-to-wormhole.html">a black hole become a wormhole</a>, and{' '}
        <a href="lattice.html">gravity as flowing space</a>.
      </p>
      <SiteFooter />
    </main>
  );
}

mount(
  'wormhole.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
