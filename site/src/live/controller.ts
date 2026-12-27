// The lifecycle of one figure, kept apart from React so every path is unit
// tested (tests/unit/controller.test.ts):
//
//   unsupported ◄── WebGPU absent: the poster stays, labelled, for good
//
//   poster ──visible──► starting ──LiveView.start──► live ──done──► done
//     │ ▲  (the slot free)  │                            │ ◄──update──┤
//     │ ├◄── stop: not visible, or under a quarter in view while ──────┤
//     │ │    another figure wants the slot ◄────────────────┴────────────┤
//     └─┘ visible while another figure holds the slot: waits in line
//     │                   │                            │              │
//     │                   │ start failed               │ frame failed │ check failed
//     │                   │ or timed out               │              │
//     │ retry             ▼                            ▼              ▼
//     └────────────────── failed (poster, label, Retry) ◄─────────────┘
//
// An interactive figure takes new revisions of its scene while live or
// done (`update`: the reader moved the camera), and goes back to live until
// the new revision is traced; one that arrives while starting is applied
// as soon as the view exists. A revision the renderer refuses keeps the one
// shown, with a notice. While the reader steers, the previews' size follows
// the GPU (budget.ts: as large as still arrives at the target rate the reader
// chose, 60 a second until then), and the size found carries over to the
// figure's next start, unless the GPU failed.
//
// A figure holds the page's live slot (one live canvas at a time) from
// `starting` until it leaves the viewport or fails, or, under a quarter in
// view (`fade`), until another figure wants it; a figure that comes into
// view meanwhile waits on its poster and starts once the slot is free, and
// one under a quarter in view leaves the line. While
// a figure holds no slot it has no GPU device (freeing a LiveView destroys
// its device). A done figure keeps its device to keep its
// canvas, and checks it once a second, so a device lost after the render
// still falls back to the poster. Each start draws on a canvas of its own,
// so a start that resolves after its figure moved on can only reach a
// canvas no longer on the page. A failure is the scene's (the file is
// missing or invalid), a crash (the WASM instance trapped: no Retry, the
// page must be reloaded), the renderer's download's, or the GPU's
// (everything else).
//
// A debug layer (`setDebugLayer`) colours the picture by its rays. The first
// one shown renders the scene again, as an edit does; another layer or
// opacity only draws the finished picture once more, which leaves the figure
// done. The choice carries over to the figure's next starts.
//
// `recordRay` promises the light ray of one pixel with every step it took,
// recorded beside the live loop, over a finished picture too, one after the
// other; a figure that stops, or `forgetRays`, rejects those still waiting.
//
// Every frame of the live loop also feeds the slow-GPU detector (slow.ts): a
// browser that draws WebGPU on the CPU, or a GPU whose frames of the full
// image's trace, timed once after a short warm-up, come under 4 a second, is
// too slow, and the snapshot says why (`slow`), so the figure can warn the
// reader at once instead of leaving them to wonder why the picture lags.

import {
  type Engine,
  isCrash,
  isLoadError,
  isSceneError,
  type LiveHandle,
  RendererCrash,
  RendererLoadError,
  type StartOptions,
} from './engine';
import { DEFAULT_TARGET, PreviewBudget } from './budget';
import type { DebugLayer } from './debug';
import type { RayLine } from './ray-view';
import type { LiveSlot } from './slot';
import { SlowGpu, type Slowness } from './slow';

export type FigureState = 'poster' | 'unsupported' | 'starting' | 'live' | 'done' | 'failed';

/**
 * Whose fault a failure is: the scene file's, a crashed renderer's, the
 * renderer's download's, or the GPU's.
 */
export type Failure = 'scene' | 'crash' | 'load' | 'gpu';

/** The two phases of a start, each with its own timeout. */
export type StartPhase = 'loading' | 'gpu';

