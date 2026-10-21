// The in-browser oracle's tile queue (milestone 2's worker pool): a worker
// that dies loses only its tiles, which the next worker renders; a late
// result from a dead worker is ignored.

import { describe, expect, it } from 'vitest';

import { TileScheduler } from '../../src/tiles';

describe('TileScheduler', () => {
  it("reassigns a dead worker's tiles and completes once each", () => {
    const tiles = [0, 1, 2, 3].map((i) => ({ id: `t${i}` }));
    const s = new TileScheduler(tiles, (t) => t.id);
    const a1 = s.next('a');
    const b1 = s.next('b');
    const a2 = s.next('a');
    expect([a1?.id, b1?.id, a2?.id]).toEqual(['t0', 't1', 't2']);
    expect(s.done('a', a1!)).toBe(true);

    const lost = s.workerDied('a');
    expect(lost.map((t) => t.id)).toEqual(['t2']);
    expect(s.next('a')).toBeUndefined();
    // The lost tile is next in line, before the untouched one.
    expect(s.next('b')?.id).toBe('t2');
    expect(s.done('a', a2!)).toBe(false);
    expect(s.done('b', b1!)).toBe(true);
    expect(s.done('b', tiles[2])).toBe(true);
    expect(s.next('b')?.id).toBe('t3');
    expect(s.done('b', tiles[3])).toBe(true);
    expect(s.done('b', tiles[3])).toBe(false);
    expect(s.complete).toBe(true);
    expect(s.remaining).toBe(0);
  });
});
