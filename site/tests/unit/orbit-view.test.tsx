// The interactive figure of Demo 1 (src/components/OrbitView.tsx) in a DOM:
// it starts the renderer for a view the reader steers, at the scene file's
// camera; every control sends the scene of the new view; a refused view
// keeps the picture with a notice; and a restart after the reader moved
// renders their view, previewed first.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { canvasSize, formatDistance, fpsLines, OrbitView } from '../../src/components/OrbitView';
import { SceneError } from '../../src/live/engine';
import { LiveSlot } from '../../src/live/slot';
import { type SceneFile, sceneFor, viewOfScene } from '../../src/live/view';
import { FakeEngine, ManualScheduler, settle } from './fakes';
import { intersect } from './setup';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const demoText = readFileSync(join(site, 'public/demo/black-hole.json'), 'utf8');
const demo = JSON.parse(demoText) as SceneFile;

beforeEach(() => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response(demoText, { status: 200 })),
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

async function mount() {
  const engine = new FakeEngine();
  const scheduler = new ManualScheduler();
  const view = render(
    <OrbitView
      scene="demo/black-hole.json"
      poster="demo/black-hole.png"
      width={1280}
      height={720}
      alt="the black hole"
      engine={engine}
      slot={new LiveSlot()}
      scheduler={scheduler}
    />,
  );
  const figure = view.container.querySelector('figure')!;
  const frame = figure.querySelector<HTMLElement>('.warp-frame')!;
  await act(async () => {
    intersect(figure, true);
    await settle();
  });
  return { engine, scheduler, figure, frame, view };
}

/** The camera of the last scene the renderer was given. */
const lastCamera = (engine: FakeEngine) => {
  const handle = engine.handles.at(-1)!;
  const json = handle.updates.at(-1) ?? engine.scenes.at(-1)!;
  return JSON.parse(json) as SceneFile;
};

