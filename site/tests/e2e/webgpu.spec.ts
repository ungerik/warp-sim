// The site on a real GPU (local only, WARP_GPU_TESTS=1, decision D7 B): the
// black-hole figure renders live to done and its pixels are the oracle
// poster's, on a canvas with premultiplied alpha; one live canvas at a time,
// the device of the figure that gave up the slot destroyed; the device-lost
// drill falls back to the labelled poster and Retry renders it again; and
// Demo 1 (task T14): a camera change is a new revision, the same camera
// gives the same frame, and the page keeps painting while the reader drags;
// the Interstellar view's look switch and spin are revisions of its disk;
// and Demo 6 (task T20) renders live on its terrain, its dials are
// revisions, and the same view gives the same frame; its warp bubble
// (task T21) renders a flow past the horizon black without stalling the
// page, and keeps the camera out of a flow faster than light.

import { writeFileSync } from 'node:fs';

import { expect, type Locator, type Page, test } from '@playwright/test';

import { ENDINGS } from '../../src/live/debug';
import { demo, figures, pictureShot, settledRevision, stills } from './figures';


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
  await page.goto('/black-hole.html');
  const first = stills(page).first();
  await first.scrollIntoViewIfNeeded();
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
  await page.goto('/black-hole.html');
  const [first, second] = await figures(page).all();
  await expect(first).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  const destroyed = () => page.evaluate(() => (window as unknown as { destroyed: number }).destroyed);
  expect(await destroyed()).toBe(0);
  // The second figure at the top of the screen: the first has scrolled
  // away and gives the slot up, its device destroyed, and the second
  // takes it.
  await second.evaluate((element) => element.scrollIntoView({ block: 'start' }));
  await expect(second).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await expect(first).toHaveAttribute('data-state', 'poster');
  await expect(first.locator('canvas')).toBeHidden();
  expect(await destroyed()).toBe(1);
});

