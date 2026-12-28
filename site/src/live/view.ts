// The camera a reader steers around a black hole (showcase Demo 1), as a
// view the controls change and a scene file the renderer takes. Pure
// functions, so every control is unit tested (tests/unit/view.test.ts).
//
//   view: distance, azimuth, elevation   where the camera is, around the hole
//         yaw, pitch                     where it looks: (0, 0) is at the hole
//         fov, flat, gridSky             field of view, black hole removed,
//                                        the numbered grid instead of stars
//
//   sceneFor(base scene, view, size) ──► scene JSON: camera position, look_at
//   and up from the view, entities [] when flat, the sky pattern, the size
//
// Distances are in units of the black hole's mass M: the scene file's
// coordinates are M times the hole's mass (massOf), so the limits, the
// presets and the readout mean the same for any mass. Zooming moves the
// camera towards the horizon in proportion to its height above it, so the
// wheel slows down near r = 2M and never crosses it. The field of view
// takes whole degrees.

import { clamp, deg, dot, rad, type Vec3 } from './math';

/** The camera distances the live canvas renders, in M: `render::CAMERA_DISTANCE_RANGE`, checked against the WASM build by tests/unit/revision-id.test.ts. */
export const CAMERA_DISTANCE_RANGE = [2.001, 30000] as const;

/** The horizon radius, in M. */
const HORIZON = 2;

/**
 * The sky sphere's radius when a scene file leaves it out:
 * `scene::Sky::default`'s r_sky.
 */
export const DEFAULT_R_SKY = 1e4;

/**
 * The field of view the controls allow, in degrees: narrower and the view
 * turns too fast to steer, wider and the pinhole projection stretches the
 * edges beyond recognition.
 */
export const FOV_RANGE = [30, 150] as const;

export interface View {
  /** Distance from the hole, in M. */
  distance: number;
  /** Longitude of the camera around the z axis, degrees from +x towards +y. */
  azimuthDeg: number;
  /** Latitude of the camera above the hole's equatorial plane, degrees. */
  elevationDeg: number;
  /** Where the camera looks, turned right from the hole, degrees. */
  yawDeg: number;
  /** Where the camera looks, raised above the hole, degrees. */
  pitchDeg: number;
  /** Vertical field of view, degrees. */
  fovDeg: number;
  /** The black hole removed: flat spacetime. */
  flat: boolean;
  /** The numbered grid of the validation figures instead of the stars. */
  gridSky: boolean;
}

/** How near and how far the camera may go, in M, and its field of view (FOV_RANGE when absent). */
export interface Limits {
  near: number;
  far: number;
  /** The field of view's range, in degrees, when not FOV_RANGE. */
  fov?: readonly [number, number];
}

/** Elevation and pitch stop short of the poles, where "up" is undefined. */
export const MAX_ELEVATION_DEG = 85;
export const MAX_PITCH_DEG = 80;

/**
 * How far inside the camera range the controls stop, relative: the scene
 * file's coordinates are rounded to 12 digits (`poseOf`), which must not
 * carry a camera at the limit across it.
 */
const RANGE_MARGIN = 1e-9;

/**
 * The limits for a scene whose sky sphere has radius `rSky`, in M: the live
 * canvas's camera range, and no farther out than half the sky sphere (5000 M
 * for the default sky and mass, the farthest camera the validation page
 * checks).
 */
export function limitsFor(rSky: number): Limits {
  const [near, far] = CAMERA_DISTANCE_RANGE;
  return {
    near: near * (1 + RANGE_MARGIN),
    far: Math.min(far, rSky / 2) * (1 - RANGE_MARGIN),
  };
}

/** Wraps an angle into [−180, 180). */
const wrap = (deg: number) => ((((deg + 180) % 360) + 360) % 360) - 180;

/** `view` inside `limits`, its angles wrapped or clamped. */
export function clampView<T extends View>(view: T, limits: Limits): T {
  const [fovMin, fovMax] = limits.fov ?? FOV_RANGE;
  return {
    ...view,
    distance: clamp(view.distance, limits.near, limits.far),
    azimuthDeg: wrap(view.azimuthDeg),
    elevationDeg: clamp(view.elevationDeg, -MAX_ELEVATION_DEG, MAX_ELEVATION_DEG),
    yawDeg: wrap(view.yawDeg),
    pitchDeg: clamp(view.pitchDeg, -MAX_PITCH_DEG, MAX_PITCH_DEG),
    fovDeg: clamp(view.fovDeg, fovMin, fovMax),
  };
}

