// How many pixels an interactive view's previews hold while the reader
// steers it: as many as still let a new preview reach the canvas at least
// TARGET_PICTURES_PER_SECOND times a second on the reader's GPU. Pure, so
// the policy is unit tested (tests/unit/budget.test.ts).
//
//   each BUDGET_WINDOW_MS of steering (the canvas shows a preview):
//     previews too slow: an edit had to wait for a free preview session
//     (a stall) and fewer than the target arrived
//        ──► smaller, in proportion to the shortfall; the size that was too
//            slow becomes the ceiling
//     previews kept up (no stall), or more than the target arrived anyway
//        ──► larger by GROWTH, at most just under the ceiling; after
//            CEILING_HOLD_WINDOWS such windows there the ceiling is lifted,
//            so a scene that got cheaper (the reader flew away from the
//            hole) or a GPU that got faster is found again. A size too slow
//            again about where it was before doubles the wait, up to
//            MAX_HOLD_WINDOWS, so a GPU at its limit is probed ever more
//            rarely
//
// A reader who drags slowly sends fewer edits than the target: no stall,
// so the previews grow, and shrink again once the edits come faster than
// the GPU traces them.

/** New previews per second the policy aims for while the reader steers. */
export const TARGET_PICTURES_PER_SECOND = 60;

/** The smallest preview, about 133×75 for a 16:9 canvas. */
export const MIN_PREVIEW_PIXELS = 10_000;

/** The previews' size before the policy has judged any: `web::PREVIEW_PIXELS`. */
export const START_PREVIEW_PIXELS = 100_000;

/** How long a stretch of steering each judgement covers, in milliseconds. */
export const BUDGET_WINDOW_MS = 250;

/** How much larger the previews get after a window that kept up. */
export const GROWTH = 1.25;

/** Windows that kept up just under the ceiling before it is lifted (2 s). */
export const CEILING_HOLD_WINDOWS = 8;

/** The longest wait before the ceiling is lifted again (8 s). */
export const MAX_HOLD_WINDOWS = 32;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** The policy for one view. */
export class PreviewBudget {
  /** The previews' most pixels now. */
  pixels: number;
  /** The size last found too slow: growth stops just under it. */
  private ceiling = Infinity;
  /** The size found too slow before, to tell a GPU at its limit. */
  private failed = Infinity;
  /** Windows to keep up just under the ceiling before it is lifted, and how many have. */
  private hold = CEILING_HOLD_WINDOWS;
  private held = 0;
  /** Where the current window started: its time and the renderer's counts then. */
  private window: { time: number; pictures: number; stalls: number } | undefined;

  /**
   * `max` is the largest preview of this view (its full image's pixels);
   * `start` the size to begin with.
   */
  constructor(
    private max: number,
    start = START_PREVIEW_PIXELS,
  ) {
    this.max = Math.max(MIN_PREVIEW_PIXELS, max);
    this.pixels = clamp(Math.round(start), MIN_PREVIEW_PIXELS, this.max);
  }

  /**
   * One frame of the live loop at `time` (ms): the renderer's pictures and
   * stalls so far, and whether the reader is steering (the canvas shows a
   * preview). Returns the new size when it changes.
   */
  frame(time: number, pictures: number, stalls: number, steering: boolean): number | undefined {
    if (!steering) {
      this.window = undefined;
      return undefined;
    }
    const window = this.window;
    if (!window) {
      this.window = { time, pictures, stalls };
      return undefined;
    }
    const span = time - window.time;
    if (span < BUDGET_WINDOW_MS) return undefined;
    this.window = { time, pictures, stalls };
    const rate = (1000 * (pictures - window.pictures)) / span;
    const stalled = stalls > window.stalls;
    let next = this.pixels;
    if (stalled && rate < 0.95 * TARGET_PICTURES_PER_SECOND) {
      this.hold =
        this.pixels >= 0.85 * this.failed
          ? Math.min(2 * this.hold, MAX_HOLD_WINDOWS)
          : CEILING_HOLD_WINDOWS;
      this.failed = this.pixels;
      this.ceiling = this.pixels;
      this.held = 0;
      next = this.pixels * clamp(rate / TARGET_PICTURES_PER_SECOND, 0.5, 0.85);
    } else if (!stalled || rate >= 1.1 * TARGET_PICTURES_PER_SECOND) {
      if (this.pixels >= 0.9 * this.ceiling) {
        this.held += 1;
        if (this.held >= this.hold) {
          this.ceiling = Infinity;
          this.held = 0;
        }
      }
      next = Math.min(this.pixels * GROWTH, Math.max(this.pixels, 0.9 * this.ceiling));
    }
    next = clamp(Math.round(next), MIN_PREVIEW_PIXELS, this.max);
    if (next === this.pixels) return undefined;
    this.pixels = next;
    return next;
  }
}
