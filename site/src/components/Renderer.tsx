// The embeddable renderer component: a figure that shows the f64 oracle's
// still (the poster) at once, and the scene rendered live by the f32 GPU
// column once it scrolls into view, if the browser offers WebGPU. The live
// image is drawn over the poster as its rays finish, so the reader never
// sees an empty frame. Without WebGPU, or when the GPU fails, the poster
// stays with a label saying so (and a Retry for a failure).
//
//   <Renderer scene="scenes/black-hole.json" poster="images/black-hole-oracle.png" alt="…" />

import { type ReactNode, useEffect, useId, useMemo, useRef, useState } from 'react';

import { FigureController, type Scheduler, type Snapshot } from '../live/controller';
import { type Engine, wasmEngine } from '../live/engine';
import { type LiveSlot, liveSlot } from '../live/slot';
import './renderer.css';

export interface RendererProps {
  /** URL of the scene file. */
  scene: string;
  /** URL of the oracle's still of the same scene. */
  poster: string;
  alt: string;
  caption?: ReactNode;
  /** For tests: the renderer, the live slot and the frame scheduler. */
  engine?: Engine;
  slot?: LiveSlot;
  scheduler?: Scheduler;
}

/** The source label: which renderer the reader is looking at. */
export function sourceLabel(s: Snapshot): string {
  switch (s.state) {
    case 'starting':
      return 'f64 oracle still · starting the GPU';
    case 'live':
      return `f32 GPU, live · ${Math.floor(100 * s.progress)} % traced`;
    case 'done':
      return 'f32 GPU, live';
    default:
      return 'f64 oracle still';
  }
}

const scenes = new Map<string, Promise<string>>();

/** The scene file's text, fetched once per URL. */
function fetchScene(url: string): Promise<string> {
  let text = scenes.get(url);
  if (!text) {
    text = fetch(url).then((r) => {
      if (!r.ok) throw new Error(`${url}: HTTP ${r.status}`);
      return r.text();
    });
    // A failed fetch is tried again on the next attempt.
    text.catch(() => scenes.delete(url));
    scenes.set(url, text);
  }
  return text;
}

interface LiveFigureElement extends HTMLElement {
  /** The device-lost drill of the browser tests. */
  warpSimLoseDevice?: () => void;
}

export function Renderer({
  scene,
  poster,
  alt,
  caption,
  engine = wasmEngine,
  slot = liveSlot,
  scheduler,
}: RendererProps) {
  const id = useId();
  const figure = useRef<LiveFigureElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const controller = useMemo(
    () =>
      new FigureController({
        id,
        engine,
        slot,
        scheduler,
        loadScene: () => fetchScene(scene),
        canvas: () => canvas.current,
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
        for (const entry of entries) controller.setVisible(entry.isIntersecting);
      },
      { threshold: 0.25 },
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
    >
      <div className="warp-frame">
        <img className="warp-poster" src={poster} alt={alt} />
        <canvas className="warp-canvas" ref={canvas} aria-hidden="true" />
        <span className="warp-source" title={snapshot.adapter}>
          {sourceLabel(snapshot)}
        </span>
      </div>
      {state === 'unsupported' && (
        <p className="warp-label" role="status">
          WebGPU is not available in this browser, so this is the f64 oracle's still, not the live
          GPU render.
        </p>
      )}
      {state === 'failed' && (
        <p className="warp-label" role="alert">
          GPU unavailable ({snapshot.error}), so this is the f64 oracle's still.{' '}
          <button type="button" onClick={() => controller.retry()}>
            Retry
          </button>
        </p>
      )}
      {caption && <figcaption>{caption}</figcaption>}
    </figure>
  );
}
