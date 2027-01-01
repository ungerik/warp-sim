// The flight through a wormhole (wormhole.html, showcase Demo 5): the camera
// on the axis through the throat, as a view the controls change and a scene
// file the renderer takes. Pure functions, so every control is unit tested
// (tests/unit/wormhole.test.ts).
//
//   position  l, the distance from the throat along the flight, in throat
//             radii ρ: + on the near side, where the flight starts, − on the
//             far side
//
//      near side            throat            far side
//   (ρ + l, 0, 0)  ──►  (±ρ, 0, 0)  ──►  (−(ρ + |l|), 0, 0)
//    l = +7                 l = 0                 l = −7 …
//
// The far side is the reader's choice (DESTINATIONS): a sky, or a body to
// arrive at. Towards a body the flight goes on, and the camera turns to it.
//
// Each side has its own copy of the scene's coordinates (scene::Wormhole),
// the far one mirrored so the flight runs on along −x and nothing turns or
// jumps at the throat. The spacetime is static and so is every picture: each
// frame is what a camera at rest at that point sees.

import { mediaMatches } from './lattice';
import { clamp, rad, type Vec3 } from './math';
import { entityOf, type SceneFile } from './view';

export type WormholeShape = 'interstellar' | 'ellis';

/** What waits on the far side (scene::WormholeDestination). */
export type Destination = 'gas_giant' | 'deep_sky' | 'nebula' | 'black_hole';

export interface WormholeView {
  /** Distance from the throat in throat radii, + before it, − past it. */
  position: number;
  /** Where the camera looks, turned right from the direction of flight, degrees. */
  yawDeg: number;
  /** Where the camera looks, raised above the direction of flight, degrees. */
  pitchDeg: number;
  /** Vertical field of view, degrees. */
  fovDeg: number;
  shape: WormholeShape;
  /** Length 2a of the tunnel of constant radius, in throat radii. */
  tunnelLength: number;
  /**
   * Lensing width W: how much wider than the throat the mouth is where it
   * leans at 45° on the map, in throat radii.
   */
  lensingWidth: number;
  destination: Destination;
  /** The camera turns round to the mouth once it is through. */
  lookBack: boolean;
  /** The numbered grids of the validation figures instead of the painted skies. */
  gridSky: boolean;
  playing: boolean;
}

interface WormholeEntity {
  kind: 'wormhole';
  shape?: WormholeShape;
  throat_radius?: number;
  tunnel_length?: number;
  lensing_width?: number;
  camera_side?: 'near' | 'far';
  destination?: Destination;
  [key: string]: unknown;
}

/** The body a flight arrives at (metric::destination), lengths in throat radii. */
export interface Body {
  /** What the page calls it. */
  name: string;
  /** Its centre in the far side's flat coordinates. */
  at: Vec3;
  /** Its radius, or a black hole's mass: the unit distances to it are told in. */
  size: number;
  unit: string;
  /** Where the flight ends, and how far past the throat the reader may go. */
  arrival: number;
  limit: number;
  /** Seconds from the throat to there. */
  sec: number;
  /** The flight ends with this many seconds of turning round to look back at the mouth. */
  turnSec?: number;
  /** What the reader sees where the flight ends. */
  arrivalText: string;
}

/** Destinations to choose from. */
export const DESTINATIONS: readonly { id: Destination; name: string; description: string; body?: Body }[] = [
  {
    id: 'gas_giant',
    name: 'Gas giant',
    description: 'A banded giant of Jupiter’s kind, but not Jupiter: a turquoise storm, a ring, and a moon that drops its shadow on the clouds. The wormhole opens close above the ring; past the storm, the flight turns to look back at it.',
    body: {
      name: 'gas giant',
      at: [0.6, 17.2, 1.5],
      size: 13,
      unit: 'radii',
      arrival: 5.5,
      limit: 11,
      sec: 21,
      turnSec: 9,
      arrivalText: 'Where the flight ends: close above the gas giant’s ring, looking back at the wormhole you came through.',
    },
  },
  {
    id: 'deep_sky',
    name: 'Calm sky',
    description: 'A dark sky full of stars with two faint nebulae, closer to what an eye would see out there.',
  },
  {
    id: 'nebula',
    name: 'Nebula',
    description: 'Clouds of thin glowing gas with lanes of dust, and a spiral galaxy ahead.',
  },
  {
    id: 'black_hole',
    name: 'Black hole',
    description: 'A spinning black hole with its glowing disk as physics has it: the side turning towards you is brighter than the side turning away. Every ray that reaches it is traced on through its curved space.',
    body: {
      name: 'black hole',
      at: [-62, 0, -5],
      size: 1,
      unit: 'M',
      arrival: 36,
      limit: 56,
      sec: 18,
      arrivalText: 'Where the flight ends: the black hole, 36 throat radii past the wormhole.',
    },
  },
];

