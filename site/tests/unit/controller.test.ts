// The figure's lifecycle (src/live/controller.ts), every path without a GPU:
// poster first, lazy activation, the live loop to done, the fallbacks
// (WebGPU absent, start failed or timed out, device lost while live or after
// done, a trapped WASM instance), retry, one live canvas at a time, and every
// input a state ignores.

import { describe, expect, it } from 'vitest';

import { START_PREVIEW_PIXELS } from '../../src/live/budget';
import { FigureController, type FigureState, type Snapshot } from '../../src/live/controller';
import { RendererLoadError, SceneError, type StartOptions } from '../../src/live/engine';
import { LiveSlot } from '../../src/live/slot';
import { FakeEngine, FakeHandle, ManualScheduler, settle } from './fakes';

function figure(
  id: string,
  engine: FakeEngine,
  slot = new LiveSlot(),
  loadScene = async () => '{"scene": true}',
  /** A view the reader steers (it gets a preview budget), or the start options to give. */
  interactive: boolean | StartOptions = false,
) {
  const scheduler = new ManualScheduler();
  const states: Snapshot['state'][] = [];
  const frame = document.createElement('div');
  const controller = new FigureController({
    id,
    engine,
    slot,
    scheduler,
    loadScene,
    frame: () => frame,
    startOptions:
      typeof interactive === 'object'
        ? () => interactive
        : interactive
          ? () => ({ interactive: true })
          : undefined,
    onChange: (s) => {
      if (states.at(-1) !== s.state) states.push(s.state);
    },
  });
  return { controller, scheduler, states, slot, frame };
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

  // Value: protects=a figure that leaves the viewport while its scene file is still loading never creates a GPU device, and frees the slot for the figure waiting for it (one live canvas at a time: no device without the slot); fails_when=start() stops checking for a stop between loading the scene and engine.start, so the stale start opens a second device beside the figure now live; why_new=the existing late-device test holds engine.start, so the stop always lands after the device was requested; seam=none (loadScene is the controller's own option); no_claim=a fetch the browser cancels
  it('starts no GPU device for a figure stopped while its scene loads', async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const arrivals: ((text: string) => void)[] = [];
    const slow = () => new Promise<string>((resolve) => arrivals.push(resolve));
    const a = figure('a', engine, slot, slow);
    const b = figure('b', engine, slot);

    // a starts loading, b waits for the slot; a leaves before its scene
    // arrives, and b starts.
    a.controller.setVisible(true);
    expect(a.controller.current.state).toBe('starting');
    b.controller.setVisible(true);
    expect(b.controller.current.state).toBe('poster');
    a.controller.setVisible(false);
    expect(a.controller.current.state).toBe('poster');
    arrivals[0]('{"scene": true}');
    await settle();
    expect(engine.starts).toBe(1);
    expect(b.controller.current.state).toBe('live');
    expect(slot.holderId).toBe('b');
  });

  // Value: protects=a live figure mostly scrolled past (under a quarter in view) stops for a figure waiting in full view, and keeps its device while nobody waits; fails_when=fade is ignored (the waiting figure stays a poster while the holder's caption peeks in) or stops a holder nobody needs to leave; why_new=decision D13 of the T14 second review pass; seam=LiveSlot; no_claim=the observer's thresholds
  it('gives the slot up when mostly scrolled past and another figure waits', async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const a = figure('a', engine, slot);
    const b = figure('b', engine, slot);
    a.controller.setVisible(true);
    await settle();
    a.controller.fade();
    expect(a.controller.current.state).toBe('live');
    a.controller.setVisible(true);
    b.controller.setVisible(true);
    await settle();
    expect(b.controller.current.state).toBe('poster');
    a.controller.fade();
    await settle();
    expect([a.controller.current.state, b.controller.current.state]).toEqual(['poster', 'live']);
    expect(engine.handles[0].freed).toBe(true);
  });

  // Value: protects=one live canvas on the page, and the figure the reader is looking at keeps it: a figure scrolled into view beside it waits on its poster, with no device, and starts once the holder leaves the viewport; one that leaves again before that never starts; fails_when=a new figure takes the slot from a figure in view (the old rule: the demo the reader steers drops to its poster), or a waiting figure starts after it left; why_new=decision D13 of the T14 second review pass (the gap on the page existed only to keep the next figure from taking the slot); seam=LiveSlot; no_claim=the browser's IntersectionObserver
  it('keeps one live canvas on the page: the next figure waits until the first leaves', async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const a = figure('a', engine, slot);
    const b = figure('b', engine, slot);
    const c = figure('c', engine, slot);
    a.controller.setVisible(true);
    await settle();
    expect(a.controller.current.state).toBe('live');

    b.controller.setVisible(true);
    c.controller.setVisible(true);
    await settle();
    expect([a.controller.current.state, b.controller.current.state]).toEqual(['live', 'poster']);
    expect([engine.starts, slot.holderId, slot.waitingIds]).toEqual([1, 'a', ['b', 'c']]);
    // c leaves before its turn: it never starts.
    c.controller.setVisible(false);
    a.controller.setVisible(false);
    expect(engine.handles[0].freed).toBe(true);
    await settle();
    expect(b.controller.current.state).toBe('live');
    expect([engine.starts, slot.holderId, slot.waitingIds]).toEqual([2, 'b', []]);
    expect(c.controller.current.state).toBe('poster');
    // a's loop stopped with its device.
    a.scheduler.tick();
    expect(engine.handles[0].frames).toBe(0);
  });

  // Value: protects=a start that never settles (a WASM trap inside LiveView.start, an adapter request the browser never answers) fails the figure after START_TIMEOUT_MS instead of leaving it 'starting' with the slot held, the engine is told to give it up (its abort signal), Retry then starts again without waiting for the hung start, and a device that arrives after that is freed; fails_when=the timeout is dropped, not cancelled once live, a new start waits for the old one (Retry then only times out again), or the late device is kept; why_new=core review, and the adversarial reviews of the first fix; seam=Scheduler.after; no_claim=the 30 s figure itself
  it('fails a start that never settles, and frees the device that comes late', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller, scheduler, slot } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    expect(controller.current.state).toBe('starting');
    // The downloads' clock gave way to the GPU's own.
    expect(scheduler.pendingTimeouts).toBe(1);
    scheduler.expire();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'gpu' });
    expect(controller.current.error).toMatch(/the GPU did not start within 60 s/);
    expect(slot.holderId).toBeUndefined();

    // The engine was told to give the hung start up.
    expect(engine.signals[0]?.aborted).toBe(true);
    // Retry starts again at once, although the hung start never settled.
    engine.hold = false;
    controller.retry();
    await settle();
    expect(engine.starts).toBe(2);
    expect(controller.current.state).toBe('live');
    expect(scheduler.pendingTimeouts).toBe(0);

    // The hung start arriving at last is freed, and the live figure stays.
    engine.resolve();
    await settle();
    expect(engine.handles.find((h) => h.freed)).toBeDefined();
    expect(controller.current.state).toBe('live');
  });

  // Value: protects=a download that never settles (the scene file or the renderer on a stalled connection) fails the figure after START_TIMEOUT_MS as a load failure with a Retry, instead of leaving it 'starting' with the slot held and no way out; fails_when=the timeout is armed only around engine.start again, or a stalled download is labelled as the GPU's; why_new=Codex adversarial review of the fixes; seam=loadScene, Scheduler.after; no_claim=the 60 s figure
  it('fails a download that never settles as a load failure', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler, slot } = figure('a', engine, new LiveSlot(), () => new Promise(() => {}));
    controller.setVisible(true);
    await settle();
    scheduler.expire();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'load' });
    expect(controller.current.error).toMatch(/did not load within 60 s/);
    expect(slot.holderId).toBeUndefined();
    expect(engine.starts).toBe(0);
  });

  // Value: protects=once the renderer crashed for any figure, a figure already live or done fails as a crash at its next frame or check, instead of calling on into the trapped instance under the label 'f32 GPU, live'; fails_when=the frame loop or the check interval stops asking the engine; why_new=Claude adversarial review of the fixes; seam=FakeEngine.markCrashed; no_claim=what a trapped instance does
  it('fails live and finished figures once the renderer crashed', async () => {
    for (const target of ['live', 'done'] as const) {
      const engine = new FakeEngine();
      const { controller, scheduler } = figure('a', engine);
      controller.setVisible(true);
      await settle();
      if (target === 'done') [1, 2, 3].forEach(() => scheduler.tick());
      expect(controller.current.state).toBe(target);
      engine.markCrashed();
      if (target === 'live') scheduler.tick();
      else scheduler.elapse();
      expect(controller.current, target).toMatchObject({ state: 'failed', failure: 'crash' });
    }
  });

  // Value: protects=a WASM trap while live fails the figure as a crash, releases the slot and drops the handle even though freeing the trapped instance throws, offers no Retry (the cached module is lost until a reload), and every later start on the page is refused; leaving the viewport afterwards does not throw; fails_when=end() frees before it releases, a crash is retried into the broken instance, or the engine is not told; why_new=red-team and adversarial review; seam=FakeHandle.trapped, FakeEngine.markCrashed; no_claim=re-instantiating the module
  it('fails a trapped WASM instance as a crash, for good', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler, slot } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    engine.handles[0].trapped = true;
    scheduler.tick();
    expect(controller.current).toMatchObject({ state: 'failed', error: 'unreachable', failure: 'crash' });
    expect(slot.holderId).toBeUndefined();
    expect(scheduler.pendingFrames).toBe(0);
    expect(engine.crashed()).toBe(true);
    controller.retry();
    await settle();
    expect(engine.starts).toBe(1);
    expect(() => controller.setVisible(false)).not.toThrow();
    expect(() => controller.dispose()).not.toThrow();

    // Another figure on the page fails as a crash too, without starting.
    const other = figure('b', engine);
    other.controller.setVisible(true);
    await settle();
    expect(other.controller.current).toMatchObject({ state: 'failed', failure: 'crash' });
  });

  // Value: protects=a scene the renderer rejects (SceneError, from the fetch or LiveView.start) and a renderer that failed to download (RendererLoadError) are told apart from a GPU failure, so the label blames the right thing, and Retry clears the kind; fails_when=fail() stops classifying, classifies by message text, or retry() leaves the old kind; why_new=api-contract and design review, and QA (a missing scene read 'GPU unavailable'); seam=FakeEngine.failNext; no_claim=the label's wording (renderer.test.tsx)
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
    engine.failNext = new RendererLoadError('Failed to fetch');
    controller.retry();
    await settle();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'load' });
    controller.retry();
    expect(controller.current.failure).toBeUndefined();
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

  // Value: protects=every start draws on a canvas of its own in the figure's frame, and a superseded start's canvas leaves the page, so a start that resolves late can only configure a detached canvas (never the current run's, nor another controller's); a stale start's rejection never overwrites the current state; fails_when=starts share one canvas again, or end() leaves the old canvas in the frame; why_new=adversarial review (a shared canvas let a late start reconfigure it); seam=FakeEngine.canvases; no_claim=the browser's canvas context
  it('gives every start a canvas of its own', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller, frame } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    controller.setVisible(false);
    controller.setVisible(true);
    await settle();
    expect(engine.starts).toBe(2);
    // Stopping gave the first start up; the second is still wanted.
    expect(engine.signals.map((signal) => signal?.aborted)).toEqual([true, false]);
    const [stale, current] = engine.canvases;
    expect(stale).not.toBe(current);
    expect(stale.isConnected || stale.parentElement === frame).toBe(false);
    expect(current.parentElement).toBe(frame);
    expect(frame.querySelectorAll('canvas')).toHaveLength(1);

    engine.failNext = new Error('the stale start failed');
    engine.hold = false;
    engine.resolve();
    await settle();
    expect(controller.current.error).toBeUndefined();
    controller.setVisible(false);
    expect(frame.querySelectorAll('canvas')).toHaveLength(0);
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

  /** A state of the table: a FigureState, or a failure of one kind. */
  type Row = FigureState | 'failed-scene' | 'failed-crash';

  /** A fresh figure brought to `row`, with its engine and scheduler. */
  async function reach(row: Row) {
    const state: FigureState = row.startsWith('failed') ? 'failed' : (row as FigureState);
    const engine = new FakeEngine(state !== 'unsupported');
    engine.hold = state === 'starting';
    if (row === 'failed') engine.failNext = new Error('no GPU adapter');
    if (row === 'failed-scene') engine.failNext = new SceneError('mass: must be finite and > 0');
    const f = figure('a', engine);
    if (state !== 'poster' && state !== 'unsupported') {
      f.controller.setVisible(true);
      await settle();
    }
    if (state === 'done') [1, 2, 3].forEach(() => f.scheduler.tick());
    if (row === 'failed-crash') {
      engine.handles[0].trapped = true;
      f.scheduler.tick();
    }
    expect(f.controller.current.state).toBe(state);
    return { ...f, engine };
  }

  // Value: protects=every input a state has no transition for leaves it as it is, starts nothing and frees nothing (the state matrix's ignored cells: retry outside failed, loseDevice without a device, setVisible repeated, leaving the viewport while not live); fails_when=a guard in setVisible, retry or loseDevice is widened, so a repeated visibility report starts a second device, a stray Retry restarts a live figure, or a hidden failed figure clears its label; why_new=state-machines review (45 FigureController cells untested); seam=none; no_claim=the transitions themselves (the tests above)
  it('ignores every input a state has no transition for', async () => {
    const ignored: [Row, string, (c: FigureController) => void][] = [];
    const rows: Row[] = [
      'poster',
      'unsupported',
      'starting',
      'live',
      'done',
      'failed',
      'failed-scene',
      'failed-crash',
    ];
    for (const row of rows) {
      const failed = row.startsWith('failed');
      if (!failed || row === 'failed-crash') ignored.push([row, 'retry', (c) => c.retry()]);
      if (row !== 'poster') ignored.push([row, 'setVisible(true)', (c) => c.setVisible(true)]);
      if (row === 'poster' || row === 'unsupported' || failed) {
        ignored.push([row, 'setVisible(false)', (c) => c.setVisible(false)]);
      }
      if (row !== 'live' && row !== 'done') {
        ignored.push([row, 'loseDevice', (c) => c.loseDevice()]);
      }
      // No view to take a revision, and no start to hold one for.
      if (row === 'poster' || row === 'unsupported' || failed) {
        ignored.push([row, 'update', (c) => c.update('{"camera": "moved"}')]);
      }
    }
    for (const [state, input, apply] of ignored) {
      const { controller, engine, scheduler, slot } = await reach(state);
      const freed = () => engine.handles.filter((h) => h.freed).length;
      const freedBefore = freed();
      const before = { ...controller.current, starts: engine.starts, holder: slot.holderId };
      apply(controller);
      await settle();
      scheduler.elapse();
      const after = { ...controller.current, starts: engine.starts, holder: slot.holderId };
      expect(after, `${state} × ${input}`).toEqual(before);
      expect(freed(), `${state} × ${input}`).toBe(freedBefore);
      expect(engine.handles.every((h) => h.updates.length === 0), `${state} × ${input}`).toBe(true);
    }
  });

  // Value: protects=a start superseded by a stop arrives late in every later state and changes nothing: a late device is freed, a late rejection neither fails the figure nor overwrites its error; fails_when=the run counter stops guarding the start's continuation, so a stale handle goes live over a done figure or a stale error relabels a failure; why_new=focused state-machines review (the start-resolves and start-rejects cells of live, done and each failure); seam=FakeEngine.holdNext; no_claim=the browser's promise scheduling
  it('ignores a superseded start arriving late in every state', async () => {
    const targets: Row[] = ['poster', 'live', 'done', 'failed', 'failed-scene', 'failed-crash'];
    for (const target of targets) {
      for (const outcome of ['resolves', 'rejects'] as const) {
        const engine = new FakeEngine();
        engine.holdNext = 1;
        const f = figure('a', engine);
        f.controller.setVisible(true);
        await settle();
        f.controller.setVisible(false);
        // The held start is superseded; now bring the figure to `target`.
        if (target === 'failed') engine.failNext = new Error('no GPU adapter');
        if (target === 'failed-scene') engine.failNext = new SceneError('scene rejected');
        if (target !== 'poster') {
          f.controller.setVisible(true);
          await settle();
        }
        if (target === 'done') [1, 2, 3].forEach(() => f.scheduler.tick());
        if (target === 'failed-crash') {
          engine.handles[0].trapped = true;
          f.scheduler.tick();
        }
        const before = { ...f.controller.current };
        if (outcome === 'rejects') engine.failNext = new Error('the stale start failed');
        engine.resolve();
        await settle();
        const what = `${target} × stale start ${outcome}`;
        expect(f.controller.current, what).toEqual(before);
        if (outcome === 'resolves') expect(engine.handles.at(-1)!.freed, what).toBe(true);
      }
    }
  });
});

