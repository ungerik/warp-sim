// The camera of Showcase Demo 6, the S4 hover test (docs/designs/s4-demo.md,
// Site): a reader who walks across the desert at eye height or orbits the
// craft, and the scene's own dials, the time of day, how high the craft
// hovers and how it tilts, and the warp bubble around it. Pure functions,
// so every control is unit tested (tests/unit/ground.test.ts); the figure's
// controls are ground.tsx.
//
//   orbit   around the craft's middle at a distance, the mode the figure
//           opens in (from the scene file's own camera); drag to orbit,
//           wheel to come closer, never below the ground
//   walk    the eye EYE_HEIGHT above the ground the GPU draws (the live
//           view's terrainHeight); drag to look, wheel, arrows or WASD
//           to walk, Shift with the arrows to look
//
//   sceneFor(base, view, size, world) ──► scene JSON: the camera, the sun
//   from the hour, the hull's height above the ground and its tilt, the
//   bubble around the craft's middle with the five dials
//
// Where the bubble's space streams faster than light no camera can stand
// still, and the scene validator refuses it there; next to that its frame,
// and every ray, stretches without bound. Every scene the view makes asks
// the renderer (world.staticPoint) and moves the camera out of a flow past
// 0.9 of light's local speed (web::STATIC_MARGIN) along a fixed line in the
// same revision (decision R14), away from the bubble's centre, level for a
// walker (who then stands on the ground there).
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
/** The whole day: by night the desert's sky shows Demo 1's stars. */
export const HOUR_RANGE = [0, 23.75] as const;
/** The hour the Night button sets: the sun 35° below the horizon (sunAt), the sky dark. */
export const NIGHT_HOUR = 23;
export const HOVER_RANGE = [0.5, 100] as const;
export const TILT_RANGE = [-90, 90] as const;
export const ORBIT_RANGE = [12, 600] as const;
/**
 * The orbit's elevation above the craft's middle, degrees: down to nearly
 * straight below, so a camera on the ground can look up at a craft hovering
 * high above it (the ground and the hull keep the camera out).
 */
export const ORBIT_ELEVATION_RANGE = [-89, 80] as const;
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
/**
 * The lower half of the hull's profile (ρ, z) at scale 1, metres, from the
 * belly's centre out to the rim: env_desert.wgsl's HULL_PROFILE. Tilted, the
 * hull's lowest point lies on the rim of one of these rings.
 */
export const HULL_LOWER_PROFILE: readonly (readonly [number, number])[] = [
  [0, 0],
  [2.9, 0],
  [3.4, 0.2],
  [4.55, 0.6],
  [4.75, 0.82],
  [5.0, 0.86],
  [7.85, 1.43],
  [8.04, 1.53],
];

/**
 * How far the hull, tilted by `tiltDeg` about its belly's centre (the
 * scene's hull position), reaches below that point at scale 1: 0 level,
 * 1.34 m at 20°, its 8.04 m radius on its side. The page lifts the hull by
 * this much, so the hover stays its lowest point above the ground.
 */
export function tiltDrop(tiltDeg: number): number {
  const s = Math.abs(Math.sin(rad(tiltDeg)));
  const c = Math.cos(rad(tiltDeg));
  return Math.max(0, ...HULL_LOWER_PROFILE.map(([rho, z]) => s * rho - c * z));
}

/** The middle of the hull whose belly's centre is `craft`, tilted by `tiltDeg` and scaled. */
function craftMiddle(craft: Vec3, tiltDeg: number, scale: number): Vec3 {
  const up = CRAFT_MIDDLE * scale;
  const t = rad(tiltDeg);
  return [craft[0], craft[1] - up * Math.sin(t), craft[2] + up * Math.cos(t)];
}

export type Mode = 'walk' | 'orbit';

/** The desert's landscapes: Papoose Lake's real ground, or a procedural Arizona one. */
export type Site = 'papoose' | 'arizona';

