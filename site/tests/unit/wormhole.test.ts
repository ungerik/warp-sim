// The flight through a wormhole (src/live/wormhole.ts): its path across the
// throat, the views and shapes on offer, the numbers beside the picture, and
// that the renderer takes every scene the controls can make.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { whereabouts, wormhole } from '../../src/components/wormhole';
import type { SceneFile } from '../../src/live/view';
import {
  advanceFlight,
  aimDeg,
  bodyDistance,
  clampWormholeView,
  DESTINATIONS,
  embeddingProfile,
  farReach,
  FLIGHT_REACH,
  flightSec,
  flyOn,
  flyTo,
  lookAround,
  MAX_REACH,
  mouthShare,
  poseOfWormhole,
  positionAt,
  profileAt,
  SHAPES,
  slideAlong,
  sphereRadius,
  timeAt,
  togglePlay,
  TUNNEL_RANGE,
  turnedBackDeg,
  viewOfWormholeScene,
  WIDTH_RANGE,
  wormholeSceneFor,
  wormholeStops,
} from '../../src/live/wormhole';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const demo: SceneFile = JSON.parse(readFileSync(join(site, 'public/demo/wormhole.json'), 'utf8'));
const wasm = join(site, 'src', 'wasm', 'warp_sim_bg.wasm');
const opening = viewOfWormholeScene(demo);
/** The same view on its way to a destination that is only a sky. */
const start = flyTo(opening, 'deep_sky');
const FLIGHT_SEC = flightSec(start);
/** The opening view on its way to each destination. */
const journeys = DESTINATIONS.map((d) => flyTo(start, d.id));

describe('the wormhole scene file', () => {
  it('opens four throat radii before the throat, in the first shape and at the first stop', () => {
    expect(opening).toMatchObject({ position: 4, yawDeg: 0, pitchDeg: 0, fovDeg: 75, gridSky: false, playing: true });
    expect(opening).toMatchObject(SHAPES[0].shape);
    expect(opening).toMatchObject({ destination: DESTINATIONS[0].id, lookBack: false });
    expect(wormhole.presets(opening)[0].apply(opening, demo)).toEqual({ ...opening, playing: false });
  });

  it('renders the opening view as the file it came from, which the poster shows', () => {
    const again = JSON.parse(wormholeSceneFor(demo, opening, 1280, 720)) as SceneFile;
    expect(again.entities).toEqual(demo.entities);
    expect(again.camera.position).toEqual(demo.camera.position);
    // look_at is another point on the same line of sight.
    expect(again.camera.look_at.slice(1)).toEqual([0, 0]);
    expect(again.camera.look_at[0]).toBeLessThan(5);
  });

  it('refuses a scene without a wormhole', () => {
    expect(() => viewOfWormholeScene({ ...demo, entities: [] })).toThrow('no wormhole');
  });
});

