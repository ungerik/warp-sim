// The outside view of the warp bubble beyond its picture (voyage.tsx): the
// marks over it (where the ship is seen, where it really is by now) and the
// map under it, seen from above, on which the light waves show why the two
// differ. Both read the one light trace of live/passing-light.ts; dragging the
// ship on the map moves time, dragging the camera its distance.

import { type PointerEvent, useId, useMemo, useRef } from 'react';

import type { ControlProps } from '../live/camera';
import { rayOfSight, rayPoint, type ShipLight, type ShipSight, shipSight } from '../live/passing-light';
import {
  clampView,
  dolly,
  inPicture,
  passingBubble,
  shipDirections,
  sideOf,
  timePerMapUnit,
  type VoyageView,
} from '../live/voyage';

/** A colour shift in words, for a reading beside its number. */
export function shiftWord(g: number): string {
  if (g > 1.03) return 'bluer';
  if (g < 0.97) return 'redder';
  return 'true colour';
}

/** g with two digits after the point, or none where only its size matters. */
export function shiftText(g: number): string {
  if (g >= 1000) return '>1000×';
  return g >= 10 ? `${g.toFixed(0)}×` : `${g.toFixed(2)}×`;
}

/** `value` with `digits` after the point, and never "-0". */
export function fixed(value: number, digits: number): string {
  return (Number(value.toFixed(digits)) + 0).toFixed(digits);
}

/** Half the picture's width at 16:9, in half heights: marks past it sit at the edge. */
const EDGE = 1.7;

function Mark({ at, name, children }: { at: { x: number; y: number }; name: string; children: React.ReactNode }) {
  const off = at.x > EDGE ? 'right' : at.x < -EDGE ? 'left' : undefined;
  return (
    <div
      className={`warp-mark warp-mark-${name}`}
      data-off={off}
      style={{ '--mark-x': at.x.toFixed(4), '--mark-y': at.y.toFixed(4) } as React.CSSProperties}
    >
      {children}
    </div>
  );
}

/** The marks over the outside picture. */
export function OutsideMarks({ view }: { view: VoyageView }) {
  if (!view.marks) return null;
  const { seen, now } = shipDirections(view);
  const { distance, light } = passingBubble(view);
  const sight = shipSight(light, distance, view.outsideTime);
  const seenAt = seen && inPicture(view, seen);
  // Behind the camera: at the edge on its side.
  const nowAt = inPicture(view, now) ?? { x: sideOf(view, now) * 9, y: 0 };
  return (
    <div className="warp-marks" aria-hidden="true">
      {sight && seenAt && (
        <Mark at={seenAt} name="seen">
          <i />
          <span>
            <b>Seen here</b>{' '}
            <small>
              by light {Math.round(sight.delay)} old, {shiftText(sight.shift)} {shiftWord(sight.shift)}
            </small>
          </span>
        </Mark>
      )}
      <Mark at={nowAt} name="now">
        <i />
        <span>
          <b>Really here now</b>
        </span>
      </Mark>
      {!sight && (
        <p className="warp-marks-note">
          {now[0] > 0 ? 'The ship has already passed. ' : ''}None of its light has arrived yet.
        </p>
      )}
    </div>
  );
}

/** Colours of the light waves by shift g, from far blue to far red, as an observer at rest sees them. */
const WAVE_BANDS = [
  { above: 1.6, name: 'far-blue' },
  { above: 1.12, name: 'blue' },
  { above: 0.88, name: 'true' },
  { above: 0.6, name: 'red' },
  { above: 0, name: 'far-red' },
] as const;

/** The map's extent in camera distances: half its width, above and below the track. */
const MAP_HALF_WIDTH = 2.4;
const MAP_ABOVE = 0.55;
const MAP_BELOW = 1.12;

