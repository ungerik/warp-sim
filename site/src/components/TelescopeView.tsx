// The telescope figure and section (black-hole.html): our black hole, rendered
// live and blurred as a telescope of chosen resolution would see it, beside the
// published images of the Event Horizon Telescope at the same angular scale.
//
//   ┌ our picture (live) ┐ ┌ the real image ┐
//   ├ source line        ┤ ├ its credit     ┤
//   lead group: which black hole, how sharp, the measured ring
//   caption
//   card: the resolution, the viewing angle and the spin
//
// It uses the live figure's lifecycle, frame and labels (Renderer.tsx), but
// not OrbitView's draggable camera: the comparison holds only from Earth's
// vantage point, so dragging does nothing and the wheel scrolls the page.
// Without WebGPU the lead controls still switch between the project-rendered
// stills from `warp-sim render`. live/telescope.ts builds the scenes;
// public/eht holds the published images with their credit and licence.
//
// The section is self-contained so the page that includes it is one line:
// <TelescopeSection />.

import { type ReactNode, useCallback, useContext, useEffect, useId, useRef, useState } from 'react';

import { PageQuery, readFields, updateQuery, useSetting, writeFields } from '../settings';
import { useBrowserValue } from '../hydration';
import type { Scheduler } from '../live/controller';
import { iscoRadius, SPIN_RANGE } from '../live/disk';
import { type Engine, SceneError } from '../live/engine';
import type { LiveSlot } from '../live/slot';
import {
  ANGLE_RANGE,
  BEAM_RANGE,
  clampTelescopeView,
  EHT_BEAM_UAS,
  FIELD_UAS,
  openingView,
  sameView,
  stillOf,
  type Target,
  type TargetId,
  TARGETS,
  telescopeSceneFor,
  type TelescopeView as View,
} from '../live/telescope';
import type { SceneFile } from '../live/view';
import { canvasSize } from './OrbitView';
import { FigureFrame, FigureStatus, SceneText, useLiveFigure } from './Renderer';
import './telescope.css';
import { Dial, Switch, ValuesPending } from './widgets';

/** The pictures' size in pixels: our stills' and the cropped published images'. */
const SIDE = 720;

/** The published image of each black hole (public/eht/CREDITS.txt). */
const PUBLISHED: Record<TargetId, { image: string; page: string; alt: string }> = {
  'm87': {
    image: 'eht/m87.png',
    page: 'https://www.eso.org/public/images/eso1907a/',
    alt: 'The Event Horizon Telescope’s image of M87*: a blurry orange ring around a dark centre, brightest at the bottom.',
  },
  'sgr-a': {
    image: 'eht/sgr-a.png',
    page: 'https://www.eso.org/public/images/eso2208-eht-mwa/',
    alt: 'The Event Horizon Telescope’s image of Sagittarius A*: a blurry orange ring around a dark centre, with three brighter spots along it.',
  },
};

const altOf = ({ target, beamUas }: View): string =>
  beamUas < EHT_BEAM_UAS / 2
    ? `Our simulation of ${TARGETS[target].name} through a perfect telescope: a dark disc inside a thin, sharp ring of light, brightest at the bottom.`
    : `Our simulation of ${TARGETS[target].name}, blurred to radio-telescope resolution: a soft orange ring around a dark centre, brightest at the bottom.`;

/** The published ring diameter, drawn at the pictures' scale around their centre. */
function MeasuredRing({ target }: { target: Target }) {
  return (
    <svg className="warp-telescope-ring" viewBox={`0 0 ${FIELD_UAS} ${FIELD_UAS}`} aria-hidden="true">
      <circle cx={FIELD_UAS / 2} cy={FIELD_UAS / 2} r={target.ringUas / 2} />
    </svg>
  );
}

export interface TelescopeViewProps {
  /** The scene file every view is made from. */
  scene?: string;
  caption?: ReactNode;
  /** For tests: the renderer, the live slot and the frame scheduler. */
  engine?: Engine;
  slot?: LiveSlot;
  scheduler?: Scheduler;
}

