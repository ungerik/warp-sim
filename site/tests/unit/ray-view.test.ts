// The camera that turns around the clicked light rays, and how their lines
// are drawn (src/live/ray-view.ts).

import { describe, expect, it } from 'vitest';

import { dot, type Vec3 } from '../../src/live/math';
import {
  approach,
  changeOf,
  type Frame,
  frameOf,
  outlinesOf,
  pivotOf,
  Projection,
  type RayLine,
  rightOf,
  shift,
  turnAround,
  withFrame,
} from '../../src/live/ray-view';
import type { SceneFile } from '../../src/live/view';

const scene: SceneFile = {
  camera: {
    position: [0, -20, 4],
    look_at: [1, 0, 0],
    up: [0, 0, 1],
    vertical_fov_deg: 60,
    width: 1600,
    height: 900,
  },
  entities: [{ kind: 'black_hole', mass: 1, position: [0, 0, 0] }],
} as unknown as SceneFile;
const json = JSON.stringify(scene);
const frame = frameOf(scene.camera);
const pivot: Vec3 = [3, 1, -2];
const distance = (a: readonly number[], b: readonly number[]) => Math.hypot(...a.map((c, i) => c - b[i]));
const seen = (f: Frame, p: Vec3) => new Projection(f, 60, 16 / 9, 20).point(p)!;

/** The frame's vectors have length 1 and stand at right angles. */
function expectRigid(f: Frame) {
  expect(Math.hypot(...f.forward)).toBeCloseTo(1, 12);
  expect(Math.hypot(...f.up)).toBeCloseTo(1, 12);
  expect(dot(f.forward, f.up)).toBeCloseTo(0, 12);
}

describe('the camera around the rays', () => {
  it('keeps the point it turns around at its place in the picture and at its distance', () => {
    let turned = frame;
    for (let i = 0; i < 1000; i++) turned = turnAround(turned, pivot, 7.3, i % 2 ? 11 : -10.9);
    expectRigid(turned);
    expect(distance(turned.position, frame.position)).toBeGreaterThan(1);
    expect(distance(turned.position, pivot)).toBeCloseTo(distance(frame.position, pivot), 9);
    for (const [now, before] of [
      [seen(turned, pivot), seen(frame, pivot)],
      [seen(approach(frame, pivot, 0.3), pivot), seen(frame, pivot)],
    ]) {
      expect(now[0]).toBeCloseTo(before[0], 9);
      expect(now[1]).toBeCloseTo(before[1], 9);
    }
  });

  it('turns around the vertical, and over the point no farther than nearly above it', () => {
    const quarter = turnAround(frame, [0, 0, 4], 90, 0);
    [20, 0, 4].forEach((c, i) => expect(quarter.position[i]).toBeCloseTo(c, 9));
    const elevation = (f: Frame) =>
      (Math.asin((f.position[2] - pivot[2]) / distance(f.position, pivot)) * 180) / Math.PI;
    expect(elevation(turnAround(frame, pivot, 0, 500))).toBeCloseTo(87, 9);
    expect(elevation(turnAround(frame, pivot, 0, -500))).toBeCloseTo(-87, 9);
    // From straight above only back down, with no jump.
    const above: Frame = { position: [3, 1, 8], forward: [0, 0, -1], up: [0, 1, 0] };
    expect(turnAround(above, pivot, 0, 5).position[2]).toBeCloseTo(8, 9);
    expect(elevation(turnAround(above, pivot, 0, -5))).toBeCloseTo(85, 9);
    // On the point itself there is no side to go to.
    expect(turnAround({ ...frame, position: pivot }, pivot, 10, 10).position).toEqual(pivot);
  });

  it('moves sideways with the pointer: what is at the point\'s depth follows it', () => {
    const moved = shift(frame, pivot, 0.1, -0.2, 60);
    expect(moved.forward).toBe(frame.forward);
    expect(seen(moved, pivot)[0]).toBeCloseTo(seen(frame, pivot)[0] + 0.1, 9);
    expect(seen(moved, pivot)[1]).toBeCloseTo(seen(frame, pivot)[1] - 0.2, 9);
  });

  it('is written into the scene file and read back', () => {
    const turned = turnAround(frame, pivot, 40, 10);
    const file = JSON.parse(withFrame(json, turned)) as SceneFile;
    const back = frameOf(file.camera);
    for (const key of ['position', 'forward', 'up'] as const) {
      back[key].forEach((c, i) => expect(c).toBeCloseTo(turned[key][i], 12));
    }
    expect(distance(file.camera.look_at, file.camera.position)).toBeCloseTo(
      distance(scene.camera.look_at, scene.camera.position),
      9,
    );
    expect(changeOf(json, JSON.stringify(file))).toBe('camera');
    expect(file.entities).toEqual(scene.entities);
  });
});

