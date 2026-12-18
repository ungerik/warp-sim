// Writes each page's first render into its built HTML (dist/<page>.html),
// so search engines and AI crawlers, which mostly do not run JavaScript,
// read the page's text, and readers see it before the script has loaded. In
// the browser React then hydrates that HTML (src/mount.tsx). Runs after
// `vite build` (npm run build, scripts/release.mjs):
//
//   node scripts/prerender.mjs
//
// Each page's entry module is loaded through Vite's SSR (the same source
// the build bundled), mounts its element (mount.tsx keeps it instead of
// rendering), and react-dom/server renders that element to HTML. What only
// the browser knows (WebGPU, the display) is rendered as the prerendered
// value src/hydration.ts names, so hydration finds the same markup.
//
// The editor is not prerendered: its first render depends on WebGPU
// throughout, and it has little text to read.

import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { renderToString } from 'react-dom/server';
import { createServer } from 'vite';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const dist = join(site, 'dist');
/** Every page of the site but the editor (see above). */
const PAGES = readdirSync(site).filter((f) => f.endsWith('.html') && f !== 'editor.html');
const EMPTY_ROOT = '<div id="root"></div>';

const vite = await createServer({
  root: site,
  configFile: join(site, 'vite.config.ts'),
  server: { middlewareMode: true, hmr: false, ws: false },
  appType: 'custom',
  logLevel: 'error',
});
try {
  const { takeRendered } = await vite.ssrLoadModule('/src/mount.tsx');
  for (const page of PAGES) {
    const entry = /<script type="module" src="(\/src\/[^"]+)"><\/script>/.exec(
      readFileSync(join(site, page), 'utf8'),
    )?.[1];
    if (!entry) throw new Error(`${page}: no entry script`);
    await vite.ssrLoadModule(entry);
    const element = takeRendered();
    if (element === undefined) throw new Error(`${page}: ${entry} mounted nothing`);
    const html = renderToString(element);
    const file = join(dist, page);
    const built = readFileSync(file, 'utf8');
    if (!built.includes(EMPTY_ROOT) && built.includes('<div id="root"><')) {
      throw new Error(`${page}: already prerendered (run vite build first)`);
    }
    if (built.split(EMPTY_ROOT).length !== 2) throw new Error(`${page}: no single empty ${EMPTY_ROOT} in the build`);
    // A function, so a `$` in the page's text is not read as a pattern.
    writeFileSync(file, built.replace(EMPTY_ROOT, () => `<div id="root">${html}</div>`));
    console.log(`prerendered ${page}: ${html.length} bytes`);
  }
} finally {
  await vite.close();
}
