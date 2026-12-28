// The drawings of the hole-to-wormhole page: the tunnel as a surface with
// the light rays or the river of space on it (TunnelMap), and the strip of
// flashes sent and seen (FlashStrip). The river's own figure is
// river-figure.tsx. Everything drawn is a pure function of what it is given,
// computed in live/black-bounce.ts.

import { useEffect, useRef } from 'react';

import {
  beaconAt,
  type Experiment,
  type Flash,
  flashAt,
  horizonAt,
  lightRingRadius,
  type Origin,
  riverSpeed,
  sightAngle,
  sphere,
  type TracedRay,
  traceRay,
} from '../live/black-bounce';
import {
  angleAt,
  type BounceView,
  CAMERA_RHO,
  experimentFor,
} from '../live/hole-to-wormhole';
import { clamp } from '../live/math';

export const COLOURS = {
  near: '#7fb2ff',
  far: '#ff9f55',
  none: '#c3c8d6',
  circling: '#8a8f9c',
  horizon: '#ff5364',
  ring: '#ffd84a',
  throat: '#ffffff',
  beacon: '#ffe27a',
} as const;

const FONT = '600 11.5px system-ui, sans-serif';

/** A canvas that fills its box and calls `paint` in CSS pixels whenever it or its box changes. */
export function Drawing({
  paint,
  label,
  className,
}: {
  paint: (g: CanvasRenderingContext2D, width: number, height: number) => void;
  /** Its text alternative; decoration beside words that say the same when absent. */
  label?: string;
  className: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef(paint);
  latest.current = paint;
  const draw = useRef(() => {
    const element = canvas.current;
    const g = element?.getContext?.('2d');
    if (!element || !g) return;
    const { clientWidth: width, clientHeight: height } = element;
    if (width === 0 || height === 0) return;
    const scale = Math.min(globalThis.devicePixelRatio || 1, 2);
    const [w, h] = [Math.round(width * scale), Math.round(height * scale)];
    if (element.width !== w || element.height !== h) {
      element.width = w;
      element.height = h;
    }
    g.setTransform(scale, 0, 0, scale, 0, 0);
    g.clearRect(0, 0, width, height);
    latest.current(g, width, height);
  });
  useEffect(() => draw.current());
  useEffect(() => {
    if (!canvas.current || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => draw.current());
    observer.observe(canvas.current);
    return () => observer.disconnect();
  }, []);
  return (
    <canvas
      ref={canvas}
      className={className}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    />
  );
}

/** A label with a dark halo, so it reads over lines. */
export function write(g: CanvasRenderingContext2D, text: string, x: number, y: number, colour: string, align: CanvasTextAlign = 'left') {
  g.font = FONT;
  g.textAlign = align;
  g.textBaseline = 'middle';
  g.lineJoin = 'round';
  g.lineWidth = 4;
  g.strokeStyle = 'rgba(3, 5, 10, 0.9)';
  g.strokeText(text, x, y);
  g.fillStyle = colour;
  g.fillText(text, x, y);
}

/** The colour of the beacon's light received at `shift` times its frequency. */
export const tint = (shift: number) =>
  shift >= 1
    ? `hsl(52 100% ${Math.min(94, 72 + 8 * (shift - 1))}%)`
    : `hsl(${(52 * Math.max(shift, 0)).toFixed(1)} 100% ${(38 + 34 * Math.max(shift, 0)).toFixed(1)}%)`;

/** A flash on its way: the colour it will arrive with, or grey if it never will. */
export const flashColour = (flash: Flash) => (flash.seen === undefined ? COLOURS.circling : tint(flash.shift));

// ---- The river's grains ----

/** The rows a grain passes, evenly spaced in the river's time. */
interface Stream {
  /** l at every `step` of time. */
  l: Float64Array;
  step: number;
}

const streams = new Map<string, Stream>();

/** The way of a grain of the river from `reach` before the throat to as far beyond it (or the singularity). */
export function streamOf(a: number, reach: number): Stream {
  const key = `${a}/${reach}`;
  let stream = streams.get(key);
  if (!stream) {
    const step = 0.05;
    const l: number[] = [];
    const last = a < 1e-6 ? 0.05 : -reach;
    for (let at = reach; at > last && l.length < 4000; ) {
      l.push(at);
      const half = at - 0.5 * step * riverSpeed(at, a);
      at -= step * riverSpeed(a < 1e-6 ? Math.max(half, 0.02) : half, a);
    }
    stream = { l: Float64Array.from(l), step };
    if (streams.size >= 6) streams.delete(streams.keys().next().value as string);
    streams.set(key, stream);
  }
  return stream;
}

/** Evenly scattered numbers in [0, 1) without a pattern to the eye (the golden ratio's multiples). */
export const scattered = (i: number, seed: number) => (i * 0.6180339887 + seed) % 1;

/** Where the `i`th grain of `count` is at `time`. */
export function grainAt({ l, step }: Stream, i: number, count: number, time: number): number {
  const s = ((i + 0.5) / count + time / (l.length * step)) % 1;
  return l[Math.floor(s * l.length)];
}

// ---- The map ----

/** The surface is drawn out to where the circumference is 2π times this. */
const REACH = 10;
/** The rays go on beyond it, off the map towards the camera and the stars. */
const RAY_REACH = 24;
const TURN = 0.42;
const SLANT = 0.36;

/** The rays drawn, those of them that lie in the picture, by how far from the centre they are aimed. */
const AIMS = [0.6, 1.8, 3, 4.1, 4.9, 5.5, 6.4, 7.5, 8.8].flatMap((b) => [-b, b]);

const fans = new Map<number, (TracedRay & { angle: number })[]>();

function fanFor(a: number) {
  let fan = fans.get(a);
  if (!fan) {
    fan = AIMS.map((b) => {
      const angle = sightAngle(b, CAMERA_RHO);
      return { ...traceRay(a, CAMERA_RHO, angle, RAY_REACH), angle };
    });
    if (fans.size >= 8) fans.delete(fans.keys().next().value as number);
    fans.set(a, fan);
  }
  return fan;
}

/** The height of the surface at l, so that lengths along it are true: ∫ √(1 − (dρ/dl)²) dl. */
const rise = (l: number, a: number) => (a > 1e-6 ? a * Math.asinh(l / a) : 0);

function paintMap(g: CanvasRenderingContext2D, width: number, height: number, view: BounceView, picked: TracedRay | undefined) {
  const a = view.throat;
  const scale = Math.min(width / (2 * REACH + 1.5), height / 17.5);
  const [cx, cy] = [width * 0.52, height * (a > 0 ? 0.5 : 0.46)];
  const horizon = horizonAt(a);
  const hasFar = a > 0;
  // The camera is off the map to the left; the picture's right is towards the reader.
  const at = (l: number, phi: number): [number, number] => {
    const rho = sphere(l, a);
    const [x, y] = [-rho * Math.cos(phi), rho * Math.sin(phi)];
    const right = x * Math.cos(TURN) + y * Math.sin(TURN);
    const front = -x * Math.sin(TURN) + y * Math.cos(TURN);
    return [cx + scale * right, cy + scale * (front * Math.sin(SLANT) - rise(l, a) * Math.cos(SLANT))];
  };
  const line = (points: readonly (readonly [number, number])[], colour: string, lineWidth: number, alpha = 1, dash: number[] = []) => {
    g.beginPath();
    points.forEach(([l, phi], i) => {
      const [x, y] = at(l, phi);
      if (i === 0) g.moveTo(x, y);
      else g.lineTo(x, y);
    });
    g.strokeStyle = colour;
    g.lineWidth = lineWidth;
    g.globalAlpha = alpha;
    g.setLineDash(dash);
    g.stroke();
    g.setLineDash([]);
    g.globalAlpha = 1;
  };
  const place = (rho: number, side: number) => side * Math.sqrt(Math.max(rho * rho - a * a, 0));
  const circle = (rho: number, side: number, colour: string, lineWidth: number, alpha = 1, dash: number[] = []) => {
    if (rho < a) return;
    const l = place(rho, side);
    line(Array.from({ length: 97 }, (_, i) => [l, (i / 96) * 2 * Math.PI] as const), colour, lineWidth, alpha, dash);
  };
  g.lineCap = 'round';
  g.lineJoin = 'round';

  const edge = Math.sqrt(REACH * REACH - a * a);
  for (const side of hasFar ? [-1, 1] : [1]) {
    const colour = side > 0 ? COLOURS.near : COLOURS.far;
    const fast = (rho: number) => horizon !== undefined && rho < 2;
    for (let rho = 1; rho <= REACH; rho += rho < 4 ? 0.5 : 1) {
      circle(rho, side, fast(rho) ? COLOURS.horizon : colour, 1, fast(rho) ? 0.55 : 0.26);
    }
    for (let k = 0; k < 24; k++) {
      const phi = (k / 24) * 2 * Math.PI;
      const inner = horizon ?? 0;
      const spoke = (from: number, to: number) =>
        Array.from({ length: 41 }, (_, i) => [side * (from + (to - from) * (i / 40) ** 2), phi] as const);
      line(spoke(inner, edge), colour, 1, 0.18);
      if (inner > 0) line(spoke(0, inner), COLOURS.horizon, 1, 0.45);
    }
  }

  const beacon = view.mode === 'beacon';
  if (beacon) {
    const stream = streamOf(a, edge);
    const count = 520;
    for (let i = 0; i < count; i++) {
      const l = grainAt(stream, i, count, view.time);
      const speed = riverSpeed(l, a);
      const phi = scattered(i, 0.37) * 2 * Math.PI;
      const tail = l + 0.32 * Math.min(speed, 2);
      line([[l, phi], [tail, phi]], speed > 1 ? COLOURS.horizon : '#b9d0ff', 1.5, speed > 1 ? 0.9 : 0.2 + 0.6 * speed);
    }
  } else {
    // Of the picture's middle row, from its left edge to its right one.
    const [left, right] = [0, 1].map((x) => angleAt(view, { x, y: 0.5 }));
    for (const ray of fanFor(a)) {
      if (ray.angle < left || ray.angle > right) continue;
      line(ray.points, COLOURS[ray.origin], 1.5, picked ? 0.35 : ray.origin === 'none' ? 0.6 : 0.85);
    }
  }

  // The rings that matter, and their names.
  for (const side of hasFar ? [-1, 1] : [1]) {
    if (horizon !== undefined) circle(2, side, COLOURS.horizon, 2.5);
    if (a < 3) circle(3, side, COLOURS.ring, 1.75, 1, [6, 5]);
  }
  const wide = a >= 3;
  if (hasFar) circle(a, 1, wide ? COLOURS.ring : COLOURS.throat, 2.25, 1, wide ? [6, 5] : []);
  const name = (rho: number, text: string, colour: string, left: boolean) => {
    // The ring's leftmost or rightmost point.
    const [x, y] = at(place(rho, 1), left ? -TURN : Math.PI - TURN);
    write(g, text, x + (left ? -9 : 9), y, colour, left ? 'right' : 'left');
  };
  if (a < 3) name(3, 'light ring', COLOURS.ring, false);
  if (horizon !== undefined && a < 2) name(2, 'horizon', COLOURS.horizon, true);
  if (hasFar) name(a, wide ? 'throat = light ring' : a === 2 ? 'throat = horizon' : 'throat', wide ? COLOURS.ring : COLOURS.throat, a === 2);
  else {
    const [x, y] = at(0, 0);
    g.fillStyle = COLOURS.throat;
    g.beginPath();
    g.arc(x, y, 3, 0, 7);
    g.fill();
    write(g, 'singularity', x + 2, y + 15, COLOURS.throat, 'center');
  }

  if (beacon) paintBeacon(g, at, experimentFor(a), view.time);
  // Where the rays and the flashes run to: the camera, off the map.
  const [, toCamera] = at(place(1.25 * REACH, 1), 0);
  write(g, '\u2190 to the camera', 0.12 * width, toCamera - (beacon ? 1.6 : 2.9) * scale, '#c3c8d6');
  if (picked) {
    line(picked.points, '#000', 6, 0.55);
    line(picked.points, picked.origin === 'none' ? '#fff' : COLOURS[picked.origin], 3);
    if (picked.origin === 'none') {
      const [x, y] = at(...picked.points[picked.points.length - 1]);
      g.strokeStyle = '#fff';
      g.lineWidth = 2.5;
      g.beginPath();
      for (const s of [-1, 1]) {
        g.moveTo(x - 5, y - 5 * s);
        g.lineTo(x + 5, y + 5 * s);
      }
      g.stroke();
    }
  }
  write(g, 'our side', width - 10, 16, COLOURS.near, 'right');
  if (hasFar) write(g, 'far side', width - 10, height - 16, COLOURS.far, 'right');
}

function paintBeacon(g: CanvasRenderingContext2D, at: (l: number, phi: number) => [number, number], run: Experiment, time: number) {
  for (const flash of run.flashes) {
    if (flash.sent > time) break;
    const place = flashAt(run, flash, time, CAMERA_RHO);
    if (!place || place[0] < -REACH) continue;
    g.beginPath();
    for (let i = -6; i <= 6; i++) {
      const [x, y] = at(place[0], place[1] + i * 0.04);
      if (i === -6) g.moveTo(x, y);
      else g.lineTo(x, y);
    }
    g.strokeStyle = flashColour(flash);
    g.lineWidth = 3;
    g.stroke();
  }
  const [x, y] = at(beaconAt(run, time), run.lean);
  g.fillStyle = COLOURS.beacon;
  g.strokeStyle = '#000';
  g.lineWidth = 1.5;
  g.beginPath();
  g.arc(x, y, 5.5, 0, 7);
  g.fill();
  g.stroke();
  write(g, 'beacon', x + 10, y + 11, COLOURS.beacon);
}

/** The ray of the pixel the reader points at. */
export function pickedRay(view: BounceView): TracedRay | undefined {
  if (view.mode !== 'follow' || !view.pick) return undefined;
  return traceRay(view.throat, CAMERA_RHO, angleAt(view, view.pick), RAY_REACH);
}

const ORIGINS: Record<Origin, string> = {
  near: 'This pixel’s light comes from our own sky, bent on its way past.',
  far: 'This pixel’s light comes from the far side’s sky, through the throat.',
  none: 'This pixel is dark. Followed backwards its ray ends on the horizon, and no light climbs out of there.',
  circling: 'This pixel lies on the edge: its ray circles the light ring again and again.',
};

/** What the map says about the pixel pointed at, or about all of them. */
export function lightStory(view: BounceView): string {
  const ray = pickedRay(view);
  if (ray) return ORIGINS[ray.origin];
  if (horizonAt(view.throat) !== undefined) {
    return 'The rays that reach the camera, followed backwards from the left: blue ones come from our sky, grey ones end on the horizon and bring no light. Point at the picture, or drag on it, to follow one.';
  }
  return 'The rays that reach the camera, followed backwards from the left: blue ones come from our sky, orange ones from the far side, through the throat. Point at the picture, or drag on it, to follow one.';
}

/** The tunnel as a surface, with the rays of the picture's middle row, or the river and the beacon. */
export function TunnelMap({ view, className, described }: { view: BounceView; className: string; described?: boolean }) {
  const a = view.throat;
  const what = view.mode === 'beacon' ? 'the river of space and the beacon in it' : 'the light rays that reach the camera';
  const horizon = horizonAt(a) !== undefined ? 'a horizon, ' : '';
  return (
    <Drawing
      className={className}
      label={
        described
          ? `The space around the hole drawn as a surface, with ${what}: ${horizon}a ring where light circles at radius ${lightRingRadius(a).toFixed(2)} m${a > 0 ? `, and a throat of radius ${a.toFixed(2)} m that leads to the far side` : ', and the singularity in the middle'}.`
          : undefined
      }
      paint={(g, width, height) => paintMap(g, width, height, view, pickedRay(view))}
    />
  );
}

// ---- Flashes sent and seen ----

/** Two rows of ticks over time: the flashes the beacon sent, and those that have reached the camera. */
export function FlashStrip({ run, time }: { run: Experiment; time: number }) {
  const sent = run.flashes.filter((f) => f.sent <= time);
  const seen = run.flashes.filter((f) => f.seen !== undefined && f.seen <= time);
  const x = (t: number) => `${((100 * clamp(t, 0, run.duration)) / run.duration).toFixed(2)}%`;
  const row = (y: number, ticks: { at: number; colour: string }[]) => (
    <>
      <rect x="0" y={y} width="100%" height="16" rx="3" className="warp-bounce-strip-row" />
      {ticks.map((t, i) => (
        <rect key={i} x={x(t.at)} y={y + 2} width="2.5" height="12" fill={t.colour} />
      ))}
    </>
  );
  return (
    <div className="warp-bounce-strip">
      <span>
        Flashes sent <strong className="ui-keep" data-keep="88"><span>{sent.length}</span></strong>
      </span>
      <span>
        Flashes seen <strong className="ui-keep" data-keep="88"><span>{seen.length}</span></strong>
      </span>
      <svg aria-hidden="true">
        {row(0, sent.map((f) => ({ at: f.sent, colour: COLOURS.beacon })))}
        {row(22, seen.map((f) => ({ at: f.seen!, colour: tint(f.shift) })))}
        <line x1={x(time)} x2={x(time)} y1="0" y2="38" className="warp-bounce-strip-now" />
      </svg>
    </div>
  );
}
