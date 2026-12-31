// Looking at light rays from the side: the lines of the pixels the reader
// clicked, and the camera that turns around what the last one came from: the
// surface it met, the glowing disk it crossed, or its bend when it came from
// the sky. Pure functions (tests/unit/ray-view.test.ts); OrbitView.tsx has the
// pointer and the state, RayLines.tsx the drawing.
//
// The camera is the scene file's own, moved as a rigid frame: turning it
// around a point keeps that point where it is in the picture, so the view
// never jumps when the reader starts to drag, in any scene and with any
// camera model. The renderer then traces the scene from there, as from any
// other camera.
//
// The lines are drawn over the picture by their coordinates, as if their own
// light came to the camera straight. Where space is curved the picture's
// light does not, so near a hole a line and the picture around it part.

import { ENDINGS } from './debug';
import { iscoRadius } from './disk';
import { add, clamp, cross, dot, rad, type Vec3 } from './math';
import { entitiesOf, entityOf, type SceneFile } from './view';
import { bodyOf, sphereRadius } from './wormhole';

/** A recorded ray (`web::ray_line_json`). */
export interface RayLine {
  /** From the camera to the ray's end, in scene units. */
  points: Vec3[];
  /** The points, by index, at which its steps start and end. */
  steps: number[];
  /** How many steps it took in all: more than are drawn where it went through a wormhole. */
  taken: number;
  /** Its termination class. */
  ending: number;
  /**
   * The point to turn around, by index; null for a ray that ran all but
   * straight into the sky, or where that point is the camera's own.
   */
  focus: number | null;
}

/** Where a camera stands and how it is turned: unit vectors at right angles. */
export interface Frame {
  position: Vec3;
  forward: Vec3;
  up: Vec3;
}

const length = (a: Vec3) => Math.hypot(...a);
const unit = (a: Vec3): Vec3 => add([0, 0, 0], a, 1 / length(a));
export const rightOf = (frame: Frame): Vec3 => cross(frame.forward, frame.up);

/** The frame of a scene's camera. */
export function frameOf(camera: SceneFile['camera']): Frame {
  const forward = unit(add(camera.look_at, camera.position, -1));
  return {
    position: camera.position,
    forward,
    up: unit(add(camera.up, forward, -dot(camera.up, forward))),
  };
}

/** `scene` with its camera at `frame`, everything else of it kept. */
export function withFrame(sceneJson: string, frame: Frame): string {
  const scene = JSON.parse(sceneJson) as SceneFile;
  const reach = length(add(scene.camera.look_at, scene.camera.position, -1));
  Object.assign(scene.camera, {
    position: frame.position,
    look_at: add(frame.position, frame.forward, reach),
    up: frame.up,
  });
  return JSON.stringify(scene);
}

/** `v` turned by `angle` radians around the unit vector `axis` (Rodrigues). */
function turned(v: Vec3, axis: Vec3, angle: number): Vec3 {
  const [c, s] = [Math.cos(angle), Math.sin(angle)];
  return add(add(add([0, 0, 0], v, c), cross(axis, v), s), axis, dot(axis, v) * (1 - c));
}

/** How near to straight above or below the point the camera turns, in radians. */
const POLE = rad(3);

/**
 * `frame` moved around `pivot` by the given angles, degrees: around the
 * vertical (z), and over it, stopping short of straight above and below.
 */
export function turnAround(frame: Frame, pivot: Vec3, aroundDeg: number, overDeg: number): Frame {
  const offset = add(frame.position, pivot, -1);
  if (length(offset) === 0) return frame;
  const elevation = Math.asin(clamp(offset[2] / length(offset), -1, 1));
  const limit = Math.PI / 2 - POLE;
  // From beyond the limit (a camera that looked straight down) only back.
  const over = clamp(
    elevation + rad(overDeg),
    Math.min(-limit, elevation),
    Math.max(limit, elevation),
  ) - elevation;
  // The level axis that lifts the camera over the point.
  const level = Math.hypot(offset[0], offset[1]);
  const axis: Vec3 =
    level > 1e-9 * length(offset) ? [offset[1] / level, -offset[0] / level, 0] : unit(rightOf(frame));
  const move = (v: Vec3) => turned(turned(v, axis, over), [0, 0, 1], rad(aroundDeg));
  const forward = unit(move(frame.forward));
  const up = move(frame.up);
  return {
    position: add(pivot, move(offset)),
    forward,
    // Turned a thousand times, still at right angles.
    up: unit(add(up, forward, -dot(up, forward))),
  };
}

/** `frame` with its distance from `pivot` multiplied by `factor`. */
export function approach(frame: Frame, pivot: Vec3, factor: number): Frame {
  return { ...frame, position: add(pivot, add(frame.position, pivot, -1), factor) };
}

