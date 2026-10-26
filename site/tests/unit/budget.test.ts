// The previews' size policy (src/live/budget.ts) against a model GPU that
// traces `capacity` preview pixels a frame: a preview at most that large
// arrives every frame; a larger one takes longer, and the edits between
// wait (a stall each frame).

import { describe, expect, it } from 'vitest';

import {
  BUDGET_WINDOW_MS,
  CEILING_HOLD_WINDOWS,
  GAP_MS,
  MAX_HOLD_WINDOWS,
  MIN_PREVIEW_PIXELS,
  PreviewBudget,
  START_PREVIEW_PIXELS,
} from '../../src/live/budget';

const FRAME_MS = 1000 / 60;

/** The median of `values`. */
const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

/**
 * Steers `budget` for `frames` frames of `frameMs` each (60 Hz by default),
 * an edit each, on a GPU that traces `capacity(frame)` preview pixels a
 * frame: a larger preview takes several frames, and the edits between wait
 * (a stall each frame). The sizes it held, a frame each.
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
    budget.frame(time, pictures, stalls, true, f + 1);
  }
  return sizes;
}

/** A hand-made window's frame: exactly 250 ms in 16 frames, 64 a second. */
const FEED_MS = BUDGET_WINDOW_MS / 16;

/** Feeds a budget hand-made windows of steering, its counts spread over each window's frames. */
class Feed {
  time = 0;
  pictures = 0;
  stalls = 0;
  edits = 0;
  constructor(readonly budget: PreviewBudget) {
    budget.frame(0, 0, 0, true, 0);
  }
  /** One window adding `pictures` (four times the rate a second), `stalls` and `edits` (an edit a frame unless given); what its last frame returned. */
  window({ pictures, stalls = 0, edits = 16 }: { pictures: number; stalls?: number; edits?: number }) {
    const [p, s, e] = [this.pictures, this.stalls, this.edits];
    let result: number | undefined;
    for (let i = 1; i <= 16; i++) {
      this.time += FEED_MS;
      this.pictures = p + Math.round((pictures * i) / 16);
      this.stalls = s + Math.round((stalls * i) / 16);
      this.edits = e + Math.round((edits * i) / 16);
      result = this.budget.frame(this.time, this.pictures, this.stalls, true, this.edits);
    }
    return result;
  }
  /** A frame without steering, then the first frame of steering again (a new window). */
  pause() {
    this.time += FEED_MS;
    this.budget.frame(this.time, this.pictures, this.stalls, false, this.edits);
    this.restart();
  }
  /** Starts a window now, after one was dropped (a pause, a new target). */
  restart() {
    this.budget.frame(this.time, this.pictures, this.stalls, true, this.edits);
  }
}

