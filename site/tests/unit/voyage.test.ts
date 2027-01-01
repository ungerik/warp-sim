import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

import { fixed } from '../../src/components/passing-bubble';
import { voyage, widest } from '../../src/components/voyage';
import type { SceneFile } from '../../src/live/view';
import {
  advanceVoyage,
  bubbleSupportRadius,
  clampView,
  DEFAULT_GALAXY_DISTANCE,
  dolly,
  dragShip,
  effectiveOutsideDistance,
  flightState,
  flyRound,
  HUD_SPECTRUM_THZ,
  HUD_SPEED_MAX,
  hudShift,
  look,
  outsideLook,
  outsideTelemetryOf,
  outsideTimeRange,
  passTimes,
  presetsFor,
  ROCKET_SPEED_RANGE,
  sceneFor,
  setFollow,
  setViewpoint,
  shipDirections,
  shipInPicture,
  sideOf,
  speedGauge,
  spectrumPosition,
  spectrumWindow,
  telemetryOf,
  viewOfScene,
  VISIBLE_THZ,
  VOYAGE_DURATION,
  VOYAGE_TRAVEL,
  type VoyageView,
  voyageDistanceAt,
  warpTimeForSpeed,
  withPassing,
  timePerMapUnit,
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

  // Value: protects=pulling the ship over the map reaches the part of the pass where it is seen, at every speed; fails_when=time follows x / v also where the ship is off the map before its light arrives; why_new=review finding: at 10 c and 20 c every place on the map gave the same time; seam=none; no_claim=the pointer's way there
  it('pulls a fast ship through its whole pass on the map', () => {
    const halfWidth = 96;
    for (const outsideSpeed of [0.5, 1, 2, 3, 5, 10, 20]) {
      const view: VoyageView = { ...viewOfScene(voyageFile), viewpoint: 'outside', outsideSpeed };
      const { rate, followsPointer } = timePerMapUnit(view, halfWidth);
      expect(followsPointer, `${outsideSpeed} c`).toBe(outsideSpeed <= 2);
      if (followsPointer) expect(rate).toBe(1 / outsideSpeed);
      else {
        const [start, end] = outsideTimeRange(outsideSpeed, 40, view.radius, view.wall);
        expect(rate * 2 * halfWidth).toBeCloseTo(end - start, 9);
      }
    }
  });

  // Value: protects=keys and pointer do outside what the reader sees: the right arrow looks right from either viewpoint, and nothing invisible is taken hold of; fails_when=the outside view keeps the cockpit's sign, or a press where the switched-off ship would be drags time; why_new=review findings; seam=none; no_claim=what the browser sends
  it('turns right with the right arrow, and takes hold of the ship only where one is drawn', () => {
    const start: VoyageView = { ...viewOfScene(voyageFile), viewpoint: 'outside', outsideTime: 30 };
    const right = (view: VoyageView) => voyage.arrow(view, 10, 0, false, voyageFile);
    expect(right(start).outsideYawDeg).toBeGreaterThan(start.outsideYawDeg);
    // The cockpit's yaw grows to port.
    const inside: VoyageView = { ...start, viewpoint: 'cockpit' };
    expect(right(inside).yawDeg).toBeLessThan(inside.yawDeg);

    const at = shipInPicture(start)!;
    const place = { x: 0.5 + (at.x * 9) / 32, y: 0.5 - at.y / 2 };
    const held = (view: VoyageView) => voyage.press!(view, place, false, voyageFile).outsideHeld;
    expect(held(start)).toBe(true);
    expect(held({ ...start, ship: false })).toBe(true);
    expect(held({ ...start, ship: false, marks: false })).toBe(false);
  });

  // Value: protects=no mark stands where the ship is not while the reader looks round a recorded light ray; fails_when=the outside marks are drawn for the view's own camera then; why_new=review finding; seam=none; no_claim=when OrbitView moves the camera
  it('draws no marks for a picture taken from elsewhere', () => {
    const view: VoyageView = { ...viewOfScene(voyageFile), viewpoint: 'outside', outsideTime: 30 };
    expect(voyage.overlay!(view, false)).not.toBeNull();
    expect(voyage.overlay!(view, true)).toBeNull();
    expect(voyage.overlay!({ ...view, viewpoint: 'cockpit' }, true)).not.toBeNull();
  });

  // Value: protects=the edge the "Really here now" mark sits at while the ship is behind the camera; fails_when=the side is read off the track's direction, which is the wrong edge once the reader faces away from it; why_new=review finding; seam=none; no_claim=where on the edge
  it('points to the side the ship is on, also behind the camera', () => {
    const view: VoyageView = { ...viewOfScene(voyageFile), viewpoint: 'outside', outsideTime: 30 };
    const side = (outsideYawDeg: number) => {
      const turned = { ...view, outsideYawDeg };
      return sideOf(turned, shipDirections(turned).now);
    };
    expect(side(0)).toBe(1);
    expect(side(180)).toBe(-1);
    expect(side(-90)).toBe(1);
  });

  // Value: protects=the time slider, Restart and the map cover the times the view can hold; fails_when=they take the wall of the dial where the renderer needs a thicker one; why_new=review finding; seam=none; no_claim=the range itself
  it('keeps the shown pass to the times the view is held to', () => {
    const view = clampView({ ...viewOfScene(voyageFile), viewpoint: 'outside', outsideSpeed: 20, radius: 24, wall: 0.6 });
    const [start, end] = passTimes(view);
    expect(clampView({ ...view, outsideTime: -1e6 }).outsideTime).toBe(start);
    expect(clampView({ ...view, outsideTime: 1e6 }).outsideTime).toBe(end);
  });

  it('writes no minus sign before a zero', () => {
    expect(fixed(-0.3, 0)).toBe('0');
    expect(fixed(-0.04, 1)).toBe('0.0');
    expect(fixed(-12.34, 1)).toBe('-12.3');
  });

  // Value: protects=a readout beside a slider keeps its width while time runs; fails_when=the room is kept for the start of a pass at 0.5 c (-87.0), narrower than its end (294.0); why_new=review finding; seam=none; no_claim=widths in pixels
  it('keeps room for the widest time', () => {
    expect(widest([-87, 294])).toBe('294.0');
    expect(widest([-1054, 294])).toBe('-1054.0');
    expect(widest([-847, 1054])).toBe('1054.0');
  });

  // Value: protects=a pass opens with the ship outside the picture and names what is in it, at every speed and bubble the dials reach; fails_when=the start of a pass takes light for straight (near c the ship then opens in the picture), or the phase follows the unbent Mach cone instead of the ship's first light; why_new=review findings; seam=none; no_claim=what the renderer draws
  it('opens a pass before the ship is in the picture, and says when it lights up', () => {
    for (const outsideSpeed of [0.1, 0.5, 0.9, 1, 1.05, 2, 20])
      for (const [radius, wall] of [[10, 1.8], [24, 0.6], [4, 5]]) {
        const view = clampView({
          ...viewOfScene(voyageFile),
          viewpoint: 'outside',
          outsideSpeed,
          radius,
          wall,
          outsideTime: -1e6,
        });
        const { sight } = outsideTelemetryOf(view);
        if (outsideSpeed > 1) expect(sight).toBeUndefined();
        else expect(sight!.angleDeg, `${outsideSpeed} c, ${radius}`).toBeLessThan(-46);
      }
    const at = (outsideTime: number) =>
      outsideTelemetryOf({ ...viewOfScene(voyageFile), viewpoint: 'outside', outsideTime }).phase;
    expect(at(22.9)).toMatch(/outer wall tail/i);
    expect(at(23.2)).toMatch(/lights up/i);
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

describe('cockpit speed HUD gauge', () => {
  // The bar fills from 0 to 20 c; the readout has one digit after the point,
  // rounded to the nearest tenth but never to light speed from below.
  it('fills the bar in proportion to the speed', () => {
    const g = speedGauge(12.34);
    expect(g.text).toBe('12.3');
    expect(g.level).toBeCloseTo(12.34 / HUD_SPEED_MAX, 12);
    expect(g.over).toBe(false);
    expect(speedGauge(0)).toEqual({ text: '0.0', level: 0, over: false });
    expect(speedGauge(20)).toEqual({ text: '20.0', level: 1, over: false });
    expect(speedGauge(2.3).text).toBe('2.3');
    expect(speedGauge(2.37).text).toBe('2.4');
    expect(speedGauge(0.94).text).toBe('0.9');
  });

  it('never reads a rocket below light speed as 1.0 c', () => {
    // The rocket voyage cruises at 0.96 c; the manual rocket tops out at 0.99 c.
    expect(speedGauge(0.96).text).toBe('0.9');
    expect(speedGauge(0.99).text).toBe('0.9');
    expect(speedGauge(1).text).toBe('1.0');
  });

  it('pins the bar full past 20 c and keeps the true speed in the readout', () => {
    expect(speedGauge(100)).toEqual({ text: '100.0', level: 1, over: true });
    // The pulse follows the readout: 20.0 c never pulses, 20.1 c does.
    expect(speedGauge(19.96)).toMatchObject({ text: '20.0', over: false });
    expect(speedGauge(20.04)).toMatchObject({ text: '20.0', over: false });
    expect(speedGauge(20.1)).toMatchObject({ text: '20.1', over: true });
  });

  it('reads a negative or non-finite speed as rest', () => {
    for (const speed of [-1, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(speedGauge(speed)).toEqual({ text: '0.0', level: 0, over: false });
    }
  });
});

describe('cockpit spectrum HUD window', () => {
  // The scale spans every source frequency seen as visible light straight
  // ahead from rest to 20 c (g = 1 .. 21); the window is the band seen now.
  it('spans the visible band at rest and its 21-fold redder source at 20 c', () => {
    expect(VISIBLE_THZ[0]).toBeCloseTo(299_792.458 / 740, 9);
    expect(VISIBLE_THZ[1]).toBeCloseTo(299_792.458 / 380, 9);
    expect(HUD_SPECTRUM_THZ[0]).toBeCloseTo(VISIBLE_THZ[0] / 21, 9);
    expect(spectrumPosition(HUD_SPECTRUM_THZ[1])).toBe(0);
    expect(spectrumPosition(HUD_SPECTRUM_THZ[0])).toBeCloseTo(1, 12);

    const rest = spectrumWindow(1);
    expect(rest.thz).toEqual([VISIBLE_THZ[0], VISIBLE_THZ[1]]);
    expect(rest.labels).toEqual(['405', '789']);
    expect(rest.from).toBe(0);
    expect(rest.over).toBe(false);

    const top = spectrumWindow(21);
    expect(top.labels).toEqual(['19.3', '37.6']);
    expect(top.to).toBeCloseTo(1, 12);
    expect(top.over).toBe(false);
  });

  it('slides the window without stretching it: a shift of g divides the source band by g', () => {
    const rest = spectrumWindow(1);
    const at2c = spectrumWindow(3);
    expect(at2c.thz[0]).toBeCloseTo(VISIBLE_THZ[0] / 3, 9);
    expect(at2c.thz[1]).toBeCloseTo(VISIBLE_THZ[1] / 3, 9);
    expect(at2c.from).toBeCloseTo(Math.log(3) / Math.log(HUD_SPECTRUM_THZ[1] / HUD_SPECTRUM_THZ[0]), 12);
    expect(at2c.to - at2c.from).toBeCloseTo(rest.to - rest.from, 12);
  });

  it('pins the window at the top past 20 c, and reads a bad shift as none', () => {
    const fast = spectrumWindow(101);
    expect(fast.over).toBe(true);
    expect(fast.to).toBeCloseTo(1, 12);
    expect(fast.thz[0]).toBeCloseTo(VISIBLE_THZ[0] / 101, 9);
    // It pulses with the speed bar: not while the readout says 20.0 c (20.04 c,
    // g = 21.04), and from 20.1 c on.
    for (const speed of [20, 20.04, 20.1, 42]) {
      expect(spectrumWindow(1 + speed).over, `${speed} c`).toBe(speedGauge(speed).over);
    }
    expect(spectrumWindow(21.1).over).toBe(true);
    for (const shift of [0, -2, Number.NaN]) expect(spectrumWindow(shift).labels).toEqual(['405', '789']);
  });

  it('follows the forward shift of the flight, and none with the Doppler shift off', () => {
    const base = viewOfScene(voyageFile);
    const warp = { ...base, mode: 'manual-warp' as const, manualSpeed: 2 };
    expect(hudShift(warp)).toBeCloseTo(3, 12);
    expect(hudShift({ ...warp, doppler: false })).toBe(1);
    const rocket = { ...base, mode: 'manual-rocket' as const, manualSpeed: 0.6 };
    expect(hudShift(rocket)).toBeCloseTo(2, 12);
  });
});

describe('outside camera passing warp bubble', () => {
  it('computes exact subluminal and superluminal optical-boom telemetry', () => {
    const base = viewOfScene(voyageFile);
    const sub = outsideTelemetryOf({
      ...base,
      viewpoint: 'outside',
      outsideSpeed: 0.5,
      outsideDistance: 60,
      outsideTime: 60,
    });
    expect(sub.superluminal).toBe(false);
    expect(sub.boomTime).toBeNull();
    expect(sub.firstLight).toBeNull();
    // Through the bubble light gains ground, so the ship is seen past the
    // place a straight line would give: a little right of broadside.
    expect(sub.sight!.angleDeg).toBeGreaterThan(2);
    expect(sub.sight!.angleDeg).toBeLessThan(8);
    expect(sub.sightX).toBeCloseTo(0.5 * (60 - sub.sight!.delay), 9);
    expect(sub.phase).toMatch(/broadside/i);

    // At 2 c and D = 60, centre boom arrives at 60 * sqrt(3)/2 ≈ 51.96 at -30°;
    // the r = R wall midpoint arrives R = 10 earlier (41.96), and the outer wall
    // shell R + 4 * 1.8 = 17.2 arrives at 34.76.
    const supCalm = outsideTelemetryOf({
      ...base,
      viewpoint: 'outside',
      outsideSpeed: 2.0,
      outsideDistance: 60,
      outsideTime: 30,
    });
    expect(supCalm.phase).toMatch(/sky still calm/i);
    expect(supCalm.boomTime).toBeCloseTo(60 * Math.sqrt(3) / 2, 9);
    expect(supCalm.wallBoomTime).toBeCloseTo(60 * Math.sqrt(3) / 2 - 10, 9);
    expect(supCalm.outerWallBoomTime).toBeCloseTo(60 * Math.sqrt(3) / 2 - 17.2, 9);
    expect(supCalm.boomAngleDeg).toBeCloseTo(-30, 9);
    expect(supCalm.sight).toBeUndefined();
    expect(supCalm.firstLight).toBeCloseTo(40.4, 1);

    // At t = 40 (between outer wall shell 34.8 and r = R wall 42.0), rays along
    // the Mach cone already streak and blueshift through the outer wall tail.
    const supTail = outsideTelemetryOf({
      ...base,
      viewpoint: 'outside',
      outsideSpeed: 2.0,
      outsideDistance: 60,
      outsideTime: 40,
    });
    expect(supTail.superluminal).toBe(true);
    expect(supTail.phase).toMatch(/outer wall tail/i);
    expect(supTail.sight).toBeUndefined();

    const supAfter = outsideTelemetryOf({
      ...base,
      viewpoint: 'outside',
      outsideSpeed: 2.0,
      outsideDistance: 60,
      outsideTime: 60,
    });
    expect(supAfter.phase).toMatch(/forward ring/i);
    // One picture of the ship, never a second one flying backwards.
    expect(supAfter.sight!.angleDeg).toBeGreaterThan(10);
    expect(supAfter.sightX!).toBeLessThan(supAfter.bubbleX - 100);
  });

  it('produces deterministic scene JSON for the same scene time and keeps camera outside support', () => {
    const base = viewOfScene(voyageFile);
    const out = clampView({
      ...base,
      viewpoint: 'outside',
      outsideSpeed: 2.0,
      outsideDistance: 60,
      outsideTime: 56.0,
    });
    const json1 = sceneFor(voyageFile, out, 640, 360);
    const jsonMid = sceneFor(voyageFile, { ...out, outsideTime: 90.0 }, 640, 360);
    const json2 = sceneFor(voyageFile, { ...out, outsideTime: 56.0 }, 640, 360);
    expect(json1).toBe(json2);
    expect(json1).not.toBe(jsonMid);

    const parsed = JSON.parse(json1) as {
      camera: { time: number; position: number[]; look_at: number[] };
      entities: {
        kind: string;
        outside?: boolean;
        starfield?: boolean;
        velocity?: number[];
        ship?: boolean;
        track_lights?: { radius: number; spacing: number };
      }[];
    };
    expect(parsed.camera.time).toBe(56);
    expect(parsed.camera.position).toEqual([-112, -60, 0]);
    expect(parsed.camera.look_at).toEqual([-112, -59, 0]);
    const flight = parsed.entities.find((e) => e.kind === 'voyage')!;
    expect(flight.outside).toBe(true);
    expect(flight.starfield).toBe(false);
    expect(flight.velocity).toEqual([2, 0, 0]);
    expect(flight.ship).toBe(true);
    // The rows of lights clear the bubble and stay between it and the camera.
    expect(flight.track_lights!.radius).toBeGreaterThan(bubbleSupportRadius(10, 1.8));
    expect(flight.track_lights!.radius).toBeLessThan(effectiveOutsideDistance(30, 10, 1.8));
    const bare = JSON.parse(sceneFor(voyageFile, { ...out, ship: false, trackLights: false }, 640, 360)) as typeof parsed;
    expect(Object.keys(bare.entities.find((e) => e.kind === 'voyage')!)).not.toEqual(
      expect.arrayContaining(['ship']),
    );

    // Large bubble with thick wall pushes effective standoff strictly outside support sphere.
    const bigSupport = bubbleSupportRadius(24, 5);
    const bigDist = effectiveOutsideDistance(30, 24, 5);
    expect(bigDist).toBeGreaterThan(bigSupport + 3);
    const bigJson = JSON.parse(
      sceneFor(voyageFile, { ...out, radius: 24, wall: 5, outsideDistance: 30 }, 640, 360),
    ) as { camera: { position: number[] } };
    expect(Math.abs(bigJson.camera.position[1])).toBe(bigDist);
  });

  it('advances outsideTime independently and preserves cockpit state across viewpoint switches', () => {
    const start = clampView({
      ...viewOfScene(voyageFile),
      yawDeg: 42,
      pitchDeg: 11,
      timeSec: 14.5,
      playing: true,
    });
    const out = { ...start, viewpoint: 'outside' as const };
    const [tMin, tMax] = outsideTimeRange(out.outsideSpeed, out.outsideDistance, out.radius);
    const stepped = advanceVoyage({ ...out, outsideTime: tMax - 0.05 }, 0.1);
    expect(stepped.outsideTime).toBeGreaterThanOrEqual(tMin);
    expect(stepped.outsideTime).toBeLessThan(tMax);
    // Dragging and advancing outside must never mutate cockpit orientation or flight time.
    const looked = look(stepped, 25, -10);
    const back = { ...looked, viewpoint: 'cockpit' as const };
    expect(back.yawDeg).toBe(42);
    expect(back.pitchDeg).toBe(11);
    expect(back.timeSec).toBe(14.5);
    expect(presetsFor(start, out).map((p) => p.name)).toContain('Optical boom');
    expect(presetsFor(start, back).map((p) => p.name)).toContain('Rear view (180°)');
  });

  // Value: protects=the reader's moves outside: a held ship stays under the pointer, flying round keeps it in place in the picture, following keeps it in the middle, another distance or speed keeps its direction, and playback waits while it is held; fails_when=one of them moves time or the camera inconsistently with the ship's light; why_new=all of them are new; seam=none; no_claim=pointer events (orbit-view.test.tsx)
  const passing = (change: Partial<VoyageView>) =>
    clampView({ ...setViewpoint(viewOfScene(voyageFile), 'outside'), outsideSpeed: 2, outsideDistance: 40, outsideTime: 26, ...change });

  it('keeps a held ship under the pointer, and brings it back from before its first light', () => {
    for (const outsideSpeed of [0.5, 2, 5]) {
      let view = passing({ outsideSpeed, outsideTime: 32 });
      const from = shipInPicture(view)!.x;
      for (let i = 0; i < 10; i++) view = dragShip(view, 0.03);
      expect(shipInPicture(view)!.x - from).toBeCloseTo(0.3, 2);
      expect(view.outsideTime).toBeGreaterThan(32);
    }
    const early = dragShip(passing({}), -1.5);
    expect(shipInPicture(early)).toBeUndefined();
    let back = early;
    for (let i = 0; i < 60; i++) back = dragShip(back, 0.05);
    expect(shipInPicture(back)).toBeDefined();
  });

  it('flies round the ship without moving it in the picture, and follows it', () => {
    const view = passing({});
    const at = shipInPicture(view)!;
    const flown = flyRound(view, 12, 25);
    expect(flown.outsideElevationDeg).toBe(25);
    expect(flown.outsideTime).toBeGreaterThan(view.outsideTime);
    // Off the middle, turning the camera shears the place a little.
    expect(Math.abs(shipInPicture(flown)!.x - at.x)).toBeLessThan(0.1);
    expect(Math.abs(shipInPicture(flown)!.y - at.y)).toBeLessThan(0.1);

    const following = setFollow(flown, true);
    for (const outsideTime of [24, 30, 45, 80]) {
      const seen = shipInPicture({ ...following, outsideTime })!;
      expect(seen.x).toBeCloseTo(0, 9);
      expect(seen.y).toBeCloseTo(0, 9);
    }
    // Letting go leaves the camera turned to where it looked.
    const { outsideYawDeg, outsidePitchDeg } = setFollow(following, false);
    expect(outsideYawDeg).toBeCloseTo(outsideLook(following).yawDeg, 9);
    expect(outsidePitchDeg).toBeCloseTo(outsideLook(following).pitchDeg, 9);
    // The camera stays outside the bubble at every elevation.
    const { camera } = JSON.parse(sceneFor(voyageFile, passing({ outsideElevationDeg: 60 }), 640, 360)) as {
      camera: { position: number[] };
    };
    expect(Math.hypot(camera.position[1], camera.position[2])).toBeCloseTo(40, 9);
    expect(camera.position[2]).toBeGreaterThan(30);
  });

  it('keeps the ship’s direction when the distance, the speed or the bubble changes', () => {
    const view = passing({ outsideTime: 32 });
    const angle = outsideTelemetryOf(view).sight!.angleDeg;
    for (const next of [
      dolly(view, 1.6),
      withPassing(view, { outsideSpeed: 0.7 }),
      withPassing(view, { radius: 6 }),
    ]) {
      expect(outsideTelemetryOf(next).sight!.angleDeg).toBeCloseTo(angle, 4);
    }
    // Never nearer than the bubble's own reach.
    expect(outsideTelemetryOf(dolly(view, 0.01)).distance).toBeGreaterThan(bubbleSupportRadius(10, 1.8) + 3);
  });

  it('waits while the ship is held, and gives each side its own field of view', () => {
    const view = passing({ playing: true });
    expect(advanceVoyage({ ...view, outsideHeld: true }, 0.05).outsideTime).toBe(view.outsideTime);
    expect(advanceVoyage(view, 0.05).outsideTime).toBeGreaterThan(view.outsideTime);
    const inside = clampView({ ...viewOfScene(voyageFile), fovDeg: 90 });
    const outside = setViewpoint(inside, 'outside');
    expect(outside.fovDeg).toBe(60);
    expect(setViewpoint(outside, 'cockpit').fovDeg).toBe(90);
  });
});
