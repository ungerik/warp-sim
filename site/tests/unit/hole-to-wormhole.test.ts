// The camera and scenes of the hole-to-wormhole page
// (src/live/hole-to-wormhole.ts), the numbers in its table, and that the
// renderer takes every scene its controls can make.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { pickedRay } from '../../src/components/bounce-canvas';
import { holeToWormhole, measurements } from '../../src/components/hole-to-wormhole';
import { criticalImpact, REGIMES, sightAngle } from '../../src/live/black-bounce';
import {
  advance,
  angleAt,
  bounceSceneFor,
  CAMERA_RHO,
  centreOf,
  clampBounceView,
  dropBeacon,
  durationOf,
  lookAside,
  moveBy,
  PACE,
  paceOf,
  toggleBeacon,
  viewOfBounceScene,
  withMode,
  withThroat,
} from '../../src/live/hole-to-wormhole';
import type { SceneFile } from '../../src/live/view';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const still = (name: string) => readFileSync(join(site, 'public/demo', name), 'utf8');
const demo: SceneFile = JSON.parse(still('hole-to-wormhole.json'));
const wasm = join(site, 'src', 'wasm', 'warp_sim_bg.wasm');
const opening = viewOfBounceScene(demo);

describe('the scene file', () => {
  it('opens on the two-way wormhole, following the light', () => {
    expect(opening).toMatchObject({ throat: 2.5, mode: 'follow', fovDeg: 50, playing: false, gridSky: false });
    expect(holeToWormhole.presetOf?.(opening)).toBe('Two-way wormhole');
  });

  it('is what the figure renders for its opening view', () => {
    const { entities, camera } = JSON.parse(bounceSceneFor(demo, opening, 1280, 720));
    expect(entities).toEqual(demo.entities);
    demo.camera.look_at.forEach((v, i) => expect(camera.look_at[i]).toBeCloseTo(v, 9));
    demo.camera.position.forEach((v, i) => expect(camera.position[i]).toBeCloseTo(v, 9));
  });

  it('has the plain black hole where the comparison lays its still', () => {
    // The still behind the divider and the live picture are the same camera's.
    const plain: SceneFile = JSON.parse(still('hole-to-wormhole-plain.json'));
    const live = JSON.parse(bounceSceneFor(demo, withThroat(withMode(opening, 'compare'), 0), 1280, 720));
    expect(live.entities).toEqual(plain.entities);
    live.camera.position.forEach((v: number, i: number) => expect(v).toBeCloseTo(plain.camera.position[i], 9));
    expect(live.camera.vertical_fov_deg).toBe(plain.camera.vertical_fov_deg);
    expect(live.camera.look_at[1]).toBe(0);
  });
});

describe('the picture and the map', () => {
  it('agree on where the hole is and on which side a pixel looks', () => {
    for (const mode of ['follow', 'compare'] as const) {
      const view = withMode(opening, mode);
      const centre = centreOf(view);
      expect(angleAt(view, centre)).toBeCloseTo(0, 6);
      expect(angleAt(view, { x: centre.x + 0.1, y: 0.5 })).toBeGreaterThan(0);
      expect(angleAt(view, { x: centre.x - 0.1, y: 0.5 })).toBeLessThan(0);
    }
    expect(lookAside(withMode(opening, 'compare'))).toBe(0);
  });

  it('mean the same direction by it: the camera’s frame is the metric’s', () => {
    // The scene's look_at as the renderer's camera reads it: lengths of the
    // metric at the camera, in the rest space of the clock there.
    for (const throat of [0, 1.2, 2, 2.5, 4]) {
      const view = withThroat(opening, throat);
      const { entities, camera } = JSON.parse(bounceSceneFor(demo, view, 640, 360));
      const a = entities[0].throat_radius;
      const [x] = camera.position;
      const rho = Math.hypot(x - a, a);
      const ahead = (x - camera.look_at[0]) / Math.sqrt(1 - 2 / rho);
      const across = (camera.look_at[1] * rho) / x;
      expect(Math.atan2(across, ahead), `a = ${throat}`).toBeCloseTo(lookAside(view), 9);
    }
  });

  it('follow the pixel pointed at to the sky it shows', () => {
    const centre = centreOf(opening);
    const at = (x: number, throat = 2.5) => pickedRay({ ...opening, throat, pick: { x, y: 0.5 } })?.origin;
    expect(at(centre.x)).toBe('far');
    expect(at(centre.x, 1)).toBe('none');
    expect(at(0.9)).toBe('near');
    // The map's edge between them is the disc's.
    const edge = sightAngle(criticalImpact(2.5), CAMERA_RHO);
    let [lo, hi] = [centre.x, 0.9];
    for (let i = 0; i < 30; i++) {
      const mid = 0.5 * (lo + hi);
      if (angleAt(opening, { x: mid, y: 0.5 }) < edge) lo = mid;
      else hi = mid;
    }
    expect(at(lo - 0.01)).toBe('far');
    expect(at(hi + 0.01)).toBe('near');
  });

  it('hovers without a button held, and lets go outside the picture', () => {
    const over = holeToWormhole.point!(opening, { x: 0.3, y: 0.4 }, demo);
    expect(over.pick).toEqual({ x: 0.3, y: 0.4 });
    expect(holeToWormhole.point!(over, undefined, demo).pick).toBeUndefined();
    const comparing = withMode(opening, 'compare');
    expect(holeToWormhole.point!(comparing, { x: 0.3, y: 0.4 }, demo)).toBe(comparing);
  });
});