describe('OrbitView', () => {
  it("starts an interactive view at the scene file's camera, under the GPU still", async () => {
    const { engine, figure } = await mount();
    expect(screen.getByAltText('the black hole').getAttribute('src')).toBe('demo/black-hole.png');
    expect(engine.options).toEqual([{ interactive: true, previewFirst: false }]);
    // jsdom lays nothing out: the canvas takes the scene file's size.
    expect(engine.scenes[0]).toBe(sceneFor(demo, viewOfScene(demo), 1280, 720));
    expect(figure.dataset.state).toBe('live');
    expect(figure.dataset.revision).toBe('rev-0');
    expect(screen.getByRole('button', { name: 'Photon sphere' })).toBeTruthy();
    expect(screen.getByText('r = 20.0 M')).toBeTruthy();
  });

  it('sends the scene of every control, once per change', async () => {
    const { engine, frame, figure } = await mount();
    const handle = engine.handles[0];

    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Photon sphere' })));
    let scene = lastCamera(engine);
    expect(scene.camera.position).toEqual([0, -3, 0]);
    expect(scene.camera.vertical_fov_deg).toBe(100);
    expect(figure.dataset.revision).toBe('rev-1');
    // The same preset again is the same scene: no new revision.
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Photon sphere' })));
    expect(handle.updates).toHaveLength(1);

    await act(async () => fireEvent.click(screen.getByLabelText('Flat space (no black hole)')));
    expect(lastCamera(engine).entities).toEqual([]);
    expect(screen.getByText('flat space, r = 3.00 M')).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByLabelText('Numbered grid sky (debug)')));
    expect(lastCamera(engine).sky?.pattern).toBe('numbered_grid');

    await act(async () => fireEvent.keyDown(frame, { key: '-' }));
    expect(screen.getByText('flat space, r = 3.25 M')).toBeTruthy();
    await act(async () => fireEvent.keyDown(frame, { key: ']' }));
    expect(lastCamera(engine).camera.vertical_fov_deg).toBe(120);
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowRight' }));
    scene = lastCamera(engine);
    // Five degrees around the hole, east.
    const [x, y] = scene.camera.position;
    expect((Math.atan2(y, x) * 180) / Math.PI).toBeCloseTo(-85, 9);

    await act(async () => fireEvent.wheel(frame, { deltaY: -100 }));
    expect(Math.hypot(...lastCamera(engine).camera.position)).toBeLessThan(3.25);

    const before = handle.updates.length;
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 1, clientX: 10, clientY: 10, buttons: 1 });
      fireEvent.pointerMove(frame, { pointerId: 1, clientX: 11, clientY: 10, buttons: 1 });
      fireEvent.pointerUp(frame, { pointerId: 1 });
      // Not dragging: no orbit.
      fireEvent.pointerMove(frame, { pointerId: 1, clientX: 50, clientY: 10, buttons: 0 });
    });
    expect(handle.updates.length).toBe(before + 1);

    await act(async () => fireEvent.keyDown(frame, { key: 'Home' }));
    expect(lastCamera(engine).camera.position).toEqual(
      JSON.parse(sceneFor(demo, viewOfScene(demo), 1280, 720)).camera.position,
    );
  });

  it('keeps the picture and the view with a notice when the renderer refuses a view', async () => {
    const { engine, figure } = await mount();
    engine.handles[0].updateError = new SceneError('camera.position: outside the range');
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Far' })));
    expect(figure.dataset.state).toBe('live');
    // (The field of view's <output> is a status too.)
    expect(screen.getByText(/^This view cannot be rendered live/).textContent).toContain(
      '(camera.position: outside the range)',
    );
    // The controls show the view still rendered, not the refused one.
    expect(screen.getByText('r = 20.0 M')).toBeTruthy();
    // A restart renders the view shown, not the refused one, and clears
    // the notice.
    await act(async () => intersect(figure, false));
    await act(async () => {
      intersect(figure, true);
      await settle();
    });
    expect(Math.hypot(...JSON.parse(engine.scenes.at(-1)!).camera.position)).toBeCloseTo(20, 9);
    expect(screen.queryByText(/^This view cannot be rendered live/)).toBeNull();
  });

  it('is not steered before it is live, and restarts on the reader\'s view, previewed first', async () => {
    const engine = new FakeEngine(false);
    render(
      <OrbitView scene="demo/black-hole.json" poster="demo/black-hole.png" width={1280} height={720} alt="x" engine={engine} />,
    );
    // Without WebGPU the scene is never loaded: no controls, the labelled still.
    expect(screen.queryByRole('button', { name: 'Start' })).toBeNull();
    expect(screen.getByText('f32 GPU still')).toBeTruthy();
    expect(screen.getByRole('status').textContent).toContain('a still the f32 GPU column rendered');
    cleanup();

    const { engine: live, figure, scheduler } = await mount();
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Close' })));
    expect(screen.getByText('r = 6.00 M')).toBeTruthy();
    [1, 2, 3].forEach(() => act(() => scheduler.tick()));
    await act(async () => intersect(figure, false));
    expect(figure.dataset.state).toBe('poster');
    expect((screen.getByRole('group') as HTMLFieldSetElement).disabled).toBe(true);
    await act(async () => {
      intersect(figure, true);
      await settle();
    });
    expect(live.options.at(-1)).toEqual({ interactive: true, previewFirst: true });
    expect(Math.hypot(...JSON.parse(live.scenes.at(-1)!).camera.position)).toBeCloseTo(6, 9);
  });

  it('labels a preview and sizes the canvas for the screen', async () => {
    const { engine, scheduler } = await mount();
    engine.handles[0].previewing = true;
    await act(async () => scheduler.tick());
    expect(screen.getByText('f32 GPU, live · preview while the view changes')).toBeTruthy();
    expect(canvasSize(704, 2, 1280, 720)).toEqual([1408, 792]);
    expect(canvasSize(1600, 2, 1280, 720)).toEqual([1920, 1080]);
    expect(canvasSize(0, 2, 1280, 720)).toEqual([1280, 720]);
    expect([formatDistance(2.001), formatDistance(20), formatDistance(5000)]).toEqual(['2.00', '20.0', '5000']);
  });

  it('shows the FPS overlay over the picture when asked, without a new revision', async () => {
    const { engine, figure, scheduler } = await mount();
    expect(figure.querySelector('.warp-fps')).toBeNull();
    await act(async () => fireEvent.click(screen.getByLabelText('FPS overlay')));
    const overlay = figure.querySelector('.warp-fps')!;
    expect(overlay.closest('.warp-frame')).not.toBeNull();
    expect(overlay.textContent).toContain('measuring…');
    expect(engine.handles[0].updates).toEqual([]);
    await act(async () => {
      scheduler.tick();
      scheduler.tick();
    });
    expect(overlay.textContent).toMatch(/^60 fps · longest frame 16\.7 ms/);
    expect(overlay.textContent).toContain('full 1280×720');
    await act(async () => scheduler.tick());
    expect(figure.dataset.state).toBe('done');
    expect(overlay.textContent).toContain('idle: the picture is complete');
    await act(async () => fireEvent.click(screen.getByLabelText('FPS overlay')));
    expect(figure.querySelector('.warp-fps')).toBeNull();
  });

  it('names the preview in the FPS overlay', () => {
    const sizes = { width: 1408, height: 792, previewWidth: 352, previewHeight: 198 };
    const stats = { fps: 59.6, longestFrameMs: 16.8, picturesPerSecond: 21.25 };
    expect(fpsLines({ state: 'live', progress: 0, previewing: true, stats, sizes })).toEqual([
      '60 fps · longest frame 16.8 ms',
      '21.3 pictures/s · preview 352×198 of 1408×792',
    ]);
  });
});
