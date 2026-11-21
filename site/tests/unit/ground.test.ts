// Demo 6's camera model (src/live/ground.ts): the scene file's own view
// comes back unchanged, walking keeps the eye on the ground the GPU draws
// and out of the open hangar, the dials reach the scene, and the presets
// keep the reader's dials.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { NO_WORLD, type World } from '../../src/live/camera';
import {
  BUBBLE_PRESETS,
  CLOCK_RANGE,
  clampView,
  craftOf,
  dialRanges,
  EYE_HEIGHT,
  formatHour,
  HANGAR_OPENING,
  hourOf,
  HOUR_RANGE,
  HOVER_RANGE,
  HULL_LOWER_PROFILE,
  LAZAR_PRESETS,
  LOBE_LAYOUT,
  moveCraft,
  movedOutOfFlow,
  NIGHT_HOUR,
  ORBIT_ELEVATION_RANGE,
  ORBIT_RANGE,
  outsideHangar,
  outsideHull,
  presetsFor,
  sceneFor,
  sunAt,
  tiltDrop,
  turn,
  viewOfScene,
  walk,
  WALK_RADIUS,
} from '../../src/live/ground';
import type { SceneFile } from '../../src/live/view';
import { groundOpeningNote } from '../../src/components/ground';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const base: SceneFile = JSON.parse(readFileSync(join(site, 'public/demo/s4/papoose.json'), 'utf8'));

/** A world whose ground rises 1 m per 10 m east. */
const slope: World = { terrainHeight: (x) => x / 10 };

type Parsed = { camera: SceneFile['camera']; entities: Record<string, unknown>[] };
const parsed = (json: string) => JSON.parse(json) as Parsed;

