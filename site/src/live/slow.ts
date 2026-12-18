// Whether the reader's GPU is too slow for a live figure, so the figure can
// say so at once instead of leaving the reader to wonder why the picture
// lags or does not follow the drag. Pure, so the rules are unit tested
// (tests/unit/slow.test.ts); the controller feeds it every frame of the
// live loop.
//
//   a software adapter (device type Cpu: SwiftShader,     ──► slow at once
//   WARP, llvmpipe), the browser drawing WebGPU on the CPU
//
//   the probe: the full image the figure traces anyway,
//   PROBE_WARMUP_FRAMES frames skipped, then the median of
//   the next PROBE_FRAMES frame intervals
//        over SLOW_FRAME_MS (under 4 frames a second)    ──► slow
//        otherwise                                         ──► fast: no more
//                                                              probes this stretch
//
// The probe costs no GPU work of its own: it times the frames that trace the
// figure's full image, which hold the most work a frame gets (a fixed number
// of steps for every ray in flight), within six frames of the picture going
// live (a second or two on a GPU slow enough to warn about), whether or not
// the reader steers. The warm-up frames are
// skipped because the first frames of a trace are slower for reasons a
// faster GPU would not fix (caches, the first dispatches). On the developer's
// GPU the slowest of these frames take 50 to 67 ms (a million-ray canvas at
// device scale factor 2, docs/performance.md), so SLOW_FRAME_MS leaves four
// times that before a GPU is called slow: a mid-range laptop on a screen of
// two device pixels a CSS pixel, two or three times slower, steers well on
// its smaller previews and gets no warning. The median, not the mean: one
// hitch of the page (a garbage collection, a driver compiling a pipeline) is
// no slow GPU, and the verdict cannot be taken back.
//
// A stretch of the loop (from a start, from the page shown again after it
// was hidden, from a complete figure taking a new revision) probes once: a
// probe that a preview or an edit interrupts starts again with its warm-up;
// a full image complete before the probe has its frames is fast. Once slow,
// the verdict stays for the figure: a warning that came and went would
// confuse more than it explains.

/** The frames of a full image's trace skipped before the probe times any. */
export const PROBE_WARMUP_FRAMES = 2;

/** The frame intervals the probe takes the median of. */
export const PROBE_FRAMES = 3;

/** Over this median frame interval, in milliseconds, the GPU is too slow: under 4 frames a second. */
export const SLOW_FRAME_MS = 250;

/** Why the GPU is too slow, with what was measured. */
export type Slowness = { cause: 'software'; adapter: string } | { cause: 'probe'; fps: number };

/** Whether an adapter (`LiveHandle.adapter`: "name (backend, device type)") draws on the CPU. */
export function isSoftwareAdapter(adapter: string): boolean {
  return /,\s*Cpu\)\s*$/.test(adapter);
}

/** The detector for one figure. */
export class SlowGpu {
  /** Why the GPU is too slow, once it is. */
  verdict: Slowness | undefined;
  /** The times of this stretch's trace frames so far, warm-up included. */
  private frames: number[] = [];
  /** This stretch has probed. */
  private probed = false;

  /** A start's adapter: a software one is slow at once. Returns the verdict when it is new. */
  adapter(adapter: string): Slowness | undefined {
    if (this.verdict || !isSoftwareAdapter(adapter)) return undefined;
    this.verdict = { cause: 'software', adapter };
    return this.verdict;
  }

  /**
   * One frame of the live loop at `time` (ms); `tracing` when it traced the
   * full image (neither previewing nor changing, not done). Returns the
   * verdict when it is new.
   */
  frame(time: number, tracing: boolean): Slowness | undefined {
    if (this.verdict || this.probed) return undefined;
    if (!tracing) {
      // A preview or an edit: the probe starts again, warm-up included.
      this.frames = [];
      return undefined;
    }
    this.frames.push(time);
    const timed = this.frames.slice(PROBE_WARMUP_FRAMES);
    if (timed.length < PROBE_FRAMES + 1) return undefined;
    this.probed = true;
    const intervals = timed.slice(1).map((t, i) => t - timed[i]);
    const ms = intervals.sort((a, b) => a - b)[Math.floor(PROBE_FRAMES / 2)];
    if (ms <= SLOW_FRAME_MS) return undefined;
    this.verdict = { cause: 'probe', fps: 1000 / ms };
    return this.verdict;
  }

  /**
   * The loop starts a new stretch (a start, the page shown again after it
   * was hidden, a complete figure taking a new revision): the next trace is
   * probed again.
   */
  pause(): void {
    this.frames = [];
    this.probed = false;
  }
}
