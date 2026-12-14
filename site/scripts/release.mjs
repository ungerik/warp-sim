// Builds the site's release for the commit checked out: one gzipped tar
// whose `public/` holds the files the host serves at the root of
// https://warp-sim.unger.software (README.md, "Deploying the site"). It
// installs the site's packages from the lockfile, builds the WASM bindings
// (scripts/wasm.mjs, release profile) and every page (vite build), checks
// the build, and packs it with scripts/tar.mjs, every entry dated the
// commit's time. The same commit built with the same toolchain (Rust from
// rust-toolchain.toml, wasm-bindgen-cli 0.2.129, Node 24) gives the same
// bytes, wherever the checkout is.
//
//   node scripts/release.mjs                  site/release/warp-sim-site-<commit>.tar.gz
//   node scripts/release.mjs --out FILE       the tar at FILE
//   node scripts/release.mjs --allow-dirty    build uncommitted changes too
//                                             (named <commit>-dirty; never deploy one)
//
// It prints the tar's path, size and SHA-256. CI uploads it to the server
// as `ssh deploy-warp-sim@<server> release <commit> < FILE`.

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, posix, relative, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { fileURLToPath } from 'node:url';

import { tarGz } from './tar.mjs';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const repo = dirname(site);
const dist = join(site, 'dist');

const { values: opts } = parseArgs({
  options: {
    out: { type: 'string' },
    'allow-dirty': { type: 'boolean', default: false },
  },
});

const run = (cmd, args, cwd = site) => execFileSync(cmd, args, { cwd, stdio: 'inherit' });
const read = (cmd, args) => execFileSync(cmd, args, { cwd: repo, encoding: 'utf8' }).trim();

function fail(message) {
  console.error(`release: ${message}`);
  process.exit(1);
}

// The tar is named after one commit: uncommitted changes would ship under a
// name that does not describe them.
const commit = read('git', ['rev-parse', 'HEAD']);
const dirty = read('git', ['status', '--porcelain']) !== '';
if (dirty && !opts['allow-dirty']) {
  fail('the checkout has uncommitted changes (git status); commit them, or pass --allow-dirty for a local try');
}
// Flags from the environment replace the build's own (cargo ignores
// [target] rustflags when RUSTFLAGS is set), and with them its path remapping.
for (const name of ['RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS', 'CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS']) {
  if (process.env[name]) fail(`unset ${name}: the release build sets its own flags`);
}
// The commit's time, not the build's: the same commit packs the same bytes.
// It also changes with every release, so Caddy's ETag (modification time
// and size) changes for every file a release replaces.
const mtime = Number(read('git', ['log', '-1', '--format=%ct', 'HEAD']));

run('npm', ['ci', '--no-audit', '--no-fund']);
run('node', ['scripts/wasm.mjs']);
run('npx', ['--no-install', 'vite', 'build']);

/** Every file below `dir`, as paths relative to it with forward slashes. */
function files(dir) {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => relative(dir, join(e.parentPath, e.name)).split('\\').join('/'))
    .sort();
}
const built = files(dist);
const builtSet = new Set(built);

// Every page the site has (an .html file in site/) is in the build.
const pages = readdirSync(site).filter((f) => f.endsWith('.html'));
for (const page of pages) {
  if (!builtSet.has(page)) fail(`the build has no ${page}`);
}

// Every file a built page names (script, module preload, stylesheet) is in
// the build, relative to the page: the release works at the root of a host
// and in any directory below one.
for (const page of built.filter((f) => f.endsWith('.html'))) {
  const html = readFileSync(join(dist, page), 'utf8');
  for (const [, url] of html.matchAll(/\b(?:src|href)="([^"]+)"/g)) {
    if (/^[a-z][a-z0-9+.-]*:|^#|^\/\//i.test(url)) continue; // another site, or the page itself
    const path = url.split(/[?#]/)[0];
    const file = path.startsWith('/') ? path.slice(1) : posix.join(posix.dirname(page), path);
    if (!builtSet.has(file)) fail(`${page} names ${url}, which the build does not have`);
  }
}

const wasm = built.filter((f) => f.endsWith('.wasm'));
if (wasm.length !== 1) fail(`expected one .wasm module in the build, found ${wasm.length}: ${wasm.join(' ')}`);

// No file names a directory of the machine that built it (the WASM module's
// panic locations would, without scripts/wasm.mjs's path remapping): it
// would make the bytes depend on where the checkout is.
const local = [
  ...new Set(
    [repo, homedir(), process.env.CARGO_HOME, process.env.RUSTUP_HOME, process.env.CARGO_TARGET_DIR].filter(
      Boolean,
    ),
  ),
].map((dir) => Buffer.from(`${resolve(dir)}/`));
for (const file of built) {
  const bytes = readFileSync(join(dist, file));
  const hit = local.find((dir) => bytes.includes(dir));
  if (hit) fail(`${file} contains the local path ${hit}`);
}

const tar = tarGz(dist, 'public', mtime);
const name = `warp-sim-site-${commit}${dirty ? '-dirty' : ''}.tar.gz`;
const out = opts.out ? resolve(opts.out) : join(site, 'release', name);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, tar);
const sha256 = createHash('sha256').update(tar).digest('hex');
console.log(`\n${relative(process.cwd(), out) || out}`);
console.log(`  commit   ${commit}${dirty ? ' (with uncommitted changes)' : ''}`);
console.log(`  files    ${built.length} in public/ (pages: ${pages.join(', ')})`);
console.log(`  size     ${(tar.length / 1024 / 1024).toFixed(1)} MiB`);
console.log(`  sha256   ${sha256}`);
