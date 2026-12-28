// The spacetime of the hole-to-wormhole page: Simpson and Visser's black
// bounce (arXiv:1812.07114), a black hole whose inside is held open by a
// tunnel of width a, and a wormhole once a is wider than its horizon:
//
//   ds² = −f dt² + dl²/f + ρ² dΩ²,  ρ = √(l² + a²),  f = 1 − 2m/ρ
//
// l runs through the tunnel: + on our side, 0 at the throat, − on the far
// side. 2πρ is the circumference of the sphere there. All lengths are in
// units of the mass, m = 1.
//
// The pictures come from the renderer (metric::BlackBounce). What the page
// draws and says beside them, the rays on the map, the river of space, the
// beacon's way and the numbers in the table, is computed here, from the same
// formulas. Pure functions, unit tested in tests/unit/black-bounce.test.ts.

import { clamp } from './math';

/** The radius of the sphere at `l`: its circumference is 2π times this. */
export const sphere = (l: number, a: number) => Math.hypot(l, a);

/** How far from the throat the horizon is; undefined without one. */
export const horizonAt = (a: number) => (a <= 2 ? Math.sqrt(4 - a * a) : undefined);

/** How far from the throat light can circle on our side; 0 is the throat itself. */
export const lightRingAt = (a: number) => (a < 3 ? Math.sqrt(9 - a * a) : 0);

/** The radius of the sphere on which light circles. */
export const lightRingRadius = (a: number) => Math.max(a, 3);

/** A ray aimed to pass closer to the centre than this does not come back to our side. */
export const criticalImpact = (a: number) => (a < 3 ? 3 * Math.sqrt(3) : a / Math.sqrt(1 - 2 / a));

/** The speed of the river of space, in units of c: √(2m/ρ), inward. */
export const riverSpeed = (l: number, a: number) => Math.sqrt(2 / Math.max(sphere(l, a), 1e-9));

/** f of the clock at rest where the circumference is 2πρ. */
const lapseSquared = (rho: number) => 1 - 2 / rho;

/** The angle from the hole's centre at which a camera at rest at ρ sees a ray of impact parameter b. */
export const sightAngle = (b: number, rho: number) =>
  Math.asin(clamp((b * Math.sqrt(lapseSquared(rho))) / rho, -1, 1));

/** Where a camera's ray came from. */
export type Origin =
  /** our own sky */
  | 'near'
  /** the far side's sky, through the throat */
  | 'far'
  /** nowhere: it would have had to climb out of the horizon */
  | 'none'
  /** undecided: it still circled when the steps ran out */
  | 'circling';

export interface TracedRay {
  /** (l, the angle around the centre from the camera), from the camera backwards. */
  points: readonly (readonly [number, number])[];
  origin: Origin;
}

type State = readonly [number, number, number];

/** One Runge-Kutta step of l″ = b² l (1/ρ⁴ − 3m/ρ⁵), φ′ = b/ρ². */
function rayStep([l, v, phi]: State, a: number, b: number, h: number): State {
  const rate = (at: number, speed: number): State => {
    const q2 = at * at + a * a;
    return [speed, b * b * at * (1 / (q2 * q2) - 3 / (q2 * q2 * Math.sqrt(q2))), b / q2];
  };
  const k1 = rate(l, v);
  const k2 = rate(l + 0.5 * h * k1[0], v + 0.5 * h * k1[1]);
  const k3 = rate(l + 0.5 * h * k2[0], v + 0.5 * h * k2[1]);
  const k4 = rate(l + h * k3[0], v + h * k3[1]);
  const next = (y: number, i: 0 | 1 | 2) => y + (h * (k1[i] + 2 * k2[i] + 2 * k3[i] + k4[i])) / 6;
  return [next(l, 0), next(v, 1), next(phi, 2)];
}

const rayStepSize = (l: number, a: number, most: number) => clamp(0.03 * sphere(l, a), 0.01, most);

/**
 * The light that reaches a camera at rest at ρ = `camera` from the angle
 * `angle` beside the hole's centre, followed back until it is `reach` from
 * the throat or can come from nowhere.
 */
