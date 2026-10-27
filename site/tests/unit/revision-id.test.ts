// Rust/WASM revision-id parity from TypeScript (decision D13): the WASM
// bindings the site ships return the golden ids of the committed fixture
// scenes, the ids `warp-sim` computes natively; the camera range the site's
// controls stop at is the renderer's, the preview policy starts at the
// renderer's default size, and the live view has what the figure's
// controller reads. Needs `npm run wasm` first.

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { START_PREVIEW_PIXELS } from '../../src/live/budget';
import { HANGAR_OPENING } from '../../src/live/ground';
import { CAMERA_DISTANCE_RANGE } from '../../src/live/view';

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

describe('camera_distance_range', () => {
  it("is the range the site's camera controls stop at", async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    expect([...bindings.camera_distance_range()]).toEqual([...CAMERA_DISTANCE_RANGE]);
  });
});

// Value: protects=the preview policy starts at the size the renderer uses until it is told one, and the live view takes the frame's time and the start's preview size (a missing argument there stops the full image or the learned size without a type error, as the bindings take optional and numeric arguments); fails_when=web::PREVIEW_PIXELS and START_PREVIEW_PIXELS drift, frame stops taking the time, startInteractive the preview size or the height assets, or terrainHeight its point; why_new=testing, maintainability and API-contract review, T14 second and third passes (typecheck already fails on a renamed member); seam=the built bindings; no_claim=what the members do (the WebGPU tests)
describe('the live view the controller drives', () => {
  it('starts the previews where the preview policy does, and has what the controller reads', async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    expect(bindings.default_preview_pixels()).toBe(START_PREVIEW_PIXELS);
    expect(bindings.LiveView.prototype.frame.length).toBe(1);
    // canvas, scene, preview first, preview size, height assets.
    expect(bindings.LiveView.startInteractive.length).toBe(5);
    expect(bindings.LiveView.prototype.terrainHeight.length).toBe(2);
  });
});

// Value: protects=the engine's camera helper exists in the built module as a free function of seven arguments (no live view needed, so a restart can ask it before its view exists) and moves a camera in a 2c flow out past the wall while leaving one out of the flow where it is; fails_when=the binding is renamed, moved back onto LiveView, or takes its numbers in another order (the bindings take numbers without a type check); why_new=red-team review found restarts refused while the helper lived on LiveView; seam=the built bindings; no_claim=the search itself (crates/web/src/flow.rs)
describe('camera_static_point', () => {
  it('moves a camera out of a flow faster than light without a live view', async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    expect(bindings.camera_static_point.length).toBe(7);
    // R = 10 m, a 1 m wall, 2c downwards, clocks at 1.
    const bubble = Float64Array.from([0, 0, 0, 10, 1, 2, 0, 0, -1, 1]);
    const [x, y, z] = bindings.camera_static_point(bubble, 0, 0, 0, 1, 0, 0);
    expect(x).toBeGreaterThan(10);
    expect(x).toBeLessThan(11);
    expect([y, z]).toEqual([0, 0]);
    expect([...bindings.camera_static_point(bubble, 30, 0, 0, 1, 0, 0)]).toEqual([30, 0, 0]);
  });
});

// Value: protects=the walking camera stops at the open hangar's door plane where the renderer draws it; fails_when=the door row moves in render::environment::doors and HANGAR_OPENING does not follow (the walker would stop in the yard or climb onto the hill above the hangar); why_new=the open hangar is new (T20, decision R11); seam=the built bindings; no_claim=what the walker sees
describe('hangar_opening', () => {
  it("is the door plane the renderer's hangar opens in", async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    const got = [...bindings.hangar_opening()];
    expect(got.length).toBe(HANGAR_OPENING.length);
    got.forEach((v, i) => expect(v, String(i)).toBeCloseTo(HANGAR_OPENING[i], 12));
  });
});
