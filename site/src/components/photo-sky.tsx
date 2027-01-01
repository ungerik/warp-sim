// Demo 1 with a sky of the reader's choice: the stars, a picture the site
// offers, the reader's own photo or 360° panorama (a file, or a drop onto the
// figure), or the webcam. A camera model over OrbitView's `blackHole`, so
// flying around works as before; the picture is one more field of the view,
// and choosing one is a revision of the scene like any other move.
//
//   Sky  [Stars] [Desert panorama] [Desert photo] [Your picture…]  [Webcam]  [Save picture]
//   [x] It is a 360° panorama     (only with the reader's own picture)
//   Choose a photo … Your picture stays on this device …
//
// Where the reader's picture goes, and that it goes nowhere else:
// live/sky-photo.ts. The webcam runs only after a click, and stops at the
// next one, when another sky is chosen, when a picture is saved, when the
// whole figure is out of view or has failed, and when the page is hidden or
// left; its last frame stays as the sky. It stays on, its button saying so,
// while no frame of it is read: with the picture scrolled out of view but
// the controls below it still in view, and behind the numbered grid. Its
// picture is live again when the reader scrolls back or switches the grid
// off.

import { useCallback, useContext, useEffect, useRef, useState } from 'react';

import type { CameraModel, ControlProps } from '../live/camera';
import { capturing, type CapturingEngine } from '../live/capture';
import { wasmEngine } from '../live/engine';
import {
  BUILT_IN,
  builtInUrl,
  facing,
  PictureError,
  photoSceneFor,
  type PhotoView,
  type PictureStore,
  type ReadPicture,
  readPicture,
  type SkyPicture,
  takeFrame,
  wasmStore,
} from '../live/sky-photo';
import { PageQuery, updateQuery, writeFields } from '../settings';
import { blackHole } from './OrbitView';
import { Switch } from './widgets';
import './photo-sky.css';

/** Said beside the control, always. */
export const PRIVACY_NOTE =
  'Your picture stays on this device: it is never uploaded or stored, and it is gone when you close the page.';

/** Webcam frames a second at most: each is a new picture for the renderer. */
const WEBCAM_FPS = 15;

/** The longest a save waits for the picture to be traced in full. */
const SAVE_TIMEOUT_MS = 30_000;

/** The name a saved picture is offered under. */
export const SAVED_NAME = 'warp-sim-black-hole.png';

/** Offers `blob` as a download: it is written where the reader's browser saves files. */
function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

export interface PhotoSkyProps extends ControlProps<PhotoView> {
  engine: CapturingEngine;
  /** For tests: where the pictures go instead of the renderer. */
  store?: () => Promise<PictureStore>;
}

