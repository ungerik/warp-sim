// The interactive figure of the showcase: a scene the reader steers. It is
// the live figure of Renderer.tsx (poster first, live once in view, the
// same fallbacks and labels) with a camera the reader steers, and every
// change of the camera, the field of view or a toggle is a new revision of
// the scene (the camera model makes the scene file; the renderer previews
// it at reduced resolution and traces it at full resolution once the
// reader stops). The camera model (camera.ts) says what the camera is and
// how the controls move it: Demo 1's black hole by default (`blackHole`
// below, over view.ts), Demo 6's desert (ground.tsx).
//
// Demo 1's controls (each model's legend says what its own do; Demo 6's
// walk and look around, ground.tsx):
//
//   drag            orbit the hole          wheel, pinch, + / −   closer, farther
//   Shift-drag,     look around             [ and ]               field of view
//   right-drag                              arrows (Shift: look)  orbit in 5° steps
//
//   FPS readout       over the picture's top right corner, while Show FPS
//                     is on
//   light rays        over the picture, while Click to draw light rays is
//                     on: a click records the pixel's ray, and from then on
//                     drags and zooms move the camera around what the last
//                     one came from: the surface it met, or its bend when
//                     it came from the sky (ray-view.ts)
//   source line       directly below the picture: what it shows, as below
//                     every figure
//   lead group        what changes the picture most, right under it: the
//                     model's own (the Interstellar look, the voyage's
//                     playback, Demo 6's bubbles), the view presets with
//                     the drag hint, and the note on the view chosen with
//                     the view in numbers
//   caption           what the picture shows, before the dials
//   cards             the dials by topic (widgets.css): the field of view
//                     (whole degrees) and the model's own (Demo 1: flat
//                     space; Demo 6: the bubble, the craft, the site)
//   fold              closed until asked for, what is for checking the
//                     renderer: the readout's switch (Show FPS) and the
//                     rate the previews keep at least (Min FPS: 30, 60 or
//                     120 new pictures a second while the reader steers),
//                     the picture coloured by its light rays (debug.ts,
//                     its legend over the picture; `?debug=steps` in the
//                     page's address opens the figure with it), the switch
//                     for the light rays (`?debug=rays`), the revision
//                     id (and Demo 1's numbered grid sky of the validation
//                     figures), and a legend of the keys
//
// The FPS readout leads with the rate Min FPS governs: how many new
// pictures (complete previews, full images) the renderer puts on the canvas
// per second. Then the screen's rate, how often the page is drawn: the
// display's refresh (120 Hz on a ProMotion screen) while the page keeps up,
// whatever Min FPS, and its longest frame, and the preview's size, which
// follows the GPU. The readout lies over the canvas, as FPS readouts do, and
// only while asked for; it takes no pointer, and it is no part of the scene
// or its pixels: changing it is no new revision. The switches and the
// controls are below the picture, and take their place before the figure is
// live (disabled until it is), so the caption and the page below do not move
// when they arrive. Once the scene file has loaded the controls stay usable
// while the picture is out of view (on a small screen the reader scrolls
// past it to reach them), unless the figure failed: the next start renders
// what they set.
//
// The canvas renders at the frame's size in device pixels (at most
// MAX_CANVAS_WIDTH wide), not at the scene file's. The poster is the scene
// file's camera; once the reader has changed the scene, a start (the figure
// scrolled back into view) previews the reader's view first, and the
// complete preview, opaque, covers the poster.

import { type ReactNode, useCallback, useContext, useEffect, useId, useMemo, useRef, useState } from 'react';

import { PageQuery, updateQuery, useSetting } from '../settings';
import { cameraFields, sharedView, writeView } from '../live/viewSettings';
import { DEFAULT_TARGET, TARGET_OPTIONS } from '../live/budget';

import type { Vec3 } from '../live/math';
import { type CameraModel, type CameraPreset, type ControlProps, WHEEL_ZOOM, type World } from '../live/camera';
import { type DebugLayer, debugFromSearch } from '../live/debug';
import type { FigureState, FrameStats, Scheduler, Snapshot } from '../live/controller';
import { type Engine, SceneError, type StartOptions } from '../live/engine';
import type { PreparedEdit } from '../live/terrain';
import {
  approach,
  changeOf,
  type Frame,
  frameOf,
  pivotOf,
  type RayLine,
  shift,
  turnAround,
  withFrame,
} from '../live/ray-view';
import type { LiveSlot } from '../live/slot';
import {
  applyPreset,
  clampView,
  FOV_RANGE,
  limitsForScene,
  look,
  orbit,
  poseOf,
  presetsFor,
  type SceneFile,
  sceneFor,
  steppedFov,
  type View,
  viewOfScene,
  withFov,
  zoom,
} from '../live/view';
import { DebugLayerControls, DebugLegend, RayControls } from './DebugLayers';
import { RayLines } from './RayLines';
import { FigureFrame, FigureStatus, SceneText, useLiveFigure } from './Renderer';
import { Dial, Switch, ValuesPending } from './widgets';
import './orbit.css';

export interface OrbitViewProps<V extends { fovDeg: number } = View> {
  /**
   * URL of the scene file: for the default model a black hole at the origin
   * (any mass: the controls work in units of it).
   */
  scene: string;
  /** The camera model: Demo 1's black hole when absent. */
  model?: CameraModel<V>;
  /**
   * Prepares a start once the scene file is loaded: the height assets a
   * desert stands on (`fetchAssets`); `again` after a start that failed
   * (a Retry), so nothing cached from it is reused.
   */
  prepareStart?: (sceneUrl: string, sceneJson: string, again: boolean) => Promise<Partial<StartOptions>>;
  /** The source line while prepareStart runs ("loading the terrain"). */
  preparingNote?: string;
  /**
   * Prepares an edit off the main thread before its scene reaches the live
   * renderer (e.g. building a procedural terrain in a Web Worker). Return
   * `undefined` when the scene is ready now; aborting `signal` cancels a build
   * the reader moved away from.
   */
  prepareEdit?: (sceneJson: string, signal: AbortSignal) => PreparedEdit | undefined;
  /**
   * The Min FPS the previews aim at until the reader picks another, one of
   * TARGET_OPTIONS (DEFAULT_TARGET when absent).
   */
  previewTarget?: (typeof TARGET_OPTIONS)[number];
  /** URL of the still of the scene file's camera (the CLI's GPU column). */
  poster: string;
  /** The scene file's image size. */
  width: number;
  height: number;
  alt: string;
  caption?: ReactNode;
  /** For tests: the renderer, the live slot and the frame scheduler. */
  engine?: Engine;
  slot?: LiveSlot;
  scheduler?: Scheduler;
}

/** The widest canvas the figure renders, in device pixels. */
export const MAX_CANVAS_WIDTH = 1920;

/** The canvas size for a frame `cssWidth` wide on a screen of `pixelRatio`, in the scene's shape. */
export function canvasSize(
  cssWidth: number,
  pixelRatio: number,
  sceneWidth: number,
  sceneHeight: number,
): [number, number] {
  const width = cssWidth > 0 ? Math.round(Math.min(MAX_CANVAS_WIDTH, cssWidth * pixelRatio)) : sceneWidth;
  return [width, Math.max(1, Math.round((width * sceneHeight) / sceneWidth))];
}

/** Degrees of orbit per CSS pixel dragged across a frame `width` wide: the full width turns half a circle. */
const orbitPerPixel = (width: number) => 180 / Math.max(width, 1);

/** A pointer that moved less than this, in CSS pixels, clicked instead of dragging. */
const CLICK_SLOP = 4;

/** The most light rays recorded at a time. */
const MOST_ASKED = 8;

