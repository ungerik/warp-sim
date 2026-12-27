// What the ray-tracing page (raytracing.html) draws: its scenes, the rays
// the WASM module records of them (crates/web/src/ray_steps.rs,
// ground_cut.rs), and the arithmetic its figures share. No DOM here.

import { clamp, dot, type Vec3 } from './math';

/** What became of a ray, by the renderer's diagnostics code (the ones the page's scenes reach). */
export const FATES: Readonly<Record<number, string>> = {
  1: 'reached the sky',
  2: 'fell into the black hole',
  4: 'ran out of steps',
  10: 'was trapped at a horizon',
};

/** The code of a ray that reached the sky; every other ending is dark. */
export const SKY = 1;

export interface Trial {
  accepted: boolean;
  /** The error estimate over the tolerance; null where it was not finite. */
  error: number | null;
  length: number;
  end: Vec3;
  probes: Vec3[];
}

export interface RayPoint {
  x: Vec3;
  /** dx/d|t| there. */
  v: Vec3;
  /** Length of the step that led here; 0 at the start. */
  length: number;
  leap: boolean;
}

export interface RaySteps {
  class: number;
  colour: Vec3;
  steps: number;
  rhs: number;
  min_radius: number;
  points: RayPoint[];
  trials: Trial[];
}

export type Spacetime =
  | { kind: 'flat' }
  | { kind: 'black_hole'; horizon: number; photon_orbit: number }
  | { kind: 'bubble'; centre: Vec3; radius: number; shell: number; support: number };

export interface CameraView {
  position: Vec3;
  forward: Vec3;
  right: Vec3;
  up: Vec3;
  tan_half_fov: number;
  aspect: number;
}

export interface Overview {
  columns: number;
  rows: number;
  tolerance: number;
  rhs_budget: number;
  spacetime: Spacetime;
  view: CameraView;
  classes: number[];
  colours: Vec3[];
  steps: number[];
  rhs: number[];
  trials: number[];
  min_radius: number[];
  paths: { column: number; row: number; points: RayPoint[] }[];
}

export interface GroundCut {
  cell: number;
  heights: number[];
  levels: number[][];
}

export interface GroundVisit {
  level: number;
  node: number;
  answer: 'skip' | 'split' | 'miss' | 'hit';
  from: number;
  to: number;
}

export interface GroundMarch {
  visits: GroundVisit[];
  hit: [number, number] | null;
  cells_passed: number;
}

// ---- The scenes. crates/web/tests/ray_steps.rs holds the recorder's step
// counts against the GPU's on the same three, at the page's error limit. ----

export type RaySceneId = 'black-hole' | 'bubble' | 'flat';

function sceneJson(entities: readonly object[]): string {
  return JSON.stringify({
    schema_version: 1,
    name: 'ray-steps',
    entities,
    camera: {
      model: 'pinhole',
      time: 0,
      position: [0, -20, 4],
      look_at: [0, 0, 0],
      up: [0, 0, 1],
      vertical_fov_deg: 50,
      width: 1280,
      height: 720,
    },
  });
}

export const RAY_SCENES: readonly { id: RaySceneId; label: string; json: string }[] = [
  {
    id: 'black-hole',
    label: 'Black hole',
    json: sceneJson([{ kind: 'black_hole', id: 'hole', mass: 1, spin: 0, position: [0, 0, 0] }]),
  },
  {
    id: 'bubble',
    label: 'Warp bubble',
    json: sceneJson([
      {
        kind: 'warp_bubble',
        id: 'bubble',
        centre: [0, 0, 0],
        radius: 6,
        wall: 0.6,
        speed: 0.5,
        direction: [0, 1, 0],
        clock_rate: 0.6,
      },
    ]),
  },
  { id: 'flat', label: 'Flat space', json: sceneJson([]) },
];

/** The small picture's size: whole 8 × 4 tiles and whole rows of 32. */
export const COLUMNS = 64;
export const ROWS = 36;
/** Every how many pixels, both ways, a ray is drawn. */
export const PATH_EVERY = 4;

/** Normalised device coordinates of a pixel's centre. */
export function pixelNdc(column: number, row: number): [number, number] {
  return [(2 * (column + 0.5)) / COLUMNS - 1, 1 - (2 * (row + 0.5)) / ROWS];
}

// ---- Curves ----

/**
 * The ray between two of its points, `s` from 0 to 1: the cubic through both
 * with both velocities, which the renderer tests surfaces on as well.
 */
