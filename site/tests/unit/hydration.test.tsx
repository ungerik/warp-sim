// What only the browser knows (src/hydration.ts) reaches the page without a
// hydration mismatch: the prerendered HTML holds the prerendered value, the
// browser hydrates it with that same value and shows its own from the render
// after. (A page rendered afresh shows the browser's value at once: the
// Renderer tests' figure without WebGPU says so.)

import { act } from '@testing-library/react';
import { hydrateRoot } from 'react-dom/client';
import { renderToString } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { useBrowserValue } from '../../src/hydration';

/** Every value a render of it saw, in order. */
let seen: string[] = [];
function Probe() {
  const value = useBrowserValue(() => 'browser', 'prerendered');
  seen.push(value);
  return <p>{value}</p>;
}

afterEach(() => {
  seen = [];
  document.body.replaceChildren();
});

describe('useBrowserValue', () => {
  // Value: protects=the prerender writes the prerendered value, hydration adopts that HTML without a mismatch, and the browser's value shows from the render after; fails_when=the server and browser snapshots are swapped, or the hook reads the browser during hydration (React then reports a mismatch and renders afresh); why_new=prerender.spec.ts sees a mismatch only in the local-only webgpu lane; seam=none; no_claim=which values each page passes
  it('is the prerendered value in the HTML and while hydrating, the browser’s after', async () => {
    const html = renderToString(<Probe />);
    expect(html).toBe('<p>prerendered</p>');
    expect(seen).toEqual(['prerendered']);
    seen = [];

    const container = document.createElement('div');
    container.innerHTML = html;
    document.body.append(container);
    const paragraph = container.firstChild;
    const errors: unknown[] = [];
    // An attribute that differs is only logged, not recovered from. (The
    // calls are read before mockRestore, which clears them.)
    const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
    try {
      await act(async () => {
        hydrateRoot(container, <Probe />, { onRecoverableError: (e) => errors.push(e) });
      });
      expect(logged.mock.calls).toEqual([]);
    } finally {
      logged.mockRestore();
    }
    expect(errors).toEqual([]);
    expect(seen[0]).toBe('prerendered');
    expect(seen.at(-1)).toBe('browser');
    // Adopted, not thrown away: the prerendered element is the one shown.
    expect(container.firstChild).toBe(paragraph);
    expect(container.textContent).toBe('browser');
  });
});