describe('the flight', () => {
  it('goes from the near side through the throat to the far side, slowest at the throat', () => {
    for (const view of journeys) {
      const sec = flightSec(view);
      expect(positionAt(0, view)).toBe(FLIGHT_REACH);
      expect(Object.is(positionAt(13, view), 0)).toBe(true);
      expect(positionAt(sec, view)).toBe(-farReach(view));
      const step = (t: number) => positionAt(t, view) - positionAt(t + 0.1, view);
      for (let t = 0; t < sec - 0.1; t += 0.5) expect(step(t)).toBeGreaterThan(0);
      expect(step(13)).toBeLessThan(step(6.5) / 2);
      // No jolt in the throat, however far the flight goes on.
      expect(step(13) / step(12.9)).toBeCloseTo(1, 1);
    }
  });

  it('knows the time of every position, so play goes on from where the reader is', () => {
    for (const view of journeys) {
      for (let t = 0.5; t < flightSec(view); t += 0.7) expect(timeAt(positionAt(t, view), view)).toBeCloseTo(t, 2);
      expect(timeAt(MAX_REACH, view)).toBe(0);
      expect(timeAt(-99, view)).toBe(flightSec(view));
    }
    const next = advanceFlight({ ...start, playing: true }, 0.05);
    expect(next.position).toBeLessThan(start.position);
    expect(next.position).toBeGreaterThan(start.position - 0.2);
  });

  it('keeps moving at sixty frames a second at both ends, where it starts from rest', () => {
    let view = { ...start, position: FLIGHT_REACH, playing: true };
    let frames = 0;
    while (view.playing && frames < 60 * 40) {
      view = advanceFlight(view, 1 / 60);
      frames += 1;
    }
    expect(view.position).toBe(-FLIGHT_REACH);
    expect(frames / 60).toBeGreaterThan(FLIGHT_SEC - 2);
    expect(frames / 60).toBeLessThan(FLIGHT_SEC + 2);
  });

  it('stops at the end, and plays again from the start', () => {
    const end = { ...start, position: -FLIGHT_REACH, playing: false };
    expect(advanceFlight(end, 0.05)).toBe(end);
    expect(togglePlay(end)).toMatchObject({ position: FLIGHT_REACH, playing: true });
    expect(togglePlay({ ...start, position: 1, playing: false })).toMatchObject({ position: 1, playing: true });
  });

  it('crosses the throat without a jump: the sheets meet at x = ±ρ, looking the same way', () => {
    const before = poseOfWormhole({ ...start, position: 1e-4, yawDeg: 30, pitchDeg: 10 });
    const after = poseOfWormhole({ ...start, position: -1e-4, yawDeg: 30, pitchDeg: 10 });
    expect([before.side, after.side]).toEqual(['near', 'far']);
    expect(before.position[0]).toBeCloseTo(1, 3);
    expect(after.position[0]).toBeCloseTo(-1, 3);
    for (let i = 0; i < 3; i += 1) {
      expect(before.look_at[i] - before.position[i]).toBeCloseTo(after.look_at[i] - after.position[i], 9);
    }
  });

  it('flies by the wheel through the throat and back, within its reach', () => {
    let view = { ...start, position: 0.5 };
    for (let i = 0; i < 12; i += 1) view = flyOn(view, 0.8);
    expect(view.position).toBeLessThan(-1);
    expect(view.playing).toBe(false);
    for (let i = 0; i < 100; i += 1) view = flyOn(view, 1.25);
    expect(view.position).toBe(MAX_REACH);
  });

  it('comes in to where the flight starts from farther out, without a jump', () => {
    let v = { ...start, position: 15, playing: true };
    for (let i = 0; i < 600 && v.position > FLIGHT_REACH; i += 1) {
      const next = advanceFlight(v, 1 / 60);
      expect(next.position).toBeLessThan(v.position);
      expect(v.position - next.position).toBeLessThan(0.2);
      v = next;
    }
    expect(v).toMatchObject({ position: FLIGHT_REACH, playing: true });
    expect(advanceFlight(v, 1 / 60).position).toBeLessThan(FLIGHT_REACH);
  });

  it('is at the end of a shorter flight when the destination changes farther out', () => {
    const out = { ...flyTo(start, 'black_hole'), position: -30, playing: true };
    expect(flyTo(out, 'deep_sky')).toMatchObject({ position: -FLIGHT_REACH, playing: false });
    expect(flyTo(out, 'gas_giant')).toMatchObject({ position: -farReach({ destination: 'gas_giant' }), playing: false });
    expect(flyTo({ ...out, position: -3 }, 'deep_sky')).toMatchObject({ position: -3, playing: true });
    // The same once the longer flight has ended there.
    const ended = { ...out, position: -farReach(out), playing: false };
    expect(flyTo(ended, 'deep_sky')).toMatchObject({ position: -FLIGHT_REACH, playing: false });
    // Flown there by hand, it stays.
    const parked = { ...flyTo(start, 'deep_sky'), position: -15, playing: false };
    expect(flyTo(parked, 'nebula')).toMatchObject({ position: -15, playing: false });
  });

  it('turns the camera back to the mouth once through, if asked to', () => {
    expect(turnedBackDeg({ ...start, position: 1 })).toBe(0);
    expect(turnedBackDeg({ ...start, position: -0.8 })).toBe(0);
    expect(turnedBackDeg({ ...start, position: -2.6 })).toBe(180);
    expect(turnedBackDeg({ ...start, position: -2.6, lookBack: false })).toBe(0);
    // Looking back is towards the throat, at the origin of the far side too.
    const back = poseOfWormhole({ ...start, position: -2.6 });
    expect(back.look_at[0]).toBeGreaterThan(back.position[0]);
  });
});