export function traceRay(a: number, camera: number, angle: number, reach: number): TracedRay {
  const b = (Math.sin(angle) * camera) / Math.sqrt(lapseSquared(camera));
  const horizon = horizonAt(a);
  let y: State = [Math.sqrt(camera * camera - a * a), -Math.cos(angle), 0];
  const points: [number, number][] = [[y[0], 0]];
  for (let i = 0; i < 8000; i++) {
    if (horizon !== undefined && y[0] <= horizon + 1e-3) return { points, origin: 'none' };
    if (y[0] > reach && y[1] > 0) return { points, origin: 'near' };
    if (y[0] < -reach && y[1] < 0) return { points, origin: 'far' };
    y = rayStep(y, a, b, rayStepSize(y[0], a, 0.4));
    points.push([y[0], y[2]]);
  }
  return { points, origin: 'circling' };
}

/** How far light from a distant star that passes at impact parameter b is bent, in radians. */
export function deflection(a: number, b: number): number {
  const far = 2000;
  const rho = sphere(far, a);
  let y: State = [far, -Math.sqrt(1 - (lapseSquared(rho) * b * b) / (rho * rho)), 0];
  for (let i = 0; i < 200_000 && !(y[0] > far && y[1] > 0); i++) y = rayStep(y, a, b, rayStepSize(y[0], a, 40));
  // The way beyond is straight to this accuracy.
  return y[2] + Math.asin(b / far) + Math.asin(b / y[0]) - Math.PI;
}

// ---- The beacon ----
//
// The river's time T is that of clocks that drift with it, in which
//   ds² = −dT² + (dl + v dT)² + ρ² dΩ²:
// something that moves at speed u through the river has dl/dT = u − v. Light
// of impact parameter b towards the camera has, with S = √(1 − f b²/ρ²),
//   dl/dT = f S/(1 + v S),  dφ/dl = b/(ρ² S),
// which is dl/dT = 1 − v for light straight outwards (b = 0). The renderer
// moves its beacon by the same rules (metric::beacon), in its own chart's time.

/** The beacon's speed through the river on its way back, in units of c (metric::beacon::RETURN_SPEED). */
export const RETURN_SPEED = 0.98;
/** How far beyond the throat it turns round (TURNS_AT). */
export const TURNS_AT = 5;
/** It flashes once in this much of its own time (FLASH_PERIOD). */
export const FLASH_PERIOD = 2;
const STEP = 0.01;
/** The longest experiment the page runs, in river time. */
export const LONGEST = 400;

export type Ending =
  /** It is back where it was dropped. */
  | 'home'
  /** It ended at the singularity. */
  | 'crushed'
  /** It was still under way, or making no headway, when the experiment ended. */
  | 'away';

export interface Flash {
  /** The river's time at which it was sent. */
  sent: number;
  /** Where. */
  from: number;
  /** When it reaches the camera; undefined if never. */
  seen: number | undefined;
  /** The frequency it arrives with over the one it was sent with. */
  shift: number;
  /** The impact parameter of its way to the camera. */
  impact: number;
}

export interface Experiment {
  a: number;
  /** How far beside the camera's line to the centre the beacon falls, in radians. */
  lean: number;
  /** Where the beacon was at T = i × `step`. */
  way: Float64Array;
  step: number;
  flashes: Flash[];
  ending: Ending;
  /** When it ended there. */
  end: number;
  /** When it turned round, if it did. */
  turned: number | undefined;
  /** When it passed the throat, if it did. */
  crossed: number | undefined;
  /** When the camera sees it pass the throat, turn round and, if it does, come home: never beyond a horizon. */
  sees: { crossing: number; turn: number; home: number };
  /** How long the page shows it. */
  duration: number;
  /**
   * The camera's clock of the renderer's scene, whose zero is the drop in
   * the chart its rays run in, against the river's: T = time + `clock`.
   */
  clock: number;
}

/** ∫ g dl from `from` to `to`, on `n` steps that shrink towards the horizon, where g may be large. */
function integral(g: (l: number) => number, from: number, to: number, a: number, n = 3000): number {
  const horizon = horizonAt(a);
  let sum = 0;
  if (horizon === undefined) {
    const h = (to - from) / n;
    for (let i = 0; i < n; i++) sum += h * g(from + (i + 0.5) * h);
    return sum;
  }
  const s0 = Math.log(from - horizon);
  const h = (Math.log(to - horizon) - s0) / n;
  for (let i = 0; i < n; i++) {
    const d = Math.exp(s0 + (i + 0.5) * h);
    sum += h * d * g(horizon + d);
  }
  return sum;
}