export function PhotoSkyControls({
  view,
  steer,
  tick,
  live,
  usable,
  scene,
  file,
  engine,
  store = wasmStore,
}: PhotoSkyProps) {
  const root = useRef<HTMLDivElement>(null);
  const picker = useRef<HTMLInputElement>(null);
  /** The reader's own picture and its file, so its button goes back to it. */
  const [own, setOwn] = useState<{ picture: SkyPicture; file: Blob } | undefined>(undefined);
  const [reading, setReading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState('');
  const [camera, setCamera] = useState<'off' | 'starting' | 'on'>('off');
  /** Ends the webcam; set while it is starting or on. */
  const stopCamera = useRef<(() => void) | undefined>(undefined);
  /** Counts the reader's choices: a slower earlier one does not overtake a later. */
  const choice = useRef(0);
  /** What the listeners and the webcam's loop, set up once, need of the last render. */
  const latest = useRef({ steer, tick, live, usable, scene, gridSky: false });
  latest.current = { steer, tick, live, usable, scene, gridSky: view.gridSky };
  /**
   * The numbered grid that was on when the webcam was asked for: its picture
   * replaces that one. A grid switched on since covers it.
   */
  const replacesGrid = useRef(false);
  if (!view.gridSky) replacesGrid.current = false;

  const shown = view.gridSky ? undefined : view.picture;
  const showsOwn = own !== undefined && !shown?.builtIn && shown?.asset === own.picture.asset;

  /** Changes the sky alone: the camera stays where the reader has it. */
  const swap = (picture: SkyPicture | undefined) => steer((v) => ({ ...v, gridSky: false, picture }));

  /** A new choice: ends the webcam and the choice before. Its number. */
  const begin = useCallback(() => {
    stopCamera.current?.();
    setProblem('');
    setReading(false);
    return ++choice.current;
  }, []);

  /** Turns to the picture `load` gives, unless the reader chose another meanwhile. */
  const choose = useCallback(
    async (load: () => Promise<ReadPicture & { own?: Blob }>, elevationDeg?: number, restore = false) => {
      const mine = begin();
      setReading(true);
      try {
        const chosen = await load();
        if (mine !== choice.current) return;
        chosen.keep();
        if (chosen.own) setOwn({ picture: chosen.picture, file: chosen.own });
        const same = (v: PhotoView) => ({ ...v, picture: chosen.picture });
        // A restored sky is no move of the reader's: the preset stays pressed.
        if (!restore) latest.current.steer((v) => facing(v, chosen.picture, elevationDeg));
        else if (!latest.current.tick(same)) latest.current.steer(same);
      } catch (err) {
        if (mine !== choice.current) return;
        setProblem(err instanceof PictureError ? err.message : 'The picture could not be loaded.');
      } finally {
        if (mine === choice.current) setReading(false);
      }
    },
    [begin],
  );

  /** `projection`: what the reader said of this file before. */
  const chooseFile = useCallback(
    (picked: Blob, projection?: SkyPicture['projection']) =>
      choose(async () => {
        const { picture, keep } = await readPicture(picked, await store());
        return { picture: { ...picture, projection: projection ?? picture.projection }, keep, own: picked };
      }),
    [choose, store],
  );

  const chooseBuiltIn = ({ id, asset, projection, elevationDeg }: (typeof BUILT_IN)[number], restore = false) =>
    choose(async () => {
      const reply = await fetch(builtInUrl(asset));
      if (!reply.ok) throw new PictureError(`The site did not send the picture (HTTP ${reply.status}).`);
      const { picture, keep } = await readPicture(await reply.blob(), await store());
      return { picture: { ...picture, projection, builtIn: id }, keep };
    }, elevationDeg, restore);

  // The URL may name only the site's pictures. Load one through the normal
  // asset store, keeping the shared camera instead of turning to face it.
  const query = useContext(PageQuery);
  const restored = useRef(false);
  useEffect(() => {
    if (!query || !usable || reading) return;
    if (!restored.current) {
      restored.current = true;
      const picture = BUILT_IN.find((p) => p.id === query.get('sky'));
      if (picture) {
        void chooseBuiltIn(picture, true);
        return;
      }
    }
    if (problem) return; // A failed download should be retryable by reloading the URL.
    const sky = view.picture?.builtIn ?? 'stars';
    updateQuery('sky', (params) => writeFields(params, '', { sky: 'stars' }, { sky }));
  }, [query, usable, view.picture, reading, problem]);

  // A picture dropped onto the figure. Elsewhere on the page the browser
  // does with a file what it always does.
  useEffect(() => {
    const figure = root.current?.closest('figure');
    if (!figure) return;
    const holdsFile = (e: DragEvent) => e.dataTransfer?.types.includes('Files') ?? false;
    const mark = (on: boolean) => figure.toggleAttribute('data-dropping', on);
    const over = (e: DragEvent) => {
      if (!holdsFile(e)) return;
      e.preventDefault();
      mark(latest.current.usable ?? false);
    };
    const leave = (e: DragEvent) => {
      if (!(e.relatedTarget instanceof Node && figure.contains(e.relatedTarget))) mark(false);
    };
    const drop = (e: DragEvent) => {
      if (!holdsFile(e)) return;
      e.preventDefault();
      mark(false);
      const dropped = e.dataTransfer?.files[0];
      if (dropped && latest.current.usable) void chooseFile(dropped);
    };
    figure.addEventListener('dragover', over);
    figure.addEventListener('dragleave', leave);
    figure.addEventListener('drop', drop);
    return () => {
      figure.removeEventListener('dragover', over);
      figure.removeEventListener('dragleave', leave);
      figure.removeEventListener('drop', drop);
    };
  }, [chooseFile]);

  const startCamera = async () => {
    begin();
    const video = document.createElement('video');
    let stream: MediaStream | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let ended = false;
    const release = () => stream?.getTracks().forEach((track) => track.stop());
    const stop = () => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      release();
      video.srcObject = null;
      stopCamera.current = undefined;
      setCamera('off');
    };
    const fail = (err: unknown, otherwise: string) => {
      stop();
      setProblem(err instanceof PictureError ? err.message : otherwise);
    };
    stopCamera.current = stop;
    replacesGrid.current = latest.current.gridSky;
    setCamera('starting');
    try {
      if (!navigator.mediaDevices?.getUserMedia) {
        throw new PictureError('This browser offers no webcam to this page.');
      }
      const pictures = await store();
      if (ended) return;
      stream = await navigator.mediaDevices.getUserMedia({
        audio: false,
        video: { facingMode: 'user', width: { ideal: 960 } },
      });
      // Given up while the browser was asking: the camera goes off again.
      if (ended) {
        release();
        return;
      }
      // The camera was unplugged, or the permission taken back.
      stream.getTracks().forEach((track) => track.addEventListener('ended', stop));
      video.muted = true;
      video.playsInline = true;
      video.srcObject = stream;
      await video.play();
      if (ended) return;
      setCamera('on');
      let first = true;
      const next = () => {
        if (ended) return;
        const began = performance.now();
        // No frame is read that would not be seen: with the picture out of
        // view, or behind the numbered grid.
        const { live, gridSky } = latest.current;
        const seen = live && !(gridSky && !replacesGrid.current);
        if (seen && video.videoWidth > 0) {
          try {
            const picture = takeFrame(video, pictures);
            if (first) latest.current.steer((v) => facing(v, picture));
            else if (!latest.current.tick((v) => ({ ...v, picture }))) stop();
            first = false;
          } catch (err) {
            fail(err, 'The webcam was switched off: its picture could not be read.');
          }
        }
        if (!ended) timer = setTimeout(next, Math.max(0, 1000 / WEBCAM_FPS - (performance.now() - began)));
      };
      next();
    } catch (err) {
      if (ended) return;
      const refused = err instanceof DOMException && err.name === 'NotAllowedError';
      fail(
        err,
        refused
          ? 'The webcam stays off: the browser was not allowed to use it.'
          : 'No webcam could be started.',
      );
    }
  };

  // The camera is never on with the button that stops it out of reach: it
  // stops when the figure fails or leaves the view as a whole, when the page
  // is hidden or left, and with these controls.
  useEffect(() => {
    if (!usable) stopCamera.current?.();
  }, [usable]);
  useEffect(() => {
    const stop = () => stopCamera.current?.();
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => !entry.isIntersecting)) stop();
    });
    const figure = root.current?.closest('figure');
    if (figure) observer.observe(figure);
    const hidden = () => {
      if (document.hidden) stop();
    };
    document.addEventListener('visibilitychange', hidden);
    window.addEventListener('pagehide', stop);
    return () => {
      observer.disconnect();
      document.removeEventListener('visibilitychange', hidden);
      window.removeEventListener('pagehide', stop);
      stop();
    };
  }, []);

  /** The view and rendered scene being traced now, which `view` follows a render later. */
  const viewNow = () => {
    let now: PhotoView | undefined;
    latest.current.tick((v) => (now = v));
    return JSON.stringify([now, latest.current.scene?.()]);
  };

  const save = async () => {
    // A webcam's picture is never complete: its last frame is saved.
    stopCamera.current?.();
    setSaving(true);
    setProblem('');
    const end = performance.now() + SAVE_TIMEOUT_MS;
    const wanted = viewNow();
    let problem = 'The picture could not be saved. Keep it in view until it is complete, then try again.';
    let picture: Blob | undefined;
    try {
      while (!(picture = await engine.capture()) && latest.current.live && performance.now() < end) {
        await new Promise((next) => setTimeout(next, 50));
        // Another view is not the picture the reader asked for.
        if (viewNow() !== wanted) {
          problem = 'The view changed before its picture was complete, so nothing was saved. Try again.';
          break;
        }
      }
    } catch {
      // The GPU failed: the figure says so.
    }
    if (picture) download(picture, SAVED_NAME);
    else setProblem(problem);
    setSaving(false);
  };

  return (
    <div ref={root} className="warp-photo-sky">
      <div className="ui-row">
        <span className="ui-title" id="photo-sky-label">
          Sky
        </span>
        <div className="ui-seg" role="group" aria-labelledby="photo-sky-label">
          <button
            type="button"
            aria-pressed={file !== undefined && !shown && !view.gridSky}
            onClick={() => {
              begin();
              swap(undefined);
            }}
          >
            Stars
          </button>
          {BUILT_IN.map((picture) => (
            <button
              key={picture.id}
              type="button"
              aria-pressed={shown?.asset === picture.asset && !showsOwn}
              onClick={() => void chooseBuiltIn(picture)}
            >
              {picture.label}
            </button>
          ))}
          <button
            type="button"
            aria-pressed={showsOwn}
            // The first click picks a file, a later one goes back to it (the
            // renderer keeps only the newest pictures, so it is read again).
            onClick={() =>
              own && !showsOwn ? void chooseFile(own.file, own.picture.projection) : picker.current?.click()
            }
          >
            Your picture…
          </button>
        </div>
        <input
          ref={picker}
          type="file"
          accept="image/*"
          hidden
          aria-label="Choose a picture for the sky"
          onChange={(e) => {
            const picked = e.target.files?.[0];
            // So the same file can be picked again.
            e.target.value = '';
            if (picked) void chooseFile(picked);
          }}
        />
        <button
          type="button"
          className="ui-btn"
          aria-pressed={camera !== 'off'}
          // It can be stopped while the picture is out of view, not started.
          disabled={!live && camera === 'off'}
          onClick={() => (stopCamera.current ? stopCamera.current() : void startCamera())}
        >
          {camera === 'on' ? 'Stop webcam' : camera === 'starting' ? 'Starting webcam…' : 'Webcam'}
        </button>
        <button type="button" className="ui-btn ui-push" disabled={!live || saving} onClick={() => void save()}>
          {saving ? 'Saving…' : 'Save picture'}
        </button>
      </div>
      {showsOwn && (
        <div className="ui-row">
          <Switch
            checked={shown.projection === 'panorama'}
            onChange={(on) => {
              const picture: SkyPicture = { asset: shown.asset, projection: on ? 'panorama' : 'mirrored' };
              setOwn({ ...own, picture });
              swap(picture);
            }}
          >
            It is a 360° panorama
          </Switch>
        </div>
      )}
      <p className="ui-note">
        {reading ? 'Reading the picture… ' : 'Choose a photo or a 360° panorama, or drop one onto the picture. '}
        {PRIVACY_NOTE}
      </p>
      <p className="ui-note warp-photo-problem" role="status">
        {problem}
      </p>
    </div>
  );
}

