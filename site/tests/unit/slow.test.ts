// The slow-GPU detector (src/live/slow.ts): a software adapter is slow at
// once; otherwise one probe per stretch times the frames of the full image's
// trace after a warm-up.

import { describe, expect, it } from 'vitest';

import {
  isSoftwareAdapter,
  PROBE_FRAMES,
  PROBE_WARMUP_FRAMES,
  SLOW_FRAME_MS,
  SlowGpu,
} from '../../src/live/slow';

/** Feeds `count` frames `ms` apart from `from`; returns the first new verdict and the next frame's time. */
function frames(slow: SlowGpu, from: number, count: number, ms: number, tracing = true) {
  let found;
  let t = from;
  for (let i = 0; i < count; i++, t += ms) found ??= slow.frame(t, tracing);
  return { found, next: t };
}

/** The frames a probe needs: the warm-up, then PROBE_FRAMES intervals. */
const PROBE = PROBE_WARMUP_FRAMES + PROBE_FRAMES + 1;

describe('SlowGpu', () => {
  it('finds a software adapter slow at once', () => {
    expect(isSoftwareAdapter('SwiftShader Device (Subzero) (BrowserWebGpu, Cpu)')).toBe(true);
    expect(isSoftwareAdapter(' (BrowserWebGpu, Cpu)')).toBe(true);
    expect(isSoftwareAdapter('Apple M2 (Metal, IntegratedGpu)')).toBe(false);
    expect(isSoftwareAdapter(' (BrowserWebGpu, Other)')).toBe(false);
    const slow = new SlowGpu();
    expect(slow.adapter(' (BrowserWebGpu, Other)')).toBeUndefined();
    expect(slow.adapter(' (BrowserWebGpu, Cpu)')).toEqual({ cause: 'software', adapter: ' (BrowserWebGpu, Cpu)' });
  });

  // Value: protects=a trace whose frames, after the warm-up, come under 4 a second makes the GPU slow within those few frames, and not one frame sooner; fails_when=the probe times too few or too many frames, or compares against the wrong bound; why_new=the probe replaces the 3 s frame-rate rules; seam=none; no_claim=real GPUs' frame times
  it('finds a GPU slow from a few trace frames after the warm-up', () => {
    const slow = new SlowGpu();
    expect(frames(slow, 0, PROBE - 1, 500).found).toBeUndefined();
    expect(slow.frame(500 * (PROBE - 1), true)).toEqual({ cause: 'probe', fps: 2 });
    // The verdict stays, whatever comes after.
    slow.pause();
    expect(frames(slow, 10_000, 20, 16).found).toBeUndefined();
    expect(slow.verdict?.cause).toBe('probe');
  });

  it('finds a GPU fast at SLOW_FRAME_MS a frame, and does not judge slow warm-up frames', () => {
    const atBound = new SlowGpu();
    expect(frames(atBound, 0, PROBE, SLOW_FRAME_MS).found).toBeUndefined();
    // A mid-range laptop on a high-DPI screen: about three times the
    // developer GPU's 50 to 67 ms full-image frames, and it steers well on its
    // previews. No warning (a review found 125 ms would give it one for good).
    const midRange = new SlowGpu();
    expect(frames(midRange, 0, PROBE, 200).found).toBeUndefined();
    const warmUp = new SlowGpu();
    // Two slow first frames (caches, the first dispatches), then 60 a second.
    let t = frames(warmUp, 0, PROBE_WARMUP_FRAMES, 2000).next;
    t = frames(warmUp, t, PROBE, 16).next;
    expect(warmUp.verdict).toBeUndefined();
    // Probed: later slow frames of this stretch are not judged.
    expect(frames(warmUp, t, 20, 500).found).toBeUndefined();
  });

  // Value: protects=one hitch of the page during the probe (a garbage collection, a pipeline compile) is no slow GPU, while a GPU slow in most of the probe's frames is; fails_when=the probe takes the mean or the longest interval instead of the median; why_new=review finding: the verdict is sticky, so one 375 ms stall in three intervals called a fast GPU slow for good; seam=none; no_claim=a page that hitches in most frames
  it('does not take one hitch for a slow GPU', () => {
    const hitch = new SlowGpu();
    let t = frames(hitch, 0, PROBE_WARMUP_FRAMES + 2, 16).next;
    frames(hitch, t + 400, 2, 16);
    expect(hitch.verdict).toBeUndefined();
    // Two slow intervals of three: slow, at the median's rate.
    const slow = new SlowGpu();
    t = frames(slow, 0, PROBE_WARMUP_FRAMES + 2, 16).next;
    frames(slow, t + 384, 2, 400);
    expect(slow.verdict).toEqual({ cause: 'probe', fps: 2.5 });
  });

  // Value: protects=a preview or an edit during the probe restarts it, warm-up included, so frames of different work are never averaged; fails_when=frames before the interruption stay in the probe; why_new=the probe only times full-image frames; seam=none; no_claim=none beyond protects
  it('starts the probe again, warm-up included, after a preview or an edit', () => {
    const slow = new SlowGpu();
    // Slow frames, then a preview before the probe has them all.
    let t = frames(slow, 0, PROBE - 1, 500).next;
    t = frames(slow, t, 1, 16, false).next;
    // Fast frames after it: only they are timed.
    t = frames(slow, t, PROBE, 16).next;
    expect(slow.verdict).toBeUndefined();
    // A new stretch probes again.
    slow.pause();
    expect(frames(slow, t, PROBE, 500).found?.cause).toBe('probe');
  });
});
