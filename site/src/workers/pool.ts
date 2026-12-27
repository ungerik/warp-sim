// Web Worker pool driving the WASM f64 oracle, Diff heatmap, and GR diagnostic
// endpoints with revision cancellation and automatic dead-worker reassignment.

import type {
  BoundsSliceOverlay,
  DiffTileDiagnostics,
  GeodesicsPayload,
  GrOverlayField,
  ModeAReport,
  OracleTileDiagnostics,
  SliceOverlay,
  SlicePlane,
} from '../components/diagnostics/types';
import type { Overview, SpaceTree } from '../live/rays';
import type { WorkerRequest, WorkerResponse } from './oracle.worker';

export interface WorkerLike {
  onmessage: ((ev: MessageEvent<WorkerResponse>) => void) | null;
  onerror: ((ev: ErrorEvent | { message?: string }) => void) | null;
  postMessage(message: WorkerRequest): void;
  terminate(): void;
}

export type WorkerFactory = () => WorkerLike;

export interface TileRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface OracleTileResult {
  diagnostics: OracleTileDiagnostics;
  rgba: Uint8Array;
  classes: Uint8Array;
  frequencyRatios: Float32Array;
}

export interface DiffTileResult {
  diagnostics: DiffTileDiagnostics;
  heatmapRgba: Uint8Array;
}

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;
type WorkerRequestBody = DistributiveOmit<WorkerRequest, 'id'>;

interface PendingTask {
  req: WorkerRequest;
  retriesLeft: number;
  signal?: AbortSignal;
  onAbort?: () => void;
  settled: boolean;
  resolve: (res: WorkerResponse) => void;
  reject: (err: Error) => void;
}

interface WorkerSlot {
  worker: WorkerLike;
  active: PendingTask | null;
}

/** Splits a width×height image into square tiles of at most `tileSize` px. */
export function splitTiles(width: number, height: number, tileSize = 48): TileRect[] {
  const step = Math.max(8, Math.floor(tileSize));
  const out: TileRect[] = [];
  for (let y = 0; y < height; y += step) {
    const h = Math.min(step, height - y);
    for (let x = 0; x < width; x += step) {
      const w = Math.min(step, width - x);
      out.push({ x, y, width: w, height: h });
    }
  }
  return out;
}

function defaultWorkerFactory(): WorkerLike {
  return new Worker(new URL('./oracle.worker.ts', import.meta.url), {
    type: 'module',
  }) as unknown as WorkerLike;
}

/**
 * Pool of WASM Web Workers with automatic dead-worker reassignment and
 * AbortSignal cancellation for superseded scene revisions.
 */
export class OracleWorkerPool {
  private readonly factory: WorkerFactory;
  private readonly maxWorkers: number;
  private readonly maxRetries: number;
  private readonly slots: WorkerSlot[] = [];
  private readonly queue: PendingTask[] = [];
  private nextId = 1;
  private disposed = false;
  public reassignedCount = 0;

  constructor(options?: {
    size?: number;
    maxRetries?: number;
    factory?: WorkerFactory;
  }) {
    const hw =
      typeof navigator !== 'undefined' && navigator.hardwareConcurrency
        ? navigator.hardwareConcurrency
        : 2;
    this.maxWorkers = Math.max(1, Math.min(4, options?.size ?? Math.min(4, hw)));
    this.maxRetries = options?.maxRetries ?? 2;
    this.factory = options?.factory ?? defaultWorkerFactory;
  }

  private ensureWorkers(): void {
    if (this.disposed) return;
    while (this.slots.length < this.maxWorkers) {
      this.slots.push(this.spawnSlot());
    }
  }

  private cleanupAbort(task: PendingTask): void {
    if (task.signal && task.onAbort) {
      task.signal.removeEventListener('abort', task.onAbort);
      task.onAbort = undefined;
    }
  }

  private settleResolve(task: PendingTask, res: WorkerResponse): void {
    if (task.settled) return;
    task.settled = true;
    this.cleanupAbort(task);
    task.resolve(res);
  }

  private settleReject(task: PendingTask, err: Error): void {
    if (task.settled) return;
    task.settled = true;
    this.cleanupAbort(task);
    task.reject(err);
  }

