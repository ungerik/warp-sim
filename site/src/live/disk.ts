// The camera a reader steers around a spinning black hole with an accretion
// disk (showcase Demo 2, the Interstellar view): Demo 1's orbit camera
// (view.ts) plus the hole's spin and the disk's look. Pure functions, so
// every control is unit tested (tests/unit/disk.test.ts).
//
//   view: View (distance, angles, fov) + spin a/M + filmLook
//
//   sceneFor(base scene, view, size) ──► scene JSON: Demo 1's camera, the
//   black hole's spin, its disk's film_look; the disk's inner edge is left
//   to the renderer (the prograde ISCO of the spin, scene::BlackHole::
//   disk_inner_radius), so it follows the spin slider
//
// The film's geometry (James et al. 2015, arXiv:1502.03808, Figs 13-15):
// a camera 74.1 M from the hole, θ = 1.511 rad from its spin axis (3.44°
// above the disk), the hole spun down to a/M = 0.6 for the film, the
// Doppler and gravitational shifts left out.

import {
  applyPreset,
  CAMERA_DISTANCE_RANGE,
  clampView,
  type Limits,
  limitsForScene,
  type Preset,
  type SceneFile,
  sceneFor,
  type View,
  viewOfScene,
} from './view';

export interface DiskView extends View {
  /** The hole's dimensionless spin a/M. */
  spin: number;
  /** The film look: the disk without its Doppler and gravitational shifts. */
  filmLook: boolean;
}

/** The spins the slider offers: 0.99 keeps the horizon where f32 traces it cleanly from the presets. */
export const SPIN_RANGE = [0, 0.99] as const;
/** The film's spin (James et al. 2015, section 4.1.1). */
export const FILM_SPIN = 0.6;
/** The fields of view the disk view allows, in degrees: the film's shot needs about 16°. */
export const DISK_FOV_RANGE = [10, 120] as const;

/** The film camera: 74.1 M out, θ = 1.511 rad from the spin axis. */
export const FILM_DISTANCE = 74.1;
/** θ = 1.511 rad, which the paper rounds to 86.56°: 3.44° above the disk. */
export const FILM_ELEVATION_DEG = 3.44;

interface HoleEntity {
  kind: 'black_hole';
  spin?: number;
  disk?: { film_look?: boolean; [key: string]: unknown };
  [key: string]: unknown;
}

function holeOf(scene: SceneFile): HoleEntity | undefined {
  return scene.entities.find(
    (e): e is HoleEntity =>
      typeof e === 'object' && e !== null && (e as { kind?: unknown }).kind === 'black_hole',
  );
}

/**
 * The nearest the camera may come to a hole of spin a/M, in M of its mass:
 * just outside the ergosphere, where a camera can still hold still (the
 * renderer refuses a camera inside it). The ergosphere reaches farthest out
 * at its equator, r = 2M, which lies at Kerr-Schild distance √(4 + a²) M;
 * this keeps Demo 1's margin over it, so it is Demo 1's near limit (2.001 M)
 * without spin.
 */
export function nearestDistance(spin: number): number {
  const a = clampSpin(spin);
  return (CAMERA_DISTANCE_RANGE[0] / 2) * Math.sqrt(4 + a * a);
}

/**
 * The disk view's limits for a hole of spin a/M: no nearer than its
 * ergosphere allows, Demo 1's far limit, a field of view down to the film's.
 */
export function diskLimits(scene: SceneFile, spin: number): Limits {
  const limits = limitsForScene(scene);
  return { ...limits, near: Math.max(limits.near, nearestDistance(spin)), fov: DISK_FOV_RANGE };
}

/** A spin inside SPIN_RANGE, to two decimals (the slider's step). */
export function clampSpin(spin: number): number {
  const s = Number.isFinite(spin) ? spin : FILM_SPIN;
  return Number(Math.min(SPIN_RANGE[1], Math.max(SPIN_RANGE[0], s)).toFixed(2));
}

