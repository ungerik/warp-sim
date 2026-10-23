// The camera the reader steers (src/live/view.ts): a scene file's camera
// becomes a view and back without a digit of noise, every control stays
// inside the live canvas's range, the presets look where they say, and a
// view becomes the scene file the renderer takes.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import {
  applyPreset,
  CAMERA_DISTANCE_RANGE,
  clampView,
  limitsFor,
  look,
  MAX_ELEVATION_DEG,
  MAX_PITCH_DEG,
  orbit,
  poseOf,
  presetsFor,
  type SceneFile,
  sceneFor,
  type View,
  viewOfScene,
  withFov,
  zoom,
} from '../../src/live/view';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const read = (path: string): SceneFile => JSON.parse(readFileSync(join(site, path), 'utf8'));
const demo = read('public/demo/black-hole.json');
const blackHole = read('../docs/validation/scenes/black-hole.json');
const photonSphere = read('../docs/validation/scenes/photon-sphere.json');
const limits = limitsFor(1e4);

type Vec3 = [number, number, number];
const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const norm = (a: Vec3) => Math.sqrt(dot(a, a));
/** The cosine of the angle between where the camera looks and the hole. */
const towardsHole = (view: View) => {
  const pose = poseOf(view);
  const forward = sub(pose.look_at, pose.position);
  return -dot(forward, pose.position) / (norm(forward) * norm(pose.position));
};

