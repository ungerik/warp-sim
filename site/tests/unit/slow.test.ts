// The slow-GPU detector (src/live/slow.ts): which frames make a GPU too
// slow for a live figure, and which do not.

import { describe, expect, it } from 'vitest';

import { MIN_PREVIEW_PIXELS } from '../../src/live/budget';
import type { FrameStats } from '../../src/live/controller';
import {
  isSoftwareAdapter,
  MAX_FRAME_MS,
  SLOW_HOLD_MS,
  SLOW_PAGE_FPS,
  SLOW_PICTURES_PER_SECOND,
  type SlowFrame,
  SlowGpu,
} from '../../src/live/slow';

const WINDOW = 1000;

/** Frames every `ms` from `from` for `duration` ms; returns the first new verdict. */
function run(
  slow: SlowGpu,
  from: number,
  duration: number,
  ms: number,
  stats: Partial<FrameStats>,
  frame: Partial<Omit<SlowFrame, 'time' | 'stats'>> = {},
) {
  let found;
  for (let t = from; t <= from + duration; t += ms) {
    found ??= slow.frame({
      time: t,
      stats: { pageFps: 60, longestFrameMs: 17, picturesPerSecond: 60, ...stats },
      previewing: false,
      // The reader steers (the page rule judges only then).
      steering: true,
      stalled: false,
      ...frame,
    });
  }
  return found;
}

/** Steering at the smallest preview with an edit waiting. */
const starved = { previewing: true, previewPixels: MIN_PREVIEW_PIXELS, stalled: true };

