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
// figure scrolls out of view, and when the page is hidden or left; its last
// frame stays as the sky. The numbered grid only covers it: the webcam stays
// on behind it, its button says so, and its picture is live again when the
// grid is switched off.

import { useCallback, useEffect, useRef, useState } from 'react';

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
  type SkyPicture,
  takeFile,
  takeFrame,
  wasmStore,
} from '../live/sky-photo';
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

export function PhotoSkyControls({ view, file, steer, tick, live, engine, store = wasmStore }: PhotoSkyProps) {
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
  const latest = useRef({ steer, tick, live, gridSky: false, usable: false });
  latest.current = { steer, tick, live, gridSky: view.gridSky, usable: file !== undefined };

  const shown = view.gridSky ? undefined : view.picture;
  const showsOwn = own !== undefined && shown?.asset === own.picture.asset;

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
    async (load: () => Promise<{ picture: SkyPicture; own?: Blob }>, elevationDeg?: number) => {
      const mine = begin();
      setReading(true);
      try {
        const chosen = await load();
        if (mine !== choice.current) return;
        if (chosen.own) setOwn({ picture: chosen.picture, file: chosen.own });
        latest.current.steer((v) => facing(v, chosen.picture, elevationDeg));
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
        const taken = await takeFile(picked, await store());
        return { picture: { ...taken, projection: projection ?? taken.projection }, own: picked };
      }),
    [choose, store],
  );

  const chooseBuiltIn = ({ asset, projection, elevationDeg }: (typeof BUILT_IN)[number]) =>
    choose(async () => {
      const reply = await fetch(builtInUrl(asset));
      if (!reply.ok) throw new PictureError(`The site did not send the picture (HTTP ${reply.status}).`);
      return { picture: { ...(await takeFile(await reply.blob(), await store())), projection } };
    }, elevationDeg);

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
      mark(latest.current.usable);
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
    stopCamera.current = stop;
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
        // Behind the numbered grid no frame is read: none would be seen.
        if (video.videoWidth > 0 && (first || !latest.current.gridSky)) {
          const picture = takeFrame(video, pictures);
          if (first) latest.current.steer((v) => facing(v, picture));
          else if (!latest.current.tick((v) => ({ ...v, picture }))) stop();
          first = false;
        }
        if (!ended) timer = setTimeout(next, Math.max(0, 1000 / WEBCAM_FPS - (performance.now() - began)));
      };
      next();
    } catch (err) {
      if (ended) return;
      stop();
      setProblem(
        err instanceof PictureError
          ? err.message
          : err instanceof DOMException && err.name === 'NotAllowedError'
            ? 'The webcam stays off: the browser was not allowed to use it.'
            : 'No webcam could be started.',
      );
    }
  };

  // The camera is never on with the figure out of sight: it stops when the
  // picture leaves the view, when the page is hidden or left, and with these
  // controls.
  useEffect(() => {
    if (!live) stopCamera.current?.();
  }, [live]);
  useEffect(() => {
    const stop = () => stopCamera.current?.();
    const hidden = () => {
      if (document.hidden) stop();
    };
    document.addEventListener('visibilitychange', hidden);
    window.addEventListener('pagehide', stop);
    return () => {
      document.removeEventListener('visibilitychange', hidden);
      window.removeEventListener('pagehide', stop);
      stop();
    };
  }, []);

  const save = async () => {
    // A webcam's picture is never complete: its last frame is saved.
    stopCamera.current?.();
    setSaving(true);
    setProblem('');
    const end = performance.now() + SAVE_TIMEOUT_MS;
    let picture: Blob | undefined;
    try {
      while (!(picture = await engine.capture()) && latest.current.live && performance.now() < end) {
        await new Promise((next) => setTimeout(next, 50));
      }
    } catch {
      // The GPU failed: the figure says so.
    }
    if (picture) download(picture, SAVED_NAME);
    else setProblem('The picture could not be saved. Keep it in view until it is complete, then try again.');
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
          disabled={!live}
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
  sceneFor: photoSceneFor,
  leadLegend: 'Views, position and sky',
  presetsLabel: 'View',
  // Last in the group under the picture, not first (`leadControls`): the
  // views and the drag hint stay on the first screen of a laptop.
  leadNote: (props) => <PhotoSkyControls {...props} engine={photoEngine} />,
};
