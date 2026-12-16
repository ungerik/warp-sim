// Interstellar warp-bubble voyage from the spaceship's cockpit: traveling
// from rest through near light speed (0.9 c) and beyond light speed (up to
// 100 c, defaulting to 20 c) inside a comoving Alcubierre warp bubble (arXiv:gr-qc/0009013),
// watching 3D stars stream past toward a grand-design spiral galaxy, with
// smooth dynamic acceleration, superluminal cruise, deceleration to a stop,
// and direct comparison against Special Relativity (no bubble).

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { OrbitView } from './components/OrbitView';
import { voyage } from './components/voyage';
import './page.css';

function Page() {
  return (
    <main>
      <p className="product">
        <a href="./">warp-sim</a> <span aria-hidden="true">·</span>{' '}
        <a href="s4.html">The S4 hover test</a>
      </p>
      <h1>Inside a warp bubble: near light speed and beyond</h1>
      <p>
        Look out from the cockpit of a spaceship crossing interstellar space toward a spiral
        galaxy. Every pixel is a light ray traced backwards from the ship through the curved
        spacetime of Miguel Alcubierre&rsquo;s warp bubble (
        <a href="https://arxiv.org/abs/gr-qc/0009013">arXiv:gr-qc/0009013</a>) out into the
        surrounding 3D starfield and galaxy, shifting each star&rsquo;s colour and brightness by
        its exact relativistic frequency ratio. Watch the ship accelerate from rest across light
        speed (1&thinsp;c) to 20&thinsp;c, cruise past streaming stars, and decelerate smoothly to
        a stop right before the galaxy &mdash; or drag to look 360° around the ship, including
        straight behind you where a black superluminal horizon opens once you pass 1&thinsp;c.
      </p>
      <OrbitView
        scene="demo/voyage.json"
        poster="demo/voyage.png"
        width={1280}
        height={720}
        model={voyage}
        previewTarget={30}
        alt="View from inside a spaceship warp bubble traveling at twice the speed of light toward a glowing blue-shifted spiral galaxy surrounded by 3D stars and the Milky Way."
        caption={
          <>
            The spaceship sits at rest inside the flat interior of a comoving Alcubierre warp
            bubble heading toward a procedural spiral galaxy through a 3D foreground starfield and
            Demo 1&rsquo;s Milky Way. The still shown until your GPU takes over is the same 2&thinsp;c
            frame rendered by <code>warp-sim render</code>.
          </>
        }
      />
      <h2 id="voyage-preview">What happens as you accelerate, cross c, and come to a stop</h2>
      <p>
        In the spaceship&rsquo;s comoving coordinates{' '}
        <code>X = x &minus; v t</code>, Alcubierre&rsquo;s line element is{' '}
        <code>
          ds&sup2; = &minus;dt&sup2; + (dX + v(1 &minus; f(r)) dt)&sup2; + dY&sup2; + dZ&sup2;
        </code>
        . Deep inside the bubble (<code>f = 1</code>), spacetime is completely flat: the crew feels{' '}
        <strong>0&thinsp;g</strong> (free fall) and ship clocks tick at the external rate{' '}
        <code>d&tau;/dt = 1</code> even at 20&thinsp;c. Outside the bubble wall (<code>f = 0</code>),
        the universe streams past at <code>&minus;v</code> while remaining flat. This demo is a{' '}
        <i>preview</i>: the comoving metric passes its 120-digit SymPy symbolic check and its axial
        shifts match Clark, Hiscock &amp; Larson (
        <a href="https://arxiv.org/abs/gr-qc/9907019">arXiv:gr-qc/9907019</a>) to 10<sup>&minus;7</sup>;
        each animated frame traces the instantaneous constant-velocity geometry at the ship&rsquo;s
        current speed (the quasi-static sequence; time-dependent wall-ramp radiation on
        light-crossing timescales is deferred to Milestone 4).
      </p>
      <p>
        <strong>Accelerating past 1&thinsp;c inside the warp bubble:</strong> light coming from
        straight ahead is blueshifted by <code>g = 1 + v</code> (no Lorentz time-dilation factor{' '}
        <code>&gamma;</code>), turning the approaching spiral galaxy electric blue-white as you
        speed up. Light trying to catch up from straight behind is redshifted by{' '}
        <code>g = 1 &minus; v</code>; the instant your speed reaches <code>1.0&thinsp;c</code>, a
        black <strong>superluminal event horizon</strong> pinches open behind the ship where rear
        light can no longer catch up (see Müller &amp; Weiskopf,{' '}
        <a href="https://arxiv.org/abs/1107.5650">arXiv:1107.5650</a>). Switch to{' '}
        <strong>Rear view (180°)</strong> or <strong>Horizon rim (135°)</strong> during playback to
        watch the horizon tear open at 1&thinsp;c and snap shut as you brake back below light speed.
      </p>
      <p>
        <strong>Coming to a stop &mdash; warp bubble vs. relativistic rocket:</strong> switch{' '}
        <strong>Flight mode</strong> to <strong>Relativistic rocket (0 → 0.96 c → 0)</strong> to
        fly the exact same approach without a warp bubble (Special Relativity). As a conventional
        rocket accelerates toward 0.96&thinsp;c, relativistic aberration pulls stars from behind
        into a blindingly blueshifted tunnel ahead (<code>g = &radic;((1+v)/(1&minus;v)) = 7.0&times;</code>
        ) and actually makes the spiral galaxy appear to <em>shrink</em> even as you race toward
        it. Then, as you fire braking thrusters and slow back to 0&thinsp;c near the galaxy,
        aberration unwinds and the spiral galaxy dramatically blooms across the entire viewport
        while relaxing from electric blue back into its true golden core, sapphire arms, and
        rose-pink nebulae.
      </p>
      <p>
        <strong>Full Planck spectra, emerging infrared stars, CMB glow, and HDR:</strong> real
        stars radiate across a continuous Planck spectrum from far-infrared heat through visible
        light into the ultraviolet. Every source is evaluated through a precomputed 1&thinsp;nm CIE
        1931 spectral lookup table (500&thinsp;K&ndash;1,000,000&thinsp;K) and presented on an
        extended-range <code>rgba16float</code> HDR canvas (<code>ExtendedSrgb</code>) when
        supported. Because thermal infrared heat shifts <em>into</em> the visible
        380&ndash;740&thinsp;nm band as you blueshift, already-visible stars never vanish ahead
        &mdash; they brighten toward Rayleigh&ndash;Jeans blue &mdash; while previously invisible
        cold brown dwarfs (170&ndash;1,150&thinsp;K) and cosmologically redshifted distant infrared
        galaxies (<code>z &approx; 4&ndash;30+</code>) emerge out of the dark sky ahead in crimson,
        gold, and white as your blueshift lifts their heat into view (and fade back into infrared
        darkness when you brake). The 2.7255&thinsp;K Cosmic Microwave Background (Fixsen 2009,{' '}
        <a href="https://doi.org/10.1088/0004-637X/707/2/916">doi:10.1088/0004-637X/707/2/916</a>)
        is evaluated at <code>T<sub>obs</sub> = 2.7255&thinsp;g</code>: invisible at ordinary speeds,
        it emerges past the Draper point in deep crimson and brightens into warm white under extreme
        blueshift (<code>g &gg; 100</code>).
      </p>
      <p>
        <strong>Camera optics (non-GR):</strong> the{' '}
        <strong>Bloom &amp; diffraction spikes</strong>,{' '}
        <strong>Auto-exposure (eye adaptation)</strong>, and <strong>Optical vignette</strong>{' '}
        switches control a separate linear-HDR post-processing stage that simulates lens optics
        rather than spacetime curvature. Every switch toggles independently of the geodesic ray
        trace; the Karis/Jimenez bloom pyramid and 6-point hexagonal aperture spikes operate in
        linear light while keeping captured and trapped event horizons strictly pitch black, and
        sub-pixel R2 jitter accumulation refines stars cleanly at rest without changing brightness
        between preview and full resolution.
      </p>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('voyage.html has no #root');
createRoot(root).render(
  <StrictMode>
    <Page />
  </StrictMode>,
);