describe('SlowGpu', () => {
  it('finds a software adapter slow at once', () => {
    expect(isSoftwareAdapter('SwiftShader Device (Subzero) (WebGPU, Cpu)')).toBe(true);
    expect(isSoftwareAdapter('Apple M2 (Metal, IntegratedGpu)')).toBe(false);
    expect(isSoftwareAdapter('ANGLE (WebGPU, Other)')).toBe(false);
    const slow = new SlowGpu(WINDOW);
    expect(slow.adapter('Apple M2 (Metal, IntegratedGpu)')).toBeUndefined();
    expect(slow.adapter('llvmpipe (WebGPU, Cpu)')).toEqual({ cause: 'software', adapter: 'llvmpipe (WebGPU, Cpu)' });
  });

  it('finds a page under SLOW_PAGE_FPS for SLOW_HOLD_MS slow, not sooner', () => {
    const slow = new SlowGpu(WINDOW);
    const fps = SLOW_PAGE_FPS - 5;
    // The first window is not judged, then SLOW_HOLD_MS of slow frames.
    expect(run(slow, 0, WINDOW + SLOW_HOLD_MS - 200, 100, { pageFps: fps })).toBeUndefined();
    expect(run(slow, WINDOW + SLOW_HOLD_MS - 100, 200, 100, { pageFps: fps })).toEqual({ cause: 'page', fps });
    // The verdict stays, whatever comes after.
    expect(run(slow, 10_000, 5000, 16, {})).toBeUndefined();
    expect(slow.verdict).toEqual({ cause: 'page', fps });
  });

  // Value: protects=the full image traced once the view rests (about 20 frames a second on a fast GPU with a large canvas) never makes a GPU slow, and does not clear a count either; fails_when=the page rule judges frames without the reader steering again (a mid-range laptop's sticky false warning); why_new=adversarial review: docs/performance.md's 50 ms trace frames; seam=none; no_claim=real trace frame rates
  it('does not judge the page while the view rests and its full image traces', () => {
    const slow = new SlowGpu(WINDOW);
    expect(run(slow, 0, 20_000, 100, { pageFps: 10 }, { steering: false })).toBeUndefined();
    // Slow steering on both sides of a resting trace adds up: the trace is no frame at the full rate.
    const steered = new SlowGpu(WINDOW);
    run(steered, 0, WINDOW + SLOW_HOLD_MS / 2, 100, { pageFps: 10 });
    run(steered, WINDOW + SLOW_HOLD_MS / 2 + 100, 5000, 100, { pageFps: 60 }, { steering: false });
    expect(run(steered, 10_000, SLOW_HOLD_MS / 2 + 200, 100, { pageFps: 10 })?.cause).toBe('page');
  });

  it('starts the count again after a frame at the full rate, and after a pause', () => {
    const slow = new SlowGpu(WINDOW);
    const fps = SLOW_PAGE_FPS - 1;
    run(slow, 0, WINDOW + SLOW_HOLD_MS - 500, 100, { pageFps: fps });
    run(slow, WINDOW + SLOW_HOLD_MS - 400, 0, 100, { pageFps: 60 });
    expect(run(slow, WINDOW + SLOW_HOLD_MS - 300, SLOW_HOLD_MS - 500, 100, { pageFps: fps })).toBeUndefined();
    slow.pause();
    // A new stretch: its first window is not judged again.
    expect(run(slow, 20_000, WINDOW + SLOW_HOLD_MS - 200, 100, { pageFps: fps })).toBeUndefined();
    expect(slow.verdict).toBeUndefined();
  });

  it('counts one long frame at most MAX_FRAME_MS', () => {
    const slow = new SlowGpu(WINDOW);
    run(slow, 0, WINDOW, 100, {});
    // One frame frozen for longer than the hold is not slow on its own.
    expect(slow.frame({ time: WINDOW + 10_000, stats: { pageFps: 1, longestFrameMs: 10_000, picturesPerSecond: 1 }, previewing: false, steering: true, stalled: false })).toBeUndefined();
    expect(MAX_FRAME_MS).toBeLessThan(SLOW_HOLD_MS);
  });

  it('finds previews slow only at the smallest size with an edit waiting', () => {
    const pps = SLOW_PICTURES_PER_SECOND - 4;
    const larger = new SlowGpu(WINDOW);
    expect(run(larger, 0, 6000, 16, { picturesPerSecond: pps }, { ...starved, previewPixels: 4 * MIN_PREVIEW_PIXELS })).toBeUndefined();
    const noWait = new SlowGpu(WINDOW);
    expect(run(noWait, 0, 6000, 16, { picturesPerSecond: pps }, { ...starved, stalled: false })).toBeUndefined();
    const idle = new SlowGpu(WINDOW);
    expect(run(idle, 0, 6000, 16, { picturesPerSecond: 0 }, { previewing: false })).toBeUndefined();
    const starving = new SlowGpu(WINDOW);
    expect(run(starving, 0, WINDOW + SLOW_HOLD_MS + 100, 16, { picturesPerSecond: pps }, starved)).toEqual({
      cause: 'previews',
      picturesPerSecond: pps,
    });
  });

  it('keeps the previews count over a pause in the drag, and clears it when they keep up', () => {
    const pps = SLOW_PICTURES_PER_SECOND - 4;
    const slow = new SlowGpu(WINDOW);
    run(slow, 0, WINDOW + SLOW_HOLD_MS / 2, 16, { picturesPerSecond: pps }, starved);
    // The reader holds still: no edit waits, the count holds.
    run(slow, 2600, 500, 16, { picturesPerSecond: 0 }, { ...starved, stalled: false });
    expect(run(slow, 3200, SLOW_HOLD_MS / 2 + 100, 16, { picturesPerSecond: pps }, starved)?.cause).toBe('previews');

    const recovers = new SlowGpu(WINDOW);
    run(recovers, 0, WINDOW + SLOW_HOLD_MS / 2, 16, { picturesPerSecond: pps }, starved);
    run(recovers, 2600, 100, 16, { picturesPerSecond: 30 }, starved);
    expect(run(recovers, 2800, SLOW_HOLD_MS / 2 + 100, 16, { picturesPerSecond: pps }, starved)).toBeUndefined();
  });
});