/**
 * Lazar's configurations of the craft's three gravity amplifiers
 * (docs/research/lazar-s4-optical-claims.md, C1–C8): Omicron, one in use,
 * the craft "standing on a pedestal of gravity"; Delta, all three, focused
 * on the point the craft wants to go to. Each amplifier's field is a small
 * bubble, a lobe, under the belly.
 */
export type Lobes = 'omicron' | 'delta';

/** The warp bubble's dials (docs/designs/s4-demo.md, The bubble). */
export interface Bubble {
  /**
   * One bubble around the craft (none), or Lazar's lobes under its belly,
   * each with these dials.
   */
  lobes?: Lobes;
  /**
   * The bubble around the craft shaped as Lazar's heart (B5): dimpled on
   * the axis against the flow, folding over the top of the craft.
   */
  shape?: 'heart';
  /** Radius R of the top hat, metres. */
  radius: number;
  /** The wall's thickness 1/σ, metres. */
  wall: number;
  /** How fast space streams through the core, in units of c. */
  speed: number;
  /** Where it streams: 0° straight down (hovering) to 90° sideways, west (travelling). */
  flowDeg: number;
  /** How fast clocks in the core run against clocks outside: below 1 a converging lens. */
  clockRate: number;
}

/** Where the bubble's dials stop (the design's ranges). */
export const RADIUS_RANGE = [5, 40] as const;
export const WALL_RANGE = [0.2, 10] as const;
export const SPEED_RANGE = [0, 2] as const;
export const FLOW_RANGE = [0, 90] as const;
export const CLOCK_RANGE = [0.02, 3] as const;

/** Where each dial stops. */
export interface DialRanges {
  radius: readonly [number, number];
  wall: readonly [number, number];
  speed: readonly [number, number];
  flow: readonly [number, number];
  clock: readonly [number, number];
}

/**
 * The dials' ranges for one bubble around the craft and for Lazar's lobes.
 * A lobe is a few metres across. Delta's three lobes may overlap, and where
 * they do their clocks' deficits add (metric::FlatSlice::new): at two
 * thirds each the three leave a lapse of 0.01, above the validator's 10⁻³.
 * Their flows add up in the validator's wall bound too (FlatSlice::
 * thinnest_wall grows with 1 + Σ max(α₀ − 1, 0) + Σ v): with flows up to
 * 1c and clocks up to 1.5 the 0.2 m wall keeps 1.2 times its bound with
 * the craft 100 m up and tilted 90° (tests/unit/revision-id.test.ts).
 */
export function dialRanges(bubble?: Pick<Bubble, 'lobes' | 'shape'>): DialRanges {
  const around = { radius: RADIUS_RANGE, wall: WALL_RANGE, speed: SPEED_RANGE, flow: FLOW_RANGE, clock: CLOCK_RANGE };
  const lobes = bubble?.lobes;
  // The heart's wall is up to four times as steep as the sphere's
  // (metric::BubbleShape::steepness), and so is the validator's wall bound:
  // 0.8 m keeps 1.1 times it at the dials' corners.
  if (!lobes) return bubble?.shape === 'heart' ? { ...around, wall: [0.8, 10] as const } : around;
  const lobe = { ...around, radius: [1, 8] as const, wall: [0.2, 4] as const };
  return lobes === 'omicron' ? lobe : { ...lobe, speed: [0, 1] as const, clock: [0.67, 1.5] as const };
}

/** Lazar's lobes in the craft's frame, at scale 1, metres. */
export const LOBE_LAYOUT = {
  /** Delta's amplifiers on a ring about the craft's axis, 120° apart. */
  ring: 3.5,
  /** How far each lobe's surface keeps below the belly (its centre sits its radius deeper). */
  gap: { omicron: 0.8, delta: 0.2 },
  /** Delta: how far below the lobes' centres their flows meet. */
  focus: 8,
} as const;

