// Light from the ship at the centre of a passing warp bubble, traced on the
// CPU: where the ship appears to a camera at rest beside the track, when that
// light left it, how far its colour is shifted, and the shape of the light
// waves on the map. The picture itself is the renderer's; this is the one
// light ray per picture the controls need (to grab or follow the ship).
//
// The trace uses the bubble's own coordinates x′ = x − v t, where the
// passing bubble stands still and space streams through it with
// β = −v (1 − f(r)) x̂ (Alcubierre 1994, arXiv:gr-qc/0009013, the wall
// profile f of `Lobe` in crates/metric/src/flat_slice.rs). Light follows
//
//   dx′/dt = n + β,   dp_i/dt = −v ∂_i f p_x,   n = p / |p|,
//
// in the plane through the track and the camera (x along the track, ρ ≥ 0
// away from it). ω = |p| + β·p is conserved, |p| is the frequency an
// observer at rest outside reads, and at the ship β = 0; so the colour shift
// is g = |p| / |p₀| = 1 / (1 − v n_x) for light that ends up flying along n.

/** Where f falls below this the bubble ends (`PROFILE_CUTOFF` in flat_slice.rs). */
export const PROFILE_CUTOFF = 2 ** -24;

const DEG = Math.PI / 180;
const RAD = 180 / Math.PI;

/** The largest age a light ray is followed to inside the bubble (c = 1). */
const MAX_AGE = 400;
const MAX_STEPS = 6000;
/** Emission angles, evenly from straight ahead to straight back. */
const ANGLES = 181;
/** Extra angles between the last ray held by the bubble and the first that leaves. */
const EDGE_ANGLES = 14;

/**
 * Support radius of a spherical Alcubierre top-hat bubble (matching
 * `Lobe::new` in `crates/metric/src/flat_slice.rs`): beyond it f = 0 exactly.
 */
export function bubbleSupportRadius(radius: number, wall: number): number {
  const sigma = 1 / Math.max(wall, 1e-6);
  const q = Math.exp(-2 * sigma * radius);
  const num = (1 + q) * (1 + q);
  const a = num / PROFILE_CUTOFF - 1 - q * q;
  const supportExp = 0.5 * (a + Math.sqrt(Math.max(a * a - 4 * q * q, 0)));
  return radius + Math.log(supportExp) / (2 * sigma);
}

/** One light ray from the ship, in the bubble's coordinates. */
export interface ShipRay {
  /** Angle from the flight direction at which it left the ship, radians. */
  angle: number;
  /** Samples of its way through the bubble: age, x′ and ρ. */
  age: number[];
  x: number[];
  rho: number[];
  /** Its direction (world frame) at the last sample. */
  nx: number;
  nrho: number;
  /** Whether it left the bubble; else the bubble carries it along. */
  escaped: boolean;
}

export interface ShipLight {
  speed: number;
  radius: number;
  wall: number;
  support: number;
  /** By emission angle, from straight ahead (0) to straight back (π). */
  rays: ShipRay[];
}

function traceRay(speed: number, radius: number, wall: number, support: number, angle: number): ShipRay {
  const s2 = 2 / wall;
  const q = Math.exp(-s2 * radius);
  const num = (1 + q) * (1 + q);
  const rescale = 1 / (1 - PROFILE_CUTOFF);
  // f(r) and f′(r)/r of the wall.
  const profile = (r: number): [number, number] => {
    if (r >= support) return [0, 0];
    const plus = Math.exp(s2 * (r - radius));
    const minus = Math.exp(-s2 * (r + radius));
    const d = 1 + q * q + plus + minus;
    const u = s2 * r;
    const slope = u < 1e-3 ? 2 * s2 * q : (plus - minus) / r;
    return [(num / d - PROFILE_CUTOFF) * rescale, ((-num * s2 * slope) / (d * d)) * rescale];
  };
  // The rates of (x, ρ, p_x, p_ρ).
  const rates = (y: readonly number[]): [number, number, number, number] => {
    const [f, slope] = profile(Math.hypot(y[0], y[1]));
    const p = Math.hypot(y[2], y[3]);
    const pull = -speed * slope * y[2];
    return [y[2] / p - speed * (1 - f), y[3] / p, pull * y[0], pull * y[1]];
  };
  let y = [0, 0, Math.cos(angle), Math.sin(angle)];
  const ray: ShipRay = { angle, age: [0], x: [0], rho: [0], nx: y[2], nrho: y[3], escaped: false };
  let t = 0;
  for (let i = 0; i < MAX_STEPS && t < MAX_AGE; i++) {
    const k1 = rates(y);
    const r = Math.hypot(y[0], y[1]);
    const moving = Math.hypot(k1[0], k1[1]);
    // A tenth of the wall a step; the still inside of the bubble in a few.
    const reach = Math.max(0.1 * wall, 0.4 * (radius - 5 * wall - r));
    // The momentum's e-folding in the wall, 1 / (v |∇f|), bounds the step
    // where the light hardly moves: at the edge the bubble holds.
    const turning = speed * Math.abs(profile(r)[1]) * r;
    const h = Math.min(reach / Math.max(moving, 1e-6), 0.2 / Math.max(turning, 1e-9));
    const at = (k: readonly number[], w: number) => y.map((v, j) => v + w * h * k[j]);
    const k2 = rates(at(k1, 0.5));
    const k3 = rates(at(k2, 0.5));
    const k4 = rates(at(k3, 1));
    y = y.map((v, j) => v + (h / 6) * (k1[j] + 2 * k2[j] + 2 * k3[j] + k4[j]));
    // Only the direction matters; a held ray's frequency grows without end.
    const p = Math.hypot(y[2], y[3]);
    y[2] /= p;
    y[3] /= p;
    t += h;
    ray.age.push(t);
    ray.x.push(y[0]);
    ray.rho.push(Math.abs(y[1]));
    ray.nx = y[2];
    ray.nrho = Math.abs(y[3]);
    if (Math.hypot(y[0], y[1]) >= support) {
      ray.escaped = true;
      break;
    }
    // Held where the light stands still against the stream: it stays there.
    if (moving < 1e-5) break;
  }
  return ray;
}