describe('the controls', () => {
  it('drop, play, pause and drop again', () => {
    const dropped = withMode(opening, 'beacon');
    expect(dropped).toMatchObject({ mode: 'beacon', time: 0, playing: true });
    const later = advance(dropped, 0.05);
    expect(later.time).toBeCloseTo(0.05 * PACE, 9);
    expect(toggleBeacon(later).playing).toBe(false);
    const over = advance({ ...dropped, time: durationOf(2.5) - 0.01 }, 1);
    expect(over).toMatchObject({ time: durationOf(2.5), playing: false });
    expect(toggleBeacon(over)).toMatchObject({ time: 0, playing: true });
    // Just above a = 2 m it is wound forward, to end while someone still looks.
    expect(paceOf(durationOf(2.5))).toBe(PACE);
    expect(durationOf(2.09)).toBeGreaterThan(300);
    expect(durationOf(2.09) / paceOf(durationOf(2.09))).toBeCloseTo(36, 6);
    // Another tunnel, another beacon.
    expect(withThroat({ ...later, playing: false }, 1.2)).toMatchObject({ throat: 1.2, time: 0, playing: true });
  });

  it('keep the magnification from the light to the beacon and back, but not across the comparison', () => {
    const near = clampBounceView({ ...opening, fovDeg: 30 });
    const beacon = withMode(near, 'beacon');
    expect(beacon.fovDeg).toBe(30);
    expect(withMode(beacon, 'follow').fovDeg).toBe(30);
    const comparing = withMode(near, 'compare');
    expect(comparing.fovDeg).toBe(50);
    expect(withMode({ ...comparing, fovDeg: 30 }, 'follow').fovDeg).toBe(50);
  });

  it('drag what the mode shows', () => {
    expect(moveBy(withMode(opening, 'compare'), 0.2, 0).divider).toBeCloseTo(0.7);
    expect(moveBy(withMode(opening, 'compare'), 2, 0).divider).toBe(1);
    expect(moveBy(opening, 0.1, 0.1).pick!.x).toBeCloseTo(centreOf(opening).x + 0.1);
    expect(moveBy(dropBeacon(opening), 0.1, 0)).toMatchObject({ time: 6, playing: false });
  });

  it('show the beacon only while it is the subject, and only once light of it can be seen', () => {
    const entity = (view: typeof opening) => JSON.parse(bounceSceneFor(demo, view, 640, 360)).entities[0];
    expect(entity(opening).beacon).toBeUndefined();
    expect(entity(dropBeacon(opening)).beacon).toBeUndefined();
    const under = entity({ ...dropBeacon(opening), time: 40 });
    expect(under.beacon.time).toBeGreaterThan(0);
    expect(under.beacon.from[1]).toBeGreaterThan(0);
  });
});

describe('the table', () => {
  it('says "the same" of all but the bending of light while a horizon hides the tunnel', () => {
    for (const a of [0.5, 1.2, 2]) {
      const differ = measurements(a).filter((r) => r.plain !== r.here);
      expect(differ.filter((r) => !r.hidden).map((r) => r.what)).toEqual(
        ['How far starlight aimed to pass 10 m from the centre is bent'],
      );
      expect(differ.filter((r) => r.hidden)).toHaveLength(2);
    }
    expect(measurements(0).every((r) => r.plain === r.here)).toBe(true);
  });

  it('hides nothing once the horizon is gone, and keeps the window its size', () => {
    const rows = measurements(2.5);
    expect(rows.some((r) => r.hidden)).toBe(false);
    expect(rows[0].here).toBe(rows[0].plain);
    expect(measurements(3.6)[0].here).not.toBe(rows[0].plain);
  });
});

describe('the renderer', () => {
  it('takes every scene the controls can make', async () => {
    expect(existsSync(wasm), 'run `npm run wasm` first').toBe(true);
    const { initSync, scene_revision_id } = await import('../../src/wasm/warp_sim.js');
    initSync({ module: readFileSync(wasm) });
    const widths = [0, 0.01, 0.02, 0.5, 1.99, 2, 2.01, 2.02, 2.99, 3, 4, ...REGIMES.map((r) => r.at)];
    for (const throat of widths) {
      for (const mode of ['follow', 'compare'] as const) {
        for (const gridSky of [false, true]) {
          const view = clampBounceView({ ...withThroat(withMode(opening, mode), throat), gridSky });
          expect(() => scene_revision_id(bounceSceneFor(demo, view, 640, 360)), `a = ${throat}, ${mode}`).not.toThrow();
        }
      }
      const dropped = withThroat(dropBeacon(opening), throat);
      for (const time of [0, 10, 30, 60, 160]) {
        const view = clampBounceView({ ...dropped, time });
        expect(() => scene_revision_id(bounceSceneFor(demo, view, 640, 360)), `a = ${throat}, T = ${time}`).not.toThrow();
      }
    }
  });
});
