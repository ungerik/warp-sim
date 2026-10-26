// How many pixels an interactive view's previews hold while the reader
// steers it: as many as still let a new preview reach the canvas at the
// target rate (30, 60 or 120 a second, the reader's choice) on the reader's
// GPU. Pure, so the policy is unit tested (tests/unit/budget.test.ts).
//
//   each BUDGET_WINDOW_MS with a preview on the canvas (the reader steers),
//   against the rate the window could reach: the target, but no more than
//   the frames the page drew (a 60 Hz display shows at most 60 new pictures
//   a second, whatever the target) and, for a shortfall, the edits the
//   reader made:
//     previews too slow: an edit had to wait for a free preview session
//     (a stall) and fewer than SLOW · that rate arrived
//        ──► smaller, in proportion to the shortfall (at most by half);
//            the size that was too slow becomes the ceiling
//     previews kept up: at least FAST · that rate arrived, or no edit waited
//     while at least KEPT_UP · that rate arrived
//        ──► larger by GROWTH, at most just under the ceiling; after
//            CEILING_HOLD_WINDOWS such windows there the ceiling is lifted,
//            so a scene that got cheaper (the reader flew away from the
//            hole) or a GPU that got faster is found again. A size too slow
//            again about where it was before doubles the wait, up to
//            MAX_HOLD_WINDOWS, so a GPU at its limit is probed ever more
//            rarely
//     otherwise (sparse edits, or about at the target)
//        ──► the size stays
//
// A reader who drags slowly sends fewer edits than the target: the size
// never grows on them, and a shortfall counts only against the edits made.
// The window after the previews grew is not judged, over a pause or a new
// target too: the first previews at the new size run on new sessions, whose
// first trace is slower, and would make a size that keeps up look too slow.
// After shrinking, a window still too slow shrinks them again at once. A
// window with a gap in the frames (a hidden tab, a locked phone: one frame
// interval over GAP_MS and GAP_FACTOR times the one before) says nothing about
// the GPU and is dropped; a GPU whose every frame is slow is judged.

/** The rates the reader can choose, new previews per second. */
export const TARGET_OPTIONS = [30, 60, 120] as const;

/** New previews per second the policy aims for until the reader chooses. */
export const DEFAULT_TARGET = 60;

/** The smallest preview, about 133×75 for a 16:9 canvas. */
export const MIN_PREVIEW_PIXELS = 10_000;

/** The previews' size before the policy has judged any: `web::PREVIEW_PIXELS`. */
export const START_PREVIEW_PIXELS = 100_000;

/** How long a stretch of steering each judgement covers, in milliseconds. */
export const BUDGET_WINDOW_MS = 250;

/** A frame interval over GAP_MS and GAP_FACTOR times the one before is a gap in the frames, not a slow GPU. */
export const GAP_MS = 4 * BUDGET_WINDOW_MS;
export const GAP_FACTOR = 4;

/** How much larger the previews get after a window that kept up. */
export const GROWTH = 1.25;

/** Shares of the rate a window could reach: below SLOW with a stall is too slow; FAST or more, or KEPT_UP or more without a stall, kept up. */
export const SLOW = 0.95;
export const FAST = 1.1;
export const KEPT_UP = 0.9;

/** The most and the least a window that was too slow shrinks the size by. */
export const MAX_SHRINK = 0.5;
export const MIN_SHRINK = 0.85;

/** How far under the ceiling growth stops. */
export const CEILING_MARGIN = 0.9;