/** Traces the light the ship sends out in every direction. */
export function traceShipLight(speed: number, radius: number, wall: number): ShipLight {
  const support = bubbleSupportRadius(radius, wall);
  const trace = (angle: number) => traceRay(speed, radius, wall, support, angle);
  const rays = Array.from({ length: ANGLES }, (_, i) => trace((i * Math.PI) / (ANGLES - 1)));
  const first = rays.findIndex((r) => r.escaped);
  if (first > 0) {
    // Close in on the direction in which light only just leaves.
    let [held, free] = [rays[first - 1], rays[first]];
    const extra: ShipRay[] = [];
    for (let i = 0; i < EDGE_ANGLES; i++) {
      const mid = trace((held.angle + free.angle) / 2);
      extra.push(mid);
      if (mid.escaped) free = mid;
      else held = mid;
    }
    rays.splice(first, 0, ...extra);
    rays.sort((a, b) => a.angle - b.angle);
  }
  return { speed, radius, wall, support, rays };
}

const cache = new Map<string, ShipLight>();
/** `traceShipLight`, remembering the last few bubbles. */
export function shipLight(speed: number, radius: number, wall: number): ShipLight {
  const key = `${speed}|${radius}|${wall}`;
  let light = cache.get(key);
  if (!light) {
    light = traceShipLight(speed, radius, wall);
    if (cache.size >= 6) cache.delete(cache.keys().next().value!);
    cache.set(key, light);
  }
  return light;
}

/** The ship as a camera beside the track sees it. */
export interface ShipSight {
  /** Direction of the ship's image from broadside, degrees; positive in the flight direction. */
  angleDeg: number;
  /** Colour shift g = ν_seen / ν_emitted. */
  shift: number;
  /** How long the light was under way (c = 1). */
  delay: number;
  /** Angle from the flight direction at which that light left the ship, radians. */
  emission: number;
}

/** What one ray shows at distance `distance` from the track. */
interface Arrival extends ShipSight {
  /** The camera's place ahead of the ship (x′) as the light arrives, as the angle atan(x′/D). */
  bearing: number;
}

function arrivalOf(light: ShipLight, distance: number, ray: ShipRay): Arrival | undefined {
  if (!ray.escaped || ray.nrho < 1e-9) return undefined;
  const last = ray.age.length - 1;
  const more = (distance - ray.rho[last]) / ray.nrho;
  const x = ray.x[last] + (ray.nx - light.speed) * more;
  return {
    bearing: Math.atan2(x, distance),
    angleDeg: Math.atan2(-ray.nx, ray.nrho) * RAD,
    shift: 1 / Math.max(1 - light.speed * ray.nx, 1e-6),
    delay: ray.age[last] + more,
    emission: ray.angle,
  };
}

function arrivals(light: ShipLight, distance: number): Arrival[] {
  return light.rays.flatMap((ray) => arrivalOf(light, distance, ray) ?? []);
}

/**
 * The ray between the neighbours `a` and `b` whose `key` is `target`, traced
 * itself: at 20 c a light delay read off the line between two neighbours can
 * put the ship ten units from where it was.
 */
function rayBetween(
  light: ShipLight,
  distance: number,
  a: Arrival,
  b: Arrival,
  key: 'bearing' | 'angleDeg',
  target: number,
): Arrival {
  let [lo, hi] = [a, b];
  for (let i = 0; i < 24; i++) {
    const share = (target - lo[key]) / (hi[key] - lo[key]);
    // Every third time the middle, so that both ends close in.
    const w = i % 3 === 2 || !(share > 0 && share < 1) ? 0.5 : share;
    const emission = lo.emission + w * (hi.emission - lo.emission);
    const mid = arrivalOf(light, distance, traceRay(light.speed, light.radius, light.wall, light.support, emission));
    if (!mid) break;
    if (Math.abs(mid[key] - target) < 1e-9) return mid;
    if (mid[key] < target === lo[key] < target) lo = mid;
    else hi = mid;
  }
  return between(lo, hi, Math.min(Math.max((target - lo[key]) / (hi[key] - lo[key] || 1), 0), 1));
}

