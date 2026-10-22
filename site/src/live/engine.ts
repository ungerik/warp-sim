// What a figure needs from the renderer, as an interface so the figure's
// lifecycle is tested without a GPU (tests/unit/controller.test.ts). The
// default engine is the `web` crate's LiveView, compiled to WASM.

/** A scene rendering onto a canvas (the wasm `LiveView`). */
export interface LiveHandle {
  /**
   * Advances and draws one frame; the share of the image traced so far.
   * Throws when the GPU fails, or when the canvas gave no texture for about
   * a second of frames.
   */
  frame(): number;
  /** Whether every ray has been traced and the final image presented. */
  readonly done: boolean;
  /** Throws when the device was lost or reported an error. */
  check(): void;
  /** The adapter's name, backend and device type. */
  readonly adapter: string;
  /** Destroys the device (the device-lost drill). */
  loseDevice(): void;
  /** Releases the device and its resources. */
  free(): void;
}

export interface Engine {
  /** Whether the browser offers WebGPU at all. */
  available(): boolean;
  /** Loads the renderer ahead of `start`, while the scene file loads. */
  prepare?(): Promise<unknown>;
  /** Starts rendering `sceneJson` onto `canvas`; a scene it cannot render rejects with a `SceneError`. */
  start(canvas: HTMLCanvasElement, sceneJson: string): Promise<LiveHandle>;
  /** The renderer crashed: every later start rejects with a `RendererCrash`. */
  markCrashed?(): void;
}

/**
 * A scene that cannot be rendered: the file is missing, is not a scene
 * file, or the validator rejected it. `LiveView.start` throws the same name.
 */
export class SceneError extends Error {
  override name = 'SceneError';
}

/** Whether `err` is a scene's fault rather than the GPU's. */
export function isSceneError(err: unknown): boolean {
  return err instanceof Error && err.name === 'SceneError';
}

/**
 * The renderer's WASM instance trapped earlier on this page (a Rust panic):
 * its state is lost, and the browser keeps the module cached, so only a
 * reload brings the live render back.
 */
export class RendererCrash extends Error {
  override name = 'RendererCrash';
}

/** Whether `err` is a trapped WASM instance, now or earlier on the page. */
export function isCrash(err: unknown): boolean {
  return (
    err instanceof WebAssembly.RuntimeError ||
    (err instanceof Error && err.name === 'RendererCrash')
  );
}

/** The renderer (the WASM module) could not be downloaded or instantiated. */
export class RendererLoadError extends Error {
  override name = 'RendererLoadError';
}

/** Whether `err` is a failed download of the renderer. */
export function isLoadError(err: unknown): boolean {
  return err instanceof Error && err.name === 'RendererLoadError';
}

/**
 * Calls `onTrap` for every WASM trap (a Rust panic) that `target`, the
 * window, reports. A trap inside an async call such as `LiveView.start`
 * surfaces as an uncaught `RuntimeError` there, never as the call's
 * rejection, so without this the call would just never settle. Returns the
 * function that stops watching.
 */
export function watchTraps(
  target: EventTarget,
  onTrap: (err: WebAssembly.RuntimeError) => void,
): () => void {
  const listener = (event: Event) => {
    const err = (event as ErrorEvent).error ?? (event as PromiseRejectionEvent).reason;
    if (err instanceof WebAssembly.RuntimeError) onTrap(err);
  };
  target.addEventListener('error', listener);
  target.addEventListener('unhandledrejection', listener);
  return () => {
    target.removeEventListener('error', listener);
    target.removeEventListener('unhandledrejection', listener);
  };
}

/** Whether `navigator.gpu` exists: WebGPU is exposed (an adapter may still be refused). */
export function webgpuExposed(): boolean {
  return typeof navigator !== 'undefined' && 'gpu' in navigator && navigator.gpu != null;
}

let wasm: Promise<typeof import('../wasm/warp_sim.js')> | undefined;

/**
 * The WASM module, loaded and instantiated once; a failed load rejects with
 * a `RendererLoadError` and is tried again next time.
 */
function loadWasm(): Promise<typeof import('../wasm/warp_sim.js')> {
  if (!wasm) {
    wasm = import('../wasm/warp_sim.js')
      .then(async (module) => {
        await module.default();
        return module;
      })
      .catch((err: unknown) => {
        wasm = undefined;
        if (err instanceof WebAssembly.RuntimeError) throw err;
        throw new RendererLoadError(err instanceof Error ? err.message : String(err));
      });
  }
  return wasm;
}

let crashed = false;
/** The rejections of the starts still pending, for a trap to end them. */
const pending = new Set<(err: unknown) => void>();

/** The renderer crashed: every pending start rejects, every later one too. */
function crash(err: unknown): void {
  crashed = true;
  for (const reject of pending) reject(err);
  pending.clear();
}

if (typeof window !== 'undefined') watchTraps(window, crash);

/** The `web` crate's LiveView. */
export const wasmEngine: Engine = {
  available: webgpuExposed,
  prepare: loadWasm,
  markCrashed() {
    crash(new RendererCrash('the live renderer crashed'));
  },
  async start(canvas, sceneJson) {
    if (crashed) throw new RendererCrash('the live renderer crashed earlier on this page');
    const { LiveView } = await loadWasm();
    return new Promise((resolve, reject) => {
      pending.add(reject);
      LiveView.start(canvas, sceneJson)
        .then(resolve, reject)
        .finally(() => pending.delete(reject));
    });
  },
};
