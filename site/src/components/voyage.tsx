// Spaceship cockpit camera model for OrbitView: 360° look-around inside a
// comoving Alcubierre warp bubble (subluminal, luminal and superluminal) or
// a conventional relativistic rocket (Special Relativity), with live
// accelerate -> cruise -> decelerate -> stop playback, deterministic timeline
// scrubbing, and analytical GR/SR telemetry.

import { useEffect, useId, useRef, useState } from 'react';

import { type CameraModel, type ControlProps } from '../live/camera';
import {
  advanceVoyage,
  clampView,
  DEFAULT_GALAXY_DISTANCE,
  DEFAULT_GALAXY_RADIUS,
  DEFAULT_WARP_PEAK,
  flightState,
  formatC,
  FOV_RANGE,
  look,
  MANUAL_SPEED_PRESETS,
  MODE_OPTIONS,
  presetsFor,
  RADIUS_RANGE,
  ROCKET_SPEED_RANGE,
  sceneFor,
  telemetryOf,
  viewOfScene,
  VOYAGE_DURATION,
  type VoyageMode,
  type VoyageView,
  WALL_RANGE,
  WARP_PEAK_RANGE,
  WARP_SPEED_RANGE,
  withFov,
} from '../live/voyage';

export const VOYAGE_LEGEND =
  'Drag to look 360° around the spaceship cockpit, scroll or pinch to change the field of view. Keys, once you click the picture: Space plays or pauses the flight, arrows look around, [ and ] change the field of view, Home resets.';

const PLACEHOLDER: VoyageView = {
  yawDeg: 0,
  pitchDeg: -3,
  fovDeg: 75,
  mode: 'warp-voyage',
  timeSec: 6.3,
  warpPeak: DEFAULT_WARP_PEAK,
  manualSpeed: 2.0,
  manualDistance: 12.0,
  playing: false,
  radius: 10.0,
  wall: 1.8,
  doppler: true,
  hdr: false,
  bloom: true,
  autoExposure: true,
  vignette: false,
  galaxy: true,
  starfield: true,
  gridSky: false,
  galaxyDistance: DEFAULT_GALAXY_DISTANCE,
  galaxyRadius: DEFAULT_GALAXY_RADIUS,
};

function Dial({
  label,
  value,
  min,
  max,
  step,
  text,
  widest,
  disabled,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  text: string;
  widest: string;
  disabled?: boolean;
  onChange: (value: number) => void;
}) {
  const id = useId();
  return (
    <span className="warp-fov">
      <label htmlFor={id}>{label}</label>
      <span className="warp-fov-slider">
        <input
          id={id}
          type="range"
          min={min}
          max={max}
          step={step}
          value={value}
          disabled={disabled}
          aria-valuetext={text}
          onChange={(e) => onChange(Number(e.target.value))}
        />
        <span className="warp-fov-value warp-readout" data-widest={widest} aria-hidden="true">
          <span>{text}</span>
        </span>
      </span>
    </span>
  );
}

function formatShift(g: number): string {
  if (g >= 10) return `${g.toFixed(1)}×`;
  return `${g.toFixed(2)}×`;
}