function between(a: Arrival, b: Arrival, w: number): Arrival {
  const mix = (p: number, q: number) => p + w * (q - p);
  return {
    bearing: mix(a.bearing, b.bearing),
    angleDeg: mix(a.angleDeg, b.angleDeg),
    // 1/g is linear in the light's direction, and stays finite at the Mach angle.
    shift: 1 / mix(1 / a.shift, 1 / b.shift),
    delay: mix(a.delay, b.delay),
    emission: mix(a.emission, b.emission),
  };
}

const sights = new WeakMap<ShipLight, Map<number, Arrival[]>>();
/** The rays by bearing, from the first picture of the ship to the last. */
function sorted(light: ShipLight, distance: number): Arrival[] {
  let byDistance = sights.get(light);
  if (!byDistance) sights.set(light, (byDistance = new Map()));
  let list = byDistance.get(distance);
  if (!list) {
    if (byDistance.size > 24) byDistance.clear();
    byDistance.set(distance, (list = arrivals(light, distance)));
  }
  return list;
}

/**
 * The ship as seen at scene time `time` from `distance` beside the track's
 * origin, or undefined while no light of it has arrived. Where rays cross and
 * several images stand in the sky, the one whose light left last (the largest
 * emission angle never crosses, so the search starts there).
 */
export function shipSight(light: ShipLight, distance: number, time: number): ShipSight | undefined {
  // The marks, the map and the readings ask for the same moment.
  const last = lastSight.get(light);
  if (last && last.distance === distance && last.time === time) return last.sight;
  const sight = findSight(light, distance, time);
  lastSight.set(light, { distance, time, sight });
  return sight;
}

const lastSight = new WeakMap<ShipLight, { distance: number; time: number; sight: ShipSight | undefined }>();

function findSight(light: ShipLight, distance: number, time: number): ShipSight | undefined {
  const bearing = Math.atan2(-light.speed * time, distance);
  const list = sorted(light, distance);
  for (let i = list.length - 1; i > 0; i--) {
    const [a, b] = [list[i], list[i - 1]];
    if (bearing >= a.bearing && bearing <= b.bearing) {
      return rayBetween(light, distance, a, b, 'bearing', bearing);
    }
  }
  return undefined;
}

/** The scene time at which the ship's first light arrives, faster than light only. */
export function firstLight(light: ShipLight, distance: number): { time: number; sight: ShipSight } | undefined {
  if (light.speed <= 1) return undefined;
  let best: Arrival | undefined;
  for (const a of sorted(light, distance)) if (!best || a.bearing > best.bearing) best = a;
  return best && { time: (-distance * Math.tan(best.bearing)) / light.speed, sight: best };
}

/** The scene time at which the ship is seen `angleDeg` from broadside, or undefined where it never is. */
export function timeOfSight(light: ShipLight, distance: number, angleDeg: number): number | undefined {
  const list = sorted(light, distance);
  for (let i = list.length - 1; i > 0; i--) {
    const [a, b] = [list[i], list[i - 1]];
    if (b.bearing <= a.bearing) break;
    if (angleDeg <= a.angleDeg && angleDeg >= b.angleDeg) {
      const { bearing } = rayBetween(light, distance, a, b, 'angleDeg', angleDeg);
      return (-distance * Math.tan(bearing)) / light.speed;
    }
  }
  return undefined;
}

/** Where `ray` is at `age`, in the bubble's coordinates. */
export function rayPoint(light: ShipLight, ray: ShipRay, age: number): [number, number] {
  const last = ray.age.length - 1;
  if (age >= ray.age[last]) {
    if (!ray.escaped) return [ray.x[last], ray.rho[last]];
    const more = age - ray.age[last];
    return [ray.x[last] + (ray.nx - light.speed) * more, ray.rho[last] + ray.nrho * more];
  }
  let [lo, hi] = [0, last];
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (ray.age[mid] <= age) lo = mid;
    else hi = mid;
  }
  const w = (age - ray.age[lo]) / Math.max(ray.age[hi] - ray.age[lo], 1e-12);
  return [ray.x[lo] + w * (ray.x[hi] - ray.x[lo]), ray.rho[lo] + w * (ray.rho[hi] - ray.rho[lo])];
}

/** The light ray that shows `sight`, as points (age, x′, ρ) from the ship until it is `distance` from the track. */
export function rayOfSight(light: ShipLight, distance: number, sight: ShipSight): [number, number, number][] {
  const { age, x, rho } = traceRay(light.speed, light.radius, light.wall, light.support, sight.emission);
  const points = age.map((t, i): [number, number, number] => [t, x[i], rho[i]]).filter((p) => p[2] < distance);
  const seen = sight.angleDeg * DEG;
  // The straight rest of the way, back from where it arrives.
  const [t, , away] = points[points.length - 1];
  const more = (distance - away) / Math.max(Math.cos(seen), 1e-6);
  points.push([t + more, points[points.length - 1][1] + (-Math.sin(seen) - light.speed) * more, distance]);
  return points;
}
