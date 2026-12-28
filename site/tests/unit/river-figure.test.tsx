// The river of space (src/components/river-figure.tsx): when it starts and
// what widening the tunnel does to the beacon under way.

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { RiverFigure } from '../../src/components/river-figure';
import { durationOf } from '../../src/live/hole-to-wormhole';
import { intersect } from './setup';

/** A reader who has, or has not, asked for less motion. */
function lessMotion(reduce: boolean) {
  vi.stubGlobal('matchMedia', (query: string) => ({ matches: reduce && query.includes('reduce') }));
}

const flashesSent = (figure: Element) => Number(figure.querySelector('.warp-bounce-strip strong')!.textContent);

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('the river of space', () => {
  it('starts by the share of its drawing in view, however tall the figure is', () => {
    lessMotion(false);
    const { container } = render(<RiverFigure />);
    const drawing = container.querySelector('canvas')!;
    act(() => intersect(drawing, true, 0.1));
    expect(screen.queryByRole('button', { name: 'Pause the river' })).toBeNull();
    act(() => intersect(drawing, true, 0.5));
    expect(screen.getByRole('button', { name: 'Pause the river' })).toBeTruthy();
  });

  it('stays paused by hand when more of it comes into view', () => {
    lessMotion(false);
    const { container } = render(<RiverFigure />);
    const drawing = container.querySelector('canvas')!;
    act(() => intersect(drawing, true, 0.1));
    fireEvent.click(screen.getByRole('button', { name: 'Let the river flow' }));
    fireEvent.click(screen.getByRole('button', { name: 'Pause the river' }));
    act(() => intersect(drawing, true, 0.5));
    expect(screen.queryByRole('button', { name: 'Pause the river' })).toBeNull();
  });

  it('stays within the shorter experiment of another tunnel where motion is unwelcome', () => {
    lessMotion(true);
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f));
    vi.stubGlobal('cancelAnimationFrame', () => {});
    const { container } = render(<RiverFigure />);
    act(() => intersect(container.querySelector('canvas')!, true, 1));
    // Two-way wormhole, played to its end, then a black hole with a tunnel.
    fireEvent.click(screen.getByRole('button', { name: 'Two-way wormhole' }));
    fireEvent.click(screen.getByRole('button', { name: 'Let the river flow' }));
    let now = performance.now();
    for (let i = 0; i < 400 && frames.length > 0; i++) act(() => frames.shift()!((now += 100)));
    expect(durationOf(1.2)).toBe(70);
    const late = flashesSent(container);
    fireEvent.click(screen.getByRole('button', { name: 'Tunnel inside' }));
    fireEvent.click(screen.getByRole('button', { name: 'Two-way wormhole' }));
    expect(flashesSent(container)).toBeLessThan(late);
  });
});
