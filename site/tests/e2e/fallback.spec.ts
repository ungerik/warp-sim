// The site without a usable GPU (runs in CI): the posters are shown first
// (the oracle's still, and Demo 1's GPU-column still), a browser without
// WebGPU gets the labelled poster and no canvas, a browser whose WebGPU
// offers no adapter gets the failure label with a Retry (which also
// recovers from a renderer that failed to load), a figure below the fold is
// not activated until scrolled to, Demo 1's controls wait for the GPU, an
// invalid or missing scene file is reported as the scene's fault before any
// GPU is requested, and the single-figure route takes only the site's own
// files. Demo 6's page (s4.html) shows its poster first and keeps it,
// labelled, when a terrain asset is missing.

import { readdirSync, readFileSync } from 'node:fs';
import { extname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

import { expect, type Page, test } from '@playwright/test';

import { TYPES } from '../../scripts/release-checks.mjs';
import { demo, figures, stills } from './figures';

/**
 * A WebGPU that exists but offers no adapter, as on a machine with no usable
 * GPU; it counts the requests (`adapterRequests`).
 */
async function adapterlessWebGpu(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const gpu = {
      requests: 0,
      requestAdapter() {
        this.requests += 1;
        return Promise.resolve(null);
      },
      getPreferredCanvasFormat: () => 'bgra8unorm',
      wgslLanguageFeatures: new Set(),
    };
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => gpu });
  });
}

const adapterRequests = (page: Page) =>
  page.evaluate(() => (navigator.gpu as unknown as { requests: number }).requests);

