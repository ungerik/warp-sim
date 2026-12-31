// Interstellar voyage camera and flight model: inside an Alcubierre warp
// bubble (comoving frame, arXiv:gr-qc/0009013) or a conventional relativistic
// rocket (Special Relativity, no bubble), looking 360° out from the ship's
// cockpit as 3D stars stream past and a grand-design spiral galaxy looms ahead.
//
// Dynamic flight modes ('warp-voyage' and 'rocket-voyage') follow a smooth C²
// accelerate -> cruise -> decelerate -> stop timeline over VOYAGE_DURATION
// seconds, with deterministic distance d(t) = ∫ v(τ) dτ so scrubbing to any
// time always yields the exact same scene JSON and revision id.

import type { CameraPreset } from './camera';
import { clamp } from './math';
import { entityOf, type SceneFile } from './view';

export type VoyageMode = 'warp-voyage' | 'rocket-voyage' | 'manual-warp' | 'manual-rocket';
export type VoyageViewpoint = 'cockpit' | 'outside';

/** Full accelerate -> cruise -> decelerate -> arrive cycle length, in seconds. */
export const VOYAGE_DURATION = 36.0;
/** Wall-clock seconds for one full outside-camera pass across the view. */
export const OUTSIDE_CYCLE_SEC = 16.0;

/**
 * Starting distance to the spiral galaxy at d = 0, and its disk radius: also
 * the defaults of a scene file's voyage (crates/scene/src/model.rs), so keep
 * both in step.
 */
export const DEFAULT_GALAXY_DISTANCE = 72.0;
export const DEFAULT_GALAXY_RADIUS = 12.5;
/** Distance travelled from d = 0 (far approach) to arrival hover right in front of the galaxy. */
export const VOYAGE_TRAVEL = 57.5;

/** Default cruise peak speed (in units of c) for the dynamic warp voyage. */
export const DEFAULT_WARP_PEAK = 20.0;
/** Default bubble speed (c) and camera standoff distance for the outside view. */
export const DEFAULT_OUTSIDE_SPEED = 2.0;
export const DEFAULT_OUTSIDE_DISTANCE = 60.0;

export const FOV_RANGE: readonly [number, number] = [35, 120];
export const RADIUS_RANGE: readonly [number, number] = [4, 24];
export const WALL_RANGE: readonly [number, number] = [0.6, 5.0];
export const WARP_PEAK_RANGE: readonly [number, number] = [0.1, 100];
export const WARP_SPEED_RANGE: readonly [number, number] = [0, 10];
export const ROCKET_SPEED_RANGE: readonly [number, number] = [0, 0.99];
export const OUTSIDE_SPEED_RANGE: readonly [number, number] = [0.1, 20];
export const OUTSIDE_DISTANCE_RANGE: readonly [number, number] = [30, 120];

const PROFILE_CUTOFF = 2 ** -24;

const GPU_STEP_FLOOR = 64 * 2 ** -23;
const WALL_FLOOR_MARGIN = 8.0;
const WALL_CHORD = 0.25;

const DEG = Math.PI / 180;
const RAD = 180 / Math.PI;
const PITCH_LIMIT = 85;
const PROFILE_SAMPLES = 720;

export interface VoyageView {
  /** Which camera is active: inside the cockpit or at rest outside the track. */
  viewpoint: VoyageViewpoint;
  /** Horizontal look angle from forward (+x), degrees in (−180, 180]. */
  yawDeg: number;
  /** Vertical look angle from the flight plane, degrees in [−85, 85]. */
  pitchDeg: number;
  /** Vertical field of view, degrees in FOV_RANGE. */
  fovDeg: number;
  /** Flight mode: dynamic warp voyage, dynamic SR rocket, or manual speed. */
  mode: VoyageMode;
  /** Timeline position in [0, VOYAGE_DURATION] for the dynamic voyage modes. */
  timeSec: number;
  /** Peak cruise speed in units of c for the dynamic warp-voyage mode. */
  warpPeak: number;
  /** Speed in units of c for manual-warp (0..10) and manual-rocket (0..0.99). */
  manualSpeed: number;
  /** Distance along the flight path for manual modes (wraps seamlessly). */
  manualDistance: number;
  /** Outside camera horizontal look angle from broadside (+y), degrees in (−180, 180]. */
  outsideYawDeg: number;
  /** Outside camera vertical look angle from the track plane, degrees in [−85, 85]. */
  outsidePitchDeg: number;
  /** Constant warp-bubble speed in units of c for the outside camera. */
  outsideSpeed: number;
  /** Perpendicular standoff distance from the bubble's track for the outside camera. */
  outsideDistance: number;
  /** External coordinate scene time t for the outside camera (c = 1; bubble passes x = 0 at t = 0). */
  outsideTime: number;
  /** Whether the animation is actively playing. */
  playing: boolean;
  /** Warp bubble radius R (used in warp modes). */
  radius: number;
  /** Warp bubble wall thickness 1/σ (used in warp modes). */
  wall: number;
  /** Physical relativistic Doppler colour shift & Planck beaming. */
  doppler: boolean;
  /** Output extended-range HDR colours (ExtendedSrgb > 1.0) for HDR displays. */
  hdr: boolean;
  /** Non-GR camera optics: linear-HDR Karis/Jimenez bloom + 6-point diffraction spikes. */
  bloom: boolean;
  /** Non-GR camera optics: smooth HDR auto-exposure / eye adaptation. */
  autoExposure: boolean;
  /** Non-GR camera optics: subtle cos⁴ optical lens vignette. */
  vignette: boolean;
  /** Show the approaching spiral galaxy ahead. */
  galaxy: boolean;
  /** Show the 3D foreground starfield streaming past. */
  starfield: boolean;
  /** Show the validation 10° numbered grid instead of the star sky. */
  gridSky: boolean;
  /** Galaxy starting distance and radius from the scene file. */
  galaxyDistance: number;
  galaxyRadius: number;
}