export function between(a: RayPoint, b: RayPoint, s: number): Vec3 {
  if (b.leap) return [0, 1, 2].map((i) => a.x[i] + (b.x[i] - a.x[i]) * s) as Vec3;
  const h = b.length;
  const s2 = s * s;
  const s3 = s2 * s;
  const h00 = 2 * s3 - 3 * s2 + 1;
  const h10 = s3 - 2 * s2 + s;
  const h01 = 3 * s2 - 2 * s3;
  const h11 = s3 - s2;
  return [0, 1, 2].map((i) => h00 * a.x[i] + h10 * h * a.v[i] + h01 * b.x[i] + h11 * h * b.v[i]) as Vec3;
}

export const length = (v: Vec3) => Math.hypot(v[0], v[1], v[2]);

/** A drawn piece of a ray: step `step` (counted from 1) as a polyline. */
export interface Piece {
  step: number;
  length: number;
  leap: boolean;
  points: Vec3[];
}

/**
 * The part of a ray within `reach` of the origin, one polyline per step.
 * `whole` is false for the step that leaves it, which ends at the edge.
 */
export function pieces(points: readonly RayPoint[], reach: number): Piece[] {
  const out: Piece[] = [];
  for (let i = 1; i < points.length; i++) {
    const [a, b] = [points[i - 1], points[i]];
    // Enough chords for the bend, by how far the direction turns.
    const turn = Math.hypot(a.v[0] - b.v[0], a.v[1] - b.v[1], a.v[2] - b.v[2]);
    let cuts = b.leap ? 1 : Math.round(clamp(turn * 12, 2, 16));
    // A step that leaves the reach is cut finely enough to end on its edge.
    if (length(b.x) > reach) cuts = 96;
    const line: Vec3[] = [a.x];
    let left = false;
    for (let k = 1; k <= cuts; k++) {
      const p = between(a, b, k / cuts);
      const [r0, r1] = [length(line[line.length - 1]), length(p)];
      if (r1 > reach && r1 > r0) {
        const from = line[line.length - 1];
        const t = r0 < reach ? (reach - r0) / (r1 - r0) : 0;
        line.push([0, 1, 2].map((c) => from[c] + (p[c] - from[c]) * t) as Vec3);
        left = true;
        break;
      }
      line.push(p);
    }
    out.push({ step: i, length: b.length, leap: b.leap, points: line });
    if (left) break;
  }
  return out;
}

// ---- One ray's story: its trials and leaps in the order they happened. ----

export type RayEvent =
  | { kind: 'leap'; from: RayPoint; to: RayPoint }
  | { kind: 'trial'; from: RayPoint; trial: Trial; to: RayPoint | null };

/** The ray's events, up to the first that starts beyond `reach`. */
export function events(ray: RaySteps, reach: number): RayEvent[] {
  const out: RayEvent[] = [];
  let next = 0;
  for (let i = 1; i < ray.points.length; i++) {
    const [from, to] = [ray.points[i - 1], ray.points[i]];
    // Beyond the reach and on its way out: nothing more to see.
    if (length(from.x) > reach && dot(from.x, from.v) > 0) return out;
    if (to.leap) {
      out.push({ kind: 'leap', from, to });
      continue;
    }
    while (next < ray.trials.length) {
      const trial = ray.trials[next++];
      out.push({ kind: 'trial', from, trial, to: trial.accepted ? to : null });
      if (trial.accepted) break;
    }
  }
  return out;
}

// ---- Rays in groups of 32: what waiting for the slowest costs. ----

/** Threads the GPU runs in lockstep. */
export const LANES = 32;

export interface HerdRound {
  /** Evaluations each ray makes this round; −1 for one that is not run. */
  spent: Int32Array;
  /** Evaluations the slowest of the ray's group makes: how long it waits. */
  until: Int32Array;
  /** Evaluations made, and lane time paid for them, this round. */
  useful: number;
  paid: number;
}

/** The order the renderer hands pixels to threads in: rows, or 8 × 4 tiles (`ray_slot`). */
export function pixelOrder(columns: number, rows: number, tiles: boolean): number[] {
  const order = Array.from({ length: columns * rows }, (_, i) => i);
  if (!tiles) return order;
  const key = (i: number) => {
    const [x, y] = [i % columns, Math.floor(i / columns)];
    const tile = Math.floor(y / 4) * Math.ceil(columns / 8) + Math.floor(x / 8);
    return tile * LANES + (y % 4) * 8 + (x % 8);
  };
  return order.sort((a, b) => key(a) - key(b));
}

/**
 * Runs rays that need `rhs` evaluations each in rounds of at most `budget`
 * per ray. Groups of 32 finish together. `compact` closes the gaps finished
 * rays leave before each round, as the renderer does.
 */
