// The camera and orbit model of the gravitational-wave demo
// (gravitational-wave.html): two equal black holes circle each other and send
// a wave outward through a layer of the cubic dot lattice. The formulas are
// crates/metric/src/binary_wave.rs's, which has their sources and tests; the
// picture is crates/render/shaders/env_lattice_wave.wgsl's. Lengths and times
// are in units of the pair's total mass M.
//
// Pure functions, unit tested in tests/unit/wave.test.ts.

import { mediaMatches } from './lattice';
import { clamp } from './math';
import {
  clampView as clampOrbitView,
  entityOf,
  type Limits,
  limitsForScene,
  poseOf,
  type Preset,
  type SceneFile,
  type View,
  viewOfScene,
} from './view';

export const WAVE_FOV_RANGE = [30, 100] as const;
/** Up to 12 M the lattice spans at least two and a half wavelengths. */
export const SEPARATION_RANGE = [6, 12] as const;
export const MAGNIFICATION_RANGE = [0, 120] as const;
export const SPACING_RANGE = [12, 30] as const;
/** A shrinking orbit starts far enough out to have somewhere to go. */
export const separationRange = (inspiral: boolean): readonly [number, number] =>
  inspiral ? [7, SEPARATION_RANGE[1]] : SEPARATION_RANGE;
/** Playback, in M of the pair's time per second. */
export const SPEED_RANGE = [5, 120] as const;
export const DEFAULT_SPEED = 40;
/** How near and far the camera may go, in M. */
export const CAMERA_RANGE = [30, 1500] as const;
/** Where a shrinking orbit is stopped (binary_wave::LAST_SEPARATION). */
export const LAST_SEPARATION = 6;
/** How close to folding the lattice may be drawn (scene::MAX_WAVE_FOLD). */
export const MAX_WAVE_FOLD = 0.6;
/** GM/c³ of the Sun, in seconds. */
export const SUN_SECONDS = 4.925491e-6;

export interface WaveView extends View {
  /** The holes' distance at time 0, in M. */
  separation: number;
  /** The pair's time, in M: within one orbit, or up to a shrinking orbit's end. */
  time: number;
  /** How many times larger the reader asks the wave to be drawn (`drawnMagnification`). */
  magnification: number;
  /** Cube edge length, in M. */
  spacing: number;
  /** The lattice's outer radius, in M. */
  extent: number;
  dotsPerEdge: number;
  /** Whether the orbit shrinks as the wave carries energy away. */
  inspiral: boolean;
  /** Whether the undisturbed lattice shows faintly beside the moving one. */
  reference: boolean;
  /** Whether colour shows stretch and squeeze. */
  strainColor: boolean;
  /** Playback, in M per second. */
  speed: number;
  playing: boolean;
}

interface WaveBlock {
  total_mass?: number;
  separation?: number;
  magnification?: number;
  slab?: number;
  reference?: boolean;
  inspiral?: boolean;
}

interface WaveLattice {
  kind: 'lattice';
  spacing?: number;
  extent?: number;
  phase?: number;
  speed_color?: boolean;
  dots_per_edge?: number;
  wave?: WaveBlock;
  [key: string]: unknown;
}

/** The orbital angular frequency at separation `d`: Ω² = M/d³. */
const omegaAt = (d: number) => d ** -1.5;

type Orbit = Pick<WaveView, 'separation' | 'inspiral'>;

/** The time two shrinking point masses take to merge: 5d⁴/64 M. */
export const mergerTime = (d: number) => (5 * d ** 4) / 64;

const lastFraction = (d: number) => Math.min((LAST_SEPARATION / d) ** 4, 1);

/** The timeline's length: one orbit, or the shrinking orbit up to its stop at 6 M. */
export function timelineEnd({ separation, inspiral }: Orbit): number {
  if (!inspiral) return (2 * Math.PI) / omegaAt(separation);
  return mergerTime(separation) * (1 - lastFraction(separation));
}