/** The flashes sent out at even times, one path per colour. */
function waves(light: ShipLight, distance: number, time: number): { name: string; d: string }[] {
  const { speed } = light;
  const [w, up, down] = [MAP_HALF_WIDTH * distance, MAP_ABOVE * distance, MAP_BELOW * distance];
  const step = distance / 4;
  const paths = WAVE_BANDS.map(() => '');
  // Beside the map a wave is not drawn: it is no larger than its age, plus
  // what the bubble carried it.
  const oldest = 4 * distance;
  const bands = light.rays.map((r) => {
    const g = 1 / Math.max(1 - speed * r.nx, 1e-6);
    return WAVE_BANDS.findIndex((b) => g >= b.above);
  });
  const point = (x: number, y: number) => `${x.toFixed(1)} ${y.toFixed(1)}`;
  for (let sent = Math.floor(time / step) * step; time - sent < oldest; sent -= step) {
    const age = time - sent;
    let last: [number, number] | undefined;
    light.rays.forEach((ray, i) => {
      if (i % 3 !== 0 && i !== light.rays.length - 1) return;
      const [px, rho] = rayPoint(light, ray, age);
      const x = px + speed * time;
      if (last && (Math.abs(x) < w || Math.abs(last[0]) < w) && Math.min(rho, last[1]) < down) {
        const band = bands[i];
        paths[band] += `M${point(last[0], last[1])}L${point(x, rho)}`;
        if (Math.min(rho, last[1]) < up) paths[band] += `M${point(last[0], -last[1])}L${point(x, -rho)}`;
      }
      last = [x, rho];
    });
  }
  return WAVE_BANDS.map((b, i) => ({ name: b.name, d: paths[i] })).filter((p) => p.d);
}

/** The light now arriving, on its way from the ship to the camera, in the outside world's coordinates. */
function lightPath(light: ShipLight, distance: number, time: number, sight: ShipSight): string {
  const sent = time - sight.delay;
  const points = rayOfSight(light, distance, sight).map(
    ([age, x, rho]) => `${(x + light.speed * (sent + age)).toFixed(1)} ${rho.toFixed(1)}`,
  );
  points[points.length - 1] = `0 ${distance}`;
  return `M${points.join('L')}`;
}

