// The octree figure of raytracing.html: the cube around a scene split level
// by level where light bends, then one ray passing through its boxes. The
// renderer has no such tree; crates/web/src/space_tree.rs builds it for this.

import { type KeyboardEvent, useCallback, useMemo, useRef, useState } from 'react';

import { clamp } from '../../live/math';
import {
  type Box,
  boxesAlong,
  boxesAt,
  type Eye,
  farToNear,
  type Overview,
  pieces,
  projector,
  ramp,
  type RaySteps,
  rgb,
  type SpaceTree,
} from '../../live/rays';
import { Dial, Switch } from '../widgets';
import { tag } from './RayTheatre';
import { type Draw, PlayRow, Stage, useClock } from './stage';

/** Clock ticks a level of the tree is shown for; a box of the ray gets one. */
const HOLD = 6;
const START: Eye = { yaw: -0.62, pitch: 0.72, distance: 86, target: [0, 0, -7] };

type Vec3 = [number, number, number];

/** The corners a face of a box runs through, by corner number (bits x, y, z). */
const FACES: readonly { corners: readonly number[]; axis: 0 | 1 | 2; side: 0 | 1 }[] = [
  { corners: [0, 2, 6, 4], axis: 0, side: 0 },
  { corners: [1, 3, 7, 5], axis: 0, side: 1 },
  { corners: [0, 1, 5, 4], axis: 1, side: 0 },
  { corners: [2, 3, 7, 6], axis: 1, side: 1 },
  { corners: [0, 1, 3, 2], axis: 2, side: 0 },
  { corners: [4, 5, 7, 6], axis: 2, side: 1 },
];

const EDGES: readonly (readonly [number, number])[] = [
  [0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7],
];

const corner = (box: Box, c: number): Vec3 => [
  box.min[0] + (c & 1 ? box.width : 0),
  box.min[1] + (c & 2 ? box.width : 0),
  box.min[2] + (c & 4 ? box.width : 0),
];

