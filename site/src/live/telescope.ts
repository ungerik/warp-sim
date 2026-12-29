// The telescope figure's scenes (black-hole.html): a black hole seen from a
// distance through a telescope of chosen resolution, placed as the Event
// Horizon Telescope saw M87* or Sagittarius A*. Pure functions, so every
// control is unit tested (tests/unit/telescope.test.ts).
//
//   view: target, resolution, viewing angle, spin
//
//   telescopeSceneFor(base scene, view, size) ──► scene JSON: the camera
//   towards the hole, turned so that north is up and east is left on the
//   picture, the hole's spin, and the telescope's scale and blur
//
// The numbers of the two black holes are the papers'; each names its source.

import { SPIN_RANGE } from './disk';
import { entityOf, type SceneFile } from './view';

export type TargetId = 'm87' | 'sgr-a';

export interface Target {
  id: TargetId;
  name: string;
  /**
   * The angle GM/(c²D) on the sky, in microarcseconds: the hole's mass
   * over its distance, the one number that sets the picture's scale.
   */
  gravitationalRadiusUas: number;
  /** The ring's diameter as published, and its uncertainty, in microarcseconds. */
  ringUas: number;
  ringErrorUas: number;
  /** The angle between the spin axis and our line of sight the figure opens with, in degrees. */
  angleDeg: number;
  /** Whether the end of the spin axis turned towards us is its south pole (the spin points away from us). */
  spinAway: boolean;
  /** Where the spin points on the sky, in degrees from north through east. */
  spinPositionAngleDeg: number;
}

export const TARGETS: Record<TargetId, Target> = {
  'm87': {
    id: 'm87',
    name: 'M87*',
    // Paper VI (2019), doi:10.3847/2041-8213/ab1141: 3.8 ± 0.4, and the ring 42 ± 3.
    gravitationalRadiusUas: 3.8,
    ringUas: 42,
    ringErrorUas: 3,
    // Paper V (2019), doi:10.3847/2041-8213/ab0f43: the jet lies 17° from
    // our line of sight, its near side at position angle 288°, and the
    // bright south says the hole's spin points the other way.
    angleDeg: 17,
    spinAway: true,
    spinPositionAngleDeg: 108,
  },
  'sgr-a': {
    id: 'sgr-a',
    name: 'Sagittarius A*',
    // From the orbits of stars (VLTI), as quoted by Paper I (2022),
    // doi:10.3847/2041-8213/ac6674, which measures the ring at 51.8 ± 2.3.
    gravitationalRadiusUas: 5.125,
    ringUas: 51.8,
    ringErrorUas: 2.3,
    // Paper I disfavours angles over 50°; the exact angle and the
    // orientation on the sky are unknown: ours are a choice.
    angleDeg: 10,
    spinAway: false,
    spinPositionAngleDeg: 90,
  },
};

export interface TelescopeView {
  target: TargetId;
  /** The telescope's resolution, the full width at half maximum of its blur, in microarcseconds; 0 for a perfect telescope. */
  beamUas: number;
  /** Between the hole's spin axis and our line of sight, in degrees. */
  angleDeg: number;
  /** The hole's spin a/M. */
  spin: number;
}

/** What the pictures span, in microarcseconds: the published ones are cut to it (scripts/eht_images.py). */
export const FIELD_UAS = 128;
/** The blur of the published pictures: a Gaussian 20 microarcseconds wide (Paper I 2019 and 2022, Figure 3 of each). */
export const EHT_BEAM_UAS = 20;
export const BEAM_RANGE = [0, 40] as const;
/** Along the axis itself no direction of the spin is left on the sky; in the disk's own plane the flat gas is a line. */
export const ANGLE_RANGE = [1, 89] as const;
/** Our choice for both holes: the papers do not measure the spin from these pictures. */
export const TELESCOPE_SPIN = 0.8;

export function openingView(target: TargetId, beamUas: number = EHT_BEAM_UAS): TelescopeView {
  return { target, beamUas, angleDeg: TARGETS[target].angleDeg, spin: TELESCOPE_SPIN };
}

const clamp = (v: number, [min, max]: readonly [number, number], otherwise: number) =>
  Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : otherwise;

