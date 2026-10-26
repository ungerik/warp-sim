// The camera of Showcase Demo 6, the S4 hover test (docs/designs/s4-demo.md,
// Site): a reader who walks across the desert at eye height or orbits the
// craft, and the scene's own dials, the time of day, how high the craft
// hovers and how it tilts. Pure functions, so every control is unit tested
// (tests/unit/ground.test.ts); the figure's controls are ground.tsx.
//
//   orbit   around the craft's middle at a distance, the mode the figure
//           opens in (from the scene file's own camera); drag to orbit,
//           wheel to come closer, never below the ground
//   walk    the eye EYE_HEIGHT above the ground the GPU draws (the live
//           view's terrainHeight); drag to look, wheel, arrows or WASD
//           to walk, Shift with the arrows to look
//
//   sceneFor(base, view, size, world) ──► scene JSON: the camera, the sun
//   from the hour, the hull's height above the ground and its tilt
//
// Coordinates are the scene's: metres, x east, y north, z up, the origin on
// the ground under the craft. Headings are degrees clockwise from north.

import type { CameraPreset, World } from './camera';
import type { CameraPose, SceneFile } from './view';

/** The eye's height above the ground while walking, metres. */
export const EYE_HEIGHT = 1.7;

/** Where the controls stop. */
export const FOV_RANGE = [20, 110] as const;
export const MAX_PITCH_DEG = 85;
export const HOUR_RANGE = [5.5, 19.5] as const;
export const HOVER_RANGE = [0.5, 20] as const;
export const TILT_RANGE = [-20, 20] as const;
export const ORBIT_RANGE = [12, 600] as const;
/** How far from the origin the reader may walk, metres: inside the near terrain grid. */
export const WALK_RADIUS = 2500;

/** The site's latitude and the sun's declination (early May), degrees. */
const LATITUDE_DEG = 37.1;
const DECLINATION_DEG = 16;

/** The craft's middle above its lowest point, metres (half the Sport Model's 4.88 m). */
const CRAFT_MIDDLE = 2.44;
/** The Sport Model's radius and height at scale 1, metres (env_desert.wgsl's profile). */
const CRAFT_RADIUS = 8.04;
const CRAFT_HEIGHT = 4.88;
/** How far a walker's eye keeps from the hull, metres. */
const HULL_CLEARANCE = 0.5;

export type Mode = 'walk' | 'orbit';

/** The desert's landscapes: Papoose Lake's real ground, or a procedural Arizona one. */
export type Site = 'papoose' | 'arizona';

/** The Arizona site's environment: procedural, from a seed, at about 800 m. */
const ARIZONA = { site: 'arizona', terrain: [], elevation_origin: 800, doors: 'closed' } as const;

export interface GroundView {
  mode: Mode;
  /** Walking: where the reader stands; orbiting: the scene file's camera until the reader moves. */
  x: number;
  y: number;
  /**
   * The eye's height: the scene file's camera's until the reader walks,
   * then EYE_HEIGHT above the ground under it (`grounded`).
   */
  z: number;
  grounded: boolean;
  /** Walking: where the reader looks. */
  headingDeg: number;
  pitchDeg: number;
  /** The scene file's look_at, until the reader turns, walks or orbits. */
  aim?: Vec3;
  /** Orbiting: the camera around the craft's middle. */
  distance: number;
  azimuthDeg: number;
  elevationDeg: number;
  fovDeg: number;
  /** Local solar time, hours. */
  hour: number;
  /**
   * The sun of the scene file, until the reader moves the hour (an hour's
   * sun is only near the file's).
   */
  sun?: { elevationDeg: number; azimuthDeg: number };
  /** The craft's lowest point above the scene's z = 0 (the ground at the origin), metres. */
  hover: number;
  tiltDeg: number;
  site: Site;
  /** The big hangar's door open (Papoose only). */
  doorsOpen: boolean;
}

type Vec3 = [number, number, number];

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const rad = (deg: number) => (deg * Math.PI) / 180;
const deg = (r: number) => (r * 180) / Math.PI;
/** Wraps an angle into [0, 360). */
const wrap360 = (d: number) => ((d % 360) + 360) % 360;
/** Rounded to `digits` decimals, without −0. */
const round = (v: number, digits: number) => Number(v.toFixed(digits)) + 0;

