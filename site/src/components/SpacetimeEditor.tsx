// React Editor Shell built on the showcase's live WebGPU `wasmEngine`
// component and the Milestone 2 WASM Web Worker oracle / diagnostics pool.
//
// Layout (`docs/designs/warp-sim.md`, Editor and explanation views):
// - Top: navigation + preset picker + validation badge
// - Left: Scene tree with the entity library, Selected entity sliders
// - Centre: View tabs (Camera, Oracle, Diff, Curvature, Tree cells, Geodesics,
//           Clocks) with single / 2-up layout; right under the viewport the
//           always-visible time scrubber + scene mode + revision ID
// - Right: Camera sliders, Revision & validation diagnostics + "What this
//          metric costs" (Mode A)

import { useEffect, useMemo, useRef, useState } from 'react';

import {
  EDITOR_PRESETS,
  type EditorEntity,
  type EditorPreset,
  type EditorScene,
  serializeEditorScene,
} from '../editorPresets';
import { type LiveHandle, loadWasm, wasmEngine } from '../live/engine';
import { getSharedOraclePool } from '../workers/pool';
import { BoundsGridPlot } from './diagnostics/BoundsGridPlot';
import { CostPanel } from './diagnostics/CostPanel';
import './diagnostics/diagnostics.css';
import { Dial, fillStyle } from './widgets';
import { GeodesicsPlot } from './diagnostics/GeodesicsPlot';
import { OracleCanvas } from './diagnostics/OracleCanvas';
import { SliceCanvas } from './diagnostics/SliceCanvas';
import { SiteFooter } from './SiteFooter';
import { SiteNav } from './SiteNav';
import type {
  BoundsSliceOverlay,
  GeodesicsPayload,
  GrOverlayField,
  ModeAReport,
  SliceOverlay,
  SlicePlane,
} from './diagnostics/types';

export type EditorTab =
  | 'camera'
  | 'oracle'
  | 'diff'
  | 'curvature'
  | 'tree_cells'
  | 'geodesics'
  | 'clocks';

const TAB_LABELS: { id: EditorTab; label: string }[] = [
  { id: 'camera', label: 'Camera' },
  { id: 'oracle', label: 'Oracle' },
  { id: 'diff', label: 'Diff' },
  { id: 'curvature', label: 'Curvature' },
  { id: 'tree_cells', label: 'Tree cells' },
  { id: 'geodesics', label: 'Geodesics' },
  { id: 'clocks', label: 'Clocks' },
];

const CURVATURE_FIELDS: { id: GrOverlayField; label: string }[] = [
  { id: 'wec_min_margin', label: 'WEC margin (observer-sampled)' },
  { id: 'eulerian_energy_density', label: 'Eulerian energy density ρ_E' },
  { id: 'kretschmann', label: 'Kretschmann K' },
  { id: 'weyl_scalar', label: 'Weyl C²' },
  { id: 'ricci_scalar', label: 'Ricci scalar R' },
  { id: 'tidal_max_eigenvalue', label: 'Peak tidal gradient' },
  { id: 'horizon_temperature', label: 'Horizon temperature proxy' },
  { id: 'lapse', label: 'ADM lapse α' },
  { id: 'shift_speed', label: 'Shift speed |β|' },
];

function Slider({
  label,
  value,
  min,
  max,
  step,
  unit = '',
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit?: string;
  onChange: (v: number) => void;
}) {
  const text = `${value.toFixed(step < 0.05 ? 3 : step < 0.5 ? 2 : 1)}${unit}`;
  return <Dial label={label} value={value} min={min} max={max} step={step} text={text} onChange={onChange} />;
}