export interface Snapshot {
  state: FigureState;
  /**
   * What a start waits for: the scene file, its assets and the renderer's
   * download ('loading'), then the GPU device and its shaders ('gpu').
   */
  startPhase?: StartPhase;
  /** Share of the image traced (0 to 1). */
  progress: number;
  /** Why the figure failed. */
  error?: string;
  failure?: Failure;
  /** The adapter of the live render. */
  adapter?: string;
  /** The revision id of the newest revision rendered live. */
  revision?: string;
  /**
   * Whether the canvas shows a reduced-resolution preview whose full image
   * has not started (false once the full image traces over it).
   */
  previewing?: boolean;
  /**
   * Whether the view is changing: from an edit, or a preview-first start,
   * until its full image starts (the source line says so before the preview
   * is whole).
   */
  changing?: boolean;
  /** Why the last update was refused (the revision shown stays). */
  notice?: string;
  /** How the live loop ran over the last second (the FPS readout). */
  stats?: FrameStats;
  /**
   * Why the GPU is too slow for this figure, once it is (slow.ts): it stays
   * for the figure, over its later starts.
   */
  slow?: Slowness;
  /** The live canvas's image size and its preview's (0 without one), in pixels. */
  sizes?: { width: number; height: number; previewWidth: number; previewHeight: number };
}

/** The live loop over the last second. */
export interface FrameStats {
  /**
   * The page's animation frames per second (the readout's screen rate): the
   * display's refresh while the page keeps up, whatever the target.
   */
  pageFps: number;
  /** The longest time between two of them, in milliseconds. */
  longestFrameMs: number;
  /** New pictures per second: previews put on the canvas and full images traced. */
  picturesPerSecond: number;
}

/** The window the frame statistics are measured over, in milliseconds. */
export const STATS_WINDOW_MS = 1000;

/**
 * How often the frame statistics reach the snapshot, in milliseconds: the
 * readout needs no more, and a snapshot every frame re-renders the figure
 * every frame while the reader drags.
 */
export const STATS_PUBLISH_MS = 250;

/** How often the page was hidden: the frame loop stops meanwhile (requestAnimationFrame does not run). */
let pageHides = 0;
if (typeof document !== 'undefined') {
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') pageHides += 1;
  });
}

/** Frame and timer scheduling, injectable for tests. */
export interface Scheduler {
  /** Runs `callback` before the next repaint; returns a cancel function. */
  frame(callback: () => void): () => void;
  /** Runs `callback` every `ms` milliseconds; returns a cancel function. */
  every(ms: number, callback: () => void): () => void;
  /** Runs `callback` once, after `ms` milliseconds; returns a cancel function. */
  after(ms: number, callback: () => void): () => void;
  /** The time in milliseconds: the frame statistics, the preview budget, the rest before the full image. */
  now(): number;
}

export const browserScheduler: Scheduler = {
  frame(callback) {
    const id = requestAnimationFrame(callback);
    return () => cancelAnimationFrame(id);
  },
  every(ms, callback) {
    const id = setInterval(callback, ms);
    return () => clearInterval(id);
  },
  after(ms, callback) {
    const id = setTimeout(callback, ms);
    return () => clearTimeout(id);
  },
  now: () => performance.now(),
};

/** How often a finished figure checks its device. */
export const CHECK_INTERVAL_MS = 1000;

/**
 * How long each phase of a start may take, the scene file and the renderer
 * loading, then the GPU starting (adapter, device, pipelines, a slow shader
 * compiler included), before the figure gives up: a download or an adapter
 * request that never settles would otherwise leave it starting, with no
 * Retry.
 */
export const START_TIMEOUT_MS = 60_000;

export interface ControllerOptions {
  id: string;
  engine: Engine;
  slot: LiveSlot;
  /**
   * The scene file's text. `renderer` is the engine loading
   * (`Engine.prepare`): a scene placed with the engine's helpers (its
   * `staticPoint`) waits for it.
   */
  loadScene: (renderer?: Promise<unknown>) => Promise<string>;
  /** The element each start puts a fresh live canvas in (mounted before the figure becomes visible). */
  frame: () => HTMLElement | null;
  /** How each start starts the renderer (an interactive view). */
  startOptions?: () => StartOptions;
  scheduler?: Scheduler;
  onChange: (snapshot: Snapshot) => void;
}

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** The image and preview sizes `handle` renders now. */
function sizesOf(handle: LiveHandle): NonNullable<Snapshot['sizes']> {
  return {
    width: handle.width,
    height: handle.height,
    previewWidth: handle.previewWidth,
    previewHeight: handle.previewHeight,
  };
}


