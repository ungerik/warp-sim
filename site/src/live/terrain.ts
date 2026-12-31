// Builds the procedural Arizona terrain (1.8 M heights, maximum pyramids and
// per-layer steepness) off the browser's main thread in a one-shot Web Worker
// hosting the same WASM binary as the page, transfers the packed Float32Array
// and Float64Array back zero-copy, installs them into the main thread's WASM
// terrain cache, and terminates the worker immediately so no extra worker heap
// stays resident.

import { START_TIMEOUT_MS } from './controller';
import { loadWasm } from './engine';
import type { WorkerRequest, WorkerResponse } from '../workers/oracle.worker';

export interface TerrainWorkerLike {
  onmessage: ((ev: MessageEvent<WorkerResponse>) => void) | null;
  onerror: ((ev: ErrorEvent | { message?: string }) => void) | null;
  onmessageerror?: ((ev: MessageEvent) => void) | null;
  postMessage(message: WorkerRequest): void;
  terminate(): void;
}

export type TerrainWorkerFactory = () => TerrainWorkerLike;

export type TerrainInstaller = (
  seed: number,
  data: Float32Array,
  steepness: Float64Array,
) => Promise<void>;

/** Handle returned by `prepareEdit` when an edit needs asynchronous work first. */
export interface PreparedEdit {
  /** Identifies the resource being built; edits with the same key share one build. */
  key: string;
  /** Shown in the loading card and source line while `ready` settles. */
  note: string;
  ready: Promise<void>;
}

/**
 * Returns the Arizona terrain seed a scene JSON needs, or `undefined` if the
 * scene has no Arizona environment entity. Matches `scene`'s default seed (0)
 * when omitted (`crates/scene/src/model.rs`).
 */
export function arizonaSeedOf(sceneJson: string): number | undefined {
  let scene: unknown;
  try {
    scene = JSON.parse(sceneJson);
  } catch {
    return undefined;
  }
  const entities = (scene as { entities?: unknown })?.entities;
  if (!Array.isArray(entities)) return undefined;
  for (const entity of entities) {
    const e = entity as { kind?: unknown; site?: unknown; seed?: unknown };
    if (e?.kind === 'environment' && e.site === 'arizona') {
      const seed = typeof e.seed === 'number' && Number.isInteger(e.seed) && e.seed >= 0 ? e.seed : 0;
      return seed >>> 0;
    }
  }
  return undefined;
}

function defaultWorkerFactory(): TerrainWorkerLike {
  if (typeof Worker === 'undefined') {
    throw new Error('Web Workers are not available in this browser');
  }
  return new Worker(new URL('../workers/oracle.worker.ts', import.meta.url), {
    type: 'module',
  }) as unknown as TerrainWorkerLike;
}

async function defaultInstaller(
  seed: number,
  data: Float32Array,
  steepness: Float64Array,
): Promise<void> {
  const wasm = await loadWasm();
  wasm.install_arizona_terrain(seed, data, steepness);
}

interface InFlightBuild {
  promise: Promise<void>;
  /** Active caller abort signals; once every caller aborts (and no signal-less caller waits), the worker terminates. */
  callers: Set<AbortSignal>;
  /** Active callers that passed no AbortSignal. */
  anonymousCallers: number;
  terminate: () => void;
}

/**
 * Builds procedural Arizona terrains off the main thread, one worker per
 * distinct seed, sharing an in-flight build across concurrent edits to the same
 * seed and terminating the worker on completion, error, or when every caller
 * cancels.
 */
export class ArizonaTerrainBuilder {
  private readonly factory: TerrainWorkerFactory;
  private readonly install: TerrainInstaller;
  private readonly installed = new Set<number>();
  private readonly inFlight = new Map<number, InFlightBuild>();
  private nextId = 1;

  constructor(options?: { factory?: TerrainWorkerFactory; install?: TerrainInstaller }) {
    this.factory = options?.factory ?? defaultWorkerFactory;
    this.install = options?.install ?? defaultInstaller;
  }

  /** Whether `seed`'s terrain is already installed in main-thread WASM memory. */
  isReady(seed: number): boolean {
    return this.installed.has(seed >>> 0);
  }