/** The unit vector a heading and pitch look along. */
function direction(headingDeg: number, pitchDeg: number): Vec3 {
  const h = rad(headingDeg);
  const p = rad(pitchDeg);
  return [Math.sin(h) * Math.cos(p), Math.cos(h) * Math.cos(p), Math.sin(p)];
}

/** `view` with every value inside its range. */
export function clampView(view: GroundView): GroundView {
  const r = Math.hypot(view.x, view.y);
  const inside = r > WALK_RADIUS ? WALK_RADIUS / r : 1;
  let [x, y] = [view.x * inside, view.y * inside];
  // A walker on the face of the open bay (the door opened, or the site
  // switched back, while standing there) steps back onto the door plane.
  if (view.mode === 'walk' && view.doorsOpen && view.site === 'papoose') [x, y] = outsideHangar(x, y);
  return {
    ...view,
    x,
    y,
    headingDeg: wrap360(view.headingDeg),
    pitchDeg: clamp(view.pitchDeg, -MAX_PITCH_DEG, MAX_PITCH_DEG),
    distance: clamp(view.distance, ORBIT_RANGE[0], ORBIT_RANGE[1]),
    azimuthDeg: wrap360(view.azimuthDeg),
    elevationDeg: clamp(view.elevationDeg, -10, 80),
    fovDeg: clamp(Math.round(view.fovDeg), FOV_RANGE[0], FOV_RANGE[1]),
    hour: clamp(view.hour, HOUR_RANGE[0], HOUR_RANGE[1]),
    hover: clamp(view.hover, HOVER_RANGE[0], HOVER_RANGE[1]),
    tiltDeg: clamp(view.tiltDeg, TILT_RANGE[0], TILT_RANGE[1]),
  };
}

/**
 * The open hangar's door plane at Papoose: the door row's south end (x, y),
 * its direction (x, y) and length, the big bay's span along it from the
 * row's north end, and how far the face rises into the hill above the door,
 * metres. `web::hangar_opening`, checked against the WASM build by
 * tests/unit/revision-id.test.ts.
 */
export const HANGAR_OPENING = [
  57, -150, 0.06612005075704912, 0.997811675060923, 166, 2, 28, 5.311622476544558,
] as const;

/**
 * Where a walker who steps from (fromX, fromY) to (x, y) stands once kept
 * out of the open hangar: on its door plane, half a metre in front of it,
 * when (x, y) lies beyond the plane in front of the open bay, on the face or
 * reached through the door from the yard (decision R11: the walking camera
 * stops at the door plane; the hangar is air the ground under it does not
 * know of). A walker on the hill above the hangar walks on.
 */
export function outsideHangar(x: number, y: number, fromX = x, fromY = y): [number, number] {
  const [sx, sy, ax, ay, length, from, to, face] = HANGAR_OPENING;
  const [ix, iy] = [ay, -ax];
  const u = (x - sx) * ax + (y - sy) * ay;
  const v = (x - sx) * ix + (y - sy) * iy;
  const vFrom = (fromX - sx) * ix + (fromY - sy) * iy;
  const north = length - u;
  if (north < from || north > to || v < -0.5) return [x, y];
  if (v > face && vFrom >= -0.5) return [x, y];
  return [sx + u * ax - 0.5 * ix, sy + u * ay - 0.5 * iy];
}

/** Turns where a walker looks, or moves an orbiting camera around the craft. */
export function turn(view: GroundView, dHeadingDeg: number, dPitchDeg: number): GroundView {
  if (view.mode === 'orbit') {
    return clampView({
      ...view,
      azimuthDeg: view.azimuthDeg + dHeadingDeg,
      elevationDeg: view.elevationDeg + dPitchDeg,
      aim: undefined,
    });
  }
  return clampView({
    ...view,
    headingDeg: view.headingDeg + dHeadingDeg,
    pitchDeg: view.pitchDeg + dPitchDeg,
    aim: undefined,
  });
}

/** Walks `forward` and `right` metres on the ground, or (orbiting) comes `forward` metres closer. */
export function walk(view: GroundView, forward: number, right = 0): GroundView {
  if (view.mode === 'orbit') {
    // Sideways means nothing to an orbit.
    if (forward === 0) return view;
    return clampView({ ...view, distance: view.distance - forward, aim: undefined });
  }
  const h = rad(view.headingDeg);
  let x = view.x + forward * Math.sin(h) + right * Math.cos(h);
  let y = view.y + forward * Math.cos(h) - right * Math.sin(h);
  if (view.doorsOpen && view.site === 'papoose') [x, y] = outsideHangar(x, y, view.x, view.y);
  return clampView({ ...view, x, y, grounded: true, aim: undefined });
}

