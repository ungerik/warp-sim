// Interactive camera and river-of-space controls for the 3D cubic lattice demo
// (space-in-motion.html): orbits a Schwarzschild or Kerr black hole (or flat space)
// subdivided into cubes whose dotted edges bend dynamically and stream into the
// event horizon at the Gullstrand–Painlevé river speed v(r) = √(2M/r).

import { useEffect, useId, useRef } from 'react';

import { cameraFields } from '../live/viewSettings';
import type { CameraModel, ControlProps, PanelProps } from '../live/camera';
import {
  advanceLattice,
  clampLatticeView,
  clampSpin,
  clockRateAt,
  DEFAULT_FLOW_SPEED,
  DOTS_RANGE,
  FLOW_MODE_OPTIONS,
  FLOW_SPEED_RANGE,
  LATTICE_CYCLE_T,
  LATTICE_FOV_RANGE,
  latticeLimits,
  latticePresetsFor,
  latticeSceneFor,
  type LatticeView,
  riverSpeedAt,
  SPACING_RANGE,
  SPIN_RANGE,
  viewOfLatticeScene,
} from '../live/lattice';
import { applyPreset, look, orbit, poseOf, withFov, zoom } from '../live/view';
import { formatDistance, READOUT_WIDEST } from './OrbitView';
import { Dial, fillStyle, PlayPauseIcon, Switch } from './widgets';

export const LATTICE_LEGEND =
  'Drag to orbit the black hole (Shift-drag looks around), scroll or pinch to come closer. Keys, once you click the picture: Space plays or pauses the space inflow, arrows orbit (Shift-arrows look around), + and − zoom, [ and ] change the field of view, Home resets.';

const PLACEHOLDER: LatticeView = {
  distance: 26,
  azimuthDeg: -54,
  elevationDeg: 22,
  yawDeg: 0,
  pitchDeg: 0,
  fovDeg: 55,
  flat: false,
  gridSky: false,
  spin: 0,
  spacing: 8,
  extent: 36,
  phase: 9,
  flowMode: 'river',
  speedColor: true,
  dotsPerEdge: 20,
  flowSpeed: DEFAULT_FLOW_SPEED,
  playing: false,
};

const RestartIcon = () => (
  <svg viewBox="0 0 16 16" aria-hidden="true">
    <path d="M8 3a5 5 0 1 1-4.6 3H1.8A6.5 6.5 0 1 0 8 1.5V0L4.5 2.4 8 4.8z" />
  </svg>
);

