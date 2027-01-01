// The pieces the ray-tracing page's figures share: a canvas that redraws at
// the display's resolution, a clock that runs only in view, and the play row.

import { type CanvasHTMLAttributes, useCallback, useContext, useEffect, useRef, useState } from 'react';

import type { Eye } from '../../live/rays';
import { PageQuery, readFields, updateQuery, writeFields } from '../../settings';
import { Dial, PlayPauseIcon } from '../widgets';

export function useEye(prefix: string, start: Eye, low: number, high: number) {
  const query = useContext(PageQuery);
  const state = useState(() => {
    const { yaw, pitch } = readFields(query, prefix + '.', { yaw: start.yaw, pitch: start.pitch });
    return { ...start, yaw, pitch: Math.min(high, Math.max(low, pitch)) };
  });
  const [{ yaw, pitch }] = state;
  useEffect(() => {
    if (query) updateQuery(prefix, (params) =>
      writeFields(params, prefix + '.', { yaw: start.yaw, pitch: start.pitch }, { yaw, pitch }),
    );
  }, [query, prefix, start, yaw, pitch]);
  return state;
}

export type Draw = (ctx: CanvasRenderingContext2D, width: number, height: number) => void;

/**
 * A canvas as large as its box, drawn by `draw` in CSS pixels: whenever
 * `draw` changes and when the box does.
 */
export function Stage({ draw, ...rest }: { draw: Draw } & CanvasHTMLAttributes<HTMLCanvasElement>) {
  const ref = useRef<HTMLCanvasElement>(null);
  const latest = useRef(draw);
  const paint = useCallback(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const { clientWidth: w, clientHeight: h } = canvas;
    if (w === 0 || h === 0) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    const [pw, ph] = [Math.round(w * ratio), Math.round(h * ratio)];
    if (canvas.width !== pw || canvas.height !== ph) {
      canvas.width = pw;
      canvas.height = ph;
    }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, w, h);
    // Each drawing starts from the canvas's own line widths and dashes.
    ctx.save();
    latest.current(ctx, w, h);
    ctx.restore();
  }, []);
  useEffect(() => {
    latest.current = draw;
    paint();
  }, [draw, paint]);
  useEffect(() => {
    if (typeof ResizeObserver === 'undefined' || !ref.current) return;
    const observer = new ResizeObserver(paint);
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, [paint]);
  return <canvas ref={ref} {...rest} />;
}

export interface Clock {
  time: number;
  playing: boolean;
  /** Attach to the figure: the clock stands still while it is out of view. */
  ref: (element: HTMLElement | null) => void;
  toggle: () => void;
  seek: (time: number) => void;
  restart: () => void;
}

/** How long a finished animation stands before it starts over, in seconds. */
const REST = 2.5;

/**
 * A clock from 0 to `end` at `rate` a second, then over again. It starts
 * once `ready`; for a reader who asked for reduced motion it shows the end
 * and waits for Play.
 */
export function useClock(key: string, end: number, rate: number, ready: boolean): Clock {
  const query = useContext(PageQuery);
  const [saved] = useState(() => readFields(query, '', { [key]: -1 })[key]);
  /** Infinity is the end, whatever it becomes: a new result is shown whole. */
  const [time, setTime] = useState(Math.max(0, saved));
  const [shared, setShared] = useState(saved >= 0);
  const [playing, setPlaying] = useState(false);
  const [element, setElement] = useState<HTMLElement | null>(null);
  const [seen, setSeen] = useState(false);
  const started = useRef(shared);
  // Scene data goes away briefly when a new scene starts loading.
  useEffect(() => {
    if (!ready && playing) setTime(0);
  }, [ready, playing]);
  // A time shared at the end is the end of whatever result comes next, too.
  const restored = useRef(false);
  useEffect(() => {
    if (!ready || restored.current) return;
    restored.current = true;
    if (saved >= end) setTime(Infinity);
  }, [ready, saved, end]);
  useEffect(() => {
    if (query && shared && ready) updateQuery(key, (params) => params.set(key, String(Math.min(time, end))));
  }, [query, shared, ready, key, time, end]);

  useEffect(() => {
    if (!ready || started.current) return;
    started.current = true;
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) setTime(Infinity);
    else setPlaying(true);
  }, [ready]);

  useEffect(() => {
    if (!element) return;
    const observer = new IntersectionObserver((entries) => {
      for (const entry of entries) setSeen(entry.isIntersecting);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [element]);

  useEffect(() => {
    if (!playing || !seen || !ready) return;
    let last = performance.now();
    let frame = requestAnimationFrame(function tick(now) {
      // A tab that was hidden does not jump ahead.
      const dt = Math.min(Math.max(now - last, 0) / 1000, 0.1);
      last = now;
      setTime((t) => (t >= end + REST * rate ? 0 : t + dt * rate));
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  }, [playing, seen, ready, end, rate]);

  return {
    time: Math.min(time, end),
    playing,
    ref: setElement,
    toggle: () => {
      setShared(true);
      if (!playing && time >= end) setTime(0);
      setPlaying(!playing);
    },
    seek: (t) => {
      setShared(true);
      setPlaying(false);
      setTime(t >= end ? Infinity : t);
    },
    restart: () => {
      // Someone who paused, or asked for no motion, sees the new result.
      setTime(playing ? 0 : Infinity);
    },
  };
}

/** Play, and the slider that scrubs through `end` whole `unit`s. */
export function PlayRow({
  clock,
  end,
  label,
  text,
  widest,
  disabled,
}: {
  clock: Clock;
  end: number;
  label: string;
  text: string;
  widest: string;
  disabled: boolean;
}) {
  return (
    <div className="ui-row rays-play">
      <button
        type="button"
        className="ui-btn ui-btn-main ui-btn-round"
        aria-label={clock.playing ? 'Pause' : 'Play'}
        disabled={disabled}
        onClick={clock.toggle}
      >
        <PlayPauseIcon playing={clock.playing} />
      </button>
      <Dial
        label={label}
        value={Math.floor(clock.time)}
        min={0}
        max={Math.max(Math.ceil(end), 1)}
        step={1}
        text={text}
        widest={widest}
        disabled={disabled}
        onChange={clock.seek}
      />
    </div>
  );
}

/** One of several, as buttons. */
export function Choice<T extends string>({
  label,
  value,
  options,
  disabled,
  lead,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly { id: T; label: string }[];
  disabled: boolean;
  lead?: boolean;
  onChange: (value: T) => void;
}) {
  return (
    <div className={lead ? 'ui-seg ui-seg-lead' : 'ui-seg'} role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.id} type="button" aria-pressed={o.id === value} disabled={disabled} onClick={() => onChange(o.id)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}