/** The engine Demo 1 starts its view with, whose picture can be saved. */
export const photoEngine = capturing(wasmEngine);

// Demo 1's moves take any view that extends its own and keep the fields
// they do not know, the picture among them (view.ts is generic over it).
const orbiting = blackHole as unknown as CameraModel<PhotoView>;

/** Demo 1's camera with a sky of the reader's choice. */
export const photoBlackHole: CameraModel<PhotoView> = {
  ...orbiting,
  settings: {
    ...orbiting.settings!,
    fields(view) {
      // Turning automatically to a private picture isn't a shared camera
      // move. A later drag or zoom is still the reader's to share.
      const { picture, azimuthDeg, elevationDeg, yawDeg, pitchDeg } = view;
      if (picture && !picture.builtIn && azimuthDeg === -90 && elevationDeg === 0 && yawDeg === 0 && pitchDeg === 0) {
        const { distance, fovDeg, flat, gridSky } = view;
        return { distance, fovDeg, flat, gridSky };
      }
      return orbiting.settings!.fields(view);
    },
  },
  sceneFor: photoSceneFor,
  leadLegend: 'Views, position and sky',
  presetsLabel: 'View',
  // Last in the group under the picture, not first (`leadControls`): the
  // views and the drag hint stay on the first screen of a laptop.
  leadNote: (props) => <PhotoSkyControls {...props} engine={photoEngine} />,
};