export const bodyOf = ({ destination }: Pick<WormholeView, 'destination'>): Body | undefined =>
  DESTINATIONS.find((d) => d.id === destination)?.body;

/** The flight starts this far before the throat, and ends as far past it under an empty sky. */
export const FLIGHT_REACH = 7;
/** Seconds from the start to the throat, and on from there to the end. */
const NEAR_SEC = 13;
const FAR_SEC = 13;
/** How far out the reader may fly on their own. */
export const MAX_REACH = 20;
/** How much slower the flight is at the throat than at its ends (sinh). */
const SLOW = 3;

export const WORMHOLE_FOV_RANGE = [30, 120] as const;
export const TUNNEL_RANGE = [0, 6] as const;
export const WIDTH_RANGE = [0.01, 2] as const;
const MAX_PITCH_DEG = 80;

/** M in lensing widths: W = 1.42953 M (James et al. 2015, eq. 7; metric::LENSING_WIDTH_OVER_M). */
const WIDTH_OVER_M = 1.42953;

/** Wraps an angle into [−180, 180). */
const wrap = (deg: number) => ((((deg + 180) % 360) + 360) % 360) - 180;

type Going = Pick<WormholeView, 'destination'>;

/** How far past the throat the flight ends. */
export const farReach = (view: Going): number => bodyOf(view)?.arrival ?? FLIGHT_REACH;

/** Whether the flight ends with a turn back to the mouth. */
const turns = (view: Going) => bodyOf(view)?.turnSec !== undefined;

const farSec = (view: Going) => bodyOf(view)?.sec ?? FAR_SEC;

/** The flight's duration, in seconds. */
export const flightSec = (view: Going): number => NEAR_SEC + farSec(view);

/**
 * The slowness of the far half with which the flight passes the throat at
 * the speed of the near half: reach · s / sinh(s) / time, times how steeply
 * `eased` sets out (π/2, or 3 if it settles), is the same on both.
 */
function farSlow(view: Going): number {
  const pace = (FLIGHT_REACH * SLOW) / Math.sinh(SLOW) / NEAR_SEC;
  const wanted = (((pace * farSec(view)) / farReach(view)) * (Math.PI / 2)) / (turns(view) ? 3 : Math.PI / 2);
  let [low, high] = [0.1, 20];
  for (let i = 0; i < 60; i += 1) {
    const mid = (low + high) / 2;
    if (mid / Math.sinh(mid) > wanted) low = mid;
    else high = mid;
  }
  return high;
}

/**
 * One half of the flight: from 0 at the throat to 1 at its end, `s` of the
 * time in. One that `settles` is all but there well before its time is up,
 * and drifts on slowly while the camera turns round.
 */
const eased = (s: number, slow: number, settles = false) =>
  Math.sinh(slow * (settles ? 1 - (1 - s) ** 3 : Math.sin((Math.PI / 2) * s))) / Math.sinh(slow);
function uneased(share: number, slow: number, settles = false): number {
  const way = clamp(Math.asinh(share * Math.sinh(slow)) / slow, 0, 1);
  return settles ? 1 - Math.cbrt(1 - way) : (2 / Math.PI) * Math.asin(way);
}

/**
 * Where the flight is after `sec` seconds: at rest at both ends, slowest
 * near the throat, where the most happens. Not rounded: the first steps from
 * rest are smaller than any digit worth showing.
 */
export function positionAt(sec: number, view: Going): number {
  const t = clamp(sec, 0, flightSec(view)) - NEAR_SEC;
  // Adding 0 keeps the throat itself from being −0.
  if (t <= 0) return FLIGHT_REACH * eased(-t / NEAR_SEC, SLOW) + 0;
  return -farReach(view) * eased(t / farSec(view), farSlow(view), turns(view));
}

/** When the flight is at `position`: the inverse of `positionAt`. */
export function timeAt(position: number, view: Going): number {
  if (position >= 0) return NEAR_SEC * (1 - uneased(Math.min(position / FLIGHT_REACH, 1), SLOW));
  return NEAR_SEC + farSec(view) * uneased(Math.min(-position / farReach(view), 1), farSlow(view), turns(view));
}

