// How a page starts in the browser (src/mount.tsx): it adopts the HTML
// scripts/prerender.mjs wrote into #root, and a URL that picks other content
// (the landing page's ?scene= route) throws that HTML away and renders afresh,
// without React reporting a mismatch.

import { act } from '@testing-library/react';
import { useState } from 'react';
import { renderToString } from 'react-dom/server';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { mount } from '../../src/mount';

function Counter({ label }: { label: string }) {
  const [count, setCount] = useState(0);
  return (
    <button type="button" onClick={() => setCount(count + 1)}>
      {label} {count}
    </button>
  );
}

/** A #root holding `html`, as the prerendered build sends it. */
function page(html: string): HTMLElement {
  const root = document.createElement('div');
  root.id = 'root';
  root.innerHTML = html;
  document.body.append(root);
  return root;
}

/** What React reports (a hydration mismatch goes to window.reportError). */
const reported: string[] = [];
const report = (e: ErrorEvent) => {
  reported.push(e.message);
  e.preventDefault();
};
beforeEach(() => window.addEventListener('error', report));
afterEach(() => {
  window.removeEventListener('error', report);
  reported.length = 0;
  document.body.replaceChildren();
});

describe('mount', () => {
  // Value: protects=a prerendered page is hydrated (its markup kept and made live), and ?scene= replaces the prerendered landing page without a mismatch; fails_when=mount always renders afresh (the page flashes), ignores hydrate: false (React reports error 418 and redraws), or drops the #root check; why_new=mount.tsx is new; seam=none; no_claim=the built pages' own markup (prerender.spec.ts)
  it('hydrates the prerendered HTML, and renders afresh when asked or when there is none', async () => {
    // Prerendered: the same element hydrates, and its handlers work.
    let root = page(renderToString(<Counter label="landing" />));
    const button = root.querySelector('button');
    await act(async () => mount('index.html', <Counter label="landing" />));
    expect(root.querySelector('button')).toBe(button);
    await act(async () => button!.click());
    expect(button!.textContent).toBe('landing 1');
    root.remove();

    // A URL with other content than the prerendered page: thrown away.
    root = page(renderToString(<Counter label="landing" />));
    const prerendered = root.firstChild;
    await act(async () => mount('index.html', <Counter label="single" />, { hydrate: false }));
    expect(prerendered?.isConnected).toBe(false);
    expect(root.textContent).toBe('single 0');
    root.remove();

    // No prerendered HTML (the dev server): rendered afresh.
    root = page('');
    await act(async () => mount('voyage.html', <Counter label="voyage" />));
    expect(root.textContent).toBe('voyage 0');
    root.remove();

    // A shared link: rendered at once, so the page keeps its height and the
    // browser its place in it, also where URLSearchParams has no `size`.
    const size = Object.getOwnPropertyDescriptor(URLSearchParams.prototype, 'size');
    if (size) Reflect.deleteProperty(URLSearchParams.prototype, 'size');
    history.replaceState(null, '', '/?distance=3#telescope');
    try {
      root = page(renderToString(<Counter label="opening" />));
      const opening = root.firstChild;
      mount('black-hole.html', <Counter label="shared" />);
      expect(opening?.isConnected).toBe(false);
      expect(root.textContent).toBe('shared 0');
    } finally {
      if (size) Object.defineProperty(URLSearchParams.prototype, 'size', size);
      history.replaceState(null, '', '/');
    }
    root.remove();

    expect(reported).toEqual([]);
    expect(() => mount('s4.html', <Counter label="s4" />)).toThrow('s4.html has no #root');
  });
});