export class FigureController {
  private snapshot: Snapshot;
  private visible = false;
  /**
   * In view, but under the share that makes a figure go live: a holder keeps
   * the slot only while nobody wants it, and a figure waiting for the slot
   * leaves the line.
   */
  private faded = false;
  private handle: LiveHandle | undefined;
  private cancel: (() => void) | undefined;
  /** Cancels the frame that shows a finished picture once more. */
  private cancelRedraw: (() => void) | undefined;
  /** Cancels the frame that asks for the next recorded ray. */
  private cancelRays: (() => void) | undefined;
  /** Who waits for a recorded ray, in the order asked. */
  private rays: { resolve: (ray: RayLine) => void; reject: (err: unknown) => void }[] = [];
  private cancelTimeout: (() => void) | undefined;
  /** Gives the current run's start up (the engine stops counting it). */
  private abandon: (() => void) | undefined;
  /** The current run's canvas. */
  private canvas: HTMLCanvasElement | undefined;
  /** The newest update that arrived while starting. */
  private pending: string | undefined;
  /** The live loop's frames over the last STATS_WINDOW_MS: time and pictures completed. */
  private samples: { time: number; pictures: number }[] = [];
  /** The page's hides the samples have seen. */
  private hides = pageHides;
  /** When the statistics last reached the snapshot. */
  private statsAt = -Infinity;
  /** How large the previews are while the reader steers (an interactive view). */
  private budget: PreviewBudget | undefined;
  /** New previews per second the budget aims for. */
  private target: number = DEFAULT_TARGET;
  /** The debug layer over the picture, and how far it covers it. */
  private debug: { layer: DebugLayer; opacity: number } = { layer: 'picture', opacity: 1 };
  /** Whether the GPU is too slow for the figure. */
  private readonly slow = new SlowGpu();
  /** Bumped by every stop, so a start that resolves late knows it is stale. */
  private run = 0;
  private readonly scheduler: Scheduler;

  constructor(private readonly options: ControllerOptions) {
    this.scheduler = options.scheduler ?? browserScheduler;
    this.snapshot = {
      state: options.engine.available() ? 'poster' : 'unsupported',
      progress: 0,
    };
  }

  get current(): Snapshot {
    return this.snapshot;
  }

  private set(change: Partial<Snapshot>): void {
    this.snapshot = { ...this.snapshot, ...change };
    this.options.onChange(this.snapshot);
  }

  /** The figure entered or left the viewport. */
  setVisible(visible: boolean): void {
    this.visible = visible;
    this.faded = false;
    const { slot, id } = this.options;
    // Out of view, a figure waiting for the slot no longer wants it; back
    // in view, a holder keeps it.
    if (visible) slot.fade(id, false);
    else slot.cancel(id);
    const { state } = this.snapshot;
    if (visible && state === 'poster') {
      void this.start();
    } else if (!visible && (state === 'starting' || state === 'live' || state === 'done')) {
      this.stop();
    }
  }

  /**
   * The figure is in view, but under the share that makes it go live: it
   * keeps its slot (small scrolls never rebuild the device) unless another
   * figure wants it. A figure waiting for the slot leaves the line, and
   * starts only once it is back at a quarter or more in view
   * (setVisible(true)).
   */
  fade(): void {
    this.faded = true;
    const { slot, id } = this.options;
    if (slot.holderId === id) slot.fade(id, true);
    else slot.cancel(id);
  }

  /**
   * After a failure: back to the poster, and live again if in view, under a
   * quarter included (it then holds the slot as faded, from whichever side
   * the reader scrolled). A crash is not retried.
   */
  retry(): void {
    if (this.snapshot.state !== 'failed' || this.snapshot.failure === 'crash') return;
    this.set({ state: 'poster', error: undefined, failure: undefined, progress: 0 });
    if (this.visible || this.faded) void this.start();
  }

