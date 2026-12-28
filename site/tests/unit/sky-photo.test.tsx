// The photo sky without a browser's decoder or a GPU: how a picture's shape
// decides its size and its projection, how it gets into the scene, that the
// built-in pictures are the files the site ships, and the moments a browser
// test cannot time: the webcam's off switch and what it shows when, a
// picture overtaken by the next choice, and when a picture can be saved.
// Choosing, dropping, saving and the network: tests/e2e/photo-sky.spec.ts.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { photoBlackHole, PhotoSkyControls, PRIVACY_NOTE } from '../../src/components/photo-sky';
import { NO_WORLD } from '../../src/live/camera';
import { capturing, type CapturingEngine } from '../../src/live/capture';
import {
  BUILT_IN,
  facing,
  guessProjection,
  keptSize,
  MAX_PIXELS,
  MAX_SIDE,
  photoSceneFor,
  type PhotoView,
  type PictureStore,
} from '../../src/live/sky-photo';
import { type SceneFile, sceneFor, viewOfScene } from '../../src/live/view';
import { FakeEngine, settle } from './fakes';
import { intersect } from './setup';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const read = (path: string) => readFileSync(join(site, path));
const base = JSON.parse(read('public/demo/black-hole.json').toString()) as SceneFile;
const opening: PhotoView = viewOfScene(base);

describe('a picture', () => {
  it('is kept at its own size up to the limits, and in its shape beyond them', () => {
    expect(keptSize(4032, 3024)).toEqual([4032, 3024]);
    for (const [w, h] of [
      [12000, 6000],
      [30000, 10],
      [10, 30000],
      [9000, 9000],
    ]) {
      const [width, height] = keptSize(w, h);
      expect(width * height).toBeLessThanOrEqual(MAX_PIXELS);
      expect(Math.max(width, height)).toBeLessThanOrEqual(MAX_SIDE);
      expect(Math.min(width, height)).toBeGreaterThanOrEqual(1);
      if (Math.min(w, h) > 100) expect(width / height).toBeCloseTo(w / h, 2);
    }
  });

  it('is taken for a panorama when it is twice as wide as high, and only then', () => {
    expect(guessProjection(6000, 3000)).toBe('panorama');
    expect(guessProjection(5760, 2868)).toBe('panorama');
    // Portrait, 4:3, 16:9, 2.35:1 film.
    for (const [w, h] of [
      [3024, 4032],
      [4032, 3024],
      [1920, 1080],
      [2350, 1000],
    ]) {
      expect(guessProjection(w, h)).toBe('mirrored');
    }
  });

  it('is the sky of the scene, except behind the numbered grid', () => {
    const picture = { asset: 'ab'.repeat(32), projection: 'mirrored' } as const;
    const plain = JSON.parse(sceneFor(base, opening, 640, 360));
    const scene = JSON.parse(photoSceneFor(base, { ...opening, picture }, 640, 360));
    expect(scene.sky.pattern).toEqual({ image: picture });
    // Nothing else of the scene changes.
    expect({ ...scene, sky: { ...scene.sky, pattern: plain.sky?.pattern } }).toEqual({
      ...plain,
      sky: { ...plain.sky, pattern: plain.sky?.pattern },
    });
    expect(photoSceneFor(base, opening, 640, 360)).toBe(sceneFor(base, opening, 640, 360));
    const grid = { ...opening, picture, gridSky: true };
    expect(photoSceneFor(base, grid, 640, 360)).toBe(sceneFor(base, grid, 640, 360));
  });

  it('stays the sky while the reader flies, and through the view presets', () => {
    const picture = { asset: 'ab'.repeat(32), projection: 'panorama' } as const;
    const view = facing({ ...opening, yawDeg: 20, gridSky: true }, picture);
    expect(view).toMatchObject({ azimuthDeg: -90, yawDeg: 0, gridSky: false, distance: opening.distance, fovDeg: opening.fovDeg });
    const size = { width: 640, height: 360 };
    expect(photoBlackHole.drag(view, 50, 10, false, size, base).picture).toEqual(picture);
    expect(photoBlackHole.zoom(view, 0.5, base).picture).toEqual(picture);
    for (const preset of photoBlackHole.presets(opening)) {
      const json = photoBlackHole.sceneFor(base, preset.apply(view, base), 640, 360, NO_WORLD);
      expect(JSON.parse(json).sky.pattern, preset.name).toEqual({ image: picture });
    }
  });

  it('on offer is the file the site ships, by its name, as its scene file shows it', async () => {
    const wasm = await import('../../src/wasm/warp_sim.js');
    wasm.initSync({ module: read('src/wasm/warp_sim_bg.wasm') });
    for (const { id, asset, projection, elevationDeg } of BUILT_IN) {
      expect(wasm.sky_picture_name(read(`public/demo/photo-sky/assets/${asset}.jpg`)), id).toBe(asset);
      const scene = JSON.parse(read(`public/demo/photo-sky/${id}.json`).toString()) as SceneFile;
      const view = viewOfScene(scene);
      expect((scene as { sky?: { pattern?: unknown } }).sky?.pattern, id).toEqual({ image: { asset, projection } });
      expect(view.azimuthDeg, id).toBeCloseTo(-90, 6);
      expect(view.elevationDeg, id).toBeCloseTo(elevationDeg, 6);
      expect(view.fovDeg, id).toBe(opening.fovDeg);
    }
  });
});

