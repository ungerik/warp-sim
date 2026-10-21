// One live canvas at a time (design: "one live WebGPU canvas at a time,
// lazy activation on scroll"). A figure acquires the slot before it creates
// a GPU device; acquiring it takes it from the figure holding it, which is
// told to release its device and show its poster again.

export class LiveSlot {
  private holder: { id: string; release: () => void } | undefined;

  /** Takes the slot for `id`; the previous holder's `release` runs first. */
  acquire(id: string, release: () => void): void {
    const previous = this.holder;
    this.holder = { id, release };
    if (previous && previous.id !== id) previous.release();
  }

  /** Gives the slot up, if `id` holds it. */
  release(id: string): void {
    if (this.holder?.id === id) this.holder = undefined;
  }

  /** The figure holding the slot. */
  get holderId(): string | undefined {
    return this.holder?.id;
  }
}

/** The page's slot. */
export const liveSlot = new LiveSlot();
