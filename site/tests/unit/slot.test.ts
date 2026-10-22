import { describe, expect, it } from 'vitest';

import { LiveSlot } from '../../src/live/slot';

describe('LiveSlot', () => {
  it('hands the slot to the newest figure and tells the previous one', () => {
    const slot = new LiveSlot();
    const released: string[] = [];
    // Releasing an empty slot is a no-op.
    slot.release('a');
    expect(slot.holderId).toBeUndefined();
    slot.acquire('a', () => released.push('a'));
    expect(slot.holderId).toBe('a');
    slot.acquire('a', () => released.push('a again'));
    expect(released).toEqual([]);
    slot.acquire('b', () => released.push('b'));
    expect(released).toEqual(['a again']);
    expect(slot.holderId).toBe('b');
    slot.release('a');
    expect(slot.holderId).toBe('b');
    slot.release('b');
    expect(slot.holderId).toBeUndefined();
  });
});
