// The debug layers of the live canvas: the picture coloured by its rays, as
// `render::debug_layer` draws them. The scales and colours are the
// renderer's, checked against the WASM build by
// tests/unit/revision-id.test.ts, so the legend is there before the renderer
// has loaded.

export type DebugLayer = 'picture' | 'steps' | 'evaluations' | 'ending';

/** The choice under a figure, the plain picture first. */
export const DEBUG_LAYERS: readonly { layer: DebugLayer; name: string; title: string; note: string }[] = [
  { layer: 'picture', name: 'Picture', title: '', note: 'The picture as it is.' },
  {
    layer: 'steps',
    name: 'Steps',
    title: 'Steps per light ray',
    note: 'How many steps each pixel’s light ray took: short, careful ones where space is strongly curved, long ones elsewhere.',
  },
  {
    layer: 'evaluations',
    name: 'Evaluations',
    title: 'Evaluations per light ray',
    note: 'How often the equation of motion was evaluated for each pixel: the work the graphics card did, steps it had to repeat and the shading of surfaces included.',
  },
  {
    layer: 'ending',
    name: 'How it ended',
    title: 'Where the light ray ended',
    note: 'What stopped each pixel’s light ray. The bright flag colours are rays the renderer had to give up on.',
  },
];

/** The ends of the logarithmic scales. */
export const DEBUG_SCALES: Partial<Record<DebugLayer, readonly [number, number]>> = {
  steps: [1, 1000],
  evaluations: [10, 10000],
};

type Rgb = readonly [number, number, number];

/** The scales' colours from low to high, evenly spaced. */
export const DEBUG_RAMP: readonly Rgb[] = [
  [68, 1, 84],
  [59, 82, 139],
  [33, 145, 140],
  [94, 201, 98],
  [253, 231, 37],
];

export interface Ending {
  /** The termination classes (`geodesic::TerminationClass`) of this ending, which share a colour. */
  codes: readonly number[];
  name: string;
  colour: Rgb;
  /** The ray was given up, not finished. */
  failed?: boolean;
}

/** How a ray can end. A ray cancelled by a newer view never stays in a picture. */
export const ENDINGS: readonly Ending[] = [
  { codes: [1], name: 'sky', colour: [110, 170, 230] },
  { codes: [12], name: 'other universe', colour: [130, 200, 155] },
  { codes: [2, 10], name: 'horizon, no way out', colour: [0, 0, 0] },
  { codes: [3], name: 'craft', colour: [128, 128, 128] },
  { codes: [11], name: 'ground, plants', colour: [139, 90, 43] },
  { codes: [13], name: 'accretion disk', colour: [235, 160, 45] },
  { codes: [4], name: 'too many steps', colour: [255, 0, 255], failed: true },
  { codes: [5], name: 'steps too small', colour: [255, 255, 0], failed: true },
  { codes: [6], name: 'rounding error too large', colour: [255, 128, 0], failed: true },
  { codes: [7], name: 'left the known space', colour: [0, 255, 255], failed: true },
  { codes: [8], name: 'invalid space', colour: [255, 0, 0], failed: true },
];

export const css = ([r, g, b]: Rgb) => `rgb(${r} ${g} ${b})`;

/** The powers of ten on a layer's scale. */
export function scaleTicks([low, high]: readonly [number, number]): number[] {
  const ticks: number[] = [];
  for (let tick = low; tick <= high; tick *= 10) ticks.push(tick);
  return ticks;
}

/** What a page's address asks for: a layer (`?debug=steps`) or the light rays (`?debug=rays`). */
export function debugFromSearch(search: string): DebugLayer | 'rays' | undefined {
  const asked = new URLSearchParams(search).get('debug');
  return asked === 'rays' ? asked : DEBUG_LAYERS.find(({ layer }) => layer === asked)?.layer;
}
