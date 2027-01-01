// Showcase Demo 2, the Interstellar view: a spinning black hole with a thin
// accretion disk, the kind of image the film Interstellar became famous
// for, and how the film's images were made. The camera is Demo 1's
// (OrbitView's `blackHole`), with two dials of the scene's own: the hole's
// spin and the disk's look, the film's (no Doppler or gravitational shifts)
// or the physical one. disk.ts has the rules; the renderer's disk is
// crates/render/shaders/accretion_disk.wgsl ("The accretion disk").
//
// The section is self-contained so the page that shows it is one line:
// <InterstellarSection />.

import { useId } from 'react';

import { cameraFields } from '../live/viewSettings';
import type { CameraModel, ControlProps, PanelProps } from '../live/camera';
import {
  DISK_FOV_RANGE,
  type DiskView,
  diskLimits,
  diskPresetsFor,
  diskSceneFor,
  FILM_SPIN,
  iscoRadius,
  SPIN_RANGE,
  viewOfDiskScene,
  withSpin,
} from '../live/disk';
import { applyPreset, clampView, look, orbit, poseOf, withFov, zoom } from '../live/view';
import { blackHole, formatDistance, OrbitView, READOUT_WIDEST } from './OrbitView';
import { Dial } from './widgets';

/** What the controls show before the scene file is loaded: their place, disabled. */
const PLACEHOLDER: DiskView = {
  distance: 74.1,
  azimuthDeg: -90,
  elevationDeg: 3.44,
  yawDeg: 0,
  pitchDeg: 0,
  fovDeg: 16,
  flat: false,
  gridSky: false,
  spin: FILM_SPIN,
  filmLook: true,
};

/** The spin readout's widest text. */
const SPIN_WIDEST = '0.00';

/** The hole's spin beside the camera's field of view: one card. */
function DiskPanels({ view, file, steer, fov }: PanelProps<DiskView>) {
  const isco = iscoRadius(view.spin);
  return (
    <div className="ui-card ui-wide">
      <div className="ui-dials">
        <Dial
          label="Spin a/M"
          value={view.spin}
          min={SPIN_RANGE[0]}
          max={SPIN_RANGE[1]}
          step={0.01}
          text={view.spin.toFixed(2)}
          announce={`a/M = ${view.spin.toFixed(2)}, the disk's inner edge at ${isco.toFixed(2)} M`}
          widest={SPIN_WIDEST}
          onChange={(spin) => file && steer((v) => withSpin(v, spin, file))}
        />
        {fov}
      </div>
    </div>
  );
}

/** The look the figure is about: the film's, or what physics says. Under the picture, first. */
function DiskLookControls({ view, file, steer }: ControlProps<DiskView>) {
  const lookName = useId();
  const setLook = (filmLook: boolean) => file && steer((v) => clampView({ ...v, filmLook }, diskLimits(file, v.spin)));
  return (
    <span role="radiogroup" aria-label="How the disk looks" className="ui-seg ui-seg-lead">
      <label>
        <input type="radio" name={lookName} checked={view.filmLook} onChange={() => setLook(true)} />
        As in the film (no shifts)
      </label>
      <label>
        <input type="radio" name={lookName} checked={!view.filmLook} onChange={() => setLook(false)} />
        As physics says (Doppler and gravitational shifts)
      </label>
    </span>
  );
}

