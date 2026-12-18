// Explainer Page 2 ("How the engine works"): an interactive technical paper
// documenting the Milestone 2 Spine — symbolic metric compiler, Kerr gate,
// Tier-2 curvature & Mode A plausibility diagnostics, coarse bounds, the
// quasi-static cubic B-spline sampled backend + direct-vs-sampled benchmark,
// counterexamples avoided, and linked scientific references.

import { StrictMode, useEffect, useMemo, useRef, useState } from 'react';

import { BoundsGridPlot } from './components/diagnostics/BoundsGridPlot';
import { CostPanel } from './components/diagnostics/CostPanel';
import { useBrowserValue } from './hydration';
import { mount } from './mount';
import './components/diagnostics/diagnostics.css';
import { GeodesicsPlot } from './components/diagnostics/GeodesicsPlot';
import { SliceCanvas } from './components/diagnostics/SliceCanvas';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { Dial } from './components/widgets';
import type {
  BoundsSliceOverlay,
  GeodesicsPayload,
  GrOverlayField,
  ModeAReport,
  SliceOverlay,
} from './components/diagnostics/types';
import { EDITOR_PRESETS, serializeEditorScene } from './editorPresets';
import { loadWasm } from './live/engine';
import './page.css';
import './engine.css';
import { getSharedOraclePool } from './workers/pool';

/** What the curvature figure's slice can show. */
const SLICE_FIELDS: readonly { id: GrOverlayField; label: string }[] = [
  { id: 'wec_min_margin', label: 'Observer-sampled WEC margin' },
  { id: 'eulerian_energy_density', label: 'Eulerian energy density ρ_E' },
  { id: 'kretschmann', label: 'Kretschmann K' },
  { id: 'tidal_max_eigenvalue', label: 'Peak tidal gradient' },
  { id: 'clock_rate', label: 'Static clock rate dτ/dt' },
  { id: 'horizon_temperature', label: 'Horizon temperature proxy' },
];

// Measured 4-resolution convergence data from `crates/diff/tests/sampled_proof.rs`
// (`static_reconstruction_proof_on_first_shift_lobe`, cubic B-spline 7³ bricks).
const SAMPLED_PROOF_POINTS = [
  { bricks: '4³', h: 4.0, angle: 1.879e-1, time: 5.567e-3, freq: 2.607e-2, drift: 2.79e-10 },
  { bricks: '8³', h: 2.0, angle: 6.902e-2, time: 2.116e-3, freq: 5.123e-3, drift: 2.16e-10 },
  { bricks: '16³', h: 1.0, angle: 9.185e-3, time: 2.818e-4, freq: 4.537e-4, drift: 2.83e-10 },
  { bricks: '32³', h: 0.5, angle: 7.77e-4, time: 2.383e-5, freq: 3.809e-5, drift: 1.83e-10 },
];

