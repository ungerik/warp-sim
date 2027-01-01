// The controls of the flight through a wormhole (wormhole.html, showcase
// Demo 5): playback and where the camera is, right under the picture; the
// wormhole's shape, its map and the camera's switches as cards below.

import { type PointerEvent, useEffect, useId, useRef } from 'react';

import type { CameraModel, ControlProps, PanelProps } from '../live/camera';
import {
  advanceFlight,
  bodyDistance,
  bodyOf,
  clampWormholeView,
  DESTINATIONS,
  embeddingProfile,
  FLIGHT_REACH,
  flightSec,
  flyOn,
  flyTo,
  fromTheStart,
  hasShape,
  lookAround,
  mouthShare,
  positionAt,
  profileAt,
  type ProfilePoint,
  SHAPES,
  slideAlong,
  sphereRadius,
  timeAt,
  togglePlay,
  TUNNEL_RANGE,
  viewOfWormholeScene,
  WIDTH_RANGE,
  WORMHOLE_FOV_RANGE,
  wormholeSceneFor,
  wormholeStops,
  type WormholeView,
} from '../live/wormhole';
import { clamp } from '../live/math';
import { Dial, fillStyle, PlayPauseIcon, Switch } from './widgets';

export const WORMHOLE_LEGEND =
  'Drag to look around, scroll or pinch to fly forward and back. Keys, once you click the picture: Space plays or pauses the flight, arrows look around, + and − fly forward and back, [ and ] change the field of view, Home resets.';

const PLACEHOLDER: WormholeView = {
  position: 4,
  yawDeg: 0,
  pitchDeg: 0,
  fovDeg: 75,
  shape: 'interstellar',
  tunnelLength: 0.02,
  lensingWidth: 0.2,
  destination: 'gas_giant',
  lookBack: false,
  gridSky: false,
  playing: false,
};

/** The distance from the throat, in throat radii ρ. */
const distanceText = (position: number) => `${Math.abs(position).toFixed(2)} ρ`;

/** Where the camera is, in words. */
export function whereabouts(position: number): string {
  if (position === 0) return 'In the throat, between the two universes';
  return position > 0
    ? `Near side, ${distanceText(position)} before the throat`
    : `Far side, ${distanceText(position)} past the throat`;
}

const RestartIcon = () => (
  <svg viewBox="0 0 16 16" aria-hidden="true">
    <path d="M8 3a5 5 0 1 1-4.6 3H1.8A6.5 6.5 0 1 0 8 1.5V0L4.5 2.4 8 4.8z" />
  </svg>
);

function WormholeLead({ view, file, steer, tick, live }: ControlProps<WormholeView>) {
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
      const dt = (now - last) / 1000;
      last = now;
      if (!tickRef.current((v) => advanceFlight(v, dt))) {
        steerRef.current((v) => ({ ...v, playing: false }));
        return;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing]);

  const time = Number(timeAt(view.position, view).toFixed(1));
  const duration = flightSec(view);
  const body = bodyOf(view);
  const distance = bodyDistance(view);
  const where = whereabouts(view.position);
  return (
    <>
      <div className="warp-voyage-playback">
        <button
          type="button"
          className="ui-btn ui-btn-main ui-btn-round"
          aria-pressed={view.playing}
          aria-label={view.playing ? 'Pause flight' : 'Play flight'}
          title={view.playing ? 'Pause flight' : 'Play flight'}
          onClick={() => steer(togglePlay)}
        >
          <PlayPauseIcon playing={view.playing} />
        </button>
        <button
          type="button"
          className="ui-btn ui-btn-round"
          aria-label="Fly through again from the start"
          title="Fly through again from the start"
          onClick={() => steer(fromTheStart)}
        >
          <RestartIcon />
        </button>
        <label className="warp-visually-hidden" htmlFor={timeId}>
          Flight through the wormhole
        </label>
        <input
          id={timeId}
          type="range"
          min={0}
          max={duration}
          step={0.1}
          value={time}
          aria-valuetext={file ? where : '…'}
          style={fillStyle(time, 0, duration)}
          onChange={(e) => {
            const sec = Number(e.target.value);
            steer((v) => ({ ...v, position: positionAt(sec, v), playing: false }));
          }}
        />
        <span className="ui-keep warp-readout warp-voyage-time" data-keep="31.0 s" aria-hidden="true">
          <span>{file ? `${time.toFixed(1)} s` : '… s'}</span>
        </span>
      </div>

      <div className="warp-telemetry" role="group" aria-label="Where you are">
        <span className="warp-stat">
          <small>You are</small>
          <strong>{file ? where : '…'}</strong>
        </span>
        <span className="warp-stat">
          <small>Share of your sky that is the other universe</small>
          <strong>{file ? percent(100 * mouthShare(view)) : '… %'}</strong>
        </span>
        {body ? (
          <span className="warp-stat">
            <small>{`Distance to the ${body.name}’s centre`}</small>
            <strong>
              {distance === undefined
                ? 'through the wormhole'
                : `${(distance / body.size).toFixed(1)} ${body.unit}`}
            </strong>
          </span>
        ) : (
          <span className="warp-stat">
            <small>Radius of the sphere around the throat here</small>
            <strong>{file ? `${sphereRadius(view, view.position).toFixed(2)} ρ` : '… ρ'}</strong>
          </span>
        )}
      </div>
    </>
  );
}

