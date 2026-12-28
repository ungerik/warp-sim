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
import type { World } from '../../src/live/camera';
import {
  CLOCK_RANGE,
  clampView,
  dialRanges,
  HANGAR_OPENING,
  HOVER_RANGE,
  RADIUS_RANGE,
  SPEED_RANGE,
  sceneFor,
  TILT_RANGE,
  viewOfScene,
  WALL_RANGE,
} from '../../src/live/ground';
import { DEBUG_LAYERS, DEBUG_RAMP, DEBUG_SCALES, ENDINGS } from '../../src/live/debug';
import { CAMERA_DISTANCE_RANGE, type SceneFile } from '../../src/live/view';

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

describe('debug_layers_json', () => {
  it('is what the legend says: the same scales, ramp and colour for every ending', async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    const drawn = JSON.parse(bindings.debug_layers_json());
    expect(drawn.scales).toEqual(DEBUG_SCALES);
    expect(drawn.ramp).toEqual(DEBUG_RAMP);
    const CANCELLED = 9;
    const legend = ENDINGS.flatMap(({ codes, colour }) => codes.map((code) => ({ code, colour })));
    expect(legend.sort((a, b) => a.code - b.code)).toEqual(
      drawn.endings.filter(({ code }: { code: number }) => code !== CANCELLED),
    );
    // A layer's name and how far it covers the picture.
    expect(bindings.LiveView.prototype.setDebugLayer.length).toBe(2);
    expect(DEBUG_LAYERS.map(({ layer }) => layer)).toEqual(['picture', 'steps', 'evaluations', 'ending']);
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
    // A pixel's place across and down the picture; then its ray, when it is done.
    expect(bindings.LiveView.prototype.recordRay.length).toBe(2);
    expect(bindings.LiveView.prototype.takeRay.length).toBe(0);
    expect(bindings.LiveView.prototype.cancelRays.length).toBe(0);
  });
});

// Value: protects=the engine's camera helper exists in the built module as a free function of seven arguments (no live view needed, so a restart can ask it before its view exists) and moves a camera in a 2c flow out past the wall while leaving one out of the flow where it is; fails_when=the binding is renamed, moved back onto LiveView, or takes its numbers in another order (the bindings take numbers without a type check); why_new=red-team review found restarts refused while the helper lived on LiveView; seam=the built bindings; no_claim=the search itself (crates/web/src/flow.rs)
describe('camera_static_point', () => {
  it('moves a camera out of a flow faster than light without a live view', async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    expect(bindings.camera_static_point.length).toBe(7);
    // R = 10 m, a 1 m wall, 2c downwards, clocks at 1.
    const bubble = Float64Array.from([0, 0, 0, 10, 1, 2, 0, 0, -1, 1, 0]);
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

// Value: protects=every corner of Demo 6's dials makes a scene the validator takes: the craft from the lowest to the highest hover (100 m) and tilt, the widest bubble with the thinnest wall, the fastest flow down and sideways, the slowest and fastest clocks, Lazar's Omicron and Delta lobes at the corners of their own ranges (three overlapping lobes add their clocks' deficits and their flows to the wall bound), the camera moved out of the flow by the engine's helper; fails_when=a dial's range grows past what the validator allows (the wall bound grows with the bubble's height above the origin: at 100 m, the hull tilted 90° and lifted by its drop, the 0.2 m wall keeps only 1.1 times its bound), or the helper leaves the camera in the flow; why_new=the hover range went from 20 m to 100 m at the owner's request; seam=the built bindings (scene_revision_id validates, camera_static_point moves the camera); no_claim=what the GPU draws there (the WebGPU tests)
describe("Demo 6's dial corners", () => {
  it('all make scenes the validator takes', async () => {
    const bindings = await import('../../src/wasm/warp_sim.js');
    bindings.initSync({ module: readFileSync(wasm) });
    const base = JSON.parse(readFileSync(join(site, 'public/demo/s4/papoose.json'), 'utf8')) as SceneFile;
    const world: World = {
      terrainHeight: () => Number.NaN,
      staticPoint: (bubbles, point, direction) => {
        const out = bindings.camera_static_point(Float64Array.from(bubbles), ...point, ...direction);
        return [out[0], out[1], out[2]];
      },
    };
    const start = viewOfScene(base);
    let checked = 0;
    for (const hover of HOVER_RANGE)
      for (const tiltDeg of TILT_RANGE)
        for (const flowDeg of [0, 90])
          for (const clockRate of CLOCK_RANGE) {
            const view = clampView({
              ...start,
              hover,
              tiltDeg,
              bubble: { radius: RADIUS_RANGE[1], wall: WALL_RANGE[0], speed: SPEED_RANGE[1], flowDeg, clockRate },
            });
            const json = sceneFor(base, view, 64, 36, world);
            expect(() => bindings.scene_revision_id(json), `${JSON.stringify(view.bubble)} at ${hover} m, ${tiltDeg}°`).not.toThrow();
            checked += 1;
          }
    expect(checked).toBe(16);
    // Lazar's lobes: the widest lobes with the thinnest walls, the fastest
    // flows and the slowest and fastest clocks their arrangement allows.
    for (const lobes of ['omicron', 'delta'] as const) {
      const r = dialRanges({ lobes });
      for (const hover of HOVER_RANGE)
        for (const tiltDeg of TILT_RANGE)
          for (const flowDeg of [0, 90])
            for (const clockRate of r.clock) {
              const bubble = { lobes, radius: r.radius[1], wall: r.wall[0], speed: r.speed[1], flowDeg, clockRate };
              const view = clampView({ ...start, hover, tiltDeg, bubble });
              const json = sceneFor(base, view, 64, 36, world);
              expect(() => bindings.scene_revision_id(json), `${JSON.stringify(view.bubble)} at ${hover} m, ${tiltDeg}°`).not.toThrow();
              checked += 1;
            }
    }
    expect(checked).toBe(48);
    // Lazar's heart around the craft: its own wall range, four times the
    // sphere's bound.
    const heart = dialRanges({ shape: 'heart' });
    for (const hover of HOVER_RANGE)
      for (const tiltDeg of TILT_RANGE)
        for (const flowDeg of [0, 90])
          for (const clockRate of heart.clock) {
            const bubble = { shape: 'heart' as const, radius: heart.radius[1], wall: heart.wall[0], speed: heart.speed[1], flowDeg, clockRate };
            const view = clampView({ ...start, hover, tiltDeg, bubble });
            const json = sceneFor(base, view, 64, 36, world);
            expect(JSON.parse(json).entities.find((e: { kind: string }) => e.kind === 'warp_bubble').shape).toBe('heart');
            expect(() => bindings.scene_revision_id(json), `${JSON.stringify(view.bubble)} at ${hover} m, ${tiltDeg}°`).not.toThrow();
            checked += 1;
          }
    expect(checked).toBe(64);
  });
});
