// The spacetime of the hole-to-wormhole page (src/live/black-bounce.ts): the
// rays on the map, the bending in the table, and the beacon's experiment,
// against closed formulas and against each other.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import {
  aimAt,
  beaconAt,
  criticalImpact,
  deflection,
  FLASH_PERIOD,
  flashAt,
  horizonAt,
  lightRingRadius,
  lightTime,
  REGIMES,
  regimeOf,
  RETURN_SPEED,
  riverSpeed,
  runExperiment,
  sightAngle,
  sphere,
  story,
  traceRay,
  TURNS_AT,
} from '../../src/live/black-bounce';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const CAMERA = 20;
const DROP = 9;

describe('the light', () => {
  it('comes from where the critical impact parameter says, on both sides of the edge', () => {
    for (const a of [0, 0.5, 1.2, 2, 2.01, 2.5, 3, 3.6, 4]) {
      const edge = criticalImpact(a);
      const inside = horizonAt(a) !== undefined ? 'none' : 'far';
      for (const side of [-1, 1]) {
        const from = (b: number) => traceRay(a, CAMERA, side * sightAngle(b, CAMERA), 24).origin;
        expect(from(0.97 * edge), `a = ${a}, inside`).toBe(inside);
        expect(from(1.03 * edge), `a = ${a}, outside`).toBe('near');
      }
    }
  });

  it('leaves the disc its size until the throat is as wide as the light ring', () => {
    const plain = 3 * Math.sqrt(3);
    for (const a of [0, 1, 2, 2.5, 2.99]) expect(criticalImpact(a)).toBeCloseTo(plain, 12);
    expect(criticalImpact(3)).toBeCloseTo(plain, 12);
    expect(criticalImpact(3.6)).toBeGreaterThan(plain + 0.1);
    expect(lightRingRadius(2.5)).toBe(3);
    expect(lightRingRadius(3.6)).toBe(3.6);
  });

  it('is bent as the weak-field series says', () => {
    // Einstein's 4m/b and the next order, 15π m²/4b²; the tunnel adds
    // π a²/4b² (Nascimento et al. 2020, arXiv:2005.13096).
    const b = 100;
    for (const a of [0, 2, 4]) {
      const series = 4 / b + ((15 + a * a) * Math.PI) / (4 * b * b);
      expect(Math.abs(deflection(a, b) - series)).toBeLessThan(1.5e-4);
    }
  });
});