export interface FlightSample {
  /** Instantaneous ship speed in units of c. */
  speed: number;
  /** Instantaneous coordinate acceleration dv/dt in c/s. */
  accel: number;
  /** Distance travelled from d = 0 along +x (interstellar units). */
  distance: number;
  /** Human-readable flight phase label. */
  phase: string;
  /** Whether this mode wraps the ship in a comoving Alcubierre warp bubble. */
  hasBubble: boolean;
}

export interface Telemetry {
  speed: number;
  accel: number;
  phase: string;
  hasBubble: boolean;
  /** Exact forward axial frequency shift g = ω_obs / ω_emit. */
  forwardShift: number;
  /** Exact rear axial frequency shift, or null when a superluminal horizon is open. */
  rearShift: number | null;
  /** Ship proper clock rate relative to distant clocks, dτ / dt. */
  clockRate: number;
  /** Whether a black rear event horizon is currently open behind the ship. */
  horizonOpen: boolean;
  /** Distance remaining to the spiral galaxy centre (interstellar units). */
  galaxyRemaining: number;
}

export interface OutsideTelemetry {
  speed: number;
  time: number;
  /** Effective standoff distance D from the track (always safely outside the bubble support). */
  distance: number;
  /** True coordinate position x_b(t) = v t of the bubble's centre at scene time t. */
  bubbleX: number;
  /** Whether the bubble moves faster than light (v > 1 c). */
  superluminal: boolean;
  /** Arrival time of the bubble centre's optical boom D √(1 − 1/v²) for v > 1, else null. */
  boomTime: number | null;
  /** Arrival time of the r = R wall midpoint's Mach cone D √(1 − 1/v²) − R for v > 1, else null. */
  wallBoomTime: number | null;
  /** Arrival time of the outer wall shell (R + 4 wall) where visible tail lensing begins, else null. */
  outerWallBoomTime: number | null;
  /** Arrival time of the support sphere (beyond which f = 0 identically), else null. */
  supportBoomTime: number | null;
  /** Mach-cone viewing angle from broadside (+y), in degrees (negative = left), for v > 1. */
  boomAngleDeg: number | null;
  /** Retarded track x-positions of the bubble centre's visible image(s) at scene time t. */
  apparentImages: number[];
  /** Human-readable phase label for the outside camera. */
  phase: string;
}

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

/** Effective outside standoff distance, kept strictly outside the bubble's support sphere. */
export function effectiveOutsideDistance(distance: number, radius: number, wall: number): number {
  return Math.max(distance, Math.ceil(bubbleSupportRadius(radius, wall) + 4));
}

/**
 * Scene-time range [tMin, tMax] for one outside pass of a bubble at speed `v`
 * past a camera at standoff `distance`. For v > 1 it opens in the calm sky
 * before the support sphere's Mach cone arrives (t_centre − r_support), passes
 * through the early outer-tail lensing and centre boom, and follows the forward
 * ring across the view; for v ≤ 1 it runs from left-edge entry to right-edge exit.
 */
export function outsideTimeRange(
  speed: number,
  distance: number,
  radius: number,
  wall = 1.8,
): readonly [number, number] {
  const v = clamp(speed, OUTSIDE_SPEED_RANGE[0], OUTSIDE_SPEED_RANGE[1]);
  const d = Math.max(distance, 1);
  const spanX = Math.max(95, 1.55 * d);
  const tExit = spanX / v + Math.hypot(spanX, d);
  let tStart: number;
  if (v > 1) {
    const boom = d * Math.sqrt(1 - 1 / (v * v));
    const rSup = bubbleSupportRadius(radius, wall);
    tStart = Math.min(boom - radius - 14, boom - rSup - 2);
  } else {
    tStart = -spanX / v + Math.hypot(spanX, d);
  }
  return [Math.floor(tStart), Math.ceil(tExit)];
}

/** Opening scene time for the outside camera: right after the optical boom for v > 1, or broadside pass for v ≤ 1. */
export function outsideDefaultTime(speed: number, distance: number): number {
  const v = clamp(speed, OUTSIDE_SPEED_RANGE[0], OUTSIDE_SPEED_RANGE[1]);
  if (v > 1) {
    const boom = distance * Math.sqrt(1 - 1 / (v * v));
    return Math.round((boom + 4) * 2) / 2;
  }
  return Math.round(distance * 2) / 2;
}