/** The craft's lowest point, from the scene file. */
export function craftOf(scene: SceneFile): Vec3 | undefined {
  const hull = scene.entities.find(
    (e): e is { kind: string; position: Vec3 } =>
      typeof e === 'object' && e !== null && (e as { kind?: unknown }).kind === 'hull',
  );
  return hull?.position;
}

/**
 * Where a walker whose eye is at (x, y, z) stands once kept out of the hull
 * whose lowest point is `craft`, tilted by `tiltDeg` about the x axis and
 * scaled by `scale`: when the eye lies within HULL_CLEARANCE of the hull's
 * bounding cylinder, in the hull's own frame (env_desert.wgsl's
 * `hull_local`), moved straight out from its axis in that frame to the rim
 * and the clearance beyond. Under a craft that clears the eye, or above it,
 * the walker stays put.
 */
export function outsideHull(
  x: number,
  y: number,
  z: number,
  craft: Vec3,
  tiltDeg: number,
  scale = 1,
): [number, number] {
  const s = Math.sin(rad(tiltDeg));
  const c = Math.cos(rad(tiltDeg));
  const [rx, ry, rz] = [x - craft[0], y - craft[1], z - craft[2]];
  // The hull's frame: its axes are (1, 0, 0), (0, c, s) and (0, −s, c).
  const lx = rx / scale;
  const ly = (c * ry + s * rz) / scale;
  const lz = (-s * ry + c * rz) / scale;
  const clearance = HULL_CLEARANCE / scale;
  if (lz < -clearance || lz > CRAFT_HEIGHT + clearance) return [x, y];
  const rho = Math.hypot(lx, ly);
  const out = CRAFT_RADIUS + clearance;
  if (rho >= out) return [x, y];
  // On the axis itself: out towards the hull's south, where the doors are not.
  const [ox, oy] = rho < 1e-6 ? [0, -out] : [(lx * out) / rho, (ly * out) / rho];
  // Back in the world at the eye's own height, so the eye itself lies on
  // the pushed-out radius of the hull's frame.
  return [craft[0] + scale * ox, craft[1] + (scale * oy - s * rz) / c];
}

/** The ground at (x, y): the live view's, or `fallback` before it is known. */
function groundAt(world: World, x: number, y: number, fallback: number): number {
  const h = world.terrainHeight(x, y);
  return Number.isFinite(h) ? h : fallback;
}

/** The sun's elevation and azimuth at local solar `hour` on the site. */
export function sunAt(hour: number): { elevationDeg: number; azimuthDeg: number } {
  const phi = rad(LATITUDE_DEG);
  const delta = rad(DECLINATION_DEG);
  const h = rad(15 * (hour - 12));
  const sinEl = Math.sin(phi) * Math.sin(delta) + Math.cos(phi) * Math.cos(delta) * Math.cos(h);
  const az = Math.atan2(
    -Math.sin(h) * Math.cos(delta),
    Math.cos(phi) * Math.sin(delta) - Math.sin(phi) * Math.cos(delta) * Math.cos(h),
  );
  return { elevationDeg: deg(Math.asin(sinEl)), azimuthDeg: wrap360(deg(az)) };
}

/** The hour whose sun stands nearest the scene file's (searched in minutes). */
export function hourOf(elevationDeg: number, azimuthDeg: number): number {
  let best = 12;
  let bestError = Infinity;
  for (let m = HOUR_RANGE[0] * 60; m <= HOUR_RANGE[1] * 60; m++) {
    const s = sunAt(m / 60);
    const dAz = Math.abs(((s.azimuthDeg - azimuthDeg + 540) % 360) - 180);
    const error = Math.hypot(s.elevationDeg - elevationDeg, dAz * 0.5);
    if (error < bestError) {
      bestError = error;
      best = m / 60;
    }
  }
  return best;
}