describe('the S4 camera', () => {
  // Value: protects=the note under the presets describes where the scene file's camera stands, so the poster's caption cannot drift from the file (it once named another preset's place); fails_when=groundOpeningNote reads the heading instead of the bearing from the craft, or rounds the compass point wrongly; why_new=review finding (the note said "50 m south", the file's camera stands about 58 m west-south-west); seam=none; no_claim=the wording of the presets
  it("says where the file's camera stands", () => {
    expect(groundOpeningNote(viewOfScene(base))).toBe('The view the figure opens with: 58 m west-south-west of the craft.');
    expect(groundOpeningNote(undefined)).toBe('The view the figure opens with.');
  });

  // Value: protects=the live canvas opens orbiting the craft on the poster's scene exactly (its camera, sun and craft), so the first live picture is the poster's revision, and switching to walking there keeps that camera; fails_when=viewOfScene opens walking, or sceneFor rounds, recomputes the sun from the hour or the aim from the heading or the orbit, or puts the eye on the ground before the reader walks; why_new=the ground model is new (T20), orbiting the default since the owner asked; seam=none; no_claim=the renderer
  it('opens orbiting on the scene file it opened, before the reader moves', () => {
    const view = viewOfScene(base);
    expect(view.mode).toBe('orbit');
    for (const mode of ['orbit', 'walk'] as const) {
      const scene = parsed(sceneFor(base, { ...view, mode }, base.camera.width, base.camera.height, slope));
      expect(scene.camera, mode).toEqual(base.camera);
      expect(scene.entities, mode).toEqual(base.entities);
    }
    // Orbiting gives up the file's camera for the orbit's own, at the same
    // distance from the craft's middle; so does turning on foot.
    const middle = [0, 0, 5.44];
    const orbited = parsed(sceneFor(base, turn(view, 0.5, 0), 64, 36, slope)).camera;
    expect(orbited.look_at).toEqual(middle);
    expect(Math.hypot(...orbited.position.map((p, i) => p - middle[i]))).toBeCloseTo(view.distance, 2);
    const turned = parsed(sceneFor(base, turn({ ...view, mode: 'walk' }, 0.5, 0), 64, 36, slope));
    expect(turned.camera.look_at).not.toEqual(base.camera.look_at);
  });

  // Value: protects=a walk puts the eye EYE_HEIGHT above the ground the GPU draws at the new place, and the walker stays within the near terrain grid; fails_when=the eye keeps the file's height, uses another ground, or walks off the grid; why_new=the ground mode is new (T20, D11 B); seam=a World with a known ground; no_claim=the GPU's ground (render's env_probe test)
  it('walks with the eye on the ground', () => {
    const start = { ...viewOfScene(base), mode: 'walk' as const };
    const moved = walk(turn(start, 90 - start.headingDeg, 0), 20);
    const scene = parsed(sceneFor(base, moved, 64, 36, slope));
    const [x, , z] = scene.camera.position;
    expect(x).toBeCloseTo(start.x + 20, 6);
    expect(z).toBeCloseTo(x / 10 + EYE_HEIGHT, 3);
    const far = walk(moved, 10 * WALK_RADIUS);
    expect(Math.hypot(far.x, far.y)).toBeLessThanOrEqual(WALK_RADIUS + 1e-6);
  });

  // Value: protects=with the hangar door open the walker stops on its door plane instead of walking into the air the ground does not know of (decision R11), while a walker on the hill above the hangar walks on; fails_when=outsideHangar's frame is off, the stop ignores the bay's span or the face's depth (it once covered a band across the whole hill), a long step through the door is let through, or walking with the doors closed is stopped too; why_new=the open hangar is new (T20); seam=none; no_claim=the renderer's hangar (HANGAR_OPENING's WASM check)
  it('stops at the open hangar door', () => {
    const [sx, sy, ax, ay, length, from, to, face] = HANGAR_OPENING;
    const [ix, iy] = [ay, -ax];
    const middle = length - (from + to) / 2;
    const at = (u: number, v: number): [number, number] => [sx + u * ax + v * ix, sy + u * ay + v * iy];
    // On the face in front of the bay, past the plane: back onto it, half a
    // metre out.
    const [x, y] = outsideHangar(...at(middle, 3));
    const v = (x - sx) * ix + (y - sy) * iy;
    expect(v).toBeCloseTo(-0.5, 9);
    // In front of it, or beside the bay: free.
    expect(outsideHangar(...at(middle, -3))).toEqual(at(middle, -3));
    expect(outsideHangar(...at(middle - 40, 3))).toEqual(at(middle - 40, 3));
    // On the hill above the hangar, walking on there: free; stepping through
    // the door from the yard, however far: stopped.
    expect(outsideHangar(...at(middle, 20), ...at(middle, 15))).toEqual(at(middle, 20));
    expect(outsideHangar(...at(middle, 500), ...at(middle, 490))).toEqual(at(middle, 500));
    expect(face).toBeCloseTo(9.2 / Math.tan(Math.PI / 3), 9);
    const [tx, ty] = outsideHangar(...at(middle, face + 3), ...at(middle, -1));
    expect((tx - sx) * ix + (ty - sy) * iy).toBeCloseTo(-0.5, 9);
    // Walking east into it from the yard: open, it stops; closed, it climbs.
    const [yx, yy] = at(middle, -10);
    const facing = {
      ...viewOfScene(base),
      mode: 'walk' as const,
      x: yx,
      y: yy,
      headingDeg: 90 - Math.atan2(iy, ix) * (180 / Math.PI),
    };
    const open = walk({ ...facing, doorsOpen: true }, 30);
    expect((open.x - sx) * ix + (open.y - sy) * iy).toBeCloseTo(-0.5, 6);
    const closed = walk({ ...facing, doorsOpen: false }, 30);
    expect((closed.x - sx) * ix + (closed.y - sy) * iy).toBeCloseTo(20, 6);
    // Standing on the closed bay's face, then opening the door: back onto
    // the door plane.
    const onFace = walk({ ...facing, doorsOpen: false }, 13);
    const opened = clampView({ ...onFace, doorsOpen: true });
    expect((opened.x - sx) * ix + (opened.y - sy) * iy).toBeCloseTo(-0.5, 6);
  });

  // Value: protects=the dials reach the scene: the hour moves the sun (once moved, the file's sun gives way), hover sets the craft's height, tilt its angle, the door toggle and the site the environment; fails_when=a dial is dropped from sceneFor or reaches the wrong entity; why_new=the dials are new (T20); seam=none; no_claim=what they look like
  it('puts the dials into the scene', () => {
    const view = { ...viewOfScene(base), hour: 9, sun: undefined, hover: 7.5, tiltDeg: -8, doorsOpen: true };
    const scene = parsed(sceneFor(base, view, 64, 36, NO_WORLD));
    const environment = scene.entities.find((e) => e.kind === 'environment')!;
    const hull = scene.entities.find((e) => e.kind === 'hull')!;
    const sun = sunAt(9);
    expect(environment.sun).toEqual({
      elevation_deg: Number(sun.elevationDeg.toFixed(2)),
      azimuth_deg: Number(sun.azimuthDeg.toFixed(2)),
    });
    expect(environment.doors).toBe('open');
    // The hull's position is its belly's centre, lifted by the tilt's drop so
    // that its lowest point stays at the hover; level, the hover itself.
    expect((hull.position as number[])[2]).toBe(Number((7.5 + tiltDrop(-8)).toFixed(3)));
    expect(hull.tilt_deg).toBe(-8);
    const level = parsed(sceneFor(base, { ...view, tiltDeg: 0 }, 64, 36, NO_WORLD));
    expect((level.entities.find((e) => e.kind === 'hull')!.position as number[])[2]).toBe(7.5);
    const arizona = parsed(sceneFor(base, { ...view, site: 'arizona' }, 64, 36, NO_WORLD));
    const desert = arizona.entities.find((e) => e.kind === 'environment')!;
    expect([desert.site, desert.terrain, desert.doors]).toEqual(['arizona', [], 'closed']);
  });

  // Value: protects=the time of day is the sun's course at the site: low in the east in the morning, highest due south at noon, low in the west in the evening, and the opening hour is the one whose sun is the file's; fails_when=the hour angle's sign, the azimuth's origin or the latitude is wrong; why_new=the time-of-day dial is new (T20); seam=none; no_claim=the date (early May)
  it('moves the sun along its course', () => {
    const morning = sunAt(7);
    const noon = sunAt(12);
    const evening = sunAt(18);
    expect(morning.azimuthDeg).toBeGreaterThan(60);
    expect(morning.azimuthDeg).toBeLessThan(120);
    expect(noon.azimuthDeg).toBeCloseTo(180, 6);
    expect(noon.elevationDeg).toBeCloseTo(90 - 37.1 + 16, 6);
    expect(evening.azimuthDeg).toBeGreaterThan(240);
    expect(evening.elevationDeg).toBeLessThan(noon.elevationDeg);
    expect(hourOf(sunAt(15.5).elevationDeg, sunAt(15.5).azimuthDeg)).toBeCloseTo(15.5, 6);
    expect(formatHour(15.25)).toBe('15:15');
  });

  // Value: protects=a preset moves the camera only, the reader's dials stay, and Reset gives back the opening view, orbiting from the file's camera; fails_when=presets overwrite the hour, hover, tilt, site or doors, or Reset keeps walking or the eye on the ground; why_new=the presets are new (T20); seam=none; no_claim=what each preset shows
  it('keeps the dials through the presets', () => {
    const start = viewOfScene(base);
    const dialled = { ...start, hour: 8, sun: undefined, hover: 12, tiltDeg: 5, doorsOpen: true };
    const [reset, ...others] = presetsFor(start);
    for (const preset of others) {
      const moved = preset.apply(dialled, base);
      expect([moved.hour, moved.hover, moved.tiltDeg, moved.doorsOpen], preset.name).toEqual([8, 12, 5, true]);
    }
    const back = reset.apply(walk({ ...start, mode: 'walk' }, 30), base);
    expect([back.mode, back.x, back.y, back.z, back.grounded, back.aim]).toEqual([
      'orbit',
      start.x,
      start.y,
      start.z,
      false,
      start.aim,
    ]);
  });

  // Value: protects=on the Arizona site the presets leave out the views of Papoose's hangar and hill, whose places and words mean nothing there; fails_when=presetsFor ignores the view's site, or drops the presets every site shares; why_new=review finding (the text did not follow the Desert choice); seam=none; no_claim=the views themselves
  it('offers the hangar views at Papoose only', () => {
    const start = viewOfScene(base);
    const names = (site: 'papoose' | 'arizona') => presetsFor(start, { ...start, site }).map((p) => p.name);
    expect(names('papoose')).toEqual([
      'Reset',
      'Outside the hangar',
      'Under the craft',
      'Side view',
      'From the ridge',
      'Circle at 40 m',
    ]);
    expect(names('arizona')).toEqual(['Reset', 'Under the craft', 'Circle at 40 m']);
  });

  // Value: protects=a walker never stands with the eye inside the hull (the canvas would turn flat grey): an eye within the hull's reach, in the hull's tilted and scaled frame, is moved out past its rim, while under a craft that clears the eye, or above the craft, it stays put; fails_when=outsideHull ignores the eye height, the hover, which side the tilt lowers or the hull's scale, pushes the walker to the wrong side or the long way round, or divides by the cosine of a hull on its side; why_new=red-team finding ('Under the craft' at hover 0.5 m put the camera inside the hull); seam=a World with a known ground; no_claim=the hull's exact profile (render's env_probe test)
  it('keeps the eye out of the hull', () => {
    const craft: [number, number, number] = [0, 0, 1];
    // Eye at 1.7 m, the belly at 1 m: inside, so out past the rim (8.04 m and half a metre).
    const [x, y] = outsideHull(1.5, -2.5, 1.7, craft, 0);
    expect(Math.hypot(x, y)).toBeCloseTo(8.54, 6);
    expect(Math.atan2(y, x)).toBeCloseTo(Math.atan2(-2.5, 1.5), 6);
    // Under a craft hovering at 3 m the eye at 1.7 m is clear, tilted 10°
    // or −20° too; tilted 20° its side over the walker comes down to it.
    expect(outsideHull(1.5, -2.5, 1.7, [0, 0, 3], 0)).toEqual([1.5, -2.5]);
    expect(outsideHull(1.5, -2.5, 1.7, [0, 0, 3], 10)).toEqual([1.5, -2.5]);
    expect(outsideHull(1.5, -2.5, 1.7, [0, 0, 3], -20)).toEqual([1.5, -2.5]);
    // Pushed out, the eye ends clear of the hull's bounding cylinder in the
    // hull's frame (half a metre past its rim or a face), by the shortest
    // move at its own height.
    const frame = (p: [number, number], z: number, pivot: number, tilt: number) => {
      const t = (tilt * Math.PI) / 180;
      const [ry, rz] = [p[1], z - pivot];
      return { rho: Math.hypot(p[0], Math.cos(t) * ry + Math.sin(t) * rz), lz: Math.cos(t) * rz - Math.sin(t) * ry };
    };
    const clear = ({ rho, lz }: { rho: number; lz: number }) =>
      rho >= 8.54 - 1e-9 || lz <= -0.5 + 1e-9 || lz >= 4.88 + 0.5 - 1e-9;
    // Tilted 20° its belly comes down over the walker: 0.39 m north the eye
    // stands half a metre under the belly's plane (the rim is 6 m away).
    const under20 = outsideHull(1.5, -2.5, 1.7, [0, 0, 3], 20);
    expect(clear(frame(under20, 1.7, 3, 20))).toBe(true);
    const t20 = (20 * Math.PI) / 180;
    expect(under20[0]).toBe(1.5);
    expect(under20[1]).toBeCloseTo((Math.cos(t20) * (1.7 - 3) + 0.5) / Math.sin(t20), 9);
    expect(Math.hypot(under20[0] - 1.5, under20[1] + 2.5)).toBeLessThan(0.4);
    // On its side (90°, lifted 8.04 m so its rim touches the hover at 0.5 m):
    // 2 m south of its belly's centre, inside its face, the walker steps back
    // 2.5 m north past the belly, with no division by the cosine.
    const side = outsideHull(0, -2, 1.7, [0, 0, 8.54], 90);
    expect(side.every(Number.isFinite)).toBe(true);
    expect(clear(frame(side, 1.7, 8.54, 90))).toBe(true);
    expect(side[0]).toBe(0);
    expect(side[1]).toBeCloseTo(0.5, 9);
    // Off to the side of a hull on its side, past its rim sideways (east,
    // along the tilt's axis) is the shortest way.
    const beside = outsideHull(4, -2, 1.7, [0, 0, 8.54], 90);
    expect(clear(frame(beside, 1.7, 8.54, 90))).toBe(true);
    expect(beside[1]).toBe(-2);
    expect(beside[0]).toBeCloseTo(Math.sqrt(8.54 ** 2 - (1.7 - 8.54) ** 2), 9);
    // A hull at half size is half as wide (the clearance stays half a metre);
    // at twice the size it clears the eye.
    expect(Math.hypot(...outsideHull(1.5, -2.5, 1.7, craft, 0, 0.5))).toBeCloseTo(0.5 * 8.04 + 0.5, 6);
    expect(outsideHull(1.5, -2.5, 1.7, [0, 0, 3], 0, 2)).toEqual([1.5, -2.5]);
    // Beside it, or on the hill above it: free.
    expect(outsideHull(20, 0, 1.7, craft, 0)).toEqual([20, 0]);
    expect(outsideHull(0, 0, 30, craft, 0)).toEqual([0, 0]);
    // 'Under the craft' at the lowest hover: the camera the scene gets stands
    // outside the hull, on the ground there.
    const under = presetsFor(viewOfScene(base)).find((p) => p.name === 'Under the craft')!;
    const view = { ...under.apply(viewOfScene(base), base), hover: HOVER_RANGE[0] };
    const flat: World = { terrainHeight: () => 0 };
    const [cx, cy, cz] = parsed(sceneFor(base, view, 64, 36, flat)).camera.position;
    expect(Math.hypot(cx, cy)).toBeCloseTo(8.54, 3);
    expect(cz).toBeCloseTo(EYE_HEIGHT, 6);
  });

  // Value: protects=orbiting circles the craft's middle (2.44 m above its lowest point, at the dialled hover) at the set distance, turning moves it around and the wheel nearer within ORBIT_RANGE, and the camera never goes below a metre above the ground the GPU draws; fails_when=place's orbit drops the ground floor (a low orbit puts the eye inside the hill, or under the ground before the renderer knows it), aims at the craft's foot or the file's hover, turn or walk move the wrong value in orbit mode, the distance is not clamped, or an orbit far down lifted onto the ground stays inside a low hull; why_new=only the walking mode had tests, and the orbit now reaches down to −89°; seam=a World with a known ground; no_claim=the hull's own size against the 12 m nearest orbit
  it('orbits the craft, never under the ground', () => {
    const start = viewOfScene(base);
    const orbit = presetsFor(start).find((p) => p.name === 'Circle at 40 m')!;
    const view = { ...orbit.apply(start, base), hover: 7.5 };
    const middle = [0, 0, 7.5 + 2.44];
    const camera = (v: typeof view, world: World) => parsed(sceneFor(base, v, 64, 36, world)).camera;
    const offset = (c: SceneFile['camera']) => c.position.map((p, i) => p - middle[i]);
    const bearing = (c: SceneFile['camera']) => (Math.atan2(offset(c)[0], offset(c)[1]) * 180) / Math.PI;
    const around = camera(view, NO_WORLD);
    expect(around.look_at).toEqual(middle);
    expect(Math.hypot(...offset(around))).toBeCloseTo(40, 2);
    expect(bearing(around) + 360).toBeCloseTo(230, 1);
    expect(offset(around)[2]).toBeCloseTo(40 * Math.sin((8 * Math.PI) / 180), 2);
    // Turning flies around it at the same distance.
    const turned = camera(turn(view, 40, 0), NO_WORLD);
    expect(bearing(turned) + 360).toBeCloseTo(270, 1);
    expect(Math.hypot(...offset(turned))).toBeCloseTo(40, 2);
    // The wheel comes nearer, never nearer than ORBIT_RANGE[0] nor farther
    // than ORBIT_RANGE[1].
    expect(walk(view, 30).distance).toBe(12);
    expect(walk(view, -1e4).distance).toBe(600);
    expect(walk(view, 10).distance).toBe(30);
    // Flown down to the lowest elevation, nearly under the craft, the orbit
    // would pass 30 m below the ground at 7 m: the camera stays a metre
    // above it, and out of the hull (whose belly is at 7.5 m) past its rim.
    const hill: World = { terrainHeight: () => 7 };
    const low = turn(view, 0, -180);
    expect(low.elevationDeg).toBe(ORBIT_ELEVATION_RANGE[0]);
    const below = camera(low, hill).position;
    expect(below[2]).toBe(8);
    expect(Math.hypot(below[0], below[1])).toBeCloseTo(8.54, 2);
    // Before the renderer knows the ground, the ground at the origin.
    expect(camera(low, NO_WORLD).position[2]).toBe(1);
    // Higher up, the ground does not move it.
    expect(camera(view, hill).position).toEqual(around.position);
  });

  // Value: protects=with Orbit the craft on, moving the craft (hover or tilt) leaves the camera where it stands and turns it to the craft's new middle, looking up or down after it; the orbit then goes on from there without a jump, even far below the craft; the scene file's camera, which looks at a fixed point, looks at the craft once it moved; a walker stays as they are; fails_when=the camera rides along with the craft, keeps looking at the old middle or the file's fixed point, the orbit's elevation is clamped so the next drag jumps, or a walker is turned; why_new=the reader asked for the camera to keep its height and only look up or down when the craft's hover changes; seam=none; no_claim=what the picture shows
  it('keeps the orbiting camera where it is and turns it to a moved craft', () => {
    const start = viewOfScene(base);
    expect(start.mode).toBe('orbit');
    const camera = (v: typeof start) => parsed(sceneFor(base, v, 64, 36, NO_WORLD)).camera;
    const craft = craftOf(base)!;
    const middleOf = (hover: number, tiltDeg: number) => {
      const t = (tiltDeg * Math.PI) / 180;
      const pivot = Number((hover + tiltDrop(tiltDeg)).toFixed(3));
      return [craft[0], craft[1] - 2.44 * Math.sin(t), pivot + 2.44 * Math.cos(t)].map((v) => Number(v.toFixed(3)));
    };
    // At the file's hover: the file's camera, exactly.
    expect(camera(start).position).toEqual(base.camera.position);
    expect(camera(start).look_at).toEqual(base.camera.look_at);
    // The file's camera stays and looks at the craft once it moved.
    const filed = camera(clampView({ ...start, hover: 12 }));
    expect(filed.position).toEqual(base.camera.position);
    expect(filed.look_at).toEqual(middleOf(12, 0));
    // The dial, from the file's camera and then from an orbit: the camera
    // stays put and looks up at the craft 100 m up, 60° above it.
    const up = moveCraft(start, { hover: 100 }, base, NO_WORLD);
    const raised = camera(up);
    raised.position.forEach((p, i) => expect(p).toBeCloseTo(base.camera.position[i], 2));
    expect(raised.look_at).toEqual(middleOf(100, 0));
    expect(up.elevationDeg).toBeLessThan(-50);
    // Dragging on from there orbits the new middle without a jump.
    camera(turn(up, 0, 0)).position.forEach((p, i) => expect(p).toBeCloseTo(raised.position[i], 2));
    // Back down and tilted: still in place, looking at the tilted middle.
    const tilted = moveCraft(moveCraft(up, { hover: 5 }, base, NO_WORLD), { tiltDeg: 60 }, base, NO_WORLD);
    const back = camera(tilted);
    back.position.forEach((p, i) => expect(p).toBeCloseTo(base.camera.position[i], 2));
    back.look_at.forEach((v, i) => expect(v).toBeCloseTo(middleOf(5, 60)[i], 2));
    // A walker stays as they are, looking where they look.
    const walker = clampView({ ...start, mode: 'walk', grounded: true, aim: undefined });
    const walking = camera(walker);
    const moved = camera(moveCraft(walker, { hover: 60 }, base, NO_WORLD));
    expect([moved.position, moved.look_at]).toEqual([walking.position, walking.look_at]);
  });

  // Value: protects=a tilted hull keeps its lowest point at the hover: the lift is the hull's real drop below its belly's centre, from the profile the GPU draws (env_desert.wgsl's HULL_PROFILE), 0 level, 8.04 m (its radius) on its side, the same either way; fails_when=the page's profile drifts from the shader's, the lift uses the bounding cylinder (1.3 m too high at 20°) or forgets the rim's height, or a tilt to one side drops less than the other; why_new=the tilt dial now reaches 90°, where the unlifted hull went 8 m into the ground; seam=the shader's source text; no_claim=the rounding of the hull's edges (3 cm)
  it("lifts a tilted hull by its drop below the belly's centre", () => {
    const wgsl = readFileSync(join(site, '..', 'crates/render/shaders/env_desert.wgsl'), 'utf8');
    const block = wgsl.slice(wgsl.indexOf('HULL_PROFILE: array<vec2f, 16>'), wgsl.indexOf(');', wgsl.indexOf('HULL_PROFILE')));
    const vertices = [...block.matchAll(/vec2f\(([\d.]+), ([\d.]+)\)/g)].map((m) => [Number(m[1]), Number(m[2])]);
    expect(vertices).toHaveLength(16);
    expect(HULL_LOWER_PROFILE).toEqual(vertices.slice(0, 8));
    expect(tiltDrop(0)).toBe(0);
    expect(tiltDrop(90)).toBeCloseTo(8.04, 9);
    expect(tiltDrop(-90)).toBeCloseTo(8.04, 9);
    // At 20° the lowest point is on the cone's outer ring (7.85 m out, 1.43 m up).
    const t = (20 * Math.PI) / 180;
    expect(tiltDrop(20)).toBeCloseTo(7.85 * Math.sin(t) - 1.43 * Math.cos(t), 9);
    expect(tiltDrop(-20)).toBe(tiltDrop(20));
    // Every ring of the profile, tilted and lifted, stays at or above the hover.
    for (const tilt of [5, 20, 45, 70, 90]) {
      const s = Math.sin((tilt * Math.PI) / 180);
      const c = Math.cos((tilt * Math.PI) / 180);
      const lowest = Math.min(...HULL_LOWER_PROFILE.map(([rho, z]) => c * z - s * rho));
      expect(lowest + tiltDrop(tilt)).toBeCloseTo(0, 9);
    }
  });

  // Value: protects=a scene file whose hull is tilted and scaled opens on its own scene: the hover dial reads the hull's lowest point, the first scene sent keeps the hull and the camera where the file put them, and the first drag orbits the tilted, scaled hull's middle from where the camera stands, without a jump; fails_when=viewOfScene's hover forgets the tilt's drop or the hull's scale (the first scene moves the hull and turns the camera to it), or it measures the orbit from a level or unscaled middle, as before this branch (the first drag jumps); why_new=papoose.json's hull is level at scale 1, so no test reached viewOfScene's tilt and scale; seam=none; no_claim=a file whose camera stands in the hull or the flow (place moves it)
  it('opens a tilted, scaled hull on its own scene and orbits its middle', () => {
    const file: SceneFile = {
      ...base,
      entities: base.entities
        .filter((e) => (e as { kind?: unknown }).kind !== 'warp_bubble')
        .map((e) =>
          (e as { kind?: unknown }).kind === 'hull' ? { ...(e as object), position: [0, 0, 12], tilt_deg: 30, scale: 2 } : e,
        ),
    };
    const view = viewOfScene(file);
    expect(view.tiltDeg).toBe(30);
    expect(view.hover).toBeCloseTo(12 - 2 * tiltDrop(30), 9);
    const sent = parsed(sceneFor(file, view, 64, 36, NO_WORLD));
    expect(sent.entities.find((e) => e.kind === 'hull')!.position).toEqual([0, 0, 12]);
    expect([sent.camera.position, sent.camera.look_at]).toEqual([base.camera.position, base.camera.look_at]);
    // The first drag: the camera stays and looks at the middle, 2.44 m up
    // the hull's axis at scale 1, tilted 30° towards the south.
    const t = (30 * Math.PI) / 180;
    const dragged = parsed(sceneFor(file, turn(view, 0, 0), 64, 36, NO_WORLD)).camera;
    dragged.position.forEach((p, i) => expect(p).toBeCloseTo(base.camera.position[i], 2));
    expect(dragged.look_at).toEqual([0, -4.88 * Math.sin(t), 12 + 4.88 * Math.cos(t)].map((v) => Number(v.toFixed(3))));
  });

  // Value: protects=moving the craft keeps the orbiting camera where it stands only within the orbit's limits: a craft raised nearer than the nearest orbit pushes the camera out onto it, still looking at the middle, and a craft sunk below the highest elevation brings the camera down to it; fails_when=moveCraft keeps a distance or elevation past the limits (the camera ends in the hull's reach or straight overhead), or the push-out loses the middle; why_new=the testing review at /ship found the limits untested (a 3.9 m move at the nearest orbit); seam=none; no_claim=the hull and flow clearances themselves (place, outsideHull)
  it('moves the orbiting camera out to the orbit\'s limits when the craft passes them', () => {
    const orbit = turn(viewOfScene(base), 0, 0);
    // On the nearest orbit, 60° up: raising the craft 5 m brings it nearer.
    const near = clampView({ ...orbit, distance: ORBIT_RANGE[0], elevationDeg: 60 });
    const raised = moveCraft(near, { hover: near.hover + 5 }, base, NO_WORLD);
    expect(raised.distance).toBe(ORBIT_RANGE[0]);
    const pose = parsed(sceneFor(base, raised, 64, 36, NO_WORLD)).camera;
    expect(Math.hypot(...pose.position.map((p, i) => p - pose.look_at[i]))).toBeCloseTo(ORBIT_RANGE[0], 2);
    expect(pose.look_at[2]).toBeCloseTo(near.hover + 5 + 2.44, 2);
    // At the highest elevation: lowering the craft would put it past it.
    const high = clampView({ ...orbit, elevationDeg: ORBIT_ELEVATION_RANGE[1] });
    const lowered = moveCraft(high, { hover: HOVER_RANGE[0] }, base, NO_WORLD);
    expect(lowered.elevationDeg).toBe(ORBIT_ELEVATION_RANGE[1]);
  });

  // Value: protects=the bubble's dials reach the scene as the warp_bubble entity the validator checks: centred on the craft's middle at the dialled hover and tilt, its wall, flow and clock rate as set, the flow's direction tilted from down towards the west, and Off removes it; fails_when=a dial is dropped or reaches the wrong field, the centre stays at the file's hover, the direction's angle is off, or Off leaves the file's bubble in; why_new=the bubble's dials are new (T21); seam=none; no_claim=what the bubble looks like
  it('puts the bubble around the craft', () => {
    const start = viewOfScene(base);
    expect(start.bubble).toEqual(BUBBLE_PRESETS.find((p) => p.name === 'Time distortion')!.bubble);
    const view = clampView({
      ...start,
      hover: 7.5,
      tiltDeg: 10,
      bubble: { radius: 25, wall: 0.4, speed: 1.2, flowDeg: 30, clockRate: 0.05 },
    });
    const bubble = parsed(sceneFor(base, view, 64, 36, NO_WORLD)).entities.find((e) => e.kind === 'warp_bubble')!;
    const t = (10 * Math.PI) / 180;
    const pivot = Number((7.5 + tiltDrop(10)).toFixed(3));
    expect(bubble.centre).toEqual([0, Number((-2.44 * Math.sin(t)).toFixed(3)), Number((pivot + 2.44 * Math.cos(t)).toFixed(3))]);
    expect([bubble.radius, bubble.wall, bubble.speed, bubble.clock_rate]).toEqual([25, 0.4, 1.2, 0.05]);
    expect(bubble.direction).toEqual([-0.5, 0, Number((-Math.cos(Math.PI / 6)).toFixed(6))]);
    // Off: no bubble at all; the dials stop at their ranges.
    const off = parsed(sceneFor(base, { ...view, bubble: undefined }, 64, 36, NO_WORLD));
    expect(off.entities.some((e) => e.kind === 'warp_bubble')).toBe(false);
    const wild = clampView({ ...view, bubble: { radius: 1, wall: 50, speed: 9, flowDeg: -5, clockRate: 0 } });
    expect(wild.bubble).toEqual({ radius: 5, wall: 10, speed: 2, flowDeg: 0, clockRate: CLOCK_RANGE[0] });
  });

  // Value: protects=Lazar's configurations reach the scene as his amplifiers' lobes: Omicron one lobe on the craft's axis under the belly, Delta three on a ring 120° apart whose flows meet at one focus below them, both in the tilted craft's frame, each lobe with the dials' radius, wall, flow and clocks, and Delta's dials kept where three overlapping lobes leave the lapse positive; fails_when=a lobe sits in the hull or off the axis, the ring ignores the tilt, the flows miss a common focus, Delta's clocks can reach a summed lapse the validator refuses, or the arrangement is lost when the dials are clamped or its scene file is opened again (a review found Delta reopened as one 5 m bubble); why_new=Lazar's presets are new (T22); seam=none; no_claim=what the lobes look like (the WebGPU tests)
  it("puts Lazar's lobes under the belly", () => {
    const start = viewOfScene(base);
    type Lobe = { id: string; centre: number[]; direction: number[]; radius: number; wall: number; speed: number; clock_rate: number };
    const at = (tiltDeg: number, bubble: (typeof LAZAR_PRESETS)[number]['bubble']) => {
      const view = clampView({ ...start, hover: 7, tiltDeg, bubble });
      return parsed(sceneFor(base, view, 64, 36, NO_WORLD)).entities.filter((e) => e.kind === 'warp_bubble') as unknown as Lobe[];
    };
    const [omicron, delta] = LAZAR_PRESETS.map((p) => p.bubble);
    for (const tiltDeg of [0, 30]) {
      const t = (tiltDeg * Math.PI) / 180;
      const down = [0, Math.sin(t), -Math.cos(t)];
      const belly = [0, 0, 7 + tiltDrop(tiltDeg)];
      // Omicron: on the axis, its surface LOBE_LAYOUT.gap below the belly, flowing down the axis.
      const [one] = at(tiltDeg, omicron);
      const depth = omicron.radius + LOBE_LAYOUT.gap.omicron;
      one.centre.forEach((c, i) => expect(c, `centre ${i}`).toBeCloseTo(belly[i] + depth * down[i], 3));
      one.direction.forEach((c, i) => expect(c, `direction ${i}`).toBeCloseTo(down[i], 6));
      expect([one.radius, one.wall, one.speed, one.clock_rate]).toEqual([2.2, 0.3, 0.8, 0.3]);
      // Delta: three on the ring, in the craft's tilted plane, all flowing at one focus.
      const three = at(tiltDeg, delta);
      expect(three.map((e) => e.id)).toEqual(['delta-1', 'delta-2', 'delta-3']);
      const middle = belly.map((b, i) => b + (delta.radius + LOBE_LAYOUT.gap.delta) * down[i]);
      const focus = middle.map((m, i) => m + LOBE_LAYOUT.focus * down[i]);
      for (const lobe of three) {
        const off = lobe.centre.map((c, i) => c - middle[i]);
        expect(Math.hypot(...off)).toBeCloseTo(LOBE_LAYOUT.ring, 2);
        expect(off.reduce((a, o, i) => a + o * down[i], 0)).toBeCloseTo(0, 3);
        const toFocus = focus.map((f, i) => f - lobe.centre[i]);
        const n = Math.hypot(...toFocus);
        lobe.direction.forEach((c, i) => expect(c).toBeCloseTo(toFocus[i] / n, 4));
      }
    }
    // A scene file of the lobes opens with them again, flows and all, tilted
    // or not: not as one bubble around the craft.
    for (const tiltDeg of [0, 30]) {
      for (const bubble of [omicron, delta, { ...omicron, flowDeg: 40 }, { ...delta, flowDeg: 25 }]) {
        const view = clampView({ ...start, hover: 7, tiltDeg, bubble });
        const reopened = viewOfScene(JSON.parse(sceneFor(base, view, 64, 36, NO_WORLD)) as SceneFile).bubble!;
        expect(reopened.lobes, `${bubble.lobes} at ${tiltDeg}°`).toBe(bubble.lobes);
        expect(reopened.shape).toBeUndefined();
        // The file keeps centres to millimetres, the flow to a few thousandths of a degree.
        expect(reopened.flowDeg, `${bubble.lobes} at ${tiltDeg}°`).toBeCloseTo(bubble.flowDeg, 2);
        expect([reopened.radius, reopened.wall, reopened.speed, reopened.clockRate]).toEqual([
          bubble.radius,
          bubble.wall,
          bubble.speed,
          bubble.clockRate,
        ]);
      }
    }
    // The arrangement survives the clamp, and each keeps its own ranges.
    const wild = clampView({ ...start, bubble: { ...delta, radius: 30, speed: 2, clockRate: 0.02 } });
    expect(wild.bubble).toEqual({ ...delta, radius: dialRanges({ lobes: 'delta' }).radius[1], speed: 1, clockRate: dialRanges({ lobes: 'delta' }).clock[0] });
    // Three lobes on top of each other at the slowest clocks leave the validator's lapse floor, 10⁻³.
    expect(1 - 3 * (1 - dialRanges({ lobes: 'delta' }).clock[0])).toBeGreaterThan(1e-3);
  });

  // Value: protects=the corona reaches the scene as the hull's `corona` only while it is on (so the scene without it keeps its revision id), a file's corona opens with it on, and the hour dial reaches the night, whose sun stands well below the horizon; fails_when=the switch is dropped, writes corona: false (a new revision id for every scene), is not read back from the file, or the hour range stops before night; why_new=the corona and the night are new (T22); seam=none; no_claim=what the GPU paints (env_probe and the WebGPU tests)
  it('turns the corona on and the sun down', () => {
    const start = viewOfScene(base);
    expect(start.corona).toBe(false);
    const hullOf = (json: string) => parsed(json).entities.find((e) => e.kind === 'hull')!;
    const off = sceneFor(base, start, 64, 36, NO_WORLD);
    expect('corona' in hullOf(off)).toBe(false);
    const on = sceneFor(base, clampView({ ...start, corona: true }), 64, 36, NO_WORLD);
    expect(hullOf(on).corona).toBe(true);
    expect(viewOfScene(JSON.parse(on) as SceneFile).corona).toBe(true);
    // Turned off again: the key goes, not false.
    const again = sceneFor(JSON.parse(on) as SceneFile, clampView({ ...start, corona: false }), 64, 36, NO_WORLD);
    expect('corona' in hullOf(again)).toBe(false);
    // The Night button's hour: the sun 30° under the horizon.
    // 35° below, as the Night button's title says.
    expect(sunAt(NIGHT_HOUR).elevationDeg).toBeCloseTo(-35, 0);
    expect(clampView({ ...start, hour: NIGHT_HOUR }).hour).toBe(NIGHT_HOUR);
    expect(HOUR_RANGE[0]).toBe(0);
  });

  // Value: protects=decision R14 on the page: every scene the view makes asks the live view where a camera in a flow faster than light may stand and puts it there, along the line from the bubble's centre in orbit and level on the ground for a walker, and says so; a camera out of the flow, or a scene without a bubble, is left as it was and the live view is not asked about it; fails_when=sceneFor skips the helper, sends the wrong bubble numbers or direction, a walker is lifted off the ground or pushed through it, an orbiting camera moved out along a falling line ends under the ground, or the note shows when nothing moved; why_new=the camera helper is new (T21); seam=a World whose staticPoint moves any point within 30 m of the bubble's centre out to 30 m; no_claim=the helper's own search (web crate)
  it('keeps the camera out of a flow faster than light', () => {
    const calls: { bubbles: readonly number[]; point: number[]; direction: number[] }[] = [];
    const flowing: World = {
      terrainHeight: () => 0,
      staticPoint(bubbles, point, direction) {
        calls.push({ bubbles, point, direction });
        const centre = bubbles.slice(0, 3);
        const r = Math.hypot(...point.map((p, i) => p - centre[i]));
        if (r >= 30) return point;
        // Out along the direction to 30 m from the centre.
        const along = point.map((p, i) => p - centre[i]);
        const b = along.reduce((sum, a, i) => sum + a * direction[i], 0);
        const s = -b + Math.sqrt(b * b - (r * r - 900));
        return point.map((p, i) => p + s * direction[i]) as [number, number, number];
      },
    };
    const fast = { radius: 20, wall: 1, speed: 2, flowDeg: 0, clockRate: 1 };
    const start = { ...viewOfScene(base), bubble: fast };
    // Orbiting 20 m from the craft's middle: out to 30 m along the same line.
    const orbit = presetsFor(start).find((p) => p.name === 'Circle at 40 m')!.apply(start, base);
    const near = { ...orbit, distance: 20 };
    const camera = parsed(sceneFor(base, near, 64, 36, flowing)).camera;
    const middle = [0, 0, 5.44];
    expect(Math.hypot(...camera.position.map((p, i) => p - middle[i]))).toBeCloseTo(30, 2);
    expect(camera.look_at).toEqual(middle);
    expect(calls.at(-1)!.bubbles).toEqual([0, 0, 5.44, 20, 1, 2, 0, 0, -1, 1, 0]);
    expect(movedOutOfFlow(base, near, flowing)).toBe(true);
    // Low, the line out runs into the ground (at 0 m here): the camera
    // stops a metre above it, on the flow's edge to a fraction of a
    // millimetre after the helper's three rounds (the validator refuses
    // only where the flow reaches light, outside the 0.9c edge).
    const low = parsed(sceneFor(base, { ...near, elevationDeg: -12 }, 64, 36, flowing)).camera;
    expect(low.position[2]).toBeGreaterThanOrEqual(1);
    expect(Math.hypot(...low.position.map((p, i) => p - middle[i]))).toBeGreaterThan(29.9);
    // Walking under the craft: out along the ground, the eye on it there.
    const under = presetsFor(start).find((p) => p.name === 'Under the craft')!.apply(start, base);
    const walker = parsed(sceneFor(base, under, 64, 36, flowing)).camera;
    expect(walker.position[2]).toBeCloseTo(EYE_HEIGHT, 6);
    expect(calls.at(-1)!.direction[2]).toBe(0);
    expect(Math.hypot(walker.position[0], walker.position[1], walker.position[2] - 5.44)).toBeGreaterThanOrEqual(30 - 1e-3);
    expect(Math.atan2(walker.position[1], walker.position[0])).toBeCloseTo(Math.atan2(under.y, under.x), 3);
    // Far enough away nothing moves; without a bubble nothing is asked.
    expect(movedOutOfFlow(base, { ...orbit, distance: 100 }, flowing)).toBe(false);
    const asked = calls.length;
    expect(parsed(sceneFor(base, { ...near, bubble: undefined }, 64, 36, flowing)).camera.position).toEqual(
      parsed(sceneFor(base, { ...near, bubble: undefined }, 64, 36, NO_WORLD)).camera.position,
    );
    expect(calls.length).toBe(asked);
  });
});
