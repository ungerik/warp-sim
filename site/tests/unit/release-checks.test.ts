// @vitest-environment node
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { afterEach, describe, expect, it } from 'vitest';

import { checkBuild, checkServed, TYPES } from '../../scripts/release-checks.mjs';

const site = resolve(dirname(fileURLToPath(import.meta.url)), '../..');

const dirs: string[] = [];
const servers: Server[] = [];
function tempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), 'warp-sim-release-'));
  dirs.push(dir);
  return dir;
}
afterEach(async () => {
  for (const server of servers.splice(0)) await new Promise((done) => server.close(done));
  for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true });
});

/**
 * A build the checks accept (two pages, their assets and one module), with
 * `changes` written over it; a null change leaves that file out.
 */
function build(changes: Record<string, string | Buffer | null> = {}): string {
  const dist = tempDir();
  const all: Record<string, string | Buffer | null> = {
    'index.html': '<!doctype html><script type="module" src="./assets/index-1.js"></script><link rel="stylesheet" href="./assets/index-1.css"><a href="https://github.com/ungerik/warp-sim">source</a><a href="#top">top</a>',
    's4.html': '<!doctype html><link rel="modulepreload" href="/assets/s4-1.js">',
    'assets/index-1.js': 'export {};',
    'assets/index-1.css': 'body{}',
    'assets/s4-1.js': 'export {};',
    'assets/warp_sim-1.wasm': Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]),
    ...changes,
  };
  for (const [name, data] of Object.entries(all)) {
    if (data === null) continue;
    mkdirSync(dirname(join(dist, name)), { recursive: true });
    writeFileSync(join(dist, name), data);
  }
  return dist;
}

describe('checkBuild', () => {
  // Value: protects=a sound build passes, so release.mjs packs it; fails_when=a check rejects relative, root-relative, external or fragment links; why_new=release.mjs's checks only ran inside a full build before; seam=none; no_claim=vite's real output (the CI site-release job builds it)
  it('accepts a build whose pages name only files it has', () => {
    const { built, problems } = checkBuild(build(), ['index.html', 's4.html'], [tempDir()]);
    expect(problems).toEqual([]);
    expect(built).toContain('assets/warp_sim-1.wasm');
  });

  // Value: protects=a prerendered page's home link (`./`, SiteHeader) passes as the index.html the host serves for it, and a link to a directory without one is still reported; fails_when=a directory URL is looked up as a file; why_new=prerendering put SiteHeader's links into the built pages, and checkBuild refused `./`; seam=none; no_claim=how Caddy serves a directory (check-release.mjs)
  it('takes a directory for its index.html', () => {
    const dist = build({ 's4.html': '<!doctype html><a href="./">home</a><a href="/">root</a><a href="docs/">docs</a>' });
    expect(checkBuild(dist, ['index.html', 's4.html'], [tempDir()]).problems).toEqual([
      's4.html names docs/, which the build does not have',
    ]);
  });

  // Value: protects=a home directory of / (as in some containers) does not turn every `//` in a module into a local path; fails_when=the root directory is searched for as `//`; why_new=the other tests pass temporary directories; seam=none; no_claim=none
  it('ignores the root directory as a local directory', () => {
    const dist = build({ 'assets/index-1.js': 'fetch("https://example.org/a")' });
    expect(checkBuild(dist, ['index.html', 's4.html'], ['/']).problems).toEqual([]);
  });

  // Value: protects=every guard stops a release that would break on the host or depend on the build machine; fails_when=any one check is dropped or its condition inverted; why_new=CI only ever sees a passing build; seam=none; no_claim=none
  it('reports a missing page, a dangling asset, a second module and a local path', () => {
    const machine = tempDir();
    const dist = build({
      'assets/index-1.css': null,
      'assets/extra-2.wasm': Buffer.from([0]),
      'assets/index-1.js': `panic at ${machine}/src/lib.rs`,
    });
    const { problems } = checkBuild(dist, ['index.html', 's4.html', 'voyage.html'], [machine]);
    expect(problems).toEqual([
      'the build has no voyage.html',
      'index.html names ./assets/index-1.css, which the build does not have',
      'expected one .wasm module in the build, found 2: assets/extra-2.wasm assets/warp_sim-1.wasm',
      `assets/index-1.js contains the local path ${machine}/`,
    ]);
  });
});

/**
 * Serves `dir` the way a static host would, with `type(path)` as each
 * file's media type, and returns its base URL.
 */
async function serve(dir: string, type: (path: string) => string, missing = 404): Promise<URL> {
  const server = createServer((req, res) => {
    const path = decodeURIComponent(new URL(req.url ?? '/', 'http://x').pathname.slice(1)) || 'index.html';
    const file = join(dir, path);
    if (!existsSync(file)) {
      res.writeHead(missing, { 'content-type': 'text/html' }).end('<!doctype html>');
      return;
    }
    res.writeHead(200, { 'content-type': type(path) }).end(readFileSync(file));
  });
  servers.push(server);
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  return new URL(`http://127.0.0.1:${(server.address() as AddressInfo).port}/`);
}

const right = (path: string) => TYPES[extname(path)][0];

describe('checkServed', () => {
  // Value: protects=a host serving every file right passes the gate before the browser tests; fails_when=a correct answer is reported as a problem; why_new=check-release.mjs only ran against Caddy in CI; seam=a node:http server standing in for Caddy; no_claim=Caddy's own media types (the CI site-release job checks those)
  it('accepts a server that serves the release like the host', async () => {
    const dir = build();
    const { files, problems } = await checkServed(dir, await serve(dir, right));
    expect(problems).toEqual([]);
    expect(files).toHaveLength(6);
  });

  // Value: protects=the gate stops a host that would break the renderer: the module under a type instantiateStreaming refuses, or a page instead of a 404; fails_when=the media-type or 404 check is dropped or inverted; why_new=CI only ever sees a host that is right; seam=a node:http server with wrong answers; no_claim=none
  it('reports a module served as the wrong type and a page served for a missing file', async () => {
    const dir = build();
    const wrong = (path: string) => (path.endsWith('.wasm') ? 'application/octet-stream' : right(path));
    const { problems } = await checkServed(dir, await serve(dir, wrong, 200));
    expect(problems).toEqual([
      '/assets/warp_sim-1.wasm: served as application/octet-stream, not application/wasm',
      'a missing file answers HTTP 200 (text/html), not 404',
    ]);
  });
});

describe('release.mjs', () => {
  // Value: protects=a build with RUSTFLAGS in the environment (which replaces the path remapping) never starts; fails_when=the guard is removed or moved after npm ci; why_new=CI never sets RUSTFLAGS; seam=none; no_claim=the remapping itself (checkBuild's local-path check)
  // An empty RUSTFLAGS still replaces the target's rustflags in cargo.
  it.each(['-Cdebuginfo=0', ''])('refuses RUSTFLAGS=%j before it installs or builds anything', (value) => {
    const out = join(tempDir(), 'release.tar.gz');
    const r = spawnSync('node', ['scripts/release.mjs', '--allow-dirty', '--out', out], {
      cwd: site,
      encoding: 'utf8',
      env: { ...process.env, RUSTFLAGS: value },
    });
    expect(r.status).toBe(1);
    expect(r.stderr).toContain('unset RUSTFLAGS');
    expect(existsSync(out)).toBe(false);
  });
});
