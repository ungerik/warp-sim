import { describe, expect, it } from 'vitest';

import { LiveSlot } from '../../src/live/slot';

describe('LiveSlot', () => {
  // Value: protects=the figure holding the slot keeps it, a second figure waits in line and starts once the slot is free, and a figure that stops waiting never starts; fails_when=acquire takes the slot from a holder in view (the reader's figure stops for one scrolled into view beside it), release starts nobody or a figure that left, or a figure waits twice; why_new=the slot rule changed (T14 second review pass, decision D13): it used to hand the slot to the newest figure; seam=none; no_claim=visibility (the controller's)
  it('keeps the slot for its holder and starts the first figure waiting once it is free', () => {
    const slot = new LiveSlot();
    const events: string[] = [];
    const give = (id: string) => () => events.push(`give ${id}`);
    // A figure started takes the slot at once, as a controller's start() does.
    const start = (id: string) => () => {
      events.push(`start ${id}`);
      slot.acquire(id, start(id), give(id));
    };
    // Releasing an empty slot is a no-op.
    slot.release('a');
    expect(slot.holderId).toBeUndefined();
    expect(slot.acquire('a', start('a'), give('a'))).toBe(true);
    expect(slot.acquire('a', start('a again'), give('a again'))).toBe(true);
    expect(slot.acquire('b', start('b'), give('b'))).toBe(false);
    expect(slot.acquire('b', start('b twice'), give('b twice'))).toBe(false);
    expect(slot.acquire('c', start('c'), give('c'))).toBe(false);
    expect([slot.holderId, slot.waitingIds]).toEqual(['a', ['b', 'c']]);
    // Only the holder releases it; the first in line starts.
    slot.release('b');
    expect(slot.holderId).toBe('a');
    slot.release('a');
    expect(events).toEqual(['start b']);
    expect([slot.holderId, slot.waitingIds]).toEqual(['b', ['c']]);
    // A figure that stops waiting is not started.
    slot.cancel('c');
    slot.release('b');
    expect(events).toEqual(['start b']);
    expect([slot.holderId, slot.waitingIds]).toEqual([undefined, []]);
  });

  // Value: protects=a figure first in line that no longer wants the slot (it declines when started) does not hold up the figures behind it; fails_when=release starts only the head of the line; why_new=testing review, T14 third pass; seam=none; no_claim=when a controller declines (controller tests)
  it('starts the next figure when the first in line declines', () => {
    const slot = new LiveSlot();
    const started: string[] = [];
    slot.acquire('a', () => {}, () => {});
    slot.acquire('b', () => started.push('b declines'), () => {});
    slot.acquire('c', () => {
      started.push('c');
      slot.acquire('c', () => {}, () => {});
    }, () => {});
    slot.release('a');
    expect(started).toEqual(['b declines', 'c']);
    expect([slot.holderId, slot.waitingIds]).toEqual(['c', []]);
  });

  // Value: protects=a holder mostly scrolled past keeps the slot while nobody wants it (small scrolls never rebuild its device), gives it up at once to a figure already waiting, and to the next figure that asks, and keeps it again once back in view; fails_when=fading gives the slot up with nobody waiting, a waiting figure stays blocked by a holder under a quarter in view, or fade(false) is ignored; why_new=the T14 second review pass's slot rule (D13): without it a holder's caption at the screen's edge would block the figure in view; seam=none; no_claim=the IntersectionObserver's ratios (Renderer.tsx)
  it('lets a holder mostly scrolled past give the slot to a figure that wants it', () => {
    const slot = new LiveSlot();
    const events: string[] = [];
    const give = (id: string) => () => {
      events.push(`give ${id}`);
      slot.release(id);
    };
    const start = (id: string) => () => {
      events.push(`start ${id}`);
      slot.acquire(id, start(id), give(id));
    };
    slot.acquire('a', start('a'), give('a'));
    slot.fade('a', true);
    expect([slot.holderId, events]).toEqual(['a', []]);
    // The next figure that asks takes it.
    expect(slot.acquire('b', start('b'), give('b'))).toBe(true);
    expect([slot.holderId, events]).toEqual(['b', ['give a']]);
    // A figure already waiting takes it once the holder fades.
    expect(slot.acquire('c', start('c'), give('c'))).toBe(false);
    slot.fade('b', true);
    expect(events).toEqual(['give a', 'give b', 'start c']);
    // Back in view, a holder keeps it again.
    slot.acquire('c', start('c'), give('c'));
    slot.fade('c', true);
    slot.fade('c', false);
    expect(slot.acquire('d', start('d'), give('d'))).toBe(false);
    expect(slot.holderId).toBe('c');
    // Fading a figure that holds nothing changes nothing.
    slot.fade('d', true);
    expect(slot.waitingIds).toEqual(['d']);
  });
});