/** Exact analytical retarded-time telemetry for the outside camera. */
export function outsideTelemetryOf(view: VoyageView): OutsideTelemetry {
  const v = clamp(view.outsideSpeed, OUTSIDE_SPEED_RANGE[0], OUTSIDE_SPEED_RANGE[1]);
  const wall = Math.max(view.wall, minWallFor(view.radius, v));
  const d = effectiveOutsideDistance(view.outsideDistance, view.radius, wall);
  const t = view.outsideTime;
  const bubbleX = v * t;
  const superluminal = v > 1;
  const boomTime = superluminal ? d * Math.sqrt(1 - 1 / (v * v)) : null;
  // A sphere of radius r moving at v > 1 meets the Mach wavefront at perpendicular
  // distance r from the centre along the Mach ray, so light from it arrives r/c = r
  // earlier than the centre's boom: t(r) = D √(1 − 1/v²) − r.
  const wallBoomTime = boomTime !== null ? boomTime - view.radius : null;
  const outerWallBoomTime = boomTime !== null ? boomTime - (view.radius + 4 * wall) : null;
  const supportBoomTime = boomTime !== null ? boomTime - bubbleSupportRadius(view.radius, wall) : null;
  const boomAngleDeg = superluminal ? -Math.asin(1 / v) * RAD : null;

  // Solve t - t_ret = sqrt((v t_ret)^2 + D^2) with t_ret <= t.
  let apparentImages: number[] = [];
  if (v < 1) {
    const disc = v * v * t * t + (1 - v * v) * d * d;
    const tRet = (t - Math.sqrt(Math.max(disc, 0))) / (1 - v * v);
    apparentImages = [v * tRet];
  } else if (v === 1) {
    if (t > 0) {
      const tRet = (t * t - d * d) / (2 * t);
      apparentImages = [tRet];
    }
  } else {
    const disc = v * v * t * t - (v * v - 1) * d * d;
    if (disc >= 0 && t > 0) {
      const root = Math.sqrt(disc);
      const tPlus = (-t + root) / (v * v - 1);
      const tMinus = (-t - root) / (v * v - 1);
      apparentImages = root < 1e-6 ? [v * tPlus] : [v * tPlus, v * tMinus];
    }
  }

  let phase: string;
  if (superluminal) {
    if (outerWallBoomTime !== null && t < outerWallBoomTime) {
      phase = 'Before Mach cone — sky still calm';
    } else if (wallBoomTime !== null && t < wallBoomTime) {
      phase = 'Outer wall tail arriving — blueshifted streaks near Mach angle';
    } else if (boomTime !== null && t < boomTime) {
      phase = 'Near wall crossing Mach cone — bright arc & dark wake opening';
    } else {
      phase = 'After centre boom — forward ring sweeping right, dark wake left';
    }
  } else if (v === 1) {
    phase = t <= 0 ? 'Approaching at c — light still catching up' : t < d ? 'Approaching at c' : 'Receding past broadside';
  } else {
    const xApp = apparentImages[0] ?? 0;
    phase =
      xApp < -view.radius
        ? 'Approaching from the left (subluminal)'
        : xApp <= view.radius
          ? 'Passing broadside across the view'
          : 'Receding to the right (subluminal)';
  }

  return {
    speed: v,
    time: t,
    distance: d,
    bubbleX,
    superluminal,
    boomTime,
    wallBoomTime,
    outerWallBoomTime,
    supportBoomTime,
    boomAngleDeg,
    apparentImages,
    phase,
  };
}

/** Formats a speed in units of c without trailing zeroes (e.g. 10, 4.5, 0.95). */
export function formatC(c: number): string {
  return Number(c.toFixed(2)).toString();
}

/**
 * Thinnest wall the f32 GPU integrator accepts for a bubble of `radius` at
 * `speed` c, matching `FlatSlice::thinnest_wall` in `crates/metric/src/flat_slice.rs`
 * with a small rounding margin.
 */
export function minWallFor(radius: number, speed: number): number {
  const fastest = 1 + 2 * Math.max(speed, 0);
  const floor = ((WALL_FLOOR_MARGIN * GPU_STEP_FLOOR * radius * fastest) / WALL_CHORD) * 1.05;
  return Math.max(WALL_RANGE[0], floor);
}

function wrapDeg(deg: number): number {
  let d = ((deg + 180) % 360 + 360) % 360 - 180;
  if (d <= -180) d += 360;
  return d;
}

/** Quintic C² smootherstep on [0, 1]. */
function smootherstep(u: number): number {
  const x = clamp(u, 0, 1);
  return x * x * x * (10 + x * (-15 + 6 * x));
}

/** Derivative of smootherstep on [0, 1]. */
function smootherstepDeriv(u: number): number {
  if (u <= 0 || u >= 1) return 0;
  return 30 * u * u * (1 - u) * (1 - u);
}

/**
 * Dynamic velocity profile v(t) (units of c) and its derivative dv/dt (c/s):
 * - 0.0 .. 1.5 s:   at rest (0 c) facing the distant spiral galaxy
 * - 1.5 .. 13.5 s:  smooth C² acceleration (0 -> warpPeak c for warp; 0 -> 0.96 c for rocket)
 * - 13.5 .. 20.5 s: cruise at peak speed
 * - 20.5 .. 31.5 s: smooth C² deceleration back to 0 c
 * - 31.5 .. 36.0 s: hovering at rest right in front of the spiral galaxy
 */
function profileVelocity(
  tRaw: number,
  warp: boolean,
  warpPeak = DEFAULT_WARP_PEAK,
): { speed: number; accel: number; phase: string } {
  const t = clamp(tRaw, 0, VOYAGE_DURATION);
  const peak = warp ? clamp(warpPeak, WARP_PEAK_RANGE[0], WARP_PEAK_RANGE[1]) : 0.96;
  // Power shaping on the warp ramp keeps the subluminal 0..1 c crossing crisp
  // while scaling linearly with peak so normalized distance(t) is peak-invariant.
  const power = warp ? 2.0 : 1.0;

  if (t <= 1.5) {
    return { speed: 0, accel: 0, phase: 'At rest — departing toward spiral galaxy' };
  }
  if (t < 13.5) {
    const dur = 12.0;
    const u = (t - 1.5) / dur;
    const s = smootherstep(u);
    const ds = smootherstepDeriv(u) / dur;
    const speed = peak * s ** power;
    const accel = s > 0 ? peak * power * s ** (power - 1) * ds : 0;
    const phase = warp
      ? speed < 0.92
        ? 'Accelerating — subluminal warp'
        : speed < 1.08
          ? 'Crossing light speed (1.0 c) — rear horizon forming'
          : 'Accelerating — superluminal warp'
      : 'Accelerating — relativistic rocket (SR)';
    return { speed, accel, phase };
  }
  if (t <= 20.5) {
    const warpCruise =
      peak > 1.0
        ? `Superluminal warp cruise (${formatC(peak)} c)`
        : peak === 1.0
          ? 'Light-barrier warp cruise (1 c)'
          : `Subluminal warp cruise (${formatC(peak)} c)`;
    return {
      speed: peak,
      accel: 0,
      phase: warp ? warpCruise : 'Relativistic cruise (0.96 c, SR)',
    };
  }
  if (t < 31.5) {
    const dur = 11.0;
    const u = 1 - (t - 20.5) / dur;
    const s = smootherstep(u);
    const ds = -smootherstepDeriv(u) / dur;
    const speed = peak * s ** power;
    const accel = s > 0 ? peak * power * s ** (power - 1) * ds : 0;
    const phase = warp
      ? speed > 1.08
        ? 'Decelerating — superluminal braking'
        : speed > 0.92
          ? 'Dropping below c — rear horizon closing'
          : 'Decelerating to a stop'
      : 'Decelerating — aberration unwinding';
    return { speed, accel, phase };
  }
  return { speed: 0, accel: 0, phase: 'Arrived — hovering at rest before the galaxy' };
}