/** `view` with every value where its control allows it. */
export function clampTelescopeView(view: TelescopeView): TelescopeView {
  return {
    target: view.target,
    beamUas: clamp(view.beamUas, BEAM_RANGE, EHT_BEAM_UAS),
    angleDeg: clamp(view.angleDeg, ANGLE_RANGE, TARGETS[view.target].angleDeg),
    spin: clamp(view.spin, SPIN_RANGE, TELESCOPE_SPIN),
  };
}

/** The still nearest to `view`: the opening view of its target, blurred or sharp. */
export function stillOf(view: TelescopeView): { view: TelescopeView; poster: string } {
  const sharp = view.beamUas < EHT_BEAM_UAS / 2;
  return {
    view: openingView(view.target, sharp ? 0 : EHT_BEAM_UAS),
    poster: `demo/telescope-${view.target}${sharp ? '-sharp' : ''}.png`,
  };
}

/** Whether two views are the same picture. */
export function sameView(a: TelescopeView, b: TelescopeView): boolean {
  return a.target === b.target && a.beamUas === b.beamUas && a.angleDeg === b.angleDeg && a.spin === b.spin;
}

type Vec = [number, number, number];
const cross = (a: Vec, b: Vec): Vec => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];

/**
 * The camera `distance` (in M) from the hole, its spin axis along +z:
 * where it stands, which way is up, and its field of view.
 */
export function telescopeCamera(
  target: Target,
  angleDeg: number,
  distance: number,
): { position: Vec; up: Vec; fovDeg: number } {
  const rad = Math.PI / 180;
  const inclination = (target.spinAway ? 180 - angleDeg : angleDeg) * rad;
  const [sin, cos] = [Math.sin(inclination), Math.cos(inclination)];
  const forward: Vec = [0, sin, -cos];
  // The spin axis as it lies on the picture, and what is 90° clockwise of it.
  const spin: Vec = [0, cos, sin];
  const clockwise = cross(forward, spin);
  // The spin's direction is counted from north through east, which is left
  // on the sky: anticlockwise. So north is that far clockwise of the spin.
  const angle = target.spinPositionAngleDeg * rad;
  const up = spin.map((s, k) => Math.cos(angle) * s + Math.sin(angle) * clockwise[k]) as Vec;
  // The angle M/r a hover observer at r sees far away grows by
  // 1/√(1 − 2M/r) (Synge 1966, doi:10.1093/mnras/131.3.463); the field is
  // narrowed by it, so the picture spans FIELD_UAS.
  const half = (FIELD_UAS / target.gravitationalRadiusUas / 2 / distance) * Math.sqrt(1 - 2 / distance);
  return { position: [0, -sin * distance, cos * distance], up, fovDeg: (2 * Math.atan(half)) / rad };
}

interface HoleEntity {
  kind: 'black_hole';
  spin?: number;
  disk?: { telescope?: { [key: string]: unknown }; [key: string]: unknown };
  [key: string]: unknown;
}

/** The scene file `base` seen with `view` at `width`×`height`, from as far as its camera. */
export function telescopeSceneFor(base: SceneFile, view: TelescopeView, width: number, height: number): string {
  const { target: id, beamUas, angleDeg, spin } = clampTelescopeView(view);
  const target = TARGETS[id];
  const hole = entityOf<HoleEntity>(base, 'black_hole');
  if (!hole?.disk?.telescope) throw new Error('no black hole seen through a telescope');
  const { position, up, fovDeg } = telescopeCamera(target, angleDeg, Math.hypot(...base.camera.position));
  const seen: HoleEntity = {
    ...hole,
    spin,
    disk: {
      ...hole.disk,
      telescope: {
        ...hole.disk.telescope,
        gravitational_radius_uas: target.gravitationalRadiusUas,
        beam_fwhm_uas: beamUas,
      },
    },
  };
  return JSON.stringify({
    ...base,
    entities: base.entities.map((e) => ((e as unknown) === hole ? seen : e)),
    camera: { ...base.camera, position, look_at: [0, 0, 0], up, vertical_fov_deg: fovDeg, width, height },
  });
}