/** Plays `dtSec` seconds of the flight; it stops where it ends. */
export function advanceFlight(view: WormholeView, dtSec: number): WormholeView {
  if (!view.playing) return view;
  // A tab in the background comes back where it left, not at the end.
  const dt = clamp(dtSec, 0, 0.1);
  // From farther out than the flight starts, it first comes in to there.
  if (view.position > FLIGHT_REACH) {
    return { ...view, position: Math.max(FLIGHT_REACH, view.position * Math.exp(-0.5 * dt)) };
  }
  const sec = timeAt(view.position, view) + dt;
  if (sec >= flightSec(view)) return { ...view, position: -farReach(view), playing: false };
  return { ...view, position: positionAt(sec, view) };
}

/** Play or pause; at the flight's end, play starts it over. */
export function togglePlay(view: WormholeView): WormholeView {
  if (view.playing) return { ...view, playing: false };
  if (view.position <= -farReach(view)) return fromTheStart(view);
  return { ...view, playing: true };
}

/** Plays the whole flight, looking ahead. */
export const fromTheStart = (view: WormholeView): WormholeView => ({
  ...view,
  position: FLIGHT_REACH,
  yawDeg: 0,
  pitchDeg: 0,
  lookBack: !bodyOf(view),
  playing: true,
});

/**
 * Another destination. The camera looks at what it arrives at, and round to
 * the mouth where there is only a sky. A flight, on its way or at its end, that
 * has gone farther out than the one there does is at that one's end; a camera
 * taken there by hand stays.
 */
export const flyTo = (view: WormholeView, destination: Destination): WormholeView => {
  const flown = view.playing || view.position === -farReach(view);
  const arrived = flown && view.position < -farReach({ destination });
  return clampWormholeView({
    ...view,
    destination,
    lookBack: !bodyOf({ destination }),
    ...(arrived && { position: -farReach({ destination }), playing: false }),
  });
};

export function clampWormholeView(view: WormholeView, preservePosition = false): WormholeView {
  const inRange = (v: number, range: readonly [number, number], digits: number) =>
    Number(clamp(Number.isFinite(v) ? v : range[0], range[0], range[1]).toFixed(digits));
  return {
    ...view,
    position: preservePosition && Number.isFinite(view.position)
      ? clamp(view.position, -(bodyOf(view)?.limit ?? MAX_REACH), MAX_REACH)
      : inRange(view.position, [-(bodyOf(view)?.limit ?? MAX_REACH), MAX_REACH], 4) + 0,
    yawDeg: wrap(view.yawDeg),
    pitchDeg: clamp(view.pitchDeg, -MAX_PITCH_DEG, MAX_PITCH_DEG),
    fovDeg: Math.round(clamp(view.fovDeg, WORMHOLE_FOV_RANGE[0], WORMHOLE_FOV_RANGE[1])),
    tunnelLength: inRange(view.tunnelLength, TUNNEL_RANGE, 2),
    lensingWidth: inRange(view.lensingWidth, WIDTH_RANGE, 2),
  };
}

/** Turns where the camera looks by the given angles. */
export const lookAround = (view: WormholeView, dYawDeg: number, dPitchDeg: number): WormholeView =>
  clampWormholeView({ ...view, yawDeg: view.yawDeg + dYawDeg, pitchDeg: view.pitchDeg + dPitchDeg });

/**
 * Flies on along the axis (`factor` below 1) or back: in proportion to the
 * distance from the throat far from it, or from the body ahead if that is
 * nearer, and at a steady pace through the throat.
 */
export function flyOn(view: WormholeView, factor: number): WormholeView {
  const scale = Math.min(Math.abs(view.position), bodyDistance(view) ?? Infinity);
  return clampWormholeView({
    ...view,
    position: view.position + Math.log(factor) * (0.5 + scale),
    playing: false,
  });
}

/** The camera's place in the far side's flat coordinates (metric::Wormhole::flat_place). */
const flatPlace = (view: WormholeView): Vec3 => [-sphereRadius(view, view.position), 0, 0];

/** From the camera to the body on the far side, or nothing on the near side and under a sky. */
function toBody(view: WormholeView): Vec3 | undefined {
  const body = bodyOf(view);
  if (!body || view.position >= 0) return undefined;
  const from = flatPlace(view);
  return [body.at[0] - from[0], body.at[1] - from[1], body.at[2] - from[2]];
}

/** How far the camera is from that body's centre, in throat radii. */
export function bodyDistance(view: WormholeView): number | undefined {
  const way = toBody(view);
  return way && Math.hypot(...way);
}