/** The bubble presets: what each sets the dials to (Off: no bubble). */
export const BUBBLE_PRESETS: readonly { name: string; description: string; bubble?: Bubble }[] = [
  { name: 'Off', description: 'No bubble: flat space, light in straight lines. Move a dial to turn one on.' },
  {
    name: 'Hover',
    description: 'Space streams down through the bubble at 0.6c and clocks inside run at 70 %: the craft hangs in a lens of dragged light.',
    bubble: { radius: 16, wall: 1.5, speed: 0.6, flowDeg: 0, clockRate: 0.7 },
  },
  {
    name: 'Travel',
    description: 'Space streams sideways, west, at 0.85c: the scene behind is dragged and displaced along the flow.',
    bubble: { radius: 16, wall: 1.5, speed: 0.85, flowDeg: 90, clockRate: 1 },
  },
  {
    name: 'Time distortion',
    description: 'No flow, but clocks inside run at 30 %: light slows there, and the bubble magnifies the craft like a glass sphere.',
    bubble: { radius: 16, wall: 2, speed: 0, flowDeg: 0, clockRate: 0.3 },
  },
];

/**
 * Lazar's configurations as presets (docs/research/lazar-s4-optical-claims.md,
 * C2, C4, C7, B8, B5). Each also lifts the craft to its `hover`, so the
 * lobes or the heart under it clear the ground.
 */
export const LAZAR_PRESETS: readonly { name: string; description: string; bubble: Bubble; hover: number }[] = [
  {
    name: 'Omicron',
    description:
      'One amplifier in use, as Lazar says the craft hovers: a lobe under the belly whose space streams down faster than its slowed light, so light that enters never leaves. A small black disk, the craft on a pedestal of gravity.',
    bubble: { lobes: 'omicron', radius: 2.2, wall: 0.3, speed: 0.8, flowDeg: 0, clockRate: 0.3 },
    hover: 7,
  },
  {
    name: 'Delta',
    description:
      'All three amplifiers, as Lazar says the craft travels: three lobes under the belly whose flows meet at a point below it. Each holds a horizon, and the ground and the hangar behind them are pulled aside.',
    bubble: { lobes: 'delta', radius: 1.6, wall: 0.3, speed: 0.8, flowDeg: 0, clockRate: 0.7 },
    hover: 7,
  },
  {
    name: 'Heart',
    description:
      'Lazar’s maximum distortion: a field all around the craft that folds over its top into a heart. Its clocks run 2.5 times as fast as outside, so it spreads light like a diverging lens: the craft shrinks almost out of sight, and the sky it draws in outlines the heart.',
    bubble: { shape: 'heart', radius: 13, wall: 1.5, speed: 0, flowDeg: 0, clockRate: 2.5 },
    hover: 14,
  },
];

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
  /**
   * The scene file's look_at, until the reader turns, walks or orbits; an
   * orbiting camera ignores it while the craft hovers elsewhere than the file's.
   */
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
  /**
   * The craft's lowest point above the scene's z = 0 (the ground at the
   * origin), metres, at any tilt: the hull's position is lifted by its
   * tilt's drop (`tiltDrop`).
   */
  hover: number;
  tiltDeg: number;
  site: Site;
  /** The big hangar's door open (Papoose only). */
  doorsOpen: boolean;
  /** Lazar's blue corona under the craft, a non-GR layer (the hull's `corona`). */
  corona: boolean;
  /** The warp bubble around the craft; none when off. */
  bubble?: Bubble;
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
    elevationDeg: clamp(view.elevationDeg, ORBIT_ELEVATION_RANGE[0], ORBIT_ELEVATION_RANGE[1]),
    fovDeg: clamp(Math.round(view.fovDeg), FOV_RANGE[0], FOV_RANGE[1]),
    hour: clamp(view.hour, HOUR_RANGE[0], HOUR_RANGE[1]),
    hover: clamp(view.hover, HOVER_RANGE[0], HOVER_RANGE[1]),
    tiltDeg: clamp(view.tiltDeg, TILT_RANGE[0], TILT_RANGE[1]),
    bubble: view.bubble && clampBubble(view.bubble),
  };
}