export function Octree({
  tree,
  overview,
  ray,
  aim,
  onAim,
}: {
  tree: SpaceTree | null;
  overview: Overview | null;
  ray: RaySteps | null;
  aim: number;
  onAim: (aim: number) => void;
}) {
  const ready = tree !== null && overview !== null && ray !== null;
  const [whole, setWhole] = useState(false);
  const [eye, setEye] = useState(START);
  const drag = useRef<{ id: number; x: number; y: number; eye: Eye } | null>(null);

  // How deep this scene's tree goes: flat space is one box.
  const depth = useMemo(() => (tree ? Math.max(...tree.leaves.map((l) => l.level)) : 0), [tree]);
  const path = useMemo(() => (ray && tree ? pieces(ray.points, tree.half_extent * 2) : []), [ray, tree]);
  const passed = useMemo(() => (tree ? boxesAlong(tree, path) : { boxes: [], steps: 0 }), [tree, path]);
  const splitting = (depth + 1) * HOLD;
  const end = splitting + passed.boxes.length;
  const clock = useClock(end, 6, ready);
  const { time } = clock;
  const level = Math.min(Math.floor(time / HOLD), depth);
  const reached = Math.max(Math.min(Math.floor(time - splitting) + 1, passed.boxes.length), 0);
  const shown = useMemo(() => (tree ? boxesAt(tree, level) : []), [tree, level]);

  const draw = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#070a14';
      ctx.fillRect(0, 0, w, h);
      if (!tree || !overview) return;
      const back = Math.max(1, 1.75 / (w / h));
      const { place, ball } = projector({ ...eye, distance: eye.distance * back }, w, h);
      const [cy, sy, cp, sp] = [Math.cos(eye.yaw), Math.sin(eye.yaw), Math.cos(eye.pitch), Math.sin(eye.pitch)];
      const from: Vec3 = [
        eye.target[0] + cp * cy * eye.distance * back,
        eye.target[1] + cp * sy * eye.distance * back,
        eye.target[2] + sp * eye.distance * back,
      ];
      const smallest = (2 * tree.half_extent) / 2 ** tree.depth;
      const colourOf = (box: Box): Vec3 =>
        box.kind === 'inside'
          ? [0, 0, 0]
          : box.kind === 'flat'
            ? [70, 96, 150]
            : ramp(Math.log2(box.width / smallest) / tree.depth);
      const outline = (box: Box) => {
        const at = [0, 1, 2, 3, 4, 5, 6, 7].map((c) => place(corner(box, c)));
        ctx.beginPath();
        for (const [a, b] of EDGES) {
          ctx.moveTo(at[a].x, at[a].y);
          ctx.lineTo(at[b].x, at[b].y);
        }
        ctx.stroke();
      };

      // Boxes of coloured glass, painted far to near: all of them, or those
      // under a cut at the height of the scene's centre. Small boxes are the
      // least clear, so the ones where light bends most shine through.
      ctx.lineJoin = 'round';
      const low = -tree.half_extent;
      const under = whole ? shown : shown.filter((b) => b.width > tree.half_extent || b.min[2] + b.width < 1e-6);
      // Many boxes behind each other would add up to a solid wall.
      const clear = Math.min(1, 900 / under.length);
      for (const box of farToNear(under, from, [low, low, low], 2 * tree.half_extent)) {
        const colour = colourOf(box);
        const at = [0, 1, 2, 3, 4, 5, 6, 7].map((c) => place(corner(box, c)));
        const small = 1 - Math.log2(box.width / smallest) / tree.depth;
        const top = !whole && Math.abs(box.min[2] + box.width) < 1e-6;
        for (const face of FACES) {
          const plane = box.min[face.axis] + face.side * box.width;
          const towards = face.side === 1 ? from[face.axis] > plane : from[face.axis] < plane;
          if (!towards) continue;
          // The cut itself is the clearest to read.
          const cut = top && face.axis === 2;
          ctx.beginPath();
          face.corners.forEach((c, k) => (k === 0 ? ctx.moveTo(at[c].x, at[c].y) : ctx.lineTo(at[c].x, at[c].y)));
          ctx.closePath();
          if (box.kind === 'inside') ctx.fillStyle = 'rgba(0,0,0,0.75)';
          else ctx.fillStyle = rgb(colour, cut ? 0.1 + 0.1 * small : (0.03 + 0.05 * small) * clear);
          ctx.fill();
          ctx.lineWidth = cut ? 0.9 : 0.6;
          ctx.strokeStyle = box.kind === 'inside' ? 'rgba(255,255,255,0.25)' : rgb(colour, cut ? 0.7 : 0.16 * clear);
          ctx.stroke();
        }
      }

      const { spacetime } = overview;
      ctx.lineWidth = 1.2;
      const ring = (radius: number, colour: string, dash: number[] = []) => {
        const b = ball([0, 0, 0], radius);
        ctx.setLineDash(dash);
        ctx.strokeStyle = colour;
        ctx.beginPath();
        ctx.arc(b.x, b.y, b.r, 0, 2 * Math.PI);
        ctx.stroke();
        ctx.setLineDash([]);
      };
      if (spacetime.kind === 'black_hole') ring(spacetime.horizon, 'rgba(255,255,255,0.85)');
      if (spacetime.kind === 'bubble') ring(spacetime.radius, 'rgba(255,255,255,0.7)', [5, 5]);

      // The boxes the ray has come through, and the one it is in.
      const boxes = passed.boxes.slice(0, reached);
      boxes.forEach((box, i) => {
        const now = i === reached - 1 && time < end;
        ctx.strokeStyle = now ? '#fff' : 'rgba(255,255,255,0.45)';
        ctx.lineWidth = now ? 2.4 : 1;
        outline(box);
      });
      if (reached > 0) {
        const current = passed.boxes[reached - 1];
        ctx.strokeStyle = '#fff';
        ctx.lineWidth = 2.4;
        ctx.beginPath();
        let entered = false;
        let left = false;
        path.forEach((piece, i) =>
          piece.points.forEach((p, k) => {
            if (left) return;
            const inBox = p.every((c, a) => c >= current.min[a] - 1e-6 && c <= current.min[a] + current.width + 1e-6);
            // Drawn up to the box's end, or whole once the last is reached.
            if (inBox) entered = true;
            else if (entered && time < end) left = true;
            const at = place(p);
            if (i === 0 && k === 0) ctx.moveTo(at.x, at.y);
            else if (!left) ctx.lineTo(at.x, at.y);
          }),
        );
        ctx.stroke();
      }
      const camera = place(overview.view.position);
      ctx.beginPath();
      ctx.arc(camera.x, camera.y, 4.5, 0, 2 * Math.PI);
      ctx.fillStyle = '#fff';
      ctx.fill();
      tag(ctx, 'camera', camera.x, camera.y - 11);
    },
    [tree, overview, eye, shown, whole, passed, path, reached, time, end],
  );

  const keys = (e: KeyboardEvent) => {
    const by = { ArrowLeft: [0.1, 0], ArrowRight: [-0.1, 0], ArrowUp: [0, 0.1], ArrowDown: [0, -0.1] }[e.key];
    if (!by) return;
    e.preventDefault();
    setEye((v) => ({ ...v, yaw: v.yaw + by[0], pitch: clamp(v.pitch + by[1], 0.08, 1.45) }));
  };

  const inTree = time < splitting;
  const toSplit = shown.filter((b) => b.kind === 'split').length;
  const count = (n: number, one: string, many: string) => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;
  const width = (v: number) => `${Number(v.toFixed(2))} M`;
  return (
    <div ref={clock.ref}>
      <div className="rays-stage">
        <Stage
          draw={draw}
          className="rays-canvas rays-turn"
          role="img"
          tabIndex={0}
          aria-label="A cube of space around the scene, split into eight boxes again and again where light bends, and a ray passing through the boxes. Arrow keys turn the view."
          onKeyDown={keys}
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId);
            drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, eye };
          }}
          onPointerMove={(e) => {
            const start = drag.current;
            if (!start || start.id !== e.pointerId) return;
            setEye({
              ...start.eye,
              yaw: start.eye.yaw - (e.clientX - start.x) * 0.008,
              pitch: clamp(start.eye.pitch + (e.clientY - start.y) * 0.008, 0.08, 1.45),
            });
          }}
          onPointerUp={() => (drag.current = null)}
          onPointerCancel={() => (drag.current = null)}
        />
        {!ready && <p className="rays-status">Building the octree…</p>}
      </div>
      <p className="rays-legend">
        <span>Smallest boxes</span>
        <i style={{ background: `linear-gradient(to right, ${[0, 0.2, 0.4, 0.6, 0.8, 1].map((t) => rgb(ramp(t))).join(', ')})` }} />
        <span>largest</span>
        <span><b style={{ background: 'rgb(70,96,150)' }} /> exactly flat, never split</span>
        <span><b style={{ background: '#000' }} /> inside the horizon</span>
      </p>
      <div className="ui-lead rays-controls">
        <PlayRow
          clock={clock}
          end={end}
          label={inTree ? 'Splitting space' : 'Following the ray'}
          text={!ready ? '…' : inTree ? `level ${level} of ${depth}` : `box ${reached} of ${passed.boxes.length}`}
          widest="box 000 of 000"
          disabled={!ready}
        />
        <div className="ui-row">
          <Dial
            label="Aim, from middle to edge"
            value={aim}
            min={0}
            max={1}
            step={0.01}
            text={`${Math.round(aim * 100)} %`}
            widest="100 %"
            disabled={!ready}
            onChange={(v) => {
              onAim(v);
              clock.seek(end);
            }}
          />
          <Switch checked={whole} disabled={!ready} onChange={setWhole}>
            Show the whole tree, not cut open
          </Switch>
        </div>
        <p className="ui-note rays-readout">
          {!ready
            ? ' '
            : inTree
              ? `Level ${level}: ${count(shown.length, 'box', 'boxes')}, the smallest ${width((2 * tree.half_extent) / 2 ** level)} wide. ` +
                (toSplit > 0
                  ? `In ${toSplit.toLocaleString('en')} of them light may still bend too much: each is split into eight.`
                  : depth > 0
                    ? `Done. Boxes as small as these everywhere would be ${(8 ** depth).toLocaleString('en')}.`
                    : 'Done: all of it is exactly flat.')
              : `The ray passes through ${count(passed.boxes.length, 'box', 'boxes')}, this one ${width(passed.boxes[reached - 1]?.width ?? 0)} wide. ` +
                `It would still need the renderer’s ${count(passed.steps, 'step', 'steps')} on the way: a box says how much light may bend in it, not where the ray comes out.`}
        </p>
      </div>
    </div>
  );
}
