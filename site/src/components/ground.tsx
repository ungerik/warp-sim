// Showcase Demo 6's camera model for OrbitView: walk across the desert at
// eye height or orbit the craft, with the scene's dials, the time of day,
// how high the craft hovers and how it tilts, and the warp bubble around it
// with its presets and five dials (ground.ts has the rules).

import { useId } from 'react';

import { type CameraModel, type ControlProps, type PanelProps, WHEEL_ZOOM } from '../live/camera';
import {
  type Bubble,
  BUBBLE_PRESETS,
  clampView,
  dialRanges,
  formatHour,
  FOV_RANGE,
  type GroundView,
  HOUR_RANGE,
  HOVER_RANGE,
  NIGHT_HOUR,
  LAZAR_PRESETS,
  moveCraft,
  movedOutOfFlow,
  presetsFor,
  sceneFor,
  type Site,
  TILT_RANGE,
  turn,
  viewOfScene,
  walk,
} from '../live/ground';
import { Dial, Switch } from './widgets';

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
  corona: false,
};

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

/** Every bubble preset: the page's four, then Lazar's configurations. */
const ALL_PRESETS: readonly { name: string; description: string; bubble?: Bubble }[] = [
  ...BUBBLE_PRESETS,
  ...LAZAR_PRESETS,
];

/** The dials of a bubble that are numbers. */
const NUMERIC_DIALS = ['radius', 'wall', 'speed', 'flowDeg', 'clockRate'] as const;