// Value: protects=the live slot's cells the third review pass listed: a figure under a quarter in view leaves the line and never starts for a slot it cannot use, a waiter that unmounts leaves the line, a holder with a line keeps the slot while in view and hands it to the first waiter when it goes, a faded holder gives way to a figure asking from full view and keeps the slot while nobody wants it, and a figure leaving while not in line changes nothing; fails_when=fade reaches only the holder (the faded waiter later holds the slot unfaded, blocking the figure in view), release starts only the head of the line, or dispose leaves a figure in line; why_new=state-machines, testing and maintainability review, T14 third pass (the wrong row was reproduced by all three); seam=LiveSlot with FakeEngine; no_claim=the IntersectionObserver's ratios
describe('FigureController live slot', () => {
  const three = async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const [a, b, c] = ['a', 'b', 'c'].map((id) => figure(id, engine, slot));
    a.controller.setVisible(true);
    await settle();
    return { engine, slot, a, b, c };
  };

  it('takes a figure under a quarter in view out of the line', async () => {
    const { engine, slot, a, b, c } = await three();
    b.controller.setVisible(true);
    await settle();
    b.controller.fade();
    expect(slot.waitingIds).toEqual([]);
    a.controller.setVisible(false);
    await settle();
    expect([b.controller.current.state, engine.starts]).toEqual(['poster', 1]);
    c.controller.setVisible(true);
    await settle();
    expect([c.controller.current.state, slot.holderId]).toEqual(['live', 'c']);
  });

  it('starts the next figure in line when the one before it went', async () => {
    const { slot, a, b, c } = await three();
    b.controller.setVisible(true);
    c.controller.setVisible(true);
    b.controller.dispose();
    expect(slot.waitingIds).toEqual(['c']);
    a.controller.setVisible(false);
    await settle();
    expect([c.controller.current.state, slot.holderId]).toEqual(['live', 'c']);
  });

  it('keeps the slot for a holder with a line while in view, and hands it on when the holder goes', async () => {
    const { engine, slot, a, b } = await three();
    b.controller.setVisible(true);
    await settle();
    a.controller.setVisible(true);
    await settle();
    expect([a.controller.current.state, slot.holderId, slot.waitingIds, engine.starts]).toEqual([
      'live',
      'a',
      ['b'],
      1,
    ]);
    a.controller.dispose();
    await settle();
    expect([engine.handles[0].freed, b.controller.current.state, slot.holderId]).toEqual([
      true,
      'live',
      'b',
    ]);
  });

  it('lets a faded holder keep the slot until a figure in view asks, and frees it when it goes', async () => {
    const { engine, slot, a, b } = await three();
    a.controller.fade();
    a.controller.fade();
    // A figure leaving that is not in line changes nothing.
    b.controller.setVisible(false);
    expect([a.controller.current.state, slot.holderId, engine.handles[0].freed]).toEqual([
      'live',
      'a',
      false,
    ]);
    b.controller.setVisible(true);
    await settle();
    expect([a.controller.current.state, engine.handles[0].freed]).toEqual(['poster', true]);
    expect([b.controller.current.state, slot.holderId]).toEqual(['live', 'b']);
    b.controller.fade();
    b.controller.dispose();
    expect(slot.holderId).toBeUndefined();
  });

  it('disposes a poster without touching the slot', async () => {
    const { engine, slot, b } = await three();
    b.controller.dispose();
    expect([slot.holderId, b.controller.current.state, engine.handles[0].freed]).toEqual([
      'a',
      'poster',
      false,
    ]);
  });
});