function VoyageSceneControls({ view, file, steer, tick, live }: ControlProps<VoyageView>) {
  const modeId = useId();
  const speedGroupId = useId();
  const peakId = useId();
  const opticsId = useId();
  const displayHdr =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(dynamic-range: high)').matches;
  const [peakDraft, setPeakDraft] = useState<string>(() => formatC(view.warpPeak));
  const [editingPeak, setEditingPeak] = useState(false);

  useEffect(() => {
    if (!editingPeak) setPeakDraft(formatC(view.warpPeak));
  }, [view.warpPeak, editingPeak]);

  const telemetry = telemetryOf(view);
  const isDynamic = view.mode === 'warp-voyage' || view.mode === 'rocket-voyage';
  const hasBubble = telemetry.hasBubble;
  const peakText = formatC(view.warpPeak);
  const modeInfo = MODE_OPTIONS.find((m) => m.id === view.mode) ?? MODE_OPTIONS[0];
  const modeDescription =
    view.mode === 'warp-voyage'
      ? `Smoothly accelerates from rest to ${peakText} c in an Alcubierre warp bubble, then brakes to a stop right before the spiral galaxy.`
      : modeInfo.description;

  const commitPeak = (raw: string) => {
    const parsed = Number(raw);
    if (raw.trim() === '' || !Number.isFinite(parsed)) {
      setPeakDraft(formatC(view.warpPeak));
      return;
    }
    const clamped = Math.min(Math.max(parsed, WARP_PEAK_RANGE[0]), WARP_PEAK_RANGE[1]);
    setPeakDraft(formatC(clamped));
    steer((v) => clampView({ ...v, warpPeak: clamped }));
  };

  // Animation loop: advances the flight smoothly while live and playing,
  // automatically pausing when the figure scrolls out of view.
  const tickRef = useRef<(next: (v: VoyageView) => VoyageView) => boolean | void>(tick ?? steer);
  tickRef.current = tick ?? steer;
  const steerRef = useRef(steer);
  steerRef.current = steer;
  const playing = Boolean(live && file && view.playing);
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    const step = (now: number) => {
      const dt = (now - last) / 1000;
      last = now;
      // A refused frame (the renderer's notice says why) pauses playback,
      // so the button offers Play again instead of showing Pause over a
      // frozen picture; pausing changes no scene, so it is never refused.
      if (tickRef.current((v) => advanceVoyage(v, dt)) === false) {
        steerRef.current((v) => ({ ...v, playing: false }));
        return;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing]);

  const setMode = (mode: VoyageMode) => {
    steer((v) => {
      const f = flightState(v);
      const currentSpeed = f.speed;
      const nextManualSpeed =
        mode === 'manual-rocket' ? Math.min(currentSpeed || 0.9, ROCKET_SPEED_RANGE[1]) : currentSpeed || 2.0;
      return clampView({
        ...v,
        mode,
        manualSpeed: nextManualSpeed,
        manualDistance: mode === 'manual-warp' || mode === 'manual-rocket' ? f.distance : v.manualDistance,
        // Dynamic voyage modes start fresh from 0 c so the user immediately sees
        // acceleration -> cruise -> deceleration -> stop!
        timeSec: mode === 'warp-voyage' || mode === 'rocket-voyage' ? 0 : v.timeSec,
        playing: true,
      });
    });
  };

  const accelLabel = hasBubble
    ? '0 g (free fall)'
    : Math.abs(telemetry.accel) < 0.005
      ? '0 g (coasting)'
      : telemetry.accel > 0
        ? 'accelerating forward'
        : 'braking thrust';

  const speedArrow =
    Math.abs(telemetry.accel) < 0.005 ? '' : telemetry.accel > 0 ? ' ↑' : ' ↓';

  return (
    <div className="warp-bubble warp-voyage-panel">
      {/* Live telemetry strip */}
      <div className="warp-telemetry" aria-label="Flight telemetry">
        <span className="warp-telemetry-phase">{telemetry.phase}</span>
        <span className="warp-telemetry-metrics">
          <span className="warp-metric-pill" data-superluminal={telemetry.speed >= 1}>
            Speed: <strong>{telemetry.speed.toFixed(2)} c{speedArrow}</strong>
          </span>
          <span className="warp-metric-pill">
            Forward shift: <strong>{formatShift(telemetry.forwardShift)}</strong>
          </span>
          <span className="warp-metric-pill" data-horizon={telemetry.horizonOpen}>
            Rear view:{' '}
            <strong>
              {telemetry.rearShift === null ? 'event horizon open' : formatShift(telemetry.rearShift)}
            </strong>
          </span>
          <span className="warp-metric-pill">
            Ship clock: <strong>{telemetry.clockRate.toFixed(3)}×</strong>
          </span>
          <span className="warp-metric-pill">
            Felt inside ship: <strong>{accelLabel}</strong>
          </span>
        </span>
      </div>

      {/* Playback & timeline row */}
      <div className="warp-voyage-playback">
        <button
          type="button"
          className="warp-night"
          aria-pressed={view.playing}
          onClick={() => steer((v) => ({ ...v, playing: !v.playing }))}
        >
          {view.playing ? 'Pause' : 'Play'}
        </button>
        <button
          type="button"
          className="warp-night"
          onClick={() =>
            steer((v) =>
              clampView({
                ...v,
                timeSec: 0,
                manualDistance: 0,
                playing: true,
              }),
            )
          }
        >
          {isDynamic ? 'Restart from 0 c' : 'Reset position'}
        </button>
        {view.mode === 'warp-voyage' && (
          <span className="warp-voyage-speed-input">
            <label htmlFor={peakId}>Cruise speed</label>
            <input
              id={peakId}
              type="number"
              inputMode="decimal"
              min={WARP_PEAK_RANGE[0]}
              max={WARP_PEAK_RANGE[1]}
              step="any"
              value={peakDraft}
              aria-label="Warp voyage cruise speed in c"
              onFocus={() => setEditingPeak(true)}
              onChange={(e) => {
                const raw = e.target.value;
                setPeakDraft(raw);
                const parsed = Number(raw);
                if (
                  raw.trim() !== '' &&
                  Number.isFinite(parsed) &&
                  parsed >= WARP_PEAK_RANGE[0] &&
                  parsed <= WARP_PEAK_RANGE[1]
                ) {
                  steer((v) => clampView({ ...v, warpPeak: parsed }));
                }
              }}
              onBlur={() => {
                setEditingPeak(false);
                commitPeak(peakDraft);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  commitPeak(peakDraft);
                  (e.currentTarget as HTMLInputElement).blur();
                }
              }}
            />
            <span className="warp-unit" aria-hidden="true">
              c
            </span>
          </span>
        )}
        {isDynamic && (
          <Dial
            label="Flight time"
            value={Number(view.timeSec.toFixed(1))}
            min={0}
            max={VOYAGE_DURATION}
            step={0.1}
            text={`${view.timeSec.toFixed(1)} s`}
            widest="36.0 s"
            onChange={(t) => steer((v) => clampView({ ...v, timeSec: t }))}
          />
        )}
      </div>

      {/* Flight mode selector */}
      <div className="warp-presets" role="group" aria-labelledby={modeId}>
        <span className="warp-bubble-name" id={modeId}>
          Flight mode
        </span>
        {MODE_OPTIONS.map((m) => (
          <button
            key={m.id}
            type="button"
            aria-pressed={view.mode === m.id}
            onClick={() => setMode(m.id)}
          >
            {m.id === 'warp-voyage' ? `Warp voyage (0 → ${peakText} c → 0)` : m.label}
          </button>
        ))}
        <a
          className="warp-preview-label"
          href="#voyage-preview"
          title="The comoving Alcubierre metric passes its SymPy symbolic check; the full pixel-by-pixel validation ladder has not run on this demo yet."
        >
          preview
        </a>
      </div>
      <p className="warp-site-note warp-bubble-note">{modeDescription}</p>

      {/* Manual speed presets & slider */}
      {!isDynamic && (
        <div className="warp-presets" role="group" aria-labelledby={speedGroupId}>
          <span className="warp-bubble-name" id={speedGroupId}>
            Speed
          </span>
          {MANUAL_SPEED_PRESETS.filter((p) => hasBubble || !p.warpOnly).map((p) => (
            <button
              key={p.label}
              type="button"
              aria-pressed={Math.abs(view.manualSpeed - p.speed) < 0.005}
              onClick={() => steer((v) => clampView({ ...v, manualSpeed: p.speed }))}
            >
              {p.label}
            </button>
          ))}
          <Dial
            label="Fine speed"
            value={Number(view.manualSpeed.toFixed(2))}
            min={0}
            max={hasBubble ? WARP_SPEED_RANGE[1] : ROCKET_SPEED_RANGE[1]}
            step={hasBubble ? 0.05 : 0.01}
            text={`${view.manualSpeed.toFixed(2)} c`}
            widest="10.00 c"
            onChange={(s) => steer((v) => clampView({ ...v, manualSpeed: s }))}
          />
        </div>
      )}

      {/* Bubble geometry & optical switches */}
      <div className="warp-bubble-dials" data-off={!hasBubble}>
        <Dial
          label="Bubble radius"
          value={Number(view.radius.toFixed(1))}
          min={RADIUS_RANGE[0]}
          max={RADIUS_RANGE[1]}
          step={0.5}
          text={`${view.radius.toFixed(1)}`}
          widest="24.0"
          disabled={!hasBubble}
          onChange={(radius) => steer((v) => clampView({ ...v, radius }))}
        />
        <Dial
          label="Wall thickness"
          value={Number(view.wall.toFixed(1))}
          min={WALL_RANGE[0]}
          max={WALL_RANGE[1]}
          step={0.1}
          text={`${view.wall.toFixed(1)}`}
          widest="5.0"
          disabled={!hasBubble}
          onChange={(wall) => steer((v) => clampView({ ...v, wall }))}
        />
        <label className="warp-check">
          <input
            type="checkbox"
            checked={view.hdr}
            onChange={(e) => steer((v) => ({ ...v, hdr: e.target.checked }))}
          />
          HDR output ({displayHdr ? 'HDR display' : 'SDR display'})
        </label>
        <label className="warp-check">
          <input
            type="checkbox"
            checked={view.doppler}
            onChange={(e) => steer((v) => ({ ...v, doppler: e.target.checked }))}
          />
          Doppler shift &amp; beaming
        </label>
        <label className="warp-check">
          <input
            type="checkbox"
            checked={view.galaxy}
            onChange={(e) => steer((v) => ({ ...v, galaxy: e.target.checked }))}
          />
          Spiral galaxy
        </label>
        <label className="warp-check">
          <input
            type="checkbox"
            checked={view.starfield}
            onChange={(e) => steer((v) => ({ ...v, starfield: e.target.checked }))}
          />
          3D foreground stars
        </label>
      </div>

      {/* Non-GR camera optics layer (docs/designs/warp-sim.md Premises 5–6) */}
      <div className="warp-presets" role="group" aria-labelledby={opticsId}>
        <span className="warp-bubble-name" id={opticsId}>
          Camera optics (non-GR)
        </span>
        <label className="warp-check">
          <input
            type="checkbox"
            checked={view.bloom}
            onChange={(e) => steer((v) => ({ ...v, bloom: e.target.checked }))}
          />
          Bloom &amp; diffraction spikes
        </label>
        <label className="warp-check">
          <input
            type="checkbox"
            checked={view.autoExposure}
            onChange={(e) => steer((v) => ({ ...v, autoExposure: e.target.checked }))}
          />
          Auto-exposure (eye adaptation)
        </label>
        <label className="warp-check">
          <input
            type="checkbox"
            checked={view.vignette}
            onChange={(e) => steer((v) => ({ ...v, vignette: e.target.checked }))}
          />
          Optical vignette
        </label>
      </div>
    </div>
  );
}