/** The view a scene file opens with: its camera, its hole's spin and disk look. */
export function viewOfDiskScene(scene: SceneFile): DiskView {
  const hole = holeOf(scene);
  return {
    ...viewOfScene(scene),
    flat: false,
    spin: clampSpin(hole?.spin ?? FILM_SPIN),
    filmLook: hole?.disk?.film_look === true,
  };
}

/**
 * The scene file `base` seen with `view` at `width`×`height`: Demo 1's
 * camera, the hole's spin, the disk's look (`film_look` left out when off,
 * as the canonical form does).
 */
export function diskSceneFor(base: SceneFile, view: DiskView, width: number, height: number): string {
  const entities = base.entities.map((e) => {
    if (e !== holeOf(base)) return e;
    const hole = e as HoleEntity;
    const disk = hole.disk ? { ...hole.disk } : undefined;
    if (disk) {
      if (view.filmLook) disk.film_look = true;
      else delete disk.film_look;
    }
    return { ...hole, spin: clampSpin(view.spin), ...(disk ? { disk } : {}) };
  });
  return sceneFor({ ...base, entities }, { ...view, flat: false }, width, height);
}

/** The disk view's presets, the first the scene file's own. */
export function diskPresetsFor(start: DiskView): Preset[] {
  const { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg } = start;
  return [
    {
      name: 'Reset',
      description: 'Back to the view the figure opened with.',
      camera: { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg },
    },
    {
      name: 'The film’s camera',
      description:
        'Where James et al. (2015) put the camera for the film’s disk images: 74.1 M out, 3.44° above the disk.',
      camera: {
        distance: FILM_DISTANCE,
        azimuthDeg: -90,
        elevationDeg: FILM_ELEVATION_DEG,
        yawDeg: 0,
        pitchDeg: 0,
        fovDeg: 16,
      },
    },
    {
      name: 'Edge on',
      description: 'In the plane of the disk: only the lensed images of its far side rise above and below the shadow.',
      camera: { distance: 60, azimuthDeg: -90, elevationDeg: 0, yawDeg: 0, pitchDeg: 0, fovDeg: 20 },
    },
    {
      name: 'From above',
      description: 'Looking down on the disk from 60° above it: the disk almost as it is, a ring around the shadow.',
      camera: { distance: 50, azimuthDeg: -90, elevationDeg: 60, yawDeg: 0, pitchDeg: 0, fovDeg: 40 },
    },
    {
      name: 'Close in',
      description: 'Skimming the disk at 25 M, looking at the hole: the disk fills the sky ahead.',
      camera: { distance: 25, azimuthDeg: -110, elevationDeg: 6, yawDeg: 0, pitchDeg: 4, fovDeg: 60 },
    },
  ];
}

/** `view` moved to `preset`'s camera, keeping the spin and the look. */
export function applyDiskPreset(view: DiskView, preset: Preset, limits: Limits): DiskView {
  return applyPreset(view, preset, limits);
}

/**
 * `view` with another spin: a camera the faster spin's wider ergosphere
 * would swallow moves out to its new near limit.
 */
export function withSpin(view: DiskView, spin: number, scene: SceneFile): DiskView {
  const s = clampSpin(spin);
  return clampView({ ...view, spin: s }, diskLimits(scene, s));
}

/**
 * The prograde innermost stable circular orbit of a hole of spin a/M, in M
 * (Bardeen, Press & Teukolsky 1972): where the disk's inner edge sits, as
 * the renderer puts it (metric::kerr_prograde_isco_radius).
 */
export function iscoRadius(spin: number): number {
  const chi = Math.min(1, Math.abs(spin));
  const z1 = 1 + Math.cbrt(1 - chi * chi) * (Math.cbrt(1 + chi) + Math.cbrt(1 - chi));
  const z2 = Math.sqrt(3 * chi * chi + z1 * z1);
  return 3 + z2 - Math.sqrt((3 - z1) * (3 + z1 + 2 * z2));
}
