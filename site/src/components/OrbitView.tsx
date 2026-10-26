// The interactive figure of the showcase's Demo 1: a black hole the reader
// flies around. It is the live figure of Renderer.tsx (poster first, live
// once in view, the same fallbacks and labels) with a camera the reader
// steers, and every change of the camera, the field of view or a toggle is
// a new revision of the scene (view.ts makes the scene file; the renderer
// previews it at reduced resolution and traces it at full resolution once
// the reader stops).
//
//   drag            orbit the hole          wheel, pinch, + / −   closer, farther
//   Shift-drag,     look around             [ and ]               field of view
//   right-drag                              arrows (Shift: look)  orbit in 5° steps
//
//   FPS readout       over the picture's top right corner, while Show FPS
//                     is on
//   source line       directly below the picture: what it shows, as below
//                     every figure
//   frame rate        the readout's switch (Show FPS) and the rate the
//                     previews keep at least (Min FPS: 30, 60 or 120 new
//                     pictures a second while the reader steers)
//   caption           what the picture shows, before the controls
//   presets           the views, and what the one chosen shows
//   view              field of view (whole degrees), flat space, the distance
//   keys              a legend of the controls above
//   diagnostics       the numbered grid sky of the validation figures and
//                     the revision id, smaller and grey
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
// when they arrive.
//
// The canvas renders at the frame's size in device pixels (at most
// MAX_CANVAS_WIDTH wide), not at the scene file's. The poster is the scene
// file's camera; once the reader has changed the scene, a start (the figure
// scrolled back into view) previews the reader's view first, and the
// complete preview, opaque, covers the poster.

