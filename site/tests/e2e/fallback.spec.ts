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
import { EDITOR, READING_ORDER, REPOSITORY, TOPICS, topicOf } from '../../src/siteMap';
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
      page.getByRole('heading', { level: 1, name: 'See what bent space looks like' }),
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
  await page.goto('/space-in-motion.html');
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

// Value: protects=the validation-ladder figure on black-hole.html shows the oracle still, the GPU still, the displacement heatmap and its legend from docs/validation/images/, side by side on desktop and stacked cleanly at phone width with no sideways scroll; fails_when=any generated image is missing from the build, the three panels stop sitting side by side on desktop or fail to stack on phones, or the legend overflows; why_new=the validation-ladder triptych was added to black-hole.html (rest of T10); seam=the built page in Chromium without navigator.gpu; no_claim=the numerical agreement itself (crates/diff/tests/validation_page.rs)
test('validation-ladder figure on black-hole.html: three stills side by side on desktop, stacked on phone', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/black-hole.html');
  const figure = page.locator('figure.validation-ladder');
  await figure.scrollIntoViewIfNeeded();
  const panels = figure.locator('.validation-panel > img');
  await expect(panels).toHaveCount(3);
  for (const [i, src] of [
    'images/black-hole-oracle.png',
    'images/black-hole-gpu.png',
    'images/black-hole-heatmap.png',
  ].entries()) {
    await expect(panels.nth(i)).toHaveAttribute('src', src);
    await expect(panels.nth(i)).toHaveJSProperty('naturalWidth', 320);
  }
  const legend = figure.locator('img.validation-legend');
  await expect(legend).toHaveAttribute('src', 'images/heatmap-legend.svg');
  await expect(legend).toHaveJSProperty('naturalWidth', 640);

  const boxes = async () => [
    (await panels.nth(0).boundingBox())!,
    (await panels.nth(1).boundingBox())!,
    (await panels.nth(2).boundingBox())!,
  ];
  const [oracle, gpu, heatmap] = await boxes();
  expect(oracle.width).toBeCloseTo(gpu.width, 1);
  expect(gpu.width).toBeCloseTo(heatmap.width, 1);
  expect(oracle.y).toBeCloseTo(gpu.y, 1);
  expect(gpu.y).toBeCloseTo(heatmap.y, 1);
  expect(oracle.x + oracle.width).toBeLessThan(gpu.x);
  expect(gpu.x + gpu.width).toBeLessThan(heatmap.x);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(1440);

  await page.setViewportSize({ width: 390, height: 900 });
  await figure.scrollIntoViewIfNeeded();
  const [first, second, third] = await boxes();
  expect(first.width).toBeCloseTo(second.width, 1);
  expect(second.width).toBeCloseTo(third.width, 1);
  expect(first.y + first.height).toBeLessThan(second.y);
  expect(second.y + second.height).toBeLessThan(third.y);
  const legendBox = (await legend.boundingBox())!;
  expect(legendBox.x + legendBox.width).toBeLessThanOrEqual(390);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});

// Value: protects=the home page leads to every page: each topic's cards with their stills, a card pressed anywhere opens its page, and nothing scrolls sideways; fails_when=a card, its still or its link is lost, the link no longer covers the card, or a width overflows; why_new=the home page's cards now come by topic from siteMap.ts; seam=no GPU in the browser; no_claim=external links are reachable (only their addresses are checked)
test('the home page shows every topic with its cards and stills', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'See what bent space looks like' })).toBeVisible();

  const topics = page.locator('section.topic');
  await expect(topics.locator('h2')).toHaveText(TOPICS.map((t) => t.label));
  for (const [i, topic] of TOPICS.entries()) {
    const entries = topic.id === 'how-it-works' ? [...topic.entries, EDITOR] : topic.entries;
    const cards = topics.nth(i).locator('article.card');
    await expect(cards).toHaveCount(entries.length);
    for (const [k, entry] of entries.entries()) {
      const link = cards.nth(k).getByRole('link');
      await expect(link).toHaveText(entry.label);
      await expect(link).toHaveAttribute('href', entry.href);
      const img = cards.nth(k).locator('img');
      await img.scrollIntoViewIfNeeded();
      await expect(img).not.toHaveJSProperty('naturalWidth', 0);
    }
  }

  for (const width of [390, 768, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    const scroll = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(scroll, `${width}px: no sideways scroll`).toBeLessThanOrEqual(width);
  }

  // The link covers its whole card, the still included (`force`: the press
  // is meant to land on what covers the still).
  await topics.first().locator('article.card img').first().click({ force: true });
  await expect(page).toHaveURL(/\/voyage\.html$/);
});