// Value: protects=a Retry starts, waits or stays on its poster by how much of its picture is in view and who holds the slot: in view it starts, waits in line behind a holder in view, or takes the slot from a faded holder; under a quarter in view it holds a free slot as faded, takes it from a faded holder, and never joins the line behind a holder (which would give a faded holder's device up for a figure that declines to start); out of view it starts nothing; and setVisible(true) clears the faded mark; fails_when=a Retry under a quarter in view waits in line again (both figures end on their posters), start() stops marking a faded holder, or setVisible stops clearing the mark; why_new=state-machines, testing and api-contract review, T14 fourth pass (the wrong row reproduced by all three; every earlier Retry test retried in view with the slot free); seam=LiveSlot with FakeEngine; no_claim=the IntersectionObserver's ratios
describe('FigureController Retry by share in view and slot', () => {
  /** `a` fails its first start, then is retried at `share`, with the slot `held` by `b` or not. */
  const retryAt = async (
    share: 'in-view' | 'under-a-quarter' | 'out-of-view',
    held: 'free' | 'held' | 'held-faded',
  ) => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const [a, b, c] = ['a', 'b', 'c'].map((id) => figure(id, engine, slot));
    engine.failNext = new SceneError('HTTP 404');
    a.controller.setVisible(true);
    await settle();
    if (share === 'under-a-quarter') a.controller.fade();
    if (share === 'out-of-view') a.controller.setVisible(false);
    if (held !== 'free') {
      b.controller.setVisible(true);
      await settle();
    }
    if (held === 'held-faded') b.controller.fade();
    a.controller.retry();
    await settle();
    return { engine, slot, a, b, c };
  };

  it('starts in view, waits behind a holder in view, and takes the slot from a faded holder', async () => {
    {
      const { slot, a } = await retryAt('in-view', 'free');
      expect([a.controller.current.state, slot.holderId]).toEqual(['live', 'a']);
    }
    {
      const { slot, a, b } = await retryAt('in-view', 'held');
      expect([a.controller.current.state, slot.waitingIds]).toEqual(['poster', ['a']]);
      b.controller.setVisible(false);
      await settle();
      expect([a.controller.current.state, slot.holderId]).toEqual(['live', 'a']);
    }
    {
      const { engine, slot, a, b } = await retryAt('in-view', 'held-faded');
      expect([a.controller.current.state, b.controller.current.state, slot.holderId]).toEqual([
        'live',
        'poster',
        'a',
      ]);
      expect(engine.handles[0].freed).toBe(true);
    }
  });

  it('keeps a Retry under a quarter in view out of the line, so a faded holder keeps the slot', async () => {
    const { engine, slot, a, b } = await retryAt('under-a-quarter', 'held');
    expect([a.controller.current.state, slot.waitingIds]).toEqual(['poster', []]);
    b.controller.fade();
    await settle();
    expect([b.controller.current.state, slot.holderId, engine.handles[0].freed]).toEqual([
      'live',
      'b',
      false,
    ]);
    // A quarter of its picture in view again, it asks, and the faded holder
    // gives way.
    a.controller.setVisible(true);
    await settle();
    expect([a.controller.current.state, b.controller.current.state, slot.holderId]).toEqual([
      'live',
      'poster',
      'a',
    ]);
  });

  it('holds the slot as faded after a Retry under a quarter in view, and takes it from a faded holder', async () => {
    {
      const { slot, a, c } = await retryAt('under-a-quarter', 'free');
      expect([a.controller.current.state, slot.holderId]).toEqual(['live', 'a']);
      c.controller.setVisible(true);
      await settle();
      expect([a.controller.current.state, c.controller.current.state, slot.holderId]).toEqual([
        'poster',
        'live',
        'c',
      ]);
    }
    {
      const { slot, a, b, c } = await retryAt('under-a-quarter', 'held-faded');
      expect([a.controller.current.state, b.controller.current.state, slot.holderId]).toEqual([
        'live',
        'poster',
        'a',
      ]);
      c.controller.setVisible(true);
      await settle();
      expect([a.controller.current.state, slot.holderId]).toEqual(['poster', 'c']);
    }
  });

  it('starts nothing on a Retry out of view, and leaves the holder alone', async () => {
    {
      const { engine, slot, a } = await retryAt('out-of-view', 'free');
      expect([a.controller.current.state, engine.starts, slot.holderId]).toEqual(['poster', 1, undefined]);
      a.controller.setVisible(true);
      await settle();
      expect(a.controller.current.state).toBe('live');
    }
    for (const held of ['held', 'held-faded'] as const) {
      const { slot, a, b } = await retryAt('out-of-view', held);
      expect([a.controller.current.state, b.controller.current.state, slot.holderId, slot.waitingIds]).toEqual([
        'poster',
        'live',
        'b',
        [],
      ]);
    }
  });

  // Value: protects=a Retry under a quarter in view has one row whichever side the reader scrolled from: coming back from below (out of view, then under a quarter) it starts and holds a free slot as faded, takes the slot from a faded holder, and stays out of the line behind a holder in view, as from above; fails_when=retry() starts only a figure marked visible (from below the click only cleared the label); why_new=state-machines review, T14 fifth pass; seam=LiveSlot with FakeEngine; no_claim=the IntersectionObserver's ratios
  it('gives a Retry under a quarter in view one row from either side', async () => {
    for (const held of ['free', 'held', 'held-faded'] as const) {
      const engine = new FakeEngine();
      const slot = new LiveSlot();
      const [a, b] = ['a', 'b'].map((id) => figure(id, engine, slot));
      engine.failNext = new SceneError('HTTP 404');
      a.controller.setVisible(true);
      await settle();
      // Out of view, then back in from below: under a quarter of the
      // picture in view, its Retry under it on screen.
      a.controller.setVisible(false);
      a.controller.fade();
      if (held !== 'free') {
        b.controller.setVisible(true);
        await settle();
      }
      if (held === 'held-faded') b.controller.fade();
      a.controller.retry();
      await settle();
      if (held === 'held') {
        expect([a.controller.current.state, slot.waitingIds], held).toEqual(['poster', []]);
        continue;
      }
      expect([a.controller.current.state, b.controller.current.state, slot.holderId], held).toEqual([
        'live',
        'poster',
        'a',
      ]);
      // It holds the slot faded: the next figure that asks takes it.
      const c = figure('c', engine, slot);
      c.controller.setVisible(true);
      await settle();
      expect([a.controller.current.state, c.controller.current.state, slot.holderId], held).toEqual([
        'poster',
        'live',
        'c',
      ]);
    }
  });

  it('keeps the slot after a Retry once back in full view', async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const [a, b] = ['a', 'b'].map((id) => figure(id, engine, slot));
    a.controller.setVisible(true);
    await settle();
    a.controller.fade();
    a.controller.setVisible(true);
    engine.handles[0].lost = true;
    a.scheduler.tick();
    expect(a.controller.current.state).toBe('failed');
    a.controller.retry();
    await settle();
    b.controller.setVisible(true);
    await settle();
    expect([a.controller.current.state, b.controller.current.state, slot.holderId]).toEqual([
      'live',
      'poster',
      'a',
    ]);
  });
});