/**
 * `frame` moved sideways so that what is as far away as `pivot` follows the
 * pointer by (dx, dy) shares of the picture's height, y down.
 */
export function shift(frame: Frame, pivot: Vec3, dx: number, dy: number, fovDeg: number): Frame {
  const depth = Math.max(dot(add(pivot, frame.position, -1), frame.forward), 0);
  const scale = 2 * depth * Math.tan(rad(fovDeg) / 2);
  return {
    ...frame,
    position: add(add(frame.position, rightOf(frame), -dx * scale), frame.up, dy * scale),
  };
}

interface Hole {
  position?: Vec3;
  mass?: number;
  /** a/M. */
  spin?: number;
  disk?: { inner_radius?: number; outer_radius: number };
}

const ORIGIN: Vec3 = [0, 0, 0];

/** Charged black hole capture sphere factor (`metric::CAPTURE_FRACTION`). */
const CHARGED_CAPTURE_FRACTION = 0.03;

/** Far-side wormhole black hole parameters (`metric::destination::BLACK_HOLE_*`). */
const WORMHOLE_HOLE_SPIN = 0.6;
const WORMHOLE_HOLE_DISK_OUTER = 20;

interface WormholeEntity {
  throat_radius: number;
  shape?: 'ellis' | 'interstellar' | 'black_bounce';
  mass?: number;
  tunnel_length?: number;
  lensing_width?: number;
  camera_side?: string;
  destination?: string;
}

const wormholeShape = (w: WormholeEntity) => ({
  shape: (w.shape ?? 'ellis') as 'ellis' | 'interstellar',
  tunnelLength: (w.tunnel_length ?? 0) / w.throat_radius,
  lensingWidth: (w.lensing_width ?? 0.2 * w.throat_radius) / w.throat_radius,
});

/** Wormhole chart coordinates (`|p| = ρ + l`) to flat far-side coordinates (`r(l)`). */
function flatPlace(p: Vec3, w: WormholeEntity): Vec3 {
  const R = length(p);
  if (R === 0) return ORIGIN;
  const r = sphereRadius(wormholeShape(w), Math.max(R / w.throat_radius - 1, 0)) * w.throat_radius;
  return add(ORIGIN, p, r / R);
}

/** Inverse of `flatPlace`: flat far-side coordinates (`r(l)`) to wormhole coordinates (`|p| = ρ + l`). */
function wormholePlace(flat: Vec3, w: WormholeEntity): Vec3 {
  const rho = w.throat_radius;
  const r = length(flat) / rho;
  if (r === 0) return ORIGIN;
  const shape = wormholeShape(w);
  let l = 0;
  if (r > 1) {
    let lo = 0;
    let hi = r + 1;
    while (sphereRadius(shape, hi) < r) hi *= 2;
    for (let i = 0; i < 64; i++) {
      const mid = 0.5 * (lo + hi);
      if (sphereRadius(shape, mid) < r) lo = mid;
      else hi = mid;
    }
    l = 0.5 * (lo + hi);
  }
  return add(ORIGIN, flat, (1 + l) / r);
}

/** Whether `scene` renders the wormhole's far black hole (stars sky only, `GpuJob::leads_to_hole`). */
function leadsToHole(scene: SceneFile): boolean {
  const w = entityOf<WormholeEntity>(scene, 'wormhole');
  return w?.destination === 'black_hole' && scene.sky?.pattern === 'stars';
}

const kerrRadii = (mass: number, spin: number): Vec3 => {
  // A spinning hole's horizon is smaller, and flat at the poles.
  const a = spin * mass;
  const pole = mass + Math.sqrt(mass * mass - a * a);
  const equator = Math.hypot(pole, a);
  return [equator, equator, pole];
};

function diskHolder(scene: SceneFile): { hole: Hole; wormhole?: WormholeEntity } | undefined {
  const hole = entityOf<Hole>(scene, 'black_hole');
  if (hole?.disk) return { hole };
  const w = entityOf<WormholeEntity>(scene, 'wormhole');
  const body = bodyOf({ destination: 'black_hole' });
  if (w?.camera_side === 'far' && leadsToHole(scene) && body) {
    const rho = w.throat_radius;
    return {
      wormhole: w,
      hole: {
        position: body.at.map((c) => c * rho) as Vec3,
        mass: body.size * rho,
        spin: WORMHOLE_HOLE_SPIN,
        disk: { outer_radius: WORMHOLE_HOLE_DISK_OUTER * rho },
      },
    };
  }
  return undefined;
}

