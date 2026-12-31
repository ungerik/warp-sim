import { describe, expect, it } from 'vitest';

import { firstLight, rayOfSight, rayPoint, shipLight, shipSight, timeOfSight } from '../../src/live/passing-light';

const RADIUS = 10;
const WALL = 1.8;

describe('light from the ship in a passing bubble', () => {
  // Value: protects=the direction, colour and age of the ship's light, which place the marks, the grab and the followed camera; fails_when=the wall profile, the ray equations or the retarded time drift from the renderer's, which crates/diff/tests/passing_ship.rs holds to the same directions; why_new=passing-light.ts is new; seam=none; no_claim=the picture
  it('comes from where the renderer shows the ship', () => {
    for (const [speed, time, angle, shift, delay] of [
      [0.5, 40, 6.839, 0.9438, 40.29],
      [1, 20, -15.492, 1.3644, 41.589],
      [2, 26, -12.694, 1.7841, 41.225],
      [2, 37, 13.937, 0.6749, 41.33],
      [5, 37, 18.651, 0.3848, 42.815],
    ]) {
      const light = shipLight(speed, RADIUS, WALL);
      const sight = shipSight(light, 40, time)!;
      expect(sight.angleDeg).toBeCloseTo(angle, 2);
      expect(sight.shift).toBeCloseTo(shift, 3);
      expect(sight.delay).toBeCloseTo(delay, 2);
      expect(timeOfSight(light, 40, sight.angleDeg)).toBeCloseTo(time, 6);
    }
  });

  it('goes straight where the bubble hardly moves', () => {
    const light = shipLight(0.001, RADIUS, WALL);
    const sight = shipSight(light, 40, 40)!;
    expect(sight.angleDeg).toBeCloseTo(0, 1);
    expect(sight.delay).toBeCloseTo(40, 1);
    expect(sight.shift).toBeCloseTo(1, 3);
  });

  // ω = |p|(1 − v n_x) is conserved: a light ray no longer in the bubble has the frequency its direction says.
  it('keeps its frequency in the bubble’s own coordinates', () => {
    const light = shipLight(2, RADIUS, WALL);
    const free = light.rays.filter((r) => r.escaped);
    expect(free.length).toBeGreaterThan(150);
    // Faster than light, none leaves steeper ahead than the Mach angle.
    for (const ray of free) expect(ray.nx).toBeLessThan(0.5 + 1e-6);
    // Straight ahead it never gets out.
    expect(light.rays[0].escaped).toBe(false);
    expect(Math.hypot(...rayPoint(light, light.rays[0], 300))).toBeLessThan(light.support);
  });

  it('arrives all at once at first, from the Mach angle, and only faster than light', () => {
    expect(firstLight(shipLight(0.9, RADIUS, WALL), 40)).toBeUndefined();
    const light = shipLight(2, RADIUS, WALL);
    const first = firstLight(light, 40)!;
    expect(first.time).toBeCloseTo(23.08, 2);
    expect(first.sight.angleDeg).toBeCloseTo(-30, 1);
    expect(first.sight.shift).toBeGreaterThan(1000);
    expect(shipSight(light, 40, first.time - 0.1)).toBeUndefined();
    const soon = shipSight(light, 40, first.time + 0.5)!;
    expect(soon.angleDeg).toBeGreaterThan(-30);
    expect(soon.angleDeg).toBeLessThan(-20);
  });

  // Value: protects=the map's place where the ship was when its light left, at high speed and in a thick wall; fails_when=the light's delay is read off the line between two traced rays, which put the ship back by 5 units while time ran on; why_new=review finding; seam=none; no_claim=the picture
  it('never sees the ship fly backwards', () => {
    for (const [speed, radius, wall, distance] of [
      [20, 4, 5, 52],
      [20, 10, 3.6, 60],
      [2, 10, 1.8, 40],
    ]) {
      const light = shipLight(speed, radius, wall);
      let last = -Infinity;
      for (let time = distance; time < distance + 80; time += 0.8) {
        const sight = shipSight(light, distance, time)!;
        const place = speed * (time - sight.delay);
        expect(place, `${speed} c, t = ${time}`).toBeGreaterThan(last);
        last = place;
      }
    }
    // Found by solving for the light's direction instead.
    const at = (time: number) => 20 * (time - shipSight(shipLight(20, 4, 5), 52, time)!.delay);
    expect(at(108.8)).toBeCloseTo(53.39, 1);
    expect(at(114)).toBeCloseTo(59.01, 1);
  });

  // Value: protects=the marks and the grab for a fast flight in a large bubble with a thin wall, where a light ray needs the most steps; fails_when=the step limit ends rays inside the bubble, which then counts them as held and the page says the ship is never seen; why_new=review finding: at 20 c with radius 24 and wall 0.6 no ray came out; seam=none; no_claim=speed of the trace
  it('gets out of the largest, thinnest and fastest bubble the dials reach', () => {
    // The camera stands outside the space the bubble bends, as on the page.
    for (const [speed, radius, wall, distance] of [
      [20, 24, 0.6, 40],
      [20, 24, 5, 70],
      [20, 4, 0.6, 40],
      [0.1, 24, 0.6, 40],
      [1, 24, 0.6, 40],
    ]) {
      const light = shipLight(speed, radius, wall);
      const free = light.rays.filter((r) => r.escaped);
      expect(free.length, `${speed} c, ${radius}, ${wall}`).toBeGreaterThan(90);
      if (speed > 1) {
        const first = firstLight(light, distance)!;
        expect(first.time).toBeLessThan(distance * Math.sqrt(1 - 1 / speed ** 2));
        expect(shipSight(light, distance, distance)!.shift).toBeGreaterThan(1 / (1 + speed));
      }
    }
  });

  it('draws the ray that shows the ship from the ship to the camera', () => {
    const light = shipLight(2, RADIUS, WALL);
    const sight = shipSight(light, 40, 37)!;
    const ray = rayOfSight(light, 40, sight);
    expect(ray[0]).toEqual([0, 0, 0]);
    const [age, x, rho] = ray[ray.length - 1];
    expect(rho).toBe(40);
    expect(age).toBeCloseTo(sight.delay, 1);
    // In the bubble's coordinates the camera at the origin stands at −v t.
    expect(x).toBeCloseTo(-2 * 37, 0);
  });
});