/** Demo 2's camera: Demo 1's orbit camera around a spinning hole with a disk. */
export const interstellar: CameraModel<DiskView> = {
  roleDescription: 'black hole with accretion disk view',
  legend: blackHole.legend,
  hint: 'Drag the picture to fly around the disk',
  debugNote:
    'Rays that cross the disk are classed as accretion disk; they still continue through it to collect light from later crossings and the sky behind.',
  unsupportedNote:
    'In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly around it, spin the hole and switch the shifts on.',
  placeholder: PLACEHOLDER,
  settings: {
    fields: (v) => ({ ...cameraFields(v), spin: v.spin, filmLook: v.filmLook }),
    prefix: 'disk.', clamp: (view, file) => withSpin(view, view.spin, file),
  },
  fovRange: DISK_FOV_RANGE,
  viewOf(file) {
    const view = viewOfDiskScene(file);
    if (!Object.values(poseOf(view)).flat().every(Number.isFinite)) {
      throw new Error('the camera has no position, look_at or up to steer from');
    }
    return view;
  },
  sceneFor: (base, view, width, height) => diskSceneFor(base, view, width, height),
  drag(view, dx, dy, alt, size, file) {
    const limits = diskLimits(file, view.spin);
    if (alt) {
      const perPixel = view.fovDeg / Math.max(size.height, 1);
      return look(view, -dx * perPixel, dy * perPixel, limits);
    }
    const perPixel = 180 / Math.max(size.width, 1);
    return orbit(view, -dx * perPixel, dy * perPixel, limits);
  },
  zoom: (view, factor, file) => zoom(view, factor, diskLimits(file, view.spin)),
  arrow: (view, dx, dy, alt, file) =>
    alt ? look(view, dx, dy, diskLimits(file, view.spin)) : orbit(view, dx, dy, diskLimits(file, view.spin)),
  withFov: (view, fovDeg, file) => withFov(view, fovDeg, diskLimits(file, view.spin)),
  presets: (start) =>
    diskPresetsFor(start).map((p) => ({
      name: p.name,
      description: p.description,
      apply: (view, file) => applyPreset(view, p, diskLimits(file, view.spin)),
    })),
  openingNote: (start) =>
    start
      ? `The film’s camera: ${formatDistance(start.distance)} M from the hole, ${start.elevationDeg.toFixed(2)}° above the disk.`
      : 'The view the figure opens with.',
  readout: ({ view, file }: ControlProps<DiskView>) => (
    <span className="ui-keep warp-readout" data-keep={READOUT_WIDEST}>
      <span>{file ? `r = ${formatDistance(view.distance)} M` : 'r = … M'}</span>
    </span>
  ),
  sceneControls: (props) => <DiskPanels {...props} />,
  sceneLegend: 'The black hole and its disk',
  leadControls: (props) => <DiskLookControls {...props} />,
  leadLegend: 'The look and the views',
};

const DNGR_PAPER = 'https://arxiv.org/abs/1502.03808';
const DNGR_DOI = 'https://doi.org/10.1088/0264-9381/32/6/065001';

