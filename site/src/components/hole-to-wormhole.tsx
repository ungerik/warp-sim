// The controls of the hole-to-wormhole figure (hole-to-wormhole.html): the
// width of the tunnel right under the picture, and three ways to see what it
// changes, in the same frame: the map with the light rays, the map with a
// beacon in the river of space, and the plain black hole beside it. The
// table of what can be measured from outside is a card below.

import { useEffect, useId, useRef } from 'react';

import {
  criticalImpact,
  deflection,
  horizonAt,
  lightRingRadius,
  REGIMES,
  regimeOf,
  sightAngle,
  story,
} from '../live/black-bounce';
import type { CameraModel, ControlProps, PanelProps } from '../live/camera';
import {
  advance,
  BOUNCE_FOV_RANGE,
  type BounceView,
  bounceSceneFor,
  CAMERA_RHO,
  centreOf,
  clampBounceView,
  dropBeacon,
  durationOf,
  experimentFor,
  type Mode,
  moveBy,
  START_FOV,
  THROAT_RANGE,
  toggleBeacon,
  viewOfBounceScene,
  withMode,
  withThroat,
} from '../live/hole-to-wormhole';
import { deg, rad } from '../live/math';
import { FlashStrip, lightStory, TunnelMap } from './bounce-canvas';
import { Dial, fillStyle, PlayPauseIcon, Switch } from './widgets';
import './hole-to-wormhole.css';

/** The still of the plain black hole behind the divider (dev-setup.md says how it is rendered). */
export const PLAIN_STILL = 'demo/hole-to-wormhole-plain.png';

const MODES: readonly { id: Mode; name: string }[] = [
  { id: 'follow', name: 'Follow the light' },
  { id: 'beacon', name: 'Drop a beacon' },
  { id: 'compare', name: 'Compare with a plain black hole' },
];

const PLACEHOLDER: BounceView = {
  throat: 2.5,
  mode: 'follow',
  fovDeg: START_FOV,
  pick: undefined,
  time: 0,
  playing: false,
  divider: 0.5,
  gridSky: false,
};

const throatText = (a: number) => `${a.toFixed(2)} m`;

/** What lies over the picture: the map, the pixel followed, or the plain hole. */
function Overlay({ view }: { view: BounceView }) {
  if (view.mode === 'compare') {
    const share = `${(100 * view.divider).toFixed(2)}%`;
    const zoom = Math.tan(rad(START_FOV) / 2) / Math.tan(rad(view.fovDeg) / 2);
    return (
      <div className="warp-bounce-compare" aria-hidden="true" style={{ '--divider': share } as React.CSSProperties}>
        <div className="warp-bounce-plain">
          <img src={PLAIN_STILL} alt="" style={{ transform: `scale(${zoom})` }} />
        </div>
        <span className="warp-bounce-divider" />
        <span className="warp-bounce-tag" data-side="plain">
          Plain black hole
        </span>
        <span className="warp-bounce-tag" data-side="this">
          a = {throatText(view.throat)}
        </span>
      </div>
    );
  }
  const centre = centreOf(view);
  return (
    <div className="warp-bounce-over" aria-hidden="true">
      <TunnelMap view={view} className="warp-bounce-map" />
      {view.mode === 'follow' && !view.pick && <span className="warp-bounce-row" style={{ top: `${100 * centre.y}%` }} />}
      {view.pick && view.mode === 'follow' && (
        <span
          className="warp-bounce-pick"
          style={{ left: `${(100 * view.pick.x).toFixed(2)}%`, top: `${(100 * view.pick.y).toFixed(2)}%` }}
        />
      )}
    </div>
  );
}

const DropIcon = () => (
  <svg viewBox="0 0 16 16" aria-hidden="true">
    <path d="M7 1h2v8.2l2.6-2.6L13 8l-5 5-5-5 1.4-1.4L7 9.2zM3 14h10v1.6H3z" />
  </svg>
);

