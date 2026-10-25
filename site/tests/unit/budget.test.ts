// The previews' size policy (src/live/budget.ts) against a model GPU that
// traces `capacity` preview pixels a frame: a preview at most that large
// arrives every frame; a larger one takes longer, and the edits between
// wait (a stall each frame).

import { describe, expect, it } from 'vitest';

import {
  BUDGET_WINDOW_MS,
  CEILING_HOLD_WINDOWS,
  MIN_PREVIEW_PIXELS,
  PreviewBudget,
  START_PREVIEW_PIXELS,
} from '../../src/live/budget';

const FRAME_MS = 1000 / 60;

/** Steers `budget` for `frames` frames at 60 Hz on a GPU of `capacity`; the sizes it held, a frame each. */
function steer(budget: PreviewBudget, frames: number, capacity: (frame: number) => number, start = 0) {
  const sizes: number[] = [];
  let time = start * FRAME_MS;
  let pictures = 0;
  let traced = 0;
  let stalls = 0;
  for (let f = start; f < start + frames; f++) {
    time += FRAME_MS;
    const c = capacity(f);
    if (budget.pixels <= c) {
      pictures += 1;
    } else {
      traced += c / budget.pixels;
      if (traced >= 1) {
        pictures += 1;
        traced -= 1;
      }
      stalls += 1;
    }
    sizes.push(budget.pixels);
    budget.frame(time, pictures, stalls, true);
  }
  return sizes;
}

describe('PreviewBudget', () => {
  it('grows while the previews keep up, up to the largest preview', () => {
    const budget = new PreviewBudget(518_400);
    expect(budget.pixels).toBe(START_PREVIEW_PIXELS);
    const sizes = steer(budget, 180, () => Infinity);
    expect(sizes.at(-1)).toBe(518_400);
    // A step every window, by a quarter.
    const first = sizes.findIndex((p) => p !== START_PREVIEW_PIXELS);
    expect(sizes[first]).toBe(125_000);
    expect(Math.abs(first - BUDGET_WINDOW_MS / FRAME_MS)).toBeLessThan(3);
  });

  it('settles just under what the GPU traces a frame, from above and from below', () => {
    for (const start of [20_000, 400_000]) {
      const budget = new PreviewBudget(1_000_000, start);
      const sizes = steer(budget, 600, () => 150_000);
      // The last five seconds: larger only while probing, rarely, and
      // otherwise not much smaller.
      const late = sizes.slice(300);
      const over = late.filter((p) => p > 150_000).length;
      expect(over / late.length).toBeLessThan(0.15);
      const sorted = [...late].sort((a, b) => a - b);
      expect(sorted[Math.floor(late.length / 2)]).toBeGreaterThan(0.6 * 150_000);
      expect(sorted[Math.floor(late.length / 2)]).toBeLessThanOrEqual(150_000);
    }
  });

  it('shrinks within a second when the GPU is much slower than the start', () => {
    const budget = new PreviewBudget(1_000_000);
    const sizes = steer(budget, 60, () => 15_000);
    expect(sizes.at(-1)).toBeLessThanOrEqual(15_000);
    expect(sizes.at(-1)).toBeGreaterThanOrEqual(MIN_PREVIEW_PIXELS);
  });

  it('never goes below the smallest preview', () => {
    const budget = new PreviewBudget(1_000_000);
    const sizes = steer(budget, 300, () => 1000);
    expect(sizes.at(-1)).toBe(MIN_PREVIEW_PIXELS);
  });

  it('stays under a size that was too slow, and tries it again after a while', () => {
    const budget = new PreviewBudget(1_000_000, 100_000);
    // Too slow at 100 000 for a second, then the GPU has room for 400 000.
    steer(budget, 60, () => 60_000);
    const sizes = steer(budget, 600, () => 400_000, 60);
    const holdFrames = CEILING_HOLD_WINDOWS * (BUDGET_WINDOW_MS / FRAME_MS);
    // Just under the failed size first...
    expect(Math.max(...sizes.slice(0, holdFrames / 2))).toBeLessThanOrEqual(90_000);
    // ...then larger again, up to the new capacity.
    expect(sizes.at(-1)).toBeGreaterThan(200_000);
    expect(sizes.at(-1)).toBeLessThanOrEqual(400_000);
  });

  it('probes a GPU at its limit ever more rarely', () => {
    const budget = new PreviewBudget(1_000_000, 100_000);
    const sizes = steer(budget, 60 * 60, () => 100_000);
    // Each probe that fails doubles the wait for the next, up to 8 s.
    const late = sizes.slice(30 * 60);
    expect(late.filter((p) => p > 100_000).length / late.length).toBeLessThan(0.05);
  });

  it('judges only the frames while the reader steers', () => {
    const budget = new PreviewBudget(1_000_000);
    let time = 0;
    for (let i = 0; i < 100; i++) {
      time += FRAME_MS;
      expect(budget.frame(time, i, 0, false)).toBeUndefined();
    }
    // A window does not span a pause: the first steering frame starts one.
    expect(budget.frame(time + 5000, 100, 0, true)).toBeUndefined();
    expect(budget.frame(time + 5000 + BUDGET_WINDOW_MS / 2, 108, 0, true)).toBeUndefined();
    expect(budget.frame(time + 5000 + BUDGET_WINDOW_MS, 115, 0, true)).toBe(125_000);
  });
});
