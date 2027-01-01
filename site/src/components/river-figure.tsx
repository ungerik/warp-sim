// The river of space (hole-to-wormhole.html, second figure): the tunnel cut
// open along one line through the hole, space flowing down it, and a beacon
// that falls with it and tries to fly back. A calculation of the page's own
// (live/black-bounce.ts), drawn on a 2D canvas: it needs no WebGPU.

import { useContext, useEffect, useId, useRef, useState } from 'react';

import { PageQuery, readFields, updateQuery, useSetting, writeFields } from '../settings';
import {
  beaconAt,
  type Experiment,
  flashAt,
  horizonAt,
  REGIMES,
  regimeOf,
  riverSpeed,
  runExperiment,
  sphere,
  story,
} from '../live/black-bounce';
import { useBrowserValue } from '../hydration';
import { DROP_RHO, paceOf } from '../live/hole-to-wormhole';
import { mediaMatches } from '../live/lattice';
import { COLOURS, Drawing, flashColour, FlashStrip, grainAt, scattered, streamOf, write } from './bounce-canvas';
import { Dial, PlayPauseIcon, ValuesPending } from './widgets';
import './hole-to-wormhole.css';

/** The ship hovers where the circumference is 2π times this, and drops the beacon a little below, at DROP_RHO. */
const SHIP = 9.6;
/** The drawing reaches this far from the throat. */
const REACH = 11;
/** The share of the drawing in view at which it starts by itself. */
const STARTS_AT = 0.35;

