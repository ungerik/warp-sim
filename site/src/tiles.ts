// The tile queue of the in-browser oracle (milestone 2: one independent WASM
// instance per web worker, tiles in and pixel buffers out, decision D5 A).
// A worker that dies (out of memory, a crash) loses only its tiles: they go
// back to the front of the queue for the next free worker, and a result
// arriving late from a dead worker is ignored, so every tile is rendered
// once into the image.

export class TileScheduler<Tile> {
  private readonly queue: Tile[];
  private readonly assigned = new Map<string, Tile[]>();
  private readonly dead = new Set<string>();
  private finished = 0;

  constructor(
    tiles: Tile[],
    private readonly key: (tile: Tile) => string,
  ) {
    this.queue = [...tiles];
    this.total = tiles.length;
  }

  private readonly total: number;

  /** The next tile for `worker`, or undefined when none is waiting. */
  next(worker: string): Tile | undefined {
    if (this.dead.has(worker)) return undefined;
    const tile = this.queue.shift();
    if (tile === undefined) return undefined;
    const list = this.assigned.get(worker) ?? [];
    list.push(tile);
    this.assigned.set(worker, list);
    return tile;
  }

  /** `worker` delivered `tile`; false (and nothing counted) when the worker was declared dead or never had the tile. */
  done(worker: string, tile: Tile): boolean {
    if (this.dead.has(worker)) return false;
    const list = this.assigned.get(worker);
    const i = list?.findIndex((t) => this.key(t) === this.key(tile)) ?? -1;
    if (!list || i < 0) return false;
    list.splice(i, 1);
    this.finished += 1;
    return true;
  }

  /** `worker` died: its unfinished tiles go back to the front of the queue. */
  workerDied(worker: string): Tile[] {
    this.dead.add(worker);
    const lost = this.assigned.get(worker) ?? [];
    this.assigned.delete(worker);
    this.queue.unshift(...lost);
    return lost;
  }

  /** Tiles waiting or being rendered. */
  get remaining(): number {
    return this.total - this.finished;
  }

  get complete(): boolean {
    return this.finished === this.total;
  }
}
