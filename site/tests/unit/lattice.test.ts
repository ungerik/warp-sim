// The flowing-space 3D cubic lattice demo (src/live/lattice.ts): verifies the
// opening scene file, river speed and clock-rate telemetry, phase advancement
// across all three flow modes, flat-space toggling, clamping, and WASM scene
// validation for every preset and mode.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import {
  advanceLattice,
  clampLatticeView,
  clampSpin,
  clockRateAt,
  DEFAULT_FLOW_SPEED,
  DOTS_RANGE,
  FLOW_SPEED_RANGE,
  LATTICE_CYCLE_T,
  latticeLimits,
  latticePresetsFor,
  latticeSceneFor,
  riverSpeedAt,
  SPACING_RANGE,
  SPIN_RANGE,
  viewOfLatticeScene,
} from '../../src/live/lattice';
import { applyPreset, type SceneFile } from '../../src/live/view';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const demo: SceneFile = JSON.parse(readFileSync(join(site, 'public/demo/lattice.json'), 'utf8'));
const wasm = join(site, 'src', 'wasm', 'warp_sim_bg.wasm');

describe('the lattice scene file', () => {
  it('opens in river mode around a Schwarzschild black hole', () => {
    const view = viewOfLatticeScene(demo);
    expect(view.distance).toBeCloseTo(26, 6);
    expect(view.fovDeg).toBe(55);
    expect(view.spin).toBe(0);
    expect(view.spacing).toBe(8);
    expect(view.extent).toBe(36);
    expect(view.phase).toBe(9);
    expect(view.flowMode).toBe('river');
    expect(view.speedColor).toBe(true);
    expect(view.dotsPerEdge).toBe(20);
    expect(view.flat).toBe(false);
  });
});

describe('river telemetry and phase advancement', () => {
  it('computes exact Gullstrand–Painlevé inflow speed and clock rate', () => {
    // At the event horizon r = 2 M, space flows in at exactly c and clocks halt.
    expect(riverSpeedAt(2, false)).toBeCloseTo(1.0, 12);
    expect(clockRateAt(2, false)).toBeCloseTo(0.0, 12);
    // At r = 8 M, v = 0.5 c and dτ/dt = √(3/4).
    expect(riverSpeedAt(8, false)).toBeCloseTo(0.5, 12);
    expect(clockRateAt(8, false)).toBeCloseTo(Math.sqrt(0.75), 12);
    // Flat space has zero inflow and unit clock rate.
    expect(riverSpeedAt(8, true)).toBe(0);
    expect(clockRateAt(8, true)).toBe(1);
  });

  it('advances phase in river, fall and edge modes and pauses in flat space', () => {
    const start = { ...viewOfLatticeScene(demo), playing: true, flowSpeed: 2.0, phase: 17.9 };
    const riverNext = advanceLattice(start, 0.1);
    expect(riverNext.phase).toBeCloseTo(0.1, 4);
    expect(riverNext.phase).toBeLessThan(LATTICE_CYCLE_T);

    const fallNext = advanceLattice({ ...start, flowMode: 'fall', phase: 5.0 }, 0.05);
    expect(fallNext.phase).toBeCloseTo(5.1, 4);

    const edgeNext = advanceLattice({ ...start, flowMode: 'edge', phase: 1.0 }, 0.05);
    expect(edgeNext.phase).toBeCloseTo(1.1, 4);

    const flatNext = advanceLattice({ ...start, flat: true, phase: 5.0 }, 0.1);
    expect(flatNext.phase).toBe(5.0);
  });

  it('wraps edge-mode phase on a whole number of dot periods, so dots never jump', () => {
    // Cube size 4.5, 20 dots per edge: dot period 0.45 M, 200 periods = 90 M,
    // so the 100 M floor applies; the wrap must still be a multiple of 0.45.
    const dotPeriod = (2 * 4.5) / 20;
    const view = { ...viewOfLatticeScene(demo), playing: true, flowSpeed: 1, flowMode: 'edge' as const, spacing: 4.5, dotsPerEdge: 20 };
    const wrap = Math.ceil(100 / dotPeriod) * dotPeriod;
    const next = advanceLattice({ ...view, phase: wrap - 0.02 }, 0.05);
    expect(next.phase).toBeCloseTo(0.03, 4);
  });
});

