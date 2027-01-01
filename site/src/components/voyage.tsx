// Spaceship cockpit camera model for OrbitView: 360° look-around inside a
// comoving Alcubierre warp bubble (subluminal, luminal and superluminal) or
// a conventional relativistic rocket (Special Relativity), with live
// accelerate -> cruise -> decelerate -> stop playback, deterministic timeline
// scrubbing, and analytical GR/SR telemetry.

import { type ReactNode, useCallback, useEffect, useId, useRef, useState, useSyncExternalStore } from 'react';

import { type CameraModel, type ControlProps, type PanelProps } from '../live/camera';
import {
  advanceVoyage,
  clampView,
  DEFAULT_GALAXY_DISTANCE,
  DEFAULT_GALAXY_RADIUS,
  DEFAULT_OUTSIDE_DISTANCE,
  DEFAULT_OUTSIDE_FOV,
  DEFAULT_OUTSIDE_SPEED,
  DEFAULT_WARP_PEAK,
  dolly,
  dragShip,
  effectiveOutsideDistance,
  flightState,
  flyRound,
  formatC,
  FOV_RANGE,
  HUD_SPEED_MAX,
  hudShift,
  look,
  MANUAL_SPEED_PRESETS,
  mediaMatches,
  MODE_OPTIONS,
  OUTSIDE_DISTANCE_RANGE,
  OUTSIDE_SPEED_PRESETS,
  OUTSIDE_SPEED_RANGE,
  outsideDefaultTime,
  outsideLook,
  outsideTelemetryOf,
  passTimes,
  passingBubble,
  presetsFor,
  RADIUS_RANGE,
  ROCKET_SPEED_RANGE,
  sceneFor,
  setFollow,
  setViewpoint,
  shipInPicture,
  speedGauge,
  spectrumPosition,
  spectrumWindow,
  telemetryOf,
  viewOfScene,
  VOYAGE_DURATION,
  type VoyageMode,
  type VoyageView,
  VISIBLE_NM,
  VISIBLE_THZ,
  WALL_RANGE,
  WARP_PEAK_RANGE,
  WARP_SPEED_RANGE,
  warpTimeForSpeed,
  withFov,
  withPassing,
} from '../live/voyage';
import { fixed, OutsideMarks, PassingMap, shiftText, shiftWord } from './passing-bubble';
import { Dial, fillStyle, PlayPauseIcon, Switch } from './widgets';

export const VOYAGE_LEGEND =
  'Drag to look 360° around the spaceship cockpit, scroll or pinch to change the field of view. Keys, once you click the picture: Space plays or pauses the flight, arrows look around, [ and ] change the field of view, Home resets. Outside the bubble: drag the ship to pull it through time, drag the sky to look around, Shift-drag to fly round the ship, scroll or pinch to move closer, F follows the ship.';

const PLACEHOLDER: VoyageView = {
  viewpoint: 'cockpit',
  yawDeg: 0,
  pitchDeg: -3,
  fovDeg: 75,
  mode: 'warp-voyage',
  // Where the scene opens (viewOfScene): at the poster's 2.0c, so the
  // telemetry in the prerendered HTML is the poster's.
  timeSec: warpTimeForSpeed(2),
  warpPeak: DEFAULT_WARP_PEAK,
  manualSpeed: 2.0,
  manualDistance: 12.0,
  outsideYawDeg: 0,
  outsidePitchDeg: 0,
  outsideSpeed: DEFAULT_OUTSIDE_SPEED,
  outsideDistance: DEFAULT_OUTSIDE_DISTANCE,
  outsideTime: outsideDefaultTime(DEFAULT_OUTSIDE_SPEED, DEFAULT_OUTSIDE_DISTANCE),
  outsideElevationDeg: 0,
  outsideFollow: false,
  outsideHeld: false,
  otherFovDeg: DEFAULT_OUTSIDE_FOV,
  ship: true,
  trackLights: true,
  marks: true,
  playing: false,
  radius: 10.0,
  wall: 1.8,
  doppler: true,
  hdr: false,
  bloom: true,
  autoExposure: true,
  vignette: false,
  galaxy: true,
  starfield: true,
  gridSky: false,
  galaxyDistance: DEFAULT_GALAXY_DISTANCE,
  galaxyRadius: DEFAULT_GALAXY_RADIUS,
};

// The cockpit HUD's geometry, in units both its panels share: each a readout
// on top and a scale below it from SCALE_BOTTOM up to SCALE_TOP. The speed
// panel (SPEED_VIEW), 0 c to HUD_SPEED_MAX, stands at the picture's left
// edge; the spectrum panel (SPECTRUM_VIEW), the source spectrum seen
// straight ahead from violet (bottom) to the infrared (top), at its right
// edge. Both are HUD_HEIGHT tall, so they draw at one scale.
const HUD_HEIGHT = 316;
/** Each panel's left edge and width. */
const SPEED_VIEW = [20, 70] as const;
const SPECTRUM_VIEW = [146, 84] as const;
/**
 * The readouts' left and right edges, as wide as the scale below each with
 * its labels, and their bottom.
 */
const SPEED_PLATE = [26, 84] as const;
const SPECTRUM_PLATE = [148, 227] as const;
const PLATE_BOTTOM = 46;
const SCALE_TOP = 66;
const SCALE_BOTTOM = 306;
const SCALE_HEIGHT = SCALE_BOTTOM - SCALE_TOP;
const BAR_LEFT = 62;
const BAR_RIGHT = 78;
const BAR_INSET = 2;
const PER_C = SCALE_HEIGHT / HUD_SPEED_MAX;
const SPECTRUM_LEFT = 174;
const SPECTRUM_RIGHT = 188;
/** Where the band names stand, right of the window. */
const BAND_LABEL_X = 222;
/** The spectrum scale's numbered ticks, in THz. */
const SPECTRUM_TICKS_THZ = [20, 50, 100, 200, 500];
/** Where the near infrared ends and the mid infrared begins: 3 µm (ISO 20473), in THz. */
const NEAR_IR_END_THZ = 100;

