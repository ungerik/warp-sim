// One live canvas at a time (design: "one live WebGPU canvas at a time,
// lazy activation on scroll"). A figure holds the slot from its start until
// it leaves the viewport, fails or goes, and only then has a GPU device. A
// figure that comes into view while another holds the slot waits in line;
// when the slot is free, the first figure waiting starts. So the figure the
// reader is looking at is never stopped for another one scrolled into view
// beside it. A holder mostly scrolled past (under a quarter in view, its
// controller's `fade`) gives the slot up as soon as another figure wants it.

export class LiveSlot {
  private holder: { id: string; give: () => void; faded: boolean } | undefined;
  private waiting: { id: string; start: () => void }[] = [];

  /**
   * Takes the slot for `id` when it is free, already `id`'s, or held by a
   * figure mostly scrolled past (whose `give` runs: it stops), and returns
   * true. Otherwise `id` waits in line, `start` runs once the slot is free
   * and `id` is first, and it returns false.
   */
  acquire(id: string, start: () => void, give: () => void): boolean {
    const holder = this.holder;
    if (holder === undefined || holder.id === id || holder.faded) {
      this.holder = { id, give, faded: false };
      this.cancel(id);
      if (holder && holder.id !== id) holder.give();
      return true;
    }
    if (!this.waiting.some((w) => w.id === id)) this.waiting.push({ id, start });
    return false;
  }

  /**
   * The holder `id` is mostly scrolled past (`faded`) or back in view: a
   * faded holder gives the slot up at once when a figure waits, and later
   * to the first figure that asks.
   */
  fade(id: string, faded: boolean): void {
    const holder = this.holder;
    if (holder?.id !== id) return;
    holder.faded = faded;
    if (faded && this.waiting.length > 0) holder.give();
  }

  /** Takes `id` out of the line, if it waits. */
  cancel(id: string): void {
    this.waiting = this.waiting.filter((w) => w.id !== id);
  }

  /**
   * Gives the slot up, if `id` holds it; the first figure waiting that still
   * wants it starts (a figure's `start` takes the slot at once, or declines).
   */
  release(id: string): void {
    if (this.holder?.id !== id) return;
    this.holder = undefined;
    while (this.holder === undefined && this.waiting.length > 0) this.waiting.shift()?.start();
  }

  /** The figure holding the slot. */
  get holderId(): string | undefined {
    return this.holder?.id;
  }

  /** The figures waiting for the slot, first in line first. */
  get waitingIds(): string[] {
    return this.waiting.map((w) => w.id);
  }
}

/** The page's slot. */
export const liveSlot = new LiveSlot();
