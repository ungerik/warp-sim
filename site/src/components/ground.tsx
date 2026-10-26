// Showcase Demo 6's camera model for OrbitView: walk across the desert at
// eye height or orbit the craft, with the scene's dials, the time of day,
// how high the craft hovers and how it tilts (ground.ts has the rules).

import { useId } from 'react';

import { type CameraModel, type ControlProps, WHEEL_ZOOM } from '../live/camera';
import {
  clampView,
  formatHour,
  FOV_RANGE,
  type GroundView,
  HOUR_RANGE,
  HOVER_RANGE,
  presetsFor,
  sceneFor,
  type Site,
  TILT_RANGE,
  turn,
  viewOfScene,
  walk,
} from '../live/ground';

export const GROUND_LEGEND =
  'Drag to fly around the craft, scroll or pinch to come closer; with Orbit the craft off, drag to look around and scroll to walk. Keys, once you click the picture: the arrows fly around it (walking: W, A, S, D or the arrows walk and turn, Shift with the arrows looks up and down), + and − come closer, [ and ] change the field of view, Home resets.';

/** Metres walked per wheel notch (a delta of 100). */
const WHEEL_METRES = 8;
/** The zoom factor's logarithm per wheel notch. */
const NOTCH = 100 * WHEEL_ZOOM;
/** Metres a key walks. */
const KEY_METRES = 2;

/** The sixteen points of the compass, clockwise from north. */
const COMPASS = [
  'north',
  'north-north-east',
  'north-east',
  'east-north-east',
  'east',
  'east-south-east',
  'south-east',
  'south-south-east',
  'south',
  'south-south-west',
  'south-west',
  'west-south-west',
  'west',
  'west-north-west',
  'north-west',
  'north-north-west',
];

/** The note under the presets before the reader steers: where the scene
 * file's camera stands, seen from the craft. */
export function groundOpeningNote(start?: GroundView): string {
  if (!start) return 'The view the figure opens with.';
  const point = COMPASS[Math.round((((start.azimuthDeg % 360) + 360) % 360) / 22.5) % 16];
  return `The view the figure opens with: ${Math.round(start.distance)} m ${point} of the craft.`;
}

/** What the controls show before the scene file is loaded. */
const PLACEHOLDER: GroundView = {
  mode: 'orbit',
  x: 0,
  y: -50,
  z: 1.7,
  grounded: false,
  headingDeg: 0,
  pitchDeg: 3,
  distance: 50,
  azimuthDeg: 180,
  elevationDeg: 0,
  fovDeg: 50,
  hour: 15,
  hover: 3,
  tiltDeg: 0,
  site: 'papoose',
  doorsOpen: false,
};

/** A labelled slider of the scene's dials; its value keeps the place of `widest`. */
function Dial({
  label,
  value,
  min,
  max,
  step,
  text,
  widest,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  text: string;
  widest: string;
  onChange: (value: number) => void;
}) {
  const id = useId();
  return (
    <span className="warp-fov">
      <label htmlFor={id}>{label}</label>
      <span className="warp-fov-slider">
        <input
          id={id}
          type="range"
          min={min}
          max={max}
          step={step}
          value={value}
          aria-valuetext={text}
          onChange={(e) => onChange(Number(e.target.value))}
        />
        {/* Its widest text, invisible under it: dragging moves nothing beside it. */}
        <span className="warp-fov-value warp-readout" data-widest={widest} aria-hidden="true">
          <span>{text}</span>
        </span>
      </span>
    </span>
  );
}

/** Degrees with a true minus sign. */
export function formatDegrees(deg: number): string {
  const d = Math.round(deg);
  return `${d < 0 ? '−' : ''}${Math.abs(d)}°`;
}

/** The camera's own switch, beside the field of view. */
function CameraControls({ view, steer }: ControlProps<GroundView>) {
  return (
    <label className="warp-check">
      <input
        type="checkbox"
        checked={view.mode === 'orbit'}
        onChange={(e) => steer((v) => clampView({ ...v, mode: e.target.checked ? 'orbit' : 'walk' }))}
      />
      Orbit the craft
    </label>
  );
}

