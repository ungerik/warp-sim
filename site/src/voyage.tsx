// Interstellar warp-bubble voyage from the spaceship's cockpit: traveling
// from rest through near light speed (0.9 c) and beyond light speed (up to
// 100 c, defaulting to 20 c) inside a comoving Alcubierre warp bubble (arXiv:gr-qc/0009013),
// watching 3D stars stream past toward a grand-design spiral galaxy, with
// smooth dynamic acceleration, superluminal cruise, deceleration to a stop,
// and direct comparison against Special Relativity (no bubble).

import { type ReactNode, StrictMode } from 'react';

import { OrbitView } from './components/OrbitView';
import { SitePage } from './components/SitePage';
import { voyage } from './components/voyage';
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

/** The ship at 2 c by the shift of its light, zoomed to about one size. */
const CLOSE_UPS = [
  {
    name: 'arriving',
    label: 't = 25: 2.4×, just arrived',
    alt: 'The ship glows an intense, almost uniform blue with a blue halo around it.',
  },
  {
    name: 'passing',
    label: 't = 30: 1×, seen abreast',
    alt: 'The same ship from the side in its own colours: a white hull, white rings with a blue line, and warm yellow windows.',
  },
  {
    name: 'leaving',
    label: 't = 37: 0.67×, moving away',
    alt: 'The ship from slightly behind, its white hull now a dull amber brown.',
  },
  {
    name: 'receding',
    label: 't = 81: 0.39×, far away',
    alt: 'The ship from behind, its hull a very dark brown that hardly stands out from the black sky; only its engines and the inner faces of its rings still glow pale blue.',
  },
] as const;