/** Precomputed exact cumulative travel tables normalised to VOYAGE_TRAVEL. */
function buildDistanceTable(warp: boolean): Float64Array {
  const raw = new Float64Array(PROFILE_SAMPLES + 1);
  const dt = VOYAGE_DURATION / PROFILE_SAMPLES;
  for (let i = 1; i <= PROFILE_SAMPLES; i++) {
    const v0 = profileVelocity((i - 1) * dt, warp).speed;
    const vm = profileVelocity((i - 0.5) * dt, warp).speed;
    const v1 = profileVelocity(i * dt, warp).speed;
    raw[i] = raw[i - 1] + (dt / 6) * (v0 + 4 * vm + v1);
  }
  const total = raw[PROFILE_SAMPLES] || 1;
  const scale = VOYAGE_TRAVEL / total;
  for (let i = 0; i <= PROFILE_SAMPLES; i++) raw[i] *= scale;
  return raw;
}

const WARP_DIST_TABLE = buildDistanceTable(true);
const ROCKET_DIST_TABLE = buildDistanceTable(false);

/** Exact deterministic distance along +x at timeline time `t` in [0, VOYAGE_DURATION]. */
export function voyageDistanceAt(tRaw: number, warp: boolean): number {
  const table = warp ? WARP_DIST_TABLE : ROCKET_DIST_TABLE;
  const t = clamp(tRaw, 0, VOYAGE_DURATION);
  const pos = (t / VOYAGE_DURATION) * PROFILE_SAMPLES;
  const i = Math.min(Math.floor(pos), PROFILE_SAMPLES - 1);
  const f = pos - i;
  return table[i] * (1 - f) + table[i + 1] * f;
}

/** The timeline instant in the acceleration phase where warp-voyage hits `targetSpeed` c. */
export function warpTimeForSpeed(targetSpeed: number, warpPeak = DEFAULT_WARP_PEAK): number {
  let lo = 1.5;
  let hi = 13.5;
  for (let i = 0; i < 40; i++) {
    const mid = 0.5 * (lo + hi);
    if (profileVelocity(mid, true, warpPeak).speed < targetSpeed) lo = mid;
    else hi = mid;
  }
  return 0.5 * (lo + hi);
}

/** Instantaneous flight state (speed, acceleration, distance, phase) for `view`. */
export function flightState(view: VoyageView): FlightSample {
  if (view.mode === 'warp-voyage' || view.mode === 'rocket-voyage') {
    const warp = view.mode === 'warp-voyage';
    const { speed, accel, phase } = profileVelocity(view.timeSec, warp, view.warpPeak);
    const scale = view.galaxyDistance / DEFAULT_GALAXY_DISTANCE;
    return {
      speed,
      accel,
      distance: voyageDistanceAt(view.timeSec, warp) * scale,
      phase,
      hasBubble: warp,
    };
  }
  const hasBubble = view.mode === 'manual-warp';
  const speed = clamp(
    view.manualSpeed,
    0,
    hasBubble ? WARP_SPEED_RANGE[1] : ROCKET_SPEED_RANGE[1],
  );
  const phase =
    speed === 0
      ? 'At rest (0 c)'
      : hasBubble
        ? speed < 1
          ? `Subluminal warp (${speed.toFixed(2)} c)`
          : speed === 1
            ? 'Light barrier (1.00 c)'
            : `Superluminal warp (${speed.toFixed(2)} c)`
        : `Relativistic flight (${speed.toFixed(2)} c, SR)`;
  return {
    speed,
    accel: 0,
    distance: view.manualDistance,
    phase,
    hasBubble,
  };
}

/** Exact analytical physics telemetry for the cockpit readout. */
export function telemetryOf(view: VoyageView): Telemetry {
  const f = flightState(view);
  const v = f.speed;
  const horizonOpen = f.hasBubble && v >= 1.0;
  const forwardShift = f.hasBubble
    ? 1 + v
    : Math.sqrt((1 + v) / Math.max(1 - v, 1e-9));
  const rearShift = f.hasBubble
    ? v >= 1.0
      ? null
      : 1 - v
    : Math.sqrt(Math.max(1 - v, 0) / (1 + v));
  const clockRate = f.hasBubble ? 1.0 : Math.sqrt(Math.max(1 - v * v, 0));
  const galaxyRemaining = Math.max(0, view.galaxyDistance - f.distance);
  return {
    speed: v,
    accel: f.accel,
    phase: f.phase,
    hasBubble: f.hasBubble,
    forwardShift,
    rearShift,
    clockRate,
    horizonOpen,
    galaxyRemaining,
  };
}

/** Top of the cockpit HUD's speed bar, in units of c. */
export const HUD_SPEED_MAX = 20;

export interface SpeedGauge {
  /**
   * The readout: the speed with one digit after the point, without the unit,
   * rounded to the nearest tenth, except that a speed below light speed
   * never reads 1.0: a rocket at 0.96 or 0.99 c reads 0.9.
   */
  text: string;
  /** How full the bar is, from 0 c (0) to HUD_SPEED_MAX (1). */
  level: number;
  /**
   * The readout is past the top of the bar (the cruise speed can reach
   * 100 c): judged on the readout, so 20.0 c never pulses.
   */
  over: boolean;
}

