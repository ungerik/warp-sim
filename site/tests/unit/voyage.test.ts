import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

import type { SceneFile } from '../../src/live/view';
import {
  advanceVoyage,
  clampView,
  DEFAULT_GALAXY_DISTANCE,
  flightState,
  presetsFor,
  ROCKET_SPEED_RANGE,
  sceneFor,
  telemetryOf,
  viewOfScene,
  VOYAGE_DURATION,
  VOYAGE_TRAVEL,
  voyageDistanceAt,
  warpTimeForSpeed,
} from '../../src/live/voyage';

const voyageFile = JSON.parse(
  readFileSync(resolve(process.cwd(), 'public/demo/voyage.json'), 'utf8'),
) as SceneFile;

describe('voyage flight model', () => {
  it('accelerates from rest across 1 c to 20 c and decelerates back to a stop', () => {
    const base = viewOfScene(voyageFile);
    const at = (timeSec: number) => flightState({ ...base, mode: 'warp-voyage', timeSec });

    expect(at(0).speed).toBe(0);
    expect(at(1.5).speed).toBe(0);
    // Mid-acceleration: subluminal, then crossing c, then superluminal
    expect(at(5.5).speed).toBeGreaterThan(0.1);
    expect(at(5.5).speed).toBeLessThan(1.0);
    expect(at(5.5).accel).toBeGreaterThan(0);

    const tCross = warpTimeForSpeed(1.0);
    expect(at(tCross).speed).toBeCloseTo(1.0, 5);

    // Peak superluminal cruise (default 20 c)
    expect(at(17.0).speed).toBeCloseTo(20.0, 6);
    expect(at(17.0).accel).toBe(0);

    // Custom cruise speed (e.g. 25 c and 100 c) scales the profile cleanly
    const fast = flightState({ ...base, mode: 'warp-voyage', warpPeak: 25.0, timeSec: 17.0 });
    expect(fast.speed).toBeCloseTo(25.0, 6);
    expect(fast.phase).toContain('25 c');

    // Extreme speed + large radius still clamps bubble wall safely above GPU step floor
    const highSpeedJson = sceneFor(
      voyageFile,
      { ...base, mode: 'warp-voyage', warpPeak: 100.0, radius: 24.0, wall: 0.6, timeSec: 17.0 },
      640,
      360,
    );
    const highSpeedBubble = (
      JSON.parse(highSpeedJson) as { entities: { kind: string; wall?: number; speed?: number }[] }
    ).entities.find((e) => e.kind === 'warp_bubble');
    expect(highSpeedBubble?.speed).toBeCloseTo(100.0, 6);
    expect(highSpeedBubble?.wall ?? 0).toBeGreaterThan(1.18);

    // Deceleration
    expect(at(25.0).accel).toBeLessThan(0);

    // Arrived smoothly at rest right in front of the spiral galaxy
    expect(at(31.5).speed).toBe(0);
    expect(at(36.0).speed).toBe(0);
    expect(voyageDistanceAt(0, true)).toBe(0);
    expect(voyageDistanceAt(31.5, true)).toBeCloseTo(VOYAGE_TRAVEL, 6);
    expect(voyageDistanceAt(36.0, true)).toBeCloseTo(VOYAGE_TRAVEL, 6);
  });

  it('computes exact analytical GR warp and SR rocket telemetry', () => {
    const base = viewOfScene(voyageFile);

    // Subluminal warp (0.9 c)
    const warpSub = telemetryOf({ ...base, mode: 'manual-warp', manualSpeed: 0.9 });
    expect(warpSub.forwardShift).toBeCloseTo(1.9, 9);
    expect(warpSub.rearShift).toBeCloseTo(0.1, 9);
    expect(warpSub.horizonOpen).toBe(false);
    expect(warpSub.clockRate).toBe(1.0);

    // Superluminal warp (5.0 c)
    const warpSup = telemetryOf({ ...base, mode: 'manual-warp', manualSpeed: 5.0 });
    expect(warpSup.forwardShift).toBeCloseTo(6.0, 9);
    expect(warpSup.rearShift).toBeNull();
    expect(warpSup.horizonOpen).toBe(true);
    expect(warpSup.clockRate).toBe(1.0);

    // Special relativity rocket (0.9 c, no bubble)
    const sr = telemetryOf({ ...base, mode: 'manual-rocket', manualSpeed: 0.9 });
    expect(sr.hasBubble).toBe(false);
    expect(sr.forwardShift).toBeCloseTo(Math.sqrt(1.9 / 0.1), 9);
    expect(sr.rearShift).toBeCloseTo(Math.sqrt(0.1 / 1.9), 9);
    expect(sr.clockRate).toBeCloseTo(Math.sqrt(1 - 0.81), 9);
    expect(sr.horizonOpen).toBe(false);
  });

  it('produces deterministic scene JSON for warp and rocket modes', () => {
    const base = viewOfScene(voyageFile);
    const warpJson1 = sceneFor(voyageFile, { ...base, mode: 'warp-voyage', timeSec: 12.5 }, 640, 360);
    const warpJson2 = sceneFor(voyageFile, { ...base, mode: 'warp-voyage', timeSec: 12.5 }, 640, 360);
    expect(warpJson1).toBe(warpJson2);

    const parsedWarp = JSON.parse(warpJson1) as { entities: { kind: string }[] };
    expect(parsedWarp.entities.map((e) => e.kind)).toEqual(['warp_bubble', 'voyage']);

    const rocketJson = sceneFor(
      voyageFile,
      {
        ...base,
        mode: 'rocket-voyage',
        timeSec: 17.0,
        hdr: true,
        bloom: true,
        autoExposure: true,
        vignette: true,
      },
      640,
      360,
    );
    const parsedRocket = JSON.parse(rocketJson) as {
      entities: {
        kind: string;
        velocity?: number[];
        hdr?: boolean;
        bloom?: boolean;
        auto_exposure?: boolean;
        vignette?: boolean;
      }[];
    };
    expect(parsedRocket.entities.map((e) => e.kind)).toEqual(['voyage']);
    expect(parsedRocket.entities[0].velocity?.[0]).toBeLessThan(1.0);
    expect(parsedRocket.entities[0].hdr).toBe(true);
    expect(parsedRocket.entities[0].bloom).toBe(true);
    expect(parsedRocket.entities[0].auto_exposure).toBe(true);
    expect(parsedRocket.entities[0].vignette).toBe(true);
    // Demo poster enables bloom + auto-exposure by default and leaves vignette optional (off).
    expect(base.bloom).toBe(true);
    expect(base.autoExposure).toBe(true);
    expect(base.vignette).toBe(false);
  });

  it('advances time when playing, stops when paused, and offers 360° cockpit presets', () => {
    const base = viewOfScene(voyageFile);
    const paused = advanceVoyage({ ...base, playing: false, timeSec: 5.0 }, 0.05);
    expect(paused.timeSec).toBe(5.0);

    const moved = advanceVoyage({ ...base, playing: true, timeSec: 5.0 }, 0.05);
    expect(moved.timeSec).toBeCloseTo(5.05, 9);

    const wrapped = advanceVoyage({ ...base, playing: true, timeSec: VOYAGE_DURATION - 0.01 }, 0.05);
    expect(wrapped.timeSec).toBeCloseTo(0.04, 9);

    const presets = presetsFor(base);
    expect(presets.map((p) => p.name)).toContain('Rear view (180°)');
  });

  // Value: protects=advanceVoyage manual-mode travel and wrap (manual-warp and manual-rocket), speed=0 no-op, non-positive/NaN dt guards, and 0.1 s dt frame-spike clamp; fails_when=manual distance ignores speed or rocket 0.99 c cap, fails to wrap at scaled galaxy travel limit, advances on speed=0 or dt<=0/NaN, or jumps more than 0.1 s after a tab-background spike; why_new=existing voyage.test.ts only tests dynamic warp-voyage play/pause and duration wrap at dt=0.05; seam=none; no_claim=requestAnimationFrame scheduling in VoyageSceneControls
  it('advances and wraps manual modes, ignores speed=0 and dt<=0, and clamps dt at 0.1 s', () => {
    const base = viewOfScene(voyageFile);

    // Non-positive and NaN dt are strict no-ops in both dynamic and manual modes.
    const dynamicView = { ...base, mode: 'rocket-voyage' as const, playing: true, timeSec: 4.0 };
    const manualWarp = {
      ...base,
      mode: 'manual-warp' as const,
      playing: true,
      manualSpeed: 2.0,
      manualDistance: 10.0,
    };
    for (const dt of [0, -0.05, Number.NaN]) {
      expect(advanceVoyage(dynamicView, dt)).toBe(dynamicView);
      expect(advanceVoyage(manualWarp, dt)).toBe(manualWarp);
    }

    // Large dt spikes (e.g. backgrounded tab) clamp to 0.1 s in dynamic and manual modes.
    expect(advanceVoyage(dynamicView, 5.0).timeSec).toBeCloseTo(4.1, 9);
    const rocketWrapped = advanceVoyage(
      { ...dynamicView, timeSec: VOYAGE_DURATION - 0.02 },
      5.0,
    );
    expect(rocketWrapped.timeSec).toBeCloseTo(0.08, 9);
    expect(advanceVoyage(manualWarp, 5.0).manualDistance).toBeCloseTo(10.0 + 0.85 * 2.0 * 0.1, 9);

    // Manual warp travels at 0.85 * speed per second without mutating timeSec, and wraps at scaled maxDist.
    const movedWarp = advanceVoyage(manualWarp, 0.05);
    expect(movedWarp.manualDistance).toBeCloseTo(10.0 + 0.85 * 2.0 * 0.05, 9);
    expect(movedWarp.timeSec).toBe(manualWarp.timeSec);

    const customGalaxyDist = DEFAULT_GALAXY_DISTANCE * 2;
    const customMaxDist = VOYAGE_TRAVEL * 2;
    const wrappedWarp = advanceVoyage(
      { ...manualWarp, galaxyDistance: customGalaxyDist, manualDistance: customMaxDist - 0.05 },
      0.05,
    );
    expect(wrappedWarp.manualDistance).toBeCloseTo(0.85 * 2.0 * 0.05 - 0.05, 9);

    // Manual rocket travels proportionally to speed, clamps speed at 0.99 c, and wraps at VOYAGE_TRAVEL.
    const manualRocket = {
      ...base,
      mode: 'manual-rocket' as const,
      playing: true,
      manualSpeed: 0.8,
      manualDistance: 5.0,
    };
    expect(advanceVoyage(manualRocket, 0.05).manualDistance).toBeCloseTo(5.0 + 0.85 * 0.8 * 0.05, 9);

    const overspeedRocket = advanceVoyage(
      { ...manualRocket, manualSpeed: 5.0, manualDistance: VOYAGE_TRAVEL - 0.02 },
      0.05,
    );
    expect(overspeedRocket.manualDistance).toBeCloseTo(
      0.85 * ROCKET_SPEED_RANGE[1] * 0.05 - 0.02,
      9,
    );

    // Speed = 0 in manual modes returns the view unchanged even while playing.
    const stoppedWarp = { ...manualWarp, manualSpeed: 0 };
    const stoppedRocket = { ...manualRocket, manualSpeed: 0 };
    expect(advanceVoyage(stoppedWarp, 0.05)).toBe(stoppedWarp);
    expect(advanceVoyage(stoppedRocket, 0.05)).toBe(stoppedRocket);
  });

  // Value: protects=viewOfScene honors prefers-reduced-motion: reduce (opens paused) and dynamic-range: high (enables hdr only when scene omits hdr, never overriding explicit hdr: false); fails_when=reduced-motion opens playing, HDR display fails to default hdr on when omitted, or dynamic-range: high overrides an explicit hdr: false in the scene JSON; why_new=no unit test stubs window.matchMedia to exercise viewOfScene media-query branches; seam=none; no_claim=browser CSS/compositor HDR or reduced-motion rendering
  it('applies prefers-reduced-motion and dynamic-range media queries in viewOfScene without overriding explicit hdr', () => {
    const originalDescriptor = Object.getOwnPropertyDescriptor(window, 'matchMedia');
    const setMatchMedia = (matches: Record<string, boolean>) => {
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: (query: string) =>
          ({
            matches: Boolean(matches[query]),
            media: query,
            onchange: null,
            addListener: () => {},
            removeListener: () => {},
            addEventListener: () => {},
            removeEventListener: () => {},
            dispatchEvent: () => false,
          }) as MediaQueryList,
      });
    };

    type MutableScene = Omit<SceneFile, 'entities'> & {
      entities: Array<Record<string, unknown>>;
    };

    const withVoyageHdr = (hdr: boolean | undefined): SceneFile => {
      const cloned = structuredClone(voyageFile) as unknown as MutableScene;
      const flight = cloned.entities.find((e) => e.kind === 'voyage')!;
      if (hdr === undefined) delete flight.hdr;
      else flight.hdr = hdr;
      return cloned as SceneFile;
    };

    try {
      // Reduced motion opens paused; standard motion opens playing.
      setMatchMedia({ '(prefers-reduced-motion: reduce)': true, '(dynamic-range: high)': false });
      const reduced = viewOfScene(withVoyageHdr(undefined));
      expect(reduced.playing).toBe(false);
      expect(reduced.hdr).toBe(false);

      setMatchMedia({ '(prefers-reduced-motion: reduce)': false, '(dynamic-range: high)': false });
      const normal = viewOfScene(withVoyageHdr(undefined));
      expect(normal.playing).toBe(true);
      expect(normal.hdr).toBe(false);
      // Explicit hdr: true still wins on an SDR display.
      expect(viewOfScene(withVoyageHdr(true)).hdr).toBe(true);

      // HDR display enables hdr when scene omits it, but must NOT override explicit hdr: false.
      setMatchMedia({ '(prefers-reduced-motion: reduce)': false, '(dynamic-range: high)': true });
      expect(viewOfScene(withVoyageHdr(undefined)).hdr).toBe(true);
      expect(viewOfScene(withVoyageHdr(false)).hdr).toBe(false);

      // Rocket-only scene (no warp_bubble) also honors both media queries.
      const rocketOnly = structuredClone(voyageFile) as unknown as MutableScene;
      rocketOnly.entities = rocketOnly.entities.filter((e) => e.kind !== 'warp_bubble');
      setMatchMedia({ '(prefers-reduced-motion: reduce)': true, '(dynamic-range: high)': true });
      const rocketView = viewOfScene(rocketOnly as SceneFile);
      expect(rocketView.mode).toBe('rocket-voyage');
      expect(rocketView.timeSec).toBe(0);
      expect(rocketView.playing).toBe(false);
      expect(rocketView.hdr).toBe(true);
    } finally {
      if (originalDescriptor) {
        Object.defineProperty(window, 'matchMedia', originalDescriptor);
      } else {
        Reflect.deleteProperty(window, 'matchMedia');
      }
    }
  });

  // Value: protects=SR rocket sceneFor compensates look_at.x by 1/gamma so oblique cockpit angles match the rocket rest frame, voyage.json matches the opening dynamic frame, and viewOfScene/clampView reject or sanitize NaN; fails_when=SR 45° look_at omits 1/gamma, poster distance drifts from opening frame, or NaN leaks into VoyageView; why_new=Step 11 Codex/adversarial review found SR angle stretching, poster distance jump, and NaN leakage; seam=none; no_claim=full 3D GPU ray tracing (crates/oracle/tests/tiles.rs)
  it('compensates SR rocket camera angles by 1/gamma, matches poster distance, and guards NaN', () => {
    const start = viewOfScene(voyageFile);
    const opening = flightState(start);
    const rawVoyage = (voyageFile.entities as Array<{ kind: string; distance?: number }>).find(
      (e) => e.kind === 'voyage',
    );
    expect(Math.abs(opening.distance - (rawVoyage?.distance ?? -1))).toBeLessThan(1e-4);

    // At 0.96 c (1/gamma = 0.28), 45° yaw in pure-SR rocket mode scales look_at[0] by 0.28.
    const srView = clampView({
      ...start,
      mode: 'manual-rocket',
      manualSpeed: 0.96,
      yawDeg: 45,
      pitchDeg: 0,
    });
    const srScene = JSON.parse(sceneFor(voyageFile, srView, 320, 180)) as {
      camera: { look_at: [number, number, number] };
    };
    const invGamma = Math.sqrt(1 - 0.96 * 0.96);
    expect(srScene.camera.look_at[0] / srScene.camera.look_at[1]).toBeCloseTo(invGamma, 6);

    // Inside a warp bubble at 20 c, spacetime is flat inside the cockpit (no 1/gamma stretch).
    const warpView = clampView({
      ...start,
      mode: 'manual-warp',
      manualSpeed: 20,
      yawDeg: 45,
      pitchDeg: 0,
    });
    const warpScene = JSON.parse(sceneFor(voyageFile, warpView, 320, 180)) as {
      camera: { look_at: [number, number, number] };
    };
    expect(warpScene.camera.look_at[0] / warpScene.camera.look_at[1]).toBeCloseTo(1.0, 6);

    // NaN guards in viewOfScene and clampView.
    const badFile = structuredClone(voyageFile) as SceneFile;
    badFile.camera.vertical_fov_deg = Number.NaN;
    expect(() => viewOfScene(badFile)).toThrow(/non-finite/i);

    const sanitized = clampView({
      ...start,
      yawDeg: Number.NaN,
      pitchDeg: Number.NaN,
      fovDeg: Number.NaN,
      radius: Number.NaN,
      wall: Number.NaN,
      manualDistance: Number.NaN,
    });
    expect(Number.isFinite(sanitized.yawDeg)).toBe(true);
    expect(Number.isFinite(sanitized.pitchDeg)).toBe(true);
    expect(Number.isFinite(sanitized.fovDeg)).toBe(true);
    expect(Number.isFinite(sanitized.radius)).toBe(true);
    expect(Number.isFinite(sanitized.wall)).toBe(true);
    expect(sanitized.manualDistance).toBe(0);
  });
});
