// Checks a release as a plain static file server serves it from the root of
// a host, the way the server's Caddy will (README.md, "Deploying the
// site"): every file of the release's public/ answers 200 with its own
// bytes and the media type the browser needs (application/wasm for the
// module: WebAssembly.instantiateStreaming refuses any other), `/` is
// index.html, a missing file is a 404 and not a page, and then the browser
// tests (playwright.config.ts) run against that server instead of vite's.
// The checks themselves are checkServed in scripts/release-checks.mjs.
//
//   tar -xzf release.tar.gz -C /tmp/r
//   docker run --rm -d -p 127.0.0.1:8080:8080 -v /tmp/r/public:/srv:ro caddy:2.11 \
//     caddy file-server --root /srv --listen :8080
//   node scripts/check-release.mjs /tmp/r/public http://localhost:8080/
//
// The Playwright specs read site/dist as well, so check the release built in
// this checkout (scripts/release.mjs). WARP_GPU_TESTS=1 adds the WebGPU
// specs, on a machine with a GPU.

import { spawnSync } from 'node:child_process';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { checkServed } from './release-checks.mjs';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const [dirArg, urlArg] = process.argv.slice(2);
if (!dirArg || !urlArg) {
  console.error('usage: node scripts/check-release.mjs <public-dir> <base-url>');
  process.exit(2);
}
const dir = resolve(dirArg);
const base = new URL(urlArg.endsWith('/') ? urlArg : `${urlArg}/`);

const { files, problems } = await checkServed(dir, base);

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
