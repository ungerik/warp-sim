// The site without a usable GPU (runs in CI): the oracle's poster is shown
// first, a browser without WebGPU gets the labelled poster and no canvas, a
// browser whose WebGPU offers no adapter gets the failure label with a
// Retry, and a figure below the fold is not activated until scrolled to.

import { expect, type Page, test } from '@playwright/test';

const figures = (page: Page) => page.locator('figure.warp-figure');

test('the poster is there before anything else', async ({ page }) => {
  await page.addInitScript(() => {
    // Hide WebGPU so nothing replaces the poster.
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.goto('/');
  const first = figures(page).first();
  const poster = first.locator('img.warp-poster');
  await expect(poster).toBeVisible();
  await expect(poster).toHaveAttribute('src', 'images/black-hole-oracle.png');
  expect(await poster.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(320);
  await expect(first.locator('.warp-source')).toHaveText('f64 oracle still');
});

test('without WebGPU the poster stays, labelled, and no canvas is shown', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await page.goto('/');
  for (const figure of await figures(page).all()) {
    await expect(figure).toHaveAttribute('data-state', 'unsupported');
    await expect(figure.getByRole('status')).toContainText('WebGPU is not available');
    await expect(figure.locator('canvas')).toBeHidden();
  }
});

test('WebGPU without an adapter: failure label, Retry, and lazy activation', async ({ page }) => {
  await page.addInitScript(() => {
    // A WebGPU that exists but offers no adapter, as on a machine with no
    // usable GPU; it counts the requests.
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
  await page.goto('/');
  const [first, second] = await figures(page).all();
  await expect(first).toHaveAttribute('data-state', 'failed');
  await expect(first.getByRole('alert')).toContainText('GPU unavailable (no GPU adapter)');
  await expect(first.locator('img.warp-poster')).toBeVisible();
  const requests = () => page.evaluate(() => (navigator.gpu as unknown as { requests: number }).requests);
  expect(await requests()).toBe(1);

  // The second figure is below the fold: not activated yet.
  await expect(second).toHaveAttribute('data-state', 'poster');

  await first.getByRole('button', { name: 'Retry' }).click();
  await expect.poll(requests).toBe(2);
  await expect(first).toHaveAttribute('data-state', 'failed');

  await second.scrollIntoViewIfNeeded();
  await expect(second).toHaveAttribute('data-state', 'failed');
  expect(await requests()).toBe(3);
});
