// The camera and flow model for the "Gravity pulls in space" 3D cubic lattice
// demo (space-in-motion.html): orbits a Schwarzschild or Kerr black hole (or flat
// space) inside a 3D cubic lattice whose edges are marked with glowing dot
// particles flowing into gravity at the Gullstrand–Painlevé river speed
// v(r) = √(2M/r) (Hamilton & Lisle 2008, arXiv:gr-qc/0411060).
//
// Pure functions, so every control and preset is unit tested
// (tests/unit/lattice.test.ts).

import { nearestDistance } from './disk';
import { clamp } from './math';
import {
  type Limits,
  limitsForScene,
  type Preset,
  entityOf,
  poseOf,
  type SceneFile,
  type View,
  viewOfScene,
  clampView as clampOrbitView,
  massOf,
} from './view';

export type LatticeFlowMode = 'river' | 'fall' | 'edge';

/** Duration of one Gullstrand–Painlevé cube-infall wave, in M (matches WGSL LATTICE_CYCLE_T). */
export const LATTICE_CYCLE_T = 18;
export const LATTICE_FOV_RANGE = [30, 120] as const;
export const SPACING_RANGE = [4, 12] as const;
export const DOTS_RANGE = [8, 36] as const;
export const FLOW_SPEED_RANGE = [0, 3] as const;
export const SPIN_RANGE = [0, 0.95] as const;
export const DEFAULT_FLOW_SPEED = 2.4;

export interface LatticeView extends View {
  /** Dimensionless black-hole spin a/M. */
  spin: number;
  /** Cube edge length L, in M. */
  spacing: number;
  /** Outer spherical radius of the lattice, in M. */
  extent: number;
  /** Flow time coordinate t, in M. */
  phase: number;
  /** How gravity moves the lattice particles: continuous river, single dynamic fall, or along fixed edges. */
  flowMode: LatticeFlowMode;
  /** Tint particles by local river speed v/c = √(2M/r). */
  speedColor: boolean;
  /** Nominal dot count per cube edge. */
  dotsPerEdge: number;
  /** Playback rate in units of M per real second. */
  flowSpeed: number;
  /** Whether the particle inflow is currently playing. */
  playing: boolean;
}

interface HoleEntity {
  kind: 'black_hole';
  mass?: number;
  spin?: number;
  [key: string]: unknown;
}

interface LatticeEntity {
  kind: 'lattice';
  id?: string;
  spacing?: number;
  extent?: number;
  phase?: number;
  flow_mode?: LatticeFlowMode;
  speed_color?: boolean;
  dots_per_edge?: number;
  [key: string]: unknown;
}

function holeOf(scene: SceneFile): HoleEntity | undefined {
  return entityOf<HoleEntity>(scene, 'black_hole');
}

function latticeOf(scene: SceneFile): LatticeEntity | undefined {
  return entityOf<LatticeEntity>(scene, 'lattice');
}

/** Whether a CSS media query matches in the current browser; false in SSR / tests. */
export function mediaMatches(query: string): boolean {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia(query).matches;
}

export function clampSpin(spin: number): number {
  const s = Number.isFinite(spin) ? spin : 0;
  return Number(clamp(s, SPIN_RANGE[0], SPIN_RANGE[1]).toFixed(2));
}

export function latticeLimits(scene: SceneFile, spin: number, flat: boolean): Limits {
  const base = limitsForScene(scene);
  const near = flat ? base.near : Math.max(base.near, nearestDistance(spin));
  return { ...base, near, fov: LATTICE_FOV_RANGE };
}