function paint(g: CanvasRenderingContext2D, width: number, height: number, run: Experiment, time: number) {
  const a = run.a;
  const hasFar = a > 0;
  const horizon = horizonAt(a);
  const narrow = width < 560;
  // The tunnel on the left, the river's speed on the same height scale beside it.
  const across = Math.min((narrow ? 0.62 : 0.52) * width, 1.15 * height) / (2 * REACH + 1);
  const along = height / (2 * REACH + 1.4);
  const cx = (REACH + 0.5) * across;
  const cy = height / 2;
  const y = (l: number) => cy - l * along;
  const wall = (l: number) => sphere(l, a) * across;
  g.lineCap = 'round';

  if (horizon !== undefined && horizon > 0) {
    g.fillStyle = 'rgba(255, 83, 100, 0.17)';
    g.beginPath();
    const last = hasFar ? -horizon : 0;
    for (const side of [1, -1]) {
      for (let i = 0; i <= 40; i++) {
        const s = side > 0 ? i / 40 : 1 - i / 40;
        const l = horizon + s * (last - horizon);
        g.lineTo(cx + side * wall(l), y(l));
      }
    }
    g.fill();
  }
  for (const [side, colour] of [[1, COLOURS.near], [-1, COLOURS.far]] as const) {
    if (side < 0 && !hasFar) continue;
    for (const edge of [1, -1]) {
      g.beginPath();
      for (let i = 0; i <= 60; i++) g.lineTo(cx + edge * wall(side * REACH * (i / 60)), y(side * REACH * (i / 60)));
      g.strokeStyle = colour;
      g.lineWidth = 2;
      g.stroke();
    }
  }

  const stream = streamOf(a, REACH);
  const count = narrow ? 220 : 420;
  for (let i = 0; i < count; i++) {
    const l = grainAt(stream, i, count, time);
    const speed = riverSpeed(l, a);
    const x = 2 * scattered(i, 0.71) - 1;
    const tail = l + 0.32 * Math.min(speed, 3);
    g.beginPath();
    g.moveTo(cx + x * wall(l), y(l));
    g.lineTo(cx + x * wall(tail), y(tail));
    g.globalAlpha = speed > 1 ? 0.85 : 0.2 + 0.55 * speed;
    g.strokeStyle = speed > 1 ? COLOURS.horizon : '#a9c4ff';
    g.lineWidth = 1.6;
    g.stroke();
  }
  g.globalAlpha = 1;

  const level = (l: number, colour: string, text: string, dash: number[] = []) => {
    g.strokeStyle = colour;
    g.lineWidth = 2;
    g.setLineDash(dash);
    g.beginPath();
    g.moveTo(cx - wall(l), y(l));
    g.lineTo(cx + wall(l), y(l));
    g.stroke();
    g.setLineDash([]);
    write(g, text, cx + wall(l) + 8, y(l), colour);
  };
  // Lines that would lie on each other's names keep one.
  const apart = (horizon ?? 0) * along > 14;
  if (hasFar) level(0, COLOURS.throat, horizon !== undefined && !apart ? 'throat and horizon' : 'throat', [3, 5]);
  if (horizon !== undefined && (apart || !hasFar)) {
    level(horizon, COLOURS.horizon, 'horizon');
    if (hasFar) level(-horizon, COLOURS.horizon, narrow ? 'far horizon' : 'horizon of the far side');
  }
  if (!hasFar) {
    g.fillStyle = '#fff';
    g.beginPath();
    g.arc(cx, cy, 3.5, 0, 7);
    g.fill();
    write(g, 'singularity: space ends here', cx, cy + 16, '#fff', 'center');
  }
  write(g, 'our side', 10, 16, COLOURS.near);
  if (hasFar) write(g, 'far side', 10, height - 14, COLOURS.far);

  for (const flash of run.flashes) {
    if (flash.sent > time) break;
    const place = flashAt(run, flash, time, SHIP);
    if (!place || place[0] < -REACH) continue;
    const [l] = place;
    g.strokeStyle = flashColour(flash);
    g.lineWidth = 2.5;
    g.beginPath();
    g.moveTo(cx - 0.42 * wall(l), y(l));
    g.lineTo(cx + 0.42 * wall(l), y(l));
    g.stroke();
  }
  const ship = y(Math.sqrt(SHIP * SHIP - a * a));
  g.fillStyle = '#fff';
  g.beginPath();
  g.moveTo(cx, ship - 11);
  g.lineTo(cx + 8, ship + 5);
  g.lineTo(cx - 8, ship + 5);
  g.fill();
  write(g, 'ship, hovering', cx + 14, ship - 3, '#fff');
  const beacon = beaconAt(run, time);
  g.fillStyle = COLOURS.beacon;
  g.strokeStyle = '#000';
  g.lineWidth = 1.5;
  g.beginPath();
  g.arc(cx, y(beacon), 6, 0, 7);
  g.fill();
  g.stroke();
  write(g, 'beacon', cx - 12, y(beacon), COLOURS.beacon, 'right');

  // The river's speed, on the same heights.
  const left = 2 * cx + (narrow ? 8 : 0.1 * width);
  const unit = Math.min((width - left - 14) / 1.8, 0.2 * width);
  const [top, bottom] = [34, height - 30];
  write(g, narrow ? 'River speed' : 'Speed of the river', left, 16, '#c3c8d6');
  g.lineWidth = 1;
  g.strokeStyle = '#3a4152';
  g.beginPath();
  g.moveTo(left, top);
  g.lineTo(left, bottom);
  g.stroke();
  g.strokeStyle = COLOURS.ring;
  g.setLineDash([5, 5]);
  g.beginPath();
  g.moveTo(left + unit, top);
  g.lineTo(left + unit, bottom);
  g.stroke();
  g.setLineDash([]);
  write(g, '0', left, height - 14, '#c3c8d6', 'center');
  write(g, 'light', left + unit, height - 14, COLOURS.ring, 'center');
  for (const fast of [false, true]) {
    g.beginPath();
    let pen = false;
    const last = hasFar ? -REACH : 0;
    for (let i = 0; i <= 500; i++) {
      const l = REACH + (i / 500) * (last - REACH);
      const speed = riverSpeed(l, a);
      if (speed > 1 !== fast || speed > 1.8 || y(l) < top || y(l) > bottom) {
        pen = false;
        continue;
      }
      if (pen) g.lineTo(left + speed * unit, y(l));
      else g.moveTo(left + speed * unit, y(l));
      pen = true;
    }
    g.strokeStyle = fast ? COLOURS.horizon : '#9ec0ff';
    g.lineWidth = 2.5;
    g.stroke();
  }
}

