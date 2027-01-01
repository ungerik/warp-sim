// Demo 1 with the reader's own picture as its sky, on a real GPU (local only,
// WARP_GPU_TESTS=1, decision D7 B): a chosen, a dropped and a webcam picture
// each become the sky; none of the three sends anything over the network or
// leaves anything in the browser's storage; the webcam starts only on a click
// and stops when the page is hidden or the figure is out of view; and "Save
// picture" saves the picture shown.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { expect, type Page, type Request, test } from '@playwright/test';

import { BUILT_IN } from '../../src/live/sky-photo';
import { demo, settledRevision } from './figures';

const assets = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'public/demo/photo-sky/assets');
const [panorama, photo] = BUILT_IN.map((picture) => join(assets, `${picture.asset}.jpg`));

const button = (page: Page, name: string) => demo(page).getByRole('button', { name, exact: true });
const panoramaSwitch = (page: Page) => demo(page).getByLabel('It is a 360° panorama');

/** Opens the page and waits for Demo 1's first picture. */
async function open(page: Page): Promise<string> {
  await page.goto('/black-hole.html');
  return settledRevision(demo(page));
}

/** Waits for a complete picture of another revision than `before`. */
async function next(page: Page, before: string): Promise<string> {
  await expect(demo(page)).not.toHaveAttribute('data-revision', before);
  return settledRevision(demo(page));
}

/** Picks `file` with the "Your picture…" button's file input. */
const pick = (page: Page, file: string) =>
  demo(page).getByLabel('Choose a picture for the sky').setInputFiles(file);

/** The mean of each colour channel over the picture as shown on screen. */
async function meanColour(page: Page): Promise<number[]> {
  const shot = await demo(page).locator('canvas').screenshot();
  return page.evaluate(async (url) => {
    const image = await createImageBitmap(await (await fetch(url)).blob());
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext('2d')!;
    context.drawImage(image, 0, 0);
    const { data } = context.getImageData(0, 0, image.width, image.height);
    const sum = [0, 0, 0];
    for (let i = 0; i < data.length; i += 4) for (let c = 0; c < 3; c += 1) sum[c] += data[i + c];
    return sum.map((s) => s / (data.length / 4));
  }, `data:image/png;base64,${shot.toString('base64')}`);
}

/**
 * Watches the network of a page loaded in full, on which any further request
 * is a picture's doing. The function it gives checks that there was none, and
 * that nothing is in the page's storage.
 */
async function watched(page: Page): Promise<() => Promise<void>> {
  await page.waitForLoadState('networkidle');
  const requests: Request[] = [];
  const sockets: string[] = [];
  page.on('request', (request) => requests.push(request));
  page.on('websocket', (socket) => sockets.push(socket.url()));
  return async () => {
    // `meanColour` reads its screenshot from a data: URL and a save its blob:
    // URL; neither leaves the browser. Nothing else was asked of anyone.
    const sent = requests.filter((request) => !/^(blob|data):/.test(request.url()));
    expect(sent.map((request) => `${request.method()} ${request.url()}`)).toEqual([]);
    expect(sockets).toEqual([]);
    const stored = await page.evaluate(async () => {
      const files: string[] = [];
      for await (const name of (await navigator.storage.getDirectory()).keys()) files.push(name);
      return {
        local: localStorage.length,
        session: sessionStorage.length,
        databases: (await indexedDB.databases()).length,
        caches: (await caches.keys()).length,
        files,
        workers: (await navigator.serviceWorker.getRegistrations()).length,
        cookies: document.cookie,
        url: location.search + location.hash,
      };
    });
    expect(stored).toEqual({
      local: 0,
      session: 0,
      databases: 0,
      caches: 0,
      files: [],
      workers: 0,
      cookies: '',
      url: '',
    });
  };
}

test('a chosen picture becomes the sky, and nothing of it leaves the page', async ({ page }) => {
  const opening = await open(page);
  const dark = await meanColour(page);
  const nothingLeft = await watched(page);

  await pick(page, photo);
  const first = await next(page, opening);
  await expect(button(page, 'Your picture…')).toHaveAttribute('aria-pressed', 'true');
  await expect(demo(page)).toContainText('never uploaded or stored');
  // A daylight photo in place of the night sky.
  const bright = await meanColour(page);
  expect(bright[2]).toBeGreaterThan(dark[2] + 60);

  // A photo is not taken for a panorama, but the reader can say it is one.
  await expect(panoramaSwitch(page)).not.toBeChecked();
  await panoramaSwitch(page).check();
  const asPanorama = await next(page, first);
  await panoramaSwitch(page).uncheck();
  expect(await next(page, asPanorama)).toBe(first);

  // A picture twice as wide as high is taken for a panorama.
  await pick(page, panorama);
  await next(page, first);
  await expect(panoramaSwitch(page)).toBeChecked();

  const [saved] = await Promise.all([page.waitForEvent('download'), button(page, 'Save picture').click()]);
  expect(saved.url()).toMatch(/^blob:/);

  await nothingLeft();
});