  /**
   * Aims the previews at `picturesPerSecond` new pictures a second while the
   * reader steers, from now on and in later starts.
   */
  setPreviewTarget(picturesPerSecond: number): void {
    this.target = picturesPerSecond;
    this.budget?.setTarget(picturesPerSecond);
  }

  /**
   * Colours the picture by its rays, covering it by `opacity` (0 to 1), from
   * now on and in later starts; the layer `picture` shows the picture alone.
   */
  setDebugLayer(layer: DebugLayer, opacity: number): void {
    this.debug = { layer, opacity };
    const { state } = this.snapshot;
    if (state !== 'live' && state !== 'done') return;
    try {
      const again = this.handle?.setDebugLayer?.(layer, opacity) ?? false;
      // A live figure's next frame shows it anyway.
      if (state === 'live') return;
      if (again) this.resume({});
      else if (this.handle && !this.handle.done) this.redraw(this.run);
    } catch (err) {
      this.fail(err);
    }
  }

  /**
   * The light ray of the pixel at (u, v), shares of the picture's width and
   * height, with every step it took: a few frames from now. Rejects when the
   * figure is not live, or stops first.
   */
  recordRay(u: number, v: number): Promise<RayLine> {
    const { state } = this.snapshot;
    const handle = this.handle;
    if ((state !== 'live' && state !== 'done') || !handle?.recordRay) {
      return Promise.reject(new Error('the picture is not live'));
    }
    try {
      handle.recordRay(u, v);
    } catch (err) {
      this.rayFailed(err);
      return Promise.reject(err);
    }
    return new Promise((resolve, reject) => {
      this.rays.push({ resolve, reject });
      if (!this.cancelRays) this.nextRay(this.run);
    });
  }

  /** Forgets the rays not recorded yet: each rejects. */
  forgetRays(): void {
    this.cancelRays?.();
    this.cancelRays = undefined;
    if (this.rays.length === 0) return;
    for (const { reject } of this.rays.splice(0)) reject(new Error('no longer wanted'));
    try {
      this.handle?.cancelRays?.();
    } catch (err) {
      this.rayFailed(err);
    }
  }

  private nextRay(run: number): void {
    this.cancelRays = this.scheduler.frame(() => {
      this.cancelRays = undefined;
      if (this.run !== run) return;
      try {
        const json = this.handle?.takeRay?.();
        const ray = json === undefined ? undefined : (JSON.parse(json) as RayLine);
        if (ray) this.rays.shift()?.resolve(ray);
      } catch (err) {
        this.rays.shift()?.reject(err);
        this.rayFailed(err);
      }
      if (this.run === run && this.rays.length > 0) this.nextRay(run);
    });
  }

  /** A ray that cannot be recorded leaves the picture alone, unless the renderer or its device is gone. */
  private rayFailed(err: unknown): void {
    try {
      if (isCrash(err)) throw err;
      this.handle?.check();
    } catch (gone) {
      this.fail(gone);
    }
  }

  /** Draws a finished picture again, without going back to live. */
  private redraw(run: number): void {
    this.cancelRedraw?.();
    this.cancelRedraw = this.scheduler.frame(() => {
      this.cancelRedraw = undefined;
      if (this.run !== run || !this.handle || this.snapshot.state !== 'done') return;
      try {
        this.handle.frame(this.scheduler.now());
        // The canvas gave no texture: the next frame tries again.
        if (!this.handle.done) this.redraw(run);
      } catch (err) {
        this.fail(err);
      }
    });
  }

  /**
   * The ground's height at (x, y) as the live view draws it, NaN before the
   * figure is live or for a scene without ground.
   */
  terrainHeight(x: number, y: number): number {
    try {
      return this.handle?.terrainHeight?.(x, y) ?? Number.NaN;
    } catch {
      return Number.NaN;
    }
  }

