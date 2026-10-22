// The site on a real GPU (local only, WARP_GPU_TESTS=1, decision D7 B): the
// black-hole figure renders live to done and its pixels are the oracle
// poster's, on a canvas with premultiplied alpha; one live canvas at a time,
// the device of the figure that gave up the slot destroyed; the device-lost
// drill falls back to the labelled poster and Retry renders it again.

import { writeFileSync } from 'node:fs';

import { expect, type Locator, type Page, test } from '@playwright/test';

const figures = (page: Page) => page.locator('figure.warp-figure');

/**
 * The share of pixels where the canvas, as shown on screen, differs from the
 * poster. A WebGPU canvas's drawing buffer expires once presented, so the
 * canvas cannot be read back from script; the screenshot is what the reader
 * sees. The figure is laid out at the image's size (one CSS pixel per image
 * pixel at a device scale factor of 1) with its poster and source label
 * hidden, so a pixel the GPU did not draw shows the white page and counts as
 * different.
 */
async function differingShare(page: Page, figure: Locator): Promise<number> {
  await page.addStyleTag({
    content:
      '.warp-figure { width: 320px } .warp-poster, .warp-source { visibility: hidden }',
  });
  const canvas = figure.locator('canvas');
  const box = await canvas.boundingBox();
  const size = await canvas.evaluate((c: HTMLCanvasElement) => [c.width, c.height]);
  if (!box) throw new Error('the canvas is not laid out');
  // Exactly the image's pixels: the box can round to a pixel more.
  const clip = { x: Math.round(box.x), y: Math.round(box.y), width: size[0], height: size[1] };
  const png = await page.screenshot({ clip });
  if (process.env.WARP_SIM_SAVE_SHOT) writeFileSync(process.env.WARP_SIM_SAVE_SHOT, png);
  const shot = png.toString('base64');
  return figure.evaluate(async (element, shot) => {
    const decode = async (src: string) => {
      const img = new Image();
      img.src = src;
      await img.decode();
      const c = document.createElement('canvas');
      c.width = img.naturalWidth;
      c.height = img.naturalHeight;
      const ctx = c.getContext('2d')!;
      ctx.drawImage(img, 0, 0);
      return ctx.getImageData(0, 0, c.width, c.height);
    };
    const live = await decode(`data:image/png;base64,${shot}`);
    const poster = await decode(element.querySelector('img')!.src);
    if (live.width !== poster.width || live.height !== poster.height) {
      throw new Error(`screenshot ${live.width}x${live.height}, poster ${poster.width}x${poster.height}`);
    }
    let differ = 0;
    const [a, b] = [live.data, poster.data];
    for (let i = 0; i < a.length; i += 4) {
      if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2]) differ += 1;
    }
    return differ / (a.length / 4);
  }, shot);
}

test('the black hole renders live, pixel for pixel the oracle still', async ({ page }) => {
  await page.goto('/');
  const first = figures(page).first();
  await expect(first).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await expect(first.locator('canvas')).toBeVisible();
  await expect(first.locator('.warp-source')).toHaveText('f32 GPU, live');
  // Untraced pixels are transparent, so the poster shows through them.
  const alphaMode = await first
    .locator('canvas')
    .evaluate((c: HTMLCanvasElement) => c.getContext('webgpu')?.getConfiguration()?.alphaMode);
  expect(alphaMode).toBe('premultiplied');
  const share = await differingShare(page, first);
  console.log(`live canvas vs oracle poster: ${(100 * share).toFixed(3)} % of pixels differ`);
  // The GPU column matches the oracle's colours on every pixel of this
  // scene natively (docs/validation.md); a browser's shader compiler may
  // round differently on a handful of grid-line pixels.
  expect(share).toBeLessThan(0.001);
});

test('one live canvas at a time', async ({ page }) => {
  await page.addInitScript(() => {
    // Counts destroyed devices: a figure without the slot holds none.
    const destroy = GPUDevice.prototype.destroy;
    const w = window as unknown as { destroyed: number };
    w.destroyed = 0;
    GPUDevice.prototype.destroy = function () {
      w.destroyed += 1;
      return destroy.call(this);
    };
  });
  await page.goto('/');
  const [first, second] = await figures(page).all();
  await expect(first).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  const destroyed = () => page.evaluate(() => (window as unknown as { destroyed: number }).destroyed);
  expect(await destroyed()).toBe(0);
  await second.scrollIntoViewIfNeeded();
  await expect(second).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await expect(first).toHaveAttribute('data-state', 'poster');
  await expect(first.locator('canvas')).toBeHidden();
  expect(await destroyed()).toBe(1);
});

test('a lost device falls back to the poster, and Retry renders again', async ({ page }) => {
  await page.goto('/');
  const first = figures(page).first();
  await expect(first).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await first.evaluate((element) =>
    (element as HTMLElement & { warpSimLoseDevice: () => void }).warpSimLoseDevice(),
  );
  await expect(first).toHaveAttribute('data-state', 'failed', { timeout: 5_000 });
  await expect(first.getByRole('alert')).toContainText('device lost');
  await expect(first.locator('img.warp-poster')).toBeVisible();
  await first.getByRole('button', { name: 'Retry' }).click();
  await expect(first).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
});

// Qualifies the live canvas's batch size and dispatch budget on this
// browser (TODOS.md): while the GPU traces a full-HD and a 4K frame, the
// page keeps painting, no frame longer than 50 ms (three frames at 60 Hz;
// the M5 Pro's longest is about 17 ms), far from a browser's GPU watchdog
// (seconds).
for (const size of ['1920x1080', '3840x2160']) {
  test(`the page stays responsive while a ${size} frame renders`, async ({ page }) => {
    await page.addInitScript(() => {
      // Every animation frame's start, and when the figure changed state,
      // on the page's clock.
      const record = { frames: [] as number[], states: {} as Record<string, number> };
      (window as unknown as { record: typeof record }).record = record;
      const tick = (now: number) => {
        record.frames.push(now);
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
      new MutationObserver(() => {
        const state = document.querySelector('figure')?.getAttribute('data-state');
        if (state && !(state in record.states)) record.states[state] = performance.now();
      }).observe(document, { subtree: true, attributes: true, attributeFilter: ['data-state'] });
    });
    await page.goto(`/?scene=sizes/black-hole-${size}.json`);
    const figure = figures(page).first();
    await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 60_000 });
    type Recorded = { frames: number[]; states: { [state: string]: number } };
    const { frames, states }: Recorded = await page.evaluate(
      () => (window as unknown as { record: Recorded }).record,
    );
    const [live, done] = [states.live, states.done];
    expect(live, 'the figure went live').toBeDefined();
    expect(done, 'the figure finished').toBeDefined();
    // Frame-to-frame gaps from the last frame before going live (the
    // start's own work on the main thread counts) to the first frame after
    // done.
    const first = frames.findIndex((t) => t >= live);
    const after = frames.findIndex((t) => t > done);
    expect(after, 'a frame painted after done').toBeGreaterThan(0);
    const span = frames.slice(Math.max(0, first - 1), after + 1);
    const gaps: number[] = span.slice(1).map((t, i) => t - span[i]);
    expect(gaps.length, 'frames painted while tracing').toBeGreaterThanOrEqual(2);
    const longest = Math.max(...gaps);
    console.log(
      `${size}: live ${live.toFixed(0)} ms after navigation, traced in ${(done - live).toFixed(0)} ms; ${gaps.length} frames from the last before live to the first after done, longest ${longest.toFixed(1)} ms`,
    );
    expect(longest).toBeLessThan(50);
  });
}