/** A failure at this share of the last failed size or more counts as the same limit. */
export const SAME_LIMIT = 0.7;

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
  /** Where the current window started (its time, the renderer's counts then) and its frames so far. */
  private window:
    | { time: number; pictures: number; stalls: number; edits: number; frames: number }
    | undefined;
  /** The size just grew: the next window is not judged. */
  private settling = false;
  /** The last frame's time and the interval before it, to tell a gap in the frames. */
  private last: number | undefined;
  private interval = 0;

  /**
   * `max` is the largest preview of this view (its full image's pixels);
   * `start` the size to begin with; `target` the previews per second aimed for.
   */
  constructor(
    private max: number,
    start = START_PREVIEW_PIXELS,
    private target: number = DEFAULT_TARGET,
  ) {
    this.max = Math.max(MIN_PREVIEW_PIXELS, max);
    this.pixels = clamp(Math.round(start), MIN_PREVIEW_PIXELS, this.max);
  }

  /**
   * Aims for another rate from the next window on. What was learned about
   * sizes at the old rate no longer holds: the ceiling goes, the size stays
   * (and the window after a growth is still not judged).
   */
  setTarget(target: number): void {
    if (target === this.target) return;
    this.target = target;
    this.ceiling = Infinity;
    this.failed = Infinity;
    this.hold = CEILING_HOLD_WINDOWS;
    this.held = 0;
    this.window = undefined;
  }

  /**
   * One frame of the live loop at `time` (ms): the renderer's pictures,
   * stalls and edits so far, and whether the canvas shows a preview whose
   * full image has not started (LiveHandle.previewing; not changing, which
   * is true from the edit on, before the edit's preview could arrive).
   * Returns the new size when it changes.
   */
  frame(
    time: number,
    pictures: number,
    stalls: number,
    previewing: boolean,
    edits: number,
  ): number | undefined {
    const gap = this.last === undefined ? 0 : time - this.last;
    this.last = time;
    const paused = gap > GAP_MS && gap > GAP_FACTOR * this.interval;
    // The interval a gap is told by: the gap itself after one, so a GPU
    // whose every frame is that slow is judged from its next window on.
    this.interval = gap;
    if (!previewing) {
      this.window = undefined;
      return undefined;
    }
    const window = this.window;
    if (!window || paused) {
      // A new window from this frame: a gap in the frames (a hidden tab)
      // says nothing about the GPU.
      this.window = { time, pictures, stalls, edits, frames: 0 };
      return undefined;
    }
    window.frames += 1;
    const span = time - window.time;
    if (span < BUDGET_WINDOW_MS) return undefined;
    this.window = { time, pictures, stalls, edits, frames: 0 };
    if (this.settling) {
      this.settling = false;
      return undefined;
    }
    const perSecond = (n: number) => (1000 * n) / span;
    const rate = perSecond(pictures - window.pictures);
    const stalled = stalls > window.stalls;
    // What the window could reach: the target, as fast as the page drew.
    const reachable = Math.min(this.target, perSecond(window.frames));
    // A shortfall is measured against the edits there were to show.
    const wanted = Math.min(reachable, perSecond(edits - window.edits));
    // Growth stops at the same whole number the size is rounded to, so a
    // size held there is seen as at the ceiling.
    const cap = Math.round(CEILING_MARGIN * this.ceiling);
    let next = this.pixels;
    if (stalled && rate < SLOW * wanted) {
      this.hold =
        this.pixels >= SAME_LIMIT * this.failed
          ? Math.min(2 * this.hold, MAX_HOLD_WINDOWS)
          : CEILING_HOLD_WINDOWS;
      this.failed = this.pixels;
      this.ceiling = this.pixels;
      this.held = 0;
      next = this.pixels * clamp(rate / wanted, MAX_SHRINK, MIN_SHRINK);
    } else if (rate >= FAST * reachable || (!stalled && rate >= KEPT_UP * reachable)) {
      if (this.pixels >= cap) {
        this.held += 1;
        if (this.held >= this.hold) {
          this.ceiling = Infinity;
          this.held = 0;
        }
      }
      next = Math.min(this.pixels * GROWTH, Math.max(this.pixels, cap));
    }
    next = clamp(Math.round(next), MIN_PREVIEW_PIXELS, this.max);
    if (next === this.pixels) return undefined;
    this.settling = next > this.pixels;
    this.pixels = next;
    return next;
  }
}