/** Moves the camera around the hole by the given angles. */
export function orbit<T extends View>(view: T, dAzimuthDeg: number, dElevationDeg: number, limits: Limits): T {
  return clampView(
    {
      ...view,
      azimuthDeg: view.azimuthDeg + dAzimuthDeg,
      elevationDeg: view.elevationDeg + dElevationDeg,
    },
    limits,
  );
}

/** Turns where the camera looks by the given angles. */
export function look<T extends View>(view: T, dYawDeg: number, dPitchDeg: number, limits: Limits): T {
  return clampView(
    { ...view, yawDeg: view.yawDeg + dYawDeg, pitchDeg: view.pitchDeg + dPitchDeg },
    limits,
  );
}

/**
 * Moves the camera towards the hole (`factor` < 1) or away from it: its
 * height above the horizon is multiplied by `factor`.
 */
export function zoom<T extends View>(view: T, factor: number, limits: Limits): T {
  return clampView(
    { ...view, distance: HORIZON + (view.distance - HORIZON) * factor },
    limits,
  );
}

/** Sets the field of view, to the nearest whole degree. */
export function withFov<T extends View>(view: T, fovDeg: number, limits: Limits): T {
  return clampView({ ...view, fovDeg: Math.round(fovDeg) }, limits);
}

/** `fovDeg` times `factor` (≠ 1), but at least a degree away: `withFov` rounds to whole degrees, and a smaller step would round back. */
export function steppedFov(fovDeg: number, factor: number): number {
  return factor < 1 ? Math.min(fovDeg * factor, fovDeg - 1) : Math.max(fovDeg * factor, fovDeg + 1);
}

const scale = (a: Vec3, s: number): Vec3 => [a[0] * s, a[1] * s, a[2] * s];
const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
const normalize = (a: Vec3): Vec3 => scale(a, 1 / Math.sqrt(dot(a, a)));

/**
 * The camera's frame at its position: `inward` points at the hole, `up` is
 * +z made perpendicular to it (+y for a camera on the z axis, where +z is
 * the inward direction itself), `right` = inward × up.
 */
function frameAt(position: Vec3): { inward: Vec3; up: Vec3; right: Vec3 } {
  const inward = normalize(scale(position, -1));
  const reference: Vec3 = Math.abs(inward[2]) > 1 - 1e-9 ? [0, 1, 0] : [0, 0, 1];
  const up = normalize(add(reference, scale(inward, -dot(reference, inward))));
  return { inward, up, right: cross(inward, up) };
}

/**
 * A coordinate rounded to 12 significant digits, and to 0 when it is below
 * 1e-12 of `size`: the view's trigonometry leaves noise such as
 * 1.8e-15 for cos(−90°), which would make the same camera two scenes.
 */
function tidy(v: number, size: number): number {
  return Math.abs(v) < 1e-12 * size ? 0 : Number(v.toPrecision(12));
}

export interface CameraPose {
  position: Vec3;
  look_at: Vec3;
  up: Vec3;
}

/**
 * The scene camera's position, look_at and up for `view`, positions in scene
 * units of which `unit` make one M (the hole's mass).
 */
export function poseOf(view: View, unit = 1): CameraPose {
  const el = rad(view.elevationDeg);
  const az = rad(view.azimuthDeg);
  const r = view.distance * unit;
  const position: Vec3 = [r * Math.cos(el) * Math.cos(az), r * Math.cos(el) * Math.sin(az), r * Math.sin(el)];
  const f = frameAt(position);
  const yaw = rad(view.yawDeg);
  const pitch = rad(view.pitchDeg);
  const level = add(scale(f.inward, Math.cos(yaw)), scale(f.right, Math.sin(yaw)));
  const forward = add(scale(level, Math.cos(pitch)), scale(f.up, Math.sin(pitch)));
  const up = add(scale(level, -Math.sin(pitch)), scale(f.up, Math.cos(pitch)));
  const t = (v: Vec3, size: number) => v.map((c) => tidy(c, size)) as Vec3;
  return {
    position: t(position, r),
    look_at: t(add(position, scale(forward, r)), r),
    up: t(up, 1),
  };
}

/** The scene file's fields the view reads and writes. */
export interface SceneFile {
  entities: unknown[];
  camera: {
    position: Vec3;
    look_at: Vec3;
    up: Vec3;
    vertical_fov_deg: number;
    width: number;
    height: number;
    [key: string]: unknown;
  };
  sky?: { r_sky?: number; pattern?: string };
  [key: string]: unknown;
}

const isKind = (e: unknown, kind: string) =>
  typeof e === 'object' && e !== null && (e as { kind?: unknown }).kind === kind;

