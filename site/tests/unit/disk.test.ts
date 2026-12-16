// The Interstellar view's camera (src/live/disk.ts): Demo 1's orbit camera
// plus the hole's spin and the disk's look. The scene file opens at the
// film's camera with the film look, the dials change only what they name,
// every view becomes a scene the Rust validator accepts, and the inner edge
// the page quotes is the renderer's.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import {
  applyDiskPreset,
  clampSpin,
  DISK_FOV_RANGE,
  diskLimits,
  diskPresetsFor,
  diskSceneFor,
  FILM_DISTANCE,
  FILM_ELEVATION_DEG,
  FILM_SPIN,
  iscoRadius,
  nearestDistance,
  SPIN_RANGE,
  viewOfDiskScene,
  withSpin,
} from '../../src/live/disk';
import { CAMERA_DISTANCE_RANGE, type SceneFile, withFov, zoom } from '../../src/live/view';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const demo: SceneFile = JSON.parse(readFileSync(join(site, 'public/demo/interstellar.json'), 'utf8'));
const wasm = join(site, 'src', 'wasm', 'warp_sim_bg.wasm');
const limits = diskLimits(demo, FILM_SPIN);

interface Hole {
  spin: number;
  disk: { film_look?: boolean; inner_radius?: number; outer_radius: number };
}
const holeIn = (json: string) => (JSON.parse(json) as { entities: Hole[] }).entities[0];

describe('the Interstellar scene file', () => {
  // Value: protects=the figure opens where the page says, at the film's camera, spin and look; fails_when=the scene file and the preset drift apart, or the file loses its film look; why_new=new demo; seam=viewOfDiskScene; no_claim=the picture
  it("opens at the film's camera, spin and look", () => {
    const view = viewOfDiskScene(demo);
    expect(view.distance).toBeCloseTo(FILM_DISTANCE, 9);
    expect(view.elevationDeg).toBeCloseTo(FILM_ELEVATION_DEG, 9);
    expect(view.fovDeg).toBe(16);
    expect(view.spin).toBe(FILM_SPIN);
    expect(view.filmLook).toBe(true);
    const film = diskPresetsFor(view).find((p) => p.name.startsWith('The film'));
    expect(film?.camera.distance).toBe(FILM_DISTANCE);
    expect(film?.camera.elevationDeg).toBe(FILM_ELEVATION_DEG);
  });
});

describe('the disk dials', () => {
  // Value: protects=each dial writes only its own field into the scene, and film_look is left out when off so the physical scene's revision id is the canonical one; fails_when=the spin or look is dropped, the camera moves with the spin, or film_look: false is written; why_new=new dials; seam=diskSceneFor; no_claim=-
  it('change only the spin and the look in the scene', () => {
    const view = viewOfDiskScene(demo);
    const spun = withSpin(view, 0.9, demo);
    const physical = { ...spun, filmLook: false };
    const film = holeIn(diskSceneFor(demo, view, 640, 360));
    const shifted = holeIn(diskSceneFor(demo, physical, 640, 360));
    expect(film.spin).toBe(0.6);
    expect(film.disk.film_look).toBe(true);
    expect(shifted.spin).toBe(0.9);
    expect('film_look' in shifted.disk).toBe(false);
    expect(shifted.disk.outer_radius).toBe(film.disk.outer_radius);
    // The inner edge is left to the renderer, so it follows the spin.
    expect('inner_radius' in shifted.disk).toBe(false);
    const camera = (json: string) => (JSON.parse(json) as SceneFile).camera;
    expect(camera(diskSceneFor(demo, physical, 640, 360))).toEqual(
      camera(diskSceneFor(demo, view, 640, 360)),
    );
  });

  // Value: protects=the spin stays where the renderer traces it cleanly and on the slider's steps; fails_when=a spin of 1 (extremal, no horizon in f32) or NaN reaches the scene; why_new=new dial; seam=clampSpin; no_claim=-
  it('keep the spin inside its range, to the slider’s step', () => {
    expect(clampSpin(2)).toBe(SPIN_RANGE[1]);
    expect(clampSpin(-0.5)).toBe(SPIN_RANGE[0]);
    expect(clampSpin(0.123)).toBe(0.12);
    expect(clampSpin(Number.NaN)).toBe(FILM_SPIN);
  });

  // Value: protects=the film's 16° shot is reachable although Demo 1 stops at 30°; fails_when=the disk view clamps to FOV_RANGE; why_new=Limits.fov is new; seam=withFov; no_claim=-
  it("allow the film's narrow field of view", () => {
    const view = viewOfDiskScene(demo);
    expect(withFov(view, 12, limits).fovDeg).toBe(12);
    expect(withFov(view, 1, limits).fovDeg).toBe(DISK_FOV_RANGE[0]);
    expect(withFov(view, 179, limits).fovDeg).toBe(DISK_FOV_RANGE[1]);
  });

  // Value: protects=presets move the camera, not the reader's spin and look; fails_when=a preset resets the dials; why_new=new presets; seam=applyDiskPreset; no_claim=-
  it('keep the spin and look across presets', () => {
    const view = { ...withSpin(viewOfDiskScene(demo), 0.95, demo), filmLook: false };
    for (const preset of diskPresetsFor(view)) {
      const moved = applyDiskPreset(view, preset, limits);
      expect([moved.spin, moved.filmLook]).toEqual([0.95, false]);
      expect(moved.distance).toBeGreaterThan(2);
    }
  });
});