/** Whether the picture shows the scene: live, or done rendering it. */
const isRendered = (state: FigureState) => state === 'live' || state === 'done';

/** How near the ground, in scene units (metres), the camera moved around a light ray may come. */
const EYE_ABOVE_GROUND = 0.3;

/** Steps of the keyboard controls. */
const KEY_ORBIT_DEG = 5;
const KEY_ZOOM = 0.8;
const KEY_FOV = 1.2;

/**
 * The distance readout: three significant digits, no exponent, and four
 * below 10 M, so a camera at the nearest distance, 2.001 M, does not read
 * as one on the horizon.
 */
export function formatDistance(distance: number): string {
  // By the rounded value: 999.6 is 1000 (not 1.00e+3), 9.9996 is 10.0.
  if (Number(distance.toPrecision(3)) >= 1000) return distance.toFixed(0);
  return distance.toPrecision(Number(distance.toPrecision(4)) < 10 ? 4 : 3);
}

/** The distance readout's widest text (its digits are of one width): the place it keeps. */
export const READOUT_WIDEST = 'flat space, r = 0.000 M';

/** The FPS readout's longest line, in characters, and its most lines: its box's size. */
export const FPS_LINE_CHARS = 30;
export const FPS_LINES = 4;

/**
 * The FPS readout's lines for a figure in `snapshot`'s state aiming at
 * `target` new pictures a second: the renderer's pictures, the screen's rate
 * and the longest frame, the resolution drawn. Each fits FPS_LINE_CHARS, so
 * the box over the picture stays narrow on a phone and keeps its width.
 */
export function fpsLines(snapshot: Snapshot, target: number): string[] {
  const sizes = snapshot.sizes ?? { width: 0, height: 0, previewWidth: 0, previewHeight: 0 };
  const size = (w: number, h: number) => `${w}×${h}`;
  const resolution = snapshot.previewing
    ? `preview ${size(sizes.previewWidth, sizes.previewHeight)} of ${size(sizes.width, sizes.height)}`
    : `full ${size(sizes.width, sizes.height)}`;
  if (snapshot.state === 'done') return ['idle: the picture is complete', resolution];
  const s: FrameStats | undefined = snapshot.stats;
  if (!s || s.pageFps === 0) return ['measuring…', resolution];
  return [
    `${s.picturesPerSecond.toFixed(1)} fps · min ${target}`,
    `screen ${s.pageFps.toFixed(0)} Hz`,
    `longest frame ${s.longestFrameMs.toFixed(1)} ms`,
    resolution,
  ];
}

/** The preset note once the reader has steered away from every preset. */
export const OWN_VIEW = 'Your own view: drag the picture, or choose a preset above.';

/** The preset note after a move made while the picture is not live. */
export const PENDING_NOTE = 'Shown once the picture is back in view.';

/**
 * The preset note while the camera is moved around the light rays: the
 * model's readouts know only its own view, the one before that.
 */
export const RAYS_NOTE = 'Seen from beside the light rays: the numbers shown are of the view before.';

/** The preset note before the reader first steers: where the figure opens. */
export function openingNote(start?: View): string {
  return start
    ? `The view the figure opens with, from ${formatDistance(start.distance)} M.`
    : 'The view the figure opens with.';
}

/** The controls, for the frame's accessible name and the visible legend. */
export const KEY_LEGEND =
  'Drag to orbit, Shift-drag to look around, scroll or pinch to move closer. Keys, once you click the picture: arrows orbit (Shift: look around), + and − move closer and farther, [ and ] change the field of view, Home resets.';

/**
 * A hand sweeping left and right over the middle of the picture a second
 * after it first goes live (the first picture shown first), until the reader
 * steers: the picture can be grabbed and dragged.
 * It plays once (orbit.css), then calls `onDone`; it takes no pointer, so a
 * drag that starts on it steers. Decorative: the frame's accessible name and
 * the hint below the picture say the same in words.
 */
export function DragCue({ onDone }: { onDone: () => void }) {
  const cue = useRef<HTMLDivElement>(null);
  const done = useRef(onDone);
  done.current = onDone;
  // A listener of its own: where a browser lacks AnimationEvent, React's
  // onAnimationEnd listens for the prefixed event instead.
  useEffect(() => {
    const element = cue.current;
    if (!element) return;
    // The hand's own sweep ends first and bubbles here: only the cue's fade ends it.
    const onEnd = (e: Event) => e.target === element && done.current();
    element.addEventListener('animationend', onEnd);
    return () => element.removeEventListener('animationend', onEnd);
  }, []);
  return (
    <div ref={cue} className="warp-drag-cue" aria-hidden="true">
      <span className="warp-drag-cue-badge">
        <svg className="warp-drag-cue-arrow" viewBox="0 0 8 16">
          <path d="M6 3 1.5 8 6 13" />
        </svg>
        <span className="warp-drag-cue-track">
          <svg className="warp-drag-cue-hand" viewBox="0 0 24 24">
            <path d="M9 16V4.5a1.5 1.5 0 0 1 3 0V11" />
            <path d="M12 10.5v-1a1.5 1.5 0 0 1 3 0V11" />
            <path d="M15 11v-.5a1.5 1.5 0 0 1 3 0V12" />
            <path d="M18 12v-.5a1.5 1.5 0 0 1 3 0V15c0 4-2.5 6.5-6.5 6.5H13c-2 0-3.3-.8-4.5-2l-3.3-3.4a1.4 1.4 0 0 1 2-2L9 16" />
          </svg>
        </span>
        <svg className="warp-drag-cue-arrow" viewBox="0 0 8 16">
          <path d="M2 3 6.5 8 2 13" />
        </svg>
      </span>
    </div>
  );
}

/** What the controls show before the scene file is loaded: their place, disabled. */
const PLACEHOLDER: View = {
  distance: 20,
  azimuthDeg: -90,
  elevationDeg: 10,
  yawDeg: 0,
  pitchDeg: 0,
  fovDeg: 75,
  flat: false,
  gridSky: false,
};

/** Demo 1's camera: a black hole the reader flies around (view.ts). */
export const blackHole: CameraModel<View> = {
  roleDescription: 'black hole view',
  legend: KEY_LEGEND,
  hint: 'Drag the picture to fly around',
  unsupportedNote: 'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly around it.',
  placeholder: PLACEHOLDER,
  settings: {
    fields: (v) => ({ ...cameraFields(v), gridSky: v.gridSky, flat: v.flat }),
    clamp: (view, file) => clampView(view, limitsForScene(file)),
  },
  fovRange: FOV_RANGE,
  viewOf(file) {
    const view = viewOfScene(file);
    if (!Object.values(poseOf(view)).flat().every(Number.isFinite)) {
      throw new Error('the camera has no position, look_at or up to steer from');
    }
    return view;
  },
  sceneFor: (base, view, width, height) => sceneFor(base, view, width, height),
  drag(view, dx, dy, alt, size, file) {
    const limits = limitsForScene(file);
    if (alt) {
      // Grab the sky: it follows the pointer.
      const perPixel = view.fovDeg / Math.max(size.height, 1);
      return look(view, -dx * perPixel, dy * perPixel, limits);
    }
    const perPixel = orbitPerPixel(size.width);
    return orbit(view, -dx * perPixel, dy * perPixel, limits);
  },
  zoom: (view, factor, file) => zoom(view, factor, limitsForScene(file)),
  arrow: (view, dx, dy, alt, file) =>
    alt ? look(view, dx, dy, limitsForScene(file)) : orbit(view, dx, dy, limitsForScene(file)),
  withFov: (view, fovDeg, file) => withFov(view, fovDeg, limitsForScene(file)),
  presets: (start) =>
    presetsFor(start).map((p) => ({
      name: p.name,
      description: p.description,
      apply: (view, file) => applyPreset(view, p, limitsForScene(file)),
    })),
  openingNote,
  controls: ({ view, file, steer }: ControlProps<View>) => (
    <Switch
      checked={view.flat}
      onChange={(flat) => file && steer((v) => clampView({ ...v, flat }, limitsForScene(file)))}
    >
      Flat space (no black hole)
    </Switch>
  ),
  // Not a live region: a wheel or a drag changes it many times a second.
  // It keeps the width of its widest text, so it never moves to a line of
  // its own as the distance changes.
  readout: ({ view, file }: ControlProps<View>) => (
    <span className="ui-keep warp-readout" data-keep={READOUT_WIDEST}>
      <span>
        {file ? `${view.flat ? 'flat space, ' : ''}r = ${formatDistance(view.distance)} M` : 'r = … M'}
      </span>
    </span>
  ),
  diagnostics: ({ view, file, steer }: ControlProps<View>) => (
    <Switch
      checked={view.gridSky}
      onChange={(gridSky) => file && steer((v) => clampView({ ...v, gridSky }, limitsForScene(file)))}
    >
      Numbered grid sky (as in the validation figures)
    </Switch>
  ),
};

