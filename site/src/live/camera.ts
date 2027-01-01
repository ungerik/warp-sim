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
//   presets(start, view), openingNote  the view presets and their note
//   presetsLabel, readout              a label before them, the view in numbers
//   leadControls, leadNote, leadLegend what changes the picture most, first in
//                                      the group right under the picture
//   sceneControls, sceneLegend         the cards of dials, laid out by the model
//   controls                           the camera's switches, where the model
//                                      lays out no cards of its own
//   diagnostics                        for checking the renderer, in the fold
//   overlay                            a HUD drawn over the picture

import type { ReactNode } from 'react';

import type { ViewSettings } from './viewSettings';
import type { Vec3 } from './math';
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
   * holds eleven numbers per bubble, the scene file's fields: centre, radius,
   * wall, speed, direction and clock rate, and its shape (0 a sphere, 1
   * Lazar's heart).
   */
  staticPoint?(bubbles: readonly number[], point: Vec3, direction: Vec3): Vec3 | undefined;
}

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
   * playback can stop instead of retrying.
   */
  tick(next: (view: V) => V): boolean;
  /** Whether the WebGPU canvas is currently live in view (active or done). */
  live?: boolean;
  /** Whether the controls take moves: also with the picture off screen, but not once the figure failed. */
  usable?: boolean;
  /** The live figure's world, as the scene the view makes sees it. */
  world: World;
  /** The scene JSON last sent to the renderer (including any orbited ray-inspection camera). */
  scene?: () => string | undefined;
}

/** What a model's cards get: its controls' props and the camera's pieces to place. */
export interface PanelProps<V> extends ControlProps<V> {
  /** The field-of-view slider. */
  fov: ReactNode;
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
  settings?: ViewSettings<V>;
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
  /**
   * The one pointer going down at `place` (fractions of the picture's width
   * and height), before any drag: for a model whose picture holds something
   * to take hold of. `alt` as for `drag`. `release` follows once it is up, or
   * a second finger makes it a pinch.
   */
  press?(view: V, place: { x: number; y: number }, alt: boolean, file: SceneFile): V;
  release?(view: V, file: SceneFile): V;
  /** The wheel, a pinch, + and −: `factor` below 1 moves closer or forward. */
  zoom(view: V, factor: number, file: SceneFile): V;
  /**
   * The pointer over the picture with no button down, as fractions of its
   * width and height, or undefined once it leaves: for a model that says
   * something about the place pointed at. Clears neither preset nor hint.
   */
  point?(view: V, place: { x: number; y: number } | undefined, file: SceneFile): V;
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
  /**
   * The preset `view` counts as, by name, where every view is one of them
   * (ranges of a dial): then the row and its note follow the view instead of
   * the button last pressed.
   */
  presetOf?(view: V): string;
  /** The note under the presets before the reader first steers. */
  openingNote(start?: V): string;
  /**
   * A label before the view presets ("Look"), where the group under the
   * picture holds more than them.
   */
  presetsLabel?: string;
  /** The view in numbers (the distance), at the end of the line under the view presets. */
  readout?(props: ControlProps<V>): ReactNode;
  /** The camera's own switches, beside the field of view (unless `sceneControls` lays the cards out). */
  controls?(props: ControlProps<V>): ReactNode;
  /** What a debug layer (debug.ts) does not say about this scene's pictures. */
  debugNote?: string;
  /** For checking the renderer: in the fold at the figure's end. */
  diagnostics?(props: ControlProps<V>): ReactNode;
  /**
   * Drawn over the picture, poster and live canvas alike, as a game's HUD:
   * decoration only (the controls say the same in words), so it takes no
   * pointer and is hidden from assistive technology. `moved` says that the
   * picture is taken from elsewhere than the view's own camera, to look
   * round a recorded light ray: what marks places in it must not be drawn.
   */
  overlay?(view: V, moved: boolean): ReactNode;
  /**
   * The figure's cards (`ui-card`, two columns, `ui-wide` for a full row)
   * under the caption: the scene's dials and the camera's, laid out by the
   * model, which places the field-of-view slider it is handed.
   */
  sceneControls?(props: PanelProps<V>): ReactNode;
  /** The name of the cards' group. */
  sceneLegend?: string;
  /**
   * What changes the picture most (the Interstellar figure's film look or
   * physics, the voyage's playback, Demo 6's bubbles), first in the group
   * right under the picture, which is named `leadLegend`.
   */
  leadControls?(props: ControlProps<V>): ReactNode;
  /** A note of the model's own on the group's last line, beside the note on the view. */
  leadNote?(props: ControlProps<V>): ReactNode;
  leadLegend?: string;
}