/** S² = 1 − f b²/ρ²; below 0 where light of impact parameter b cannot be. */
const outwardSquared = (l: number, a: number, b: number) => {
  const rho = Math.max(sphere(l, a), 1e-9);
  return 1 - (lapseSquared(rho) * b * b) / (rho * rho);
};

/** S: how much of light's motion at `l` is along l, for the clock at rest there. */
const outward = (l: number, a: number, b: number) => Math.sqrt(Math.max(outwardSquared(l, a, b), 1e-6));

/** The angle light of impact parameter `b` sweeps around the centre from `from` out to `to`. */
const sweep = (a: number, from: number, to: number, b: number) =>
  integral((l) => b / (sphere(l, a) ** 2 * outward(l, a, b)), from, to, a, 400);

/**
 * The impact parameter with which light from `from` reaches a camera at `to`
 * that stands `lean` radians to its side; `guess` is one near it.
 */
export function aimAt(a: number, from: number, to: number, lean: number, guess = 0): number {
  if (lean === 0) return 0;
  // Newton's steps on the sweep, which is nearly proportional to b.
  let b = guess;
  for (let i = 0; i < 12; i++) {
    const miss = lean - sweep(a, from, to, b);
    if (Math.abs(miss) < 1e-7) break;
    const slope = (sweep(a, from, to, b + 1e-3) - sweep(a, from, to, b - 1e-3)) / 2e-3;
    b += miss / slope;
  }
  return b;
}

/** How long light of impact parameter `b` takes from `from` to a camera at `to`, or undefined if it never gets there. */
export function lightTime(a: number, from: number, to: number, b = 0): number | undefined {
  const horizon = horizonAt(a);
  if (horizon !== undefined && from <= horizon + 1e-6) return undefined;
  if (b === 0) return integral((l) => 1 / (1 - riverSpeed(l, a)), from, to, a);
  const time = integral(
    (l) => (1 / Math.sqrt(outwardSquared(l, a, b)) + riverSpeed(l, a)) / lapseSquared(sphere(l, a)),
    from,
    to,
    a,
  );
  // Not a number where it turns back on the way.
  return Number.isNaN(time) ? undefined : time;
}

/**
 * The whole experiment for tunnel width `a`: a beacon dropped where the
 * circumference is 2π × `drop`, watched from 2π × `camera` by a camera `lean`
 * radians beside its way.
 */
