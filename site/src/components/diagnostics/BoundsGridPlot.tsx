// Embeddable 2D coarse BoundsGrid ("Tree cells") widget showing empty flat-skip
// cells, active curved cells shaded by step_cap / Christoffel bound, and
// invalid / horizon cells.

import type { BoundsSliceOverlay } from './types';

export interface BoundsGridPlotProps {
  data: BoundsSliceOverlay | null;
  loading?: boolean;
  error?: string | null;
  size?: number;
}

export function BoundsGridPlot({ data, loading, error, size = 320 }: BoundsGridPlotProps) {
  if (error) return <div className="diag-error">Bounds grid error: {error}</div>;

  const n = data ? data.dims[0] : 8;
  const maxGrad = data
    ? data.cells.reduce((m, c) => (c.status === 'curved_valid' ? Math.max(m, c.max_grad) : m), 1e-6)
    : 1;

  return (
    <div className="diag-card">
      <div className="diag-header">
        <div>
          <strong>Coarse Bounds Structure</strong>
          <span className="diag-formula"> · flat-cell skip &amp; Lorentzian certification</span>
        </div>
        <span className="diag-badge diag-badge-gr">GR · BoundsGrid</span>
      </div>
      <div className="diag-canvas-wrap">
        <svg
          width={size}
          height={size}
          viewBox={`0 0 ${n} ${n}`}
          className="diag-svg"
          role="img"
          aria-label="Coarse bounds grid cell classification"
        >
          {data?.cells.map((cell) => {
            let fill = '#eef4f8';
            if (cell.status === 'invalid_or_horizon') {
              fill = '#22283d';
            } else if (cell.status === 'curved_valid') {
              const t = Math.min(1, Math.log10(1 + (cell.max_grad / maxGrad) * 20) / Math.log10(21));
              const r = Math.round(230 - t * 195);
              const g = Math.round(240 - t * 95);
              const b = Math.round(248 - t * 40);
              fill = `rgb(${r},${g},${b})`;
            }
            const cellId = `${cell.ix}-${cell.iy}`;
            return (
              <rect
                key={cellId}
                x={cell.ix}
                y={cell.iy}
                width={1}
                height={1}
                fill={fill}
                stroke="#cbd5e1"
                strokeWidth={0.04}
              >
                <title>
                  {`cell (${cell.ix},${cell.iy}): ${cell.status}, max|Γ|=${cell.max_grad.toExponential(2)}, step_cap=${cell.step_cap.toExponential(2)}`}
                </title>
              </rect>
            );
          })}
        </svg>
        {loading && <div className="diag-overlay-status">Building bounds…</div>}
      </div>
      {data && (
        <div className="diag-stats">
          <span>
            3D cells: {data.total_cells_3d} ({(data.gpu_bytes / 1024).toFixed(1)} KiB GPU)
          </span>
          <span>
            Flat skip: {(data.empty_fraction_3d * 100).toFixed(1)}% · Invalid/Horizon:{' '}
            {(data.invalid_fraction_3d * 100).toFixed(1)}%
          </span>
          <span className="diag-legend">
            <i style={{ background: '#eef4f8' }} /> Empty flat
            <i style={{ background: '#4b9ec9' }} /> Active curved
            <i style={{ background: '#22283d' }} /> Horizon / Invalid
          </span>
        </div>
      )}
    </div>
  );
}
