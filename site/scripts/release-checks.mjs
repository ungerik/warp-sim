// The checks a release must pass. scripts/release.mjs runs checkBuild on a
// finished `vite build` before it packs it: a build that fails one would
// break on the host, or would differ depending on the machine that built it.
// scripts/check-release.mjs runs checkServed against a server that serves
// the unpacked release the way the host does.

import { readdirSync, readFileSync } from 'node:fs';
import { extname, join, posix, relative, resolve } from 'node:path';

/** Every file below `dir`, as sorted paths relative to it with forward slashes. */
export function listFiles(dir) {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => relative(dir, join(e.parentPath, e.name)).split('\\').join('/'))
    .sort();
}

/**
 * Checks the build in `dist`. `pages` are the site's page files (the .html
 * files in site/); `localDirs` are directories of the building machine that
 * no built file may name. Returns the built files and one sentence per
 * problem found; an empty `problems` means the build can ship.
 */
export function checkBuild(dist, pages, localDirs) {
  const built = listFiles(dist);
  const builtSet = new Set(built);
  const problems = [];

  // Every page the site has is in the build.
  for (const page of pages) {
    if (!builtSet.has(page)) problems.push(`the build has no ${page}`);
  }

  // Every file a built page names (script, module preload, stylesheet) is in
  // the build, relative to the page: the release works at the root of a host
  // and in any directory below one.
  for (const page of built.filter((f) => f.endsWith('.html'))) {
    const html = readFileSync(join(dist, page), 'utf8');
    for (const [, url] of html.matchAll(/\b(?:src|href)="([^"]+)"/g)) {
      if (/^[a-z][a-z0-9+.-]*:|^#|^\/\//i.test(url)) continue; // another site, or the page itself
      const path = url.split(/[?#]/)[0];
      const target = path.startsWith('/') ? path.slice(1) : posix.join(posix.dirname(page), path);
      // A directory (the pages' home link `./`) is its index.html, as the
      // host serves it.
      const file = path.endsWith('/') ? posix.join(target, 'index.html') : target;
      if (!builtSet.has(file)) problems.push(`${page} names ${url}, which the build does not have`);
    }
  }

  const wasm = built.filter((f) => f.endsWith('.wasm'));
  if (wasm.length !== 1) {
    problems.push(`expected one .wasm module in the build, found ${wasm.length}: ${wasm.join(' ')}`);
  }

  // No file names a directory of the machine that built it (the WASM
  // module's panic locations would, without scripts/wasm.mjs's path
  // remapping): it would make the bytes depend on where the checkout is.
  // A home directory of / (some containers) would match every `//`.
  const local = [...new Set(localDirs.filter(Boolean).map((dir) => resolve(dir)))]
    .filter((dir) => dir !== '/')
    .map((dir) => Buffer.from(`${dir}/`));
  for (const file of built) {
    const bytes = readFileSync(join(dist, file));
    const hit = local.find((dir) => bytes.includes(dir));
    if (hit) problems.push(`${file} contains the local path ${hit}`);
  }

  return { built, problems };
}

/** The media types each kind of file in the release must be served with. */
export const TYPES = {
  '.html': ['text/html'],
  '.js': ['text/javascript', 'application/javascript'],
  '.css': ['text/css'],
  '.wasm': ['application/wasm'],
  '.json': ['application/json'],
  '.jpg': ['image/jpeg'],
  '.png': ['image/png'],
  '.svg': ['image/svg+xml'],
  '.ico': ['image/x-icon', 'image/vnd.microsoft.icon'],
  '.txt': ['text/plain'],
  '.webp': ['image/webp'],
  '.xml': ['application/xml', 'text/xml'],
};

/**
 * Checks a server at `base` that serves the release directory `dir` from its
 * root: every file answers 200 with its own bytes and the media type the
 * browser needs (application/wasm for the module:
 * WebAssembly.instantiateStreaming refuses any other), `/` is index.html,
 * and a missing file is a 404, not a page (a page in place of a scene the
 * renderer can only refuse as the wrong kind of file, not report as
 * missing). Returns the files checked and one sentence per problem found.
 */
export async function checkServed(dir, base) {
  const files = listFiles(dir);
  const problems = [];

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

  const missing = await fetch(new URL('demo/s4/assets/no-such-asset.png', base));
  await missing.arrayBuffer();
  if (missing.status !== 404) {
    problems.push(`a missing file answers HTTP ${missing.status} (${missing.headers.get('content-type')}), not 404`);
  }

  return { files, problems };
}