/**
 * Where `ray` first meets the accretion disk of the scene's black hole, if it
 * does. Crossing rays are classed `DISK` while continuing through the plane.
 * Its radii are the hole's own (Boyer-Lindquist), which a spinning hole has at
 * x² + y² = r² + a² in its plane. Matching the GPU shader's cubic Hermite
 * crossing (`integrator.wgsl`), this walks the Hermite-subdivided polyline
 * (`ray.points`) rather than only the straight chords between step endpoints.
 */
function onDisk(ray: RayLine, scene: SceneFile): Vec3 | undefined {
  const holder = diskHolder(scene);
  const disk = holder?.hole.disk;
  if (!holder || !disk) return undefined;
  const { hole, wormhole } = holder;
  const { position = ORIGIN, mass = 1, spin = 0 } = hole;
  const inner = disk.inner_radius ?? mass * iscoRadius(spin);
  const pts = ray.points.map((p) => (wormhole ? flatPlace(p, wormhole) : p));
  for (let i = 1; i < pts.length; i++) {
    const [from, to] = [pts[i - 1], pts[i]];
    const [before, after] = [from[2] - position[2], to[2] - position[2]];
    // A camera in the plane does not cross it by leaving it.
    if (before >= 0 === after >= 0 || (i === 1 && before === 0)) continue;
    const at = add(from, add(to, from, -1), before / (before - after));
    const r2 = (at[0] - position[0]) ** 2 + (at[1] - position[1]) ** 2 - (spin * mass) ** 2;
    if (r2 >= inner ** 2 && r2 <= disk.outer_radius ** 2) {
      return wormhole ? wormholePlace(at, wormhole) : at;
    }
  }
  return undefined;
}

/** The point to turn around for `ray`, clicked in the picture of `scene`. */
export function pivotOf(ray: RayLine, scene: SceneFile): Vec3 {
  const { camera } = scene;
  const disk = onDisk(ray, scene);
  if (disk) return disk;
  if (ray.focus !== null) return ray.points[ray.focus];
  // A straight ray into the sky: as far along it as the scene is away.
  const start = ray.points[0];
  const reach = length(add(camera.look_at, camera.position, -1));
  const towards = unit(add(ray.points[1] ?? camera.look_at, start, -1));
  return add(start, towards, reach);
}

/** Segments of a drawn circle. */
const CIRCLE = 72;

/**
 * The hole's horizon and the walls of round bubbles, each as three circles
 * around its centre: what the lines bend at, drawn where there is no picture
 * behind them. A heart's wall is no sphere and is left out.
 */
export function outlinesOf(scene: SceneFile): Vec3[][] {
  const charged = entitiesOf<{ position?: Vec3; mass?: number }>(scene, 'charged_black_hole');
  const bodies: { centre: Vec3; radii: Vec3; map?: (p: Vec3) => Vec3 }[] = [
    ...entitiesOf<Hole>(scene, 'black_hole').map(({ position = ORIGIN, mass = 1, spin = 0 }) => ({
      centre: position,
      radii: kerrRadii(mass, spin),
    })),
    ...charged.map(({ position = ORIGIN, mass = 1 }, i) => {
      const others = charged.reduce((sum, other, j) => {
        if (j === i) return sum;
        const d = length(add(other.position ?? ORIGIN, position, -1));
        return d > 0 ? sum + (other.mass ?? 1) / d : sum;
      }, 0);
      const r = (CHARGED_CAPTURE_FRACTION * mass) / (1 + others);
      return { centre: position, radii: [r, r, r] as Vec3 };
    }),
    ...entitiesOf<{ centre: Vec3; radius: number; shape?: string }>(scene, 'warp_bubble')
      .filter(({ shape }) => shape !== 'heart')
      .map(({ centre, radius }) => ({ centre, radii: [radius, radius, radius] as Vec3 })),
    ...entitiesOf<WormholeEntity>(scene, 'wormhole').flatMap((w) => {
      const rho = w.throat_radius;
      const m = w.mass ?? 1;
      // A black bounce with a ≤ 2m stops rays at its horizon R_h = a + √(4m² − a²);
      // above 2m there is no horizon and the mouth lies at R = a.
      const bound =
        w.shape === 'black_bounce' && rho < 2 * m ? rho + Math.sqrt(4 * m * m - rho * rho) : rho;
      const list: { centre: Vec3; radii: Vec3; map?: (p: Vec3) => Vec3 }[] = [
        { centre: ORIGIN, radii: [bound, bound, bound] },
      ];
      if (w.camera_side === 'far' && scene.sky?.pattern === 'stars') {
        const giant = w.destination === 'gas_giant' ? bodyOf({ destination: 'gas_giant' }) : undefined;
        const hole = w.destination === 'black_hole' ? bodyOf({ destination: 'black_hole' }) : undefined;
        const map = (p: Vec3) => wormholePlace(p, w);
        if (giant) {
          const r = giant.size * rho;
          list.push({ centre: giant.at.map((c) => c * rho) as Vec3, radii: [r, r, r], map });
        } else if (hole) {
          list.push({
            centre: hole.at.map((c) => c * rho) as Vec3,
            radii: kerrRadii(hole.size * rho, WORMHOLE_HOLE_SPIN),
            map,
          });
        }
      }
      return list;
    }),
  ];
  return bodies.flatMap(({ centre, radii, map }) =>
    [0, 1, 2].map((axis) =>
      Array.from({ length: CIRCLE + 1 }, (_, k): Vec3 => {
        const angle = (2 * Math.PI * k) / CIRCLE;
        const p: Vec3 = [...centre];
        const [b, c] = [(axis + 1) % 3, (axis + 2) % 3];
        p[b] += radii[b] * Math.cos(angle);
        p[c] += radii[c] * Math.sin(angle);
        return map ? map(p) : p;
      }),
    ),
  );
}

