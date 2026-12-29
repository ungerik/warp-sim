// What a figure needs from the renderer, as an interface so the figure's
// lifecycle is tested without a GPU (tests/unit/controller.test.ts). The
// default engine is the `web` crate's LiveView, compiled to WASM.

import type { DebugLayer } from './debug';

/** A scene rendering onto a canvas (the wasm `LiveView`). */
export interface LiveHandle {
  /**
   * Advances and draws one frame at `now` (milliseconds, the clock the rest
   * before the full image is timed with); the share of the newest revision
   * traced at full resolution (0 while an interactive view shows its
   * preview). Throws when the GPU fails, when the canvas gave no texture
   * for about a second of frames, or when `now` is not a finite number.
   */
  frame(now: number): number;
  /**
   * Whether the newest revision has been traced and its complete image
   * presented; false again after `update()`.
   */
  readonly done: boolean;
  /** Throws when the device was lost or reported an error. */
  check(): void;
  /** The adapter's name, backend and device type. */
  readonly adapter: string;
  /** Destroys the device (the device-lost drill). */
  loseDevice(): void;
  /** Releases the device and its resources. */
  free(): void;
  /**
   * Renders a new revision of the scene: for an interactive view previewed,
   * then traced at full resolution once the edits stop. Returns its
   * revision id; a scene it cannot render throws a `SceneError` and the
   * revision shown stays.
   */
  update(sceneJson: string): string;
  /** The revision id of the newest revision. */
  readonly revision: string;
  /**
   * Whether the canvas shows a reduced-resolution preview whose full image
   * has not started (false once the full image traces over it).
   */
  readonly previewing: boolean;
  /**
   * Whether the view is changing: from an edit, or a preview-first start,
   * until its full image starts, the old picture staying until the preview
   * is whole.
   */
  readonly changing: boolean;
  /** Pictures completed so far: previews put on the canvas and full images traced. */
  readonly pictures: number;
  /**
   * Frames so far in which the newest edit waited because every preview
   * session was still tracing (0 without a preview tier).
   */
  readonly stalls: number;
  /** Revisions taken so far after the first (`update` calls that were not refused). */
  readonly edits: number;
  /** The most pixels the previews of later edits hold (an interactive view). */
  setPreviewPixels(pixels: number): void;
  /**
   * Colours the picture by its rays (`debug.ts`), covering it by `opacity`
   * (0 to 1). True when the scene is rendered again for it, as an edit is:
   * the rays' numbers are kept only while a layer is shown. Otherwise the
   * next `frame()` shows it, and the view is not `done` until then.
   */
  setDebugLayer?(layer: DebugLayer, opacity: number): boolean;
  /**
   * Records the light ray of the pixel at (u, v) of the picture on the
   * canvas, shares of its width and height from its top left: every step it
   * took. `takeRay` gives the rays in the order asked, as JSON (`RayLine` in
   * ray-view.ts), each a few frames later: call it once a frame until then.
   * `cancelRays` forgets those not taken yet. A handle has all three or none.
   */
  recordRay?(u: number, v: number): void;
  takeRay?(): string | undefined;
  cancelRays?(): void;
  /**
   * The ground's height at (x, y) in the newest scene with a desert
   * environment, as the GPU draws it (NaN without one): the walking camera
   * keeps its eye above it.
   */
  terrainHeight?(x: number, y: number): number;
  /** The full image's size, and the preview's shown (0 without one), in pixels. */
  readonly width: number;
  readonly height: number;
  readonly previewWidth: number;
  readonly previewHeight: number;
}

/** How a live render starts. */
export interface StartOptions {
  /** A view the reader steers: edits are previewed at reduced resolution. */
  interactive?: boolean;
  /** Preview the scene itself first (its poster shows another camera). */
  previewFirst?: boolean;
  /** The previews' pixel budget from the start (a size learned before). */
  previewPixels?: number;
  /**
   * The height assets the scene names, by their BLAKE3 hash (`fetchAssets`):
   * a scene with a desert environment renders on them. Only an interactive
   * start passes them on (`LiveView.startInteractive`); `LiveView.start`
   * takes none, so a measured site renders only in an interactive figure.
   */
  assets?: Map<string, Uint8Array>;
}

export interface Engine {
  /** Whether the browser offers WebGPU at all. */
  available(): boolean;
  /** Loads the renderer ahead of `start`, while the scene file loads. */
  prepare?(): Promise<unknown>;
  /**
   * Where a camera at (x, y, z) stands once out of a warp bubble's flow
   * past 0.9 of light's local speed (`web::STATIC_MARGIN`), moving along
   * the unit vector (dx, dy, dz): the point itself when it is out already
   * (`web::static_point`). `bubbles` holds
   * eleven numbers per bubble: centre, radius, wall, speed, direction, clock
   * rate, shape. Undefined until `prepare` has loaded the renderer; no live view
   * is needed, so a figure that starts again moves its camera out first.
   */
  staticPoint?(
    bubbles: Float64Array,
    x: number,
    y: number,
    z: number,
    dx: number,
    dy: number,
    dz: number,
  ): Float64Array | undefined;
  /**
   * Starts rendering `sceneJson` onto `canvas`; a scene it cannot render
   * rejects with a `SceneError`. Aborting `signal` gives the start up: it
   * no longer counts as in flight, and a view it makes later is freed.
   */
  start(
    canvas: HTMLCanvasElement,
    sceneJson: string,
    signal?: AbortSignal,
    options?: StartOptions,
  ): Promise<LiveHandle>;
  /** The renderer crashed: every later start rejects with a `RendererCrash`. */
  markCrashed?(): void;
  /** Whether the renderer crashed on this page, by any figure's call. */
  crashed?(): boolean;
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

/** Whether a trap's stack names this site's WASM module (`warp_sim_bg…wasm`). */
export function ourTrap(err: WebAssembly.RuntimeError): boolean {
  return String(err.stack).includes('warp_sim');
}

/** Whether a trap's stack names a WASM module other than this site's. */
export function othersTrap(err: WebAssembly.RuntimeError): boolean {
  const modules = String(err.stack).match(/[^\s()@]+\.wasm\b/g) ?? [];
  return modules.some((url) => !url.includes('warp_sim'));
}

/**
 * The starts some figure still waits for, each with the rejection that ends
 * it: a trap ends them all; a figure that gives its start up (it stopped,
 * or timed out) takes it off, so a start that hangs for good does not
 * count as in flight for good.
 */
export class StartsInFlight {
  private readonly ends = new Set<(err: unknown) => void>();