export function RiverFigure() {
  const query = useContext(PageQuery);
  const [a, setA] = useSetting<number>('river.width', 1.2, (n) => n >= 0 && n <= 4);
  const [run, setRun] = useState(() => runExperiment(a, DROP_RHO, SHIP));
  // Where the prerendered page and a reader who wants no motion stand: the beacon under way.
  const [time, setTime] = useState(() =>
    Math.min(run.duration, Math.max(0, readFields(query, 'river.', { time: 17 }).time)),
  );
  const [playing, setPlaying] = useState(false);
  const [shared, setShared] = useState(() => Boolean(query?.has('river.time') || query?.has('river.width')));
  useEffect(() => {
    if (query && shared) updateQuery('river.time', (params) =>
      writeFields(params, 'river.', { time: 17 }, { time }),
    );
  }, [query, shared, time]);
  const figure = useRef<HTMLElement>(null);
  const kindsId = useId();
  const kind = regimeOf(a);
  // Input before React has the page would be lost.
  const live = useBrowserValue(() => true, false);

  // It starts by itself once a good part of the drawing has come into view,
  // and rests out of view. The drawing counts, not the figure: with its
  // controls and caption that is several times as tall as a low window.
  const [inView, setInView] = useState(false);
  const started = useRef(shared);
  useEffect(() => {
    const drawing = figure.current?.querySelector('canvas');
    if (!drawing || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(
      (entries) => {
        const entry = entries[entries.length - 1];
        setInView(entry.isIntersecting);
        if (entry.intersectionRatio >= STARTS_AT && !started.current) {
          started.current = true;
          if (!mediaMatches('(prefers-reduced-motion: reduce)')) {
            setTime(0);
            setPlaying(true);
          }
        }
      },
      { threshold: [0, STARTS_AT] },
    );
    observer.observe(drawing);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!playing || !inView) return;
    let raf = 0;
    let last = performance.now();
    const step = (now: number) => {
      const seconds = Math.min((now - last) / 1000, 0.1);
      last = now;
      setTime((t) => Math.min(t + paceOf(run.duration) * seconds, run.duration));
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing, inView, run]);
  const over = time >= run.duration;
  useEffect(() => {
    if (over) setPlaying(false);
  }, [over]);

  const widen = (width: number) => {
    setShared(true);
    setA(width);
    const next = runExperiment(width, DROP_RHO, SHIP);
    setRun(next);
    if (mediaMatches('(prefers-reduced-motion: reduce)')) {
      // The same moment in the new tunnel, whose experiment may be shorter.
      setTime((t) => Math.min(t, next.duration));
      return;
    }
    // A new tunnel, a new beacon.
    started.current = true;
    setTime(0);
    setPlaying(true);
  };
  return (
    <figure ref={figure} className="warp-figure ui warp-river">
      <Drawing
        className="warp-river-canvas"
        label={`Space flowing down the tunnel like a river, ${horizonAt(a) === undefined ? 'slower than light everywhere' : a === 2 ? 'at light speed in the throat and slower everywhere else' : a > 0 ? 'faster than light between the horizons' : 'faster than light inside the horizon'}, with a beacon in it and its flashes climbing back to a ship. ${kind.name}, tunnel width ${a.toFixed(2)} m.`}
        paint={(g, width, height) => paint(g, width, height, run, time)}
      />
      <div className="ui-lead warp-lead-controls">
        <div className="warp-voyage-playback">
          <button
            type="button"
            className="ui-btn ui-btn-main ui-btn-round"
            disabled={!live}
            aria-pressed={playing}
            aria-label={playing ? 'Pause the river' : 'Let the river flow'}
            onClick={() => {
              // Whoever starts or stops it by hand has it from here on.
              started.current = true;
              setShared(true);
              if (over) setTime(0);
              setPlaying(!playing);
            }}
          >
            <PlayPauseIcon playing={playing} />
          </button>
          <button
            type="button"
            className="ui-btn"
            disabled={!live}
            onClick={() => {
              started.current = true;
              setShared(true);
              setTime(0);
              setPlaying(true);
            }}
          >
            Drop another beacon
          </button>
        </div>
        <FlashStrip run={run} time={time} />
        <p className="warp-bounce-story">{story(run, time)}</p>
        <ValuesPending.Provider value={!live}>
          <Dial
            label={
              <>
                Tunnel width <i>a</i>
              </>
            }
            value={a}
            min={0}
            max={4}
            step={0.01}
            disabled={!live}
            text={`${a.toFixed(2)} m`}
            announce={`${a.toFixed(2)} m: ${kind.name}`}
            widest="4.00 m"
            onChange={(v) => widen(Number(v.toFixed(2)))}
          />
        </ValuesPending.Provider>
        <div className="ui-row">
          <span className="warp-visually-hidden" id={kindsId}>
            Kinds
          </span>
          <div className="ui-seg" role="group" aria-labelledby={kindsId}>
            {REGIMES.map((r) => (
              <button key={r.name} type="button" disabled={!live} aria-pressed={live && r === kind} onClick={() => widen(r.at)}>
                {r.name}
              </button>
            ))}
          </div>
        </div>
      </div>
      <figcaption className="warp-caption">
        One line through the hole: height is the distance along the tunnel, width the size of the sphere there. The
        grains are space itself, or rather observers who fall freely from rest far away; their speed is{' '}
        <code>&radic;(2m/&rho;)</code> where the circumference is <code>2&pi;&rho;</code>. Only the flashes sent
        towards the ship are drawn, in the colour they will arrive with, and grey if they never will.
      </figcaption>
    </figure>
  );
}