// Value: protects=each frame is timed with the scheduler's clock (the full image waits REST_MS of it), the chosen target survives a restart, a figure nobody steers makes no budget whatever its target, a held update is dropped when its start times out, and the learned preview size survives a failure that is not the GPU's while a first start that failed starts at the default; fails_when=frame() gets a constant or no time (an interactive view would never rest), the target is lost at a restart, the budget ignores the interactive option, or the learned size is dropped (or kept) for the wrong failure; why_new=testing and state-machines review, T14 third pass (mutation checks passed the old tests); seam=FakeHandle, FakeEngine, ManualScheduler; no_claim=the budget's policy (budget.test.ts)
describe('FigureController frame clock and preview budget', () => {
  it('times each frame with the scheduler clock', async () => {
    const engine = new FakeEngine();
    const handle = new FakeHandle(10);
    const times: number[] = [];
    const frame = handle.frame.bind(handle);
    handle.frame = (now: number) => {
      times.push(now);
      return frame(now);
    };
    engine.next = handle;
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    scheduler.tick();
    scheduler.tick();
    expect(times).toEqual([scheduler.frameMs, 2 * scheduler.frameMs]);
  });

  it('keeps the chosen target rate across a restart', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine, new LiveSlot(), undefined, true);
    controller.setPreviewTarget(120);
    controller.setVisible(true);
    await settle();
    controller.setVisible(false);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles.at(-1)!;
    controller.update('{"camera": 0}');
    handle.previewing = true;
    // A 120 Hz page, a preview every second frame: 60 a second keep up with
    // a target of 60, not with 120.
    scheduler.frameMs = 1000 / 120;
    for (let i = 1; i <= 80; i++) {
      handle.update(`{"camera": ${i}}`);
      if (i % 2 === 0) handle.pictures += 1;
      scheduler.tick();
    }
    expect(handle.previewBudgets).toEqual([START_PREVIEW_PIXELS]);
  });

  it('gives a figure nobody steers no budget, whatever its target', async () => {
    const engine = new FakeEngine();
    const { controller } = figure('a', engine);
    controller.setPreviewTarget(30);
    controller.setVisible(true);
    await settle();
    expect([engine.options.at(-1), engine.handles[0].previewBudgets]).toEqual([undefined, []]);
  });

  it('drops a held update when its start times out', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    controller.update('{"camera": "stale"}');
    scheduler.expire();
    expect(controller.current.state).toBe('failed');
    engine.hold = false;
    controller.retry();
    await settle();
    expect(engine.handles.at(-1)!.updates).toEqual([]);
  });

  it('starts at the default size after a failed first start, and keeps a learned size over a scene failure', async () => {
    // A first start that failed on the GPU or on the scene learned no size.
    for (const failure of [new Error('no GPU adapter'), new SceneError('HTTP 404')]) {
      const engine = new FakeEngine();
      const { controller } = figure('a', engine, new LiveSlot(), undefined, true);
      engine.failNext = failure;
      controller.setVisible(true);
      await settle();
      controller.retry();
      await settle();
      expect(engine.options.at(-1)).toEqual({ interactive: true });
      expect(engine.handles[0].previewBudgets).toEqual([START_PREVIEW_PIXELS]);
    }
    {
      const engine = new FakeEngine();
      const { controller, scheduler } = figure('a', engine, new LiveSlot(), undefined, true);
      controller.setVisible(true);
      await settle();
      const handle = engine.handles[0];
      controller.update('{"camera": 0}');
      handle.previewing = true;
      for (let i = 1; i <= 40; i++) {
        handle.update(`{"camera": ${i}}`);
        handle.pictures += 1;
        scheduler.tick();
      }
      const learned = handle.previewBudgets.at(-1)!;
      expect(learned).toBeGreaterThan(START_PREVIEW_PIXELS);
      controller.setVisible(false);
      engine.failNext = new SceneError('HTTP 404');
      controller.setVisible(true);
      await settle();
      expect(controller.current.failure).toBe('scene');
      controller.retry();
      await settle();
      expect(engine.options.at(-1)).toEqual({ interactive: true, previewPixels: learned });
    }
  });
});

// Value: protects=the previews' budget follows a preview on the canvas (previewing), not the view changing (changing): the wait for an edit's first preview never counts as missing pictures, and the source line follows changing from a preview-first start, through a steer, back to the full image's progress once it starts; fails_when=the controller passes changing to the budget (the fifth pass's shrink at every drag start), stops publishing changing from the loop or the start, or the fake drifts from LiveView's contract; why_new=testing, state-machines and api-contract review, T14 seventh pass (every budget test set previewing and changing together, so reverting the sixth pass's split passed); seam=FakeHandle.changing, set by update() and a preview-first start, cleared by startFull(); no_claim=the WASM getters (live.rs)
describe('FigureController previewing and changing', () => {
  it('does not judge the wait for an edit\'s first preview', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine, undefined, undefined, true);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    for (let i = 0; i < 3; i++) scheduler.tick();
    controller.update('{"camera": 0}');
    expect([handle.changing, handle.previewing]).toEqual([true, false]);
    for (let i = 1; i <= 60; i++) {
      handle.update(`{"camera": ${i}}`);
      handle.stalls += 1;
      scheduler.tick();
    }
    expect(handle.previewBudgets).toEqual([START_PREVIEW_PIXELS]);
  });

  it('says the view changes until the full image starts, then how far it is traced', async () => {
    const engine = new FakeEngine();
    engine.next = new FakeHandle(10);
    const { controller, scheduler } = figure('a', engine, undefined, undefined, true);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    controller.update('{"camera": 1}');
    expect(controller.current.changing).toBe(true);
    scheduler.tick();
    expect(controller.current.changing).toBe(true);
    handle.startFull();
    scheduler.tick();
    expect(controller.current).toMatchObject({ state: 'live', changing: false, previewing: false });
    expect(controller.current.progress).toBeCloseTo(0.2);
  });

  it('starts changing after a preview-first start', async () => {
    const engine = new FakeEngine();
    const { controller } = figure('a', engine, undefined, undefined, { interactive: true, previewFirst: true });
    controller.setVisible(true);
    await settle();
    expect(controller.current).toMatchObject({ state: 'live', changing: true, previewing: false });
  });

  it("does not judge a preview-first start's wait for its first preview", async () => {
    const engine = new FakeEngine();
    const { scheduler, controller } = figure('a', engine, undefined, undefined, { interactive: true, previewFirst: true });
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    expect([handle.changing, handle.previewing]).toEqual([true, false]);
    for (let i = 1; i <= 60; i++) {
      handle.update(`{"camera": ${i}}`);
      handle.stalls += 1;
      scheduler.tick();
    }
    expect(handle.previewBudgets).toEqual([START_PREVIEW_PIXELS]);
  });

  // Value: protects=a steered view that finishes reads as finished: the done snapshot has previewing and changing false, whatever the last loop frame published (the frame loop returns before reading the flags at done); fails_when=the done branch stops clearing the flags (the FPS readout would read 'idle' over 'preview WxH of WxH'); why_new=state-machines review, T14 eighth pass (deleting the clear passed every test); seam=FakeHandle.previewing, left true by the fake at done; no_claim=LiveView's own flags at done (live.rs)
  it('clears previewing and changing when a steered view is done', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine, undefined, undefined, true);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    [1, 2, 3].forEach(() => scheduler.tick());
    controller.update('{"camera": 1}');
    handle.previewing = true;
    scheduler.tick();
    expect(controller.current).toMatchObject({ state: 'live', changing: true, previewing: true });
    // The frames that finish the view, the flags as the last frame left them.
    scheduler.tick();
    scheduler.tick();
    expect(controller.current).toMatchObject({ state: 'done', changing: false, previewing: false });
  });
});

