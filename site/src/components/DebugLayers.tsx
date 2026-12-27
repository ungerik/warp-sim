// The live figures' debug controls in the fold under a figure: the layers
// (debug.ts) with the legend over the picture while one is shown, and the
// light rays the reader clicks (ray-view.ts, RayLines.tsx).

import { useId } from 'react';

import {
  css,
  DEBUG_LAYERS,
  DEBUG_RAMP,
  DEBUG_SCALES,
  type DebugLayer,
  ENDINGS,
  scaleTicks,
} from '../live/debug';
import { endingOf, type RayLine } from '../live/ray-view';
import { colourOf } from './RayLines';
import { Dial, Switch } from './widgets';

export function DebugLayerControls({
  layer,
  opacity,
  note,
  onLayer,
  onOpacity,
}: {
  layer: DebugLayer;
  /** How far the layer covers the picture, 0 to 1. */
  opacity: number;
  /** What the layers do not say about this scene (`CameraModel.debugNote`). */
  note?: string;
  onLayer: (layer: DebugLayer) => void;
  onOpacity: (opacity: number) => void;
}) {
  const label = useId();
  const percent = Math.round(opacity * 100);
  return (
    <>
      <div className="ui-row">
        <span className="ui-title" id={label}>
          Colour the picture by its light rays
        </span>
        <div className="ui-seg" role="group" aria-labelledby={label}>
          {DEBUG_LAYERS.map((choice) => (
            <button
              key={choice.layer}
              type="button"
              aria-pressed={layer === choice.layer}
              onClick={() => onLayer(choice.layer)}
            >
              {choice.name}
            </button>
          ))}
        </div>
      </div>
      {layer !== 'picture' && (
        <>
          <Dial
            label="Colours over the picture"
            value={percent}
            min={0}
            max={100}
            step={1}
            text={`${percent} %`}
            widest="100 %"
            onChange={(value) => onOpacity(value / 100)}
          />
          <p className="ui-note warp-debug-note">
            {DEBUG_LAYERS.find((choice) => choice.layer === layer)?.note} {note}
          </p>
          {layer === 'ending' && (
            <ul className="ui-note warp-debug-list">
              {ENDINGS.filter((ending) => ending.failed).map((ending) => (
                <li key={ending.name}>
                  <Swatch colour={css(ending.colour)} />
                  given up: {ending.name}
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </>
  );
}

const Swatch = ({ colour }: { colour: string }) => (
  <span className="warp-debug-swatch" style={{ background: colour }} />
);

/** The switch for drawing the clicked pixels' light rays, and the list of those drawn. */
export function RayControls({
  on,
  rays,
  onSwitch,
  onClear,
}: {
  on: boolean;
  rays: readonly RayLine[];
  onSwitch: (on: boolean) => void;
  onClear: () => void;
}) {
  return (
    <>
      <div className="ui-row">
        <Switch checked={on} onChange={onSwitch}>
          Click the picture to draw light rays
        </Switch>
        {on && (
          <button type="button" className="ui-btn" disabled={rays.length === 0} onClick={onClear}>
            Clear the rays
          </button>
        )}
      </div>
      {on && (
        <p className="ui-note warp-debug-note">
          {rays.length === 0
            ? 'Click one or more places in the picture, then drag: the camera turns around the place the last ray came from (its bend, for one from the sky) and shows the rays from the side. Without a mouse, Enter draws the ray in the middle of the picture.'
            : 'Drag to turn around the place the last ray came from, scroll to come closer, Shift-drag to move sideways; the arrow keys, + and − and Shift with the arrows do the same. A dot marks each step of the calculation. A moving scene is paused when a ray is drawn, as rays hold for one moment only: clear them, then press Play to go on. The lines are drawn as if you saw them through flat space, so close to a black hole they and the picture do not quite meet.'}
        </p>
      )}
      {on && (
        <ul className="ui-note warp-debug-list" aria-live="polite" aria-label="Light rays drawn">
          {rays.map((ray, index) => (
            <li key={index}>
              <Swatch colour={colourOf(index)} />
              {endingOf(ray)?.name ?? 'unfinished'}, {ray.steps.length - 1}{' '}
              {ray.steps.length === 2 ? 'step' : 'steps'}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** What the colours mean, over the picture's lower left corner; it takes no pointer. */
export function DebugLegend({ layer }: { layer: DebugLayer }) {
  const title = DEBUG_LAYERS.find((choice) => choice.layer === layer)?.title;
  const scale = DEBUG_SCALES[layer];
  return (
    <div className="warp-debug-legend" data-layer={layer}>
      <div>{title}</div>
      {scale ? (
        <>
          <div
            className="warp-debug-ramp"
            style={{ background: `linear-gradient(to right, ${DEBUG_RAMP.map(css).join(', ')})` }}
          />
          <div className="warp-debug-ticks">
            {scaleTicks(scale).map((tick, i, ticks) => (
              <span key={tick}>
                {i === 0 ? '≤ ' : i === ticks.length - 1 ? '≥ ' : ''}
                {tick}
              </span>
            ))}
          </div>
        </>
      ) : (
        <ul>
          {ENDINGS.filter((ending) => !ending.failed).map((ending) => (
            <li key={ending.name}>
              <Swatch colour={css(ending.colour)} />
              {ending.name}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