export function runExperiment(a: number, drop: number, camera: number, lean = 0): Experiment {
  const start = Math.sqrt(drop * drop - a * a);
  const eye = Math.sqrt(camera * camera - a * a);
  const pointlike = a < 1e-6;
  const way = [start];
  const flashes: Flash[] = [];
  let [l, u, tau, next] = [start, 0, 0, 0];
  let turned: number | undefined;
  let crossed: number | undefined;
  let ending: Ending = 'away';
  const eyeSpeed = riverSpeed(eye, a);
  // Light's way from `from` to the camera: its impact parameter and time.
  let impact = 0;
  const toCamera = (from: number) => {
    const horizon = horizonAt(a);
    if (horizon !== undefined && from <= horizon + 1e-6) return undefined;
    impact = aimAt(a, from, eye, lean, impact);
    return lightTime(a, from, eye, impact);
  };
  let i = 0;
  for (; i * STEP < LONGEST; i++) {
    if (tau >= next) {
      const light = toCamera(l);
      const v = riverSpeed(l, a);
      // −k_T and k_l of its light, for a camera far away: 1 and (v + S)/f.
      const outwards = light === undefined ? Infinity : (v + outward(l, a, impact)) / lapseSquared(sphere(l, a));
      flashes.push({
        sent: i * STEP,
        from: l,
        seen: light === undefined ? undefined : i * STEP + light,
        shift: Math.sqrt(1 - u * u) / (1 + (v - u) * outwards) / Math.sqrt(1 - eyeSpeed ** 2),
        impact: light === undefined ? 0 : impact,
      });
      next += FLASH_PERIOD;
    }
    const half = l + 0.5 * STEP * (u - riverSpeed(l, a));
    l += STEP * (u - riverSpeed(half, a));
    tau += STEP * Math.sqrt(1 - u * u);
    if (pointlike && l <= 0.05) {
      way.push(0);
      ending = 'crushed';
      break;
    }
    way.push(l);
    if (l <= 0 && crossed === undefined) crossed = (i + 1) * STEP;
    if (u === 0 && l < -TURNS_AT) {
      u = RETURN_SPEED;
      turned = (i + 1) * STEP;
    }
    if (u > 0 && l >= start) {
      ending = 'home';
      break;
    }
  }
  const end = Math.min(i + 1, LONGEST / STEP) * STEP;
  // When light sent from `from` at `sent` reaches the camera.
  const arrival = (sent: number | undefined, from: number) => {
    const light = sent === undefined ? undefined : toCamera(from);
    return light === undefined ? Infinity : sent! + light;
  };
  const sees = {
    crossing: arrival(crossed, 0),
    turn: arrival(turned, -TURNS_AT),
    home: ending === 'home' ? arrival(end, start) : Infinity,
  };
  // Until the camera has seen how it ends: the beacon home, or, where it
  // makes no headway, turned round and flying on the spot. Behind a horizon
  // there is nothing more to see.
  const last = ending === 'home' ? sees.home + 4 : horizonAt(a) !== undefined ? 70 : sees.turn + 20;
  const duration = Math.min(Math.ceil(last), LONGEST);
  // The chart's time runs along the camera's sightline as
  // dt = dT − v/f dl (without a horizon) or dT − v/(1 − v) dl (with one).
  const behind = (at: number) => {
    const v = riverSpeed(at, a);
    return horizonAt(a) === undefined ? v / (1 - v * v) : v / (1 - v);
  };
  return {
    a,
    lean,
    way: Float64Array.from(way),
    step: STEP,
    flashes,
    ending,
    end,
    turned,
    crossed,
    sees,
    duration,
    clock: integral(behind, start, eye, a),
  };
}

/** Where the beacon is at the river's time `time`. */
export function beaconAt(run: Experiment, time: number): number {
  const s = clamp(time / run.step, 0, run.way.length - 1);
  const i = Math.min(Math.floor(s), run.way.length - 2);
  return run.way[i] + (s - i) * (run.way[i + 1] - run.way[i]);
}

/**
 * Where a flash is at `time` on its way to the camera, l and the angle around
 * the centre from the camera: undefined before it is sent and once it is seen.
 */
export function flashAt(run: Experiment, flash: Flash, time: number, camera: number): readonly [number, number] | undefined {
  if (time < flash.sent || (flash.seen !== undefined && time >= flash.seen)) return undefined;
  const { a } = run;
  const b = flash.impact;
  const eye = Math.sqrt(camera * camera - a * a);
  const speed = (at: number) => {
    const v = riverSpeed(at, a);
    const s = outward(at, a, b);
    return b === 0 ? 1 - v : (lapseSquared(sphere(at, a)) * s) / (1 + v * s);
  };
  let l = flash.from;
  let phi = run.lean;
  const steps = Math.min(Math.ceil((time - flash.sent) / 0.05), 2000);
  const h = (time - flash.sent) / Math.max(steps, 1);
  for (let i = 0; i < steps; i++) {
    const half = l + 0.5 * h * speed(l);
    const step = h * speed(half);
    l += step;
    phi -= (step * b) / (sphere(half, a) ** 2 * outward(half, a, b));
    if (l >= eye || l < -40 || (a < 1e-6 && l < 0.05)) return undefined;
  }
  return [l, phi];
}

/**
 * What the camera sees of a beacon that is through a throat without a
 * horizon: not where it is, but where it was when the light arriving now
 * left it.
 */
function sight({ sees, flashes }: Experiment, time: number): string {
  if (time < (flashes[0].seen ?? Infinity)) return 'You have not even seen it fall yet: its first light is still on its way to you.';
  if (time < sees.crossing) {
    return 'You do not see it there yet: light from the throat makes slow headway against the river, and what reaches you now still shows it falling on our side.';
  }
  if (time < sees.turn) return 'What reaches you now shows it beyond the throat, through the window.';
  if (time < sees.home) {
    return 'What reaches you now shows it flying back. It flies after its own light, so its flashes are bluer and closer together than those from the same places on its way in.';
  }
  return 'You could follow it the whole way, through the window.';
}