/** How a ray ended, for the reader. */
export function endingOf(ray: RayLine) {
  return ENDINGS.find(({ codes }) => codes.includes(ray.ending));
}

/** A change from one scene to another, as far as the rays drawn in it care. */
export type SceneChange = 'none' | 'look' | 'camera' | 'scene';

/** The scene's keys that only colour it: no ray runs or ends elsewhere for them. */
const LOOKS = new Set([
  ...['pattern', 'sun', 'film_look', 'corona', 'beacon', 'telescope'],
  // The lattice's: its dots end no ray.
  ...['flow_mode', 'speed_color', 'dots_per_edge', 'reference'],
  // The voyage's.
  ...['doppler', 'galaxy', 'starfield', 'hdr', 'bloom', 'auto_exposure', 'vignette'],
]);

/**
 * What differs between two scenes: only how it looks (the field of view, the
 * sky's picture, the light), the camera, or the space and what is in it,
 * where rays recorded before run no more.
 */
export function changeOf(before: string, after: string): SceneChange {
  if (before === after) return 'none';
  if (!before || !after) return 'scene';
  const [a, b] = [before, after].map((json) => {
    const parsed = JSON.parse(json) as SceneFile;
    const { camera, ...rest } = parsed;
    const { vertical_fov_deg: _, ...stand } = camera;
    const space = JSON.stringify(rest, (key, value) => (LOOKS.has(key) ? undefined : value));
    return { space, farHole: leadsToHole(parsed), stand: JSON.stringify(stand) };
  });
  if (a.space !== b.space || a.farHole !== b.farHole) return 'scene';
  return a.stand === b.stand ? 'look' : 'camera';
}

/** What a line is drawn in: units of the picture's height, y down. */
export type Point2 = readonly [number, number];

/** Sees points as the camera at `frame` does, in a picture `aspect` as wide as high. */
export class Projection {
  private readonly right: Vec3;
  private readonly focal: number;
  /** Nearer than this to the camera's plane a line is cut off. */
  private readonly near: number;
  constructor(
    private readonly frame: Frame,
    fovDeg: number,
    private readonly aspect: number,
    scale: number,
  ) {
    this.right = rightOf(frame);
    this.focal = 0.5 / Math.tan(rad(fovDeg) / 2);
    this.near = 1e-4 * scale;
  }

  private camera(p: Vec3): Vec3 {
    const d = add(p, this.frame.position, -1);
    return [dot(d, this.right), dot(d, this.frame.up), dot(d, this.frame.forward)];
  }

  private flat([x, y, z]: Vec3): Point2 {
    return [this.aspect / 2 + (this.focal * x) / z, 0.5 - (this.focal * y) / z];
  }

  /** Where `p` is in the picture; undefined behind the camera. */
  point(p: Vec3): Point2 | undefined {
    const c = this.camera(p);
    return c[2] >= this.near ? this.flat(c) : undefined;
  }

  /** The parts of the line through `points` in front of the camera. */
  line(points: readonly Vec3[]): Point2[][] {
    const parts: Point2[][] = [];
    let part: Point2[] = [];
    let last: Vec3 | undefined;
    const cut = (a: Vec3, b: Vec3): Point2 => {
      const s = (this.near - a[2]) / (b[2] - a[2]);
      return this.flat([a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1]), this.near]);
    };
    for (const p of points) {
      const c = this.camera(p);
      const [seen, before] = [c[2] >= this.near, last !== undefined && last[2] >= this.near];
      if (seen) {
        if (last && !before) part.push(cut(last, c));
        part.push(this.flat(c));
      } else if (last && before) {
        part.push(cut(last, c));
        parts.push(part);
        part = [];
      }
      last = c;
    }
    if (part.length > 0) parts.push(part);
    return parts.filter((line) => line.length > 1);
  }
}
