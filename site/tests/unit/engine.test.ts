// The real engine's crash handling (src/live/engine.ts), without a GPU: a
// WASM trap reported to the window ends the pending starts, and once the
// renderer crashed every later start is refused before it reaches the
// module. In a file of its own: the crashed flag is the module's.

import { describe, expect, it } from 'vitest';

import { isCrash, wasmEngine, watchTraps } from '../../src/live/engine';

describe('wasmEngine', () => {
  // Value: protects=a WASM trap inside an async call of this site's module, which reaches the page only as an uncaught RuntimeError, is seen, and nothing else counts: not another error, not a trap of another WASM module on the host page; fails_when=the watcher reads the wrong event field, treats any error as a trap, or attributes a host page's trap to warp-sim (it would refuse every live render for good); why_new=state-machines review (a trap in LiveView.start left the start pending until the 30 s timeout, as a GPU failure with a Retry into the trapped instance); seam=a plain EventTarget; no_claim=which events a browser fires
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
    target.dispatchEvent(Object.assign(new Event('error'), { error: foreign }));
    target.dispatchEvent(Object.assign(new Event('unhandledrejection'), { reason: trap }));
    expect(traps).toEqual([trap, trap]);
    stop();
    target.dispatchEvent(Object.assign(new Event('error'), { error: trap }));
    expect(traps).toHaveLength(2);
  });

  // Value: protects=once any figure reports a crash, the real engine refuses every later start with a RendererCrash before it touches the trapped module; fails_when=markCrashed stops setting the flag or start stops checking it; why_new=the controller tests exercise FakeEngine's copy of this; seam=none; no_claim=a real trap
  it('refuses every start once the renderer crashed', async () => {
    wasmEngine.markCrashed!();
    const err = await wasmEngine.start(document.createElement('canvas'), '{}').catch((e: unknown) => e);
    expect(isCrash(err)).toBe(true);
  });
});