/** The preset `bubble` is (Off for none). */
export function presetOf(bubble: Bubble | undefined) {
  return ALL_PRESETS.find((p) =>
    p.bubble && bubble
      ? p.bubble.lobes === bubble.lobes &&
        p.bubble.shape === bubble.shape &&
        NUMERIC_DIALS.every((k) => Math.abs(p.bubble![k] - bubble[k]) < 1e-9)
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
const LONGEST_BUBBLE_NOTE = [OWN_BUBBLE, ...ALL_PRESETS.map((p) => p.description)].reduce((a, b) =>
  b.length > a.length ? b : a,
);

/** The note when the camera was moved out of the bubble's flow. */
const FLOW_NOTE =
  'Where you stood, space streams at more than nine tenths of the speed of light (past it no one can stand still): the camera stands just outside that flow.';

/** What the bubble's presets and dials work on. */
function bubbleOf({ view, steer }: ControlProps<GroundView>) {
  const shown = view.bubble ?? BUBBLE_PRESETS[1].bubble!;
  const set = (patch: Partial<Bubble>) =>
    steer((v) => clampView({ ...v, bubble: { ...(v.bubble ?? shown), ...patch } }));
  return { shown, set };
}

/**
 * Right under the picture, the warp bubble: its presets and Lazar's
 * configurations (which also lift the craft, so the lobes and the heart
 * clear the ground), the preview label (its metric passed the SymPy check,
 * not yet the validation ladder; it links to the page's paragraph that says
 * so) and a note on the bubble chosen, which keeps its place at every width,
 * so the controls below never move.
 */
function BubblePresets({ view, file, steer, world }: ControlProps<GroundView>) {
  const nameId = useId();
  const lazarId = useId();
  // Before the scene file is read the view is the placeholder, whose bubble
  // is no page's: no preset is pressed and the note stays empty (the page's
  // prerendered HTML shows this, beside a poster with the scene's bubble).
  const chosen = file ? presetOf(view.bubble) : undefined;
  // Lazar's presets lift the craft (an orbiting camera turns after it).
  const lift = (v: GroundView, hover: number): GroundView =>
    file ? moveCraft(v, { hover }, file, world) : clampView({ ...v, hover });
  return (
    <>
      <div className="ui-row" role="group" aria-labelledby={nameId}>
        <span className="ui-title" id={nameId}>
          Warp bubble
        </span>
        <div className="ui-seg">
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
        </div>
        <a
          className="ui-badge"
          href="#bubble-preview"
          title="The bubble's spacetime passes its SymPy check; the validation ladder that checks the renderer pixel by pixel has not run on it yet."
        >
          preview
        </a>
      </div>
      <div className="ui-row" role="group" aria-labelledby={lazarId}>
        <span className="ui-title" id={lazarId}>
          Lazar&rsquo;s amplifiers
        </span>
        <div className="ui-seg">
          {LAZAR_PRESETS.map((p) => (
            <button
              key={p.name}
              type="button"
              aria-pressed={chosen?.name === p.name}
              onClick={() => steer((v) => clampView({ ...lift(v, p.hover), bubble: { ...p.bubble } }))}
            >
              {p.name}
            </button>
          ))}
        </div>
      </div>
      <span className="ui-note ui-keep warp-bubble-note" data-keep={LONGEST_BUBBLE_NOTE}>
        <span aria-live="polite">{chosen ? chosen.description : file ? OWN_BUBBLE : ''}</span>
      </span>
    </>
  );
}

/**
 * A note when the camera stands outside the flow because it streams too near
 * light's speed where the reader stood. It keeps its place while empty.
 */
function FlowNote({ view, file, world }: ControlProps<GroundView>) {
  const moved = file ? movedOutOfFlow(file, view, world) : false;
  return (
    <span className="ui-note ui-keep warp-flow-note" role="status" data-keep={FLOW_NOTE}>
      <span>{moved ? FLOW_NOTE : ''}</span>
    </span>
  );
}

/** Degrees with a true minus sign. */
export function formatDegrees(deg: number): string {
  const d = Math.round(deg);
  return `${d < 0 ? '−' : ''}${Math.abs(d)}°`;
}

/**
 * The cards: the bubble's five dials across the row (dimmed while it is off,
 * showing Hover's values; their ranges are the arrangement's), the camera
 * beside the craft, cards about as tall, then the site across the row.
 */
function GroundPanels(props: PanelProps<GroundView>) {
  const { view, steer, fov } = props;
  const { shown, set } = bubbleOf(props);
  const ranges = dialRanges(shown);
  // Orbiting, the camera stays and turns after the craft (moveCraft).
  const moveCraftIn = (v: GroundView, craft: Partial<Pick<GroundView, 'hover' | 'tiltDeg'>>) =>
    props.file ? moveCraft(v, craft, props.file, props.world) : clampView({ ...v, ...craft });
  const bubbleId = useId();
  const craftId = useId();
  const cameraId = useId();
  const siteGroupId = useId();
  const siteId = useId();
  const papoose = view.site === 'papoose';
  return (
    <>
      <div className="ui-card ui-wide" role="group" aria-labelledby={bubbleId}>
        <span className="ui-title" id={bubbleId}>
          Bubble
        </span>
        <span className="ui-dials warp-bubble-dials" data-off={!view.bubble}>
          <Dial
            label="Radius"
            value={shown.radius}
            min={ranges.radius[0]}
            max={ranges.radius[1]}
            step={shown.lobes ? 0.1 : 0.5}
            text={`${shown.radius.toFixed(1)} m`}
            widest="40.0 m"
            onChange={(radius) => set({ radius })}
          />
          <LogDial
            label="Wall"
            range={ranges.wall}
            value={shown.wall}
            text={`${shown.wall < 1 ? shown.wall.toFixed(2) : shown.wall.toFixed(1)} m`}
            widest="0.20 m"
            onChange={(wall) => set({ wall })}
          />
          <Dial
            label="Flow"
            value={shown.speed}
            min={ranges.speed[0]}
            max={ranges.speed[1]}
            step={0.01}
            text={`${shown.speed.toFixed(2)}c`}
            widest="2.00c"
            onChange={(speed) => set({ speed })}
          />
          <Dial
            label="Flow direction"
            value={shown.flowDeg}
            min={ranges.flow[0]}
            max={ranges.flow[1]}
            step={1}
            text={formatFlow(shown.flowDeg)}
            widest="45° from down"
            onChange={(flowDeg) => set({ flowDeg })}
          />
          <LogDial
            label="Clock rate"
            range={ranges.clock}
            value={shown.clockRate}
            text={`×${shown.clockRate < 0.1 ? shown.clockRate.toFixed(3) : shown.clockRate.toFixed(2)}`}
            widest="×0.020"
            onChange={(clockRate) => set({ clockRate })}
          />
        </span>
      </div>

      <div className="ui-card" role="group" aria-labelledby={cameraId}>
        <span className="ui-title" id={cameraId}>
          Camera
        </span>
        <div className="ui-dials">{fov}</div>
        <div className="ui-row">
          <Switch
            checked={view.mode === 'orbit'}
            onChange={(orbit) => steer((v) => clampView({ ...v, mode: orbit ? 'orbit' : 'walk' }))}
          >
            Orbit the craft
          </Switch>
        </div>
      </div>

      <div className="ui-card" role="group" aria-labelledby={craftId}>
        <span className="ui-title" id={craftId}>
          Craft
        </span>
        <div className="ui-dials">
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
        </div>
        <div className="ui-row">
          <Switch checked={view.corona} onChange={(corona) => steer((v) => clampView({ ...v, corona }))}>
            Corona under the craft
          </Switch>
          <a
            className="ui-badge"
            href="#corona"
            title="Lazar's blue glow at the bottom of the craft is air made to glow, not general relativity: a layer painted on top of the traced light, off unless you turn it on."
          >
            not GR
          </a>
        </div>
      </div>

      <div className="ui-card ui-wide" role="group" aria-labelledby={siteGroupId}>
        <span className="ui-title" id={siteGroupId}>
          Site
        </span>
        <div className="ui-row">
          <span className="ui-field">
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
          {!papoose && <span className="ui-note">Procedural ground and plants, no hangar.</span>}
          <Switch
            checked={view.doorsOpen}
            disabled={!papoose}
            onChange={(doorsOpen) => steer((v) => clampView({ ...v, doorsOpen }))}
          >
            Hangar door open{!papoose && ' (Papoose only)'}
          </Switch>
          <span className="warp-time-of-day">
            <Dial
              label="Time of day"
              value={view.hour}
              min={HOUR_RANGE[0]}
              max={HOUR_RANGE[1]}
              step={0.25}
              text={formatHour(view.hour)}
              widest="23:45"
              onChange={(hour) => steer((v) => clampView({ ...v, hour, sun: undefined }))}
            />
            <button
              type="button"
              className="ui-btn"
              title="The sun 35° below the horizon: the stars and the Milky Way over the desert, exposed for them as a long exposure would be."
              onClick={() => steer((v) => clampView({ ...v, hour: NIGHT_HOUR, sun: undefined }))}
            >
              Night
            </button>
          </span>
        </div>
      </div>
    </>
  );
}

export const ground: CameraModel<GroundView> = {
  roleDescription: 'desert view',
  legend: GROUND_LEGEND,
  hint: 'Drag the picture to fly around the craft',
  debugNote: 'Every pixel here averages several light rays; the layer shows its first one.',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly around the craft and walk under it.',
  placeholder: PLACEHOLDER,
  settings: {
    choices: {
      mode: ['walk', 'orbit'], site: ['papoose', 'arizona'],
      bubble: ['off', 'sphere', 'heart', 'omicron', 'delta'],
    },
    fields({ aim, sun, bubble, z, ...camera }) {
      const { radius, wall, speed, flowDeg, clockRate } = bubble ?? BUBBLE_PRESETS[1].bubble!;
      return {
        ...camera, autoAim: !aim, solarTime: !sun,
        bubble: bubble ? bubble.lobes ?? bubble.shape ?? 'sphere' : 'off',
        radius, wall, speed, flowDeg, clockRate,
      };
    },
    restore(opening, fields) {
      const { autoAim, solarTime, bubble, radius, wall, speed, flowDeg, clockRate, ...camera } = fields;
      return {
        ...opening, ...camera,
        aim: autoAim ? undefined : opening.aim,
        sun: solarTime || camera.hour !== opening.hour ? undefined : opening.sun,
        bubble: bubble === 'off' ? undefined : {
          lobes: bubble === 'omicron' || bubble === 'delta' ? bubble : undefined,
          shape: bubble === 'heart' ? 'heart' : undefined,
          radius: Number(radius), wall: Number(wall), speed: Number(speed),
          flowDeg: Number(flowDeg), clockRate: Number(clockRate),
        },
      };
    },
    clamp: clampView,
  },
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
  presetsLabel: 'View',
  leadControls: (props) => <BubblePresets {...props} />,
  leadNote: (props) => <FlowNote {...props} />,
  leadLegend: 'Warp bubble presets and views',
  sceneControls: (props) => <GroundPanels {...props} />,
  sceneLegend: 'The site, the craft and its warp bubble',
};
