// Runs the test files it is given (paths relative to the repository root, or
// to site/ for the site's), each with its own runner: the site's unit tests
// with vitest, its browser specs with Playwright against a fresh build (the
// WebGPU specs only with WARP_GPU_TESTS=1, as in playwright.config.ts), and
// Rust test files as their crates' tests (`cargo test --locked -p <crate>`
// from the repository root: cargo runs a crate, not a file). The WASM
// bindings are rebuilt first (incrementally) for the site's tests, so none
// runs against stale ones, and the site's tools come from site/node_modules
// only (`npm ci` first), never a download. Anything else is refused. It is
// the pregate's runner (.gstack/pregate.json) and ends with one combined
// summary, in node --test's form (the pregate counts the pass and fail
// lines, so all three are needed):
//
//   # tests <ran>
//   # pass <passed>
//   # fail <failed>
//
//   node site/scripts/test-files.mjs site/tests/unit/slot.test.ts crates/render/tests/shader.rs

import { spawn } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { stripVTControlCharacters } from 'node:util';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const root = dirname(site);
const args = process.argv.slice(2);
const rust = args.filter((f) => f.endsWith('.rs'));
const files = args.filter((f) => !f.endsWith('.rs')).map((f) => f.replace(/^site\//, ''));
const unit = files.filter((f) => f.startsWith('tests/unit/'));
const browser = files.filter((f) => f.startsWith('tests/e2e/'));
const gpu = process.env.WARP_GPU_TESTS === '1';
const runnable = browser.filter((f) => gpu || !f.endsWith('webgpu.spec.ts'));
const other = files.filter((f) => !unit.includes(f) && !browser.includes(f));

/** Each crate's directory, by package name, as crateOf finds them. */
const crateDirs = new Map();

/** The package name of the crate a Rust file belongs to: its nearest Cargo.toml with one. */
function crateOf(file) {
  for (let dir = dirname(join(root, file)); dir.startsWith(root); dir = dirname(dir)) {
    const manifest = join(dir, 'Cargo.toml');
    if (!existsSync(manifest)) continue;
    const name = /^\[package\][^[]*?^name\s*=\s*"([A-Za-z0-9_-]+)"/m.exec(readFileSync(manifest, 'utf8'));
    if (name) {
      crateDirs.set(name[1], dir);
      return name[1];
    }
  }
  return undefined;
}

/** Whether a crate has GPU tests: its Rust sources read WARP_GPU_TESTS. */
function hasGpuTests(crate) {
  const dir = crateDirs.get(crate);
  return readdirSync(dir, { recursive: true })
    .map(String)
    .filter((f) => f.endsWith('.rs'))
    .some((f) => readFileSync(join(dir, f), 'utf8').includes('WARP_GPU_TESTS'));
}
const crates = [...new Set(rust.map(crateOf))];
if (crates.includes(undefined)) other.push(...rust.filter((f) => crateOf(f) === undefined));

if (other.length) {
  console.error(`not a test file this runner knows: ${other.join(' ')}`);
  process.exit(2);
}
if ((unit.length || browser.length) && !existsSync(join(site, 'node_modules', '.bin', 'vitest'))) {
  console.error('site/node_modules is missing: run npm ci in site/ first');
  process.exit(2);
}

let ran = 0;
let failed = 0;
let exit = 0;

/**
 * Runs `cmd args` in `cwd` (site/ by default), echoing its output as it comes
 * (pregate takes a silent log for a stalled run); resolves to the whole
 * output.
 */
function run(cmd, args, cwd = site) {
  return new Promise((resolve) => {
    const child = spawn(cmd, args, { cwd, env: process.env });
    let out = '';
    child.stdout.on('data', (chunk) => {
      process.stdout.write(chunk);
      out += chunk;
    });
    child.stderr.on('data', (chunk) => {
      process.stderr.write(chunk);
      out += chunk;
    });
    child.on('error', (err) => {
      console.error(`${cmd}: ${err.message}`);
      exit = 1;
      resolve(out);
    });
    child.on('close', (status) => {
      if (status !== 0) exit = status ?? 1;
      resolve(stripVTControlCharacters(out));
    });
  });
}

/** The site's own copy of a tool, never one npx would download. */
const tool = (name, args) => run('npx', ['--no-install', name, ...args]);

const count = (text, pattern) => Number(pattern.exec(text)?.[1] ?? 0);

/** Sums a pattern's first group over every match: cargo prints a result per test binary. */
const sum = (text, pattern) => [...text.matchAll(pattern)].reduce((n, m) => n + Number(m[1]), 0);

if (crates.length) {
  const out = await run('cargo', ['test', '--locked', ...crates.flatMap((c) => ['-p', c])], root);
  const gated = crates.filter(hasGpuTests);
  if (!gpu && gated.length) {
    // The GPU tests return at once without the variable, and cargo counts
    // them as passed: say so, as for the WebGPU specs.
    console.log(
      `GPU tests in ${gated.join(', ')} returned without running (set WARP_GPU_TESTS=1 on a machine with a GPU)`,
    );
  }
  const passed = sum(out, /^test result: \w+\. (\d+) passed/gm);
  const bad = sum(out, /^test result: \w+\. \d+ passed; (\d+) failed/gm);
  ran += passed + bad;
  failed += bad;
}

if (unit.length || runnable.length) await run('node', ['scripts/wasm.mjs']);

if (unit.length) {
  const out = await tool('vitest', ['run', ...unit]);
  const passed = count(out, /Tests\s+(?:\d+\s+failed\s*\|\s*)?(\d+)\s+passed/);
  const bad = count(out, /Tests\s+(\d+)\s+failed/);
  ran += passed + bad;
  failed += bad;
}

if (runnable.length) {
  // As npm run build: the pages' first render written into them. A build
  // that fails is one failed test, and the browser tests do not run on
  // what an earlier build left.
  const before = exit;
  exit = 0;
  await tool('vite', ['build']);
  if (exit === 0) await run('node', ['scripts/prerender.mjs']);
  if (exit !== 0) {
    ran += 1;
    failed += 1;
  } else {
    const out = await tool('playwright', ['test', '--reporter=list', ...runnable]);
    const passed = count(out, /(\d+)\s+passed/);
    const bad = count(out, /(\d+)\s+failed/);
    ran += passed + bad;
    failed += bad;
  }
  if (exit === 0) exit = before;
}
if (runnable.length < browser.length) {
  // Not run is not passed: with nothing else selected the summary says 0 tests.
  console.log(
    `skipped without WARP_GPU_TESTS=1 (set it on a machine with a GPU): ${browser.filter((f) => !runnable.includes(f)).join(' ')}`,
  );
}

console.log(`# tests ${ran}`);
console.log(`# pass ${ran - failed}`);
console.log(`# fail ${failed}`);
process.exit(exit !== 0 ? exit : failed > 0 ? 1 : 0);
