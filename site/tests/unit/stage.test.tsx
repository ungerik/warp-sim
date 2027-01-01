// The clock of the ray-tracing page's figures (src/components/raytracing/stage.tsx).

import { act, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { PageQuery } from '../../src/settings';
import { useClock, useEye } from '../../src/components/raytracing/stage';

afterEach(() => vi.unstubAllGlobals());

const clockOf = (end: number) =>
  renderHook(({ end }) => useClock('test.time', end, 1, true), { initialProps: { end } });

describe('useClock', () => {
  it('keeps a paused figure at the end of a new, longer result', () => {
    const { result, rerender } = clockOf(10);
    act(() => result.current.seek(10));
    expect(result.current.time).toBe(10);
    rerender({ end: 25 });
    expect(result.current.time).toBe(25);
    // Restarted while paused it shows the whole of what comes next, too.
    act(() => result.current.seek(3));
    act(() => result.current.restart());
    rerender({ end: 40 });
    expect(result.current.time).toBe(40);
    // Scrubbed to a place in between, it stays there.
    act(() => result.current.seek(3));
    rerender({ end: 50 });
    expect(result.current.time).toBe(3);
  });

  it('starts at the end for a reader who asked for reduced motion', () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    const { result, rerender } = clockOf(10);
    expect([result.current.time, result.current.playing]).toEqual([10, false]);
    rerender({ end: 12 });
    expect(result.current.time).toBe(12);
    // Play starts over.
    act(() => result.current.toggle());
    expect([result.current.time, result.current.playing]).toEqual([0, true]);
  });
});

it('shares a paused diagram and its latest camera move without losing other parameters or the anchor', () => {
  const before = location.href;
  const start = { yaw: 0, pitch: 0, distance: 50, target: [0, 0, 0] as [number, number, number] };
  history.replaceState(null, '', '/?tree.time=7&tree.pitch=3&source=demo#tree');
  const query = new URLSearchParams(location.search);
  vi.useFakeTimers();
  try {
    const { result } = renderHook(() => ({
      clock: useClock('tree.time', 20, 1, true),
      eye: useEye('tree', start, -1, 1),
    }), { wrapper: ({ children }) => <PageQuery.Provider value={query}>{children}</PageQuery.Provider> });
    expect(result.current.clock).toMatchObject({ time: 7, playing: false });
    expect(result.current.eye[0].pitch).toBe(1);
    act(() => { vi.runOnlyPendingTimers(); });
    for (const yaw of [1, 2]) {
      act(() => result.current.eye[1]({ ...start, yaw }));
    }
    act(() => result.current.clock.seek(12));
    act(() => { vi.runOnlyPendingTimers(); });
    expect(Object.fromEntries(new URLSearchParams(location.search))).toEqual({
      'tree.time': '12', 'tree.yaw': '2', source: 'demo',
    });
    expect(location.hash).toBe('#tree');
  } finally {
    vi.useRealTimers();
    history.replaceState(null, '', before);
  }
});

it('shows a longer result whole after a link that was shared at the end of a shorter one', () => {
  const query = new URLSearchParams('end.time=20');
  const { result, rerender } = renderHook(({ end, ready }) => useClock('end.time', end, 1, ready), {
    initialProps: { end: 1, ready: false },
    wrapper: ({ children }) => <PageQuery.Provider value={query}>{children}</PageQuery.Provider>,
  });
  rerender({ end: 20, ready: true });
  expect(result.current).toMatchObject({ time: 20, playing: false });
  rerender({ end: 50, ready: true });
  expect(result.current.time).toBe(50);
});
