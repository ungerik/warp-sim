// A fake engine and a manual scheduler for the figure's lifecycle tests.

import type { Scheduler } from '../../src/live/controller';
import type { Engine, LiveHandle } from '../../src/live/engine';

export class FakeHandle implements LiveHandle {
  frames = 0;
  freed = false;
  lost = false;
  constructor(
    /** Frames until done. */
    private readonly length = 3,
  ) {}
  frame(): number {
    if (this.lost) throw new Error('GPU device: device lost (Destroyed)');
    this.frames += 1;
    return Math.min(1, this.frames / this.length);
  }
  get done(): boolean {
    return this.frames >= this.length;
  }
  check(): void {
    if (this.lost) throw new Error('GPU device: device lost (Destroyed)');
  }
  readonly adapter = 'Fake GPU (WebGPU, IntegratedGpu)';
  readonly tolerance = 1e-6;
  loseDevice(): void {
    this.lost = true;
  }
  free(): void {
    this.freed = true;
  }
}

export class FakeEngine implements Engine {
  handles: FakeHandle[] = [];
  starts = 0;
  /** The next start's outcome: a handle, or an error to throw. */
  failNext: Error | undefined;
  /** Holds starts until `resolve()`. */
  private pending: (() => void)[] = [];
  hold = false;
  constructor(private readonly gpu = true) {}
  available(): boolean {
    return this.gpu;
  }
  async start(): Promise<LiveHandle> {
    this.starts += 1;
    if (this.hold) await new Promise<void>((resolve) => this.pending.push(resolve));
    const err = this.failNext;
    this.failNext = undefined;
    if (err) throw err;
    const handle = new FakeHandle();
    this.handles.push(handle);
    return handle;
  }
  resolve(): void {
    this.pending.splice(0).forEach((r) => r());
  }
}

/** Runs frames and intervals only when the test says so. */
export class ManualScheduler implements Scheduler {
  private frames: (() => void)[] = [];
  private intervals = new Set<() => void>();
  frame(callback: () => void): () => void {
    this.frames.push(callback);
    return () => {
      this.frames = this.frames.filter((c) => c !== callback);
    };
  }
  every(_ms: number, callback: () => void): () => void {
    this.intervals.add(callback);
    return () => this.intervals.delete(callback);
  }
  /** Runs the frames queued now (not those they queue). */
  tick(): void {
    this.frames.splice(0).forEach((c) => c());
  }
  /** Runs every interval once. */
  elapse(): void {
    [...this.intervals].forEach((c) => c());
  }
  get pendingFrames(): number {
    return this.frames.length;
  }
  get pendingIntervals(): number {
    return this.intervals.size;
  }
}

/** Lets pending promise callbacks run. */
export const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));