/** The scene's dials: the site, the hangar door, the sun and the craft. */
function SceneControls({ view, steer }: ControlProps<GroundView>) {
  const siteId = useId();
  const papoose = view.site === 'papoose';
  return (
    <>
      <span className="warp-fov">
        <label htmlFor={siteId}>Desert</label>
        <select
          id={siteId}
          value={view.site}
          // Another site is another ground: the walker stands on it.
          onChange={(e) => steer((v) => clampView({ ...v, site: e.target.value as Site, grounded: true }))}
        >
          <option value="papoose">Papoose Lake, Nevada (USGS elevation)</option>
          <option value="arizona">Arizona (made up)</option>
        </select>
      </span>
      {!papoose && <span className="warp-site-note">Procedural ground and plants, no hangar.</span>}
      <label className="warp-check">
        <input
          type="checkbox"
          checked={view.doorsOpen}
          disabled={!papoose}
          onChange={(e) => steer((v) => clampView({ ...v, doorsOpen: e.target.checked }))}
        />
        Hangar door open{!papoose && ' (Papoose only)'}
      </label>
      <Dial
        label="Time of day"
        value={view.hour}
        min={HOUR_RANGE[0]}
        max={HOUR_RANGE[1]}
        step={0.25}
        text={formatHour(view.hour)}
        widest="19:30"
        onChange={(hour) => steer((v) => clampView({ ...v, hour, sun: undefined }))}
      />
      <Dial
        label="Hover"
        value={view.hover}
        min={HOVER_RANGE[0]}
        max={HOVER_RANGE[1]}
        step={0.5}
        text={`${view.hover.toFixed(1)} m`}
        widest="20.0 m"
        onChange={(hover) => steer((v) => clampView({ ...v, hover }))}
      />
      <Dial
        label="Tilt"
        value={view.tiltDeg}
        min={TILT_RANGE[0]}
        max={TILT_RANGE[1]}
        step={1}
        text={formatDegrees(view.tiltDeg)}
        widest="−20°"
        onChange={(tiltDeg) => steer((v) => clampView({ ...v, tiltDeg }))}
      />
    </>
  );
}

export const ground: CameraModel<GroundView> = {
  roleDescription: 'desert view',
  legend: GROUND_LEGEND,
  hint: 'Drag the picture to fly around the craft',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly around the craft and walk under it.',
  placeholder: PLACEHOLDER,
  fovRange: FOV_RANGE,
  viewOf: viewOfScene,
  sceneFor,
  drag(view, dx, dy, _alt, size) {
    // Walking: grab the scene, it follows the pointer. Orbiting: the camera
    // circles the craft the way the pointer moves.
    const perPixel = view.fovDeg / Math.max(size.height, 1);
    const across = view.mode === 'orbit' ? dx : -dx;
    return turn(view, across * perPixel, dy * perPixel);
  },
  zoom: (view, factor) => walk(view, (-Math.log(factor) * WHEEL_METRES) / NOTCH),
  arrow: (view, dx, dy, alt) => (alt || dx !== 0 ? turn(view, dx, alt ? dy : 0) : walk(view, Math.sign(dy) * KEY_METRES)),
  key(view, key) {
    const moves: Record<string, [number, number]> = {
      w: [KEY_METRES, 0],
      s: [-KEY_METRES, 0],
      a: [0, -KEY_METRES],
      d: [0, KEY_METRES],
    };
    const move = moves[key];
    return move ? walk(view, ...move) : undefined;
  },
  withFov: (view, fovDeg) => clampView({ ...view, fovDeg }),
  presets: presetsFor,
  openingNote: groundOpeningNote,
  controls: (props) => <CameraControls {...props} />,
  sceneControls: (props) => <SceneControls {...props} />,
  sceneLegend: 'The site and the craft',
};
