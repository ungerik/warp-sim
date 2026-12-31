// The interactive figure of Demo 1 (src/components/OrbitView.tsx) in a DOM:
// it starts the renderer for a view the reader steers, at the scene file's
// camera; every control sends the scene of the new view; a refused view
// keeps the picture with a notice; and a restart after the reader moved
// renders their view, previewed first.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  canvasSize,
  formatDistance,
  FPS_LINE_CHARS,
  FPS_LINES,
  fpsLines,
  OrbitView,
  OWN_VIEW,
  openingNote,
  PENDING_NOTE,
  RAYS_NOTE,
  READOUT_WIDEST,
} from '../../src/components/OrbitView';
import { DEFAULT_UNSUPPORTED_NOTE } from '../../src/components/Renderer';
import { GROUND_LEGEND, ground } from '../../src/components/ground';
import { CockpitHud, voyage, wavelengthColor } from '../../src/components/voyage';
import { RendererLoadError, SceneError, type StartOptions } from '../../src/live/engine';
import { BUBBLE_PRESETS, LAZAR_PRESETS, tiltDrop } from '../../src/live/ground';
import { LiveSlot } from '../../src/live/slot';
import { presetsFor, type SceneFile, sceneFor, viewOfScene } from '../../src/live/view';
import { minWallFor, VISIBLE_NM, VOYAGE_TRAVEL, voyageDistanceAt } from '../../src/live/voyage';
import { FakeEngine, FakeHandle, ManualScheduler, settle } from './fakes';
import { intersect, pictureOf } from './setup';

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
      caption="What the picture shows."
      engine={engine}
      slot={new LiveSlot()}
      scheduler={scheduler}
    />,
  );
  const figure = view.container.querySelector('figure')!;
  const frame = figure.querySelector<HTMLElement>('.warp-frame')!;
  await act(async () => {
    intersect(pictureOf(figure), true);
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
    expect(screen.getByText('flat space, r = 3.000 M')).toBeTruthy();
    await act(async () =>
      fireEvent.click(screen.getByLabelText('Numbered grid sky (as in the validation figures)')),
    );
    expect(lastCamera(engine).sky?.pattern).toBe('numbered_grid');

    await act(async () => fireEvent.keyDown(frame, { key: '-' }));
    expect(screen.getByText('flat space, r = 3.250 M')).toBeTruthy();
    await act(async () => fireEvent.keyDown(frame, { key: ']' }));
    expect(lastCamera(engine).camera.vertical_fov_deg).toBe(120);
    // The slider takes whole degrees, and so do [ and ].
    const slider = screen.getByRole('slider') as HTMLInputElement;
    expect([slider.min, slider.max, slider.step, slider.value]).toEqual(['30', '150', '1', '120']);
    await act(async () => fireEvent.change(slider, { target: { value: '75' } }));
    expect(lastCamera(engine).camera.vertical_fov_deg).toBe(75);
    expect(screen.getByText('75°')).toBeTruthy();
    await act(async () => fireEvent.keyDown(frame, { key: '[' }));
    expect(lastCamera(engine).camera.vertical_fov_deg).toBe(63);
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowRight' }));
    scene = lastCamera(engine);
    // Five degrees around the hole, east.
    const [x, y] = scene.camera.position;
    expect((Math.atan2(y, x) * 180) / Math.PI).toBeCloseTo(-85, 9);

    await act(async () => fireEvent.wheel(frame, { deltaY: -100 }));
    const byPixels = Math.hypot(...lastCamera(engine).camera.position);
    expect(byPixels).toBeLessThan(3.25);
    // A line-mode wheel (Firefox) zooms as far per line as 16 pixels do.
    await act(async () => fireEvent.wheel(frame, { deltaY: 100 }));
    await act(async () => fireEvent.wheel(frame, { deltaY: -100 / 16, deltaMode: 1 }));
    expect(Math.hypot(...lastCamera(engine).camera.position)).toBeCloseTo(byPixels, 9);

    // Shift and an arrow look around: the camera stays where it is.
    const placed = lastCamera(engine).camera;
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowRight', shiftKey: true }));
    expect(lastCamera(engine).camera.position).toEqual(placed.position);
    expect(lastCamera(engine).camera.look_at).not.toEqual(placed.look_at);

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
    expect(screen.getByText(/^This view cannot be rendered live/).textContent).toContain(
      '(camera.position: outside the range)',
    );
    // The controls show the view still rendered, not the refused one.
    expect(screen.getByText('r = 20.0 M')).toBeTruthy();
    // A restart renders the view shown, not the refused one, and clears
    // the notice.
    await act(async () => intersect(pictureOf(figure), false));
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(Math.hypot(...JSON.parse(engine.scenes.at(-1)!).camera.position)).toBeCloseTo(20, 9);
    expect(screen.queryByText(/^This view cannot be rendered live/)).toBeNull();
    // Nothing the reader did was taken: the poster's camera starts at full
    // resolution over the poster, not previewed first.
    expect(engine.options.at(-1)).toEqual({
      interactive: true,
      previewFirst: false,
      previewPixels: 100_000,
    });
  });

  // Value: protects=a figure without WebGPU offers no controls; out of view the controls still take moves (on a small screen the reader scrolls past the picture to reach them), and the note says the move shows once the picture is back in view, and the figure back in view restarts on the newest view, previewed first, without fetching the scene file again; fails_when=the controls are disabled whenever the picture is off screen, a move made there is lost or refused by a stale notice, gives no word of when it shows, the word outlives the start that renders it, or every start refetches the file (a server gone meanwhile fails the figure); why_new=the reader found the dials disabled on a phone and the figure failing to come back with the dev server stopped (the note: design review at /ship); seam=the global fetch, counted; no_claim=what the browser shows while off screen
  // Value: protects=the fold at the figure's end (Show FPS, Min FPS, the diagnostics) works while the picture is out of view, as the cards do: opened there, far below the picture, Show FPS can be switched on, no readout is drawn over the poster, and the readout is there once the picture is live again; fails_when=the frame-rate or diagnostics group follows the live picture again (disabled whenever it is off screen, so a reader who scrolled down to the fold on a phone or a tall figure can never switch the readout on), the switch's choice is lost over the restart, or the readout is drawn over a poster; why_new=the frame-rate row moved from under the picture into the fold and its group now follows the controls' state, not the live picture's; the lines below covered the Camera group only; seam=none; no_claim=that the fold is off screen with the picture in a real browser (jsdom lays nothing out; webgpu.spec.ts, Demo 6, local only)
  it('is not steered before it is live, and restarts on the reader\'s view, previewed first', async () => {
    const engine = new FakeEngine(false);
    render(
      <OrbitView scene="demo/black-hole.json" poster="demo/black-hole.png" width={1280} height={720} alt="x" engine={engine} />,
    );
    // Without WebGPU the scene is never loaded: no controls, the labelled still.
    expect(screen.queryByRole('group')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Reset' })).toBeNull();
    expect(screen.getByText('f32 GPU still')).toBeTruthy();
    // Value: protects=a figure's own unsupportedNote replaces the default note, not joined to it; fails_when=the ?? fallback is reversed or both notes are joined; why_new=renderer.test.tsx asserts only the default note; seam=none; no_claim=the label's colour
    const label = screen.getByRole('status').textContent!;
    expect(label).toContain('a still the f32 GPU column rendered');
    expect(label.endsWith('In a browser with WebGPU (a recent Chrome, Edge or Safari) you can fly around it.')).toBe(true);
    expect(label).not.toContain(DEFAULT_UNSUPPORTED_NOTE);
    cleanup();

    const { engine: live, figure, scheduler } = await mount();
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Innermost orbit' })));
    expect(screen.getByText('r = 6.000 M')).toBeTruthy();
    [1, 2, 3].forEach(() => act(() => scheduler.tick()));
    await act(async () => intersect(pictureOf(figure), false));
    expect(figure.dataset.state).toBe('poster');
    // Out of view the controls still take moves; the next start renders them.
    expect((screen.getByRole('group', { name: 'Camera' }) as HTMLFieldSetElement).disabled).toBe(false);
    // So do the switches of the fold at the figure's end, the furthest from
    // the picture; over the poster there is no readout to show yet.
    for (const name of ['Frame rate', 'Diagnostics']) {
      expect((screen.getByRole('group', { name }) as HTMLFieldSetElement).disabled, name).toBe(false);
    }
    await act(async () => fireEvent.click(screen.getByLabelText('Show FPS')));
    expect((screen.getByLabelText('Show FPS') as HTMLInputElement).checked).toBe(true);
    expect(figure.querySelector('.warp-fps')).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Photon sphere' })));
    expect(screen.getByText('r = 3.000 M')).toBeTruthy();
    // The note says when the move shows, in place of the preset's.
    expect(screen.getByText(PENDING_NOTE)).toBeTruthy();
    expect(live.starts).toBe(1);
    const fetches = vi.mocked(fetch).mock.calls.length;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(live.starts).toBe(2);
    expect(screen.queryByText(PENDING_NOTE)).toBeNull();
    // The readout asked for out of view, over the picture now it is live.
    expect(figure.querySelector('.warp-fps')!.parentElement).toBe(pictureOf(figure));
    expect(live.options.at(-1)).toEqual({ interactive: true, previewFirst: true, previewPixels: 100_000 });
    expect(Math.hypot(...JSON.parse(live.scenes.at(-1)!).camera.position)).toBeCloseTo(3, 9);
    // The scene file as the first start fetched it.
    expect(vi.mocked(fetch).mock.calls.length).toBe(fetches);
  });

  // Value: protects=the controls and the FPS switches take their place before the figure is live, disabled, so the caption below does not jump when the scene file arrives; fails_when=the controls render only once the view exists (the old layout); why_new=design review (D3): the caption moved down by the controls' height at every page load; seam=none; no_claim=the layout's pixel heights (no layout in jsdom)
  it('keeps the controls\' place, disabled, before the figure is live', async () => {
    const engine = new FakeEngine();
    engine.hold = true;
    render(
      <OrbitView scene="demo/black-hole.json" poster="demo/black-hole.png" width={1280} height={720} alt="x" engine={engine} slot={new LiveSlot()} scheduler={new ManualScheduler()} />,
    );
    for (const name of ['Camera', 'Frame rate']) {
      expect((screen.getByRole('group', { name }) as HTMLFieldSetElement).disabled).toBe(true);
    }
    expect(screen.getByRole('button', { name: 'Photon sphere' })).toBeTruthy();
    expect(screen.getByText('r = … M')).toBeTruthy();
    // A poster is not dragged: the hint keeps its place, hidden, until the
    // view is live, and no hand sweeps over it.
    expect(screen.getByText('Drag the picture to fly around').dataset.shown).toBe('false');
    expect(document.querySelector('.warp-drag-cue')).toBeNull();
    expect(screen.getByText(/^Drag to orbit, Shift-drag to look around/)).toBeTruthy();
  });

  // Value: protects=from a steer on, before its preview is whole, the source line says the view changes, not '0 % traced' over the old picture: the line follows the handle's changing, set by the update itself; fails_when=the label reads only previewing (whether a preview is on the canvas), or the controller stops taking changing from the handle; why_new=red team, T14 fifth pass, and api-contract and testing review, sixth pass (the fake did not model it, so nothing guarded the boundary); seam=FakeHandle.changing, set by update() on an interactive view as LiveView does; no_claim=the WASM getter (live.rs a_view_is_changing...)
  it('says the view changes from the steer on, before its preview is drawn', async () => {
    const { figure, frame, scheduler } = await mount();
    await act(async () => [1, 2, 3].forEach(() => scheduler.tick()));
    expect(figure.dataset.state).toBe('done');
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowLeft' }));
    expect(screen.getByText('f32 GPU, live · preview while the view changes')).toBeTruthy();
  });

  it('labels a preview and sizes the canvas for the screen', async () => {
    const { engine, scheduler } = await mount();
    engine.handles[0].previewing = true;
    await act(async () => scheduler.tick());
    expect(screen.getByText('f32 GPU, live · preview while the view changes')).toBeTruthy();
    expect(canvasSize(704, 2, 1280, 720)).toEqual([1408, 792]);
    expect(canvasSize(1600, 2, 1280, 720)).toEqual([1920, 1080]);
    expect(canvasSize(0, 2, 1280, 720)).toEqual([1280, 720]);
    expect([formatDistance(2.001), formatDistance(20), formatDistance(5000)]).toEqual(['2.001', '20.0', '5000']);
  });

  // Value: protects=the distance readout keeps its promise (no exponent, four digits below 10 M) where rounding carries it over a boundary; fails_when=formatDistance picks its branch on the raw distance (999.6 M reads 1.00e+3, 9.9996 M reads 10.00); why_new=red team, T14 eighth pass; seam=none; no_claim=none
  // Value: protects=the distance readout keeps the place of its widest text, so it never moves to a line of its own (and everything below with it) as the distance or Flat space changes; fails_when=the readout loses its data-keep place, or a reading grows longer than it; why_new=design review, T14 ninth pass (the legend below jumped 28 px at 340, 390 and 680 px); seam=the text's length, its digits of one width (tabular-nums); no_claim=the pixels (webgpu.spec.ts measures the readout's width)
  it('keeps the distance readout the width of its widest text', async () => {
    const { figure } = await mount();
    const readout = figure.querySelector<HTMLElement>('.warp-readout')!;
    expect(readout.dataset.keep).toBe(READOUT_WIDEST);
    for (const d of [2.001, 2.05, 9.9996, 20, 999.6, 5000]) {
      expect(`flat space, r = ${formatDistance(d)} M`.length, String(d)).toBeLessThanOrEqual(READOUT_WIDEST.length);
    }
  });

  it('formats a distance by its rounded value', () => {
    expect([999.4, 999.6, 999.99, 9.9994, 9.9996].map(formatDistance)).toEqual([
      '999',
      '1000',
      '1000',
      '9.999',
      '10.0',
    ]);
  });

  it('colours the picture by its light rays when asked, with a legend, and fades it', async () => {
    const { engine, figure, frame } = await mount();
    const handle = engine.handles[0];
    const pressed = () =>
      within(screen.getByRole('group', { name: 'Debug layers' }))
        .getAllByRole('button')
        .filter((b) => b.getAttribute('aria-pressed') === 'true')
        .map((b) => b.textContent);
    expect(pressed()).toEqual(['Picture']);
    expect(figure.querySelector('.warp-debug-legend')).toBeNull();
    expect(screen.queryByRole('slider', { name: 'Colours over the picture' })).toBeNull();

    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Steps' })));
    expect(pressed()).toEqual(['Steps']);
    expect(handle.debugLayers.at(-1)).toEqual(['steps', 1]);
    const legend = figure.querySelector('.warp-debug-legend')!;
    expect(legend.parentElement).toBe(frame);
    expect(legend.textContent).toBe('Steps per light ray≤ 110100≥ 1000');
    const slider = screen.getByRole('slider', { name: 'Colours over the picture' });
    await act(async () => fireEvent.change(slider, { target: { value: '40' } }));
    expect(handle.debugLayers.at(-1)).toEqual(['steps', 0.4]);

    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'How it ended' })));
    expect(handle.debugLayers.at(-1)).toEqual(['ending', 0.4]);
    expect(figure.querySelector('.warp-debug-legend')!.textContent).toContain('horizon, no way out');
    expect(screen.getByText('given up: too many steps')).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Picture' })));
    expect(handle.debugLayers.at(-1)).toEqual(['picture', 0.4]);
    expect(figure.querySelector('.warp-debug-legend')).toBeNull();
    // No layer is a change of the scene.
    expect(handle.updates).toEqual([]);
  });

  it("opens with the layer the page's address asks for, its controls unfolded", async () => {
    const open = async (search: string) => {
      window.history.replaceState(null, '', `/${search}`);
      const { engine, figure } = await mount();
      const fold = figure.querySelector<HTMLDetailsElement>('details.warp-fold')!;
      const seen = [engine.handles[0].debugLayers, fold.open];
      cleanup();
      return seen;
    };
    try {
      expect(await open('?debug=evaluations')).toEqual([[['evaluations', 1]], true]);
      expect(await open('?debug=nonsense')).toEqual([[], false]);
    } finally {
      window.history.replaceState(null, '', '/');
    }
  });

  describe('light rays from clicks', () => {
    /** A figure 160 by 90 pixels large whose clicks draw rays, each to `end`. */
    async function drawing() {
      const mounted = await mount();
      const { frame, engine, scheduler } = mounted;
      frame.getBoundingClientRect = () => ({ left: 0, top: 0, width: 160, height: 90 }) as DOMRect;
      Object.defineProperty(frame, 'clientWidth', { value: 160 });
      Object.defineProperty(frame, 'clientHeight', { value: 90 });
      await act(async () => fireEvent.click(screen.getByLabelText('Click the picture to draw light rays')));
      const handle = engine.handles[0];
      const pointer = (kind: 'Down' | 'Move' | 'Up', x: number, y: number, more = {}) =>
        fireEvent[`pointer${kind}`](frame, { pointerId: 1, clientX: x, clientY: y, buttons: 1, ...more });
      const click = async (x: number, y: number, end: number[]) => {
        const { position } = lastCamera(engine).camera;
        const ray = { points: [position, end], steps: [0, 1], taken: 7, ending: 2, focus: 1 };
        handle.lines.push(JSON.stringify(ray));
        await act(async () => {
          pointer('Down', x, y);
          // A hand shakes.
          pointer('Move', x + 2, y + 1);
          pointer('Up', x, y);
        });
        await act(async () => {
          scheduler.tick();
          await settle();
        });
      };
      const drag = (dx: number, dy: number, more = {}) =>
        act(async () => {
          pointer('Down', 80, 45, more);
          pointer('Move', 80 + dx, 45 + dy, more);
          pointer('Up', 80 + dx, 45 + dy, more);
        });
      const lines = () => frame.querySelectorAll('.warp-rays g').length;
      const listed = () => within(screen.getByRole('list', { name: 'Light rays drawn' })).queryAllByRole('listitem');
      return { ...mounted, handle, click, drag, lines, listed };
    }
    const apart = (a: readonly number[], b: readonly number[]) => Math.hypot(...a.map((c, i) => c - b[i]));

    it('draws one for each click, then turns the camera around the last one\'s end', async () => {
      const { engine, handle, click, drag, lines, listed, frame } = await drawing();
      const start = lastCamera(engine).camera;
      await click(40, 45, [5, 5, 5]);
      await click(80, 9, [1, 2, 0]);
      expect(handle.recorded).toEqual([[0.25, 0.5], [0.5, 0.1]]);
      expect([lines(), listed().length]).toEqual([2, 2]);
      // All it took, not only those drawn: a wormhole's line ends at the throat.
      expect(listed()[0].textContent).toContain('7 steps');
      // Clicks move nothing.
      expect(handle.updates).toEqual([]);

      await drag(-30, 10);
      const turned = lastCamera(engine).camera;
      // The distance under the picture is still the model's own.
      expect(screen.getByText(RAYS_NOTE)).toBeTruthy();
      expect(handle.recorded).toHaveLength(2);
      expect(turned.position).not.toEqual(start.position);
      expect(apart(turned.position, [1, 2, 0])).toBeCloseTo(apart(start.position, [1, 2, 0]), 9);
      // The wheel comes closer to that point, Shift-drag moves aside.
      await act(async () => fireEvent.wheel(frame, { deltaY: -400 }));
      const near = lastCamera(engine).camera;
      expect(apart(near.position, [1, 2, 0])).toBeLessThan(0.7 * apart(turned.position, [1, 2, 0]));
      await drag(20, 0, { shiftKey: true });
      expect(apart(lastCamera(engine).camera.position, near.position)).toBeGreaterThan(0.1);
      expect(lines()).toBe(2);

      await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Clear the rays' })));
      expect(lines()).toBe(0);
      expect(screen.queryByText(RAYS_NOTE)).toBeNull();
      expect(lastCamera(engine).camera).toEqual(start);
    });

    it('keeps them for another view of the scene, not for another scene', async () => {
      const { engine, click, drag, lines } = await drawing();
      await click(40, 45, [5, 5, 5]);
      await drag(30, 0);
      await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Photon sphere' })));
      expect(lastCamera(engine).camera.position).toEqual([0, -3, 0]);
      expect(lines()).toBe(1);
      await act(async () => fireEvent.click(screen.getByLabelText('Flat space (no black hole)')));
      expect(lines()).toBe(0);
    });

    it('draws them alone where no camera can stand, and the picture again where one can', async () => {
      const { engine, handle, click, drag, lines, figure } = await drawing();
      const bare = () => figure.querySelector('.warp-rays')!.hasAttribute('data-bare');
      await click(40, 45, [5, 5, 5]);
      await drag(10, 0);
      const last = handle.updates.length;
      expect(bare()).toBe(false);
      handle.refuses = () => true;
      await drag(10, 0);
      expect(bare()).toBe(true);
      expect(handle.updates).toHaveLength(last);
      expect(figure.querySelector('.warp-ray-outline')).toBeTruthy();
      expect(screen.getByRole('status', { name: '' }).textContent).toContain('No camera can stand here');
      const seen = figure.querySelector('.warp-rays g path')!.getAttribute('d');
      // It turns on, takes no click, and keeps the field of view asked for.
      await drag(10, 0);
      expect(figure.querySelector('.warp-rays g path')!.getAttribute('d')).not.toBe(seen);
      await click(40, 45, [9, 9, 9]);
      expect([lines(), handle.recorded.length]).toEqual([1, 1]);
      await act(async () => fireEvent.change(screen.getByRole('slider'), { target: { value: '80' } }));
      expect(screen.getByText('80°')).toBeTruthy();
      expect(bare()).toBe(true);

      handle.refuses = () => false;
      await drag(10, 0);
      expect(bare()).toBe(false);
      expect(handle.updates).toHaveLength(last + 1);
      expect(lastCamera(engine).camera.vertical_fov_deg).toBe(80);
      expect(figure.textContent).not.toContain('No camera can stand here');
    });

    it('starts again behind the rays from a camera that can stand', async () => {
      const { engine, handle, click, drag, figure } = await drawing();
      const start = lastCamera(engine).camera;
      await click(40, 45, [5, 5, 5]);
      handle.refuses = () => true;
      await drag(10, 0);
      await act(async () => {
        intersect(pictureOf(figure), false);
        await settle();
        intersect(pictureOf(figure), true);
        await settle();
      });
      // The frame has a size now, and the canvas with it.
      const again = { ...start, width: 160, height: 90 };
      expect((JSON.parse(engine.scenes[1]) as SceneFile).camera).toEqual(again);
      expect(figure.querySelector('.warp-rays')!.hasAttribute('data-bare')).toBe(true);
      // Cleared, the picture is this one's again.
      await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Clear the rays' })));
      expect(lastCamera(engine).camera).toEqual(again);
      expect(figure.textContent).not.toContain('No camera can stand here');
    });

    it('turns around the ray just clicked even when the drag comes before it is there', async () => {
      const { engine, handle, drag, scheduler, frame, lines } = await drawing();
      const { position } = lastCamera(engine).camera;
      await act(async () => fireEvent.keyDown(frame, { key: 'Enter' }));
      await drag(30, 0);
      expect(handle.updates).toEqual([]);
      handle.lines.push(JSON.stringify({ points: [position, [1, 2, 0]], steps: [0, 1], taken: 7, ending: 2, focus: 1 }));
      await act(async () => {
        scheduler.tick();
        await settle();
      });
      expect(lines()).toBe(1);
      const turned = lastCamera(engine).camera.position;
      expect(apart(turned, position)).toBeGreaterThan(1);
      expect(apart(turned, [1, 2, 0])).toBeCloseTo(apart(position, [1, 2, 0]), 9);
    });

    it('lets go of a ray still being recorded when the clicks are switched off', async () => {
      const { engine, handle, drag, frame } = await drawing();
      const start = lastCamera(engine).camera.position;
      await act(async () => fireEvent.keyDown(frame, { key: 'Enter' }));
      await act(async () => {
        fireEvent.click(screen.getByLabelText('Click the picture to draw light rays'));
        await settle();
      });
      expect(handle.forgotten).toBe(1);
      // The next drag flies around the hole at once.
      await drag(30, 0);
      const flown = lastCamera(engine).camera.position;
      expect(flown).not.toEqual(start);
      expect(Math.hypot(...flown)).toBeCloseTo(Math.hypot(...start), 9);
    });

    it('forgets the moves that waited for a ray no longer wanted, or came before a view chosen', async () => {
      const { engine, handle, drag, scheduler, frame } = await drawing();
      const start = lastCamera(engine).camera.position;
      const enter = () => act(async () => fireEvent.keyDown(frame, { key: 'Enter' }));
      const record = () =>
        act(async () => {
          handle.lines.push(JSON.stringify({ points: [start, [1, 2, 0]], steps: [0, 1], taken: 7, ending: 2, focus: 1 }));
          scheduler.tick();
          await settle();
        });
      await enter();
      await drag(30, 0);
      await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Photon sphere' })));
      await record();
      expect(lastCamera(engine).camera.position).toEqual([0, -3, 0]);
      expect(screen.getByRole('button', { name: 'Photon sphere' }).getAttribute('aria-pressed')).toBe('true');

      const sent = handle.updates.length;
      await enter();
      await drag(30, 0);
      await act(async () => {
        fireEvent.click(screen.getByLabelText('Click the picture to draw light rays'));
        await settle();
      });
      expect(handle.updates).toHaveLength(sent);
    });

    it('lets go of the first ray when its space changes, and keeps it when the change is refused', async () => {
      const { handle, scheduler, frame, lines } = await drawing();
      const flat = () => act(async () => fireEvent.click(screen.getByLabelText('Flat space (no black hole)')));
      await act(async () => fireEvent.keyDown(frame, { key: 'Enter' }));
      handle.refuses = () => true;
      await flat();
      expect(handle.forgotten).toBe(0);
      handle.lines.push(JSON.stringify({ points: [[0, -20, 0], [1, 2, 0]], steps: [0, 1], taken: 7, ending: 2, focus: 1 }));
      await act(async () => {
        scheduler.tick();
        await settle();
      });
      expect(lines()).toBe(1);
      handle.refuses = () => false;
      await act(async () => fireEvent.keyDown(frame, { key: 'Enter' }));
      await flat();
      expect(handle.forgotten).toBe(1);
      expect(lines()).toBe(0);
    });

    it('keeps the moves that wait for a ray when the view chosen meanwhile is refused', async () => {
      const { engine, handle, drag, scheduler, frame } = await drawing();
      const start = lastCamera(engine).camera.position;
      await act(async () => fireEvent.keyDown(frame, { key: 'Enter' }));
      await drag(30, 0);
      handle.refuses = () => true;
      await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Photon sphere' })));
      handle.refuses = () => false;
      await act(async () => {
        handle.lines.push(JSON.stringify({ points: [start, [1, 2, 0]], steps: [0, 1], taken: 7, ending: 2, focus: 1 }));
        scheduler.tick();
        await settle();
      });
      // Turned around the place the ray came from, as far from it as before.
      const turned = lastCamera(engine).camera.position;
      expect(apart(turned, start)).toBeGreaterThan(1);
      expect(apart(turned, [1, 2, 0])).toBeCloseTo(apart(start, [1, 2, 0]), 9);
    });

    it('is asked for in the address, and by Enter for the middle of the picture', async () => {
      window.history.replaceState(null, '', '/?debug=rays');
      try {
        const { engine, frame } = await mount();
        expect((screen.getByLabelText('Click the picture to draw light rays') as HTMLInputElement).checked).toBe(true);
        await act(async () => fireEvent.keyDown(frame, { key: 'Enter' }));
        expect(engine.handles[0].recorded).toEqual([[0.5, 0.5]]);
      } finally {
        window.history.replaceState(null, '', '/');
      }
    });
  });

  it('shows the FPS readout over the picture when asked, without a new revision', async () => {
    const { engine, figure, frame, scheduler } = await mount();
    expect(figure.querySelector('.warp-fps')).toBeNull();
    await act(async () => fireEvent.click(screen.getByLabelText('Show FPS')));
    const readout = figure.querySelector('.warp-fps')!;
    // Over the picture, as FPS readouts are; its switch in the fold at the
    // figure's end, with what else is for checking the renderer.
    expect(readout.parentElement).toBe(frame);
    expect(screen.getByLabelText('Show FPS').closest('.warp-fps-bar')!.parentElement).toBe(figure.lastElementChild);
    expect(figure.lastElementChild!.matches('details.warp-fold')).toBe(true);
    expect(readout.textContent).toContain('measuring…');
    expect(engine.handles[0].updates).toEqual([]);
    // A third of a second of frames that never finish the picture: the
    // statistics reach the readout a few times a second, no new picture
    // among them while the page draws every frame.
    await act(async () => {
      for (let i = 0; i < 20; i++) {
        engine.handles[0].update('{"camera": "steered elsewhere"}');
        scheduler.tick();
      }
    });
    expect(readout.textContent).toMatch(/^0\.0 fps · min 60/);
    expect(readout.textContent).toContain('screen 60 Hz');
    expect(readout.textContent).toContain('longest frame 16.7 ms');
    expect(readout.textContent).toContain('full 1280×720');
    await act(async () => [1, 2, 3].forEach(() => scheduler.tick()));
    expect(figure.dataset.state).toBe('done');
    expect(readout.textContent).toContain('idle: the picture is complete');
    await act(async () => fireEvent.click(screen.getByLabelText('Show FPS')));
    expect(figure.querySelector('.warp-fps')).toBeNull();
  });

  // Shift-drag and the right button look around from where the camera is;
  // two pointers pinch: spreading them moves the camera closer, bringing
  // them together moves it away, and neither turns it around the hole.
  // Value: protects=the look and pinch gestures steer the view as the frame's label says (look keeps the camera, pinch keeps its direction and zooms the way the fingers move); fails_when=the Shift or right-button branch orbits instead, or the pinch factor is inverted or applied while the second pointer only lands; why_new=only a one-pointer drag, the wheel and the keys were tested; seam=none; no_claim=a real touch screen's events (jsdom lays nothing out, so a pixel turns by a whole field of view)
  it('looks around on Shift- or right-drag and zooms on a pinch', async () => {
    const { engine, frame } = await mount();
    const start = lastCamera(engine).camera;
    const drag = async (init: { shiftKey?: boolean; buttons: number }) => {
      await act(async () => {
        fireEvent.pointerDown(frame, { pointerId: 1, clientX: 10, clientY: 10, ...init });
        fireEvent.pointerMove(frame, { pointerId: 1, clientX: 11, clientY: 10, ...init });
        fireEvent.pointerUp(frame, { pointerId: 1 });
      });
      return lastCamera(engine).camera;
    };
    for (const init of [{ shiftKey: true, buttons: 1 }, { buttons: 2 }]) {
      const before = lastCamera(engine).camera;
      const looked = await drag(init);
      expect(looked.position, JSON.stringify(init)).toEqual(start.position);
      expect(looked.look_at, JSON.stringify(init)).not.toEqual(before.look_at);
    }
    // A plain drag orbits: the camera moves.
    expect((await drag({ buttons: 1 })).position).not.toEqual(start.position);

    const direction = (p: number[]) => p.map((c) => c / Math.hypot(...p));
    const orbited = lastCamera(engine).camera.position;
    const updates = engine.handles[0].updates.length;
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 1, clientX: 0, clientY: 0, buttons: 1 });
      fireEvent.pointerDown(frame, { pointerId: 2, clientX: 100, clientY: 0, buttons: 1 });
      // The first move of the pair only measures the spread.
      fireEvent.pointerMove(frame, { pointerId: 2, clientX: 110, clientY: 0, buttons: 1 });
    });
    expect(engine.handles[0].updates).toHaveLength(updates);
    await act(async () => {
      fireEvent.pointerMove(frame, { pointerId: 2, clientX: 220, clientY: 0, buttons: 1 });
    });
    // Twice the spread halves the height above the horizon: 20 M to 11 M.
    const closer = lastCamera(engine).camera.position;
    expect(Math.hypot(...closer)).toBeCloseTo(11, 9);
    direction(closer).forEach((c, i) => expect(c).toBeCloseTo(direction(orbited)[i], 9));
    await act(async () => {
      fireEvent.pointerMove(frame, { pointerId: 2, clientX: 110, clientY: 0, buttons: 1 });
      fireEvent.pointerUp(frame, { pointerId: 2 });
      fireEvent.pointerUp(frame, { pointerId: 1 });
    });
    expect(Math.hypot(...lastCamera(engine).camera.position)).toBeCloseTo(20, 9);
  });

  // A file that parses but is no scene (no camera) or does not parse is the
  // scene's fault, said so before any GPU is asked for, and leaves no
  // controls to steer a view that does not exist.
  // Value: protects=OrbitView's loadScene turns a file without a camera or entities, or one that is not JSON, into a SceneError: the scene label with Retry, no engine start; fails_when=the shape check or the try/catch is dropped, so viewOfScene's TypeError or the JSON SyntaxError reads 'GPU unavailable'; why_new=fetchScene's checks (renderer.test.tsx) and the validator's (the fallback e2e) run before or after this parse, never on it; seam=the global fetch; no_claim=what the validator rejects (LiveView.startInteractive)
  it('labels a file that is not a scene file as the scene, before any GPU start', async () => {
    for (const [text, reason] of [
      ['{"schema_version": 1}', 'not a scene file: no camera or entities'],
      ['{"camera": {}, "entities": 7}', 'not a scene file: no camera or entities'],
      ['schema_version: 1', 'not a scene file: '],
      // A camera without its vectors fails inside the view, still the scene's.
      ['{"camera": {}, "entities": []}', 'not a scene file: '],
      ['{"camera": {"position": 5, "look_at": [0, 0, 0]}, "entities": []}', 'not a scene file: '],
    ]) {
      vi.stubGlobal(
        'fetch',
        vi.fn(async () => new Response(text, { status: 200 })),
      );
      const { engine, figure } = await mount();
      expect(figure.dataset.state, text).toBe('failed');
      expect(screen.getByRole('alert').textContent, text).toContain(
        `The scene demo/black-hole.json cannot be rendered live (${reason}`,
      );
      expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();
      expect(engine.starts, text).toBe(0);
      expect(screen.queryByRole('group'), text).toBeNull();
      cleanup();
    }
  });

  // Value: protects=a renderer that never loads (a failed download) fails the figure as the renderer's, with Retry, and keeps the camera controls the scene file gave, also while the figure's assets still load (Demo 6's terrain is three times the renderer's size); fails_when=loadScene sets the view only after awaiting the renderer or the assets, so the controls unmount and the figure shrinks until the assets or a Retry bring them back; why_new=pass-2 and pass-3 review of the restart fix, which made loadScene await the renderer; seam=FakeEngine.prepare, a prepareStart held open; no_claim=the real module's download
  it('keeps the controls when the renderer fails to load', async () => {
    class Unloadable extends FakeEngine {
      override async prepare(): Promise<void> {
        await super.prepare();
        throw new RendererLoadError('the renderer did not download');
      }
    }
    const engine = new Unloadable();
    // Assets that arrive only after the renderer has failed.
    let release = () => {};
    const prepareStart = () =>
      new Promise<Partial<StartOptions>>((resolve) => {
        release = () => resolve({});
      });
    const view = render(
      <OrbitView
        scene="demo/black-hole.json"
        poster="demo/black-hole.png"
        width={1280}
        height={720}
        alt="the black hole"
        prepareStart={prepareStart}
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('failed');
    expect(figure.querySelectorAll('.warp-controls')).toHaveLength(1);
    // In place but not taking moves: no start has built a scene to move.
    expect((screen.getByRole('group', { name: 'Camera' }) as HTMLFieldSetElement).disabled).toBe(true);
    await act(async () => {
      release();
      await settle();
    });
    expect(figure.dataset.state).toBe('failed');
    expect(engine.starts).toBe(0);
    expect(figure.querySelectorAll('.warp-controls')).toHaveLength(1);
    expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();
  });

  // Value: protects=the order below Demo 1's picture: the source line directly under it, as under every figure, then the views (what changes the picture most), then the caption, then the cards of dials, then the fold of renderer checks (frame rate, diagnostics, keys), with the figure named by its caption; fails_when=the source line leaves the picture's edge, the frame-rate row comes back between the picture and its main controls, the caption goes back to the end of the figure, far from the picture it explains, or the figure loses its name; why_new=design review and Codex, T14 third pass (decisions D18, D19); seam=none; no_claim=layout in a real browser (jsdom computes none)
  it('puts the source line under the picture and the caption before the controls', async () => {
    const { figure } = await mount();
    expect([...figure.children].map((e) => e.classList[0])).toEqual([
      'warp-frame',
      'warp-source',
      'warp-lead-controls',
      'warp-caption',
      'warp-controls',
      'warp-fold',
    ]);
    expect(screen.getByRole('figure', { name: 'What the picture shows.' })).toBe(figure);
  });

  // Value: protects=a live picture says it can be dragged until the reader first steers, below the picture, and the hint keeps its place once hidden, so the caption and the controls never move when it comes or goes (on a phone it has a line of its own); fails_when=the hint shows before the view is live, covers the picture, never goes, or is mounted and unmounted again; why_new=Codex design review, T14 second pass (decision D14), and the design review of the fourth pass (a 19 px shift on phones); seam=none; no_claim=what a reader notices
  it('says the picture can be dragged until the reader first steers', async () => {
    const { figure, frame } = await mount();
    const hint = screen.getByText('Drag the picture to fly around');
    expect(hint.dataset.shown).toBe('true');
    expect(hint.closest('.warp-frame')).toBeNull();
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowLeft' }));
    expect(screen.getByText('Drag the picture to fly around')).toBe(hint);
    expect(hint.dataset.shown).toBe('false');
    expect(figure.dataset.state).toBe('live');
  });

  // Value: protects=visitors see at a glance that the live picture can be grabbed: a hand sweeps over it once the view goes live, never over the poster, and goes when its fade ends or the reader steers, without blocking the drag that starts on it; fails_when=the cue shows over a poster, stays after its animation or a steer, or ends when the hand's own sweep (which bubbles) ends; why_new=visitors did not find the drag controls (2026-12-16); seam=fireEvent.animationEnd standing in for the CSS animation; no_claim=the animation's look or timing in a browser
  it('sweeps a hand over the live picture once, until it fades or the reader steers', async () => {
    const cue = (frame: HTMLElement) => frame.querySelector<HTMLElement>('.warp-drag-cue');
    const first = await mount();
    const shown = cue(first.frame)!;
    expect(shown.getAttribute('aria-hidden')).toBe('true');
    await act(async () => fireEvent.animationEnd(shown.querySelector('.warp-drag-cue-hand')!));
    expect(cue(first.frame)).toBe(shown);
    await act(async () => fireEvent.animationEnd(shown));
    expect(cue(first.frame)).toBeNull();
    cleanup();

    const second = await mount();
    expect(cue(second.frame)).not.toBeNull();
    await act(async () => fireEvent.keyDown(second.frame, { key: 'ArrowLeft' }));
    expect(cue(second.frame)).toBeNull();
  });

  // Value: protects=the browser's shortcuts keep their keys over the focused picture: Cmd+[, Alt with an arrow or Home (Back, Forward and the home page, with AltGr too) and Ctrl or Cmd with + and − (page zoom) neither steer the view nor have their default prevented, while the plain keys, and [ and ] typed with AltGr or Option, still steer; fails_when=onKeyDown stops checking ctrlKey, metaKey or Alt with an arrow or Home, lets AltGr take an arrow, or refuses every Alt or AltGr key again (the field of view keys dead on a German Mac); why_new=Claude adversarial review, T14 fourth pass, red team, eighth pass, and testing review and Codex, ninth pass; seam=fireEvent's return value (false when preventDefault was called); no_claim=what each browser binds, or reports as AltGraph
  it('leaves the browser its shortcuts over the picture', async () => {
    const { engine, frame } = await mount();
    const updates = engine.handles[0].updates.length;
    for (const init of [
      { key: '[', metaKey: true },
      { key: ']', metaKey: true },
      { key: 'ArrowLeft', altKey: true },
      { key: 'Home', altKey: true },
      { key: 'ArrowLeft', ctrlKey: true, altKey: true, modifierAltGraph: true },
      { key: 'ArrowLeft', altKey: true, modifierAltGraph: true },
      { key: '+', ctrlKey: true },
      { key: '-', metaKey: true },
    ]) {
      expect(fireEvent.keyDown(frame, init), JSON.stringify(init)).toBe(true);
    }
    expect(engine.handles[0].updates).toHaveLength(updates);
    // A key typed with AltGr (Windows: Ctrl and Alt) or Option (a German
    // Mac's [ and ]) is the key itself, and plain keys steer.
    const keys = [
      { key: '[' },
      { key: ']', ctrlKey: true, altKey: true, modifierAltGraph: true },
      { key: '[', altKey: true },
    ];
    for (const init of keys) {
      let steered = false;
      await act(async () => {
        steered = !fireEvent.keyDown(frame, init);
      });
      expect(steered, JSON.stringify(init)).toBe(true);
    }
    expect(engine.handles[0].updates).toHaveLength(updates + keys.length);
  });

  // Value: protects=two fingers that meet at one point give no pinch baseline, so moving them apart again does not snap the camera to the near limit; fails_when=a spread of 0 is stored and divides the next one (factor 0: the camera at 2.001 M); why_new=Claude adversarial review and Codex structured review, T14 fourth pass; seam=pointer events in jsdom; no_claim=a real touch screen's events
  it('takes no pinch baseline from fingers at one point', async () => {
    const { engine, frame } = await mount();
    const distance = () => Math.hypot(...lastCamera(engine).camera.position);
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 1, clientX: 50, clientY: 0, buttons: 1 });
      fireEvent.pointerDown(frame, { pointerId: 2, clientX: 60, clientY: 0, buttons: 1 });
      // The fingers meet: no spread to zoom from.
      fireEvent.pointerMove(frame, { pointerId: 2, clientX: 50, clientY: 0, buttons: 1 });
      // Apart again: this move starts a new baseline and zooms nothing.
      fireEvent.pointerMove(frame, { pointerId: 2, clientX: 150, clientY: 0, buttons: 1 });
    });
    expect(distance()).toBeCloseTo(20, 9);
    await act(async () => {
      fireEvent.pointerMove(frame, { pointerId: 2, clientX: 250, clientY: 0, buttons: 1 });
    });
    // Twice the spread halves the height above the horizon: 20 M to 11 M.
    expect(distance()).toBeCloseTo(11, 9);
  });

  // Value: protects=a move that changes nothing (a sideways wheel, a pointer that has not moved, the narrowest field of view made narrower) leaves the preset pressed and the drag hint shown, and a preset whose view is already shown is pressed without a new revision; the wheel over the live view stays the view's (prevented) either way; fails_when=steer marks the reader as steering or un-presses the preset before it knows the scene changed, or a preset choice takes the no-op path; why_new=red team, T14 eighth pass, and testing and state-machines review, ninth pass; seam=fireEvent's return value (false when preventDefault was called); no_claim=how a browser latches a trackpad gesture
  it('keeps the preset and the hint when a move changes nothing', async () => {
    const { engine, figure, frame } = await mount();
    const updates = () => engine.handles[0].updates.length;
    const hint = screen.getByText('Drag the picture to fly around');
    expect(fireEvent.wheel(frame, { deltaX: 120, deltaY: 0 })).toBe(false);
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 1, pointerType: 'mouse', button: 0, buttons: 1, clientX: 10, clientY: 10 });
      fireEvent.pointerMove(frame, { pointerId: 1, pointerType: 'mouse', buttons: 1, clientX: 10, clientY: 10 });
      fireEvent.pointerUp(frame, { pointerId: 1, pointerType: 'mouse', button: 0 });
    });
    expect([updates(), hint.dataset.shown]).toEqual([0, 'true']);
    // Reset on the opening view: pressed, its note shown, no new revision.
    const reset = screen.getByRole('button', { name: 'Reset' });
    await act(async () => fireEvent.click(reset));
    expect([updates(), reset.getAttribute('aria-pressed')]).toEqual([0, 'true']);
    expect(screen.getByText('Back to the view the figure opened with.')).toBeTruthy();
    // Steered away and back onto Reset's scene, then Home: pressed again.
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowLeft' }));
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowRight' }));
    expect([updates(), reset.getAttribute('aria-pressed')]).toEqual([2, 'false']);
    await act(async () => fireEvent.keyDown(frame, { key: 'Home' }));
    expect([updates(), reset.getAttribute('aria-pressed')]).toEqual([2, 'true']);
    const far = screen.getByRole('button', { name: 'Far' });
    await act(async () => fireEvent.click(far));
    expect([updates(), far.getAttribute('aria-pressed')]).toEqual([3, 'true']);
    // Far's 30° is the narrowest: [ changes nothing.
    await act(async () => fireEvent.keyDown(frame, { key: '[' }));
    expect([updates(), far.getAttribute('aria-pressed')]).toEqual([3, 'true']);
    await act(async () => fireEvent.keyDown(frame, { key: ']' }));
    expect([updates(), far.getAttribute('aria-pressed')]).toEqual([4, 'false']);
    expect(figure.dataset.state).toBe('live');
  });

  // Value: protects=the middle mouse button does not orbit, so the browser's autoscroll it starts is the only thing it does, not alone and not left over from a drag the left button began; the left and right buttons still steer; fails_when=onPointerDown takes every mouse button again, or a move with only the middle button down still steers; why_new=Claude adversarial review, T14 eighth and ninth passes; seam=pointer events in jsdom; no_claim=the browser's autoscroll itself
  it('leaves the middle mouse button to the browser', async () => {
    const { engine, frame } = await mount();
    const updates = () => engine.handles[0].updates.length;
    const drag = async (id: number, button: number, buttons: number) =>
      act(async () => {
        fireEvent.pointerDown(frame, { pointerId: id, pointerType: 'mouse', button, buttons, clientX: 10, clientY: 10 });
        // A pixel is half a turn in jsdom (no layout): one pixel steers.
        fireEvent.pointerMove(frame, { pointerId: id, pointerType: 'mouse', buttons, clientX: 11, clientY: 10 });
        fireEvent.pointerUp(frame, { pointerId: id, pointerType: 'mouse', button });
      });
    await drag(1, 1, 4);
    expect(updates()).toBe(0);
    await drag(2, 0, 1);
    await drag(3, 2, 2);
    expect(updates()).toBe(2);
    // A left drag, the middle button pressed too, then the left let go:
    // the moves with only the middle button down do not orbit.
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 4, pointerType: 'mouse', button: 0, buttons: 1, clientX: 10, clientY: 10 });
      fireEvent.pointerMove(frame, { pointerId: 4, pointerType: 'mouse', buttons: 5, clientX: 11, clientY: 10 });
      fireEvent.pointerMove(frame, { pointerId: 4, pointerType: 'mouse', buttons: 4, clientX: 12, clientY: 10 });
      fireEvent.pointerMove(frame, { pointerId: 4, pointerType: 'mouse', buttons: 4, clientX: 13, clientY: 10 });
    });
    expect(updates()).toBe(3);
  });

  // Value: protects=the revision id under the picture names the live picture only, and on the poster (out of view, failed) it is hidden in a place it keeps, so nothing below moves and the poster is never labelled with a scene it does not show; fails_when=the label shows on the poster, or loses its place (rendered only while live); why_new=Codex adversarial review, T14 fourth pass, and design review, fifth pass; seam=IntersectionObserver stand-in; no_claim=the label's width (a monospace id, orbit.css)
  it('names the live picture\'s revision only, in a place it keeps', async () => {
    const { figure } = await mount();
    const label = figure.querySelector<HTMLElement>('.warp-revision')!;
    expect([label.textContent, label.dataset.shown]).toEqual(['revision rev-0', 'true']);
    await act(async () => intersect(pictureOf(figure), false));
    expect(figure.dataset.state).toBe('poster');
    // Still there, hidden, so the line below does not move.
    expect(figure.querySelector('.warp-revision')).toBe(label);
    expect([label.textContent, label.dataset.shown]).toEqual(['revision --------', 'false']);
  });

  // Value: protects=a pointer whose release went elsewhere (focus lost mid-drag, the system took the gesture) is forgotten: lost pointer capture, or a mouse moving with no button down, ends it, so hovering never orbits and a later drag is not a pinch with a phantom finger; fails_when=the frame stops handling lostpointercapture, or a buttonless mouse move still steers; why_new=Claude adversarial review, T14 fifth pass; seam=pointer events in jsdom; no_claim=which browsers drop a pointerup
  it('forgets a pointer whose release went elsewhere', async () => {
    const { engine, frame } = await mount();
    const updates = () => engine.handles[0].updates.length;
    const before = updates();
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 1, clientX: 10, clientY: 10, buttons: 1 });
      fireEvent.lostPointerCapture(frame, { pointerId: 1 });
      // A pixel is half a turn in jsdom (no layout): one pixel steers.
      fireEvent.pointerMove(frame, { pointerId: 1, clientX: 11, clientY: 10, buttons: 1 });
    });
    expect(updates()).toBe(before);
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 2, pointerType: 'mouse', clientX: 10, clientY: 10, buttons: 1 });
      // The button came up outside the window: the next moves have none.
      fireEvent.pointerMove(frame, { pointerId: 2, pointerType: 'mouse', clientX: 11, clientY: 10, buttons: 0 });
      fireEvent.pointerMove(frame, { pointerId: 2, pointerType: 'mouse', clientX: 12, clientY: 10, buttons: 0 });
    });
    expect(updates()).toBe(before);
    // A drag with the button down still steers.
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 3, pointerType: 'mouse', clientX: 10, clientY: 10, buttons: 1 });
      fireEvent.pointerMove(frame, { pointerId: 3, pointerType: 'mouse', clientX: 11, clientY: 10, buttons: 1 });
    });
    expect(updates()).toBe(before + 1);
  });

  // Value: protects=the distance and field-of-view readouts are no live regions: a wheel or a drag changes them many times a second, which a screen reader would read out each time (the slider announces its own value); fails_when=either goes back to an <output> or gets aria-live; why_new=red team, T14 fourth pass, and testing review, T14 fifth pass (an <output> passed every test); seam=none; no_claim=what a screen reader announces
  it('keeps the view readouts out of the live regions', async () => {
    const { figure } = await mount();
    expect(figure.querySelectorAll('output')).toHaveLength(0);
    const readouts = figure.querySelectorAll('.warp-readout, .ui-dial-value');
    expect(readouts).toHaveLength(2);
    for (const readout of readouts) {
      expect(readout.closest('[aria-live], [role="status"]'), readout.className).toBeNull();
    }
  });

  // Value: protects=the opening view presses the first preset (Reset) once the scene is read, a chosen preset takes the press from it, and steering away presses none; fails_when=OrbitView's activePresetName loses its presets[0] fallback or its !steered guard, so the opening view shows no active view or Reset stays pressed after a drag; why_new=the opening-preset highlight is new on this branch and no test read aria-pressed before a click; seam=none; no_claim=the prerendered HTML before the scene loads (prerender.spec.ts)
  it('names the preset chosen, until the reader steers away', async () => {
    const { frame } = await mount();
    const pressed = (name: string) => screen.getByRole('button', { name }).getAttribute('aria-pressed');
    // Before the reader steers, the view the figure opens with: neither a
    // preset nor yet the reader's own, and the first preset's button pressed.
    expect(screen.getByText('The view the figure opens with, from 20.0 M.')).toBeTruthy();
    expect(screen.queryByText(OWN_VIEW)).toBeNull();
    expect([pressed('Reset'), pressed('Innermost orbit')]).toEqual(['true', 'false']);
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Innermost orbit' })));
    expect(screen.getByText(/the innermost stable circular orbit, where an accretion disk ends/)).toBeTruthy();
    expect([pressed('Reset'), pressed('Innermost orbit')]).toEqual(['false', 'true']);
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowLeft' }));
    expect(screen.queryByText(/innermost stable circular orbit/)).toBeNull();
    // The note's line stays, so nothing below it moves.
    expect(screen.getByText(OWN_VIEW)).toBeTruthy();
    // The reader's own view: no preset pressed, not even the opening one.
    expect([pressed('Reset'), pressed('Innermost orbit')]).toEqual(['false', 'false']);
    await act(async () => fireEvent.keyDown(frame, { key: 'Home' }));
    expect(screen.getByText('Back to the view the figure opened with.')).toBeTruthy();
  });

  // The rate Min FPS governs comes first and is the one called fps: the
  // screen's rate, how often the page is drawn, is the display's whatever
  // Min FPS.
  it('names the preview in the FPS readout, the renderer\'s rate first', () => {
    const sizes = { width: 1408, height: 792, previewWidth: 352, previewHeight: 198 };
    const stats = { pageFps: 119.6, longestFrameMs: 8.4, picturesPerSecond: 61.25 };
    expect(fpsLines({ state: 'live', progress: 0, previewing: true, stats, sizes }, 60)).toEqual([
      '61.3 fps · min 60',
      'screen 120 Hz',
      'longest frame 8.4 ms',
      'preview 352×198 of 1408×792',
    ]);
  });

  // Value: protects=every line of the FPS readout fits FPS_LINE_CHARS and they number at most FPS_LINES in every state (measuring, idle, live, a 4K preview), the box's size OrbitView sets from them, so the readout over the picture keeps its width while the reader steers and leaves most of a phone's picture free, and it shows no blank line; fails_when=a line outgrows the box (the screen rate and the longest frame on one line were 37 characters) or a blank line pads it; why_new=design review, T14 fifth pass; seam=none; no_claim=the box's pixels
  it('keeps every line of the FPS readout within its box, with no blank line', () => {
    const big = { width: 3840, height: 2160, previewWidth: 3840, previewHeight: 2160 };
    const stats = { pageFps: 119.6, longestFrameMs: 108.4, picturesPerSecond: 120 };
    const states = [
      fpsLines({ state: 'done', progress: 1, previewing: false, sizes: big }, 120),
      fpsLines({ state: 'live', progress: 0, previewing: true, sizes: big }, 120),
      fpsLines({ state: 'live', progress: 0, previewing: true, sizes: big, stats }, 120),
    ];
    for (const lines of states) {
      expect(lines.length, JSON.stringify(lines)).toBeLessThanOrEqual(FPS_LINES);
      for (const line of lines) {
        expect(line.length, line).toBeLessThanOrEqual(FPS_LINE_CHARS);
        expect(line.trim(), JSON.stringify(lines)).not.toBe('');
      }
    }
  });

  // Value: protects=the preset note reserves the height of its longest text (the CSS draws data-keep, invisible, under the note shown), so choosing a preset or steering never moves the controls below, and the opening note without a scene says so plainly; fails_when=data-keep is empty or not the longest of OWN_VIEW, the opening note and the preset descriptions, or openingNote() without a view changes; why_new=testing review, T14 fourth pass (either mutation passed every test); seam=none; no_claim=the layout's heights (jsdom lays nothing out)
  it('reserves the longest preset note, and names the opening view without a scene', async () => {
    expect(openingNote()).toBe('The view the figure opens with.');
    const { figure } = await mount();
    const start = viewOfScene(demo);
    const notes = [OWN_VIEW, openingNote(start), ...presetsFor(start).map((p) => p.description)];
    const longest = notes.reduce((x, y) => (y.length > x.length ? y : x));
    expect(figure.querySelector<HTMLElement>('.warp-preset-note')!.dataset.keep).toBe(longest);
  });

  // Value: protects=the reader's target rate reaches the controller's preview budget, and the switches below the picture do not steer it (a click on them neither orbits nor zooms); fails_when=the select is not wired to setPreviewTarget, or the switches move back into the frame, whose handlers take their events and steer; why_new=the target rate and its switches are new (the owner's request, T14 second review pass), and moved below the picture; seam=FakeHandle.previewBudgets via the controller; no_claim=the budget's policy (budget.test.ts)
  it('takes the target rate below the picture, and its switches do not steer', async () => {
    const { engine, frame, scheduler } = await mount();
    const select = screen.getByLabelText('Min FPS') as HTMLSelectElement;
    expect(select.closest('.warp-frame')).toBeNull();
    expect([...select.options].map((o) => o.value)).toEqual(['30', '60', '120']);
    expect(select.value).toBe('60');
    const handle = engine.handles[0];
    await act(async () => {
      fireEvent.pointerDown(select, { pointerId: 1, clientX: 10, clientY: 10, buttons: 1 });
      fireEvent.pointerMove(frame, { pointerId: 1, clientX: 90, clientY: 10, buttons: 1 });
      fireEvent.keyDown(select, { key: 'ArrowRight' });
      fireEvent.wheel(select, { deltaY: -100 });
    });
    expect(handle.updates).toEqual([]);
    await act(async () => fireEvent.change(select, { target: { value: '120' } }));
    expect(select.value).toBe('120');
    // Steering now aims at 120 previews a second: on a 120 Hz page, a drag
    // whose previews arrive every second frame (60 a second) is no longer
    // enough to grow them, as it would be at 60.
    scheduler.frameMs = 1000 / 120;
    handle.previewing = true;
    await act(async () => {
      for (let i = 0; i < 80; i++) {
        handle.update(`{"camera": ${i}}`);
        if (i % 2 === 0) handle.pictures += 1;
        scheduler.tick();
      }
    });
    expect(handle.previewBudgets).toEqual([100_000]);
  });
});