  /**
   * Where a camera at `point` stands once out of a warp bubble's flow past
   * 0.9 of light's speed, along `direction` (the engine's `staticPoint`);
   * undefined until the renderer has loaded. A start asks it before its
   * view exists.
   */
  staticPoint(
    bubbles: readonly number[],
    point: [number, number, number],
    direction: [number, number, number],
  ): [number, number, number] | undefined {
    try {
      const out = this.options.engine.staticPoint?.(Float64Array.from(bubbles), ...point, ...direction);
      return out && out.length === 3 ? [out[0], out[1], out[2]] : undefined;
    } catch {
      return undefined;
    }
  }

  /** Destroys the live render's device (the device-lost drill). */
  loseDevice(): void {
    this.handle?.loseDevice();
  }

  /**
   * A new revision of the scene: rendered at once while live or done,
   * applied once the view exists while starting, and otherwise left to the
   * next start (whose `loadScene` gives the current scene anyway).
   */
  update(sceneJson: string): void {
    const { state } = this.snapshot;
    if (state === 'starting') {
      this.pending = sceneJson;
    } else if (state === 'live' || state === 'done') {
      this.apply(sceneJson);
    }
  }

  private apply(sceneJson: string): void {
    const handle = this.handle;
    if (!handle) return;
    try {
      const revision = handle.update(sceneJson);
      this.resume({ revision, notice: undefined });
    } catch (err) {
      if (isSceneError(err)) this.set({ notice: message(err) });
      else this.fail(err);
    }
  }

  /** The view renders again, for a new revision or a debug layer: live until it is done. */
  private resume(change: Partial<Snapshot>): void {
    if (!this.handle) return;
    const { previewing, changing } = this.handle;
    const wasDone = this.snapshot.state === 'done';
    this.set({
      ...change,
      state: 'live',
      progress: 0,
      previewing,
      changing,
      // The idle time is no frame: the statistics start again.
      ...(wasDone ? { stats: undefined } : {}),
    });
    if (wasDone) {
      // From the device checks back to the frame loop.
      this.cancel?.();
      this.samples = [];
      this.statsAt = -Infinity;
      this.slow.pause();
      this.loop(this.run);
    }
  }

  /**
   * The figure is gone. Its snapshot goes back to the poster without a
   * change notification, so a remounted figure can go live again.
   */
  dispose(): void {
    this.visible = false;
    this.end();
    const { state } = this.snapshot;
    if (state === 'starting' || state === 'live' || state === 'done') {
      this.snapshot = { ...this.snapshot, state: 'poster', progress: 0 };
    }
  }