  get size(): number {
    return this.ends.size;
  }

  /** Tracks a start until the returned function or `signal` takes it off. */
  add(end: (err: unknown) => void, signal?: AbortSignal): () => void {
    this.ends.add(end);
    const off = () => {
      this.ends.delete(end);
      signal?.removeEventListener('abort', abandon);
    };
    const abandon = () => {
      off();
      end(signal?.reason ?? new Error('the start was given up'));
    };
    signal?.addEventListener('abort', abandon, { once: true });
    if (signal?.aborted) abandon();
    return off;
  }

  /** Ends every start with `err`. */
  endAll(err: unknown): void {
    const ends = [...this.ends];
    this.ends.clear();
    for (const end of ends) end(err);
  }
}

/**
 * Calls `onTrap` for every WASM trap (a Rust panic) that `target`, the
 * window, reports. A trap inside an async call such as `LiveView.start`
 * surfaces as an uncaught `RuntimeError` there, never as the call's
 * rejection, so without this the call would just never settle. Whose trap
 * it is, the caller decides. Returns the function that stops watching.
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
/** The WASM module once `wasm` resolved, for its synchronous helpers. */
let loaded: typeof import('../wasm/warp_sim.js') | undefined;

/**
 * The WASM module, loaded and instantiated once; a failed load rejects with
 * a `RendererLoadError` and is tried again next time. Shared across the live
 * WebGPU engine, SpacetimeEditor, and the explainer's figures so concurrent callers
 * never race on `wasm-bindgen`'s `__wbg_init()`.
 */
export function loadWasm(): Promise<typeof import('../wasm/warp_sim.js')> {
  if (!wasm) {
    wasm = import('../wasm/warp_sim.js')
      .then(async (module) => {
        await module.default();
        loaded = module;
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
const pending = new StartsInFlight();

/** The renderer crashed: every pending start rejects, every later one too. */
function crash(err: unknown): void {
  crashed = true;
  pending.endAll(err);
}

/**
 * Whether a trap the window reports is the renderer's: a trap whose stack
 * names its module, or, while one of its starts is in flight (the only call
 * of it that can hang on a trap), one whose stack names no other module (a
 * host serving the WASM with the wrong type gets anonymous frames). Another
 * WASM module's trap on the host page is not.
 */
export function renderersTrap(err: WebAssembly.RuntimeError, startsInFlight: number): boolean {
  return ourTrap(err) || (startsInFlight > 0 && !othersTrap(err));
}

if (typeof window !== 'undefined') {
  watchTraps(window, (err) => {
    if (renderersTrap(err, pending.size)) crash(err);
  });
}

/** The `web` crate's LiveView. */
export const wasmEngine: Engine = {
  available: webgpuExposed,
  prepare: loadWasm,
  staticPoint: (bubbles, x, y, z, dx, dy, dz) =>
    loaded?.camera_static_point(bubbles, x, y, z, dx, dy, dz),
  markCrashed() {
    crash(new RendererCrash('the live renderer crashed'));
  },
  crashed: () => crashed,
  async start(canvas, sceneJson, signal, options) {
    const refuse = () => new RendererCrash('the live renderer crashed earlier on this page');
    if (crashed) throw refuse();
    const { LiveView } = await loadWasm();
    // A trap may have come while the module loaded.
    if (crashed) throw refuse();
    return new Promise((resolve, reject) => {
      let settled = false;
      const off = pending.add((err) => {
        settled = true;
        reject(err);
      }, signal);
      if (settled) return;
      let started: Promise<LiveHandle>;
      try {
        started = options?.interactive
          ? LiveView.startInteractive(
              canvas,
              sceneJson,
              options.previewFirst ?? false,
              options.previewPixels,
              options.assets,
            )
          : LiveView.start(canvas, sceneJson);
      } catch (err) {
        off();
        reject(err);
        return;
      }
      started.then(
        (view) => {
          off();
          if (!settled) {
            resolve(view);
            return;
          }
          // A start a crash ended, or its figure gave up, frees the view it
          // made after all, if the trapped instance still can.
          try {
            view.free();
          } catch {
            // Gone with the page.
          }
        },
        (err: unknown) => {
          off();
          reject(err);
        },
      );
    });
  },
};