describe('clamping and scene serialization', () => {
  it('clamps spin, cube size and dot count to their safe ranges', () => {
    const base = viewOfLatticeScene(demo);
    const limits = latticeLimits(demo, 0, false);
    const clamped = clampLatticeView(
      { ...base, spin: 1.5, spacing: 0.5, dotsPerEdge: 100 },
      limits,
    );
    expect(clamped.spin).toBe(SPIN_RANGE[1]);
    expect(clamped.spacing).toBe(SPACING_RANGE[0]);
    expect(clamped.dotsPerEdge).toBe(DOTS_RANGE[1]);
    expect(clampSpin(-0.2)).toBe(0);
  });

  // Value: protects=the phase, extent and flow speed sent to the scene validator stay in its ranges: fall holds the phase in [0, 18 M], river and edge wrap it into [0, 1e4) (negative too), extent stays at least 3 cubes, a NaN speed falls back to the default; fails_when=a clamp branch in clampLatticeView is dropped or inverted; why_new=only spin, cube size and dot count clamps were tested; seam=none; no_claim=the rendered picture
  it('holds phase, extent and flow speed inside the ranges the scene validator accepts', () => {
    const base = viewOfLatticeScene(demo);
    const limits = latticeLimits(demo, 0, false);
    const fall = clampLatticeView({ ...base, flowMode: 'fall', phase: 40 }, limits);
    expect(fall.phase).toBe(LATTICE_CYCLE_T);
    expect(clampLatticeView({ ...base, flowMode: 'fall', phase: -3 }, limits).phase).toBe(0);
    expect(clampLatticeView({ ...base, flowMode: 'river', phase: -2.5 }, limits).phase).toBeCloseTo(9997.5, 4);
    expect(clampLatticeView({ ...base, flowMode: 'edge', phase: 10003 }, limits).phase).toBeCloseTo(3, 4);
    const tight = clampLatticeView({ ...base, spacing: 12, extent: 20 }, limits);
    expect(tight.extent).toBe(36);
    const speeds = clampLatticeView({ ...base, flowSpeed: Number.NaN }, limits);
    expect(speeds.flowSpeed).toBe(DEFAULT_FLOW_SPEED);
    expect(clampLatticeView({ ...base, flowSpeed: 9 }, limits).flowSpeed).toBe(FLOW_SPEED_RANGE[1]);
  });

  it('omits the black hole in flat space and keeps the lattice entity', () => {
    const base = viewOfLatticeScene(demo);
    const flatJson = latticeSceneFor(demo, { ...base, flat: true, flowMode: 'edge', speedColor: false }, 640, 360);
    const parsed = JSON.parse(flatJson) as { entities: { kind: string; flow_mode?: string; speed_color?: boolean }[] };
    expect(parsed.entities.some((e) => e.kind === 'black_hole')).toBe(false);
    const lat = parsed.entities.find((e) => e.kind === 'lattice');
    expect(lat).toBeDefined();
    expect(lat?.flow_mode).toBe('edge');
    expect(lat?.speed_color).toBe(false);
  });

  it('every preset and flow mode passes the Rust WASM scene validator', async () => {
    expect(existsSync(wasm), 'run `npm run wasm` first').toBe(true);
    const mod = await import('../../src/wasm/warp_sim.js');
    mod.initSync({ module: readFileSync(wasm) });
    const start = viewOfLatticeScene(demo);
    for (const preset of latticePresetsFor(start)) {
      const limits = latticeLimits(demo, start.spin, false);
      const v = applyPreset(start, preset, limits);
      for (const flowMode of ['river', 'fall', 'edge'] as const) {
        const json = latticeSceneFor(demo, { ...v, flowMode }, 640, 360);
        expect(() => mod.scene_revision_id(json)).not.toThrow();
      }
    }
    const flatJson = latticeSceneFor(demo, { ...start, flat: true }, 640, 360);
    expect(() => mod.scene_revision_id(flatJson)).not.toThrow();
    const kerrJson = latticeSceneFor(demo, { ...start, spin: 0.9 }, 640, 360);
    expect(() => mod.scene_revision_id(kerrJson)).not.toThrow();
  });
});
