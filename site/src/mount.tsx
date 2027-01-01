// Starts a page. In the browser it hydrates the HTML that
// scripts/prerender.mjs wrote into #root at build time, or renders afresh
// where there is none (the dev server, or a page that asks not to hydrate
// because its URL picks other content than the prerendered default). In the
// prerender (Vite's SSR, `import.meta.env.SSR`) it only keeps the element,
// for takeRendered.

import type { ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { createRoot, hydrateRoot } from 'react-dom/client';

import { keepSettingsOnNavigation, PageQuery } from './settings';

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
  keepSettingsOnNavigation();
  const query = new URLSearchParams(location.search);
  element = <PageQuery.Provider value={query}>{element}</PageQuery.Provider>;
  // A shared view can differ from the prerendered controls on the first render.
  // (Not `query.size`: Safari before 17 has none.)
  if (hydrate && !query.toString() && root.hasChildNodes()) {
    hydrateRoot(root, element);
  } else {
    root.replaceChildren();
    // At once: an empty page painted in between would lose the section in the
    // address and the scroll position the browser restores on a reload.
    flushSync(() => createRoot(root).render(element));
  }
}

/** The element the last page module mounted, in the prerender; once. */
export function takeRendered(): ReactNode | undefined {
  const element = rendered;
  rendered = undefined;
  return element;
}
