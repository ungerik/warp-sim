// The camera and scene model of the hole-to-wormhole page: a camera at rest
// where the circumference round the hole is 2π·20 m, one slider for the
// width a of the tunnel, and three ways to look: follow a pixel's light on
// the map, drop a beacon in, compare with the plain black hole.
//
//   follow, beacon   the hole left of the picture's middle, the map over the
//                    right half
//   compare          the hole in the middle, a still of the plain black hole
//                    over the part left of the divider
//
// Pure functions, unit tested in tests/unit/hole-to-wormhole.test.ts.

import { type Experiment, runExperiment } from './black-bounce';
import { mediaMatches } from './lattice';
import { clamp, rad, type Vec3 } from './math';
import { entityOf, type SceneFile } from './view';

/** What the figure explains with. */
export type Mode = 'follow' | 'beacon' | 'compare';

/** A place in the picture, as fractions of its width and height from the top left. */
export interface Place {
  x: number;
  y: number;
}

export interface BounceView {
  /** The tunnel's width a, in units of the mass m. */
  throat: number;
  mode: Mode;
  /** Vertical field of view, degrees. */
  fovDeg: number;
  /** The pixel whose light the map follows. */
  pick: Place | undefined;
  /** The river's time since the beacon was dropped, in units of m. */
  time: number;
  playing: boolean;
  /** How much of the picture shows the plain black hole. */
  divider: number;
  gridSky: boolean;
}

/** The widths the slider takes. */
export const THROAT_RANGE = [0, 4] as const;
/** The camera hovers where the circumference is 2π times this. */
export const CAMERA_RHO = 20;
/** The beacon is dropped where it is 2π times this. */
export const DROP_RHO = 9;
/** How far beside the camera's line to the centre it falls, in radians. */
export const LEAN = 0.24;
/** Units of m of the river's time in a second, if the experiment is over in time. */
export const PACE = 4;
/** No experiment plays for longer than this many seconds. */
const LONGEST_SHOW = 36;

/** The pace of an experiment that lasts `duration`: just above a = 2 m light and beacon hardly get on, and it is wound forward. */
export const paceOf = (duration: number) => Math.max(PACE, duration / LONGEST_SHOW);

/** The scene format has no throat of no width: this one looks the same (BLACK_BOUNCE_THROATS). */
export const LEAST_THROAT = 0.01;

export const START_FOV = 50;
export const BOUNCE_FOV_RANGE = [20, 70] as const;
/** Where the hole's centre is, from the picture's middle, in half widths. */
const ASIDE = -0.44;
/** The picture's width over its height, in the scene file and the stills. */
export const ASPECT = 16 / 9;

interface BounceEntity {
  kind: 'wormhole';
  shape?: string;
  throat_radius?: number;
  mass?: number;
  [key: string]: unknown;
}

/** `view` with everything in range. */
export function clampBounceView(view: BounceView): BounceView {
  const most = view.mode === 'compare' ? START_FOV : BOUNCE_FOV_RANGE[1];
  const throat = Number(clamp(view.throat, ...THROAT_RANGE).toFixed(2));
  return {
    ...view,
    throat,
    fovDeg: clamp(view.fovDeg, BOUNCE_FOV_RANGE[0], most),
    // Only the beacon has a time: the others need no experiment run for them.
    time: view.mode === 'beacon' ? clamp(view.time, 0, durationOf(throat)) : 0,
    divider: clamp(view.divider, 0, 1),
    // The plain black hole beside it is a still of the painted skies.
    gridSky: view.gridSky && view.mode !== 'compare',
    pick: view.pick && { x: clamp(view.pick.x, 0, 1), y: clamp(view.pick.y, 0, 1) },
  };
}

const runs = new Map<number, Experiment>();

/** The beacon's experiment for tunnel width `throat`; the last few are kept. */
export function experimentFor(throat: number): Experiment {
  let run = runs.get(throat);
  if (!run) {
    run = runExperiment(throat, DROP_RHO, CAMERA_RHO, LEAN);
    if (runs.size >= 8) runs.delete(runs.keys().next().value as number);
    runs.set(throat, run);
  }
  return run;
}

/** How long the experiment at tunnel width `throat` is shown, in the river's time. */
export const durationOf = (throat: number) => experimentFor(throat).duration;

/** The view the scene file opens with. */
export function viewOfBounceScene(scene: SceneFile): BounceView {
  const entity = entityOf<BounceEntity>(scene, 'wormhole');
  if (entity?.shape !== 'black_bounce' || !entity.mass || !entity.throat_radius) {
    throw new Error('the scene has no black bounce');
  }
  const throat = entity.throat_radius / entity.mass;
  return clampBounceView({
    throat: throat <= LEAST_THROAT ? 0 : throat,
    mode: 'follow',
    fovDeg: scene.camera.vertical_fov_deg,
    pick: undefined,
    time: 0,
    playing: false,
    divider: 0.5,
    gridSky: scene.sky?.pattern === 'numbered_grid',
  });
}

/** The angle the camera looks beside the hole's centre, in radians: 0 in the comparison. */
export function lookAside(view: Pick<BounceView, 'mode' | 'fovDeg'>): number {
  if (view.mode === 'compare') return 0;
  return Math.atan(-ASIDE * ASPECT * Math.tan(rad(view.fovDeg) / 2));
}

/**
 * Where a place in the picture looks: the angle between its light and the
 * line to the hole's centre, in radians, positive on the picture's right.
 */
