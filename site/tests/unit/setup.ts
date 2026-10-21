// jsdom has no IntersectionObserver: a controllable stand-in. Tests call
// `intersect(element, true)` to scroll a figure into view.

type Callback = (entries: { target: Element; isIntersecting: boolean }[]) => void;

const observers = new Set<{ callback: Callback; targets: Set<Element> }>();

class FakeIntersectionObserver {
  private readonly entry: { callback: Callback; targets: Set<Element> };
  constructor(callback: Callback) {
    this.entry = { callback, targets: new Set() };
    observers.add(this.entry);
  }
  observe(target: Element) {
    this.entry.targets.add(target);
  }
  unobserve(target: Element) {
    this.entry.targets.delete(target);
  }
  disconnect() {
    observers.delete(this.entry);
  }
  takeRecords() {
    return [];
  }
}

globalThis.IntersectionObserver =
  FakeIntersectionObserver as unknown as typeof IntersectionObserver;

/** Reports `element` entering or leaving the viewport to its observers. */
export function intersect(element: Element, isIntersecting: boolean): void {
  for (const { callback, targets } of observers) {
    if (targets.has(element)) callback([{ target: element, isIntersecting }]);
  }
}
