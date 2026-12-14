// Embeddable 2D pure-GR scalar slice widget (curvature, WEC, tidal gradient,
// clock rate, horizon temperature). Used in both the Editor and Explainer 2.

import { useEffect, useRef } from 'react';

import type { SliceOverlay } from './types';

function colorSigned(v: number, scale: number): [number, number, number] {
  const s = Math.max(scale, 1e-12);
  const t = Math.tanh(v / s); // (-1, 1)
  if (t < 0) {
    // Negative (e.g. negative energy density / WEC violation): crimson-violet
    const u = -t;
    return [
      Math.round(244 - u * 48),
      Math.round(245 - u * 212),
      Math.round(248 - u * 155),
    ];
  }
  // Positive: teal-cobalt
  return [
    Math.round(244 - t * 224),
    Math.round(245 - t * 115),
    Math.round(248 - t * 50),
  ];
}

function colorUnsignedLog(v: number, scale: number): [number, number, number] {
  const s = Math.max(scale, 1e-12);
  const t = Math.min(1, Math.log10(1 + Math.max(0, v) / (s * 0.05)) / Math.log10(21));
  // Viridis-inspired light-safe ramp: pale cream -> teal -> deep indigo
  const r = Math.round(248 - t * 218 + Math.sin(t * Math.PI) * 18);
  const g = Math.round(246 - t * 190 + Math.sin(t * Math.PI) * 32);
  const b = Math.round(238 - t * 105 + Math.sin(t * Math.PI) * 28);
  return [Math.max(0, Math.min(255, r)), Math.max(0, Math.min(255, g)), Math.max(0, Math.min(255, b))];
}

function colorClock(v: number): [number, number, number] {
  // 0 (ergosphere/horizon) -> dark indigo, 1 (flat) -> pale blue, >1 -> warm amber
  if (v <= 0) return [24, 28, 52];
  if (v <= 1) {
    return [
      Math.round(35 + v * 205),
      Math.round(55 + v * 190),
      Math.round(115 + v * 133),
    ];
  }
  const u = Math.min(1, (v - 1) / 1.0);
  return [240, Math.round(230 - u * 110), Math.round(220 - u * 175)];
}

export interface SliceCanvasProps {
  data: SliceOverlay | null;
  loading?: boolean;
  error?: string | null;
  displaySize?: number;
}

export function SliceCanvas({ data, loading, error, displaySize = 320 }: SliceCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !data) return;
    canvas.width = data.width;
    canvas.height = data.height;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const img = ctx.createImageData(data.width, data.height);
    const signed =
      data.field === 'eulerian_energy_density' ||
      data.field === 'wec_min_margin' ||
      data.field === 'ricci_scalar';
    const clock = data.field === 'clock_rate' || data.field === 'lapse';
    const scale = Math.max(data.abs_p95, Math.abs(data.max), Math.abs(data.min), 1e-12);

    for (let i = 0; i < data.values.length; i++) {
      const o = i * 4;
      if (!data.valid[i]) {
        img.data[o] = 18;
        img.data[o + 1] = 22;
        img.data[o + 2] = 32;
        img.data[o + 3] = 255;
        continue;
      }
      const v = data.values[i];
      const [r, g, b] = clock
        ? colorClock(v)
        : signed
          ? colorSigned(v, scale)
          : colorUnsignedLog(Math.abs(v), scale);
      img.data[o] = r;
      img.data[o + 1] = g;
      img.data[o + 2] = b;
      img.data[o + 3] = 255;
    }
    ctx.putImageData(img, 0, 0);
  }, [data]);

  if (error) {
    return <div className="diag-error">Slice error: {error}</div>;
  }

  return (
    <div className="diag-card">
      <div className="diag-header">
        <div>
          <strong>{data ? data.title : 'Curvature slice'}</strong>
          {data && <span className="diag-formula"> · {data.formula}</span>}
        </div>
        <span className="diag-badge diag-badge-gr">GR · Tier-2 AD</span>
      </div>
      <div className="diag-canvas-wrap">
        <canvas
          ref={canvasRef}
          className="diag-pixel-canvas"
          style={{ width: displaySize, height: displaySize }}
        />
        {loading && <div className="diag-overlay-status">Computing slice…</div>}
      </div>
      {data && (
        <div className="diag-stats">
          <span>
            Plane: <code>{data.plane}</code> ={' '}
            {Number.isFinite(data.offset) ? data.offset.toFixed(1) : '—'}, ±
            {Number.isFinite(data.half_extent) ? data.half_extent.toFixed(1) : '—'}
          </span>
          <span>
            Range: [{Number.isFinite(data.min) ? data.min.toExponential(2) : '—'},{' '}
            {Number.isFinite(data.max) ? data.max.toExponential(2) : '—'}] {data.units}
          </span>
          <span>
            p95 |v|: {Number.isFinite(data.abs_p95) ? data.abs_p95.toExponential(2) : '—'} · Neg
            area:{' '}
            {Number.isFinite(data.negative_fraction)
              ? (data.negative_fraction * 100).toFixed(1)
              : '0.0'}
            %
          </span>
        </div>
      )}
    </div>
  );
}
