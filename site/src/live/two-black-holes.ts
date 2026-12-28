// The camera and scene model of the two-black-holes demo
// (two-black-holes.html): the reader orbits two extremally charged black
// holes at rest (the Majumdar–Papapetrou solution, scene entities
// `charged_black_hole`), moves them apart and together, and shifts mass from
// one to the other.
//
// The unit of length is the total mass M = 1, which the sliders keep: seen
// from far away the pair bends light like one hole of mass M whatever they
// say, and as the holes meet they become it. The centre of mass stays at the
// origin, which the camera orbits. The scene file gives the line through the
// holes and which is which: its first hole is the orange one, its second the
// blue one (`captor_color`, integrator.wgsl).
//
// Pure functions, unit tested in tests/unit/two-black-holes.test.ts.

import { clamp, deg, dot, type Vec3 } from './math';
import {
  clampView as clampOrbitView,
  entitiesOf,
  type Limits,
  limitsFor,
  DEFAULT_R_SKY,
  look,
  poseOf,
  type SceneFile,
  type View,
  viewOfScene,
} from './view';

/** What the picture shows: shadows coloured by hole, black shadows, or the numbered grid. */
export type PairPicture = 'captor' | 'stars' | 'numbered_grid';

/** The distance between the holes' centres, in M. */
export const SEPARATION_RANGE = [0.2, 8] as const;
/** The blue hole's share of the total mass, in percent. */
export const SHARE_RANGE = [10, 90] as const;
/** Down to 1°: the shadows inside the shadows need a telescope. */
export const PAIR_FOV_RANGE = [1, 120] as const;
/** The camera stays at least this much further from the origin than the outer hole, in M. */
const CLEARANCE = 1.2;
/** The nearest camera whatever the separation: `zoom` slows down towards 2 M. */
const NEAREST = 2.2;

export interface PairView extends View {
  /** The distance between the holes, in M. */
  separation: number;
  /** The blue hole's share of the total mass, in percent. */
  bluePercent: number;
  picture: PairPicture;
  /** The azimuth of the line from the orange hole to the blue one, degrees; the scene file's. */
  lineAzimuthDeg: number;
}

interface ChargedHole {
  kind: 'charged_black_hole';
  id?: string;
  mass: number;
  position: Vec3;
}

/** The scene file's two holes, orange first; throws for any other number. */
function holesOf(scene: SceneFile): [ChargedHole, ChargedHole] {
  const holes = entitiesOf<ChargedHole>(scene, 'charged_black_hole');
  if (holes.length !== 2) throw new Error(`the scene has ${holes.length} charged black holes, not two`);
  return [holes[0], holes[1]];
}

/** From the orange hole to the blue one: the distance and the unit vector. */
function lineOf(scene: SceneFile): { separation: number; direction: Vec3 } {
  const [orange, blue] = holesOf(scene);
  const d = [0, 1, 2].map((i) => blue.position[i] - orange.position[i]) as Vec3;
  const separation = Math.sqrt(dot(d, d));
  return { separation, direction: d.map((c) => c / separation) as Vec3 };
}

/** How far the outer hole is from the centre of mass, in M. */
export function reachOf(view: Pick<PairView, 'separation' | 'bluePercent'>): number {
  const blue = view.bluePercent / 100;
  return view.separation * Math.max(blue, 1 - blue);
}

/** Where the camera may be: outside the sphere around both holes, whatever the direction. */
export function pairLimits(scene: SceneFile, view: Pick<PairView, 'separation' | 'bluePercent'>): Limits {
  const { far } = limitsFor(scene.sky?.r_sky ?? DEFAULT_R_SKY);
  return { near: Math.max(NEAREST, reachOf(view) + CLEARANCE), far, fov: PAIR_FOV_RANGE };
}

const round = (v: number, digits: number) => Number(v.toFixed(digits));

/** `view` with its sliders in range and the camera outside the holes they make. */
export function clampPairView(view: PairView, scene: SceneFile): PairView {
  const next = {
    ...view,
    separation: round(clamp(view.separation, ...SEPARATION_RANGE), 2),
    bluePercent: Math.round(clamp(view.bluePercent, ...SHARE_RANGE)),
  };
  return clampOrbitView(next, pairLimits(scene, next));
}

/** The field of view, in degrees, below which the look-around keys take smaller steps. */
const FULL_STEP_FOV = 30;