  private async start(): Promise<void> {
    const { slot, id, engine } = this.options;
    // A figure in view keeps the slot: this one waits on its poster until
    // the slot is free, then starts if it is still in view.
    const free = slot.acquire(
      id,
      () => {
        if (this.visible && !this.faded && this.snapshot.state === 'poster') void this.start();
      },
      // Mostly scrolled past, and another figure wants the slot.
      () => {
        const { state } = this.snapshot;
        if (state === 'starting' || state === 'live' || state === 'done') this.stop();
      },
    );
    if (!free) {
      // Under a quarter in view (a Retry), a figure does not wait for a slot
      // it would not use: it starts once a quarter of it is in view.
      if (this.faded) slot.cancel(id);
      return;
    }
    // A start under a quarter in view (a Retry) holds the slot as faded.
    if (this.faded) slot.fade(id, true);
    const run = ++this.run;
    this.set({
      state: 'starting',
      startPhase: 'loading',
      progress: 0,
      error: undefined,
      failure: undefined,
      notice: undefined,
    });
    // Each phase has the whole START_TIMEOUT_MS: the downloads, then the GPU.
    const arm = (timedOut: () => Error) => {
      this.cancelTimeout?.();
      this.cancelTimeout = this.scheduler.after(START_TIMEOUT_MS, () => {
        if (this.run === run) this.fail(timedOut());
      });
    };
    const s = START_TIMEOUT_MS / 1000;
    arm(() => new RendererLoadError(`the scene and the renderer did not load within ${s} s`));
    let handle: LiveHandle;
    /** Whether this start is a view the reader steers, with a preview budget. */
    let interactive = false;
    try {
      // The renderer loads while the scene file does; a scene placed with
      // the renderer's helpers waits for it.
      const renderer = engine.prepare?.();
      const [scene] = await Promise.all([this.options.loadScene(renderer), renderer]);
      const frame = this.options.frame();
      if (!frame) throw new Error('the figure has no frame for its canvas');
      if (this.run !== run) return;
      const canvas = document.createElement('canvas');
      canvas.className = 'warp-canvas';
      canvas.setAttribute('aria-hidden', 'true');
      frame.append(canvas);
      this.canvas = canvas;
      this.set({ startPhase: 'gpu' });
      arm(() => new Error(`the GPU did not start within ${s} s`));
      const abort = new AbortController();
      this.abandon = () => abort.abort(new Error('the figure gave its start up'));
      const options = this.options.startOptions?.();
      interactive = options?.interactive ?? false;
      // An interactive view starts at the size learned before.
      const learned = interactive && this.budget ? { previewPixels: this.budget.pixels } : {};
      handle = await engine.start(canvas, scene, abort.signal, options && { ...options, ...learned });
    } catch (err) {
      if (this.run === run) this.fail(err);
      return;
    }
    if (this.run !== run) {
      this.free(handle);
      return;
    }
    // Only now: a stale start must not clear the next run's.
    this.abandon = undefined;
    this.cancelTimeout?.();
    this.cancelTimeout = undefined;
    this.handle = handle;
    this.samples = [];
    this.statsAt = -Infinity;
    this.slow.pause();
    // Calls into the renderer, which can throw (a trapped instance): the
    // figure fails instead of staying 'starting' with the slot.
    try {
      if (interactive) {
        // The largest preview is the image itself.
        const max = handle.width * handle.height;
        this.budget = new PreviewBudget(max, this.budget?.pixels, this.target);
        handle.setPreviewPixels(this.budget.pixels);
      }
      const { layer, opacity } = this.debug;
      if (layer !== 'picture') handle.setDebugLayer?.(layer, opacity);
      const slow = this.slow.adapter(handle.adapter);
      this.set({
        state: 'live',
        ...(slow ? { slow } : {}),
        adapter: handle.adapter,
        revision: handle.revision,
        previewing: handle.previewing,
        changing: handle.changing,
        stats: undefined,
        sizes: sizesOf(handle),
      });
    } catch (err) {
      this.fail(err);
      return;
    }
    this.loop(run);
    const pending = this.pending;
    this.pending = undefined;
    if (pending !== undefined) this.apply(pending);
  }

  private loop(run: number): void {
    this.cancel = this.scheduler.frame(() => {
      if (this.run !== run || !this.handle) return;
      if (this.options.engine.crashed?.()) {
        this.fail(new RendererCrash('the live renderer crashed on this page'));
        return;
      }
      try {
        // One time for the frame: the rest, the statistics and the budget.
        const time = this.scheduler.now();
        const progress = this.handle.frame(time);
        if (this.handle.done) {
          this.set({ state: 'done', progress: 1, previewing: false, changing: false });
          this.cancel = this.scheduler.every(CHECK_INTERVAL_MS, () => {
            if (this.options.engine.crashed?.()) {
              this.fail(new RendererCrash('the live renderer crashed on this page'));
              return;
            }
            try {
              this.handle?.check();
            } catch (err) {
              this.fail(err);
            }
          });
          return;
        }
        const pictures = this.handle.pictures;
        this.record(pictures, time);
        const { previewing, changing } = this.handle;
        // The probe times the frames that trace the full image.
        const slow = this.slow.frame(time, !previewing && !changing);
        const pixels = this.budget?.frame(
          time,
          pictures,
          this.handle.stalls,
          previewing,
          this.handle.edits,
        );
        if (pixels !== undefined) this.handle.setPreviewPixels(pixels);
        const statsDue = time - this.statsAt >= STATS_PUBLISH_MS;
        // A new snapshot only when something shown changed.
        if (
          slow ||
          statsDue ||
          Math.abs(progress - this.snapshot.progress) >= 0.001 ||
          previewing !== this.snapshot.previewing ||
          changing !== this.snapshot.changing
        ) {
          this.set({
            progress,
            previewing,
            changing,
            ...(slow ? { slow } : {}),
            // The preview's size follows the budget.
            ...(statsDue ? { stats: this.frameStats(pictures, time), sizes: sizesOf(this.handle) } : {}),
          });
          if (statsDue) this.statsAt = time;
        }
        this.loop(run);
      } catch (err) {
        this.fail(err);
      }
    });
  }