/** The map: the plane through the track and the camera, the flight to the right as in the picture. */
export function PassingMap({ view, steer, tick }: Pick<ControlProps<VoyageView>, 'view' | 'steer' | 'tick'>) {
  const clip = `warp-map-${useId().replace(/[^a-zA-Z0-9_-]/g, '')}`;
  const { light, speed, distance } = passingBubble(view);
  const time = view.outsideTime;
  const sight = shipSight(light, distance, time);
  const shipX = speed * time;
  const [w, up, down] = [MAP_HALF_WIDTH * distance, MAP_ABOVE * distance, MAP_BELOW * distance];
  const drawn = useMemo(() => waves(light, distance, time), [light, distance, time]);
  const path = sight && lightPath(light, distance, time, sight);
  const sentX = sight && speed * (time - sight.delay);
  const unit = distance / 40;
  // The ship's place on the map: at the edge once it is past it.
  const atX = Math.max(Math.min(shipX, w - 6 * unit), -w + 6 * unit);
  const off = atX !== shipX;

  /** What the pointer moves, and the place and time where it took hold of it. */
  const hold = useRef<{ what: 'ship' | 'camera'; x: number; clientY: number; time: number; scale: number } | undefined>(undefined);
  const place = (e: PointerEvent<SVGSVGElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    const scale = (2 * w) / Math.max(box.width, 1);
    return { x: (e.clientX - box.left) * scale - w, y: (e.clientY - box.top) * scale - up, scale };
  };
  const onDown = (e: PointerEvent<SVGSVGElement>) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    const { x, y, scale } = place(e);
    const camera = Math.hypot(x, y - distance) < 9 * unit;
    // The ship is taken where it is. Where it can, it comes to the pointer
    // from elsewhere: at once, or from beyond the map as the pull begins.
    const { followsPointer } = timePerMapUnit(view, w);
    const onShip = Math.hypot(x - atX, y) < view.radius + 3 * unit;
    const comes = !camera && followsPointer && !onShip;
    hold.current = {
      what: camera ? 'camera' : 'ship',
      x,
      clientY: e.clientY,
      time: followsPointer && (off || !onShip) ? x / speed : time,
      scale,
    };
    tick((v) => ({ ...v, outsideHeld: true }));
    if (comes) steer((v) => clampView({ ...v, outsideTime: x / speed }));
  };
  const onMove = (e: PointerEvent<SVGSVGElement>) => {
    const held = hold.current;
    if (!held) return;
    if (held.what === 'ship') {
      const { x } = place(e);
      steer((v) => clampView({ ...v, outsideTime: held.time + (x - held.x) * timePerMapUnit(v, w).rate }));
    } else {
      // The map scales with the distance: each step counts from where it is.
      // (Not by movementY, whose unit differs between browsers.)
      const down = (e.clientY - held.clientY) * held.scale;
      held.clientY = e.clientY;
      steer((v) => {
        const by = 1 + down / passingBubble(v).distance;
        return by > 0 ? dolly(v, by) : v;
      });
    }
  };
  const onUp = () => {
    if (!hold.current) return;
    hold.current = undefined;
    tick((v) => ({ ...v, outsideHeld: false }));
  };

  const lights = [];
  for (let x = -Math.floor(w / (2 * view.radius)) * 2 * view.radius; x <= w; x += 2 * view.radius) lights.push(x);
  return (
    <figure className="warp-map">
      <svg
        viewBox={`${-w} ${-up} ${2 * w} ${up + down}`}
        role="img"
        aria-label={`Map from above. The ship is at ${fixed(shipX, 0)} along the track; ${
          sentX === undefined ? 'none of its light has reached the camera yet' : `the camera sees it at ${fixed(sentX, 0)}`
        }.`}
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
        onPointerCancel={onUp}
        onLostPointerCapture={onUp}
      >
        <clipPath id={clip}>
          <rect x={-w} y={-up} width={2 * w} height={up + down} />
        </clipPath>
        <g clipPath={`url(#${clip})`} strokeWidth={0.5 * unit}>
          <path className="warp-map-track" d={`M${-w} 0H${w}`} />
          {view.trackLights && lights.map((x) => <circle key={x} className="warp-map-light" cx={x} cy={0} r={0.6 * unit} />)}
          {drawn.map((p) => (
            <path key={p.name} className="warp-map-wave" data-shift={p.name} d={p.d} />
          ))}
          {!off && <circle className="warp-map-bubble" cx={shipX} cy={0} r={view.radius} />}
          {path && <path className="warp-map-ray" d={path} strokeWidth={0.9 * unit} />}
          {sentX !== undefined && (
            <g className="warp-map-seen" fontSize={4.4 * unit}>
              <path d={`M${sentX - 3 * unit} ${-1.6 * unit}L${sentX + 3.4 * unit} 0L${sentX - 3 * unit} ${1.6 * unit}Z`} />
              <text x={sentX} y={-3.6 * unit} textAnchor="middle">
                where you see it
              </text>
            </g>
          )}
          <g className="warp-map-ship" fontSize={4.4 * unit}>
            <path
              d={
                off
                  ? `M${atX - Math.sign(shipX) * 3 * unit} ${-3 * unit}L${atX + Math.sign(shipX) * 3 * unit} 0L${atX - Math.sign(shipX) * 3 * unit} ${3 * unit}`
                  : `M${atX - 3 * unit} ${-1.6 * unit}L${atX + 3.4 * unit} 0L${atX - 3 * unit} ${1.6 * unit}Z`
              }
              data-off={off || undefined}
            />
            <text
              x={off ? atX + (shipX > 0 ? 4 : -4) * unit : atX}
              y={(off ? 8 : Math.min(view.radius / unit + 5, 30)) * unit}
              textAnchor={off ? (shipX > 0 ? 'end' : 'start') : 'middle'}
            >
              {off ? `ship now, at ${shipX.toFixed(0)}` : 'ship now'}
            </text>
          </g>
          <g className="warp-map-camera" fontSize={4.4 * unit}>
            <circle cx={0} cy={distance} r={1.9 * unit} />
            <text x={4 * unit} y={distance + 1.6 * unit}>
              you
            </text>
          </g>
        </g>
      </svg>
      <figcaption className="ui-note">
        The same moment from above. Rings are flashes the ship sent out at even times, in the colour you
        would see them; the bright line is the light reaching you now. Drag the ship through time, or
        yourself nearer to its track.
      </figcaption>
    </figure>
  );
}
