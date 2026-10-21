// The component in a DOM: the poster comes first with its alt text, the
// canvas is hidden until live, and the two fallbacks show their labels.

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { Renderer } from '../../src/components/Renderer';
import { LiveSlot } from '../../src/live/slot';
import { FakeEngine, ManualScheduler, settle } from './fakes';
import { intersect } from './setup';

beforeEach(() => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response('{"scene": true}', { status: 200 })),
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function mount(engine: FakeEngine, scheduler = new ManualScheduler()) {
  const view = render(
    <Renderer
      scene="scenes/black-hole.json"
      poster="images/black-hole-oracle.png"
      alt="the black hole"
      caption="A caption."
      engine={engine}
      slot={new LiveSlot()}
      scheduler={scheduler}
    />,
  );
  const figure = view.container.querySelector('figure')!;
  return { figure, scheduler };
}

describe('Renderer', () => {
  it('shows the poster first and goes live when scrolled into view', async () => {
    const engine = new FakeEngine();
    const { figure, scheduler } = mount(engine);
    const poster = screen.getByAltText('the black hole');
    expect(poster.getAttribute('src')).toBe('images/black-hole-oracle.png');
    expect(figure.dataset.state).toBe('poster');
    expect(screen.getByText('f64 oracle still')).toBeTruthy();
    expect(engine.starts).toBe(0);

    await act(async () => {
      intersect(figure, true);
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
    await act(async () => scheduler.tick());
    expect(screen.getByText(/f32 GPU, live · 33 % traced/)).toBeTruthy();
    await act(async () => {
      scheduler.tick();
      scheduler.tick();
    });
    expect(figure.dataset.state).toBe('done');
    expect(screen.getByText('f32 GPU, live')).toBeTruthy();
  });

  it('labels the poster when WebGPU is absent', () => {
    const { figure } = mount(new FakeEngine(false));
    expect(figure.dataset.state).toBe('unsupported');
    expect(screen.getByRole('status').textContent).toMatch(/WebGPU is not available/);
    expect(screen.getByAltText('the black hole')).toBeTruthy();
  });

  it('labels a GPU failure and retries', async () => {
    const engine = new FakeEngine();
    engine.failNext = new Error('no GPU adapter');
    const { figure } = mount(engine);
    await act(async () => {
      intersect(figure, true);
      await settle();
    });
    expect(figure.dataset.state).toBe('failed');
    expect(screen.getByRole('alert').textContent).toMatch(/GPU unavailable \(no GPU adapter\)/);
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
  });
});