/** The Interstellar figure and how the film's images were made. */
export function InterstellarSection() {
  return (
    <section aria-labelledby="interstellar" className="warp-interstellar">
      <h2 id="interstellar">The Interstellar view: a disk around a spinning hole</h2>
      <p>
        The black hole of the film <i>Interstellar</i> (2014) is the image most people now picture when they hear the
        words. Here is the same kind of hole with a thin disk of gas around it, seen from the film&rsquo;s camera
        position.
      </p>
      <OrbitView
        scene="demo/interstellar.json"
        poster="demo/interstellar.png"
        width={1280}
        height={720}
        model={interstellar}
        alt="A black shadow with a thin glowing disk across its middle, cream white where it is brightest and orange where it fades; the far side of the disk is bent up over the top of the shadow and down under its bottom, and a thin bright ring hugs the shadow's edge."
        caption={
          <>
            At first, the film&rsquo;s Kerr black hole of spin a/M = 0.6 with a thin disk from its innermost stable
            orbit (3.83 M at this spin; the spin slider moves it) out to 20 M, glowing as a 4500 K blackbody like the
            film&rsquo;s. The film look leaves out the shifts of colour and brightness, as the film did; switch to
            physics to see them. Both looks are colour-graded like the film&rsquo;s frames. The disk is a{' '}
            <strong>preview</strong>: the same ray-tracing and equatorial-crossing code was checked against the f64
            oracle on this opening configuration (spin a/M = 0.6 from the film&rsquo;s camera,{' '}
            <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">validation page</a>), while
            other spins and cameras and the disk&rsquo;s colours, brightness, procedural streaks and unshifted film look
            are unchecked GPU-only layers. The still shown until your GPU takes over is the same view rendered by{' '}
            <code>warp-sim render</code>.
          </>
        }
      />
      <p>
        The hole spins at the film&rsquo;s a/M = 0.6, the gas orbits in its equatorial plane, and the camera stands
        74.1 M away and 3.44° above the disk. Every pixel is again a light ray traced back from the camera through the
        hole&rsquo;s curved spacetime; where it passes through the disk, it picks up the disk&rsquo;s glow.
      </p>
      <h3>Why the disk wraps over and under the hole</h3>
      <p>
        The disk is flat, and we see it almost edge on. The band across the middle of the picture is the near side of
        the disk, passing in front of the hole. The arch over the top is the far side, which is really behind the hole:
        its light leaves the disk&rsquo;s top face, is bent over the top of the hole and down towards the camera. The
        arch under the bottom is the same far side seen from below: light from the disk&rsquo;s bottom face, bent under
        the hole and up to the camera. Closer to the shadow there is a thin third image, from light that circled the
        hole once before it escaped, and in principle infinitely many more, each thinner than the last (
        <a href={DNGR_PAPER}>James et al. 2015</a>, section 4.1.1). Spin the hole up and the shadow&rsquo;s left edge
        flattens, the disk&rsquo;s inner edge moves in towards the shadow, and the thin images crowd along the flat
        edge.
      </p>
      <h3>What the film left out</h3>
      <p>
        The gas in the disk orbits fast: in the film&rsquo;s geometry the left side moves towards the camera and the
        right side away, at about 0.55 times the speed of light. Light from the left is shifted to the blue and
        brightened, light from the right shifted to the red and dimmed, by factors of about 1.5 and 0.4 once the roughly
        20 % gravitational redshift is included (<a href={DNGR_PAPER}>James et al. 2015</a>, section 4.1.2). The disk
        truly looks lopsided: one side blazing, the other nearly gone. Christopher Nolan and the visual-effects
        supervisor Paul Franklin chose to leave these shifts out, so the audience would see a symmetric disk, and to
        slow the hole&rsquo;s spin from almost the maximum, which the story needed for its huge time dilation, to a/M =
        0.6, because the flattened shadow and the crowded images along its edge would have confused a mass audience
        (section 4.1.1). Switch the figure to physics to see what they removed.
      </p>
      <h3>How the film&rsquo;s images were made</h3>
      <p>
        The visual-effects company Double Negative wrote a renderer for the film with the physicist Kip Thorne, the{' '}
        <strong>Double Negative Gravitational Renderer (DNGR)</strong>, and described it afterwards in a peer-reviewed
        paper: Oliver James, Eugénie von Tunzelmann, Paul Franklin and Kip S. Thorne, &ldquo;Gravitational lensing by
        spinning black holes in astrophysics, and in the movie <i>Interstellar</i>&rdquo;,{' '}
        <a href={DNGR_DOI}>Classical and Quantum Gravity 32, 065001 (2015)</a>, free at{' '}
        <a href={DNGR_PAPER}>arXiv:1502.03808</a>.
      </p>
      <ul>
        <li>
          <strong>Beams, not rays.</strong> DNGR traced each pixel back from the camera through the Kerr spacetime (in
          Boyer-Lindquist coordinates), as this page does, but it carried a small bundle of rays around each one and
          evolved the bundle&rsquo;s cross-section with the equation of geodesic deviation. A pixel then sampled the
          patch of sky or disk its bundle covered instead of a single point, which kept the 23-million-pixel IMAX frames
          free of flicker where the lensing stretches the sky most (sections 1.2, 2.2).
        </li>
        <li>
          <strong>An artist&rsquo;s disk.</strong> The disk was made by Double Negative&rsquo;s artists, not computed
          from the equations of accretion: physically thin, marginally optically thick, no longer accreting, cooled to a
          uniform 4500 K and glowing as a blackbody. There were three versions, an infinitely thin disk painted from an
          artist&rsquo;s image, a 3D volume of about 17 million voxels, and a close-up disk with detailed texture
          rendered in a modified commercial renderer (sections 4.1.1, 4.3.2 and appendix A.6). The disk here follows the
          first: a thin glowing sheet at 4500 K.
        </li>
        <li>
          <strong>A camera&rsquo;s glow.</strong> Audiences expect images filmed through a real lens, so the team
          measured the point-spread function of the 35 mm and 65 mm IMAX lenses with HDR photography and convolved the
          frames with it, adding the soft &ldquo;veiling flare&rdquo; that gives the film&rsquo;s disk its haze (section
          4.3.1). This page adds no lens flare.
        </li>
        <li>
          <strong>CPU hours.</strong> DNGR is about 40,000 lines of C++ and used no GPUs; one IMAX frame took from 30
          minutes to several hours on 10 CPU cores of Double Negative&rsquo;s render farm (sections 1.1 and appendix
          A.5). This page traces about a million rays per picture on your own graphics card, in single precision, a few
          times a second.
        </li>
      </ul>
      <p>
        What this page does differently: one ray per pixel and no beams, so the thinnest images alias where a pixel is
        wider than they are; Kerr-Schild coordinates, which go smoothly through the horizon, instead of Boyer-Lindquist;
        a procedural disk texture and star field instead of the film&rsquo;s artwork and star catalogue; and the shifts
        on demand. The paper&rsquo;s own figures, Figure 13 (a disk of paint swatches, to follow each part of the disk
        into its images) and Figure 15 (the film&rsquo;s disk without and with the shifts), are worth opening next to
        this one.
      </p>
    </section>
  );
}
