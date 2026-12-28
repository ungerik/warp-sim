// The two-black-holes demo's model (src/live/two-black-holes.ts): the
// opening scene file, what the sliders make of the holes, the camera's
// limits around them, and that the renderer's own scene validation (WASM)
// takes every preset and the corners of the sliders' range.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import {
  applyPairPreset,
  clampPairView,
  lookByKey,
  PAIR_FOV_RANGE,
  pairLimits,
  pairPresetsFor,
  pairSceneFor,
  type PairView,
  SEPARATION_RANGE,
  SHARE_RANGE,
  viewOfPairScene,
} from '../../src/live/two-black-holes';
import { type SceneFile, zoom } from '../../src/live/view';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const demo: SceneFile = JSON.parse(readFileSync(join(site, 'public/demo/two-black-holes.json'), 'utf8'));
const wasm = join(site, 'src', 'wasm', 'warp_sim_bg.wasm');
const start = viewOfPairScene(demo);

interface Hole {
  id: string;
  mass: number;
  position: [number, number, number];
}
const holes = (view: PairView): Hole[] => JSON.parse(pairSceneFor(demo, view, 640, 360)).entities;
const length = (a: number[]) => Math.hypot(...a);

describe('the scene file', () => {
  it('opens on two equal holes seen from the side, their shadows coloured', () => {
    expect(start).toMatchObject({ separation: 2.4, bluePercent: 50, picture: 'captor', fovDeg: 45, flat: false });
    expect(start.distance).toBeCloseTo(14, 9);
    // Square to the line through the holes.
    expect(start.lineAzimuthDeg - start.azimuthDeg).toBeCloseTo(90, 9);
  });

  it('is what its own view makes, so the still and the first live frame are one scene', () => {
    const again = JSON.parse(pairSceneFor(demo, start, 1280, 720));
    expect(again.sky).toEqual(demo.sky);
    holes(start).forEach((hole, i) => {
      const file = demo.entities[i] as Hole;
      expect(hole.id).toBe(file.id);
      expect(hole.mass).toBe(file.mass);
      hole.position.forEach((c, axis) => expect(c).toBeCloseTo(file.position[axis], 10));
    });
  });

  it('refuses a scene without exactly two holes', () => {
    expect(() => viewOfPairScene({ ...demo, entities: demo.entities.slice(1) })).toThrow(/not two/);
  });
});

describe('the sliders', () => {
  it('keep the total mass 1 and the centre of mass at the origin', () => {
    for (const separation of [0.2, 2.4, 8]) {
      for (const bluePercent of [10, 50, 73, 90]) {
        const [orange, blue] = holes({ ...start, separation, bluePercent });
        expect(orange.mass + blue.mass).toBeCloseTo(1, 12);
        expect(blue.mass).toBeCloseTo(bluePercent / 100, 12);
        const apart = orange.position.map((c, i) => blue.position[i] - c);
        expect(length(apart)).toBeCloseTo(separation, 10);
        orange.position.forEach((c, i) =>
          expect(orange.mass * c + blue.mass * blue.position[i]).toBeCloseTo(0, 10),
        );
      }
    }
  });

  it('push the camera out of the way of a hole that moves towards it', () => {
    const near = clampPairView({ ...start, separation: 1, distance: 0 }, demo);
    expect(near.distance).toBe(2.2);
    const wide = clampPairView({ ...near, separation: 8, bluePercent: 10 }, demo);
    // The blue hole is 7.2 M out.
    expect(wide.distance).toBeCloseTo(8.4, 9);
    expect(zoom(wide, 0.001, pairLimits(demo, wide)).distance).toBeCloseTo(8.4, 9);
  });

  it('leave the look-around keys a step that stays inside a telescope view', () => {
    expect(lookByKey(start, 5, 0, demo).yawDeg).toBeCloseTo(start.yawDeg + 5, 9);
    for (const fovDeg of [1, 4]) {
      const turned = lookByKey({ ...start, fovDeg }, 5, -5, demo);
      expect(turned.yawDeg - start.yawDeg).toBeCloseTo(fovDeg / 6, 9);
      expect(turned.pitchDeg - start.pitchDeg).toBeCloseTo(-fovDeg / 6, 9);
    }
  });

  it('stay in range', () => {
    const v = clampPairView({ ...start, separation: 99, bluePercent: 1, fovDeg: 0 }, demo);
    expect([v.separation, v.bluePercent, v.fovDeg]).toEqual([SEPARATION_RANGE[1], SHARE_RANGE[0], PAIR_FOV_RANGE[0]]);
  });

  it('flat space has no holes, and no shadows to colour', () => {
    const flat = JSON.parse(pairSceneFor(demo, { ...start, flat: true }, 640, 360));
    expect(flat.entities).toEqual([]);
    expect(flat.sky.pattern).toBe('stars');
  });
});

