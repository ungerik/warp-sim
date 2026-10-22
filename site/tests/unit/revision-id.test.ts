// Rust/WASM revision-id parity from TypeScript (decision D13): the WASM
// bindings the site ships return the golden ids of the committed fixture
// scenes, the ids `warp-sim` computes natively. Needs `npm run wasm` first.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const fixtures = join(site, '..', 'fixtures', 'scenes');
const wasm = join(site, 'src', 'wasm', 'warp_sim_bg.wasm');

describe('scene_revision_id', () => {
  it('matches the golden ids of the fixture scenes', async () => {
    expect(existsSync(wasm), 'run `npm run wasm` first').toBe(true);
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    const golden: Record<string, string> = JSON.parse(
      readFileSync(join(fixtures, 'revision-ids.json'), 'utf8'),
    );
    expect(Object.keys(golden).length).toBeGreaterThan(0);
    for (const [name, id] of Object.entries(golden)) {
      const text = readFileSync(join(fixtures, name), 'utf8');
      expect(bindings.scene_revision_id(text), name).toBe(id);
    }
    expect(() => bindings.scene_revision_id('{"schema_version": 99}')).toThrow();
  });
});
