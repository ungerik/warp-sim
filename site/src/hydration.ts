import { useSyncExternalStore } from 'react';

const never = () => () => {};

/**
 * A value only the browser knows (WebGPU, the display), as the prerendered
 * HTML has it while React hydrates that HTML, and as the browser has it from
 * the render after (React re-renders once hydration is done). A render that
 * hydrates nothing (the dev server) gets the browser's value at once. A
 * primitive: React compares snapshots with Object.is.
 */
export function useBrowserValue<T>(browser: () => T, prerendered: T): T {
  return useSyncExternalStore(never, browser, () => prerendered);
}