export function angleAt(view: Pick<BounceView, 'mode' | 'fovDeg'>, place: Place): number {
  const half = Math.tan(rad(view.fovDeg) / 2);
  const right = (2 * place.x - 1) * half * ASPECT;
  const up = (1 - 2 * place.y) * half;
  const aside = lookAside(view);
  // Along the line to the centre, and to the right of it.
  const ahead = Math.cos(aside) - right * Math.sin(aside);
  const across = Math.sin(aside) + right * Math.cos(aside);
  return Math.atan2(Math.hypot(across, up), ahead) * (across < 0 ? -1 : 1);
}

/** Where the hole's centre is in the picture. */
export const centreOf = (view: Pick<BounceView, 'mode'>): Place => ({
  x: view.mode === 'compare' ? 0.5 : 0.5 + 0.5 * ASIDE,
  y: 0.5,
});

const tidy = (v: number) => (Math.abs(v) < 1e-12 ? 0 : Number(v.toPrecision(12)));

/** The coordinate |x⃗| = a + |l| of the scene where the circumference is 2πρ. */
const radiusOf = (rho: number, a: number) => a + Math.sqrt(rho * rho - a * a);

/**
 * The angle in the scene's coordinates of a look `aside` of the centre. The
 * renderer's camera measures as a clock at rest there does: lengths along the
 * line to the centre are 1/√f of the coordinate's, those across it ρ/(a + |l|).
 */
const inCoordinates = (aside: number, a: number) =>
  Math.atan((Math.tan(aside) * radiusOf(CAMERA_RHO, a)) / CAMERA_RHO / Math.sqrt(1 - 2 / CAMERA_RHO));

/** The scene file `base` with the hole, the beacon and the camera of `view`. */
export function bounceSceneFor(base: SceneFile, view: BounceView, width: number, height: number): string {
  const a = Math.max(view.throat, LEAST_THROAT);
  const entity = entityOf<BounceEntity>(base, 'wormhole');
  const { beacon: _, ...rest } = { ...entity };
  const next: Record<string, unknown> = { ...rest, throat_radius: a, mass: 1 };
  if (view.mode === 'beacon') {
    const time = view.time - experimentFor(view.throat).clock;
    if (time >= 0) {
      const from = radiusOf(DROP_RHO, a);
      next.beacon = { from: [tidy(from * Math.cos(LEAN)), tidy(from * Math.sin(LEAN)), 0], time: tidy(time) };
    }
  }
  const x = radiusOf(CAMERA_RHO, a);
  const aside = inCoordinates(lookAside(view), a);
  return JSON.stringify({
    ...base,
    entities: [next],
    camera: {
      ...base.camera,
      position: [tidy(x), 0, 0] as Vec3,
      look_at: [tidy(x - 10 * Math.cos(aside)), tidy(10 * Math.sin(aside)), 0] as Vec3,
      vertical_fov_deg: tidy(view.fovDeg),
      width,
      height,
    },
    sky: { ...base.sky, pattern: view.gridSky ? 'numbered_grid' : 'stars' },
  });
}

/** `view` with tunnel width `throat`; a beacon that is out is dropped again. */
export function withThroat(view: BounceView, throat: number): BounceView {
  const next = clampBounceView({ ...view, throat, time: 0 });
  return next.throat === view.throat ? view : view.mode === 'beacon' ? dropBeacon(next) : next;
}

/** Whether the reader asked for less motion. */
const calm = () => mediaMatches('(prefers-reduced-motion: reduce)');

/** The beacon let go now; for a reader who asked for less motion, on its way and standing still. */
export function dropBeacon(view: BounceView): BounceView {
  const next = { ...view, mode: 'beacon' as const, pick: undefined };
  return clampBounceView(calm() ? { ...next, time: 24, playing: false } : { ...next, time: 0, playing: true });
}

/** `view` in another mode, as magnified as it is; into and out of the comparison, which frames the hole anew, it starts afresh. */
export function withMode(view: BounceView, mode: Mode): BounceView {
  const reframed = (view.mode === 'compare') !== (mode === 'compare');
  const next = { ...view, fovDeg: reframed ? START_FOV : view.fovDeg };
  if (mode === 'beacon') return dropBeacon(next);
  return clampBounceView({ ...next, mode, playing: false, pick: undefined });
}

/** Playback: `seconds` later; stops at the end. */
export function advance(view: BounceView, seconds: number): BounceView {
  if (!view.playing) return view;
  const end = durationOf(view.throat);
  const time = Math.min(view.time + paceOf(end) * clamp(seconds, 0, 0.1), end);
  return { ...view, time, playing: time < end };
}

/** Play and pause; at the end, drop another one. */
export function toggleBeacon(view: BounceView): BounceView {
  if (view.mode !== 'beacon') return view;
  if (!view.playing && view.time >= durationOf(view.throat)) return { ...view, time: 0, playing: true };
  return { ...view, playing: !view.playing };
}

/**
 * A drag by (dx, dy), as fractions of the picture: moves the divider, the
 * pixel whose light is followed, or the experiment's time.
 */
export function moveBy(view: BounceView, dx: number, dy: number): BounceView {
  if (view.mode === 'compare') return clampBounceView({ ...view, divider: view.divider + dx });
  if (view.mode === 'beacon') return clampBounceView({ ...view, time: view.time + 60 * dx, playing: false });
  const from = view.pick ?? centreOf(view);
  return clampBounceView({ ...view, pick: { x: from.x + dx, y: from.y + dy } });
}
