// The prerendered pages (scripts/prerender.mjs): their HTML holds the page's
// text before any script runs, and React hydrates it without a mismatch,
// both in a browser without WebGPU (the no-gpu project) and in Chrome with
// it (the webgpu project, WARP_GPU_TESTS=1): what only the browser knows
// reaches the page after hydration (src/hydration.ts).

import { readdirSync } from 'node:fs';

import { expect, test } from '@playwright/test';

const PAGES = [
  { path: 'index.html', heading: 'A visual exploration of spacetime manipulation' },
  { path: 'voyage.html', heading: 'Inside a warp bubble: near light speed and beyond' },
  { path: 'black-hole.html', heading: 'Fly around a black hole' },
  { path: 'two-black-holes.html', heading: 'Two black holes at once' },
  { path: 'lattice.html', heading: 'Gravity as flowing space: cubes falling into a black hole' },
  { path: 'gravitational-wave.html', heading: 'Gravitational waves from two orbiting black holes' },
  { path: 'wormhole.html', heading: 'Through a wormhole, into another universe' },
  { path: 'hole-to-wormhole.html', heading: 'From black hole to wormhole' },
  { path: 's4.html', heading: 'The S4 hover test' },
  { path: 'raytracing.html', heading: 'How a picture is traced' },
  { path: 'engine.html', heading: 'How the engine works' },
];

// Value: protects=a page added to the site is prerendered and checked here; fails_when=a new page is missing from this list (scripts/prerender.mjs takes every site/*.html but the editor); why_new=the list is written out here; seam=none; no_claim=none
test('every page but the editor is checked', () => {
  const pages = readdirSync(new URL('../..', import.meta.url)).filter((f) => f.endsWith('.html') && f !== 'editor.html');
  expect(PAGES.map((p) => p.path).sort()).toEqual(pages.sort());
});

// Value: protects=the S4 page's HTML does not describe a bubble its poster does not show: the presets wait for the scene file; fails_when=the bubble's presets read the placeholder view before the scene file (they said "No bubble: flat space" beside a poster with the bubble); why_new=crawlers now read the first render; seam=the built page as the server sends it; no_claim=the presets once the scene is read (orbit-view.test.tsx)
test('s4.html names no bubble before its scene file is read', async ({ request }) => {
  const html = await (await request.get('s4.html')).text();
  expect(html).toContain('Warp bubble');
  expect(html).not.toContain('No bubble');
  // Only the debug layers' choice is made: the poster is the plain picture.
  expect([...html.matchAll(/aria-pressed="true">([^<]*)/g)].map((m) => m[1])).toEqual(['Picture']);
});

// Value: protects=the prerendered figures show no number their scene does not have (the dials say "…" until the scene file is read, the voyage's telemetry is its poster's 2.0c), and the engine page's controls take no input before React has the page; fails_when=OrbitView stops marking its values pending, a dial ignores it, the voyage placeholder leaves the poster's speed, or an engine control is enabled in the HTML (a move before hydration was lost); why_new=review found the S4 dials at Hover's numbers, 2.02c on the voyage and engine input lost before hydration; seam=the built pages as the server sends them; no_claim=the values once the scene is read (orbit-view.test.tsx)
test('the prerendered controls show no number the scene lacks and take no input early', async ({ request }) => {
  for (const path of ['s4.html', 'voyage.html', 'black-hole.html', 'two-black-holes.html', 'lattice.html', 'gravitational-wave.html', 'wormhole.html', 'hole-to-wormhole.html']) {
    const html = await (await request.get(path)).text();
    const dials = [...html.matchAll(/<span class="ui-dial">[\s\S]*?aria-valuetext="([^"]*)"/g)].map((m) => m[1]);
    expect(dials.length, path).toBeGreaterThan(0);
    expect(new Set(dials), path).toEqual(new Set(['…']));
  }
  const voyage = (await (await request.get('voyage.html')).text()).replace(/<[^>]+>/g, ' ');
  expect(voyage).toMatch(/Speed\s+2\.00\s+c/);
  const engine = await (await request.get('engine.html')).text();
  const controls = [...engine.matchAll(/<(?:input|button)\b[^>]*>/g)].map((m) => m[0]);
  expect(controls.length).toBeGreaterThan(0);
  for (const control of controls) expect(control).toMatch(/\sdisabled=""/);
});

for (const { path, heading } of PAGES) {
  // Value: protects=crawlers that run no JavaScript read each page's heading and text in its HTML; fails_when=the build skips scripts/prerender.mjs or a page leaves it; why_new=the prerender is new; seam=the built page as the server sends it; no_claim=how a crawler ranks it
  test(`${path} sends its text in the HTML`, async ({ request }) => {
    const html = await (await request.get(path)).text();
    const root = /<div id="root">([\s\S]*)<\/div>\s*<\/body>/.exec(html)?.[1] ?? '';
    expect(root).toContain(`<h1>${heading}`);
    expect(root.replace(/<[^>]+>/g, '').length).toBeGreaterThan(1000);
  });

  // Value: protects=React adopts the prerendered HTML instead of throwing it away and rendering again, so the page neither flashes nor logs errors; fails_when=a component's first render reads the browser (navigator.gpu, matchMedia, location) without useBrowserValue, the page never hydrates (no script, a throw before mount), or a figure keeps the prerendered state after it; why_new=hydration is new; seam=Chrome with and without WebGPU; no_claim=the live figures after the start (webgpu.spec.ts)
  test(`${path} hydrates without a mismatch`, async ({ page }, testInfo) => {
    // The no-gpu project is a browser without WebGPU (as fallback.spec.ts
    // makes it), whatever the machine has.
    const gpu = testInfo.project.name !== 'no-gpu';
    if (!gpu) {
      await page.addInitScript(() => {
        Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
      });
    }
    const errors: string[] = [];
    const thrown: string[] = [];
    page.on('console', (m) => {
      if (m.type() === 'error') errors.push(m.text());
    });
    page.on('pageerror', (e) => thrown.push(e.message));
    // The heading as parsed from the HTML, before the deferred module
    // script runs (the document is interactive then).
    await page.addInitScript(() => {
      document.addEventListener('readystatechange', () => {
        if (document.readyState === 'interactive') {
          (window as unknown as { prerendered: Element | null }).prerendered = document.querySelector('h1');
        }
      });
    });
    await page.goto(path);
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    // Hydrated: React has taken the root (its container key is on it).
    await expect
      .poll(() => page.evaluate(() => Object.keys(document.getElementById('root')!).some((k) => k.startsWith('__reactContainer$'))))
      .toBe(true);
    // Hydration has finished once the figures show this browser's state.
    await page.waitForLoadState('networkidle');
    // React's production build reports a mismatch as minified error 418
    // (text or markup), 423 or 425, and recovers by rendering afresh; the
    // heading then is a new element.
    expect(errors.filter((e) => /#4(18|23|25)\b|hydrat/i.test(e))).toEqual([]);
    expect(thrown).toEqual([]);
    // Each figure shows this browser's state after hydration: unsupported
    // without WebGPU, the poster or a live picture with it.
    const states = await page.locator('figure[data-state]').evaluateAll((fs) => fs.map((f) => f.getAttribute('data-state')));
    for (const state of states) {
      if (gpu) expect(state).not.toBe('unsupported');
      else expect(state).toBe('unsupported');
    }
    expect(
      await page.evaluate(() => document.querySelector('h1') === (window as unknown as { prerendered: Element | null }).prerendered),
    ).toBe(true);
  });
}