test('the poster is there before anything else', async ({ page }) => {
  await page.addInitScript(() => {
    // Hide WebGPU so nothing replaces the poster.
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.goto('/black-hole.html');
  const poster = demo(page).locator('img.warp-poster');
  await expect(poster).toBeVisible();
  await expect(poster).toHaveAttribute('src', 'demo/black-hole.png');
  expect(await poster.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1280);
  await expect(demo(page).locator('.warp-source')).toHaveText('f32 GPU still');

  const first = stills(page).first();
  await first.scrollIntoViewIfNeeded();
  const still = first.locator('img.warp-poster');
  await expect(still).toBeVisible();
  await expect(still).toHaveAttribute('src', 'images/black-hole-oracle.png');
  expect(await still.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(320);
  await expect(first.locator('.warp-source')).toHaveText('f64 oracle still');
});

test('without WebGPU the poster stays, labelled, and no canvas is shown', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.goto('/black-hole.html');
  for (const figure of await figures(page).all()) {
    await expect(figure).toHaveAttribute('data-state', 'unsupported');
    await expect(figure.getByRole('status')).toContainText('WebGPU is not available');
    await expect(figure.locator('canvas')).toBeHidden();
  }
  // Demo 1 never loads its scene: no controls to steer a still with.
  await expect(demo(page).getByRole('button')).toHaveCount(0);
});

test('WebGPU without an adapter: failure label, Retry, and lazy activation', async ({ page }) => {
  await adapterlessWebGpu(page);
  await page.goto('/black-hole.html');
  const [first, second] = await figures(page).all();
  await expect(first).toHaveAttribute('data-state', 'failed');
  await expect(first.getByRole('alert')).toContainText('GPU unavailable (no GPU adapter)');
  await expect(first.locator('img.warp-poster')).toBeVisible();
  const requests = () => adapterRequests(page);
  expect(await requests()).toBe(1);

  // The second figure is below the fold: not activated yet.
  await expect(second).toHaveAttribute('data-state', 'poster');

  // Demo 1's controls wait for the GPU.
  await expect(first.getByRole('button', { name: 'Photon sphere' })).toBeDisabled();

  await first.getByRole('button', { name: 'Retry' }).click();
  await expect.poll(requests).toBe(2);
  await expect(first).toHaveAttribute('data-state', 'failed');

  await second.scrollIntoViewIfNeeded();
  await expect(second).toHaveAttribute('data-state', 'failed');
  expect(await requests()).toBe(3);
});

// Value: protects=a scene file the validator rejects keeps the figure's poster with the validator's own message (path and reason, from the real WASM LiveView.start) and requests no GPU adapter for it; fails_when=LiveView.start opens the device before validating the scene, panics (a WASM trap) instead of throwing the scene's issues, or the controller drops the message; why_new=LiveView.start's scene-error path runs nowhere else (the WebGPU spec renders valid scenes only, and the unit tests use a fake engine); seam=none (the scene file is served modified via page.route); no_claim=scenes the validator accepts and the oracle rejects
test('an invalid scene file keeps the poster, with the reason, before any GPU request', async ({
  page,
}) => {
  await adapterlessWebGpu(page);
  for (const path of ['demo/black-hole.json', 'scenes/black-hole.json']) {
    await page.route(`**/${path}`, async (route) => {
      const response = await route.fetch();
      const scene = await response.json();
      scene.entities[0].mass = -1;
      await route.fulfill({ response, json: scene });
    });
  }
  await page.goto('/black-hole.html');
  // Demo 1 (an interactive start), then the oracle figure below it.
  for (const [figure, path] of [
    [demo(page), 'demo/black-hole.json'],
    [stills(page).first(), 'scenes/black-hole.json'],
  ] as const) {
    await figure.scrollIntoViewIfNeeded();
    await expect(figure).toHaveAttribute('data-state', 'failed');
    await expect(figure.getByRole('alert')).toContainText(
      `The scene ${path} cannot be rendered live (entities[0] (bh).mass: must be finite and > 0`,
    );
    await expect(figure.locator('img.warp-poster')).toBeVisible();
  }
  expect(await adapterRequests(page)).toBe(0);
});

// Value: protects=a renderer (the WASM module) that fails to load once is labelled as a failed download (not 'GPU unavailable') and fetched again on Retry instead of failing every later attempt with the cached error; fails_when=loadWasm keeps its rejected promise or its failure is classed as the GPU's; why_new=red-team review; seam=page.route aborts the first .wasm request; no_claim=a module that fails to compile
test('Retry loads the renderer again after a failed load', async ({ page }) => {
  await adapterlessWebGpu(page);
  let wasmRequests = 0;
  await page.route('**/*.wasm', (route) => (wasmRequests++ === 0 ? route.abort() : route.continue()));
  await page.goto('/black-hole.html');
  const first = figures(page).first();
  await expect(first).toHaveAttribute('data-state', 'failed');
  await expect(first.getByRole('alert')).toContainText('The live renderer could not be loaded');
  expect(await adapterRequests(page)).toBe(0);
  await first.getByRole('button', { name: 'Retry' }).click();
  await expect(first.getByRole('alert')).toContainText('GPU unavailable (no GPU adapter)');
  expect(await adapterRequests(page)).toBe(1);
});

// vite preview answers a file it does not have with the page itself; the
// release's host (a plain file server, scripts/check-release.mjs) with a 404.
// Value: protects=the single-figure route with a scene the server does not have blames the scene, keeps a 16:9 frame without a poster, shows no image a link names (?poster= is gone) and claims no oracle still; fails_when=the scene fetch accepts HTML, the frame collapses without a poster, a link can put an image under the label 'f64 oracle still', or the release's host answers a missing file with a page; why_new=exploratory QA (checkpoint 005), security review and Codex; seam=none (vite preview's own fallback, or the host's 404 under WARP_SITE_URL); no_claim=none
test('the single-figure route: a missing scene, no poster, no foreign images', async ({ page }) => {
  await adapterlessWebGpu(page);
  await page.goto('/?scene=missing.json&poster=https://example.com/still.png');
  const figure = figures(page).first();
  await expect(figure).toHaveAttribute('data-state', 'failed');
  const why = process.env.WARP_SITE_URL ? 'HTTP 404' : 'the server sent a web page, not a scene file';
  await expect(figure.getByRole('alert')).toContainText(
    `The scene scenes/missing.json cannot be rendered live (${why})`,
  );
  await expect(figure.getByRole('alert')).not.toContainText("oracle's still");
  await expect(figure.locator('img')).toHaveCount(0);
  await expect(figure.locator('.warp-source')).toHaveText('no oracle still for this scene');
  const box = await figure.locator('.warp-frame').boundingBox();
  expect(box && box.height / box.width).toBeCloseTo(9 / 16, 2);
  expect(await adapterRequests(page)).toBe(0);
});

// The showcase's files (public/demo) are served by a middleware of the
// site's own (vite.config.ts, secondPublicDir), ahead of the server's own
// checks: it serves files under public/ and nothing a `..` in the path
// reaches, encoded or not.
// Value: protects=the dev and preview servers' second public directory serves its scenes, posters, icons and crawler files with their types and no file outside it; fails_when=secondPublicDir loses its startsWith guard (a request for /demo/..%2f..%2fpackage.json then gets the site's package.json, or any .json or .png on the disk) or its content types; why_new=the poster test loads one demo file, nothing tried a path out of the directory; seam=none (vite preview, the browser tests' server); no_claim=the production host, which serves the built files only
test('the demo files are served, and nothing outside their directory', async ({ request }) => {
  const scene = await request.get('demo/black-hole.json');
  expect(scene.headers()['content-type']).toBe('application/json');
  expect((await scene.json()).name).toBe('black-hole');
  const poster = await request.get('demo/black-hole.png');
  expect(poster.headers()['content-type']).toBe('image/png');
  // The icons and the crawlers' files at the root of the same directory,
  // with a type the release accepts (Caddy names some differently).
  for (const path of ['favicon.ico', 'robots.txt', 'sitemap.xml', 'llms.txt']) {
    const response = await request.get(path);
    expect(response.status(), path).toBe(200);
    const type = response.headers()['content-type'].split(';')[0].trim();
    expect(TYPES[extname(path)], path).toContain(type);
  }
  for (const path of ['demo/..%2f..%2fpackage.json', '..%2fpackage.json', 'demo/..%5c..%5cpackage.json']) {
    const response = await request.get(path);
    expect(await response.text(), path).not.toContain('"name": "warp-sim-site"');
  }
});

// Value: protects=the demo server passes a request it cannot decode on (a malformed escape, a NUL byte) instead of failing it with a 500; fails_when=fileOf's try/catch goes and decodeURIComponent or statSync throws in the middleware; why_new=Claude adversarial review, T14 fifth pass, and testing review, sixth pass; seam=Playwright's request client against vite preview; no_claim=the dev server (the same middleware)
test('the demo server passes malformed paths on', async ({ request }) => {
  for (const path of ['demo/%E0%A4%A', 'demo/%00.json']) {
    const response = await request.get(path);
    expect(response.status(), path).toBeLessThan(500);
  }
});

// Value: protects=the single-figure route takes only a lowercase scene path under scenes/: a traversal path, an absolute URL or another name renders the normal page; fails_when=SCENE_PATH is loosened or dropped; why_new=focused testing review (the route's test used an accepted path only); seam=none; no_claim=the server's own path handling
test('the single-figure route refuses paths outside scenes/', async ({ page }) => {
  await adapterlessWebGpu(page);
  for (const scene of ['../index.json', 'a/../../b.json', 'https://example.com/x.json', 'X.JSON']) {
    await page.goto(`/?scene=${encodeURIComponent(scene)}`);
    await expect(figures(page), scene).toHaveCount(0);
    await expect(
      page.getByRole('heading', { level: 1, name: 'A visual exploration of spacetime manipulation' }),
      scene,
    ).toBeVisible();
  }
});

// Value: protects=a scene larger than the live canvas renders (3840×2160 in either orientation, each side checked) is refused as the scene's fault by the real LiveView.start, before any GPU adapter is requested; fails_when=the cap is dropped, checks only the area again (8000×500 would pass), is checked after the device exists, or thrown as a plain Error (labelled 'GPU unavailable'); why_new=focused testing review (the WebGPU spec renders exactly 3840×2160); seam=page.route widens the size scene by one pixel; no_claim=GPU memory use
test("a scene larger than 4K is refused as the scene's, before any GPU request", async ({ page }) => {
  await adapterlessWebGpu(page);
  // One pixel too wide, and long and thin under 4K's area: each side counts.
  for (const [width, height] of [
    [3841, 2160],
    [8000, 500],
  ]) {
    await page.unrouteAll();
    await page.route('**/scenes/sizes/black-hole-3840x2160.json', async (route) => {
      const response = await route.fetch();
      const scene = await response.json();
      scene.camera.width = width;
      scene.camera.height = height;
      await route.fulfill({ response, json: scene });
    });
    await page.goto('/?scene=sizes/black-hole-3840x2160.json');
    const figure = figures(page).first();
    await expect(figure.getByRole('alert')).toContainText(
      `cannot be rendered live (${width}×${height} is larger than the live canvas renders`,
    );
    expect(await adapterRequests(page)).toBe(0);
  }
});

// The production build carries Demo 1's files: the dev and preview servers
// serve them from site/public/demo, so only the build's own copy shows that
// a published site has them.
test('the build ships the demo files byte for byte', () => {
  const pub = new URL('../../public/demo/', import.meta.url);
  const dist = new URL('../../dist/demo/', import.meta.url);
  // Demo 6 keeps its scene, poster and height assets in folders.
  const names = readdirSync(pub, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(fileURLToPath(pub), join(entry.parentPath, entry.name)));
  expect(names).toContain('s4/papoose.json');
  for (const name of names) {
    expect(readFileSync(new URL(name, dist)).equals(readFileSync(new URL(name, pub))), name).toBe(true);
  }
});

/** Demo 6's figure on s4.html. */
const desert = (page: Page) => page.locator('figure.warp-orbit');

// Value: protects=Demo 6's page shows its GPU still at once, labelled, and its controls wait for the GPU; fails_when=s4.html is not built, its poster path or size drifts, or the model's controls show before the scene is live; why_new=the page is new (T20, decision R5); seam=none; no_claim=the live render (webgpu.spec.ts)
test('Demo 6: the poster is there before anything else', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.goto('/s4.html');
  const poster = desert(page).locator('img.warp-poster');
  await expect(poster).toBeVisible();
  await expect(poster).toHaveAttribute('src', 'demo/s4/papoose.png');
  expect(await poster.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1280);
  await expect(desert(page).locator('.warp-source')).toHaveText('f32 GPU still');
  await expect(desert(page)).toHaveAttribute('data-state', 'unsupported');
  await expect(desert(page).getByRole('status')).toContainText('you can fly around the craft');
  await expect(page.getByRole('link', { name: 'S4: The Bob Lazar Story' }).first()).toHaveAttribute(
    'href',
    'https://projectgravitaur.com/',
  );
  await expect(page.getByRole('link', { name: 'IMDb' }).first()).toHaveAttribute(
    'href',
    'https://www.imdb.com/title/tt37605896/',
  );
});

// Value: protects=a terrain asset the server does not have, or answers with its web page (vite's fallback for a missing file is index.html), keeps Demo 6's poster with "terrain missing" and requests no GPU adapter (decision R3: "a missing asset keeps the figure's poster with a 'terrain missing' label"); fails_when=fetchAssets drops the status or content-type check (the renderer would then get HTML as a PNG), or the figure asks for an adapter before its assets arrive; why_new=the asset path is new (T20); seam=page.route answers the assets; no_claim=a stale asset (a hash mismatch, the renderer's scene error, crates/render)
test('Demo 6: a missing terrain asset keeps the poster, labelled, before any GPU request', async ({
  page,
}) => {
  await adapterlessWebGpu(page);
  for (const [answer, reason] of [
    [{ status: 404 }, '(HTTP 404)'],
    [{ status: 200, contentType: 'text/html', body: '<!doctype html>' }, 'the server sent text/html, not a PNG'],
  ] as const) {
    await page.unrouteAll();
    await page.route('**/demo/s4/assets/*.png', (route) => route.fulfill(answer));
    await page.goto('/s4.html');
    const figure = desert(page);
    await expect(figure).toHaveAttribute('data-state', 'failed');
    await expect(figure.getByRole('alert')).toContainText('cannot be rendered live (terrain missing');
    await expect(figure.getByRole('alert')).toContainText(reason);
    await expect(figure.locator('img.warp-poster')).toBeVisible();
    expect(await adapterRequests(page)).toBe(0);
  }
});

// Value: protects=Demo 1's figure and intro prose share one unified content column across desktop and phone viewports, keeping gutters on phones and never scrolling sideways; fails_when=the figure breaks wider than the text column, the intro paragraph is clamped narrower than the figure, or a narrow window overflows; why_new=updated from earlier breakout rule after unifying one content width over the scrollable area; seam=Playwright viewport sizes, the poster-only page; no_claim=the drag-hint row itself (webgpu.spec.ts)
test("Demo 1's width follows the window, without WebGPU too", async ({ page }) => {
  for (const [width, height] of [
    [1440, 900],
    [1470, 830],
    [1280, 720],
    [390, 844],
  ] as const) {
    const size = `${width}×${height}`;
    await page.setViewportSize({ width, height });
    await page.goto('/black-hole.html');
    const layout = await page.evaluate(() => {
      const main = document.querySelector('main')!;
      const style = getComputedStyle(main);
      const mainRect = main.getBoundingClientRect();
      const padLeft = parseFloat(style.paddingLeft);
      const padRight = parseFloat(style.paddingRight);
      const columnLeft = mainRect.left + padLeft;
      const column = main.clientWidth - padLeft - padRight;
      const root = getComputedStyle(document.documentElement);
      const rem = parseFloat(root.fontSize);
      const length = (name: string) => parseFloat(root.getPropertyValue(name)) * rem;
      const frame = document.querySelector('figure.warp-orbit .warp-orbit-frame')!.getBoundingClientRect();
      const intro = main.querySelector(':scope > p')!.getBoundingClientRect();
      return {
        column,
        columnLeft,
        clientWidth: document.body.clientWidth,
        columnWidth: length('--column'),
        gutter: length('--gutter'),
        frame: { left: frame.left, width: frame.width, height: frame.height },
        intro: { left: intro.left, width: intro.width },
        scroll: document.documentElement.scrollWidth,
      };
    });
    expect(layout.scroll, `${size}: no sideways scroll`).toBeLessThanOrEqual(width);
    expect(Math.abs(layout.frame.width - layout.column), `${size}: figure matches column width`).toBeLessThanOrEqual(1);
    expect(Math.abs(layout.frame.left - layout.columnLeft), `${size}: figure matches column left`).toBeLessThanOrEqual(1);
    expect(Math.abs(layout.intro.width - layout.column), `${size}: intro matches column width`).toBeLessThanOrEqual(1);
    expect(Math.abs(layout.intro.left - layout.columnLeft), `${size}: intro matches column left`).toBeLessThanOrEqual(1);
    if (layout.clientWidth >= layout.columnWidth + 2 * layout.gutter) {
      expect(Math.abs(layout.column - layout.columnWidth), `${size}: full --column`).toBeLessThanOrEqual(1);
    } else {
      expect(
        Math.abs(layout.column - (layout.clientWidth - 2 * layout.gutter)),
        `${size}: keeps side gutters`,
      ).toBeLessThanOrEqual(1);
    }
  }
});

// Value: protects=Demo 1's field-of-view dial keeps its label on one line with its value at that line's end and the slider under them across the dial, from 200 px to a desktop and at larger text (a 24 or 32 px default font), on the page CI builds, without a sideways scroll; fails_when=the label wraps or pushes its value off the line (it must give way with an ellipsis instead), the slider leaves the dial's width, or the controls' fieldset may not shrink and the page scrolls sideways; why_new=testing review, T14 eighth pass (the test ran only in the GPU-only project), and design and Claude adversarial review, ninth pass; rewritten for the dial of the widget redesign (label and value over the slider); seam=Playwright viewport sizes, Chrome's default font size (CDP Page.setFontSizes), the adapterless page; no_claim=page zoom (the same CSS pixels), other browsers
test("Demo 1: the field of view's label stays on one line, without WebGPU too", async ({ page }) => {
  await adapterlessWebGpu(page);
  const cdp = await page.context().newCDPSession(page);
  for (const [font, widths] of [
    [16, [200, 220, 280, 300, 320, 390, 1440]],
    [24, [248, 280, 320, 390]],
    [32, [320, 390]],
  ] as const) {
    await cdp.send('Page.setFontSizes', { fontSizes: { standard: font, fixed: Math.round((font * 13) / 16) } });
    for (const width of widths) {
      const size = `${width} px at ${font} px text`;
      await page.setViewportSize({ width, height: 900 });
      await page.goto('/black-hole.html');
      // The picture in view (at a large text size the title and the
      // introduction fill the first screen), settled (the failure label
      // shown), and measured at once: the page above moves while it loads.
      await demo(page).locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
      await expect(demo(page)).toHaveAttribute('data-state', 'failed');
      const fov = demo(page).locator('.ui-dial').first();
      await expect(fov.locator('input')).toBeVisible();
      const layout = await fov.evaluate((group) => {
        const box = (selector: string) => group.querySelector(selector)!.getBoundingClientRect();
        const [dial, label, slider, value] = [group.getBoundingClientRect(), box('label'), box('input'), box('.ui-dial-value')];
        const middle = (r: DOMRect) => r.y + r.height / 2;
        return {
          label: label.height,
          lineHeight: parseFloat(getComputedStyle(group.querySelector('label')!).lineHeight),
          offset: Math.abs(middle(value) - middle(label)),
          valueInside: value.right <= dial.right + 1 && value.left >= label.left,
          sliderUnder: slider.top >= label.bottom - 1,
          sliderAcross: Math.abs(slider.width - dial.width),
          scroll: document.documentElement.scrollWidth,
        };
      });
      expect(layout.label, `${size}: one line`).toBeLessThan(1.5 * layout.lineHeight);
      expect(layout.offset, `${size}: the value on the label's line`).toBeLessThan(8);
      expect(layout.valueInside, `${size}: the value inside the dial`).toBe(true);
      expect(layout.sliderUnder, `${size}: the slider under the label`).toBe(true);
      expect(layout.sliderAcross, `${size}: the slider across the dial`).toBeLessThanOrEqual(1);
      expect(layout.scroll, `${size}: no sideways scroll`).toBeLessThanOrEqual(width);
    }
  }
});

// Value: protects=Demo 1's drag hint stands at the far end of the presets' line (orbit.css), not flush after the last preset; fails_when=a rule after .ui-push resets the hint's margin (ui-note's margin: 0 did, at equal specificity); why_new=code review of the simplify branch (the hint moved and no test saw it); seam=none; no_claim=the hint's text or when it shows (orbit-view.test.tsx)
test("Demo 1: the drag hint stands at the far end of the presets' line, without WebGPU too", async ({ page }) => {
  await adapterlessWebGpu(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/black-hole.html');
  await expect(demo(page)).toHaveAttribute('data-state', 'failed');
  const ends = await demo(page)
    .locator('.warp-hint')
    .evaluate((hint) => ({ hint: hint.getBoundingClientRect().right, row: hint.parentElement!.getBoundingClientRect().right }));
  expect(Math.abs(ends.row - ends.hint)).toBeLessThanOrEqual(1);
});

// Value: protects=hovering or pressing the chosen segment keeps its chosen look (the soft fill, and the accent fill on a lead row) while an unchosen one still answers the hover; fails_when=the hover or active rule outranks the pressed rule again; why_new=review found the restyled hover rule (0,3,1) beat the pressed rules (0,2,1); seam=none; no_claim=the look itself (widgets.css), only that hover leaves the chosen one alone
test('segmented buttons: hovering the chosen one keeps it looking chosen', async ({ page }) => {
  await page.goto('/lattice.html');
  // The real stylesheet, on buttons made here: without a GPU the page's own
  // segmented buttons are disabled and take no hover at all.
  // No transitions: the hover look applies at once, so reading it right
  // after the hover is the settled look, not the first frame of a fade.
  await page.addStyleTag({ content: '.ui-seg > * { transition: none !important; }' });
  await page.evaluate(() => {
    const row = (lead: boolean) => {
      const seg = document.createElement('div');
      seg.className = lead ? 'ui-seg ui-seg-lead' : 'ui-seg';
      seg.innerHTML =
        `<button type="button" aria-pressed="true" data-test="${lead ? 'lead-' : ''}on">On</button>` +
        `<button type="button" aria-pressed="false" data-test="${lead ? 'lead-' : ''}off">Off</button>`;
      document.body.prepend(seg);
    };
    row(false);
    row(true);
  });
  const look = (name: string) =>
    page.locator(`[data-test="${name}"]`).evaluate((b) => {
      const s = getComputedStyle(b);
      return `${s.backgroundColor} ${s.borderColor} ${s.color}`;
    });
  for (const name of ['on', 'lead-on']) {
    const before = await look(name);
    await page.locator(`[data-test="${name}"]`).hover();
    expect(await look(name)).toBe(before);
  }
  const off = await look('off');
  await page.locator('[data-test="off"]').hover();
  expect(await look('off')).not.toBe(off);
});

// Value: protects=voyage.html fallback contract without WebGPU, without a GPU adapter, and on a failed scene fetch (loaded 1280×720 poster, no canvas, absent/disabled controls, explicit status/alert labels, zero adapter calls on scene error); fails_when=voyage poster breaks or renders a canvas without WebGPU, controls remain enabled without an adapter, fallback/error copy disappears, or a missing voyage.json requests a GPU adapter; why_new=existing voyage fallback test only checked data-state, any img visibility, and a loose regex without checking naturalWidth, canvas absence, disabled controls, or adapterless/scene-error states; seam=none; no_claim=live WebGPU voyage rendering and rear horizon pixels (webgpu.spec.ts)
test('Warp bubble voyage: without WebGPU, shows its poster with the fallback label', async ({
  page,
  context,
}) => {
  // 1. Without WebGPU: loaded 1280×720 poster, no <canvas>, no interactive controls,
  // and explicit fallback status explaining WebGPU unavailability.
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.goto('/voyage.html');
  const figure = page.locator('figure.warp-orbit');
  await expect(figure).toHaveAttribute('data-state', 'unsupported');
  const poster = figure.locator('img.warp-poster');
  await expect(poster).toBeVisible();
  await expect(poster).toHaveAttribute('src', 'demo/voyage.png');
  expect(await poster.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1280);
  await expect(figure.locator('canvas')).toHaveCount(0);
  await expect(figure.locator('.warp-source')).toHaveText('f32 GPU still');
  await expect(figure.getByRole('status')).toContainText('WebGPU is not available in this browser');
  await expect(figure.getByRole('status')).toContainText('fly through the warp bubble in real time');
  await expect(figure.locator('.warp-controls')).toHaveCount(0);
  await expect(figure.getByRole('button')).toHaveCount(0);

  // 2. WebGPU without an adapter: poster stays intact, no canvas, controls are disabled,
  // and alert reports GPU unavailability with Retry.
  const noAdapterPage = await context.newPage();
  try {
    await adapterlessWebGpu(noAdapterPage);
    await noAdapterPage.goto('/voyage.html');
    const noAdapterFigure = noAdapterPage.locator('figure.warp-orbit');
    await expect(noAdapterFigure).toHaveAttribute('data-state', 'failed');
    await expect(noAdapterFigure.getByRole('alert')).toContainText('GPU unavailable (no GPU adapter)');
    await expect(noAdapterFigure.getByRole('button', { name: 'Retry' })).toBeVisible();
    const noAdapterPoster = noAdapterFigure.locator('img.warp-poster');
    await expect(noAdapterPoster).toBeVisible();
    expect(await noAdapterPoster.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1280);
    await expect(noAdapterFigure.locator('canvas')).toBeHidden();
    await expect(noAdapterFigure.locator('fieldset.warp-controls')).toHaveAttribute('disabled', '');
    await expect(noAdapterFigure.getByRole('button', { name: 'Rear view (180°)' })).toBeDisabled();
    await expect(noAdapterFigure.getByLabel('Flight time')).toBeDisabled();
    await expect(noAdapterFigure.getByLabel('Bubble radius')).toBeDisabled();
    expect(await adapterRequests(noAdapterPage)).toBe(1);

    // 3. Missing voyage scene file: poster stays intact with scene-error alert and no GPU request.
    await noAdapterPage.route('**/demo/voyage.json', (route) => route.fulfill({ status: 404 }));
    await noAdapterPage.goto('/voyage.html');
    await expect(noAdapterFigure).toHaveAttribute('data-state', 'failed');
    await expect(noAdapterFigure.getByRole('alert')).toContainText(
      'The scene demo/voyage.json cannot be rendered live (HTTP 404)',
    );
    await expect(noAdapterPoster).toBeVisible();
    expect(await noAdapterPoster.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1280);
    await expect(noAdapterFigure.locator('canvas')).toHaveCount(0);
    await expect(noAdapterFigure.locator('.warp-controls')).toHaveCount(0);
    expect(await adapterRequests(noAdapterPage)).toBe(0);
  } finally {
    await noAdapterPage.close();
  }
});

// Value: protects=a reader without WebGPU sees both pictures of the telescope section on black-hole.html, side by side at one size on a desktop and one under the other on a phone, the published image with its credit; fails_when=a still or a published image is missing from the build, the two pictures get different sizes, or the page scrolls sideways; why_new=the section moved to black-hole.html; seam=the built page in Chromium without navigator.gpu; no_claim=the live picture (webgpu.spec.ts)
test('telescope section on black-hole.html: both pictures at one scale, with stills and credit', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/black-hole.html');
  const figure = page.locator('figure.warp-telescope');
  await figure.scrollIntoViewIfNeeded();
  await expect(figure).toHaveAttribute('data-state', 'unsupported');
  const pictures = figure.locator('img');
  await expect(pictures).toHaveCount(2);
  const boxes = async () => [(await pictures.nth(0).boundingBox())!, (await pictures.nth(1).boundingBox())!];
  for (const target of ['M87*', 'Sagittarius A*']) {
    await figure.getByText(target, { exact: true }).click();
    for (const sharpness of ['Perfect telescope', 'EHT resolution (20 µas)']) {
      await figure.getByRole('button', { name: sharpness }).click();
      for (const picture of await pictures.all()) await expect(picture).toHaveJSProperty('naturalWidth', 720);
    }
  }
  const [ours, real] = await boxes();
  expect(ours.width).toBeCloseTo(real.width, 1);
  expect(ours.y).toBeCloseTo(real.y, 1);
  expect(ours.x + ours.width).toBeLessThan(real.x);
  const sourceBox = (await figure.locator('.warp-source').boundingBox())!;
  const labelBox = (await figure.locator('.warp-label').boundingBox())!;
  expect(sourceBox.y + sourceBox.height).toBeLessThanOrEqual(labelBox.y + 1);
  await expect(figure.getByRole('link', { name: 'EHT Collaboration' })).toBeVisible();

  await page.setViewportSize({ width: 390, height: 900 });
  await figure.scrollIntoViewIfNeeded();
  const [above, below] = await boxes();
  expect(above.width).toBeCloseTo(below.width, 1);
  expect(above.y + above.height).toBeLessThan(below.y);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});

// Value: protects=landing page demo cards, Under the hood links (engine, editor, validation, GitHub), mobile stacking, stretched-card click, and no sideways scroll; fails_when=demo or project cards/links go missing, stills fail to load, mobile stacks overlap, stretched link breaks, or page overflows horizontally; why_new=extended existing landing test to cover Under the hood links, mobile featured stacking, and stretched-card click navigation; seam=none; no_claim=external GitHub links are reachable (only href attributes checked)
test('landing page presents the project and the eight demos in order with loaded stills', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/');
  await expect(
    page.getByRole('heading', { level: 1, name: 'A visual exploration of spacetime manipulation' }),
  ).toBeVisible();

  const cards = page.locator('article.demo-card');
  await expect(cards).toHaveCount(8);
  const expected = [
    { href: 'voyage.html', img: 'demo/voyage.png', title: /Inside a warp bubble/ },
    { href: 'black-hole.html', img: 'demo/interstellar-physics.png', title: /Fly around a black hole/ },
    { href: 'two-black-holes.html', img: 'demo/two-black-holes.png', title: /Two black holes at once/ },
    { href: 'lattice.html', img: 'demo/lattice.png', title: /Gravity as flowing space/ },
    { href: 'gravitational-wave.html', img: 'demo/gravitational-wave.png', title: /Gravitational waves/ },
    { href: 'wormhole.html', img: 'demo/wormhole.png', title: /Through a wormhole/ },
    { href: 'hole-to-wormhole.html', img: 'demo/hole-to-wormhole.png', title: /From black hole to wormhole/ },
    { href: 's4.html', img: 'demo/s4/papoose.png', title: /The S4 hover test/ },
  ];
  for (let i = 0; i < expected.length; i += 1) {
    const card = cards.nth(i);
    await expect(card.locator('a.demo-link')).toHaveAttribute('href', expected[i].href);
    await expect(card.locator('h3')).toHaveText(expected[i].title);
    const img = card.locator('img');
    await expect(img).toBeVisible();
    await expect(img).toHaveAttribute('src', expected[i].img);
    await expect(img).toHaveJSProperty('naturalWidth', 1280);
  }

  // On desktop the featured card sits side by side with zero overlap between
  // its 16:9 image frame and its text column.
  const featuredMedia = (await cards.first().locator('.demo-media').boundingBox())!;
  const featuredBody = (await cards.first().locator('.demo-body').boundingBox())!;
  expect(featuredMedia.x + featuredMedia.width).toBeLessThanOrEqual(featuredBody.x + 1);

  // The S4 card links directly to the documentary website and IMDb listing above the stretched card link.
  const s4Card = cards.nth(7);
  await expect(s4Card.getByRole('link', { name: 'S4: The Bob Lazar Story' })).toHaveAttribute(
    'href',
    'https://projectgravitaur.com/',
  );
  await expect(s4Card.getByRole('link', { name: 'IMDb' })).toHaveAttribute(
    'href',
    'https://www.imdb.com/title/tt37605896/',
  );

  // Under the hood cards link to the two explainers, editor, validation report, and GitHub.
  const projectCards = page.locator('article.project-card');
  await expect(projectCards).toHaveCount(4);
  await expect(page.getByRole('link', { name: /Watch the rays/ })).toHaveAttribute('href', 'raytracing.html');
  await expect(page.getByRole('link', { name: /Read the explainer/ })).toHaveAttribute('href', 'engine.html');
  await expect(page.getByRole('link', { name: /Open the editor/ })).toHaveAttribute('href', 'editor.html');
  await expect(page.getByRole('link', { name: /Validation report/ })).toHaveAttribute(
    'href',
    'https://github.com/ungerik/warp-sim/blob/main/docs/validation.md',
  );
  await expect(page.getByRole('link', { name: /GitHub/ })).toHaveAttribute(
    'href',
    'https://github.com/ungerik/warp-sim',
  );

  for (const width of [390, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const scroll = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(scroll, `${width}px: no sideways scroll`).toBeLessThanOrEqual(width);
  }

  // On mobile (390px) the featured card stacks its image above its body without overlap.
  await page.setViewportSize({ width: 390, height: 900 });
  const mobileMedia = (await cards.first().locator('.demo-media').boundingBox())!;
  const mobileBody = (await cards.first().locator('.demo-body').boundingBox())!;
  expect(mobileMedia.y + mobileMedia.height).toBeLessThanOrEqual(mobileBody.y + 1);

  // Clicking the non-heading CTA area follows the stretched .demo-link::after overlay.
  const featuredCta = cards.first().locator('.demo-cta');
  await featuredCta.scrollIntoViewIfNeeded();
  const ctaBox = (await featuredCta.boundingBox())!;
  await page.mouse.click(ctaBox.x + ctaBox.width / 2, ctaBox.y + ctaBox.height / 2);
  await expect(page).toHaveURL(/\/voyage\.html$/);
  await expect(page.getByRole('heading', { level: 1, name: /Inside a warp bubble/ })).toBeVisible();
});

// Value: protects=every page uses the same SiteNav (.product) header and closes its main column with the SiteFooter copyright note linking unger.software, identical main column width, h1 typography/position, and first-paragraph layout/measure across all pages, with clean navigation and non-overlapping 390px wrap; fails_when=any page diverges in nav/h1/first-paragraph x/y/width/typography, omits a section link or the footer, points Black hole to the wrong href, or overflows horizontally; why_new=updated after unifying editor.html header and index/engine/editor column width & intro layout with the demo pages; seam=none; no_claim=live WebGPU rendering
test('every page shares the same header, column width, and first-paragraph layout', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  const pages = [
    { url: '/', current: 'warp-sim', contentSelector: 'section.landing-section' },
    { url: '/voyage.html', current: 'Warp voyage', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/black-hole.html', current: 'Black hole', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/two-black-holes.html', current: 'Two black holes', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/lattice.html', current: 'Flowing space', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/gravitational-wave.html', current: 'Waves', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/wormhole.html', current: 'Wormhole', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/hole-to-wormhole.html', current: 'Hole to wormhole', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/s4.html', current: 'S4 hover', contentSelector: 'figure.warp-orbit .warp-orbit-frame' },
    { url: '/raytracing.html', current: 'Ray tracing', contentSelector: 'figure.rays-figure' },
    { url: '/engine.html', current: 'Engine', contentSelector: 'figure.engine-figure' },
    { url: '/editor.html', current: 'Editor', contentSelector: '.ed-shell' },
  ];
  const navTargets = [
    { label: 'warp-sim', href: './' },
    { label: 'Warp voyage', href: 'voyage.html' },
    { label: 'Black hole', href: 'black-hole.html' },
    { label: 'Two black holes', href: 'two-black-holes.html' },
    { label: 'Flowing space', href: 'lattice.html' },
    { label: 'Waves', href: 'gravitational-wave.html' },
    { label: 'Wormhole', href: 'wormhole.html' },
    { label: 'Hole to wormhole', href: 'hole-to-wormhole.html' },
    { label: 'S4 hover', href: 's4.html' },
    { label: 'Ray tracing', href: 'raytracing.html' },
    { label: 'Engine', href: 'engine.html' },
    { label: 'Editor', href: 'editor.html' },
  ];

  await page.setViewportSize({ width: 1440, height: 900 });
  type PageMetrics = {
    url: string;
    scrollWidth: number;
    columnLeft: number;
    columnWidth: number;
    navLeft: number;
    navTop: number;
    navFont: string;
    h1Left: number;
    h1Top: number;
    h1FontSize: string;
    h1FontFamily: string;
    pLeft: number;
    pGapFromH1: number;
    pWidth: number;
    pFontSize: string;
    pLineHeight: string;
    pFontFamily: string;
    contentLeft: number;
    contentWidth: number;
  };
  const measured: PageMetrics[] = [];

  for (const entry of pages) {
    await page.goto(entry.url);
    const nav = page.locator('nav.product[aria-label="Site"]');
    await expect(nav, entry.url).toBeVisible();
    await expect(nav.locator('[aria-current="page"]'), entry.url).toHaveText(entry.current);
    for (const target of navTargets) {
      if (target.label === entry.current) continue;
      const link = nav.getByRole('link', { name: target.label, exact: true });
      await expect(link, `${entry.url} -> ${target.label}`).toBeVisible();
      await expect(link, `${entry.url} -> ${target.label} href`).toHaveAttribute('href', target.href);
    }
    const footer = page.locator('main > footer.site-footer:last-child');
    await expect(footer, `${entry.url} footer`).toContainText('© Erik Unger');
    await expect(footer.getByRole('link', { name: 'unger.software' }), `${entry.url} footer link`).toHaveAttribute(
      'href',
      'https://unger.software',
    );

    const metrics = await page.evaluate(({ url, contentSelector }) => {
      const main = document.querySelector('main')!;
      const mainCs = getComputedStyle(main);
      const navEl = document.querySelector('nav.product[aria-label="Site"]')!;
      const h1 = main.querySelector(':scope > h1')!;
      const p = main.querySelector(':scope > p')!;
      const content = main.querySelector(contentSelector)!;
      const mainRect = main.getBoundingClientRect();
      const padLeft = parseFloat(mainCs.paddingLeft);
      const padRight = parseFloat(mainCs.paddingRight);
      const navRect = navEl.getBoundingClientRect();
      const h1Rect = h1.getBoundingClientRect();
      const pRect = p.getBoundingClientRect();
      const contentRect = content.getBoundingClientRect();
      const navCs = getComputedStyle(navEl);
      const h1Cs = getComputedStyle(h1);
      const pCs = getComputedStyle(p);
      return {
        url,
        scrollWidth: document.documentElement.scrollWidth,
        columnLeft: mainRect.left + padLeft,
        columnWidth: main.clientWidth - padLeft - padRight,
        navLeft: navRect.left,
        navTop: navRect.top,
        navFont: `${navCs.fontSize} ${navCs.fontFamily}`,
        h1Left: h1Rect.left,
        h1Top: h1Rect.top,
        h1FontSize: h1Cs.fontSize,
        h1FontFamily: h1Cs.fontFamily,
        pLeft: pRect.left,
        pGapFromH1: pRect.top - h1Rect.bottom,
        pWidth: pRect.width,
        pFontSize: pCs.fontSize,
        pLineHeight: pCs.lineHeight,
        pFontFamily: pCs.fontFamily,
        contentLeft: contentRect.left,
        contentWidth: contentRect.width,
      };
    }, entry);
    expect(metrics.scrollWidth, `${entry.url} 1440px: no sideways scroll`).toBeLessThanOrEqual(1440);
    expect(Math.abs(metrics.pWidth - metrics.columnWidth), `${entry.url}: first <p> spans full column`).toBeLessThanOrEqual(1);
    expect(Math.abs(metrics.contentLeft - metrics.columnLeft), `${entry.url}: main content aligns with column left`).toBeLessThanOrEqual(1);
    expect(Math.abs(metrics.contentWidth - metrics.columnWidth), `${entry.url}: main content spans full column`).toBeLessThanOrEqual(1);
    measured.push(metrics);
  }

  const baseline = measured[0];
  for (const m of measured.slice(1)) {
    expect(Math.abs(m.columnLeft - baseline.columnLeft), `${m.url}: column left matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(Math.abs(m.columnWidth - baseline.columnWidth), `${m.url}: column width matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(Math.abs(m.navLeft - baseline.navLeft), `${m.url}: nav left matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(Math.abs(m.navTop - baseline.navTop), `${m.url}: nav top matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(m.navFont, `${m.url}: nav font matches ${baseline.url}`).toBe(baseline.navFont);
    expect(Math.abs(m.h1Left - baseline.h1Left), `${m.url}: h1 left matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(Math.abs(m.h1Top - baseline.h1Top), `${m.url}: h1 top matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(m.h1FontSize, `${m.url}: h1 font-size matches ${baseline.url}`).toBe(baseline.h1FontSize);
    expect(m.h1FontFamily, `${m.url}: h1 font-family matches ${baseline.url}`).toBe(baseline.h1FontFamily);
    expect(Math.abs(m.pLeft - baseline.pLeft), `${m.url}: first <p> left matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(Math.abs(m.pGapFromH1 - baseline.pGapFromH1), `${m.url}: h1-to-p gap matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(Math.abs(m.pWidth - baseline.pWidth), `${m.url}: first <p> rendered width matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(m.pFontSize, `${m.url}: first <p> font-size matches ${baseline.url}`).toBe(baseline.pFontSize);
    expect(m.pLineHeight, `${m.url}: first <p> line-height matches ${baseline.url}`).toBe(baseline.pLineHeight);
    expect(m.pFontFamily, `${m.url}: first <p> font-family matches ${baseline.url}`).toBe(baseline.pFontFamily);
    expect(Math.abs(m.contentLeft - baseline.contentLeft), `${m.url}: content left matches ${baseline.url}`).toBeLessThanOrEqual(1);
    expect(Math.abs(m.contentWidth - baseline.contentWidth), `${m.url}: content width matches ${baseline.url}`).toBeLessThanOrEqual(1);
  }

  // At 390px, SiteNav wraps cleanly without overflow or vertical hit-box overlap on editor.html and /,
  // and clicking nav links navigates accurately.
  await page.setViewportSize({ width: 390, height: 900 });
  for (const url of ['/editor.html', '/']) {
    await page.goto(url);
    const scroll = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(scroll, `${url} 390px: no sideways scroll`).toBeLessThanOrEqual(390);
    const siteNavLinks = page.locator('nav.product a');
    await expect(siteNavLinks).toHaveCount(navTargets.length - 1);
    const siteNavBoxes = await siteNavLinks.evaluateAll((els) =>
      els.map((el) => {
        const r = el.getBoundingClientRect();
        return { label: el.textContent ?? '', left: r.left, right: r.right, top: r.top, bottom: r.bottom };
      }),
    );
    const distinctRows = new Set(siteNavBoxes.map((b) => Math.round(b.top)));
    expect(distinctRows.size, `${url} 390px: wraps across multiple rows`).toBeGreaterThan(1);
    for (let i = 0; i < siteNavBoxes.length; i += 1) {
      expect(siteNavBoxes[i].right, `${url} 390px: "${siteNavBoxes[i].label}" stays in viewport`).toBeLessThanOrEqual(390);
      for (let j = i + 1; j < siteNavBoxes.length; j += 1) {
        const a = siteNavBoxes[i];
        const b = siteNavBoxes[j];
        const horizOverlap = Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1;
        const vertOverlap = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
        expect(horizOverlap && vertOverlap, `${url} 390px: "${a.label}" overlaps "${b.label}"`).toBe(false);
      }
    }
  }

  // Click navigation from editor.html -> black-hole.html and from / lower-half row-1 link -> voyage.html.
  await page.goto('/editor.html');
  await page.locator('nav.product').getByRole('link', { name: 'Black hole', exact: true }).click();
  await expect(page).toHaveURL(/\/black-hole\.html$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Fly around a black hole' })).toBeVisible();

  await page.goto('/');
  const voyageNavLink = page.locator('nav.product').getByRole('link', { name: 'Warp voyage', exact: true });
  const voyageBox = (await voyageNavLink.boundingBox())!;
  await page.mouse.click(voyageBox.x + voyageBox.width / 2, voyageBox.y + voyageBox.height * 0.75);
  await expect(page).toHaveURL(/\/voyage\.html$/);
  await expect(page.getByRole('heading', { level: 1, name: /Inside a warp bubble/ })).toBeVisible();
});