describe('arriving somewhere', () => {
  // metric::destination, which the renderer and the scene validator use.
  it('places the bodies where the renderer does', () => {
    const rust = readFileSync(join(site, '..', 'crates/metric/src/destination.rs'), 'utf8');
    const place = (name: string) => JSON.parse(new RegExp(`${name}: \\[f64; 3\\] = (.*);`).exec(rust)![1].replace(/\.0/g, ''));
    const number = (name: string) => Number(new RegExp(`${name}: f64 = (.*);`).exec(rust)![1]);
    const body = (id: string) => DESTINATIONS.find((d) => d.id === id)!.body!;
    expect(body('gas_giant')).toMatchObject({ at: place('GAS_GIANT_AT'), size: number('GAS_GIANT_RADIUS') });
    expect(body('black_hole')).toMatchObject({ at: place('BLACK_HOLE_AT'), size: number('BLACK_HOLE_MASS') });
  });

  it('comes ever nearer to the body with it in the middle of the picture', () => {
    // The gas giant is beside the mouth from the start.
    for (const view of journeys.filter((v) => v.destination === 'black_hole')) {
      expect(bodyDistance({ ...view, position: 1 })).toBeUndefined();
      const far = (position: number) => bodyDistance({ ...view, position })!;
      const { at } = DESTINATIONS.find((d) => d.id === view.destination)!.body!;
      const end = -farReach(view);
      expect(far(-1)).toBeGreaterThan(far(-10));
      expect(far(end)).toBeLessThan(far(-1) / 1.8);
      const pose = poseOfWormhole({ ...view, position: end });
      const x = -sphereRadius(view, end);
      const way = [at[0] - x, at[1], at[2]];
      const along = way.reduce((sum, w, i) => sum + w * (pose.look_at[i] - pose.position[i]), 0);
      expect(along / Math.hypot(...way)).toBeCloseTo(1, 9);
      // Asked to look back, it does not look at the body.
      expect(aimDeg({ ...view, position: end, lookBack: true })).toEqual({ yaw: 0, pitch: 0 });
    }
  });

  it('stays close above the gas giant’s ring, and ends looking back at the mouth', () => {
    const view = flyTo(start, 'gas_giant');
    const shader = readFileSync(join(site, '..', 'crates/render/shaders/env_wormhole.wgsl'), 'utf8');
    const vector = (name: string) =>
      new RegExp(`${name}: vec[23]f = vec[23]f\\((.*)\\);`).exec(shader)![1].split(',').map(Number);
    const { at, size } = DESTINATIONS.find((d) => d.id === 'gas_giant')!.body!;
    const [inner, outer] = vector('GIANT_RING');
    // Height above the ring's plane and distance from the axis, in the giant's radii.
    const overRing = (position: number) => {
      const from = [-sphereRadius(view, position) - at[0], -at[1], -at[2]].map((c) => c / size);
      const height = vector('GIANT_AXIS').reduce((sum, a, i) => sum + a * from[i], 0);
      return { height, out: Math.sqrt(Math.hypot(...from) ** 2 - height ** 2) };
    };
    const end = overRing(-farReach(view));
    expect(end.height * size).toBeGreaterThan(0.5);
    expect(end.height * size).toBeLessThan(1.2);
    expect(end.out).toBeGreaterThan(inner);
    expect(end.out).toBeLessThan(outer);
    // It never dips below the ring nor into the clouds on the way.
    for (let t = 14; t <= flightSec(view); t += 0.5) {
      const { height, out } = overRing(positionAt(t, view));
      expect(height).toBeGreaterThan(0);
      expect(Math.hypot(height, out)).toBeGreaterThan(1.2);
    }
    const pose = poseOfWormhole({ ...view, position: -farReach(view) });
    expect(pose.look_at[0] - pose.position[0]).toBeCloseTo(1, 9);
    // The turn is gentle and never doubles back.
    const yaw = (t: number) => aimDeg({ ...view, position: positionAt(t, view) }).yaw;
    for (let t = 14; t < flightSec(view) - 0.1; t += 0.1) {
      expect(yaw(t + 0.1)).toBeGreaterThanOrEqual(yaw(t));
      expect(yaw(t + 0.1) - yaw(t)).toBeLessThan(2);
    }
  });

  it('looks ahead to a body, and back to the mouth under a sky', () => {
    expect(flyTo(start, 'black_hole').lookBack).toBe(false);
    expect(flyTo(flyTo(start, 'gas_giant'), 'deep_sky').lookBack).toBe(true);
    // A sky has no arrival: the reader may fly on as far as on the near side.
    expect(clampWormholeView({ ...flyTo(start, 'nebula'), position: -50 }).position).toBe(-MAX_REACH);
    const names = (view: typeof start) => wormholeStops(start, view).map((s) => s.name);
    expect(names(flyTo(start, 'black_hole'))).toContain('Arrival');
    expect(names(start)).not.toContain('Arrival');
  });
});

