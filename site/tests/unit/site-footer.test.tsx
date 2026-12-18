// The footer's copyright year is the reader's: a page prerendered in one
// year and read in a later one hydrates the build's year without a mismatch
// and then shows the current one.

import { act } from '@testing-library/react';
import { hydrateRoot } from 'react-dom/client';
import { renderToString } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { SiteFooter } from '../../src/components/SiteFooter';

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

describe('SiteFooter', () => {
  // Value: protects=the copyright note names the current year on a page built in an earlier year, keeps the prerendered footer element and links unger.software; fails_when=the year is read from the clock while hydrating (a mismatch once the year turns), or fixed at the build's year; why_new=the footer is new; seam=vi.setSystemTime stands in for the year turning between build and visit; no_claim=that vite.config.ts defines __BUILD_YEAR__ (typecheck and the prerender e2e test cover that)
  it('hydrates the build year and then shows the reader’s', async () => {
    const html = renderToString(<SiteFooter />);
    expect(html).toContain(String(__BUILD_YEAR__));

    const container = document.createElement('div');
    container.innerHTML = html;
    document.body.append(container);
    const footer = container.firstChild;
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(__BUILD_YEAR__ + 3, 0, 1));
    const errors: unknown[] = [];
    const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
    try {
      await act(async () => {
        hydrateRoot(container, <SiteFooter />, { onRecoverableError: (e) => errors.push(e) });
      });
      expect(logged.mock.calls).toEqual([]);
    } finally {
      logged.mockRestore();
    }
    expect(errors).toEqual([]);
    expect(container.firstChild).toBe(footer);
    expect(container.textContent).toBe(`© ${__BUILD_YEAR__ + 3} Erik Unger · unger.software`);
    expect(container.querySelector('a')?.getAttribute('href')).toBe('https://unger.software');
  });
});
