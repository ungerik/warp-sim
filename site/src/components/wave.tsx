// The gravitational-wave demo's controls (space-in-motion.html): play and
// scrub two orbiting black holes, move them apart, magnify their wave.

import { useEffect, useId, useRef, useState } from 'react';

import { cameraFields } from '../live/viewSettings';
import type { CameraModel, ControlProps, PanelProps } from '../live/camera';
import { startTone, type Tone } from '../live/tone';
import { applyPreset, look, orbit, poseOf, withFov, zoom } from '../live/view';
import {
  advanceWave,
  atEnd,
  clampWaveView,
  DEFAULT_SPEED,
  drawnMagnification,
  frequencyHz,
  holeSpeedAt,
  LAST_SEPARATION,
  magnificationRange,
  scrubTo,
  separationAt,
  separationRange,
  SPACING_RANGE,
  SPEED_RANGE,
  strainOneWavelengthUp,
  TIME_STEP,
  timelineEnd,
  togglePlaying,
  viewOfWaveScene,
  WAVE_FOV_RANGE,
  waveLimits,
  wavelengthAt,
  wavePresetsFor,
  waveSceneFor,
  type WaveView,
  withOrbit,
} from '../live/wave';
import { formatDistance } from './OrbitView';
import { Dial, fillStyle, PlayPauseIcon, Switch } from './widgets';

export const WAVE_LEGEND =
  'Drag to orbit the pair (Shift-drag looks around), scroll or pinch to come closer. Keys, once you click the picture: Space plays or pauses, arrows orbit (Shift-arrows look around), + and − zoom, [ and ] change the field of view, Home resets.';

/** The pair's total mass, in suns, whose pitch the page names and sounds. */
const HEARD_SUNS = 20;

const PLACEHOLDER: WaveView = {
  distance: 400,
  azimuthDeg: -60,
  elevationDeg: 34,
  yawDeg: 0,
  pitchDeg: 0,
  fovDeg: 48,
  flat: false,
  gridSky: false,
  separation: 10,
  time: 0,
  magnification: 60,
  spacing: 20,
  extent: 330,
  dotsPerEdge: 10,
  inspiral: false,
  reference: true,
  strainColor: true,
  speed: DEFAULT_SPEED,
  playing: false,
};

