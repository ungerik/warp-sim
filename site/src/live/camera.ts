// What OrbitView needs to know about a scene's camera: how the reader's
// view becomes a scene file, how drags, the wheel and keys move it, its
// presets and its own controls. Demo 1's black hole (OrbitView.tsx,
// `blackHole`, over view.ts) and Demo 6's desert (ground.tsx, over
// ground.ts) are the two models; the figure around them, its live render,
// previews, FPS readout and labels, is the same.
//
//   model.viewOf(file)                 the view a scene file opens with
//   model.sceneFor(file, view, w, h)   the scene the renderer takes
//   drag, zoom, arrow, key, withFov    the reader's moves, bounded by the file
//   presets(start, view), openingNote  the preset row and its note
//   controls, diagnostics              the model's own controls, below
//   sceneControls, sceneLegend         the scene's dials, a group of their own
//   overlay                            a HUD drawn over the picture
//   leadControls, leadLegend           the dial the figure is about, right
//                                      under the picture's FPS row

import type { ReactNode } from 'react';

import type { SceneFile } from './view';

/** What a model may ask of the live figure. */
export interface World {
  /**
   * The ground's height at (x, y) as the live view draws it: NaN before the
   * figure is live, or for a scene without ground.
   */
  terrainHeight(x: number, y: number): number;
  /**
   * Where a camera at `point` stands once out of a warp bubble's flow past
   * 0.9 of light's local speed (`web::STATIC_MARGIN`), moving along the
   * unit vector `direction` away from the bubble's centre
   * (`web::static_point`; decision R14): `point` itself when it is out
   * already, undefined before the renderer has loaded. `bubbles`
   * holds ten numbers per bubble, the scene file's fields: centre, radius,
   * wall, speed, direction and clock rate.
   */
  staticPoint?(bubbles: readonly number[], point: Vec3, direction: Vec3): Vec3 | undefined;
}

type Vec3 = [number, number, number];

/** A world with no ground. */
export const NO_WORLD: World = { terrainHeight: () => Number.NaN };

/** The zoom factor's exponent per wheel delta (pixels): a notch of 100 is a
 * factor of e^0.15, about 14 %. Every model's `zoom` gets this factor. */
export const WHEEL_ZOOM = 0.0015;

/** A preset view: a button and what it shows. */
export interface CameraPreset<V> {
  name: string;
  description: string;
  /** `view` moved to the preset, keeping what the preset does not set. */
  apply(view: V, file: SceneFile): V;
}

/** What a model's own controls get. */
export interface ControlProps<V> {
  view: V;
  /** The scene file as first loaded. */
  file: SceneFile | undefined;
  /** Moves the view and renders it, as every control does. */
  steer(next: (view: V) => V): void;
  /**
   * Advances an animated view without clearing the reader's active camera
   * preset or drag hint; returns `false` if the renderer refused the frame so
   * playback can stop instead of retrying. Falls back to `steer` in minimal
   * test harnesses.
   */
  tick?(next: (view: V) => V): boolean | void;
  /** Whether the WebGPU canvas is currently live in view (active or done). */
  live?: boolean;
  /** The live figure's world, as the scene the view makes sees it. */
  world: World;
}

export interface CameraModel<V extends { fovDeg: number }> {
  /** The figure's role for assistive technology ("black hole view"). */
  roleDescription: string;
  /** The controls, for the frame's accessible name and the visible legend. */
  legend: string;
  /** The hint shown until the reader first steers. */
  hint: string;
  /** Said after the label of a browser without WebGPU: what the reader misses. */
  unsupportedNote: string;
  /** What the controls show before the scene file is loaded. */
  placeholder: V;
  /** The field of view's range, in whole degrees. */
  fovRange: readonly [number, number];
  /** The view `file` opens with; throws when it has no camera to steer from. */
  viewOf(file: SceneFile): V;
  /** The scene file `base` seen with `view` at `width`×`height`. */
  sceneFor(base: SceneFile, view: V, width: number, height: number, world: World): string;
  /**
   * A drag by (dx, dy) CSS pixels across a frame of `size`; `alt` is Shift
   * or the right button.
   */
  drag(
    view: V,
    dx: number,
    dy: number,
    alt: boolean,
    size: { width: number; height: number },
    file: SceneFile,
  ): V;
  /** The wheel, a pinch, + and −: `factor` below 1 moves closer or forward. */
  zoom(view: V, factor: number, file: SceneFile): V;
  /** An arrow key's step of (dx, dy) degrees; `alt` is Shift. */
  arrow(view: V, dx: number, dy: number, alt: boolean, file: SceneFile): V;
  /** Another key the model knows (lower case), or undefined. */
  key?(view: V, key: string, file: SceneFile): V | undefined;
  /** The view with another field of view, in whole degrees. */
  withFov(view: V, fovDeg: number, file: SceneFile): V;
  /**
   * The preset row, the first the view the figure opened with; `view`, the
   * view shown, when the row depends on it (Demo 6's site).
   */
  presets(start: V, view?: V): CameraPreset<V>[];
  /** The note under the presets before the reader first steers. */
  openingNote(start?: V): string;
  /** The model's controls after the field of view, and in the diagnostics row. */
  controls?(props: ControlProps<V>): ReactNode;
  diagnostics?(props: ControlProps<V>): ReactNode;
  /**
   * Drawn over the picture, poster and live canvas alike, as a game's HUD:
   * decoration only (the controls say the same in words), so it takes no
   * pointer and is hidden from assistive technology.
   */
  overlay?(view: V): ReactNode;
  /**
   * The scene's own dials (not the camera's), on a row of their own in a
   * group named `sceneLegend`.
   */
  sceneControls?(props: ControlProps<V>): ReactNode;
  sceneLegend?: string;
  /**
   * The dial the figure is about (the Interstellar figure's film look or
   * physics), in a group named `leadLegend` right under the FPS row, before
   * the caption, so it is the first control a reader meets.
   */
  leadControls?(props: ControlProps<V>): ReactNode;
  leadLegend?: string;
}