function LiveCameraPanel({
  sceneJson,
  width,
  height,
  oracleSceneJson,
  oracleWidth,
  oracleHeight,
  paused = false,
}: {
  sceneJson: string;
  width: number;
  height: number;
  oracleSceneJson: string;
  oracleWidth: number;
  oracleHeight: number;
  paused?: boolean;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const handleRef = useRef<LiveHandle | null>(null);
  const startTokenRef = useRef<number>(0);
  const latestSceneRef = useRef<string>(sceneJson);
  const appliedSceneRef = useRef<string | null>(null);
  latestSceneRef.current = sceneJson;

  const [gpuAvailable] = useState(() => wasmEngine.available());
  const [liveReady, setLiveReady] = useState<boolean>(false);
  const [startUnlocked, setStartUnlocked] = useState<boolean>(() => !paused);
  const [status, setStatus] = useState<string>(
    gpuAvailable ? 'Starting WebGPU renderer…' : 'WebGPU unavailable — showing f64 WASM oracle',
  );
  const [fallbackOracle, setFallbackOracle] = useState(!gpuAvailable);

  if (!paused && !startUnlocked) {
    setStartUnlocked(true);
  }

  // Lifecycle effect: wait until a valid scene has been observed (`startUnlocked`),
  // then start WebGPU once per mount/fallback transition. Guarded by a monotonic
  // token so StrictMode remounts or rapid edits cannot wedge startup or corrupt state.
  useEffect(() => {
    if (!gpuAvailable || fallbackOracle || !startUnlocked) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const token = ++startTokenRef.current;
    const abort = new AbortController();
    const initialScene = latestSceneRef.current;

    wasmEngine
      .start(canvas, initialScene, abort.signal, { interactive: true })
      .then((handle) => {
        if (abort.signal.aborted || startTokenRef.current !== token) {
          try {
            handle.free();
          } catch {
            // Ignore trap errors freeing an aborted/superseded handle.
          }
          return;
        }
        handleRef.current = handle;
        appliedSceneRef.current = initialScene;
        setStatus(`f32 WebGPU live · ${handle.adapter.trim()}`);
        setLiveReady(true);
      })
      .catch((err) => {
        if (abort.signal.aborted || startTokenRef.current !== token) return;
        setStatus(`WebGPU fallback (${err instanceof Error ? err.message : String(err)})`);
        setFallbackOracle(true);
      });

    return () => {
      startTokenRef.current += 1;
      abort.abort();
      try {
        handleRef.current?.free();
      } catch {
        // Ignore WASM trap errors during unmount cleanup.
      }
      handleRef.current = null;
      appliedSceneRef.current = null;
      setLiveReady(false);
    };
  }, [gpuAvailable, fallbackOracle, startUnlocked]);

  // Scene update & animation loop effect: runs whenever the handle is ready
  // and unpaused, applying any scene changes made while startup was in flight.
  useEffect(() => {
    const handle = handleRef.current;
    if (!liveReady || paused || !handle) return;
    if (appliedSceneRef.current !== sceneJson) {
      try {
        handle.update(sceneJson);
        appliedSceneRef.current = sceneJson;
      } catch (err) {
        setStatus(`Scene rejected: ${err instanceof Error ? err.message : String(err)}`);
        return;
      }
    }

    let raf = 0;
    let cancelled = false;
    const tick = (now: number) => {
      if (cancelled) return;
      const h = handleRef.current;
      if (h) {
        try {
          const prog = h.frame(now);
          const adapter = h.adapter.trim();
          setStatus(
            h.done
              ? `f32 WebGPU live · ${adapter} · 100%`
              : h.previewing
                ? `f32 WebGPU preview · ${adapter}`
                : `f32 WebGPU tracing · ${Math.round(prog * 100)}%`,
          );
        } catch (err) {
          try {
            handleRef.current?.free();
          } catch {
            // Ignore secondary WASM trap errors while tearing down a crashed handle.
          }
          handleRef.current = null;
          appliedSceneRef.current = null;
          setLiveReady(false);
          setStatus(
            `WebGPU error (${err instanceof Error ? err.message : String(err)}); falling back to f64 WASM oracle`,
          );
          setFallbackOracle(true);
          return;
        }
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);

    return () => {
      cancelled = true;
      cancelAnimationFrame(raf);
    };
  }, [liveReady, paused, sceneJson]);

  if (fallbackOracle) {
    return (
      <div className="ed-live-canvas-box">
        {!paused && (
          <OracleCanvas
            sceneJson={oracleSceneJson}
            width={oracleWidth}
            height={oracleHeight}
            mode="oracle"
          />
        )}
        <p className="ed-status-note">{status}</p>
      </div>
    );
  }

  return (
    <div className="ed-live-canvas-box">
      <div className="diag-card">
        <div className="diag-header">
          <strong>Live WebGPU Camera</strong>
          <span className="diag-badge diag-badge-gr">GR · f32 WebGPU</span>
        </div>
        <canvas
          ref={canvasRef}
          width={width}
          height={height}
          className="ed-live-canvas"
          style={{ aspectRatio: `${width} / ${height}` }}
        />
        <p className="ed-status-note">{status}</p>
      </div>
    </div>
  );
}

export function SpacetimeEditor({ initialPresetKey = 'kerr' }: { initialPresetKey?: string }) {
  const initialPreset =
    EDITOR_PRESETS.find((p) => p.id === initialPresetKey) ?? EDITOR_PRESETS[0];

  const [preset, setPreset] = useState<EditorPreset>(initialPreset);
  const [scene, setScene] = useState<EditorScene>(() => structuredClone(initialPreset.scene));
  const [selectedIdx, setSelectedIdx] = useState<number>(0);
  const [tab, setTab] = useState<EditorTab>('camera');
  const [twoUp, setTwoUp] = useState<boolean>(false);
  const [secondaryTab, setSecondaryTab] = useState<EditorTab>('curvature');
  const [oracleOverlay, setOracleOverlay] = useState<'oracle' | 'frequency_shift'>('oracle');
  const [oracleScale, setOracleScale] = useState<number>(2);
  const [curvatureField, setCurvatureField] = useState<GrOverlayField>('wec_min_margin');
  const [slicePlane, setSlicePlane] = useState<SlicePlane>('xy');
  const [playing, setPlaying] = useState<boolean>(false);

  const [wasmMod, setWasmMod] = useState<typeof import('../wasm/warp_sim.js') | null>(null);
  const lastValidRevisionRef = useRef<string>('');
  const nextEntityCounterRef = useRef<number>(1);
  const diagMountedRef = useRef<boolean>(false);

  const [curvData, setCurvData] = useState<SliceOverlay | null>(null);
  const [clockData, setClockData] = useState<SliceOverlay | null>(null);
  const [boundsData, setBoundsData] = useState<BoundsSliceOverlay | null>(null);
  const [geoData, setGeoData] = useState<GeodesicsPayload | null>(null);
  const [costData, setCostData] = useState<ModeAReport | null>(null);
  const [diagLoading, setDiagLoading] = useState<boolean>(false);
  const [diagError, setDiagError] = useState<string | null>(null);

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

  const sceneJson = useMemo(() => serializeEditorScene(scene), [scene]);

  // Live WebGPU camera renders at 4× the CPU oracle resolution (e.g. 960×576)
  // so the interactive viewport stays razor sharp while WASM worker oracle/diff
  // tiles remain fast.
  const liveCameraWidth = Math.min(1280, Math.max(scene.camera.width * 4, 960));
  const liveCameraHeight = Math.round(
    (liveCameraWidth * scene.camera.height) / Math.max(1, scene.camera.width),
  );
  const liveCameraSceneJson = useMemo(
    () =>
      serializeEditorScene({
        ...scene,
        camera: {
          ...scene.camera,
          width: liveCameraWidth,
          height: liveCameraHeight,
        },
      }),
    [scene, liveCameraWidth, liveCameraHeight],
  );

  // User-selectable f64 WASM Oracle / Diff resolution (default 2× = 480×288;
  // progressive 48×48 tiles across Web Workers up to 4× = 960×576).
  const oracleWidth = Math.min(1280, scene.camera.width * oracleScale);
  const oracleHeight = Math.round(
    (oracleWidth * scene.camera.height) / Math.max(1, scene.camera.width),
  );
  const oracleSceneJson = useMemo(
    () =>
      oracleScale === 1
        ? sceneJson
        : serializeEditorScene({
            ...scene,
            camera: {
              ...scene.camera,
              width: oracleWidth,
              height: oracleHeight,
            },
          }),
    [scene, sceneJson, oracleScale, oracleWidth, oracleHeight],
  );

  // Compute canonical Rust/WASM revision ID and validate synchronously on every edit.
  const { revisionId, validationError } = useMemo(() => {
    if (!wasmMod) {
      return { revisionId: lastValidRevisionRef.current, validationError: null as string | null };
    }
    try {
      const id = wasmMod.scene_revision_id(sceneJson);
      lastValidRevisionRef.current = id;
      return { revisionId: id, validationError: null as string | null };
    } catch (err) {
      return {
        revisionId: lastValidRevisionRef.current,
        validationError: err instanceof Error ? err.message : String(err),
      };
    }
  }, [wasmMod, sceneJson]);

  // Diagnostics (curvature, cost, bounds, geodesics) depend on the spacetime
  // entities, sky radius, and coordinate time — not camera pose, FOV,
  // resolution, or sky pattern. Freezing camera/sky fields avoids aborting and
  // respawning WASM workers when the user only steers the camera.
  const diagSceneJson = useMemo(
    () =>
      serializeEditorScene({
        ...scene,
        camera: {
          ...preset.scene.camera,
          time: scene.camera.time,
        },
        sky: {
          ...preset.scene.sky,
          r_sky: scene.sky.r_sky,
        },
      }),
    [scene.entities, scene.camera.time, scene.sky.r_sky, preset.scene.camera, preset.scene.sky],
  );

  // Time scrubber playback (quasi-static per-frame stepping).
  useEffect(() => {
    if (!playing) return;
    const timer = window.setInterval(() => {
      setScene((prev) => ({
        ...prev,
        camera: {
          ...prev.camera,
          time: Number((((prev.camera.time + 0.5) % 40) + 40) % 40),
        },
      }));
    }, 180);
    return () => window.clearInterval(timer);
  }, [playing]);

  // Refresh worker-backed diagnostics & active analytical views when the scene is valid.
  const activeViews = useMemo(
    () => (twoUp ? [tab, secondaryTab] : [tab]),
    [tab, secondaryTab, twoUp],
  );

  useEffect(() => {
    // Pause worker diagnostic recomputation during 180 ms playback ticks so
    // playback never triggers a worker termination/WASM-respawn storm; when
    // playback stops, this effect runs once for the final timestamp.
    if (validationError || playing || typeof Worker === 'undefined') return;
    const abort = new AbortController();
    const delayMs = diagMountedRef.current ? 150 : 0;
    diagMountedRef.current = true;

    const dispatch = () => {
      if (abort.signal.aborted) return;
      const pool = getSharedOraclePool();
      setDiagLoading(true);
      setDiagError(null);

      const tasks: Promise<void>[] = [];

      // Always keep the right-hand Mode A cost panel fresh.
      tasks.push(
        pool
          .computeCostDiagnostics(diagSceneJson, preset.halfExtent, 9, abort.signal)
          .then((rep) => {
            if (!abort.signal.aborted) setCostData(rep);
          }),
      );

      if (activeViews.includes('curvature')) {
        tasks.push(
          pool
            .computeCurvatureSlice(
              diagSceneJson,
              curvatureField,
              slicePlane,
              0,
              preset.halfExtent,
              56,
              abort.signal,
            )
            .then((s) => {
              if (!abort.signal.aborted) setCurvData(s);
            }),
        );
      }

      if (activeViews.includes('clocks')) {
        tasks.push(
          pool
            .computeCurvatureSlice(
              diagSceneJson,
              'clock_rate',
              slicePlane,
              0,
              preset.halfExtent,
              56,
              abort.signal,
            )
            .then((s) => {
              if (!abort.signal.aborted) setClockData(s);
            }),
        );
      }

      if (activeViews.includes('tree_cells')) {
        tasks.push(
          pool
            .computeBoundsSlice(diagSceneJson, slicePlane, 0, preset.halfExtent * 1.5, 12, abort.signal)
            .then((b) => {
              if (!abort.signal.aborted) setBoundsData(b);
            }),
        );
      }

      if (activeViews.includes('geodesics') || activeViews.includes('clocks')) {
        tasks.push(
          pool
            .computeGeodesics(diagSceneJson, preset.halfExtent, 13, 0, abort.signal)
            .then((g) => {
              if (!abort.signal.aborted) setGeoData(g);
            }),
        );
      }

      Promise.all(tasks)
        .catch((err) => {
          if (abort.signal.aborted) return;
          setDiagError(err instanceof Error ? err.message : String(err));
        })
        .finally(() => {
          if (!abort.signal.aborted) setDiagLoading(false);
        });
    };

    const timer = delayMs > 0 ? window.setTimeout(dispatch, delayMs) : null;
    if (delayMs === 0) dispatch();

    return () => {
      if (timer !== null) window.clearTimeout(timer);
      abort.abort();
      // The aborted requests skip their own reset above, and the next run
      // may return early (an invalid scene) without starting new ones.
      setDiagLoading(false);
    };
  }, [diagSceneJson, validationError, playing, activeViews, curvatureField, slicePlane, preset.halfExtent]);

  const selectPreset = (presetId: string) => {
    const found = EDITOR_PRESETS.find((p) => p.id === presetId);
    if (!found) return;
    setPreset(found);
    setScene(structuredClone(found.scene));
    setSelectedIdx(0);
  };

  const updateEntity = (index: number, patch: (e: EditorEntity) => EditorEntity) => {
    setScene((prev) => ({
      ...prev,
      entities: prev.entities.map((e, i) => (i === index ? patch(e) : e)),
    }));
  };

  const addEntity = (kind: EditorEntity['kind']) => {
    const existingIds = new Set(scene.entities.map((e) => e.id));
    let n = Math.max(nextEntityCounterRef.current, scene.entities.length + 1);
    while (existingIds.has(`${kind}-${n}`)) {
      n += 1;
    }
    nextEntityCounterRef.current = n + 1;
    const id = `${kind}-${n}`;
    let next: EditorEntity;
    if (kind === 'black_hole') {
      next = { kind: 'black_hole', id, mass: 1.0, spin: 0.5, position: [0, 0, 0] };
    } else if (kind === 'shift_lobe') {
      next = {
        kind: 'shift_lobe',
        id,
        centre: [0, 0, 0],
        radius: 6,
        wall: 2,
        strength: 0.4,
        aim: [0, 0, 1],
        shape: 'sphere',
      };
    } else if (kind === 'lapse_lobe') {
      next = {
        kind: 'lapse_lobe',
        id,
        centre: [0, 0, 0],
        radius: 6,
        wall: 2,
        clock_rate: 0.7,
        shape: 'sphere',
      };
    } else {
      next = {
        kind: 'test_particle_set',
        id,
        medium: 'air',
        origin: [0, -12, 0],
        span: [6, 0, 0],
        velocity: [0, 0.35, 0],
        count: 9,
        duration: 50,
      };
    }
    // Adding a black hole clears flat-slice lobes and vice versa so the scene
    // stays valid on the selected spacetime family.
    const filtered =
      kind === 'black_hole'
        ? scene.entities.filter((e) => e.kind === 'test_particle_set')
        : kind === 'shift_lobe' || kind === 'lapse_lobe'
          ? scene.entities.filter((e) => e.kind !== 'black_hole')
          : scene.entities;
    const entities = [...filtered, next];
    setScene((prev) => {
      const prevFiltered =
        kind === 'black_hole'
          ? prev.entities.filter((e) => e.kind === 'test_particle_set')
          : kind === 'shift_lobe' || kind === 'lapse_lobe'
            ? prev.entities.filter((e) => e.kind !== 'black_hole')
            : prev.entities;
      return { ...prev, entities: [...prevFiltered, next] };
    });
    setSelectedIdx(entities.length - 1);
  };

  const removeEntity = (index: number) => {
    const nextLen = Math.max(0, scene.entities.length - 1);
    setScene((prev) => ({
      ...prev,
      entities: prev.entities.filter((_, i) => i !== index),
    }));
    // Keep the same entity selected: removing one listed above it shifts it
    // up by one.
    setSelectedIdx((prevIdx) =>
      Math.max(0, Math.min(index < prevIdx ? prevIdx - 1 : prevIdx, nextLen - 1)),
    );
  };

  const selected = scene.entities[selectedIdx] ?? null;

  const renderView = (view: EditorTab) => {
    if (validationError && view !== 'camera') {
      return (
        <div className="diag-error">
          <strong>Scene validation error (Rust/WASM):</strong>
          <pre style={{ margin: '0.35rem 0 0', whiteSpace: 'pre-wrap' }}>{validationError}</pre>
        </div>
      );
    }
    switch (view) {
      case 'camera':
        return (
          <>
            {validationError && (
              <div className="diag-error" style={{ marginBottom: '0.5rem' }}>
                <strong>Scene validation error (Rust/WASM):</strong>
                <pre style={{ margin: '0.35rem 0 0', whiteSpace: 'pre-wrap' }}>
                  {validationError}
                </pre>
              </div>
            )}
            <LiveCameraPanel
              sceneJson={liveCameraSceneJson}
              width={liveCameraWidth}
              height={liveCameraHeight}
              oracleSceneJson={sceneJson}
              oracleWidth={scene.camera.width}
              oracleHeight={scene.camera.height}
              paused={Boolean(validationError)}
            />
          </>
        );
      case 'oracle':
        return (
          <div>
            <div className="ed-view-controls ui-row">
              <label className="ui-field">
                Output:{' '}
                <select
                  value={oracleOverlay}
                  onChange={(e) =>
                    setOracleOverlay(e.target.value as 'oracle' | 'frequency_shift')
                  }
                >
                  <option value="oracle">Numbered sky (f64 Oracle)</option>
                  <option value="frequency_shift">GR Frequency Shift (ν_cam / ν_sky)</option>
                </select>
              </label>
              <label className="ui-field">
                Resolution:{' '}
                <select
                  aria-label="Oracle resolution"
                  value={oracleScale}
                  onChange={(e) => setOracleScale(Number(e.target.value))}
                >
                  <option value={1}>
                    {scene.camera.width}×{scene.camera.height} (Fast)
                  </option>
                  <option value={2}>
                    {scene.camera.width * 2}×{scene.camera.height * 2} (Sharp)
                  </option>
                  <option value={3}>
                    {scene.camera.width * 3}×{scene.camera.height * 3} (High)
                  </option>
                  <option value={4}>
                    {scene.camera.width * 4}×{scene.camera.height * 4} (HD)
                  </option>
                </select>
              </label>
            </div>
            <OracleCanvas
              sceneJson={oracleSceneJson}
              width={oracleWidth}
              height={oracleHeight}
              mode={oracleOverlay}
            />
          </div>
        );
      case 'diff':
        return (
          <div>
            <div className="ed-view-controls ui-row">
              <label className="ui-field">
                Resolution:{' '}
                <select
                  aria-label="Diff resolution"
                  value={oracleScale}
                  onChange={(e) => setOracleScale(Number(e.target.value))}
                >
                  <option value={1}>
                    {scene.camera.width}×{scene.camera.height} (Fast)
                  </option>
                  <option value={2}>
                    {scene.camera.width * 2}×{scene.camera.height * 2} (Sharp)
                  </option>
                  <option value={3}>
                    {scene.camera.width * 3}×{scene.camera.height * 3} (High)
                  </option>
                  <option value={4}>
                    {scene.camera.width * 4}×{scene.camera.height * 4} (HD)
                  </option>
                </select>
              </label>
            </div>
            <OracleCanvas
              sceneJson={oracleSceneJson}
              width={oracleWidth}
              height={oracleHeight}
              mode="diff"
            />
          </div>
        );
      case 'curvature':
        return (
          <div>
            <div className="ed-view-controls ui-row">
              <label className="ui-field">
                Field:{' '}
                <select
                  value={curvatureField}
                  onChange={(e) => setCurvatureField(e.target.value as GrOverlayField)}
                >
                  {CURVATURE_FIELDS.map((f) => (
                    <option key={f.id} value={f.id}>
                      {f.label}
                    </option>
                  ))}
                </select>
              </label>
              <label className="ui-field">
                Plane:{' '}
                <select
                  value={slicePlane}
                  onChange={(e) => setSlicePlane(e.target.value as SlicePlane)}
                >
                  <option value="xy">xy (z = 0)</option>
                  <option value="xz">xz (y = 0)</option>
                  <option value="yz">yz (x = 0)</option>
                </select>
              </label>
            </div>
            <SliceCanvas data={curvData} loading={diagLoading} error={diagError} />
          </div>
        );
      case 'tree_cells':
        return <BoundsGridPlot data={boundsData} loading={diagLoading} error={diagError} />;
      case 'geodesics':
        return (
          <GeodesicsPlot
            data={geoData}
            mode="both"
            showStepDots
            loading={diagLoading}
            error={diagError}
          />
        );
      case 'clocks':
        return (
          <div style={{ display: 'grid', gap: '0.6rem' }}>
            <SliceCanvas data={clockData} loading={diagLoading} error={diagError} displaySize={260} />
            <GeodesicsPlot
              data={geoData}
              mode="particles"
              showStepDots={false}
              loading={diagLoading}
              error={diagError}
              size={260}
            />
          </div>
        );
    }
  };

  return (
    <main className="editor-page">
      <SiteNav current="editor" />
      <h1>Spacetime editor</h1>
      <p>
        Compose rotating Kerr black holes, shift lobes, and lapse lobes live, inspect curvature
        slices and boosted-observer weak energy condition margins, trace null and timelike
        geodesics, and compare the live WebGPU camera tile by tile against the double-precision (
        <code>f64</code>) WASM oracle.
      </p>
      <div className="ed-shell ui">
        <div className="ed-topbar">
          <div className="ed-preset-bar">
            <label htmlFor="preset-select">Preset</label>
            <select
              id="preset-select"
              value={preset.id}
              onChange={(e) => selectPreset(e.target.value)}
            >
              {EDITOR_PRESETS.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label}
                </option>
              ))}
            </select>
            <span className={preset.badge === 'validated' ? 'ui-badge ui-badge-ok' : 'ui-badge'}>
              {preset.badge === 'validated' ? 'Validated' : 'Preview'}
            </span>
          </div>
          <p className="ed-preset-summary">{preset.summary}</p>
        </div>

      <div className="ed-body">
        {/* Left: Scene tree with the entity library, Selected entity parameters */}
        <aside className="ed-panel" aria-label="Scene tree and parameters">
          <h2>Scene Tree</h2>
          <ul className="ed-tree">
            {scene.entities.map((ent, idx) => (
              <li key={`${ent.id}-${idx}`}>
                <button
                  type="button"
                  className={`ed-tree-btn ${idx === selectedIdx ? 'active' : ''}`}
                  onClick={() => setSelectedIdx(idx)}
                >
                  {ent.id} <small>({ent.kind})</small>
                </button>
                <button
                  type="button"
                  className="ed-remove-btn"
                  onClick={() => removeEntity(idx)}
                  aria-label={`Remove ${ent.id}`}
                >
                  ×
                </button>
              </li>
            ))}
          </ul>

          <div className="ed-library" role="group" aria-label="Entity library">
            <button type="button" className="ui-btn" onClick={() => addEntity('black_hole')}>
              + Black Hole
            </button>
            <button type="button" className="ui-btn" onClick={() => addEntity('shift_lobe')}>
              + Shift Lobe
            </button>
            <button type="button" className="ui-btn" onClick={() => addEntity('lapse_lobe')}>
              + Lapse Lobe
            </button>
            <button type="button" className="ui-btn" onClick={() => addEntity('test_particle_set')}>
              + Test Particles
            </button>
          </div>

          <h2>Selected Entity</h2>
          {!selected && <p className="ed-status-note">No entity selected (Minkowski flat space).</p>}
          {selected?.kind === 'black_hole' && (
            <>
              <Slider
                label="Mass M"
                value={selected.mass}
                min={0.5}
                max={3.0}
                step={0.1}
                onChange={(mass) =>
                  updateEntity(selectedIdx, (e) => (e.kind === 'black_hole' ? { ...e, mass } : e))
                }
              />
              <Slider
                label="Dimensionless spin a/M"
                value={selected.spin}
                min={-0.99}
                max={0.99}
                step={0.01}
                onChange={(spin) =>
                  updateEntity(selectedIdx, (e) => (e.kind === 'black_hole' ? { ...e, spin } : e))
                }
              />
            </>
          )}

          {selected?.kind === 'shift_lobe' && (
            <>
              <Slider
                label="Strength |β| (c)"
                value={selected.strength}
                min={0.0}
                max={1.5}
                step={0.05}
                onChange={(strength) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'shift_lobe' ? { ...e, strength } : e,
                  )
                }
              />
              <Slider
                label="Radius R"
                value={selected.radius}
                min={2.0}
                max={12.0}
                step={0.5}
                onChange={(radius) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'shift_lobe' ? { ...e, radius } : e,
                  )
                }
              />
              <Slider
                label="Wall thickness 1/σ"
                value={selected.wall}
                min={0.5}
                max={4.0}
                step={0.1}
                onChange={(wall) =>
                  updateEntity(selectedIdx, (e) => (e.kind === 'shift_lobe' ? { ...e, wall } : e))
                }
              />
              <Slider
                label="Centre X"
                value={selected.centre[0]}
                min={-8}
                max={8}
                step={0.5}
                onChange={(cx) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'shift_lobe' ? { ...e, centre: [cx, e.centre[1], e.centre[2]] } : e,
                  )
                }
              />
            </>
          )}

          {selected?.kind === 'lapse_lobe' && (
            <>
              <Slider
                label="Clock rate α₀"
                value={selected.clock_rate}
                min={0.1}
                max={2.0}
                step={0.05}
                onChange={(clock_rate) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'lapse_lobe' ? { ...e, clock_rate } : e,
                  )
                }
              />
              <Slider
                label="Radius R"
                value={selected.radius}
                min={2.0}
                max={12.0}
                step={0.5}
                onChange={(radius) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'lapse_lobe' ? { ...e, radius } : e,
                  )
                }
              />
              <Slider
                label="Wall thickness 1/σ"
                value={selected.wall}
                min={0.5}
                max={4.0}
                step={0.1}
                onChange={(wall) =>
                  updateEntity(selectedIdx, (e) => (e.kind === 'lapse_lobe' ? { ...e, wall } : e))
                }
              />
            </>
          )}

          {selected?.kind === 'test_particle_set' && (
            <>
              <Slider
                label="Initial speed v_y (c)"
                value={selected.velocity[1]}
                min={0.05}
                max={0.85}
                step={0.05}
                onChange={(vy) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'test_particle_set' ? { ...e, velocity: [0, vy, 0] } : e,
                  )
                }
              />
              <Slider
                label="Particle count"
                value={selected.count}
                min={3}
                max={19}
                step={2}
                onChange={(count) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'test_particle_set' ? { ...e, count } : e,
                  )
                }
              />
              <Slider
                label="Duration Δt"
                value={selected.duration}
                min={10}
                max={100}
                step={5}
                onChange={(duration) =>
                  updateEntity(selectedIdx, (e) =>
                    e.kind === 'test_particle_set' ? { ...e, duration } : e,
                  )
                }
              />
            </>
          )}

        </aside>

        {/* Centre: View tabs & single / 2-up viewport */}
        <main className="ed-panel" aria-label="Viewport">
          <div className="ed-tabs">
            <div className="ui-seg" role="tablist" aria-label="View tabs">
              {TAB_LABELS.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  role="tab"
                  aria-selected={tab === t.id}
                  onClick={() => setTab(t.id)}
                >
                  {t.label}
                </button>
              ))}
            </div>
            <div className="ed-view-controls ui-row">
              <label className="ui-switch">
                <input
                  type="checkbox"
                  checked={twoUp}
                  onChange={(e) => setTwoUp(e.target.checked)}
                />
                2-up
              </label>
              {twoUp && (
                <select
                  aria-label="Second pane view"
                  value={secondaryTab}
                  onChange={(e) => setSecondaryTab(e.target.value as EditorTab)}
                >
                  {TAB_LABELS.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.label}
                    </option>
                  ))}
                </select>
              )}
            </div>
          </div>

          <div className={`ed-viewport-grid ${twoUp ? 'two-up' : ''}`}>
            {renderView(tab)}
            {twoUp && renderView(secondaryTab)}
          </div>
          {/* Right under the viewport: play and the time scrubber, always visible. */}
          <div className="ed-scrubber">
            <button
              type="button"
              className="ui-btn ui-btn-main ui-btn-round"
              aria-label={playing ? 'Pause' : 'Play'}
              title={playing ? 'Pause' : 'Play'}
              onClick={() => setPlaying((p) => !p)}
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d={playing ? 'M3.5 2.5h3v11h-3zM9.5 2.5h3v11h-3z' : 'M4 2.5v11l9-5.5z'} />
              </svg>
            </button>
            <input
              id="time-scrubber"
              type="range"
              min={0}
              max={40}
              step={0.5}
              value={scene.camera.time}
              style={fillStyle(scene.camera.time, 0, 40)}
              onChange={(e) =>
                setScene((prev) => ({
                  ...prev,
                  camera: { ...prev.camera, time: Number(e.target.value) },
                }))
              }
            />
            <label htmlFor="time-scrubber">
              t = <code>{scene.camera.time.toFixed(1)}</code>
            </label>
          </div>
          <p className="ed-status-note ed-scrubber-note">
            <span>Mode: Quasi-static (direct evaluation)</span>
            <span>
              Rev: <code>{revisionId ? revisionId.slice(0, 12) : '—'}</code>
            </span>
          </p>
        </main>

        {/* Right: Camera, Honesty diagnostics & Mode A Cost Panel */}
        <aside className="ed-panel" aria-label="Camera, diagnostics and cost">
          <h2>Camera</h2>
          <Slider
            label="Distance |y|"
            value={Math.abs(scene.camera.position[1])}
            min={8}
            max={60}
            step={1}
            onChange={(d) =>
              setScene((prev) => ({
                ...prev,
                camera: { ...prev.camera, position: [0, -d, prev.camera.position[2]] },
              }))
            }
          />
          <Slider
            label="Vertical FOV"
            value={scene.camera.vertical_fov_deg}
            min={25}
            max={90}
            step={1}
            unit="°"
            onChange={(vertical_fov_deg) =>
              setScene((prev) => ({ ...prev, camera: { ...prev.camera, vertical_fov_deg } }))
            }
          />
          <label className="ed-stacked">
            <span>Sky background</span>
            <select
              aria-label="Sky background"
              value={scene.sky.pattern}
              onChange={(e) =>
                setScene((prev) => ({
                  ...prev,
                  sky: { ...prev.sky, pattern: e.target.value as 'numbered_grid' | 'stars' },
                }))
              }
            >
              <option value="numbered_grid">Numbered grid (diagnostic)</option>
              <option value="stars">Starry sky + Milky Way</option>
            </select>
          </label>
          <h2>Diagnostics &amp; Honesty</h2>
          <div className="ed-rev-box">
            <div>
              <strong>Tier:</strong> Prescribed · Analytic direct (compiler-emitted)
            </div>
            <div>
              <strong>Non-GR layers:</strong> Off (default)
            </div>
            <div>
              <strong>Revision ID:</strong>{' '}
              <code>{revisionId ? `${revisionId.slice(0, 16)}…` : 'computing…'}</code>
            </div>
          </div>
          <CostPanel report={costData} loading={diagLoading} error={diagError} />
        </aside>
      </div>

      </div>
      <SiteFooter />
    </main>
  );
}