/** `bubble` with every dial inside its arrangement's range. */
function clampBubble(bubble: Bubble): Bubble {
  const r = dialRanges(bubble);
  return {
    ...(bubble.lobes && { lobes: bubble.lobes }),
    ...(!bubble.lobes && bubble.shape === 'heart' && { shape: 'heart' as const }),
    radius: clamp(bubble.radius, ...r.radius),
    wall: clamp(bubble.wall, ...r.wall),
    speed: clamp(bubble.speed, ...r.speed),
    flowDeg: clamp(bubble.flowDeg, ...r.flow),
    clockRate: clamp(bubble.clockRate, ...r.clock),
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
  // Moved at the eye's own height, the shortest way out: radially in the
  // hull's frame (a hull near level), sideways along the tilt's axis (x,
  // which leaves the frame's y alone), or along the hull's axis past a face
  // (a tilted hull, under its lowered side; one on its side, past its face).
  const ways: [number, number][] = [];
  if (Math.abs(ly) < out) {
    ways.push([craft[0] + scale * Math.sign(lx || 1) * Math.sqrt(out * out - ly * ly), y]);
  }
  if (Math.abs(c) > 1e-6) {
    // On the axis itself: out towards the hull's south, where the doors are not.
    const [ox, oy] = rho < 1e-6 ? [0, -out] : [(lx * out) / rho, (ly * out) / rho];
    ways.push([craft[0] + scale * ox, craft[1] + (scale * oy - s * rz) / c]);
  }
  if (Math.abs(s) > 1e-6) {
    for (const face of [-clearance, CRAFT_HEIGHT + clearance]) {
      ways.push([x, craft[1] + (c * rz - scale * face) / s]);
    }
  }
  return ways.reduce((a, b) => (Math.hypot(b[0] - x, b[1] - y) < Math.hypot(a[0] - x, a[1] - y) ? b : a));
}

/** A warp bubble entity as sceneFor writes it. */
interface BubbleEntity {
  id?: string;
  centre: Vec3;
  radius: number;
  wall: number;
  speed: number;
  direction: Vec3;
  clock_rate: number;
  shape?: 'sphere' | 'heart';
}

/** The scene file's warp bubbles. */
function bubblesOf(scene: SceneFile): BubbleEntity[] {
  return scene.entities.filter(
    (e): e is BubbleEntity => typeof e === 'object' && e !== null && (e as { kind?: unknown }).kind === 'warp_bubble',
  );
}

/** The dials of a bubble entity; its flow's direction as tilted from straight down towards the west. */
function dialsOf(b: BubbleEntity): Bubble {
  const [dx, dy, dz] = b.direction;
  const length = Math.hypot(dx, dy, dz) || 1;
  return {
    ...(b.shape === 'heart' && { shape: 'heart' as const }),
    radius: b.radius,
    wall: b.wall,
    speed: b.speed,
    flowDeg: deg(Math.acos(clamp(-dz / length, -1, 1))),
    clockRate: b.clock_rate,
  };
}

/**
 * The dials of a scene file's bubbles, the craft tilted `tiltDeg`: Lazar's
 * lobes when they are the ones bubbleEntities writes (ids `omicron`, or
 * `delta-1` to `delta-3`), their flow measured from the craft's down (to
 * Delta's focus, where the lines of their flows meet); else the first
 * bubble's, around the craft.
 */
function dialsOfScene(bubbles: BubbleEntity[], tiltDeg: number): Bubble | undefined {
  const first = bubbles[0];
  if (!first) return undefined;
  const t = rad(tiltDeg);
  const down: Vec3 = [0, Math.sin(t), -Math.cos(t)];
  const fromDown = (v: Vec3) => deg(Math.acos(clamp(dotOf(v, down) / (Math.hypot(...v) || 1), -1, 1)));
  // A lobe is a sphere.
  const { radius, wall, speed, clockRate } = dialsOf(first);
  const dials = { radius, wall, speed, clockRate };
  if (bubbles.length === 1 && first.id === 'omicron') {
    return { lobes: 'omicron', ...dials, flowDeg: fromDown(first.direction) };
  }
  if (bubbles.length === 3 && bubbles.every((b, k) => b.id === `delta-${k + 1}`)) {
    const middle = [0, 1, 2].map((i) => (bubbles[0].centre[i] + bubbles[1].centre[i] + bubbles[2].centre[i]) / 3) as Vec3;
    return { lobes: 'delta', ...dials, flowDeg: fromDown(minus(nearestMeeting(bubbles[0], bubbles[1]), middle)) };
  }
  return dialsOf(first);
}

const dotOf = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const minus = (a: Vec3, b: Vec3) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]] as Vec3;

