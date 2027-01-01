// The two-black-holes demo's camera model for OrbitView: the orbit camera of
// Demo 1 around the centre of mass, sliders for the holes' separation and
// masses, and what the picture shows (live/two-black-holes.ts has the rules).

import { useId } from 'react';

import { cameraFields } from '../live/viewSettings';
import type { CameraModel, ControlProps, PanelProps } from '../live/camera';
import {
  applyPairPreset,
  clampPairView,
  lookByKey,
  PAIR_FOV_RANGE,
  pairLimits,
  type PairPicture,
  pairPresetsFor,
  pairSceneFor,
  type PairView,
  SEPARATION_RANGE,
  SHARE_RANGE,
  viewOfPairScene,
} from '../live/two-black-holes';
import { look, orbit, poseOf, withFov, zoom } from '../live/view';
import { formatDistance, KEY_LEGEND, READOUT_WIDEST } from './OrbitView';
import { Dial, Switch } from './widgets';

const PLACEHOLDER: PairView = {
  distance: 14,
  azimuthDeg: 60,
  elevationDeg: 0,
  yawDeg: 0,
  pitchDeg: 0,
  fovDeg: 45,
  flat: false,
  gridSky: false,
  separation: 2.4,
  bluePercent: 50,
  picture: 'captor',
  lineAzimuthDeg: 150,
};

const PICTURES: readonly { picture: PairPicture; label: string; description: string }[] = [
  {
    picture: 'captor',
    label: 'Colour by hole',
    description: 'Each shadow in the colour of the hole that swallowed the light: orange or blue. The colours are labels, not light.',
  },
  {
    picture: 'stars',
    label: 'As the eye sees it',
    description: 'Shadows are black: no light comes from them.',
  },
  {
    picture: 'numbered_grid',
    label: 'Numbered grid',
    description: 'A sky of numbered 10° cells instead of the stars, which shows where in the sky each bit of the picture comes from.',
  },
];

function PairLead({ view, file, steer }: ControlProps<PairView>) {
  const pictureId = useId();
  const change = (part: Partial<PairView>) => file && steer((v) => clampPairView({ ...v, ...part }, file));
  return (
    <>
      <div className="ui-dials">
        <Dial
          label="Distance between the holes"
          value={view.separation}
          min={SEPARATION_RANGE[0]}
          max={SEPARATION_RANGE[1]}
          step={0.05}
          text={`${view.separation.toFixed(2)} M`}
          widest="8.00 M"
          disabled={view.flat}
          onChange={(separation) => change({ separation })}
        />
        <Dial
          label="Blue hole’s share of the mass"
          value={view.bluePercent}
          min={SHARE_RANGE[0]}
          max={SHARE_RANGE[1]}
          step={1}
          text={`${view.bluePercent} %`}
          announce={`${view.bluePercent} % blue, ${100 - view.bluePercent} % orange`}
          widest="90 %"
          disabled={view.flat}
          onChange={(bluePercent) => change({ bluePercent })}
        />
      </div>
      <div className="ui-row">
        <span className="ui-title" id={pictureId}>
          Picture
        </span>
        <div className="ui-seg" role="group" aria-labelledby={pictureId}>
          {PICTURES.map(({ picture, label, description }) => (
            <button
              key={picture}
              type="button"
              aria-pressed={file ? view.picture === picture : false}
              title={description}
              onClick={() => change({ picture })}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
    </>
  );
}

function PairPanels({ view, file, steer, fov }: PanelProps<PairView>) {
  return (
    <div className="ui-card ui-wide">
      <div className="ui-dials">
        {fov}
        <span className="ui-row">
          <Switch
            checked={view.flat}
            onChange={(flat) => file && steer((v) => clampPairView({ ...v, flat }, file))}
          >
            Flat space (no black holes)
          </Switch>
        </span>
      </div>
    </div>
  );
}

export const twoBlackHoles: CameraModel<PairView> = {
  roleDescription: 'two black holes view',
  legend: KEY_LEGEND,
  hint: 'Drag the picture to fly around both holes',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly around the pair and move the holes.',
  placeholder: PLACEHOLDER,
  settings: {
    fields: (v) => ({
      ...cameraFields(v), flat: v.flat, separation: v.separation, bluePercent: v.bluePercent, picture: v.picture,
    }),
    choices: { picture: ['captor', 'stars', 'numbered_grid'] }, clamp: clampPairView,
  },
  fovRange: PAIR_FOV_RANGE,
  viewOf(file) {
    const view = viewOfPairScene(file);
    if (!Object.values(poseOf(view)).flat().every(Number.isFinite)) {
      throw new Error('the camera has no position, look_at or up to steer from');
    }
    return view;
  },
  sceneFor: (base, view, width, height) => pairSceneFor(base, view, width, height),
  drag(view, dx, dy, alt, size, file) {
    const limits = pairLimits(file, view);
    if (alt) {
      const perPixel = view.fovDeg / Math.max(size.height, 1);
      return look(view, -dx * perPixel, dy * perPixel, limits);
    }
    const perPixel = 180 / Math.max(size.width, 1);
    return orbit(view, -dx * perPixel, dy * perPixel, limits);
  },
  zoom: (view, factor, file) => zoom(view, factor, pairLimits(file, view)),
  arrow: (view, dx, dy, alt, file) =>
    alt ? lookByKey(view, dx, dy, file) : orbit(view, dx, dy, pairLimits(file, view)),
  withFov: (view, fovDeg, file) => withFov(view, fovDeg, pairLimits(file, view)),
  presets: (start) => pairPresetsFor(start).map((p) => ({ ...p, apply: (view, file) => applyPairPreset(view, p, file) })),
  openingNote: (start) =>
    start
      ? `From the side, ${formatDistance(start.distance)} M away: outside each shadow is an “eyebrow”, a second image of the other hole.`
      : 'The view the figure opens with.',
  presetsLabel: 'Views',
  readout: ({ view, file }: ControlProps<PairView>) => (
    <span className="ui-keep warp-readout" data-keep={READOUT_WIDEST}>
      <span>
        {file ? `${view.flat ? 'flat space, ' : ''}r = ${formatDistance(view.distance)} M` : 'r = … M'}
      </span>
    </span>
  ),
  leadControls: (props) => <PairLead {...props} />,
  leadLegend: 'The two holes, picture and views',
  sceneControls: (props) => <PairPanels {...props} />,
  sceneLegend: 'Field of view and gravity',
};
