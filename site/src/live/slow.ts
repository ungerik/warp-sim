// Whether the reader's GPU is too slow for a live figure, so the figure can
// say so instead of leaving the reader to wonder why the picture lags or
// does not follow the drag. Pure, so the rules are unit tested
// (tests/unit/slow.test.ts); the controller feeds it every frame of the
// live loop.
//
//   a software adapter (device type Cpu: SwiftShader,      ──► slow at once
//   WARP, llvmpipe), the browser drawing WebGPU on the CPU
//
//   the page drawn under SLOW_PAGE_FPS times a second      ─┐
//   while the reader steers                                 ├─ for SLOW_HOLD_MS
//   the reader steering at the smallest preview, an edit    │  of such frames
//   waiting for a free preview session, and under           │  ──► slow
//   SLOW_PICTURES_PER_SECOND new pictures a second          ─┘
//
//   a frame that shows the opposite (the page at SLOW_PAGE_FPS or more while
//   the reader steers; the previews at SLOW_PICTURES_PER_SECOND or more)
//   ──► that rule's count starts again
//
// Only steering counts: the full image traced once the view rests holds the
// page near 20 frames a second on a fast GPU with a large canvas
// (docs/performance.md), so a GPU half as fast would be called slow for a
// picture that steers smoothly. The lag that confuses a reader is the lag of
// a drag.
//
// The first window of the frame statistics (the controller's
// STATS_WINDOW_MS) of a stretch of the loop (after a start, after
// the page was hidden, after an idle figure took a new revision) are not
// judged: the frame statistics cover less than their window then. A frame
// counts at most MAX_FRAME_MS, so one hitch (a shader compile, a garbage
// collection) does not make a GPU slow on its own. Once slow, the verdict
// stays for the figure: a warning that came and went with every drag would
// confuse more than it explains.

import { MIN_PREVIEW_PIXELS } from './budget';
import type { FrameStats } from './controller';

/** Under this many page frames a second the page itself lags. */
export const SLOW_PAGE_FPS = 15;

/** Under this many new pictures a second at the smallest preview, steering lags. */
export const SLOW_PICTURES_PER_SECOND = 10;

/** How long a rule must hold, in milliseconds of frames, before the GPU is slow. */
export const SLOW_HOLD_MS = 3000;

/** The most one frame counts towards SLOW_HOLD_MS. */
export const MAX_FRAME_MS = 500;

/** Why the GPU is too slow, with what was measured. */
export type Slowness =
  | { cause: 'software'; adapter: string }
  | { cause: 'page'; fps: number }
  | { cause: 'previews'; picturesPerSecond: number };

/** Whether an adapter (`LiveHandle.adapter`: "name (backend, device type)") draws on the CPU. */
export function isSoftwareAdapter(adapter: string): boolean {
  return /,\s*Cpu\)\s*$/.test(adapter);
}

/** One frame of the live loop, as the detector judges it. */
export interface SlowFrame {
  /** The frame's time, in milliseconds. */
  time: number;
  /** The frame statistics of the last window. */
  stats: FrameStats;
  /** Whether the canvas shows a preview whose full image has not started. */
  previewing: boolean;
  /**
   * Whether the reader steers: the view is changing or shows a preview
   * (LiveHandle.changing or previewing), not tracing its full image.
   */
  steering: boolean;
  /** The previews' pixel budget (an interactive view), undefined without one. */
  previewPixels?: number;
  /** Whether an edit waited for a free preview session within the statistics' window. */
  stalled: boolean;
}

/** The detector for one figure. */
export class SlowGpu {
  /** Why the GPU is too slow, once it is. */
  verdict: Slowness | undefined;
  /** The first frame of this stretch of the loop, and the last frame. */
  private since: number | undefined;
  private last: number | undefined;
  /** Milliseconds of frames each rule has held for. */
  private page = 0;
  private previews = 0;

  /** `windowMs` is the frame statistics' window (the controller's STATS_WINDOW_MS). */
  constructor(private readonly windowMs: number) {}

  /** A start's adapter: a software one is slow at once. Returns the verdict when it is new. */
  adapter(adapter: string): Slowness | undefined {
    if (this.verdict || !isSoftwareAdapter(adapter)) return undefined;
    this.verdict = { cause: 'software', adapter };
    return this.verdict;
  }

  /** Judges one frame. Returns the verdict when it is new. */
  frame({ time, stats, previewing, steering, previewPixels, stalled }: SlowFrame): Slowness | undefined {
    if (this.verdict) return undefined;
    const elapsed = this.last === undefined ? 0 : Math.min(time - this.last, MAX_FRAME_MS);
    this.last = time;
    this.since ??= time;
    if (time - this.since < this.windowMs) return undefined;

    // Frames while the view rests (its full image tracing) say nothing either way.
    if (steering) this.page = stats.pageFps < SLOW_PAGE_FPS ? this.page + elapsed : 0;

    const smallest = previewPixels !== undefined && previewPixels <= MIN_PREVIEW_PIXELS;
    const slowPreviews = stats.picturesPerSecond < SLOW_PICTURES_PER_SECOND;
    if (previewing && smallest && stalled && slowPreviews) this.previews += elapsed;
    // Only previews that kept up clear the count: a pause in the drag, or a
    // preview still larger than the smallest, says nothing either way.
    else if (previewing && !slowPreviews) this.previews = 0;

    if (this.page >= SLOW_HOLD_MS) {
      this.verdict = { cause: 'page', fps: stats.pageFps };
    } else if (this.previews >= SLOW_HOLD_MS) {
      this.verdict = { cause: 'previews', picturesPerSecond: stats.picturesPerSecond };
    }
    return this.verdict;
  }

  /**
   * The loop stopped or its statistics started again (the figure stopped or
   * finished, the page was hidden): the next frame begins a new stretch.
   */
  pause(): void {
    this.since = undefined;
    this.last = undefined;
    this.page = 0;
    this.previews = 0;
  }
}