describe('the controls', () => {
  const asset = 'ab'.repeat(32);
  let name = asset;
  /** Fails the next frame's hand-over to the renderer, if set. */
  let storeError: Error | undefined;
  const set = vi.fn(() => {
    if (storeError) throw storeError;
  });
  const store: PictureStore = { name: () => name, set };

  beforeEach(() => {
    name = asset;
    storeError = undefined;
    set.mockClear();
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue(undefined);
    vi.spyOn(HTMLVideoElement.prototype, 'videoWidth', 'get').mockReturnValue(4);
    vi.spyOn(HTMLVideoElement.prototype, 'videoHeight', 'get').mockReturnValue(2);
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
      fillRect() {},
      setTransform() {},
      drawImage() {},
      getImageData: () => ({ data: new Uint8ClampedArray(32) }),
    } as unknown as null);
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  /** The controls in a figure that keeps its view, over a webcam that is granted when the test says so. */
  function controls(engine: CapturingEngine = capturing(new FakeEngine())) {
    const track = { stop: vi.fn(), addEventListener: vi.fn() };
    let grant = () => {};
    let refuse = (_: unknown) => {};
    const getUserMedia = vi.fn(
      () =>
        new Promise((resolve, reject) => {
          grant = () => resolve({ getTracks: () => [track] });
          refuse = reject;
        }),
    );
    vi.stubGlobal('navigator', Object.assign(Object.create(navigator), { mediaDevices: { getUserMedia } }));
    let view = opening;
    let state = { live: true, usable: true };
    const move = (next: (v: PhotoView) => PhotoView) => {
      view = next(view);
      return true;
    };
    const steer = vi.fn(move);
    const tick = vi.fn(move);
    const element = () => (
      <figure>
        <PhotoSkyControls
          {...state}
          view={view}
          file={base}
          steer={steer}
          tick={tick}
          world={NO_WORLD}
          engine={engine}
          store={async () => store}
        />
      </figure>
    );
    const page = render(element());
    /** Lets `ms` pass and renders the view as it is then. */
    const pass = async (ms = 0) => {
      await act(async () => {
        await new Promise((done) => setTimeout(done, ms));
        await settle();
      });
      page.rerender(element());
    };
    return {
      track,
      getUserMedia,
      steer,
      tick,
      pass,
      view: () => view,
      set: async (next: Partial<typeof state> & { view?: Partial<PhotoView> }) => {
        const { view: moved, ...rest } = next;
        view = { ...view, ...moved };
        state = { ...state, ...rest };
        page.rerender(element());
        await pass();
      },
      figure: page.container.querySelector('figure')!,
      grant: async () => {
        grant();
        await pass();
      },
      refuse: async (e: unknown) => {
        refuse(e);
        await pass();
      },
    };
  }
  const button = (label: string) => screen.getByRole('button', { name: label }) as HTMLButtonElement;
  const click = (label: string) =>
    act(async () => {
      fireEvent.click(button(label));
      await settle();
    });

  describe('of the webcam', () => {
    it('ask only on a click, and switch it off again when it is granted after the reader gave up', async () => {
      const c = controls();
      expect(screen.getByText(PRIVACY_NOTE, { exact: false })).toBeTruthy();
      expect(c.getUserMedia).not.toHaveBeenCalled();
      await click('Webcam');
      expect(c.getUserMedia).toHaveBeenCalledTimes(1);
      // The figure left the view while the browser was still asking.
      act(() => intersect(c.figure, false));
      expect(button('Webcam')).toBeTruthy();
      expect(c.track.stop).not.toHaveBeenCalled();
      await c.grant();
      expect(c.track.stop).toHaveBeenCalled();
      expect(c.steer).not.toHaveBeenCalled();
    });

    it('say so when it is refused', async () => {
      const c = controls();
      await click('Webcam');
      await c.refuse(new DOMException('no', 'NotAllowedError'));
      expect(screen.getByRole('status').textContent).toContain('not allowed');
      expect(button('Webcam')).toBeTruthy();
    });

    it('keep it on, reading no frame, while only the picture is out of view', async () => {
      const c = controls();
      await click('Webcam');
      await c.grant();
      expect(c.view().picture?.asset).toBe(asset);
      await c.set({ live: false });
      const frames = set.mock.calls.length;
      await c.pass(200);
      expect(set.mock.calls.length).toBe(frames);
      expect(c.track.stop).not.toHaveBeenCalled();
      expect(button('Stop webcam').disabled).toBe(false);
      await c.set({ live: true });
      await c.pass(200);
      expect(set.mock.calls.length).toBeGreaterThan(frames);
      // The figure fails: its controls, the stop button too, are disabled.
      await c.set({ live: false, usable: false });
      expect(c.track.stop).toHaveBeenCalled();
      expect(button('Webcam').disabled).toBe(true);
    });

    it('replace a numbered grid that was on before, and stay behind one switched on since', async () => {
      const c = controls();
      await c.set({ view: { gridSky: true } });
      await click('Webcam');
      await c.grant();
      expect(c.view().gridSky).toBe(false);
      await click('Stop webcam');
      set.mockClear();

      // Switched on while the browser is asking.
      await click('Webcam');
      await c.set({ view: { gridSky: true } });
      await c.grant();
      await c.pass(200);
      expect(c.view().gridSky).toBe(true);
      expect(set).not.toHaveBeenCalled();
      expect(button('Stop webcam')).toBeTruthy();
      await c.set({ view: { gridSky: false } });
      await c.pass(200);
      expect(set).toHaveBeenCalled();
    });

    it('switch it off, and say so, when a later frame cannot be handed over', async () => {
      const c = controls();
      await click('Webcam');
      await c.grant();
      storeError = new Error('out of memory');
      await c.pass(200);
      expect(c.track.stop).toHaveBeenCalled();
      expect(button('Webcam')).toBeTruthy();
      expect(screen.getByRole('status').textContent).toContain('switched off');
    });
  });

  it('hand over no picture that a later choice has overtaken', async () => {
    const c = controls();
    const decoded: (() => void)[] = [];
    const bitmap = { width: 4, height: 2, close() {} };
    vi.stubGlobal('createImageBitmap', () => new Promise((done) => decoded.push(() => done(bitmap))));
    const input = screen.getByLabelText('Choose a picture for the sky');
    const pick = async () => {
      const file = new File(['x'], 'x.png');
      file.arrayBuffer = async () => new ArrayBuffer(1);
      fireEvent.change(input, { target: { files: [file] } });
      await c.pass();
    };
    await pick();
    await pick();
    name = 'cd'.repeat(32);
    decoded[1]();
    await c.pass();
    expect(c.view().picture?.asset).toBe(name);
    decoded[0]();
    await c.pass();
    expect(set).toHaveBeenCalledTimes(1);
  });

  it('save the picture that was on screen, not one of a later view', async () => {
    let picture: Blob | undefined;
    const engine = { ...capturing(new FakeEngine()), capture: async () => picture };
    const url = { createObjectURL: vi.fn(() => 'blob:x'), revokeObjectURL: vi.fn() };
    vi.stubGlobal('URL', Object.assign(Object.create(URL), url));
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    const c = controls(engine);
    await click('Save picture');
    await c.set({ view: { azimuthDeg: 12 } });
    picture = new Blob(['png']);
    await c.pass(120);
    expect(url.createObjectURL).not.toHaveBeenCalled();
    expect(screen.getByRole('status').textContent).toContain('The view changed');

    picture = undefined;
    await click('Save picture');
    await c.pass(120);
    expect(button('Saving…').disabled).toBe(true);
    picture = new Blob(['png']);
    await c.pass(120);
    expect(url.createObjectURL).toHaveBeenCalledWith(picture);
    expect(button('Save picture').disabled).toBe(false);
  });
});