/** Where the lines of two bubbles' flows come nearest each other (midway between them). */
function nearestMeeting(a: BubbleEntity, b: BubbleEntity): Vec3 {
  const w = minus(a.centre, b.centre);
  const [u, v] = [a.direction, b.direction];
  const [uu, uv, vv, uw, vw] = [dotOf(u, u), dotOf(u, v), dotOf(v, v), dotOf(u, w), dotOf(v, w)];
  const det = uu * vv - uv * uv;
  const s = det > 1e-12 ? (uv * vw - vv * uw) / det : 0;
  const r = det > 1e-12 ? (uu * vw - uv * uw) / det : 0;
  return [0, 1, 2].map((i) => (a.centre[i] + s * u[i] + b.centre[i] + r * v[i]) / 2) as Vec3;
}

/**
 * The warp bubble entities of the dials, with the craft's belly at `craft`,
 * tilted and scaled: one bubble around the craft's middle, its flow tilted
 * from straight down towards the west; or Lazar's lobes under the belly in
 * the craft's frame, their flows tilted from the craft's down towards the
 * west (Omicron), or aimed at a focus below them that the flow dial tilts
 * the same way (Delta).
 */
function bubbleEntities(bubble: Bubble, craft: Vec3, tiltDeg: number, scale: number): (BubbleEntity & Record<string, unknown>)[] {
  const flow = rad(bubble.flowDeg);
  const dials = {
    kind: 'warp_bubble',
    radius: round(bubble.radius, 2),
    wall: round(bubble.wall, 3),
    speed: round(bubble.speed, 3),
    clock_rate: round(bubble.clockRate, 4),
  };
  const unit = (v: Vec3): Vec3 => {
    const n = Math.hypot(...v);
    return v.map((c) => round(c / n, 6)) as Vec3;
  };
  if (!bubble.lobes) {
    return [
      {
        ...dials,
        id: 'bubble',
        centre: craftMiddle(craft, tiltDeg, scale).map(tidy) as Vec3,
        direction: unit([-Math.sin(flow), 0, -Math.cos(flow)]),
        // A sphere is the scene's default, left out.
        ...(bubble.shape === 'heart' && { shape: 'heart' }),
      },
    ];
  }
  // The craft's frame: x east, y its tilted north, z its axis (hull tilt
  // about x, as craftMiddle).
  const t = rad(tiltDeg);
  const ey: Vec3 = [0, Math.cos(t), Math.sin(t)];
  const down: Vec3 = [0, Math.sin(t), -Math.cos(t)];
  // Down the axis, tilted towards the west.
  const aim: Vec3 = [-Math.sin(flow), Math.cos(flow) * down[1], Math.cos(flow) * down[2]];
  const depth = bubble.radius + scale * LOBE_LAYOUT.gap[bubble.lobes];
  const at = (across: Vec3, out: number, deeper: number): Vec3 =>
    [0, 1, 2].map((i) => craft[i] + out * across[i] + deeper * down[i]) as Vec3;
  if (bubble.lobes === 'omicron') {
    return [{ ...dials, id: 'omicron', centre: at([1, 0, 0], 0, depth).map(tidy) as Vec3, direction: unit(aim) }];
  }
  const centreOfThree = at([1, 0, 0], 0, depth);
  const focus = centreOfThree.map((c, i) => c + LOBE_LAYOUT.focus * aim[i]) as Vec3;
  return [0, 1, 2].map((k) => {
    // The first lobe towards the craft's north, the others 120° on.
    const a = Math.PI / 2 + (2 * Math.PI * k) / 3;
    const across: Vec3 = [Math.cos(a), Math.sin(a) * ey[1], Math.sin(a) * ey[2]];
    const centre = at(across, scale * LOBE_LAYOUT.ring, depth);
    return {
      ...dials,
      id: `delta-${k + 1}`,
      centre: centre.map(tidy) as Vec3,
      direction: unit(focus.map((f, i) => f - centre[i]) as Vec3),
    };
  });
}

