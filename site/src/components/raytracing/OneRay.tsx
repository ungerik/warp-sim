// The second figure of raytracing.html: one ray, attempt by attempt. Each
// attempt probes the curvature six times, and is kept or shortened.

import { useCallback, useMemo } from 'react';

import {
  events,
  between,
  type Overview,
  type RayEvent,
  type RaySteps,
  SKY,
} from '../../live/rays';
import { Dial } from '../widgets';
import { Choice, type Draw, PlayRow, Stage, useClock } from './stage';
import { tag } from './RayTheatre';

export type ToleranceId = 'own' | '1e-5' | '1e-3' | '1e-2';

export const TOLERANCES: readonly { id: ToleranceId; label: string; value: number | undefined }[] = [
  { id: 'own', label: 'The renderer’s own', value: undefined },
  { id: '1e-5', label: '10⁻⁵', value: 1e-5 },
  { id: '1e-3', label: '10⁻³', value: 1e-3 },
  { id: '1e-2', label: '10⁻²', value: 1e-2 },
];

const REACH = 24;
const KEPT = '#7fb2ff';
const REJECTED = '#ff6b5e';
const PROBE = '#ffd45c';

type Vec3 = [number, number, number];
const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

export function OneRay({
  overview,
  ray,
  aim,
  tolerance,
  disabled,
  onAim,
  onTolerance,
}: {
  overview: Overview | null;
  ray: RaySteps | null;
  /** Across the picture: 0 at its middle, 1 at its right edge. */
  aim: number;
  tolerance: ToleranceId;
  disabled: boolean;
  onAim: (aim: number) => void;
  onTolerance: (tolerance: ToleranceId) => void;
}) {
  const story = useMemo(() => (ray ? events(ray, REACH) : []), [ray]);
  const ready = overview !== null && ray !== null;
  const clock = useClock(Math.max(story.length, 1), 3.2, ready);
  const { time } = clock;
  const now = Math.min(Math.floor(time), story.length - 1);
  const phase = Math.min(time - now, 1);

  const drawPath = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#070a14';
      ctx.fillRect(0, 0, w, h);
      if (!overview || !ray) return;
      const { view, spacetime } = overview;
      // Seen from above the plane of the camera's axis and its right.
      const scale = Math.min(w / 47, h / 22);
      const [cx, cy] = [w * (w < 520 ? 0.52 : 0.5), h * 0.6];
      const to = (p: Vec3): [number, number] => [cx + dot(p, view.forward) * scale, cy - dot(p, view.right) * scale];
      const circle = (r: number) => {
        ctx.beginPath();
        ctx.arc(cx, cy, r * scale, 0, 2 * Math.PI);
      };
      if (spacetime.kind === 'black_hole') {
        circle(spacetime.photon_orbit);
        ctx.setLineDash([4, 5]);
        ctx.strokeStyle = 'rgba(255,255,255,0.4)';
        ctx.stroke();
        ctx.setLineDash([]);
        circle(spacetime.horizon);
        ctx.fillStyle = '#000';
        ctx.fill();
        ctx.strokeStyle = 'rgba(255,255,255,0.7)';
        ctx.stroke();
        tag(ctx, 'light can circle here', cx, cy + spacetime.photon_orbit * scale + 17);
      } else if (spacetime.kind === 'bubble') {
        circle(spacetime.radius + spacetime.shell);
        ctx.arc(cx, cy, (spacetime.radius - spacetime.shell) * scale, 0, 2 * Math.PI, true);
        ctx.fillStyle = 'rgba(253,176,54,0.13)';
        ctx.fill();
        circle(spacetime.radius);
        ctx.strokeStyle = 'rgba(255,255,255,0.45)';
        ctx.stroke();
        circle(spacetime.support);
        ctx.setLineDash([4, 5]);
        ctx.strokeStyle = 'rgba(140,175,255,0.7)';
        ctx.stroke();
        ctx.setLineDash([]);
        tag(ctx, 'wall: short steps', cx, cy + spacetime.radius * scale + 4);
        tag(ctx, 'flat outside: one leap', cx, cy + spacetime.support * scale - 8);
      }

      const segment = (event: RayEvent, share = 1) => {
        if (!event.to) return;
        ctx.beginPath();
        const cuts = 24;
        for (let k = 0; k <= Math.ceil(cuts * share); k++) {
          const [x, y] = to(between(event.from, event.to, Math.min(k / cuts, share)));
          if (k === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.stroke();
      };
      const dotAt = (p: Vec3, r: number, colour: string) => {
        const [x, y] = to(p);
        ctx.beginPath();
        ctx.arc(x, y, r, 0, 2 * Math.PI);
        ctx.fillStyle = colour;
        ctx.fill();
      };

      ctx.lineCap = 'round';
      for (let i = 0; i < now; i++) {
        const event = story[i];
        ctx.strokeStyle = KEPT;
        ctx.lineWidth = 2;
        if (event.kind === 'leap') ctx.setLineDash([7, 6]);
        segment(event);
        ctx.setLineDash([]);
        // Where an attempt was given up stays faintly marked.
        if (event.kind === 'trial' && !event.trial.accepted) dotAt(event.trial.end, 2, 'rgba(255,107,94,0.4)');
        if (event.to) dotAt(event.from.x, 2.6, '#fff');
      }
      const event = story[now];
      if (event) {
        dotAt(event.from.x, 3.4, '#fff');
        if (event.kind === 'leap') {
          ctx.strokeStyle = KEPT;
          ctx.lineWidth = 2;
          ctx.setLineDash([7, 6]);
          segment(event, phase);
          ctx.setLineDash([]);
        } else {
          // Two thirds of the time for the probes, the rest for the verdict.
          const { trial } = event;
          const judged = phase > 0.66;
          const colour = !judged ? 'rgba(255,212,92,0.55)' : trial.accepted ? KEPT : REJECTED;
          const [x0, y0] = to(event.from.x);
          const [x1, y1] = to(trial.end);
          if (judged && trial.accepted) {
            ctx.strokeStyle = colour;
            ctx.lineWidth = 3;
            segment(event);
          } else {
            ctx.strokeStyle = colour;
            ctx.lineWidth = judged ? 2 : 1;
            ctx.setLineDash([3, 4]);
            ctx.beginPath();
            ctx.moveTo(x0, y0);
            ctx.lineTo(x1, y1);
            ctx.stroke();
            ctx.setLineDash([]);
          }
          const shown = Math.ceil((phase / 0.6) * trial.probes.length);
          trial.probes.slice(0, shown).forEach((p) => dotAt(p, 3.6, judged && !trial.accepted ? REJECTED : PROBE));
        }
      }
      const [ex, ey] = to(view.position);
      ctx.beginPath();
      ctx.arc(ex, ey, 5, 0, 2 * Math.PI);
      ctx.fillStyle = '#fff';
      ctx.fill();
      tag(ctx, 'camera', Math.max(ex, 30), ey + 21);
      if (time >= story.length && story.length > 0) {
        tag(ctx, ray.class === SKY ? 'on to the sky, 10,000 M away' : 'gone', w - 12, 22, 'right');
      }
    },
    [overview, ray, story, now, phase, time],
  );

  const drawLengths = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#0d1220';
      ctx.fillRect(0, 0, w, h);
      if (story.length === 0) return;
      const [left, bottom, top] = [40, 20, 8];
      // The last leap goes 10,000 M: a bar at the axis's top says enough.
      const lengthOf = (e: RayEvent) => Math.min(e.kind === 'leap' ? e.to.length : e.trial.length, 30);
      // Whole decades, from the shortest attempt to the longest.
      const low = Math.floor(Math.log10(Math.min(...story.map(lengthOf)) || 0.01));
      const high = Math.max(Math.ceil(Math.log10(Math.max(...story.map(lengthOf)))), low + 1);
      const y = (v: number) => h - bottom - ((Math.log10(v) - low) / (high - low)) * (h - bottom - top);
      ctx.font = '11px system-ui, sans-serif';
      ctx.textAlign = 'right';
      ctx.lineWidth = 1;
      for (let d = low; d <= high; d++) {
        const at = y(10 ** d);
        ctx.strokeStyle = 'rgba(255,255,255,0.12)';
        ctx.beginPath();
        ctx.moveTo(left, at);
        ctx.lineTo(w, at);
        ctx.stroke();
        ctx.fillStyle = '#aab3c8';
        ctx.fillText(`${d < 0 ? (10 ** d).toFixed(-d) : 10 ** d} M`, left - 5, at + (d === high ? 8 : 3));
      }
      const pitch = (w - left - 6) / story.length;
      story.forEach((event, i) => {
        if (i > now) return;
        const x = left + 4 + i * pitch;
        const at = y(lengthOf(event));
        const lost = event.kind === 'trial' && !event.trial.accepted;
        ctx.fillStyle = lost ? REJECTED : KEPT;
        ctx.globalAlpha = i === now ? 1 : 0.72;
        const bar = Math.max(Math.min(pitch - 1.5, 16), 1);
        ctx.fillRect(x, at, bar, h - bottom - at);
      });
      ctx.globalAlpha = 1;
      ctx.fillStyle = '#aab3c8';
      ctx.textAlign = 'left';
      ctx.fillText('attempts, in order', left + 4, h - 5);
    },
    [story, now],
  );

  return (
    <div ref={clock.ref}>
      <div className="rays-stage">
        <Stage
          draw={drawPath}
          className="rays-canvas rays-canvas-wide"
          role="img"
          aria-label="One light ray seen from above, attempt by attempt, with the six points each attempt probes."
        />
        {!ready && <p className="rays-status">Tracing the ray…</p>}
      </div>
      <Stage
        draw={drawLengths}
        className="rays-strip"
        role="img"
        aria-label="The length of every attempted step, kept ones in blue and rejected ones in red."
      />
      <p className="rays-legend">
        <span><b style={{ background: PROBE }} /> probe</span>
        <span><b style={{ background: KEPT }} /> kept step</span>
        <span><b style={{ background: REJECTED }} /> rejected attempt</span>
      </p>
      <div className="ui-lead rays-controls">
        <PlayRow
          clock={clock}
          end={story.length}
          label="Attempt"
          text={ready ? `${Math.max(now + 1, 1)} of ${story.length}` : '…'}
          widest="000 of 000"
          disabled={disabled || !ready}
        />
        <div className="ui-row">
          <Dial
            label="Aim, from middle to edge"
            value={aim}
            min={0}
            max={1}
            step={0.01}
            text={`${Math.round(aim * 100)} %`}
            widest="100 %"
            disabled={disabled}
            onChange={(v) => {
              onAim(v);
              clock.restart();
            }}
          />
        </div>
        <div className="ui-row">
          <span>Error allowed per step</span>
          <Choice
            label="Error allowed per step"
            value={tolerance}
            options={TOLERANCES}
            disabled={disabled}
            onChange={(t) => {
              onTolerance(t);
              clock.restart();
            }}
          />
        </div>
        <p className="ui-note rays-readout">{ray ? summary(ray, overview, tolerance, story[now], phase) : ' '}</p>
      </div>
    </div>
  );
}

