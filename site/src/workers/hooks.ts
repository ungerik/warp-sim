// React hooks for the pages that ask the WASM module and the worker pool
// (pool.ts) for figures: the editor and "How the engine works".

import { type DependencyList, useEffect, useRef, useState } from 'react';

import { loadWasm } from '../live/engine';

type WasmModule = Awaited<ReturnType<typeof loadWasm>>;

/**
 * The WASM module once it has loaded; null before, or if it fails to load,
 * which `onError` (the first render's) is told.
 */
export function useWasmModule(onError?: (err: unknown) => void): WasmModule | null {
  const [mod, setMod] = useState<WasmModule | null>(null);
  useEffect(() => {
    let cancelled = false;
    loadWasm()
      .then((loaded) => {
        if (!cancelled) setMod(loaded);
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        setMod(null);
        onError?.(err);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  return mod;
}

/**
 * Runs `run` for the workers whenever `deps` change: at once the first time,
 * then `delayMs` after the last change, so a dragged slider sends its last
 * value rather than every one. A change aborts the run before it (its
 * `signal`), whether it has started or not. Nothing runs while `enabled` is
 * false, or where the browser has no workers. `onCancel` runs when a run is
 * superseded or the component unmounts.
 */
export function useWorkerTask(
  run: (signal: AbortSignal) => void,
  deps: DependencyList,
  { enabled = true, delayMs = 150, onCancel }: { enabled?: boolean; delayMs?: number; onCancel?: () => void } = {},
): void {
  const ranRef = useRef(false);
  useEffect(() => {
    if (!enabled || typeof Worker === 'undefined') return;
    const abort = new AbortController();
    const delay = ranRef.current ? delayMs : 0;
    ranRef.current = true;
    const start = () => {
      if (!abort.signal.aborted) run(abort.signal);
    };
    const timer = delay > 0 ? window.setTimeout(start, delay) : null;
    if (delay === 0) start();
    return () => {
      if (timer !== null) window.clearTimeout(timer);
      abort.abort();
      onCancel?.();
    };
    // `run` and `onCancel` are new each render; `deps` say when they differ.
  }, [...deps, enabled, delayMs]);
}