export function clampLatticeView(view: LatticeView, limits: Limits): LatticeView {
  const spin = clampSpin(view.spin);
  const spacing = Number(clamp(Number.isFinite(view.spacing) ? view.spacing : 8, SPACING_RANGE[0], SPACING_RANGE[1]).toFixed(1));
  const extent = Math.max(spacing * 3, Number.isFinite(view.extent) ? view.extent : 36);
  const dotsPerEdge = Math.round(clamp(Number.isFinite(view.dotsPerEdge) ? view.dotsPerEdge : 20, DOTS_RANGE[0], DOTS_RANGE[1]));
  const flowSpeed = Number(clamp(Number.isFinite(view.flowSpeed) ? view.flowSpeed : DEFAULT_FLOW_SPEED, FLOW_SPEED_RANGE[0], FLOW_SPEED_RANGE[1]).toFixed(1));
  const rawPhase = Number.isFinite(view.phase) ? view.phase : 0;
  const phase = view.flowMode === 'fall'
    ? clamp(rawPhase, 0, LATTICE_CYCLE_T)
    : ((rawPhase % 10000) + 10000) % 10000;
  return {
    ...clampOrbitView(view, limits),
    spin,
    spacing,
    extent,
    phase: Number(phase.toFixed(4)),
    dotsPerEdge,
    flowSpeed,
  };
}

/** Exact Gullstrand–Painlevé space-inflow speed v/c = √(2M/r) at distance `distanceM` (in M). */
export function riverSpeedAt(distanceM: number, flat: boolean): number {
  if (flat || !Number.isFinite(distanceM) || distanceM <= 0) return 0;
  return Math.sqrt(2 / distanceM);
}

/** Static-observer clock rate dτ/dt = √(1 − 2M/r) at distance `distanceM` (in M). */
export function clockRateAt(distanceM: number, flat: boolean): number {
  if (flat || !Number.isFinite(distanceM) || distanceM <= 2) return flat ? 1 : 0;
  return Math.sqrt(Math.max(1 - 2 / distanceM, 0));
}

export function viewOfLatticeScene(scene: SceneFile): LatticeView {
  const hole = holeOf(scene);
  const lat = latticeOf(scene);
  const mode: LatticeFlowMode =
    lat?.flow_mode === 'fall' || lat?.flow_mode === 'edge' || lat?.flow_mode === 'river'
      ? lat.flow_mode
      : 'river';
  const base = viewOfScene(scene);
  const reducedMotion = mediaMatches('(prefers-reduced-motion: reduce)');
  return {
    ...base,
    spin: clampSpin(hole?.spin ?? 0),
    spacing: typeof lat?.spacing === 'number' && Number.isFinite(lat.spacing) ? lat.spacing : 8,
    extent: typeof lat?.extent === 'number' && Number.isFinite(lat.extent) ? lat.extent : 36,
    phase: typeof lat?.phase === 'number' && Number.isFinite(lat.phase) ? lat.phase : 0,
    flowMode: mode,
    speedColor: lat?.speed_color !== false,
    dotsPerEdge: typeof lat?.dots_per_edge === 'number' && Number.isFinite(lat.dots_per_edge) ? lat.dots_per_edge : 20,
    flowSpeed: DEFAULT_FLOW_SPEED,
    playing: !reducedMotion,
  };
}

/** Advances the lattice flow phase smoothly by `dtSec` real seconds. */
export function advanceLattice(view: LatticeView, dtSec: number): LatticeView {
  if (!view.playing || view.flat || view.flowSpeed <= 0) return view;
  const dt = Math.min(Math.max(dtSec, 0), 0.1) * view.flowSpeed;
  if (dt <= 0) return view;
  if (view.flowMode === 'river' || view.flowMode === 'fall') {
    const next = (view.phase + dt) % LATTICE_CYCLE_T;
    return { ...view, phase: Number(next.toFixed(4)) };
  }
  // Edge mode: wrap cleanly on an exact multiple of one dot period dt_dot = 2 * spacing / dotsPerEdge.
  const dotPeriod = (2 * view.spacing) / Math.max(view.dotsPerEdge, 4);
  // A whole number of dot periods, at least 100 M, so wrapping never shifts a dot.
  const wrapPeriod = Math.max(200, Math.ceil(100 / dotPeriod)) * dotPeriod;
  const next = (view.phase + dt) % wrapPeriod;
  return { ...view, phase: Number(next.toFixed(4)) };
}