// Value: protects=every page has the same bar, column, heading place and footer, says in the menu where it is, and leads on to the next page; fails_when=a page diverges in the bar, the h1's place or type, the figure's column or the footer; why_new=the bar with the topics' menus replaces the row of tabs; seam=no GPU in the browser; no_claim=live WebGPU rendering
test('every page shares the same bar, column, heading and footer', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const contents: Record<string, string> = {
    'how-it-works.html': 'figure.rays-figure',
    'editor.html': '.ed-shell',
  };
  const measured = [];
  for (const [i, entry] of READING_ORDER.entries()) {
    await page.goto(entry.href);
    const nav = page.getByRole('navigation', { name: 'Site' });
    await expect(nav.locator('summary')).toHaveText(TOPICS.map((t) => t.label));
    await expect(nav.locator('[aria-current="page"]')).toHaveAttribute('href', entry.href);
    await expect(nav.locator('[data-current]')).toHaveText(topicOf(entry.page!)?.label ?? 'Editor');

    const footer = page.locator('main > footer.site-footer:last-child');
    await expect(footer).toContainText('© Erik Unger');
    await expect(footer.getByRole('link', { name: 'unger.software' })).toHaveAttribute('href', 'https://unger.software');
    await expect(footer.getByRole('link', { name: 'source code on GitHub' })).toHaveAttribute('href', REPOSITORY);
    const next = READING_ORDER[i + 1];
    const lead = page.getByRole('navigation', { name: 'Next page' }).getByRole('link');
    if (next) await expect(lead).toHaveAttribute('href', next.href);
    else await expect(lead).toHaveCount(0);

    const content = contents[entry.href] ?? 'figure.warp-orbit .warp-orbit-frame';
    measured.push(
      await page.evaluate((selector) => {
        const main = document.querySelector('main')!;
        const place = (e: Element) => {
          const r = e.getBoundingClientRect();
          return { left: Math.round(r.left), width: Math.round(r.width) };
        };
        const h1 = main.querySelector(':scope > h1')!;
        const type = getComputedStyle(h1);
        return {
          scroll: document.documentElement.scrollWidth,
          sheet: place(main),
          bar: place(document.querySelector('.site-header nav')!),
          heading: { ...place(h1), top: Math.round(h1.getBoundingClientRect().top), font: `${type.fontSize} ${type.fontFamily}` },
          content: place(main.querySelector(selector)!),
        };
      }, content),
    );
    expect(measured[i], entry.href).toEqual(measured[0]);
  }
  expect(measured[0].scroll).toBeLessThanOrEqual(1440);
  // The figure spans the text's column.
  expect(measured[0].content).toEqual({ left: measured[0].heading.left, width: measured[0].heading.width });
});

// Value: protects=the menu works with a mouse: one topic open at a time, its stills load, and its links lead to their pages, also to a part of the page that is open; fails_when=two menus stay open, a menu hangs outside the window, or a part of the page stops under the bar; why_new=the menu is new; seam=no GPU in the browser; no_claim=closing by Escape or a press outside (site-header.test.tsx)
test("the bar's menus open one at a time and lead to their pages", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 800 });
  await page.goto('/voyage.html');
  const nav = page.getByRole('navigation', { name: 'Site' });
  for (const topic of TOPICS) {
    await nav.locator('summary', { hasText: topic.label }).click();
    await expect(nav.locator('details[open] summary')).toHaveText(topic.label);
    const menu = nav.locator('details[open] .site-menu');
    await expect(menu.getByRole('link')).toHaveCount(topic.entries.length);
    await expect(menu.locator('img').first()).toHaveJSProperty('naturalWidth', 960);
    const box = (await menu.boundingBox())!;
    expect(box.x, topic.label).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width, topic.label).toBeLessThanOrEqual(1000);
  }

  await nav.locator('summary', { hasText: 'Black holes' }).click();
  await nav.getByRole('link', { name: /Beside the real image/ }).click();
  await expect(page).toHaveURL(/\/black-hole\.html#telescope$/);
  await nav.locator('summary', { hasText: 'Black holes' }).click();
  await nav.getByRole('link', { name: /Interstellar/ }).click();
  await expect(page).toHaveURL(/\/black-hole\.html#interstellar$/);
  await expect(nav.locator('details[open]')).toHaveCount(0);
  const bar = (await page.locator('.site-header').boundingBox())!;
  await expect
    .poll(async () => (await page.locator('#interstellar').boundingBox())!.y)
    .toBeGreaterThanOrEqual(bar.y + bar.height);
});