/** A small number as 3.4 × 10⁻⁷. */
function small(v: number): string {
  const [digits, power] = v.toExponential(1).split('e-');
  return `${digits} × 10⁻${[...power].map((d) => '⁰¹²³⁴⁵⁶⁷⁸⁹'[Number(d)]).join('')}`;
}

function summary(
  ray: RaySteps,
  overview: Overview | null,
  tolerance: ToleranceId,
  event: RayEvent | undefined,
  phase: number,
): string {
  const lost = ray.trials.filter((t) => !t.accepted).length;
  const allowed = tolerance === 'own' && overview ? ` at the renderer’s ${small(overview.tolerance)}` : '';
  const total = `To its end the ray takes ${ray.steps} steps and ${lost} rejected attempts${allowed}: ${ray.rhs.toLocaleString('en')} probes.`;
  if (!event) return total;
  if (event.kind === 'leap') {
    return `${total} Now: spacetime is exactly flat here, so one leap of ${event.to.length >= 100 ? 'any length' : `${event.to.length.toFixed(1)} M`} is exact.`;
  }
  const { trial } = event;
  const share = trial.error === null ? 'not finite' : `${trial.error < 0.01 ? 'under 0.01' : trial.error.toFixed(2)} of what is allowed`;
  if (phase <= 0.66) return `${total} Now: trying ${trial.length.toFixed(2)} M.`;
  return `${total} Now: ${trial.length.toFixed(2)} M, error ${share}: ${trial.accepted ? 'kept' : 'rejected, try shorter'}.`;
}