export function herd(
  rhs: readonly number[],
  { columns, budget, tiles, compact }: { columns: number; budget: number; tiles: boolean; compact: boolean },
): HerdRound[] {
  const left = rhs.map((n) => Math.max(n, 1));
  let queue = pixelOrder(columns, rhs.length / columns, tiles);
  const rounds: HerdRound[] = [];
  while (left.some((n) => n > 0)) {
    if (compact) queue = queue.filter((i) => left[i] > 0);
    const round: HerdRound = {
      spent: new Int32Array(rhs.length).fill(-1),
      until: new Int32Array(rhs.length),
      useful: 0,
      paid: 0,
    };
    for (let g = 0; g < queue.length; g += LANES) {
      const group = queue.slice(g, g + LANES);
      const spent = group.map((i) => Math.min(left[i], budget));
      const slowest = Math.max(...spent);
      if (slowest === 0) continue;
      group.forEach((i, k) => {
        if (spent[k] > 0) round.spent[i] = spent[k];
        round.until[i] = slowest;
        round.useful += spent[k];
        left[i] -= spent[k];
      });
      round.paid += slowest * LANES;
    }
    rounds.push(round);
  }
  return rounds;
}

/** The share of the lane time paid for that went into evaluations. */
export function busyShare(rounds: readonly HerdRound[]): number {
  const paid = rounds.reduce((sum, r) => sum + r.paid, 0);
  return paid > 0 ? rounds.reduce((sum, r) => sum + r.useful, 0) / paid : 1;
}

export type LaneState = 'working' | 'waiting' | 'paused' | 'done';

/** What ray `i` does `clock` evaluations into round `at`. */
export function laneState(rounds: readonly HerdRound[], at: number, clock: number, i: number): LaneState {
  const round = rounds[Math.min(at, rounds.length - 1)];
  if (at >= rounds.length) return 'done';
  const spent = round.spent[i];
  if (spent >= 0 && clock < spent) return 'working';
  if (clock < round.until[i]) return 'waiting';
  for (let r = at + 1; r < rounds.length; r++) if (rounds[r].spent[i] >= 0) return 'paused';
  return 'done';
}

// ---- Looking at the scene from outside. ----

export interface Eye {
  /** Radians around the z axis, and above the horizon. */
  yaw: number;
  pitch: number;
  distance: number;
  target: Vec3;
}

export interface Projected {
  x: number;
  y: number;
  /** Distance along the view axis; behind the eye when not positive. */
  depth: number;
}

/** Projects points for an eye onto a `width` × `height` canvas. */
export function projector(eye: Eye, width: number, height: number, fov = 0.7) {
  const [cy, sy, cp, sp] = [Math.cos(eye.yaw), Math.sin(eye.yaw), Math.cos(eye.pitch), Math.sin(eye.pitch)];
  const back: Vec3 = [cp * cy, cp * sy, sp];
  const right: Vec3 = [-sy, cy, 0];
  const up: Vec3 = [-sp * cy, -sp * sy, cp];
  const scale = height / (2 * Math.tan(fov / 2));
  const place = (p: Vec3): Projected => {
    const d: Vec3 = [p[0] - eye.target[0], p[1] - eye.target[1], p[2] - eye.target[2]];
    const depth = eye.distance - dot(d, back);
    const s = scale / Math.max(depth, 1e-3);
    return { x: width / 2 + dot(d, right) * s, y: height / 2 - dot(d, up) * s, depth };
  };
  /** The outline of a sphere: its centre and radius on the canvas. */
  const ball = (centre: Vec3, radius: number) => {
    const p = place(centre);
    const r = (scale * radius) / Math.sqrt(Math.max(p.depth * p.depth - radius * radius, 1e-3));
    return { ...p, r };
  };
  return { place, ball };
}

// ---- Colours ----

/** Short steps bright, long ones dim: anchors after matplotlib's plasma. */
const RAMP: readonly Vec3[] = [
  [250, 238, 90],
  [253, 176, 54],
  [237, 121, 83],
  [204, 71, 120],
  [146, 66, 190],
  [84, 84, 214],
];

/** The ramp at `t` from 0 (bright) to 1 (dim). */
export function ramp(t: number): Vec3 {
  const at = clamp(t, 0, 1) * (RAMP.length - 1);
  const i = Math.min(Math.floor(at), RAMP.length - 2);
  return RAMP[i].map((c, k) => Math.round(c + (RAMP[i + 1][k] - c) * (at - i))) as Vec3;
}

export const rgb = (c: Vec3, alpha = 1) => `rgba(${c[0]},${c[1]},${c[2]},${alpha})`;

/** The step lengths the ramp spans, in M. */
export const SHORTEST = 0.2;
export const LONGEST = 10;

/** Where a step length stands on the ramp, 0 to 1. */
export const lengthShare = (h: number) =>
  clamp(Math.log(Math.max(h, 1e-9) / SHORTEST) / Math.log(LONGEST / SHORTEST), 0, 1);