/** A scale position (0 bottom, 1 top) as a y in the SVG. */
function scaleY(position: number): number {
  return SCALE_BOTTOM - position * SCALE_HEIGHT;
}

/**
 * An sRGB colour for light of `nm` nanometres, for drawing the visible band
 * (Dan Bruton's piecewise fit, dimmed toward the eye's limits): a picture of
 * the spectrum, not the renderer's CIE 1931 colour.
 */
export function wavelengthColor(nm: number): string {
  let r = 0;
  let g = 0;
  let b = 0;
  if (nm < 440) [r, g, b] = [(440 - nm) / 60, 0, 1];
  else if (nm < 490) [r, g, b] = [0, (nm - 440) / 50, 1];
  else if (nm < 510) [r, g, b] = [0, 1, (510 - nm) / 20];
  else if (nm < 580) [r, g, b] = [(nm - 510) / 70, 1, 0];
  else if (nm < 645) [r, g, b] = [1, (645 - nm) / 65, 0];
  else [r, g, b] = [1, 0, 0];
  const fade = nm < 420 ? 0.3 + (0.7 * (nm - 380)) / 40 : nm > 700 ? 0.3 + (0.7 * (780 - nm)) / 80 : 1;
  const channel = (c: number) => Math.round(255 * Math.max(0, Math.min(1, c * fade)) ** 0.8);
  return `rgb(${channel(r)} ${channel(g)} ${channel(b)})`;
}

/** The visible band's colours top (red, low frequency) to bottom (violet), evenly in log frequency. */
const RAINBOW_STOPS = Array.from({ length: 19 }, (_, i) => {
  const nm = VISIBLE_NM[1] - (i * (VISIBLE_NM[1] - VISIBLE_NM[0])) / 18;
  return {
    offset: Math.log(VISIBLE_NM[1] / nm) / Math.log(VISIBLE_NM[1] / VISIBLE_NM[0]),
    color: wavelengthColor(nm),
  };
});

/**
 * A readout's dark glass plate and corner brackets, from `left` to `right`,
 * with its connector down to the scale at `x`.
 */
function ReadoutPlate({ edges: [left, right], x }: { edges: readonly [number, number]; x: number }) {
  const b = PLATE_BOTTOM;
  return (
    <>
      <rect className="warp-hud-plate" x={left} y="2" width={right - left} height={b - 2} />
      <path
        className="warp-hud-line"
        d={`M${left} 12V2H${left + 8}M${right - 8} 2H${right}V12M${right} ${b - 10}V${b}H${right - 8}M${left + 8} ${b}H${left}V${b - 10}`}
      />
      <path className="warp-hud-line" d={`M${x} ${b}V${SCALE_TOP - 8}`} />
    </>
  );
}

/**
 * The cockpit HUD over the picture, two panels. At the left edge, the speed:
 * a readout in c with one digit after the point over a bar that fills from
 * 0 to 20 c, the light barrier (1 c) marked across it. At the right edge, the
 * source spectrum straight ahead:
 * a log-frequency scale of every frequency the eye sees there at some speed
 * up to 20 c, the visible band at the bottom and the infrared above it, with
 * a window over the band seen as light now (ν_emitted = ν_seen / g). As the
 * ship speeds up, the window slides up into the infrared. Past 20 c the bar
 * and the window stay at the top and pulse; the readouts keep the truth.
 */