describe('the presets', () => {
  const presets = pairPresetsFor(start);

  it('start with the opening view and keep what the reader chose to see', () => {
    const moved = { ...start, distance: 50, separation: 5, picture: 'stars' as const, flat: true };
    const { azimuthDeg, ...back } = applyPairPreset(moved, presets[0], demo);
    const { azimuthDeg: opening, ...rest } = start;
    expect(back).toEqual({ ...rest, picture: 'stars', flat: true });
    // Wrapping the angle rounds its last bits.
    expect(azimuthDeg).toBeCloseTo(opening, 9);
  });

  it('are where they say: none is moved by the limits', () => {
    for (const preset of presets) {
      const view = applyPairPreset(start, preset, demo);
      for (const [key, value] of Object.entries(preset.view)) {
        expect(view[key as keyof typeof preset.view], `${preset.name}: ${key}`).toBeCloseTo(value, 9);
      }
    }
  });

  it('are what the stills on the page and in the README show', () => {
    const still = (name: string): SceneFile =>
      JSON.parse(readFileSync(join(site, `public/demo/two-black-holes/${name}.json`), 'utf8'));
    const stills: [string, string, PairView['picture']][] = [
      ['as-the-eye-sees-it', 'From the side', 'stars'],
      ['along-the-line', 'Along the line', 'captor'],
      ['shadows-in-shadows', 'Shadows in shadows', 'captor'],
      ['nearly-one', 'Nearly one', 'captor'],
    ];
    for (const [name, preset, picture] of stills) {
      const view = applyPairPreset({ ...start, picture }, presets.find((p) => p.name === preset)!, demo);
      const expected = JSON.parse(pairSceneFor(demo, view, 1280, 720));
      expect(still(name), name).toEqual({ ...expected, name: `two-black-holes-${name}` });
    }
  });

  it('look along the line through the holes from the blue side', () => {
    const along = presets.find((p) => p.name === 'Along the line')!;
    const view = applyPairPreset(start, along, demo);
    const camera = JSON.parse(pairSceneFor(demo, view, 640, 360)).camera.position as number[];
    const blue = holes(view)[1].position;
    const cos = camera.reduce((s, c, i) => s + c * blue[i], 0) / (length(camera) * length(blue));
    expect(cos).toBeCloseTo(1, 12);
  });
});

describe('the renderer’s own scene validation (WASM)', () => {
  it('takes every preset and every corner of the sliders, at the nearest camera', async () => {
    expect(existsSync(wasm), 'run `npm run wasm` first').toBe(true);
    const mod = await import('../../src/wasm/warp_sim.js');
    mod.initSync({ module: readFileSync(wasm) });
    const views = pairPresetsFor(start).map((p) => applyPairPreset(start, p, demo));
    for (const separation of SEPARATION_RANGE) {
      for (const bluePercent of SHARE_RANGE) {
        for (const picture of ['captor', 'stars', 'numbered_grid'] as const) {
          for (const flat of [false, true]) {
            views.push(
              clampPairView({ ...start, separation, bluePercent, picture, flat, distance: 0, azimuthDeg: 150 }, demo),
            );
          }
        }
      }
    }
    for (const view of views) {
      const json = pairSceneFor(demo, view, 1280, 720);
      expect(() => mod.scene_revision_id(json)).not.toThrow();
    }
  });
});