/** Where past the throat the camera starts and ends its turn to the body ahead, or beside the mouth. */
const AIM = { ahead: [-0.3, -6], beside: [-0.8, -4.5] } as const;

/** How much of its last turn, from the body back to the mouth, the flight has made. */
function turnedRound(view: WormholeView): number {
  const seconds = bodyOf(view)?.turnSec;
  if (!seconds) return 0;
  const s = clamp(1 - (flightSec(view) - timeAt(view.position, view)) / seconds, 0, 1);
  return s * s * (3 - 2 * s);
}

/**
 * The camera's own turn, degrees right and up: to the body it arrives at and,
 * where the flight ends so, on round to the mouth.
 */
export function aimDeg(view: WormholeView): { yaw: number; pitch: number } {
  const way = toBody(view);
  if (!way || view.lookBack) return { yaw: 0, pitch: 0 };
  const [from, to] = turns(view) ? AIM.beside : AIM.ahead;
  const s = clamp((view.position - from) / (to - from), 0, 1);
  const turn = (s * s * (3 - 2 * s) * 180) / Math.PI;
  const yaw = turn * Math.atan2(way[1], -way[0]);
  const back = turnedRound(view);
  return {
    // On the way it already turns, past the body and on to the mouth.
    yaw: yaw + back * ((yaw < 0 ? -180 : 180) - yaw),
    pitch: (1 - back) * turn * Math.asin(way[2] / Math.hypot(...way)),
  };
}

/** Where past the throat the camera starts and ends its turn back to the mouth. */
const TURN = [-0.8, -2.6] as const;

/** How far the camera has turned back to the mouth by itself, degrees. */
export function turnedBackDeg(view: WormholeView): number {
  if (!view.lookBack) return 0;
  const s = clamp((view.position - TURN[0]) / (TURN[1] - TURN[0]), 0, 1);
  return 180 * s * s * (3 - 2 * s);
}

/** The camera's coordinates in throat radii, on the side `view.position` is on. */
export function poseOfWormhole(view: WormholeView): { position: Vec3; look_at: Vec3; side: 'near' | 'far' } {
  // Rounded here, so a flight that has all but stopped makes no new pictures.
  const l = Number(view.position.toFixed(5));
  const far = l < 0;
  const x = (far ? -1 : 1) * (1 + Math.abs(l));
  const aim = aimDeg(view);
  const yaw = rad(view.yawDeg + turnedBackDeg(view) + aim.yaw);
  const pitch = rad(clamp(view.pitchDeg + aim.pitch, -MAX_PITCH_DEG, MAX_PITCH_DEG));
  // Along the flight is −x, right of it +y, up +z.
  const forward: Vec3 = [-Math.cos(yaw) * Math.cos(pitch), Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch)];
  return { position: [x, 0, 0], look_at: [x + forward[0], forward[1], forward[2]], side: far ? 'far' : 'near' };
}

export function wormholeOf(scene: SceneFile): WormholeEntity {
  const wormhole = entityOf<WormholeEntity>(scene, 'wormhole');
  if (!wormhole) throw new Error('the scene has no wormhole');
  return wormhole;
}

/** The view a scene file opens with: its camera on the axis, looking along the flight. */
export function viewOfWormholeScene(scene: SceneFile): WormholeView {
  const w = wormholeOf(scene);
  const rho = w.throat_radius ?? 1;
  const c = scene.camera;
  const distance = Math.hypot(...c.position) / rho - 1;
  if (!Number.isFinite(distance) || !Number.isFinite(c.look_at[0]) || !Number.isFinite(c.vertical_fov_deg)) {
    throw new Error('the camera has no position or look_at to steer from');
  }
  const destination = DESTINATIONS.find((d) => d.id === w.destination)?.id ?? 'deep_sky';
  return clampWormholeView({
    position: w.camera_side === 'far' ? -distance : distance,
    yawDeg: 0,
    pitchDeg: 0,
    fovDeg: c.vertical_fov_deg,
    shape: w.shape === 'ellis' ? 'ellis' : 'interstellar',
    tunnelLength: (w.tunnel_length ?? 0.02 * rho) / rho,
    lensingWidth: (w.lensing_width ?? 0.2 * rho) / rho,
    destination,
    lookBack: !bodyOf({ destination }),
    gridSky: scene.sky?.pattern !== 'stars',
    playing: !mediaMatches('(prefers-reduced-motion: reduce)'),
  });
}