// Value: protects=on a phone the topics fold behind the Menu button and every page can be reached with nothing outside the window; fails_when=the button is lost, a link hangs over the edge, or the page scrolls sideways; why_new=the bar folds where the tabs wrapped; seam=no GPU in the browser; no_claim=touch behaviour of a real phone
test('on a narrow screen the topics unfold from the Menu button', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  for (const url of ['/', '/editor.html']) {
    await page.goto(url);
    const nav = page.getByRole('navigation', { name: 'Site' });
    await expect(nav.locator('summary').first()).toBeHidden();
    await nav.getByRole('button', { name: 'Menu' }).click();
    for (const topic of TOPICS) {
      await nav.locator('summary', { hasText: topic.label }).click();
      for (const link of await nav.locator('details[open]').getByRole('link').all()) {
        const box = (await link.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(390);
      }
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  }
  const nav = page.getByRole('navigation', { name: 'Site' });
  await nav.locator('summary', { hasText: 'Wormholes' }).click();
  await nav.getByRole('link', { name: /From black hole to wormhole/ }).click();
  await expect(page).toHaveURL(/\/hole-to-wormhole\.html$/);
});

// Value: protects=the bar and the card to the next page stay inside a very narrow window at a larger text size, on every page; fails_when=the name and the Menu button, or a long word beside the card's picture, no longer fit; why_new=CI's wider fonts pushed the Menu button 2 px out on one page, and nothing looked at the others; seam=Playwright viewport sizes, Chrome's default font size (CDP Page.setFontSizes); no_claim=the rest of each page at these sizes (long DOIs and some readouts reach over the edge)
test('large text in a very narrow window: the bar and the next card fit', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  for (const [font, width] of [[24, 248], [32, 320]] as const) {
    await cdp.send('Page.setFontSizes', { fontSizes: { standard: font, fixed: Math.round((font * 13) / 16) } });
    await page.setViewportSize({ width, height: 900 });
    for (const href of new Set(READING_ORDER.map((e) => e.href.split('#')[0]).filter((h) => !h.startsWith('http')))) {
      await page.goto(`/${href}`);
      const over = await page.evaluate(() =>
        [...document.querySelectorAll('.site-header :is(.site-name, .site-unfold), .next-page :is(a, img, strong, small)')]
          .filter((e) => e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().right > document.documentElement.clientWidth)
          .map((e) => e.className || e.tagName),
      );
      expect(over, `${href} at ${width} px, ${font} px text`).toEqual([]);
    }
  }
});

// Value: protects=the open menu lies over the page in a window too low for a bar that stays (a phone held sideways), and the topics can be reached on a phone with scripts switched off; fails_when=the bar loses its place above the page's pictures there, or only the script can show the topics; why_new=review found both; seam=a context without JavaScript; no_claim=a script that fails to load (the page's cards and the "next" card still lead on)
test('the menu can be used in a low window, and without scripts', async ({ page, browser, baseURL }) => {
  await page.setViewportSize({ width: 800, height: 400 });
  await page.goto('/');
  await page.locator('.site-header summary', { hasText: 'Black holes' }).click();
  const entry = page.locator('details[open] .site-menu a').nth(2);
  // A press lands on the entry, not on a picture over it.
  await entry.click({ trial: true });

  const context = await browser.newContext({ javaScriptEnabled: false, viewport: { width: 390, height: 844 }, baseURL });
  const plain = await context.newPage();
  await plain.goto('/voyage.html');
  await expect(plain.getByRole('button', { name: 'Menu' })).toBeHidden();
  await plain.locator('.site-header summary', { hasText: 'Wormholes' }).click();
  await plain.getByRole('link', { name: /Through a wormhole/ }).click();
  await expect(plain).toHaveURL(/\/wormhole\.html$/);
  await context.close();
});

// Value: protects=the night sky shows, and is loaded, only where the window has room beside the page, and stays where it is while the page scrolls; fails_when=a phone downloads the picture, or it scrolls with the page; why_new=the background is new; seam=none; no_claim=how it looks
test('only a wide window loads the night sky behind the page', async ({ page }) => {
  const loaded: string[] = [];
  page.on('request', (r) => loaded.push(r.url()));
  const sky = () => loaded.filter((u) => /background-[^/]*\.webp$/.test(u)).length;
  await page.setViewportSize({ width: 1024, height: 800 });
  await page.goto('/voyage.html', { waitUntil: 'networkidle' });
  expect(sky()).toBe(0);
  await page.setViewportSize({ width: 1600, height: 900 });
  await expect.poll(sky).toBe(1);
  expect(await page.evaluate(() => getComputedStyle(document.body, '::before').position)).toBe('fixed');
});