/** The holes' distance at time `t`. */
export function separationAt({ separation, inspiral }: Orbit, t: number): number {
  if (!inspiral) return separation;
  const left = Math.max(1 - t / mergerTime(separation), lastFraction(separation));
  return separation * left ** 0.25;
}

/** The wavelength sent out at separation `d`: half an orbit at light speed. */
export const wavelengthAt = (d: number) => Math.PI / omegaAt(d);

/** Each hole's speed, in c: Ω d/2. */
export const holeSpeedAt = (d: number) => (omegaAt(d) * d) / 2;

/** The strain's amplitude at distance `r` above the orbit: M²/(d r). */
export const strainAt = (d: number, r: number) => 1 / (d * r);

/**
 * The true strain now, one wavelength above the pair. That part of the wave
 * left the pair one wavelength's travel ago, when a shrinking orbit was wider.
 */
export function strainOneWavelengthUp(orbit: Orbit, time: number): number {
  const lambda = wavelengthAt(separationAt(orbit, time));
  return strainAt(separationAt(orbit, time - lambda), lambda);
}

/** The wave's frequency in hertz for a pair of `suns` solar masses in all. */
export const frequencyHz = (d: number, suns: number) => omegaAt(d) / Math.PI / (suns * SUN_SECONDS);

/** The most the wave may be magnified before the drawn lattice nears folding. */
export function magnificationLimit({ separation, inspiral }: Orbit): number {
  const d = inspiral ? Math.min(separation, LAST_SEPARATION) : separation;
  // binary_wave::max_shear: 2Ω · 3/2 · M²/(2d).
  return MAX_WAVE_FOLD / (1.5 * d ** -2.5);
}

/** The magnification the picture uses: the reader's, lowered where it would fold the lattice. */
export function drawnMagnification(view: WaveView): number {
  return Math.min(view.magnification, Math.floor(magnificationLimit(view)));
}

/** The magnifications the reader can ask for at this orbit. */
export const magnificationRange = (orbit: Orbit): readonly [number, number] => [
  MAGNIFICATION_RANGE[0],
  Math.min(MAGNIFICATION_RANGE[1], Math.floor(magnificationLimit(orbit))),
];

export function waveLimits(scene: SceneFile): Limits {
  const base = limitsForScene(scene);
  return { near: CAMERA_RANGE[0], far: Math.min(base.far, CAMERA_RANGE[1]), fov: WAVE_FOV_RANGE };
}

const bounded = (v: number, [lo, hi]: readonly [number, number], digits: number) =>
  Number(clamp(Number.isFinite(v) ? v : lo, lo, hi).toFixed(digits));

export function clampWaveView(view: WaveView, limits: Limits): WaveView {
  const next = {
    ...clampOrbitView(view, limits),
    separation: bounded(view.separation, separationRange(view.inspiral), 1),
    magnification: bounded(view.magnification, MAGNIFICATION_RANGE, 0),
    spacing: bounded(view.spacing, SPACING_RANGE, 0),
    speed: bounded(view.speed, SPEED_RANGE, 0),
  };
  return { ...next, time: clamp(Number.isFinite(view.time) ? view.time : 0, 0, timelineEnd(next)) };
}

/**
 * `view` with another orbit, at the same place on its timeline: a steady
 * orbit's holes stay at their angle while the reader moves them apart.
 */
export function withOrbit(view: WaveView, orbit: Partial<Orbit>, limits: Limits): WaveView {
  const before = timelineEnd(view);
  const next = clampWaveView({ ...view, ...orbit }, limits);
  const share = next.inspiral === view.inspiral && before > 0 ? view.time / before : 0;
  return { ...next, time: share * timelineEnd(next) };
}

/** The timeline slider's step, in M. */
export const TIME_STEP = 0.5;

/**
 * `view` paused at the timeline slider's `value`. The last stop of a slider
 * that counts in steps lies short of the timeline's end, and means the end.
 */