/** Builds the scene JSON for `view` at `width`×`height`. */
export function latticeSceneFor(base: SceneFile, view: LatticeView, width: number, height: number): string {
  const unit = massOf(base);
  const pose = poseOf(view, unit);
  const baseHole = holeOf(base);
  const baseLat = latticeOf(base);

  const latticeEntity: LatticeEntity = {
    ...(baseLat ?? { kind: 'lattice', id: 'grid' }),
    kind: 'lattice',
    spacing: view.spacing * unit,
    extent: view.extent * unit,
    phase: Number((view.phase * unit).toFixed(4)),
    flow_mode: view.flowMode,
    speed_color: view.speedColor,
    dots_per_edge: Math.round(view.dotsPerEdge),
  };

  const entities: unknown[] = [];
  if (!view.flat) {
    entities.push({
      ...(baseHole ?? { kind: 'black_hole', id: 'bh', mass: unit, position: [0, 0, 0] }),
      kind: 'black_hole',
      spin: clampSpin(view.spin),
    });
  }
  entities.push(latticeEntity);

  return JSON.stringify({
    ...base,
    entities,
    camera: {
      ...base.camera,
      ...pose,
      vertical_fov_deg: view.fovDeg,
      width,
      height,
    },
    sky: {
      ...base.sky,
      pattern: view.gridSky ? 'numbered_grid' : 'stars',
    },
  });
}

export const FLOW_MODE_OPTIONS: readonly { mode: LatticeFlowMode; label: string; description: string }[] = [
  {
    mode: 'river',
    label: 'Continuous river',
    description:
      'Space flows continuously into the black hole at v = √(2M/r): cubes start straight, bend dynamically inward, and cross the event horizon at light speed.',
  },
  {
    mode: 'fall',
    label: 'Single collapse',
    description:
      'One pure cubic lattice starts ruler-straight at t = 0 and bends dynamically inward as gravity pulls every edge into the horizon (scrub or play).',
  },
  {
    mode: 'edge',
    label: 'Flow along edges',
    description:
      'Fixed straight 3D cube edges (100% of visible bending is pure GR light-ray lensing), with dot particles streaming along every edge toward gravity.',
  },
];

export function latticePresetsFor(start: LatticeView): Preset[] {
  const { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg } = start;
  return [
    {
      name: '3/4 view',
      description: 'The opening 3/4 view of the 3D cubic lattice around the black hole.',
      camera: { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg },
    },
    {
      name: 'Grid tunnel',
      description: 'Looking nearly down a cube axis straight into the black hole: symmetric Einstein-ring bending.',
      camera: { distance: 24, azimuthDeg: -86, elevationDeg: 4, yawDeg: 0, pitchDeg: 0, fovDeg: 55 },
    },
    {
      name: 'Inside the lattice',
      description: 'At 8 M inside the cubes, watching particles accelerate past 0.5 c toward the horizon.',
      camera: { distance: 8, azimuthDeg: -65, elevationDeg: 14, yawDeg: 0, pitchDeg: 0, fovDeg: 72 },
    },
    {
      name: 'Photon sphere',
      description: 'At 3.2 M, just outside the photon orbit where space flows inward at 0.79 c.',
      camera: { distance: 3.2, azimuthDeg: -68, elevationDeg: 8, yawDeg: 42, pitchDeg: 0, fovDeg: 85 },
    },
    {
      name: 'Far overview',
      description: 'At 46 M, viewing the entire warped cubic lattice suspended in space.',
      camera: { distance: 46, azimuthDeg: -60, elevationDeg: 22, yawDeg: 0, pitchDeg: 0, fovDeg: 50 },
    },
  ];
}