export const voyage: CameraModel<VoyageView> = {
  roleDescription: 'spaceship cockpit warp bubble view',
  legend: VOYAGE_LEGEND,
  hint: 'Drag to look 360° around the ship · Space to play/pause',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly through the warp bubble in real time and look around 360°.',
  placeholder: PLACEHOLDER,
  fovRange: FOV_RANGE,
  viewOf: (file) => viewOfScene(file),
  sceneFor: (base, view, width, height) => sceneFor(base, view, width, height),
  drag(view, dx, dy, _alt, size) {
    const perPixel = view.fovDeg / Math.max(size.height, 1);
    return look(view, -dx * perPixel, dy * perPixel);
  },
  zoom(view, factor) {
    return withFov(view, view.fovDeg * factor);
  },
  arrow(view, dx, dy) {
    return look(view, -dx, dy);
  },
  key(view, key) {
    if (key === ' ') return { ...view, playing: !view.playing };
    return undefined;
  },
  withFov: (view, fovDeg) => withFov(view, fovDeg),
  presets: (start) => presetsFor(start),
  openingNote: () =>
    'Inside the spaceship’s warp bubble heading toward the spiral galaxy: drag to look 360°, or switch to Rear view to watch the superluminal horizon.',
  controls: ({ view }) => {
    const t = telemetryOf(view);
    const yaw = Math.round(view.yawDeg);
    const aim =
      Math.abs(yaw) <= 10
        ? 'forward'
        : Math.abs(yaw) >= 170
          ? 'rear'
          : yaw > 0
            ? `${yaw}° port`
            : `${-yaw}° starboard`;
    return (
      <span className="warp-readout" data-widest="180° starboard · v = 100.00 c">
        <span>
          {aim} · v = {t.speed.toFixed(2)} c
        </span>
      </span>
    );
  },
  sceneControls: (props) => <VoyageSceneControls {...props} />,
  sceneLegend: 'Warp flight controls and telemetry',
  diagnostics: ({ view, steer }) => (
    <label className="warp-check">
      <input
        type="checkbox"
        checked={view.gridSky}
        onChange={(e) => steer((v) => ({ ...v, gridSky: e.target.checked }))}
      />
      Numbered grid sky (10° cells, as in the validation figures)
    </label>
  ),
};
