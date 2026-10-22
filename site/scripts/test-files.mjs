// Runs the site test files it is given (paths relative to the repository root
// or to site/), each with its own runner: unit tests with vitest, browser
// specs with Playwright against a fresh build (the WebGPU specs only with
// WARP_GPU_TESTS=1, as in playwright.config.ts). The WASM bindings are
// rebuilt first (incrementally), so no test runs against stale ones, and the
// tools come from site/node_modules only (`npm ci` first), never a download.
// Pregate hands it only JS/TS test files; anything else is refused. It is the
// pregate's runner for the site (.gstack/pregate.json) and ends with one
// combined summary:
//
//   # tests <ran>
//   # fail <failed>
//
//   node site/scripts/test-files.mjs site/tests/unit/slot.test.ts site/tests/e2e/fallback.spec.ts

import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { stripVTControlCharacters } from 'node:util';

const site = dirname(dirname(fileURLToPath(import.meta.url)));
const files = process.argv.slice(2).map((f) => f.replace(/^site\//, ''));
const unit = files.filter((f) => f.startsWith('tests/unit/'));
const browser = files.filter((f) => f.startsWith('tests/e2e/'));
const gpu = process.env.WARP_GPU_TESTS === '1';
const runnable = browser.filter((f) => gpu || !f.endsWith('webgpu.spec.ts'));
const other = files.filter((f) => !unit.includes(f) && !browser.includes(f));
if (other.length) {
  console.error(`not a site test file: ${other.join(' ')}`);
  process.exit(2);
}
if (!existsSync(join(site, 'node_modules', '.bin', 'vitest'))) {
  console.error('site/node_modules is missing: run npm ci in site/ first');
  process.exit(2);
}

let ran = 0;
let failed = 0;
let exit = 0;

/**
 * Runs `cmd args` in site/, echoing its output as it comes (pregate takes a
 * silent log for a stalled run); resolves to the whole output.
 */
function run(cmd, args) {
  return new Promise((resolve) => {
    const child = spawn(cmd, args, { cwd: site, env: process.env });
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

if (unit.length || runnable.length) await run('node', ['scripts/wasm.mjs']);

if (unit.length) {
  const out = await tool('vitest', ['run', ...unit]);
  const passed = count(out, /Tests\s+(?:\d+\s+failed\s*\|\s*)?(\d+)\s+passed/);
  const bad = count(out, /Tests\s+(\d+)\s+failed/);
  ran += passed + bad;
  failed += bad;
}

if (runnable.length) {
  await tool('vite', ['build']);
  const out = await tool('playwright', ['test', '--reporter=list', ...runnable]);
  const passed = count(out, /(\d+)\s+passed/);
  const bad = count(out, /(\d+)\s+failed/);
  ran += passed + bad;
  failed += bad;
}
if (runnable.length < browser.length) {
  // Not run is not passed: with nothing else selected the summary says 0 tests.
  console.log(
    `skipped without WARP_GPU_TESTS=1 (set it on a machine with a GPU): ${browser.filter((f) => !runnable.includes(f)).join(' ')}`,
  );
}

console.log(`# tests ${ran}`);
console.log(`# fail ${failed}`);
process.exit(exit !== 0 ? exit : failed > 0 ? 1 : 0);
