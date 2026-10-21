// The lifecycle of one figure, kept apart from React so every path is unit
// tested (tests/unit/controller.test.ts):
//
//   unsupported ◄── WebGPU absent: the poster stays, labelled, for good
//
//   poster ──visible──► starting ──LiveView.start──► live ──done──► done
//     ▲                   │                            │              │
//     │   not visible,    │ start failed               │ frame failed │ check failed
//     │   or slot taken   ▼                            ▼              ▼
//     └────────────────── failed (poster, label, Retry) ◄─────────────┘
//            retry
//
// A figure holds the page's live slot (one live canvas at a time) from
// `starting` until it leaves the viewport, the slot is taken by another
// figure, or it fails; while it holds none it has no GPU device. A done
// figure keeps its device to keep its canvas, and checks it once a second,
// so a device lost after the render still falls back to the poster.

import type { Engine, LiveHandle } from './engine';
import type { LiveSlot } from './slot';

export type FigureState = 'poster' | 'unsupported' | 'starting' | 'live' | 'done' | 'failed';

export interface Snapshot {
  state: FigureState;
  /** Share of the image traced (0 to 1). */
  progress: number;
  /** Why the figure failed. */
  error?: string;
  /** The adapter of the live render. */
  adapter?: string;
  /** The GPU step tolerance of the live render. */
  tolerance?: number;
}

/** Frame and timer scheduling, injectable for tests. */
export interface Scheduler {
  /** Runs `callback` before the next repaint; returns a cancel function. */
  frame(callback: () => void): () => void;
  /** Runs `callback` every `ms` milliseconds; returns a cancel function. */
  every(ms: number, callback: () => void): () => void;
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
};

/** How often a finished figure checks its device. */
export const CHECK_INTERVAL_MS = 1000;

export interface ControllerOptions {
  id: string;
  engine: Engine;
  slot: LiveSlot;
  /** The scene file's text. */
  loadScene: () => Promise<string>;
  /** The figure's canvas (mounted before the figure becomes visible). */
  canvas: () => HTMLCanvasElement | null;
  scheduler?: Scheduler;
  onChange: (snapshot: Snapshot) => void;
}

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export class FigureController {
  private snapshot: Snapshot;
  private visible = false;
  private handle: LiveHandle | undefined;
  private cancel: (() => void) | undefined;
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
    const { state } = this.snapshot;
    if (visible && state === 'poster') {
      void this.start();
    } else if (!visible && (state === 'starting' || state === 'live' || state === 'done')) {
      this.stop();
    }
  }

  /** After a failure: back to the poster, and live again if visible. */
  retry(): void {
    if (this.snapshot.state !== 'failed') return;
    this.set({ state: 'poster', error: undefined, progress: 0 });
    if (this.visible) void this.start();
  }

  /** Destroys the live render's device (the device-lost drill). */
  loseDevice(): void {
    this.handle?.loseDevice();
  }

  /** The figure is gone. */
  dispose(): void {
    this.visible = false;
    this.end();
  }

  private async start(): Promise<void> {
    const run = ++this.run;
    const { slot, id, engine } = this.options;
    slot.acquire(id, () => {
      // Another figure took the slot.
      if (this.run === run) this.stop();
    });
    this.set({ state: 'starting', progress: 0, error: undefined });
    let handle: LiveHandle;
    try {
      const scene = await this.options.loadScene();
      const canvas = this.options.canvas();
      if (!canvas) throw new Error('the figure has no canvas');
      if (this.run !== run) return;
      handle = await engine.start(canvas, scene);
    } catch (err) {
      if (this.run === run) this.fail(err);
      return;
    }
    if (this.run !== run) {
      handle.free();
      return;
    }
    this.handle = handle;
    this.set({ state: 'live', adapter: handle.adapter, tolerance: handle.tolerance });
    this.loop(run);
  }

  private loop(run: number): void {
    this.cancel = this.scheduler.frame(() => {
      if (this.run !== run || !this.handle) return;
      try {
        const progress = this.handle.frame();
        if (this.handle.done) {
          this.set({ state: 'done', progress: 1 });
          this.cancel = this.scheduler.every(CHECK_INTERVAL_MS, () => {
            try {
              this.handle?.check();
            } catch (err) {
              this.fail(err);
            }
          });
          return;
        }
        this.set({ progress });
        this.loop(run);
      } catch (err) {
        this.fail(err);
      }
    });
  }

  /** Releases the device and the slot. */
  private end(): void {
    this.run += 1;
    this.cancel?.();
    this.cancel = undefined;
    this.handle?.free();
    this.handle = undefined;
    this.options.slot.release(this.options.id);
  }

  /** Back to the poster, ready to go live again. */
  private stop(): void {
    this.end();
    this.set({ state: 'poster', progress: 0 });
  }

  private fail(err: unknown): void {
    this.end();
    this.set({ state: 'failed', progress: 0, error: message(err) });
  }
}