describe('the nearest camera', () => {
  // Value: protects=the near limit grows with the spin's ergosphere and is Demo 1's without spin; a spin raised under a close camera moves it out; fails_when=the near limit ignores the spin (code review: zooming in at spin 0.6 stopped at 2.001 M, inside the ergosphere, and the figure refused the view); why_new=only the scene file's own camera was checked; seam=nearestDistance; no_claim=-
  it('stays outside the ergosphere at every spin', () => {
    expect(nearestDistance(0)).toBeCloseTo(CAMERA_DISTANCE_RANGE[0], 12);
    for (const spin of [0.3, FILM_SPIN, SPIN_RANGE[1]]) {
      // The ergosphere's widest point, its equator, in Kerr-Schild distance.
      expect(nearestDistance(spin)).toBeGreaterThan(Math.sqrt(4 + spin * spin));
      expect(diskLimits(demo, spin).near).toBe(nearestDistance(spin));
    }
    const close = zoom({ ...viewOfDiskScene(demo), spin: 0 }, 0, diskLimits(demo, 0));
    expect(close.distance).toBeCloseTo(CAMERA_DISTANCE_RANGE[0], 6);
    expect(withSpin(close, SPIN_RANGE[1], demo).distance).toBe(nearestDistance(SPIN_RANGE[1]));
  });
});

describe('the inner edge the page quotes', () => {
  // Value: protects=the caption's "3.83 M at this spin" and the slider's readout match the renderer's ISCO (metric::kerr_prograde_isco_radius); fails_when=the TS copy of the BPT formula drifts; why_new=new helper; seam=iscoRadius; no_claim=-
  it('is the prograde ISCO of Bardeen, Press and Teukolsky', () => {
    expect(iscoRadius(0)).toBeCloseTo(6, 12);
    expect(iscoRadius(0.6)).toBeCloseTo(3.829069, 5);
    expect(iscoRadius(0.9)).toBeCloseTo(2.320883, 5);
  });
});

describe('every disk view', () => {
  // Value: protects=whatever the reader does, the scene the view sends is one the Rust validator accepts (a refused scene stops the live figure); fails_when=a dial writes a field or value scene::parse rejects; why_new=new model; seam=the built bindings' scene_revision_id; no_claim=the GPU accepting it (the WebGPU tests)
  it('is a scene the validator accepts', async () => {
    expect(existsSync(wasm), 'run `npm run wasm` first').toBe(true);
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    const start = viewOfDiskScene(demo);
    for (const preset of diskPresetsFor(start)) {
      for (const spin of [SPIN_RANGE[0], FILM_SPIN, SPIN_RANGE[1]]) {
        for (const filmLook of [true, false]) {
          const view = { ...withSpin(applyDiskPreset(start, preset, limits), spin, demo), filmLook };
          const json = diskSceneFor(demo, view, 640, 360);
          expect(() => bindings.scene_revision_id(json), `${preset.name} ${spin} ${filmLook}`).not.toThrow();
        }
      }
    }
  });

  // Value: protects=the closest the reader can zoom, at any spin and height above the disk, is a camera the validator accepts (outside the Kerr ergosphere); fails_when=the near limit falls inside the ergosphere at some spin or elevation; why_new=code review found the zoom stopping inside it; seam=the built bindings' scene_revision_id; no_claim=how the GPU renders so close
  it('zoomed all the way in is a scene the validator accepts', async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    for (const spin of [SPIN_RANGE[0], 0.3, FILM_SPIN, 0.9, SPIN_RANGE[1]]) {
      for (const elevationDeg of [0, 3.44, 45, 85]) {
        const view = zoom({ ...viewOfDiskScene(demo), spin, elevationDeg }, 0, diskLimits(demo, spin));
        const json = diskSceneFor(demo, view, 640, 360);
        expect(() => bindings.scene_revision_id(json), `spin ${spin}, ${elevationDeg}°`).not.toThrow();
      }
    }
  });
});
