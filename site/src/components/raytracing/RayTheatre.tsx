// The first figure of how-it-works.html: the camera, its picture and the rays
// of every fourth pixel, seen from outside, all advancing one step at a time.

import { type KeyboardEvent, type PointerEvent, useCallback, useMemo, useRef } from 'react';

import { useSetting } from '../../settings';

import { clamp, type Vec3 } from '../../live/math';
import {
  COLUMNS,
  FATES,
  LONGEST,
  SHORTEST,
  type Eye,
  type Overview,
  PATH_EVERY,
  type Piece,
  pieces,
  projector,
  ramp,
  type RayPoint,
  type RaySceneId,
  type RaySteps,
  rgb,
  ROWS,
  SKY,
  lengthShare,
} from '../../live/rays';
import { Choice, type Draw, PlayRow, Stage, useClock, useEye } from './stage';

/** How far out rays are drawn, in M: beyond it they run almost straight. */
const REACH = 26;
/** How far before the camera its picture hangs. */
const PLANE = 5;
/** Shades of the step-length ramp a frame draws, each in one stroke. */
const SHADES = 14;
/** Seconds a run takes, whatever its longest ray needs. */
const RUN = 14;

const START: Eye = { yaw: -0.42, pitch: 0.4, distance: 41, target: [0, -4.5, -1.6] };

export type Layer = 'picture' | 'steps' | 'ending';

const LAYERS: readonly { id: Layer; label: string }[] = [
  { id: 'picture', label: 'Colour' },
  { id: 'steps', label: 'Steps taken' },
  { id: 'ending', label: 'How it ended' },
];

/** Every pixel's colour in a layer once its ray has ended, for a canvas. */
function pixelColours(overview: Overview, layer: Layer): string[] {
  if (layer === 'picture') return overview.colours.map((c) => rgb(c));
  if (layer === 'ending') return overview.classes.map((code) => rgb(code === SKY ? [86, 148, 230] : [236, 110, 60]));
  // Many steps bright, few dim, on a log scale up to the picture's most.
  const most = overview.steps.reduce((a, b) => Math.max(a, b), 2);
  return overview.steps.map((n) => rgb(ramp(1 - Math.log(Math.max(n, 1)) / Math.log(most))));
}

export interface Pixel {
  column: number;
  row: number;
}