  private spawnSlot(): WorkerSlot {
    const worker = this.factory();
    const slot: WorkerSlot = { worker, active: null };
    worker.onmessage = (ev) => {
      const task = slot.active;
      if (!task || (ev.data && typeof ev.data.id === 'number' && ev.data.id !== task.req.id)) {
        return;
      }
      slot.active = null;
      if (task.signal?.aborted) {
        this.settleReject(task, new DOMException('Cancelled', 'AbortError'));
      } else {
        this.settleResolve(task, ev.data);
      }
      this.pump();
    };
    worker.onerror = (ev) => {
      const failed = slot.active;
      this.recycleSlot(slot);
      if (failed) {
        if (failed.settled || failed.signal?.aborted) {
          this.settleReject(failed, new DOMException('Cancelled', 'AbortError'));
        } else if (failed.retriesLeft > 0 && !this.disposed) {
          failed.retriesLeft -= 1;
          this.reassignedCount += 1;
          this.queue.unshift(failed);
        } else {
          const msg = (ev as { message?: string })?.message || 'worker crashed';
          this.settleReject(failed, new Error(`Oracle worker failed: ${msg}`));
        }
      }
      this.pump();
    };
    return slot;
  }

  /**
   * Terminates `slot`'s worker and puts a fresh one in its place. A WASM
   * worker cannot be interrupted mid-tile, so this is the only way to free it
   * from work nobody waits for any more.
   */
  private recycleSlot(slot: WorkerSlot): void {
    slot.active = null;
    slot.worker.onmessage = null;
    slot.worker.onerror = null;
    try {
      slot.worker.terminate();
    } catch {
      // Ignore terminate failures on already-dead workers.
    }
    if (!this.disposed) {
      const idx = this.slots.indexOf(slot);
      if (idx >= 0) {
        this.slots[idx] = this.spawnSlot();
      }
    }
  }

  private pump(): void {
    if (this.disposed) return;
    for (const slot of this.slots) {
      if (slot.active !== null) continue;
      while (this.queue.length > 0) {
        const next = this.queue.shift()!;
        if (next.settled || next.signal?.aborted) {
          this.settleReject(next, new DOMException('Cancelled', 'AbortError'));
          continue;
        }
        slot.active = next;
        try {
          slot.worker.postMessage(next.req);
        } catch (err) {
          slot.active = null;
          this.settleReject(
            next,
            err instanceof Error ? err : new Error(`Worker postMessage failed: ${String(err)}`),
          );
          continue;
        }
        break;
      }
    }
  }

  private submit(
    reqBody: WorkerRequestBody,
    signal?: AbortSignal,
  ): Promise<WorkerResponse> {
    if (this.disposed) {
      return Promise.reject(new Error('OracleWorkerPool has been disposed'));
    }
    if (signal?.aborted) {
      return Promise.reject(new DOMException('Cancelled', 'AbortError'));
    }
    this.ensureWorkers();
    const req = { ...reqBody, id: this.nextId++ } as WorkerRequest;
    return new Promise<WorkerResponse>((resolve, reject) => {
      const task: PendingTask = {
        req,
        retriesLeft: this.maxRetries,
        signal,
        settled: false,
        resolve,
        reject,
      };
      if (signal) {
        const onAbort = () => {
          const idx = this.queue.indexOf(task);
          if (idx >= 0) {
            this.queue.splice(idx, 1);
          }
          this.settleReject(task, new DOMException('Cancelled', 'AbortError'));
          // A superseded task already running would hold its worker until the
          // tile finishes, and queued tiles of the current revision would
          // wait behind it: replace that worker instead.
          const running = this.slots.find((slot) => slot.active === task);
          if (running) {
            this.recycleSlot(running);
            this.pump();
          }
        };
        task.onAbort = onAbort;
        signal.addEventListener('abort', onAbort, { once: true });
      }
      this.queue.push(task);
      this.pump();
    });
  }

  /** Runs a task whose answer is JSON, parsed. */
  private async submitJson<T>(reqBody: WorkerRequestBody, signal?: AbortSignal): Promise<T> {
    const res = await this.submit(reqBody, signal);
    if (!res.ok) throw new Error(res.error);
    if (res.kind !== 'json') throw new Error(`Unexpected response kind ${res.kind}`);
    return JSON.parse(res.json) as T;
  }

