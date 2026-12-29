// @vitest-environment node
// What search engines and AI crawlers get from the site without running it
// (the pages' text is prerendered: prerender.spec.ts): every page carries the
// icons and the head tags a link preview and a search result read, and
// sitemap.xml and llms.txt list every page.
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const ORIGIN = 'https://warp-sim.unger.software/';
const pages = readdirSync(site)
  .filter((f) => f.endsWith('.html'))
  .sort();
const read = (file: string) => readFileSync(join(site, file), 'utf8');
/** The URL a page is published at: the landing page at the root. */
const urlOf = (page: string) => ORIGIN + (page === 'index.html' ? '' : page);
/** The content of the head's `<meta {attr}="{key}">`, if the page has one. */
function meta(html: string, attr: 'name' | 'property', key: string): string | undefined {
  return new RegExp(`<meta ${attr}="${key}" content="([^"]*)"`).exec(html)?.[1];
}

describe('the pages as crawlers read them', () => {
  // Value: protects=a page added to the site shows the favicon and a search-result snippet, and points crawlers at its one URL; fails_when=a new site/*.html is made without the shared head, or its canonical names another page; why_new=the icons and head tags are new; seam=the page files as written (vite leaves these tags as they are); no_claim=how a search engine ranks or shows them
  it.each(pages)('%s links the icons and says what it is', (page) => {
    const html = read(page);
    expect(html).toContain('<link rel="icon" href="favicon.ico" sizes="16x16 32x32 48x48" />');
    expect(html).toContain('<link rel="icon" type="image/png" href="icon-192.png" sizes="192x192" />');
    expect(html).toContain('<link rel="apple-touch-icon" href="apple-touch-icon.png" />');
    expect(html).toContain(`<link rel="canonical" href="${urlOf(page)}" />`);
    expect(meta(html, 'property', 'og:url')).toBe(urlOf(page));
    const description = meta(html, 'name', 'description');
    expect(description?.length).toBeGreaterThan(50);
    // Search results cut snippets at about 160 characters.
    expect(description!.length).toBeLessThanOrEqual(160);
    expect(meta(html, 'property', 'og:description')).toBe(description);
    expect(meta(html, 'property', 'og:title')).toBe(/<title>(.*?)<\/title>/.exec(html)?.[1]);
  });

  // Value: protects=every link preview shows a still the site serves; fails_when=an og:image names a poster that was renamed or removed; why_new=the og:image tags are new; seam=the files in site/public; no_claim=that the still is current (crates/web/tests/demo_files.rs)
  it.each(pages)('%s previews with a still the site has', (page) => {
    const image = meta(read(page), 'property', 'og:image');
    expect(image?.startsWith(ORIGIN)).toBe(true);
    expect(() => readFileSync(join(site, 'public', image!.slice(ORIGIN.length)))).not.toThrow();
  });

  // Value: protects=crawlers find every page, and an AI reading llms.txt sees each one; fails_when=a page is added or renamed without listing it; why_new=sitemap.xml and llms.txt are new; seam=the files as served from site/public; no_claim=what the descriptions in llms.txt say
  it('sitemap.xml and llms.txt list every page, and robots.txt names the sitemap', () => {
    const sitemap = read('public/sitemap.xml');
    const llms = read('public/llms.txt');
    const listed = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]).sort();
    expect(listed).toEqual(pages.map(urlOf).sort());
    for (const page of pages) expect(llms).toContain(`](${urlOf(page)})`);
    expect(llms.startsWith('# warp-sim\n\n> ')).toBe(true);
    expect(read('public/robots.txt')).toContain(`Sitemap: ${ORIGIN}sitemap.xml`);
  });

  // Value: protects=links and bookmarks to the four pages that were merged lead to the page, and the part of it, that now has their text; fails_when=a page is renamed without its forwarding page, or a part's id changes; why_new=the pages were merged; seam=the files in site/public and the pages' sources; no_claim=that the browser follows them (fallback.spec.ts)
  it.each([
    ['lattice.html', 'space-in-motion.html', undefined],
    ['gravitational-wave.html', 'space-in-motion.html', 'waves'],
    ['raytracing.html', 'how-it-works.html', undefined],
    ['engine.html', 'how-it-works.html', 'formulas'],
  ])('the old address %s leads to %s', (old, page, part) => {
    const html = read(`public/${old}`);
    const target = part ? `${page}#${part}` : page;
    expect(pages).toContain(page);
    expect(html).toContain(`<link rel="canonical" href="${urlOf(page)}" />`);
    expect(html).toContain('<meta name="robots" content="noindex" />');
    // The script keeps the query; the refresh, which cannot, is for a
    // browser without scripts. None is written into the page, where the
    // host's Content-Security-Policy may refuse it.
    expect(html.match(/<script[^>]*>[^<]*/g)).toEqual([`<script src="moved.js" data-to="${target}">`]);
    expect(html).toContain(`<noscript><meta http-equiv="refresh" content="0; url=${target}" /></noscript>`);
    expect(html).toContain(`<a href="${target}">`);
    if (part) expect(read(`src/${page.replace('.html', '.tsx')}`)).toContain(`id="${part}"`);
  });
});