/** Twelve digits, so rounding noise makes no new revision. */
const digits = (v: number) => Number(v.toPrecision(12)) + 0;

/** The scene file `base` seen with `view` at `width`×`height`. */
export function wormholeSceneFor(base: SceneFile, view: WormholeView, width: number, height: number): string {
  const { throat_radius: rho = 1, id } = wormholeOf(base);
  const pose = poseOfWormhole(view);
  const scaled = (v: Vec3) => v.map((c) => digits(c * rho));
  return JSON.stringify({
    ...base,
    entities: [
      {
        kind: 'wormhole',
        id,
        shape: view.shape,
        throat_radius: rho,
        ...(view.shape === 'interstellar' && {
          tunnel_length: digits(view.tunnelLength * rho),
          lensing_width: digits(view.lensingWidth * rho),
        }),
        camera_side: pose.side,
        destination: view.destination,
      },
    ],
    camera: {
      ...base.camera,
      position: scaled(pose.position),
      look_at: scaled(pose.look_at),
      up: [0, 0, 1],
      vertical_fov_deg: view.fovDeg,
      width,
      height,
    },
    sky: { ...base.sky, pattern: view.gridSky ? 'numbered_grid' : 'stars' },
  });
}

type Shape = Pick<WormholeView, 'shape' | 'tunnelLength' | 'lensingWidth'>;

/**
 * r(l), the radius of the sphere around the wormhole at distance l from the
 * throat, in throat radii: `metric::Wormhole::circumference_radius`.
 */
export function sphereRadius({ shape, tunnelLength, lensingWidth }: Shape, position: number): number {
  if (shape === 'ellis') return Math.hypot(1, position);
  const m = lensingWidth / WIDTH_OVER_M;
  const x = Math.max((2 * (Math.abs(position) - tunnelLength / 2)) / (Math.PI * m), 0);
  return 1 + m * (x * Math.atan(x) - 0.5 * Math.log1p(x * x));
}

/**
 * The share of the camera's whole sky that shows the other side: the light
 * whose impact parameter is below the throat's radius, a cone of half angle
 * asin(ρ/r) about the throat, and half the sky from the throat itself.
 */
export function mouthShare(view: Shape & { position: number }): number {
  const sine = Math.min(1 / sphereRadius(view, view.position), 1);
  return (1 - Math.sqrt(1 - sine * sine)) / 2;
}

/** A point of the wormhole's profile: the plane's flat width z, and r. */
export interface ProfilePoint {
  l: number;
  z: number;
  r: number;
}

/**
 * The wormhole's embedding diagram, from l = −reach to +reach in `steps`
 * steps a side: the curve that, turned about the z axis, is a surface in flat
 * space with the distances of the wormhole's equator. Along it dl² = dz² +
 * dr², so its length is the true distance (Morris & Thorne 1988, §III.C,
 * doi:10.1119/1.15620).
 */
export function embeddingProfile(shape: Shape, reach: number, steps: number): ProfilePoint[] {
  const half: ProfilePoint[] = [{ l: 0, z: 0, r: 1 }];
  for (let i = 1; i <= steps; i += 1) {
    const before = half[i - 1];
    const l = (reach * i) / steps;
    const r = sphereRadius(shape, l);
    const dl = l - before.l;
    const dr = r - before.r;
    half.push({ l, z: before.z + Math.sqrt(Math.max(dl * dl - dr * dr, 0)), r });
  }
  // −l is drawn on the right: the flight goes from left to right.
  return [
    ...half.slice(1).reverse().map((p) => ({ ...p, z: -p.z })),
    ...half.map((p) => ({ l: p.l === 0 ? 0 : -p.l, z: p.z, r: p.r })),
  ];
}

/** The point of the profile at distance l from the throat, or its end if it stops before. */
export function profileAt(points: readonly ProfilePoint[], l: number): ProfilePoint {
  const next = points.findIndex((p) => p.l <= l);
  if (next === 0) return points[0];
  if (next < 0) return points[points.length - 1];
  const [a, b] = [points[next - 1], points[next]];
  const t = (a.l - l) / (a.l - b.l);
  return { l, z: a.z + t * (b.z - a.z), r: a.r + t * (b.r - a.r) };
}

/** How far along the profile a dragged dot looks for a point nearer to the pointer, in throat radii. */
const DRAG_STRIDE = 1;

/**
 * Where a dot at `from` on the profile ends up when it is dragged towards
 * (r, z): it slides along the curve for as long as that brings it nearer. So it
 * comes to the other universe only by way of the throat, not across the gap
 * between the two sheets when the pointer is nearer to the other one.
 */