// Demo 6's figure (s4.tsx): the same OrbitView with the desert's camera
// model (components/ground.tsx) and the height assets fetched before the
// renderer starts.
describe('OrbitView with the desert model', () => {
  const s4Text = readFileSync(join(site, 'public/demo/s4/papoose.json'), 'utf8');
  const s4 = JSON.parse(s4Text) as SceneFile;

  type Camera = SceneFile['camera'];
  /** Degrees clockwise from north, and up from level, the camera looks. */
  const heading = (c: Camera) =>
    (Math.atan2(c.look_at[0] - c.position[0], c.look_at[1] - c.position[1]) * 180) / Math.PI;
  const pitch = (c: Camera) => {
    const d = [0, 1, 2].map((i) => c.look_at[i] - c.position[i]);
    return (Math.asin(d[2] / Math.hypot(...d)) * 180) / Math.PI;
  };
  /** Where `c` stands after `metres` along `headingDeg` (clockwise from north). */
  const along = (c: Camera, headingDeg: number, metres: number) => {
    const h = (headingDeg * Math.PI) / 180;
    return [c.position[0] + metres * Math.sin(h), c.position[1] + metres * Math.cos(h)];
  };
  const expectAt = (c: Camera, xy: number[], what: string) => {
    expect(c.position[0], what).toBeCloseTo(xy[0], 2);
    expect(c.position[1], what).toBeCloseTo(xy[1], 2);
  };
  const turned = (a: number, b: number) => ((a - b + 540) % 360) - 180;

  /**
   * Scrolls `figure` into view and lets its start finish, live or failed:
   * the desert's starts wait for the scene file, prepareStart and, with a
   * FlowEngine, a renderer that loads a macrotask late, so one settle is
   * not always enough.
   */
  const finished = async (figure: HTMLElement) => {
    for (let i = 0; i < 20 && figure.dataset.state === 'starting'; i++) await act(settle);
  };
  const started = async (figure: HTMLElement) => {
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    await finished(figure);
  };
  const goLive = async (figure: HTMLElement) => {
    await started(figure);
    expect(figure.dataset.state).toBe('live');
  };

  /**
   * A renderer whose flow of 1c or more (the bubble's speed, its sixth
   * number) reaches 70 m from the bubble's centre, and whose helper answers
   * only once prepare has resolved, a macrotask after it is called, as the
   * WASM module's does once loaded.
   */
  class FlowEngine extends FakeEngine {
    asked: number[][] = [];
    private loaded = false;
    override async prepare(): Promise<void> {
      await super.prepare();
      await new Promise((resolve) => setTimeout(resolve, 0));
      this.loaded = true;
    }
    staticPoint(bubbles: Float64Array, x: number, y: number, z: number, dx: number, dy: number, dz: number) {
      if (!this.loaded) return undefined;
      const fields = [...bubbles];
      this.asked.push(fields);
      const point = [x, y, z];
      const direction = [dx, dy, dz];
      const away = point.map((p, i) => p - fields[i]);
      const r = Math.hypot(...away);
      if (fields[5] < 1 || r >= 70) return Float64Array.from(point);
      const b = away.reduce((sum, a, i) => sum + a * direction[i], 0);
      const s = -b + Math.sqrt(b * b - (r * r - 70 * 70));
      return Float64Array.from(point.map((p, i) => p + s * direction[i]));
    }
  }

  // Value: protects=Demo 6's figure starts the renderer with the height assets prepareStart fetched, on the poster's camera, orbiting, and turning orbiting off there keeps that camera; its own controls walk and turn the reader as its legend says: W, A, S, D (in either case) and the up arrow walk, the side arrows turn, Shift and an arrow look up or down, the wheel walks forward, a drag grabs the scene; and it keeps one field-of-view slider, in its Camera card, steering the camera; fails_when=the model's cards drop the field-of-view slider the figure hands them or the figure renders a second one, the start options lose the assets or are read before they arrive, OrbitView stops asking the model for its own keys or lower-casing them, or a control of the ground model walks or turns the wrong way; why_new=the camera-model seam and the ground model are new (T20) and only the local WebGPU test drove them, by presets and dials; seam=none (FakeEngine stands in for the WASM renderer); no_claim=the ground the walker stands on (the fake has no terrainHeight: the file's eye height holds)
  it("starts on the fetched assets and walks and turns the reader as Demo 6's legend says", async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    const assets = new Map([['a'.repeat(64), new Uint8Array([1, 2, 3])]]);
    const prepareStart = vi.fn(async () => ({ assets }));
    const engine = new FakeEngine();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={prepareStart}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    const frame = figure.querySelector<HTMLElement>('.warp-frame')!;
    await started(figure);
    expect(prepareStart).toHaveBeenCalledWith('demo/s4/papoose.json', s4Text, false);
    expect(engine.options).toEqual([{ assets, interactive: true, previewFirst: false }]);
    expect(JSON.parse(engine.scenes[0]).camera).toEqual(s4.camera);
    const application = figure.querySelector('[role="application"]')!;
    expect(application.getAttribute('aria-roledescription')).toBe('desert view');
    expect(application.getAttribute('aria-label')).toBe(GROUND_LEGEND);

    // It opens orbiting the craft. Turning orbiting off at the opening
    // camera keeps it (no new scene), and the walking keys below follow.
    const orbit = screen.getByRole('checkbox', { name: 'Orbit the craft' }) as HTMLInputElement;
    expect(orbit.checked).toBe(true);
    await act(async () => fireEvent.click(orbit));
    expect(orbit.checked).toBe(false);
    expect(engine.handles[0].updates).toHaveLength(0);

    const camera = () => lastCamera(engine).camera;
    const press = async (init: { key: string; shiftKey?: boolean }) => {
      await act(async () => fireEvent.keyDown(frame, init));
      return camera();
    };
    const start = camera();
    const h = heading(start);
    // W: two metres forward, at the file's eye height while the live view
    // knows no ground.
    const w = await press({ key: 'w' });
    expectAt(w, along(start, h, 2), 'W');
    expect(w.position[2]).toBe(start.position[2]);
    // A capital D (Shift or Caps Lock) steps right, A left, S back.
    const d = await press({ key: 'D', shiftKey: true });
    expectAt(d, along(w, h + 90, 2), 'D');
    const a = await press({ key: 'a' });
    expectAt(a, along(d, h - 90, 2), 'A');
    const s = await press({ key: 's' });
    expectAt(s, along(a, h + 180, 2), 'S');
    // The up arrow walks; the side arrows turn on the spot; Shift and an
    // arrow look up.
    const up = await press({ key: 'ArrowUp' });
    expectAt(up, along(s, h, 2), 'ArrowUp');
    const left = await press({ key: 'ArrowLeft' });
    expectAt(left, [up.position[0], up.position[1]], 'ArrowLeft');
    expect(turned(heading(left), heading(up))).toBeCloseTo(-5, 1);
    const looked = await press({ key: 'ArrowUp', shiftKey: true });
    expectAt(looked, [left.position[0], left.position[1]], 'Shift+ArrowUp');
    expect(pitch(looked) - pitch(left)).toBeCloseTo(5, 1);
    expect(heading(looked)).toBeCloseTo(heading(left), 1);
    // A key the model does not know is left to the page.
    const updates = engine.handles[0].updates.length;
    expect(fireEvent.keyDown(frame, { key: 'q' })).toBe(true);
    expect(engine.handles[0].updates).toHaveLength(updates);

    // A wheel notch towards the picture walks eight metres forward.
    await act(async () => fireEvent.wheel(frame, { deltaY: -100 }));
    const wheeled = camera();
    expectAt(wheeled, along(looked, heading(looked), 8), 'wheel');
    // A drag to the right turns the walker left: the scene follows the
    // pointer (jsdom lays nothing out, so a pixel turns a whole field of
    // view).
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 1, clientX: 10, clientY: 10, buttons: 1 });
      fireEvent.pointerMove(frame, { pointerId: 1, clientX: 11, clientY: 10, buttons: 1 });
      fireEvent.pointerUp(frame, { pointerId: 1 });
    });
    const dragged = camera();
    expectAt(dragged, [wheeled.position[0], wheeled.position[1]], 'drag');
    expect(turned(heading(dragged), heading(wheeled))).toBeCloseTo(-dragged.vertical_fov_deg, 1);

    // One field-of-view slider, in the Camera card the model lays out (the
    // figure hands it over and renders none of its own), and it steers.
    const fov = within(figure).getAllByRole('slider', { name: 'Field of view' });
    expect(fov).toHaveLength(1);
    expect(within(within(figure).getByRole('group', { name: 'Camera' })).getByRole('slider')).toBe(fov[0]);
    await act(async () => {
      fireEvent.change(fov[0], { target: { value: '50' } });
    });
    expect(camera().vertical_fov_deg).toBe(50);
  });

  // Value: protects=a walking reader stands on the ground the renderer stands on: after a switch of site the scene is sent again on the new site's ground, and after the figure restarts (scrolled away and back) on the ground the new start knows, instead of the eye at the file's height inside a hill or tens of metres over the other site; the scene controls form a group of their own; fails_when=OrbitView never re-places the view once the renderer's ground changes (reground), or sends it again when nothing moves; why_new=review finding (five reviewers: a stale eye height after a site switch or a restart); seam=a FakeHandle whose terrainHeight follows the last scene it took; no_claim=the WASM view's own ground (crates/web's Grounds tests)
  it('stands the walker on the ground the renderer stands on, after a site switch and a restart', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    const prepareStart = vi.fn(async () => ({}));
    const engine = new FakeEngine();
    /** A view whose ground is Papoose's 55 m knob or Arizona's flat, as its last scene says. */
    const groundHandle = () => {
      const handle = new FakeHandle();
      const siteOf = (json: string) =>
        (JSON.parse(json) as SceneFile).entities.find((e) => (e as { kind?: string }).kind === 'environment') as {
          site: string;
        };
      handle.terrainHeight = () => {
        const json = handle.updates.at(-1) ?? engine.scenes.at(-1)!;
        return siteOf(json).site === 'arizona' ? 0 : 55;
      };
      return handle;
    };
    engine.next = groundHandle();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={prepareStart}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await started(figure);
    expect(screen.getByRole('group', { name: 'The site, the craft and its warp bubble' })).toBeTruthy();
    const eye = () => lastCamera(engine).camera.position[2];
    // Opening at the file's own camera: nothing to send again.
    expect(engine.handles[0].updates).toHaveLength(0);
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'From the ridge' })));
    expect(eye()).toBeCloseTo(55 + 1.7, 6);
    // Arizona: the edit goes out on the old ground, then once more on the new.
    await act(async () => fireEvent.change(screen.getByLabelText('Desert'), { target: { value: 'arizona' } }));
    expect(eye()).toBeCloseTo(1.7, 6);
    await act(async () => fireEvent.change(screen.getByLabelText('Desert'), { target: { value: 'papoose' } }));
    expect(eye()).toBeCloseTo(55 + 1.7, 6);
    const sent = engine.handles[0].updates.length;
    // Scrolled away and back: the new start is placed before its ground is
    // known, then once more on it.
    engine.next = groundHandle();
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    await started(figure);
    expect(engine.handles).toHaveLength(2);
    expect(eye()).toBeCloseTo(55 + 1.7, 6);
    expect(engine.handles[1].updates).toHaveLength(1);
    expect(sent).toBeGreaterThan(0);
  });

  // Value: protects=the bubble's presets and five dials go out as the scene's warp_bubble (Off drops it, a dial moved while off starts from Hover, the wall dial is logarithmic in 100 steps), a flow past 0.9c at the camera moves it with a note, in later starts too (the figure left the viewport and came back), and both notes keep their place (the longest text under them) while the preset's is announced; fails_when=a preset or dial reaches the wrong field, LogDial maps linearly, the controls lose the live world, the controller drops staticPoint's answer, asks a live view that a restart has not made yet, or a note mounts or resizes with its text; why_new=only the local WebGPU test drove the bubble's controls, and red-team review found the restart refused; seam=none (a FlowEngine with a staticPoint); no_claim=static_point's search (crates/web)
  it("sends the bubble's presets and dials as the scene's bubble, and keeps the camera out of its flow", async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    const engine = new FlowEngine();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={async () => ({})}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await goLive(figure);
    type Entity = { kind?: string } & Record<string, unknown>;
    const bubbleSent = () => (lastCamera(engine).entities as Entity[]).find((e) => e.kind === 'warp_bubble');
    const presets = within(screen.getByRole('group', { name: 'Warp bubble' }));
    const pressed = () =>
      presets
        .getAllByRole('button')
        .filter((b) => b.getAttribute('aria-pressed') === 'true')
        .map((b) => b.textContent);
    const slider = (label: string) => screen.getByLabelText(label, { exact: true }) as HTMLInputElement;
    const slide = (label: string, value: number) =>
      act(async () => fireEvent.change(slider(label), { target: { value: String(value) } }));
    const note = 'the camera stands just outside that flow';
    // The file's own bubble is Time distortion. Both notes keep the place
    // of their longest text (the out-of-flow one while empty), the preset
    // note is announced, and "preview" links to the page's paragraph on it.
    expect(pressed()).toEqual(['Time distortion']);
    const bubbleNote = figure.querySelector('.warp-bubble-note')!;
    const longest = [...BUBBLE_PRESETS, ...LAZAR_PRESETS].map((p) => p.description).reduce((a, b) => (b.length > a.length ? b : a));
    expect(bubbleNote.getAttribute('data-keep')).toBe(longest);
    expect(bubbleNote.querySelector('[aria-live="polite"]')!.textContent).toMatch(/clocks inside run at 30 %/);
    const flowNote = figure.querySelector('.warp-flow-note')!;
    expect(flowNote.getAttribute('data-keep')).toContain(note);
    expect(flowNote.textContent).toBe('');
    expect(presets.getByRole('link', { name: 'preview' }).getAttribute('href')).toBe('#bubble-preview');

    // Travel: space streams sideways, west, at 0.85c around the craft's middle.
    await act(async () => fireEvent.click(presets.getByRole('button', { name: 'Travel' })));
    expect(bubbleSent()).toMatchObject({
      centre: [0, 0, 5.44],
      radius: 16,
      wall: 1.5,
      speed: 0.85,
      direction: [-1, 0, 0],
      clock_rate: 1,
    });
    expect(pressed()).toEqual(['Travel']);
    expect(screen.getByText(/Space streams sideways, west, at 0\.85c/)).toBeTruthy();
    expect(slider('Flow direction').getAttribute('aria-valuetext')).toBe('sideways');
    // The wall's slider is logarithmic: 1.5 m sits at ln(7.5)/ln(50) of
    // its 100 steps, and its middle is √(0.2 × 10) m.
    expect(slider('Wall').value).toBe('52');
    await slide('Wall', 50);
    expect(bubbleSent()!.wall).toBe(1.414);
    expect(pressed()).toEqual([]);
    expect(screen.getByText('Your own bubble.')).toBeTruthy();

    // Off: no bubble, the dials dimmed; moving one starts from Hover's.
    await act(async () => fireEvent.click(presets.getByRole('button', { name: 'Off' })));
    expect(bubbleSent()).toBeUndefined();
    expect(figure.querySelector('.warp-bubble-dials')!.getAttribute('data-off')).toBe('true');
    await slide('Radius', 30);
    expect(bubbleSent()).toMatchObject({ radius: 30, wall: 1.5, speed: 0.6, direction: [0, 0, -1], clock_rate: 0.7 });

    // Hover at 0.6c leaves the camera 58 m out where the file puts it; at
    // 2c the live view moves it out of the flow along the line from the
    // bubble's centre, still looking where the file looks, and says so.
    await act(async () => fireEvent.click(presets.getByRole('button', { name: 'Hover' })));
    expect(lastCamera(engine).camera.position).toEqual(s4.camera.position);
    expect(screen.queryByText(note, { exact: false })).toBeNull();
    await slide('Flow', 2);
    const camera = lastCamera(engine).camera;
    const centre = [0, 0, 5.44];
    const from = (p: number[]) => p.map((c, i) => c - centre[i]);
    expect(Math.hypot(...from(camera.position))).toBeCloseTo(70, 2);
    const [a, b] = [from(camera.position), from(s4.camera.position)];
    const cosine = a.reduce((sum, c, i) => sum + c * b[i], 0) / (Math.hypot(...a) * Math.hypot(...b));
    // On the line, but for a few centimetres up onto the ground: this fake
    // renderer knows no ground, so the orbit keeps a metre above the
    // origin's (z = 0), and 70 m out the line has come down to 0.94 m.
    expect(cosine).toBeCloseTo(1, 5);
    expect(camera.position[2]).toBeGreaterThanOrEqual(1);
    expect(camera.look_at).toEqual(s4.camera.look_at);
    expect(engine.asked.at(-1)).toEqual([0, 0, 5.44, 16, 1.5, 2, 0, 0, -1, 0.7, 0]);
    expect(screen.getByText(note, { exact: false })).toBeTruthy();
    // Scrolled away and back: the new start's own scene stands out of the
    // flow too (the live view that would refuse it does not exist yet).
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    await goLive(figure);
    expect(engine.starts).toBe(2);
    const restarted = (JSON.parse(engine.scenes.at(-1)!) as SceneFile).camera.position;
    expect(Math.hypot(...from(restarted))).toBeCloseTo(70, 2);
    // Back below light: the camera returns and the note goes.
    await slide('Flow', 0.5);
    expect(lastCamera(engine).camera.position).toEqual(s4.camera.position);
    expect(screen.queryByText(note, { exact: false })).toBeNull();

    // Lazar's Delta: three lobes, the craft lifted to the preset's hover
    // (the hull's position is its belly), the dials on the lobes' own ranges.
    const lazar = within(screen.getByRole('group', { name: 'Lazar’s amplifiers' }));
    await act(async () => fireEvent.click(lazar.getByRole('button', { name: 'Delta' })));
    const sent = lastCamera(engine).entities as Entity[];
    expect(sent.filter((e) => e.kind === 'warp_bubble').map((e) => e.id)).toEqual(['delta-1', 'delta-2', 'delta-3']);
    expect((sent.find((e) => e.kind === 'hull')!.position as number[])[2]).toBe(LAZAR_PRESETS.find((p) => p.name === 'Delta')!.hover);
    expect(lazar.getByRole('button', { name: 'Delta' }).getAttribute('aria-pressed')).toBe('true');
    expect(pressed()).toEqual([]);
    expect(slider('Clock rate').getAttribute('aria-valuetext')).toBe('×0.70');
    await slide('Clock rate', 0);
    expect((lastCamera(engine).entities as Entity[]).find((e) => e.kind === 'warp_bubble')!.clock_rate).toBe(0.67);
    // The heart: one bubble around the craft, shaped, lifted higher.
    await act(async () => fireEvent.click(lazar.getByRole('button', { name: 'Heart' })));
    const hearts = (lastCamera(engine).entities as Entity[]).filter((e) => e.kind === 'warp_bubble');
    expect(hearts.map((e) => [e.id, e.shape])).toEqual([['bubble', 'heart']]);
    expect(lazar.getByRole('button', { name: 'Heart' }).getAttribute('aria-pressed')).toBe('true');
  });

  // Value: protects=a scene file whose camera stands in a flow past 0.9c (the validator takes up to 1c) starts with the camera already moved out: the scene is built once the renderer, whose helper moves it, has loaded; fails_when=loadScene builds the scene before the renderer's promise resolves, so the first start shows the camera in the flow; why_new=the restart fix passes the renderer's load to loadScene; seam=FlowEngine, whose helper answers only once prepare has resolved (a macrotask after the scene file); no_claim=the real module's load
  it('places the camera with the renderer once it has loaded', async () => {
    const inFlow = JSON.parse(s4Text) as SceneFile;
    const bubble = (inFlow.entities as { kind?: string; speed?: number }[]).find((e) => e.kind === 'warp_bubble')!;
    bubble.speed = 1;
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify(inFlow), { status: 200 })),
    );
    const engine = new FlowEngine();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={async () => ({})}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await goLive(figure);
    expect(engine.starts).toBe(1);
    const started = (JSON.parse(engine.scenes[0]) as SceneFile).camera.position;
    const centre = [0, 0, 5.44];
    expect(Math.hypot(...started.map((c, i) => c - centre[i]))).toBeCloseTo(70, 2);
    expect(screen.getByText('the camera stands just outside that flow', { exact: false })).toBeTruthy();
  });

  // Value: protects=a start after one that failed prepares afresh (Retry fetches the height assets again past every cache), the first does not; fails_when=OrbitView stops telling prepareStart a start follows a failure; why_new=review finding (an asset that failed its hash stayed cached across Retry); seam=none; no_claim=the fetch itself (assets.test.ts)
  it('prepares afresh after a failed start', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    const prepareStart = vi.fn(async () => ({}));
    const engine = new FakeEngine();
    engine.failNext = new SceneError('asset 0123…: its BLAKE3 hash is 4567…, not its name');
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={prepareStart}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await started(figure);
    expect(figure.dataset.state).toBe('failed');
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
      await settle();
    });
    await finished(figure);
    expect(prepareStart.mock.calls.map((call) => (call as unknown[])[2])).toEqual([false, true]);
    expect(figure.dataset.state).toBe('live');
    // The Retry fetched the scene file again too, past the figure's copy.
    expect(fetch).toHaveBeenCalledTimes(2);
  });

  // Value: protects=the controls take no moves until a start has built its scene: while the renderer still loads, a move would find no scene file to build its own from and be dropped; fails_when=the controls are enabled as soon as the view exists (a click on a preset during the first load does nothing, which CI's slower runner hit); why_new=the controls now stay usable off screen; seam=a FakeEngine whose prepare is held open; no_claim=the controls' look
  it('takes moves only once a start has built its scene', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    class Held extends FakeEngine {
      release = () => {};
      override prepare(): Promise<void> {
        return new Promise((resolve) => {
          this.release = resolve;
        });
      }
    }
    const engine = new Held();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={async () => ({})}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    const camera = () => screen.getByRole('group', { name: 'Camera and scene' }) as HTMLFieldSetElement;
    expect(figure.dataset.state).toBe('starting');
    expect(camera().disabled).toBe(true);
    await act(async () => {
      engine.release();
      await settle();
    });
    await started(figure);
    expect(figure.dataset.state).toBe('live');
    expect(camera().disabled).toBe(false);
  });

  // Value: protects=the Hover and Tilt dials, orbiting, leave the camera where it stands and turn it to the craft (the view reaches moveCraft through the controls), after an orbit drag as from the opening view; fails_when=a dial sets the hover or the tilt alone, so the orbit carries the camera with the craft (up and down with the hover, up to 8 m up and sideways with the tilt, which lifts and leans the hull); why_new=the reader asked for the camera to keep its height when the craft moves, and only the Hover dial was driven; seam=none; no_claim=moveCraft's geometry (ground.test.ts)
  it('keeps the orbiting camera in place when the Hover and Tilt dials move the craft', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    const engine = new FakeEngine();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={async () => ({})}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await goLive(figure);
    // Orbit a little first: the view leaves the file's camera.
    await act(async () => fireEvent.keyDown(figure.querySelector<HTMLElement>('.warp-frame')!, { key: 'ArrowLeft' }));
    const before = lastCamera(engine).camera;
    await act(async () =>
      // The logarithmic dial's last step: the top of the range, 100 m.
      fireEvent.change(screen.getByLabelText('Hover', { exact: true }), { target: { value: '100' } }),
    );
    const after = lastCamera(engine).camera;
    after.position.forEach((p, i) => expect(p).toBeCloseTo(before.position[i], 2));
    expect(after.look_at).toEqual([0, 0, 102.44]);
    expect((lastCamera(engine).entities as { kind?: string; position?: number[] }[]).find((e) => e.kind === 'hull')!.position).toEqual([0, 0, 100]);
    // Tilted 45°, the hull is lifted by its drop and its middle leans south.
    await act(async () =>
      fireEvent.change(screen.getByLabelText('Tilt', { exact: true }), { target: { value: '45' } }),
    );
    const tilted = lastCamera(engine).camera;
    tilted.position.forEach((p, i) => expect(p).toBeCloseTo(before.position[i], 2));
    const pivot = Number((100 + tiltDrop(45)).toFixed(3));
    const s = Math.SQRT1_2;
    tilted.look_at.forEach((v, i) => expect(v).toBeCloseTo([0, -2.44 * s, pivot + 2.44 * s][i], 2));
    expect((lastCamera(engine).entities as { kind?: string; position?: number[] }[]).find((e) => e.kind === 'hull')!.position).toEqual([0, 0, pivot]);
  });

  // Value: protects=a page can start its figure's Min FPS elsewhere than 60 (Demo 6 starts at 30): the select shows it and the previews aim at it; fails_when=OrbitView ignores previewTarget, or the controller keeps DEFAULT_TARGET; why_new=the reader asked for 30 as the S4 page's default; seam=none; no_claim=the controller's budget at that rate (budget.test.ts), the rate a real GPU reaches (the WebGPU e2e test)
  it('starts its Min FPS where the page says', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    const engine = new FakeEngine();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={async () => ({})}
        previewTarget={30}
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await started(figure);
    const select = screen.getByLabelText('Min FPS', { exact: false }) as HTMLSelectElement;
    expect(select.value).toBe('30');
  });

  // Value: protects=OrbitView's two-stage loading overlay shows capitalized preparingNote immediately while fetching the scene file and running prepareStart, transitions to 'Compiling GPU shaders…' once prepareStart completes and the GPU compiles, hides once live or scrolled out of view, and resets preparing in finally when prepareStart fails so a subsequent Retry starts cleanly; fails_when=setPreparing(true) moves back after sceneText.load (flashing shader text during scene fetch), startingNote stops reaching FigureFrame, finally drops setPreparing(false) on error, or .warp-loading remains mounted on failed/poster states; why_new=renderer.test.tsx tests only Renderer without startingNote on the happy path starting -> live and never covers OrbitView's preparing lifecycle or error/cancel paths; seam=none; no_claim=CSS spinner animation or WebGPU shader compile duration in Chrome
  it('shows preparingNote during scene/asset load, switches to shader compile, and clears on live, failure, or scroll-away', async () => {
    let releaseFetch = () => {};
    vi.stubGlobal(
      'fetch',
      vi.fn(
        () =>
          new Promise<Response>((resolve) => {
            releaseFetch = () => resolve(new Response(s4Text, { status: 200 }));
          }),
      ),
    );
    let releaseAssets: () => void = () => {};
    let rejectAssets: (err: Error) => void = () => {};
    const prepareStart = vi.fn(
      () =>
        new Promise<Partial<StartOptions>>((resolve, reject) => {
          releaseAssets = () => resolve({});
          rejectAssets = reject;
        }),
    );
    const engine = new FakeEngine();
    engine.hold = true;
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareStart={prepareStart}
        preparingNote="loading the terrain"
        alt="the desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    // Before scrolling into view: no loading overlay.
    expect(figure.querySelector('.warp-loading')).toBeNull();

    // While fetching scene JSON: already shows preparingNote (not shader compile).
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    let overlay = figure.querySelector('.warp-loading')!;
    expect(overlay).toBeTruthy();
    expect(overlay.querySelector('.warp-loading-title')!.textContent).toBe('Loading the terrain…');
    expect(overlay.querySelector('.warp-loading-detail')!.textContent).toBe('Preparing the live WebGPU renderer');
    expect(screen.getByText(/f32 GPU still · loading the terrain/)).toBeTruthy();

    // Scene JSON arrives, now waiting on prepareStart; fails with terrain missing.
    await act(async () => {
      releaseFetch();
      await settle();
    });
    expect(prepareStart).toHaveBeenCalledTimes(1);
    expect(figure.querySelector('.warp-loading-title')!.textContent).toBe('Loading the terrain…');

    await act(async () => {
      rejectAssets(new SceneError('terrain missing (HTTP 404)'));
      await settle();
    });
    expect(figure.dataset.state).toBe('failed');
    expect(figure.querySelector('.warp-loading')).toBeNull();
    expect(screen.getByRole('alert').textContent).toContain('terrain missing (HTTP 404)');

    // Retry: preparing transitions to shader compile once prepareStart resolves, then hides on live.
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    expect(figure.querySelector('.warp-loading-title')!.textContent).toBe('Loading the terrain…');

    await act(async () => {
      releaseAssets();
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    overlay = figure.querySelector('.warp-loading')!;
    expect(overlay.querySelector('.warp-loading-title')!.textContent).toBe('Compiling GPU shaders…');
    expect(overlay.querySelector('.warp-loading-detail')!.textContent).toBe(
      'First load takes a few seconds — the page is not frozen',
    );
    expect(screen.getByText(/f32 GPU still · compiling GPU shaders/)).toBeTruthy();

    // Scrolling out of view while compiling shaders hides the overlay.
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    expect(figure.dataset.state).toBe('poster');
    expect(figure.querySelector('.warp-loading')).toBeNull();

    // Scrolling back in completes through shader compile to live and unmounts the overlay.
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    await act(async () => {
      releaseAssets();
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    expect(figure.querySelector('.warp-loading-title')!.textContent).toBe('Compiling GPU shaders…');
    await act(async () => {
      engine.resolve();
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
    expect(figure.querySelector('.warp-loading')).toBeNull();
  });

  // Value: protects=OrbitView's preparingLoad token prevents a stale prepareStart finally block from clearing the loading note when a figure scrolls out and back in before the first prepareStart settles; fails_when=loadScene unconditionally calls setPreparing(false) in finally without checking invocation ownership; why_new=review finding (specialist-batched): overlapping scroll-out/scroll-back during prepareStart was untested; seam=none; no_claim=real browser IntersectionObserver timing
  it('keeps preparingNote when a stale prepareStart settles after scroll-out and scroll-back', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
    const resolvers: Array<() => void> = [];
    const prepareStart = vi.fn(
      () =>
        new Promise<Record<string, never>>((resolve) => {
          resolvers.push(() => resolve({}));
        }),
    );
    const engine = new FakeEngine();
    engine.hold = true;
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        model={ground}
        prepareStart={prepareStart}
        preparingNote="loading the terrain"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        alt="Desert"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;

    // Start #1 enters prepareStart.
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(resolvers).toHaveLength(1);
    expect(figure.querySelector('.warp-loading-title')!.textContent).toBe('Loading the terrain…');

    // Scroll out then immediately back in: start #2 enters prepareStart while #1 is still pending.
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(resolvers).toHaveLength(2);
    expect(figure.querySelector('.warp-loading-title')!.textContent).toBe('Loading the terrain…');

    // Stale start #1 settles first: overlay must still show preparingNote for start #2.
    await act(async () => {
      resolvers[0]();
      await settle();
    });
    expect(figure.querySelector('.warp-loading-title')!.textContent).toBe('Loading the terrain…');

    // Active start #2 settles: transitions to GPU shader compile.
    await act(async () => {
      resolvers[1]();
      await settle();
    });
    expect(figure.querySelector('.warp-loading-title')!.textContent).toBe('Compiling GPU shaders…');
  });
});

describe('OrbitView with the voyage model', () => {
  // Value: protects=OrbitView with voyage model validates/clamps cruise speed, keeps active preset during tick, switches to SR safely, and wires Space and optical toggles; fails_when=blank cruise speed becomes 0.1 instead of reverting, tick clears preset, SR keeps bubble dials or speed > 0.99 c, or Space/toggles fail; why_new=no unit or DOM test mounts OrbitView with model={voyage} or tests VoyageSceneControls and OrbitView.tick; seam=none; no_claim=WebGPU pixel rendering or HDR canvas tone mapping (webgpu.spec.ts)
  it('voyage cockpit: cruise speed clamping, tick preserves presets, SR mode, and optical toggles', async () => {
    const voyageText = readFileSync(join(site, 'public/demo/voyage.json'), 'utf8');
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(voyageText, { status: 200 })),
    );
    const rafQueue = new Map<number, FrameRequestCallback>();
    let nextRafId = 1;
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      const id = nextRafId++;
      rafQueue.set(id, cb);
      return id;
    });
    vi.stubGlobal('cancelAnimationFrame', (id: number) => {
      rafQueue.delete(id);
    });

    const engine = new FakeEngine();
    const view = render(
      <OrbitView
        scene="demo/voyage.json"
        model={voyage}
        poster="demo/voyage.png"
        width={1280}
        height={720}
        alt="Warp voyage"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    const frame = figure.querySelector<HTMLElement>('.warp-frame')!;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });

    type ParsedVoyageScene = {
      entities: Array<{
        kind: string;
        velocity?: [number, number, number];
        distance?: number;
        doppler?: boolean;
        hdr?: boolean;
        galaxy?: boolean;
        starfield?: boolean;
      }>;
      sky?: { pattern?: string };
    };
    const lastScene = (): ParsedVoyageScene => {
      const handle = engine.handles.at(-1)!;
      return JSON.parse(handle.updates.at(-1) ?? engine.scenes.at(-1)!) as ParsedVoyageScene;
    };

    // Select Rear view (180°) preset and fire one animation frame: OrbitView.tick
    // advances distance without clearing the active preset's aria-pressed state.
    const rearButton = screen.getByRole('button', { name: 'Rear view (180°)' });
    await act(async () => fireEvent.click(rearButton));
    expect(rearButton.getAttribute('aria-pressed')).toBe('true');
    const beforeDist = lastScene().entities.find((e) => e.kind === 'voyage')?.distance ?? 0;
    const pendingRafs = [...rafQueue.values()];
    rafQueue.clear();
    expect(pendingRafs.length).toBeGreaterThan(0);
    await act(async () => {
      pendingRafs[0](performance.now() + 50);
    });
    const afterDist = lastScene().entities.find((e) => e.kind === 'voyage')?.distance ?? 0;
    expect(afterDist).toBeGreaterThan(beforeDist);
    expect(rearButton.getAttribute('aria-pressed')).toBe('true');

    // Space key pauses playback; Restart from 0 c resets time to 0 and resumes playing.
    await act(async () => fireEvent.keyDown(frame, { key: ' ' }));
    expect(screen.getByRole('button', { name: 'Play' }).getAttribute('aria-pressed')).toBe('false');
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Restart from 0 c' })));
    expect(screen.getByRole('button', { name: 'Pause' }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByLabelText('Flight time').getAttribute('aria-valuetext')).toBe('0.0 s');

    // Cruise speed input: valid input updates mode label; out-of-range values clamp to [0.1, 100].
    const peakInput = screen.getByLabelText('Warp voyage cruise speed in c') as HTMLInputElement;
    await act(async () => {
      fireEvent.focus(peakInput);
      fireEvent.change(peakInput, { target: { value: '50' } });
      fireEvent.blur(peakInput);
    });
    expect(peakInput.value).toBe('50');
    expect(screen.getByRole('button', { name: 'Warp voyage (0 → 50 c → 0)' })).toBeTruthy();

    await act(async () => {
      fireEvent.focus(peakInput);
      fireEvent.change(peakInput, { target: { value: '500' } });
      fireEvent.keyDown(peakInput, { key: 'Enter' });
    });
    expect(peakInput.value).toBe('100');

    await act(async () => {
      fireEvent.focus(peakInput);
      fireEvent.change(peakInput, { target: { value: '0.01' } });
      fireEvent.blur(peakInput);
    });
    expect(peakInput.value).toBe('0.1');

    // Switching to Relativistic rocket removes warp_bubble and disables bubble geometry dials.
    await act(async () =>
      fireEvent.click(screen.getByRole('button', { name: 'Relativistic rocket (0 → 0.96 c → 0)' })),
    );
    expect(lastScene().entities.map((e) => e.kind)).toEqual(['voyage']);
    expect((screen.getByLabelText('Bubble radius') as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByLabelText('Wall thickness') as HTMLInputElement).disabled).toBe(true);
    expect(screen.queryByLabelText('Warp voyage cruise speed in c')).toBeNull();

    // Switching to Manual rocket caps speed to <= 0.99 c and hides warp-only speed presets.
    await act(async () =>
      fireEvent.click(screen.getByRole('button', { name: 'Manual rocket (SR, 0–0.99 c)' })),
    );
    expect(screen.queryByRole('button', { name: '2 c' })).toBeNull();
    expect(screen.queryByRole('button', { name: '10 c' })).toBeNull();
    expect(lastScene().entities[0].velocity?.[0] ?? 1).toBeLessThanOrEqual(0.99);
    await act(async () => fireEvent.click(screen.getByRole('button', { name: '0.9 c' })));
    expect(lastScene().entities[0].velocity?.[0]).toBeCloseTo(0.9, 6);

    // Optical and diagnostic checkboxes propagate into the emitted scene JSON.
    await act(async () => fireEvent.click(screen.getByLabelText(/HDR output/)));
    expect(lastScene().entities[0].hdr).toBe(true);
    await act(async () => fireEvent.click(screen.getByLabelText(/Doppler shift/)));
    expect(lastScene().entities[0].doppler).toBe(false);
    await act(async () => fireEvent.click(screen.getByLabelText('Spiral galaxy')));
    expect(lastScene().entities[0].galaxy).toBe(false);
    await act(async () => fireEvent.click(screen.getByLabelText('3D foreground stars')));
    expect(lastScene().entities[0].starfield).toBe(false);
    await act(async () => fireEvent.click(screen.getByLabelText(/Numbered grid sky/)));
    expect(lastScene().sky?.pattern).toBe('numbered_grid');

    // Return to Warp voyage (currently 0.1 -> set 50) and clear input on blur:
    // clearing/blanking a numeric input must revert to the previous cruise speed (50), not coerce "" to 0 -> 0.1.
    await act(async () =>
      fireEvent.click(screen.getByRole('button', { name: /Warp voyage \(0 →/ })),
    );
    const peakAgain = screen.getByLabelText('Warp voyage cruise speed in c') as HTMLInputElement;
    await act(async () => {
      fireEvent.focus(peakAgain);
      fireEvent.change(peakAgain, { target: { value: '50' } });
      fireEvent.blur(peakAgain);
    });
    expect(peakAgain.value).toBe('50');
    await act(async () => {
      fireEvent.focus(peakAgain);
      fireEvent.change(peakAgain, { target: { value: '' } });
      fireEvent.blur(peakAgain);
    });
    expect(peakAgain.value).toBe('50');
  });

  // Value: protects=the HDR switch's label follows the display the window is on (matchMedia's change event), not the display the page opened on; fails_when=useMedia reads the query once, or never subscribes to change; why_new=jsdom has no matchMedia, so every other voyage test sees the SDR fallback only; seam=none; no_claim=whether a browser fires change when a window moves between displays
  it('relabels the HDR switch when the window moves to a display with another dynamic range', async () => {
    let hdr = false;
    const listeners = new Set<() => void>();
    vi.stubGlobal('matchMedia', (query: string) => ({
      get matches() {
        return query === '(dynamic-range: high)' && hdr;
      },
      media: query,
      addEventListener: (_: string, listener: () => void) => listeners.add(listener),
      removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
    }));
    const voyageText = readFileSync(join(site, 'public/demo/voyage.json'), 'utf8');
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(voyageText, { status: 200 })),
    );
    vi.stubGlobal('requestAnimationFrame', () => 1);
    vi.stubGlobal('cancelAnimationFrame', () => {});

    const view = render(
      <OrbitView
        scene="demo/voyage.json"
        model={voyage}
        poster="demo/voyage.png"
        width={1280}
        height={720}
        alt="Warp voyage"
        engine={new FakeEngine()}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(screen.getByLabelText(/HDR output/).closest('label')!.textContent).toContain('SDR display');
    expect(listeners.size).toBeGreaterThan(0);

    await act(async () => {
      hdr = true;
      for (const listener of listeners) listener();
    });
    expect(screen.getByLabelText(/HDR output/).closest('label')!.textContent).toContain('HDR display');
  });

  type ParsedVoyageScene = {
    camera: {
      position: [number, number, number];
      look_at: [number, number, number];
      vertical_fov_deg: number;
    };
    entities: Array<{
      kind: string;
      radius?: number;
      wall?: number;
      speed?: number;
      velocity?: [number, number, number];
      distance?: number;
    }>;
  };

  async function mountVoyage() {
    const voyageText = readFileSync(join(site, 'public/demo/voyage.json'), 'utf8');
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(voyageText, { status: 200 })),
    );
    // Hold animation frames so flight time stays deterministic during UI assertions.
    vi.stubGlobal('requestAnimationFrame', vi.fn(() => 1));
    vi.stubGlobal('cancelAnimationFrame', vi.fn());

    const engine = new FakeEngine();
    const view = render(
      <OrbitView
        scene="demo/voyage.json"
        model={voyage}
        poster="demo/voyage.png"
        width={1280}
        height={720}
        alt="Warp voyage"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    const frame = figure.querySelector<HTMLElement>('.warp-frame')!;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    const lastScene = (): ParsedVoyageScene => {
      const handle = engine.handles.at(-1)!;
      return JSON.parse(handle.updates.at(-1) ?? engine.scenes.at(-1)!) as ParsedVoyageScene;
    };
    return { engine, figure, frame, lastScene };
  }

  // Value: protects=voyage cockpit 360° pointer drag with yaw wraparound, wheel FOV zoom clamping to [35, 120], arrow-key steering with pitch clamped to [-85, 85], Home reset to opening look_at, and aim readout (forward/port/starboard/rear); fails_when=drag yaw fails to wrap across ±180°, pitch exceeds ±85° or emits redundant updates at bounds, wheel stops zooming FOV within [35, 120], Home fails to restore forward aim, or readout thresholds drift; why_new=Pass 1 voyage cockpit test only exercised presets, Space, cruise speed, modes, and toggles without pointer drag, wheel zoom, arrow keys, pitch bounds, Home reset, or aim readout; seam=none; no_claim=real browser pixel layout or pointer capture across OS windows
  it('voyage cockpit: 360° drag wrap, wheel FOV zoom, arrow keys, pitch bounds [-85, 85], Home reset, and aim readout', async () => {
    const { engine, figure, frame, lastScene } = await mountVoyage();
    const readout = () => figure.querySelector('.warp-view-readout .warp-readout')!.textContent!;
    const pitchDegOf = () => (Math.asin(lastScene().camera.look_at[2]) * 180) / Math.PI;
    const openingLookAt = lastScene().camera.look_at;

    // Opening aim is forward (|yaw| <= 10°).
    expect(readout()).toBe('forward · v = 2.00 c');

    // Arrow keys step 5° per press: +10° stays forward, +15° shows port, -15° shows starboard.
    await act(async () => {
      fireEvent.keyDown(frame, { key: 'ArrowLeft' });
      fireEvent.keyDown(frame, { key: 'ArrowLeft' });
    });
    expect(readout()).toBe('forward · v = 2.00 c');
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowLeft' }));
    expect(readout()).toBe('15° port · v = 2.00 c');
    expect(lastScene().camera.look_at[1]).toBeGreaterThan(0);

    await act(async () => {
      for (let i = 0; i < 6; i++) fireEvent.keyDown(frame, { key: 'ArrowRight' });
    });
    expect(readout()).toBe('15° starboard · v = 2.00 c');
    expect(lastScene().camera.look_at[1]).toBeLessThan(0);

    // Home resets yaw & pitch back to the opening forward look_at and activates Forward cockpit.
    await act(async () => fireEvent.keyDown(frame, { key: 'Home' }));
    expect(readout()).toBe('forward · v = 2.00 c');
    expect(screen.getByRole('button', { name: 'Forward cockpit' }).getAttribute('aria-pressed')).toBe('true');
    lastScene().camera.look_at.forEach((c, i) => expect(c).toBeCloseTo(openingLookAt[i], 6));

    // Pitch arrow keys clamp strictly to [-85°, +85°] with no redundant update past the clamp.
    await act(async () => {
      for (let i = 0; i < 20; i++) fireEvent.keyDown(frame, { key: 'ArrowUp' });
    });
    expect(pitchDegOf()).toBeCloseTo(85, 6);
    const updatesAtTop = engine.handles[0].updates.length;
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowUp' }));
    expect(pitchDegOf()).toBeCloseTo(85, 6);
    expect(engine.handles[0].updates.length).toBe(updatesAtTop);

    await act(async () => {
      for (let i = 0; i < 36; i++) fireEvent.keyDown(frame, { key: 'ArrowDown' });
    });
    expect(pitchDegOf()).toBeCloseTo(-85, 6);
    const updatesAtBottom = engine.handles[0].updates.length;
    await act(async () => fireEvent.keyDown(frame, { key: 'ArrowDown' }));
    expect(pitchDegOf()).toBeCloseTo(-85, 6);
    expect(engine.handles[0].updates.length).toBe(updatesAtBottom);

    // Home restores opening pitch before testing 360° pointer drag.
    await act(async () => fireEvent.keyDown(frame, { key: 'Home' }));
    expect(pitchDegOf()).toBeCloseTo((Math.asin(openingLookAt[2]) * 180) / Math.PI, 6);

    // 360° pointer drag (jsdom height=0 -> perPixel = fovDeg = 75°/px):
    // dx=-1 -> +75° port, dx=-1 -> +150° port, dx=-1 -> +225° wraps to -135° (135° starboard).
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 1, pointerType: 'mouse', button: 0, buttons: 1, clientX: 10, clientY: 10 });
      fireEvent.pointerMove(frame, { pointerId: 1, pointerType: 'mouse', buttons: 1, clientX: 9, clientY: 10 });
    });
    expect(readout()).toBe('75° port · v = 2.00 c');
    await act(async () => {
      fireEvent.pointerMove(frame, { pointerId: 1, pointerType: 'mouse', buttons: 1, clientX: 8, clientY: 10 });
    });
    expect(readout()).toBe('150° port · v = 2.00 c');

    // Four ArrowLeft steps (+20°) from +150° reach +170°, crossing the |yaw| >= 170° rear threshold.
    await act(async () => {
      fireEvent.pointerUp(frame, { pointerId: 1, pointerType: 'mouse', button: 0 });
      for (let i = 0; i < 4; i++) fireEvent.keyDown(frame, { key: 'ArrowLeft' });
    });
    expect(readout()).toBe('rear · v = 2.00 c');

    // Dragging across +180° wraps cleanly to starboard rather than clamping.
    await act(async () => {
      fireEvent.pointerDown(frame, { pointerId: 2, pointerType: 'mouse', button: 0, buttons: 1, clientX: 10, clientY: 10 });
      fireEvent.pointerMove(frame, { pointerId: 2, pointerType: 'mouse', buttons: 1, clientX: 9, clientY: 10 });
      fireEvent.pointerUp(frame, { pointerId: 2, pointerType: 'mouse', button: 0 });
    });
    // +170° + 75° = +245° -> wraps to -115° (115° starboard).
    expect(readout()).toBe('115° starboard · v = 2.00 c');

    // Wheel zooms FOV in (deltaY < 0) and out (deltaY > 0), clamped strictly to [35, 120].
    const fovBefore = lastScene().camera.vertical_fov_deg;
    await act(async () => fireEvent.wheel(frame, { deltaY: -100 }));
    const fovNarrower = lastScene().camera.vertical_fov_deg;
    expect(fovNarrower).toBeLessThan(fovBefore);

    await act(async () => fireEvent.wheel(frame, { deltaY: -10_000 }));
    expect(lastScene().camera.vertical_fov_deg).toBe(35);
    expect(screen.getByLabelText('Field of view').getAttribute('aria-valuetext')).toBe('35°');

    await act(async () => fireEvent.wheel(frame, { deltaY: 10_000 }));
    expect(lastScene().camera.vertical_fov_deg).toBe(120);
    expect(screen.getByLabelText('Field of view').getAttribute('aria-valuetext')).toBe('120°');

    // Home restores forward look direction after arbitrary drag + zoom.
    await act(async () => fireEvent.keyDown(frame, { key: 'Home' }));
    expect(readout()).toBe('forward · v = 2.00 c');
    lastScene().camera.look_at.forEach((c, i) => expect(c).toBeCloseTo(openingLookAt[i], 6));
  });

  // Value: protects=voyage Flight time scrubber, Bubble radius and Wall thickness sliders, and minWallFor wall-floor clamping in emitted warp_bubble JSON at high speed and large radius; fails_when=scrubbing Flight time fails to update speed/distance/horizon telemetry, bubble geometry sliders stop updating warp_bubble radius/wall, or emitted wall drops below minWallFor(radius, speed) at 100 c and radius 24; why_new=no test drives Flight time, Bubble radius, or Wall thickness sliders through OrbitView or verifies minWallFor clamping through UI state; seam=none; no_claim=f32 GPU integrator step convergence inside the bubble wall (gpu_flat_slice.rs)
  it('voyage cockpit: Flight time scrubber, Bubble radius/Wall thickness sliders, and minWallFor clamping', async () => {
    const { lastScene } = await mountVoyage();
    const bubbleOf = () => lastScene().entities.find((e) => e.kind === 'warp_bubble')!;
    const flightOf = () => lastScene().entities.find((e) => e.kind === 'voyage')!;

    // Scrub Flight time to departure (0 s), superluminal cruise (17 s), and arrival (36 s).
    const timeSlider = screen.getByLabelText('Flight time') as HTMLInputElement;
    await act(async () => fireEvent.change(timeSlider, { target: { value: '0' } }));
    expect(timeSlider.getAttribute('aria-valuetext')).toBe('0.0 s');
    expect(flightOf().velocity?.[0]).toBe(0);
    expect(flightOf().distance).toBe(0);
    expect(screen.getByText('At rest — departing toward spiral galaxy')).toBeTruthy();

    await act(async () => fireEvent.change(timeSlider, { target: { value: '17' } }));
    expect(timeSlider.getAttribute('aria-valuetext')).toBe('17.0 s');
    expect(bubbleOf().speed).toBeCloseTo(20.0, 6);
    expect(flightOf().distance).toBeCloseTo(voyageDistanceAt(17.0, true), 6);
    expect(screen.getByText('Superluminal warp cruise (20 c)')).toBeTruthy();
    expect(screen.getByText('event horizon open')).toBeTruthy();

    await act(async () => fireEvent.change(timeSlider, { target: { value: '36' } }));
    expect(timeSlider.getAttribute('aria-valuetext')).toBe('36.0 s');
    expect(flightOf().velocity?.[0]).toBe(0);
    expect(flightOf().distance).toBeCloseTo(VOYAGE_TRAVEL, 6);
    expect(screen.getByText('Arrived — hovering at rest before the galaxy')).toBeTruthy();

    // Bubble radius and Wall thickness sliders update the emitted warp_bubble entity directly.
    const radiusSlider = screen.getByLabelText('Bubble radius') as HTMLInputElement;
    const wallSlider = screen.getByLabelText('Wall thickness') as HTMLInputElement;
    await act(async () => fireEvent.change(radiusSlider, { target: { value: '16' } }));
    expect(radiusSlider.getAttribute('aria-valuetext')).toBe('16.0');
    expect(bubbleOf().radius).toBe(16);

    await act(async () => fireEvent.change(wallSlider, { target: { value: '3.2' } }));
    expect(wallSlider.getAttribute('aria-valuetext')).toBe('3.2');
    expect(bubbleOf().wall).toBeCloseTo(3.2, 6);

    // At 100 c cruise with max radius (24) and thinnest wall slider (0.6), sceneFor clamps
    // warp_bubble.wall up to minWallFor(24, 100) (> 1.18) rather than emitting 0.6.
    const peakInput = screen.getByLabelText('Warp voyage cruise speed in c') as HTMLInputElement;
    await act(async () => {
      fireEvent.focus(peakInput);
      fireEvent.change(peakInput, { target: { value: '100' } });
      fireEvent.blur(peakInput);
    });
    await act(async () => fireEvent.change(timeSlider, { target: { value: '17' } }));
    await act(async () => fireEvent.change(radiusSlider, { target: { value: '24' } }));
    await act(async () => fireEvent.change(wallSlider, { target: { value: '0.6' } }));

    const expectedFloor = minWallFor(24, 100);
    expect(expectedFloor).toBeGreaterThan(1.18);
    expect(wallSlider.getAttribute('aria-valuetext')).toBe('0.6');
    expect(bubbleOf().speed).toBeCloseTo(100, 6);
    expect(bubbleOf().radius).toBe(24);
    expect(bubbleOf().wall).toBeCloseTo(expectedFloor, 9);

    // Raising the wall slider above the floor uses the slider value verbatim.
    await act(async () => fireEvent.change(wallSlider, { target: { value: '2.5' } }));
    expect(bubbleOf().wall).toBeCloseTo(2.5, 6);

    // Dropping back to wall=0.6 and scrubbing to rest (0 c) relaxes the floor back to 0.6.
    await act(async () => fireEvent.change(wallSlider, { target: { value: '0.6' } }));
    await act(async () => fireEvent.change(timeSlider, { target: { value: '0' } }));
    expect(bubbleOf().wall).toBeCloseTo(0.6, 6);
  });

  // Value: protects=the cockpit HUD follows the live view the renderer draws (speed readout and pulse across 1 c and past 20 c, the spectrum window's source band from the forward shift, none with the Doppler shift off, the rocket's sub-light readout) and marks its frame so the FPS readout moves clear of it; fails_when=the overlay is drawn from the placeholder or a stale view, the voyage model feeds the HUD the wrong speed or shift (Doppler ignored, rocket read as warp), or the frame loses data-hud; why_new=the HUD tests render it over the poster only (the placeholder's 2 c) or bare, never after the view changes; seam=none; no_claim=the FPS box's on-screen position or the pulse animation (CSS, jsdom lays nothing out)
  it('voyage cockpit: the HUD follows the flight, the Doppler switch and the rocket', async () => {
    const { frame } = await mountVoyage();
    expect(frame.hasAttribute('data-hud')).toBe(true);
    const hud = () => ({
      speed: frame.querySelector('.warp-hud-value')!.textContent,
      speedOver: frame.querySelector('.warp-hud-speed')!.getAttribute('data-over'),
      band: frame.querySelector('.warp-hud-window-value')!.textContent,
      bandOver: frame.querySelector('.warp-hud-window')!.getAttribute('data-over'),
    });
    const timeSlider = screen.getByLabelText('Flight time') as HTMLInputElement;

    // Departure: at rest, the window on the visible band itself.
    await act(async () => fireEvent.change(timeSlider, { target: { value: '0' } }));
    expect(hud()).toEqual({ speed: '0.0', speedOver: 'false', band: '405–789', bandOver: 'false' });
    // Cruise at 20 c: g = 21 straight ahead, both scales full, neither pulsing.
    await act(async () => fireEvent.change(timeSlider, { target: { value: '17' } }));
    expect(hud()).toEqual({ speed: '20.0', speedOver: 'false', band: '19.3–37.6', bandOver: 'false' });
    // Doppler off: the speed stays, the window returns to the visible band.
    const doppler = screen.getByLabelText(/Doppler shift/);
    await act(async () => fireEvent.click(doppler));
    expect(hud()).toMatchObject({ speed: '20.0', band: '405–789' });
    await act(async () => fireEvent.click(doppler));

    // A 100 c cruise: the readouts keep the truth, both scales pulse.
    const peakInput = screen.getByLabelText('Warp voyage cruise speed in c') as HTMLInputElement;
    await act(async () => {
      fireEvent.focus(peakInput);
      fireEvent.change(peakInput, { target: { value: '100' } });
      fireEvent.blur(peakInput);
    });
    await act(async () => fireEvent.change(timeSlider, { target: { value: '17' } }));
    expect(hud()).toEqual({ speed: '100.0', speedOver: 'true', band: '4.01–7.81', bandOver: 'true' });

    // The rocket's 0.96 c cruise reads 0.9, not light speed; its forward
    // shift is the relativistic sqrt((1 + β) / (1 − β)) = 7, not 1 + v.
    await act(async () => fireEvent.click(screen.getByRole('button', { name: /^Relativistic rocket/ })));
    await act(async () => fireEvent.change(timeSlider, { target: { value: '17' } }));
    expect(hud()).toEqual({ speed: '0.9', speedOver: 'false', band: '57.9–113', bandOver: 'false' });
  });

  // Value: protects=OrbitView.tick rolls back view and sent scene when controller.update refuses a tick scene, and the voyage then shows Play; fails_when=a refused playback tick advances Flight time, desyncs displayed telemetry from the rendered revision, or leaves the button on Pause over a stopped loop; why_new=Pass 1-2 voyage cockpit tests only tested accepted ticks and never exercised update refusal rollback in OrbitView.tick; seam=none; no_claim=real WebGPU shader error reporting
  it('rolls back voyage view state when a playback tick is refused by the renderer', async () => {
    const voyageText = readFileSync(join(site, 'public/demo/voyage.json'), 'utf8');
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(voyageText, { status: 200 })),
    );
    const rafQueue = new Map<number, FrameRequestCallback>();
    let nextRafId = 1;
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      const id = nextRafId++;
      rafQueue.set(id, cb);
      return id;
    });
    vi.stubGlobal('cancelAnimationFrame', (id: number) => {
      rafQueue.delete(id);
    });

    const engine = new FakeEngine();
    const view = render(
      <OrbitView
        scene="demo/voyage.json"
        model={voyage}
        poster="demo/voyage.png"
        width={1280}
        height={720}
        alt="Warp voyage"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });

    const timeSlider = screen.getByLabelText('Flight time') as HTMLInputElement;
    const beforeTime = timeSlider.value;
    const handle = engine.handles.at(-1)!;
    const err = new Error('rejected tick');
    err.name = 'SceneError';
    handle.updateError = err;

    const pendingRafs = [...rafQueue.values()];
    rafQueue.clear();
    expect(pendingRafs.length).toBeGreaterThan(0);
    await act(async () => {
      pendingRafs[0](performance.now() + 80);
    });

    expect(timeSlider.value).toBe(beforeTime);
    expect(figure.textContent).toContain('rejected tick');
    // A refused tick stops the RAF loop rather than retrying at 60-120 Hz,
    // and pauses playback so the button offers Play, not a stuck Pause.
    expect(rafQueue.size).toBe(0);
    expect(screen.getByRole('button', { name: /^Play$/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Pause$/ })).toBeNull();
  });

  // Value: protects=switching voyage from cockpit to Outside (passing bubble) hides the cockpit HUD, emits outside:true scenes with deterministic scrubbing to the same Scene time, and returning to Inside (cockpit) keeps the cockpit view intact; fails_when=viewpoint switch drops cockpit flight time/aim, outside scene omits outside:true, or scrubbing back to the same Scene time emits a different scene JSON; why_new=T17 outside camera mode added to voyage.tsx; seam=OrbitView + voyage CameraModel; no_claim=WebGPU pixel rendering (webgpu.spec.ts)
  it('voyage outside camera: scrubs deterministically and preserves cockpit view on return', async () => {
    const { engine, figure } = await mountVoyage();
    const lastJson = () => {
      const handle = engine.handles.at(-1)!;
      return handle.updates.at(-1) ?? engine.scenes.at(-1)!;
    };

    // Set a specific Flight time + look preset to verify preservation across viewpoint switches.
    fireEvent.click(screen.getByRole('button', { name: 'Rear view (180°)' }));
    const cockpitSlider = screen.getByLabelText('Flight time') as HTMLInputElement;
    fireEvent.change(cockpitSlider, { target: { value: '15.0' } });
    const cockpitJsonBefore = lastJson();
    expect(figure.querySelectorAll('svg.warp-hud')).toHaveLength(2);

    // Switch to Outside (passing bubble).
    fireEvent.click(screen.getByRole('button', { name: 'Outside (passing bubble)' }));
    expect(figure.querySelectorAll('svg.warp-hud')).toHaveLength(0);
    const sceneTimeSlider = screen.getByLabelText('Scene time') as HTMLInputElement;
    fireEvent.change(sceneTimeSlider, { target: { value: '56' } });
    const at56First = lastJson();
    const parsed56 = JSON.parse(at56First) as {
      camera: { time: number; position: number[] };
      entities: { kind: string; outside?: boolean }[];
    };
    expect(parsed56.camera.time).toBe(56);
    expect(parsed56.entities.find((e) => e.kind === 'voyage')?.outside).toBe(true);

    // Scrub away and scrub back to the exact same time: identical scene JSON.
    fireEvent.change(sceneTimeSlider, { target: { value: '84' } });
    expect(lastJson()).not.toBe(at56First);
    fireEvent.change(sceneTimeSlider, { target: { value: '56' } });
    expect(lastJson()).toBe(at56First);

    // Switch back to Inside (cockpit): cockpit HUD and prior cockpit scene return intact.
    fireEvent.click(screen.getByRole('button', { name: 'Inside (cockpit)' }));
    expect(figure.querySelectorAll('svg.warp-hud')).toHaveLength(2);
    expect(lastJson()).toBe(cockpitJsonBefore);
  });

  // Value: protects=the picture's ship can be taken hold of outside: a drag that starts on it moves time and leaves the camera's aim, one that starts on the sky turns the camera and leaves time, Shift flies round, the wheel changes the distance, F follows, and the marks and the map say the same; fails_when=OrbitView stops telling the model where a drag began, the model's hit test misses, or the map's drag no longer moves time; why_new=press and release, the marks and the map are new; seam=OrbitView + voyage CameraModel; no_claim=layout in a browser (webgpu.spec.ts)
  it('voyage outside camera: pulls the ship through time, looks, flies round and follows', async () => {
    const { figure, frame, lastScene } = await mountVoyage();
    fireEvent.click(screen.getByRole('button', { name: 'Outside (passing bubble)' }));
    const pause = screen.queryByRole('button', { name: 'Pause' });
    if (pause) fireEvent.click(pause);
    fireEvent.change(screen.getByLabelText('Scene time'), { target: { value: '30' } });
    const box = { left: 0, top: 0, width: 1280, height: 720, right: 1280, bottom: 720, x: 0, y: 0, toJSON: () => '' };
    vi.spyOn(frame, 'getBoundingClientRect').mockReturnValue(box as DOMRect);
    vi.spyOn(frame, 'clientHeight', 'get').mockReturnValue(720);
    vi.spyOn(frame, 'clientWidth', 'get').mockReturnValue(1280);
    type Outside = { camera: { time: number; position: number[]; look_at: number[]; vertical_fov_deg: number } };
    const scene = () => (lastScene() as unknown as Outside).camera;
    const aim = () => scene().look_at.map((x, i) => x - scene().position[i]);
    const markX = () =>
      Number(figure.querySelector<HTMLElement>('.warp-mark-seen')!.style.getPropertyValue('--mark-x'));
    const drag = async (from: [number, number], to: [number, number], init = {}) =>
      act(async () => {
        const at = ([clientX, clientY]: [number, number]) => ({ pointerId: 1, clientX, clientY, buttons: 1, ...init });
        fireEvent.pointerDown(frame, at(from));
        fireEvent.pointerMove(frame, at(to));
        fireEvent.pointerUp(frame, at(to));
      });

    // The ship: seen a little left of the middle at 2 c and t = 30.
    const onShip: [number, number] = [640 + markX() * 360, 360];
    const [before, aimed] = [markX(), aim()];
    await drag(onShip, [onShip[0] + 90, 360]);
    expect(scene().time).toBeGreaterThan(31);
    expect(markX() - before).toBeCloseTo(0.25, 2);
    aim().forEach((x, i) => expect(x).toBeCloseTo(aimed[i], 9));

    // The sky, far from the ship: the camera turns, time stands.
    const time = scene().time;
    await drag([1200, 80], [1100, 80]);
    expect(scene().time).toBe(time);
    expect(aim()[0]).toBeGreaterThan(aimed[0] + 0.05);

    // Shift anywhere: round the ship, up and over.
    await drag([1200, 80], [1200, 280], { shiftKey: true });
    expect(scene().position[2]).toBeGreaterThan(5);

    // F follows: the ship's mark comes to the middle.
    await act(async () => fireEvent.keyDown(frame, { key: 'f' }));
    expect(markX()).toBeCloseTo(0, 3);
    expect(screen.getByRole('button', { name: 'Follows the ship' }).getAttribute('aria-pressed')).toBe('true');

    // The wheel comes no nearer than the bubble allows, and leaves the field of view.
    await act(async () => fireEvent.wheel(frame, { deltaY: 200 }));
    const { position, vertical_fov_deg } = scene();
    expect(Math.hypot(position[1], position[2])).toBeGreaterThan(41);
    expect(vertical_fov_deg).toBe(60);

    // The map: a press on the track brings the ship there, t = x / v.
    const map = figure.querySelector<SVGSVGElement>('.warp-map svg')!;
    const [left, top, width, height] = map.getAttribute('viewBox')!.split(' ').map(Number);
    vi.spyOn(map, 'getBoundingClientRect').mockReturnValue({ ...box, width, height } as DOMRect);
    await act(async () => {
      fireEvent.pointerDown(map, { pointerId: 1, clientX: 50 - left, clientY: -top, buttons: 1 });
      fireEvent.pointerUp(map, { pointerId: 1 });
    });
    expect(scene().time).toBeCloseTo(25, 6);
    // It stays under the pointer, also when it comes from beyond the map.
    const pull = async (from: number, to: number) =>
      act(async () => {
        const at = (x: number) => ({ pointerId: 1, clientX: x - left, clientY: -top, buttons: 1 });
        fireEvent.pointerDown(map, at(from));
        fireEvent.pointerMove(map, at(to));
        fireEvent.pointerUp(map, { pointerId: 1 });
      });
    await pull(50, 60);
    expect(scene().time).toBeCloseTo(30, 6);
    fireEvent.change(screen.getByLabelText('Scene time'), { target: { value: '150' } });
    const viewLeft = Number(map.getAttribute('viewBox')!.split(' ')[0]);
    await pull(-viewLeft - 6 * (viewLeft / left), 50);
    expect(scene().time).toBeCloseTo(25, 6);

    // The reader's own dot, pulled away from the track, takes the camera with it.
    const away = () => Math.hypot(scene().position[1], scene().position[2]);
    const [, up, wide] = map.getAttribute('viewBox')!.split(' ').map(Number);
    vi.spyOn(map, 'getBoundingClientRect').mockReturnValue({ ...box, width: wide, height } as DOMRect);
    const stood = away();
    await act(async () => {
      const at = (y: number) => ({ pointerId: 1, clientX: wide / 2, clientY: y - up, buttons: 1 });
      fireEvent.pointerDown(map, at(stood));
      fireEvent.pointerMove(map, at(stood + 10));
      fireEvent.pointerUp(map, { pointerId: 1 });
    });
    expect(away()).toBeCloseTo(stood + 10, 6);

    // The light of the ship has not come yet before its Mach cone: the picture says so.
    fireEvent.change(screen.getByLabelText('Scene time'), { target: { value: '15' } });
    expect(figure.querySelector('.warp-mark-seen')).toBeNull();
    expect(figure.querySelector('.warp-marks-note')!.textContent).toContain('already passed');
  });
});

