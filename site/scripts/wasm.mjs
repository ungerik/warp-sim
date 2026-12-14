// Builds the `web` crate for wasm32 and runs wasm-bindgen on it, writing the
// ES-module bindings to src/wasm/ (generated, not committed). The installed
// wasm-bindgen-cli must match the crate's pinned wasm-bindgen version
// (docs/dev-setup.md). The release build drops the module's name and
// producers sections (a third of its bytes; panics then show no Rust
// function names), and the build maps the absolute source paths that panic
// locations carry (the checkout, the cargo registry, the toolchain's
// library sources) to fixed ones: the module then names no directory of the
// machine that built it, and two checkouts at different paths build the
// same bytes (scripts/release.mjs checks both).
//
//   node scripts/wasm.mjs           release build (what the site ships)
//   node scripts/wasm.mjs --dev     unoptimised, faster to build

import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const repo = dirname(site);
const dev = process.argv.includes('--dev');
const profile = dev ? 'dev' : 'release';
const run = (cmd, args) => execFileSync(cmd, args, { cwd: repo, stdio: 'inherit' });
const read = (cmd, args) => execFileSync(cmd, args, { cwd: repo, encoding: 'utf8' }).trim();

/** The workspace's cargo metadata (its target directory, CARGO_TARGET_DIR included). */
function cargoMetadata() {
  return JSON.parse(read('cargo', ['metadata', '--format-version', '1', '--no-deps']));
}

/**
 * The release build's path remapping, as cargo --config arguments. rustc
 * applies the last matching prefix, so the target directory (build scripts'
 * output) maps to /target wherever it is, and the cargo home wins over a
 * checkout that holds it. The toolchain's library sources map to /rustc/<commit>,
 * the paths its prebuilt standard library carries where no rust-src
 * component is installed (as on CI). Only the release profile gets them, so
 * no other wasm32 build shares artifacts with a different set of flags.
 */
function remapConfig() {
  const target = cargoMetadata().target_directory;
  const sysroot = read('rustc', ['--print', 'sysroot']);
  const commit = /^commit-hash: (\w+)$/m.exec(read('rustc', ['-vV']))?.[1];
  const cargoHome = process.env.CARGO_HOME || join(homedir(), '.cargo');
  const flags = [
    `--remap-path-prefix=${repo}=/warp-sim`,
    `--remap-path-prefix=${target}=/target`,
    `--remap-path-prefix=${cargoHome}=/cargo`,
    `--remap-path-prefix=${join(sysroot, 'lib', 'rustlib', 'src', 'rust')}=/rustc/${commit ?? 'unknown'}`,
  ];
  return ['--config', `target.wasm32-unknown-unknown.rustflags=${JSON.stringify(flags)}`];
}

run('cargo', [
  'build',
  '--locked',
  ...(dev ? [] : remapConfig()),
  '--target',
  'wasm32-unknown-unknown',
  '--profile',
  profile,
  '-p',
  'web',
]);
const wasm = join(
  cargoMetadata().target_directory,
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