test('a picture dropped onto the figure becomes the sky; a file that is none is refused in words', async ({
  page,
}) => {
  const opening = await open(page);
  const nothingLeft = await watched(page);
  const drop = async (bytes: Buffer, name: string, type: string) => {
    const data = await page.evaluateHandle(
      ([base64, name, type]) => {
        const transfer = new DataTransfer();
        const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
        transfer.items.add(new File([bytes], name, { type }));
        return transfer;
      },
      [bytes.toString('base64'), name, type],
    );
    const canvas = demo(page).locator('canvas');
    await canvas.dispatchEvent('dragover', { dataTransfer: data });
    await expect(demo(page)).toHaveAttribute('data-dropping', '');
    await canvas.dispatchEvent('drop', { dataTransfer: data });
    await expect(demo(page)).not.toHaveAttribute('data-dropping', '');
  };
  await drop(Buffer.from('not a picture'), 'notes.txt', 'text/plain');
  await expect(demo(page).getByText('cannot read that file as a picture')).toBeVisible();
  expect(await settledRevision(demo(page))).toBe(opening);

  await drop(readFileSync(photo), 'room.jpg', 'image/jpeg');
  const dropped = await next(page, opening);
  await expect(demo(page).getByText('cannot read that file as a picture')).toHaveCount(0);
  await expect(button(page, 'Your picture…')).toHaveAttribute('aria-pressed', 'true');

  // The stars leave the camera where the picture turned it, Reset takes it
  // back to the opening scene, and the button brings the reader's picture
  // back, its middle behind the hole again.
  await button(page, 'Stars').click();
  const stars = await next(page, dropped);
  expect(stars).not.toBe(opening);
  await button(page, 'Reset').click();
  expect(await next(page, stars)).toBe(opening);
  await button(page, 'Your picture…').click();
  expect(await next(page, opening)).toBe(dropped);
  await nothingLeft();
});

