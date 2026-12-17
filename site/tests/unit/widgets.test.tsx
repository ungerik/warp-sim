// The slider every page shares (src/components/widgets.tsx) in a DOM: its
// label names it, it reports numbers, it announces its value, and the filled
// part of its track stands where its thumb does.

import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { Dial, fillStyle } from '../../src/components/widgets';

afterEach(cleanup);

/** The share of the track `fillStyle` fills, as the CSS variable says it. */
const fill = (value: number, min: number, max: number) =>
  (fillStyle(value, min, max) as Record<string, string>)['--ui-fill'];

describe('the shared dial', () => {
  // Value: protects=a dial's track is filled up to its thumb: by the value's share of the range, also for a range that starts below zero (the engine page's Kerr spin, −0.98 to 0.98) or at a number other than zero (a field of view from 10°), never past either end, and 0% for a range without width; the slider is named by its label, hands onChange numbers, and announces `announce` where given, else the text shown; fails_when=the fill is taken from the value alone (value / max puts the spin's 0 at 0% and a 10° field of view at 8%), a value outside the range overflows the track, an empty range or a value that is no number writes NaN% (the track then loses its fill rule), the label loses its slider, onChange passes the input's string on, or the announced text stops preferring `announce`; why_new=the dial and its fill are new with the widget kit and every page's sliders now go through them; the figures' tests read sliders' aria-valuetext but none reads the fill or the announce fallback; seam=none; no_claim=how the track is painted (widgets.css reads --ui-fill; jsdom lays nothing out)
  it('fills its track to its value, is named by its label, reports numbers and announces its value', () => {
    expect(fill(0, -0.98, 0.98)).toBe('50.00%');
    expect(fill(10, 10, 120)).toBe('0.00%');
    expect(fill(120, 10, 120)).toBe('100.00%');
    expect(fill(37.5, 10, 120)).toBe('25.00%');
    // Outside the range (a view clamped a frame later): the ends, no further.
    expect(fill(-3, 0, 40)).toBe('0.00%');
    expect(fill(55, 0, 40)).toBe('100.00%');
    // A range without width, or upside down: empty, not NaN%.
    expect(fill(5, 5, 5)).toBe('0.00%');
    expect(fill(5, 8, 2)).toBe('0.00%');
    // A value that is no number (a logarithmic dial below its range): empty too.
    expect(fill(Number.NaN, 0, 1)).toBe('0.00%');

    const onChange = vi.fn();
    const { rerender } = render(
      <Dial label="Spin a/M" value={0} min={-0.98} max={0.98} step={0.02} text="0.00" onChange={onChange} />,
    );
    const slider = screen.getByRole('slider', { name: 'Spin a/M' }) as HTMLInputElement;
    expect(slider.style.getPropertyValue('--ui-fill')).toBe('50.00%');
    // Without `announce` the slider says what is shown beside it.
    expect(slider.getAttribute('aria-valuetext')).toBe('0.00');
    fireEvent.change(slider, { target: { value: '0.5' } });
    expect(onChange).toHaveBeenCalledWith(0.5);

    rerender(
      <Dial
        label="Spin a/M"
        value={0.98}
        min={-0.98}
        max={0.98}
        step={0.02}
        text="0.98"
        announce="a/M = 0.98, nearly extremal"
        onChange={onChange}
      />,
    );
    expect(slider.style.getPropertyValue('--ui-fill')).toBe('100.00%');
    expect(slider.getAttribute('aria-valuetext')).toBe('a/M = 0.98, nearly extremal');
    // The value beside the slider is for the eye only: the slider announces it.
    expect(screen.getByText('0.98').closest('[aria-hidden="true"]')).not.toBeNull();
  });
});