function BeaconControls({ view, file, steer, tick, live }: ControlProps<BounceView>) {
  const timeId = useId();
  const tickRef = useRef(tick);
  tickRef.current = tick;
  const steerRef = useRef(steer);
  steerRef.current = steer;
  const playing = Boolean(live && file && view.playing);
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    const step = (now: number) => {
      const seconds = (now - last) / 1000;
      last = now;
      if (!tickRef.current((v) => advance(v, seconds))) {
        steerRef.current((v) => ({ ...v, playing: false }));
        return;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing]);
  const run = experimentFor(view.throat);
  const duration = durationOf(view.throat);
  const time = Number(view.time.toFixed(1));
  return (
    <>
      <div className="warp-voyage-playback">
        <button
          type="button"
          className="ui-btn ui-btn-main ui-btn-round"
          aria-pressed={view.playing}
          aria-label={view.playing ? 'Pause' : 'Play'}
          title={view.playing ? 'Pause' : 'Play'}
          onClick={() => steer(toggleBeacon)}
        >
          <PlayPauseIcon playing={view.playing} />
        </button>
        <button
          type="button"
          className="ui-btn ui-btn-round"
          aria-label="Drop another beacon"
          title="Drop another beacon"
          onClick={() => steer(dropBeacon)}
        >
          <DropIcon />
        </button>
        <label className="warp-visually-hidden" htmlFor={timeId}>
          Time since the drop
        </label>
        <input
          id={timeId}
          type="range"
          min={0}
          max={duration}
          step={0.1}
          value={time}
          aria-valuetext={`${time.toFixed(1)} m of time`}
          style={fillStyle(time, 0, duration)}
          onChange={(e) => {
            const to = Number(e.target.value);
            steer((v) => clampBounceView({ ...v, time: to, playing: false }));
          }}
        />
        <span className="ui-keep warp-readout warp-voyage-time" data-keep="160.0 m" aria-hidden="true">
          <span>{time.toFixed(1)} m</span>
        </span>
      </div>
      <FlashStrip run={run} time={view.time} />
      <p className="warp-bounce-story">{story(run, view.time)}</p>
    </>
  );
}

function Lead(props: ControlProps<BounceView>) {
  const { view, file, steer } = props;
  return (
    <>
      <div className="ui-seg ui-seg-lead" role="group" aria-label="What to look at">
        {MODES.map((m) => (
          <button
            key={m.id}
            type="button"
            aria-pressed={Boolean(file) && view.mode === m.id}
            onClick={() => steer((v) => withMode(v, m.id))}
          >
            {m.name}
          </button>
        ))}
      </div>
      {/* On a narrow screen the map has no room over the picture. */}
      {view.mode !== 'compare' && <TunnelMap view={view} className="warp-bounce-map-below" described />}
      {view.mode === 'follow' && (
        <p className="warp-bounce-story" aria-live="off">
          {lightStory(view)}
        </p>
      )}
      {view.mode === 'beacon' && <BeaconControls {...props} />}
      {view.mode === 'compare' && (
        <p className="warp-bounce-story">
          Left of the line the plain black hole, right of it yours, seen by the same camera. Drag the line across the
          picture: {view.throat <= 2
            ? 'outside the disc the sky only shifts a little, because the same mass bends the light nearly the same way.'
            : 'outside the window the sky shifts too, the more the wider the tunnel, because the tunnel’s shape bends light as well as the mass.'}
        </p>
      )}
      <Dial
        label={
          <>
            Tunnel width <i>a</i>
          </>
        }
        value={view.throat}
        min={THROAT_RANGE[0]}
        max={THROAT_RANGE[1]}
        step={0.01}
        text={throatText(view.throat)}
        announce={`${throatText(view.throat)}: ${regimeOf(view.throat).name}`}
        widest="4.00 m"
        onChange={(throat) => steer((v) => withThroat(v, throat))}
      />
    </>
  );
}

/** One quantity: for the plain hole, and for tunnel width a. */
export interface Row {
  what: string;
  plain: string;
  here: string;
  /** Nobody outside can measure it. */
  hidden?: boolean;
}

const angle = (radians: number) => `${deg(radians).toFixed(1)}°`;
const round = (radius: number) => `2π · ${Number(radius.toFixed(2))} m`;

/** What an observer outside can and cannot tell at tunnel width `a`. */
export function measurements(a: number): Row[] {
  const horizon = horizonAt(a) !== undefined;
  const disc = (width: number) => angle(sightAngle(criticalImpact(width), CAMERA_RHO));
  return [
    { what: 'Radius of the dark disc, or the window, in this camera’s sky', plain: disc(0), here: disc(a) },
    { what: 'What fills it', plain: 'nothing: black', here: horizon ? 'nothing: black' : 'the sky of the far side' },
    { what: 'Circumference of the ring where light circles', plain: round(3), here: round(lightRingRadius(a)) },
    {
      what: 'How far starlight aimed to pass 10 m from the centre is bent',
      plain: angle(deflection(0, 10)),
      here: angle(deflection(a, 10)),
    },
    { what: 'Circumference of the horizon', plain: round(2), here: horizon ? round(2) : 'no horizon' },
    {
      what: 'Does the light of a beacon dropped in keep arriving?',
      plain: 'no: it reddens and stops',
      here: horizon ? 'no: it reddens and stops' : 'yes, through the throat',
    },
    {
      what: 'The narrowest place inside',
      plain: 'a point, the singularity',
      here: a > 0 ? `a throat, ${round(a)} around` : 'a point, the singularity',
      hidden: horizon,
    },
    {
      what: 'What becomes of something that falls in',
      plain: 'destroyed at the singularity',
      here: a <= 0 ? 'destroyed at the singularity' : horizon ? 'comes out on the far side, for good' : 'comes out on the far side, can return',
      hidden: horizon,
    },
  ];
}