function LatticeLead({ view, file, steer, tick, live }: ControlProps<LatticeView>) {
  const timeId = useId();
  const modeGroupId = useId();

  const tickRef = useRef(tick);
  tickRef.current = tick;
  const steerRef = useRef(steer);
  steerRef.current = steer;

  const playing = Boolean(live && file && view.playing && !view.flat && view.flowSpeed > 0);
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    const step = (now: number) => {
      const dt = (now - last) / 1000;
      last = now;
      if (!tickRef.current((v) => advanceLattice(v, dt))) {
        steerRef.current((v) => ({ ...v, playing: false }));
        return;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing]);

  const vCam = riverSpeedAt(view.distance, view.flat);
  const clockRate = clockRateAt(view.distance, view.flat);
  const phaseDisplay = Number((view.phase % LATTICE_CYCLE_T).toFixed(1));
  const showScrub = view.flowMode === 'fall';

  return (
    <>
      <div className="warp-voyage-playback">
        <button
          type="button"
          className="ui-btn ui-btn-main ui-btn-round"
          aria-pressed={view.playing}
          aria-label={view.playing ? 'Pause inflow' : 'Play inflow'}
          title={view.playing ? 'Pause inflow' : 'Play inflow'}
          disabled={view.flat}
          onClick={() => steer((v) => ({ ...v, playing: !v.playing }))}
        >
          <PlayPauseIcon playing={view.playing && !view.flat} />
        </button>
        <button
          type="button"
          className="ui-btn ui-btn-round"
          aria-label="Restart from straight starting grid"
          title="Restart from straight starting grid"
          disabled={view.flat}
          onClick={() =>
            file &&
            steer((v) =>
              clampLatticeView(
                { ...v, phase: 0, playing: true },
                latticeLimits(file, v.spin, v.flat),
              ),
            )
          }
        >
          <RestartIcon />
        </button>
        {showScrub ? (
          <>
            <label className="warp-visually-hidden" htmlFor={timeId}>
              Collapse time (in M)
            </label>
            <input
              id={timeId}
              type="range"
              min={0}
              max={LATTICE_CYCLE_T}
              step={0.1}
              value={phaseDisplay}
              disabled={view.flat}
              aria-valuetext={`${phaseDisplay.toFixed(1)} M`}
              style={fillStyle(phaseDisplay, 0, LATTICE_CYCLE_T)}
              onChange={(e) =>
                file &&
                steer((v) =>
                  clampLatticeView(
                    { ...v, phase: Number(e.target.value), playing: false },
                    latticeLimits(file, v.spin, v.flat),
                  ),
                )
              }
            />
            <span className="ui-keep warp-readout warp-voyage-time" data-keep="18.0 M" aria-hidden="true">
              <span>{phaseDisplay.toFixed(1)} M</span>
            </span>
          </>
        ) : (
          <Dial
            label="Flow speed"
            value={view.flowSpeed}
            min={FLOW_SPEED_RANGE[0]}
            max={FLOW_SPEED_RANGE[1]}
            step={0.1}
            text={`${view.flowSpeed.toFixed(1)} M/s`}
            widest="3.0 M/s"
            disabled={view.flat}
            onChange={(flowSpeed) =>
              file &&
              steer((v) =>
                clampLatticeView({ ...v, flowSpeed }, latticeLimits(file, v.spin, v.flat)),
              )
            }
          />
        )}
      </div>

      <div className="ui-row">
        <span className="ui-title" id={modeGroupId}>
          Flow model
        </span>
        <div className="ui-seg" role="group" aria-labelledby={modeGroupId}>
          {FLOW_MODE_OPTIONS.map((opt) => (
            <button
              key={opt.mode}
              type="button"
              aria-pressed={view.flowMode === opt.mode}
              title={opt.description}
              onClick={() =>
                file &&
                steer((v) =>
                  clampLatticeView(
                    {
                      ...v,
                      flowMode: opt.mode,
                      phase: opt.mode === 'fall' ? 0 : v.phase,
                    },
                    latticeLimits(file, v.spin, v.flat),
                  ),
                )
              }
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      <div className="warp-telemetry" role="group" aria-label="Space-inflow telemetry">
        <span className="warp-stat">
          <small>Camera distance</small>
          <strong>{file ? `${formatDistance(view.distance)} M` : '… M'}</strong>
        </span>
        <span className="warp-stat" data-superluminal={vCam >= 0.8}>
          <small>Inflow at camera</small>
          <strong>{view.flat ? '0.00 c' : `${vCam.toFixed(2)} c`}</strong>
        </span>
        <span className="warp-stat" data-horizon={!view.flat}>
          <small>At horizon (2 M)</small>
          <strong>{view.flat ? 'no horizon' : '1.00 c (> c inside)'}</strong>
        </span>
        <span className="warp-stat">
          <small>Clock rate dτ/dt</small>
          <strong>{clockRate.toFixed(3)}</strong>
        </span>
      </div>
    </>
  );
}

function LatticePanels({ view, file, steer, fov }: PanelProps<LatticeView>) {
  const limits = file ? latticeLimits(file, view.spin, view.flat) : undefined;
  return (
    <>
      <div className="ui-card">
        <div className="ui-dials">
          <Dial
            label="Cube size"
            value={view.spacing}
            min={SPACING_RANGE[0]}
            max={SPACING_RANGE[1]}
            step={0.5}
            text={`${view.spacing.toFixed(1)} M`}
            widest="12.0 M"
            onChange={(spacing) =>
              limits && steer((v) => clampLatticeView({ ...v, spacing }, limits))
            }
          />
          <Dial
            label="Dots per edge"
            value={view.dotsPerEdge}
            min={DOTS_RANGE[0]}
            max={DOTS_RANGE[1]}
            step={2}
            text={`${view.dotsPerEdge}`}
            widest="36"
            onChange={(dotsPerEdge) =>
              limits && steer((v) => clampLatticeView({ ...v, dotsPerEdge }, limits))
            }
          />
          <Dial
            label="Spin a/M"
            value={view.spin}
            min={SPIN_RANGE[0]}
            max={SPIN_RANGE[1]}
            step={0.01}
            text={view.spin.toFixed(2)}
            widest="0.95"
            disabled={view.flat}
            onChange={(spin) =>
              file &&
              steer((v) =>
                clampLatticeView({ ...v, spin: clampSpin(spin) }, latticeLimits(file, spin, v.flat)),
              )
            }
          />
          {view.flowMode === 'fall' && (
            <Dial
              label="Flow speed"
              value={view.flowSpeed}
              min={FLOW_SPEED_RANGE[0]}
              max={FLOW_SPEED_RANGE[1]}
              step={0.1}
              text={`${view.flowSpeed.toFixed(1)} M/s`}
              widest="3.0 M/s"
              disabled={view.flat}
              onChange={(flowSpeed) =>
                limits && steer((v) => clampLatticeView({ ...v, flowSpeed }, limits))
              }
            />
          )}
          {fov}
        </div>
      </div>
      <div className="ui-card">
        <div className="ui-switches">
          <Switch
            checked={view.flat}
            onChange={(flat) =>
              file &&
              steer((v) =>
                clampLatticeView({ ...v, flat }, latticeLimits(file, v.spin, flat)),
              )
            }
          >
            Flat space (no gravity)
          </Switch>
          <Switch
            checked={view.speedColor}
            onChange={(speedColor) =>
              limits && steer((v) => clampLatticeView({ ...v, speedColor }, limits))
            }
          >
            River-speed colours (v/c)
          </Switch>
          <Switch
            checked={view.gridSky}
            onChange={(gridSky) =>
              limits && steer((v) => clampLatticeView({ ...v, gridSky }, limits))
            }
          >
            Numbered 10° sky grid
          </Switch>
        </div>
      </div>
    </>
  );
}

export const lattice: CameraModel<LatticeView> = {
  roleDescription: 'black hole gravity space-lattice view',
  legend: LATTICE_LEGEND,
  hint: 'Drag the picture to orbit the black hole',
  debugNote: 'The dots end no ray: their light is collected as the ray passes them.',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can orbit the black hole live and watch space flow into the event horizon.',
  placeholder: PLACEHOLDER,
  settings: {
    fields: (v) => ({
      ...cameraFields(v), flat: v.flat, gridSky: v.gridSky, spin: v.spin, spacing: v.spacing,
      phase: v.phase, flowMode: v.flowMode, speedColor: v.speedColor,
      dotsPerEdge: v.dotsPerEdge, flowSpeed: v.flowSpeed,
    }),
    choices: { flowMode: ['river', 'fall', 'edge'] },
    clamp: (view, file) => clampLatticeView(view, latticeLimits(file, clampSpin(view.spin), view.flat)),
  },
  fovRange: LATTICE_FOV_RANGE,
  viewOf(file) {
    const view = viewOfLatticeScene(file);
    if (!Object.values(poseOf(view)).flat().every(Number.isFinite)) {
      throw new Error('the camera has no position, look_at or up to steer from');
    }
    return view;
  },
  sceneFor: (base, view, width, height) => latticeSceneFor(base, view, width, height),
  drag(view, dx, dy, alt, size, file) {
    const limits = latticeLimits(file, view.spin, view.flat);
    if (alt) {
      const perPixel = view.fovDeg / Math.max(size.height, 1);
      return look(view, -dx * perPixel, dy * perPixel, limits);
    }
    const perPixel = 180 / Math.max(size.width, 1);
    return orbit(view, -dx * perPixel, dy * perPixel, limits);
  },
  zoom: (view, factor, file) => zoom(view, factor, latticeLimits(file, view.spin, view.flat)),
  arrow: (view, dx, dy, alt, file) =>
    alt
      ? look(view, dx, dy, latticeLimits(file, view.spin, view.flat))
      : orbit(view, dx, dy, latticeLimits(file, view.spin, view.flat)),
  key(view, key) {
    if (key === ' ' && !view.flat) return { ...view, playing: !view.playing };
    return undefined;
  },
  withFov: (view, fovDeg, file) => withFov(view, fovDeg, latticeLimits(file, view.spin, view.flat)),
  presets: (start) =>
    latticePresetsFor(start).map((p) => ({
      name: p.name,
      description: p.description,
      apply: (view, file) => applyPreset(view, p, latticeLimits(file, view.spin, view.flat)),
    })),
  openingNote: (start) =>
    start
      ? `At ${formatDistance(start.distance)} M, watching a 3D cubic lattice bend dynamically as space flows into the event horizon at v = √(2M/r).`
      : 'The view the figure opens with.',
  presetsLabel: 'Views',
  readout: ({ view, file }: ControlProps<LatticeView>) => (
    <span className="ui-keep warp-readout" data-keep={READOUT_WIDEST}>
      <span>{file ? `r = ${formatDistance(view.distance)} M` : 'r = … M'}</span>
    </span>
  ),
  leadControls: (props) => <LatticeLead {...props} />,
  leadLegend: 'Space inflow and views',
  sceneControls: (props) => <LatticePanels {...props} />,
  sceneLegend: 'Lattice and spacetime',
};