export function RayTheatre({
  scene,
  overview,
  pixel,
  ray,
  onPixel,
}: {
  scene: RaySceneId;
  overview: Overview | null;
  pixel: Pixel;
  /** The chosen pixel's ray. */
  ray: RaySteps | null;
  onPixel: (pixel: Pixel) => void;
}) {
  const ready = overview !== null;
  const [layer, setLayer] = useSetting<Layer>('layer', 'picture', ['picture', 'steps', 'ending']);
  const [eye, setEye] = useEye('theatre', START, -1.4, 1.4);
  const drag = useRef<{ id: number; x: number; y: number; eye: Eye } | null>(null);

  // The steps of a drawn ray inside the figure: what the clock runs over.
  const paths = useMemo(
    () => (overview ? overview.paths.map((p) => pieces(p.points as RayPoint[], REACH)) : []),
    [overview],
  );
  const chosen = useMemo(() => (ray ? pieces(ray.points, REACH) : []), [ray]);
  const most = useMemo(() => (overview ? overview.steps.reduce((a, b) => Math.max(a, b), 1) : 1), [overview]);
  // Once a layer, not once a frame: the figure draws every pixel twice a frame.
  const colours = useMemo(() => (overview ? pixelColours(overview, layer) : []), [overview, layer]);
  // Flat space is one step: it takes a moment all the same.
  const clock = useClock('theatre.time', most, Math.max(most / RUN, 0.6), ready);
  const time = clock.time;

  const drawScene = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#070a14';
      ctx.fillRect(0, 0, w, h);
      if (!overview) return;
      // A narrow figure steps back to keep the camera and the hole in view.
      const back = Math.max(1, 1.7 / (w / h));
      const { place, ball } = projector({ ...eye, distance: eye.distance * back }, w, h);
      const { spacetime, view } = overview;
      const centre = place([0, 0, 0]);

      // Rays behind the hole first, then the hole, then the rays before it.
      const strokes = (front: boolean) => {
        const lines: Path2D[] = Array.from({ length: SHADES }, () => new Path2D());
        const dots: Path2D[] = Array.from({ length: SHADES }, () => new Path2D());
        const add = (path: readonly Piece[]) => {
          for (const piece of path) {
            const share = time - (piece.step - 1);
            if (share <= 0) break;
            const shade = Math.round(lengthShare(piece.length) * (SHADES - 1));
            const n = piece.points.length - 1;
            const upTo = Math.min(share, 1) * n;
            const start = place(piece.points[0]);
            if (start.depth <= centre.depth !== front) continue;
            lines[shade].moveTo(start.x, start.y);
            for (let k = 1; k <= Math.ceil(upTo); k++) {
              const p = piece.points[k];
              const q = piece.points[k - 1];
              const t = Math.min(upTo - (k - 1), 1);
              const at = place([0, 1, 2].map((c) => q[c] + (p[c] - q[c]) * t) as Vec3);
              lines[shade].lineTo(at.x, at.y);
            }
            const r = 2;
            dots[shade].rect(start.x - r / 2, start.y - r / 2, r, r);
          }
        };
        paths.forEach(add);
        ctx.lineWidth = 1;
        for (let s = SHADES - 1; s >= 0; s--) {
          const colour = ramp(s / (SHADES - 1));
          ctx.strokeStyle = rgb(colour, 0.42 - 0.12 * (s / SHADES));
          ctx.stroke(lines[s]);
          ctx.fillStyle = rgb(colour, 0.95);
          ctx.fill(dots[s]);
        }
      };

      ctx.lineCap = 'round';
      strokes(false);
      if (spacetime.kind === 'black_hole') {
        const hole = ball([0, 0, 0], spacetime.horizon);
        ctx.beginPath();
        ctx.arc(hole.x, hole.y, hole.r, 0, 2 * Math.PI);
        ctx.fillStyle = '#000';
        ctx.fill();
        ctx.strokeStyle = 'rgba(255,255,255,0.55)';
        ctx.stroke();
        const orbit = ball([0, 0, 0], spacetime.photon_orbit);
        ring(ctx, orbit, 'rgba(255,255,255,0.4)', [4, 5]);
        tag(ctx, 'event horizon', hole.x, hole.y + hole.r + 26);
      } else if (spacetime.kind === 'bubble') {
        const { centre: c, radius, shell, support } = spacetime;
        const outer = ball(c, radius + shell);
        const inner = ball(c, radius - shell);
        ctx.beginPath();
        ctx.arc(outer.x, outer.y, outer.r, 0, 2 * Math.PI);
        ctx.arc(inner.x, inner.y, inner.r, 0, 2 * Math.PI, true);
        ctx.fillStyle = 'rgba(253,176,54,0.07)';
        ctx.fill();
        ring(ctx, ball(c, radius), 'rgba(255,255,255,0.5)');
        ring(ctx, ball(c, support), 'rgba(140,175,255,0.6)', [4, 5]);
        tag(ctx, 'bubble wall', outer.x, outer.y - ball(c, radius).r + 14);
        tag(ctx, 'exactly flat outside', outer.x, outer.y - ball(c, support).r - 7);
      }
      strokes(true);

      // The chosen pixel's ray, over the others.
      if (chosen.length > 0) {
        ctx.strokeStyle = '#fff';
        ctx.fillStyle = '#fff';
        ctx.lineWidth = 2;
        for (const piece of chosen) {
          const share = Math.min(time - (piece.step - 1), 1);
          if (share <= 0) break;
          ctx.beginPath();
          const upTo = Math.ceil(share * (piece.points.length - 1));
          for (let k = 0; k <= upTo; k++) {
            const p = place(piece.points[k]);
            if (k === 0) ctx.moveTo(p.x, p.y);
            else ctx.lineTo(p.x, p.y);
          }
          ctx.stroke();
          const p = place(piece.points[0]);
          ctx.beginPath();
          ctx.arc(p.x, p.y, 2.6, 0, 2 * Math.PI);
          ctx.fill();
        }
      }

      // The camera and its picture, hung where the rays pass through it.
      const half = PLANE * view.tan_half_fov;
      const corner = (x: number, y: number): Vec3 =>
        [0, 1, 2].map(
          (i) => view.position[i] + PLANE * view.forward[i] + x * half * view.aspect * view.right[i] + y * half * view.up[i],
        ) as Vec3;
      const at = place(view.position);
      const corners = [corner(-1, 1), corner(1, 1), corner(1, -1), corner(-1, -1)].map(place);
      ctx.lineWidth = 1;
      ctx.strokeStyle = 'rgba(255,255,255,0.35)';
      for (const c of corners) {
        ctx.beginPath();
        ctx.moveTo(at.x, at.y);
        ctx.lineTo(c.x, c.y);
        ctx.stroke();
      }
      ctx.globalAlpha = 0.86;
      for (let row = 0; row < overview.rows; row++) {
        const [y0, y1] = [1 - (2 * row) / overview.rows, 1 - (2 * (row + 1)) / overview.rows];
        for (let column = 0; column < overview.columns; column++) {
          const i = row * overview.columns + column;
          if (overview.steps[i] > time) continue;
          const [x0, x1] = [(2 * column) / overview.columns - 1, (2 * (column + 1)) / overview.columns - 1];
          const quad = [corner(x0, y0), corner(x1, y0), corner(x1, y1), corner(x0, y1)].map(place);
          ctx.fillStyle = colours[i];
          ctx.beginPath();
          quad.forEach((q, k) => (k === 0 ? ctx.moveTo(q.x, q.y) : ctx.lineTo(q.x, q.y)));
          ctx.fill();
        }
      }
      ctx.globalAlpha = 1;
      ctx.beginPath();
      corners.forEach((c, k) => (k === 0 ? ctx.moveTo(c.x, c.y) : ctx.lineTo(c.x, c.y)));
      ctx.closePath();
      ctx.strokeStyle = 'rgba(255,255,255,0.8)';
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(at.x, at.y, 4, 0, 2 * Math.PI);
      ctx.fillStyle = '#fff';
      ctx.fill();
      tag(ctx, 'camera', at.x, at.y + 18);
      const top = corners.reduce((a, b) => (a.y < b.y ? a : b));
      tag(ctx, 'picture', (corners[0].x + corners[1].x) / 2, top.y - 8);
    },
    [overview, paths, chosen, eye, time, colours],
  );

  const drawPicture = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#10141f';
      ctx.fillRect(0, 0, w, h);
      if (!overview) return;
      const [cw, ch] = [w / overview.columns, h / overview.rows];
      for (let i = 0; i < overview.steps.length; i++) {
        if (overview.steps[i] > time) continue;
        const [x, y] = [i % overview.columns, Math.floor(i / overview.columns)];
        ctx.fillStyle = colours[i];
        ctx.fillRect(x * cw, y * ch, cw + 0.5, ch + 0.5);
      }
      ctx.strokeStyle = '#000';
      ctx.lineWidth = 4;
      ctx.strokeRect(pixel.column * cw - 1.5, pixel.row * ch - 1.5, cw + 3, ch + 3);
      ctx.strokeStyle = '#fff';
      ctx.lineWidth = 2;
      ctx.strokeRect(pixel.column * cw - 1.5, pixel.row * ch - 1.5, cw + 3, ch + 3);
    },
    [overview, time, colours, pixel],
  );

  const turn = (e: PointerEvent<HTMLCanvasElement>) => {
    const from = drag.current;
    if (!from || from.id !== e.pointerId) return;
    setEye({
      ...from.eye,
      yaw: from.eye.yaw - (e.clientX - from.x) * 0.008,
      pitch: clamp(from.eye.pitch + (e.clientY - from.y) * 0.008, -1.4, 1.4),
    });
  };
  const turnKeys = (e: KeyboardEvent) => {
    const by = { ArrowLeft: [0.1, 0], ArrowRight: [-0.1, 0], ArrowUp: [0, 0.1], ArrowDown: [0, -0.1] }[e.key];
    if (!by) return;
    e.preventDefault();
    setEye((v) => ({ ...v, yaw: v.yaw + by[0], pitch: clamp(v.pitch + by[1], -1.4, 1.4) }));
  };

  const pick = (e: PointerEvent<HTMLCanvasElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    onPixel({
      column: clamp(Math.floor(((e.clientX - box.left) / box.width) * COLUMNS), 0, COLUMNS - 1),
      row: clamp(Math.floor(((e.clientY - box.top) / box.height) * ROWS), 0, ROWS - 1),
    });
  };
  const pickKeys = (e: KeyboardEvent) => {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!by) return;
    e.preventDefault();
    onPixel({
      column: clamp(pixel.column + by[0], 0, COLUMNS - 1),
      row: clamp(pixel.row + by[1], 0, ROWS - 1),
    });
  };

  const done = overview ? overview.steps.filter((n) => n <= time).length : 0;
  const step = Math.floor(time);
  return (
    <div ref={clock.ref} className="rays-theatre">
      <div className="rays-stage">
        <Stage
          draw={drawScene}
          className="rays-canvas rays-turn"
          role="img"
          tabIndex={0}
          aria-label={`The camera, its ${COLUMNS} by ${ROWS} pixel picture and the light rays of every ${PATH_EVERY}th pixel, seen from outside. Arrow keys turn the view.`}
          onKeyDown={turnKeys}
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId);
            drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, eye };
          }}
          onPointerMove={turn}
          onPointerUp={() => (drag.current = null)}
          onPointerCancel={() => (drag.current = null)}
        />
        {!ready && <p className="rays-status">Tracing the rays…</p>}
        <div className="rays-inset">
          <Stage
            draw={drawPicture}
            className="rays-picture"
            role="img"
            tabIndex={0}
            aria-label="The camera's picture. Click a pixel, or move with the arrow keys, to follow its ray."
            onPointerDown={pick}
            onKeyDown={pickKeys}
          />
          <p className="rays-inset-note">
            {ready ? `${done.toLocaleString('en')} of ${overview.steps.length.toLocaleString('en')} pixels done` : ' '}
          </p>
        </div>
      </div>
      <Legend />
      <div className="ui-lead rays-controls">
        <PlayRow
          clock={clock}
          end={most}
          label="Step of every ray"
          text={ready ? `${step} of ${most}` : '…'}
          widest="000 of 000"
          disabled={!ready}
        />
        <div className="ui-row">
          <Choice label="What the picture shows" value={layer} options={LAYERS} disabled={!ready} onChange={setLayer} />
        </div>
        <p className="ui-note rays-readout" aria-live="polite">
          {ray ? describe(scene, pixel, ray) : ' '}
        </p>
      </div>
    </div>
  );
}