describe('the voyage cockpit HUD', () => {
  // Value: protects=the HUD over the voyage picture (speed readout in c with one decimal over a bar filling 0..20 c with the 1 c barrier; the source spectrum scale with its window over the band seen as light); fails_when=the overlay slot is not drawn in the frame, a readout loses its digits or unit, the bar fills wrongly or grows a pointer, the window does not follow the shift, or the HUD takes pointer events or is announced; why_new=the overlay slot and CockpitHud are new; seam=none; no_claim=the HUD's look over live WebGPU pixels (webgpu.spec.ts)
  const numberOf = (el: Element, name: string) => Number(el.getAttribute(name));

  it('fills the speed bar to the speed, with no pointer', () => {
    const { container } = render(<CockpitHud speed={5} shift={6} />);
    // Two panels, each hidden from assistive technology: speed at the
    // picture's left edge, the spectrum at its right.
    const panels = [...container.querySelectorAll('svg.warp-hud')];
    expect(panels.map((p) => p.getAttribute('class'))).toEqual(['warp-hud warp-hud-left', 'warp-hud warp-hud-right']);
    expect(panels.map((p) => p.getAttribute('aria-hidden'))).toEqual(['true', 'true']);
    const hud = panels[0];
    expect(hud.querySelector('.warp-hud-value')!.textContent).toBe('5.0');
    expect(hud.querySelector('.warp-hud-unit')!.textContent).toBe('c');
    expect([...hud.querySelectorAll('.warp-hud-tick')].map((t) => t.textContent)).toEqual([
      '0',
      '5',
      '10',
      '15',
      '20',
    ]);
    // A progress bar: the speed group holds its frame and its fill, no pointer.
    expect([...hud.querySelector('.warp-hud-speed')!.children].map((c) => `${c.tagName}.${c.getAttribute('class')}`)).toEqual([
      'rect.warp-hud-frame',
      'rect.warp-hud-fill',
    ]);
    const frame = hud.querySelector('.warp-hud-speed .warp-hud-frame')!;
    const fill = hud.querySelector('.warp-hud-speed .warp-hud-fill')!;
    // 5 c of 20: the fill's top stands a quarter up the frame, on the 5 c tick.
    const frameBottom = numberOf(frame, 'y') + numberOf(frame, 'height');
    expect(numberOf(fill, 'y')).toBeCloseTo(frameBottom - numberOf(frame, 'height') / 4, 10);
    // The fill ends at the frame's bottom, inset as on its sides.
    expect(numberOf(fill, 'y') + numberOf(fill, 'height')).toBeCloseTo(
      numberOf(frame, 'y') + numberOf(frame, 'height') - (numberOf(fill, 'x') - numberOf(frame, 'x')),
      10,
    );
    // The fill meets the light barrier at 1 c and stays below it short of c:
    // a rocket at 0.99 c must not look as if it broke the barrier.
    const at = (speed: number) => {
      const svg = render(<CockpitHud speed={speed} shift={1} />).container.querySelector('svg.warp-hud-left')!;
      const barrier = Number(svg.querySelector('.warp-hud-barrier')!.getAttribute('d')!.match(/^M[\d.]+ ([\d.]+)H/)![1]);
      return { top: numberOf(svg.querySelector('.warp-hud-fill')!, 'y'), barrier };
    };
    expect(at(1).top).toBeCloseTo(at(1).barrier, 10);
    expect(at(0.99).top).toBeGreaterThan(at(0.99).barrier);
    // The gradient the fill names exists, with an id CSS url() accepts.
    const gradient = fill.getAttribute('fill')!.match(/^url\(#(.+)\)$/)![1];
    expect(gradient).toMatch(/^[a-zA-Z0-9_-]+$/);
    expect(hud.querySelector(`linearGradient[id="${gradient}"]`)).not.toBeNull();
  });

  it('slides the spectrum window up into the infrared as the shift grows', () => {
    const windowAt = (shift: number) => {
      const hud = render(<CockpitHud speed={0} shift={shift} />).container.querySelector('svg.warp-hud-right')!;
      const frame = hud.querySelector('.warp-hud-window-frame')!;
      return {
        text: hud.querySelector('.warp-hud-window-value')!.textContent,
        top: numberOf(frame, 'y'),
        height: numberOf(frame, 'height'),
        over: hud.querySelector('.warp-hud-window')!.getAttribute('data-over'),
      };
    };
    const rest = windowAt(1);
    const fast = windowAt(21);
    expect(rest.text).toBe('405–789');
    expect(fast.text).toBe('19.3–37.6');
    // Up the screen is a smaller y; the window keeps its size on the log scale.
    expect(fast.top).toBeLessThan(rest.top);
    expect(fast.height).toBeCloseTo(rest.height, 10);
    // At rest the window sits exactly on the visible band, at 20 c at the top.
    const hud = render(<CockpitHud speed={0} shift={1} />).container;
    const scale = [...hud.querySelectorAll('.warp-hud-frame')].at(-1)!;
    expect(rest.top + rest.height).toBeCloseTo(numberOf(scale, 'y') + numberOf(scale, 'height'), 10);
    expect(fast.top).toBeCloseTo(numberOf(scale, 'y'), 10);
    expect([fast.over, windowAt(60).over]).toEqual(['false', 'true']);
    expect(windowAt(60).top).toBeCloseTo(fast.top, 10);
  });

  it('pins the full bar and pulses past 20 c', () => {
    const hud = render(<CockpitHud speed={42} shift={43} />).container.querySelector('svg.warp-hud-left')!;
    expect(hud.querySelector('.warp-hud-value')!.textContent).toBe('42.0');
    expect(hud.querySelector('.warp-hud-speed')!.getAttribute('data-over')).toBe('true');
    const full = render(<CockpitHud speed={20} shift={21} />).container.querySelector('.warp-hud-fill')!;
    expect(hud.querySelector('.warp-hud-fill')!.getAttribute('height')).toBe(full.getAttribute('height'));
    // Five characters (100.0) are squeezed to the plate's width; four keep
    // their natural width, so the glyphs of 20.0 c are not stretched.
    const valueAt = (speed: number) =>
      render(<CockpitHud speed={speed} shift={1} />).container.querySelector('.warp-hud-value')!;
    expect(valueAt(100).getAttribute('textLength')).toBe('44');
    expect(valueAt(100).getAttribute('lengthAdjust')).toBe('spacingAndGlyphs');
    for (const speed of [20, 42, 0.5]) expect(valueAt(speed).hasAttribute('textLength')).toBe(false);
  });

  // Value: protects=every paint the HUD names (the speed bar's amber-to-red fill, the visible band's rainbow, the infrared's dark red, the window's colour strip) resolves to a gradient drawn in the same panel; fails_when=a gradient id or its url() reference drifts (a suffix renamed on one side, or the gradient moved to the other panel's svg), so the column paints nothing; why_new=only the speed fill's gradient was checked; seam=none; no_claim=the colours a browser paints
  it('names only gradients it draws, in each panel', () => {
    const { container } = render(<CockpitHud speed={5} shift={6} />);
    for (const panel of container.querySelectorAll('svg.warp-hud')) {
      const refs = [...panel.querySelectorAll('[fill^="url("]')].map(
        (el) => el.getAttribute('fill')!.match(/^url\(#(.+)\)$/)![1],
      );
      expect(refs.length).toBeGreaterThan(0);
      for (const ref of refs) expect(panel.querySelector(`linearGradient[id="${ref}"]`), ref).not.toBeNull();
    }
    // The spectrum panel paints three areas from two gradients: the visible band and the
    // window's strip in the rainbow, the infrared in its own.
    const right = container.querySelector('svg.warp-hud-right')!;
    expect(new Set([...right.querySelectorAll('[fill^="url("]')].map((el) => el.getAttribute('fill'))).size).toBe(2);
    expect(right.querySelectorAll('[fill^="url("]')).toHaveLength(3);
  });

  it('colours the visible band violet to red', () => {
    expect(wavelengthColor(430)).toMatch(/^rgb\(\d+ 0 255\)$/);
    // Dimmed toward the eye's limits.
    expect(wavelengthColor(400)).toMatch(/^rgb\(\d+ 0 1\d\d\)$/);
    expect(wavelengthColor(530)).toMatch(/^rgb\(\d+ 255 0\)$/);
    expect(wavelengthColor(650)).toBe('rgb(255 0 0)');
  });

  // Value: protects=the rainbow column changes colour smoothly from violet to red, through blue, cyan, green, yellow and orange, dimming only toward the eye's limits; fails_when=an edge constant, a channel or the fade's width in one piece of the fit is mistyped, so the gradient shows a hard band or skips a hue; why_new=four sample colours, one per piece at most, missed the cyan, orange and dim-red pieces and every joint; seam=none; no_claim=agreement with the renderer's CIE 1931 colours
  it('joins the pieces of its colour fit without a jump', () => {
    const rgb = (nm: number) => wavelengthColor(nm).match(/\d+/g)!.map(Number);
    for (const joint of [420, 440, 490, 510, 580, 645, 700]) {
      const [below, above] = [rgb(joint - 1e-6), rgb(joint)];
      below.forEach((c, i) => expect(Math.abs(c - above[i]), `${joint} nm`).toBeLessThanOrEqual(1));
    }
    // One sample in each piece: blue, cyan, green-yellow, orange, and the dimmed red end.
    expect(wavelengthColor(465)).toMatch(/^rgb\(0 \d+ 255\)$/);
    expect(wavelengthColor(500)).toMatch(/^rgb\(0 255 \d+\)$/);
    expect(wavelengthColor(600)).toMatch(/^rgb\(255 \d+ 0\)$/);
    const [red] = rgb(VISIBLE_NM[1]);
    expect(red).toBeGreaterThan(100);
    expect(red).toBeLessThan(255);
  });

  it("is drawn in the voyage frame over the poster, at the poster's 2 c", () => {
    const view = render(
      <OrbitView
        scene="demo/voyage.json"
        model={voyage}
        poster="demo/voyage.png"
        width={1280}
        height={720}
        alt="Warp voyage"
        engine={new FakeEngine()}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    const hud = view.container.querySelector('.warp-frame')!;
    expect(hud.querySelectorAll(':scope > svg.warp-hud')).toHaveLength(2);
    expect(hud.querySelector('.warp-hud-value')!.textContent).toBe('2.0');
    // The poster's 2.0 c: g = 1 + v = 3 straight ahead, so the source band
    // is a third of the visible one (405–789 THz).
    expect(hud.querySelector('.warp-hud-window-value')!.textContent).toBe('135–263');
  });
});