/** How far from the throat the map reaches, in throat radii: the whole flight, but for the way on to the black hole. */
const MAP_REACH = FLIGHT_REACH;
/** The map's circles of latitude look this flat, seen from above at a slant. */
const MAP_TILT = 0.26;
/** The map's width over its height. */
const MAP_ASPECT = 1.9;

const at = (n: number) => n.toFixed(3);

/** The map's outline of one side: down its left edge or its right one. */
const edge = (points: readonly ProfilePoint[], sign: 1 | -1) =>
  points.map((p, i) => `${i === 0 ? 'M' : 'L'}${at(sign * p.r)} ${at(p.z)}`).join('');

/**
 * The wormhole's embedding diagram with the camera on it: one plane through
 * the wormhole, bent so that lengths along the drawn surface are true. The
 * near universe is the upper sheet, the far one the lower. The dot can be
 * dragged along the flight's line.
 */
export function WormholeMap({ view, steer }: Pick<PanelProps<WormholeView>, 'view' | 'steer'>) {
  const steps = 20 * MAP_REACH;
  const points = embeddingProfile(view, MAP_REACH, steps);
  const last = points[points.length - 1];
  const width = 2 * last.r + 0.6;
  const height = 2 * (last.z + MAP_TILT * last.r) + 0.6;
  // One scale for both axes, so that lengths stay true.
  const w = Math.max(width, height * MAP_ASPECT);
  const h = w / MAP_ASPECT;
  const near = points.filter((p) => p.l >= 0);
  const far = points.filter((p) => p.l <= 0);
  // A circle every throat radius, and the throat itself.
  const circles = points.filter((_, i) => i % 20 === 0 || i === steps);
  const onMap = (position: number) => clamp(position, -MAP_REACH, MAP_REACH);
  const dot = profileAt(points, onMap(view.position));

  /** From the pointer to the dot's centre when it was grabbed, so that the dot does not jump. */
  const held = useRef<{ r: number; z: number } | undefined>(undefined);
  /** The pointer's place on the map. */
  const under = (e: PointerEvent<SVGGElement>) => {
    const toScreen = e.currentTarget.ownerSVGElement?.getScreenCTM();
    if (!toScreen) return undefined;
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(toScreen.inverse());
    return { r: p.x, z: p.y };
  };
  const grab = (e: PointerEvent<SVGGElement>) => {
    const p = under(e);
    if (!p || !e.isPrimary || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    held.current = { r: dot.r - p.r, z: dot.z - p.z };
    steer((v) => ({ ...v, playing: false }));
  };
  const drag = (e: PointerEvent<SVGGElement>) => {
    const p = held.current && under(e);
    if (!p || !held.current) return;
    const [r, z] = [p.r + held.current.r, p.z + held.current.z];
    steer((v) => {
      const from = onMap(v.position);
      const position = slideAlong(points, from, r, z);
      // Beyond the map's edge the camera stays where it is until the dot moves.
      return Math.abs(position - from) < 1e-6 ? v : clampWormholeView({ ...v, position, playing: false });
    });
  };
  const release = () => {
    held.current = undefined;
  };
  return (
    <svg
      className="warp-wormhole-map"
      viewBox={`${at(-w / 2)} ${at(-h / 2)} ${at(w)} ${at(h)}`}
      style={{ aspectRatio: MAP_ASPECT }}
      role="img"
      aria-label={`The wormhole as a surface: two flat sheets, the two universes, joined by a throat. ${whereabouts(view.position)}.`}
    >
      {circles.map((p) => (
        <ellipse
          key={p.l}
          data-side={p.l > 0 ? 'near' : p.l < 0 ? 'far' : 'throat'}
          cx={0}
          cy={at(p.z)}
          rx={at(p.r)}
          ry={at(MAP_TILT * p.r)}
        />
      ))}
      {[near, far].map((side, i) =>
        ([1, -1] as const).map((sign) => (
          <path key={`${i}${sign}`} data-side={i === 0 ? 'near' : 'far'} d={edge(side, sign)} />
        )),
      )}
      <g
        className="warp-wormhole-you"
        onPointerDown={grab}
        onPointerMove={drag}
        onPointerUp={release}
        onPointerCancel={release}
        onLostPointerCapture={release}
      >
        <title>Drag along the line to fly</title>
        <circle data-grip="" cx={at(dot.r)} cy={at(dot.z)} r={at(0.05 * w)} />
        <circle cx={at(dot.r)} cy={at(dot.z)} r={at(0.018 * w)} />
      </g>
    </svg>
  );
}

/** To a tenth, but the mouth far behind the camera is still there. */
const percent = (share: number) => (share < 0.05 ? 'under 0.1 %' : `${share.toFixed(1)} %`);

function WormholePanels({ view, file, steer, fov }: PanelProps<WormholeView>) {
  const shapeId = useId();
  const mapId = useId();
  const farId = useId();
  const chosen = SHAPES.find((s) => hasShape(view, s.shape));
  const ellis = view.shape === 'ellis';
  return (
    <>
      <div className="ui-card ui-wide" role="group" aria-labelledby={farId}>
        <span className="ui-title" id={farId}>
          Destination
        </span>
        <div className="ui-seg">
          {DESTINATIONS.map((d) => (
            <button
              key={d.id}
              type="button"
              aria-pressed={Boolean(file) && view.destination === d.id}
              title={d.description}
              onClick={() => steer((v) => flyTo(v, d.id))}
            >
              {d.name}
            </button>
          ))}
        </div>
        <p className="ui-note">{DESTINATIONS.find((d) => d.id === view.destination)?.description}</p>
      </div>
      <div className="ui-card" role="group" aria-labelledby={shapeId}>
        <span className="ui-title">
          <span id={shapeId}>Wormhole</span>
          <a
            className="ui-badge"
            href="#checks"
            title="The metric and the light rays are checked against exact formulas; the full pixel-by-pixel validation page has no wormhole row yet."
          >
            preview
          </a>
        </span>
        <div className="ui-seg">
          {SHAPES.map((s) => (
            <button
              key={s.name}
              type="button"
              aria-pressed={Boolean(file) && chosen === s}
              title={s.description}
              onClick={() => steer((v) => clampWormholeView({ ...v, ...s.shape }))}
            >
              {s.name}
            </button>
          ))}
        </div>
        <p className="ui-note">
          {chosen?.description ?? 'Your own wormhole, of the family the film’s belongs to.'}
        </p>
        <div className="ui-dials">
          <Dial
            label="Tunnel length"
            value={view.tunnelLength}
            min={TUNNEL_RANGE[0]}
            max={TUNNEL_RANGE[1]}
            step={0.01}
            text={`${view.tunnelLength.toFixed(2)} ρ`}
            widest="6.00 ρ"
            disabled={ellis}
            onChange={(tunnelLength) => steer((v) => clampWormholeView({ ...v, tunnelLength }))}
          />
          <Dial
            label="Mouth width"
            value={view.lensingWidth}
            min={WIDTH_RANGE[0]}
            max={WIDTH_RANGE[1]}
            step={0.01}
            text={`${view.lensingWidth.toFixed(2)} ρ`}
            widest="2.00 ρ"
            disabled={ellis}
            onChange={(lensingWidth) => steer((v) => clampWormholeView({ ...v, lensingWidth }))}
          />
        </div>
      </div>
      <div className="ui-card" role="group" aria-labelledby={mapId}>
        <span className="ui-title" id={mapId}>
          You on the map
        </span>
        <WormholeMap view={view} steer={steer} />
        <p className="ui-note">
          A plane through the wormhole, drawn as a surface whose lengths are true: a circle every
          throat radius ρ, <span className="warp-wormhole-near">this universe</span> above,{' '}
          <span className="warp-wormhole-far">the other</span> below, you the dot. Drag it along the
          line to fly.
        </p>
      </div>
      <div className="ui-card ui-wide">
        <div className="ui-dials">
          {fov}
          <div className="ui-row">
            <Switch
              checked={view.lookBack}
              onChange={(lookBack) => steer((v) => clampWormholeView({ ...v, lookBack }))}
            >
              Turn round to the mouth once through
            </Switch>
          </div>
        </div>
      </div>
    </>
  );
}

export const wormhole: CameraModel<WormholeView> = {
  roleDescription: 'flight through a wormhole',
  legend: WORMHOLE_LEGEND,
  hint: 'Drag to look around · scroll to fly',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly through the wormhole and look around on the way.',
  placeholder: PLACEHOLDER,
  settings: {
    fields: ({ playing, ...settings }) => settings,
    choices: {
      shape: ['interstellar', 'ellis'],
      destination: ['gas_giant', 'deep_sky', 'nebula', 'black_hole'],
    },
    clamp(view) {
      const clamped = clampWormholeView(view);
      // A paused flight can lie between the position dial's steps.
      if (Math.abs(view.position - clamped.position) < 0.00005) clamped.position = view.position;
      return clamped;
    },
  },
  fovRange: WORMHOLE_FOV_RANGE,
  viewOf: viewOfWormholeScene,
  sceneFor: (base, view, width, height) => wormholeSceneFor(base, view, width, height),
  drag(view, dx, dy, _alt, size) {
    // Grab the sky: it follows the pointer.
    const perPixel = view.fovDeg / Math.max(size.height, 1);
    return lookAround(view, -dx * perPixel, dy * perPixel);
  },
  zoom: (view, factor) => flyOn(view, factor),
  arrow: (view, dx, dy) => lookAround(view, dx, dy),
  key: (view, key) => (key === ' ' ? togglePlay(view) : undefined),
  withFov: (view, fovDeg) => clampWormholeView({ ...view, fovDeg }),
  presets: (start, view) =>
    wormholeStops(start, view).map((s) => ({
      name: s.name,
      description: s.description,
      apply: (view) => clampWormholeView({ ...view, ...s.stop, playing: false }),
    })),
  openingNote: () => 'The ball ahead is a hole in space: a sphere you can enter from any side, and leave in another universe.',
  presetsLabel: 'Stops',
  leadControls: (props) => <WormholeLead {...props} />,
  leadLegend: 'Flight, position and stops on the way',
  sceneControls: (props) => <WormholePanels {...props} />,
  sceneLegend: 'Wormhole and camera',
  diagnostics: ({ view, steer }) => (
    <Switch checked={view.gridSky} onChange={(gridSky) => steer((v) => clampWormholeView({ ...v, gridSky }))}>
      Numbered grid skies (as in the validation figures; the far side’s is tinted)
    </Switch>
  ),
  debugNote:
    'Rays through the throat into the other universe stop at the mouth when drawn from the side; the far gas giant and black hole’s disk end no ray.',
};
