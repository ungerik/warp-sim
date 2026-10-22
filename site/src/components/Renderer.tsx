// The embeddable renderer component: a figure that shows the f64 oracle's
// still (the poster) at once, and the scene rendered live by the f32 GPU
// column once it scrolls into view, if the browser offers WebGPU. The live
// image is drawn over the poster as its rays finish, so the reader never
// sees an empty frame, and a source line below the image says which of the
// two is shown. Without WebGPU, or when the GPU fails, the poster
// stays with a label saying so, and a Retry unless the renderer crashed. The
// figure goes live once a quarter of it is in view and returns to its poster
// once it is out of view. An empty `poster` means the scene has no still.
//
//   <Renderer scene="scenes/black-hole.json" poster="images/black-hole-oracle.png"
//             width={320} height={180} alt="…" />

import { type ReactNode, useEffect, useId, useMemo, useRef, useState } from 'react';

import { FigureController, type Scheduler, type Snapshot } from '../live/controller';
import { type Engine, SceneError, wasmEngine } from '../live/engine';
import { type LiveSlot, liveSlot } from '../live/slot';
import './renderer.css';

export interface RendererProps {
  /** URL of the scene file. */
  scene: string;
  /** URL of the oracle's still of the same scene; empty when there is none. */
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

/** The source label: which renderer the reader is looking at (no still is claimed without a poster). */
export function sourceLabel(s: Snapshot, poster = true): string {
  const still = poster ? 'f64 oracle still' : 'no oracle still for this scene';
  switch (s.state) {
    case 'starting':
      return `${still} · starting the GPU`;
    case 'live':
      return `f32 GPU, live · ${Math.floor(100 * s.progress)} % traced`;
    case 'done':
      return 'f32 GPU, live';
    default:
      return still;
  }
}

/** What the reader sees instead of the live render: the still, or nothing. */
function shown(poster: boolean): string {
  return poster ? "so this is the f64 oracle's still" : 'and there is no oracle still for this scene';
}

/** The failure label's sentence for `s`, without its Retry. */
function failureLabel(s: Snapshot, scene: string, poster: boolean): string {
  switch (s.failure) {
    case 'scene':
      return `The scene ${scene} cannot be rendered live (${s.error}), ${shown(poster)}.`;
    case 'crash':
      return `The live renderer crashed (${s.error}), ${shown(poster)}; reload the page to try again.`;
    case 'load':
      return `The live renderer could not be loaded (${s.error}), ${shown(poster)}.`;
    default:
      return `GPU unavailable (${s.error}), ${shown(poster)}.`;
  }
}

/** The share of a figure in view that makes it go live. */
export const VISIBLE_RATIO = 0.25;

/**
 * The scene file's text, fetched on every start (revalidated against the
 * browser's cache), so a Retry reads a file fixed on the server since; a
 * network failure is the scene's, not the GPU's. A
 * server that answers a missing file with its web page (a single-page
 * app's fallback) sends HTML, which is no scene either.
 */
async function fetchScene(url: string): Promise<string> {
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

interface LiveFigureElement extends HTMLElement {
  /** The device-lost drill of the browser tests. */
  warpSimLoseDevice?: () => void;
}

export function Renderer({
  scene,
  poster,
  width,
  height,
  alt,
  caption,
  engine = wasmEngine,
  slot = liveSlot,
  scheduler,
}: RendererProps) {
  const id = useId();
  const figure = useRef<LiveFigureElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const controller = useMemo(
    () =>
      new FigureController({
        id,
        engine,
        slot,
        scheduler,
        loadScene: () => fetchScene(scene),
        frame: () => frame.current,
        onChange: (s) => setSnapshot(s),
      }),
    [id, engine, slot, scheduler, scene],
  );
  const [snapshot, setSnapshot] = useState<Snapshot>(controller.current);

  useEffect(() => {
    setSnapshot(controller.current);
    const element = figure.current;
    if (!element) return;
    element.warpSimLoseDevice = () => controller.loseDevice();
    const observer = new IntersectionObserver(
      (entries) => {
        // Live from a quarter in view, poster again only once out of view:
        // small scrolls near the line never rebuild the device.
        for (const entry of entries) {
          if (!entry.isIntersecting) controller.setVisible(false);
          else if (entry.intersectionRatio >= VISIBLE_RATIO) controller.setVisible(true);
        }
      },
      { threshold: [0, VISIBLE_RATIO] },
    );
    observer.observe(element);
    return () => {
      observer.disconnect();
      controller.dispose();
      delete element.warpSimLoseDevice;
    };
  }, [controller]);

  const { state } = snapshot;
  return (
    <figure
      ref={figure}
      className="warp-figure"
      data-state={state}
      data-progress={snapshot.progress.toFixed(3)}
      // Retry moves focus here: its label unmounts while the figure starts.
      tabIndex={-1}
    >
      {/* The controller puts each start's canvas in here, over the poster. */}
      <div
        ref={frame}
        className="warp-frame"
        style={width && height ? { aspectRatio: `${width} / ${height}` } : undefined}
      >
        {poster && (
          <img className="warp-poster" src={poster} width={width} height={height} alt={alt} />
        )}
      </div>
      {/* Below the image, not over it: every pixel is evidence. */}
      <p className="warp-source" title={snapshot.adapter}>
        {sourceLabel(snapshot, Boolean(poster))}
      </p>
      {state === 'unsupported' && (
        <p className="warp-label" role="status">
          WebGPU is not available in this browser, {shown(Boolean(poster))}, not the live GPU
          render.
        </p>
      )}
      {state === 'failed' && (
        <p className="warp-label" role="alert">
          {failureLabel(snapshot, scene, Boolean(poster))}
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
      {caption && <figcaption>{caption}</figcaption>}
    </figure>
  );
}