export function slideAlong(points: readonly ProfilePoint[], from: number, r: number, z: number): number {
  let l = profileAt(points, from).l;
  let nearest = Infinity;
  for (;;) {
    const centre = l;
    let nearer = false;
    for (let i = 1; i < points.length; i += 1) {
      const [a, b] = [points[i - 1], points[i]];
      if (b.l > centre + DRAG_STRIDE || a.l < centre - DRAG_STRIDE) continue;
      const [dr, dz] = [b.r - a.r, b.z - a.z];
      const t = clamp(((r - a.r) * dr + (z - a.z) * dz) / (dr * dr + dz * dz), 0, 1);
      const away = Math.hypot(a.r + t * dr - r, a.z + t * dz - z);
      if (away < nearest - 1e-9) {
        nearest = away;
        l = a.l + t * (b.l - a.l);
        nearer = true;
      }
    }
    if (!nearer) return l;
  }
}

/** Wormholes to choose from. */
export const SHAPES: readonly { name: string; description: string; shape: Shape }[] = [
  {
    name: 'Short tunnel',
    description: 'A tunnel of 0.02 throat radii whose mouths open over 0.2: wide enough to see how it bends the stars around it.',
    shape: { shape: 'interstellar', tunnelLength: 0.02, lensingWidth: 0.2 },
  },
  {
    name: 'As in Interstellar',
    description: 'The film’s own: a tunnel of 0.01 throat radii and mouths that open over 0.05, so the bent stars stay in a thin ring.',
    shape: { shape: 'interstellar', tunnelLength: 0.01, lensingWidth: 0.05 },
  },
  {
    name: 'Long tunnel',
    description: 'Four throat radii long: light that winds along its wall shows the far sky again and again, in rings.',
    shape: { shape: 'interstellar', tunnelLength: 4, lensingWidth: 0.2 },
  },
  {
    name: 'Ellis',
    description: 'The Ellis wormhole of 1973, the simplest: r = √(ρ² + l²), with no tunnel and one length, the throat’s radius ρ.',
    shape: { shape: 'ellis', tunnelLength: 0.02, lensingWidth: 0.2 },
  },
];

/** Whether `view` flies through the wormhole `shape`. */
export const hasShape = (view: Shape, shape: Shape): boolean =>
  view.shape === shape.shape &&
  (view.shape === 'ellis' || (view.tunnelLength === shape.tunnelLength && view.lensingWidth === shape.lensingWidth));

type Stop = Pick<WormholeView, 'position' | 'yawDeg' | 'pitchDeg' | 'fovDeg' | 'lookBack'>;

/** Views along the flight to `going`; the first is the one the figure opens with. */
export function wormholeStops(
  start: WormholeView,
  going: Going = start,
): { name: string; description: string; stop: Stop }[] {
  const { position, yawDeg, pitchDeg, fovDeg } = start;
  const body = bodyOf(going);
  const lookBack = !body;
  const arrivals = body
    ? [
        {
          name: 'Arrival',
          description: body.arrivalText,
          stop: { position: -body.arrival, yawDeg: 0, pitchDeg: 0, fovDeg: 75, lookBack },
        },
      ]
    : [];
  return [
    {
      name: 'Approach',
      description: 'Four throat radii before the throat: the ball is the way in, and the other universe’s whole sky is in it.',
      stop: { position, yawDeg, pitchDeg, fovDeg, lookBack },
    },
    {
      name: 'At the mouth',
      description: 'The mouth opens around you: its edge is where light circles the throat.',
      stop: { position: 0.9, yawDeg: 0, pitchDeg: 0, fovDeg: 75, lookBack },
    },
    {
      name: 'In the throat',
      description: 'The middle, looking sideways: one half of your sky is one universe, the other half the other.',
      stop: { position: 0, yawDeg: 90, pitchDeg: 0, fovDeg: 90, lookBack },
    },
    {
      name: 'The other sky',
      description: 'Just through, looking ahead: no wall, no tunnel left, only another universe.',
      stop: { position: -0.7, yawDeg: 0, pitchDeg: 0, fovDeg: 75, lookBack },
    },
    ...arrivals,
    {
      name: 'Look back home',
      description: 'From the far side the mouth holds the sky you came from: the blue planet that was behind you when you set out, and the gas giant.',
      stop: { position: -2.6, yawDeg: 0, pitchDeg: 0, fovDeg: 50, lookBack: true },
    },
  ];
}
