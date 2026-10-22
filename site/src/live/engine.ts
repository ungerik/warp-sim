// What a figure needs from the renderer, as an interface so the figure's
// lifecycle is tested without a GPU (tests/unit/controller.test.ts). The
// default engine is the `web` crate's LiveView, compiled to WASM.

/** A scene rendering onto a canvas (the wasm `LiveView`). */
export interface LiveHandle {
  /** Advances and draws one frame; the share of the image traced so far. Throws when the GPU fails. */
  frame(): number;
  /** Whether every ray has been traced. */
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

/** Whether `navigator.gpu` exists: WebGPU is exposed (an adapter may still be refused). */
export function webgpuExposed(): boolean {
  return typeof navigator !== 'undefined' && 'gpu' in navigator && navigator.gpu != null;
}

let wasm: Promise<typeof import('../wasm/warp_sim.js')> | undefined;

/** The WASM module, loaded and instantiated once; a failed load is tried again next time. */
function loadWasm(): Promise<typeof import('../wasm/warp_sim.js')> {
  if (!wasm) {
    wasm = import('../wasm/warp_sim.js').then(async (module) => {
      await module.default();
      return module;
    });
    wasm.catch(() => {
      wasm = undefined;
    });
  }
  return wasm;
}

/** The `web` crate's LiveView. */
export const wasmEngine: Engine = {
  available: webgpuExposed,
  prepare: loadWasm,
  async start(canvas, sceneJson) {
    const { LiveView } = await loadWasm();
    return LiveView.start(canvas, sceneJson);
  },
};