/** The cockpit HUD's speed readout and bar for `speed` c. */
export function speedGauge(speed: number): SpeedGauge {
  const v = Number.isFinite(speed) ? Math.max(speed, 0) : 0;
  const tenths = v < 1 ? Math.min(Math.round(v * 10), 9) : Math.round(v * 10);
  return {
    text: (tenths / 10).toFixed(1),
    level: Math.min(v / HUD_SPEED_MAX, 1),
    over: tenths > HUD_SPEED_MAX * 10,
  };
}

/** The eye's band, as the renderer's spectral tables bound it, in nm. */
export const VISIBLE_NM: readonly [number, number] = [380, 740];
/** The speed of light in nm·THz: a wavelength in nm is SPEED_OF_LIGHT_NM_THZ / ν THz. */
const SPEED_OF_LIGHT_NM_THZ = 299_792.458;
/** Visible frequencies, low (red) to high (violet), in THz. */
export const VISIBLE_THZ: readonly [number, number] = [
  SPEED_OF_LIGHT_NM_THZ / VISIBLE_NM[1],
  SPEED_OF_LIGHT_NM_THZ / VISIBLE_NM[0],
];
/**
 * The largest forward frequency ratio on the HUD's spectrum scale: the warp
 * bubble's g = 1 + v at HUD_SPEED_MAX. The scale spans every source
 * frequency seen as visible light straight ahead from rest to that speed.
 */
export const HUD_SHIFT_MAX = 1 + HUD_SPEED_MAX;
/** The spectrum scale's ends in THz: the top (infrared) and the bottom (violet). */
export const HUD_SPECTRUM_THZ: readonly [number, number] = [
  VISIBLE_THZ[0] / HUD_SHIFT_MAX,
  VISIBLE_THZ[1],
];

/**
 * Where a frequency `thz` sits on the HUD's spectrum scale, from 0 at the
 * bottom (violet, HUD_SPECTRUM_THZ[1]) to 1 at the top (HUD_SPECTRUM_THZ[0]).
 * The scale is logarithmic, so a frequency shift moves the visible window
 * without stretching it.
 */
export function spectrumPosition(thz: number): number {
  const [lo, hi] = HUD_SPECTRUM_THZ;
  return Math.log(hi / thz) / Math.log(hi / lo);
}

export interface SpectrumWindow {
  /** Source frequencies seen as visible light straight ahead, low to high, in THz. */
  thz: [number, number];
  /** The readout: that band's low and high ends, three significant digits each, without the unit. */
  labels: [string, string];
  /** The window's bottom and top on the scale (spectrumPosition), held inside it. */
  from: number;
  to: number;
  /**
   * The shift is past the scale's top: judged like the speed readout, on the
   * warp speed the shift means (g = 1 + v), so the window pulses with the
   * speed bar and never while the readout says 20.0 c.
   */
  over: boolean;
}

function threeDigits(x: number): string {
  return Number(x.toPrecision(3)).toString();
}

/**
 * The source frequencies a forward frequency ratio `shift` (g = ν_seen /
 * ν_emitted) brings into the visible band: ν_emitted = ν_seen / g. Above 1
 * the window slides from the visible band into the infrared.
 */
export function spectrumWindow(shift: number): SpectrumWindow {
  const g = Number.isFinite(shift) && shift > 0 ? shift : 1;
  const thz: [number, number] = [VISIBLE_THZ[0] / g, VISIBLE_THZ[1] / g];
  const span = spectrumPosition(VISIBLE_THZ[0]);
  const from = clamp(spectrumPosition(thz[1]), 0, 1 - span);
  return {
    thz,
    labels: [threeDigits(thz[0]), threeDigits(thz[1])],
    from,
    to: from + span,
    over: speedGauge(g - 1).over,
  };
}

/** The frequency ratio the HUD shows straight ahead: g, or 1 with the Doppler shift off. */
export function hudShift(view: VoyageView): number {
  return view.doppler ? telemetryOf(view).forwardShift : 1;
}

/** Advances the view by `dtSec` seconds of wall-clock animation time. */
export function advanceVoyage(view: VoyageView, dtSec: number): VoyageView {
  if (!view.playing || !(dtSec > 0)) return view;
  const dt = Math.min(dtSec, 0.1);
  if (view.viewpoint === 'outside') {
    const wall = Math.max(view.wall, minWallFor(view.radius, view.outsideSpeed));
    const d = effectiveOutsideDistance(view.outsideDistance, view.radius, wall);
    const [tMin, tMax] = outsideTimeRange(view.outsideSpeed, d, view.radius, wall);
    const span = Math.max(tMax - tMin, 1);
    const dtScene = (span / OUTSIDE_CYCLE_SEC) * dt;
    const raw = view.outsideTime + dtScene;
    const nextTime = raw > tMax ? tMin + ((raw - tMin) % span) : raw;
    return { ...view, outsideTime: nextTime };
  }
  if (view.mode === 'warp-voyage' || view.mode === 'rocket-voyage') {
    const nextTime = (view.timeSec + dt) % VOYAGE_DURATION;
    return { ...view, timeSec: nextTime };
  }
  // Manual mode: travel along +x proportionally to speed, wrapping gracefully
  // after approaching close to the spiral galaxy so the stars & galaxy keep
  // streaming smoothly.
  const f = flightState(view);
  const rate = 0.85 * f.speed; // interstellar units per second per c
  if (rate <= 0) return view;
  const maxDist = view.galaxyDistance * (VOYAGE_TRAVEL / DEFAULT_GALAXY_DISTANCE);
  const nextDist = (view.manualDistance + rate * dt) % maxDist;
  return { ...view, manualDistance: nextDist };
}

function finiteOr(value: number, fallback: number): number {
  return Number.isFinite(value) ? value : fallback;
}

