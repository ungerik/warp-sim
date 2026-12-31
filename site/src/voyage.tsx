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
        Like the cockpit view, this outside view is a <i>preview</i>: the comoving coordinate
        transform is proven in double precision against an independent time-dependent external
        integrator across subluminal, luminal and superluminal speeds. Against the f64 oracle on
        640&times;360 outside frames (<code>D = 60</code>, <code>R = 10</code>, wall{' '}
        <code>1.8</code>), the GPU matches with zero class flips everywhere and 99&thinsp;% of
        pixels within 0.004&thinsp;px; the largest sky displacement is 0.004&thinsp;px at
        0.5&thinsp;c and 0.0002&ndash;0.17&thinsp;px across 2&thinsp;c (all under the 0.5&thinsp;px
        validation line), rising to 0.89&thinsp;px at 5&thinsp;c and 0.81&thinsp;px at 10&thinsp;c
        right at the sharpest caustic pinch where warp scenes have no critical mask yet. Full
        validation is open milestone-4 work.
      </p>
      <p>
        <strong>Below the speed of light (0.5&thinsp;c &ndash; 0.9&thinsp;c):</strong> light
        outruns the bubble, so you see a single compact lensed distortion glide smoothly from left
        to right. Its front wall contracts space and its rear wall expands it, bending the Milky Way
        and spiral galaxy into bright curved arcs while leaving the rest of the sky untouched.
        Because the metric moves as light crosses it, deflected starlight shifts in frequency by{' '}
        <code>g = (1 + v&middot;d&#x0302;<sub>sky</sub>) / (1 + v&middot;d&#x0302;<sub>cam</sub>)</code>{' '}
        (McMonigal, Lewis &amp; O&rsquo;Byrne,{' '}
        <a href="https://arxiv.org/abs/1202.5708">arXiv:1202.5708</a>): unbent stars keep their true
        colours (<code>g = 1</code>), while rays deflected through the walls shift mildly red or
        blue.
      </p>
      <Still
        name="voyage-outside-subluminal"
        alt="A 0.5 c warp bubble passing broadside in front of the Milky Way and a spiral galaxy. A single compact bean-shaped lens distortion sits at the centre of the frame, pinching the spiral galaxy's core onto its left edge and stretching its arms along the bright curved rim while surrounding stars stay calm."
      >
        Subluminal pass at 0.5&thinsp;c (<code>t = 60</code>, camera 60 from the track,{' '}
        <code>R = 10</code>, wall 1.8): a single compact lensed image crosses broadside in front of
        the spiral galaxy, with no trapped horizon rays. (
        <a href="demo/voyage-outside-subluminal.json">scene file</a>)
      </Still>
      <p>
        <strong>Faster than light (&gt; 1&thinsp;c) &mdash; early tail lensing before the boom:</strong>{' '}
        above light speed the bubble outruns the light it bends, forming a Mach cone whose wavefront
        from the bubble&rsquo;s centre arrives at{' '}
        <code>t<sub>boom</sub> = D &radic;(1 &minus; 1/v&sup2;)</code> (52.0 at 2&thinsp;c and{' '}
        <code>D = 60</code>) from the Mach angle <code>cos&thinsp;&theta; = &minus;1/v</code>{' '}
        (&minus;30&deg; left of broadside; Müller &amp; Weiskopf,{' '}
        <a href="https://arxiv.org/abs/1107.5650">arXiv:1107.5650</a>; Clark, Hiscock &amp; Larson,{' '}
        <a href="https://arxiv.org/abs/gr-qc/9907019">arXiv:gr-qc/9907019</a>). A sphere of radius{' '}
        <code>r</code> meets that wavefront <code>r</code> earlier, at{' '}
        <code>t<sub>boom</sub> &minus; r</code>: so the <code>r = R</code> wall midpoint arrives at{' '}
        <code>t = 42.0</code>, and the sky stays genuinely calm only until the smooth outer tail of
        Alcubierre&rsquo;s wall crosses the Mach cone (up to about <code>t = 35</code>, where
        deflections stay under 0.02&deg;). By <code>t = 40</code> &mdash; still ahead of the{' '}
        <code>r = R</code> wall &mdash; rays aimed near &minus;30&deg; graze the outer slope at{' '}
        <code>r &approx; 12</code> (where the shift is already ~10&thinsp;% of its peak) along a
        long chord parallel to the bubble&rsquo;s path, visibly streaking and{' '}
        <strong>blueshifting</strong> stars (up to 10.8&deg; bend and <code>g = 1.69&times;</code>)
        before the main bubble arrives.
      </p>
      <Still
        name="voyage-outside-before-boom"
        alt="A starry sky with the Milky Way and an untouched spiral galaxy at centre, seen at 2 c and t = 40 before the main wall arrives. Left of centre around 30 degrees, a small oval patch of stars is already streaked and faintly blueshifted by the outer tail of the approaching wall."
      >
        At 2&thinsp;c and <code>t = 40</code>, before the <code>r = R</code> wall arrives at{' '}
        <code>t = 42.0</code>: rays along the &minus;30&deg; Mach direction graze the smooth outer
        wall tail at <code>r &approx; 12</code>, streaking and blueshifting stars left of centre
        while the spiral galaxy ahead is still undisturbed. (
        <a href="demo/voyage-outside-before-boom.json">scene file</a>)
      </Still>
      <p>
        <strong>After the centre boom &mdash; forward ring, redshifted dark band and trapped core:</strong>{' '}
        once the main wall and centre cross the Mach cone (<code>t &ge; 52.0</code> at 2&thinsp;c),
        the picture splits into two distinct features moving apart. Sweeping right is a bright,
        sharply outlined <strong>forward-moving bubble ring</strong> showing lensed, modestly
        blueshifted Milky Way light inside and around its wall. Stretching left all the way to the
        edge of the frame is a wide <strong>pitch-black receding band</strong> (light from the
        bubble&rsquo;s earlier approach arriving late in reverse time). That wide black band has two
        different causes: only a narrow horizontal core (~2&thinsp;% of the frame at{' '}
        <code>t = 56</code>) consists of genuinely <strong>trapped horizon rays</strong> that cannot
        escape the superluminal flow. Most of the dark band surrounding that core consists of
        escaped background sky rays whose starlight is <strong>redshifted to darkness</strong>: the
        frequency ratio drops below 1&thinsp;% (down to <code>g &approx; 0.0025</code>) right beside
        the trapped core, then rises smoothly outwards through a few per cent to a few tens of per
        cent across the band (median <code>g &approx; 0.075</code>, passing roughly 0.02, 0.1 and
        0.3 to about 0.5 near the band&rsquo;s edge). At those ratios visible starlight is shifted
        into the infrared and strongly dimmed, so the whole band reads black to the eye. Switch on
        the <strong>Numbered grid sky</strong> under Diagnostics &mdash; or compare the two{' '}
        <code>t = 56</code> stills below &mdash; to separate the narrow black trapped core from the
        wide stretched band of redshifted sky around it.
      </p>
      <Still
        name="voyage-outside-after-boom"
        alt="At 2 c and t = 56, just after the centre boom. Near the centre sits a bright, rounded bubble ring with distorted Milky Way light inside it; to its left a wide pitch-black horizontal band stretches all the way to the left edge of the starry sky."
      >
        At 2&thinsp;c and <code>t = 56</code>, just after the centre boom (<code>t = 52.0</code>):
        the bright forward-moving bubble ring sweeps right across the Milky Way while a wide dark
        receding band stretches to the left edge. Outside its narrow trapped core, the band is
        escaped starlight whose frequency ratio rises from under 1&thinsp;% beside the core through
        a few per cent to a few tens of per cent toward the edge, shifted into the infrared and
        dimmed to darkness. (
        <a href="demo/voyage-outside-after-boom.json">scene file</a>)
      </Still>
      <Still
        name="voyage-outside-after-boom-grid"
        alt="The exact same 2 c, t = 56 frame rendered with the 10-degree coloured numbered grid sky. Inside the left band, only a narrow solid-black horizontal oval is trapped; above, below and to the left of it, stretched coloured grid tiles reach the left edge, proving those rays escaped to the sky."
      >
        The exact same <code>t = 56</code> frame on the 10&deg; numbered grid (unshifted by Doppler
        dimming): only the narrow solid-black horizontal oval inside the left wake is genuinely
        trapped rays; the wide stretched coloured tiles around it are escaped sky rays whose redshift
        gradient (from <code>g &lt; 0.01</code> at the core&rsquo;s rim to ~0.5 near the edge)
        shifts and dims them to black in the starfield view above. (
        <a href="demo/voyage-outside-after-boom-grid.json">scene file</a>)
      </Still>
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
