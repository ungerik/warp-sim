// Space in motion: the cubic lattice of dots, twice. First around a black
// hole, falling in as the Gullstrand–Painlevé river model has it (Hamilton &
// Lisle 2008, arXiv:gr-qc/0411060), rendered through warp-sim's exact
// geodesic ray tracer; then around two orbiting black holes, stretched and
// squeezed by the wave they send out.

import { StrictMode } from 'react';

import { lattice } from './components/lattice';
import { OrbitView } from './components/OrbitView';
import { SitePage } from './components/SitePage';
import { wave } from './components/wave';
import { mount } from './mount';
import './page.css';

function Page() {
  return (
    <SitePage page="space-in-motion">
      <h1>Space in motion</h1>
      <p>
        Cut all of space into cubes and mark their edges with glowing dots, and you can watch what
        gravity does to it: around a black hole <strong>space itself flows inward</strong>, like a
        river towards a waterfall. <strong>Drag the picture</strong> to fly around the hole, and scroll
        or pinch to go in among the cubes.
      </p>
      <OrbitView
        scene="demo/lattice.json"
        poster="demo/lattice.png"
        width={1280}
        height={720}
        model={lattice}
        previewTarget={30}
        alt="A 3D cubic lattice of crisp glowing dot particles surrounding a pitch-black black hole against deep starry space; the initially straight cube edge lines curve inward and around the black shadow, warming from silver-white to gold and crimson as they approach the event horizon."
        caption={
          <>
            A 3D cubic lattice of dot particles around a Schwarzschild black hole of mass M (toggle{' '}
            <em>Flat space</em> to compare against straight Euclidean cubes, or raise <em>Spin</em>{' '}
            to twist the inflow with Kerr frame-dragging), inspired by{' '}
            <a href="https://www.youtube.com/@ScienceClicEN">ScienceClic English</a>&rsquo;s 3D
            flowing-space visualization (Alessandro Roussel). This lattice is a{' '}
            <strong>preview</strong>: the GPU paints the particles along exact GR light rays; the
            f64 oracle traces the same spacetime without the lattice. The still shown until your GPU
            takes over is rendered by <code>warp-sim render</code>.
          </>
        }
      />
      <p>
        Two things bend the cubes. The inner dots fall faster than the outer ones, so straight edges
        curve inward as they fall. And <strong>every pixel is a light ray traced backwards</strong>{' '}
        through the curved Schwarzschild or Kerr metric, which bends the picture of the edges once more
        around the black shadow. Further down this page, two black holes{' '}
        <a href="#waves">send waves out</a> through the same cubes.
      </p>
      <h2>Why a black hole &ldquo;eats&rdquo; space faster than light</h2>
      <p>
        In the <strong>river model of black holes</strong> (Hamilton &amp; Lisle 2008,{' '}
        <a href="https://arxiv.org/abs/gr-qc/0411060">arXiv:gr-qc/0411060</a>,{' '}
        <a href="https://doi.org/10.1119/1.2830526">doi:10.1119/1.2830526</a>), the exact
        Schwarzschild spacetime is written in Gullstrand&ndash;Painlevé coordinates where flat
        spatial slices flow radially inward into the black hole at the Newtonian escape velocity:
      </p>
      <p>
        <code>v(r) = &minus;&radic;(2M / r)</code>
      </p>
      <p>
        Light still moves at <code>c</code> <em>relative to the flowing river of space</em>, like a
        fish swimming upstream at a fixed maximum speed. Far from the hole (<code>r ≫ 2M</code>),
        space drifts slowly inward and light easily swims out to the camera. At the photon sphere (
        <code>r = 3M</code>), space is already flowing inward at <code>0.82&thinsp;c</code>. Right
        at the <strong>event horizon</strong> (<code>r = 2M</code>), the inflow speed reaches{' '}
        <code>v = 1.00&thinsp;c</code>: a photon aimed straight outward swims at <code>+c</code>{' '}
        against a current of <code>&minus;c</code> and stays frozen on the horizon. Inside{' '}
        <code>r &lt; 2M</code>, space flows inward <em>faster than light</em> (<code>v &gt; c</code>
        ), so even outward-aimed light is swept irresistibly toward the centre &mdash; which is why
        the black hole&rsquo;s shadow is pitch black and why particles disappear the moment they
        cross the horizon.
      </p>
      <h2>Three ways to watch the warping</h2>
      <p>
        <strong>Continuous river</strong> (default) smoothly cycles two staggered Gullstrand&ndash;
        Painlevé inflow waves so cubes continuously start straight, bend dynamically inward as inner
        edges accelerate faster than outer ones (real radial tidal stretching and tangential
        squeezing), and plunge into the event horizon without ever stopping.{' '}
        <strong>Single collapse</strong> isolates one pure cubic grid starting ruler-straight at{' '}
        <code>t = 0</code> so you can play or scrub the timeline and watch individual cube edges
        bend from straight lines into curves eaten by the black hole.{' '}
        <strong>Flow along edges</strong> locks the cubes to straight coordinate lines so that{' '}
        <em>100% of the visible curvature of the edges is pure gravitational lensing of light</em>,
        while dot particles stream continuously along every edge toward gravity at{' '}
        <code>v(r) = &radic;(2M/r)</code>.
      </p>
      <p>
        When <strong>River-speed colours</strong> is on, outer space stays crisp silver-white and
        warms through gold near the photon sphere (<code>0.82&thinsp;c</code>) to crimson right as
        the inflow hits <code>1.00&thinsp;c</code> at the horizon &mdash; mirroring how static light
        climbing out of the inflow is gravitationally redshifted by{' '}
        <code>g = &radic;(1 &minus; 2M/r) = &radic;(1 &minus; v&sup2;/c&sup2;)</code>. Switch it off
        for pure monochrome silver-white lines, or toggle <strong>Flat space (no gravity)</strong>{' '}
        to snap the cubes back to ruler-straight Euclidean space.
      </p>
      <h2 id="waves">Waves of space from two orbiting black holes</h2>
      <p>
        Two black holes that circle each other keep changing the shape of space around them, and the
        change travels outward <strong>at the speed of light</strong> as a wave of stretching and
        squeezing. Where the cubes glow <strong>orange</strong>, distances around the pair are
        stretched; where they glow <strong>blue</strong>, they are squeezed.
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
      <p>
        The pair sends out two arms because it looks the same again after half a turn. Play or scrub
        its time, and move the holes closer together: they circle faster, and the wave gets shorter
        and stronger.
      </p>
      <h3>What the wave does</h3>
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
      <h3>What the picture simplifies</h3>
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
      <h3>Why the orbit shrinks</h3>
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
      <h2>Inspiration &amp; credits</h2>
      <p>
        This 3D flowing-lattice visualization was inspired by Alessandro Roussel&rsquo;s{' '}
        <a href="https://www.youtube.com/@ScienceClicEN">ScienceClic English</a> YouTube channel
        &mdash; in particular his video{' '}
        <a href="https://www.youtube.com/watch?v=wrwgIjBfk58">
          <i>A new way to visualize General Relativity</i>
        </a>
        , which popularized replacing the 2D rubber-sheet analogy with a 3D cubic grid curving and
        falling into a gravitating mass. Here the same idea runs interactively in real time on your
        GPU through <code>warp-sim</code>&rsquo;s exact Schwarzschild and Kerr geodesic ray tracer.
      </p>
    </SitePage>
  );
}

mount(
  'space-in-motion.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