describe('capture', () => {
  it('has a picture only while a view is live and complete', async () => {
    const fake = new FakeEngine();
    const engine = capturing(fake);
    expect(await engine.capture()).toBeUndefined();
    const drawImage = vi.fn();
    let alpha = 255;
    const png = new Blob(['png'], { type: 'image/png' });
    const getContext = vi
      .spyOn(HTMLCanvasElement.prototype, 'getContext')
      .mockReturnValue({
        drawImage,
        getImageData: () => ({ data: [0, 0, 0, alpha] }),
      } as unknown as null);
    const toBlob = vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation((done) => done(png));
    try {
      const canvas = document.createElement('canvas');
      const view = await engine.start(canvas, '{}');
      expect(await engine.capture(), 'still tracing').toBeUndefined();
      while (!view.done) view.frame(0);
      const frames = fake.handles[0].frames;
      expect(await engine.capture()).toBe(png);
      // Drawn once more, then copied.
      expect(fake.handles[0].frames).toBe(frames + 1);
      expect(drawImage).toHaveBeenCalledWith(canvas, 0, 0);
      alpha = 0;
      expect(await engine.capture(), 'nothing drawn').toBeUndefined();
      alpha = 255;
      view.free();
      expect(fake.handles[0].freed).toBe(true);
      expect(await engine.capture(), 'freed').toBeUndefined();
    } finally {
      getContext.mockRestore();
      toBlob.mockRestore();
    }
  });
});