export function clampView(view: VoyageView): VoyageView {
  const hasBubble = view.mode === 'warp-voyage' || view.mode === 'manual-warp';
  const radius = clamp(finiteOr(view.radius, 10.0), RADIUS_RANGE[0], RADIUS_RANGE[1]);
  const wall = clamp(finiteOr(view.wall, 1.8), WALL_RANGE[0], WALL_RANGE[1]);
  const outsideSpeed = clamp(
    finiteOr(view.outsideSpeed, DEFAULT_OUTSIDE_SPEED),
    OUTSIDE_SPEED_RANGE[0],
    OUTSIDE_SPEED_RANGE[1],
  );
  const outsideDistance = clamp(
    finiteOr(view.outsideDistance, DEFAULT_OUTSIDE_DISTANCE),
    OUTSIDE_DISTANCE_RANGE[0],
    OUTSIDE_DISTANCE_RANGE[1],
  );
  const effWall = Math.max(wall, minWallFor(radius, outsideSpeed));
  const effDist = effectiveOutsideDistance(outsideDistance, radius, effWall);
  const [tMin, tMax] = outsideTimeRange(outsideSpeed, effDist, radius, effWall);
  return {
    ...view,
    viewpoint: view.viewpoint === 'outside' ? 'outside' : 'cockpit',
    yawDeg: wrapDeg(finiteOr(view.yawDeg, 0)),
    pitchDeg: clamp(finiteOr(view.pitchDeg, 0), -PITCH_LIMIT, PITCH_LIMIT),
    fovDeg: clamp(finiteOr(view.fovDeg, 75), FOV_RANGE[0], FOV_RANGE[1]),
    timeSec: clamp(finiteOr(view.timeSec, 0), 0, VOYAGE_DURATION),
    warpPeak: clamp(
      finiteOr(view.warpPeak, DEFAULT_WARP_PEAK),
      WARP_PEAK_RANGE[0],
      WARP_PEAK_RANGE[1],
    ),
    manualSpeed: clamp(
      finiteOr(view.manualSpeed, 0),
      0,
      hasBubble ? WARP_SPEED_RANGE[1] : ROCKET_SPEED_RANGE[1],
    ),
    manualDistance: Math.max(0, finiteOr(view.manualDistance, 0)),
    outsideYawDeg: wrapDeg(finiteOr(view.outsideYawDeg, 0)),
    outsidePitchDeg: clamp(finiteOr(view.outsidePitchDeg, 0), -PITCH_LIMIT, PITCH_LIMIT),
    outsideSpeed,
    outsideDistance,
    outsideTime: clamp(finiteOr(view.outsideTime, outsideDefaultTime(outsideSpeed, effDist)), tMin, tMax),
    radius,
    wall,
  };
}

export function look(view: VoyageView, dYawDeg: number, dPitchDeg: number): VoyageView {
  if (view.viewpoint === 'outside') {
    return clampView({
      ...view,
      outsideYawDeg: view.outsideYawDeg + dYawDeg,
      outsidePitchDeg: view.outsidePitchDeg + dPitchDeg,
    });
  }
  return clampView({
    ...view,
    yawDeg: view.yawDeg + dYawDeg,
    pitchDeg: view.pitchDeg + dPitchDeg,
  });
}

export function withFov(view: VoyageView, fovDeg: number): VoyageView {
  return clampView({ ...view, fovDeg });
}

interface RawVoyage {
  kind?: string;
  id?: string;
  velocity?: [number, number, number];
  distance?: number;
  doppler?: boolean;
  hdr?: boolean;
  bloom?: boolean;
  auto_exposure?: boolean;
  vignette?: boolean;
  galaxy?: boolean;
  starfield?: boolean;
  galaxy_distance?: number;
  galaxy_radius?: number;
}

interface RawBubble {
  kind?: string;
  id?: string;
  centre?: [number, number, number];
  radius?: number;
  wall?: number;
  speed?: number;
  direction?: [number, number, number];
  clock_rate?: number;
}

/** Whether the page's media match `query`: false where there is no `matchMedia` (outside a browser). */
export function mediaMatches(query: string): boolean {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia(query).matches;
}

/** Reads the opening view from `voyage.json` so the live render begins seamlessly from the poster. */
export function viewOfScene(file: SceneFile): VoyageView {
  const c = file.camera;
  const dx = c.look_at[0] - c.position[0];
  const dy = c.look_at[1] - c.position[1];
  const dz = c.look_at[2] - c.position[2];
  if (
    !Number.isFinite(dx) ||
    !Number.isFinite(dy) ||
    !Number.isFinite(dz) ||
    !Number.isFinite(c.vertical_fov_deg)
  ) {
    throw new Error('voyage scene camera has non-finite direction or field of view');
  }
  const horiz = Math.hypot(dx, dy);
  const yawDeg = horiz > 0 ? Math.atan2(dy, dx) * RAD : 0;
  const pitchDeg = Math.atan2(dz, horiz) * RAD;

  const rawVoyage = entityOf<RawVoyage>(file, 'voyage');
  const rawBubble = entityOf<RawBubble>(file, 'warp_bubble');
  const vx = rawVoyage?.velocity?.[0] ?? 2.0;
  const speed = Math.hypot(vx, rawVoyage?.velocity?.[1] ?? 0, rawVoyage?.velocity?.[2] ?? 0);
  const galaxyDistance = rawVoyage?.galaxy_distance ?? DEFAULT_GALAXY_DISTANCE;
  const galaxyRadius = rawVoyage?.galaxy_radius ?? DEFAULT_GALAXY_RADIUS;
  if (
    !Number.isFinite(speed) ||
    !Number.isFinite(galaxyDistance) ||
    !Number.isFinite(galaxyRadius) ||
    (rawVoyage?.distance !== undefined && !Number.isFinite(rawVoyage.distance)) ||
    (rawBubble?.radius !== undefined && !Number.isFinite(rawBubble.radius)) ||
    (rawBubble?.wall !== undefined && !Number.isFinite(rawBubble.wall))
  ) {
    throw new Error('voyage scene entity has non-finite numeric parameter');
  }

  // Match the poster's speed (2.0 c) on the dynamic warp-voyage ramp unless
  // prefers-reduced-motion asks to open paused.
  const reducedMotion = mediaMatches('(prefers-reduced-motion: reduce)');
  const displayHdr = mediaMatches('(dynamic-range: high)');
  const startTime = rawBubble ? warpTimeForSpeed(speed) : 0;

  return clampView({
    viewpoint: 'cockpit',
    yawDeg,
    pitchDeg,
    fovDeg: c.vertical_fov_deg,
    mode: rawBubble ? 'warp-voyage' : 'rocket-voyage',
    timeSec: startTime,
    warpPeak: DEFAULT_WARP_PEAK,
    manualSpeed: speed,
    manualDistance: rawVoyage?.distance ?? 0,
    outsideYawDeg: 0,
    outsidePitchDeg: 0,
    outsideSpeed: DEFAULT_OUTSIDE_SPEED,
    outsideDistance: DEFAULT_OUTSIDE_DISTANCE,
    outsideTime: outsideDefaultTime(DEFAULT_OUTSIDE_SPEED, DEFAULT_OUTSIDE_DISTANCE),
    playing: !reducedMotion,
    radius: rawBubble?.radius ?? 10.0,
    wall: rawBubble?.wall ?? 1.8,
    doppler: rawVoyage?.doppler ?? true,
    hdr: rawVoyage?.hdr ?? displayHdr,
    bloom: rawVoyage?.bloom ?? false,
    autoExposure: rawVoyage?.auto_exposure ?? false,
    vignette: rawVoyage?.vignette ?? false,
    galaxy: rawVoyage?.galaxy ?? true,
    starfield: rawVoyage?.starfield ?? true,
    gridSky: file.sky?.pattern === 'numbered_grid',
    galaxyDistance,
    galaxyRadius,
  });
}