function WaveLead({ view, file, steer, tick, live }: ControlProps<WaveView>) {
  const timeId = useId();
  const [sound, setSound] = useState(false);
  const [hidden, setHidden] = useState(false);
  const tone = useRef<Tone | undefined>(undefined);
  const tickRef = useRef(tick);
  tickRef.current = tick;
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
      if (!tickRef.current((v) => advanceWave(v, dt))) {
        steerRef.current((v) => ({ ...v, playing: false }));
        return;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing]);

  const end = timelineEnd(view);
  const d = separationAt(view, view.time);
  const lambda = wavelengthAt(d);
  const hz = frequencyHz(d, HEARD_SUNS);

  useEffect(() => () => tone.current?.stop(), []);
  // A hidden page gets no animation frames, so its orbit stands still; its
  // tone would go on for ever.
  useEffect(() => {
    const update = () => setHidden(document.hidden);
    update();
    document.addEventListener('visibilitychange', update);
    return () => document.removeEventListener('visibilitychange', update);
  }, []);
  useEffect(() => {
    // The strain at a fixed distance grows as 1/d: full level at the last orbit.
    tone.current?.set(hz, playing && !hidden ? LAST_SEPARATION / d : 0);
  }, [hz, d, playing, hidden, sound]);
  const toggleSound = (on: boolean) => {
    tone.current?.stop();
    tone.current = on ? startTone() : undefined;
    setSound(on && tone.current !== undefined);
  };

  const label = view.playing ? 'Pause the orbit' : 'Play the orbit';
  return (
    <>
      <div className="warp-voyage-playback">
        <button
          type="button"
          className="ui-btn ui-btn-main ui-btn-round"
          aria-pressed={view.playing}
          aria-label={label}
          title={label}
          onClick={() => steer(togglePlaying)}
        >
          <PlayPauseIcon playing={view.playing} />
        </button>
        <label className="warp-visually-hidden" htmlFor={timeId}>
          Time (in M)
        </label>
        <input
          id={timeId}
          type="range"
          min={0}
          max={end}
          step={TIME_STEP}
          value={view.time}
          aria-valuetext={file ? `${view.time.toFixed(0)} M` : '…'}
          style={fillStyle(view.time, 0, end)}
          onChange={(e) =>
            file && steer((v) => scrubTo(v, Number(e.target.value), waveLimits(file)))
          }
        />
        <span className="ui-keep warp-readout warp-voyage-time" data-keep="1519 M" aria-hidden="true">
          <span>{file ? `${view.time.toFixed(0)} M` : '…'}</span>
        </span>
      </div>

      <div className="ui-dials">
        <Dial
          label={view.inspiral ? 'Distance between the holes at the start' : 'Distance between the holes'}
          value={view.separation}
          min={separationRange(view.inspiral)[0]}
          max={separationRange(view.inspiral)[1]}
          step={0.5}
          text={`${view.separation.toFixed(1)} M`}
          widest="12.0 M"
          onChange={(separation) => file && steer((v) => withOrbit(v, { separation }, waveLimits(file)))}
        />
        <Dial
          label="Wave drawn larger by"
          value={drawnMagnification(view)}
          min={magnificationRange(view)[0]}
          max={magnificationRange(view)[1]}
          step={1}
          text={`${drawnMagnification(view)}×`}
          widest="120×"
          onChange={(magnification) =>
            file && steer((v) => clampWaveView({ ...v, magnification }, waveLimits(file)))
          }
        />
      </div>

      <div className="ui-switches">
        <Switch
          checked={view.inspiral}
          onChange={(inspiral) => file && steer((v) => withOrbit(v, { inspiral }, waveLimits(file)))}
        >
          Let the orbit shrink as the wave carries energy away
        </Switch>
        <Switch checked={sound} onChange={toggleSound}>
          Sound while the orbit runs (the pitch of two holes of {HEARD_SUNS / 2} suns each)
        </Switch>
      </div>

      <div className="warp-telemetry" role="group" aria-label="The pair and its wave">
        <span className="warp-stat">
          <small>The pair now</small>
          <strong>
            {!file
              ? '…'
              : atEnd(view)
                ? `${LAST_SEPARATION} M apart: the formulas stop here, before the last orbits and the merger`
                : `${d.toFixed(1)} M apart, each hole moving at ${holeSpeedAt(d).toFixed(2)} c`}
          </strong>
        </span>
        <span className="warp-stat">
          <small>Wavelength</small>
          <strong>{file ? `${lambda.toFixed(0)} M` : '…'}</strong>
        </span>
        <span className="warp-stat">
          <small>Orbit takes</small>
          <strong>{file ? `${(2 * lambda).toFixed(0)} M` : '…'}</strong>
        </span>
        <span className="warp-stat">
          <small>Lattice reaches out to</small>
          <strong>{file ? `${(view.extent / lambda).toFixed(1)} wavelengths` : '…'}</strong>
        </span>
        <span className="warp-stat">
          <small>True strain one wavelength above the pair</small>
          <strong>{file ? `${(100 * strainOneWavelengthUp(view, view.time)).toFixed(2)} %` : '…'}</strong>
        </span>
        <span className="warp-stat">
          <small>Pitch, for two holes of {HEARD_SUNS / 2} suns each</small>
          <strong>{file ? `${hz.toFixed(0)} Hz` : '…'}</strong>
        </span>
      </div>
    </>
  );
}

