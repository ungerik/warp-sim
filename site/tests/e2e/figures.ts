// The figures both browser suites look at, and the wait for a live figure's
// newest revision.

import { expect, type Locator, type Page } from '@playwright/test';

export const figures = (page: Page) => page.locator('figure.warp-figure');
/** Demo 1, the page's first steerable figure (the Interstellar view follows it). */
export const demo = (page: Page) => page.locator('figure.warp-orbit').first();
/** The figures of oracle stills, below the interactive demos on black-hole.html. */
export const stills = (page: Page) => page.locator('figure.warp-figure:not(.warp-orbit):not(.warp-telescope)');

/**
 * A screenshot of a figure's picture, always from the same place in the
 * window: right below the site's bar, which stays on top while the page
 * scrolls and would cover a picture scrolled under it.
 */
export async function pictureShot(figure: Locator): Promise<Buffer> {
  const canvas = figure.locator('canvas');
  await canvas.evaluate((c) => c.scrollIntoView({ block: 'start', behavior: 'instant' }));
  return canvas.screenshot();
}

/** A figure's revision once its newest revision is traced and shown. */
export async function settledRevision(figure: Locator, timeout = 30_000): Promise<string> {
  await expect(figure).toHaveAttribute('data-state', 'done', { timeout });
  return (await figure.getAttribute('data-revision')) ?? '';
}