// ---- An octree over the curvature (crates/web/src/space_tree.rs). ----

export interface TreeLeaf {
  level: number;
  at: Vec3;
  kind: 'flat' | 'curved' | 'inside';
}

export interface SpaceTree {
  half_extent: number;
  depth: number;
  bend: number;
  leaves: TreeLeaf[];
}

/** A box of the tree; `split` while its children are not shown yet. */
export interface Box {
  min: Vec3;
  width: number;
  kind: TreeLeaf['kind'] | 'split';
}

const boxOf = (tree: SpaceTree, level: number, at: Vec3, kind: Box['kind']): Box => {
  const width = (2 * tree.half_extent) / 2 ** level;
  return { min: at.map((c) => c * width - tree.half_extent) as Vec3, width, kind };
};

const keyOf = (level: number, at: Vec3) => `${level}/${at[0]}/${at[1]}/${at[2]}`;

/** The tree split down to `level`: finished boxes, and those still to split. */
export function boxesAt(tree: SpaceTree, level: number): Box[] {
  const out = new Map<string, Box>();
  for (const leaf of tree.leaves) {
    const up = Math.max(leaf.level - level, 0);
    const at = leaf.at.map((c) => c >> up) as Vec3;
    const l = leaf.level - up;
    const key = keyOf(l, at);
    if (!out.has(key)) out.set(key, boxOf(tree, l, at, up > 0 ? 'split' : leaf.kind));
  }
  return [...out.values()];
}

/** A ray up to where it leaves a box: that many of its points, then `end`. */
export interface Way {
  points: number;
  end: Vec3;
}

/**
 * The boxes a drawn ray passes through, in order, its way to the end of each,
 * and the steps it takes among them.
 */
export function boxesAlong(
  tree: SpaceTree,
  path: readonly Piece[],
): { boxes: Box[]; ways: Way[]; steps: number } {
  const leaves = new Map(tree.leaves.map((l) => [keyOf(l.level, l.at), l]));
  const edge = 2 * tree.half_extent;
  const find = (p: Vec3): TreeLeaf | null => {
    if (p.some((c) => Math.abs(c) >= tree.half_extent)) return null;
    for (let level = 0; level <= tree.depth; level++) {
      const at = p.map((c) => Math.floor(((c + tree.half_extent) / edge) * 2 ** level)) as Vec3;
      const leaf = leaves.get(keyOf(level, at));
      if (leaf) return leaf;
    }
    return null;
  };
  const boxes: Box[] = [];
  const ways: Way[] = [];
  let last: TreeLeaf | null = null;
  let steps = 0;
  let points = 0;
  for (const piece of path) {
    if (!find(piece.points[0])) break;
    steps += 1;
    for (let k = 1; k < piece.points.length; k++) {
      const [a, b] = [piece.points[k - 1], piece.points[k]];
      // Far finer than the smallest box, so none but a grazed corner is missed.
      const cuts = Math.max(Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]) / 0.02), 1);
      for (let c = 0; c <= cuts; c++) {
        const at = [0, 1, 2].map((i) => a[i] + ((b[i] - a[i]) * c) / cuts) as Vec3;
        const leaf = find(at);
        if (leaf && leaf !== last) {
          last = leaf;
          boxes.push(boxOf(tree, leaf.level, leaf.at, leaf.kind));
        }
        // In the newest box still, or out of the tree: its way ends here so far.
        if (leaf) ways[boxes.length - 1] = { points: points + k, end: at };
      }
    }
    points += piece.points.length;
  }
  return { boxes, ways, steps };
}

/**
 * The boxes in the order to paint them for an eye at `eye`: whatever covers
 * another comes later. Exact, as no box reaches across the middle planes of
 * the cube it was split from, which sorting by distance is not.
 */
export function farToNear(boxes: readonly Box[], eye: Vec3, min: Vec3, width: number): Box[] {
  if (boxes.length < 2) return [...boxes];
  const middle = min.map((c) => c + width / 2) as Vec3;
  // Octants by the side of each plane they are on: 1 is the eye's side.
  const octants: Box[][] = Array.from({ length: 8 }, () => []);
  for (const box of boxes) {
    const near = [0, 1, 2].map((i) => Number(box.min[i] + box.width / 2 > middle[i] === eye[i] > middle[i]));
    octants[near[0] * 4 + near[1] * 2 + near[2]].push(box);
  }
  return octants.flatMap((inside, o) => {
    const corner = [4, 2, 1].map((bit, i) => {
      const near = (o & bit) !== 0;
      return near === eye[i] > middle[i] ? middle[i] : min[i];
    }) as Vec3;
    return farToNear(inside, eye, corner, width / 2);
  });
}