function SampledConvergenceChart() {
  // Log-log plot: x = log2(h) from 0.5 (-1) to 4.0 (+2); y = log10(err) from -5 to 0.
  const mapX = (h: number) => 55 + ((Math.log2(h) + 1) / 3) * 280;
  const mapY = (err: number) => 20 + ((-Math.log10(Math.max(err, 1e-6))) / 5) * 160;

  const lineOf = (key: 'angle' | 'time' | 'freq') =>
    SAMPLED_PROOF_POINTS.map((p) => `${mapX(p.h).toFixed(1)},${mapY(p[key]).toFixed(1)}`).join(' ');

  // Reference O(h⁴) slope anchored at (h=1.0, err=9e-3)
  const refPts = [
    [0.5, 9e-3 * Math.pow(0.5, 4)],
    [1.0, 9e-3],
    [2.0, 9e-3 * Math.pow(2.0, 4)],
  ]
    .map(([h, e]) => `${mapX(h).toFixed(1)},${mapY(e).toFixed(1)}`)
    .join(' ');

  return (
    <div className="diag-card">
      <div className="diag-header">
        <div>
          <strong>Static Reconstruction Proof: Cubic B-Spline Convergence</strong>
          <span className="diag-formula"> · observed order 3.56 (angle, time, frequency)</span>
        </div>
        <span className="diag-badge diag-badge-gr">crates/diff/tests/sampled_proof.rs</span>
      </div>
      <svg
        viewBox="0 0 380 215"
        width="100%"
        style={{ maxWidth: 560, display: 'block', margin: '0 auto', background: '#fff' }}
        role="img"
        aria-label="Log-log convergence chart of cubic B-spline sampled backend versus direct evaluation"
      >
        {/* Grid lines */}
        {[0, -1, -2, -3, -4, -5].map((exp) => {
          const y = 20 + ((-exp) / 5) * 160;
          return (
            <g key={exp}>
              <line x1={50} y1={y} x2={345} y2={y} stroke="#e2e8f0" strokeWidth={1} />
              <text x={45} y={y + 3} fontSize={9} textAnchor="end" fill="#64748b">
                10^{exp}
              </text>
            </g>
          );
        })}
        {[0.5, 1.0, 2.0, 4.0].map((h) => {
          const x = mapX(h);
          return (
            <g key={h}>
              <line x1={x} y1={20} x2={x} y2={180} stroke="#e2e8f0" strokeWidth={1} />
              <text x={x} y={196} fontSize={9} textAnchor="middle" fill="#64748b">
                h = {h}
              </text>
            </g>
          );
        })}
        <polyline points={refPts} fill="none" stroke="#94a3b8" strokeDasharray="4,3" strokeWidth={1.2} />
        <polyline points={lineOf('angle')} fill="none" stroke="#0284c7" strokeWidth={2} />
        <polyline points={lineOf('time')} fill="none" stroke="#059669" strokeWidth={2} />
        <polyline points={lineOf('freq')} fill="none" stroke="#d97706" strokeWidth={2} />
        {SAMPLED_PROOF_POINTS.map((p) => (
          <g key={p.bricks}>
            <circle cx={mapX(p.h)} cy={mapY(p.angle)} r={3} fill="#0284c7" />
            <circle cx={mapX(p.h)} cy={mapY(p.time)} r={3} fill="#059669" />
            <circle cx={mapX(p.h)} cy={mapY(p.freq)} r={3} fill="#d97706" />
          </g>
        ))}
        <text x={200} y={210} fontSize={10} textAnchor="middle" fill="#334155">
          Cell spacing h (shift lobe R = 6, wall = 2, domain [-32, 32]³)
        </text>
      </svg>
      <div className="diag-stats">
        <span className="diag-legend">
          <i style={{ background: '#0284c7' }} /> Deflection angle (rad)
          <i style={{ background: '#059669' }} /> Relative travel time
          <i style={{ background: '#d97706' }} /> Relative frequency shift
          <i style={{ background: '#94a3b8' }} /> O(h⁴) slope reference
        </span>
      </div>
    </div>
  );
}