describe('the river and the beacon', () => {
  it('flows at light speed at the horizon, and slower everywhere without one', () => {
    for (const a of [0, 1, 1.9, 2]) expect(riverSpeed(horizonAt(a)!, a)).toBeCloseTo(1, 9);
    expect(riverSpeed(0, 2.01)).toBeLessThan(1);
  });

  it('falls as the closed formula of the plain black hole says', () => {
    // dl/dT = −√(2/l): T = √2/3 (9^1.5 − l^1.5).
    const run = runExperiment(0, DROP, CAMERA);
    const time = (Math.SQRT2 / 3) * (DROP ** 1.5 - 4 ** 1.5);
    expect(beaconAt(run, time)).toBeCloseTo(4, 3);
    expect(run.ending).toBe('crushed');
  });

  it('comes home exactly where it can outfly the river in the throat', () => {
    const least = 2 / RETURN_SPEED ** 2;
    expect(least).toBeCloseTo(2.08, 2);
    for (const a of [0.5, 1.2, 2, 2.05]) expect(runExperiment(a, DROP, CAMERA).ending, `a = ${a}`).toBe('away');
    for (const a of [2.2, 2.5, 3.6, 4]) expect(runExperiment(a, DROP, CAMERA).ending, `a = ${a}`).toBe('home');
  });

  it('sends flashes that arrive from outside the horizon, and from everywhere without one', () => {
    const hole = runExperiment(1.2, DROP, CAMERA);
    for (const f of hole.flashes) expect(f.seen !== undefined).toBe(f.from > horizonAt(1.2)! + 1e-6);
    const open = runExperiment(2.5, DROP, CAMERA);
    expect(open.flashes.some((f) => f.from < 0)).toBe(true);
    for (const f of open.flashes) expect(f.seen).toBeGreaterThan(f.sent);
  });

  it('spaces the flashes seen as their colour is shifted', () => {
    // The camera's clock runs √(1 − v²) as fast as the river's.
    const run = runExperiment(2.5, DROP, CAMERA);
    const clock = Math.sqrt(1 - riverSpeed(Math.sqrt(CAMERA ** 2 - 2.5 ** 2), 2.5) ** 2);
    for (let i = 0; i + 1 < run.flashes.length; i++) {
      const [f, g] = [run.flashes[i], run.flashes[i + 1]];
      // The turn is sudden: the pair around it has two colours.
      if (f.sent < run.turned! && g.sent > run.turned!) continue;
      const expected = 1 / ((clock * (g.seen! - f.seen!)) / 2);
      const [least, most] = [Math.min(f.shift, g.shift), Math.max(f.shift, g.shift)];
      expect(expected).toBeGreaterThan(0.97 * least);
      expect(expected).toBeLessThan(1.03 * most);
    }
  });

  it('moves each flash to the camera by the time it is seen', () => {
    const run = runExperiment(2.5, DROP, CAMERA);
    const eye = Math.sqrt(CAMERA ** 2 - 2.5 ** 2);
    for (const f of run.flashes.slice(0, 8)) {
      expect(flashAt(run, f, f.sent - 0.01, CAMERA)).toBeUndefined();
      expect(flashAt(run, f, f.sent, CAMERA)).toEqual([f.from, 0]);
      expect(flashAt(run, f, f.seen! - 0.1, CAMERA)![0]).toBeGreaterThan(eye - 0.2);
      expect(flashAt(run, f, f.seen!, CAMERA)).toBeUndefined();
    }
    expect(lightTime(1, 1, CAMERA)).toBeUndefined();
  });

  it('sends light to a camera beside the beacon’s way along the ray the map would draw', () => {
    const lean = 0.24;
    for (const [a, places] of [[0, [8, 3]], [1.2, [8, 2]], [2, [8, 0.5]], [2.5, [8.6, 1, 0, -5]], [3.6, [8, -5]]] as const) {
      const eye = Math.sqrt(CAMERA ** 2 - a * a);
      for (const from of places) {
        const b = aimAt(a, from, eye, lean);
        const { points } = traceRay(a, CAMERA, sightAngle(b, CAMERA), 24);
        const next = points.findIndex(([l]) => l <= from);
        const [[l0, phi0], [l1, phi1]] = [points[next - 1], points[next]];
        expect(phi0 + ((from - l0) / (l1 - l0)) * (phi1 - phi0), `a = ${a}, l = ${from}`).toBeCloseTo(lean, 3);
        // The longer way takes longer than the straight one.
        expect(lightTime(a, from, eye, b)!).toBeGreaterThan(lightTime(a, from, eye)!);
      }
    }
    // Light too far off the centre turns back at the light ring.
    expect(lightTime(2.5, 0, 20, 5.4)).toBeUndefined();
    // Both formulas are one where the way is straight.
    expect(lightTime(2.5, -5, 19, 1e-9)).toBeCloseTo(lightTime(2.5, -5, 19)!, 6);
  });

  it('has the first flash seen when its light has come the way beside the centre', () => {
    // From ρ = 9 to 20 past 0.24 radians: the integrals of dl and dφ over
    // the ray, done elsewhere with other steps.
    const first = runExperiment(2.5, DROP, CAMERA, 0.24).flashes[0];
    expect(first.seen).toBeGreaterThan(runExperiment(2.5, DROP, CAMERA).flashes[0].seen! + 0.4);
    expect(first.seen).toBeCloseTo(18.573, 2);
    // Its place on the map ends in front of the camera.
    const run = runExperiment(2.5, DROP, CAMERA, 0.24);
    const [l, phi] = flashAt(run, run.flashes[0], run.flashes[0].seen! - 0.05, CAMERA)!;
    expect(l).toBeGreaterThan(19.7);
    expect(Math.abs(phi)).toBeLessThan(0.01);
  });

  it('is shown until the camera has seen how it ends, at every width there is', () => {
    for (let i = 201; i <= 400; i += i < 220 ? 1 : 20) {
      const run = runExperiment(i / 100, DROP, CAMERA, 0.24);
      const end = i / 100 > 2 / RETURN_SPEED ** 2 ? run.sees.home : run.sees.turn;
      expect(run.duration, `a = ${i / 100}`).toBeGreaterThan(end);
    }
  });

  it('has a story for every moment, and none that shows the far side behind a horizon', () => {
    for (const r of REGIMES) {
      const run = runExperiment(r.at, DROP, CAMERA);
      for (let t = 0; t <= run.duration; t += 0.5) {
        const text = story(run, t);
        expect(text.length).toBeGreaterThan(20);
        if (horizonAt(r.at) !== undefined) expect(text).not.toContain('through the window');
      }
    }
    expect(story(runExperiment(2.05, DROP, CAMERA), 100)).toContain('the beacon does not');
    // At a = 2m the river reaches light speed, and nowhere more.
    expect(riverSpeed(0, 2)).toBe(1);
    const oneWay = runExperiment(2, DROP, CAMERA);
    expect(story(oneWay, 60)).toContain('exactly at light speed');
    expect(story(oneWay, 60)).not.toContain('faster than light');
    expect(story(runExperiment(1.2, DROP, CAMERA), 60)).toContain('faster than light');
  });

  it('tells what the camera sees only once the light of it has arrived', () => {
    const run = runExperiment(2.5, DROP, CAMERA);
    // The last flash sent on our side and the first beyond the throat.
    const beyond = run.flashes.findIndex((f) => f.from < 0);
    expect(run.sees.crossing).toBeGreaterThan(run.flashes[beyond - 1].seen!);
    expect(run.sees.crossing).toBeLessThan(run.flashes[beyond].seen!);
    // The beacon is long home before the camera sees it pass the throat's far side and turn.
    expect(run.crossed!).toBeLessThan(15);
    expect(run.sees.crossing).toBeGreaterThan(60);
    expect(story(run, run.crossed! + 1)).toContain('its first light is still on its way');
    expect(story(run, run.flashes[0].seen! + 1)).toContain('You do not see it there yet');
    expect(story(run, run.sees.crossing + 1)).toContain('shows it beyond the throat');
    expect(story(run, run.sees.turn + 1)).toContain('shows it flying back');
    // Its flashes on the way back arrive bluer than those from the same places on the way in.
    const [down, up] = [run.flashes[beyond], run.flashes.find((f) => f.sent > run.turned! && f.from > run.flashes[beyond].from)!];
    expect(up.shift).toBeGreaterThan(down.shift);
    expect(runExperiment(1.2, DROP, CAMERA).sees).toEqual({ crossing: Infinity, turn: Infinity, home: Infinity });
  });

  // metric::beacon, by which the renderer moves its beacon.
  it('flies by the renderer’s rules', () => {
    const rust = readFileSync(join(site, '..', 'crates/metric/src/beacon.rs'), 'utf8');
    const number = (name: string) => Number(new RegExp(`${name}: f64 = (.*);`).exec(rust)![1]);
    expect({ RETURN_SPEED, TURNS_AT, FLASH_PERIOD }).toEqual({
      RETURN_SPEED: number('RETURN_SPEED'),
      TURNS_AT: number('TURNS_AT'),
      FLASH_PERIOD: number('FLASH_PERIOD'),
    });
  });
});

describe('the five kinds', () => {
  it('has each button set a width of its own kind', () => {
    for (const r of REGIMES) expect(regimeOf(r.at)).toBe(r);
    expect(regimeOf(1.99).name).toBe('Tunnel inside');
    expect(regimeOf(2.01).name).toBe('Two-way wormhole');
    expect(regimeOf(3).name).toBe('Wide wormhole');
    expect(sphere(0, 2.5)).toBe(2.5);
  });
});