test('a lost device falls back to the poster, and Retry renders again', async ({ page }) => {
  await page.goto('/black-hole.html');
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
    // The first frame after done closes the span measured; read the record
    // once it has painted, not the instant the state changes.
    await page.waitForFunction(() => {
      const { frames, states } = (window as unknown as { record: Recorded }).record;
      return states.done !== undefined && frames.some((t) => t > states.done);
    });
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

/** Demo 1's revision once its newest revision is traced and shown. */
const settled = (page: Page) => settledRevision(demo(page));

/**
 * The drag cue has played (OrbitView's DragCue): the hand that sweeps over a
 * picture for about two seconds, a second after it first goes live, is in no screenshot
 * of the canvas. A screenshot taken while it still fades shows it, and
 * headless Chrome can stall on one.
 */
async function cuePlayed(figure: Locator): Promise<void> {
  await expect(figure.locator('.warp-drag-cue')).toHaveCount(0, { timeout: 10_000 });
}

/** What Demo 1's canvas shows, as the reader sees it. */
async function shot(page: Page): Promise<Buffer> {
  await cuePlayed(demo(page));
  return pictureShot(demo(page));
}

test('Demo 1: a camera change is a new revision, and the same camera gives the same frame', async ({
  page,
}) => {
  await page.goto('/black-hole.html');
  const figure = demo(page);
  const start = await settled(page);
  expect(start).toMatch(/^[0-9a-f]{64}$/);
  await expect(figure.locator('.warp-source')).toHaveText('f32 GPU, live');
  const first = await shot(page);

  // Dragging orbits the camera: a new revision, previewed, then traced.
  const frame = figure.locator('.warp-orbit-frame');
  const box = (await frame.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 120, box.y + box.height / 2, { steps: 6 });
  await page.mouse.up();
  const dragged = await settled(page);
  expect(dragged).toMatch(/^[0-9a-f]{64}$/);
  expect(dragged).not.toBe(start);
  expect(await shot(page)).not.toEqual(first);
  await expect(figure.locator('.warp-diagnostics')).toContainText(`revision ${dragged.slice(0, 8)}`);

  // Each preset and toggle is a revision of its own; the distance readout
  // keeps its width through them (READOUT_WIDEST), so nothing below moves.
  const readoutWidth = async () => (await figure.locator('.warp-readout').boundingBox())!.width;
  const width = await readoutWidth();
  const seen = new Set([start, dragged]);
  for (const control of ['Photon sphere', 'Near the horizon', 'Far', 'Innermost orbit']) {
    await figure.getByRole('button', { name: control }).click();
    const revision = await settled(page);
    expect(seen.has(revision), control).toBe(false);
    seen.add(revision);
    expect(Math.abs((await readoutWidth()) - width), control).toBeLessThanOrEqual(0.5);
  }
  await figure.getByLabel('Flat space (no black hole)').check();
  expect(seen.has(await settled(page))).toBe(false);
  await expect(figure.locator('.warp-readout')).toContainText('flat space, r = 6.000 M');
  expect(Math.abs((await readoutWidth()) - width), 'flat space').toBeLessThanOrEqual(0.5);
  await figure.getByLabel('Flat space (no black hole)').uncheck();

  // Back to the start: the first revision, and its frame byte for byte.
  await figure.getByRole('button', { name: 'Reset' }).click();
  expect(await settled(page)).toBe(start);
  expect(await shot(page)).toEqual(first);
});

// The showcase's interactive-rate criterion on this browser: while the
// reader drags for about two seconds, each pointer move a new revision, the
// page keeps painting (no frame longer than 50 ms, as for the stills above)
// and the canvas shows the preview; once the drag ends, the full image.
test('Demo 1: the page stays responsive while the reader drags', async ({ page }) => {
  await page.addInitScript(() => {
    const frames: number[] = [];
    (window as unknown as { frames: number[] }).frames = frames;
    const tick = (now: number) => {
      frames.push(now);
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.goto('/black-hole.html');
  const figure = demo(page);
  const start = await settled(page);
  // The FPS readout is HTML over the canvas: on while dragging, no revision.
  // Its switch is in the fold at the figure's end.
  await figure.locator('details.warp-fold > summary').click();
  await figure.getByLabel('Show FPS', { exact: true }).check();
  // The fold is far enough below that the picture has left the screen.
  await figure.locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  await expect(figure.locator('.warp-fps')).toContainText('idle: the picture is complete');
  expect(await figure.getAttribute('data-revision')).toBe(start);
  // The box keeps its size from the two lines at rest to the four while
  // steering (FPS_LINES, FPS_LINE_CHARS).
  const idleBox = (await figure.locator('.warp-fps').boundingBox())!;
  let steeringBox: { width: number; height: number } | undefined;
  const frame = figure.locator('.warp-orbit-frame');
  // Checking the box scrolled the page to it, below the picture.
  await frame.scrollIntoViewIfNeeded();
  const box = (await frame.boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  const begin = await page.evaluate(() => performance.now());
  let previewed = false;
  // The readout, read every tenth move: the newest reading that measured
  // anything (a move after a pause starts the statistics again) and the
  // highest picture rate read.
  let readout = '';
  let fastest = 0;
  for (let i = 1; i <= 180; i++) {
    await page.mouse.move(x + 200 * Math.sin(i / 15), y + 60 * Math.sin(i / 23));
    if (i % 10 === 0) {
      previewed ||= (await figure.locator('.warp-source').textContent())?.includes('preview') ?? false;
      const text = (await figure.locator('.warp-fps').textContent()) ?? '';
      const rate = text.match(/([\d.]+) fps · min/);
      if (rate) {
        readout = text;
        fastest = Math.max(fastest, Number(rate[1]));
        steeringBox ??= (await figure.locator('.warp-fps').boundingBox())!;
      }
    }
  }
  const end = await page.evaluate(() => performance.now());
  await page.mouse.up();
  console.log(`FPS readout while dragging: ${readout}; at most ${fastest} pictures/s`);
  expect(readout).toMatch(/^[\d.]+ fps · min 60/);
  expect(readout).toMatch(/screen \d+ Hz/);
  expect(readout).toMatch(/longest frame [\d.]+ ms/);
  expect(readout).toMatch(/preview \d+×\d+ of \d+×\d+/);
  expect(Math.abs(steeringBox!.width - idleBox.width), 'the FPS box keeps its width').toBeLessThanOrEqual(1);
  expect(Math.abs(steeringBox!.height - idleBox.height), 'the FPS box keeps its height').toBeLessThanOrEqual(1);
  expect(previewed, 'the source line said the view changes while dragging').toBe(true);
  // The previews' size follows the GPU so that one arrives about every
  // frame (budget.ts), against about one every second frame with a single
  // preview session.
  // gstack-timing-ok: the showcase's interactive-rate criterion, measured on the local GPU (decision D7 B), not a flake bound
  expect(fastest).toBeGreaterThan(45);
  expect(await settled(page)).not.toBe(start);
  const frames: number[] = await page.evaluate(() => (window as unknown as { frames: number[] }).frames);
  const during = frames.filter((t) => t >= begin && t <= end);
  const gaps = during.slice(1).map((t, i) => t - during[i]);
  const longest = Math.max(...gaps);
  console.log(
    `dragging for ${(end - begin).toFixed(0)} ms: ${during.length} frames, longest ${longest.toFixed(1)} ms`,
  );
  expect(during.length, 'frames painted while dragging').toBeGreaterThan(30);
  // gstack-timing-ok: the showcase's interactive-rate criterion, measured on the local GPU (decision D7 B), not a flake bound
  expect(longest).toBeLessThan(50);
});

// Value: protects=on a laptop window the views under Demo 1's picture, with the drag hint on their last line, stay on the first screen while the picture shares the page's unified content width; fails_when=the column grows too tall for 1470×830 or the picture drifts away from the page's content width; why_new=updated from earlier breakout assertion after unifying one content width over the scrollable area; seam=Playwright's viewport sizes; no_claim=every window size (at 1280×720 the column alone already reaches past the first screen)
test('Demo 1: the drag hint is on the first screen of a laptop window', async ({ page }) => {
  for (const [width, height] of [
    [1440, 900],
    [1470, 830],
  ]) {
    const size = `${width}×${height}`;
    await page.setViewportSize({ width, height });
    await page.goto('/black-hole.html');
    const figure = demo(page);
    await expect(figure.getByText('Drag the picture to fly around')).toHaveAttribute('data-shown', 'true');
    const hint = (await figure.getByText('Drag the picture to fly around').boundingBox())!;
    expect(hint.y + hint.height, `${size}: the hint's bottom`).toBeLessThanOrEqual(height);
    const column = await page.evaluate(() => {
      const main = document.querySelector('main')!;
      const style = getComputedStyle(main);
      return main.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    });
    const picture = (await figure.locator('.warp-orbit-frame').boundingBox())!;
    expect(Math.abs(picture.width - column), `${size}: matches the page column`).toBeLessThanOrEqual(1);
  }
});

/** Demo 6's figure on s4.html. */
/** The Interstellar view, the black-hole page's second steerable figure. */
const interstellar = (page: Page) => page.locator('figure.warp-orbit').nth(1);

const interstellarSettled = (page: Page) => settledRevision(interstellar(page));

// Value: protects=the Interstellar view renders its disk live, its look switch sits first under the picture, and the look and the spin are revisions of their own that change the picture; fails_when=the leadControls slot stops rendering or steering, film_look or the spin drops out of the scene, or the disk stops reaching the shader; why_new=no browser test drove the figure (T15's "the disk scene runs live"); seam=none; no_claim=what the disk looks like (crates/render/tests/gpu.rs checks its shift)
test('Interstellar view: the look switch and the spin are revisions that change the disk', async ({ page }) => {
  await page.goto('/black-hole.html');
  const figure = interstellar(page);
  // One live canvas at a time: the figure in view takes the slot.
  await figure.locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  const start = await interstellarSettled(page);
  expect(start).toMatch(/^[0-9a-f]{64}$/);
  await expect(figure.locator('.warp-source')).toHaveText('f32 GPU, live');
  const first = await pictureShot(figure);

  // The switch opens on the film's look, right under the picture's source
  // line and above the caption: the first control a reader meets.
  const film = figure.getByRole('radio', { name: 'As in the film (no shifts)' });
  const physics = figure.getByRole('radio', { name: /As physics says/ });
  await expect(film).toBeChecked();
  const switchTop = (await figure.locator('.warp-lead-controls').boundingBox())!.y;
  expect(switchTop).toBeGreaterThan((await figure.locator('.warp-source').boundingBox())!.y);
  expect(switchTop).toBeLessThan((await figure.locator('.warp-caption').boundingBox())!.y);

  // Physics: a new revision and a new picture (the approaching side brightens).
  await physics.check();
  const shifted = await interstellarSettled(page);
  expect(shifted).not.toBe(start);
  const shiftedShot = await pictureShot(figure);
  expect(shiftedShot).not.toEqual(first);

  // The spin moves the shadow and the disk's inner edge: another revision.
  // Reaching the slider can scroll the picture away; look at it again.
  await figure.getByLabel('Spin a/M').fill('0.9');
  await figure.locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  const spun = await interstellarSettled(page);
  expect([start, shifted]).not.toContain(spun);
  expect(await pictureShot(figure)).not.toEqual(shiftedShot);

  // Back to the film's spin and look: the first revision, byte for byte.
  await figure.getByLabel('Spin a/M').fill('0.6');
  await film.check();
  await figure.locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  expect(await interstellarSettled(page)).toBe(start);
  expect(await pictureShot(figure)).toEqual(first);
});

const desert = (page: Page) => page.locator('figure.warp-orbit');

async function desertSettled(page: Page): Promise<string> {
  const figure = desert(page);
  // The site's dials are in the last card: reaching one can scroll the
  // picture out of view, where the figure rests. Look at it again.
  await figure.locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  return settledRevision(figure, 60_000);
}

// Value: protects=Demo 6 renders live on its terrain assets to done (every anti-aliasing sample), each dial and preset is a revision of its own, and the same view gives the same frame byte for byte (the deterministic anti-aliasing, decision R7's required proof); fails_when=the assets do not reach LiveView, a dial is not part of the scene, the walking camera's ground comes from elsewhere than the live view, or the samples land in another order; why_new=the page is new (T20); seam=none; no_claim=what the desert looks like
test('Demo 6: the desert renders live; a dial is a new revision, and the same view gives the same frame', async ({
  page,
}) => {
  await page.goto('/s4.html');
  const figure = desert(page);
  const start = await desertSettled(page);
  expect(start).toMatch(/^[0-9a-f]{64}$/);
  await expect(figure.locator('.warp-source')).toHaveText('f32 GPU, live');
  await cuePlayed(figure);
  const first = await pictureShot(figure);

  const seen = new Set([start]);
  for (const preset of ['Outside the hangar', 'Under the craft', 'From the ridge', 'Circle at 40 m']) {
    await figure.getByRole('button', { name: preset }).click();
    const revision = await desertSettled(page);
    expect(seen.has(revision), preset).toBe(false);
    seen.add(revision);
  }
  await figure.getByLabel('Desert').selectOption('arizona');
  expect(seen.has(await desertSettled(page))).toBe(false);
  await figure.getByLabel('Desert').selectOption('papoose');
  await figure.getByLabel('Hangar door open').check();
  expect(seen.has(await desertSettled(page))).toBe(false);
  await figure.getByLabel('Hangar door open').uncheck();

  // Back to the start: the first revision, and its frame byte for byte.
  await figure.getByRole('button', { name: 'Reset' }).click();
  expect(await desertSettled(page)).toBe(start);
  expect(await pictureShot(figure)).toEqual(first);

  // The hour is a dial of its own: the sun moves. The scene's dials sit
  // below the camera's, and reaching one can scroll the picture out of
  // view, where the figure rests: look at it again.
  await figure.getByLabel('Time of day').fill('9');
  await figure.locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  expect(seen.has(await desertSettled(page))).toBe(false);
});

// Value: protects=switching Demo 6's Desert menu to Arizona for the first time builds the 1.8 M procedural heights and pyramids in a Web Worker without stalling the main thread (no frame longer than 50 ms, vs ~183–200 ms synchronously on an M5 Pro), and a failed worker script fetch rolls back to Papoose with a notice so a retry succeeds; fails_when=arizona::terrain runs synchronously inside LiveView.update on the main thread, the busy state lets settledRevision return Papoose early, or a failed worker download wedges the Desert menu; why_new=off-main-thread Arizona terrain build is new; seam=page.route aborts the worker script fetch for the failure-recovery check; no_claim=the Arizona terrain's pixels against the CLI (packed_arizona_terrain_is_bit_identical_and_validates_shape covers bit-identity)
test('Demo 6: switching to Arizona builds its terrain off the main thread without freezing the page', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const frames: number[] = [];
    (window as unknown as { frames: number[] }).frames = frames;
    const tick = (now: number) => {
      frames.push(now);
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });

  // First, verify that a failed worker download rolls back cleanly with a notice.
  const blockWorker = (route: { abort: () => Promise<void> }) => route.abort();
  await page.route('**/oracle.worker-*.js', blockWorker);
  await page.goto('/s4.html');
  const figure = desert(page);
  const start = await desertSettled(page);
  await figure.getByLabel('Desert').selectOption('arizona');
  await expect(figure.locator('.warp-controls > .warp-label')).toContainText('cannot be rendered live', {
    timeout: 15_000,
  });
  await expect(figure.getByLabel('Desert')).toHaveValue('papoose');
  await page.unroute('**/oracle.worker-*.js', blockWorker);

  // Now let the worker run: measure the longest frame across the first real Arizona build.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  const begin = await page.evaluate(() => performance.now());
  await figure.getByLabel('Desert').selectOption('arizona');
  const arizona = await desertSettled(page);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(r)));
  const end = await page.evaluate(() => performance.now());

  expect(arizona).toMatch(/^[0-9a-f]{64}$/);
  expect(arizona).not.toBe(start);
  await expect(figure.getByLabel('Desert')).toHaveValue('arizona');
  await expect(figure.locator('.warp-controls > .warp-label')).toHaveCount(0);

  const frames: number[] = await page.evaluate(() => (window as unknown as { frames: number[] }).frames);
  const firstIdx = frames.findIndex((t) => t >= begin);
  const span = frames.slice(Math.max(0, firstIdx - 1)).filter((t) => t <= end + 20);
  const gaps = span.slice(1).map((t, i) => t - span[i]);
  const longest = Math.max(...gaps);
  console.log(
    `Demo 6, first switch to Arizona: ${(end - begin).toFixed(0)} ms, ${gaps.length} frames, longest ${longest.toFixed(1)} ms`,
  );
  // gstack-timing-ok: the interactive-rate criterion for off-main-thread terrain building on the local GPU (decision D7 B), not a flake bound
  expect(gaps.length, 'frames painted while building and rendering Arizona').toBeGreaterThan(10);
  // gstack-timing-ok: as above
  expect(longest).toBeLessThan(50);

  // Switching back to Papoose and back to Arizona reuses the cached terrain.
  await figure.getByLabel('Desert').selectOption('papoose');
  expect(await desertSettled(page)).toBe(start);
  await figure.getByLabel('Desert').selectOption('arizona');
  expect(await desertSettled(page)).toBe(arizona);
});

// The interactive-rate criterion on Demo 6 (decision R13: the environment's
// marches are bounded per dispatch; the longest frame measured on grazing
// views): standing in the yard of the hangars, looking along the ground,
// the reader looks around for about three seconds; the page keeps painting
// (no frame longer than 50 ms) and the previews keep coming.
test('Demo 6: the page stays responsive while the reader looks along the ground', async ({ page }) => {
  await page.addInitScript(() => {
    const frames: number[] = [];
    (window as unknown as { frames: number[] }).frames = frames;
    const tick = (now: number) => {
      frames.push(now);
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.goto('/s4.html');
  const figure = desert(page);
  await desertSettled(page);
  // Grazing: in the yard, the eye 1.7 m up, looking across the playa.
  await figure.getByRole('button', { name: 'Outside the hangar' }).click();
  await desertSettled(page);
  // Its switch is in the fold at the figure's end.
  await figure.locator('details.warp-fold > summary').click();
  await figure.getByLabel('Show FPS', { exact: true }).check();
  // Reaching the fold scrolled the picture away, where the figure rests:
  // back in view it starts again, and is measured once that start settled.
  await desertSettled(page);
  const frame = figure.locator('.warp-orbit-frame');
  const box = (await frame.boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  const begin = await page.evaluate(() => performance.now());
  let readout = '';
  let fastest = 0;
  for (let i = 1; i <= 180; i++) {
    await page.mouse.move(x + 300 * Math.sin(i / 15), y + 20 * Math.sin(i / 23));
    if (i % 10 === 0) {
      const text = (await figure.locator('.warp-fps').textContent()) ?? '';
      const rate = text.match(/([\d.]+) fps · min/);
      if (rate) {
        readout = text;
        fastest = Math.max(fastest, Number(rate[1]));
      }
    }
  }
  const end = await page.evaluate(() => performance.now());
  await page.mouse.up();
  const frames: number[] = await page.evaluate(() => (window as unknown as { frames: number[] }).frames);
  const during = frames.filter((t) => t >= begin && t <= end);
  const gaps = during.slice(1).map((t, i) => t - during[i]);
  const longest = Math.max(...gaps);
  console.log(
    `Demo 6, looking along the ground for ${(end - begin).toFixed(0)} ms: ${during.length} frames, longest ${longest.toFixed(1)} ms; FPS readout: ${readout}; at most ${fastest} pictures/s`,
  );
  // The page's Min FPS starts at 30: the previews aim at it.
  expect(readout).toMatch(/fps · min 30/);
  // gstack-timing-ok: the showcase's interactive-rate criterion, measured on the local GPU (decision D7 B), not a flake bound
  expect(during.length, 'frames painted while looking around').toBeGreaterThan(30);
  // gstack-timing-ok: as above
  expect(longest).toBeLessThan(50);
  // gstack-timing-ok: as above
  expect(fastest).toBeGreaterThanOrEqual(27);
});

/** The share of the canvas's pixels, as shown on screen, that are black. */
async function blackShare(page: Page, figure: Locator): Promise<number> {
  // The voyage's HUD lies over the canvas: its dark glass is not the horizon.
  await cuePlayed(figure);
  const shot = (await figure.locator('canvas.warp-canvas').screenshot({ style: '.warp-hud { visibility: hidden }' })).toString(
    'base64',
  );
  return page.evaluate(async (shot) => {
    const img = new Image();
    img.src = `data:image/png;base64,${shot}`;
    await img.decode();
    const c = document.createElement('canvas');
    [c.width, c.height] = [img.naturalWidth, img.naturalHeight];
    const ctx = c.getContext('2d')!;
    ctx.drawImage(img, 0, 0);
    const data = ctx.getImageData(0, 0, c.width, c.height).data;
    let black = 0;
    for (let i = 0; i < data.length; i += 4) if (data[i] < 8 && data[i + 1] < 8 && data[i + 2] < 8) black += 1;
    return black / (data.length / 4);
  }, shot);
}

// Value: protects=the warp bubble on the live canvas: a flow past the horizon (2c through Hover's bubble) renders to done, black where its rays are trapped (decision R1), while the page keeps painting (the trap rule ends the rays in a few hundred steps, within each dispatch's budget); and standing under the craft in that flow moves the camera out of it with a note instead of freezing the picture (decision R14); fails_when=trapped rays stall the dispatches (the page stops painting or never finishes), they are painted in a flag colour, the flow dial is not part of the scene, or the camera helper is not asked (the edit is refused: "cannot be rendered live"); why_new=the bubble is new (T21); seam=none; no_claim=what the horizon looks like
test('Demo 6: a flow past the horizon renders black without stalling, and the camera stays out of it', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const frames: number[] = [];
    (window as unknown as { frames: number[] }).frames = frames;
    const tick = (now: number) => {
      frames.push(now);
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.goto('/s4.html');
  const figure = desert(page);
  await desertSettled(page);
  // The bubble's controls sit below the picture, and reaching one can
  // scroll the picture out of view, where the figure rests: look at it again.
  const frame = figure.locator('.warp-orbit-frame');
  await figure.getByRole('button', { name: 'Hover' }).click();
  await frame.scrollIntoViewIfNeeded();
  await desertSettled(page);
  expect(await blackShare(page, figure)).toBeLessThan(0.01);

  const begin = await page.evaluate(() => performance.now());
  await figure.getByLabel('Flow', { exact: true }).fill('2');
  await frame.scrollIntoViewIfNeeded();
  await desertSettled(page);
  const end = await page.evaluate(() => performance.now());
  const frames: number[] = await page.evaluate(() => (window as unknown as { frames: number[] }).frames);
  const during = frames.filter((t) => t >= begin && t <= end);
  const longest = Math.max(...during.slice(1).map((t, i) => t - during[i]));
  const black = await blackShare(page, figure);
  console.log(
    `Demo 6, flow 2c: done in ${(end - begin).toFixed(0)} ms, ${during.length} frames, longest ${longest.toFixed(1)} ms, ${(100 * black).toFixed(1)} % black`,
  );
  expect(black).toBeGreaterThan(0.05);
  // gstack-timing-ok: the showcase's interactive-rate criterion, measured on the local GPU (decision D7 B), not a flake bound
  expect(longest).toBeLessThan(50);

  // Under the craft, inside that flow, no one can stand still: the camera
  // stands just outside it, and the picture renders.
  await figure.getByRole('button', { name: 'Under the craft' }).click();
  await expect(figure.getByText('the camera stands just outside that flow')).toBeVisible();
  await frame.scrollIntoViewIfNeeded();
  await desertSettled(page);
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
});


// Value: protects=T22's presets on the live canvas: Lazar's Omicron, Delta and Heart, the night sky and the corona each render to done as a revision of its own, Omicron's horizon black under the craft, while the page keeps painting (the shadow rays and reflections traced through the lobes stay within a shading's bounded work); fails_when=a preset's scene is refused (a lobe past the validator's wall bound or lapse floor), the secondary rays stall a dispatch (frames longer than 50 ms), the night's density map is not bound (a validation error), or the corona does not reach the scene; why_new=the presets are new (T22); seam=none; no_claim=what each looks like
test("Demo 6: Lazar's configurations, the night and the corona render live", async ({ page }) => {
  await page.addInitScript(() => {
    const frames: number[] = [];
    (window as unknown as { frames: number[] }).frames = frames;
    const tick = (now: number) => {
      frames.push(now);
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.goto('/s4.html');
  const figure = desert(page);
  const seen = new Set([await desertSettled(page)]);
  const frame = figure.locator('.warp-orbit-frame');
  const settledNew = async (what: string) => {
    await frame.scrollIntoViewIfNeeded();
    const revision = await desertSettled(page);
    expect(seen.has(revision), what).toBe(false);
    seen.add(revision);
  };
  const begin = await page.evaluate(() => performance.now());
  for (const preset of ['Omicron', 'Delta', 'Heart']) {
    await figure.getByRole('button', { name: preset, exact: true }).click();
    await settledNew(preset);
    await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
    if (preset === 'Omicron') expect(await blackShare(page, figure), 'its horizon').toBeGreaterThan(0.001);
  }
  await figure.getByRole('button', { name: 'Night', exact: true }).click();
  await settledNew('night');
  await figure.getByLabel('Corona under the craft').check();
  await settledNew('corona');
  const end = await page.evaluate(() => performance.now());
  const frames: number[] = await page.evaluate(() => (window as unknown as { frames: number[] }).frames);
  const during = frames.filter((t) => t >= begin && t <= end);
  const longest = Math.max(...during.slice(1).map((t, i) => t - during[i]));
  console.log(`Demo 6, Lazar's presets, night and corona: ${(end - begin).toFixed(0)} ms, longest frame ${longest.toFixed(1)} ms`);
  // gstack-timing-ok: the showcase's interactive-rate criterion, measured on the local GPU (decision D7 B), not a flake bound
  expect(longest).toBeLessThan(50);
});

test('Warp bubble voyage: renders live, opens the rear superluminal horizon, and compares SR', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/voyage.html');
  const figure = page.locator('figure.warp-orbit');
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);

  // Switch to Rear view (180°) at 2 c: the black superluminal horizon fills the rear view.
  const frame = figure.locator('.warp-orbit-frame');
  const rev0 = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('button', { name: 'Rear view (180°)' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', rev0, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  expect(await blackShare(page, figure)).toBeGreaterThan(0.15);

  // Switch to Manual rocket (SR, 0–0.99 c): no horizon, no errors.
  const rev1 = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('button', { name: 'Manual rocket (SR, 0–0.99 c)' }).click();
  await figure.getByRole('button', { name: 'Pause' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', rev1, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
});

test('Warp bubble outside view: crosses the sky, switches speeds, and gives the same frame at the same time', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/voyage.html');
  const figure = page.locator('figure.warp-orbit');
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  const frame = figure.locator('.warp-orbit-frame');
  const canvas = figure.locator('canvas.warp-canvas');

  // Remember the opening cockpit revision so returning restores it.
  const cockpitRev = (await figure.getAttribute('data-revision')) ?? '';

  // Switch to Outside (passing bubble): cockpit HUD hides, scene renders cleanly.
  await figure.getByRole('button', { name: 'Outside (passing bubble)' }).click();
  await expect(page).toHaveURL(/voyage\.html\?viewpoint=outside$/);
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', cockpitRev, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
  await expect(figure.locator('svg.warp-hud')).toHaveCount(0);

  // Scrub to t = 56 (well after the ship's first light at 2 c), capture revision and frame.
  const slider = figure.getByRole('slider', { name: 'Scene time' });
  await slider.fill('56');
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await cuePlayed(figure);
  const rev56a = (await figure.getAttribute('data-revision')) ?? '';
  const shot56a = await canvas.screenshot();

  // Scrub to a later scene time (t = 90): both revision and rendered pixels change.
  await slider.fill('90');
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', rev56a, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  const shot90 = await canvas.screenshot();
  expect(Buffer.compare(shot56a, shot90)).not.toBe(0);

  // Scrub back to t = 56: must yield the exact same revision and frame.
  await slider.fill('56');
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).toHaveAttribute('data-revision', rev56a, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  const shot56b = await canvas.screenshot();
  expect(Buffer.compare(shot56a, shot56b)).toBe(0);

  // The ship's mark stands on the ship: taken there and pulled, it stays under
  // the pointer, and time moves; the renderer draws the moment it is pulled to.
  await slider.fill('30');
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  const middle = async () => {
    const box = (await figure.locator('.warp-mark-seen > i').boundingBox())!;
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  };
  const held = await middle();
  await page.mouse.move(held.x, held.y);
  await page.mouse.down();
  await page.mouse.move(held.x + 120, held.y, { steps: 6 });
  expect(Math.abs((await middle()).x - held.x - 120)).toBeLessThan(6);
  await page.mouse.up();
  expect(Number(await slider.inputValue())).toBeGreaterThan(31);
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });

  // Following it brings it to the middle of the picture.
  await figure.getByRole('button', { name: 'Follows the ship' }).click();
  await frame.scrollIntoViewIfNeeded();
  const seen = await middle();
  const picture = (await frame.boundingBox())!;
  expect(Math.abs(seen.x - picture.x - picture.width / 2)).toBeLessThan(2);
  expect(Math.abs(seen.y - picture.y - picture.height / 2)).toBeLessThan(2);
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);

  // Subluminal speed preset (0.5 c) also renders cleanly.
  const revBeforeSub = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('button', { name: '0.5 c' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', revBeforeSub, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);

  // Share the adjusted pass, including the follow camera and overlays.
  await figure.getByLabel('Camera distance').fill('87');
  await figure.getByLabel('Marks over the picture').uncheck();
  await frame.scrollIntoViewIfNeeded();
  await expect(page).toHaveURL(({ searchParams: p }) =>
    p.get('outsideDistance') === '87' && p.get('outsideSpeed') === '0.5' &&
    p.get('outsideFollow') === 'true' && p.get('marks') === 'false' && !p.has('outsideHeld'),
  );
  const pass = await settledRevision(figure);
  await page.reload();
  await frame.scrollIntoViewIfNeeded();
  expect(await settledRevision(figure)).toBe(pass);
  await expect(figure.getByLabel('Marks over the picture')).not.toBeChecked();
  await expect(figure.getByRole('button', { name: 'Follows the ship' })).toHaveAttribute('aria-pressed', 'true');

  // Returning to Inside (cockpit) restores the cockpit view and HUD intact.
  await figure.getByRole('button', { name: 'Inside (cockpit)' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).toHaveAttribute('data-revision', cockpitRev, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(figure.locator('svg.warp-hud')).toHaveCount(2);
});

test('Flowing space lattice: renders live, switches flow modes, and toggles flat space', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/space-in-motion.html');
  const figure = page.locator('figure.warp-orbit').first();
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);

  const frame = figure.locator('.warp-orbit-frame');
  const rev0 = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('button', { name: 'Flow along edges' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', rev0, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });

  const rev1 = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('checkbox', { name: 'Flat space (no gravity)' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', rev1, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
});

test('Two black holes: renders live, moves the holes, and shows the shadows without colours', async ({ page }) => {
  await page.goto('/two-black-holes.html');
  const figure = page.locator('figure.warp-orbit');
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  const frame = figure.locator('.warp-orbit-frame');
  const change = async (act: () => Promise<unknown>) => {
    const before = (await figure.getAttribute('data-revision')) ?? '';
    await act();
    await frame.scrollIntoViewIfNeeded();
    await expect(figure).not.toHaveAttribute('data-revision', before, { timeout: 20_000 });
    await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
    await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
  };
  await change(() => figure.getByRole('slider', { name: 'Distance between the holes' }).fill('0.2'));
  await change(() => figure.getByRole('slider', { name: 'Blue hole’s share of the mass' }).fill('10'));
  for (const preset of ['Along the line', 'Shadows in shadows', 'Nearly one', 'Far apart', 'Big and small']) {
    await change(() => figure.getByRole('button', { name: preset }).click());
  }
  await change(() => figure.getByRole('button', { name: 'As the eye sees it' }).click());
  await change(() => figure.getByRole('checkbox', { name: 'Flat space (no black holes)' }).click());
});

test('Gravitational wave: renders live, moves the holes apart, and plays a shrinking orbit to its stop', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/space-in-motion.html#waves');
  const figure = page.locator('figure.warp-orbit').nth(1);
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });

  const frame = figure.locator('.warp-orbit-frame');
  const rev0 = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('slider', { name: 'Distance between the holes' }).fill('12');
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', rev0, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });

  await figure.getByRole('checkbox', { name: /Let the orbit shrink/ }).click();
  await figure.getByRole('slider', { name: /Distance between the holes/ }).fill('7');
  await figure.getByRole('slider', { name: 'Playback speed' }).fill('120');
  await figure.getByRole('button', { name: 'Play the orbit' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure.getByText('the formulas stop here')).toBeVisible({ timeout: 20_000 });
  await expect(figure.getByRole('button', { name: 'Play the orbit' })).toBeVisible();
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
});

test('Wormhole: renders live, flies through the throat, and looks back from the far side', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/wormhole.html');
  const figure = page.locator('figure.warp-orbit');
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
  const where = figure.locator('.warp-stat').first();
  await expect(where).toContainText('Near side, 4.00 ρ before the throat');

  // Just before the throat, then on by itself: it comes out on the far side.
  const frame = figure.locator('.warp-orbit-frame');
  await figure.getByLabel('Flight through the wormhole').fill('12.5');
  await expect(where).toContainText('Near side, 0.');
  await frame.scrollIntoViewIfNeeded();
  await figure.getByRole('button', { name: 'Play flight' }).click();
  await expect(where).toContainText('Far side', { timeout: 20_000 });
  await figure.getByRole('button', { name: 'Pause flight' }).click();

  // From the far side the mouth holds the near side's mostly dark sky.
  const revision = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('button', { name: 'Look back home' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', revision, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(where).toContainText('Far side, 2.60 ρ past the throat');
  expect(await blackShare(page, figure)).toBeGreaterThan(0.01);

  const back = (await figure.getAttribute('data-revision')) ?? '';
  await figure.getByRole('button', { name: 'Ellis' }).click();
  await frame.scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', back, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
  await expect(figure.getByRole('slider', { name: 'Tunnel length' })).toBeDisabled();
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
});

test('Wormhole: the dot on the map is dragged along the line, through the throat', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/wormhole.html');
  const figure = page.locator('figure.warp-orbit');
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  const where = figure.locator('.warp-stat').first();
  const map = figure.locator('.warp-wormhole-map');
  await map.scrollIntoViewIfNeeded();
  const middleOf = async (selector: string) => {
    const box = (await map.locator(selector).boundingBox())!;
    return { x: box.x + box.width / 2, y: box.y + box.height / 2, right: box.x + box.width };
  };
  const dot = await middleOf('circle[data-grip]');
  const throat = await middleOf('[data-side="throat"]');
  const revision = (await figure.getAttribute('data-revision')) ?? '';

  // Straight down to the other sheet: the dot stays on its own.
  await page.mouse.move(dot.x, dot.y);
  await page.mouse.down();
  await page.mouse.move(dot.x, 2 * throat.y - dot.y, { steps: 5 });
  await expect(where).toContainText('Near side');
  // In to the throat, and out again on the far side.
  await page.mouse.move(throat.right, throat.y, { steps: 10 });
  await expect(where).toContainText(/In the throat|side, 0\.[01]/);
  await page.mouse.move(dot.x, 2 * throat.y - dot.y, { steps: 10 });
  await page.mouse.up();
  await expect(where).toContainText(/Far side, (3\.9|4\.0)\d ρ past the throat/);
  const there = await middleOf('circle[data-grip]');
  expect(Math.hypot(there.x - dot.x, there.y - (2 * throat.y - dot.y))).toBeLessThan(2);

  // Let go, it follows the pointer no more.
  const text = await where.textContent();
  await page.mouse.move(throat.right, throat.y, { steps: 3 });
  await expect(where).toHaveText(text ?? '');

  // And the picture is the one from there.
  await figure.locator('.warp-orbit-frame').scrollIntoViewIfNeeded();
  await expect(figure).not.toHaveAttribute('data-revision', revision, { timeout: 20_000 });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
});

test('Wormhole: arrives at the black hole and at the gas giant', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/wormhole.html');
  const figure = page.locator('figure.warp-orbit');
  const frame = figure.locator('.warp-orbit-frame');
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  const where = figure.locator('.warp-stat').first();
  // The hole's shadow, a small part of the picture, is black; the giant and its
  // ring fill much of a dark sky.
  for (const [destination, distance, leastBlack, mostBlack] of [
    ['Black hole', '36.00', 0.01, 1],
    ['Gas giant', '5.50', 0, 0.2],
  ] as const) {
    const before = (await figure.getAttribute('data-revision')) ?? '';
    await figure.getByRole('button', { name: destination }).click();
    await figure.getByRole('button', { name: 'Arrival' }).click();
    await frame.scrollIntoViewIfNeeded();
    await expect(figure).not.toHaveAttribute('data-revision', before, { timeout: 20_000 });
    await expect(where).toContainText(`Far side, ${distance} ρ past the throat`);
    await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
    await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
    const black = await blackShare(page, figure);
    expect(black).toBeGreaterThanOrEqual(leastBlack);
    expect(black).toBeLessThanOrEqual(mostBlack);
  }
});

test('Hole to wormhole: the disc turns into a window past a = 2 m, a pixel is followed, a beacon falls', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/hole-to-wormhole.html');
  const figure = page.locator('figure.warp-orbit');
  const frame = figure.locator('.warp-orbit-frame');
  const kind = (name: string) => figure.getByRole('button', { name, exact: true });
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  await expect(kind('Two-way wormhole')).toHaveAttribute('aria-pressed', 'true');

  /** Waits for the picture of what `change` sets, and counts its black pixels. */
  const blackAfter = async (change: () => Promise<void>) => {
    const before = (await figure.getAttribute('data-revision')) ?? '';
    await change();
    await frame.scrollIntoViewIfNeeded();
    await expect(figure).not.toHaveAttribute('data-revision', before, { timeout: 20_000 });
    await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
    await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
    return blackShare(page, figure);
  };
  const width = figure.getByLabel('Tunnel width a');
  const hole = await blackAfter(() => width.fill('2'));
  await expect(kind('One-way wormhole')).toHaveAttribute('aria-pressed', 'true');
  // The smallest step the slider has turns the whole disc into sky.
  const open = await blackAfter(() => width.fill('2.01'));
  await expect(kind('Two-way wormhole')).toHaveAttribute('aria-pressed', 'true');
  expect(hole - open).toBeGreaterThan(0.05);

  // The pointer over the window: that pixel's light, and no new picture.
  const revision = (await figure.getAttribute('data-revision')) ?? '';
  const box = (await frame.boundingBox())!;
  await page.mouse.move(box.x + 0.3 * box.width, box.y + 0.45 * box.height);
  await expect(figure.locator('.warp-bounce-pick')).toBeVisible();
  await expect(figure.getByText('comes from the far side’s sky')).toBeVisible();
  await page.mouse.move(box.x + 0.02 * box.width, box.y + 0.05 * box.height);
  await expect(figure.getByText('comes from our own sky')).toBeVisible();
  await page.mouse.move(box.x + 0.5 * box.width, box.y - 30);
  await expect(figure.locator('.warp-bounce-pick')).toHaveCount(0);
  await expect(figure).toHaveAttribute('data-revision', revision);

  // The beacon: for a reader who wants no motion it is under way at once.
  await blackAfter(() => figure.getByRole('button', { name: 'Drop a beacon' }).click());
  await expect(figure.getByText('Flashes sent')).toContainText(/1\d/);
  await blackAfter(() => figure.getByLabel('Time since the drop').fill('40'));
  await expect(figure.getByText('Flashes seen')).toContainText(/[1-9]/);

  await blackAfter(() => figure.getByRole('button', { name: 'Compare with a plain black hole' }).click());
  await expect(figure.locator('.warp-bounce-plain img')).toBeVisible();
});

// Value: protects=the telescope figure on black-hole.html renders live once scrolled into view, its blur is the GPU's (a perfect telescope shows far more black than a blurred one), and each control settles on a new picture; fails_when=the telescope passes are missing in the WASM build or never run, leaving an empty or unblurred canvas; why_new=the figure moved to black-hole.html; seam=Chrome's WebGPU; no_claim=the blur's shape and the ring's size (crates/render/tests/gpu_telescope.rs)
test('Telescope: renders live, and the blur, the angle and the black hole are revisions', async ({ page }) => {
  await page.goto('/black-hole.html');
  const figure = page.locator('figure.warp-telescope');
  // One live canvas at a time: scroll the figure into view so it takes the slot.
  await figure.locator('.warp-frame').first().scrollIntoViewIfNeeded();
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
  const blurred = await blackShare(page, figure);
  /** Runs `change`, waits for its picture, and gives the share of black in it. */
  const after = async (change: () => Promise<void>) => {
    const before = (await figure.getAttribute('data-revision')) ?? '';
    await change();
    await figure.locator('.warp-frame').first().scrollIntoViewIfNeeded();
    await expect(figure).not.toHaveAttribute('data-revision', before, { timeout: 20_000 });
    await expect(figure).toHaveAttribute('data-state', 'done', { timeout: 20_000 });
    return blackShare(page, figure);
  };
  const sharp = await after(() => figure.getByRole('button', { name: 'Perfect telescope' }).click());
  console.log(`Telescope: black share ${blurred.toFixed(3)} blurred, ${sharp.toFixed(3)} sharp`);
  expect(sharp).toBeGreaterThan(blurred + 0.1);
  expect(sharp).toBeLessThan(0.99);
  await after(() => figure.getByLabel('Viewing angle').fill('60'));
  await after(() => figure.getByText('Sagittarius A*', { exact: true }).click());
  await expect(figure.getByText('cannot be rendered live')).toHaveCount(0);
});

/** The share of the canvas's pixels, as shown on screen, in a colour of an ending, and in one of a failed ray's. */
async function endingShares(page: Page, figure: Locator): Promise<{ any: number; failed: number }> {
  await cuePlayed(figure);
  const shot = (
    await figure
      .locator('canvas.warp-canvas')
      .screenshot({ style: '.warp-hud, .warp-debug-legend, .warp-bounce-over { visibility: hidden }' })
  ).toString('base64');
  return page.evaluate(
    async ([shot, endings]) => {
      const img = new Image();
      img.src = `data:image/png;base64,${shot}`;
      await img.decode();
      const c = document.createElement('canvas');
      [c.width, c.height] = [img.naturalWidth, img.naturalHeight];
      const ctx = c.getContext('2d')!;
      ctx.drawImage(img, 0, 0);
      const data = ctx.getImageData(0, 0, c.width, c.height).data;
      const [n, count] = [data.length / 4, { any: 0, failed: 0 }];
      for (let i = 0; i < data.length; i += 4) {
        const ending = endings.find(({ colour }) => colour.every((v, k) => Math.abs(v - data[i + k]) <= 3));
        if (ending) count.any += 1;
        if (ending?.failed) count.failed += 1;
      }
      return { any: count.any / n, failed: count.failed / n };
    },
    [shot, ENDINGS] as const,
  );
}

for (const [name, path, index] of [
  ['the black hole', 'black-hole', 0],
  ['the Interstellar view', 'black-hole', 1],
  ['two black holes', 'two-black-holes', 0],
  ['the voyage', 'voyage', 0],
  ['the lattice', 'space-in-motion', 0],
  ['the gravitational wave', 'space-in-motion', 1],
  ['the wormhole', 'wormhole', 0],
  ['from black hole to wormhole', 'hole-to-wormhole', 0],
  ['the desert', 's4', 0],
] as const) {
  test(`Debug layers: ${name} shows how every pixel's light ray ended, asked for in the address`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.goto(`/${path}.html?debug=ending`);
    const figure = page.locator('figure.warp-orbit').nth(index);
    await figure.locator('.warp-frame').scrollIntoViewIfNeeded();
    await settledRevision(figure);
    await expect(figure.locator('.warp-debug-legend')).toBeVisible();
    await expect(figure.getByRole('button', { name: 'How it ended' })).toHaveAttribute('aria-pressed', 'true');
    const { any, failed } = await endingShares(page, figure);
    console.log(`${name}: ${(100 * any).toFixed(2)} % in an ending's colour, ${(100 * failed).toFixed(3)} % failed`);
    // The canvas's edges fall between the screen's pixels.
    expect(any).toBeGreaterThan(0.98);
    expect(failed).toBeLessThan(0.001);
  });
}

test('Debug layers: a layer follows the camera, fades, and leaves the picture as it was', async ({ page }) => {
  // The picture and the fold's controls in view together: a picture scrolled away stops.
  await page.setViewportSize({ width: 1000, height: 1500 });
  await page.goto('/black-hole.html');
  await page.addStyleTag({ content: '.warp-debug-legend { visibility: hidden }' });
  const figure = demo(page);
  const start = await settled(page);
  const picture = await shot(page);
  await figure.locator('.warp-fold > summary').click();
  const choose = (name: string) => figure.getByRole('button', { name, exact: true }).click();
  await choose('Steps');
  // The same revision, traced again for its rays' numbers: two shots alike
  // are not one of the trace on its way.
  let steps = picture;
  await expect
    .poll(async () => {
      const before = steps;
      steps = await shot(page);
      return (await figure.getAttribute('data-state')) === 'done' && steps.equals(before) && !steps.equals(picture);
    })
    .toBe(true);
  expect(await settled(page)).toBe(start);
  await choose('Evaluations');
  await settled(page);
  expect(await shot(page)).not.toEqual(steps);

  const opacity = figure.getByRole('slider', { name: 'Colours over the picture' });
  await opacity.fill('0');
  await expect.poll(async () => (await shot(page)).equals(picture), { message: 'faded out' }).toBe(true);
  await opacity.fill('100');
  await choose('Steps');
  await expect.poll(async () => (await shot(page)).equals(steps), { message: 'back' }).toBe(true);

  await figure.getByRole('button', { name: 'Photon sphere' }).click();
  expect(await settled(page)).not.toBe(start);
  const moved = await shot(page);
  expect(moved).not.toEqual(steps);
  await figure.getByRole('button', { name: 'Reset' }).click();
  expect(await settled(page)).toBe(start);
  await choose('Picture');
  await expect.poll(async () => (await shot(page)).equals(picture), { message: 'the picture' }).toBe(true);
});

/** Clicks the figure's picture at shares (u, v) of it, and waits for each click's light ray. */
async function drawRays(page: Page, figure: Locator, places: [number, number][]) {
  const box = (await figure.locator('.warp-frame').boundingBox())!;
  for (const [u, v] of places) await page.mouse.click(box.x + u * box.width, box.y + v * box.height);
  await expect(figure.locator('.warp-rays g')).toHaveCount(places.length);
  return box;
}

/** Drags across the picture from its middle. */
async function dragBy(page: Page, box: { x: number; y: number; width: number; height: number }, dx: number, dy: number) {
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 5 });
  await page.mouse.up();
}

test('Light rays: clicks around the black hole draw bent lines, seen from the side by dragging', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 1500 });
  await page.goto('/black-hole.html?debug=rays');
  const figure = demo(page);
  const start = await settled(page);
  // Past the hole on its left, into it, and far from it.
  const box = await drawRays(page, figure, [[0.36, 0.5], [0.5, 0.5], [0.1, 0.1]]);
  expect(await figure.locator('.warp-rays g').evaluateAll((all) => all.map((g) => g.getAttribute('data-ending')))).toEqual([
    'sky',
    'horizon, no way out',
    'sky',
  ]);
  expect(await figure.getAttribute('data-revision'), 'a click moves nothing').toBe(start);

  await dragBy(page, box, 0, 250);
  expect(await settled(page)).not.toBe(start);
  // How far each line leaves its chord on the screen, as a share of the chord.
  const bend = (index: number) =>
    figure
      .locator('.warp-rays g > path:nth-child(2)')
      .nth(index)
      .evaluate((path) => {
        const line = path as SVGPathElement;
        const [length, points] = [line.getTotalLength(), 200];
        const at = Array.from({ length: points + 1 }, (_, i) => line.getPointAtLength((length * i) / points));
        const [a, b] = [at[0], at[points]];
        const chord = Math.hypot(b.x - a.x, b.y - a.y);
        return Math.max(...at.map((p) => Math.abs((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)))) / chord ** 2;
      });
  expect(await bend(0), 'around the hole').toBeGreaterThan(0.1);
  expect(await bend(1), 'straight into it').toBeLessThan(0.02);

  await figure.getByRole('button', { name: 'Clear the rays' }).click();
  await expect(figure.locator('.warp-rays')).toHaveCount(0);
  expect(await settled(page), 'back at the camera of the clicks').toBe(start);
});

test('Light rays: outside a bubble faster than light the lines are drawn without a picture', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1000, height: 1500 });
  await page.goto('/voyage.html?debug=rays');
  const figure = page.locator('figure.warp-orbit').first();
  await figure.locator('.warp-frame').scrollIntoViewIfNeeded();
  const start = await settledRevision(figure);
  const box = await drawRays(page, figure, [[0.3, 0.4], [0.8, 0.7]]);
  // Half around the place where the last ray was bent: out of the bubble.
  await dragBy(page, box, 400, 60);
  await dragBy(page, box, 400, 0);
  await expect(figure.locator('.warp-rays[data-bare] .warp-ray-outline')).toBeVisible();
  await expect(figure.getByText('No camera can stand here (')).toBeVisible();
  // Each line starts at the ship and never passes behind it.
  const backwards = await figure.locator('.warp-rays g > path:nth-child(2)').evaluateAll((paths) =>
    paths.map((path) => {
      const line = path as SVGPathElement;
      const [a, b] = [line.getPointAtLength(0), line.getPointAtLength(line.getTotalLength())];
      const along = Array.from({ length: 201 }, (_, i) => {
        const p = line.getPointAtLength((line.getTotalLength() * i) / 200);
        return ((p.x - a.x) * (b.x - a.x) + (p.y - a.y) * (b.y - a.y)) / Math.hypot(b.x - a.x, b.y - a.y);
      });
      return Math.min(...along);
    }),
  );
  for (const share of backwards) expect(share).toBeGreaterThan(-1);
  await figure.getByRole('button', { name: 'Clear the rays' }).click();
  await figure.locator('.warp-frame').scrollIntoViewIfNeeded();
  expect(await settledRevision(figure)).toBe(start);
  await expect(figure.locator('.warp-label', { hasText: 'No camera' })).toHaveCount(0);
});

