import { expect, test } from '@playwright/test';

// The page's figures get their rays, tree and terrain from the WASM module and
// its workers, without WebGPU, and answer their controls: a renamed function or
// a choice that does not reach its figure shows here.
test('How it works (how-it-works.html) traces its rays, builds its octree and marches the terrain', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (err) => errors.push(err.message));
  // Reduced motion: every figure shows its finished state at once.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('how-it-works.html');
  const figures = page.locator('figure.rays-figure');
  const [theatre, ray, octree, ground, herd] = [0, 1, 2, 3, 4].map((i) => figures.nth(i));

  await expect(theatre.getByText('2,304 of 2,304 pixels done')).toBeVisible({ timeout: 20_000 });
  await expect(theatre.getByText(/White ray, .* it reached the sky/)).toBeVisible();
  await theatre.getByRole('img', { name: /camera's picture/ }).click();
  await expect(theatre.getByText(/White ray, .* it fell into the black hole/)).toBeVisible();
  await theatre.getByRole('button', { name: 'Flat space' }).click();
  await expect(theatre.getByText(/: 1 step, 0 rejected attempts/)).toBeVisible();

  const steps = async () => Number(/takes (\d+) steps/.exec((await ray.locator('.rays-readout').textContent())!)?.[1]);
  const own = await steps();
  await ray.getByRole('button', { name: '10⁻³' }).click();
  await expect.poll(steps).toBeLessThan(own / 2);

  await expect(octree.getByText(/The ray passes through \d+ boxes/)).toBeVisible({ timeout: 20_000 });
  await octree.getByRole('button', { name: 'Flat space' }).click();
  await expect(octree.getByText(/The ray passes through 1 box,/)).toBeVisible({ timeout: 20_000 });

  await expect(ground.getByText(/\d+ questions instead of \d+ cells/)).toBeVisible();
  await expect(herd.getByRole('cell')).toHaveText([/^\d+ %$/, /^\d+ %$/, /^\d+ %$/, /^\d+ %$/]);
  expect(errors).toEqual([]);
});

test('How it works (how-it-works.html) says so where its figures cannot be computed', async ({ page }) => {
  await page.route('**/*.wasm', (route) => route.abort());
  await page.goto('/how-it-works.html');
  // Every figure: the small picture, the single ray, the octree, the ground and the thread groups.
  await expect(page.getByRole('alert').filter({ hasText: 'could not be computed' })).toHaveCount(5);
});

test('Spacetime Editor (editor.html) runs WASM oracle worker, curvature slice, and Mode A cost diagnostics', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (err) => errors.push(err.message));

  await page.goto('editor.html?preset=shift-lobe');
  await expect(page.getByRole('tab', { name: 'Oracle' })).toBeVisible();

  // Mode A cost panel populates from the WASM Web Worker.
  await expect(page.getByText(/WEC: Violated/)).toBeVisible({ timeout: 20_000 });

  // Value: protects=the curvature tab's field picker chooses what the slice shows, computed by the WASM worker; fails_when=an option's field id is not one the worker knows, or the choice does not reach the slice request; why_new=the engine page's test of the same slice went with that page; seam=none (the built page and its WASM worker); no_claim=the slice's values (crates/layers tests)
  await page.getByRole('tab', { name: 'Curvature' }).click();
  await page.getByLabel('Field:').selectOption('kretschmann');
  await expect(page.locator('.diag-header strong', { hasText: 'Kretschmann scalar' })).toBeVisible({ timeout: 20_000 });
  await expect(page.locator('.diag-error')).toHaveCount(0);

  // Switch to Oracle tab and confirm WASM Web Workers finish tracing tiles.
  await page.getByRole('tab', { name: 'Oracle' }).click();
  await expect(page.getByText(/GR · f64 verified/)).toBeVisible({ timeout: 30_000 });

  // Switch to Tree cells tab and confirm coarse bounds grid loads.
  await page.getByRole('tab', { name: 'Tree cells' }).click();
  await expect(page.getByText(/Flat skip:/)).toBeVisible({ timeout: 20_000 });

  // Switch to Geodesics tab and confirm null + timelike trajectories render.
  await page.getByRole('tab', { name: 'Geodesics' }).click();
  await expect(page.getByText(/Particles \(air\):/)).toBeVisible({ timeout: 20_000 });

  expect(errors).toEqual([]);
});

test('editor links restore edits and clearing defaults preserves unrelated URL state', async ({ page }) => {
  await page.goto('/editor.html?source=demo#camera');
  const preset = page.locator('#preset-select');
  const sky = page.getByLabel('Sky background');
  const depth = await page.evaluate(() => history.length);
  await preset.selectOption('shift-lobe');
  await sky.selectOption('stars');
  await page.getByRole('button', { name: '+ Lapse Lobe' }).click();
  await expect(page).toHaveURL((url) => url.searchParams.get('entities')?.includes('lapse_lobe-3') === true);
  expect(await page.evaluate(() => history.length)).toBe(depth);
  await page.reload();
  await expect(preset).toHaveValue('shift-lobe');
  await expect(sky).toHaveValue('stars');
  await expect(page.locator('.ed-tree-btn.active')).toContainText('lapse_lobe-3');
  await preset.selectOption('kerr');
  await expect(page).toHaveURL(/editor\.html\?source=demo#camera$/);
  await page.goto('/editor.html');
  await sky.selectOption('stars');
  await expect(page).toHaveURL(/editor\.html\?sky=stars$/);
  await sky.selectOption('numbered_grid');
  await expect(page).toHaveURL(/editor\.html$/);
});

test('Back navigates sections without losing the visible settings from the address', async ({ page }) => {
  await page.goto('/editor.html');
  await page.evaluate(() => { location.hash = 'camera'; });
  await page.getByLabel('Sky background').selectOption('stars');
  await expect(page).toHaveURL(/sky=stars#camera$/);
  await page.goBack();
  await expect(page).toHaveURL(/editor\.html\?sky=stars$/);
  await expect(page.getByLabel('Sky background')).toHaveValue('stars');
});

test('a shared link with a section opens at that section', async ({ page }) => {
  await page.goto('/how-it-works.html?aim=0.5#formulas');
  await expect(page.locator('#formulas')).toBeInViewport();
});