/** The eleven numbers per bubble world.staticPoint takes (web::BUBBLE_FIELDS): the last its shape, 1 for the heart. */
function bubbleFields(bubbles: BubbleEntity[]): number[] {
  return bubbles.flatMap((b) => [
    ...b.centre,
    b.radius,
    b.wall,
    b.speed,
    ...b.direction,
    b.clock_rate,
    b.shape === 'heart' ? 1 : 0,
  ]);
}

/**
 * `position` moved out of the bubbles' flow past 0.9 of light's local
 * speed along the line away from the nearest bubble's centre, level when
 * `level` (a walker); undefined when it stays (or the renderer has not
 * loaded yet).
 */
function outOfFlow(position: Vec3, bubbles: BubbleEntity[], world: World, level: boolean): Vec3 | undefined {
  if (bubbles.length === 0 || !world.staticPoint) return undefined;
  const nearest = bubbles.reduce((a, b) =>
    Math.hypot(...a.centre.map((c, i) => position[i] - c)) <= Math.hypot(...b.centre.map((c, i) => position[i] - c)) ? a : b,
  );
  const away = position.map((p, i) => (level && i === 2 ? 0 : p - nearest.centre[i])) as Vec3;
  const length = Math.hypot(...away);
  // On the centre (or right above it, walking): out towards the south.
  const direction: Vec3 = length > 1e-9 ? (away.map((a) => a / length) as Vec3) : [0, -1, 0];
  const moved = world.staticPoint(bubbleFields(bubbles), position, direction);
  if (!moved || moved.every((m, i) => m === position[i])) return undefined;
  return moved;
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
    (e): e is { kind: string; tilt_deg?: number; scale?: number } =>
      typeof e === 'object' && e !== null && (e as { kind?: unknown }).kind === 'hull',
  );
  const tiltDeg = hull?.tilt_deg ?? 0;
  const scale = hull?.scale ?? 1;
  const middle = craftMiddle(craft, tiltDeg, scale);
  const toCraft = [0, 1, 2].map((i) => c.position[i] - middle[i]);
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
    hover: craft[2] - scale * tiltDrop(tiltDeg),
    tiltDeg,
    site: environment?.site === 'arizona' ? 'arizona' : 'papoose',
    doorsOpen: environment?.doors === 'open',
    corona: (hull as { corona?: unknown } | undefined)?.corona === true,
    bubble: dialsOfScene(bubblesOf(scene), tiltDeg),
  });
}

/** A coordinate rounded to millimetres (12 digits at most), so one camera is one scene. */
const tidy = (v: number) => round(v, 3);

/** The camera of `view` and whether it was moved out of a bubble's flow past 0.9 of light's speed. */
interface Placed {
  pose: CameraPose;
  outOfFlow: boolean;
}

/**
 * An orbiting camera at `position` out of the flow of `bubbles` past 0.9 of
 * light's speed, never under a metre above the ground where it is put and
 * then `clear` of the hull (a few times, as lifting it may put it back in
 * the flow); whether it moved out.
 */