  /** Records a frame at `time`, keeping the last STATS_WINDOW_MS. */
  private record(pictures: number, time: number): void {
    // The time the page was hidden (a hidden tab, a locked phone) is no
    // frame it drew: the statistics start again after it. A frame that
    // froze the page is one, however long.
    if (this.hides !== pageHides) {
      this.hides = pageHides;
      this.samples = [];
      this.slow.pause();
    }
    this.samples.push({ time, pictures });
    while (this.samples.length > 2 && time - this.samples[0].time > STATS_WINDOW_MS) {
      this.samples.shift();
    }
  }

  /** The statistics of the frames recorded, the last at `time` with `pictures` drawn. */
  private frameStats(pictures: number, time: number): FrameStats {
    const first = this.samples[0];
    const span = time - first.time;
    let longestFrameMs = 0;
    for (let i = 1; i < this.samples.length; i++) {
      longestFrameMs = Math.max(longestFrameMs, this.samples[i].time - this.samples[i - 1].time);
    }
    const perSecond = (n: number) => (span > 0 ? (1000 * n) / span : 0);
    return {
      pageFps: perSecond(this.samples.length - 1),
      longestFrameMs,
      picturesPerSecond: perSecond(pictures - first.pictures),
    };
  }

  /** Releases the device, the canvas and the slot, even when freeing the device throws. */
  private end(): void {
    this.run += 1;
    this.cancel?.();
    this.cancel = undefined;
    this.cancelRedraw?.();
    this.cancelRedraw = undefined;
    this.cancelRays?.();
    this.cancelRays = undefined;
    for (const { reject } of this.rays.splice(0)) reject(new Error('the figure stopped'));
    this.cancelTimeout?.();
    this.cancelTimeout = undefined;
    this.abandon?.();
    this.abandon = undefined;
    this.pending = undefined;
    this.canvas?.remove();
    this.canvas = undefined;
    const handle = this.handle;
    this.handle = undefined;
    this.options.slot.cancel(this.options.id);
    this.options.slot.release(this.options.id);
    this.free(handle);
  }

  /**
   * Frees `handle`. A WASM instance that trapped cannot be freed and is let
   * go with the page; a trap while freeing marks the renderer crashed.
   */
  private free(handle: LiveHandle | undefined): void {
    try {
      handle?.free();
    } catch (err) {
      if (err instanceof WebAssembly.RuntimeError) this.options.engine.markCrashed?.();
    }
  }

  /** Back to the poster, ready to go live again. */
  private stop(): void {
    this.end();
    this.set({ state: 'poster', progress: 0, notice: undefined });
  }

  private fail(err: unknown): void {
    this.end();
    // Once the renderer crashed, whatever fails next is the crash's doing.
    const failure: Failure =
      isCrash(err) || this.options.engine.crashed?.()
        ? 'crash'
        : isSceneError(err)
          ? 'scene'
          : isLoadError(err)
            ? 'load'
            : 'gpu';
    if (failure === 'crash') this.options.engine.markCrashed?.();
    // A size learned on a GPU that then failed (out of memory, a lost
    // device) is not one to start again with.
    if (failure === 'gpu') this.budget = undefined;
    this.set({ state: 'failed', progress: 0, error: message(err), failure, notice: undefined });
  }
}
