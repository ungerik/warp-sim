// What the ray-tracing page draws from its rays (src/live/rays.ts).

import { describe, expect, it } from 'vitest';

import {
  between,
  boxesAlong,
  boxesAt,
  busyShare,
  events,
  farToNear,
  herd,
  LANES,
  laneState,
  length,
  pieces,
  pixelOrder,
  projector,
  type RayPoint,
  type RaySteps,
  type SpaceTree,
  type Trial,
} from '../../src/live/rays';

/** A point of the circle of radius 5 that light moves on at speed 1. */
const onCircle = (angle: number, step: number, leap = false): RayPoint => ({
  x: [5 * Math.cos(angle), 5 * Math.sin(angle), 0],
  v: [-Math.sin(angle), Math.cos(angle), 0],
  length: step,
  leap,
});

describe('a ray between its points', () => {
  it('follows the bend both velocities ask for, and is straight in a leap', () => {
    const [a, b] = [onCircle(0, 0), onCircle(0.5, 2.5)];
    for (const s of [0.25, 0.5, 0.75]) expect(length(between(a, b, s))).toBeCloseTo(5, 2);
    // The chord's middle lies inside the circle.
    expect(length(between(a, { ...b, leap: true }, 0.5))).toBeCloseTo(5 * Math.cos(0.25), 6);
  });

  it('ends on the edge of what is drawn', () => {
    const out = (x: number, step: number): RayPoint => ({ x: [x, 0, 0], v: [1, 0, 0], length: step, leap: true });
    const drawn = pieces([out(0, 0), out(10, 10), out(1e4, 9990), out(2e4, 1e4)], 26);
    expect(drawn.map((p) => p.step)).toEqual([1, 2]);
    expect(drawn[1].points.at(-1)![0]).toBeCloseTo(26, 6);
  });
});

describe('events', () => {
  it('puts every attempt before the step it led to, and stops once the ray is gone', () => {
    const trial = (accepted: boolean): Trial => ({ accepted, error: 1, length: 1, end: [0, 0, 0], probes: [] });
    const far: RayPoint = { x: [100, 0, 0], v: [1, 0, 0], length: 90, leap: false };
    const ray: RaySteps = {
      class: 1,
      colour: [0, 0, 0],
      steps: 4,
      rhs: 0,
      min_radius: 5,
      points: [onCircle(0, 0), onCircle(0.1, 0.5, true), onCircle(0.2, 0.5), far, { ...far, x: [200, 0, 0] }],
      trials: [trial(false), trial(true), trial(true), trial(true)],
    };
    const story = events(ray, 24);
    expect(story.map((e) => (e.kind === 'leap' ? 'leap' : e.trial.accepted))).toEqual(['leap', false, true, true]);
    expect(story.map((e) => e.to === null)).toEqual([false, true, false, false]);
  });
});

describe('threads in groups of 32', () => {
  // 64 × 4 pixels: two rows of threads across, one band of tiles. One
  // column of eight pixels' width is expensive, as a bubble's wall is.
  const columns = 64;
  const rhs = Array.from({ length: 256 }, (_, i) => (i % columns < 8 ? 500 : 100));

  it('takes whole 8 × 4 tiles, every pixel once', () => {
    const order = pixelOrder(columns, 4, true);
    expect([...order].sort((a, b) => a - b)).toEqual(rhs.map((_, i) => i));
    const first = order.slice(0, LANES);
    expect(Math.max(...first.map((i) => i % columns))).toBe(7);
    expect(Math.max(...first.map((i) => Math.floor(i / columns)))).toBe(3);
  });

  it('does the same work however it is grouped, and waits least in regrouped tiles', () => {
    const total = rhs.reduce((a, b) => a + b, 0);
    const share = (tiles: boolean, compact: boolean) => {
      const rounds = herd(rhs, { columns, budget: 224, tiles, compact });
      expect(rounds.reduce((sum, r) => sum + r.useful, 0)).toBe(total);
      expect(rounds).toHaveLength(3);
      return busyShare(rounds);
    };
    // Tiles put the expensive pixels into one group: no thread waits.
    expect(share(true, true)).toBe(1);
    expect(share(false, false)).toBeLessThan(share(false, true));
    expect(share(false, true)).toBeLessThan(1);
  });

  it('says what a pixel’s thread is doing', () => {
    const rounds = herd(rhs, { columns, budget: 224, tiles: false, compact: true });
    // Pixel 0 is expensive and pixel 20 is cheap, in the same row.
    expect(laneState(rounds, 0, 50, 20)).toBe('working');
    expect(laneState(rounds, 0, 150, 20)).toBe('waiting');
    expect(laneState(rounds, 0, 150, 0)).toBe('working');
    expect(laneState(rounds, 1, 0, 20)).toBe('done');
    expect(laneState(rounds, 0, 224, 0)).toBe('paused');
    expect(laneState(rounds, 3, 0, 0)).toBe('done');
  });
});