// Value: protects=the black hole in the sky behind the pages is seen on the home page and covered on every other one, and a narrow window's home page shows its own picture from edge to edge; fails_when=the sheet, the picture or the space above the sheet moves so that the hole is cut off or peeks out, something hides it, or a wide window loads the hole a second time; why_new=the home page's picture became part of the background; seam=the hole's place as page.css states it; no_claim=how it looks, or windows wider than 2560px, where the picture grows
test('the sky behind the pages shows its black hole on the home page only', async ({ page }) => {
  const loaded: string[] = [];
  page.on('response', (r) => r.ok() && loaded.push(r.url()));
  const heroes = () => loaded.filter((u) => /hero-[^/]*\.webp$/.test(u)).length;
  /** The brightness (0 to 255) of the pixel `x` right of the middle and `y` below the top. */
  const light = async (x: number, y: number) => {
    const middle = (await page.evaluate(() => document.body.clientWidth)) / 2;
    const png = await page.screenshot({ clip: { x: Math.round(middle + x), y, width: 1, height: 1 } });
    return page.evaluate(async (base64) => {
      const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${base64}`)).blob());
      const context = new OffscreenCanvas(1, 1).getContext('2d')!;
      context.drawImage(image, 0, 0);
      const [r, g, b] = context.getImageData(0, 0, 1, 1).data;
      return (r + g + b) / 3;
    }, png.toString('base64'));
  };
  // The ring round the shadow reaches 200px from its centre, which is 290px
  // right of the middle and 290px below the top.
  const hole = { left: 90, right: 490, bottom: 490 };
  const sheet = async (selector: string) => {
    const box = (await page.locator(selector).boundingBox())!;
    const middle = (await page.evaluate(() => document.body.clientWidth)) / 2;
    return { top: box.y, left: box.x - middle, right: box.x + box.width - middle };
  };
  for (const [width, height] of [
    [1280, 720],
    [1470, 830],
    [2560, 1300],
  ] as const) {
    const size = `${width}×${height}`;
    await page.setViewportSize({ width, height });
    await page.goto('/', { waitUntil: 'networkidle' });
    expect((await sheet('main > .sheet')).top, size).toBeGreaterThan(hole.bottom);
    // The black shadow, and left of it the disk where it blazes white.
    expect(await light(290, 250), size).toBeLessThan(8);
    expect(await light(140, 290), size).toBeGreaterThan(180);
    await page.goto('/voyage.html');
    const cover = await sheet('main');
    expect(cover.top, size).toBeLessThan(90);
    expect(cover.left, size).toBeLessThan(hole.left);
    expect(cover.right, size).toBeGreaterThan(hole.right);
  }
  // A tall window enlarges the picture 2400/1440 times; the hole stays 290px
  // right of the middle, and the headline below its disk.
  await page.setViewportSize({ width: 1440, height: 2400 });
  await page.goto('/', { waitUntil: 'networkidle' });
  const scale = 2400 / 1440;
  for (const x of [-90, 90]) expect(await light(290 + x * scale, 250 * scale), `tall, ${x}`).toBeLessThan(8);
  expect((await sheet('.hero h1')).top).toBeGreaterThan(305 * scale);
  expect((await sheet('main > .sheet')).top).toBeGreaterThan(hole.bottom * scale);
  expect(heroes()).toBe(0);

  for (const width of [390, 800, 1100]) {
    await page.setViewportSize({ width, height: 800 });
    await page.goto('/', { waitUntil: 'networkidle' });
    const picture = (await page.locator('.hero-picture').boundingBox())!;
    expect(picture.x).toBe(0);
    expect(picture.width).toBe(await page.evaluate(() => document.body.clientWidth));
  }
  expect(heroes()).toBeGreaterThan(0);
});

// Value: protects=links and bookmarks to the four pages that were merged still arrive, with the ray view they ask for (?debug=); fails_when=a forwarding page drops the query or the part of the page; why_new=the pages were merged; seam=the preview server; no_claim=the deployed host's answers (check-release)
for (const [old, now] of [
  ['lattice.html?debug=rays', 'space-in-motion.html?debug=rays'],
  ['gravitational-wave.html?debug=steps', 'space-in-motion.html?debug=steps#waves'],
  ['raytracing.html', 'how-it-works.html'],
  ['engine.html', 'how-it-works.html#formulas'],
]) {
  test(`the old address ${old} leads to ${now}`, async ({ page, baseURL }) => {
    await page.goto(old);
    await expect(page).toHaveURL(new URL(now, baseURL).href);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  });
}