/** The view a scene file opens with: orbiting the craft from its camera, its sun and its craft. */
export function viewOfScene(scene: SceneFile): GroundView {
  const c = scene.camera;
  const forward = [0, 1, 2].map((i) => c.look_at[i] - c.position[i]) as Vec3;
  const length = Math.hypot(...forward);
  if (!(length > 0) || ![...c.position, ...c.look_at].every(Number.isFinite)) {
    throw new Error('the camera has no position or look_at to steer from');
  }
  const environment = scene.entities.find(
    (
      e,
    ): e is { kind: string; site?: string; doors?: string; sun?: { elevation_deg: number; azimuth_deg: number } } =>
      typeof e === 'object' && e !== null && (e as { kind?: unknown }).kind === 'environment',
  );
  const sun = environment?.sun;
  const craft = craftOf(scene) ?? [0, 0, 3];
  const hull = scene.entities.find(
    (e): e is { kind: string; tilt_deg?: number } =>
      typeof e === 'object' && e !== null && (e as { kind?: unknown }).kind === 'hull',
  );
  const toCraft = [c.position[0] - craft[0], c.position[1] - craft[1], c.position[2] - craft[2] - CRAFT_MIDDLE];
  return clampView({
    mode: 'orbit',
    x: c.position[0],
    y: c.position[1],
    z: c.position[2],
    grounded: false,
    aim: [...c.look_at],
    headingDeg: deg(Math.atan2(forward[0], forward[1])),
    pitchDeg: deg(Math.asin(forward[2] / length)),
    distance: Math.hypot(...toCraft),
    azimuthDeg: deg(Math.atan2(toCraft[0], toCraft[1])),
    elevationDeg: deg(Math.asin(clamp(toCraft[2] / Math.max(Math.hypot(...toCraft), 1e-9), -1, 1))),
    fovDeg: c.vertical_fov_deg,
    hour: sun ? hourOf(sun.elevation_deg, sun.azimuth_deg) : 15,
    sun: sun && { elevationDeg: sun.elevation_deg, azimuthDeg: sun.azimuth_deg },
    hover: craft[2],
    tiltDeg: hull?.tilt_deg ?? 0,
    site: environment?.site === 'arizona' ? 'arizona' : 'papoose',
    doorsOpen: environment?.doors === 'open',
  });
}

/** A coordinate rounded to millimetres (12 digits at most), so one camera is one scene. */
const tidy = (v: number) => round(v, 3);

/** The camera of `view`, standing on `world`'s ground, out of a hull scaled by `scale`. */
export function poseOf(view: GroundView, craft: Vec3, world: World, scale = 1): CameraPose {
  if (view.mode === 'orbit') {
    // The scene file's own camera (the poster's), until the reader moves.
    if (view.aim) {
      return { position: [view.x, view.y, view.z].map(tidy) as Vec3, look_at: view.aim, up: [0, 0, 1] };
    }
    const middle: Vec3 = [craft[0], craft[1], craft[2] + CRAFT_MIDDLE];
    const at = direction(view.azimuthDeg, view.elevationDeg);
    const position: Vec3 = [
      middle[0] + view.distance * at[0],
      middle[1] + view.distance * at[1],
      middle[2] + view.distance * at[2],
    ];
    // Never below the ground.
    const floor = groundAt(world, position[0], position[1], Number.NEGATIVE_INFINITY) + 1;
    position[2] = Math.max(position[2], floor);
    return { position: position.map(tidy) as Vec3, look_at: middle.map(tidy) as Vec3, up: [0, 0, 1] };
  }
  const eyeAt = (x: number, y: number) =>
    view.grounded ? groundAt(world, x, y, view.z - EYE_HEIGHT) + EYE_HEIGHT : view.z;
  // Kept out of the hull, then stood on the ground where it is put.
  const [x, y] = outsideHull(view.x, view.y, eyeAt(view.x, view.y), craft, view.tiltDeg, scale);
  const position: Vec3 = [x, y, eyeAt(x, y)];
  const d = direction(view.headingDeg, view.pitchDeg);
  return {
    position: position.map(tidy) as Vec3,
    look_at: view.aim ?? (position.map((p, i) => tidy(p + 10 * d[i])) as Vec3),
    up: [0, 0, 1],
  };
}