/**
 * Turns where the camera looks by an arrow key's step, smaller in proportion
 * in a telescope view: a whole step of 5° would jump past a picture 4° high.
 */
export function lookByKey(view: PairView, dx: number, dy: number, scene: SceneFile): PairView {
  const part = Math.min(1, view.fovDeg / FULL_STEP_FOV);
  return look(view, dx * part, dy * part, pairLimits(scene, view));
}

/** The view the scene file opens with. */
export function viewOfPairScene(scene: SceneFile): PairView {
  const [orange, blue] = holesOf(scene);
  const { separation, direction } = lineOf(scene);
  const pattern = scene.sky?.pattern;
  return {
    ...viewOfScene(scene),
    separation: round(separation, 2),
    lineAzimuthDeg: deg(Math.atan2(direction[1], direction[0])),
    bluePercent: Math.round((100 * blue.mass) / (orange.mass + blue.mass)),
    picture: pattern === 'captor' || pattern === 'stars' ? pattern : 'numbered_grid',
  };
}

/** A coordinate without the rounding noise that would make one camera two scenes. */
const tidy = (v: number) => (Math.abs(v) < 1e-12 ? 0 : Number(v.toPrecision(12)));

/** The scene file `base` with the holes, the camera and the sky of `view`. */
export function pairSceneFor(base: SceneFile, view: PairView, width: number, height: number): string {
  const [orange, blue] = holesOf(base);
  const { direction } = lineOf(base);
  const share = view.bluePercent / 100;
  const at = (distance: number) => direction.map((c) => tidy(c * distance)) as Vec3;
  const entities = [
    { ...orange, mass: tidy(1 - share), position: at(-view.separation * share) },
    { ...blue, mass: tidy(share), position: at(view.separation * (1 - share)) },
  ];
  // Flat space has no shadows to colour, and the scene format says so.
  const pattern = view.flat && view.picture === 'captor' ? 'stars' : view.picture;
  return JSON.stringify({
    ...base,
    entities: view.flat ? [] : entities,
    camera: {
      ...base.camera,
      ...poseOf(view),
      vertical_fov_deg: Number(view.fovDeg.toPrecision(12)),
      width,
      height,
    },
    sky: { ...base.sky, pattern },
  });
}

export interface PairPreset {
  name: string;
  description: string;
  /** The camera and the holes; the picture and flat space are the reader's. */
  view: Omit<PairView, 'flat' | 'gridSky' | 'picture' | 'lineAzimuthDeg'>;
}

/** The preset views, the first the scene file's own. */
export function pairPresetsFor(start: PairView): PairPreset[] {
  const { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg, separation, bluePercent } = start;
  const side = { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg, separation, bluePercent };
  return [
    {
      name: 'From the side',
      description:
        'Two shadows, each flattened towards the other, and outside each an “eyebrow”: a second, thin shadow of the hole on the far side.',
      view: side,
    },
    {
      name: 'Along the line',
      description:
        'Both holes in one line of sight: the near one is the disc, and the far one, hidden behind it, is a ring around it.',
      view: { ...side, azimuthDeg: start.lineAzimuthDeg, elevationDeg: 0 },
    },
    {
      name: 'Shadows in shadows',
      description:
        'A telescope on the left eyebrow (4° of sky): outside the blue eyebrow is a thinner orange one, outside that a thinner blue one, and so on without end.',
      view: { ...side, yawDeg: -16.6, fovDeg: 4 },
    },
    {
      name: 'Nearly one',
      description:
        'Centres 0.3 M apart: the shadows and their eyebrows close into one round shadow, that of a single hole of mass M.',
      view: { ...side, separation: 0.3 },
    },
    {
      name: 'Far apart',
      description: 'Centres 8 M apart: two nearly round shadows, each about half as wide as that of a single hole of mass M.',
      view: { ...side, separation: 8, distance: 20 },
    },
    {
      name: 'Big and small',
      description:
        'Four fifths of the mass in the orange hole: its eyebrow, beside the small blue shadow, is almost as tall as that shadow.',
      view: { ...side, bluePercent: 20 },
    },
  ];
}

/** `view` moved to `preset`, keeping what the reader chose to see. */
export function applyPairPreset(view: PairView, preset: PairPreset, scene: SceneFile): PairView {
  return clampPairView({ ...view, ...preset.view }, scene);
}