export function CockpitHud({ speed, shift }: { speed: number; shift: number }) {
  // Ids for the gradients, without the colons React puts in its ids.
  const id = `warp-hud-${useId().replace(/[^a-zA-Z0-9_-]/g, '')}`;
  const gauge = speedGauge(speed);
  const band = spectrumWindow(shift);
  const barMid = (BAR_LEFT + BAR_RIGHT) / 2;
  // The fill's top reads on the ticks' scale, so it meets the light barrier
  // at 1 c and no earlier; the inset keeps it off the frame's other edges.
  const fillTop = Math.max(scaleY(gauge.level), SCALE_TOP + BAR_INSET);
  const fillHeight = Math.max(SCALE_BOTTOM - BAR_INSET - fillTop, 0);
  const visibleTop = scaleY(spectrumPosition(VISIBLE_THZ[0]));
  const nearIrTop = scaleY(spectrumPosition(NEAR_IR_END_THZ));
  const windowTop = scaleY(band.to);
  const windowBottom = scaleY(band.from);
  const bandLabel = (text: string, top: number, bottom: number) => {
    const y = (top + bottom) / 2;
    return (
      <text
        className="warp-hud-band"
        x={BAND_LABEL_X}
        y={y}
        textAnchor="middle"
        transform={`rotate(-90 ${BAND_LABEL_X} ${y})`}
      >
        {text}
      </text>
    );
  };
  return (
    <>
      <svg
        className="warp-hud warp-hud-left"
        viewBox={`${SPEED_VIEW[0]} 0 ${SPEED_VIEW[1]} ${HUD_HEIGHT}`}
        aria-hidden="true"
      >
        <defs>
          <linearGradient id={`${id}-speed`} gradientUnits="userSpaceOnUse" x1="0" y1={SCALE_BOTTOM} x2="0" y2={SCALE_TOP}>
            <stop offset="0" className="warp-hud-stop-cool" />
            <stop offset={1 / HUD_SPEED_MAX} className="warp-hud-stop-cool" />
            <stop offset="1" className="warp-hud-stop-hot" />
          </linearGradient>
        </defs>

        {/* Speed readout: a dark glass plate, corner brackets, a label, the speed and its unit. */}
        <ReadoutPlate edges={SPEED_PLATE} x={barMid} />
        <text className="warp-hud-label" x={(SPEED_PLATE[0] + SPEED_PLATE[1]) / 2} y="12" textAnchor="middle">
          VELOCITY
        </text>
        {/* 100.0 c and the like, five characters, squeezed to the plate's width. */}
        <text
          className="warp-hud-value"
          x={SPEED_PLATE[1] - 11}
          y="38"
          textAnchor="end"
          {...(gauge.text.length > 4 ? { textLength: 44, lengthAdjust: 'spacingAndGlyphs' } : {})}
        >
          {gauge.text}
        </text>
        <text className="warp-hud-unit" x={SPEED_PLATE[1] - 9} y="38">
          c
        </text>

        {/* Speed scale: a tick per c, a longer one with its number every 5 c. */}
        {Array.from({ length: HUD_SPEED_MAX + 1 }, (_, c) => {
          const y = SCALE_BOTTOM - c * PER_C;
          const major = c % 5 === 0;
          return (
            <g key={c}>
              <path className="warp-hud-line" d={`M${major ? 44 : 52} ${y}H${BAR_LEFT - 4}`} />
              {major && (
                <text className="warp-hud-tick" x="40" y={y} dy="0.35em" textAnchor="end">
                  {c}
                </text>
              )}
            </g>
          );
        })}

        {/* Speed bar: a frame that fills from the bottom up to the speed. */}
        <g className="warp-hud-speed" data-over={gauge.over}>
          <rect
            className="warp-hud-frame"
            x={BAR_LEFT}
            y={SCALE_TOP}
            width={BAR_RIGHT - BAR_LEFT}
            height={SCALE_HEIGHT}
          />
          <rect
            className="warp-hud-fill"
            x={BAR_LEFT + BAR_INSET}
            y={fillTop}
            width={BAR_RIGHT - BAR_LEFT - 2 * BAR_INSET}
            height={fillHeight}
            fill={`url(#${id}-speed)`}
          />
        </g>
        {/* The light barrier, 1 c, across the bar. */}
        <path className="warp-hud-barrier" d={`M48 ${SCALE_BOTTOM - PER_C}H${BAR_RIGHT + 6}`} />
      </svg>
      <svg
        className="warp-hud warp-hud-right"
        viewBox={`${SPECTRUM_VIEW[0]} 0 ${SPECTRUM_VIEW[1]} ${HUD_HEIGHT}`}
        aria-hidden="true"
      >
        <defs>
          <linearGradient id={`${id}-rainbow`} x1="0" y1="0" x2="0" y2="1">
            {RAINBOW_STOPS.map((stop) => (
              <stop key={stop.offset} offset={stop.offset} stopColor={stop.color} />
            ))}
          </linearGradient>
          <linearGradient id={`${id}-ir`} x1="0" y1="1" x2="0" y2="0">
            <stop offset="0" className="warp-hud-stop-ir-near" />
            <stop offset="1" className="warp-hud-stop-ir-far" />
          </linearGradient>
        </defs>
        {/* Spectrum readout: the source band seen as light now, in THz. */}
        <ReadoutPlate edges={SPECTRUM_PLATE} x={(SPECTRUM_LEFT + SPECTRUM_RIGHT) / 2} />
        <text
          className="warp-hud-label"
          x={(SPECTRUM_PLATE[0] + SPECTRUM_PLATE[1]) / 2}
          y="12"
          textAnchor="middle"
        >
          SRC AHEAD THz
        </text>
        <text
          className="warp-hud-window-value"
          x={(SPECTRUM_PLATE[0] + SPECTRUM_PLATE[1]) / 2}
          y="36"
          textAnchor="middle"
        >
          {band.labels.join('–')}
        </text>

        {/* Spectrum scale: the visible band in its colours, the infrared above it. */}
        <rect
          className="warp-hud-spectrum"
          x={SPECTRUM_LEFT}
          y={visibleTop}
          width={SPECTRUM_RIGHT - SPECTRUM_LEFT}
          height={SCALE_BOTTOM - visibleTop}
          fill={`url(#${id}-rainbow)`}
        />
        <rect
          className="warp-hud-spectrum"
          x={SPECTRUM_LEFT}
          y={SCALE_TOP}
          width={SPECTRUM_RIGHT - SPECTRUM_LEFT}
          height={visibleTop - SCALE_TOP}
          fill={`url(#${id}-ir)`}
        />
        <rect
          className="warp-hud-frame"
          x={SPECTRUM_LEFT}
          y={SCALE_TOP}
          width={SPECTRUM_RIGHT - SPECTRUM_LEFT}
          height={SCALE_HEIGHT}
        />
        {SPECTRUM_TICKS_THZ.map((thz) => {
          const y = scaleY(spectrumPosition(thz));
          return (
            <g key={thz}>
              <path className="warp-hud-line" d={`M${SPECTRUM_LEFT - 7} ${y}H${SPECTRUM_LEFT - 2}`} />
              <text className="warp-hud-tick-small" x={SPECTRUM_LEFT - 9} y={y} dy="0.35em" textAnchor="end">
                {thz}
              </text>
            </g>
          );
        })}
        <path className="warp-hud-divider" d={`M${SPECTRUM_LEFT} ${visibleTop}H${SPECTRUM_RIGHT}`} />
        <path className="warp-hud-divider" d={`M${SPECTRUM_LEFT} ${nearIrTop}H${SPECTRUM_RIGHT}`} />
        {bandLabel('VISIBLE', visibleTop, SCALE_BOTTOM)}
        {bandLabel('NEAR IR', nearIrTop, visibleTop)}
        {bandLabel('MID IR', SCALE_TOP, nearIrTop)}

        {/* The window: the source frequencies seen as light now, and the colours they are seen in. */}
        <g className="warp-hud-window" data-over={band.over}>
          <rect
            className="warp-hud-window-frame"
            x={SPECTRUM_LEFT - 3}
            y={windowTop}
            width={SPECTRUM_RIGHT - SPECTRUM_LEFT + 20}
            height={windowBottom - windowTop}
          />
          <rect
            className="warp-hud-spectrum"
            x={SPECTRUM_RIGHT + 4}
            y={windowTop + 2}
            width="10"
            height={windowBottom - windowTop - 4}
            fill={`url(#${id}-rainbow)`}
          />
        </g>
      </svg>
    </>
  );
}