describe('looking from outside', () => {
  it('keeps the target in the middle, up upwards and near things large', () => {
    const { place, ball } = projector({ yaw: 0, pitch: 0, distance: 10, target: [0, 0, 1] }, 200, 100);
    expect(place([0, 0, 1])).toMatchObject({ x: 100, y: 50, depth: 10 });
    expect(place([0, 0, 2]).y).toBeLessThan(50);
    expect(place([0, 1, 1]).x).toBeGreaterThan(100);
    expect(ball([5, 0, 1], 1).r).toBeGreaterThan(ball([0, 0, 1], 1).r);
  });
});

describe('an octree', () => {
  // The unit cube's eight children, the one at the origin's corner split
  // once more.
  const at = (n: number): [number, number, number] => [n & 1, (n >> 1) & 1, (n >> 2) & 1];
  const tree: SpaceTree = {
    half_extent: 1,
    depth: 2,
    bend: 0.5,
    leaves: [
      ...Array.from({ length: 7 }, (_, i) => ({ level: 1, at: at(i + 1), kind: 'flat' as const })),
      ...Array.from({ length: 8 }, (_, i) => ({ level: 2, at: at(i), kind: 'curved' as const })),
    ],
  };

  it('fills the cube at every level, and says which boxes are still to split', () => {
    const volume = (level: number) => boxesAt(tree, level).reduce((sum, b) => sum + b.width ** 3, 0);
    expect([0, 1, 2].map(volume)).toEqual([8, 8, 8]);
    expect([0, 1, 2].map((l) => boxesAt(tree, l).length)).toEqual([1, 8, 15]);
    expect([0, 1, 2].map((l) => boxesAt(tree, l).filter((b) => b.kind === 'split').length)).toEqual([1, 1, 0]);
  });

  it('paints whatever covers a box after it, whatever their sizes', () => {
    const eye: [number, number, number] = [0.2, 3, 4];
    const order = farToNear(boxesAt(tree, 2), eye, [-1, -1, -1], 2);
    expect(order).toHaveLength(15);
    // A box can only cover another it is separated from by a plane with the
    // eye on its own side; then it must come later.
    order.forEach((a, i) =>
      order.slice(i + 1).forEach((b) => {
        const covers = [0, 1, 2].some((k) => {
          const [under, over] = [a.min[k] >= b.min[k] + b.width, b.min[k] >= a.min[k] + a.width];
          return (under && eye[k] < a.min[k]) || (over && eye[k] > b.min[k]);
        });
        const covered = [0, 1, 2].every((k) => {
          const apart = a.min[k] >= b.min[k] + b.width || b.min[k] >= a.min[k] + a.width;
          return !apart || (a.min[k] >= b.min[k] + b.width ? eye[k] > a.min[k] : eye[k] < b.min[k]);
        });
        expect(covered && !covers).toBe(false);
      }),
    );
  });

  it('lists the boxes a ray passes through until it leaves the cube', () => {
    const line = (from: number, to: number) => ({
      step: 1,
      length: to - from,
      leap: false,
      points: [[from, -0.9, -0.9], [to, -0.9, -0.9]] as [number, number, number][],
    });
    const { boxes, ways, steps } = boxesAlong(tree, [line(-0.9, -0.2), line(-0.2, 3), line(3, 4)]);
    expect(boxes.map((b) => [b.min[0], b.width])).toEqual([[-1, 0.5], [-0.5, 0.5], [0, 1]]);
    expect(steps).toBe(2);
    // Its way goes to the end of each box, whether or not a point lies there.
    expect(ways.map((w) => w.points)).toEqual([1, 3, 3]);
    [-0.5, 0, 1].forEach((x, i) => expect(Math.abs(ways[i].end[0] - x)).toBeLessThan(0.03));
  });
});