describe('view', () => {
  it("gives back a scene file's camera exactly", () => {
    // The validation scenes' cameras, with zeros and round numbers, come
    // back to the digit: the same camera is the same scene.
    for (const scene of [blackHole, photonSphere]) {
      const pose = poseOf(viewOfScene(scene));
      expect(pose.position).toEqual(scene.camera.position);
      expect(pose.up).toEqual(scene.camera.up);
      // The same direction; the distance to the point looked at may differ.
      const forward = sub(pose.look_at, pose.position);
      const expected = sub(scene.camera.look_at, scene.camera.position);
      expect(dot(forward, expected) / (norm(forward) * norm(expected))).toBeCloseTo(1, 12);
    }
    const view = viewOfScene(demo);
    expect(view.distance).toBeCloseTo(20, 9);
    expect(view.elevationDeg).toBeCloseTo(10, 9);
    expect(view.yawDeg).toBeCloseTo(0, 9);
    expect(view.pitchDeg).toBeCloseTo(0, 9);
    expect(view.fovDeg).toBe(60);
    expect([view.flat, view.gridSky]).toEqual([false, false]);
    expect(viewOfScene(photonSphere).yawDeg).toBeCloseTo(90, 12);
  });

  it('keeps every control inside the range the live canvas renders', () => {
    const start = viewOfScene(demo);
    expect(limits.near).toBeCloseTo(CAMERA_DISTANCE_RANGE[0], 6);
    expect(limits.far).toBeCloseTo(5000, 3);
    expect([limits.fovMin, limits.fovMax]).toEqual([1, 120]);
    expect(limitsFor(1e9).far).toBeCloseTo(CAMERA_DISTANCE_RANGE[1], 3);

    // Zooming multiplies the height above the horizon: it slows down near
    // r = 2 M and stops at the nearest distance, however far it is pushed.
    expect(zoom(start, 0.5, limits).distance).toBeCloseTo(11, 12);
    let close = start;
    for (let i = 0; i < 100; i++) close = zoom(close, 0.5, limits);
    expect(close.distance).toBe(limits.near);
    expect(zoom(start, 1e6, limits).distance).toBe(limits.far);

    // Azimuth and yaw wrap around; elevation and pitch stop short of the
    // poles, where "up" would be the view direction.
    expect(start.azimuthDeg).toBeCloseTo(-90, 9);
    expect(orbit(start, 300, 0, limits).azimuthDeg).toBeCloseTo(-150, 9);
    expect(orbit(start, -100, 0, limits).azimuthDeg).toBeCloseTo(170, 9);
    expect(orbit(start, 0, 500, limits).elevationDeg).toBe(MAX_ELEVATION_DEG);
    expect(orbit(start, 0, -500, limits).elevationDeg).toBe(-MAX_ELEVATION_DEG);
    expect(look(start, 270, 0, limits).yawDeg).toBe(-90);
    expect(look(start, 0, 500, limits).pitchDeg).toBe(MAX_PITCH_DEG);
    expect(withFov(start, 0.01, limits).fovDeg).toBe(1);
    expect(withFov(start, 179, limits).fovDeg).toBe(120);
    expect(clampView({ ...start, distance: 0 }, limits).distance).toBe(limits.near);
  });

  // The scene file rounds coordinates to 12 digits: at either end of the
  // range, wherever the camera is, its distance must stay inside the range
  // the renderer checks, or the view at the limit would be refused.
  it('keeps the rounded camera inside the range at both limits', () => {
    const [near, far] = CAMERA_DISTANCE_RANGE;
    for (const sky of [1e4, 1e6]) {
      const lim = limitsFor(sky);
      for (const distance of [0, 1e9]) {
        for (let az = -180; az < 180; az += 7) {
          for (let el = -85; el <= 85; el += 5) {
            const view = clampView({ ...viewOfScene(demo), distance, azimuthDeg: az, elevationDeg: el }, lim);
            const r = norm(poseOf(view).position);
            expect(r >= near && r <= Math.min(far, sky / 2), `${distance} ${az} ${el}: ${r}`).toBe(true);
          }
        }
      }
    }
  });

  it('orbits around the hole and looks around from where the camera is', () => {
    const start = viewOfScene(blackHole);
    // A quarter turn east: from (0, −30, 0) to (30, 0, 0), still at the hole.
    const east = poseOf(orbit(start, 90, 0, limits));
    expect(east.position).toEqual([30, 0, 0]);
    expect(east.look_at).toEqual([0, 0, 0]);
    // From above, the hole is below: up stays +z made perpendicular.
    const above = poseOf(orbit(start, 0, 45, limits));
    expect(above.position[2]).toBeCloseTo(30 * Math.SQRT1_2, 9);
    expect(dot(above.up, sub(above.look_at, above.position))).toBeCloseTo(0, 9);
    // Looking around moves where the camera looks, not the camera.
    const turned = look(start, 40, 10, limits);
    expect(poseOf(turned).position).toEqual(poseOf(start).position);
    expect(towardsHole(turned)).toBeCloseTo(Math.cos((40 * Math.PI) / 180) * Math.cos((10 * Math.PI) / 180), 9);
  });

  it('has presets that look where they say', () => {
    const start = viewOfScene(demo);
    const presets = presetsFor(start);
    const named = (name: string) => applyPreset(start, presets.find((p) => p.name === name)!, limits);
    expect(presets[0].name).toBe('Start');
    expect(applyPreset(look(start, 30, 0, limits), presets[0], limits)).toEqual(start);
    expect(named('Photon sphere').distance).toBe(3);
    expect(towardsHole(named('Photon sphere'))).toBeCloseTo(0, 12);
    expect(towardsHole(named('Near the horizon'))).toBeCloseTo(-1, 12);
    expect(towardsHole(named('Close'))).toBeCloseTo(1, 12);
    expect(named('Far')).toMatchObject({ distance: 1000, fovDeg: 2 });
    // The reader's toggles survive a preset.
    expect(applyPreset({ ...start, flat: true, gridSky: true }, presets[1], limits)).toMatchObject({
      flat: true,
      gridSky: true,
    });
    for (const preset of presets) {
      expect(clampView(named(preset.name), limits)).toEqual(named(preset.name));
    }
  });

  it('makes the scene file the renderer takes', () => {
    const start = viewOfScene(demo);
    const scene = JSON.parse(sceneFor(demo, start, 1408, 792)) as SceneFile;
    expect({ ...scene, camera: undefined }).toEqual({ ...demo, camera: undefined });
    expect(scene.camera).toMatchObject({ width: 1408, height: 792, vertical_fov_deg: 60, model: 'pinhole' });
    expect(norm(scene.camera.position)).toBeCloseTo(20, 9);
    // The same view is the same text: one revision, not two.
    expect(sceneFor(demo, { ...start }, 1408, 792)).toBe(sceneFor(demo, start, 1408, 792));

    const flat = JSON.parse(sceneFor(demo, { ...start, flat: true, gridSky: true }, 64, 36)) as SceneFile;
    expect(flat.entities).toEqual([]);
    expect(flat.sky).toEqual({ r_sky: 10000, pattern: 'numbered_grid' });
    const back = JSON.parse(sceneFor(demo, { ...start, flat: false }, 64, 36)) as SceneFile;
    expect(back.entities).toEqual(demo.entities);
    expect(back.sky?.pattern).toBe('stars');
  });
});