test('The pictures of the debug view in the documentation', async ({ page }) => {
  test.skip(process.env.WARP_SIM_UPDATE_DOCS !== '1', 'WARP_SIM_UPDATE_DOCS=1 writes them');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1000, height: 1500 });
  const picture = async (figure: Locator, name: string) => {
    const frame = figure.locator('.warp-frame');
    await frame.scrollIntoViewIfNeeded();
    await settledRevision(figure);
    await page.waitForTimeout(500);
    // Playwright runs in site/.
    await frame.screenshot({ path: `../docs/debug-view/${name}.jpg`, type: 'jpeg', quality: 85 });
  };

  await page.goto('/black-hole.html?debug=steps');
  let figure = demo(page);
  await settled(page);
  await picture(figure, 'steps');

  await page.goto('/black-hole.html?debug=rays');
  figure = demo(page);
  await settled(page);
  let box = await drawRays(page, figure, [[0.3, 0.5], [0.36, 0.5], [0.4, 0.5], [0.5, 0.5], [0.63, 0.5]]);
  await dragBy(page, box, 0, 230);
  await picture(figure, 'rays');

  await page.goto('/voyage.html?debug=rays');
  figure = page.locator('figure.warp-orbit').first();
  await figure.locator('.warp-frame').scrollIntoViewIfNeeded();
  await settledRevision(figure);
  box = await drawRays(page, figure, [[0.05, 0.3], [0.25, 0.6], [0.95, 0.4], [0.75, 0.7], [0.5, 0.52]]);
  await dragBy(page, box, 400, 60);
  await dragBy(page, box, 400, 20);
  await page.mouse.wheel(0, 700);
  await expect(figure.locator('.warp-rays[data-bare]')).toBeVisible();
  await picture(figure, 'rays-alone');
});

