// The clock of the ray-tracing page's figures (src/components/raytracing/stage.tsx).

import { act, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { useClock } from '../../src/components/raytracing/stage';

afterEach(() => vi.unstubAllGlobals());

const clockOf = (end: number) =>
  renderHook(({ end }) => useClock(end, 1, true), { initialProps: { end } });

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
