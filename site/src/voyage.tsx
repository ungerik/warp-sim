// Interstellar warp-bubble voyage from the spaceship's cockpit: traveling
// from rest through near light speed (0.9 c) and beyond light speed (up to
// 100 c, defaulting to 20 c) inside a comoving Alcubierre warp bubble (arXiv:gr-qc/0009013),
// watching 3D stars stream past toward a grand-design spiral galaxy, with
// smooth dynamic acceleration, superluminal cruise, deceleration to a stop,
// and direct comparison against Special Relativity (no bubble).

import { StrictMode } from 'react';

import { OrbitView } from './components/OrbitView';
import { SitePage } from './components/SitePage';
import { voyage } from './components/voyage';
import { mount } from './mount';
import './page.css';

function Page() {
  return (
    <SitePage page="voyage">
      <h1>Inside a warp bubble: near light speed and beyond</h1>
      <p>
        Look out from the cockpit of a spaceship as its warp bubble carries it from rest past the
        speed of light towards a spiral galaxy, then brakes to a stop in front of it &mdash; or
        switch <strong>Viewpoint</strong> to <strong>Outside (passing bubble)</strong> to stand at
        rest beside its track and watch the bubble cross the sky.{' '}
        <strong>Drag the picture</strong> to look around 360&deg;.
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
            bubble heading toward a procedural spiral galaxy through a 3D foreground starfield, with
            a made-up Milky Way behind. The still shown until your GPU takes over is the same 2&thinsp;c
            frame rendered by <code>warp-sim render</code>.
          </>
        }
      />
      <p>
        Every pixel is a light ray traced backwards from the ship through the curved spacetime of
        Miguel Alcubierre&rsquo;s warp bubble (
        <a href="https://arxiv.org/abs/gr-qc/0009013">arXiv:gr-qc/0009013</a>) out into the
        surrounding stars and galaxy, each star&rsquo;s colour and brightness shifted by its exact
        relativistic frequency ratio. The flight as it opens crosses light speed, cruises at
        20&thinsp;c past streaming stars and slows down smoothly.
      </p>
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
        current speed, as if it had always flown that fast. What a wall sends out while the speed
        changes is left out.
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
        galaxies (<code>z ≈ 4&ndash;30+</code>) emerge out of the dark sky ahead in crimson,
        gold, and white as your blueshift lifts their heat into view (and fade back into infrared
        darkness when you brake). The 2.7255&thinsp;K Cosmic Microwave Background (Fixsen 2009,{' '}
        <a href="https://doi.org/10.1088/0004-637X/707/2/916">doi:10.1088/0004-637X/707/2/916</a>)
        is evaluated at <code>T<sub>obs</sub> = 2.7255&thinsp;g</code>: invisible at ordinary speeds,
        it emerges past the Draper point in deep crimson and brightens into warm white under extreme
        blueshift (<code>g ≫ 100</code>).
      </p>
      <h2 id="outside-preview">Seen from outside: a passing warp bubble</h2>
      <p>
        Switch <strong>Viewpoint</strong> to <strong>Outside (passing bubble)</strong> to step off
        the ship and stand at rest in flat space beside its flight track while a constant-velocity
        Alcubierre bubble (
        <a href="https://arxiv.org/abs/gr-qc/0009013">arXiv:gr-qc/0009013</a>) crosses in front of
        the Milky Way and the spiral galaxy. Each pixel&rsquo;s light ray is traced backwards in
        time through the moving geometry, meeting the bubble wall where the bubble actually was when
        the light crossed it &mdash; never a frozen snapshot at one instant. Scrubbing{' '}
        <strong>Scene time</strong> back and forth replays the exact same frames deterministically.
        Like the cockpit view, this outside view is a <i>preview</i>: its constant-velocity comoving
        implementation is proven in double precision against an independent time-dependent external
        integrator across subluminal, luminal and superluminal speeds, while the full pixel-by-pixel
        validation ladder is open milestone-4 work.
      </p>
      <p>
        <strong>Below the speed of light (0.5&thinsp;c &ndash; 0.9&thinsp;c):</strong> light
        outruns the bubble, so you see a single lensed warp bubble glide smoothly from left to
        right. As the bubble passes, its front wall contracts space and its rear wall expands it,
        bending background stars and spiral arms into curved arcs. Because the metric changes with
        time as the bubble moves across the sky, starlight that is deflected by the moving walls
        also shifts in frequency by{' '}
        <code>g = (1 + v&middot;d&#x0302;<sub>sky</sub>) / (1 + v&middot;d&#x0302;<sub>cam</sub>)</code>{' '}
        (see McMonigal, Lewis &amp; O&rsquo;Byrne,{' '}
        <a href="https://arxiv.org/abs/1202.5708">arXiv:1202.5708</a>): unbent stars stay at their
        true colours (<code>g = 1</code>), while lensed arcs are blueshifted on one side of the wall
        and redshifted on the other.
      </p>
      <p>
        <strong>Faster than light (&gt; 1&thinsp;c) &mdash; the optical sonic boom:</strong> once
        the bubble exceeds 1&thinsp;c, it outruns the light it bends, just as a supersonic aircraft
        outruns its sound (Müller &amp; Weiskopf,{' '}
        <a href="https://arxiv.org/abs/1107.5650">arXiv:1107.5650</a>; Clark, Hiscock &amp; Larson,{' '}
        <a href="https://arxiv.org/abs/gr-qc/9907019">arXiv:gr-qc/9907019</a>). Scrub{' '}
        <strong>Scene time</strong> before the <strong>Centre optical boom</strong> time{' '}
        <code>t<sub>boom</sub> = D &radic;(1 &minus; 1/v&sup2;)</code>: even though the bubble has
        already physically passed closest approach (<code>t = 0</code>), the sky looks completely
        calm because no light from the bubble has reached you yet. When the Mach cone arrives (first
        from the near edge of the wall at{' '}
        <code>(D &minus; R) &radic;(1 &minus; 1/v&sup2;)</code>), a violent flash of lensed,
        blueshifted starlight erupts out of empty sky at the Mach angle{' '}
        <code>cos&thinsp;&theta; = &minus;1/v</code> (30&deg; left of broadside at 2&thinsp;c) and{' '}
        <strong>splits into two separate images racing in opposite directions</strong>: a forward
        image sweeping right in forward time, and a second <em>time-reversed</em> image receding left
        along the incoming track &mdash; light from the bubble&rsquo;s earlier approach arriving
        late. Dark black crescents inside the superluminal walls mark trapped horizons where
        backward light rays cannot escape the faster-than-light flow.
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
    </SitePage>
  );
}

mount(
  'voyage.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
