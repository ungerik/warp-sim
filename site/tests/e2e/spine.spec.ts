import { expect, test } from '@playwright/test';

test('Explainer page 2 (engine.html) renders interactive figures, WASM revision IDs, and references', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (err) => errors.push(err.message));

  await page.goto('engine.html');
  await expect(page.getByRole('heading', { name: 'How the engine works' })).toBeVisible();

  // Wait for Rust/WASM revision IDs and worker-backed Mode A cost panel to populate.
  await expect(page.getByText(/WEC: Violated/)).toBeVisible({ timeout: 20_000 });
  await expect(page.getByText(/30–50× faster/)).toBeVisible();
  await expect(page.getByRole('link', { name: /arXiv:1910\.12873/ })).toBeVisible();
  await expect(page.getByText(/Null rays: 15/)).toBeVisible({ timeout: 20_000 });

  // Value: protects=the curvature figure's field picker, a row of buttons, chooses what the slice shows: the pressed button names the field, and pressing another has the WASM worker compute that field's slice, whose title the figure then carries, with exactly one button pressed; fails_when=a button's field id is not one the worker knows (the slice turns into an error or keeps the old field), the press does not reach the slice request, or the pressed state does not follow the choice (none or two look chosen); why_new=the picker was a select and became buttons with a table of field ids of its own; nothing chose a field on this page before; seam=none (the built page and its WASM worker); no_claim=the slice's values (crates/layers tests), the five fields not pressed here
  const sliceFigure = page.locator('figure', { has: page.getByRole('group', { name: 'GR slice' }) });
  const fields = sliceFigure.getByRole('group', { name: 'GR slice' });
  const pressed = () => fields.locator('button[aria-pressed="true"]');
  await expect(fields.getByRole('button')).toHaveCount(6);
  await expect(pressed()).toHaveText(['Observer-sampled WEC margin']);
  await expect(sliceFigure.locator('.diag-header strong', { hasText: 'Observer-sampled WEC margin' })).toBeVisible({
    timeout: 20_000,
  });
  await fields.getByRole('button', { name: 'Kretschmann K' }).click();
  await expect(pressed()).toHaveText(['Kretschmann K']);
  await expect(sliceFigure.locator('.diag-header strong', { hasText: 'Kretschmann scalar' })).toBeVisible({
    timeout: 20_000,
  });
  await expect(sliceFigure.locator('.diag-error')).toHaveCount(0);

  expect(errors).toEqual([]);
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
