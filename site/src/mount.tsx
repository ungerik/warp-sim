// Starts a page. In the browser it hydrates the HTML that
// scripts/prerender.mjs wrote into #root at build time, or renders afresh
// where there is none (the dev server, or a page that asks not to hydrate
// because its URL picks other content than the prerendered default). In the
// prerender (Vite's SSR, `import.meta.env.SSR`) it only keeps the element,
// for takeRendered.

import type { ReactNode } from 'react';
import { createRoot, hydrateRoot } from 'react-dom/client';

let rendered: ReactNode | undefined;

/**
 * Renders `element` into the page's #root. `hydrate: false` throws away
 * prerendered HTML instead of hydrating it: for a URL whose content differs
 * from the prerendered page's.
 */
export function mount(page: string, element: ReactNode, { hydrate = true } = {}): void {
  if (import.meta.env.SSR) {
    rendered = element;
    return;
  }
  const root = document.getElementById('root');
  if (!root) throw new Error(`${page} has no #root`);
  if (hydrate && root.hasChildNodes()) {
    hydrateRoot(root, element);
  } else {
    root.replaceChildren();
    createRoot(root).render(element);
  }
}

/** The element the last page module mounted, in the prerender; once. */
export function takeRendered(): ReactNode | undefined {
  const element = rendered;
  rendered = undefined;
  return element;
}
