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
  const ray = (points: Vec3[], focus: number | null): RayLine => ({
    points,
    steps: points.map((_, i) => i),
    taken: points.length - 1,
    ending: 1,
    focus,
  });

  it('is its focus, or for a straight ray to the sky a point as far along it as the scene is away', () => {
    const points: Vec3[] = [scene.camera.position, [0, 0, 4], [0, 1e4, 4]];
    expect(pivotOf(ray(points, 1), scene)).toEqual([0, 0, 4]);
    const along = pivotOf(ray(points, null), scene);
    expect(along[0]).toBeCloseTo(0, 9);
    expect(distance(along, scene.camera.position)).toBeCloseTo(
      distance(scene.camera.look_at, scene.camera.position),
      9,
    );
    // Through a wormhole from its very throat, a ray has no line: ahead.
    pivotOf(ray([scene.camera.position], null), scene).forEach((c, i) =>
      expect(c).toBeCloseTo(scene.camera.look_at[i], 9),
    );
  });

  it('is the place on the accretion disk a ray shone from, though it goes on through it', () => {
    const [mass, spin] = [2, 0.6];
    const withDisk = (disk: object) =>
      ({ ...scene, entities: [{ kind: 'black_hole', mass, spin, disk }] }) as unknown as SceneFile;
    // Down through the plane 12 from the axis, up again 30 from it.
    const points: Vec3[] = [[0, -20, 8], [0, -4, -8], [0, 30, 0], [0, 60, 9]];
    const close = (p: Vec3, q: Vec3) => p.forEach((c, i) => expect(c).toBeCloseTo(q[i], 9));
    close(pivotOf(ray(points, 1), withDisk({ outer_radius: 40 })), [0, -12, 0]);
    // The inner edge at Boyer-Lindquist radius r is √(r² + a²) from the axis.
    const edge = Math.sqrt(12 ** 2 - (spin * mass) ** 2);
    close(pivotOf(ray(points, 1), withDisk({ inner_radius: edge - 1e-6, outer_radius: 40 })), [0, -12, 0]);
    close(pivotOf(ray(points, 1), withDisk({ inner_radius: edge + 1e-6, outer_radius: 40 })), [0, 30, 0]);
    // Without a crossing on the disk, the bend.
    close(pivotOf(ray(points, 1), withDisk({ outer_radius: 9 })), points[1]);
    // Matching the GPU shader's cubic Hermite crossing, onDisk follows the
    // subdivided curve rather than only the straight chord between steps.
    const curved = { ...ray([[0, -20, 8], [0, -14, -1], [0, -4, -8]], 1), steps: [0, 2] };
    close(pivotOf(curved, withDisk({ outer_radius: 40 })), [0, -20 + (6 * 8) / 9, 0]);
    // Nor is a camera in the plane seen crossing it.
    close(pivotOf(ray([[0, -20, 0], [0, -4, -8]], 1), withDisk({ outer_radius: 40 })), [0, -4, -8]);
  });

  it('knows what a new scene changes for the rays drawn in it', () => {
    const with_ = (camera: object, more: object = {}) =>
      JSON.stringify({ ...scene, ...more, camera: { ...scene.camera, ...camera } });
    expect(changeOf(json, json)).toBe('none');
    expect(changeOf(json, with_({ vertical_fov_deg: 30 }))).toBe('look');
    const dressed = (hole: object, more: object = {}) =>
      with_({}, { sky: { r_sky: 1e4, pattern: 'stars' }, entities: [{ kind: 'black_hole', disk: hole }], ...more });
    const disk = dressed({ outer_radius: 20 });
    expect(changeOf(disk, dressed({ outer_radius: 20, film_look: true }))).toBe('look');
    expect(changeOf(disk, dressed({ outer_radius: 20 }, { sky: { r_sky: 1e4, pattern: 'numbered_grid' } }))).toBe('look');
    expect(changeOf(disk, dressed({ outer_radius: 21 }))).toBe('scene');
    const hull = (corona: boolean) => with_({}, { entities: [{ kind: 'hull', scale: 1, ...(corona && { corona }) }] });
    expect(changeOf(hull(false), hull(true))).toBe('look');
    const voyage = (doppler: boolean, distance: number) =>
      with_({}, { entities: [{ kind: 'voyage', doppler, distance }] });
    expect(changeOf(voyage(true, 1), voyage(false, 1))).toBe('look');
    expect(changeOf(voyage(true, 1), voyage(true, 2))).toBe('scene');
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

  it('outlines a spinning horizon smaller, and flat at the poles', () => {
    const entities = [{ kind: 'black_hole', mass: 2, spin: 0.8 }];
    const points = outlinesOf({ ...scene, entities } as unknown as SceneFile).flat();
    // r₊ = 2 (1 + 0.6), and a = 1.6 (Kerr-Schild coordinates).
    const [pole, a] = [3.2, 1.6];
    expect(Math.max(...points.map((p) => p[2]))).toBeCloseTo(pole, 9);
    for (const [x, y, z] of points) {
      expect((x * x + y * y) / (pole * pole + a * a) + (z * z) / (pole * pole)).toBeCloseTo(1, 9);
    }
  });

  it('outlines charged black holes, wormhole throats, and far-side wormhole bodies in wormhole coordinates', () => {
    const pair = [
      { kind: 'charged_black_hole', position: [1, 0, 0], mass: 0.5 },
      { kind: 'charged_black_hole', position: [-1, 0, 0], mass: 0.5 },
    ];
    const pairCircles = outlinesOf({ ...scene, entities: pair } as unknown as SceneFile);
    expect(pairCircles).toHaveLength(6);
    const expectedR = (0.03 * 0.5) / (1 + 0.5 / 2);
    for (const p of pairCircles.slice(0, 3).flat()) expect(distance(p, [1, 0, 0])).toBeCloseTo(expectedR, 9);

    // Long tunnel (tunnel_length = 4, lensing_width = 0.2): far black hole at flat [-62, 0, -5]
    // sits ~2.93 ρ farther out radially in wormhole chart coordinates (~[-64.92, 0, -5.235]).
    const longWh = {
      ...scene,
      sky: { r_sky: 1000, pattern: 'stars' },
      entities: [
        {
          kind: 'wormhole',
          shape: 'interstellar',
          throat_radius: 1,
          tunnel_length: 4,
          lensing_width: 0.2,
          camera_side: 'far',
          destination: 'black_hole',
        },
      ],
    } as unknown as SceneFile;
    const whCircles = outlinesOf(longWh);
    expect(whCircles).toHaveLength(6);
    for (const p of whCircles.slice(0, 3).flat()) expect(Math.hypot(...p)).toBeCloseTo(1, 9);
    const farHolePts = whCircles.slice(3).flat();
    const meanX = farHolePts.reduce((s, p) => s + p[0], 0) / farHolePts.length;
    const meanZ = farHolePts.reduce((s, p) => s + p[2], 0) / farHolePts.length;
    expect(meanX).toBeCloseTo(-64.92, 1);
    expect(meanZ).toBeCloseTo(-5.235, 1);

    // Switching a wormhole-to-black-hole scene to numbered_grid removes the far black hole:
    // changeOf must classify it as 'scene' and outlinesOf must omit the absent hole.
    const gridWh = { ...longWh, sky: { r_sky: 1000, pattern: 'numbered_grid' } } as unknown as SceneFile;
    expect(changeOf(JSON.stringify(longWh), JSON.stringify(gridWh))).toBe('scene');
    expect(outlinesOf(gridWh)).toHaveLength(3);

    // A ray crossing the far black hole's accretion disk 6 ρ from the centre (on the near side
    // of the hole in flat coords, i.e. x_flat = -56, z_flat = -5 -> wormhole x ≈ -58.92, z ≈ -5.26)
    // pivots on the disk in wormhole coordinates; under numbered_grid it does not pivot on a disk.
    const diskRay: RayLine = {
      points: [
        [-58.92, 0, -3],
        [-58.92, 0, -8],
      ],
      steps: [0, 1],
      taken: 1,
      ending: 12,
      focus: 1,
    };
    const diskPivot = pivotOf(diskRay, longWh);
    expect(diskPivot[2]).toBeCloseTo(-5.25, 1);
    expect(pivotOf(diskRay, gridWh)).toEqual([-58.92, 0, -8]);

    const waveA = JSON.stringify({ ...scene, entities: [{ kind: 'lattice', wave: { reference: true } }] });
    const waveB = JSON.stringify({ ...scene, entities: [{ kind: 'lattice', wave: { reference: false } }] });
    expect(changeOf(waveA, waveB)).toBe('look');

    // Black bounce: horizon R_h = a + √(4m² − a²) when a < 2m, throat a when a ≥ 2m.
    const bounceHorizon = {
      ...scene,
      entities: [{ kind: 'wormhole', shape: 'black_bounce', throat_radius: 1.2, mass: 1 }],
    } as unknown as SceneFile;
    const bounceThroat = {
      ...scene,
      entities: [{ kind: 'wormhole', shape: 'black_bounce', throat_radius: 2.5, mass: 1 }],
    } as unknown as SceneFile;
    for (const p of outlinesOf(bounceHorizon).flat()) expect(Math.hypot(...p)).toBeCloseTo(1.2 + 1.6, 9);
    for (const p of outlinesOf(bounceThroat).flat()) expect(Math.hypot(...p)).toBeCloseTo(2.5, 9);

    // Beacon and telescope changes only colour the picture and keep drawn rays.
    const withBeacon = JSON.stringify({
      ...bounceThroat,
      entities: [{ kind: 'wormhole', shape: 'black_bounce', throat_radius: 2.5, mass: 1, beacon: { from: [9, 0, 0], time: 5 } }],
    });
    expect(changeOf(JSON.stringify(bounceThroat), withBeacon)).toBe('look');
    const withTelescope = JSON.stringify({
      ...scene,
      entities: [{ kind: 'black_hole', disk: { outer_radius: 20, telescope: { beam_uas: 20 } } }],
    });
    const plainDisk = JSON.stringify({
      ...scene,
      entities: [{ kind: 'black_hole', disk: { outer_radius: 20 } }],
    });
    expect(changeOf(plainDisk, withTelescope)).toBe('look');
  });
});
