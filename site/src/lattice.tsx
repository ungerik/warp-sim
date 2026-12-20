// Gravity pulls in space: 3D cubic lattice of dot particles around a black
// hole, illustrating the Gullstrand–Painlevé river model (Hamilton & Lisle
// 2008, arXiv:gr-qc/0411060) rendered through warp-sim's exact GR geodesic
// ray tracer.

import { StrictMode } from 'react';

import { lattice } from './components/lattice';
import { OrbitView } from './components/OrbitView';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { mount } from './mount';
import './page.css';

function Page() {
  return (
    <main>
      <SiteNav current="lattice" />
      <h1>Gravity as flowing space: cubes falling into a black hole</h1>
      <p>
        Instead of a 2D rubber sheet sagging in an imaginary extra dimension, imagine all of 3D
        space subdivided into cubes whose edges are marked with glowing dot particles. Around a
        black hole, two things happen at once: <strong>gravity pulls space itself inward</strong>{' '}
        like a river toward a waterfall &mdash; bending the initially straight cube edges
        dynamically inward as inner points fall faster than outer ones &mdash; and{' '}
        <strong>every pixel is a real light ray traced backwards</strong> through the curved
        Schwarzschild or Kerr metric, bending the cubes even further around the pitch-black shadow
        and photon sphere. <strong>Drag the picture</strong> to orbit the black hole (Shift-drag
        looks around), scroll or pinch to fly inside the lattice down to the event horizon.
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
        fish swimming upstream at a fixed maximum speed. Far from the hole (<code>r &gg; 2M</code>),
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
      <SiteFooter />
    </main>
  );
}

mount(
  'lattice.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