function orbitOutOfFlow(
  position: Vec3,
  bubbles: BubbleEntity[],
  world: World,
  clear: (p: Vec3) => Vec3,
): { at: Vec3; moved: boolean } {
  const floored = (p: Vec3): Vec3 =>
    clear([p[0], p[1], Math.max(p[2], groundAt(world, p[0], p[1], 0) + 1)]);
  let at = position;
  let moved = false;
  for (let k = 0; k < 3; k++) {
    const out = outOfFlow(at, bubbles, world, false);
    if (!out) break;
    moved = true;
    at = floored(out);
  }
  return { at, moved };
}

/**
 * The camera of `view`, standing on `world`'s ground, out of a hull scaled
 * by `scale` and out of the flow of `bubbles` past 0.9 of light's speed.
 */
function place(view: GroundView, craft: Vec3, world: World, scale: number, bubbles: BubbleEntity[]): Placed {
  if (view.mode === 'orbit') {
    // Out of the hull at the camera's own height: an orbit far down, or
    // lifted onto the ground, may pass under a low craft.
    const clear = (p: Vec3): Vec3 => [...outsideHull(p[0], p[1], p[2], craft, view.tiltDeg, scale), p[2]];
    // The scene file's own camera (the poster's), until the reader moves.
    if (view.aim) {
      const { at, moved } = orbitOutOfFlow(clear([view.x, view.y, view.z].map(tidy) as Vec3), bubbles, world, clear);
      return { pose: { position: at.map(tidy) as Vec3, look_at: view.aim, up: [0, 0, 1] }, outOfFlow: moved };
    }
    const middle = craftMiddle(craft, view.tiltDeg, scale);
    const along = direction(view.azimuthDeg, view.elevationDeg);
    const position: Vec3 = [
      middle[0] + view.distance * along[0],
      middle[1] + view.distance * along[1],
      middle[2] + view.distance * along[2],
    ];
    // Never below the ground (the ground at the origin, z = 0, until the
    // renderer knows it), nor in the hull.
    position[2] = Math.max(position[2], groundAt(world, position[0], position[1], 0) + 1);
    const { at, moved } = orbitOutOfFlow(clear(position), bubbles, world, clear);
    return { pose: { position: at.map(tidy) as Vec3, look_at: middle.map(tidy) as Vec3, up: [0, 0, 1] }, outOfFlow: moved };
  }
  const eyeAt = (x: number, y: number) =>
    view.grounded ? groundAt(world, x, y, view.z - EYE_HEIGHT) + EYE_HEIGHT : view.z;
  // Kept out of the hull, then stood on the ground where it is put.
  let [x, y] = outsideHull(view.x, view.y, eyeAt(view.x, view.y), craft, view.tiltDeg, scale);
  let position: Vec3 = [x, y, eyeAt(x, y)];
  // Out of the flow along the ground, standing on it again where it is put
  // (a few times, as the ground's height there may move the eye back in).
  let wasMoved = false;
  for (let k = 0; k < 3; k++) {
    const moved = outOfFlow(position, bubbles, world, true);
    if (!moved) break;
    wasMoved = true;
    [x, y] = outsideHull(moved[0], moved[1], eyeAt(moved[0], moved[1]), craft, view.tiltDeg, scale);
    position = [x, y, eyeAt(x, y)];
  }
  const d = direction(view.headingDeg, view.pitchDeg);
  return {
    pose: {
      position: position.map(tidy) as Vec3,
      look_at: view.aim ?? (position.map((p, i) => tidy(p + 10 * d[i])) as Vec3),
      up: [0, 0, 1],
    },
    outOfFlow: wasMoved,
  };
}

/**
 * The craft `view` puts in the scene file `base`: the hull's position, its
 * belly's centre, which tilting lowers the rim below, so lifted by the
 * tilt's drop (its lowest point stays at the hover); the hull's scale and
 * its middle; and whether it stands where the file put it.
 */
