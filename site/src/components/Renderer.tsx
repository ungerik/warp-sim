// The embeddable renderer component: a figure that shows a still of the
// scene (the poster) at once, and the scene rendered live by the f32 GPU
// column once it scrolls into view, if the browser offers WebGPU. The live
// image is drawn over the poster as its rays finish, so the reader never
// sees an empty frame, and a source line below the image says which of the
// two is shown. Without WebGPU, or when the GPU fails, the poster
// stays with a label saying so, and a Retry unless the renderer crashed. A
// GPU too slow for the live picture (slow.ts) gets a warning there too, so
// a reader whose picture lags knows why. The
// figure goes live once a quarter of its picture is in view and the page's
// one live slot is free (another figure in view keeps it), and returns to
// its poster once the picture is out of view, or once under a quarter in
// view while another figure wants the slot. A figure that comes back into
// view starts again from the scene file its first start fetched, without
// the network (`SceneText`); a Retry fetches it afresh. An empty `poster`
// means the scene has no still.
//
//   <Renderer scene="scenes/black-hole.json" poster="images/black-hole-oracle.png"
//             width={320} height={180} alt="…" />
//
// The figure's lifecycle (`useLiveFigure`) and its frame and labels
// (`FigureFrame`, `FigureStatus`) are shared with the interactive figure of
// the showcase (OrbitView.tsx).