  async renderOracleTile(
    sceneJson: string,
    tile: TileRect,
    signal?: AbortSignal,
  ): Promise<OracleTileResult> {
    const res = await this.submit(
      {
        kind: 'oracle_tile',
        sceneJson,
        x: tile.x,
        y: tile.y,
        width: tile.width,
        height: tile.height,
      },
      signal,
    );
    if (!res.ok) throw new Error(res.error);
    if (res.kind !== 'oracle_tile') throw new Error(`Unexpected response kind ${res.kind}`);
    return {
      diagnostics: JSON.parse(res.diagnosticsJson) as OracleTileDiagnostics,
      rgba: res.rgba,
      classes: res.classes,
      frequencyRatios: res.frequencyRatios,
    };
  }

  async renderDiffTile(
    sceneJson: string,
    tile: TileRect,
    compareRtol = 1e-6,
    signal?: AbortSignal,
  ): Promise<DiffTileResult> {
    const res = await this.submit(
      {
        kind: 'diff_tile',
        sceneJson,
        x: tile.x,
        y: tile.y,
        width: tile.width,
        height: tile.height,
        compareRtol,
      },
      signal,
    );
    if (!res.ok) throw new Error(res.error);
    if (res.kind !== 'diff_tile') throw new Error(`Unexpected response kind ${res.kind}`);
    return {
      diagnostics: JSON.parse(res.diagnosticsJson) as DiffTileDiagnostics,
      heatmapRgba: res.heatmapRgba,
    };
  }

  async computeCurvatureSlice(
    sceneJson: string,
    field: GrOverlayField,
    plane: SlicePlane,
    offset: number,
    halfExtent: number,
    size: number,
    signal?: AbortSignal,
  ): Promise<SliceOverlay> {
    return this.submitJson<SliceOverlay>(
      {
        kind: 'curvature_slice',
        sceneJson,
        field,
        plane,
        offset,
        halfExtent,
        size,
      },
      signal,
    );
  }

  async computeCostDiagnostics(
    sceneJson: string,
    halfExtent: number,
    gridN = 9,
    signal?: AbortSignal,
  ): Promise<ModeAReport> {
    return this.submitJson<ModeAReport>(
      {
        kind: 'cost_diagnostics',
        sceneJson,
        halfExtent,
        gridN,
      },
      signal,
    );
  }

  async computeBoundsSlice(
    sceneJson: string,
    plane: SlicePlane,
    offset: number,
    halfExtent: number,
    nPerAxis = 12,
    signal?: AbortSignal,
  ): Promise<BoundsSliceOverlay> {
    return this.submitJson<BoundsSliceOverlay>(
      {
        kind: 'bounds_slice',
        sceneJson,
        plane,
        offset,
        halfExtent,
        nPerAxis,
      },
      signal,
    );
  }

  async computeGeodesics(
    sceneJson: string,
    maxImpact: number,
    rayCount = 13,
    zPlane = 0,
    signal?: AbortSignal,
  ): Promise<GeodesicsPayload> {
    return this.submitJson<GeodesicsPayload>(
      {
        kind: 'geodesics',
        sceneJson,
        maxImpact,
        rayCount,
        zPlane,
      },
      signal,
    );
  }

  /** A small picture of the scene with the renderer's rays behind it. */
  async traceOverview(
    sceneJson: string,
    columns: number,
    rows: number,
    pathEvery: number,
    signal?: AbortSignal,
  ): Promise<Overview> {
    return this.submitJson<Overview>(
      { kind: 'ray_overview', sceneJson, columns, rows, pathEvery },
      signal,
    );
  }

  /** An octree over the scene's curvature. */
  async buildSpaceTree(sceneJson: string, signal?: AbortSignal): Promise<SpaceTree> {
    return this.submitJson<SpaceTree>({ kind: 'space_tree', sceneJson }, signal);
  }

  dispose(): void {
    this.disposed = true;
    for (const slot of this.slots) {
      try {
        slot.worker.terminate();
      } catch {
        // Ignore.
      }
      if (slot.active) {
        this.settleReject(slot.active, new Error('OracleWorkerPool disposed'));
        slot.active = null;
      }
    }
    this.slots.length = 0;
    while (this.queue.length > 0) {
      this.settleReject(this.queue.shift()!, new Error('OracleWorkerPool disposed'));
    }
  }
}

let sharedPool: OracleWorkerPool | null = null;

/** Shared singleton pool used by the editor and explainer figures. */
export function getSharedOraclePool(): OracleWorkerPool {
  if (!sharedPool) {
    sharedPool = new OracleWorkerPool();
  }
  return sharedPool;
}
