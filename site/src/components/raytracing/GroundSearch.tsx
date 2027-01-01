// The fourth figure of how-it-works.html: a ray looks for the desert's ground
// through a pyramid of highest points, along a cut through the S4 demo's
// synthetic Arizona site.

import { useCallback, useMemo } from 'react';

import { useSetting } from '../../settings';

import type { GroundCut, GroundMarch, GroundVisit } from '../../live/rays';
import { Dial } from '../widgets';
import { type Draw, PlayRow, Stage, useClock } from './stage';
import { tag } from './RayTheatre';

const ANSWER: Record<GroundVisit['answer'], { colour: string; text: string }> = {
  skip: { colour: '#46c78a', text: 'the ray passes above everything in it: skip it whole' },
  split: { colour: '#ffd45c', text: 'the ground may reach the ray: ask its halves' },
  miss: { colour: '#7fb2ff', text: 'a single cell, searched: no ground on the ray' },
  hit: { colour: '#ff6b5e', text: 'a single cell, and the ray meets the ground in it' },
};

/** The heights the figure spans, in metres. */
const [LOW, HIGH] = [-12, 215];
const LEFT = 44;

export function GroundSearch({
  cut,
  marchOf,
}: {
  cut: GroundCut | null;
  /** Marches from a height above the ground at the cut's start, at a slope. */
  marchOf: ((height: number, slope: number) => GroundMarch) | null;
}) {
  const [height, setHeight] = useSetting<number>('height', 165, (n) => n >= 5 && n <= 200);
  const [angle, setAngle] = useSetting<number>('angle', -1.6, (n) => n >= -8 && n <= 4);
  const slope = Math.tan((angle * Math.PI) / 180);
  const march = useMemo(() => marchOf?.(height, slope) ?? null, [marchOf, height, slope]);
  const ready = cut !== null && march !== null;
  const count = march?.visits.length ?? 1;
  const clock = useClock('ground.time', count, 1.6, ready);
  const now = Math.min(Math.floor(clock.time), count - 1);
  const over = clock.time >= count;

  const drawLand = useCallback<Draw>(
    (ctx, w, h) => {
      const sky = ctx.createLinearGradient(0, 0, 0, h);
      sky.addColorStop(0, '#0a1024');
      sky.addColorStop(1, '#1c2742');
      ctx.fillStyle = sky;
      ctx.fillRect(0, 0, w, h);
      if (!cut || !march) return;
      const span = cut.levels[0].length * cut.cell;
      const X = (x: number) => LEFT + (x / span) * (w - LEFT);
      const Y = (z: number) => h - ((z - LOW) / (HIGH - LOW)) * h;
      const box = (v: GroundVisit) => {
        const wide = cut.cell * 2 ** v.level;
        const top = Y(cut.levels[v.level][v.node]);
        return [X(v.node * wide), top, X((v.node + 1) * wide) - X(v.node * wide), h - top] as const;
      };
      const visits = march.visits;
      for (let i = 0; i <= now; i++) {
        const { colour } = ANSWER[visits[i].answer];
        const [x, y, bw, bh] = box(visits[i]);
        ctx.fillStyle = colour;
        ctx.strokeStyle = colour;
        ctx.globalAlpha = i === now && !over ? 0.34 : 0.07;
        ctx.fillRect(x, y, bw, bh);
        ctx.globalAlpha = i === now && !over ? 1 : 0.5;
        ctx.lineWidth = i === now && !over ? 2 : 1;
        ctx.strokeRect(x, y, bw, bh);
      }
      ctx.globalAlpha = 1;
      ctx.beginPath();
      ctx.moveTo(X(0), h);
      cut.heights.forEach((z, i) => ctx.lineTo(X(i * cut.cell), Y(z)));
      ctx.lineTo(w, h);
      ctx.closePath();
      ctx.fillStyle = '#8a5a3c';
      ctx.fill();
      ctx.strokeStyle = '#e0a878';
      ctx.lineWidth = 1.5;
      ctx.stroke();

      const eye = cut.heights[0] + height;
      const known = visits[now].answer === 'split' ? visits[now].from : (visits[now].answer === 'hit' ? march.hit![0] : visits[now].to);
      const end = march.hit ? march.hit[0] : span;
      ctx.strokeStyle = 'rgba(255,255,255,0.3)';
      ctx.setLineDash([3, 5]);
      line(ctx, X(0), Y(eye), X(end), Y(eye + end * slope));
      ctx.setLineDash([]);
      ctx.strokeStyle = '#fff';
      ctx.lineWidth = 2;
      line(ctx, X(0), Y(eye), X(known), Y(eye + known * slope));
      ctx.fillStyle = '#fff';
      disc(ctx, X(0) + 2, Y(eye), 5);
      tag(ctx, 'eye', X(0) + 12, Y(eye) - 9, 'left');
      if (march.hit && visits[now].answer === 'hit') {
        ctx.fillStyle = ANSWER.hit.colour;
        disc(ctx, X(march.hit[0]), Y(march.hit[1]), 5);
      }
      ctx.font = '11px system-ui, sans-serif';
      ctx.textAlign = 'right';
      for (const z of [0, 50, 100, 150, 200]) {
        ctx.fillStyle = '#c4cbdc';
        ctx.fillText(`${z} m`, LEFT - 7, Y(z) + 4);
      }
    },
    [cut, march, now, over, height, slope],
  );

  const drawPyramid = useCallback<Draw>(
    (ctx, w, h) => {
      ctx.fillStyle = '#0d1220';
      ctx.fillRect(0, 0, w, h);
      if (!cut || !march) return;
      const rows = cut.levels.length;
      const tall = h / rows;
      const rect = (level: number, node: number) => {
        const wide = (w - LEFT) / cut.levels[level].length;
        return [LEFT + node * wide, (rows - 1 - level) * tall, wide, tall] as const;
      };
      ctx.font = '11px system-ui, sans-serif';
      ctx.textAlign = 'right';
      cut.levels.forEach((nodes, level) => {
        const y = (rows - 1 - level) * tall;
        ctx.fillStyle = '#c4cbdc';
        const wide = cut.cell * 2 ** level;
        if (tall > 11) ctx.fillText(wide >= 1000 ? `${(wide / 1000).toFixed(1)} km` : `${wide} m`, LEFT - 5, y + tall / 2 + 4);
        nodes.forEach((top, node) => {
          const [x, y0, bw, bh] = rect(level, node);
          // The higher its highest point, the lighter the node.
          ctx.fillStyle = `rgba(224,168,120,${0.1 + 0.32 * Math.max(top, 0) / 145})`;
          const gap = bw > 4 ? 1 : 0;
          ctx.fillRect(x, y0, bw - gap, bh - 1);
        });
      });
      for (let i = 0; i <= now; i++) {
        const visit = march.visits[i];
        const [x, y, bw, bh] = rect(visit.level, visit.node);
        ctx.fillStyle = ANSWER[visit.answer].colour;
        // A 10 m cell is narrower than a pixel or two: drawn wide enough to see.
        const wide = Math.max(bw - 1, 4);
        ctx.globalAlpha = i === now && !over ? 1 : 0.72;
        ctx.fillRect(x + (bw - 1 - wide) / 2, y, wide, bh - 1);
        if (i === now && !over) {
          ctx.strokeStyle = '#fff';
          ctx.lineWidth = 2;
          ctx.strokeRect(x + (bw - 1 - wide) / 2, y + 1, wide, bh - 3);
        }
      }
      ctx.globalAlpha = 1;
    },
    [cut, march, now, over],
  );

  const visit = march?.visits[now];
  const cells = march?.cells_passed ?? 0;
  return (
    <div ref={clock.ref}>
      <div className="rays-stage">
        <Stage
          draw={drawLand}
          className="rays-canvas rays-canvas-wide"
          role="img"
          aria-label="A ray over a desert that ends in a mesa, and the boxes it asks on its way."
        />
        {!ready && <p className="rays-status">Reading the terrain…</p>}
      </div>
      <Stage
        draw={drawPyramid}
        className="rays-strip rays-strip-tall"
        role="img"
        aria-label="The pyramid as rows, one box over the whole cut on top and 256 cells of 10 metres at the bottom, with the boxes asked in colour."
      />
      <p className="rays-legend">
        <span><b style={{ background: ANSWER.skip.colour }} /> skipped whole</span>
        <span><b style={{ background: ANSWER.split.colour }} /> split</span>
        <span><b style={{ background: ANSWER.miss.colour }} /> searched, nothing</span>
        <span><b style={{ background: ANSWER.hit.colour }} /> ground found</span>
      </p>
      <div className="ui-lead rays-controls">
        <PlayRow
          clock={clock}
          end={count}
          label="Question"
          text={ready ? `${now + 1} of ${count}` : '…'}
          widest="00 of 00"
          disabled={!ready}
        />
        <div className="ui-dials">
          <Dial
            label="Eye above the ground"
            value={height}
            min={5}
            max={200}
            step={5}
            text={`${height} m`}
            widest="200 m"
            disabled={!ready}
            onChange={(v) => {
              setHeight(v);
              clock.restart();
            }}
          />
          <Dial
            label="Looking up or down"
            value={angle}
            min={-8}
            max={4}
            step={0.1}
            text={`${angle.toFixed(1)}°`.replace('-', '−')}
            widest="−8.0°"
            disabled={!ready}
            onChange={(v) => {
              setAngle(v);
              clock.restart();
            }}
          />
        </div>
        <p className="ui-note rays-readout">
          {visit && cut
            ? `${count} question${count === 1 ? '' : 's'} instead of ${cells} cells searched one by one. ` +
              `Now: a box ${(cut.cell * 2 ** visit.level).toLocaleString('en')} m wide, ${ANSWER[visit.answer].text}.`
            : ' '}
        </p>
      </div>
    </div>
  );
}

function line(ctx: CanvasRenderingContext2D, x0: number, y0: number, x1: number, y1: number) {
  ctx.beginPath();
  ctx.moveTo(x0, y0);
  ctx.lineTo(x1, y1);
  ctx.stroke();
}

function disc(ctx: CanvasRenderingContext2D, x: number, y: number, r: number) {
  ctx.beginPath();
  ctx.arc(x, y, r, 0, 2 * Math.PI);
  ctx.fill();
}
