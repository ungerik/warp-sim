// Builds the site's release for the commit checked out: one gzipped tar
// whose `public/` holds the files the host serves at the root of
// https://warp-sim.unger.software (README.md, "Deploying the site"). It
// installs the site's packages from the lockfile, builds the WASM bindings
// (scripts/wasm.mjs, release profile) and every page (vite build, then
// scripts/prerender.mjs writes each page's first render into it), checks
// the build (scripts/release-checks.mjs), and packs it with scripts/tar.mjs,
// every entry dated the commit's time. The same commit built with the same
// toolchain (Rust from rust-toolchain.toml, wasm-bindgen-cli 0.2.129,
// Node 24) gives the same bytes, wherever the checkout is.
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
import { mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { fileURLToPath } from 'node:url';

import { checkBuild } from './release-checks.mjs';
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
  if (process.env[name] !== undefined) fail(`unset ${name}: the release build sets its own flags`);
}
// The commit's time, not the build's: the same commit packs the same bytes.
// It also changes with every release, so Caddy's ETag (modification time
// and size) changes for every file a release replaces.
// --no-show-signature: with log.showSignature set, git prints the signature
// check of a signed commit before the time.
const mtime = Number(read('git', ['log', '-1', '--no-show-signature', '--format=%ct', 'HEAD']));
if (!Number.isSafeInteger(mtime) || mtime < 0) fail(`git gave no commit time for HEAD (${mtime})`);

run('npm', ['ci', '--no-audit', '--no-fund']);
run('node', ['scripts/wasm.mjs']);
run('npx', ['--no-install', 'vite', 'build']);
run('node', ['scripts/prerender.mjs']);

// Every page the site has is an .html file in site/.
const pages = readdirSync(site).filter((f) => f.endsWith('.html'));
const { built, problems } = checkBuild(dist, pages, [
  repo,
  homedir(),
  process.env.CARGO_HOME,
  process.env.RUSTUP_HOME,
  process.env.CARGO_TARGET_DIR,
]);
if (problems.length > 0) fail(`the build fails its checks:\n  ${problems.join('\n  ')}`);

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