/** The chosen ray in a sentence. */
export function describe(scene: RaySceneId, pixel: Pixel, ray: RaySteps): string {
  const retries = ray.trials.filter((t) => !t.accepted).length;
  const steps = `${ray.steps} step${ray.steps === 1 ? '' : 's'}`;
  const where = scene === 'black-hole' ? 'the hole’s centre' : 'the centre';
  return (
    `White ray, pixel ${pixel.column + 1} across and ${pixel.row + 1} down: ${steps}, ` +
    `${retries} rejected attempt${retries === 1 ? '' : 's'}, closest to ${where} at ${ray.min_radius.toFixed(1)} M; ` +
    `it ${FATES[ray.class] ?? 'ended early'}.`
  );
}

function Legend() {
  const stops = [0, 0.2, 0.4, 0.6, 0.8, 1].map((t) => rgb(ramp(t))).join(', ');
  return (
    <p className="rays-legend">
      <span>Step length: {SHORTEST} M or less</span>
      <i style={{ background: `linear-gradient(to right, ${stops})` }} />
      <span>{LONGEST} M or more</span>
    </p>
  );
}

function ring(ctx: CanvasRenderingContext2D, b: { x: number; y: number; r: number }, colour: string, dash: number[] = []) {
  ctx.setLineDash(dash);
  ctx.strokeStyle = colour;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.arc(b.x, b.y, b.r, 0, 2 * Math.PI);
  ctx.stroke();
  ctx.setLineDash([]);
}

/** A label with a dark edge, readable over rays. */
export function tag(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, align: CanvasTextAlign = 'center') {
  ctx.font = '600 12px system-ui, sans-serif';
  ctx.textAlign = align;
  ctx.lineJoin = 'round';
  ctx.lineWidth = 4;
  ctx.strokeStyle = 'rgba(7,10,20,0.85)';
  ctx.strokeText(text, x, y);
  ctx.fillStyle = '#e8ecf6';
  ctx.fillText(text, x, y);
}
