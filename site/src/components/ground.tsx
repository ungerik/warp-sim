// Showcase Demo 6's camera model for OrbitView: walk across the desert at
// eye height or orbit the craft, with the scene's dials, the time of day,
// how high the craft hovers and how it tilts, and the warp bubble around it
// with its presets and five dials (ground.ts has the rules).

import { useId } from 'react';

import { type CameraModel, type ControlProps, WHEEL_ZOOM } from '../live/camera';
import {
  type Bubble,
  BUBBLE_PRESETS,
  CLOCK_RANGE,
  clampView,
  FLOW_RANGE,
  formatHour,
  FOV_RANGE,
  type GroundView,
  HOUR_RANGE,
  HOVER_RANGE,
  moveCraft,
  movedOutOfFlow,
  presetsFor,
  RADIUS_RANGE,
  sceneFor,
  type Site,
  SPEED_RANGE,
  TILT_RANGE,
  turn,
  viewOfScene,
  walk,
  WALL_RANGE,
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

/**
 * Steps of a dial on a logarithmic scale: each arrow press moves the wall
 * about 4 % and the clock rate about 5 %, so the value shown and announced
 * changes with every press.
 */
const LOG_STEPS = 100;

/** A Dial whose slider moves `value` along a logarithmic scale from `range[0]` to `range[1]`. */
function LogDial({
  range,
  value,
  onChange,
  ...dial
}: Omit<Parameters<typeof Dial>[0], 'min' | 'max' | 'step' | 'value' | 'onChange'> & {
  range: readonly [number, number];
  value: number;
  onChange: (value: number) => void;
}) {
  const [lo, hi] = range;
  const at = (u: number) => lo * (hi / lo) ** (u / LOG_STEPS);
  const u = Math.round((LOG_STEPS * Math.log(value / lo)) / Math.log(hi / lo));
  return <Dial {...dial} min={0} max={LOG_STEPS} step={1} value={u} onChange={(t) => onChange(at(t))} />;
}

/** The preset `bubble` is (Off for none). */
function presetOf(bubble: Bubble | undefined) {
  return BUBBLE_PRESETS.find((p) =>
    p.bubble && bubble
      ? (Object.keys(p.bubble) as (keyof Bubble)[]).every((k) => Math.abs(p.bubble![k] - bubble[k]) < 1e-9)
      : p.bubble === bubble,
  );
}

/** The flow's direction in words. */
function formatFlow(flowDeg: number): string {
  const d = Math.round(flowDeg);
  return d === 0 ? 'down' : d === 90 ? 'sideways' : `${d}° from down`;
}

/** The bubble note for a bubble that is no preset. */
const OWN_BUBBLE = 'Your own bubble.';

/** The longest bubble note: its place is kept for every note. */
const LONGEST_BUBBLE_NOTE = [OWN_BUBBLE, ...BUBBLE_PRESETS.map((p) => p.description)].reduce((a, b) =>
  b.length > a.length ? b : a,
);

/** The note when the camera was moved out of the bubble's flow. */
const FLOW_NOTE =
  'Where you stood, space streams at more than nine tenths of the speed of light (past it no one can stand still): the camera stands just outside that flow.';

/**
 * The warp bubble: its presets, its five dials (dimmed while it is off,
 * showing Hover's values), the preview label (its metric passed the SymPy
 * check, not yet the validation ladder; it links to the page's paragraph
 * that says so) and a note when the camera stands outside the flow because
 * it streams too near light's speed there. Both notes keep their place at
 * every width, so the controls below never move.
 */
function BubbleControls({ view, file, steer, world }: ControlProps<GroundView>) {
  const nameId = useId();
  const shown = view.bubble ?? BUBBLE_PRESETS[1].bubble!;
  const off = !view.bubble;
  const set = (patch: Partial<Bubble>) =>
    steer((v) => clampView({ ...v, bubble: { ...(v.bubble ?? shown), ...patch } }));
  const chosen = presetOf(view.bubble);
  const moved = file ? movedOutOfFlow(file, view, world) : false;
  return (
    <div className="warp-bubble">
      <div className="warp-presets" role="group" aria-labelledby={nameId}>
        <span className="warp-bubble-name" id={nameId}>
          Warp bubble
        </span>
        {BUBBLE_PRESETS.map((p) => (
          <button
            key={p.name}
            type="button"
            aria-pressed={chosen?.name === p.name}
            onClick={() => steer((v) => clampView({ ...v, bubble: p.bubble && { ...p.bubble } }))}
          >
            {p.name}
          </button>
        ))}
        <a
          className="warp-preview-label"
          href="#bubble-preview"
          title="The bubble's spacetime passes its SymPy check; the validation ladder that checks the renderer pixel by pixel has not run on it yet."
        >
          preview
        </a>
      </div>
      <span className="warp-site-note warp-bubble-note" data-longest={LONGEST_BUBBLE_NOTE}>
        <span aria-live="polite">{chosen ? chosen.description : OWN_BUBBLE}</span>
      </span>
      <span className="warp-bubble-dials" data-off={off}>
        <Dial
          label="Radius"
          value={shown.radius}
          min={RADIUS_RANGE[0]}
          max={RADIUS_RANGE[1]}
          step={0.5}
          text={`${shown.radius.toFixed(1)} m`}
          widest="40.0 m"
          onChange={(radius) => set({ radius })}
        />
        <LogDial
          label="Wall"
          range={WALL_RANGE}
          value={shown.wall}
          text={`${shown.wall < 1 ? shown.wall.toFixed(2) : shown.wall.toFixed(1)} m`}
          widest="0.20 m"
          onChange={(wall) => set({ wall })}
        />
        <Dial
          label="Flow"
          value={shown.speed}
          min={SPEED_RANGE[0]}
          max={SPEED_RANGE[1]}
          step={0.01}
          text={`${shown.speed.toFixed(2)}c`}
          widest="2.00c"
          onChange={(speed) => set({ speed })}
        />
        <Dial
          label="Flow direction"
          value={shown.flowDeg}
          min={FLOW_RANGE[0]}
          max={FLOW_RANGE[1]}
          step={1}
          text={formatFlow(shown.flowDeg)}
          widest="45° from down"
          onChange={(flowDeg) => set({ flowDeg })}
        />
        <LogDial
          label="Clock rate"
          range={CLOCK_RANGE}
          value={shown.clockRate}
          text={`×${shown.clockRate < 0.1 ? shown.clockRate.toFixed(3) : shown.clockRate.toFixed(2)}`}
          widest="×0.020"
          onChange={(clockRate) => set({ clockRate })}
        />
      </span>
      <span className="warp-site-note warp-flow-note" role="status" data-longest={FLOW_NOTE}>
        <span>{moved ? FLOW_NOTE : ''}</span>
      </span>
    </div>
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

/** The scene's dials: the site, the hangar door, the sun, the craft and its bubble. */
function SceneControls(props: ControlProps<GroundView>) {
  const { view, steer } = props;
  // Orbiting, the camera stays and turns after the craft (moveCraft).
  const moveCraftIn = (v: GroundView, craft: Partial<Pick<GroundView, 'hover' | 'tiltDeg'>>) =>
    props.file ? moveCraft(v, craft, props.file, props.world) : clampView({ ...v, ...craft });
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
      {/* Logarithmic, as the wall and the clocks: steps of about 5%, fine
          at the few metres the account is about, coarse at 100 m. */}
      <LogDial
        label="Hover"
        range={HOVER_RANGE}
        value={view.hover}
        text={`${view.hover.toFixed(1)} m`}
        widest="100.0 m"
        onChange={(hover) => steer((v) => moveCraftIn(v, { hover }))}
      />
      <Dial
        label="Tilt"
        value={view.tiltDeg}
        min={TILT_RANGE[0]}
        max={TILT_RANGE[1]}
        step={1}
        text={formatDegrees(view.tiltDeg)}
        widest="−90°"
        onChange={(tiltDeg) => steer((v) => moveCraftIn(v, { tiltDeg }))}
      />
      <BubbleControls {...props} />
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
  sceneLegend: 'The site, the craft and its warp bubble',
};