function craftIn(base: SceneFile, view: GroundView): { craft: Vec3; scale: number; middle: Vec3; asFiled: boolean } {
  const craftBase = craftOf(base) ?? [0, 0, 3];
  const baseHull = base.entities.find((e) => (e as { kind?: unknown }).kind === 'hull') as
    | { scale?: number; tilt_deg?: number }
    | undefined;
  const scale = baseHull?.scale ?? 1;
  const craft: Vec3 = [craftBase[0], craftBase[1], tidy(view.hover + scale * tiltDrop(view.tiltDeg))];
  const asFiled = craft[2] === tidy(craftBase[2]) && round(view.tiltDeg, 2) === round(baseHull?.tilt_deg ?? 0, 2);
  return { craft, scale, middle: craftMiddle(craft, view.tiltDeg, scale), asFiled };
}

/** The scene file `base` seen with `view` on `world`'s ground: its entities and the camera's place. */
function compose(base: SceneFile, view: GroundView, world: World): { entities: unknown[]; placed: Placed } {
  const { craft, scale: hullScale, middle, asFiled } = craftIn(base, view);
  const sun = view.sun ?? sunAt(view.hour);
  const bubbles = view.bubble ? bubbleEntities(view.bubble, craft, view.tiltDeg, hullScale) : [];
  const kept = base.entities.filter((e) => (e as { kind?: unknown }).kind !== 'warp_bubble');
  const entities = [...kept.map((e) => {
    const entity = e as Record<string, unknown>;
    if (entity.kind === 'hull') {
      // The corona only when on: a hull without it keeps its revision id.
      const { corona: _, ...hull } = entity;
      return { ...hull, position: craft, tilt_deg: round(view.tiltDeg, 2), ...(view.corona && { corona: true }) };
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
  }), ...bubbles];
  // The scene file's camera looks at a fixed point: once the craft hovers
  // or tilts otherwise, an orbiting camera there looks at its middle.
  const orbit = view.mode === 'orbit' && view.aim && !asFiled ? { ...view, aim: middle.map(tidy) as Vec3 } : view;
  return { entities, placed: place(orbit, craft, world, hullScale, bubbles) };
}

/**
 * `view` with the craft moved (its hover or tilt): an orbiting camera stays
 * where it stands and turns to the craft's new middle, looking up or down
 * after it, from where the orbit goes on; a walker stays as they are. Past
 * the orbit's limits the camera moves after all: out to the nearest orbit
 * (ORBIT_RANGE) when the craft comes nearer than it, and down to the
 * highest elevation (ORBIT_ELEVATION_RANGE) when the craft sinks below it,
 * the limits that keep the camera out of the hull and its bubble's flow.
 */
export function moveCraft(
  view: GroundView,
  craft: Partial<Pick<GroundView, 'hover' | 'tiltDeg'>>,
  base: SceneFile,
  world: World,
): GroundView {
  const next = clampView({ ...view, ...craft });
  if (view.mode !== 'orbit') return next;
  const at = compose(base, view, world).placed.pose.position;
  const { middle } = craftIn(base, next);
  const offset = [0, 1, 2].map((i) => at[i] - middle[i]);
  const distance = Math.hypot(...offset);
  return clampView({
    ...next,
    aim: undefined,
    distance,
    azimuthDeg: deg(Math.atan2(offset[0], offset[1])),
    elevationDeg: deg(Math.asin(clamp(offset[2] / Math.max(distance, 1e-9), -1, 1))),
  });
}

/** The scene file `base` seen with `view` at `width`×`height` on `world`'s ground. */
export function sceneFor(
  base: SceneFile,
  view: GroundView,
  width: number,
  height: number,
  world: World,
): string {
  const { entities, placed } = compose(base, view, world);
  const scene: SceneFile = {
    ...base,
    entities,
    camera: {
      ...base.camera,
      ...placed.pose,
      vertical_fov_deg: view.fovDeg,
      width,
      height,
    },
  };
  return JSON.stringify(scene);
}

/**
 * Whether the scene `view` makes of `base` moved the camera out of the
 * bubble's flow past 0.9 of light's speed: the figure says so.
 */
export function movedOutOfFlow(base: SceneFile, view: GroundView, world: World): boolean {
  return compose(base, view, world).placed.outOfFlow;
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