describe('looking around', () => {
  it('turns right to +y and up to +z, and stops short of straight up', () => {
    const right = poseOfWormhole(lookAround(start, 90, 0));
    expect(right.look_at[1]).toBeCloseTo(1, 9);
    expect(poseOfWormhole(lookAround(start, 0, 30)).look_at[2]).toBeCloseTo(0.5, 9);
    expect(lookAround(start, 0, 500).pitchDeg).toBe(80);
    expect(lookAround(start, 200, 0).yawDeg).toBe(-160);
  });
});

describe('the numbers beside the picture', () => {
  // The film's r(l) as its paper defines it, before the integral is solved:
  // r = ρ + (2/π) ∫ arctan(2ξ/(πM)) dξ from 0 to |l| − a (James et al. 2015, eq. 5a).
  it('gives the radius of the published wormholes', () => {
    const { tunnelLength, lensingWidth } = SHAPES[0].shape;
    const m = lensingWidth / 1.42953;
    for (const l of [0.005, 0.1, 1, -4]) {
      const top = Math.max(Math.abs(l) - tunnelLength / 2, 0);
      const n = 20000;
      let sum = 0;
      for (let i = 0; i < n; i += 1) sum += Math.atan((2 * ((i + 0.5) * top)) / n / (Math.PI * m));
      expect(sphereRadius(SHAPES[0].shape, l)).toBeCloseTo(1 + ((2 / Math.PI) * sum * top) / n, 6);
    }
    expect(sphereRadius({ ...start, shape: 'ellis' }, -1)).toBeCloseTo(Math.SQRT2, 12);
  });

  it('shows half the sky of each universe in the throat, and less from farther off', () => {
    expect(mouthShare({ ...start, position: 0 })).toBe(0.5);
    expect(mouthShare({ ...start, position: 2 })).toBeLessThan(0.1);
    expect(mouthShare({ ...start, position: -2 })).toBe(mouthShare({ ...start, position: 2 }));
  });

  it('says where the camera is', () => {
    expect(whereabouts(4)).toBe('Near side, 4.00 ρ before the throat');
    expect(whereabouts(0)).toBe('In the throat, between the two universes');
    expect(whereabouts(-1.25)).toBe('Far side, 1.25 ρ past the throat');
  });
});