export function TelescopeView({
  scene = 'demo/telescope-m87.json',
  caption,
  engine,
  slot,
  scheduler,
}: TelescopeViewProps) {
  const query = useContext(PageQuery);
  const [view, setView] = useState<View>(() =>
    clampTelescopeView(readFields(query, 'telescope.', { ...openingView('m87') }, { target: ['m87', 'sgr-a'] })),
  );
  useEffect(() => {
    if (query) updateQuery('telescope', (params) =>
      writeFields(params, 'telescope.', { ...openingView('m87') }, { ...view }),
    );
  }, [query, view]);
  const viewRef = useRef(view);
  const [ring, setRing] = useSetting<boolean>('telescope.ring', false);
  /** The scene file and the canvas size of the current start. */
  const base = useRef<{ file: SceneFile; size: [number, number] } | undefined>(undefined);
  const [ready, setReady] = useState(false);
  /** The scene last sent to the renderer: the same scene twice is one revision, not two. */
  const sent = useRef<string | undefined>(undefined);
  const [sceneText] = useState(() => new SceneText());
  /** The last start failed: the next one fetches the scene file afresh. */
  const failedBefore = useRef(false);
  const frameWidth = useRef<() => number>(() => 0);
  const targetName = useId();
  const captionId = useId();

  const loadScene = useCallback(async () => {
    const again = failedBefore.current;
    failedBefore.current = false;
    const text = await sceneText.load(scene, again);
    try {
      const file = JSON.parse(text) as SceneFile;
      const size = canvasSize(frameWidth.current(), globalThis.devicePixelRatio || 1, SIDE, SIDE);
      const json = telescopeSceneFor(file, viewRef.current, ...size);
      base.current = { file, size };
      sent.current = json;
      setReady(true);
      return json;
    } catch (err) {
      throw new SceneError(`not a scene file: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [scene, sceneText]);

  const live = useLiveFigure({
    scene,
    loadScene,
    // Where the poster shows another picture than the controls say, a
    // preview comes first and covers it.
    startOptions: () => ({
      interactive: true,
      previewFirst: !sameView(viewRef.current, stillOf(viewRef.current).view),
    }),
    engine,
    slot,
    scheduler,
  });
  frameWidth.current = () => live.frame.current?.clientWidth ?? 0;
  const { snapshot, controller } = live;
  const { state } = snapshot;
  useEffect(() => {
    if (state === 'failed') failedBefore.current = true;
  }, [state]);

  const steer = (change: Partial<View>) => {
    const next = clampTelescopeView({ ...viewRef.current, ...change });
    viewRef.current = next;
    setView(next);
    if (!base.current) return;
    const json = telescopeSceneFor(base.current.file, next, ...base.current.size);
    if (json === sent.current) return;
    sent.current = json;
    controller.update(json);
  };

  const target = TARGETS[view.target];
  const published = PUBLISHED[view.target];
  const still = stillOf(view);
  const hydrated = useBrowserValue(() => true, false);
  const rendered = state === 'live' || state === 'done';
  /** The dials need the renderer; the buttons have a still for each choice. */
  const dials = ready && state !== 'failed';
  const unsupported = state === 'unsupported';
  /** What the left picture shows now. */
  const shown = rendered ? view : still.view;
  const sharpness = (v: View) =>
    v.beamUas === 0 ? 'unblurred (perfect telescope)' : `blurred to ${v.beamUas} µas`;

  return (
    <figure
      ref={live.figure}
      className="warp-figure warp-telescope ui"
      data-state={state}
      data-progress={snapshot.progress.toFixed(3)}
      data-revision={snapshot.revision ?? ''}
      aria-labelledby={caption ? captionId : undefined}
      tabIndex={-1}
    >
      <div className="warp-telescope-pair">
        <div className="warp-telescope-pane">
          <p className="warp-telescope-title">
            <strong>Our simulation</strong>{' '}
            <span className="ui-badge" title="GPU-only radio gas; not yet checked against the f64 CPU oracle">
              preview
            </span>
          </p>
          <FigureFrame live={live} poster={still.poster} width={SIDE} height={SIDE} alt={altOf(shown)}>
            {ring && <MeasuredRing target={target} />}
          </FigureFrame>
          <p className="warp-telescope-credit">
            {TARGETS[shown.target].name}, {sharpness(shown)}, viewed {shown.angleDeg}° from its spin axis, spin a/M ={' '}
            {shown.spin.toFixed(2)}. Scale bar: 50&nbsp;µas.
          </p>
          <div className="warp-telescope-status">
            <FigureStatus
              live={live}
              scene={scene}
              poster={still.poster}
              posterSource="gpu"
              unsupportedNote="A recent Chrome, Edge or Safari renders it live at any resolution, viewing angle and spin."
            />
          </div>
        </div>
        <div className="warp-telescope-pane">
          <p className="warp-telescope-title">
            <strong>The real image</strong> <span>{target.name}, observed April 2017</span>
          </p>
          <div className="warp-frame" style={{ aspectRatio: '1 / 1' }}>
            <img className="warp-poster" src={published.image} width={SIDE} height={SIDE} alt={published.alt} />
            {ring && <MeasuredRing target={target} />}
          </div>
          <p className="warp-telescope-credit">
            Credit: <a href={published.page}>EHT Collaboration</a> (
            <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>), via ESO; cropped to 128&nbsp;µas,
            scaled, and 50&nbsp;µas scale bar added.
          </p>
        </div>
      </div>
      <fieldset className="warp-lead-controls ui-lead" disabled={!hydrated}>
        <legend className="warp-visually-hidden">Which black hole, and how sharp</legend>
        <div className="ui-row">
          <span role="radiogroup" aria-label="Black hole" className="ui-seg ui-seg-lead">
            {Object.values(TARGETS).map(({ id, name }) => (
              <label key={id}>
                <input
                  type="radio"
                  name={targetName}
                  checked={view.target === id}
                  onChange={() => steer({ ...openingView(id), beamUas: view.beamUas })}
                />
                {name}
              </label>
            ))}
          </span>
          <Switch checked={ring} onChange={setRing}>
            Show measured ring ({target.ringUas} ± {target.ringErrorUas} µas)
          </Switch>
        </div>
        <div className="ui-row">
          <span className="ui-seg" role="group" aria-label="Resolution of our picture">
            <button
              type="button"
              aria-pressed={view.beamUas === EHT_BEAM_UAS}
              onClick={() => steer({ beamUas: EHT_BEAM_UAS })}
            >
              EHT resolution (20 µas)
            </button>
            <button type="button" aria-pressed={view.beamUas === 0} onClick={() => steer({ beamUas: 0 })}>
              Perfect telescope
            </button>
          </span>
        </div>
      </fieldset>
      {caption && (
        <p id={captionId} className="warp-caption">
          {caption}
        </p>
      )}
      {!unsupported && (
        <ValuesPending.Provider value={!ready}>
          <fieldset className="warp-controls" disabled={!dials}>
            <legend className="warp-visually-hidden">The telescope and the black hole</legend>
            <div className="ui-card">
              <div className="ui-dials">
                <Dial
                  label="Blur (µas)"
                  value={view.beamUas}
                  min={BEAM_RANGE[0]}
                  max={BEAM_RANGE[1]}
                  step={1}
                  text={view.beamUas === 0 ? 'none' : `${view.beamUas}`}
                  announce={view.beamUas === 0 ? 'no blur' : `${view.beamUas} microarcseconds`}
                  widest="none"
                  onChange={(beamUas) => steer({ beamUas })}
                />
                <Dial
                  label="Viewing angle"
                  value={view.angleDeg}
                  min={ANGLE_RANGE[0]}
                  max={ANGLE_RANGE[1]}
                  step={1}
                  text={`${view.angleDeg}°`}
                  announce={`${view.angleDeg}° from the spin axis`}
                  widest="89°"
                  onChange={(angleDeg) => steer({ angleDeg })}
                />
                <Dial
                  label="Spin a/M"
                  value={view.spin}
                  min={SPIN_RANGE[0]}
                  max={SPIN_RANGE[1]}
                  step={0.01}
                  text={view.spin.toFixed(2)}
                  announce={`a/M = ${view.spin.toFixed(2)}, the gas from ${iscoRadius(view.spin).toFixed(2)} M outwards`}
                  widest="0.00"
                  onChange={(spin) => steer({ spin })}
                />
              </div>
            </div>
            {snapshot.notice && (
              <p className="warp-label" role="status">
                This view cannot be rendered live ({snapshot.notice}); the picture shows the last one that can.
              </p>
            )}
          </fieldset>
        </ValuesPending.Provider>
      )}
    </figure>
  );
}

const M87_1 = 'https://doi.org/10.3847/2041-8213/ab0ec7';
const M87_4 = 'https://doi.org/10.3847/2041-8213/ab0e85';
const M87_5 = 'https://doi.org/10.3847/2041-8213/ab0f43';
const M87_6 = 'https://doi.org/10.3847/2041-8213/ab1141';
const SGRA_1 = 'https://doi.org/10.3847/2041-8213/ac6674';
const GRALLA = 'https://arxiv.org/abs/1906.00873';
const GRALLA_DOI = 'https://doi.org/10.1103/PhysRevD.100.024018';

/** Our black hole beside the Event Horizon Telescope's real images, on black-hole.html. */
export function TelescopeSection() {
  return (
    <section aria-labelledby="telescope" className="warp-telescope-section">
      <h2 id="telescope">Our black hole beside the real image</h2>
      <p>
        The Event Horizon Telescope (EHT) has imaged two black holes, and here each real image stands beside one
        ray traced by <code>warp-sim</code> at the same scale and with the same blur. Switch to{' '}
        <em>Perfect telescope</em> to see the sharp structure the blur hides.
      </p>
      <TelescopeView
        caption={
          <>
            Both frames span 128 µas with north up, east to the left, and a 50 µas scale bar.{' '}
            <strong>Matched to observations:</strong> the angular gravitational radius{' '}
            <code>GM/(c²D)</code>, which sets the scale; the 20 µas Gaussian blur; and, for M87*, the 17° viewing angle
            and sky orientation inferred from its jet. <strong>Chosen or simplified:</strong> the spin (
            <code>a/M = 0.80</code>, which these images do not tightly constrain); a thin, optically thin toy gas sheet;
            a similar but not identical false-colour scale (<code>afmhot</code>); and, for Sagittarius A*, the 10°
            viewing angle and sky orientation. The radio gas is a <strong>preview</strong>: the same ray-tracing and
            disk-crossing code was checked against the f64 oracle on the Interstellar view (spin a/M = 0.6 from one
            camera, <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">validation page</a>),
            not at these spins or cameras, and the optically thin radio brightness, Gaussian beam blur and false-colour
            scale are GPU-only. Stills shown before your GPU takes over are rendered by{' '}
            <code>warp-sim render</code>.
          </>
        }
      />
      <p>
        On 10 April 2019, the EHT published the first direct image of a black hole: M87*, at the centre of the galaxy
        M87, 55 million light-years away. Its ring spans 42 microarcseconds (µas) on the sky—roughly the apparent size
        of a doughnut on the Moon. In May 2022, the collaboration followed with Sagittarius A*, at the centre of our own
        Milky Way. Our black holes are spinning ones (Kerr), blurred to the telescope&rsquo;s 20 µas resolution.
      </p>
      <h3>What the two pictures share</h3>
      <p>
        <strong>The ring&rsquo;s diameter weighs the black hole.</strong> A black hole bends passing light so strongly
        that photons can orbit it; rays passing inside that critical orbit fall into the hole, leaving a dark shadow
        framed by a bright emission ring. The shadow&rsquo;s angular diameter is governed almost entirely by the
        hole&rsquo;s mass-to-distance ratio, <code>θg = GM/(c²D)</code>: for a non-spinning hole it is{' '}
        <code>2√27 θg ≈ 10.4 θg</code>, and spin changes it by only a few per cent. Before 2019, two methods of
        weighing M87* disagreed by almost a factor of two: the motions of stars predicted a shadow of about 38 µas,
        whereas the motions of ionised gas predicted about 21 µas (<a href={M87_1}>Paper I</a>). The EHT measured a
        bright ring of 42 ± 3 µas—slightly wider than the shadow itself—which yields a mass of (6.5 ± 0.7) × 10⁹ Suns
        (<a href={M87_6}>Paper VI</a>) and confirms the stellar-dynamics measurement.
      </p>
      <p>
        For M87*, matching the size is therefore partly built in: we feed in <code>θg = 3.8 µas</code> derived from this
        very ring. The independent test is <strong>Sagittarius A*</strong>, about 4.3 million Suns and 27,000
        light-years away, whose mass and distance come from tracking individual stars orbiting it (
        <code>θg = 5.125 µas</code> from VLTI/GRAVITY), with no input from the EHT image. Measuring the blurred images
        the same way—twice the mean distance from the ring&rsquo;s centre to its peak brightness—gives 53 µas in ours
        against 51 µas in the published image, close to the collaboration&rsquo;s reported 51.8 ± 2.3 µas (
        <a href={SGRA_1}>Paper I, 2022</a>). For M87*, the same blurred-image measurement gives 38 µas in ours against
        39 µas in the published image. (Both read a few microarcseconds smaller than the collaboration&rsquo;s 42 ± 3
        µas because a 20 µas blur shifts a ring&rsquo;s peak slightly inward; the 42 µas value comes from fitting models
        directly to the interferometer data and calibrating that bias, <a href={M87_4}>Paper IV</a>.)
      </p>
      <p>
        <strong>Relativistic beaming makes one side brighter.</strong> Gas near the innermost stable circular orbit
        moves at a large fraction of the speed of light. Relativistic Doppler beaming boosts the brightness of gas
        moving towards us and dims gas moving away. In M87*, the brighter southern side combined with the jet&rsquo;s
        17° tilt shows that the black hole spins clockwise on the sky, with its spin axis pointing away from Earth (
        <a href={M87_5}>Paper V</a>). Giving our simulated hole the same spin direction lights up its southern side too.
      </p>
      <h3>Where they differ</h3>
      <p>
        <strong>Sparse interferometry, not a lens.</strong> In April 2017, eight radio telescopes at six sites from
        Hawaii to the South Pole observed together at 1.3 mm wavelength (230 GHz), forming an Earth-sized virtual array.
        Rather than forming a direct photograph, each pair of dishes samples one spatial frequency (visibility), and
        software reconstructs an image from those sparse measurements. The published M87* image averages three
        independent reconstruction pipelines, each convolved to a common 20 µas resolution (<a href={M87_1}>Paper I</a>
        ). Our renderer starts from a complete ray-traced image and applies a plain 20 µas Gaussian blur. That is why
        our ring is smooth, whereas the knots in the real M87* ring could neither be confirmed nor ruled out as real
        structure (<a href={M87_4}>Paper IV</a>). Sagittarius A* was harder still: it is roughly 1,500 times less
        massive than M87*, so its gas orbits in minutes while Earth takes hours to rotate the array. The three bright
        spots in its published image largely reflect sparse baseline coverage rather than confirmed clumps (
        <a href={SGRA_1}>Paper I, 2022</a>).
      </p>
      <p>
        <strong>A toy gas sheet instead of magnetised plasma.</strong> Real accretion flows are thick, turbulent,
        magnetised plasmas that the EHT compared against 3D general-relativistic magnetohydrodynamic simulations. Ours is
        a thin, flat, optically thin (transparent) equatorial sheet that glows uniformly in its own rest frame, fades as{' '}
        <code>1/r⁴</code> outward from the innermost stable circular orbit, and scales by <code>g⁴</code> from
        relativistic frequency shifts (bolometric intensity scaling). Because the gas is transparent, rays that cross
        the equatorial plane more than once collect emission on every crossing—following the analytic toy models used to
        separate gravity&rsquo;s signature from gas physics (<a href={GRALLA}>Gralla, Holz &amp; Wald 2019</a>,{' '}
        <a href={GRALLA_DOI}>Phys. Rev. D 100, 024018</a>). In both pictures, colour encodes radio brightness only:
        1.3 mm radio waves have no visible colour.
      </p>
      <p>
        <strong>Stronger beaming at higher tilt.</strong> Move Sagittarius A*&rsquo;s viewing angle to 30°—the tilt
        favoured by the EHT&rsquo;s best-fitting models—and our thin-disk ring collapses into a lopsided crescent that
        the real image does not show, likely because real emission comes from a thicker, less purely planar flow. We
        therefore open Sagittarius A* at 10°, which is our choice rather than a measurement; the collaboration&rsquo;s
        comparison mainly disfavours viewing angles above 50° (<a href={SGRA_1}>Paper I, 2022</a>).
      </p>
      <h3>What a perfect telescope would see</h3>
      <p>
        Click <em>Perfect telescope</em>. Without the 20 µas blur, the thick orange ring separates into two structures:
        a broad, fainter glow from direct emission by the gas (ending at a dark centre set by the lensed inner edge of
        our disk at the innermost stable circular orbit), and a razor-thin bright <strong>photon ring</strong>{' '}
        (dominated here by the first lensed subring) made of light that swung halfway around—or circled—the black hole
        and crossed the transparent gas more than once before escaping towards us. Because the EHT&rsquo;s 20 µas beam
        is nearly half as wide as the entire ring, it blends both together. Resolving the photon ring requires shorter
        radio wavelengths or a telescope in space, creating a baseline wider than the Earth.
      </p>
      <h3>Sources and credits</h3>
      <p>
        Real images: <a href="https://www.eso.org/public/images/eso1907a/">EHT Collaboration (M87*)</a> and{' '}
        <a href="https://www.eso.org/public/images/eso2208-eht-mwa/">EHT Collaboration (Sagittarius A*)</a>, published
        by the European Southern Observatory (ESO) under{' '}
        <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>. We cropped them to 128 µas centred on the
        ring, resized them to 720 × 720 pixels, and added the 50 µas scale bar by aligning each file with the
        corresponding figure in the collaboration&rsquo;s papers. Neither the EHT Collaboration nor ESO endorses this
        site. Event Horizon Telescope Collaboration papers: First M87 Results <a href={M87_1}>I</a>,{' '}
        <a href={M87_4}>IV</a>, <a href={M87_5}>V</a> and <a href={M87_6}>VI</a> (2019); First Sagittarius A* Results{' '}
        <a href={SGRA_1}>I</a> (2022).
      </p>
    </section>
  );
}