// Value: protects=a renderer call that throws right after a start resolves (a trapped instance's getters) fails the figure, frees its device and gives the slot up, instead of leaving it 'starting' with the slot and no timeout; fails_when=the calls after the start leave their try; why_new=Claude adversarial review, T14 seventh pass; seam=a FakeHandle whose adapter getter throws; no_claim=a real trap
describe('FigureController after a start resolves', () => {
  it('fails a figure whose renderer throws as the start completes', async () => {
    class Throwing extends FakeHandle {
      override get adapter(): string {
        throw new Error('unreachable');
      }
    }
    const engine = new FakeEngine();
    const handle = new Throwing();
    engine.next = handle;
    const slot = new LiveSlot();
    const { controller } = figure('a', engine, slot);
    controller.setVisible(true);
    await settle();
    expect([controller.current.state, slot.holderId, handle.freed]).toEqual(['failed', undefined, true]);
    expect(controller.current.failure).toBe('gpu');
  });

  it('fails a figure whose renderer traps as the start completes as a crash, with no Retry', async () => {
    class Trapping extends FakeHandle {
      override get adapter(): string {
        throw new WebAssembly.RuntimeError('unreachable');
      }
    }
    const engine = new FakeEngine();
    const handle = new Trapping();
    engine.next = handle;
    const slot = new LiveSlot();
    const { controller } = figure('a', engine, slot);
    controller.setVisible(true);
    await settle();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'crash' });
    expect([slot.holderId, handle.freed, engine.isCrashed]).toEqual([undefined, true, true]);
    controller.retry();
    await settle();
    expect(engine.starts).toBe(1);
  });

  // Value: protects=apply() reads the renderer's flags inside its try: a getter that throws after an update fails the figure (device freed, slot released) instead of escaping controller.update() into the steer that called it; fails_when=the previewing or changing read leaves the try; why_new=testing review, T14 eighth pass (moving the reads out passed every test); seam=an instance accessor over FakeHandle's changing field; no_claim=a real trap
  it('fails a figure whose flags cannot be read after an update', async () => {
    const engine = new FakeEngine();
    const slot = new LiveSlot();
    const { controller } = figure('a', engine, slot, undefined, true);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    const update = handle.update.bind(handle);
    handle.update = (json: string) => {
      const revision = update(json);
      // changing is a class field: an instance accessor shadows it.
      Object.defineProperty(handle, 'changing', {
        get: () => {
          throw new Error('unreachable');
        },
      });
      return revision;
    };
    expect(() => controller.update('{"camera": 1}')).not.toThrow();
    expect([controller.current.state, slot.holderId, handle.freed]).toEqual(['failed', undefined, true]);
  });
});

