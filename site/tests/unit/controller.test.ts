// The figure's lifecycle (src/live/controller.ts), every path without a GPU:
// poster first, lazy activation, the live loop to done, the fallbacks
// (WebGPU absent, start failed, device lost while live or after done), retry,
// and one live canvas at a time.

import { describe, expect, it } from 'vitest';

import { FigureController, type Snapshot } from '../../src/live/controller';
import { LiveSlot } from '../../src/live/slot';
import { FakeEngine, ManualScheduler, settle } from './fakes';

function figure(id: string, engine: FakeEngine, slot = new LiveSlot()) {
  const scheduler = new ManualScheduler();
  const states: Snapshot['state'][] = [];
  const controller = new FigureController({
    id,
    engine,
    slot,
    scheduler,
    loadScene: async () => '{"scene": true}',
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
});
