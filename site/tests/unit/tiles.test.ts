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

  // Value: protects=a result for a tile no worker was given (still queued) counts nothing and leaves the tile queued, and a finished tile is never handed out again; fails_when=done() counts any tile it recognises by key, or a finished tile goes back to the queue; why_new=state-machines review (queued × done and finished × next were untested); seam=none; no_claim=worker messaging
  it('ignores results for queued tiles and never reissues a finished one', () => {
    const tiles = [0, 1].map((i) => ({ id: `t${i}` }));
    const s = new TileScheduler(tiles, (t) => t.id);
    expect(s.done('a', tiles[0])).toBe(false);
    expect(s.remaining).toBe(2);
    const first = s.next('a');
    expect(first?.id).toBe('t0');
    expect(s.done('a', first!)).toBe(true);
    expect(s.next('a')?.id).toBe('t1');
    expect(s.done('a', tiles[1])).toBe(true);
    expect(s.next('a')).toBeUndefined();
    expect(s.next('b')).toBeUndefined();
    expect(s.complete).toBe(true);
  });
});