test('shared camera URL restores the rendered revision and Reset clears the URL', async ({ page }) => {
  await page.goto('/black-hole.html');
  const start = await settled(page);
  await expect(page).toHaveURL(/black-hole\.html$/);
  const figure = demo(page);
  await figure.getByRole('button', { name: 'Photon sphere' }).click();
  await expect(page).toHaveURL((url) => url.searchParams.get('distance') === '3');
  const shared = await settled(page);
  expect(shared).not.toBe(start);
  await page.reload();
  expect(await settled(page)).toBe(shared);
  await expect(figure.getByRole('button', { name: 'Photon sphere' })).toHaveAttribute('aria-pressed', 'true');
  await figure.getByRole('button', { name: 'Reset' }).click();
  await expect(page).toHaveURL(/black-hole\.html$/);
  expect(await settled(page)).toBe(start);
});

test('autoplay leaves the address clean until the flight is paused', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/wormhole.html');
  const figure = page.locator('figure.warp-orbit');
  const flight = figure.getByLabel('Flight through the wormhole');
  await expect(flight).toBeEnabled();
  const start = await flight.inputValue();
  await expect(flight).not.toHaveValue(start);
  await expect(page).toHaveURL(/wormhole\.html$/);
  await figure.getByRole('button', { name: 'Pause flight' }).click();
  await expect(page).toHaveURL((url) => url.searchParams.has('position'));
  const paused = await settledRevision(figure);
  await page.reload();
  await expect(figure.getByRole('button', { name: 'Play flight' })).toBeVisible();
  expect(await settledRevision(figure)).toBe(paused);
});

test('shared Arizona settings survive a failed terrain download and reload', async ({ page }) => {
  const worker = '**/oracle.worker-*.js';
  await page.route(worker, (route) => route.abort());
  await page.goto('/s4.html?site=arizona&hover=7&distance=40');
  await expect(desert(page)).toHaveAttribute('data-state', 'failed', { timeout: 20_000 });
  await expect(page).toHaveURL(/site=arizona&hover=7&distance=40/);
  await page.unroute(worker);
  await page.reload();
  await desertSettled(page);
  await expect(desert(page).getByLabel('Desert')).toHaveValue('arizona');
});
