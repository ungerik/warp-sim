// Builds the `web` crate for wasm32 and runs wasm-bindgen on it, writing the
// ES-module bindings to src/wasm/ (generated, not committed). The installed
// wasm-bindgen-cli must match the crate's pinned wasm-bindgen version
// (docs/dev-setup.md). The release build drops the module's name and
// producers sections (a third of its bytes; panics then show no Rust
// function names).
//
//   node scripts/wasm.mjs           release build (what the site ships)
//   node scripts/wasm.mjs --dev     unoptimised, faster to build

import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const repo = dirname(site);
const dev = process.argv.includes('--dev');
const profile = dev ? 'dev' : 'release';
const run = (cmd, args) => execFileSync(cmd, args, { cwd: repo, stdio: 'inherit' });

run('cargo', [
  'build',
  '--locked',
  '--target',
  'wasm32-unknown-unknown',
  '--profile',
  profile,
  '-p',
  'web',
]);
const metadata = JSON.parse(
  execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps'], {
    cwd: repo,
    encoding: 'utf8',
  }),
);
const wasm = join(
  metadata.target_directory,
  'wasm32-unknown-unknown',
  dev ? 'debug' : 'release',
  'web.wasm',
);
const out = join(site, 'src', 'wasm');
mkdirSync(out, { recursive: true });
run('wasm-bindgen', [
  '--target',
  'web',
  '--out-dir',
  out,
  '--out-name',
  'warp_sim',
  ...(dev ? [] : ['--remove-name-section', '--remove-producers-section']),
  wasm,
]);