/** Builds the canonical scene JSON for `view` at `width`×`height`. */
export function sceneFor(base: SceneFile, view: VoyageView, width: number, height: number): string {
  if (view.viewpoint === 'outside') {
    const v = clamp(view.outsideSpeed, OUTSIDE_SPEED_RANGE[0], OUTSIDE_SPEED_RANGE[1]);
    const wall = Math.max(view.wall, minWallFor(view.radius, v));
    const d = effectiveOutsideDistance(view.outsideDistance, view.radius, wall);
    const t = view.outsideTime;
    const yaw = view.outsideYawDeg * DEG;
    const pitch = view.outsidePitchDeg * DEG;
    const cp = Math.cos(pitch);
    // Straight ahead is broadside across the track (+y); positive yaw turns right (+x).
    const camPos: [number, number, number] = [-v * t, -d, 0];
    const lookAt: [number, number, number] = [
      camPos[0] + cp * Math.sin(yaw),
      camPos[1] + cp * Math.cos(yaw),
      camPos[2] + Math.sin(pitch),
    ];
    const rSky = Math.max(base.sky?.r_sky ?? 10000, Math.hypot(camPos[0], camPos[1], camPos[2]) + 2000);
    const scene = {
      ...base,
      entities: [
        {
          kind: 'warp_bubble',
          id: 'bubble',
          centre: [0, 0, 0],
          radius: view.radius,
          wall,
          speed: v,
          direction: [1, 0, 0],
          clock_rate: 1,
        },
        {
          kind: 'voyage',
          id: 'flight',
          velocity: [v, 0, 0],
          distance: 0,
          doppler: view.doppler,
          hdr: view.hdr,
          bloom: view.bloom,
          auto_exposure: view.autoExposure,
          vignette: view.vignette,
          galaxy: view.galaxy,
          starfield: false,
          outside: true,
          galaxy_distance: view.galaxyDistance,
          galaxy_radius: view.galaxyRadius,
        },
      ],
      camera: {
        ...base.camera,
        time: t,
        position: camPos,
        look_at: lookAt,
        up: [0, 0, 1],
        vertical_fov_deg: view.fovDeg,
        width,
        height,
      },
      sky: {
        ...(base.sky ?? { r_sky: 10000 }),
        r_sky: rSky,
        pattern: view.gridSky ? 'numbered_grid' : 'stars',
      },
    };
    return JSON.stringify(scene);
  }

  const f = flightState(view);
  const yaw = view.yawDeg * DEG;
  const pitch = view.pitchDeg * DEG;
  const cp = Math.cos(pitch);
  // In pure Special Relativity (no warp bubble), the boosted flat-slice metric
  // has g_00 = -(1 - v^2), so projecting a coordinate direction into the static
  // observer's rest space stretches the longitudinal X component by gamma.
  // Scaling lookAt[0] by 1/gamma = sqrt(1 - v^2) makes the camera aim at the
  // exact physical (yawDeg, pitchDeg) in the rocket's orthonormal rest frame.
  const invGamma = f.hasBubble ? 1 : Math.sqrt(Math.max(1 - f.speed * f.speed, 1e-12));
  const lookAt: [number, number, number] = [
    cp * Math.cos(yaw) * invGamma,
    cp * Math.sin(yaw),
    Math.sin(pitch),
  ];

  const entities: Record<string, unknown>[] = [];
  if (f.hasBubble) {
    entities.push({
      kind: 'warp_bubble',
      id: 'bubble',
      centre: [0, 0, 0],
      radius: view.radius,
      wall: Math.max(view.wall, minWallFor(view.radius, f.speed)),
      speed: f.speed,
      direction: [1, 0, 0],
      clock_rate: 1,
    });
  }
  entities.push({
    kind: 'voyage',
    id: 'flight',
    velocity: [f.speed, 0, 0],
    distance: f.distance,
    doppler: view.doppler,
    hdr: view.hdr,
    bloom: view.bloom,
    auto_exposure: view.autoExposure,
    vignette: view.vignette,
    galaxy: view.galaxy,
    starfield: view.starfield,
    galaxy_distance: view.galaxyDistance,
    galaxy_radius: view.galaxyRadius,
  });

  const scene = {
    ...base,
    entities,
    camera: {
      ...base.camera,
      position: [0, 0, 0],
      look_at: lookAt,
      up: [0, 0, 1],
      vertical_fov_deg: view.fovDeg,
      width,
      height,
    },
    sky: {
      ...(base.sky ?? { r_sky: 10000 }),
      pattern: view.gridSky ? 'numbered_grid' : 'stars',
    },
  };
  return JSON.stringify(scene);
}