function EnginePage() {
  const [wasmMod, setWasmMod] = useState<typeof import('./wasm/warp_sim.js') | null>(null);
  const kerrMountedRef = useRef(false);
  const lobeMountedRef = useRef(false);
  const lobeSliceMountedRef = useRef(false);

  // Interactive Figure 1: Kerr spin slider -> live geodesic bundle
  // The controls in the prerendered HTML take input only once React has
  // taken over the page: a move before that would be lost.
  const live = useBrowserValue(() => true, false);
  const [kerrSpin, setKerrSpin] = useState(0.9);
  const [kerrGeo, setKerrGeo] = useState<GeodesicsPayload | null>(null);
  const [kerrRev, setKerrRev] = useState('');

  // Interactive Figure 2: Sculpted shift + lapse lobe -> live curvature slice + Mode A cost + Bounds
  const [lobeStrength, setLobeStrength] = useState(0.5);
  const [lobeClock, setLobeClock] = useState(0.7);
  const [lobeField, setLobeField] = useState<GrOverlayField>('wec_min_margin');
  const [lobeSlice, setLobeSlice] = useState<SliceOverlay | null>(null);
  const [lobeCost, setLobeCost] = useState<ModeAReport | null>(null);
  const [lobeBounds, setLobeBounds] = useState<BoundsSliceOverlay | null>(null);
  const [lobeRev, setLobeRev] = useState('');

  useEffect(() => {
    let cancelled = false;
    loadWasm()
      .then((mod) => {
        if (!cancelled) setWasmMod(mod);
      })
      .catch(() => {
        if (!cancelled) setWasmMod(null);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const kerrJson = useMemo(() => {
    const preset = EDITOR_PRESETS.find((p) => p.id === 'kerr') ?? EDITOR_PRESETS[0];
    const base = structuredClone(preset.scene);
    if (base.entities[0].kind === 'black_hole') {
      base.entities[0].spin = kerrSpin;
    }
    return serializeEditorScene(base);
  }, [kerrSpin]);

  const lobeJson = useMemo(() => {
    const preset = EDITOR_PRESETS.find((p) => p.id === 'composed-lobes') ?? EDITOR_PRESETS[0];
    const base = structuredClone(preset.scene);
    for (const e of base.entities) {
      if (e.kind === 'shift_lobe') e.strength = lobeStrength;
      if (e.kind === 'lapse_lobe') e.clock_rate = lobeClock;
    }
    return serializeEditorScene(base);
  }, [lobeStrength, lobeClock]);

  useEffect(() => {
    if (!wasmMod) return;
    try {
      setKerrRev(wasmMod.scene_revision_id(kerrJson));
    } catch {
      setKerrRev('');
    }
    try {
      setLobeRev(wasmMod.scene_revision_id(lobeJson));
    } catch {
      setLobeRev('');
    }
  }, [wasmMod, kerrJson, lobeJson]);

  useEffect(() => {
    if (typeof Worker === 'undefined') return;
    const abort = new AbortController();
    const delayMs = kerrMountedRef.current ? 150 : 0;
    kerrMountedRef.current = true;
    const run = () => {
      if (abort.signal.aborted) return;
      getSharedOraclePool()
        .computeGeodesics(kerrJson, 10, 15, 0, abort.signal)
        .then((g) => {
          if (!abort.signal.aborted) setKerrGeo(g);
        })
        .catch(() => {});
    };
    const timer = delayMs > 0 ? window.setTimeout(run, delayMs) : null;
    if (delayMs === 0) run();
    return () => {
      if (timer !== null) window.clearTimeout(timer);
      abort.abort();
    };
  }, [kerrJson]);

  useEffect(() => {
    if (typeof Worker === 'undefined') return;
    const abort = new AbortController();
    const delayMs = lobeMountedRef.current ? 150 : 0;
    lobeMountedRef.current = true;
    const run = () => {
      if (abort.signal.aborted) return;
      const pool = getSharedOraclePool();
      Promise.all([
        pool.computeCostDiagnostics(lobeJson, 14, 9, abort.signal),
        pool.computeBoundsSlice(lobeJson, 'xy', 0, 24, 12, abort.signal),
      ])
        .then(([cost, bounds]) => {
          if (abort.signal.aborted) return;
          setLobeCost(cost);
          setLobeBounds(bounds);
        })
        .catch(() => {});
    };
    const timer = delayMs > 0 ? window.setTimeout(run, delayMs) : null;
    if (delayMs === 0) run();
    return () => {
      if (timer !== null) window.clearTimeout(timer);
      abort.abort();
    };
  }, [lobeJson]);

  useEffect(() => {
    if (typeof Worker === 'undefined') return;
    const abort = new AbortController();
    const delayMs = lobeSliceMountedRef.current ? 150 : 0;
    lobeSliceMountedRef.current = true;
    const run = () => {
      if (abort.signal.aborted) return;
      getSharedOraclePool()
        .computeCurvatureSlice(lobeJson, lobeField, 'xy', 0, 14, 48, abort.signal)
        .then((slice) => {
          if (!abort.signal.aborted) setLobeSlice(slice);
        })
        .catch(() => {});
    };
    const timer = delayMs > 0 ? window.setTimeout(run, delayMs) : null;
    if (delayMs === 0) run();
    return () => {
      if (timer !== null) window.clearTimeout(timer);
      abort.abort();
    };
  }, [lobeJson, lobeField]);

  return (
    <main className="engine-page">
      <SiteNav current="engine" />

      <h1>How the engine works</h1>
      <p>
        <code>warp-sim</code> is a General Relativity raytracer and spacetime diagnostic workbench
        built around a strict rule: every image, curvature readout, and energy-condition verdict
        must be reproducible from one scene file and verified against independent analytical and
        symbolic referees. This interactive paper documents the Milestone 2 engine spine—from
        symbolic metric compilation to Tier-2 curvature, coarse bounds, and the sampled-brick
        reconstruction proof.
      </p>

      <h2>1. Methods: two-tier provider contract &amp; single-source metric compiler</h2>
      <p>
        Every spacetime backend implements a two-tier contract in <code>crates/metric</code>.
        <strong> Tier 1</strong> (<code>MetricProvider</code>) sits on the raytracer hot path and
        supplies <code>g_μν</code>, <code>g^μν</code>, and the direct geodesic acceleration{' '}
        <code>a^μ = −Γ^μ_αβ k^α k^β</code> without ever materialising the 40-component Christoffel
        symbol array. <strong>Tier 2</strong> (<code>MetricDerivatives</code>) runs off the hot
        path and supplies exact first and second coordinate derivatives (<code>∂g</code> and{' '}
        <code>∂²g</code>) for the full Riemann, Ricci, Weyl, Einstein, stress-energy, and electric
        tidal tensors.
      </p>
      <p>
        Rather than hand-maintaining separate Rust f64 and WGSL f32 formulas (and risking silent
        sign or index drift between the CPU oracle and the GPU), <code>crates/metric-compiler</code>{' '}
        compiles each metric once from a single symbolic expression tree with forward-mode
        automatic differentiation, common-subexpression elimination, and a{' '}
        <code>let_implicit</code> node for implicit coordinate functions such as the Kerr-Schild
        radius <code>r(x, y, z)</code>. The compiler emits both f64 Rust and f32 WGSL at build
        time; every emitted metric is checked against the SymPy referee to a relative tolerance of{' '}
        <code>10⁻¹⁰</code>.
      </p>
      <p>
        Geodesics—both backward null camera rays (<code>g(k, k) = 0</code>) in outgoing
        Kerr-Schild coordinates and forward timelike test particles (<code>g(u, u) = −1</code>) in
        ingoing Kerr-Schild coordinates—are integrated with a non-affine Dormand-Prince RK45 solver
        parametrised by coordinate time <code>t</code> (<code>dλ/dt = 1/k^t</code>), preventing the
        affine-parameter stall observed at superluminal warp-bubble walls (Müller &amp; Weiskopf
        2010).
      </p>

      <h2>2. Compiled Kerr gate &amp; adaptive geodesics</h2>
      <p>
        Before any sculpted warp entity was added to the engine, the compiler-emitted Kerr metric
        passed three independent gates: agreement with the closed-form Gralla-Lupsasca critical
        shadow curve (to <code>&lt; 2×10⁻³ M</code> across <code>a/M ∈ &#123;0.5, 0.9, 0.998&#125;</code>),
        agreement with Dexter &amp; Agol&apos;s analytic <code>geokerr</code> tables (to{' '}
        <code>&lt; 10⁻⁶</code>), and zero regression on the GPU-vs-oracle diff heatmap. Adjust the
        spin slider below to watch prograde frame dragging shift the shadow asymmetrically and
        cluster Dormand-Prince step dots along the photon ring:
      </p>

      <figure className="engine-figure ui">
        <GeodesicsPlot data={kerrGeo} mode="both" showStepDots size={360} />
        <div className="ui-lead engine-controls">
          <Dial
            label="Kerr spin a/M"
            value={kerrSpin}
            min={-0.98}
            max={0.98}
            step={0.02}
            text={kerrSpin.toFixed(2)}
            disabled={!live}
            onChange={setKerrSpin}
          />
        </div>
        <div className="engine-repro">
          <span>
            Scene revision: <code>{kerrRev ? kerrRev.slice(0, 16) : 'computing…'}</code>
          </span>
          <a href="editor.html?preset=kerr">Open in Spacetime Editor →</a>
        </div>
      </figure>

      <h2>3. Tier-2 curvature, Mode A honesty &amp; coarse bounds</h2>
      <p>
        Every metric you sculpt in <code>warp-sim</code> is immediately evaluated by{' '}
        <code>crates/layers::curvature</code> and <code>plausibility</code> (Mode A: &ldquo;unknown
        classical source&rdquo;). Following Santiago, Schuster &amp; Visser (2021) and Warp Factory
        (2024), the engine never trusts Eulerian energy density <code>ρ_E = T_μν n^μ n^ν</code>{' '}
        alone: it samples 70 spatial directions and 6 boost speeds up to <code>v = 0.995c</code> to
        detect boosted-observer Weak, Null, Strong, and Dominant Energy Condition violations as
        well as spacelike energy flux. Alongside curvature, the coarse <code>BoundsGrid</code>{' '}
        certifies flat empty cells (crossed in a single stride) and bounds local Christoffel
        gradients before tracing begins.
      </p>

      <figure className="engine-figure ui">
        <div className="ui-lead engine-controls">
          <div className="ui-row">
            <span className="ui-title" id="engine-slice-field">
              GR slice
            </span>
            <div className="ui-seg" role="group" aria-labelledby="engine-slice-field">
              {SLICE_FIELDS.map((f) => (
                <button
                  key={f.id}
                  type="button"
                  aria-pressed={lobeField === f.id}
                  disabled={!live}
                  onClick={() => setLobeField(f.id)}
                >
                  {f.label}
                </button>
              ))}
            </div>
          </div>
        </div>
        <div className="engine-figure-grid">
          <SliceCanvas data={lobeSlice} displaySize={280} />
          <BoundsGridPlot data={lobeBounds} size={280} />
        </div>
        <div className="ui-lead engine-controls">
          <div className="ui-dials">
            <Dial
              label="Shift |β|"
              value={lobeStrength}
              min={0}
              max={1.2}
              step={0.05}
              text={`${lobeStrength.toFixed(2)}c`}
              disabled={!live}
              onChange={setLobeStrength}
            />
            <Dial
              label="Lapse α₀"
              value={lobeClock}
              min={0.2}
              max={1.5}
              step={0.05}
              text={lobeClock.toFixed(2)}
              disabled={!live}
              onChange={setLobeClock}
            />
          </div>
        </div>
        <div style={{ marginTop: '0.75rem' }}>
          <CostPanel report={lobeCost} />
        </div>
        <div className="engine-repro">
          <span>
            Scene revision: <code>{lobeRev ? lobeRev.slice(0, 16) : 'computing…'}</code>
          </span>
          <a href="editor.html?preset=composed-lobes">Open in Spacetime Editor →</a>
        </div>
      </figure>

      <h2>4. Quasi-static sampled backend &amp; direct-vs-sampled benchmark</h2>
      <p>
        For painted or numerical-relativity spacetimes that lack a closed-form expression,{' '}
        <code>crates/metric/src/sampled.rs</code> stores ADM fields in Morton-ordered{' '}
        <code>4³</code>-cell sparse bricks with a 1-cell ghost halo (<code>7³</code> cubic B-spline
        control points per brick). The local fourth-order quasi-interpolant{' '}
        <code>c_i = (−f_(i−1) + 8 f_i − f_(i+1)) / 6</code> guarantees global <code>C²</code>{' '}
        continuity across matching-level brick faces, exact convex-hull Lorentzian validity
        certification over every brick, and analytic metric-compatible Christoffel differentiation.
        Across brick faces, the integrator clips steps to the face, measures pre-projection null
        drift, re-projects <code>k^t</code> onto the light cone, and discards stale FSAL slopes.
      </p>

      <figure className="engine-figure ui">
        <SampledConvergenceChart />
      </figure>

      <p>
        Benchmarking the same sampled brick backend on Schwarzschild and Kerr (
        <code>a/M = 0.9</code>) confirms why analytic generators always evaluate directly while
        sampled bricks are reserved for painted or ingested fields: direct evaluation is{' '}
        <strong>30–50× faster</strong> at exact machine precision, while the sampled backend
        converges cleanly at <code>3.95</code>th order as brick resolution doubles:
      </p>

      <div className="engine-table-wrap">
        <table className="engine-table">
          <thead>
            <tr>
              <th>Spacetime</th>
              <th>Bricks (h)</th>
              <th>Active / Invalid</th>
              <th>GPU Storage</th>
              <th>Metric L∞ err</th>
              <th>Deflection err</th>
              <th>Direct vs Sampled</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>Schwarzschild</td>
              <td>8³ (1.50 M)</td>
              <td>504 / 8</td>
              <td>6.62 MiB</td>
              <td>2.23×10⁻⁵</td>
              <td>1.60×10⁻⁴ rad</td>
              <td>38 vs 1288 µs/ray (34×)</td>
            </tr>
            <tr>
              <td>Schwarzschild</td>
              <td>16³ (0.75 M)</td>
              <td>4088 / 8</td>
              <td>53.66 MiB</td>
              <td>1.52×10⁻⁶</td>
              <td>1.03×10⁻⁵ rad</td>
              <td>38 vs 1908 µs/ray (50×)</td>
            </tr>
            <tr>
              <td>Kerr (a = 0.9)</td>
              <td>8³ (1.50 M)</td>
              <td>504 / 8</td>
              <td>6.62 MiB</td>
              <td>2.10×10⁻⁵</td>
              <td>2.71×10⁻⁴ rad</td>
              <td>46 vs 1463 µs/ray (32×)</td>
            </tr>
            <tr>
              <td>Kerr (a = 0.9)</td>
              <td>16³ (0.75 M)</td>
              <td>4088 / 8</td>
              <td>53.66 MiB</td>
              <td>1.44×10⁻⁶</td>
              <td>1.76×10⁻⁵ rad</td>
              <td>46 vs 1957 µs/ray (43×)</td>
            </tr>
          </tbody>
        </table>
      </div>

      <h2>5. Counterexamples the design avoided</h2>
      <p>
        Before writing the sampled backend or curvature diagnostics, five failure modes were
        constructed as executable witnesses in <code>docs/reviews/tree-counterexamples.py</code>{' '}
        and eliminated by construction:
      </p>
      <div className="engine-counterexamples">
        <div className="engine-ce-card">
          <strong>1. Affine-parameter stall at warp-bubble rims:</strong> Affinely parametrised
          photons lose exponential precision at superluminal shift horizons. Integrating in
          coordinate time <code>t</code> with explicit horizon blueshift trapping keeps every ray
          bounded in step count.
        </div>
        <div className="engine-ce-card">
          <strong>2. Piecewise-linear (trilinear) metric interpolation:</strong> Trilinear metric
          tables have discontinuous first derivatives at every voxel face, injecting{' '}
          <code>O(h)</code> impulsive kicks into <code>Γ^μ_αβ</code> and blowing up null drift.
          Cubic B-spline bricks with 1-cell ghost halos stay <code>C²</code> across every face and
          keep face null drift below <code>10⁻⁹</code>.
        </div>
        <div className="engine-ce-card">
          <strong>3. Stale FSAL derivatives across brick faces:</strong> Carrying Dormand-Prince&apos;s
          first-same-as-last slope across a brick boundary leaks the old brick&apos;s polynomial
          branch into the next step. The integrator explicitly re-projects <code>k^t</code> and
          re-evaluates the RHS on the far side of every face crossing.
        </div>
        <div className="engine-ce-card">
          <strong>4. Eulerian positivity masking WEC violations:</strong> A pure-lapse flat slice
          has <code>ρ_E = 0</code> identically everywhere, and overlapping perpendicular shift
          bubbles can have <code>ρ_E &gt; 0</code> while still violating WEC for boosted observers.
          Mode A always evaluates observer-sampled WEC/NEC/SEC/DEC across 70 directions and 6
          boosts.
        </div>
        <div className="engine-ce-card">
          <strong>5. Silent truncation steps at sampled domain walls:</strong> Truncating a
          compactly supported field inside <code>2h</code> of the outer boundary creates a step
          jump against flat Minkowski exterior space. Enforcing a <code>≥ 2h</code> exterior flat
          collar eliminates outer-face discontinuities.
        </div>
      </div>

      <h2>6. Scientific references &amp; referees</h2>
      <ol className="engine-refs">
        <li>
          Alcubierre, M. (1994). <em>The warp drive: hyper-fast travel within general relativity</em>.
          Class. Quantum Grav. 11, L73.{' '}
          <a href="https://arxiv.org/abs/gr-qc/0009013">arXiv:gr-qc/0009013</a>
        </li>
        <li>
          Dexter, J. &amp; Agol, E. (2009). <em>A Fast New Public Code for Computing Photon Orbits in a Kerr Spacetime</em> (geokerr). ApJ 696, 1616.{' '}
          <a href="https://arxiv.org/abs/0903.0620">arXiv:0903.0620</a>
        </li>
        <li>
          Gralla, S. E. &amp; Lupsasca, A. (2020). <em>Lensing by Kerr Black Holes</em>. Phys. Rev. D 101, 044031.{' '}
          <a href="https://arxiv.org/abs/1910.12873">arXiv:1910.12873</a>
        </li>
        <li>
          Müller, T. &amp; Weiskopf, D. (2010). <em>Distortion of the visual field in an Alcubierre warp drive spacetime</em>. Am. J. Phys. 78, 204.{' '}
          <a href="https://doi.org/10.1119/1.3258282">doi:10.1119/1.3258282</a>
        </li>
        <li>
          Hawking, S. W. (1975). <em>Particle Creation by Black Holes</em>. Commun. Math. Phys. 43, 199.{' '}
          <a href="https://doi.org/10.1007/BF02345020">doi:10.1007/BF02345020</a>
        </li>
        <li>
          Finazzi, S., Liberati, S. &amp; Barceló, C. (2009). <em>Semiclassical instability of dynamical warp drives</em>. Phys. Rev. D 79, 124017.{' '}
          <a href="https://arxiv.org/abs/0904.0141">arXiv:0904.0141</a>
        </li>
        <li>
          McMonigal, B., Lewis, G. F. &amp; O&apos;Byrne, P. (2012). <em>The Alcubierre Warp Drive: On the Matter of Matter</em>. Phys. Rev. D 85, 064024.{' '}
          <a href="https://arxiv.org/abs/1202.5708">arXiv:1202.5708</a>
        </li>
        <li>
          Santiago, J., Schuster, S. &amp; Visser, M. (2021). <em>Generic warp drives violate the null energy condition</em>. Phys. Rev. D 105, 064038.{' '}
          <a href="https://arxiv.org/abs/2105.03079">arXiv:2105.03079</a>
        </li>
        <li>
          Bobrick, A. &amp; Martire, G. (2021). <em>Introducing physical warp drives</em>. Class. Quantum Grav. 38, 105009.{' '}
          <a href="https://arxiv.org/abs/2102.06824">arXiv:2102.06824</a>
        </li>
        <li>
          Helmerich, C., Fuchs, J., Bobrick, A., Sellers, L., Melcher, B. &amp; Martire, G. (2024).{' '}
          <em>Analyzing warp drive spacetimes with Warp Factory</em>. Class. Quantum Grav. 41, 095009.{' '}
          <a href="https://arxiv.org/abs/2404.03095">arXiv:2404.03095</a>
        </li>
        <li>
          Everett, A. E. (1996). <em>Warp drive and causality</em>. Phys. Rev. D 53, 7365.{' '}
          <a href="https://doi.org/10.1103/PhysRevD.53.7365">doi:10.1103/PhysRevD.53.7365</a>
        </li>
        <li>
          Shoshany, B. &amp; Snodgrass, M. (2023). <em>Warp drives and closed timelike curves</em>. Phys. Rev. D 108, 064019.{' '}
          <a href="https://arxiv.org/abs/2309.10072">arXiv:2309.10072</a>
        </li>
      </ol>
      <SiteFooter />
    </main>
  );
}

mount(
  'engine.html',
  <StrictMode>
    <EnginePage />
  </StrictMode>,
);