  /**
   * Builds and installs `seed`'s Arizona terrain if not already ready.
   * Rejects with `AbortError` if `signal` aborts; when no non-aborted caller
   * remains, terminates the worker immediately.
   */
  build(seed: number, signal?: AbortSignal): Promise<void> {
    const key = seed >>> 0;
    if (this.installed.has(key)) return Promise.resolve();
    if (signal?.aborted) {
      return Promise.reject(new DOMException('Cancelled', 'AbortError'));
    }

    let entry = this.inFlight.get(key);
    if (!entry) {
      entry = this.spawn(key);
    }
    const active = entry;

    if (!signal) {
      active.anonymousCallers += 1;
      return active.promise.finally(() => {
        active.anonymousCallers = Math.max(0, active.anonymousCallers - 1);
      });
    }

    active.callers.add(signal);
    return new Promise<void>((resolve, reject) => {
      const cleanup = () => {
        active.callers.delete(signal);
        signal.removeEventListener('abort', onAbort);
      };
      const onAbort = () => {
        cleanup();
        if (
          active.callers.size === 0 &&
          active.anonymousCallers === 0 &&
          this.inFlight.get(key) === active
        ) {
          this.inFlight.delete(key);
          active.terminate();
        }
        reject(new DOMException('Cancelled', 'AbortError'));
      };
      signal.addEventListener('abort', onAbort, { once: true });
      active.promise.then(
        () => {
          cleanup();
          resolve();
        },
        (err) => {
          cleanup();
          reject(err);
        },
      );
    });
  }

  private spawn(seed: number): InFlightBuild {
    const callers = new Set<AbortSignal>();
    let worker: TerrainWorkerLike | undefined;
    let settled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let resolve!: () => void;
    let reject!: (err: Error) => void;
    const promise = new Promise<void>((res, rej) => {
      resolve = res;
      reject = rej;
    });

    const cleanupWorker = () => {
      if (!worker) return;
      const w = worker;
      worker = undefined;
      w.onmessage = null;
      w.onerror = null;
      w.onmessageerror = null;
      try {
        w.terminate();
      } catch {
        // Ignore terminate errors on already-stopped workers.
      }
    };

    const finish = (err?: unknown) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      cleanupWorker();
      if (this.inFlight.get(seed) === entry) {
        this.inFlight.delete(seed);
      }
      if (err === undefined) resolve();
      else reject(err instanceof Error ? err : new Error(String(err)));
    };

    const entry: InFlightBuild = {
      promise,
      callers,
      anonymousCallers: 0,
      terminate() {
        finish(new DOMException('Cancelled', 'AbortError'));
      },
    };
    // Register before starting so synchronous throws inside factory() or
    // postMessage() remove `entry` cleanly instead of poisoning `inFlight`.
    this.inFlight.set(seed, entry);
    // A worker download that never settles reports no error: give it up like
    // a start, so the edit rolls back and a retry gets a new worker.
    timer = setTimeout(
      () =>
        finish(
          new Error(`the Arizona terrain was not built within ${START_TIMEOUT_MS / 1000} s`),
        ),
      START_TIMEOUT_MS,
    );

    const id = this.nextId++;
    try {
      worker = this.factory();
    } catch (err) {
      finish(
        new Error(
          `could not start the terrain worker: ${err instanceof Error ? err.message : String(err)}`,
        ),
      );
      return entry;
    }

    worker.onmessage = (ev) => {
      const res = ev.data;
      if (!res || res.id !== id) return;
      // Free the worker's WASM linear memory as soon as buffers are received.
      cleanupWorker();
      if (!res.ok) {
        finish(new Error(`could not build the Arizona terrain: ${res.error}`));
        return;
      }
      if (res.kind !== 'arizona_terrain') {
        finish(new Error(`unexpected terrain worker response (${res.kind})`));
        return;
      }
      void this.install(seed, res.data, res.steepness).then(
        () => {
          // If every caller already aborted while installing, do not leave
          // an error; the terrain is now installed and reusable on the next switch.
          this.installed.add(seed);
          finish();
        },
        (err) => {
          finish(
            new Error(
              `could not install the Arizona terrain: ${err instanceof Error ? err.message : String(err)}`,
            ),
          );
        },
      );
    };

    worker.onerror = (ev) => {
      const detail = (ev as { message?: string })?.message || 'worker failed';
      finish(new Error(`could not build the Arizona terrain: ${detail}`));
    };

    worker.onmessageerror = () => {
      finish(new Error('could not decode the Arizona terrain message from the worker'));
    };

    try {
      worker.postMessage({ id, kind: 'arizona_terrain', seed });
    } catch (err) {
      finish(
        new Error(
          `could not message the terrain worker: ${err instanceof Error ? err.message : String(err)}`,
        ),
      );
    }

    return entry;
  }
}

const defaultBuilder = new ArizonaTerrainBuilder();

/**
 * `OrbitView`'s `prepareEdit` hook for Showcase Demo 6: returns `undefined`
 * immediately for Papoose and for an Arizona seed already installed, or builds
 * the procedural Arizona terrain in a Web Worker before the edit reaches WASM.
 */
export function prepareArizonaEdit(
  sceneJson: string,
  signal: AbortSignal,
  builder: ArizonaTerrainBuilder = defaultBuilder,
): PreparedEdit | undefined {
  const seed = arizonaSeedOf(sceneJson);
  if (seed === undefined || builder.isReady(seed)) return undefined;
  return {
    key: `arizona:${seed}`,
    note: 'building the Arizona terrain',
    ready: builder.build(seed, signal),
  };
}
