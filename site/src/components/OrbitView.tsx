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
//   presets, field-of-view slider, flat space, the numbered grid sky (debug),
//   and an FPS overlay: the page's frame rate, its longest frame, and how
//   many new pictures (complete previews, full images) the renderer puts on
//   the canvas per second. The overlay is HTML over the canvas, not pixels
//   of the image, off by default, and no part of the scene: toggling it is
//   no new revision.
//
// The canvas renders at the frame's size in device pixels (at most
// MAX_CANVAS_WIDTH wide), not at the scene file's. The poster is the scene
// file's camera; once the reader has changed the scene, a start (the figure
// scrolled back into view) previews the reader's view first, and the
// complete preview, opaque, covers the poster.

import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { FrameStats, Scheduler, Snapshot } from '../live/controller';
import { type Engine, SceneError } from '../live/engine';
import type { LiveSlot } from '../live/slot';
import {
  applyPreset,
  clampView,
  limitsFor,
  look,
  orbit,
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
  /** URL of the scene file: a black hole at the origin, mass 1. */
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

/** The distance readout: three significant digits, no exponent. */
export function formatDistance(distance: number): string {
  return distance >= 1000 ? distance.toFixed(0) : distance.toPrecision(3);
}

/** The FPS overlay's lines for a figure in `snapshot`'s state. */
export function fpsLines(snapshot: Snapshot): string[] {
  const sizes = snapshot.sizes ?? { width: 0, height: 0, previewWidth: 0, previewHeight: 0 };
  const size = (w: number, h: number) => `${w}×${h}`;
  const resolution = snapshot.previewing
    ? `preview ${size(sizes.previewWidth, sizes.previewHeight)} of ${size(sizes.width, sizes.height)}`
    : `full ${size(sizes.width, sizes.height)}`;
  if (snapshot.state === 'done') return ['idle: the picture is complete', resolution];
  const s: FrameStats | undefined = snapshot.stats;
  if (!s || s.fps === 0) return ['measuring…', resolution];
  return [
    `${s.fps.toFixed(0)} fps · longest frame ${s.longestFrameMs.toFixed(1)} ms`,
    `${s.picturesPerSecond.toFixed(1)} pictures/s · ${resolution}`,
  ];
}

/** The field-of-view slider is logarithmic: equal steps zoom by equal factors. */
const FOV_STEPS = 1000;
const toSlider = (fov: number, min: number, max: number) =>
  Math.round((FOV_STEPS * Math.log(fov / min)) / Math.log(max / min));
const fromSlider = (step: number, min: number, max: number) =>
  min * Math.exp((step / FOV_STEPS) * Math.log(max / min));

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
  const [fpsOverlay, setFpsOverlay] = useState(false);
  /** The frame's width in CSS pixels. */
  const frameWidth = useRef<() => number>(() => 0);

  const loadScene = useCallback(async () => {
    const text = await fetchScene(scene);
    let file: SceneFile;
    try {
      file = JSON.parse(text) as SceneFile;
      if (!file?.camera || !Array.isArray(file.entities)) throw new Error('no camera or entities');
    } catch (err) {
      throw new SceneError(`not a scene file: ${err instanceof Error ? err.message : String(err)}`);
    }
    base.current = file;
    if (!viewRef.current) {
      viewRef.current = viewOfScene(file);
      setView(viewRef.current);
      setStart({ file, view: viewRef.current });
    }
    size.current = canvasSize(
      frameWidth.current(),
      globalThis.devicePixelRatio || 1,
      file.camera.width,
      file.camera.height,
    );
    sent.current = sceneFor(file, viewRef.current, ...size.current);
    return sent.current;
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
  const limits = useMemo(() => limitsFor(start?.file.sky?.r_sky ?? 1e4), [start]);
  const presets = useMemo(() => (start ? presetsFor(start.view) : []), [start]);

  /** Moves to `next` and renders it, if it is another scene. */
  const steer = useCallback(
    (next: (v: View) => View) => {
      const current = viewRef.current;
      if (!current || !base.current) return;
      const moved = next(current);
      viewRef.current = moved;
      setView(moved);
      const json = sceneFor(base.current, moved, ...size.current);
      if (json === sent.current) return;
      const before = { view: current, json: sent.current, revision: controller.current.revision };
      sent.current = json;
      edited.current = true;
      controller.update(json);
      // A view the renderer refused (its notice says why) does not stay:
      // the controls and the next start keep the view shown.
      if (controller.current.notice && controller.current.revision === before.revision) {
        viewRef.current = before.view;
        setView(before.view);
        sent.current = before.json;
      }
    },
    [controller],
  );

  // Dragging: one pointer orbits (Shift or the right button looks around),
  // two pinch to zoom.
  const pointers = useRef(new Map<number, { x: number; y: number }>());
  const pinch = useRef<number | undefined>(undefined);
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!active) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    pinch.current = undefined;
  };
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const last = pointers.current.get(e.pointerId);
    if (!last || !active) return;
    const now = { x: e.clientX, y: e.clientY };
    pointers.current.set(e.pointerId, now);
    if (pointers.current.size >= 2) {
      const [a, b] = [...pointers.current.values()];
      const spread = Math.hypot(a.x - b.x, a.y - b.y);
      if (pinch.current !== undefined && spread > 0) {
        const factor = pinch.current / spread;
        steer((v) => zoom(v, factor, limits));
      }
      pinch.current = spread;
      return;
    }
    const [dx, dy] = [now.x - last.x, now.y - last.y];
    const frameWidth = e.currentTarget.clientWidth;
    if (e.shiftKey || (e.buttons & 2) !== 0) {
      // Grab the sky: it follows the pointer.
      const perPixel = (viewRef.current?.fovDeg ?? 60) / Math.max(e.currentTarget.clientHeight, 1);
      steer((v) => look(v, -dx * perPixel, dy * perPixel, limits));
    } else {
      const perPixel = orbitPerPixel(frameWidth);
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
    if (!active) return;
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
      Home: () => presets[0] && steer((v) => applyPreset(v, presets[0], limits)),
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
        aria-label="Drag to orbit the black hole, Shift-drag to look around, scroll or pinch to move closer; arrow keys, + and −, [ and ] for the field of view."
        tabIndex={active ? 0 : -1}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onContextMenu={(e) => active && e.preventDefault()}
        onKeyDown={onKeyDown}
      >
        {fpsOverlay && active && (
          <div className="warp-fps" aria-live="off">
            {fpsLines(snapshot).map((line) => (
              <div key={line}>{line}</div>
            ))}
          </div>
        )}
      </FigureFrame>
      <FigureStatus live={live} scene={scene} poster={poster} posterSource="gpu" />
      {view && (
        <fieldset className="warp-controls" disabled={!active}>
          <legend className="warp-visually-hidden">Camera</legend>
          <div className="warp-presets">
            {presets.map((preset) => (
              <button
                key={preset.name}
                type="button"
                title={preset.description}
                onClick={() => steer((v) => applyPreset(v, preset, limits))}
              >
                {preset.name}
              </button>
            ))}
          </div>
          <label className="warp-fov">
            Field of view
            <input
              type="range"
              min={0}
              max={FOV_STEPS}
              value={toSlider(view.fovDeg, limits.fovMin, limits.fovMax)}
              onChange={(e) =>
                steer((v) =>
                  withFov(v, fromSlider(Number(e.target.value), limits.fovMin, limits.fovMax), limits),
                )
              }
            />
            <output>{view.fovDeg.toPrecision(3)}°</output>
          </label>
          <label>
            <input
              type="checkbox"
              checked={view.flat}
              onChange={(e) => steer((v) => clampView({ ...v, flat: e.target.checked }, limits))}
            />{' '}
            Flat space (no black hole)
          </label>
          <label>
            <input
              type="checkbox"
              checked={view.gridSky}
              onChange={(e) => steer((v) => clampView({ ...v, gridSky: e.target.checked }, limits))}
            />{' '}
            Numbered grid sky (debug)
          </label>
          <label>
            <input
              type="checkbox"
              checked={fpsOverlay}
              onChange={(e) => setFpsOverlay(e.target.checked)}
            />{' '}
            FPS overlay
          </label>
          <p className="warp-readout">
            <span>
              {view.flat ? 'flat space, ' : ''}r = {formatDistance(view.distance)} M
            </span>
            {snapshot.revision && (
              <span title={snapshot.revision}>revision {snapshot.revision.slice(0, 8)}</span>
            )}
          </p>
          {snapshot.notice && (
            <p className="warp-notice" role="status">
              This view cannot be rendered live ({snapshot.notice}); the picture shows the last one
              that can.
            </p>
          )}
        </fieldset>
      )}
      {caption && <figcaption>{caption}</figcaption>}
    </figure>
  );
}