function formatShift(g: number): string {
  if (g >= 10) return `${g.toFixed(1)}×`;
  return `${g.toFixed(2)}×`;
}

/**
 * Whether the page's media match `query`, following changes: a window moved
 * to a display with another dynamic range relabels the HDR switch.
 */
function useMedia(query: string): boolean {
  const subscribe = useCallback(
    (changed: () => void) => {
      if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return () => {};
      const list = window.matchMedia(query);
      list.addEventListener('change', changed);
      return () => list.removeEventListener('change', changed);
    },
    [query],
  );
  return useSyncExternalStore(subscribe, () => mediaMatches(query), () => false);
}

/** A typed cruise speed, or undefined where the text is no number. */
function typedPeak(raw: string | undefined): number | undefined {
  const typed = Number(raw);
  return raw !== undefined && raw.trim() !== '' && Number.isFinite(typed) ? typed : undefined;
}

/** The transport's restart icon (widgets.tsx has Play and Pause). */
const RestartIcon = () => (
  <svg viewBox="0 0 16 16" aria-hidden="true">
    <path d="M8 3a5 5 0 1 1-4.6 3H1.8A6.5 6.5 0 1 0 8 1.5V0L4.5 2.4 8 4.8z" />
  </svg>
);

/** Where the reader stands: in the ship, or beside its track. */
function ViewpointChoice({ view, steer }: Pick<ControlProps<VoyageView>, 'view' | 'steer'>) {
  const id = useId();
  return (
    <div className="ui-row">
      <span className="ui-title" id={id}>
        Viewpoint
      </span>
      <div className="ui-seg" role="group" aria-labelledby={id}>
        {(
          [
            ['cockpit', 'Inside (cockpit)'],
            ['outside', 'Outside (passing bubble)'],
          ] as const
        ).map(([viewpoint, label]) => (
          <button
            key={viewpoint}
            type="button"
            aria-pressed={view.viewpoint === viewpoint}
            onClick={() => steer((v) => setViewpoint(v, viewpoint))}
          >
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}

/**
 * The widest of some times as the controls write them, to keep its room
 * (`data-keep`): of two as long the one without a minus sign, which is
 * narrower than a digit.
 */
export function widest(times: readonly number[]): string {
  const width = (text: string) => text.length - (text.startsWith('-') ? 0.5 : 0);
  return times.map((t) => t.toFixed(1)).reduce((a, b) => (width(b) > width(a) ? b : a));
}

/**
 * Right under the picture: play, restart and the flight's time (or, flying
 * by hand, the speed), then what the ship's instruments read. It also runs
 * the flight while it plays.
 */
function VoyageLead({ view, file, steer, tick, live }: ControlProps<VoyageView>) {
  const timeId = useId();
  const speedGroupId = useId();
  const cameraId = useId();
  const isOutside = view.viewpoint === 'outside';
  const telemetry = telemetryOf(view);
  const outsideTelemetry = isOutside ? outsideTelemetryOf(view) : null;
  const isDynamic = view.mode === 'warp-voyage' || view.mode === 'rocket-voyage';
  const hasBubble = isOutside ? true : telemetry.hasBubble;

  // Animation loop: advances the flight smoothly while live and playing,
  // automatically pausing when the figure scrolls out of view.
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
      // A refused frame (the renderer's notice says why) pauses playback,
      // so the button offers Play again instead of showing Pause over a
      // frozen picture; pausing changes no scene, so it is never refused.
      if (!tickRef.current((v) => advanceVoyage(v, dt))) {
        steerRef.current((v) => ({ ...v, playing: false }));
        return;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing]);

  if (isOutside && outsideTelemetry) {
    const [tMin, tMax] = passTimes(view);
    const tVal = Number(view.outsideTime.toFixed(1));
    const { sight, sightX, firstLight } = outsideTelemetry;
    const angle = sight && Math.round(sight.angleDeg);

    return (
      <>
        <ViewpointChoice view={view} steer={steer} />

        <div className="warp-voyage-playback">
          <button
            type="button"
            className="ui-btn ui-btn-main ui-btn-round"
            aria-pressed={view.playing}
            aria-label={view.playing ? 'Pause' : 'Play'}
            title={view.playing ? 'Pause' : 'Play'}
            onClick={() => steer((v) => ({ ...v, playing: !v.playing }))}
          >
            <PlayPauseIcon playing={view.playing} />
          </button>
          <button
            type="button"
            className="ui-btn ui-btn-round"
            aria-label="Restart pass"
            title="Restart pass"
            onClick={() =>
              steer((v) => {
                const [start] = passTimes(v);
                return clampView({ ...v, outsideTime: start, playing: true });
              })
            }
          >
            <RestartIcon />
          </button>
          <label className="warp-visually-hidden" htmlFor={timeId}>
            Scene time
          </label>
          <input
            id={timeId}
            type="range"
            min={tMin}
            max={tMax}
            step={0.2}
            value={tVal}
            aria-valuetext={`t = ${fixed(view.outsideTime, 1)}`}
            style={fillStyle(tVal, tMin, tMax)}
            onChange={(e) => steer((v) => clampView({ ...v, outsideTime: Number(e.target.value) }))}
          />
          <span className="ui-keep warp-readout warp-voyage-time" data-keep={`t = ${widest([tMin, tMax])}`} aria-hidden="true">
            <span>t = {fixed(view.outsideTime, 1)}</span>
          </span>
        </div>

        <div className="ui-row">
          <span className="ui-title" id={speedGroupId}>
            Bubble speed
          </span>
          <div className="ui-seg" role="group" aria-labelledby={speedGroupId}>
            {OUTSIDE_SPEED_PRESETS.map((p) => (
              <button
                key={p.label}
                type="button"
                aria-pressed={Math.abs(view.outsideSpeed - p.speed) < 0.005}
                onClick={() =>
                  steer((v) => {
                    const { distance } = outsideTelemetryOf({ ...v, outsideSpeed: p.speed });
                    return clampView({
                      ...v,
                      outsideSpeed: p.speed,
                      outsideTime: outsideDefaultTime(p.speed, distance, v.radius, v.wall),
                    });
                  })
                }
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>

        <div className="ui-row">
          <span className="ui-title" id={cameraId}>
            Camera
          </span>
          <div className="ui-seg" role="group" aria-labelledby={cameraId}>
            <button type="button" aria-pressed={!view.outsideFollow} onClick={() => steer((v) => setFollow(v, false))}>
              Watches the sky
            </button>
            <button type="button" aria-pressed={view.outsideFollow} onClick={() => steer((v) => setFollow(v, true))}>
              Follows the ship
            </button>
          </div>
        </div>

        <PassingMap view={view} steer={steer} tick={tick} />

        <div className="warp-telemetry" role="group" aria-label="Outside observer telemetry">
          <span className="warp-stat">
            <small>Phase</small>
            <strong>{outsideTelemetry.phase}</strong>
          </span>
          <span className="warp-stat" data-superluminal={outsideTelemetry.speed >= 1}>
            <small>Bubble speed</small>
            <strong>{outsideTelemetry.speed.toFixed(2)} c</strong>
          </span>
          <span className="warp-stat">
            <small>Ship seen</small>
            <strong>
              {angle === undefined ? 'not yet' : angle === 0 ? 'straight ahead' : `${Math.abs(angle)}° ${angle > 0 ? 'right' : 'left'}`}
            </strong>
          </span>
          <span className="warp-stat">
            <small>Colour of its light</small>
            <strong>{sight ? `${shiftText(sight.shift)} ${shiftWord(sight.shift)}` : '—'}</strong>
          </span>
          <span className="warp-stat">
            <small>Ship really at</small>
            <strong>{`x = ${fixed(outsideTelemetry.bubbleX, 0)}`}</strong>
          </span>
          <span className="warp-stat">
            <small>{sightX === undefined && firstLight !== null ? 'First light arrives' : 'Seen where it was at'}</small>
            <strong>
              {sight && sightX !== undefined
                ? `x = ${fixed(sightX, 0)}, ${sight.delay.toFixed(0)} earlier`
                : firstLight !== null
                  ? `t = ${firstLight.toFixed(1)}`
                  : '—'}
            </strong>
          </span>
        </div>
      </>
    );
  }

  const accelLabel = hasBubble
    ? '0 g (free fall)'
    : Math.abs(telemetry.accel) < 0.005
      ? '0 g (coasting)'
      : telemetry.accel > 0
        ? 'accelerating forward'
        : 'braking thrust';
  const speedArrow = Math.abs(telemetry.accel) < 0.005 ? '' : telemetry.accel > 0 ? ' ↑' : ' ↓';
  const restart = isDynamic ? 'Restart from 0 c' : 'Reset position';
  const time = Number(view.timeSec.toFixed(1));
  const speedMax = hasBubble ? WARP_SPEED_RANGE[1] : ROCKET_SPEED_RANGE[1];

  return (
    <>
      <ViewpointChoice view={view} steer={steer} />

      <div className="warp-voyage-playback">
        <button
          type="button"
          className="ui-btn ui-btn-main ui-btn-round"
          aria-pressed={view.playing}
          aria-label={view.playing ? 'Pause' : 'Play'}
          title={view.playing ? 'Pause' : 'Play'}
          onClick={() => steer((v) => ({ ...v, playing: !v.playing }))}
        >
          <PlayPauseIcon playing={view.playing} />
        </button>
        <button
          type="button"
          className="ui-btn ui-btn-round"
          aria-label={restart}
          title={restart}
          onClick={() =>
            steer((v) =>
              clampView({
                ...v,
                timeSec: 0,
                manualDistance: 0,
                playing: true,
              }),
            )
          }
        >
          <RestartIcon />
        </button>
        {isDynamic ? (
          <>
            <label className="warp-visually-hidden" htmlFor={timeId}>
              Flight time
            </label>
            <input
              id={timeId}
              type="range"
              min={0}
              max={VOYAGE_DURATION}
              step={0.1}
              value={time}
              aria-valuetext={`${view.timeSec.toFixed(1)} s`}
              style={fillStyle(time, 0, VOYAGE_DURATION)}
              onChange={(e) => steer((v) => clampView({ ...v, timeSec: Number(e.target.value) }))}
            />
            <span className="ui-keep warp-readout warp-voyage-time" data-keep="36.0 s" aria-hidden="true">
              <span>{view.timeSec.toFixed(1)} s</span>
            </span>
          </>
        ) : (
          <Dial
            label="Fine speed"
            value={Number(view.manualSpeed.toFixed(2))}
            min={0}
            max={speedMax}
            step={hasBubble ? 0.05 : 0.01}
            text={`${view.manualSpeed.toFixed(2)} c`}
            widest="10.00 c"
            onChange={(speed) => steer((v) => clampView({ ...v, manualSpeed: speed }))}
          />
        )}
      </div>

      {/* Flying by hand: the speeds worth a look, one press away. */}
      {!isDynamic && (
        <div className="ui-row">
          <span className="ui-title" id={speedGroupId}>
            Speed
          </span>
          <div className="ui-seg" role="group" aria-labelledby={speedGroupId}>
            {MANUAL_SPEED_PRESETS.filter((p) => hasBubble || !p.warpOnly).map((p) => (
              <button
                key={p.label}
                type="button"
                aria-pressed={Math.abs(view.manualSpeed - p.speed) < 0.005}
                onClick={() => steer((v) => clampView({ ...v, manualSpeed: p.speed }))}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* What the ship's instruments read. */}
      <div className="warp-telemetry" role="group" aria-label="Flight telemetry">
        <span className="warp-stat">
          <small>Phase</small>
          <strong>{telemetry.phase}</strong>
        </span>
        <span className="warp-stat" data-superluminal={telemetry.speed >= 1}>
          <small>Speed</small>
          <strong>
            {telemetry.speed.toFixed(2)} c{speedArrow}
          </strong>
        </span>
        <span className="warp-stat">
          <small>Forward shift</small>
          <strong>{formatShift(telemetry.forwardShift)}</strong>
        </span>
        <span className="warp-stat" data-horizon={telemetry.horizonOpen}>
          <small>Rear view</small>
          <strong>{telemetry.rearShift === null ? 'event horizon open' : formatShift(telemetry.rearShift)}</strong>
        </span>
        <span className="warp-stat">
          <small>Ship clock</small>
          <strong>{telemetry.clockRate.toFixed(3)}×</strong>
        </span>
        <span className="warp-stat">
          <small>Felt inside ship</small>
          <strong>{accelLabel}</strong>
        </span>
      </div>
    </>
  );
}

/**
 * The voyage's cards: the flight and its cruise speed across the row, the
 * bubble beside what the sky shows, then the camera with its lens effects.
 */
function VoyagePanels({ view, steer, fov }: PanelProps<VoyageView>) {
  const modeId = useId();
  const peakId = useId();
  const bubbleId = useId();
  const skyId = useId();
  const cameraId = useId();
  const opticsId = useId();
  // Follows the display the window is on.
  const displayHdr = useMedia('(dynamic-range: high)');
  // What the reader types, while the field has the focus; else the field
  // shows the view's cruise speed.
  const [peakDraft, setPeakDraft] = useState<string | undefined>(undefined);

  const isOutside = view.viewpoint === 'outside';
  const outside = isOutside ? passingBubble(view) : undefined;
  const hasBubble = isOutside ? true : telemetryOf(view).hasBubble;
  const peakText = formatC(view.warpPeak);
  const modeInfo = MODE_OPTIONS.find((m) => m.id === view.mode) ?? MODE_OPTIONS[0];
  const modeDescription =
    view.mode === 'warp-voyage'
      ? `Smoothly accelerates from rest to ${peakText} c in an Alcubierre warp bubble, then brakes to a stop right before the spiral galaxy.`
      : modeInfo.description;

  /**
   * Takes the typed speed, brought into range, and shows it; text that is no
   * number gives way to the view's speed.
   */
  const commitPeak = (raw: string | undefined) => {
    const typed = typedPeak(raw);
    if (typed === undefined) {
      setPeakDraft(formatC(view.warpPeak));
      return;
    }
    const clamped = Math.min(Math.max(typed, WARP_PEAK_RANGE[0]), WARP_PEAK_RANGE[1]);
    setPeakDraft(formatC(clamped));
    steer((v) => clampView({ ...v, warpPeak: clamped }));
  };

  const setMode = (mode: VoyageMode) => {
    steer((v) => {
      const f = flightState(v);
      const currentSpeed = f.speed;
      const nextManualSpeed =
        mode === 'manual-rocket' ? Math.min(currentSpeed || 0.9, ROCKET_SPEED_RANGE[1]) : currentSpeed || 2.0;
      return clampView({
        ...v,
        mode,
        manualSpeed: nextManualSpeed,
        manualDistance: mode === 'manual-warp' || mode === 'manual-rocket' ? f.distance : v.manualDistance,
        // Dynamic voyage modes start fresh from 0 c so the user immediately sees
        // acceleration -> cruise -> deceleration -> stop!
        timeSec: mode === 'warp-voyage' || mode === 'rocket-voyage' ? 0 : v.timeSec,
        playing: true,
      });
    });
  };

  const toggle = (key: 'ship' | 'trackLights' | 'marks' | 'hdr' | 'doppler' | 'galaxy' | 'starfield' | 'bloom' | 'autoExposure' | 'vignette', label: ReactNode) => (
    <Switch checked={view[key]} onChange={(on) => steer((v) => ({ ...v, [key]: on }))}>
      {label}
    </Switch>
  );

  return (
    <>
      {outside ? (
        <div className="ui-card ui-wide" role="group" aria-labelledby={modeId}>
          <span className="ui-title">
            <span id={modeId}>Passing bubble (outside camera)</span>
            <a
              className="ui-badge"
              href="#outside-preview"
              title="The constant-velocity Alcubierre bubble matches an independent time-dependent f64 integrator; the full pixel-by-pixel validation ladder has not run on this demo yet."
            >
              preview
            </a>
          </span>
          <div className="ui-dials warp-bubble-dials">
            <Dial
              label="Bubble speed"
              value={Number(view.outsideSpeed.toFixed(2))}
              min={OUTSIDE_SPEED_RANGE[0]}
              max={OUTSIDE_SPEED_RANGE[1]}
              step={0.1}
              text={`${view.outsideSpeed.toFixed(2)} c`}
              widest="20.00 c"
              onChange={(outsideSpeed) => steer((v) => withPassing(v, { outsideSpeed }))}
            />
            <Dial
              label="Camera distance"
              value={Number(outside.distance.toFixed(0))}
              min={effectiveOutsideDistance(OUTSIDE_DISTANCE_RANGE[0], view.radius, outside.wall)}
              max={OUTSIDE_DISTANCE_RANGE[1]}
              step={1}
              text={`${outside.distance.toFixed(0)}`}
              widest="120"
              onChange={(outsideDistance) => steer((v) => withPassing(v, { outsideDistance }))}
            />
          </div>
          <p className="ui-note">
            The camera is at rest beside the track, and every light ray meets the bubble where it was when the light crossed its wall. Another speed or distance keeps the ship where you see it, by moving time.
          </p>
        </div>
      ) : (
        <div className="ui-card ui-wide" role="group" aria-labelledby={modeId}>
          <span className="ui-title">
            <span id={modeId}>Flight mode</span>
            <a
              className="ui-badge"
              href="#voyage-preview"
              title="The comoving Alcubierre metric passes its SymPy symbolic check; the full pixel-by-pixel validation ladder has not run on this demo yet."
            >
              preview
            </a>
          </span>
          <div className="ui-row">
            <div className="ui-seg">
              {MODE_OPTIONS.map((m) => (
                <button key={m.id} type="button" aria-pressed={view.mode === m.id} onClick={() => setMode(m.id)}>
                  {m.id === 'warp-voyage' ? `Warp voyage (0 → ${peakText} c → 0)` : m.label}
                </button>
              ))}
            </div>
            {view.mode === 'warp-voyage' && (
              <span className="ui-field warp-voyage-speed-input">
                <label htmlFor={peakId}>Cruise speed</label>
                <input
                  id={peakId}
                  type="number"
                  inputMode="decimal"
                  min={WARP_PEAK_RANGE[0]}
                  max={WARP_PEAK_RANGE[1]}
                  step="any"
                  value={peakDraft ?? formatC(view.warpPeak)}
                  aria-label="Warp voyage cruise speed in c"
                  onFocus={() => setPeakDraft(formatC(view.warpPeak))}
                  onChange={(e) => {
                    setPeakDraft(e.target.value);
                    // A speed in range shows at once; the rest waits for the commit.
                    const typed = typedPeak(e.target.value);
                    if (typed !== undefined && typed >= WARP_PEAK_RANGE[0] && typed <= WARP_PEAK_RANGE[1]) {
                      steer((v) => clampView({ ...v, warpPeak: typed }));
                    }
                  }}
                  onBlur={() => {
                    commitPeak(peakDraft);
                    setPeakDraft(undefined);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      commitPeak(peakDraft);
                      (e.currentTarget as HTMLInputElement).blur();
                    }
                  }}
                />
                <span className="warp-unit" aria-hidden="true">
                  c
                </span>
              </span>
            )}
          </div>
          <p className="ui-note">{modeDescription}</p>
        </div>
      )}

      {/* The bubble's dials show their values, dimmed, while there is no bubble. */}
      <div className="ui-card" role="group" aria-labelledby={bubbleId}>
        <span className="ui-title" id={bubbleId}>
          Warp bubble
        </span>
        <div className="ui-dials warp-bubble-dials">
          <Dial
            label="Bubble radius"
            value={Number(view.radius.toFixed(1))}
            min={RADIUS_RANGE[0]}
            max={RADIUS_RANGE[1]}
            step={0.5}
            text={`${view.radius.toFixed(1)}`}
            widest="24.0"
            disabled={!hasBubble}
            onChange={(radius) => steer((v) => (isOutside ? withPassing(v, { radius }) : clampView({ ...v, radius })))}
          />
          <Dial
            label="Wall thickness"
            value={Number(view.wall.toFixed(1))}
            min={WALL_RANGE[0]}
            max={WALL_RANGE[1]}
            step={0.1}
            text={`${view.wall.toFixed(1)}`}
            widest="5.0"
            disabled={!hasBubble}
            onChange={(wall) => steer((v) => (isOutside ? withPassing(v, { wall }) : clampView({ ...v, wall })))}
          />
        </div>
      </div>

      <div className="ui-card" role="group" aria-labelledby={skyId}>
        <span className="ui-title" id={skyId}>
          What you see
        </span>
        <div className="ui-row">
          {toggle('doppler', <>Doppler shift &amp; beaming</>)}
          {toggle('galaxy', 'Spiral galaxy')}
          {!isOutside && toggle('starfield', '3D foreground stars')}
          {isOutside && toggle('ship', 'Ship')}
          {isOutside && toggle('trackLights', 'Lights along the track')}
          {isOutside && toggle('marks', 'Marks over the picture')}
        </div>
      </div>

      {/* The lens effects are no general relativity (docs/designs/warp-sim.md Premises 5–6). */}
      <div className="ui-card ui-wide" role="group" aria-labelledby={cameraId}>
        <span className="ui-title" id={cameraId}>
          Camera
        </span>
        <div className="ui-dials">
          {fov}
          <div className="ui-row">
            {toggle('hdr', `HDR output (${displayHdr ? 'HDR display' : 'SDR display'})`)}
          </div>
        </div>
        <div className="ui-row" role="group" aria-labelledby={opticsId}>
          <span className="ui-title" id={opticsId}>
            Camera optics (non-GR)
          </span>
          {toggle('bloom', <>Bloom &amp; diffraction spikes</>)}
          {toggle('autoExposure', 'Auto-exposure (eye adaptation)')}
          {toggle('vignette', 'Optical vignette')}
        </div>
      </div>
    </>
  );
}

export const voyage: CameraModel<VoyageView> = {
  roleDescription: 'warp bubble view',
  legend: VOYAGE_LEGEND,
  hint: 'Drag to look around · Space to play/pause',
  debugNote:
    'Every pixel here averages several light rays; the layer shows its first one. Glow and exposure are added after the rays are traced, so no layer shows them.',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly through the warp bubble in real time and look around 360°.',
  placeholder: PLACEHOLDER,
  settings: {
    // The UI swaps the two FOVs on a viewpoint change. Give each camera a
    // stable URL key so switching sides alone only adds viewpoint=outside.
    fields({ playing, outsideHeld, galaxyDistance, galaxyRadius, fovDeg, otherFovDeg, ...settings }) {
      const outside = settings.viewpoint === 'outside';
      return {
        ...settings,
        fovDeg: outside ? otherFovDeg : fovDeg,
        outsideFovDeg: outside ? fovDeg : otherFovDeg,
      };
    },
    choices: {
      viewpoint: ['cockpit', 'outside'],
      mode: ['warp-voyage', 'rocket-voyage', 'manual-warp', 'manual-rocket'],
    },
    restore(opening, { viewpoint, outsideFovDeg, ...settings }) {
      const cockpit = { ...opening, ...settings, otherFovDeg: Number(outsideFovDeg) };
      return setViewpoint(cockpit, viewpoint === 'outside' ? 'outside' : 'cockpit');
    },
    clamp: clampView,
  },
  fovRange: FOV_RANGE,
  viewOf: (file) => viewOfScene(file),
  sceneFor: (base, view, width, height) => sceneFor(base, view, width, height),
  // Outside, a drag that starts on the ship pulls it along its track, which
  // moves time; with Shift, or while the camera follows the ship, any drag
  // flies round it. Elsewhere the reader turns the camera, as in the cockpit.
  press(view, place, alt) {
    if (view.viewpoint !== 'outside') return view;
    const ship = shipInPicture(view);
    // Fractions of a 16:9 picture as half heights from its middle.
    const [x, y] = [((place.x - 0.5) * 2 * 16) / 9, (0.5 - place.y) * 2];
    // With neither the ship nor its mark drawn there is nothing to take hold of.
    const drawn = view.ship || view.marks;
    const onShip = drawn && ship !== undefined && Math.hypot(x - ship.x, y - ship.y) <= ship.reach;
    return alt || view.outsideFollow || onShip ? { ...view, outsideHeld: true } : view;
  },
  release: (view) => (view.outsideHeld ? { ...view, outsideHeld: false } : view),
  drag(view, dx, dy, alt, size) {
    const perPixel = view.fovDeg / Math.max(size.height, 1);
    if (view.viewpoint === 'outside') {
      const turn = 150 / Math.max(size.width, 1);
      if (alt || view.outsideFollow) return flyRound(view, dx * turn, dy * turn);
      if (view.outsideHeld) return dragShip(view, (2 * dx) / Math.max(size.height, 1));
    }
    return look(view, -dx * perPixel, dy * perPixel);
  },
  zoom(view, factor) {
    return view.viewpoint === 'outside' ? dolly(view, factor) : withFov(view, view.fovDeg * factor);
  },
  arrow(view, dx, dy, alt) {
    if (view.viewpoint === 'outside' && (alt || view.outsideFollow)) return flyRound(view, dx, dy);
    // Outside, a positive yaw turns right; in the cockpit, to port.
    return look(view, view.viewpoint === 'outside' ? dx : -dx, dy);
  },
  key(view, key) {
    if (key === ' ') return { ...view, playing: !view.playing };
    if (key === 'f' && view.viewpoint === 'outside') return setFollow(view, !view.outsideFollow);
    return undefined;
  },
  withFov: (view, fovDeg) => withFov(view, fovDeg),
  presets: (start, view) => presetsFor(start, view),
  openingNote: () =>
    'Inside the spaceship’s warp bubble heading toward the spiral galaxy: drag to look 360°, switch to Rear view for the superluminal horizon, or switch Viewpoint to Outside to stand beside its track, take hold of the ship and pull it through time.',
  readout: ({ view }) => {
    if (view.viewpoint === 'outside') {
      const t = outsideTelemetryOf(view);
      const yaw = Math.round(outsideLook(view).yawDeg);
      const aim =
        Math.abs(yaw) <= 5
          ? 'broadside'
          : yaw > 0
            ? `${yaw}° right`
            : `${-yaw}° left`;
      return (
        <span
          className="ui-keep warp-readout"
          data-keep={`180° right · v = 20.00 c · t = ${widest(passTimes(view))}`}
        >
          <span>
            {aim} · v = {t.speed.toFixed(2)} c · t = {fixed(t.time, 1)}
          </span>
        </span>
      );
    }
    const t = telemetryOf(view);
    const yaw = Math.round(view.yawDeg);
    const aim =
      Math.abs(yaw) <= 10
        ? 'forward'
        : Math.abs(yaw) >= 170
          ? 'rear'
          : yaw > 0
            ? `${yaw}° port`
            : `${-yaw}° starboard`;
    return (
      <span className="ui-keep warp-readout" data-keep="180° starboard · v = 100.00 c">
        <span>
          {aim} · v = {t.speed.toFixed(2)} c
        </span>
      </span>
    );
  },
  overlay: (view, moved) =>
    view.viewpoint === 'outside' ? (
      moved ? null : <OutsideMarks view={view} />
    ) : (
      <CockpitHud speed={flightState(view).speed} shift={hudShift(view)} />
    ),
  presetsLabel: 'Look',
  leadControls: (props) => <VoyageLead {...props} />,
  leadLegend: 'Playback, telemetry and where to look',
  sceneControls: (props) => <VoyagePanels {...props} />,
  sceneLegend: 'Warp flight controls and telemetry',
  diagnostics: ({ view, steer }) => (
    <Switch checked={view.gridSky} onChange={(gridSky) => steer((v) => ({ ...v, gridSky }))}>
      Numbered grid sky (10° cells, as in the validation figures)
    </Switch>
  ),
};