function WavePanels({ view, file, steer, fov }: PanelProps<WaveView>) {
  const set = (change: Partial<WaveView>) =>
    file && steer((v) => clampWaveView({ ...v, ...change }, waveLimits(file)));
  return (
    <>
      <div className="ui-card">
        <div className="ui-dials">
          <Dial
            label="Playback speed"
            value={view.speed}
            min={SPEED_RANGE[0]}
            max={SPEED_RANGE[1]}
            step={5}
            text={`${view.speed.toFixed(0)} M/s`}
            widest="120 M/s"
            onChange={(speed) => set({ speed })}
          />
          <Dial
            label="Cube size"
            value={view.spacing}
            min={SPACING_RANGE[0]}
            max={SPACING_RANGE[1]}
            step={1}
            text={`${view.spacing.toFixed(0)} M`}
            widest="30 M"
            onChange={(spacing) => set({ spacing })}
          />
          {fov}
        </div>
      </div>
      <div className="ui-card">
        <div className="ui-switches">
          <Switch checked={view.strainColor} onChange={(strainColor) => set({ strainColor })}>
            Colour by stretch (orange) and squeeze (blue)
          </Switch>
          <Switch checked={view.reference} onChange={(reference) => set({ reference })}>
            Undisturbed lattice, faint, for comparison
          </Switch>
          <Switch checked={view.gridSky} onChange={(gridSky) => set({ gridSky })}>
            Numbered 10° sky grid
          </Switch>
        </div>
      </div>
    </>
  );
}

export const wave: CameraModel<WaveView> = {
  roleDescription: 'gravitational wave lattice view',
  legend: WAVE_LEGEND,
  hint: 'Drag the picture to orbit the pair',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can play the orbit and watch its wave travel outward.',
  placeholder: PLACEHOLDER,
  settings: {
    fields: (v) => ({
      ...cameraFields(v), gridSky: v.gridSky, separation: v.separation, magnification: v.magnification,
      time: v.time, spacing: v.spacing, inspiral: v.inspiral, reference: v.reference,
      strainColor: v.strainColor, speed: v.speed,
    }),
    prefix: 'wave.', clamp: (view, file) => clampWaveView(view, waveLimits(file)),
  },
  fovRange: WAVE_FOV_RANGE,
  viewOf(file) {
    const view = viewOfWaveScene(file);
    if (!Object.values(poseOf(view)).flat().every(Number.isFinite)) {
      throw new Error('the camera has no position, look_at or up to steer from');
    }
    return view;
  },
  sceneFor: (base, view, width, height) => waveSceneFor(base, view, width, height),
  drag(view, dx, dy, alt, size, file) {
    const limits = waveLimits(file);
    if (alt) {
      const perPixel = view.fovDeg / Math.max(size.height, 1);
      return look(view, -dx * perPixel, dy * perPixel, limits);
    }
    const perPixel = 180 / Math.max(size.width, 1);
    return orbit(view, -dx * perPixel, dy * perPixel, limits);
  },
  zoom: (view, factor, file) => zoom(view, factor, waveLimits(file)),
  arrow: (view, dx, dy, alt, file) =>
    alt ? look(view, dx, dy, waveLimits(file)) : orbit(view, dx, dy, waveLimits(file)),
  key: (view, key) => (key === ' ' ? togglePlaying(view) : undefined),
  withFov: (view, fovDeg, file) => withFov(view, fovDeg, waveLimits(file)),
  presets: (start) =>
    wavePresetsFor(start).map((p) => ({
      name: p.name,
      description: p.description,
      apply: (view, file) => applyPreset(view, p, waveLimits(file)),
    })),
  openingNote: (start) =>
    start
      ? `From ${formatDistance(start.distance)} M away: a wave of stretch and squeeze winds outward from two orbiting black holes.`
      : 'The view the figure opens with.',
  presetsLabel: 'Views',
  readout: ({ view, file }: ControlProps<WaveView>) => (
    <span className="ui-keep warp-readout" data-keep="r = 1500 M">
      <span>{file ? `r = ${formatDistance(view.distance)} M` : 'r = … M'}</span>
    </span>
  ),
  leadControls: (props) => <WaveLead {...props} />,
  leadLegend: 'Orbit, wave and views',
  sceneControls: (props) => <WavePanels {...props} />,
  sceneLegend: 'Lattice and playback',
  debugNote: 'The dots and stand-in holes end no ray; light here is not bent.',
};
