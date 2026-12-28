// The telescope figure's scenes (src/live/telescope.ts): the scene files on
// the site are what the figure sends for its opening views, the camera puts
// the hole's spin where the papers have it on the sky, and every control's
// limits hold.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import {
  ANGLE_RANGE,
  BEAM_RANGE,
  clampTelescopeView,
  FIELD_UAS,
  openingView,
  sameView,
  stillOf,
  type TargetId,
  TARGETS,
  telescopeCamera,
  telescopeSceneFor,
} from '../../src/live/telescope';
import type { SceneFile } from '../../src/live/view';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const file = (name: string): SceneFile => JSON.parse(readFileSync(join(site, `public/demo/${name}.json`), 'utf8'));
const base = file('telescope-m87');

/** Every number of `a` within 1e-8 of `b`'s, everything else equal. */
function expectClose(a: unknown, b: unknown, path = ''): void {
  if (typeof b === 'number') expect(Math.abs((a as number) - b), path).toBeLessThan(1e-8);
  else if (b !== null && typeof b === 'object') {
    expect(Object.keys(a as object).sort(), path).toEqual(Object.keys(b).sort());
    for (const [key, value] of Object.entries(b)) expectClose((a as Record<string, unknown>)[key], value, `${path}.${key}`);
  } else expect(a, path).toEqual(b);
}

describe('the telescope scenes', () => {
  // Value: protects=the stills beside the published images (and the README's) show what the live figure renders for the same settings; fails_when=a target's numbers, the camera or the field change without the scene files and their stills, or the other way round; why_new=the scenes are new; seam=none; no_claim=the stills' pixels (crates/cli/tests/demo_posters.rs)
  it.each(['m87', 'sgr-a'] as TargetId[])('%s: the scene files are the figure’s opening views', (target) => {
    for (const beam of [20, 0]) {
      const view = openingView(target, beam);
      const { poster } = stillOf(view);
      const name = poster.slice('demo/'.length, -'.png'.length);
      const built = JSON.parse(telescopeSceneFor(base, view, 720, 720)) as SceneFile;
      expectClose({ ...built, name }, file(name));
    }
  });

  // Value: protects=the fairness of the comparison: north is up and east is left on both pictures, so the spin axis must lie where the papers put it (M87*: 108° east of north, that is left and down, pointing away from us); fails_when=a handedness slip mirrors the picture, which would put the bright side in the north; why_new=the camera is new; seam=none; no_claim=which side is bright (crates/render/tests/gpu_telescope.rs)
  it('turns the camera so the spin axis lies where it does on the sky', () => {
    for (const target of Object.values(TARGETS)) {
      const { position, up } = telescopeCamera(target, 40, 200);
      const forward = position.map((p) => -p / 200);
      const right = [
        forward[1] * up[2] - forward[2] * up[1],
        forward[2] * up[0] - forward[0] * up[2],
        forward[0] * up[1] - forward[1] * up[0],
      ];
      expect(Math.hypot(...up)).toBeCloseTo(1, 12);
      expect(up.reduce((s, u, k) => s + u * forward[k], 0)).toBeCloseTo(0, 12);
      // The spin is +z: its parts on the picture, up and to the left.
      const angle = (Math.atan2(-right[2], up[2]) * 180) / Math.PI;
      expect(angle).toBeCloseTo(target.spinPositionAngleDeg, 9);
      // Towards us or away, and at the angle asked for.
      expect(-forward[2]).toBeCloseTo((target.spinAway ? -1 : 1) * Math.cos((40 * Math.PI) / 180), 12);
    }
  });

  // Value: protects=both pictures have one scale: ours spans the 128 µas the published ones are cut to; fails_when=the field of view loses the hover observer's factor or a target's angle; why_new=the field is new; seam=Synge's 1966 formula for the angle of the shadow, written here; no_claim=the renderer's own scale (crates/render/tests/gpu_telescope.rs)
  it('spans 128 microarcseconds', () => {
    for (const target of Object.values(TARGETS)) {
      const { fovDeg } = telescopeCamera(target, 30, 200);
      // The shadow of a hole without spin, from 200 M and from far away.
      const near = Math.tan(Math.asin((Math.sqrt(27) / 200) * Math.sqrt(1 - 2 / 200)));
      const share = near / Math.tan((fovDeg * Math.PI) / 360);
      const expected = (Math.sqrt(27) * target.gravitationalRadiusUas) / (FIELD_UAS / 2);
      expect(Math.abs(share / expected - 1)).toBeLessThan(1e-3);
    }
  });

  // Value: protects=no control makes a scene the renderer refuses, and the poster stands in for the nearest still; fails_when=a slider's range passes the scene's limits, or a view between the stills claims to be one; why_new=the controls are new; seam=none; no_claim=none
  it('keeps every view in range and finds its still', () => {
    const wild = clampTelescopeView({ target: 'm87', beamUas: 1e9, angleDeg: -5, spin: Number.NaN });
    expect(wild).toEqual({ target: 'm87', beamUas: BEAM_RANGE[1], angleDeg: ANGLE_RANGE[0], spin: 0.8 });
    expect(stillOf(openingView('sgr-a')).poster).toBe('demo/telescope-sgr-a.png');
    expect(stillOf({ ...openingView('m87'), beamUas: 3 }).poster).toBe('demo/telescope-m87-sharp.png');
    expect(sameView(openingView('m87'), stillOf(openingView('m87')).view)).toBe(true);
    const own = { ...openingView('m87'), beamUas: 12 };
    expect(sameView(own, stillOf(own).view)).toBe(false);
    expect(() => telescopeSceneFor(file('interstellar'), own, 720, 720)).toThrow('telescope');
  });
});
