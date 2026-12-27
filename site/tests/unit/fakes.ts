// A fake engine and a manual scheduler for the figure's lifecycle tests.

import type { Scheduler } from '../../src/live/controller';
import {
  type Engine,
  type LiveHandle,
  RendererCrash,
  SceneError,
  type StartOptions,
} from '../../src/live/engine';

export class FakeHandle implements LiveHandle {
  frames = 0;
  freed = false;
  lost = false;
  /** frame() and free() throw, as calls into a WASM instance that trapped do. */
  trapped = false;
  /** The scenes update() took, in order. */
  updates: string[] = [];
  /** The next update() throws this. */
  updateError: Error | undefined;
  previewing = false;
  /** A view the reader steers (the start's interactive option): its edits make it changing. */
  interactive = false;
  /**
   * As LiveView, simplified: from an update of an interactive view, or a
   * preview-first interactive start, until startFull() (its full image
   * started) or done.
   */
  changing = false;
  revision = 'rev-0';
  pictures = 0;
  stalls = 0;
  /** Revisions taken after the first, as LiveView.edits counts them. */
  get edits(): number {
    return this.updates.length;
  }
  /** The ground's height, for a scene with one (LiveView.terrainHeight). */
  terrainHeight?: (x: number, y: number) => number;
  /** The preview budgets setPreviewPixels() was given, in order. */
  previewBudgets: number[] = [];
  /** The debug layers setDebugLayer() was given, in order. */
  debugLayers: [string, number][] = [];
  readonly width = 1280;
  readonly height = 720;
  readonly previewWidth = 320;
  readonly previewHeight = 180;
  constructor(
    /** Frames until done. */
    private readonly length = 3,
  ) {}
  setPreviewPixels(pixels: number): void {
    this.previewBudgets.push(pixels);
  }
  /** As LiveView: the first layer renders again, any other change waits for one frame. */
  setDebugLayer(layer: string, opacity: number): boolean {
    const again = layer !== 'picture' && (this.debugLayers.at(-1)?.[0] ?? 'picture') === 'picture';
    this.debugLayers.push([layer, opacity]);
    this.frames = again ? 0 : Math.min(this.frames, this.length - 1);
    if (again) this.changing = this.interactive;
    return again;
  }
  /** The pixels recordRay() was given, in order, and the lines takeRay() gives, one a call. */
  recorded: [number, number][] = [];
  lines: (string | Error | undefined)[] = [];
  recordRay(u: number, v: number): void {
    this.recorded.push([u, v]);
  }
  /** How often cancelRays() was called. */
  forgotten = 0;
  cancelRays(): void {
    this.forgotten += 1;
    this.lines = [];
  }
  takeRay(): string | undefined {
    const line = this.lines.shift();
    if (line instanceof Error) throw line;
    return line;
  }
  /** The refusal of update() for scenes it says so of, as the validator's. */
  refuses: (scene: string) => boolean = () => false;
  update(sceneJson: string): string {
    if (this.refuses(sceneJson)) throw new SceneError('camera.position: has no static observer');
    const err = this.updateError;
    this.updateError = undefined;
    if (err) throw err;
    this.updates.push(sceneJson);
    this.frames = 0;
    this.changing = this.interactive;
    this.revision = `rev-${this.updates.length}`;
    return this.revision;
  }
  /** The full image started over the preview: no longer changing, not yet done. */
  startFull(): void {
    this.changing = false;
  }
  frame(_now = 0): number {
    if (this.trapped) throw new WebAssembly.RuntimeError('unreachable');
    if (this.lost) throw new Error('GPU device: device lost (Destroyed)');
    this.frames += 1;
    if (this.done) this.changing = false;
    return Math.min(1, this.frames / this.length);
  }
  get done(): boolean {
    return this.frames >= this.length;
  }
  check(): void {
    if (this.lost) throw new Error('GPU device: device lost (Destroyed)');
  }
  get adapter(): string {
    return 'Fake GPU (WebGPU, IntegratedGpu)';
  }
  loseDevice(): void {
    this.lost = true;
  }
  free(): void {
    if (this.trapped) throw new Error('recursive use of an object detected');
    this.freed = true;
  }
}

export class FakeEngine implements Engine {
  handles: FakeHandle[] = [];
  starts = 0;
  /** The canvas, the abort signal, the scene and the options each start was given. */
  canvases: HTMLCanvasElement[] = [];
  signals: (AbortSignal | undefined)[] = [];
  scenes: string[] = [];
  options: (StartOptions | undefined)[] = [];
  isCrashed = false;
  /** The next start's outcome: a handle, or an error to throw. */
  failNext: Error | undefined;
  /** The handle the next start gives, instead of a new one. */
  next: FakeHandle | undefined;
  /** Calls of prepare(), the renderer's load ahead of start. */
  prepared = 0;
  /** Holds starts until `resolve()`: all of them, or the next `holdNext`. */
  private pending: (() => void)[] = [];
  hold = false;
  holdNext = 0;
  constructor(private readonly gpu = true) {}
  available(): boolean {
    return this.gpu;
  }
  async prepare(): Promise<void> {
    this.prepared += 1;
  }
  markCrashed(): void {
    this.isCrashed = true;
  }
  crashed(): boolean {
    return this.isCrashed;
  }
  async start(
    canvas: HTMLCanvasElement,
    scene = '',
    signal?: AbortSignal,
    options?: StartOptions,
  ): Promise<LiveHandle> {
    this.starts += 1;
    this.canvases.push(canvas);
    this.signals.push(signal);
    this.scenes.push(scene);
    this.options.push(options);
    if (this.isCrashed) throw new RendererCrash('the live renderer crashed earlier on this page');
    if (this.hold || this.holdNext > 0) {
      this.holdNext = Math.max(0, this.holdNext - 1);
      await new Promise<void>((resolve) => this.pending.push(resolve));
    }
    const err = this.failNext;
    this.failNext = undefined;
    if (err) throw err;
    const handle = this.next ?? new FakeHandle();
    this.next = undefined;
    handle.interactive = options?.interactive ?? false;
    if (handle.interactive && options?.previewFirst) handle.changing = true;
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
  /** The clock now() reads; each tick() advances it by `frameMs` first. */
  time = 0;
  frameMs = 1000 / 60;
  now(): number {
    return this.time;
  }
  private intervals = new Set<() => void>();
  private timeouts = new Set<() => void>();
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
  after(_ms: number, callback: () => void): () => void {
    this.timeouts.add(callback);
    return () => this.timeouts.delete(callback);
  }
  /** Advances the clock by a frame and runs the frames queued now (not those they queue). */
  tick(): void {
    this.time += this.frameMs;
    this.frames.splice(0).forEach((c) => c());
  }
  /** Runs every interval once. */
  elapse(): void {
    [...this.intervals].forEach((c) => c());
  }
  /** Runs every pending timeout, as if their time had come. */
  expire(): void {
    const due = [...this.timeouts];
    this.timeouts.clear();
    due.forEach((c) => c());
  }
  get pendingFrames(): number {
    return this.frames.length;
  }
  get pendingIntervals(): number {
    return this.intervals.size;
  }
  get pendingTimeouts(): number {
    return this.timeouts.size;
  }
}

/** Lets pending promise callbacks run. */
export const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));