/** The scene file `base` seen with `view` at `width`×`height` on `world`'s ground. */
export function sceneFor(
  base: SceneFile,
  view: GroundView,
  width: number,
  height: number,
  world: World,
): string {
  const craftBase = craftOf(base) ?? [0, 0, 3];
  const craft: Vec3 = [craftBase[0], craftBase[1], tidy(view.hover)];
  const hullScale = (base.entities.find((e) => (e as { kind?: unknown }).kind === 'hull') as { scale?: number })
    ?.scale;
  const sun = view.sun ?? sunAt(view.hour);
  const entities = base.entities.map((e) => {
    const entity = e as Record<string, unknown>;
    if (entity.kind === 'hull') {
      return { ...entity, position: craft, tilt_deg: round(view.tiltDeg, 2) };
    }
    if (entity.kind === 'environment') {
      // The base file's own site, or the other one in its place.
      const site = entity.site === view.site ? {} : view.site === 'arizona' ? ARIZONA : undefined;
      const doors = view.site === 'papoose' ? { doors: view.doorsOpen ? 'open' : 'closed' } : {};
      return {
        ...entity,
        ...site,
        ...doors,
        sun: { elevation_deg: round(sun.elevationDeg, 2), azimuth_deg: round(wrap360(sun.azimuthDeg), 2) % 360 },
      };
    }
    return entity;
  });
  const scene: SceneFile = {
    ...base,
    entities,
    camera: {
      ...base.camera,
      ...poseOf(view, craft, world, hullScale ?? 1),
      vertical_fov_deg: view.fovDeg,
      width,
      height,
    },
  };
  return JSON.stringify(scene);
}

/**
 * A preset moving the camera only: the hour, hover, tilt, site and doors
 * stay the reader's.
 */
function preset(name: string, description: string, camera: Partial<GroundView>): CameraPreset<GroundView> {
  return { name, description, apply: (view) => clampView({ ...view, ...camera }) };
}

/**
 * Demo 6's preset views, the first the scene file's own; on the Arizona
 * site (`view`'s) the views of Papoose's hangar and hill are left out.
 */
export function presetsFor(start: GroundView, view?: GroundView): CameraPreset<GroundView>[] {
  const { mode, x, y, z, grounded, aim, headingDeg, pitchDeg, distance, azimuthDeg, elevationDeg, fovDeg } = start;
  const papoose = (view ?? start).site === 'papoose';
  const all: (CameraPreset<GroundView> & { papooseOnly?: boolean })[] = [
    preset('Reset', 'Back to the view the figure opened with.', {
      mode,
      x,
      y,
      z,
      grounded,
      aim,
      headingDeg,
      pitchDeg,
      distance,
      azimuthDeg,
      elevationDeg,
      fovDeg,
    }),
    {
      ...preset(
        'Outside the hangar',
        'In the yard in front of the big hangar, where Lazar says he stood, looking out at the craft over the lakebed.',
        { mode: 'walk', grounded: true, aim: undefined, x: 46, y: 2, headingDeg: 268, pitchDeg: 3, fovDeg: 60 },
      ),
      papooseOnly: true,
    },
    preset('Under the craft', 'Standing under the craft and looking up at its belly, as Lazar describes it.', {
      mode: 'walk',
      grounded: true,
      aim: undefined,
      x: 1.5,
      y: -2.5,
      headingDeg: 20,
      pitchDeg: 70,
      fovDeg: 90,
    }),
    {
      ...preset('Side view', 'From 50 m south of the craft, the doors cut into the hill behind it on the right.', {
        mode: 'walk',
        grounded: true,
        aim: undefined,
        x: -4,
        y: -50,
        headingDeg: 8,
        pitchDeg: 3,
        fovDeg: 50,
      }),
      papooseOnly: true,
    },
    {
      ...preset(
        'From the ridge',
        'From a knob of the hill 55 m above the doors, looking west over the craft to Papoose Lake.',
        { mode: 'walk', grounded: true, aim: undefined, x: 250, y: -80, headingDeg: 288, pitchDeg: -10, fovDeg: 55 },
      ),
      papooseOnly: true,
    },
    preset('Circle at 40 m', 'Circling the craft at 40 m: drag to fly around it.', {
      mode: 'orbit',
      aim: undefined,
      distance: 40,
      azimuthDeg: 230,
      elevationDeg: 8,
      fovDeg: 50,
    }),
  ];
  return all.filter((p) => papoose || !p.papooseOnly).map(({ name, description, apply }) => ({ name, description, apply }));
}

/** The time of day as h:mm. */
export function formatHour(hour: number): string {
  const minutes = Math.round(hour * 60);
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
}
