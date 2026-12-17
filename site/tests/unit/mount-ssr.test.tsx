// @vitest-environment node
// How a page starts in the prerender (src/mount.tsx under Vite's SSR, as
// scripts/prerender.mjs loads each page's entry): mount keeps the element
// without touching a document, and takeRendered hands it over once.

import { describe, expect, it } from 'vitest';

import { mount, takeRendered } from '../../src/mount';

describe('mount in the prerender', () => {
  // Value: protects=prerender.mjs gets each page's element, and a page that mounts nothing fails the build instead of getting the previous page's HTML; fails_when=mount reaches for document under SSR, or takeRendered stops clearing what it handed over; why_new=only the build runs this, and a stale element would pass it silently; seam=none; no_claim=that each page renders on the server (the build, prerender.spec.ts)
  it('keeps the element for takeRendered, once', () => {
    expect(import.meta.env.SSR).toBe(true);
    expect(typeof document).toBe('undefined');
    const element = <p>landing</p>;
    mount('index.html', element);
    expect(takeRendered()).toBe(element);
    expect(takeRendered()).toBeUndefined();
  });
});