function Measurements({ view }: { view: BounceView }) {
  return (
    <div className="warp-bounce-table" tabIndex={0} role="group" aria-label="What can be told from outside">
      <table>
        <thead>
          <tr>
            <th scope="col">What can be told from outside</th>
            <th scope="col">Plain black hole</th>
            <th scope="col">
              <span className="ui-keep" data-keep="a = 4.00 m">
                <span>a = {throatText(view.throat)}</span>
              </span>
            </th>
          </tr>
        </thead>
        <tbody>
          {measurements(view.throat).map((row) => (
            <tr key={row.what} data-differs={row.plain !== row.here}>
              <th scope="row">
                {row.what}
                {row.hidden && <small> hidden behind the horizon</small>}
              </th>
              <td>{row.plain}</td>
              <td>{row.plain === row.here ? 'the same' : row.here}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function Panels({ view, fov }: PanelProps<BounceView>) {
  return (
    <>
      <div className="ui-card ui-wide">
        <Measurements view={view} />
      </div>
      <div className="ui-card ui-wide">
        <div className="ui-dials">{fov}</div>
      </div>
    </>
  );
}

export const BOUNCE_LEGEND =
  'Point at the picture to follow a pixel’s light. Drag to move that pixel, the beacon’s time, or the dividing line, whichever is shown; scroll or pinch to magnify. Keys, once you click the picture: arrows do what a drag does, Space plays or pauses the beacon, + and − or [ and ] magnify, Home goes back to the plain black hole.';

export const holeToWormhole: CameraModel<BounceView> = {
  roleDescription: 'view of a black hole that becomes a wormhole',
  legend: BOUNCE_LEGEND,
  hint: 'Point at the picture, or drag on it',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can widen the tunnel, follow the light and drop a beacon in.',
  placeholder: PLACEHOLDER,
  settings: {
    fields: ({ playing, pick, ...settings }) => settings,
    choices: { mode: ['follow', 'beacon', 'compare'] }, clamp: clampBounceView,
  },
  fovRange: BOUNCE_FOV_RANGE,
  viewOf: viewOfBounceScene,
  sceneFor: (base, view, width, height) => bounceSceneFor(base, view, width, height),
  drag: (view, dx, dy, _alt, size) => moveBy(view, dx / Math.max(size.width, 1), dy / Math.max(size.height, 1)),
  point: (view, place) =>
    view.mode !== 'follow' || (!place && !view.pick) ? view : clampBounceView({ ...view, pick: place }),
  zoom: (view, factor) => clampBounceView({ ...view, fovDeg: view.fovDeg * factor }),
  arrow: (view, dx, dy) => moveBy(view, dx / 250, -dy / 250),
  key: (view, key) => (key === ' ' && view.mode === 'beacon' ? toggleBeacon(view) : undefined),
  withFov: (view, fovDeg) => clampBounceView({ ...view, fovDeg }),
  presets: () =>
    REGIMES.map((r) => ({
      name: r.name,
      description: `${r.range}. ${r.text}`,
      apply: (view) => withThroat(view, r.at),
    })),
  presetOf: (view) => regimeOf(view.throat).name,
  openingNote: () => REGIMES[3].text,
  overlay: (view) => <Overlay view={view} />,
  leadLegend: 'The tunnel and what to look at',
  leadControls: (props) => <Lead {...props} />,
  sceneLegend: 'Measurements and camera',
  sceneControls: (props) => <Panels {...props} />,
  diagnostics: ({ view, steer }) => (
    <Switch checked={view.gridSky} disabled={view.mode === 'compare'} onChange={(gridSky) => steer((v) => clampBounceView({ ...v, gridSky }))}>
      Numbered grid skies (as in the validation figures)
    </Switch>
  ),
  debugNote:
    'The beacon ends no ray: its light is collected as the ray passes it. Rays through the throat into the other universe stop at the mouth when drawn from the side.',
};
