// The prerendered pages (scripts/prerender.mjs): their HTML holds the page's
// text before any script runs, and React hydrates it without a mismatch,
// both in a browser without WebGPU (the no-gpu project) and in Chrome with
// it (the webgpu project, WARP_GPU_TESTS=1): what only the browser knows
// reaches the page after hydration (src/hydration.ts).

import { expect, test } from '@playwright/test';

const PAGES = [
  { path: 'index.html', heading: 'A visual exploration of spacetime manipulation' },
  { path: 'voyage.html', heading: 'Inside a warp bubble: near light speed and beyond' },
  { path: 'black-hole.html', heading: 'Fly around a black hole' },
  { path: 's4.html', heading: 'The S4 hover test' },
  { path: 'engine.html', heading: 'How the engine works' },
];

for (const { path, heading } of PAGES) {
  // Value: protects=crawlers that run no JavaScript read each page's heading and text in its HTML; fails_when=the build skips scripts/prerender.mjs or a page leaves it; why_new=the prerender is new; seam=the built page as the server sends it; no_claim=how a crawler ranks it
  test(`${path} sends its text in the HTML`, async ({ request }) => {
    const html = await (await request.get(path)).text();
    const root = /<div id="root">([\s\S]*)<\/div>\s*<\/body>/.exec(html)?.[1] ?? '';
    expect(root).toContain(`<h1>${heading}`);
    expect(root.replace(/<[^>]+>/g, '').length).toBeGreaterThan(1000);
  });

  // Value: protects=React adopts the prerendered HTML instead of throwing it away and rendering again, so the page neither flashes nor logs errors; fails_when=a component's first render reads the browser (navigator.gpu, matchMedia, location) without useBrowserValue; why_new=hydration is new; seam=Chrome with and without WebGPU; no_claim=the live figures after the start (webgpu.spec.ts)
  test(`${path} hydrates without a mismatch`, async ({ page }) => {
    const errors: string[] = [];
    page.on('console', (m) => {
      if (m.type() === 'error') errors.push(m.text());
    });
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(path);
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    // Hydration has finished once the figures show this browser's state.
    await page.waitForLoadState('networkidle');
    // React's production build reports a mismatch as minified error 418
    // (text or markup), 423 or 425, and recovers by rendering afresh.
    expect(errors.filter((e) => /#4(18|23|25)\b|hydrat/i.test(e))).toEqual([]);
  });
}
