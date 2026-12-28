// The gravitational-wave demo: two orbiting black holes and the wave they
// send through the cubic dot lattice.

import { StrictMode } from 'react';

import { OrbitView } from './components/OrbitView';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { wave } from './components/wave';
import { mount } from './mount';
import './page.css';

function Page() {
  return (
    <main>
      <SiteNav current="gravitational-wave" />
      <h1>Gravitational waves from two orbiting black holes</h1>
      <p>
        Two black holes circle each other at the centre. Their moving masses keep changing the
        shape of space around them, and the change travels outward{' '}
        <strong>at the speed of light</strong> as a wave of stretching and squeezing. The cubes
        mark places in space. Where they glow <strong>orange</strong>, distances around the pair
        are stretched; where they glow <strong>blue</strong>, they are squeezed. The pair sends out
        two arms because it looks the same again after half a turn. <strong>Drag the picture</strong>{' '}
        to orbit the pair, play or scrub its time, and move the holes closer together: they circle
        faster, and the wave gets shorter and stronger.
      </p>
      <OrbitView
        scene="demo/gravitational-wave.json"
        poster="demo/gravitational-wave.png"
        width={1280}
        height={720}
        model={wave}
        previewTarget={30}
        alt="A layer of cubes made of glowing lines around two small black holes at the centre. Orange and blue bands wind outward from the pair as a two-armed spiral, the cube edges swaying with them, over a faint straight copy of the same lattice."
        caption={
          <>
            Two equal black holes of total mass M, 10 M apart, and three wavelengths of their wave.{' '}
            <strong>The wave is drawn many times larger than it is</strong>, by the factor shown
            under the picture; the colours do not depend on that factor. Distances and times are in
            units of M: for a pair of 20 suns in all, 1&nbsp;M is 30&nbsp;km, or a tenth of a
            millisecond at the speed of light. This is a{' '}
            <strong>preview</strong>: the two balls stand in for the black holes, and light is not
            bent. The still shown until your GPU takes over is rendered by{' '}
            <code>warp-sim render</code>.
          </>
        }
      />
      <h2>What the wave does</h2>
      <p>
        A gravitational wave does not push things through space; it changes the distances between
        them. Across its direction of travel it stretches one direction while it squeezes the other,
        and half a period later the reverse. Along its direction of travel it changes nothing. The
        fraction by which it changes a distance is half the <em>strain</em> h.
      </p>
      <p>
        For two equal masses a distance d apart, the strain above the orbit at a distance r is{' '}
        <code>h = M&sup2; / (d r)</code>, and the wave repeats twice per orbit (Flanagan &amp;
        Hughes 2005, equation 4.43,{' '}
        <a href="https://arxiv.org/abs/gr-qc/0501041">arXiv:gr-qc/0501041</a>). It fades only as
        1/r, which is why detectors on Earth can feel pairs more than a billion light years away.
        In the orbit&rsquo;s own plane, where the lattice lies, the strain is half as large.
      </p>
      <figure className="page-figure">
        <img
          src="demo/gravitational-wave-above.png"
          width={1280}
          height={720}
          alt="The lattice seen from above: orange and blue bands form a two-armed spiral, paler further out."
        />
        <figcaption>
          The same moment from above. One arm-to-arm step outward is one wavelength, about 99&nbsp;M;
          the wave seen at the rim left the pair more than three wave periods ago.
        </figcaption>
      </figure>
      <h2>What the picture simplifies</h2>
      <ul>
        <li>
          <strong>The wave is magnified.</strong> At its true size, one wavelength from a pair 10 M
          apart, it would change distances by about one part in two thousand at most, less than a
          pixel here. The closer the holes, the steeper the wave, so the page lowers the factor
          before the drawn lattice comes near to folding over itself.
        </li>
        <li>
          <strong>Dots do not really move like this.</strong> In the coordinates in which the wave
          is simplest, freely floating dots stay where they are and only the distances between them
          change. The wave curves space, and no flat picture can show all the changed distances at
          once. This one draws the distances between dots <em>on the same sphere around the pair</em>{' '}
          as the wave changes them, times the magnification. That is accurate while the drawn stretch
          is small, and rough near the pair, where it is not. The swaying you see from one sphere to the next comes
          from drawing it flat: the wave does not change distances along its direction of travel. The
          colours do not depend on this choice.
        </li>
        <li>
          <strong>The colour shows one direction, and saturates.</strong> It tells how distances{' '}
          <em>around</em> the pair change. In the layer you see, distances up and down change by the
          same fraction the other way, so upright edges glow orange where they are really squeezed.
          The colour gets paler outward as the wave weakens. Close to the pair (within about half a
          wavelength for holes 10&nbsp;M apart) it is nearly full and hardly follows the wave any
          more. The outermost fifth of the lattice also fades out, so that it has no hard rim.
        </li>
        <li>
          <strong>It is a snapshot, not a photograph.</strong> Every dot is shown where it is now. A
          camera would see the far dots as they were earlier, because their light takes longer.
        </li>
        <li>
          <strong>There is a gap around the pair.</strong> The formula holds far from the source. The
          lattice starts where it begins to be useful, a sixth of a wavelength out (the wavelength
          divided by 2&pi;), and is still rough there.
        </li>
        <li>
          <strong>The black holes are stand-ins:</strong> black balls as large as each hole&rsquo;s
          horizon, with a glowing rim so that you can find them, at the right distance and speed for Newton&rsquo;s law of gravity. A real pair
          would bend the light around it.
        </li>
      </ul>
      <h2>Why the orbit shrinks</h2>
      <p>
        The wave carries energy away, so the holes slowly spiral together. They circle faster, and
        the wave rises in pitch and strength. Switch on <em>Let the orbit shrink</em> to watch it,
        following the rate Peters derived in 1964 (
        <a href="https://doi.org/10.1103/PhysRev.136.B1224">doi:10.1103/PhysRev.136.B1224</a>). The
        page stops at 6&nbsp;M apart: the last orbits and the merger need a full solution of
        Einstein&rsquo;s equations on a supercomputer.
      </p>
      <figure className="page-figure">
        <img
          src="demo/gravitational-wave-inspiral.png"
          width={1280}
          height={720}
          alt="The lattice from above with a shrunken orbit: many narrow orange and blue bands, narrowest near the centre."
        />
        <figcaption>
          An orbit that has shrunk from 10&nbsp;M to 6&nbsp;M. The bands near the rim were sent out
          earlier, by a slower orbit, and are wider than the ones near the centre.
        </figcaption>
      </figure>
      <p>
        For two holes of ten suns each, the wave&rsquo;s frequency lies in the range of human
        hearing. The <em>Sound</em> switch plays that pitch while the orbit
        runs. The picture is slowed down enormously:
        in real time, such a pair would circle dozens of times a second. In 2015 the LIGO detectors
        measured the rising tone of a real pair of black holes for the first time (Abbott et al.
        2016, <a href="https://arxiv.org/abs/1602.03837">arXiv:1602.03837</a>).
      </p>
      <SiteFooter />
    </main>
  );
}

mount(
  'gravitational-wave.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
