// Two black holes at once: the reader flies around two extremally charged
// black holes at rest (the Majumdar–Papapetrou solution) and moves them
// apart and together.

import { StrictMode } from 'react';

import { OrbitView } from './components/OrbitView';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { twoBlackHoles } from './components/two-black-holes';
import { mount } from './mount';
import './page.css';

function Page() {
  return (
    <main>
      <SiteNav current="two-black-holes" />
      <h1>Two black holes at once</h1>
      <p>
        One black hole bends light around itself. Two of them bend it back and forth, so each
        changes how the other looks: the shadow of each hole is flattened towards its neighbour, and
        outside it hangs a second, thinner shadow of the hole on the far side.{' '}
        <strong>Drag the picture</strong> to fly around the pair, and use the sliders below it to
        move the holes apart and together. Real black holes carry no electric charge to speak of;
        these two carry the most a black hole can, which holds them still. They are a mathematical
        model that bends light much as a real pair would if it were frozen at one instant (
        <a href="#model">what is real about it</a>).
      </p>
      <OrbitView
        scene="demo/two-black-holes.json"
        poster="demo/two-black-holes.png"
        width={1280}
        height={720}
        model={twoBlackHoles}
        alt="Two shadows side by side in front of a star field, the left one orange, the right one blue, each flattened towards the other. Outside the orange shadow is a thin blue crescent, outside the blue one a thin orange crescent."
        caption={
          <>
            Two black holes of equal mass in front of a made-up star field. Orange and blue are
            labels, not light: they say which hole swallowed the ray traced back from that pixel.
            Choose <em>As the eye sees it</em> for the black shadows an observer would see. Lengths
            are in units of M, the mass of both holes together. The still shown until your GPU takes
            over is the same view rendered by <code>warp-sim render</code>.
          </>
        }
      />
      <h2>What to look for</h2>
      <p>
        <strong>The eyebrows.</strong> Light that skims past the orange hole can be turned by it
        towards the blue one. Trace such a ray backwards from your eye: it passes just outside the
        orange shadow, swings around behind it, and ends in the blue hole. So you see a thin blue
        crescent beside the orange shadow, which is the blue hole&rsquo;s shadow a second time.
        Computer simulations of real merging holes show the same crescents, and the people who made
        them call them <em>eyebrows</em> (Bohn and others 2015,{' '}
        <a href="https://arxiv.org/abs/1410.7775">arXiv:1410.7775</a>).
      </p>
      <p>
        <strong>Shadows in shadows.</strong> A ray can also pass behind the orange hole, turn around
        the blue one, and come back to the orange. That makes an orange line outside the blue
        crescent, thinner still, and then a blue one outside that, without end. Choose{' '}
        <em>Shadows in shadows</em> to look at them through a telescope. In between lie rays that
        circle both holes for ever and reach neither, and the smallest nudge decides where their
        neighbours end up: the paths of light around two black holes are chaotic (Shipley and Dolan
        2016, <a href="https://arxiv.org/abs/1603.04469">arXiv:1603.04469</a>).
      </p>
      <figure className="warp-still">
        <img
          src="demo/two-black-holes/shadows-in-shadows.png"
          width={1280}
          height={720}
          loading="lazy"
          alt="A telescope view of the left edge: the large orange shadow at the right, then a band of sky, then the blue crescent, and along the crescent’s outer edge a thin orange line."
        />
        <figcaption>
          The left edge through a telescope that shows 4&deg; of sky. From right to left: the orange
          shadow, the blue eyebrow, and the orange line outside it. The lines are the start of a
          series that goes on below the size of a pixel.
        </figcaption>
      </figure>
      <p>
        <strong>The ring.</strong> Choose <em>Along the line</em> to put one hole exactly behind the
        other. The near hole cannot hide the far one: light passes around it on every side, so the
        far hole appears as a ring around the near one, and the near one&rsquo;s own second shadow
        as a thinner ring outside that.
      </p>
      <figure className="warp-still">
        <img
          src="demo/two-black-holes/along-the-line.png"
          width={1280}
          height={720}
          loading="lazy"
          alt="A blue disc in the centre, a dark gap with stars in it, a broad orange ring around that, and a thin blue ring around the orange one."
        />
        <figcaption>Both holes in one line of sight: the near one blue, the far one a ring around it.</figcaption>
      </figure>
      <p>
        <strong>Two become one.</strong> Slide the distance down. The gap between the shadows
        narrows to a dark line crossed by almost no light, and the eyebrows close around them into
        one round shadow. It is <em>twice as wide</em> as each shadow was when the holes were far
        apart, although it holds only twice the mass: the width of a shadow grows in proportion to
        the mass, so its area grows with the square.
      </p>
      <figure className="warp-still">
        <img
          src="demo/two-black-holes/nearly-one.png"
          width={1280}
          height={720}
          loading="lazy"
          alt="One round shadow made of an orange half and a blue half, divided by a hair-thin dark line, inside a ring of a blue half and an orange half, inside a thinner ring again."
        />
        <figcaption>Centres 0.3 M apart: the pieces close into the shadow of one hole.</figcaption>
      </figure>
      <h2 id="model">What is real about it, and what is not</h2>
      <p>
        Two ordinary black holes cannot stand still next to each other. They fall together, or
        circle each other and send out gravitational waves until they merge, and no formula
        describes that: it takes a supercomputer. This page uses a case that does have a formula. If
        each hole carries as much electric charge as its mass allows, their electric repulsion
        balances their gravity exactly, at every distance, and they stay wherever they are put. That
        is the Majumdar&ndash;Papapetrou solution of Einstein&rsquo;s and Maxwell&rsquo;s equations:
      </p>
      <p>
        <code>
          ds&sup2; = &minus;U<sup>&minus;2</sup> dt&sup2; + U&sup2; (dx&sup2; + dy&sup2; + dz&sup2;),
          &nbsp; U = 1 + m&#8321;/r&#8321; + m&#8322;/r&#8322;
        </code>
      </p>
      <p>
        where r&#8321; and r&#8322; are the distances to the two holes in these coordinates (Majumdar
        1947, <a href="https://doi.org/10.1103/PhysRev.72.390">doi:10.1103/PhysRev.72.390</a>;
        Papapetrou 1947,{' '}
        <a href="https://inspirehep.net/literature/4126">Proc. R. Irish Acad. A 51, 191</a>; Hartle
        and Hawking 1972, <a href="https://doi.org/10.1007/BF01645696">doi:10.1007/BF01645696</a>,
        who showed that it describes black holes).
      </p>
      <ul>
        <li>
          <strong>Real black holes carry no such charge.</strong> Matter around them would neutralise
          it. They also spin, and a pair orbits. The model has none of that.
        </li>
        <li>
          <strong>The bending of light is exact for the model,</strong> and like that of a real pair
          in kind, not in numbers: eyebrows, rings and nested shadows appear in both. A single hole
          of this kind casts a shadow of radius 4 M seen from far away; one without charge or spin
          casts one of 5.2 M.
        </li>
        <li>
          <strong>Moving a slider is not motion in time.</strong> Every position is a universe of its
          own in which the holes have always stood there. Nothing falls, and no gravitational waves
          are sent out.
        </li>
        <li>
          <strong>The distance between the holes is one in the coordinates of the formula.</strong>{' '}
          Measured with a ruler, the way down to either of these horizons has no end.
        </li>
      </ul>
      <h2>How we know the picture is right</h2>
      <p>
        The formula is checked against Einstein&rsquo;s and Maxwell&rsquo;s equations by a computer
        algebra system. For a single hole, traced rays turn at the impact parameter 4 M and bend by
        the angles the exact integral gives, to eight digits. For two, there is no formula to compare
        with, so a second program in double precision traces the same images as the graphics card:
        in the test images each pixel ends in the same hole, or in the sky, in both, except for a
        few in the telescope views, where lines thinner than a pixel shift by up to an eighth of
        one. The two limits agree as well: holes far apart each look like one alone, and holes on top of each
        other like one of their total mass. The tests are part of the{' '}
        <a href="https://github.com/ungerik/warp-sim">source code</a>.
      </p>
      <p>
        Next door: <a href="black-hole.html">a single black hole</a>, as real ones are, and{' '}
        <a href="lattice.html">gravity as flowing space</a>.
      </p>
      <SiteFooter />
    </main>
  );
}

mount(
  'two-black-holes.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
