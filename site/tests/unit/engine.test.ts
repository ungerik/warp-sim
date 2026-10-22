// The real engine's crash handling (src/live/engine.ts), without a GPU: a
// WASM trap reported to the window ends the pending starts, and once the
// renderer crashed every later start is refused before it reaches the
// module. In a file of its own: the crashed flag is the module's.

import { describe, expect, it } from 'vitest';

import {
  isCrash,
  renderersTrap,
  StartsInFlight,
  wasmEngine,
  watchTraps,
} from '../../src/live/engine';

describe('wasmEngine', () => {
  // Value: protects=a WASM trap, which reaches the page only as an uncaught RuntimeError, is seen, and no other error is; fails_when=the watcher reads the wrong event field or treats any error as a trap; why_new=state-machines review (a trap in LiveView.start left the start pending until the 30 s timeout, as a GPU failure with a Retry into the trapped instance); seam=a plain EventTarget; no_claim=which events a browser fires
  it('sees a WASM trap the window reports, and nothing else', () => {
    const target = new EventTarget();
    const traps: unknown[] = [];
    const stop = watchTraps(target, (err) => traps.push(err));
    const trap = new WebAssembly.RuntimeError('unreachable');
    trap.stack = 'RuntimeError: unreachable\n    at http://localhost/assets/warp_sim_bg-1234.wasm:wasm-function[42]:0x1f00';
    const foreign = new WebAssembly.RuntimeError('unreachable');
    foreign.stack = 'RuntimeError: unreachable\n    at http://localhost/other_bg.wasm:wasm-function[7]:0x10';
    target.dispatchEvent(Object.assign(new Event('error'), { error: trap }));
    target.dispatchEvent(Object.assign(new Event('error'), { error: new Error('a page error') }));
    target.dispatchEvent(Object.assign(new Event('unhandledrejection'), { reason: foreign }));
    expect(traps).toEqual([trap, foreign]);
    stop();
    target.dispatchEvent(Object.assign(new Event('error'), { error: trap }));
    expect(traps).toHaveLength(2);
  });

  // Value: protects=a trap is the renderer's when its stack names warp-sim's module, and, while one of its starts is in flight, when its stack names no other module (a host serving the WASM with the wrong MIME type gets anonymous wasm:// frames, and the start would hang); another WASM module's named trap never counts, so it never refuses every live render; fails_when=attribution goes back to the stack alone, counts every trap during a start, or counts a named foreign trap; why_new=the adversarial checks of the last cycle; seam=none; no_claim=which stacks browsers print
  it('attributes a trap to the renderer by its stack, or during its starts', () => {
    const trap = (stack: string) =>
      Object.assign(new WebAssembly.RuntimeError('unreachable'), { stack });
    const named = trap('RuntimeError\n    at http://localhost/assets/warp_sim_bg-1234.wasm:wasm-function[42]:0x1f00');
    const anonymous = trap('RuntimeError\n    at wasm://wasm/8f3a2c1e:wasm-function[42]:0x1f00');
    const foreign = trap('RuntimeError\n    at http://localhost/vendor/other_bg.wasm:wasm-function[7]:0x10');
    expect(renderersTrap(named, 0)).toBe(true);
    expect(renderersTrap(anonymous, 1)).toBe(true);
    expect(renderersTrap(anonymous, 0)).toBe(false);
    expect(renderersTrap(foreign, 1)).toBe(false);
    expect(renderersTrap(foreign, 0)).toBe(false);
  });

  // Value: protects=a start its figure gives up (stopped, or timed out on a hung adapter request) stops counting as in flight and is ended with the abort's reason, so it cannot make every later host-page trap count as the renderer's; a trap ends the rest; fails_when=the tracked start stays in the set after its abort, or an aborted signal is not seen at once; why_new=the adversarial check of the last two fix commits (a timed-out start stayed in flight for good); seam=none; no_claim=what LiveView.start does meanwhile
  it('stops counting a start its figure gave up', () => {
    const starts = new StartsInFlight();
    const ended: unknown[] = [];
    const given = new AbortController();
    starts.add((err) => ended.push(err), given.signal);
    const kept = starts.add((err) => ended.push(err));
    expect(starts.size).toBe(2);
    given.abort(new Error('gave up'));
    expect(starts.size).toBe(1);
    expect(String(ended[0])).toMatch(/gave up/);
    const already = new AbortController();
    already.abort();
    starts.add((err) => ended.push(err), already.signal);
    expect(starts.size).toBe(1);
    starts.endAll(new Error('trap'));
    expect(starts.size).toBe(0);
    expect(ended).toHaveLength(3);
    kept();
    expect(starts.size).toBe(0);
  });

  // Value: protects=once any figure reports a crash, the real engine refuses every later start with a RendererCrash before it touches the trapped module; fails_when=markCrashed stops setting the flag or start stops checking it; why_new=the controller tests exercise FakeEngine's copy of this; seam=none; no_claim=a real trap
  it('refuses every start once the renderer crashed', async () => {
    wasmEngine.markCrashed!();
    const err = await wasmEngine.start(document.createElement('canvas'), '{}').catch((e: unknown) => e);
    expect(isCrash(err)).toBe(true);
  });
});
