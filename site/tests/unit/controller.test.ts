// The figure's lifecycle (src/live/controller.ts), every path without a GPU:
// poster first, lazy activation, the live loop to done, the fallbacks
// (WebGPU absent, start failed or timed out, device lost while live or after
// done, a trapped WASM instance), retry, one live canvas at a time, and every
// input a state ignores.

import { describe, expect, it } from 'vitest';

import { FigureController, type FigureState, type Snapshot } from '../../src/live/controller';
import { SceneError } from '../../src/live/engine';
import { LiveSlot } from '../../src/live/slot';
import { FakeEngine, ManualScheduler, settle } from './fakes';

function figure(
  id: string,
  engine: FakeEngine,
  slot = new LiveSlot(),
  loadScene = async () => '{"scene": true}',
) {
  const scheduler = new ManualScheduler();
  const states: Snapshot['state'][] = [];
  const controller = new FigureController({
    id,
    engine,
    slot,
    scheduler,
    loadScene,
    canvas: () => document.createElement('canvas'),
    onChange: (s) => {
      if (states.at(-1) !== s.state) states.push(s.state);
    },
  });
  return { controller, scheduler, states, slot };
}

describe('FigureController', () => {
  it('shows the poster until the figure is visible, then renders live to done', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler, states, slot } = figure('a', engine);
    expect(controller.current.state).toBe('poster');
    expect(engine.starts).toBe(0);

    controller.setVisible(true);
    expect(controller.current.state).toBe('starting');
    expect(slot.holderId).toBe('a');
    await settle();
    expect(controller.current.state).toBe('live');
    expect(controller.current.adapter).toContain('Fake GPU');

    scheduler.tick();
    expect(controller.current.progress).toBeCloseTo(1 / 3);
    scheduler.tick();
    scheduler.tick();
    expect(controller.current.state).toBe('done');
    expect(controller.current.progress).toBe(1);
    expect(scheduler.pendingFrames).toBe(0);
    expect(scheduler.pendingIntervals).toBe(1);
    expect(states).toEqual(['starting', 'live', 'done']);
  });

  it('keeps the labelled poster when the browser has no WebGPU', async () => {
    const engine = new FakeEngine(false);
    const { controller } = figure('a', engine);
    expect(controller.current.state).toBe('unsupported');
    controller.setVisible(true);
    await settle();
    expect(controller.current.state).toBe('unsupported');
    expect(engine.starts).toBe(0);
  });

  it('falls back to the poster when the GPU cannot start, and retries', async () => {
    const engine = new FakeEngine();
    engine.failNext = new Error('no GPU adapter');
    const { controller, slot } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    expect(controller.current).toMatchObject({ state: 'failed', error: 'no GPU adapter' });
    expect(slot.holderId).toBeUndefined();

    controller.retry();
    await settle();
    expect(controller.current.state).toBe('live');
    expect(engine.starts).toBe(2);
  });

  it('falls back when the device is lost while live, or after done', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    scheduler.tick();
    controller.loseDevice();
    scheduler.tick();
    expect(controller.current.state).toBe('failed');
    expect(controller.current.error).toContain('device lost');
    expect(engine.handles[0].freed).toBe(true);
    expect(scheduler.pendingFrames).toBe(0);

    controller.retry();
    await settle();
    scheduler.tick();
    scheduler.tick();
    scheduler.tick();
    expect(controller.current.state).toBe('done');
    controller.loseDevice();
    scheduler.elapse();
    expect(controller.current.state).toBe('failed');
    expect(engine.handles[1].freed).toBe(true);
    expect(scheduler.pendingIntervals).toBe(0);
  });

  it('releases the device when the figure leaves the viewport', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler, slot } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    scheduler.tick();
    controller.setVisible(false);
    expect(controller.current.state).toBe('poster');
    expect(engine.handles[0].freed).toBe(true);
    expect(slot.holderId).toBeUndefined();
    scheduler.tick();
    expect(engine.handles[0].frames).toBe(1);

    // Back in view: live again, with a new device.
    controller.setVisible(true);
    await settle();
    expect(controller.current.state).toBe('live');
    expect(engine.handles).toHaveLength(2);
  });

  it('frees a device that arrives after the figure left the viewport', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    controller.setVisible(false);
    engine.resolve();
    await settle();
    expect(controller.current.state).toBe('poster');
    expect(engine.handles[0].freed).toBe(true);
  });

  // Value: protects=a figure that loses the slot or leaves the viewport while its scene file is still loading never creates a GPU device (the design's one live canvas at a time: no device without the slot); fails_when=start() stops checking for a stop between loading the scene and engine.start, so the stale start opens a second device beside the figure now live and frees it only afterwards; why_new=the existing late-device test holds engine.start, so the stop always lands after the device was requested; seam=none (loadScene is the controller's own option); no_claim=a fetch the browser cancels
  it('starts no GPU device for a figure stopped while its scene loads', async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const arrivals: ((text: string) => void)[] = [];
    const slow = () => new Promise<string>((resolve) => arrivals.push(resolve));
    const a = figure('a', engine, slot, slow);
    const b = figure('b', engine, slot);

    // a starts loading; b takes the slot before a's scene arrives.
    a.controller.setVisible(true);
    expect(a.controller.current.state).toBe('starting');
    b.controller.setVisible(true);
    expect(a.controller.current.state).toBe('poster');
    arrivals[0]('{"scene": true}');
    await settle();
    expect(engine.starts).toBe(1);
    expect(b.controller.current.state).toBe('live');
    expect(slot.holderId).toBe('b');

    // a back in view takes the slot again, and leaves before its scene arrives.
    a.controller.setVisible(true);
    expect(b.controller.current.state).toBe('poster');
    a.controller.setVisible(false);
    arrivals[1]('{"scene": true}');
    await settle();
    expect(engine.starts).toBe(1);
    expect(a.controller.current.state).toBe('poster');
    expect(slot.holderId).toBeUndefined();
  });

  it('keeps one live canvas on the page: the next figure takes the slot', async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const a = figure('a', engine, slot);
    const b = figure('b', engine, slot);
    a.controller.setVisible(true);
    await settle();
    expect(a.controller.current.state).toBe('live');

    b.controller.setVisible(true);
    expect(a.controller.current.state).toBe('poster');
    expect(engine.handles[0].freed).toBe(true);
    await settle();
    expect(b.controller.current.state).toBe('live');
    expect(slot.holderId).toBe('b');
    // a's loop stopped with its device.
    a.scheduler.tick();
    expect(engine.handles[0].frames).toBe(0);
  });

  // Value: protects=a start that never settles (a WASM trap inside LiveView.start, an adapter request the browser never answers) fails the figure after START_TIMEOUT_MS instead of leaving it 'starting' with the slot held, and a device that arrives after that is freed; fails_when=the timeout is dropped, not cancelled once live, or the late device is kept; why_new=core review (a panic in LiveView.start left the figure starting for good); seam=Scheduler.after; no_claim=the 30 s figure itself
  it('fails a start that never settles, and frees the device that comes late', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller, scheduler, slot } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    expect(controller.current.state).toBe('starting');
    scheduler.expire();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'gpu' });
    expect(controller.current.error).toMatch(/did not start within 30 s/);
    expect(slot.holderId).toBeUndefined();
    engine.resolve();
    await settle();
    expect(engine.handles[0].freed).toBe(true);
    expect(controller.current.state).toBe('failed');

    // A start that does settle cancels its timeout.
    engine.hold = false;
    controller.retry();
    await settle();
    expect(controller.current.state).toBe('live');
    expect(scheduler.pendingTimeouts).toBe(0);
  });

  // Value: protects=a WASM trap while live fails the figure, releases the slot and drops the handle even though freeing the trapped instance throws, and leaving the viewport afterwards does not throw again; fails_when=end() frees before it releases, so a throwing free() leaves the figure 'live' with the slot held and the error escaping the animation frame; why_new=red-team review; seam=FakeHandle.trapped; no_claim=re-instantiating the module
  it('survives a trapped WASM instance whose free() throws', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler, slot } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    engine.handles[0].trapped = true;
    scheduler.tick();
    expect(controller.current).toMatchObject({ state: 'failed', error: 'unreachable' });
    expect(slot.holderId).toBeUndefined();
    expect(scheduler.pendingFrames).toBe(0);
    expect(() => controller.setVisible(false)).not.toThrow();
    expect(() => controller.dispose()).not.toThrow();
  });

  // Value: protects=a scene the renderer rejects (SceneError, from the fetch or LiveView.start) is told apart from a GPU failure, so the label blames the right thing; fails_when=fail() stops classifying, or classifies by message text; why_new=api-contract and design review, and QA (a missing scene read 'GPU unavailable'); seam=FakeEngine.failNext; no_claim=the label's wording (renderer.test.tsx)
  it('tells a scene failure from a GPU failure', async () => {
    const engine = new FakeEngine();
    engine.failNext = new SceneError('entities[0] (bh).mass: must be finite and > 0');
    const { controller } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'scene' });
    engine.failNext = new Error('no GPU adapter');
    controller.retry();
    await settle();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'gpu' });
    controller.retry();
    await settle();
    expect(controller.current).toMatchObject({ state: 'live', failure: undefined });
  });

  // Value: protects=the renderer starts loading together with the scene file instead of after it (one round trip less before the canvas goes live); fails_when=start() awaits the scene before prepare(); why_new=performance review (scene, glue and wasm were three sequential fetches); seam=Engine.prepare; no_claim=the browser's network order
  it('loads the renderer while the scene file loads', async () => {
    const engine = new FakeEngine();
    const arrivals: ((text: string) => void)[] = [];
    const { controller } = figure('a', engine, new LiveSlot(), () => new Promise((r) => arrivals.push(r)));
    controller.setVisible(true);
    expect(engine.prepared).toBe(1);
    arrivals[0]('{"scene": true}');
    await settle();
    expect(controller.current.state).toBe('live');
  });

  // Value: protects=a start superseded while its device is being created finishes (and frees its device) before the next start calls engine.start, so the stale start never configures the figure's canvas after the current one; and its rejection never overwrites the current state; fails_when=starts run concurrently on one canvas again; why_new=state-machines review (stale starts guarded only the controller's state, not the canvas); seam=FakeEngine.hold; no_claim=the browser's canvas context
  it('lets a stale start finish before the next one starts', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    controller.setVisible(false);
    controller.setVisible(true);
    await settle();
    expect(engine.starts).toBe(1);
    engine.failNext = new Error('the stale start failed');
    engine.hold = false;
    engine.resolve();
    await settle();
    await settle();
    expect(engine.starts).toBe(2);
    expect(controller.current).toMatchObject({ state: 'live', error: undefined });
  });

  // Value: protects=dispose (the component unmounted) frees the device and the slot in every live state, and leaves the snapshot at the poster, so the same controller remounted (React Fast Refresh, an Activity shown again) goes live again; fails_when=dispose keeps 'live'/'done' and the remounted figure ignores setVisible(true), or dispose stops calling end(); why_new=state-machines and testing review (no test disposed a live figure); seam=none; no_claim=React's effect order
  it('disposes a live or finished figure, which can start again when remounted', async () => {
    for (const target of ['starting', 'live', 'done'] as const) {
      const engine = new FakeEngine();
      engine.hold = target === 'starting';
      const { controller, scheduler, slot } = figure('a', engine);
      controller.setVisible(true);
      await settle();
      if (target === 'done') [1, 2, 3].forEach(() => scheduler.tick());
      expect(controller.current.state).toBe(target);
      controller.dispose();
      expect(controller.current.state, target).toBe('poster');
      expect(slot.holderId, target).toBeUndefined();
      expect(scheduler.pendingFrames + scheduler.pendingIntervals, target).toBe(0);
      engine.hold = false;
      engine.resolve();
      await settle();
      expect(engine.handles[0].freed, target).toBe(true);
      controller.setVisible(true);
      await settle();
      expect(controller.current.state, target).toBe('live');
    }
  });

  /** A fresh figure brought to `state`, with its engine and scheduler. */
  async function reach(state: FigureState) {
    const engine = new FakeEngine(state !== 'unsupported');
    engine.hold = state === 'starting';
    if (state === 'failed') engine.failNext = new Error('no GPU adapter');
    const f = figure('a', engine);
    if (state !== 'poster' && state !== 'unsupported') {
      f.controller.setVisible(true);
      await settle();
    }
    if (state === 'done') [1, 2, 3].forEach(() => f.scheduler.tick());
    expect(f.controller.current.state).toBe(state);
    return { ...f, engine };
  }

  // Value: protects=every input a state has no transition for leaves it as it is, starts nothing and frees nothing (the state matrix's ignored cells: retry outside failed, loseDevice without a device, setVisible repeated, leaving the viewport while not live); fails_when=a guard in setVisible, retry or loseDevice is widened, so a repeated visibility report starts a second device, a stray Retry restarts a live figure, or a hidden failed figure clears its label; why_new=state-machines review (45 FigureController cells untested); seam=none; no_claim=the transitions themselves (the tests above)
  it('ignores every input a state has no transition for', async () => {
    const ignored: [FigureState, string, (c: FigureController) => void][] = [];
    const states: FigureState[] = ['poster', 'unsupported', 'starting', 'live', 'done', 'failed'];
    for (const state of states) {
      if (state !== 'failed') ignored.push([state, 'retry', (c) => c.retry()]);
      if (state !== 'poster') ignored.push([state, 'setVisible(true)', (c) => c.setVisible(true)]);
      if (state === 'poster' || state === 'unsupported' || state === 'failed') {
        ignored.push([state, 'setVisible(false)', (c) => c.setVisible(false)]);
      }
      if (state !== 'live' && state !== 'done') {
        ignored.push([state, 'loseDevice', (c) => c.loseDevice()]);
      }
    }
    for (const [state, input, apply] of ignored) {
      const { controller, engine, scheduler, slot } = await reach(state);
      const before = { ...controller.current, starts: engine.starts, holder: slot.holderId };
      apply(controller);
      await settle();
      scheduler.elapse();
      const after = { ...controller.current, starts: engine.starts, holder: slot.holderId };
      expect(after, `${state} × ${input}`).toEqual(before);
      expect(engine.handles.some((h) => h.freed), `${state} × ${input}`).toBe(false);
    }
  });
});
