// "What this metric costs" — Quantum-plausibility Mode A ("unknown classical
// source") diagnostics panel, marked informational per docs/designs/warp-sim.md.

import type { ModeAReport } from './types';

export interface CostPanelProps {
  report: ModeAReport | null;
  loading?: boolean;
  error?: string | null;
}

function fmtSci(v: number | null | undefined, digits = 2): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  if (v === 0) return '0';
  if (Math.abs(v) >= 0.01 && Math.abs(v) < 1e4) return v.toFixed(digits);
  return v.toExponential(digits);
}

export function CostPanel({ report, loading, error }: CostPanelProps) {
  if (error) return <div className="diag-error">Mode A diagnostics error: {error}</div>;

  const eb = report?.exotic_budget;

  return (
    <section className="cost-panel" aria-label="What this metric costs">
      <div className="diag-header">
        <div>
          <strong>What this metric costs</strong>
          <span className="diag-formula"> · Mode A (unknown classical source)</span>
        </div>
        <span className="diag-badge diag-badge-info">Informational</span>
      </div>
      {loading && <p className="cost-loading">Evaluating Tier-2 curvature &amp; Mode A…</p>}
      {report && eb && (
        <div className="cost-body">
          <div className="cost-ec-row">
            {(
              [
                ['WEC', eb.wec_violating_cells === 0],
                ['NEC', eb.nec_violating_cells === 0],
                ['SEC', eb.sec_violating_cells === 0],
                ['DEC', eb.dec_violating_cells === 0],
                ['Causal flux', eb.spacelike_flux_cells === 0],
              ] as [string, boolean][]
            ).map(([label, ok]) => (
              <span
                key={label}
                className={`ec-pill ${ok ? 'ec-ok' : 'ec-fail'}`}
                title={`${label}: ${ok ? 'satisfied on sampled slice' : 'violated on sampled slice'}`}
              >
                {label}: {ok ? 'OK' : 'Violated'}
              </span>
            ))}
          </div>

          <dl className="cost-grid">
            <dt>Min Eulerian ρ_E</dt>
            <dd>
              <code>{fmtSci(eb.min_eulerian_density_geom)} L⁻²</code>
            </dd>
            <dt>Min observer WEC</dt>
            <dd>
              <code>{fmtSci(eb.min_wec_margin_geom)} L⁻²</code>
            </dd>
            <dt>Total negative mass</dt>
            <dd>
              <code>{fmtSci(eb.negative_mass_kg)} kg</code> (
              {fmtSci(eb.negative_solar_masses)} M☉)
            </dd>
            <dt>ADM boundary mass</dt>
            <dd>
              <code>{fmtSci(report.adm_identities.adm_energy_geom, 3)}</code> (geom)
            </dd>
            <dt>Peak tidal gradient</dt>
            <dd>
              <code>{fmtSci(report.tidal.max_tidal_s2)} s⁻²</code> (
              {fmtSci(report.tidal.max_tidal_g_per_m)} g/m)
            </dd>
            <dt>Horizon / flow ratio</dt>
            <dd>
              max |β|/α = <code>{fmtSci(report.horizon.max_shift_over_lapse, 3)}</code>
              {report.horizon.horizon_present && report.horizon.hawking_temperature_k !== null
                ? ` · T_H ≈ ${fmtSci(report.horizon.hawking_temperature_k)} K`
                : report.horizon.horizon_present
                  ? ' · horizon / ergoregion'
                  : ' · subluminal'}
            </dd>
            <dt>Reliability gauge</dt>
            <dd>
              <code>
                {typeof report.reliability.status === 'string'
                  ? report.reliability.status
                  : 'No prediction'}
              </code>{' '}
              (R_curv ≈ {fmtSci(report.reliability.min_curvature_radius_planck)} ℓ_P)
            </dd>
            <dt>Casimir gap (10 nm)</dt>
            <dd>
              <code>{fmtSci(report.source_gap.ratio_to_casimir)}×</code> Casimir density
            </dd>
          </dl>

          {report.chronology.ctc_capable_by_composition && (
            <p className="cost-warn">
              Chronology note: superluminal flow (|β|/α &gt; 1) is CTC-capable under two-bubble
              composition (Everett 1996; Shoshany &amp; Snodgrass 2023).
            </p>
          )}
        </div>
      )}
    </section>
  );
}