/** The scene file's first entity of `kind`, if it has one. */
export function entityOf<T>(scene: SceneFile, kind: string): T | undefined {
  return scene.entities.find((e) => isKind(e, kind)) as T | undefined;
}

/** The scene file's entities of `kind`. */
export function entitiesOf<T>(scene: SceneFile, kind: string): T[] {
  return scene.entities.filter((e) => isKind(e, kind)) as T[];
}

/**
 * The mass M of the scene's black hole, the view's unit of length: 1 for a
 * scene without one (flat space), or whose mass the renderer will refuse.
 */
export function massOf(scene: SceneFile): number {
  const mass = entityOf<{ mass?: unknown }>(scene, 'black_hole')?.mass;
  return typeof mass === 'number' && Number.isFinite(mass) && mass > 0 ? mass : 1;
}

/** The limits for `scene`: its sky sphere's radius in M. */
export function limitsForScene(scene: SceneFile): Limits {
  return limitsFor((scene.sky?.r_sky ?? DEFAULT_R_SKY) / massOf(scene));
}

/** The view a scene file starts with: its camera, in M of its hole's mass. */
export function viewOfScene(scene: SceneFile): View {
  const c = scene.camera;
  const position = scale(c.position, 1 / massOf(scene));
  const distance = Math.sqrt(dot(position, position));
  const f = frameAt(position);
  const forward = normalize(add(c.look_at, scale(c.position, -1)));
  return {
    distance,
    azimuthDeg: deg(Math.atan2(position[1], position[0])),
    elevationDeg: deg(Math.asin(position[2] / distance)),
    yawDeg: deg(Math.atan2(dot(forward, f.right), dot(forward, f.inward))),
    pitchDeg: deg(Math.asin(Math.max(-1, Math.min(1, dot(forward, f.up))))),
    fovDeg: c.vertical_fov_deg,
    flat: scene.entities.length === 0,
    gridSky: scene.sky?.pattern !== 'stars',
  };
}

/**
 * The scene file `base` seen with `view` at `width`×`height`: the camera
 * from the view, no entities when flat (the base's black hole otherwise),
 * the sky's pattern.
 */
export function sceneFor(base: SceneFile, view: View, width: number, height: number): string {
  const pose = poseOf(view, massOf(base));
  const scene: SceneFile = {
    ...base,
    entities: view.flat ? [] : base.entities,
    camera: {
      ...base.camera,
      ...pose,
      vertical_fov_deg: Number(view.fovDeg.toPrecision(12)),
      width,
      height,
    },
    sky: { ...base.sky, pattern: view.gridSky ? 'numbered_grid' : 'stars' },
  };
  return JSON.stringify(scene);
}

export interface Preset {
  /** Button label. */
  name: string;
  /** What the view shows, for the button's title. */
  description: string;
  /** The camera; the flat and sky toggles are the reader's. */
  camera: Pick<View, 'distance' | 'azimuthDeg' | 'elevationDeg' | 'yawDeg' | 'pitchDeg' | 'fovDeg'>;
}

/** Demo 1's preset views, the first the scene file's own. */
export function presetsFor(start: View): Preset[] {
  const { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg } = start;
  return [
    {
      name: 'Reset',
      description: 'Back to the view the figure opened with.',
      camera: { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg },
    },
    {
      name: 'Innermost orbit',
      description:
        'At 6 M, the innermost stable circular orbit, where an accretion disk ends: looking at the hole from close up.',
      camera: { distance: 6, azimuthDeg: -100, elevationDeg: 12, yawDeg: 0, pitchDeg: 0, fovDeg: 90 },
    },
    {
      name: 'Photon sphere',
      description: 'On the photon sphere, r = 3 M, looking along the orbit light can circle.',
      camera: { distance: 3, azimuthDeg: -90, elevationDeg: 0, yawDeg: 90, pitchDeg: 0, fovDeg: 100 },
    },
    {
      name: 'Near the horizon',
      description: 'Hovering at 2.05 M, just outside the horizon, looking away from the hole.',
      camera: { distance: 2.05, azimuthDeg: -90, elevationDeg: 0, yawDeg: 180, pitchDeg: 0, fovDeg: 90 },
    },
    {
      name: 'Far',
      description: 'From 100 M with a 30° field of view: the shadow and the Einstein ring of the sky behind it.',
      camera: { distance: 100, azimuthDeg: -90, elevationDeg: 0, yawDeg: 0, pitchDeg: 0, fovDeg: 30 },
    },
  ];
}

/** `view` moved to `preset`'s camera, keeping the reader's toggles. */
export function applyPreset<T extends View>(view: T, preset: Preset, limits: Limits): T {
  return clampView({ ...view, ...preset.camera }, limits);
}