test('Save picture saves the picture on screen, at the size it is rendered', async ({ page }) => {
  const opening = await open(page);
  await button(page, 'Desert panorama').click();
  await next(page, opening);
  const shown = await meanColour(page);
  const size = await demo(page)
    .locator('canvas')
    .evaluate((c: HTMLCanvasElement) => [c.width, c.height]);
  const [download] = await Promise.all([page.waitForEvent('download'), button(page, 'Save picture').click()]);
  expect(download.suggestedFilename()).toBe('warp-sim-black-hole.png');
  const png = readFileSync(await download.path());
  if (process.env.WARP_SIM_SAVE_SHOT) await download.saveAs(process.env.WARP_SIM_SAVE_SHOT);
  // A PNG says its size in bytes 16 to 23.
  expect([png.readUInt32BE(16), png.readUInt32BE(20)]).toEqual(size);
  const saved = await page.evaluate(async (base64) => {
    const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${base64}`)).blob());
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext('2d')!;
    context.drawImage(image, 0, 0);
    const { data } = context.getImageData(0, 0, image.width, image.height);
    const sum = [0, 0, 0, 0];
    for (let i = 0; i < data.length; i += 1) sum[i % 4] += data[i];
    return sum.map((s) => s / (data.length / 4));
  }, png.toString('base64'));
  expect(saved[3]).toBe(255);
  for (const c of [0, 1, 2]) expect(Math.abs(saved[c] - shown[c])).toBeLessThan(2);
  await expect(button(page, 'Save picture')).toBeEnabled();
});

test('the webcam starts on a click, moves the sky, and stops when the page is hidden or the figure out of view', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { cameras: MediaStreamTrack[]; asked: number; hide(): void };
    w.cameras = [];
    w.asked = 0;
    const devices = navigator.mediaDevices;
    const original = devices.getUserMedia.bind(devices);
    devices.getUserMedia = async (constraints) => {
      w.asked += 1;
      const stream = await original(constraints);
      w.cameras.push(...stream.getTracks());
      return stream;
    };
    w.hide = () => {
      Object.defineProperty(document, 'hidden', { value: true, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
      Object.defineProperty(document, 'hidden', { value: false, configurable: true });
    };
  });
  type Cameras = { cameras: MediaStreamTrack[]; asked: number; hide(): void };
  const states = () =>
    page.evaluate(() => (window as unknown as Cameras).cameras.map((t) => `${t.kind} ${t.readyState}`));
  const opening = await open(page);
  expect(await page.evaluate(() => (window as unknown as Cameras).asked)).toBe(0);
  const nothingLeft = await watched(page);

  await button(page, 'Webcam').click();
  await expect(button(page, 'Stop webcam')).toBeVisible();
  // Live: the revision keeps changing with the camera's frames.
  const seen = new Set<string | null>();
  await expect
    .poll(async () => seen.add(await demo(page).getAttribute('data-revision')).size, { timeout: 15_000 })
    .toBeGreaterThan(5);
  expect(await states()).toEqual(['video live']);

  await page.evaluate(() => (window as unknown as Cameras).hide());
  await expect(button(page, 'Webcam')).toBeVisible();
  expect(await states()).toEqual(['video ended']);
  // The last frame stays, traced in full.
  const last = await settledRevision(demo(page));
  expect(last).not.toBe(opening);

  // Its frames leave the numbered grid switched on, and the grid leaves the
  // webcam on: switched off again, the picture is live as before.
  await button(page, 'Webcam').click();
  await expect(button(page, 'Stop webcam')).toBeVisible();
  await demo(page).locator('summary').click();
  const grid = demo(page).getByLabel(/Numbered grid sky/);
  await grid.check();
  // Reaching the switch can scroll the picture out of view, where the figure
  // rests: look at it again.
  const look = () => demo(page).locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  await look();
  const numbered = await settledRevision(demo(page));
  // Several frames later it is still the grid, and still on.
  await page.waitForTimeout(500);
  await expect(grid).toBeChecked();
  await expect(demo(page)).toHaveAttribute('data-revision', numbered);
  expect(await states()).toEqual(['video ended', 'video live']);
  await grid.uncheck();
  await look();
  seen.clear();
  await expect
    .poll(async () => seen.add(await demo(page).getAttribute('data-revision')).size, { timeout: 15_000 })
    .toBeGreaterThan(5);
  await expect(button(page, 'Stop webcam')).toBeVisible();
  expect(await states()).toEqual(['video ended', 'video live']);

  // It stops with another sky, and once the whole figure is out of view;
  // with only the picture scrolled away its controls keep it on.
  await button(page, 'Stars').click();
  await expect(button(page, 'Webcam')).toBeVisible();
  expect(await states()).toEqual(['video ended', 'video ended']);
  await next(page, last);
  await button(page, 'Webcam').click();
  await expect(button(page, 'Stop webcam')).toBeVisible();
  // Before the next figure comes into view and fetches its scene.
  await nothingLeft();
  const canvas = demo(page).locator('canvas');
  await expect(canvas).toHaveCount(1);
  await demo(page).evaluate((figure) => window.scrollBy(0, figure.getBoundingClientRect().bottom - 60));
  await expect(canvas).toHaveCount(0);
  await expect(button(page, 'Stop webcam')).toBeEnabled();
  expect(await states()).toEqual(['video ended', 'video ended', 'video live']);
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  await expect.poll(states).toEqual(['video ended', 'video ended', 'video ended']);
});

test('a shared built-in sky keeps the camera that the reader chose', async ({ page }) => {
  await open(page);
  await button(page, 'Desert panorama').click();
  await expect(page).toHaveURL((url) => url.searchParams.get('sky') === 'panorama');
  await button(page, 'Innermost orbit').click();
  await expect(page).toHaveURL((url) => url.searchParams.get('distance') === '6');
  const shared = await settledRevision(demo(page));
  await page.reload();
  await expect(button(page, 'Desert panorama')).toHaveAttribute('aria-pressed', 'true');
  expect(await settledRevision(demo(page))).toBe(shared);
  await expect(button(page, 'Innermost orbit')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Stars').click();
  await expect(page).toHaveURL((url) => !url.searchParams.has('sky'));
});

test('a shared sky survives a failed download and reload', async ({ page }) => {
  const sky = '**/demo/photo-sky/assets/*.jpg';
  await page.route(sky, (route) => route.fulfill({ status: 503 }));
  await page.goto('/black-hole.html?sky=panorama');
  await expect(demo(page)).toContainText('HTTP 503');
  await expect(page).toHaveURL(/sky=panorama/);
  await page.unroute(sky);
  await page.reload();
  await expect(button(page, 'Desert panorama')).toHaveAttribute('aria-pressed', 'true');
});