function Page() {
  return (
    <SitePage page="voyage">
      <h1>Inside a warp bubble: near light speed and beyond</h1>
      <p>
        Look out from the cockpit of a spaceship as its warp bubble carries it from rest past the
        speed of light towards a spiral galaxy, then brakes to a stop in front of it &mdash; or
        switch <strong>Viewpoint</strong> to <strong>Outside (passing bubble)</strong> to stand
        beside its track, take hold of the ship and pull it through time.{' '}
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
        the ship and stand at rest beside its track while the bubble (
        <a href="https://arxiv.org/abs/gr-qc/0009013">arXiv:gr-qc/0009013</a>) flies past at a
        constant speed. The ship hangs at the bubble&rsquo;s centre, and rows of lights at rest
        along the track show how the bubble bends what is behind it. Every light ray is traced
        backwards through the moving bubble, so it meets the bubble where the bubble was when the
        light crossed it.
      </p>
      <p>
        <strong>Take hold of the ship and pull it</strong> along its track: time runs with it,
        forwards and back. Drag the sky to look around. Hold Shift to fly round the ship, or let the
        camera <strong>follow the ship</strong> and drag anywhere. Flying round it sideways and
        letting time pass come to the same thing, because the passing bubble looks alike from every
        point beside its track; only the background differs. The map under the picture shows the
        same moment from above. You can drag the ship there too, and yourself nearer or further off.
      </p>
      <p>
        <strong>Why you see the ship where it no longer is.</strong> Its light needs time to reach
        you, and the ship flies on meanwhile. The amber mark shows where you see it, the blue one
        where it really is. The light does not come straight either: inside the bubble it is carried
        along with the ship, and only the wall lets it go. The bright line on the map is that light
        ray, traced through the wall.
      </p>
      <p>
        <strong>Slower than light (0.5&thinsp;c):</strong> the ship&rsquo;s light runs ahead of it,
        so you see it coming, blue at first, in its own colour as it passes and redder as it leaves.
        Around it the front wall contracts space and the rear wall expands it, which bends the Milky
        Way and the galaxy into arcs. Light changes colour on its way through a moving wall by{' '}
        <code>g = (1 + v&middot;d&#x0302;<sub>sky</sub>) / (1 + v&middot;d&#x0302;<sub>cam</sub>)</code>{' '}
        (McMonigal, Lewis &amp; O&rsquo;Byrne,{' '}
        <a href="https://arxiv.org/abs/1202.5708">arXiv:1202.5708</a>), so starlight that is not
        bent keeps its colour.
      </p>
      <Still
        name="voyage-outside-subluminal"
        alt="A white spaceship with two rings floats inside a round bubble at the middle of the picture. The bubble squeezes a spiral galaxy and the Milky Way behind it into bright curved arcs, while the stars and the orange and blue lights along the track farther out stay in place."
      >
        0.5&thinsp;c at <code>t = 40</code>, seen from 40 beside the track (bubble radius 10, wall
        1.8). The ship is seen 7&deg; past the closest point, its light shifted to 0.94 of its
        frequency. (<a href="demo/voyage-outside-subluminal.json">scene file</a>)
      </Still>
      <p>
        <strong>Faster than light (2&thinsp;c):</strong> now the ship outruns its own light, and no
        picture of it can warn you. The light it sheds piles up on a cone behind it, as the sound of
        a supersonic aircraft does. Until that Mach cone reaches you, the ship has already passed
        and you still see nothing of it. The first sign is the faint outer edge of the wall, which
        sweeps the stars and lights near the Mach angle apart, <code>sin&thinsp;&theta; = 1/v</code>{' '}
        or 30&deg; to the left (Müller &amp; Weiskopf,{' '}
        <a href="https://arxiv.org/abs/1107.5650">arXiv:1107.5650</a>; Clark, Hiscock &amp; Larson,{' '}
        <a href="https://arxiv.org/abs/gr-qc/9907019">arXiv:gr-qc/9907019</a>).
      </p>
      <Still
        name="voyage-outside-before-boom"
        alt="A calm starry sky with the Milky Way and an untouched spiral galaxy at the centre. Only on the left, four lights along the track and the stars between them are drawn out and pushed apart around an empty patch. There is no ship."
      >
        2&thinsp;c at <code>t = 22</code>: the ship is already 44 past you, and its first light is
        still on the way. On the left the wall&rsquo;s outer edge starts to bend the stars. (
        <a href="demo/voyage-outside-before-boom.json">scene file</a>)
      </Still>
      <p>
        <strong>The flash.</strong> Then everything the ship sent forwards arrives at once: light
        that hung in the bubble&rsquo;s front wall for a long time comes in together with light that
        only just left. It is blueshifted without limit at first, <code>g = 1/(1 &minus; v
        cos&thinsp;&alpha;)</code> for light flying at the angle <code>&alpha;</code> to the
        track, and falls quickly from there. On the map this is the blue edge along which all the
        rings touch.
      </p>
      <Still
        name="voyage-outside-first-light"
        alt="Left of the middle a small, intensely blue ship shines at the edge of a large bubble full of white streaked lights and a blue loop of the Milky Way. The spiral galaxy beside it is drawn out into a long bright band that ends at the ship."
      >
        2&thinsp;c at <code>t = 25</code>, two time units after the first light: the ship&rsquo;s
        light arrives at 2.4 times its frequency, and the wall pulls the galaxy towards it. The small
        black dot beside the ship is where the dark wake opens. (
        <a href="demo/voyage-outside-first-light.json">scene file</a>)
      </Still>
      <p>
        <strong>One ship, not two.</strong> A supersonic source is heard twice, once from where it
        is going and once, backwards, from where it came. A ship in a warp bubble is seen only once:
        for the second picture its light would have to leave the bubble flying ahead of the cone,
        within 60&deg; of the flight direction at 2&thinsp;c, and the front wall holds all such light
        back. What recedes to the left is a wake without a ship.
        In its core are rays that never come from the sky at all. Around it lies starlight
        redshifted into the dark, the more the nearer it is to the core.
      </p>
      <Still
        name="voyage-outside-after-boom"
        alt="The spaceship floats in a bright-rimmed, D-shaped bubble right of the middle, its hull now in warm colours. The bubble's rim shows the bent Milky Way. To its left a wide, completely black band stretches to the edge of the picture."
      >
        2&thinsp;c at <code>t = 37</code>: the bubble moves off to the right with the ship in it, its
        light at 0.67 of its frequency, while the dark wake stretches to the left. (
        <a href="demo/voyage-outside-after-boom.json">scene file</a>)
      </Still>
      <Still
        name="voyage-outside-after-boom-grid"
        alt="The same moment with a sky of coloured ten-degree tiles. The ship is a grey shape inside its bubble. In the left band only a long black oval is empty; all around it the coloured tiles are squeezed into thin stripes that reach the picture's edge."
      >
        The same moment on a sky of 10&deg; tiles without colour shifts, the ship in grey. Only the
        black oval is trapped light. The stripes round it come from the sky, and are black in the
        picture above because they are redshifted. (
        <a href="demo/voyage-outside-after-boom-grid.json">scene file</a>)
      </Still>
      <p>
        <strong>From blue to red.</strong> The ship&rsquo;s own light is always the same white. What
        you see runs from a blue glare through its true colours, at the moment it seems to be right
        beside you, to amber and dark brown as it recedes. The reddening has an end: its light never
        arrives with less than <code>1/(1 + v)</code> of its frequency, a third at 2&thinsp;c and a
        sixth at 5&thinsp;c.
      </p>
      <figure className="warp-figure">
        <div className="warp-stills">
          {CLOSE_UPS.map(({ name, label, alt }) => (
            <a key={name} href={`demo/voyage-outside-ship-${name}.json`}>
              <img
                src={`demo/voyage-outside-ship-${name}.png`}
                width={640}
                height={640}
                loading="lazy"
                alt={alt}
              />
              <span>{label}</span>
            </a>
          ))}
        </div>
        <figcaption className="warp-caption">
          One ship at 2&thinsp;c, four moments, all at the same exposure and zoomed until it is about
          the same size. Only the shift of its light changes its colour and brightness; the number
          is its frequency on arrival compared with the ship&rsquo;s own. Each picture links to its
          scene file.
        </figcaption>
      </figure>
      <p>
        Like the cockpit view this is a <i>preview</i>. The bubble&rsquo;s bending of light is
        checked in double precision against an independent integrator that moves the bubble through
        time, below, at and above light speed. On 640&times;360 frames of the sky without a ship (60
        beside the track, 34 moments from 0.5 to 20&thinsp;c), 99&thinsp;% of the
        renderer&rsquo;s pixels lie within 0.006&thinsp;px of the double-precision reference. The
        largest error of a single pixel, where the bubble pinches the sky most, stays under
        0.2&thinsp;px up to 2&thinsp;c, 0.5&thinsp;px at 5 and 10&thinsp;c and 1.5&thinsp;px at
        20&thinsp;c (
        <a href="https://github.com/ungerik/warp-sim/blob/main/crates/diff/tests/passing_ship.rs">
          the test
        </a>{' '}
        repeats the worst moment at each speed). The ship appears where a second trace,
        made for the marks and the map, expects it, to 0.05&deg;. The ship itself and the lights are
        drawn by the GPU only. The ship is lit by its own lamps: no starlight falls on it, and it
        casts no shadow.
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
