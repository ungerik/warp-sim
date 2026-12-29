// @vitest-environment node
// The site's own pictures (site/art, scripts/art.mjs) belong to their sources:
// each was made from the scene file or still its manifest entry names, as it
// is today.
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { EDITOR, TOPICS } from '../../src/siteMap';

const repo = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const manifest = JSON.parse(readFileSync(join(repo, 'site/art/manifest.json'), 'utf8')) as Record<
  string,
  { source: string; sha256: string }
>;

describe("the site's own pictures", () => {
  // Value: protects=the menu's and the cards' stills show what the demos show today: a poster rendered again needs its small copy made again; fails_when=a source file changes and `npm run art` is not run; why_new=the small stills and the background are new copies; seam=the files as committed; no_claim=that the background and its crop for narrow windows still match today's renderer (run npm run art after a change to how they look)
  it.each(Object.entries(manifest))('%s was made from its source as it is now', (made, { source, sha256 }) => {
    expect(existsSync(join(repo, made))).toBe(true);
    const now = createHash('sha256').update(readFileSync(join(repo, source))).digest('hex');
    expect(now, `${source} changed: run npm run art (npm run art -- thumbs for a still)`).toBe(sha256);
  });

  it('every picture in the folders is in the manifest', () => {
    const files = ['site/public/art', 'site/src/art'].flatMap((d) => readdirSync(join(repo, d)).map((f) => `${d}/${f}`));
    expect(files.sort()).toEqual(Object.keys(manifest).sort());
  });

  it('every entry of the menu has its still', () => {
    for (const { image } of [...TOPICS.flatMap((t) => t.entries), EDITOR]) {
      expect(manifest).toHaveProperty([`site/public/art/${image}.webp`]);
    }
  });
});