import { type ReactNode, useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';

import { DEFAULT_TARGET, TARGET_OPTIONS } from '../live/budget';

import type { FrameStats, Scheduler, Snapshot } from '../live/controller';
import { type Engine, SceneError } from '../live/engine';
import type { LiveSlot } from '../live/slot';
import {
  applyPreset,
  clampView,
  DEFAULT_R_SKY,
  FOV_RANGE,
  limitsFor,
  limitsForScene,
  look,
  orbit,
  poseOf,
  type Preset,
  presetsFor,
  type SceneFile,
  sceneFor,
  type View,
  viewOfScene,
  withFov,
  zoom,
} from '../live/view';
import { FigureFrame, FigureStatus, fetchScene, useLiveFigure } from './Renderer';
import './orbit.css';

export interface OrbitViewProps {
  /** URL of the scene file: a black hole at the origin (any mass: the controls work in units of it). */
  scene: string;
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

/** Distance zoomed per wheel delta (pixels): a notch of 100 is about 14 %. */
const WHEEL_ZOOM = 0.0015;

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

/** The preset note before the reader first steers: where the figure opens. */
export function openingNote(start?: View): string {
  return start
    ? `The view the figure opens with, from ${formatDistance(start.distance)} M.`
    : 'The view the figure opens with.';
}

/** The controls, for the frame's accessible name and the visible legend. */
export const KEY_LEGEND =
  'Drag to orbit, Shift-drag to look around, scroll or pinch to move closer. Keys, once you click the picture: arrows orbit (Shift: look around), + and − move closer and farther, [ and ] change the field of view, Home resets.';

/** What the controls show before the scene file is loaded: their place, disabled. */
const PLACEHOLDER: View = {
  distance: 20,
  azimuthDeg: -90,
  elevationDeg: 10,
  yawDeg: 0,
  pitchDeg: 0,
  fovDeg: 60,
  flat: false,
  gridSky: false,
};

export function OrbitView({
  scene,
  poster,
  width,
  height,
  alt,
  caption,
  engine,
  slot,
  scheduler,
}: OrbitViewProps) {
  // The scene file and the canvas size of the current start, and the view
  // the reader steers; the view survives the figure stopping and starting.
  const base = useRef<SceneFile | undefined>(undefined);
  const size = useRef<[number, number]>([width, height]);
  /** The scene file as first loaded and its view: the presets and the limits. */
  const [start, setStart] = useState<{ file: SceneFile; view: View } | undefined>(undefined);
  const [view, setView] = useState<View | undefined>(undefined);
  const viewRef = useRef<View | undefined>(undefined);
  /** The scene last sent to the renderer: the same scene twice is one revision, not two. */
  const sent = useRef<string | undefined>(undefined);
  /** The reader has changed the scene: the poster shows another one. */
  const edited = useRef(false);
  const [showFps, setShowFps] = useState(false);
  /** The reader has steered once: the hint below the picture goes. */
  const [steered, setSteered] = useState(false);
  /** New previews per second aimed for while the reader steers. */
  const [target, setTarget] = useState<number>(DEFAULT_TARGET);
  const fovId = useId();
  const captionId = useId();
  /** The preset the view was last moved to, until the reader steers away. */
  const [preset, setPreset] = useState<Preset | undefined>(undefined);
  /** The frame's width in CSS pixels. */
  const frameWidth = useRef<() => number>(() => 0);

  const loadScene = useCallback(async () => {
    const text = await fetchScene(scene);
    // Anything the view cannot make of the file (no JSON, no camera, a
    // camera without its vectors) is the scene's fault, not the GPU's.
    let file: SceneFile;
    let view: View;
    let json: string;
    let canvas: [number, number];
    try {
      file = JSON.parse(text) as SceneFile;
      if (!file?.camera || !Array.isArray(file.entities)) throw new Error('no camera or entities');
      view = viewRef.current ?? viewOfScene(file);
      if (!Object.values(poseOf(view)).flat().every(Number.isFinite)) {
        throw new Error('the camera has no position, look_at or up to steer from');
      }
      canvas = canvasSize(
        frameWidth.current(),
        globalThis.devicePixelRatio || 1,
        file.camera.width,
        file.camera.height,
      );
      json = sceneFor(file, view, ...canvas);
    } catch (err) {
      throw new SceneError(`not a scene file: ${err instanceof Error ? err.message : String(err)}`);
    }
    base.current = file;
    size.current = canvas;
    if (!viewRef.current) {
      viewRef.current = view;
      setView(view);
      setStart({ file, view });
    }
    sent.current = json;
    return json;
  }, [scene]);

  const live = useLiveFigure({
    scene,
    loadScene,
    // The poster shows the scene file's camera: once the reader has changed
    // the scene, the preview of their view comes first and covers it.
    startOptions: () => ({ interactive: true, previewFirst: edited.current }),
    engine,
    slot,
    scheduler,
  });
  frameWidth.current = () => live.frame.current?.clientWidth ?? 0;
  const { snapshot, controller } = live;
  const active = snapshot.state === 'live' || snapshot.state === 'done';
  // The figure's controller aims its previews at the reader's rate.
  useEffect(() => controller.setPreviewTarget(target), [controller, target]);
  const limits = useMemo(
    () => (start ? limitsForScene(start.file) : limitsFor(DEFAULT_R_SKY)),
    [start],
  );
  const presets = useMemo(() => presetsFor(start?.view ?? PLACEHOLDER), [start]);
  const longestNote = useMemo(
    () =>
      [OWN_VIEW, openingNote(start?.view), ...presets.map((p) => p.description)].reduce((a, b) =>
        b.length > a.length ? b : a,
      ),
    [presets, start],
  );
  // The controls' place is kept from the start on; without WebGPU, or when
  // the scene never loaded, there are none.
  const shownView = view ?? PLACEHOLDER;
  const controls =
    snapshot.state !== 'unsupported' && (view !== undefined || snapshot.state !== 'failed');

  /**
   * Moves to `next` and renders it, if it is another scene; `chosen` names
   * the preset it came from (any other move leaves the preset).
   */
  const steer = useCallback(
    (next: (v: View) => View, chosen?: Preset) => {
      const current = viewRef.current;
      if (!current || !base.current) return;
      const moved = next(current);
      const json = sceneFor(base.current, moved, ...size.current);
      // A move that changes nothing (a key or the wheel at a limit) leaves
      // the preset pressed and the hint shown.
      if (json === sent.current && !chosen) return;
      viewRef.current = moved;
      setView(moved);
      setPreset(chosen);
      setSteered(true);
      if (json === sent.current) return;
      const before = {
        view: current,
        json: sent.current,
        edited: edited.current,
        revision: controller.current.revision,
      };
      sent.current = json;
      edited.current = true;
      controller.update(json);
      // A view the renderer refused (its notice says why) does not stay:
      // the controls and the next start keep the view shown.
      if (controller.current.notice && controller.current.revision === before.revision) {
        viewRef.current = before.view;
        setView(before.view);
        sent.current = before.json;
        edited.current = before.edited;
      }
    },
    [controller],
  );

  // Dragging: one pointer orbits (Shift or the right button looks around),
  // two pinch to zoom. The middle button keeps the browser's autoscroll.
  const pointers = useRef(new Map<number, { x: number; y: number }>());
  const pinch = useRef<number | undefined>(undefined);
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!active || (e.pointerType === 'mouse' && e.button !== 0 && e.button !== 2)) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    pinch.current = undefined;
  };
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const last = pointers.current.get(e.pointerId);
    if (!last || !active) return;
    // A mouse with neither the left nor the right button down: its release
    // went elsewhere, or only the middle button is left.
    if (e.pointerType === 'mouse' && (e.buttons & 3) === 0) {
      onPointerUp(e);
      return;
    }
    const now = { x: e.clientX, y: e.clientY };
    pointers.current.set(e.pointerId, now);
    if (pointers.current.size >= 2) {
      const [a, b] = [...pointers.current.values()];
      const spread = Math.hypot(a.x - b.x, a.y - b.y);
      if (pinch.current !== undefined && spread > 0) {
        const factor = pinch.current / spread;
        steer((v) => zoom(v, factor, limits));
      }
      // Fingers at one point give no baseline: the next spread starts one.
      pinch.current = spread > 0 ? spread : undefined;
      return;
    }
    const [dx, dy] = [now.x - last.x, now.y - last.y];
    if (e.shiftKey || (e.buttons & 2) !== 0) {
      // Grab the sky: it follows the pointer.
      const perPixel = (viewRef.current?.fovDeg ?? 60) / Math.max(e.currentTarget.clientHeight, 1);
      steer((v) => look(v, -dx * perPixel, dy * perPixel, limits));
    } else {
      const perPixel = orbitPerPixel(e.currentTarget.clientWidth);
      steer((v) => orbit(v, -dx * perPixel, dy * perPixel, limits));
    }
  };
  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    pointers.current.delete(e.pointerId);
    pinch.current = undefined;
  };

  // The wheel zooms instead of scrolling the page while the view is live
  // (React's wheel handler is passive, so it is attached here).
  const frameElement = live.frame;
  const activeRef = useRef(active);
  activeRef.current = active;
  useEffect(() => {
    const element = frameElement.current;
    if (!element) return;
    const onWheel = (e: WheelEvent) => {
      if (!activeRef.current || !viewRef.current) return;
      e.preventDefault();
      const delta = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1);
      steer((v) => zoom(v, Math.exp(delta * WHEEL_ZOOM), limits));
    };
    element.addEventListener('wheel', onWheel, { passive: false });
    return () => element.removeEventListener('wheel', onWheel);
  }, [frameElement, steer, limits]);

  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    // Browser shortcuts (Cmd or Alt with an arrow or Home, Ctrl or Cmd with
    // + and −) keep their keys. A key typed with AltGr or Option, as [ and ]
    // are on many layouts, is the key itself.
    const browserKey = e.key.startsWith('Arrow') || e.key === 'Home';
    const typed = e.getModifierState('AltGraph') && !browserKey;
    const shortcut = e.metaKey || (e.ctrlKey && !typed) || (e.altKey && browserKey);
    if (!active || shortcut) return;
    const turn = (dx: number, dy: number) =>
      steer((v) => (e.shiftKey ? look(v, dx, dy, limits) : orbit(v, dx, dy, limits)));
    const keys: Record<string, () => void> = {
      ArrowLeft: () => turn(-KEY_ORBIT_DEG, 0),
      ArrowRight: () => turn(KEY_ORBIT_DEG, 0),
      ArrowUp: () => turn(0, KEY_ORBIT_DEG),
      ArrowDown: () => turn(0, -KEY_ORBIT_DEG),
      '+': () => steer((v) => zoom(v, KEY_ZOOM, limits)),
      '=': () => steer((v) => zoom(v, KEY_ZOOM, limits)),
      '-': () => steer((v) => zoom(v, 1 / KEY_ZOOM, limits)),
      '[': () => steer((v) => withFov(v, v.fovDeg / KEY_FOV, limits)),
      ']': () => steer((v) => withFov(v, v.fovDeg * KEY_FOV, limits)),
      Home: () => presets[0] && steer((v) => applyPreset(v, presets[0], limits), presets[0]),
    };
    const action = keys[e.key];
    if (action) {
      e.preventDefault();
      action();
    }
  };

  return (
    <figure
      ref={live.figure}
      className="warp-figure warp-orbit"
      data-state={snapshot.state}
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
        className="warp-orbit-frame"
        role="application"
        aria-roledescription="black hole view"
        aria-label={KEY_LEGEND}
        tabIndex={active ? 0 : -1}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onLostPointerCapture={onPointerUp}
        onContextMenu={(e) => active && e.preventDefault()}
        onKeyDown={onKeyDown}
      >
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
        unsupportedNote="In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly around it."
      />
      {controls && (
        <fieldset className="warp-fps-bar" disabled={!active}>
          <legend className="warp-visually-hidden">Frame rate</legend>
          <label>
            <input type="checkbox" checked={showFps} onChange={(e) => setShowFps(e.target.checked)} />
            Show FPS
          </label>
          <label>
            Min FPS
            <select value={target} onChange={(e) => setTarget(Number(e.target.value))}>
              {TARGET_OPTIONS.map((rate) => (
                <option key={rate} value={rate}>
                  {rate}
                </option>
              ))}
            </select>
          </label>
          {/* Kept in the row, hidden once the reader steers, so nothing
              moves when it comes or goes; the frame's accessible name says
              it already. */}
          <span className="warp-hint" aria-hidden="true" data-shown={active && !steered}>
            Drag the picture to fly around
          </span>
        </fieldset>
      )}
      {/* The caption under the picture, before the controls: a figcaption
          must be the figure's first or last child, so it names the figure
          by aria-labelledby. */}
      {caption && (
        <p id={captionId} className="warp-caption">
          {caption}
        </p>
      )}
      {controls && (
        <fieldset className="warp-controls" disabled={!active}>
          <legend className="warp-visually-hidden">Camera</legend>
          <div className="warp-presets">
            {presets.map((p) => (
              <button
                key={p.name}
                type="button"
                aria-pressed={preset === p}
                onClick={() => steer((v) => applyPreset(v, p, limits), p)}
              >
                {p.name}
              </button>
            ))}
          </div>
          {/* The longest note, invisible under the one shown, keeps the
              line's height at every width. */}
          <p className="warp-preset-note" data-longest={longestNote}>
            <span aria-live="polite">
              {preset ? preset.description : steered ? OWN_VIEW : openingNote(start?.view)}
            </span>
          </p>
          <div className="warp-view-controls">
            <span className="warp-fov">
              <label htmlFor={fovId}>Field of view</label>
              {/* The slider and its value stay together, beside the label or under it. */}
              <span className="warp-fov-slider">
                <input
                  id={fovId}
                  type="range"
                  min={FOV_RANGE[0]}
                  max={FOV_RANGE[1]}
                  step={1}
                  value={Math.round(shownView.fovDeg)}
                  aria-valuetext={`${Math.round(shownView.fovDeg)}°`}
                  onChange={(e) => steer((v) => withFov(v, Number(e.target.value), limits))}
                />
                {/* Not a live region: the slider announces its value. */}
                <span className="warp-fov-value" aria-hidden="true">
                  {Math.round(shownView.fovDeg)}°
                </span>
              </span>
            </span>
            <label className="warp-check">
              <input
                type="checkbox"
                checked={shownView.flat}
                onChange={(e) => steer((v) => clampView({ ...v, flat: e.target.checked }, limits))}
              />
              Flat space (no black hole)
            </label>
            {/* Not a live region: a wheel or a drag changes it many times a second.
                It keeps the width of its widest text, so it never moves to a line of
                its own as the distance changes. */}
            <span className="warp-readout" data-widest={READOUT_WIDEST}>
              <span>
                {view ? `${view.flat ? 'flat space, ' : ''}r = ${formatDistance(view.distance)} M` : 'r = … M'}
              </span>
            </span>
          </div>
          <p className="warp-keys">{KEY_LEGEND}</p>
          <div className="warp-diagnostics">
            <label className="warp-check">
              <input
                type="checkbox"
                checked={shownView.gridSky}
                onChange={(e) => steer((v) => clampView({ ...v, gridSky: e.target.checked }, limits))}
              />
              Numbered grid sky (as in the validation figures)
            </label>
            {/* The live picture's revision, in a place kept from the start
                (hidden while the poster shows), so nothing below moves. */}
            <span
              className="warp-revision"
              data-shown={Boolean(active && snapshot.revision)}
              title={active ? snapshot.revision : undefined}
            >
              revision {(active && snapshot.revision ? snapshot.revision : '--------').slice(0, 8)}
            </span>
          </div>
          {snapshot.notice && (
            <p className="warp-label" role="status">
              This view cannot be rendered live ({snapshot.notice}); the picture shows the last one
              that can.
            </p>
          )}
        </fieldset>
      )}
    </figure>
  );
}