describe('the map', () => {
  it('draws true lengths: along the curve from sheet to sheet, dz² + dr² = dl²', () => {
    for (const { shape } of SHAPES) {
      const points = embeddingProfile(shape, 5, 400);
      expect(points).toHaveLength(801);
      expect(points[0]).toMatchObject({ l: 5 });
      expect(points[800]).toMatchObject({ l: -5 });
      let length = 0;
      for (let i = 1; i < points.length; i += 1) {
        expect(points[i].z).toBeGreaterThanOrEqual(points[i - 1].z);
        length += Math.hypot(points[i].z - points[i - 1].z, points[i].r - points[i - 1].r);
      }
      expect(length).toBeCloseTo(10, 6);
    }
    // Ellis's is the catenoid, z = asinh(l).
    const ellis = embeddingProfile(SHAPES[3].shape, 5, 2000);
    expect(ellis[4000].z).toBeCloseTo(Math.asinh(5), 3);
  });

  it('puts the dot between the curve’s points too, and at its ends beyond them', () => {
    const points = embeddingProfile(SHAPES[3].shape, 5, 100);
    for (const l of [5, 1.234, 0, -0.017, -5]) {
      const p = profileAt(points, l);
      expect(p.l).toBeCloseTo(l, 9);
      expect(p.r).toBeCloseTo(Math.hypot(1, l), 3);
      expect(p.z).toBeCloseTo(-Math.asinh(l), 3);
    }
    expect(profileAt(points, 7)).toEqual(points[0]);
    expect(profileAt(points, -36)).toEqual(points[200]);
  });

  it('drags the dot along the curve, through the throat and not across the gap', () => {
    for (const { name, shape } of SHAPES) {
      const points = embeddingProfile(shape, 5, 100);
      // Along the curve itself it follows the pointer all the way, and back.
      let l = 5;
      for (const to of [3, 1, 0.2, -0.2, -1, -3, -5, -2, 0, 4]) {
        const p = profileAt(points, to);
        l = slideAlong(points, l, p.r, p.z);
        expect(l, name).toBeCloseTo(to, 6);
      }
      // Past the edge of the map it stops there.
      expect(slideAlong(points, 4, 40, profileAt(points, 5).z), name).toBeCloseTo(5, 9);
    }
    // Where the sheets are close, a pointer on the other one leaves it on its own.
    for (const { name, shape } of SHAPES.slice(0, 2)) {
      const points = embeddingProfile(shape, 5, 100);
      const across = profileAt(points, -4);
      expect(slideAlong(points, 4, across.r, across.z), name).toBeGreaterThan(1);
    }
  });
});

describe('scenes the controls make', () => {
  it('scale with the file’s throat radius', () => {
    const big = {
      ...demo,
      entities: [{ ...(demo.entities[0] as object), throat_radius: 10, tunnel_length: 0.2, lensing_width: 2 }],
      camera: { ...demo.camera, position: [50, 0, 0] },
    } as SceneFile;
    const view = viewOfWormholeScene(big);
    expect(view).toEqual(opening);
    const scene = JSON.parse(wormholeSceneFor(big, { ...view, position: -1 }, 64, 36)) as SceneFile;
    expect(scene.camera.position).toEqual([-20, 0, 0]);
    expect(scene.entities[0]).toMatchObject({ throat_radius: 10, tunnel_length: 0.2, lensing_width: 2, camera_side: 'far' });
  });

  it('pass the Rust WASM scene validator all along the flight, at every stop and dial setting', async () => {
    expect(existsSync(wasm), 'run `npm run wasm` first').toBe(true);
    const mod = await import('../../src/wasm/warp_sim.js');
    mod.initSync({ module: readFileSync(wasm) });
    const check = (view: typeof start) => {
      const json = wormholeSceneFor(demo, view, 640, 360);
      expect(() => mod.scene_revision_id(json), json).not.toThrow();
    };
    for (const view of journeys) {
      for (let t = 0; t <= flightSec(view); t += 0.25) check({ ...view, position: positionAt(t, view) });
      for (const { stop } of wormholeStops(start, view)) {
        for (const { shape } of SHAPES) check(clampWormholeView({ ...view, ...stop, ...shape }));
      }
    }
    for (const tunnelLength of [-1, ...TUNNEL_RANGE, 0.01, 99, Number.NaN]) {
      for (const lensingWidth of [0, ...WIDTH_RANGE, 99]) {
        for (const position of [-99, 0, 99]) {
          for (const view of journeys) check(clampWormholeView({ ...view, tunnelLength, lensingWidth, position }));
        }
      }
    }
    check({ ...start, gridSky: true });
  });
});
