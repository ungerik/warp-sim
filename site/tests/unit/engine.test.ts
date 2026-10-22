// The real engine's crash handling (src/live/engine.ts), without a GPU: a
// WASM trap reported to the window ends the pending starts, and once the
// renderer crashed every later start is refused before it reaches the
// module. In a file of its own: the crashed flag is the module's.

import { describe, expect, it } from 'vitest';

import { isCrash, renderersTrap, wasmEngine, watchTraps } from '../../src/live/engine';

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

  // Value: protects=a trap is the renderer's while one of its starts is in flight, whatever its stack (a host serving the WASM with the wrong MIME type gets anonymous wasm:// frames, and the start would hang), and otherwise only when its stack names warp-sim's module, so another WASM module's trap on the host page never refuses every live render; fails_when=attribution goes back to the stack alone, or counts every trap; why_new=the adversarial check of the last cycle; seam=none; no_claim=which stacks browsers print
  it('attributes a trap to the renderer during its starts or by its stack', () => {
    const named = new WebAssembly.RuntimeError('unreachable');
    named.stack = 'RuntimeError: unreachable\n    at http://localhost/assets/warp_sim_bg-1234.wasm:wasm-function[42]:0x1f00';
    const anonymous = new WebAssembly.RuntimeError('unreachable');
    anonymous.stack = 'RuntimeError: unreachable\n    at wasm://wasm/8f3a2c1e:wasm-function[42]:0x1f00';
    expect(renderersTrap(anonymous, 1)).toBe(true);
    expect(renderersTrap(anonymous, 0)).toBe(false);
    expect(renderersTrap(named, 0)).toBe(true);
  });

  // Value: protects=once any figure reports a crash, the real engine refuses every later start with a RendererCrash before it touches the trapped module; fails_when=markCrashed stops setting the flag or start stops checking it; why_new=the controller tests exercise FakeEngine's copy of this; seam=none; no_claim=a real trap
  it('refuses every start once the renderer crashed', async () => {
    wasmEngine.markCrashed!();
    const err = await wasmEngine.start(document.createElement('canvas'), '{}').catch((e: unknown) => e);
    expect(isCrash(err)).toBe(true);
  });
});