/** What is happening to the beacon at `time`, for a reader. */
export function story(run: Experiment, time: number): string {
  const { a, ending, end, turned } = run;
  const horizon = horizonAt(a);
  const l = beaconAt(run, time);
  if (ending === 'crushed' && time >= end) {
    return 'The beacon ended at the singularity. You never see that: its light reddens, fades and seems to stop just outside the horizon.';
  }
  if (horizon !== undefined) {
    if (turned !== undefined && time >= turned) {
      return time - turned > 6
        ? `The beacon came out on the far side unharmed and flies back at 98 % of light speed, but it cannot get through: ${
            horizon > 0
              ? 'the river comes out of the horizon faster than light'
              : 'in the throat the river runs exactly at light speed, and nothing can swim against that'
          }. One way. You see none of this: the last flashes to reach you were sent before it crossed the horizon on our side.`
        : 'The beacon has turned round on the far side and flies back against the river at 98 % of light speed. All you get to see is its last light from our side, still arriving.';
    }
    if (Math.abs(l) < horizon) {
      return 'The beacon is inside the horizon. The river is faster than light here and carries even its flashes down. You never see it here: the light still on its way to you left before the horizon, and arrives ever later, redder and fainter.';
    }
    if (l < 0) return 'The beacon is on the far side. None of its flashes from there will ever reach you.';
  } else {
    if (ending === 'home' && time >= end) {
      return `The beacon is back. The river of space never reaches light speed here, so the beacon and its light can both swim against it. ${sight(run, time)}`;
    }
    if (turned !== undefined && time >= turned) {
      return RETURN_SPEED <= riverSpeed(0, a) && time - turned > 6
        ? `At this width the river through the throat is slower than light but still faster than the beacon can fly. Its light gets back to you, the beacon does not. ${sight(run, time)}`
        : `The beacon has turned round and flies back against the river at 98 % of light speed. ${sight(run, time)}`;
    }
    if (l < 0) return `The beacon is on the far side. ${sight(run, time)}`;
  }
  return 'The beacon falls with the river of space. Its flashes climb to you against the current, so they arrive further apart and redder.';
}

// ---- The five kinds ----

export interface Regime {
  name: string;
  /** The widths it holds for. */
  range: string;
  /** The width its button sets. */
  at: number;
  text: string;
}

export const REGIMES: readonly Regime[] = [
  {
    name: 'Black hole',
    range: 'a = 0',
    at: 0,
    text: 'The ordinary black hole. Inside the horizon space shrinks to a point, the singularity, and everything that falls in ends there.',
  },
  {
    name: 'Tunnel inside',
    range: '0 < a < 2 m',
    at: 1.2,
    text: 'From outside almost nothing has changed: the same horizon, the same dark disc. But inside, space no longer shrinks to a point. Its narrowest place is a throat 2πa around, and what falls in comes out beyond it and can never return.',
  },
  {
    name: 'One-way wormhole',
    range: 'a = 2 m',
    at: 2,
    text: 'The throat is now exactly as wide as the horizon, so the horizon sits at the narrowest place. Things can still go through, and still nothing comes back.',
  },
  {
    name: 'Two-way wormhole',
    range: '2 m < a < 3 m',
    at: 2.5,
    text: 'The throat is wider than the horizon was, so the horizon is gone. Light from the far side reaches us, and the dark disc becomes a window. It keeps its size, because its edge is set by the ring where light circles, and that ring has not moved.',
  },
  {
    name: 'Wide wormhole',
    range: 'a ≥ 3 m',
    at: 3.6,
    text: 'The throat is wider than the ring where light used to circle. Light now circles at the throat itself, and the window grows with a.',
  },
];

/** The kind of thing tunnel width `a` makes. */
export function regimeOf(a: number): Regime {
  return REGIMES[a <= 0 ? 0 : a < 2 ? 1 : a === 2 ? 2 : a < 3 ? 3 : 4];
}