export function scrubTo(view: WaveView, value: number, limits: Limits): WaveView {
  const end = timelineEnd(view);
  return clampWaveView({ ...view, time: value + TIME_STEP > end ? end : value, playing: false }, limits);
}

/** Whether a shrinking orbit has reached the point where the formulas stop. */
export const atEnd = (view: WaveView) => view.inspiral && view.time >= timelineEnd(view) - 1e-6;

/** `view` after `dtSec` real seconds of playback. */
export function advanceWave(view: WaveView, dtSec: number): WaveView {
  if (!view.playing) return view;
  const end = timelineEnd(view);
  const time = view.time + clamp(dtSec, 0, 0.1) * view.speed;
  if (!view.inspiral) return { ...view, time: time % end };
  return time >= end ? { ...view, time: end, playing: false } : { ...view, time };
}

/** Play or pause; a shrinking orbit at its end starts again. */
export function togglePlaying(view: WaveView): WaveView {
  return { ...view, playing: !view.playing, time: !view.playing && atEnd(view) ? 0 : view.time };
}

const latticeOf = (scene: SceneFile) => entityOf<WaveLattice>(scene, 'lattice');

export function viewOfWaveScene(scene: SceneFile): WaveView {
  const lattice = latticeOf(scene);
  const wave = lattice?.wave ?? {};
  return {
    ...viewOfScene(scene),
    separation: wave.separation ?? 10,
    time: lattice?.phase ?? 0,
    magnification: wave.magnification ?? 60,
    spacing: lattice?.spacing ?? 20,
    extent: lattice?.extent ?? 330,
    dotsPerEdge: lattice?.dots_per_edge ?? 10,
    inspiral: wave.inspiral === true,
    reference: wave.reference !== false,
    strainColor: lattice?.speed_color !== false,
    speed: DEFAULT_SPEED,
    playing: !mediaMatches('(prefers-reduced-motion: reduce)'),
  };
}

/** Builds the scene JSON for `view` at `width`×`height`. */
export function waveSceneFor(base: SceneFile, view: WaveView, width: number, height: number): string {
  const lattice: WaveLattice = {
    ...latticeOf(base),
    kind: 'lattice',
    flow_mode: 'wave',
    spacing: view.spacing,
    extent: view.extent,
    phase: Number(view.time.toFixed(4)),
    speed_color: view.strainColor,
    dots_per_edge: view.dotsPerEdge,
    wave: {
      total_mass: 1,
      separation: view.separation,
      magnification: drawnMagnification(view),
      // One layer of whole cubes, half above and half below the orbit.
      slab: view.spacing / 2,
      reference: view.reference,
      inspiral: view.inspiral,
    },
  };
  return JSON.stringify({
    ...base,
    entities: [lattice],
    camera: { ...base.camera, ...poseOf(view), vertical_fov_deg: view.fovDeg, width, height },
    sky: { ...base.sky, pattern: view.gridSky ? 'numbered_grid' : 'stars' },
  });
}

export function wavePresetsFor(start: WaveView): Preset[] {
  const { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg } = start;
  return [
    {
      name: '3/4 view',
      description: 'The opening view: the two arms wind outward around the pair.',
      camera: { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg },
    },
    {
      name: 'From above',
      description: 'Looking down on the orbit: the wave winds outward as a two-armed spiral.',
      camera: { distance: 640, azimuthDeg: -90, elevationDeg: 85, yawDeg: 0, pitchDeg: 0, fovDeg: 58 },
    },
    {
      name: 'Among the cubes',
      description: 'Low over the lattice: the cube edges sway as the wave passes.',
      camera: { distance: 210, azimuthDeg: -60, elevationDeg: 16, yawDeg: 0, pitchDeg: 0, fovDeg: 60 },
    },
    {
      name: 'The pair',
      description: 'Close to the two stand-in holes and the gap the wave formula leaves around them.',
      camera: { distance: 60, azimuthDeg: -60, elevationDeg: 28, yawDeg: 0, pitchDeg: 0, fovDeg: 50 },
    },
  ];
}
