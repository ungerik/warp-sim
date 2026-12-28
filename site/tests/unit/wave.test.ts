// The gravitational-wave demo's view model (src/live/wave.ts): the pair's
// timeline and numbers, the magnification's bound, and that every scene the
// controls can build passes the Rust validator.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { applyPreset, type SceneFile } from '../../src/live/view';
import {
  advanceWave,
  atEnd,
  clampWaveView,
  drawnMagnification,
  frequencyHz,
  magnificationRange,
  scrubTo,
  separationAt,
  SEPARATION_RANGE,
  SPACING_RANGE,
  strainAt,
  strainOneWavelengthUp,
  timelineEnd,
  togglePlaying,
  viewOfWaveScene,
  waveLimits,
  wavelengthAt,
  wavePresetsFor,
  waveSceneFor,
  type WaveView,
  withOrbit,
} from '../../src/live/wave';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const demo: SceneFile = JSON.parse(readFileSync(join(site, 'public/demo/gravitational-wave.json'), 'utf8'));
const limits = waveLimits(demo);
const start: WaveView = { ...viewOfWaveScene(demo), playing: true };

describe('the pair', () => {
  it('has the wavelength, strain and pitch of the quadrupole formula', () => {
    // Ω = 10^-1.5 at 10 M: the wavelength is π/Ω.
    expect(wavelengthAt(10)).toBeCloseTo(99.35, 2);
    expect(strainAt(10, wavelengthAt(10))).toBeCloseTo(0.001007, 6);
    // Ω/π over 20 suns' GM/c³ (98.5 µs).
    expect(frequencyHz(10, 20)).toBeCloseTo(102.2, 1);
  });

  it('shrinks to 6 M at the end of its timeline and stops there', () => {
    const orbit = { separation: 10, inspiral: true };
    expect(separationAt(orbit, 0)).toBe(10);
    expect(timelineEnd(orbit)).toBeCloseTo(781.25 * (1 - 0.6 ** 4), 6);
    expect(separationAt(orbit, timelineEnd(orbit))).toBeCloseTo(6, 9);
    expect(separationAt(orbit, 1e6)).toBeCloseTo(6, 9);
  });

  it('gives the strain the wave had when it left a shrinking orbit', () => {
    const steady = { separation: 10, inspiral: false };
    expect(strainOneWavelengthUp(steady, 0)).toBe(strainAt(10, wavelengthAt(10)));
    // At the stop the wavelength is 46.17 M; that long before, the holes were wider apart.
    const orbit = { separation: 10, inspiral: true };
    const end = timelineEnd(orbit);
    expect(strainOneWavelengthUp(orbit, end)).toBeCloseTo(1 / (separationAt(orbit, end - 46.171) * 46.171), 6);
    expect(strainOneWavelengthUp(orbit, end)).toBeLessThan(0.93 * strainAt(6, wavelengthAt(6)));
  });

  it('is never drawn with fewer than two and a half waves in the lattice', () => {
    expect(start.extent / wavelengthAt(SEPARATION_RANGE[1])).toBeGreaterThan(2.5);
  });
});

describe('playback', () => {
  it('wraps a steady orbit after one turn', () => {
    const end = timelineEnd(start);
    const v = advanceWave({ ...start, time: end - 1, speed: 40 }, 0.1);
    expect(v.time).toBeCloseTo(3, 9);
    expect(v.playing).toBe(true);
  });

  it('stops a shrinking orbit at its end, and plays it again from the start', () => {
    const v = withOrbit(start, { inspiral: true }, limits);
    expect(v.time).toBe(0);
    const stopped = advanceWave({ ...v, time: timelineEnd(v) - 1 }, 0.1);
    expect(stopped.playing).toBe(false);
    expect(atEnd(stopped)).toBe(true);
    expect(togglePlaying(stopped)).toMatchObject({ playing: true, time: 0 });
  });

  it('reaches the end from the last step of the timeline slider', () => {
    // From 7 M the timeline ends at 86.33 M, and the slider's last stop is 86.
    const v = withOrbit(start, { inspiral: true, separation: 7 }, limits);
    expect(atEnd(scrubTo(v, 86, limits))).toBe(true);
    expect(scrubTo(v, 85.5, limits)).toMatchObject({ time: 85.5, playing: false });
    expect(togglePlaying(scrubTo(v, 86, limits))).toMatchObject({ playing: true, time: 0 });
  });

  it('keeps the holes at their angle while the reader moves them apart', () => {
    const quarter = { ...start, time: timelineEnd(start) / 4 };
    const moved = withOrbit(quarter, { separation: 12 }, limits);
    expect(moved.time / timelineEnd(moved)).toBeCloseTo(0.25, 9);
  });
});

describe('the scenes the controls build', () => {
  it('lowers a magnification that would fold the lattice, and raises it again', () => {
    const close = withOrbit(start, { separation: 6 }, limits);
    expect(drawnMagnification(close)).toBe(35);
    expect(magnificationRange(close)).toEqual([0, 35]);
    expect(magnificationRange(start)).toEqual([0, 120]);
    expect(drawnMagnification(withOrbit(close, { separation: 10 }, limits))).toBe(60);
  });

  it('pass the Rust scene validator at every end of every control', async () => {
    const mod = await import('../../src/wasm/warp_sim.js');
    mod.initSync({ module: readFileSync(join(site, 'src/wasm/warp_sim_bg.wasm')) });
    const views: WaveView[] = [];
    for (const preset of wavePresetsFor(start)) views.push(applyPreset(start, preset, limits));
    for (const inspiral of [false, true]) {
      for (const separation of [...SEPARATION_RANGE, 10]) {
        for (const spacing of SPACING_RANGE) {
          const v = clampWaveView({ ...start, inspiral, separation, spacing, magnification: 1e9 }, limits);
          views.push(v, { ...v, time: timelineEnd(v) });
        }
      }
    }
    for (const v of views) {
      const json = waveSceneFor(demo, v, 640, 360);
      expect(() => mod.scene_revision_id(json), json).not.toThrow();
    }
  });
});