describe('FigureController updates (an interactive view)', () => {
  it('takes a new revision while done and goes live again until it is traced', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler, states } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    [1, 2, 3].forEach(() => scheduler.tick());
    expect(controller.current).toMatchObject({ state: 'done', revision: 'rev-0' });
    expect(scheduler.pendingIntervals).toBe(1);

    controller.update('{"camera": "moved"}');
    expect(engine.handles[0].updates).toEqual(['{"camera": "moved"}']);
    expect(controller.current).toMatchObject({ state: 'live', revision: 'rev-1', progress: 0 });
    // Back from the device checks to the frame loop.
    expect(scheduler.pendingIntervals).toBe(0);
    expect(scheduler.pendingFrames).toBe(1);
    [1, 2, 3].forEach(() => scheduler.tick());
    expect(controller.current.state).toBe('done');
    // While live, an update keeps the one frame loop going.
    controller.update('{"camera": "again"}');
    controller.update('{"camera": "and again"}');
    expect(scheduler.pendingFrames).toBe(1);
    expect(controller.current.revision).toBe('rev-3');
    expect(states).toEqual(['starting', 'live', 'done', 'live', 'done', 'live']);
  });

  it('keeps the revision shown when the renderer refuses an update, and fails on a GPU error', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler, slot } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    handle.updateError = new SceneError('camera.position: outside the live range');
    controller.update('{"camera": "too far"}');
    expect(controller.current).toMatchObject({
      state: 'live',
      revision: 'rev-0',
      notice: 'camera.position: outside the live range',
    });
    // The next accepted update clears the notice.
    controller.update('{"camera": "fine"}');
    expect(controller.current).toMatchObject({ revision: 'rev-1', notice: undefined });

    handle.updateError = new Error('GPU device: device lost');
    controller.update('{"camera": "lost"}');
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'gpu' });
    expect(handle.freed).toBe(true);
    expect(slot.holderId).toBeUndefined();
    expect(scheduler.pendingFrames).toBe(0);
  });

  it('drops a refused update\'s notice once the figure stops or fails', async () => {
    const engine = new FakeEngine();
    const { controller } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    engine.handles[0].updateError = new SceneError('camera.position: outside the range');
    controller.update('{"camera": "too far"}');
    expect(controller.current.notice).toBeDefined();
    controller.setVisible(false);
    expect(controller.current).toMatchObject({ state: 'poster', notice: undefined });

    controller.setVisible(true);
    await settle();
    engine.handles[1].updateError = new SceneError('camera.position: outside the range');
    controller.update('{"camera": "too far"}');
    engine.handles[1].updateError = new Error('GPU device: device lost');
    controller.update('{"camera": "lost"}');
    expect(controller.current).toMatchObject({ state: 'failed', notice: undefined });
  });

  it('applies an update that arrives while starting once the view exists, and ignores one before', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller } = figure('a', engine);
    controller.update('{"camera": "before"}');
    controller.setVisible(true);
    // The start now waits for the GPU.
    await settle();
    expect(controller.current.state).toBe('starting');
    controller.update('{"camera": "first"}');
    controller.update('{"camera": "newest"}');
    engine.resolve();
    await settle();
    expect(engine.handles[0].updates).toEqual(['{"camera": "newest"}']);
    expect(controller.current).toMatchObject({ state: 'live', revision: 'rev-1' });
  });

  // Value: protects=an update the renderer cannot take for the GPU's or the WASM instance's sake fails the figure in every state an update reaches, including done (device checks running) and right after a start (the pending update), with the failure named right and nothing left running; fails_when=apply from done leaves the device-check interval running, the pending update's failure is swallowed or classed as a scene's, or a trap is classed as a GPU failure; why_new=state-machines review (D6): only a GPU error while live was tested; seam=FakeHandle.updateError; no_claim=what the WASM renderer throws (the Playwright device-lost drill)
  it('fails on a GPU error or a trap in an update while done or right after the start', async () => {
    const cases = [
      { when: 'done', error: new Error('GPU device: device lost'), failure: 'gpu' },
      { when: 'done', error: new WebAssembly.RuntimeError('unreachable'), failure: 'crash' },
      { when: 'started', error: new Error('GPU device: out of memory'), failure: 'gpu' },
      { when: 'started', error: new WebAssembly.RuntimeError('unreachable'), failure: 'crash' },
    ] as const;
    for (const { when, error, failure } of cases) {
      const engine = new FakeEngine();
      const { controller, scheduler, slot } = figure('a', engine);
      if (when === 'started') engine.hold = true;
      controller.setVisible(true);
      await settle();
      if (when === 'done') {
        [1, 2, 3].forEach(() => scheduler.tick());
        expect(controller.current.state).toBe('done');
        engine.handles[0].updateError = error;
        controller.update('{"camera": "moved"}');
      } else {
        // An update while starting, applied as the view arrives.
        controller.update('{"camera": "moved"}');
        engine.hold = false;
        const handle = new FakeHandle();
        handle.updateError = error;
        engine.next = handle;
        engine.resolve();
        await settle();
      }
      expect(controller.current, `${when}, ${failure}`).toMatchObject({ state: 'failed', failure });
      expect(slot.holderId).toBeUndefined();
      expect(scheduler.pendingFrames + scheduler.pendingIntervals, `${when}, ${failure}`).toBe(0);
      expect(engine.isCrashed).toBe(failure === 'crash');
    }
  });

  // Value: protects=an update that arrived while a start was in flight belongs to that start: a figure that stops before the view arrives forgets it, so its next start renders the scene loadScene gives, not a stale edit on top; fails_when=end() keeps pending, so a later start applies an update meant for a view that never existed; why_new=state-machines review (D6) and the Step 7 coverage gap; seam=FakeEngine.hold; no_claim=what loadScene gives (OrbitView keeps the reader's view)
  it('drops an update that arrived while starting when that start is given up', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    const { controller } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    controller.update('{"camera": "stale"}');
    controller.setVisible(false);
    controller.setVisible(true);
    await settle();
    engine.resolve();
    await settle();
    expect(controller.current.state).toBe('live');
    // The first start's view was freed; the second took no update.
    expect(engine.handles.map((h) => [h.freed, h.updates])).toEqual([
      [true, []],
      [false, []],
    ]);
  });

  // Value: protects=a revision the renderer refuses keeps the figure where it was in every state an update reaches: done stays done (device checks running, no frame loop), and a refused update held while starting leaves the start's revision live, both with the notice; fails_when=apply moves a done figure back to live on a refusal, or the pending update's refusal fails the figure; why_new=state-machines review, T14 second pass (refused x while-done, refused x pending-at-start); seam=FakeHandle.updateError; no_claim=OrbitView's handling of a late notice
  it('keeps the revision shown, with a notice, when a done figure or a fresh start refuses an update', async () => {
    const refusal = () => new SceneError('camera.position: outside the range');
    {
      const engine = new FakeEngine();
      const { controller, scheduler } = figure('a', engine);
      controller.setVisible(true);
      await settle();
      [1, 2, 3].forEach(() => scheduler.tick());
      engine.handles[0].updateError = refusal();
      controller.update('{"camera": "too far"}');
      expect(controller.current).toMatchObject({
        state: 'done',
        revision: 'rev-0',
        notice: 'camera.position: outside the range',
      });
      expect([scheduler.pendingIntervals, scheduler.pendingFrames]).toEqual([1, 0]);
    }
    {
      const engine = new FakeEngine();
      engine.hold = true;
      const { controller } = figure('a', engine);
      controller.setVisible(true);
      await settle();
      controller.update('{"camera": "too far"}');
      const handle = new FakeHandle();
      handle.updateError = refusal();
      engine.next = handle;
      engine.hold = false;
      engine.resolve();
      await settle();
      expect(controller.current).toMatchObject({
        state: 'live',
        revision: 'rev-0',
        notice: 'camera.position: outside the range',
      });
    }
  });

  // Value: protects=a trap while live fails the figure as a crash for good, and an update held while starting is dropped when that start fails or the figure is disposed, so a retry or a remount starts clean; fails_when=a live trap is classed as a GPU failure (Retry offered on a dead instance), or pending survives fail() or dispose(); why_new=state-machines review, T14 second pass (trap x while-live, pending x start-fails, pending x dispose); seam=FakeEngine.hold and failNext; no_claim=a real trap's stack
  it('fails a trap while live as a crash, and drops a held update when its start fails or the figure goes', async () => {
    {
      const engine = new FakeEngine();
      const { controller, scheduler } = figure('a', engine);
      controller.setVisible(true);
      await settle();
      engine.handles[0].updateError = new WebAssembly.RuntimeError('unreachable');
      controller.update('{"camera": "moved"}');
      expect(controller.current).toMatchObject({ state: 'failed', failure: 'crash' });
      expect(engine.isCrashed).toBe(true);
      expect(scheduler.pendingFrames).toBe(0);
    }
    {
      const engine = new FakeEngine();
      engine.hold = true;
      const { controller } = figure('a', engine);
      controller.setVisible(true);
      await settle();
      controller.update('{"camera": "stale"}');
      engine.failNext = new Error('no GPU adapter');
      engine.hold = false;
      engine.resolve();
      await settle();
      expect(controller.current.state).toBe('failed');
      controller.retry();
      await settle();
      expect(controller.current.state).toBe('live');
      expect(engine.handles[0].updates).toEqual([]);
    }
    {
      const engine = new FakeEngine();
      engine.hold = true;
      const { controller } = figure('a', engine);
      controller.setVisible(true);
      await settle();
      controller.update('{"camera": "stale"}');
      controller.dispose();
      controller.setVisible(true);
      await settle();
      engine.hold = false;
      engine.resolve();
      await settle();
      expect(controller.current.state).toBe('live');
      expect(engine.handles.at(-1)!.updates).toEqual([]);
    }
  });

  // Value: protects=a GPU failure forgets the preview size learned on that GPU, so Retry does not start again at a size that may have caused it; a choice of target rate carries over to later starts; fails_when=fail() keeps the budget, or setPreviewTarget is lost at a restart; why_new=red-team review, T14 second pass; seam=FakeEngine.options; no_claim=the policy (budget.test.ts)
  it('forgets the learned preview size after a GPU failure, and keeps the target rate', async () => {
    const engine = new FakeEngine();
    let previewFirst = false;
    const frame = document.createElement('div');
    const scheduler = new ManualScheduler();
    const controller = new FigureController({
      id: 'a',
      engine,
      slot: new LiveSlot(),
      scheduler,
      loadScene: async () => '{}',
      frame: () => frame,
      startOptions: () => ({ interactive: true, previewFirst }),
      onChange: () => {},
    });
    controller.setPreviewTarget(30);
    controller.setVisible(true);
    await settle();
    controller.loseDevice();
    scheduler.tick();
    expect(controller.current).toMatchObject({ state: 'failed', failure: 'gpu' });
    previewFirst = true;
    controller.retry();
    await settle();
    expect(engine.options.at(-1)).toEqual({ interactive: true, previewFirst: true });
    // The target chosen before still holds: at 30 a second, a drag whose
    // previews arrive every frame at 60 Hz grows them.
    const handle = engine.handles.at(-1)!;
    controller.update('{"camera": 0}');
    handle.previewing = true;
    for (let i = 1; i <= 40; i++) {
      handle.update(`{"camera": ${i}}`);
      handle.pictures += 1;
      scheduler.tick();
    }
    expect(handle.previewBudgets.at(-1)).toBeGreaterThan(START_PREVIEW_PIXELS);
  });

  it('passes the start options of each start', async () => {
    const engine = new FakeEngine();
    let previewFirst = false;
    const frame = document.createElement('div');
    const controller = new FigureController({
      id: 'a',
      engine,
      slot: new LiveSlot(),
      scheduler: new ManualScheduler(),
      loadScene: async () => '{}',
      frame: () => frame,
      startOptions: () => ({ interactive: true, previewFirst }),
      onChange: () => {},
    });
    controller.setVisible(true);
    await settle();
    controller.setVisible(false);
    previewFirst = true;
    controller.setVisible(true);
    await settle();
    expect(engine.options).toEqual([
      { interactive: true, previewFirst: false },
      // The second start begins at the size the first one learned.
      { interactive: true, previewFirst: true, previewPixels: START_PREVIEW_PIXELS },
    ]);
  });
});

