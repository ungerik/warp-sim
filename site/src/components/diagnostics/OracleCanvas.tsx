// Progressive tile-by-tile canvas driven by `OracleWorkerPool` for:
// - `oracle`: f64 WASM oracle in Web Workers (with optional GR frequency-shift overlay)
// - `diff`: f64 oracle vs f32-tolerance Diff heatmap in Web Workers

import { useEffect, useRef, useState } from 'react';

import { getSharedOraclePool, splitTiles } from '../../workers/pool';
import { DiagCard } from './DiagCard';
import type { DiffTileDiagnostics, OracleTileDiagnostics } from './types';

export interface OracleCanvasProps {
  sceneJson: string;
  width: number;
  height: number;
  mode: 'oracle' | 'diff' | 'frequency_shift';
  compareRtol?: number;
}

interface Summary {
  doneTiles: number;
  totalTiles: number;
  revisionId: string;
  maxNullDrift: number;
  sky: number;
  captured: number;
  trapped: number;
  disk: number;
  failures: number;
  maxDispPx: number;
  p95DispPx: number;
  classFlips: number;
}

function frequencyColor(g: number): [number, number, number] {
  if (!(g > 0) || !Number.isFinite(g)) return [18, 22, 32];
  // log2(g): <0 redshifted (crimson-amber), 0 neutral (slate-white), >0 blueshifted (cyan-blue)
  const t = Math.tanh(Math.log2(g) * 1.5);
  if (t < 0) {
    const u = -t;
    return [240, Math.round(235 - u * 165), Math.round(230 - u * 185)];
  }
  return [Math.round(235 - t * 195), Math.round(240 - t * 70), 248];
}

export function OracleCanvas({
  sceneJson,
  width,
  height,
  mode,
  compareRtol = 1e-6,
}: OracleCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [summary, setSummary] = useState<Summary>({
    doneTiles: 0,
    totalTiles: 0,
    revisionId: '',
    maxNullDrift: 0,
    sky: 0,
    captured: 0,
    trapped: 0,
    disk: 0,
    failures: 0,
    maxDispPx: 0,
    p95DispPx: 0,
    classFlips: 0,
  });
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.fillStyle = '#111827';
    ctx.fillRect(0, 0, width, height);

    const tiles = splitTiles(width, height, 48);
    const abort = new AbortController();
    const pool = getSharedOraclePool();
    setError(null);

    const acc: Summary = {
      doneTiles: 0,
      totalTiles: tiles.length,
      revisionId: '',
      maxNullDrift: 0,
      sky: 0,
      captured: 0,
      trapped: 0,
      disk: 0,
      failures: 0,
      maxDispPx: 0,
      p95DispPx: 0,
      classFlips: 0,
    };
    setSummary({ ...acc });

    const runTile = async (tile: (typeof tiles)[number]) => {
      if (mode === 'diff') {
        const res = await pool.renderDiffTile(sceneJson, tile, compareRtol, abort.signal);
        if (abort.signal.aborted) return;
        const img = ctx.createImageData(tile.width, tile.height);
        img.data.set(res.heatmapRgba);
        ctx.putImageData(img, tile.x, tile.y);
        const d: DiffTileDiagnostics = res.diagnostics;
        acc.doneTiles += 1;
        acc.revisionId = d.revision_id;
        acc.maxDispPx = Math.max(acc.maxDispPx, d.max_displacement_px);
        acc.p95DispPx = Math.max(acc.p95DispPx, d.p95_displacement_px);
        acc.classFlips += d.class_flips;
        acc.failures += d.failure_pixels;
        setSummary({ ...acc });
      } else {
        const res = await pool.renderOracleTile(sceneJson, tile, abort.signal);
        if (abort.signal.aborted) return;
        const img = ctx.createImageData(tile.width, tile.height);
        if (mode === 'frequency_shift') {
          for (let i = 0; i < res.frequencyRatios.length; i++) {
            const [r, g, b] = frequencyColor(res.frequencyRatios[i]);
            const o = i * 4;
            img.data[o] = r;
            img.data[o + 1] = g;
            img.data[o + 2] = b;
            img.data[o + 3] = 255;
          }
        } else {
          img.data.set(res.rgba);
        }
        ctx.putImageData(img, tile.x, tile.y);
        const d: OracleTileDiagnostics = res.diagnostics;
        acc.doneTiles += 1;
        acc.revisionId = d.revision_id;
        acc.maxNullDrift = Math.max(acc.maxNullDrift, d.max_null_drift);
        acc.sky += d.sky_count;
        acc.captured += d.captured_count;
        acc.trapped += d.trapped_count;
        acc.disk += d.disk_count ?? 0;
        acc.failures += d.failure_count;
        setSummary({ ...acc });
      }
    };

    Promise.all(tiles.map((t) => runTile(t))).catch((err) => {
      if (abort.signal.aborted) return;
      setError(err instanceof Error ? err.message : String(err));
    });

    return () => {
      abort.abort();
    };
  }, [sceneJson, width, height, mode, compareRtol]);

  const pct =
    summary.totalTiles > 0 ? Math.round((summary.doneTiles / summary.totalTiles) * 100) : 0;

  return (
    <DiagCard
      title={
        mode === 'diff'
          ? 'Diff Heatmap (f64 Oracle vs f32-tol)'
          : mode === 'frequency_shift'
            ? 'GR Frequency Shift Overlay (ν_cam / ν_sky)'
            : 'f64 CPU Oracle (WASM Web Workers)'
      }
      badge={pct < 100 ? `Tracing ${pct}%` : 'GR · f64 verified'}
    >
      {error && <div className="diag-error">{error}</div>}
      <div className="diag-canvas-wrap">
        <canvas
          ref={canvasRef}
          className="diag-pixel-canvas diag-oracle-canvas"
          style={{ aspectRatio: `${width} / ${height}` }}
        />
      </div>
      <div className="diag-stats">
        {mode === 'diff' ? (
          <>
            <span>
              Max disp: <code>{summary.maxDispPx.toFixed(3)} px</code> (acceptance ≤ 0.5 px)
            </span>
            <span>
              Class flips: <code>{summary.classFlips}</code> · Failures:{' '}
              <code>{summary.failures}</code>
            </span>
          </>
        ) : (
          <>
            <span>
              Sky: {summary.sky} · Captured: {summary.captured} · Trapped: {summary.trapped}
              {summary.disk > 0 && ` · Accretion disk: ${summary.disk}`}
            </span>
            <span>
              Max null drift: <code>{summary.maxNullDrift.toExponential(2)}</code> · Failures:{' '}
              <code>{summary.failures}</code>
            </span>
          </>
        )}
      </div>
    </DiagCard>
  );
}
