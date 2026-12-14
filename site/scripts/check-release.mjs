// Checks a release as a plain static file server serves it from the root of
// a host, the way the server's Caddy will (README.md, "Deploying the
// site"): every file of the release's public/ answers 200 with its own
// bytes and the media type the browser needs (application/wasm for the
// module: WebAssembly.instantiateStreaming refuses any other), `/` is
// index.html, a missing file is a 404 and not a page, and then the browser
// tests (playwright.config.ts) run against that server instead of vite's.
//
//   tar -xzf release.tar.gz -C /tmp/r
//   docker run --rm -d -p 8080:8080 -v /tmp/r/public:/srv:ro caddy:2.11 \
//     caddy file-server --root /srv --listen :8080
//   node scripts/check-release.mjs /tmp/r/public http://localhost:8080/
//
// The Playwright specs read site/dist as well, so check the release built in
// this checkout (scripts/release.mjs). WARP_GPU_TESTS=1 adds the WebGPU
// specs, on a machine with a GPU.

import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, extname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const [dirArg, urlArg] = process.argv.slice(2);
if (!dirArg || !urlArg) {
  console.error('usage: node scripts/check-release.mjs <public-dir> <base-url>');
  process.exit(2);
}
const dir = resolve(dirArg);
const base = new URL(urlArg.endsWith('/') ? urlArg : `${urlArg}/`);

/** The media types each kind of file in the release must be served with. */
const TYPES = {
  '.html': ['text/html'],
  '.js': ['text/javascript', 'application/javascript'],
  '.css': ['text/css'],
  '.wasm': ['application/wasm'],
  '.json': ['application/json'],
  '.png': ['image/png'],
  '.svg': ['image/svg+xml'],
};

const problems = [];
const files = readdirSync(dir, { recursive: true, withFileTypes: true })
  .filter((e) => e.isFile())
  .map((e) => relative(dir, join(e.parentPath, e.name)).split('\\').join('/'))
  .sort();

/** Fetches `path` and checks its status, media type and bytes. */
async function expectFile(path, file) {
  const r = await fetch(new URL(path, base));
  const body = Buffer.from(await r.arrayBuffer());
  const type = (r.headers.get('content-type') ?? '').split(';')[0].trim();
  const want = TYPES[extname(file)];
  if (r.status !== 200) problems.push(`/${path}: HTTP ${r.status}`);
  else if (!want) problems.push(`/${path}: no media type known for ${extname(file) || 'no extension'} (add it to TYPES)`);
  else if (!want.includes(type)) problems.push(`/${path}: served as ${type || 'no type'}, not ${want.join(' or ')}`);
  else if (!body.equals(readFileSync(join(dir, file)))) problems.push(`/${path}: bytes differ from ${file}`);
}

for (const file of files) await expectFile(file, file);
await expectFile('', 'index.html');

// A file the release lacks must be a 404, not a page: the renderer would
// otherwise take index.html for a scene or a terrain asset.
const missing = await fetch(new URL('demo/s4/assets/no-such-asset.png', base));
await missing.arrayBuffer();
if (missing.status !== 404) {
  problems.push(`a missing file answers HTTP ${missing.status} (${missing.headers.get('content-type')}), not 404`);
}

if (problems.length) {
  console.error(`${problems.length} problem(s) serving ${dir} at ${base}:\n  ${problems.join('\n  ')}`);
  process.exit(1);
}
console.log(`${files.length} files served from ${base} with their bytes and media types; a missing file is a 404`);

const tests = spawnSync('npx', ['--no-install', 'playwright', 'test'], {
  cwd: site,
  stdio: 'inherit',
  env: { ...process.env, WARP_SITE_URL: base.href },
});
process.exit(tests.status ?? 1);