describe('FigureController preview budget (an interactive view)', () => {
  // Value: protects=the previews' size reaches the renderer: the budget at every start, each change while the reader steers, and the size learned carries over to the next start; fails_when=the controller never calls setPreviewPixels, judges frames while nobody steers, or forgets the size at a restart (each start would learn it again from 100 000 pixels); why_new=adaptive preview resolution is new (T14 review); seam=FakeHandle's stalls and pictures; no_claim=the policy itself (budget.test.ts)
  it('sets the budget at the start and as the reader steers, and keeps it for the next start', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine, undefined, undefined, true);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    expect(handle.previewBudgets).toEqual([START_PREVIEW_PIXELS]);
    // Idle frames judge nothing.
    for (let i = 0; i < 60; i++) scheduler.tick();
    controller.update('{"camera": 0}');
    // A drag whose previews arrive every frame: room to grow.
    handle.previewing = true;
    // A growth every second window: the one after a growth is not judged.
    for (let i = 1; i <= 80; i++) {
      handle.update(`{"camera": ${i}}`);
      handle.pictures += 1;
      scheduler.tick();
    }
    expect(handle.previewBudgets.length).toBeGreaterThan(2);
    expect(handle.previewBudgets[1]).toBe(125_000);
    const learned = handle.previewBudgets.at(-1)!;
    // A GPU that falls behind: every frame stalls, a picture every third.
    for (let i = 41; i <= 80; i++) {
      handle.update(`{"camera": ${i}}`);
      if (i % 3 === 0) handle.pictures += 1;
      handle.stalls += 1;
      scheduler.tick();
    }
    const shrunk = handle.previewBudgets.at(-1)!;
    // Halved at least: the largest step down.
    expect(shrunk).toBeLessThanOrEqual(Math.round(learned / 2));
    controller.setVisible(false);
    controller.setVisible(true);
    await settle();
    expect(engine.handles[1].previewBudgets).toEqual([shrunk]);
    // The second start began at that size too.
    expect(engine.options.at(-1)).toEqual({ interactive: true, previewPixels: shrunk });
  });

  // Value: protects=a figure nobody steers gets no preview budget: it has no preview tier, so steering its size would only rebuild jobs; fails_when=the budget is created for every handle again; why_new=simplification review, T14 second pass (the budget is gated on the interactive start option); seam=FakeHandle.previewBudgets; no_claim=none
  it('gives a figure nobody steers no preview budget', async () => {
    const engine = new FakeEngine();
    const { controller } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    expect(engine.handles[0].previewBudgets).toEqual([]);
  });
});