describe('PreviewBudget', () => {
  it('grows while the previews keep up, up to the largest preview', () => {
    const budget = new PreviewBudget(518_400);
    expect(budget.pixels).toBe(START_PREVIEW_PIXELS);
    // A step every second window: the window after a growth is not judged.
    const sizes = steer(budget, 360, () => Infinity);
    expect(sizes.at(-1)).toBe(518_400);
    // A step every window, by a quarter.
    const first = sizes.findIndex((p) => p !== START_PREVIEW_PIXELS);
    expect(sizes[first]).toBe(125_000);
    expect(Math.abs(first - BUDGET_WINDOW_MS / FRAME_MS)).toBeLessThan(3);
  });

  it('settles just under what the GPU traces a frame, from above and from below', () => {
    for (const start of [20_000, 400_000]) {
      const budget = new PreviewBudget(1_000_000, start);
      // 15 s: growth takes two windows a step (the one after is not judged).
      const sizes = steer(budget, 900, () => 150_000);
      // The last five seconds: no larger than keeps the rate within the
      // policy's band around the target (SLOW), but while probing, rarely,
      // and otherwise not much smaller.
      const late = sizes.slice(600);
      const over = late.filter((p) => p > 150_000 / 0.95).length;
      expect(over / late.length).toBeLessThan(0.15);
      expect(median(late)).toBeGreaterThan(0.6 * 150_000);
      expect(median(late)).toBeLessThanOrEqual(150_000 / 0.95);
    }
  });

  it('shrinks within a second when the GPU is much slower than the start', () => {
    const budget = new PreviewBudget(1_000_000);
    const sizes = steer(budget, 120, () => 15_000);
    // Within the policy's band around the target by the end of the first second.
    const within = sizes.findIndex((p) => p <= 15_000 / 0.95);
    expect(within).toBeGreaterThan(0);
    expect(within).toBeLessThan(60);
    expect(Math.min(...sizes)).toBeGreaterThanOrEqual(MIN_PREVIEW_PIXELS);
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
    const overLate = sizes.slice(60 * 60).filter((p) => p > 100_000 / 0.95).length;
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
      budget.frame(time, pictures, 0, true, pictures);
    }
    expect(budget.pixels).toBe(100_000);
  });

  // Value: protects=the reader's choice of 30, 60 or 120 previews a second moves the size: a lower target grows it, a higher one shrinks it on the same GPU; fails_when=setTarget leaves the old rate or the old ceiling in force; why_new=the target became the reader's choice (T14 second pass); seam=the model GPU at a 120 Hz refresh; no_claim=the controls (orbit-view.test.tsx)
  it('aims for the rate the reader chose', () => {
    // At 120 Hz a GPU that traces 200 000 preview pixels in a frame.
    const refreshMs = 1000 / 120;
    const budget = new PreviewBudget(2_000_000, 100_000, 120);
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

  // Value: protects=the policy's three states (free, capped by a ceiling, holding just under it) each answer the dead band (stalls at about the target: hold), stalls at well over the target (grow) and a pause (the window is dropped, the ceiling kept), and the window after a growth is not judged; fails_when=the dead band shrinks or grows, a fast window with stalls is taken as too slow, a pause resets the ceiling, or the first window at a grown size is judged; why_new=state-machines review, T14 second and third passes; seam=hand-made windows; no_claim=none
  it('holds in the dead band, grows when the previews outrun the target despite stalls, and keeps its ceiling over a pause', () => {
    const free = new Feed(new PreviewBudget(1_000_000, 100_000));
    // 60 a second with a stall: about the target, the size stays.
    expect(free.window({ pictures: 15, stalls: 1 })).toBeUndefined();
    // 72 a second despite stalls: the previews outrun the target.
    expect(free.window({ pictures: 18, stalls: 1 })).toBe(125_000);
    // The first window at the new size is not judged, however slow.
    expect(free.window({ pictures: 1, stalls: 16 })).toBeUndefined();
    const capped = new Feed(new PreviewBudget(1_000_000, 100_000));
    // Too slow: the ceiling is 100 000, the size halves.
    expect(capped.window({ pictures: 5, stalls: 1 })).toBe(50_000);
    expect(capped.window({ pictures: 15, stalls: 1 })).toBeUndefined();
    // A pause drops the window, not the ceiling.
    capped.pause();
    expect(capped.window({ pictures: 18, stalls: 1 })).toBe(62_500);
    for (let i = 0; i < 6; i++) capped.window({ pictures: 16 });
    // Grown to just under the ceiling and held there.
    expect(capped.budget.pixels).toBe(90_000);
  });

  it('judges only the frames while the reader steers', () => {
    const budget = new PreviewBudget(1_000_000);
    let time = 0;
    for (let i = 0; i < 100; i++) {
      time += FRAME_MS;
      expect(budget.frame(time, i, 0, false, i)).toBeUndefined();
    }
    // A window does not span a pause: the first steering frame starts one.
    const feed = new Feed(budget);
    expect(feed.window({ pictures: 16 })).toBe(125_000);
  });
});

// Value: protects=each window is judged against what it could reach (the target, no more than the frames the page drew, and for a shortfall the edits there were), the window after a growth is skipped, and a change of target lifts the ceiling found at the old one at once; a budget held at its cap neither grows nor counts sparse or dead-band windows, counts fast ones with stalls, and keeps its count over a pause; fails_when=a 120 target on a 60 Hz display never grows and halves at a stall, key repeat at 30 a second shrinks the previews by half, setTarget keeps the old ceiling or the open window, or the held count mishandles a window; why_new=performance, testing and state-machines review, T14 third pass; seam=hand-made windows; no_claim=a real GPU's timing
describe('PreviewBudget windows', () => {
  it('grows at a 120 target on a page that draws 64 frames a second', () => {
    const feed = new Feed(new PreviewBudget(1_000_000, 100_000, 120));
    // Every frame brings a preview: as many as the page can show.
    expect(feed.window({ pictures: 16 })).toBe(125_000);
  });

  it('measures a shortfall against the edits there were', () => {
    const feed = new Feed(new PreviewBudget(1_000_000, 100_000));
    // Key repeat: 32 edits a second, 28 previews, a stall. Against 60 that
    // would halve the size; against the edits it is a small shortfall.
    expect(feed.window({ pictures: 7, stalls: 1, edits: 8 })).toBe(85_000);
  });

  it('lifts the ceiling found at the old target at once', () => {
    const feed = new Feed(new PreviewBudget(1_000_000, 100_000));
    expect(feed.window({ pictures: 5, stalls: 1 })).toBe(50_000);
    // The open window is dropped too: the next one judges at the new rate.
    feed.budget.setTarget(30);
    feed.restart();
    const sizes = [1, 2, 3, 4, 5].map(() => feed.window({ pictures: 8 }));
    // 32 a second at a target of 30: up past the old cap of 90 000.
    expect(sizes.filter((s) => s !== undefined)).toEqual([62_500, 78_125, 97_656]);
  });

  it('keeps a capped size while sparse edits prove nothing', () => {
    const feed = new Feed(new PreviewBudget(1_000_000, 100_000));
    feed.window({ pictures: 5, stalls: 1 });
    for (let i = 0; i < 10; i++) expect(feed.window({ pictures: 2, edits: 2 })).toBeUndefined();
    expect(feed.budget.pixels).toBe(50_000);
  });

  /** A budget at its cap: ceiling 100 000, size 90 000, no window held yet. */
  const holding = () => {
    const feed = new Feed(new PreviewBudget(1_000_000, 100_000));
    feed.window({ pictures: 5, stalls: 1 });
    // 62 500, 78 125, then 90 000, each growth followed by a window not judged.
    for (let i = 0; i < 6; i++) feed.window({ pictures: 16 });
    expect(feed.budget.pixels).toBe(90_000);
    return feed;
  };

  it('neither grows nor counts dead-band and sparse windows at its cap', () => {
    const feed = holding();
    for (let i = 0; i < 10; i++) {
      expect(feed.window({ pictures: 15, stalls: 1 })).toBeUndefined();
      expect(feed.window({ pictures: 2, edits: 2 })).toBeUndefined();
    }
    // Still within the first eight windows that count.
    for (let i = 0; i < 6; i++) expect(feed.window({ pictures: 16 })).toBeUndefined();
  });

  it('counts fast windows with stalls at its cap, and keeps the count over a pause', () => {
    const feed = holding();
    for (let i = 0; i < 3; i++) feed.window({ pictures: 18, stalls: 1 });
    feed.pause();
    for (let i = 0; i < 4; i++) feed.window({ pictures: 18, stalls: 1 });
    // The eighth window held lifts the ceiling; the next grows past it.
    expect(feed.window({ pictures: 18, stalls: 1 })).toBeUndefined();
    expect(feed.window({ pictures: 18, stalls: 1 })).toBe(112_500);
  });

  // Value: protects=a gap in the frames (a hidden tab: one interval over GAP_MS and GAP_FACTOR times the one before) drops its window and nothing else: the window after a growth stays unjudged over it, a capped budget keeps its ceiling and a held one its count, while a GPU whose every frame is slow is still judged and shrinks, and a window that long frames stretch under the gap is judged; fails_when=a window's length alone decides (the fifth pass dropped every window of a GPU with frames over a second apart, so it never shrank), the gap check runs after the settling check, or a gap resets the ceiling or the held count; why_new=performance, testing and state-machines review, T14 sixth pass; seam=Feed's hand-made windows and steer's slow frames; no_claim=a real tab's timing
  it('drops a gap in the frames and nothing else, and judges a slow GPU', () => {
    const settling = new Feed(new PreviewBudget(1_000_000, 100_000));
    expect(settling.window({ pictures: 18, stalls: 1 })).toBe(125_000);
    settling.time += 2 * GAP_MS;
    settling.restart();
    expect(settling.window({ pictures: 1, stalls: 16 })).toBeUndefined();
    expect(settling.budget.pixels).toBe(125_000);
    expect(settling.window({ pictures: 5, stalls: 1 })).toBe(62_500);

    const capped = new Feed(new PreviewBudget(1_000_000, 100_000));
    expect(capped.window({ pictures: 5, stalls: 1 })).toBe(50_000);
    capped.time += 2 * GAP_MS;
    capped.restart();
    for (let i = 0; i < 8; i++) capped.window({ pictures: 16 });
    expect(capped.budget.pixels).toBe(90_000);

    const held = holding();
    for (let i = 0; i < 3; i++) held.window({ pictures: 18, stalls: 1 });
    held.time += 2 * GAP_MS;
    held.restart();
    for (let i = 0; i < 4; i++) held.window({ pictures: 18, stalls: 1 });
    expect(held.window({ pictures: 18, stalls: 1 })).toBeUndefined();
    expect(held.window({ pictures: 18, stalls: 1 })).toBe(112_500);

    // A GPU 50 times too slow: 1.2 s a frame, a tenth of a preview each.
    const slow = new PreviewBudget(1_000_000, 100_000);
    steer(slow, 20, () => 10_000, 0, 1200);
    expect(slow.pixels).toBeLessThan(100_000);

    // Two 200 ms frames, a preview every other one, an edit waiting at each.
    const stretched = new PreviewBudget(1_000_000, 100_000);
    stretched.frame(0, 0, 0, true, 0);
    expect(stretched.frame(200, 0, 1, true, 1)).toBeUndefined();
    expect(stretched.frame(400, 1, 2, true, 2)).toBe(50_000);
  });

  it('lifts the ceiling of a held budget when the target changes', () => {
    const feed = holding();
    feed.budget.setTarget(30);
    feed.restart();
    feed.window({ pictures: 9 });
    expect(feed.budget.pixels).toBe(112_500);
  });

  // Value: protects=the window after a growth stays unjudged over a new target and over a pause (its previews run on new sessions, whose first traces are slower), and the window after it is judged again; fails_when=setTarget clears the settling mark (a growth, a new Min FPS and one slow first window halve the size and set a ceiling), or a pause clears it; why_new=state-machines review, T14 fourth pass (the wrong row and the untested pause cell); seam=Feed's hand-made windows; no_claim=none
  it('keeps the window after a growth unjudged over a new target and over a pause', () => {
    const feed = new Feed(new PreviewBudget(1_000_000, 100_000));
    expect(feed.window({ pictures: 18, stalls: 1 })).toBe(125_000);
    feed.budget.setTarget(30);
    feed.restart();
    expect(feed.window({ pictures: 1, stalls: 16 })).toBeUndefined();
    expect(feed.budget.pixels).toBe(125_000);
    const paused = new Feed(new PreviewBudget(1_000_000, 100_000));
    expect(paused.window({ pictures: 18, stalls: 1 })).toBe(125_000);
    paused.pause();
    expect(paused.window({ pictures: 1, stalls: 16 })).toBeUndefined();
    expect(paused.window({ pictures: 5, stalls: 1 })).toBe(62_500);
  });

  // Value: protects=the budget judges each window by the frames the page drew in it, so a display whose rate falls (a 120 Hz screen to a 60 Hz one, a power-saving cap) or one long or dropped frame never shrinks previews that arrive every frame, and a window stretched by a gap in the frames (a hidden tab, a locked phone) is dropped rather than judged too slow; fails_when=the reachable rate is a remembered maximum again (the fourth pass: previews collapsed to the minimum after the display slowed, and one dropped frame at 60 Hz shrank them), or a gap in the frames with a stall halves the size; why_new=performance, testing, api-contract, state-machines and adversarial review, T14 fifth pass, and the red team (the unbounded window); seam=hand-driven frames; no_claim=the browser's frame pacing
  it('keeps previews that arrive every frame when the display slows, a frame drops or the frames pause', () => {
    const run = (budget: PreviewBudget, clock: { time: number; pictures: number }, hz: number, ms: number) => {
      for (const end = clock.time + ms; clock.time < end; ) {
        clock.time += 1000 / hz;
        clock.pictures += 1;
        budget.frame(clock.time, clock.pictures, 0, true, clock.pictures);
      }
    };
    // A 120 Hz screen, then a 60 Hz one (or Low Power Mode, Energy Saver).
    for (const target of [120, 60]) {
      const budget = new PreviewBudget(4_000_000, 100_000, target);
      const clock = { time: 0, pictures: 0 };
      budget.frame(0, 0, 0, true, 0);
      run(budget, clock, 120, 2000);
      const before = budget.pixels;
      run(budget, clock, 60, 4000);
      expect(budget.pixels, `Min FPS ${target}`).toBeGreaterThanOrEqual(before);
    }
    // One long frame (a garbage collection) or one dropped frame at 60 Hz,
    // at every phase of the windows.
    for (const pauseMs of [300, 1000 / 30]) {
      for (let offset = 0; offset < 16; offset++) {
        const budget = new PreviewBudget(4_000_000, 100_000, 60);
        const clock = { time: 0, pictures: 0 };
        budget.frame(0, 0, 0, true, 0);
        run(budget, clock, 60, 2000 + (offset * 1000) / 60);
        const before = budget.pixels;
        clock.time += pauseMs;
        clock.pictures += 1;
        budget.frame(clock.time, clock.pictures, 0, true, clock.pictures);
        run(budget, clock, 60, 1000);
        expect(budget.pixels, `${pauseMs} ms at ${offset}`).toBeGreaterThanOrEqual(before);
      }
    }
    // Two seconds without a frame, an edit waiting through them: dropped.
    const feed = new Feed(new PreviewBudget(1_000_000, 100_000));
    feed.window({ pictures: 15, stalls: 1 });
    feed.time += 2 * GAP_MS;
    feed.stalls += 1;
    feed.edits += 1;
    feed.budget.frame(feed.time, feed.pictures, feed.stalls, true, feed.edits);
    expect(feed.budget.pixels).toBe(100_000);
  });
});
