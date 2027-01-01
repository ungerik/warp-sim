// The fifth figure of how-it-works.html: the small picture's rays run in
// groups of 32 that wait for their slowest, round by round.

import { useCallback, useMemo } from 'react';

import { useSetting } from '../../settings';

import { busyShare, herd, laneState, type LaneState, type Overview, rgb } from '../../live/rays';
import { Switch } from '../widgets';
import { type Draw, PlayRow, Stage, useClock } from './stage';

const STATE: Record<Exclude<LaneState, 'done'>, string> = {
  working: '#46c78a',
  waiting: '#ff6b5e',
  paused: '#3a4668',
};

/** Seconds a round takes on the page; on the GPU it is well under a hundredth. */
const ROUND = 1.6;

export function Herd({ overview }: { overview: Overview | null }) {
  const [tiles, setTiles] = useSetting<boolean>('tiles', true);
  const [compact, setCompact] = useSetting<boolean>('compact', true);
  const ready = overview !== null;

  const run = useMemo(
    () =>
      overview
        ? herd(overview.rhs, { columns: overview.columns, budget: overview.rhs_budget, tiles, compact })
        : [],
    [overview, tiles, compact],
  );
  const shares = useMemo(
    () =>
      overview
        ? [false, true].map((t) =>
            [false, true].map((c) =>
              busyShare(herd(overview.rhs, { columns: overview.columns, budget: overview.rhs_budget, tiles: t, compact: c })),
            ),
          )
        : null,
    [overview],
  );
  const clock = useClock('herd.time', Math.max(run.length, 1), 1 / ROUND, ready);
  const at = Math.floor(clock.time);
  const longest = (i: number) => run[i]?.until.reduce((a, b) => Math.max(a, b), 0) ?? 0;
  const spent = (clock.time - at) * longest(at);

  const drawPixels = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#070a14';
      ctx.fillRect(0, 0, w, h);
      if (!overview || run.length === 0) return;
      const [cw, ch] = [w / overview.columns, h / overview.rows];
      for (let i = 0; i < overview.rhs.length; i++) {
        const state = laneState(run, at, spent, i);
        const [x, y] = [i % overview.columns, Math.floor(i / overview.columns)];
        ctx.fillStyle = state === 'done' ? rgb(overview.colours[i]) : STATE[state];
        ctx.globalAlpha = state === 'done' ? 0.5 : 1;
        ctx.fillRect(x * cw, y * ch, cw - 0.6, ch - 0.6);
      }
      ctx.globalAlpha = 1;
    },
    [overview, run, at, spent],
  );

  const drawRounds = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#0d1220';
      ctx.fillRect(0, 0, w, h);
      if (run.length === 0) return;
      const [left, bottom, top] = [10, 20, 10];
      const most = Math.max(...run.map((r) => r.paid));
      const pitch = (w - 2 * left) / run.length;
      const bar = Math.min(pitch * 0.72, 46);
      run.forEach((round, i) => {
        const x = left + i * pitch + (pitch - bar) / 2;
        const full = ((h - bottom - top) * round.paid) / most;
        const busy = (full * round.useful) / round.paid;
        ctx.globalAlpha = i <= at ? 1 : 0.22;
        ctx.fillStyle = STATE.waiting;
        ctx.fillRect(x, h - bottom - full, bar, full - busy);
        ctx.fillStyle = STATE.working;
        ctx.fillRect(x, h - bottom - busy, bar, busy);
        ctx.fillStyle = '#c4cbdc';
        ctx.font = '11px system-ui, sans-serif';
        ctx.textAlign = 'center';
        if (pitch > 14 || i % 2 === 0) ctx.fillText(String(i + 1), x + bar / 2, h - 6);
      });
      ctx.globalAlpha = 1;
    },
    [run, at],
  );

  const percent = (share: number) => `${Math.round(share * 100)} %`;
  return (
    <div ref={clock.ref}>
      <div className="rays-herd">
        <div className="rays-stage">
          <Stage
            draw={drawPixels}
            className="rays-herd-pixels"
            role="img"
            aria-label="The picture's pixels: threads at work in green, threads waiting for their group in red."
          />
          {!ready && <p className="rays-status">Tracing the rays…</p>}
        </div>
        <Stage
          draw={drawRounds}
          className="rays-herd-rounds"
          role="img"
          aria-label="Thread time per round: working in green, waiting in red."
        />
      </div>
      <p className="rays-legend">
        <span><b style={{ background: STATE.working }} /> working</span>
        <span><b style={{ background: STATE.waiting }} /> waiting for its group</span>
        <span><b style={{ background: STATE.paused }} /> until the next round</span>
        <span>Right: thread time by round</span>
      </p>
      <div className="ui-lead rays-controls">
        <PlayRow
          clock={clock}
          end={run.length}
          label="Round"
          text={ready ? `${Math.min(at + 1, run.length)} of ${run.length}` : '…'}
          widest="00 of 00"
          disabled={!ready}
        />
        <div className="ui-row">
          <Switch
            checked={tiles}
            disabled={!ready}
            onChange={(v) => {
              setTiles(v);
              clock.restart();
            }}
          >
            Group pixels in 8 × 4 tiles
          </Switch>
          <Switch
            checked={compact}
            disabled={!ready}
            onChange={(v) => {
              setCompact(v);
              clock.restart();
            }}
          >
            Regroup the unfinished rays every round
          </Switch>
        </div>
        <table className="rays-table">
          <caption>Share of thread time spent working, counted from this picture’s rays</caption>
          <thead>
            <tr>
              <th scope="col">Groups of 32</th>
              <th scope="col">kept as they are</th>
              <th scope="col">regrouped every round</th>
            </tr>
          </thead>
          <tbody>
            {['a row of 32 pixels', 'a tile of 8 × 4 pixels'].map((name, t) => (
              <tr key={name}>
                <th scope="row">{name}</th>
                {[0, 1].map((c) => (
                  <td key={c} className={Boolean(t) === tiles && Boolean(c) === compact ? 'rays-chosen' : undefined}>
                    {shares ? percent(shares[t][c]) : '…'}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