describe('what a ray is looked at from', () => {
  const ray = (points: Vec3[], focus: number | null): RayLine => ({ points, steps: [0], ending: 1, focus });

  it('is its focus, or for a straight ray to the sky a point as far along it as the scene is away', () => {
    const points: Vec3[] = [scene.camera.position, [0, 0, 4], [0, 1e4, 4]];
    expect(pivotOf(ray(points, 1), scene.camera)).toEqual([0, 0, 4]);
    const along = pivotOf(ray(points, null), scene.camera);
    expect(along[0]).toBeCloseTo(0, 9);
    expect(distance(along, scene.camera.position)).toBeCloseTo(
      distance(scene.camera.look_at, scene.camera.position),
      9,
    );
  });

  it('knows what a new scene changes for the rays drawn in it', () => {
    const with_ = (camera: object, more: object = {}) =>
      JSON.stringify({ ...scene, ...more, camera: { ...scene.camera, ...camera } });
    expect(changeOf(json, json)).toBe('none');
    expect(changeOf(json, with_({ vertical_fov_deg: 30 }))).toBe('zoom');
    expect(changeOf(json, with_({ position: [0, -9, 4] }))).toBe('camera');
    expect(changeOf(json, with_({}, { entities: [] }))).toBe('scene');
    expect(changeOf(json, '')).toBe('scene');
  });
});

describe('the lines in the picture', () => {
  const ahead: Frame = { position: [0, 0, 0], forward: [0, 1, 0], up: [0, 0, 1] };
  const view = new Projection(ahead, 90, 2, 1);

  it('puts points where a pinhole camera sees them, none behind it', () => {
    expect(rightOf(ahead)).toEqual([1, 0, 0]);
    expect(view.point([0, 5, 0])).toEqual([1, 0.5]);
    // Up and to the right, on the edge of a 90° picture.
    const [x, y] = view.point([5, 5, 5])!;
    expect(x).toBeCloseTo(1.5, 12);
    expect(y).toBeCloseTo(0, 12);
    expect(view.point([0, -5, 0])).toBeUndefined();
  });

  it('cuts a line where it passes the camera, and goes on where it comes back', () => {
    const parts = view.line([
      [1, 2, 0],
      [1, -2, 0],
      [-1, -2, 0],
      [-1, 2, 0],
    ]);
    expect(parts.map((part) => part.length)).toEqual([2, 2]);
    // Cut far outside the picture, on the side the line passed.
    expect(parts[0][1][0]).toBeGreaterThan(100);
    expect(parts[1][0][0]).toBeLessThan(-100);
    expect(view.line([[0, -1, 0], [0, -2, 0]])).toEqual([]);
  });

  it('outlines the horizon and the walls of round bubbles', () => {
    const entities = [
      { kind: 'black_hole', mass: 3 },
      { kind: 'warp_bubble', centre: [1, 2, 3], radius: 10 },
      { kind: 'warp_bubble', centre: [9, 9, 9], radius: 4, shape: 'heart' },
    ];
    const circles = outlinesOf({ ...scene, entities } as unknown as SceneFile);
    expect(circles).toHaveLength(6);
    for (const p of circles.slice(0, 3).flat()) expect(Math.hypot(...p)).toBeCloseTo(6, 9);
    for (const p of circles.slice(3).flat()) expect(distance(p, [1, 2, 3])).toBeCloseTo(10, 9);
  });
});