/** Look-around camera presets for cockpit or outside viewpoint. */
export function presetsFor(start: VoyageView, view?: VoyageView): CameraPreset<VoyageView>[] {
  if (view?.viewpoint === 'outside') {
    const aimOut = (outsideYawDeg: number, outsidePitchDeg: number) => (v: VoyageView) =>
      clampView({ ...v, outsideYawDeg, outsidePitchDeg });
    const t = outsideTelemetryOf(view);
    return [
      {
        name: 'Broadside (0°)',
        description:
          'Looking straight across the warp bubble’s track: watch it cross in front of the Milky Way and spiral galaxy from left to right.',
        apply: aimOut(0, 0),
      },
      {
        name: t.superluminal ? 'Optical boom' : 'Closest pass',
        description: t.superluminal
          ? 'Jump just after the centre boom arrives: a bright forward-moving bubble ring sweeps right while a wide dark band (mostly redshifted starlight around a narrow trapped core) stretches left.'
          : 'Jump to the instant the passing bubble’s light crosses dead centre in front of the camera.',
        apply: (v) => {
          const ot = outsideTelemetryOf(v);
          const boomTime = ot.boomTime !== null ? Math.round((ot.boomTime + 4) * 2) / 2 : ot.distance;
          const boomYaw = ot.boomAngleDeg !== null ? Math.round(ot.boomAngleDeg * 0.5) : 0;
          return clampView({
            ...v,
            outsideYawDeg: boomYaw,
            outsidePitchDeg: 0,
            outsideTime: boomTime,
          });
        },
      },
      {
        name: 'Incoming (−35°)',
        description:
          'Looking left along the incoming track: above 1 c, the time-reversed second image recedes into the distance here.',
        apply: aimOut(-35, 0),
      },
      {
        name: 'Outgoing (+35°)',
        description:
          'Looking right along the outgoing track as the forward image of the warp bubble races away.',
        apply: aimOut(35, 0),
      },
    ];
  }
  const aim = (yawDeg: number, pitchDeg: number) => (v: VoyageView) =>
    clampView({ ...v, yawDeg, pitchDeg });
  return [
    {
      name: 'Forward cockpit',
      description: 'Looking straight ahead through the front of the warp bubble toward the approaching spiral galaxy (blueshifted by 1 + v).',
      apply: aim(start.yawDeg, start.pitchDeg),
    },
    {
      name: 'Quarter bow (45°)',
      description: 'Looking 45° off the nose: passing 3D stars sweep outward and bend through the bubble wall.',
      apply: aim(45, 0),
    },
    {
      name: 'Side window (90°)',
      description: 'Looking abeam: stars transition from blue ahead to crimson behind across the bubble wall.',
      apply: aim(90, 0),
    },
    {
      name: 'Horizon rim (135°)',
      description: 'Looking back across the rear quadrant: above 1 c, stars stretch into deep red arcs around the edge of the superluminal horizon.',
      apply: aim(135, 0),
    },
    {
      name: 'Rear view (180°)',
      description: 'Looking straight astern: below 1 c you see redshifted stars (1 − v); the instant you cross 1 c, a black superluminal event horizon opens behind the ship.',
      apply: aim(180, 0),
    },
  ];
}

export const MODE_OPTIONS: readonly { id: VoyageMode; label: string; description: string }[] = [
  {
    id: 'warp-voyage',
    label: 'Warp voyage (0 → 20 c → 0)',
    description: 'Smoothly accelerates from rest across light speed to 20 c in an Alcubierre warp bubble, then brakes to a stop right before the spiral galaxy.',
  },
  {
    id: 'rocket-voyage',
    label: 'Relativistic rocket (0 → 0.96 c → 0)',
    description: 'Same journey with no warp bubble (Special Relativity): watch Lorentz aberration shrink and blueshift the galaxy as you accelerate, then bloom it open as you brake.',
  },
  {
    id: 'manual-warp',
    label: 'Manual warp (0–10 c)',
    description: 'Set any subluminal, luminal, or superluminal speed inside the warp bubble while flying continuously through the 3D starfield.',
  },
  {
    id: 'manual-rocket',
    label: 'Manual rocket (SR, 0–0.99 c)',
    description: 'Set any subluminal speed in flat space to compare Special Relativity aberration and Doppler shift directly against the warp bubble.',
  },
];

export const MANUAL_SPEED_PRESETS: readonly { label: string; speed: number; warpOnly?: boolean }[] = [
  { label: '0 c', speed: 0 },
  { label: '0.5 c', speed: 0.5 },
  { label: '0.9 c', speed: 0.9 },
  { label: '0.99 c', speed: 0.99 },
  { label: '1.0 c', speed: 1.0, warpOnly: true },
  { label: '2 c', speed: 2.0, warpOnly: true },
  { label: '5 c', speed: 5.0, warpOnly: true },
  { label: '10 c', speed: 10.0, warpOnly: true },
];

export const OUTSIDE_SPEED_PRESETS: readonly { label: string; speed: number }[] = [
  { label: '0.5 c', speed: 0.5 },
  { label: '0.9 c', speed: 0.9 },
  { label: '1.0 c', speed: 1.0 },
  { label: '2 c', speed: 2.0 },
  { label: '5 c', speed: 5.0 },
  { label: '10 c', speed: 10.0 },
];