export function OrbitView<V extends { fovDeg: number } = View>({
  scene,
  model: given,
  prepareStart,
  preparingNote,
  prepareEdit,
  previewTarget = DEFAULT_TARGET,
  poster,
  width,
  height,
  alt,
  caption,
  engine,
  slot,
  scheduler,
}: OrbitViewProps<V>) {
  const model = (given ?? blackHole) as unknown as CameraModel<V>;
  // The scene file and the canvas size of the current start, and the view
  // the reader steers; the view survives the figure stopping and starting.
  const base = useRef<SceneFile | undefined>(undefined);
  const size = useRef<[number, number]>([width, height]);
  /** The scene file as first loaded and its view: the presets and the limits. */
  const [start, setStart] = useState<{ file: SceneFile; view: V } | undefined>(undefined);
  const [view, setView] = useState<V | undefined>(undefined);
  const viewRef = useRef<V | undefined>(undefined);
  /** What the next start passes the renderer besides the scene. */
  const prepared = useRef<Partial<StartOptions>>({});
  /** The scene last sent to the renderer: the same scene twice is one revision, not two. */
  const sent = useRef<string | undefined>(undefined);
  /** The reader has changed the scene: the poster shows another one. */
  const edited = useRef(false);
  const query = useContext(PageQuery);
  const prefix = model.settings?.prefix ?? '';
  const [showFps, setShowFps] = useSetting<boolean>(prefix + 'showFps', false);
  /** The reader has steered once: the hint below the picture goes. */
  const [steered, setSteered] = useState(false);
  /** The drag cue over the live picture has played once. */
  const [cueDone, setCueDone] = useState(false);
  /**
   * The reader moved while the figure was not live (the picture scrolled
   * away): the next start renders the move, and the note says so until then.
   */
  const [pending, setPending] = useState(false);
  /** New previews per second aimed for while the reader steers. */
  const [target, setTarget] = useSetting<number>(prefix + 'minFps', previewTarget, TARGET_OPTIONS);
  /** What colours the picture by its light rays, and how far it covers it. */
  const legacy = useMemo(() => query && debugFromSearch(query.toString()), [query]);
  const [debugLayer, setDebugLayer] = useSetting<DebugLayer>(
    prefix + 'layer', legacy && legacy !== 'rays' ? legacy : 'picture', ['picture', 'steps', 'evaluations', 'ending'],
  );
  const [debugOpacity, setDebugOpacity] = useSetting<number>(prefix + 'opacity', 1, (n) => n >= 0 && n <= 1);
  const fold = useRef<HTMLDetailsElement>(null);
  /** A click on the picture draws its pixel's light ray. */
  const [rayMode, setRayMode] = useSetting<boolean>(prefix + 'rays', legacy === 'rays');
  /** The light rays drawn, all through the scene as it is. */
  const [rays, setRays] = useState<readonly RayLine[]>([]);
  const raysRef = useRef<readonly RayLine[]>(rays);
  raysRef.current = rays;
  /** How many rays are being recorded. */
  const raysAsked = useRef(0);
  /** Bumped when the rays go, so one still being recorded is not drawn after. */
  const rayRun = useRef(0);
  /** Lets go of the rays still being recorded. */
  const forgetRays = useRef(() => {});
  /** Moves made while a ray is recorded: they wait for it, as it says what the camera turns around. */
  const held = useRef<(() => void)[]>([]);
  /** The camera moved around the rays, in place of the model's; the point it turns around. */
  const rayFrame = useRef<Frame | undefined>(undefined);
  const pivot = useRef<Vec3 | undefined>(undefined);
  /** The scene from `rayFrame` when no camera can stand there: the lines are drawn without the picture. */
  const bareScene = useRef<string | undefined>(undefined);
  /** The live view's ground, for a model that walks on it. */
  const world = useRef<World>({ terrainHeight: () => Number.NaN });
  const presetsId = useId();
  const captionId = useId();
  /** The preset the view was last moved to, until the reader steers away. */
  const [preset, setPreset] = useState<CameraPreset<V> | undefined>(undefined);
  /** The frame's width in CSS pixels. */
  const frameWidth = useRef<() => number>(() => 0);
  /** The last start failed: the next one fetches the scene file and prepares afresh. */
  const failedBefore = useRef(false);
  /** The scene file as the first start fetched it, for the later ones. */
  const [sceneText] = useState(() => new SceneText());
  /** A start has built its scene: moves have a file to build theirs from. */
  const [ready, setReady] = useState(false);
  /** prepareStart is running. */
  const [preparing, setPreparing] = useState(false);
  /** Latest loadScene call that entered prepareStart, so stale finally blocks cannot clear it. */
  const preparingLoad = useRef(0);
  /** Note shown while an edit is preparing off the main thread (e.g. Arizona terrain). */
  const [editPreparing, setEditPreparing] = useState<string | undefined>(undefined);
  /** Notice from a failed off-thread edit build (rolled back to the previous view). */
  const [editNotice, setEditNotice] = useState<string | undefined>(undefined);
  const editBuild = useRef<
    { token: number; key: string; abort: AbortController; rollback: V; wasEdited: boolean } | undefined
  >(undefined);
  const loadBuild = useRef<{ ac: AbortController; cancelled: boolean } | undefined>(undefined);
  /** Latest loadScene call still running before returning its scene to engine.start. */
  const loadSceneActive = useRef<number | undefined>(undefined);
  const editToken = useRef(0);
  const cancelEditBuild = useCallback(() => {
    const active = editBuild.current;
    const loading = loadBuild.current;
    if (!active && !loading) return;
    editBuild.current = undefined;
    loadBuild.current = undefined;
    active?.abort.abort();
    loading?.ac.abort();
    setEditPreparing(undefined);
  }, []);
  useEffect(
    () => () => {
      if (loadBuild.current) loadBuild.current.cancelled = true;
      cancelEditBuild();
    },
    [cancelEditBuild],
  );

  /** The scene of `v`, seen from the camera moved around the light rays, if it was. */
  const sceneOf = useCallback(
    (file: SceneFile, v: V, canvas: readonly [number, number]) => {
      const json = model.sceneFor(file, v, ...canvas, world.current);
      return rayFrame.current && !bareScene.current ? withFrame(json, rayFrame.current) : json;
    },
    [model],
  );
  /** Takes the rays drawn off the picture; those being recorded go on. */
  const hideRays = useCallback(() => {
    raysRef.current = [];
    setRays([]);
    rayFrame.current = undefined;
    bareScene.current = undefined;
    pivot.current = undefined;
  }, []);
  /** Lets go of the rays being recorded, and of the moves that wait for them. */
  const letGo = useCallback(() => {
    rayRun.current += 1;
    held.current = [];
    forgetRays.current();
  }, []);

  const loadScene = useCallback(async (renderer?: Promise<unknown>) => {
    // A figure back in view starts from the file it loaded; a Retry fetches
    // the file and the assets again.
    const again = failedBefore.current;
    failedBefore.current = false;
    const loadToken = ++preparingLoad.current;
    loadSceneActive.current = loadToken;
    if (loadBuild.current) {
      const prev = loadBuild.current;
      prev.cancelled = true;
      loadBuild.current = undefined;
      prev.ac.abort();
    }
    if (prepareStart) setPreparing(true);
    try {
      let file: SceneFile;
      let view: V;
      const notAScene = (err: unknown) =>
        new SceneError(`not a scene file: ${err instanceof Error ? err.message : String(err)}`);
      try {
        const text = await sceneText.load(scene, again);
        // Anything the view cannot make of the file (no JSON, no camera, a
        // camera without its vectors) is the scene's fault, not the GPU's.
        try {
          file = JSON.parse(text) as SceneFile;
          if (!file?.camera || !Array.isArray(file.entities)) throw new Error('no camera or entities');
          const reuse = viewRef.current && !(again && !edited.current);
          view = reuse ? viewRef.current! : model.viewOf(file);
        } catch (err) {
          throw notAScene(err);
        }
        // The view, and with it the controls, is the figure's from here on,
        // whether or not the assets and the renderer load.
        if (!viewRef.current || (again && !edited.current)) {
          const opening = view;
          if (query && model.settings) {
            view = sharedView(model.settings, query, opening, file);
            if (view !== opening) {
              edited.current = true;
              setSteered(true);
              // Recover a preset's pressed button and caption from its values.
              const { fields } = model.settings;
              const saved = fields(view);
              setPreset(model.presets(opening, view).find((p) => {
                const candidate = fields(p.apply(view, file));
                return Object.keys(saved).every((key) => saved[key] === candidate[key]);
              }));
            }
          }
          viewRef.current = view;
          setView(view);
          setStart({ file, view: opening });
        }
        if (prepareStart) {
          prepared.current = await prepareStart(scene, text, again);
        } else {
          prepared.current = {};
        }
      } finally {
        if (prepareStart && preparingLoad.current === loadToken) setPreparing(false);
      }
      // The renderer loaded while the file and its assets did: its helper
      // moves a camera out of a flow too near light's speed (world.staticPoint),
      // before the view that would refuse it exists.
      await renderer;
      if (preparingLoad.current !== loadToken) {
        throw new DOMException('Cancelled', 'AbortError');
      }
      let json: string;
      let canvas: [number, number];
      try {
        canvas = canvasSize(
          frameWidth.current(),
          globalThis.devicePixelRatio || 1,
          file.camera.width,
          file.camera.height,
        );
        json = sceneOf(file, viewRef.current ?? view, canvas);
      } catch (err) {
        throw notAScene(err);
      }
      if (prepareEdit) {
        while (true) {
          if (preparingLoad.current !== loadToken) {
            throw new DOMException('Cancelled', 'AbortError');
          }
          const ac = new AbortController();
          const prep = prepareEdit(json, ac.signal);
          if (!prep) {
            if (editBuild.current) cancelEditBuild();
            break;
          }
          const entry = { ac, cancelled: false };
          loadBuild.current = entry;
          setEditPreparing(prep.note);
          let failed = false;
          try {
            await prep.ready;
          } catch (err) {
            failed = true;
            if (entry.cancelled || preparingLoad.current !== loadToken) {
              // The start itself was cancelled or superseded (e.g. scrolled out
              // of view): abort without mutating `sent.current` or component state.
              throw err;
            }
            if (ac.signal.aborted) {
              // Switched away via `steer` while starting: rebuild json for the
              // current view and re-check `prepareEdit` so an unbuilt scene never
              // slips through to `startInteractive`.
              json = sceneOf(file, viewRef.current ?? view, canvas);
              continue;
            }
            // Worker or install failure: roll back to the pre-edit view (or the
            // file's view) with a notice rather than wedging the figure in `failed`.
            const activeEdit = editBuild.current;
            // On a shared first load keep the requested URL available for Retry.
            if (!activeEdit && query && edited.current && !base.current) throw err;
            const rollback = activeEdit?.key === prep.key ? activeEdit.rollback : model.viewOf(file);
            const prevEdited = activeEdit?.key === prep.key ? activeEdit.wasEdited : false;
            if (activeEdit?.key === prep.key) {
              editBuild.current = undefined;
              activeEdit.abort.abort();
            }
            viewRef.current = rollback;
            setView(rollback);
            edited.current = prevEdited;
            setEditNotice(err instanceof Error ? err.message : String(err));
            json = sceneOf(file, rollback, canvas);
          } finally {
            if (loadBuild.current === entry) loadBuild.current = undefined;
            if (!editBuild.current && !loadBuild.current) setEditPreparing(undefined);
          }
          if (!failed) {
            if (entry.cancelled || preparingLoad.current !== loadToken) {
              throw new DOMException('Cancelled', 'AbortError');
            }
            // Join succeeded: consume any matching off-screen editBuild so
            // sendMove's handler does not fire a redundant LiveView.update once
            // start() finishes, and re-read viewRef for any concurrent edits.
            const activeEdit = editBuild.current;
            if (activeEdit?.key === prep.key) {
              editBuild.current = undefined;
              activeEdit.abort.abort();
              setEditPreparing(undefined);
            }
            json = sceneOf(file, viewRef.current ?? view, canvas);
            continue;
          }
          break;
        }
      }
      base.current = file;
      size.current = canvas;
      sent.current = json;
      setReady(true);
      return json;
    } finally {
      if (loadSceneActive.current === loadToken) loadSceneActive.current = undefined;
    }
  }, [scene, model, sceneOf, prepareStart, prepareEdit, cancelEditBuild, sceneText, query]);

  const live = useLiveFigure({
    scene,
    loadScene,
    // The poster shows the scene file's camera: once the reader has changed
    // the scene, the preview of their view comes first and covers it.
    startOptions: () => ({ ...prepared.current, interactive: true, previewFirst: edited.current }),
    engine,
    slot,
    scheduler,
  });
  forgetRays.current = () => controller.forgetRays();
  frameWidth.current = () => live.frame.current?.clientWidth ?? 0;
  const { snapshot, controller } = live;
  world.current = {
    terrainHeight: (x, y) => controller.terrainHeight(x, y),
    staticPoint: (bubbles, point, direction) => controller.staticPoint(bubbles, point, direction),
  };
  const active = isRendered(snapshot.state);
  useEffect(() => {
    if (active) setPending(false);
  }, [active]);
  // Abort a loadScene terrain build if the start was cancelled (e.g. scrolled away).
  useEffect(() => {
    if (snapshot.state !== 'starting' && loadBuild.current) {
      const entry = loadBuild.current;
      loadBuild.current = undefined;
      entry.cancelled = true;
      entry.ac.abort();
    }
  }, [snapshot.state]);
  /**
   * The controls take moves once a start has built its scene, also while
   * the picture is off screen, until the figure fails.
   */
  const usable = ready && snapshot.state !== 'failed';
  useEffect(() => {
    if (snapshot.state === 'failed') failedBefore.current = true;
  }, [snapshot.state]);
  // The figure's controller aims its previews at the reader's rate.
  useEffect(() => controller.setPreviewTarget(target), [controller, target]);
  useEffect(
    () => controller.setDebugLayer(debugLayer, debugOpacity),
    [controller, debugLayer, debugOpacity],
  );
  // The page's address can ask for a layer. Read after hydration: the
  // prerendered page knows no address.
  useEffect(() => {
    const asked = debugFromSearch(window.location.search);
    if (!asked && !rayMode && debugLayer === 'picture' && !showFps && target === previewTarget) return;
    if (!query && asked) {
      if (asked === 'rays') setRayMode(true);
      else setDebugLayer(asked);
    }
    if (fold.current) fold.current.open = true;
  }, []);
  useEffect(() => {
    const settings = model.settings;
    if (!query || !settings || !start || !view || !steered) return;
    updateQuery(prefix + 'view', (params) =>
      writeView(params, settings, start.view, view),
    );
  }, [query, prefix, model, start, view, steered]);
  const presets = useMemo(() => model.presets(start?.view ?? model.placeholder, view), [model, start, view]);
  // The opening scene starts on presets[0] once loaded, until the reader
  // steers away (left unpressed before `start` arrives so prerendered HTML
  // claims no active view before the scene file is read).
  const ownPreset = view && model.presetOf?.(view);
  const activePresetName = ownPreset ?? preset?.name ?? (start && !steered ? presets[0]?.name : undefined);
  const ownNote = ownPreset && presets.find((p) => p.name === ownPreset)?.description;
  const longestNote = useMemo(
    () =>
      [OWN_VIEW, PENDING_NOTE, RAYS_NOTE, model.openingNote(start?.view), ...presets.map((p) => p.description)].reduce(
        (a, b) => (b.length > a.length ? b : a),
      ),
    [model, presets, start],
  );
  // The controls' place is kept from the start on; without WebGPU, or when
  // the scene never loaded, there are none.
  const shownView = view ?? model.placeholder;
  const controls =
    snapshot.state !== 'unsupported' && (view !== undefined || snapshot.state !== 'failed');

  /**
   * Sends a scene to the renderer. One it refuses while on screen (its
   * notice says why) is not kept as the one sent: false.
   */
  const sendScene = useCallback(
    (json: string): boolean => {
      const before = { json: sent.current, revision: controller.current.revision };
      const rendered = isRendered(controller.current.state);
      sent.current = json;
      controller.update(json);
      if (rendered && controller.current.notice && controller.current.revision === before.revision) {
        sent.current = before.json;
        return false;
      }
      return true;
    },
    [controller],
  );
  /**
   * Sends the view again where the ground the renderer stands on now puts
   * it: a walker placed before that ground was known (a start, or a switch
   * of site, whose ground the renderer takes with the edit). Nothing is
   * sent when the scene stays the same.
   */
  const reground = useCallback(() => {
    if (editBuild.current) return;
    const current = viewRef.current;
    if (!current || !base.current) return;
    const json = sceneOf(base.current, current, size.current);
    if (json !== sent.current) sendScene(json);
  }, [sceneOf, sendScene]);
  /**
   * Sends the scene of a move from `current`. When `prepareEdit` needs
   * off-thread work first, the move waits for it without stalling the page
   * and rolls back to `current` if the build fails; a view the renderer
   * refuses synchronously likewise rolls back to `current` (false).
   */
  const sendMove = useCallback(
    (current: V, json: string): boolean => {
      setEditNotice(undefined);
      const wasEdited = edited.current;
      // While a build runs, `current` was never rendered: a refused move goes
      // back to the view from before the build, which the picture shows.
      const building = editBuild.current;
      if (prepareEdit) {
        const ac = new AbortController();
        const prep = prepareEdit(json, ac.signal);
        if (prep) {
          const prev = editBuild.current;
          const rollback = prev && prev.key === prep.key ? prev.rollback : current;
          const prevEdited = prev && prev.key === prep.key ? prev.wasEdited : wasEdited;
          const token = ++editToken.current;
          editBuild.current = { token, key: prep.key, abort: ac, rollback, wasEdited: prevEdited };
          // Abort the old signal after subscribing to `prep` so same-key builds
          // stay alive in the worker while different-key builds terminate.
          prev?.abort.abort();
          edited.current = true;
          setEditPreparing(prep.note);
          if (!isRendered(controller.current.state)) setPending(true);
          void prep.ready.then(
            () => {
              // If loadScene is actively awaiting this build for a starting
              // figure, let loadScene own applying the scene so we do not queue
              // a duplicate controller.update().
              if (loadBuild.current) return;
              if (editBuild.current?.token !== token) return;
              editBuild.current = undefined;
              if (loadSceneActive.current !== undefined) {
                // loadScene is still assembling the start scene from viewRef
                // and will pass this view directly to engine.start without
                // queuing a redundant controller.update().
                setEditPreparing(undefined);
                return;
              }
              const latest = viewRef.current;
              const file = base.current;
              if (!latest || !file) {
                setEditPreparing(undefined);
                return;
              }
              const modelJson = model.sceneFor(file, latest, ...size.current, world.current);
              if (
                (raysRef.current.length + raysAsked.current > 0 ||
                  rayFrame.current ||
                  bareScene.current) &&
                sent.current &&
                changeOf(sent.current, modelJson) === 'scene'
              ) {
                hideRays();
                letGo();
              }
              const latestJson = sceneOf(file, latest, size.current);
              if (latestJson !== sent.current) {
                if (sendScene(latestJson)) {
                  reground();
                } else {
                  viewRef.current = rollback;
                  setView(rollback);
                  edited.current = prevEdited;
                }
              }
              setEditPreparing(undefined);
            },
            (err: unknown) => {
              if (loadBuild.current) return;
              if (editBuild.current?.token !== token) return;
              editBuild.current = undefined;
              setEditPreparing(undefined);
              viewRef.current = rollback;
              setView(rollback);
              edited.current = prevEdited;
              setEditNotice(err instanceof Error ? err.message : String(err));
              // The move took the light rays and the camera moved around them
              // away, but the picture is still seen from there: draw it from
              // the view restored.
              if (loadSceneActive.current === undefined) reground();
            },
          );
          return true;
        }
        cancelEditBuild();
      }
      edited.current = true;
      // Off the screen the move waits for the next start, which renders it.
      if (!isRendered(controller.current.state)) setPending(true);
      if (sendScene(json)) return true;
      const shown = building?.rollback ?? current;
      viewRef.current = shown;
      setView(shown);
      edited.current = building?.wasEdited ?? wasEdited;
      return false;
    },
    [controller, model, prepareEdit, cancelEditBuild, hideRays, letGo, sceneOf, sendScene, reground],
  );
  // Live on a new start: its ground is known now.
  useEffect(() => {
    if (snapshot.state === 'live') reground();
  }, [snapshot.state, reground]);

  /**
   * Moves to `next` and renders it, if it is another scene; `chosen` names
   * the preset it came from (any other move leaves the preset).
   */
  const steer = useCallback(
    (next: (v: V) => V, chosen?: CameraPreset<V>) => {
      const current = viewRef.current;
      if (!current || !base.current) return;
      const moved = next(current);
      const before = {
        frame: rayFrame.current,
        bare: bareScene.current,
        pivot: pivot.current,
        rays: raysRef.current,
        held: held.current,
      };
      let gone = false;
      // A view chosen now replaces the moves made before it.
      if (chosen) held.current = [];
      if (before.rays.length + raysAsked.current > 0) {
        // The rays drawn hold for this scene only. A view chosen for the
        // model's camera is seen from there, the rays still in it; the field
        // of view changes for the camera moved around them.
        const scene = (v: V) => model.sceneFor(base.current!, v, ...size.current, world.current);
        const change = changeOf(scene(current), scene(moved));
        if (change === 'scene') {
          gone = true;
          hideRays();
        } else if (change === 'camera' || chosen) {
          rayFrame.current = undefined;
          bareScene.current = undefined;
        } else if (before.bare && before.frame) {
          // Where no camera can stand, none can with another field of view.
          bareScene.current = withFrame(scene(moved), before.frame);
          viewRef.current = moved;
          setView(moved);
          return;
        }
      }
      const json = sceneOf(base.current, moved, size.current);
      // A move that changes nothing (a key or the wheel at a limit) leaves
      // the preset pressed and the hint shown; one that changes the view but
      // not the scene (walking or orbiting from the same camera) is kept.
      if (json === sent.current && !before.bare && !chosen && JSON.stringify(moved) === JSON.stringify(current)) return;
      viewRef.current = moved;
      setView(moved);
      setPreset(chosen);
      setSteered(true);
      if (json === sent.current && !before.bare) {
        // Back on the scene shown, a build is no longer wanted; but a start
        // may wait for the very build this scene needs, which goes on.
        if (editBuild.current || loadBuild.current) {
          const probe = new AbortController();
          const needed = prepareEdit?.(json, probe.signal);
          needed?.ready.catch(() => {});
          probe.abort();
          if (!needed) cancelEditBuild();
        }
        setEditNotice(undefined);
        return;
      }
      if (sendMove(current, json)) {
        if (gone) letGo();
        if (!editBuild.current) reground();
      } else {
        // The picture stays, with the rays in it and the moves that wait.
        held.current = before.held;
        rayFrame.current = before.frame;
        bareScene.current = before.bare;
        pivot.current = before.pivot;
        raysRef.current = before.rays;
        setRays(before.rays);
      }
    },
    [model, sceneOf, hideRays, letGo, sendMove, reground, prepareEdit, cancelEditBuild],
  );
  /**
   * Moves the camera around what the last light ray came from (`pivotOf`),
   * and renders the scene from there. Where the renderer refuses it (inside a
   * hole, or where space streams faster than light) the lines are drawn
   * without the picture. Above the ground it stays, where there is one.
   */
  const moveAround = useCallback(
    (next: (frame: Frame, pivot: Vec3, fovDeg: number) => Frame) => {
      const current = viewRef.current;
      if (!current || !base.current || !sent.current || !pivot.current) return;
      const { camera } = JSON.parse(bareScene.current ?? sent.current) as SceneFile;
      const frame = next(rayFrame.current ?? frameOf(camera), pivot.current, camera.vertical_fov_deg);
      const [x, y, z] = frame.position;
      const ground = world.current.terrainHeight(x, y);
      if (z < ground + EYE_ABOVE_GROUND) frame.position = [x, y, ground + EYE_ABOVE_GROUND];
      const wasBare = bareScene.current !== undefined;
      bareScene.current = undefined;
      rayFrame.current = frame;
      const json = sceneOf(base.current, current, size.current);
      setPreset(undefined);
      setSteered(true);
      if ((wasBare || json !== sent.current) && !sendMove(current, json)) bareScene.current = json;
      // Drawn anew with the lines, whose camera is this one.
      setView({ ...current });
    },
    [sceneOf, sendMove],
  );
  /** Draws the light ray of the pixel at (u, v), shares of the picture. */
  const drawRay = useCallback(
    async (u: number, v: number) => {
      const { current: json } = sent;
      // Without a picture there is no pixel to ask; and a key held down asks
      // for more rays than anyone can tell apart.
      if (!json || bareScene.current || raysAsked.current >= MOST_ASKED) return;
      const run = rayRun.current;
      raysAsked.current += 1;
      try {
        const ray = await controller.recordRay(u, v);
        // Cleared, or through a scene that is gone, meanwhile.
        if (rayRun.current !== run || changeOf(json, sent.current ?? '') === 'scene') return;
        pivot.current = pivotOf(ray, JSON.parse(json) as SceneFile);
        raysRef.current = [...raysRef.current, ray];
        setRays(raysRef.current);
      } catch {
        // The figure stopped, or says itself what failed.
      } finally {
        raysAsked.current -= 1;
        if (raysAsked.current === 0) held.current.splice(0).forEach((move) => move());
      }
    },
    [controller],
  );
  /** Takes the light rays off the picture, back to the camera they were clicked with. */
  const dropRays = useCallback(() => {
    const wasBare = bareScene.current !== undefined;
    letGo();
    hideRays();
    // The picture under the lines may be this very scene: sent all the same,
    // it takes the renderer's notice away.
    if (wasBare && viewRef.current && base.current) {
      sendScene(sceneOf(base.current, viewRef.current, size.current));
    } else reground();
  }, [hideRays, letGo, reground, sceneOf, sendScene]);
  /**
   * Advances an animated view (playback tick) without clearing the active
   * camera preset or drag hint.
   */
  const tick = useCallback(
    (next: (v: V) => V): boolean => {
      const current = viewRef.current;
      if (!current || !base.current) return false;
      const moved = next(current);
      if (moved === current) return true;
      if (raysAsked.current + raysRef.current.length > 0) {
        // Light rays hold for one moment: playback that moves the camera or
        // space stops while any is drawn, while a look-only tick (such as a
        // webcam sky frame) goes on with the rays kept.
        const scene = (v: V) => model.sceneFor(base.current!, v, ...size.current, world.current);
        const change = changeOf(scene(current), scene(moved));
        if (change !== 'look' && change !== 'none') return false;
        if (bareScene.current && rayFrame.current) {
          bareScene.current = withFrame(scene(moved), rayFrame.current);
          viewRef.current = moved;
          setView(moved);
          return true;
        }
      }
      const json = sceneOf(base.current, moved, size.current);
      if (json === sent.current && JSON.stringify(moved) === JSON.stringify(current)) return true;
      viewRef.current = moved;
      setView(moved);
      return json === sent.current || sendMove(current, json);
    },
    [model, sceneOf, sendMove],
  );
  const zoomBy = useCallback(
    (factor: number, file: SceneFile) => {
      if (raysRef.current.length > 0) moveAround((frame, point) => approach(frame, point, factor));
      else steer((v) => model.zoom(v, factor, file));
    },
    [model, moveAround, steer],
  );
  /** Makes a move of the camera now, or once the rays asked for are there. */
  const afterRays = useCallback((move: () => void) => {
    if (raysAsked.current > 0) held.current.push(move);
    else move();
  }, []);
  /** The scene file the moves are bounded by. */
  const fileOf = () => start?.file ?? base.current;

  // Dragging: one pointer orbits (Shift or the right button looks around),
  // two pinch to zoom. The middle button keeps the browser's autoscroll.
  const pointers = useRef(new Map<number, { x: number; y: number }>());
  const pinch = useRef<number | undefined>(undefined);
  /** Where the one pointer went down, until it moves away: a click so far. */
  const click = useRef<{ x: number; y: number } | undefined>(undefined);
  /** Whether the model was told of a pointer going down (`press`) and not yet up. */
  const pressed = useRef(false);
  const release = () => {
    const file = fileOf();
    if (!pressed.current || !file) return;
    pressed.current = false;
    tick((v) => model.release?.(v, file) ?? v);
  };
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!active || (e.pointerType === 'mouse' && e.button !== 0 && e.button !== 2)) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    pinch.current = undefined;
    const alone = pointers.current.size === 1 && (e.pointerType !== 'mouse' || e.button === 0);
    click.current = rayMode && alone && !e.shiftKey ? { x: e.clientX, y: e.clientY } : undefined;
    const file = fileOf();
    if (pointers.current.size > 1) release();
    else if (model.press && file && !rayMode) {
      const box = e.currentTarget.getBoundingClientRect();
      const place = {
        x: (e.clientX - box.left) / Math.max(box.width, 1),
        y: (e.clientY - box.top) / Math.max(box.height, 1),
      };
      pressed.current = true;
      tick((v) => model.press!(v, place, e.shiftKey || (e.buttons & 2) !== 0, file));
    }
  };
  /** Tells the model where the pointer hovers, if it asks (`point`). */
  const hover = (e: React.PointerEvent<HTMLDivElement>, over: boolean) => {
    const file = fileOf();
    if (!model.point || !active || !file || e.pointerType !== 'mouse' || e.buttons !== 0) return;
    const box = e.currentTarget.getBoundingClientRect();
    const place = over
      ? { x: (e.clientX - box.left) / Math.max(box.width, 1), y: (e.clientY - box.top) / Math.max(box.height, 1) }
      : undefined;
    tick((v) => model.point!(v, place, file));
  };
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const last = pointers.current.get(e.pointerId);
    if (!last) hover(e, true);
    if (!last || !active) return;
    // A mouse with neither the left nor the right button down: its release
    // went elsewhere, or only the middle button is left.
    if (e.pointerType === 'mouse' && (e.buttons & 3) === 0) {
      onPointerUp(e);
      return;
    }
    const now = { x: e.clientX, y: e.clientY };
    // A hand that shakes a little while it clicks drags nothing.
    if (click.current) {
      if (Math.hypot(now.x - click.current.x, now.y - click.current.y) < CLICK_SLOP) return;
      click.current = undefined;
    }
    pointers.current.set(e.pointerId, now);
    if (pointers.current.size >= 2) {
      const [a, b] = [...pointers.current.values()];
      const spread = Math.hypot(a.x - b.x, a.y - b.y);
      const file = fileOf();
      if (pinch.current !== undefined && spread > 0 && file) {
        const factor = pinch.current / spread;
        afterRays(() => zoomBy(factor, file));
      }
      // Fingers at one point give no baseline: the next spread starts one.
      pinch.current = spread > 0 ? spread : undefined;
      return;
    }
    const [dx, dy] = [now.x - last.x, now.y - last.y];
    const alt = e.shiftKey || (e.buttons & 2) !== 0;
    const frameSize = { width: e.currentTarget.clientWidth, height: e.currentTarget.clientHeight };
    const file = fileOf();
    afterRays(() => {
      if (raysRef.current.length > 0) {
        const [turnBy, tall] = [orbitPerPixel(frameSize.width), Math.max(frameSize.height, 1)];
        moveAround((frame, point, fovDeg) =>
          alt
            ? shift(frame, point, dx / tall, dy / tall, fovDeg)
            : turnAround(frame, point, -dx * turnBy, dy * turnBy),
        );
      } else if (file) {
        steer((v) => model.drag(v, dx, dy, alt, frameSize, file));
      }
    });
  };
  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const clicked = e.type === 'pointerup' ? click.current : undefined;
    click.current = undefined;
    pointers.current.delete(e.pointerId);
    pinch.current = undefined;
    release();
    if (!clicked || !active) return;
    const box = e.currentTarget.getBoundingClientRect();
    const [u, v] = [(clicked.x - box.left) / box.width, (clicked.y - box.top) / box.height];
    if (u >= 0 && u < 1 && v >= 0 && v < 1) void drawRay(u, v);
  };

  // The wheel zooms instead of scrolling the page while the view is live
  // (React's wheel handler is passive, so it is attached here).
  const frameElement = live.frame;
  const activeRef = useRef(active);
  activeRef.current = active;
  const startFile = useRef<SceneFile | undefined>(undefined);
  startFile.current = fileOf();
  useEffect(() => {
    const element = frameElement.current;
    if (!element) return;
    const onWheel = (e: WheelEvent) => {
      if (!activeRef.current || !viewRef.current) return;
      e.preventDefault();
      const delta = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1);
      const file = startFile.current;
      if (file) afterRays(() => zoomBy(Math.exp(delta * WHEEL_ZOOM), file));
    };
    element.addEventListener('wheel', onWheel, { passive: false });
    return () => element.removeEventListener('wheel', onWheel);
  }, [afterRays, frameElement, zoomBy]);

  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    // Browser shortcuts (Cmd or Alt with an arrow or Home, Ctrl or Cmd with
    // + and −) keep their keys. A key typed with AltGr or Option, as [ and ]
    // are on many layouts, is the key itself.
    const browserKey = e.key.startsWith('Arrow') || e.key === 'Home';
    const typed = e.getModifierState('AltGraph') && !browserKey;
    const shortcut = e.metaKey || (e.ctrlKey && !typed) || (e.altKey && browserKey);
    const file = fileOf();
    if (!active || shortcut || !file) return;
    const turn = (dx: number, dy: number) =>
      afterRays(() => {
        if (raysRef.current.length === 0) steer((v) => model.arrow(v, dx, dy, e.shiftKey, file));
        else if (e.shiftKey) moveAround((f, p, fov) => shift(f, p, -dx / 100, dy / 100, fov));
        else moveAround((f, p) => turnAround(f, p, dx, dy));
      });
    const closer = (factor: number) => afterRays(() => zoomBy(factor, file));
    const keys: Record<string, () => void> = {
      ArrowLeft: () => turn(-KEY_ORBIT_DEG, 0),
      ArrowRight: () => turn(KEY_ORBIT_DEG, 0),
      ArrowUp: () => turn(0, KEY_ORBIT_DEG),
      ArrowDown: () => turn(0, -KEY_ORBIT_DEG),
      '+': () => closer(KEY_ZOOM),
      '=': () => closer(KEY_ZOOM),
      '-': () => closer(1 / KEY_ZOOM),
      '[': () => steer((v) => model.withFov(v, steppedFov(v.fovDeg, 1 / KEY_FOV), file)),
      ']': () => steer((v) => model.withFov(v, steppedFov(v.fovDeg, KEY_FOV), file)),
      Home: () => presets[0] && steer((v) => presets[0].apply(v, file), presets[0]),
      // Without a pointer: the ray in the middle of the picture.
      ...(rayMode ? { Enter: () => void drawRay(0.5, 0.5) } : {}),
    };
    const own = model.key && viewRef.current ? model.key(viewRef.current, e.key.toLowerCase(), file) : undefined;
    const action = keys[e.key] ?? (own ? () => steer(() => own) : undefined);
    if (action) {
      e.preventDefault();
      action();
    }
  };

  const controlProps: ControlProps<V> = {
    view: shownView,
    file: start?.file,
    steer,
    tick,
    live: active,
    usable,
    world: world.current,
    scene: () => sent.current,
  };
  const fov = Math.round(shownView.fovDeg);
  const fovDial = (
    <Dial
      label="Field of view"
      value={fov}
      min={model.fovRange[0]}
      max={model.fovRange[1]}
      step={1}
      text={`${fov}°`}
      onChange={(fovDeg) => {
        const file = fileOf();
        if (file) steer((v) => model.withFov(v, fovDeg, file));
      }}
    />
  );
  // Until the scene file is read the controls show the placeholder view,
  // whose numbers are no scene's: the dials say "…" (the prerendered HTML
  // too, which crawlers read).
  return (
    <ValuesPending.Provider value={start === undefined}>
      <figure
        ref={live.figure}
        className="warp-figure warp-orbit ui"
        data-state={editPreparing && snapshot.state === 'done' ? 'live' : snapshot.state}
        data-progress={snapshot.progress.toFixed(3)}
        data-revision={snapshot.revision ?? ''}
        aria-labelledby={caption ? captionId : undefined}
        tabIndex={-1}
      >
        <FigureFrame
          live={live}
          poster={poster}
          width={width}
          height={height}
          alt={alt}
          startingNote={preparing ? preparingNote : editPreparing}
          busyNote={editPreparing}
          className="warp-orbit-frame"
          data-rays={rayMode ? '' : undefined}
          data-hud={model.overlay ? '' : undefined}
          role="application"
          aria-roledescription={model.roleDescription}
          aria-label={model.legend}
          tabIndex={active ? 0 : -1}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerLeave={(e) => hover(e, false)}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
          onLostPointerCapture={onPointerUp}
          onContextMenu={(e) => active && e.preventDefault()}
          onKeyDown={onKeyDown}
        >
          {model.overlay?.(shownView, rayFrame.current !== undefined)}
          {active && rays.length > 0 && sent.current && (
            <RayLines
              rays={rays}
              sceneJson={bareScene.current ?? sent.current}
              bare={bareScene.current !== undefined}
            />
          )}
          {active && bareScene.current && (
            <div className="warp-rays-note" aria-hidden="true">
              No camera can stand here: light rays only
            </div>
          )}
          {active && !steered && !cueDone && !rayMode && <DragCue onDone={() => setCueDone(true)} />}
          {debugLayer !== 'picture' && active && <DebugLegend layer={debugLayer} />}
          {showFps && active && (
            <div
              className="warp-fps"
              aria-live="off"
              style={{ minWidth: `${FPS_LINE_CHARS}ch`, minHeight: `${FPS_LINES}lh` }}
            >
              {fpsLines(snapshot, target).map((line, i) => (
                <div key={i}>{line}</div>
              ))}
            </div>
          )}
        </FigureFrame>
        <FigureStatus
          live={live}
          scene={scene}
          poster={poster}
          posterSource="gpu"
          unsupportedNote={model.unsupportedNote}
          startingNote={preparing ? preparingNote : editPreparing}
          busyNote={editPreparing}
        />
        {controls && (
          <fieldset className="warp-lead-controls ui-lead" disabled={!usable}>
            <legend className="warp-visually-hidden">{model.leadLegend ?? 'Views and position'}</legend>
            {model.leadControls?.(controlProps)}
            <div className="ui-row">
              {model.presetsLabel && (
                <span className="ui-title" id={presetsId}>
                  {model.presetsLabel}
                </span>
              )}
              <div
                className="ui-seg"
                role="group"
                aria-label={model.presetsLabel ? undefined : 'Views'}
                aria-labelledby={model.presetsLabel ? presetsId : undefined}
              >
                {presets.map((p) => (
                  <button
                    key={p.name}
                    type="button"
                    aria-pressed={activePresetName === p.name}
                    onClick={() => {
                      const file = fileOf();
                      if (file) steer((v) => p.apply(v, file), p);
                    }}
                  >
                    {p.name}
                  </button>
                ))}
              </div>
              {/* Kept in the row, hidden once the reader steers, so nothing
                  moves when it comes or goes; the frame's accessible name says
                  it already. */}
              <span className="ui-note warp-hint ui-push" aria-hidden="true" data-shown={active && !steered}>
                {model.hint}
              </span>
            </div>
            <div className="ui-row warp-lead-foot">
              {/* The longest note, invisible under the one shown, keeps the
                  line's height at every width. */}
              <p className="ui-note ui-keep warp-preset-note" data-keep={longestNote}>
                <span aria-live="polite">
                  {pending
                    ? PENDING_NOTE
                    : rayFrame.current
                      ? RAYS_NOTE
                      : ownNote
                        ? ownNote
                        : preset
                          ? preset.description
                          : steered
                            ? OWN_VIEW
                            : model.openingNote(start?.view)}
                </span>
              </p>
              {model.leadNote?.(controlProps)}
              {model.readout && <span className="warp-view-readout ui-push">{model.readout(controlProps)}</span>}
            </div>
          </fieldset>
        )}
        {/* The caption under the picture's main controls, before the dials: a
            figcaption must be the figure's first or last child, so it names the
            figure by aria-labelledby. */}
        {caption && (
          <p id={captionId} className="warp-caption">
            {caption}
          </p>
        )}
        {controls && (
          <fieldset className="warp-controls" disabled={!usable}>
            <legend className="warp-visually-hidden">{model.sceneControls ? 'Camera and scene' : 'Camera'}</legend>
            <div className="ui-cards" role={model.sceneLegend ? 'group' : undefined} aria-label={model.sceneLegend}>
              {model.sceneControls ? (
                model.sceneControls({ ...controlProps, fov: fovDial })
              ) : (
                <div className="ui-card ui-wide">
                  <div className="ui-dials">
                    {fovDial}
                    {model.controls && <span className="ui-row">{model.controls(controlProps)}</span>}
                  </div>
                </div>
              )}
            </div>
            {bareScene.current ? (
              <p className="warp-label" role="status">
                No camera can stand here{snapshot.notice && ` (${snapshot.notice})`}, so there is no picture
                from this side: only the light rays are drawn, with the black hole, wormhole or bubble in outline.
              </p>
            ) : (
              (editNotice ?? snapshot.notice) && (
                <p className="warp-label" role="status">
                  This view cannot be rendered live ({editNotice ?? snapshot.notice}); the picture shows the last one
                  that can.
                </p>
              )
            )}
          </fieldset>
        )}
        {controls && (
          <details ref={fold} className="warp-fold ui-fold">
            <summary>Renderer and keys</summary>
            {/* Usable while the picture is out of view, as the fold is at the
                figure's end: the readout shows once the picture is live again. */}
            <fieldset className="warp-fps-bar ui-row" disabled={!usable}>
              <legend className="warp-visually-hidden">Frame rate</legend>
              <Switch checked={showFps} onChange={setShowFps}>
                Show FPS
              </Switch>
              <label className="ui-field">
                Min FPS
                <select value={target} onChange={(e) => setTarget(Number(e.target.value))}>
                  {TARGET_OPTIONS.map((rate) => (
                    <option key={rate} value={rate}>
                      {rate}
                    </option>
                  ))}
                </select>
              </label>
            </fieldset>
            <fieldset className="warp-debug" disabled={!usable}>
              <legend className="warp-visually-hidden">Debug layers</legend>
              <DebugLayerControls
                layer={debugLayer}
                opacity={debugOpacity}
                note={model.debugNote}
                onLayer={setDebugLayer}
                onOpacity={setDebugOpacity}
              />
              <RayControls
                on={rayMode}
                rays={rays}
                onSwitch={(on) => {
                  setRayMode(on);
                  if (!on) dropRays();
                }}
                onClear={dropRays}
              />
            </fieldset>
            <fieldset className="warp-diagnostics ui-row" disabled={!usable}>
              <legend className="warp-visually-hidden">Diagnostics</legend>
              {model.diagnostics?.(controlProps)}
              {/* The live picture's revision, in a place kept from the start
                  (hidden while the poster shows), so nothing beside it moves. */}
              <span
                className="warp-revision ui-push"
                data-shown={Boolean(active && snapshot.revision)}
                title={active ? snapshot.revision : undefined}
              >
                revision {(active && snapshot.revision ? snapshot.revision : '--------').slice(0, 8)}
              </span>
            </fieldset>
            <p className="warp-keys">{model.legend}</p>
          </details>
        )}
      </figure>
    </ValuesPending.Provider>
  );
}