import {
  type ReactNode,
  type RefObject,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from 'react';

import { useBrowserValue } from '../hydration';
import { FigureController, type Scheduler, type Snapshot } from '../live/controller';
import { type Engine, SceneError, type StartOptions, wasmEngine } from '../live/engine';
import { type LiveSlot, liveSlot } from '../live/slot';
import type { Slowness } from '../live/slow';
import './renderer.css';

/** Which renderer drew the poster: the f64 oracle, or the f32 GPU column (`warp-sim render`'s `.gpu.png`, for scenes whose shading only the GPU does). */
export type PosterSource = 'oracle' | 'gpu';

export interface RendererProps {
  /** URL of the scene file. */
  scene: string;
  /** URL of a still of the same scene (the oracle's); empty when there is none. */
  poster: string;
  /** The scene's image size, so the figure keeps its shape before the poster loads. */
  width?: number;
  height?: number;
  alt: string;
  caption?: ReactNode;
  /** For tests: the renderer, the live slot and the frame scheduler. */
  engine?: Engine;
  slot?: LiveSlot;
  scheduler?: Scheduler;
}

/** The still's name in the source line. */
function stillName(poster: boolean, source: PosterSource): string {
  if (!poster) return source === 'oracle' ? 'no oracle still for this scene' : 'no still for this scene';
  return source === 'oracle' ? 'f64 oracle still' : 'f32 GPU still';
}

/** What a start waits for, said in the source line and the loading overlay. */
function startNote(s: Snapshot): string {
  return s.startPhase === 'gpu' ? 'compiling GPU shaders' : 'loading the scene';
}

/**
 * The source label: which renderer the reader is looking at (no still is
 * claimed without a poster); `startingNote` says what a start waits for in
 * place of its phase's own note (`startNote`), and `busyNote` replaces the
 * live/done suffix while an edit prepares off the main thread.
 */
export function sourceLabel(
  s: Snapshot,
  poster = true,
  source: PosterSource = 'oracle',
  startingNote?: string,
  busyNote?: string,
): string {
  const still = stillName(poster, source);
  switch (s.state) {
    case 'starting':
      return `${still} · ${startingNote?.trim() || startNote(s)}`;
    case 'live':
      if (busyNote?.trim()) return `f32 GPU, live · ${busyNote.trim()}`;
      return s.previewing || s.changing
        ? 'f32 GPU, live · preview while the view changes'
        : `f32 GPU, live · ${Math.floor(100 * s.progress)} % traced`;
    case 'done':
      if (busyNote?.trim()) return `f32 GPU, live · ${busyNote.trim()}`;
      return 'f32 GPU, live';
    default:
      return still;
  }
}

/** What the reader sees instead of the live render: the still, or nothing. */
function shown(poster: boolean, source: PosterSource): string {
  if (!poster) {
    return source === 'oracle'
      ? 'and there is no oracle still for this scene'
      : 'and there is no still for this scene';
  }
  return source === 'oracle'
    ? "so this is the f64 oracle's still"
    : 'so this is a still the f32 GPU column rendered';
}

/** The failure label's sentence for `s`, without its Retry. */
function failureLabel(s: Snapshot, scene: string, poster: boolean, source: PosterSource): string {
  const instead = shown(poster, source);
  switch (s.failure) {
    case 'scene':
      return `The scene ${scene} cannot be rendered live (${s.error}), ${instead}.`;
    case 'crash':
      return `The live renderer crashed (${s.error}), ${instead}; reload the page to try again.`;
    case 'load':
      return `The live renderer could not be loaded (${s.error}), ${instead}.`;
    default:
      return `GPU unavailable (${s.error}), ${instead}.`;
  }
}

/**
 * The slow-GPU warning's sentence for `slow`: what was measured, what the
 * reader notices, and what helps.
 */
export function slowLabel(slow: Slowness): string {
  switch (slow.cause) {
    case 'software': {
      // The adapter is "name (backend, device type)"; a browser often gives
      // no name (wgpu's BrowserWebGpu backend takes GPUAdapterInfo.description),
      // and the backend means nothing to the reader.
      const name = slow.adapter.replace(/\s*\([^()]*\)\s*$/, '').trim();
      return `Your browser draws WebGPU on the CPU${name ? ` (${name})` : ''}, not on a graphics card, so the live picture is very slow. Turning on hardware acceleration in the browser's settings makes it smooth.`;
    }
    case 'probe': {
      // Rounded down: a rate just under the bound never reads as the bound.
      const fps = Math.max(1, Math.floor(slow.fps));
      return `Your GPU is too slow for this live picture: it draws only ${fps === 1 ? 'one frame' : `${fps} frames`} a second while it renders, so the page lags and the picture reacts late. A faster graphics card renders it smoothly.`;
    }
  }
}

/** What a browser without WebGPU misses, when the figure does not say it itself. */
export const DEFAULT_UNSUPPORTED_NOTE = 'A recent Chrome, Edge or Safari renders it live on your GPU.';

/** The share of a figure's picture in view that makes it go live. */
export const VISIBLE_RATIO = 0.25;

/**
 * The scene file's text, fetched on every start (revalidated against the
 * browser's cache), so a Retry reads a file fixed on the server since; a
 * network failure is the scene's, not the GPU's. A
 * server that answers a missing file with its web page (a single-page
 * app's fallback) sends HTML, which is no scene either.
 */
export async function fetchScene(url: string): Promise<string> {
  // Revalidated, so a Retry never reads a cached answer from before a fix.
  const r = await fetch(url, { cache: 'no-cache' }).catch((err: unknown) => {
    throw new SceneError(err instanceof Error ? err.message : String(err));
  });
  if (!r.ok) throw new SceneError(`HTTP ${r.status}`);
  if (r.headers.get('content-type')?.includes('text/html')) {
    throw new SceneError('the server sent a web page, not a scene file');
  }
  return r.text().catch((err: unknown) => {
    throw new SceneError(err instanceof Error ? err.message : String(err));
  });
}

/**
 * A figure's scene file, fetched by its first start and reused by the later
 * ones: a figure scrolled back into view starts again without the network,
 * which may be gone by then. `afresh` (a start after a failed one, a Retry)
 * fetches it again, revalidated, so a fixed file is read.
 */
export class SceneText {
  private loaded: { url: string; text: string } | undefined;

  async load(url: string, afresh: boolean): Promise<string> {
    if (!afresh && this.loaded?.url === url) return this.loaded.text;
    const text = await fetchScene(url);
    this.loaded = { url, text };
    return text;
  }
}

export interface LiveFigureElement extends HTMLElement {
  /** The device-lost drill of the browser tests. */
  warpSimLoseDevice?: () => void;
}

export interface LiveFigureOptions {
  /** URL of the scene file (a new URL is a new figure). */
  scene: string;
  /**
   * The scene the next start renders; by default the file as the figure's
   * first start fetched it (`SceneText`), afresh after a failed start.
   * `renderer` is the engine loading, for a scene placed with its helpers.
   */
  loadScene?: (renderer?: Promise<unknown>) => Promise<string>;
  /** How the next start starts the renderer. */
  startOptions?: () => StartOptions;
  engine?: Engine;
  slot?: LiveSlot;
  scheduler?: Scheduler;
}

export interface LiveFigure {
  controller: FigureController;
  snapshot: Snapshot;
  /** The figure element, with the browser tests' device-lost drill. */
  figure: RefObject<LiveFigureElement | null>;
  /**
   * The element the live canvas is put in, over the poster, watched for
   * visibility: the picture, not the controls and caption below it.
   */
  frame: RefObject<HTMLDivElement | null>;
}

/**
 * A figure's lifecycle in a component: its controller, the controller's
 * snapshot, and the refs of the figure and of the frame its canvas goes in
 * (live from a quarter of the frame in view when the live slot is free,
 * poster again once it is out of view, or under a quarter while another
 * figure wants the slot).
 */
export function useLiveFigure({
  scene,
  loadScene,
  startOptions,
  engine = wasmEngine,
  slot = liveSlot,
  scheduler,
}: LiveFigureOptions): LiveFigure {
  const id = useId();
  const figure = useRef<LiveFigureElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  // The newest callbacks, without making a new controller for each render.
  const load = useRef(loadScene);
  load.current = loadScene;
  const options = useRef(startOptions);
  options.current = startOptions;
  /** The last start failed: the next one fetches the scene file afresh. */
  const failedBefore = useRef(false);
  const controller = useMemo(() => {
    const sceneText = new SceneText();
    return new FigureController({
      id,
      engine,
      slot,
      scheduler,
      loadScene: (renderer) => {
        if (load.current) return load.current(renderer);
        const afresh = failedBefore.current;
        failedBefore.current = false;
        return sceneText.load(scene, afresh);
      },
      startOptions: () => options.current?.() ?? {},
      frame: () => frame.current,
      onChange: (s) => setSnapshot(s),
    });
  }, [id, engine, slot, scheduler, scene]);
  const [snapshot, setSnapshot] = useState<Snapshot>(controller.current);
  useEffect(() => {
    if (snapshot.state === 'failed') failedBefore.current = true;
  }, [snapshot.state]);

  useEffect(() => {
    setSnapshot(controller.current);
    const element = figure.current;
    const picture = frame.current;
    if (!element || !picture) return;
    element.warpSimLoseDevice = () => controller.loseDevice();
    const observer = new IntersectionObserver(
      (entries) => {
        // Live from a quarter of the picture in view, poster again only once
        // out of view (small scrolls near the line never rebuild the device),
        // or once under a quarter when another figure wants the live slot.
        for (const entry of entries) {
          if (!entry.isIntersecting) controller.setVisible(false);
          else if (entry.intersectionRatio >= VISIBLE_RATIO) controller.setVisible(true);
          else controller.fade();
        }
      },
      { threshold: [0, VISIBLE_RATIO] },
    );
    observer.observe(picture);
    return () => {
      observer.disconnect();
      controller.dispose();
      delete element.warpSimLoseDevice;
    };
  }, [controller]);

  // The prerendered page shows the poster, as a browser with WebGPU does
  // before the figure starts; whether this one has WebGPU counts from the
  // render after hydration.
  const inBrowser = useBrowserValue(() => true, false);
  return { controller, snapshot: inBrowser ? snapshot : PRERENDERED, figure, frame };
}

/** A figure in the prerendered HTML: its poster. */
const PRERENDERED: Snapshot = { state: 'poster', progress: 0 };

/**
 * The image area: the poster, over it the live canvas the controller puts
 * in, and over both `children` (Demo 1's FPS readout).
 */
export function FigureFrame({
  live,
  poster,
  width,
  height,
  alt,
  startingNote,
  busyNote,
  className,
  children,
  ...rest
}: {
  live: LiveFigure;
  poster: string;
  width?: number;
  height?: number;
  alt: string;
  /** What the start waits for now, shown in the loading overlay while starting. */
  startingNote?: string;
  /** What an edit waits for off the main thread while the figure is live. */
  busyNote?: string;
  className?: string;
  children?: ReactNode;
} & React.HTMLAttributes<HTMLDivElement>) {
  const starting = live.snapshot.state === 'starting';
  const busy =
    (live.snapshot.state === 'live' || live.snapshot.state === 'done') && Boolean(busyNote?.trim());
  const customNote = (starting ? startingNote : busyNote)?.trim();
  const note = customNote || startNote(live.snapshot);
  const startingTitle = `${note.slice(0, 1).toUpperCase()}${note.slice(1)}…`;
  const startingDetail = busy
    ? 'Working off the main thread — the page is not frozen'
    : customNote
      ? 'Preparing the live WebGPU renderer'
      : live.snapshot.startPhase === 'gpu'
        ? 'First load takes a few seconds — the page is not frozen'
        : 'Fetching the scene file and the renderer';
  return (
    <div
      ref={live.frame}
      className={className ? `warp-frame ${className}` : 'warp-frame'}
      style={width && height ? { aspectRatio: `${width} / ${height}` } : undefined}
      {...rest}
    >
      {poster && <img className="warp-poster" src={poster} width={width} height={height} alt={alt} />}
      {(starting || busy) && (
        <div className="warp-loading" role="status" aria-live="polite">
          <div className="warp-loading-card">
            <span className="warp-spinner" aria-hidden="true" />
            <span className="warp-loading-text">
              <span className="warp-loading-title">{startingTitle}</span>
              <span className="warp-loading-detail">{startingDetail}</span>
            </span>
          </div>
        </div>
      )}
      {children}
    </div>
  );
}

/** Below the image: the source line, and the fallback or failure label with its Retry. */
export function FigureStatus({
  live,
  scene,
  poster,
  posterSource = 'oracle',
  unsupportedNote,
  startingNote,
  busyNote,
}: {
  live: LiveFigure;
  scene: string;
  poster: string;
  posterSource?: PosterSource;
  /** Said after the label of a browser without WebGPU: what the reader misses. */
  unsupportedNote?: string;
  /** What the start waits for now, in place of its phase's own note (startNote). */
  startingNote?: string;
  /** What an edit waits for off the main thread while the figure is live. */
  busyNote?: string;
}) {
  const { snapshot, controller, figure } = live;
  const { state, slow } = snapshot;
  const hasPoster = Boolean(poster);
  const note = unsupportedNote ?? DEFAULT_UNSUPPORTED_NOTE;
  return (
    <>
      {/* Below the image, not over it: every pixel is evidence. */}
      <p className="warp-source" title={snapshot.adapter}>
        {sourceLabel(snapshot, hasPoster, posterSource, startingNote, busyNote)}
      </p>
      {state === 'unsupported' && (
        <p className="warp-label" data-tone="error" role="status">
          <span>
            <strong>No live rendering:</strong> WebGPU is not available in this browser,{' '}
            {shown(hasPoster, posterSource)}, not the live GPU render.{note && ` ${note}`}
          </span>
        </p>
      )}
      {slow && state !== 'unsupported' && state !== 'failed' && (
        <p className="warp-label warp-slow" data-tone="warning" data-cause={slow.cause} role="status">
          <span>
            <strong>Slow GPU:</strong> {slowLabel(slow)}
          </span>
        </p>
      )}
      {state === 'failed' && (
        <p className="warp-label" role="alert">
          {failureLabel(snapshot, scene, hasPoster, posterSource)}
          {snapshot.failure !== 'crash' && (
            <>
              {' '}
              <button
                type="button"
                onClick={() => {
                  figure.current?.focus({ preventScroll: true });
                  controller.retry();
                }}
              >
                Retry
              </button>
            </>
          )}
        </p>
      )}
    </>
  );
}

export function Renderer({
  scene,
  poster,
  width,
  height,
  alt,
  caption,
  engine,
  slot,
  scheduler,
}: RendererProps) {
  const live = useLiveFigure({ scene, engine, slot, scheduler });
  const { snapshot } = live;
  return (
    <figure
      ref={live.figure}
      className="warp-figure"
      data-state={snapshot.state}
      data-progress={snapshot.progress.toFixed(3)}
      // Retry moves focus here: its label unmounts while the figure starts.
      tabIndex={-1}
    >
      {/* The controller puts each start's canvas in here, over the poster. */}
      <FigureFrame live={live} poster={poster} width={width} height={height} alt={alt} />
      <FigureStatus live={live} scene={scene} poster={poster} />
      {caption && <figcaption>{caption}</figcaption>}
    </figure>
  );
}