describe('FigureController frame statistics (the FPS readout)', () => {
  it('publishes the snapshot at most every STATS_PUBLISH_MS when only the statistics change', async () => {
    const engine = new FakeEngine();
    const changes: Snapshot[] = [];
    const frame = document.createElement('div');
    const scheduler = new ManualScheduler();
    const controller = new FigureController({
      id: 'a',
      engine,
      slot: new LiveSlot(),
      scheduler,
      loadScene: async () => '{}',
      frame: () => frame,
      onChange: (s) => changes.push(s),
    });
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    controller.update('{"camera": 1}');
    const before = changes.length;
    // A drag: every frame a new revision whose preview is shown, progress 0.
    handle.previewing = true;
    for (let i = 0; i < 60; i++) {
      handle.update(`{"camera": ${i}}`);
      scheduler.tick();
    }
    // One for the preview flag, then about four a second, not sixty.
    expect(changes.length - before).toBeLessThanOrEqual(6);
  });

  it('measures frames, the longest frame and new pictures per second over the last second', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    expect(controller.current.sizes).toEqual({
      width: 1280,
      height: 720,
      previewWidth: 320,
      previewHeight: 180,
    });
    const handle = engine.handles[0];
    // An interactive view that never finishes while the reader drags.
    controller.update('{"camera": 1}');
    for (let i = 1; i <= 120; i++) {
      if (i % 4 === 0) handle.pictures += 1;
      if (i === 100) scheduler.frameMs = 50;
      handle.update(`{"camera": ${i}}`);
      scheduler.tick();
      scheduler.frameMs = 1000 / 60;
    }
    const stats = controller.current.stats!;
    // A second at 60 Hz, one frame of it 50 ms long; the snapshot carries
    // the statistics of at most STATS_PUBLISH_MS ago.
    expect(stats.pageFps).toBeGreaterThan(55);
    expect(stats.pageFps).toBeLessThan(61);
    expect(stats.longestFrameMs).toBe(50);
    expect(stats.picturesPerSecond).toBeGreaterThan(13);
    expect(stats.picturesPerSecond).toBeLessThan(16);
  });

  it('forgets the idle time when a finished view goes live again', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    [1, 2, 3].forEach(() => scheduler.tick());
    expect(controller.current.state).toBe('done');
    scheduler.time += 5000;
    controller.update('{"camera": "moved"}');
    // The statistics measured before the idle time are gone at once.
    expect(controller.current.stats).toBeUndefined();
    for (let i = 0; i < 20; i++) {
      engine.handles[0].update('{"camera": "still moving"}');
      scheduler.tick();
    }
    expect(controller.current.stats!.longestFrameMs).toBeCloseTo(1000 / 60, 9);
  });

  // Value: protects=the FPS readout after the page was hidden (a hidden tab, a locked phone) shows the page's frames, not the hidden time as its longest frame, while a frame that froze a visible page shows as the longest however long it was; fails_when=record() keeps the samples over a hide, or drops a long frame of a visible page (round 8's interval rule hid a real freeze); why_new=Claude adversarial review, T14 eighth pass, and maintainability, Claude and Codex adversarial reviews, ninth pass; seam=document.visibilityState and its visibilitychange event, ManualScheduler's clock; no_claim=when a browser stops drawing a hidden tab
  it('starts the statistics again after the page was hidden, and keeps a freeze', async () => {
    const engine = new FakeEngine();
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    const handle = engine.handles[0];
    controller.update('{"camera": 1}');
    const run = (frames: number) => {
      for (let i = 0; i < frames; i++) {
        handle.update('{"camera": 2}');
        scheduler.tick();
      }
    };
    const visibility = (state: DocumentVisibilityState) => {
      Object.defineProperty(document, 'visibilityState', { value: state, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
    };
    run(60);
    // A hidden tab: no frame for ten seconds.
    visibility('hidden');
    scheduler.time += 10_000;
    visibility('visible');
    run(1);
    expect(controller.current.stats!.longestFrameMs).toBe(0);
    run(30);
    expect(controller.current.stats!.longestFrameMs).toBeCloseTo(1000 / 60, 9);
    // A visible page frozen for 1.5 s: the longest frame.
    scheduler.frameMs = 1500;
    run(1);
    expect(controller.current.stats!.longestFrameMs).toBe(1500);
  });
  // Value: protects=a GPU whose full-image frames, timed after the warm-up, come under 4 a second, or a software adapter, reaches the snapshot as `slow` within a few frames of going live, and the verdict stays over a stop and a new start; fails_when=the loop stops feeding the probe, the verdict is dropped from the snapshot (no warning ever shows), or a restart clears it; why_new=the slow-GPU warning is new; seam=ManualScheduler.frameMs and a FakeHandle with a CPU adapter; no_claim=the threshold's fit to real GPUs (slow.test.ts covers the rules)
  it('says within a few frames when the GPU is too slow, and keeps saying it', async () => {
    const engine = new FakeEngine();
    engine.next = new FakeHandle(1_000_000);
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    // 2 frames a second: two warm-up frames, then three intervals.
    scheduler.frameMs = 500;
    for (let i = 0; i < 5; i++) scheduler.tick();
    expect(controller.current.slow).toBeUndefined();
    scheduler.tick();
    expect(controller.current.slow?.cause).toBe('probe');
    expect(controller.current.slow?.cause === 'probe' && controller.current.slow.fps).toBeCloseTo(2, 6);
    controller.setVisible(false);
    engine.next = new FakeHandle(1_000_000);
    controller.setVisible(true);
    await settle();
    expect(controller.current.state).toBe('live');
    // A fast probe of the new start does not take the warning back.
    scheduler.frameMs = 16;
    for (let i = 0; i < 10; i++) scheduler.tick();
    expect(controller.current.slow?.cause).toBe('probe');

    const software = new FakeEngine();
    const cpu = new FakeHandle();
    Object.defineProperty(cpu, 'adapter', { get: () => ' (BrowserWebGpu, Cpu)' });
    software.next = cpu;
    const other = figure('b', software);
    other.controller.setVisible(true);
    await settle();
    expect(other.controller.current.slow).toEqual({ cause: 'software', adapter: ' (BrowserWebGpu, Cpu)' });
  });

  // Value: protects=the probe times only frames that trace the full image: slow preview frames are no verdict; fails_when=the controller passes tracing=true while the view previews or changes; why_new=the probe must not judge previews; seam=FakeHandle.previewing; no_claim=none beyond protects
  it('does not probe the frames of a preview', async () => {
    const engine = new FakeEngine();
    const handle = new FakeHandle(1_000_000);
    handle.previewing = true;
    engine.next = handle;
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    scheduler.frameMs = 600;
    for (let i = 0; i < 20; i++) scheduler.tick();
    expect(controller.current.slow).toBeUndefined();
  });

  it('never finds a GPU slow that keeps the page at 60 frames a second', async () => {
    const engine = new FakeEngine();
    engine.next = new FakeHandle(1_000_000);
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    for (let i = 0; i < 600; i++) scheduler.tick();
    expect(controller.current.state).toBe('live');
    expect(controller.current.slow).toBeUndefined();
  });

  // Value: protects=each start probes its new device: a figure scrolled away after a fast probe and back again is judged anew; fails_when=start() stops calling slow.pause(); why_new=untested; seam=none; no_claim=none beyond protects
  it('probes again when the figure starts again', async () => {
    const engine = new FakeEngine();
    engine.next = new FakeHandle(1_000_000);
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    for (let i = 0; i < 10; i++) scheduler.tick();
    controller.setVisible(false);
    engine.next = new FakeHandle(1_000_000);
    controller.setVisible(true);
    await settle();
    expect(controller.current.state).toBe('live');
    scheduler.frameMs = 500;
    for (let i = 0; i < 6; i++) scheduler.tick();
    expect(controller.current.slow?.cause).toBe('probe');
  });

  // Value: protects=a page shown again after it was hidden probes again; fails_when=slow.pause() is dropped from measure()'s hidden-page reset; why_new=no test hides the page around a probe; seam=the document's visibilitychange; no_claim=browsers that throttle a visible page
  it('probes again after the page was hidden', async () => {
    const engine = new FakeEngine();
    engine.next = new FakeHandle(1_000_000);
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    const visibility = (state: DocumentVisibilityState) => {
      Object.defineProperty(document, 'visibilityState', { value: state, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
    };
    try {
      // A fast probe: later slow frames of this stretch are not judged.
      for (let i = 0; i < 10; i++) scheduler.tick();
      scheduler.frameMs = 500;
      for (let i = 0; i < 10; i++) scheduler.tick();
      expect(controller.current.slow).toBeUndefined();
      visibility('hidden');
      scheduler.tick();
      visibility('visible');
      for (let i = 0; i < 7; i++) scheduler.tick();
      expect(controller.current.slow?.cause).toBe('probe');
    } finally {
      visibility('visible');
    }
  });

  // Value: protects=a complete figure that takes a new revision probes its new full image; fails_when=apply() stops calling slow.pause() when a complete figure takes a new revision; why_new=untested; seam=FakeHandle(length); no_claim=none beyond protects
  it('probes again when a complete picture takes a new revision', async () => {
    const engine = new FakeEngine();
    engine.next = new FakeHandle(10);
    const { controller, scheduler } = figure('a', engine);
    controller.setVisible(true);
    await settle();
    // A fast probe, then the picture completes.
    for (let i = 0; i < 12; i++) scheduler.tick();
    expect(controller.current.state).toBe('done');
    expect(controller.current.slow).toBeUndefined();
    scheduler.frameMs = 500;
    controller.update('{"camera": 1}');
    for (let i = 0; i < 6; i++) scheduler.tick();
    expect(controller.current.slow?.cause).toBe('probe');
  });
});

describe('FigureController debug layers', () => {
  async function done(interactive = true) {
    const engine = new FakeEngine();
    const f = figure('a', engine, new LiveSlot(), undefined, interactive);
    f.controller.setVisible(true);
    await settle();
    [1, 2, 3].forEach(() => f.scheduler.tick());
    expect(f.controller.current.state).toBe('done');
    return { ...f, engine, handle: engine.handles[0] };
  }

  it('renders a finished picture again for the first layer, and only draws it again for the rest', async () => {
    const { controller, scheduler, states, handle } = await done();
    controller.setDebugLayer('steps', 1);
    expect(controller.current).toMatchObject({ state: 'live', progress: 0, changing: true, revision: 'rev-0' });
    expect(scheduler.pendingIntervals).toBe(0);
    [1, 2, 3].forEach(() => scheduler.tick());
    expect(controller.current.state).toBe('done');

    // Another opacity, twice in one frame: one more frame, still done.
    const seen = states.length;
    controller.setDebugLayer('steps', 0.5);
    controller.setDebugLayer('steps', 0.4);
    expect(scheduler.pendingFrames).toBe(1);
    const frames = handle.frames;
    scheduler.tick();
    expect(handle.frames).toBe(frames + 1);
    expect(handle.done).toBe(true);
    controller.setDebugLayer('picture', 0.4);
    scheduler.tick();
    expect(states).toHaveLength(seen);
    expect([scheduler.pendingFrames, scheduler.pendingIntervals]).toEqual([0, 1]);
    expect(handle.debugLayers).toEqual([['steps', 1], ['steps', 0.5], ['steps', 0.4], ['picture', 0.4]]);
  });

  it('keeps the layer over a restart, and sets none on a figure that shows the picture', async () => {
    const { controller, engine } = await done();
    controller.setVisible(false);
    controller.setDebugLayer('ending', 0.7);
    controller.setVisible(true);
    await settle();
    expect(engine.handles[1].debugLayers).toEqual([['ending', 0.7]]);
    controller.setVisible(false);
    controller.setDebugLayer('picture', 0.7);
    controller.setVisible(true);
    await settle();
    expect(engine.handles[2].debugLayers).toEqual([]);
  });

  it('draws nothing for a figure that left the view, and fails one whose GPU is gone', async () => {
    const left = await done();
    left.controller.setDebugLayer('steps', 1);
    [1, 2, 3].forEach(() => left.scheduler.tick());
    left.controller.setDebugLayer('steps', 0.5);
    left.controller.setVisible(false);
    expect(left.scheduler.pendingFrames).toBe(0);

    const lost = await done();
    lost.controller.setDebugLayer('steps', 1);
    [1, 2, 3].forEach(() => lost.scheduler.tick());
    lost.handle.loseDevice();
    lost.controller.setDebugLayer('steps', 0.5);
    lost.scheduler.tick();
    expect(lost.controller.current).toMatchObject({ state: 'failed', failure: 'gpu' });
  });
});

describe('FigureController light rays', () => {
  const line = (ending: number) => JSON.stringify({ points: [[0, 0, 0]], steps: [0], taken: 0, ending, focus: null });
  async function live() {
    const engine = new FakeEngine();
    const f = figure('a', engine);
    f.controller.setVisible(true);
    await settle();
    return { ...f, handle: engine.handles[0] };
  }

  it('gives each ray to the click that asked for it, over a finished picture too', async () => {
    const { controller, scheduler, handle } = await live();
    [1, 2, 3].forEach(() => scheduler.tick());
    expect(controller.current.state).toBe('done');
    const rays = [controller.recordRay(0.1, 0.2), controller.recordRay(0.3, 0.4)];
    expect(handle.recorded).toEqual([[0.1, 0.2], [0.3, 0.4]]);
    // One frame finds nothing yet, the next two a ray each.
    handle.lines = [undefined, line(1), line(2)];
    [1, 2, 3].forEach(() => scheduler.tick());
    expect((await Promise.all(rays)).map((ray) => ray.ending)).toEqual([1, 2]);
    expect(scheduler.pendingFrames).toBe(0);
    expect(controller.current.state).toBe('done');
  });

  it('leaves the picture alone when one ray cannot be recorded, and goes on with the next', async () => {
    const { controller, scheduler, handle } = await live();
    const [failed, next] = [controller.recordRay(0.1, 0.2), controller.recordRay(0.3, 0.4)];
    const refused = expect(failed).rejects.toThrow('did not end');
    handle.lines = [new Error('the ray did not end'), line(2)];
    [1, 2].forEach(() => scheduler.tick());
    await refused;
    expect((await next).ending).toBe(2);
    expect(controller.current.state).toBe('live');
  });

  it('forgets the rays no longer wanted, and records the next one', async () => {
    const { controller, scheduler, handle } = await live();
    const gone = [controller.recordRay(0.1, 0.2), controller.recordRay(0.3, 0.4)].map((ray) =>
      expect(ray).rejects.toThrow('no longer wanted'),
    );
    controller.forgetRays();
    await Promise.all(gone);
    expect(handle.forgotten).toBe(1);
    const next = controller.recordRay(0.5, 0.6);
    handle.lines = [line(2)];
    scheduler.tick();
    expect((await next).ending).toBe(2);
    // With none asked for, there is nothing to forget.
    controller.forgetRays();
    expect(handle.forgotten).toBe(1);
  });

  it('drops the rays of a figure that stops, and has none before it is live', async () => {
    const { controller, scheduler } = await live();
    const dropped = expect(controller.recordRay(0.5, 0.5)).rejects.toThrow();
    controller.setVisible(false);
    await dropped;
    expect(scheduler.pendingFrames).toBe(0);
    await expect(controller.recordRay(0.5, 0.5)).rejects.toThrow('not live');
  });
});
