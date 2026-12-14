// Embeddable Geodesics & Timelike Test-Particles plot showing null rays with
// adaptive RK45 step dots and timelike particle streamlines colored by dτ/dt.

import type { GeodesicsPayload } from './types';

export interface GeodesicsPlotProps {
  data: GeodesicsPayload | null;
  mode: 'null' | 'particles' | 'both';
  showStepDots?: boolean;
  loading?: boolean;
  error?: string | null;
  size?: number;
}

export function GeodesicsPlot({
  data,
  mode,
  showStepDots = true,
  loading,
  error,
  size = 340,
}: GeodesicsPlotProps) {
  if (error) return <div className="diag-error">Geodesics error: {error}</div>;

  const extent = data ? data.half_extent * 1.6 : 15;
  const toSvg = (x: number, y: number): [number, number] => [
    ((x + extent) / (2 * extent)) * 100,
    ((extent - y) / (2 * extent)) * 100,
  ];

  const firstSet = data?.particle_sets[0] ?? null;

  return (
    <div className="diag-card">
      <div className="diag-header">
        <div>
          <strong>
            {mode === 'particles'
              ? 'Timelike Test Particles & Clocks'
              : mode === 'null'
                ? 'Null Geodesic Bundle (RK45 steps)'
                : 'Null Geodesics & Test Particles'}
          </strong>
          {data && <span className="diag-formula"> · {data.metric_kind}</span>}
        </div>
        <span className="diag-badge diag-badge-gr">GR · f64 RK45</span>
      </div>
      <div className="diag-canvas-wrap">
        <svg
          width={size}
          height={size}
          viewBox="0 0 100 100"
          className="diag-svg diag-svg-dark"
          role="img"
          aria-label="Geodesics and test particle trajectories"
        >
          {/* Coordinate crosshairs */}
          <line x1={0} y1={50} x2={100} y2={50} stroke="#334155" strokeWidth={0.25} />
          <line x1={50} y1={0} x2={50} y2={100} stroke="#334155" strokeWidth={0.25} />

          {/* Null rays */}
          {(mode === 'null' || mode === 'both') &&
            data?.null_rays.map((ray, idx) => {
              const pts = ray.samples
                .map((s) => {
                  const [sx, sy] = toSvg(s.x[1], s.x[2]);
                  return `${sx.toFixed(2)},${sy.toFixed(2)}`;
                })
                .join(' ');
              const stroke =
                ray.class === 'captured'
                  ? '#f97316'
                  : ray.class === 'trapped'
                    ? '#eab308'
                    : '#38bdf8';
              return (
                <g key={`null-${idx}`}>
                  <polyline
                    points={pts}
                    fill="none"
                    stroke={stroke}
                    strokeWidth={0.55}
                    opacity={0.9}
                  >
                    <title>
                      {`${ray.label}: ${ray.class}, steps=${ray.steps}, deflection=${((ray.deflection_rad * 180) / Math.PI).toFixed(2)}°, min_r=${ray.min_radius.toFixed(2)}`}
                    </title>
                  </polyline>
                  {showStepDots &&
                    ray.samples.filter((_, k) => k % 3 === 0).map((s, k) => {
                      const [sx, sy] = toSvg(s.x[1], s.x[2]);
                      return (
                        <circle
                          key={k}
                          cx={sx}
                          cy={sy}
                          r={0.42}
                          fill="#f8fafc"
                          opacity={0.7}
                        />
                      );
                    })}
                </g>
              );
            })}

          {/* Timelike test particles */}
          {(mode === 'particles' || mode === 'both') &&
            data?.particle_sets.flatMap((set, si) =>
              set.particles.map((p, pi) => {
                const pts = p.samples
                  .map((s) => {
                    const [sx, sy] = toSvg(s.x[1], s.x[2]);
                    return `${sx.toFixed(2)},${sy.toFixed(2)}`;
                  })
                  .join(' ');
                const stroke = p.class === 'captured' ? '#ef4444' : '#34d399';
                return (
                  <g key={`part-${si}-${pi}`}>
                    <polyline
                      points={pts}
                      fill="none"
                      stroke={stroke}
                      strokeWidth={0.65}
                      strokeDasharray={mode === 'both' ? '1.6,0.8' : undefined}
                      opacity={0.92}
                    >
                      <title>
                        {`particle #${pi + 1} (${set.medium}): ${p.class}, Δτ/Δt=${p.mean_clock_rate.toFixed(4)}, deflection=${((p.deflection_rad * 180) / Math.PI).toFixed(2)}°`}
                      </title>
                    </polyline>
                  </g>
                );
              }),
            )}
        </svg>
        {loading && <div className="diag-overlay-status">Tracing geodesics…</div>}
      </div>
      {data && (
        <div className="diag-stats">
          <span>
            Null rays: {data.null_rays.length} (captured:{' '}
            {data.null_rays.filter((r) => r.class === 'captured').length}, max drift:{' '}
            {Math.max(0, ...data.null_rays.map((r) => r.max_null_drift)).toExponential(1)})
          </span>
          {firstSet && (
            <span>
              Particles ({firstSet.medium}): {firstSet.particles.length} · mean dτ/dt ={' '}
              {firstSet.mean_clock_rate.toFixed(4)} · max defl ={' '}
              {((firstSet.max_deflection_rad * 180) / Math.PI).toFixed(2)}° · compression ={' '}
              {firstSet.compression_ratio.toFixed(2)}×
            </span>
          )}
        </div>
      )}
    </div>
  );
}
