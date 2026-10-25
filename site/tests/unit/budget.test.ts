// The previews' size policy (src/live/budget.ts) against a model GPU that
// traces `capacity` preview pixels a frame: a preview at most that large
// arrives every frame; a larger one takes longer, and the edits between
// wait (a stall each frame).

import { describe, expect, it } from 'vitest';

import {
  BUDGET_WINDOW_MS,
  CEILING_HOLD_WINDOWS,
  MAX_HOLD_WINDOWS,
  MIN_PREVIEW_PIXELS,
  PreviewBudget,
  START_PREVIEW_PIXELS,
} from '../../src/live/budget';

const FRAME_MS = 1000 / 60;

/** The median of `values`. */
const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

/**
 * Steers `budget` for `frames` frames, an edit each, at 60 Hz on a GPU of
 * `capacity` (preview pixels traced a frame, or a share of the frames the
 * page refreshes in when `refresh` is faster); the sizes it held, a frame
 * each.
 */
function steer(
  budget: PreviewBudget,
  frames: number,
  capacity: (frame: number) => number,
  start = 0,
  frameMs = FRAME_MS,
) {
  const sizes: number[] = [];
  let time = start * frameMs;
  let pictures = 0;
  let traced = 0;
  let stalls = 0;
  for (let f = start; f < start + frames; f++) {
    time += frameMs;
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
    // ...then larger again, up to the new capacity (the median of the
    // last five seconds: a probe may be going on at the end).
    const late = median(sizes.slice(-300));
    expect(late).toBeGreaterThan(200_000);
    expect(late).toBeLessThanOrEqual(400_000);
  });

  // Value: protects=a GPU at its limit is probed ever more rarely but never given up on, so a cheaper scene is found again; fails_when=the probes stop (the size freezes) or come every couple of seconds for good; why_new=the T14 review's second pass: the old version of this test passed only because the policy had frozen; seam=the model GPU; no_claim=a real GPU's timing
  it('probes a GPU at its limit ever more rarely, and never stops', () => {
    const budget = new PreviewBudget(1_000_000, 100_000);
    const sizes = steer(budget, 120 * 60, () => 100_000);
    // A probe: sizes above the limit, the overshoots of one probe less
    // than two seconds apart.
    const over = sizes.flatMap((p, i) => (p > 100_000 ? [i] : []));
    const probes = over.filter((i, k) => k === 0 || i - over[k - 1] > 2 * 60);
    const late = probes.filter((i) => i >= 60 * 60);
    expect(late.length, 'probes in the second minute').toBeGreaterThan(0);
    const gaps = late.slice(1).map((i, k) => i - late[k]);
    const holdFrames = MAX_HOLD_WINDOWS * (BUDGET_WINDOW_MS / FRAME_MS);
    for (const gap of gaps) expect(gap).toBeGreaterThanOrEqual(holdFrames);
    const overLate = sizes.slice(60 * 60).filter((p) => p > 100_000).length;
    expect(overLate / (60 * 60)).toBeLessThan(0.1);
  });

  // Value: protects=after a size proved too slow, the previews grow again once the GPU or the scene allows, instead of keeping the reader at reduced resolution for good; fails_when=growth stops at a rounded value the hold check never reaches (the freeze the T14 review's second pass found, 93 417 px here); why_new=QA ISSUE-001 of the second review pass; seam=the model GPU; no_claim=a real GPU's timing
  it('finds a faster GPU again after a long stretch at its limit', () => {
    const budget = new PreviewBudget(1_000_000, 100_000);
    steer(budget, 30 * 60, () => 100_000);
    const frames = 2 * MAX_HOLD_WINDOWS * (BUDGET_WINDOW_MS / FRAME_MS) + 600;
    const sizes = steer(budget, frames, () => 400_000, 30 * 60);
    const late = median(sizes.slice(-300));
    expect(late).toBeGreaterThan(200_000);
    expect(late).toBeLessThanOrEqual(400_000);
  });

  // Value: protects=a reader who steers slowly does not inflate the previews to sizes the GPU never showed it can keep up with, which the next fast drag would pay for; fails_when=windows without a stall grow the size whatever the rate; why_new=performance review, T14 second pass; seam=none; no_claim=what a fast drag then does
  it('keeps the size while sparse edits prove nothing', () => {
    const budget = new PreviewBudget(1_000_000, 100_000);
    let time = 0;
    let pictures = 0;
    for (let f = 0; f < 600; f++) {
      time += FRAME_MS;
      // Ten edits a second, each previewed at once.
      if (f % 6 === 0) pictures += 1;
      budget.frame(time, pictures, 0, true);
    }
    expect(budget.pixels).toBe(100_000);
  });

  // Value: protects=the reader's choice of 30, 60 or 120 previews a second moves the size: a lower target grows it, a higher one shrinks it on the same GPU; fails_when=setTarget leaves the old rate or the old ceiling in force; why_new=the target became the reader's choice (T14 second pass); seam=the model GPU at a 120 Hz refresh; no_claim=the controls (orbit-view.test.tsx)
  it('aims for the rate the reader chose', () => {
    // At 120 Hz a GPU that traces 200 000 preview pixels in a frame.
    const refreshMs = 1000 / 120;
    const budget = new PreviewBudget(2_000_000, 100_000, 120);
    expect(budget.targetRate).toBe(120);
    const settled = (sizes: number[]) => median(sizes.slice(-120 * 5));
    const at120 = settled(steer(budget, 120 * 20, () => 200_000, 0, refreshMs));
    // At most the capacity, or so little above that the rate stays within
    // the policy's band around the target.
    expect(at120).toBeLessThanOrEqual(200_000 / 0.95);
    budget.setTarget(60);
    const at60 = settled(steer(budget, 120 * 20, () => 200_000, 120 * 20, refreshMs));
    expect(at60).toBeGreaterThan(1.5 * at120);
    budget.setTarget(30);
    const at30 = settled(steer(budget, 120 * 20, () => 200_000, 120 * 40, refreshMs));
    expect(at30).toBeGreaterThan(1.5 * at60);
  });

  // Value: protects=the policy's three states (free, capped by a ceiling, holding just under it) each answer the dead band (stalls at about the target: hold), stalls at well over the target (a 120 Hz page: grow) and a pause (the window is dropped, the ceiling kept); fails_when=the dead band shrinks or grows, a fast window with stalls is taken as too slow, or a pause resets the ceiling; why_new=state-machines review, T14 second pass: the model GPU never produces these; seam=hand-made windows; no_claim=none
  it('holds in the dead band, grows when the previews outrun the target despite stalls, and keeps its ceiling over a pause', () => {
    const free = new PreviewBudget(1_000_000, 100_000);
    free.frame(0, 0, 0, true);
    // 60 a second with a stall: about the target, the size stays.
    expect(free.frame(250, 15, 1, true)).toBeUndefined();
    // 72 a second despite stalls: the previews outrun the target.
    expect(free.frame(500, 33, 2, true)).toBe(125_000);
    const capped = new PreviewBudget(1_000_000, 100_000);
    capped.frame(0, 0, 0, true);
    // Too slow: the ceiling is 100 000, the size halves.
    expect(capped.frame(250, 5, 1, true)).toBe(50_000);
    expect(capped.frame(500, 20, 2, true)).toBeUndefined();
    // A pause drops the window, not the ceiling.
    expect(capped.frame(600, 20, 2, false)).toBeUndefined();
    capped.frame(700, 20, 2, true);
    expect(capped.frame(950, 38, 3, true)).toBe(62_500);
    for (let t = 1200; t <= 2000; t += 250) capped.frame(t, 38 + (t - 950) * 0.072, 3, true);
    // Grown to just under the ceiling and held there.
    expect(capped.pixels).toBe(90_000);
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
