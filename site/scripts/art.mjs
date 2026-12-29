// Makes the site's own pictures: the sky with the black hole behind the pages,
// and the small stills of the menu and the cards. Each
// one is warp-sim's rendering of a scene file or a smaller copy of a still
// another test keeps current; none is drawn or edited by hand:
//
//   npm run art            everything (needs a GPU, and cwebp from libwebp)
//   npm run art -- thumbs  the small stills only (no GPU)
//
// art/manifest.json records the source each picture was made from by its
// SHA-256; tests/unit/art.test.ts fails when a source has changed since.

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const repo = dirname(site);
const manifestFile = join(site, 'art/manifest.json');

/**
 * The sky behind the pages, 3840×2160. The crop below, page.css, landing.css
 * and tests/e2e/fallback.spec.ts count on the hole's place in it.
 */
const SKY = 'site/art/background.json';
/** Pictures made from its rendering, with cwebp's options. CSS names them, so the build gives them hashed names. */
const SKY_PICTURES = {
  'site/src/art/background.webp': [],
  // The black hole and the sky around it, most of it to the left, on top of the home page where the
  // window is too narrow for the sky behind the page: x, y, width, height.
  'site/src/art/hero.webp': ['-crop', '610', '0', '2494', '966'],
};

/** Smaller copies of stills: `site/public/art/<name>.webp` → the still. */
const THUMBS = {
  voyage: 'site/public/demo/voyage.png',
  s4: 'site/public/demo/s4/papoose.png',
  'black-hole': 'site/public/demo/black-hole.png',
  interstellar: 'site/public/demo/interstellar.png',
  telescope: 'site/public/demo/telescope-m87.png',
  'two-black-holes': 'site/public/demo/two-black-holes.png',
  'space-in-motion': 'site/public/demo/gravitational-wave.png',
  wormhole: 'site/public/demo/wormhole.png',
  'hole-to-wormhole': 'site/public/demo/hole-to-wormhole.png',
  rays: 'docs/debug-view/rays.jpg',
  formulas: 'docs/validation/images/black-hole-gpu.png',
  validation: 'docs/validation/images/black-hole-heatmap.png',
  editor: 'docs/validation/images/black-hole-frequency.png',
};
/** Wide enough for the largest card on a display with two pixels per CSS pixel. */
const THUMB_WIDTH = 960;

const only = process.argv[2];
if (only !== undefined && only !== 'thumbs') {
  console.error('usage: node scripts/art.mjs [thumbs]');
  process.exit(2);
}

const sha256 = (file) => createHash('sha256').update(readFileSync(join(repo, file))).digest('hex');
const manifest = only ? JSON.parse(readFileSync(manifestFile, 'utf8')) : {};

/** Writes `made` as WebP from the picture `from`, and records its source. */
function webp(from, made, source, options) {
  mkdirSync(dirname(join(repo, made)), { recursive: true });
  execFileSync('cwebp', ['-quiet', ...options, from, '-o', join(repo, made)], { stdio: 'inherit' });
  manifest[made] = { source, sha256: sha256(source) };
}

if (!only) {
  const tmp = mkdtempSync(join(tmpdir(), 'warp-sim-art-'));
  try {
    const png = join(tmp, 'still.png');
    execFileSync(
      'cargo',
      ['run', '--release', '--locked', '-q', '-p', 'cli', '--', 'render', SKY, '-o', png, '--gpu-only'],
      { cwd: repo, stdio: 'inherit' },
    );
    for (const [made, options] of Object.entries(SKY_PICTURES)) webp(png, made, SKY, [...options, '-q', '78']);
  } finally {
    rmSync(tmp, { recursive: true });
  }
}
for (const [name, still] of Object.entries(THUMBS)) {
  const file = join(repo, still);
  // A PNG names its width in its header. A narrower still keeps its size,
  // and its hard-edged pixels their colours.
  const small = still.endsWith('.png') && readFileSync(file).readUInt32BE(16) < THUMB_WIDTH;
  webp(file, `site/public/art/${name}.webp`, still, small ? ['-lossless'] : ['-q', '80', '-resize', `${THUMB_WIDTH}`, '0']);
}
const sorted = Object.fromEntries(Object.entries(manifest).sort(([a], [b]) => (a < b ? -1 : 1)));
writeFileSync(manifestFile, `${JSON.stringify(sorted, null, 2)}\n`);
console.log(`${Object.keys(sorted).length} pictures recorded in site/art/manifest.json`);
