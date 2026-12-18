// The component in a DOM: the poster comes first with its alt text, the
// canvas is hidden until live, the fallbacks show labels that blame the GPU
// or the scene, and unmounting frees the device.

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { hydrateRoot, type Root } from 'react-dom/client';
import { renderToString } from 'react-dom/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FigureFrame, Renderer, slowLabel, sourceLabel } from '../../src/components/Renderer';
import { LiveSlot } from '../../src/live/slot';
import { FakeEngine, FakeHandle, ManualScheduler, settle } from './fakes';
import { intersect, pictureOf } from './setup';

beforeEach(() => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response('{"scene": true}', { status: 200 })),
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function mount(
  engine: FakeEngine,
  scheduler = new ManualScheduler(),
  scene = 'scenes/black-hole.json',
  slot = new LiveSlot(),
) {
  const view = render(
    <Renderer
      scene={scene}
      poster="images/black-hole-oracle.png"
      width={320}
      height={180}
      alt="the black hole"
      caption="A caption."
      engine={engine}
      slot={slot}
      scheduler={scheduler}
    />,
  );
  const figure = view.container.querySelector('figure')!;
  return { figure, scheduler, view, slot };
}

describe('Renderer', () => {
  it('shows the poster first and goes live when scrolled into view', async () => {
    const engine = new FakeEngine();
    const { figure, scheduler } = mount(engine);
    const poster = screen.getByAltText('the black hole');
    expect(poster.getAttribute('src')).toBe('images/black-hole-oracle.png');
    expect(figure.dataset.state).toBe('poster');
    // The source line sits below the image, covering none of its pixels.
    const source = screen.getByText('f64 oracle still');
    expect(source.closest('.warp-frame')).toBeNull();
    expect(engine.starts).toBe(0);

    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
    await act(async () => scheduler.tick());
    expect(screen.getByText(/f32 GPU, live · 33 % traced/)).toBeTruthy();
    await act(async () => {
      scheduler.tick();
      scheduler.tick();
    });
    expect(figure.dataset.state).toBe('done');
    expect(screen.getByText('f32 GPU, live')).toBeTruthy();
  });

  it('labels the poster when WebGPU is absent', () => {
    const { figure } = mount(new FakeEngine(false));
    expect(figure.dataset.state).toBe('unsupported');
    expect(screen.getByRole('status').textContent).toMatch(
      /^No live rendering: WebGPU is not available in this browser, so this is the f64 oracle's still, not the live GPU render\. A recent Chrome, Edge or Safari renders it live on your GPU\.$/,
    );
    expect(screen.getByAltText('the black hole')).toBeTruthy();
  });

  // Value: protects=a prerendered figure is its poster, and a browser hydrates it without a mismatch, with WebGPU or without (then labelled after hydration); fails_when=useLiveFigure drops the prerendered poster (the node prerender has no WebGPU, so its HTML says unsupported and a WebGPU browser redraws the page); why_new=only the local webgpu lane of prerender.spec.ts saw this; seam=none (the engine prop); no_claim=the figure after it starts
  it('is the poster in the prerendered HTML and hydrates to what this browser has', async () => {
    const figureOf = (engine: FakeEngine) => (
      <Renderer
        scene="scenes/black-hole.json"
        poster="images/black-hole-oracle.png"
        width={320}
        height={180}
        alt="the black hole"
        caption="A caption."
        engine={engine}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />
    );
    // The prerender, in node, has no WebGPU.
    const html = renderToString(figureOf(new FakeEngine(false)));
    expect(html).toContain('data-state="poster"');
    expect(html).not.toMatch(/WebGPU is not available/);

    const roots: Root[] = [];
    // An attribute that differs is only logged, not recovered from.
    const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
    try {
      for (const [gpu, state] of [
        [true, 'poster'],
        [false, 'unsupported'],
      ] as const) {
        const container = document.createElement('div');
        container.innerHTML = html;
        document.body.append(container);
        const errors: unknown[] = [];
        await act(async () => {
          roots.push(
            hydrateRoot(container, figureOf(new FakeEngine(gpu)), { onRecoverableError: (e) => errors.push(e) }),
          );
        });
        expect(errors, `WebGPU ${gpu}`).toEqual([]);
        expect(container.querySelector('figure')!.dataset.state, `WebGPU ${gpu}`).toBe(state);
      }
      expect(document.body.textContent).toMatch(/WebGPU is not available/);
      expect(logged.mock.calls).toEqual([]);
    } finally {
      logged.mockRestore();
      await act(async () => roots.forEach((root) => root.unmount()));
      document.body.replaceChildren();
    }
  });

  it('warns below the picture when the GPU is too slow', async () => {
    const engine = new FakeEngine();
    engine.next = new FakeHandle(1_000_000);
    const scheduler = new ManualScheduler();
    const { figure } = mount(engine, scheduler);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.querySelector('.warp-slow')).toBeNull();
    // The full image's trace at 2 frames a second: the probe's few frames.
    scheduler.frameMs = 500;
    await act(async () => {
      for (let i = 0; i < 6; i++) scheduler.tick();
    });
    const warning = figure.querySelector('.warp-slow')!;
    expect(warning.closest('.warp-frame')).toBeNull();
    expect(warning.textContent).toMatch(
      /^Slow GPU: Your GPU is too slow for this live picture: it draws only 2 frames a second while it renders, so/,
    );
  });

  // Value: protects=the reader-facing sentence for a CPU adapter (its name alone, none when the browser gives none) and for a slow probe, its rate floored at 1; fails_when=a case is swapped or returns undefined (an empty warning), trim() or Math.max is dropped ('0 frames a second') or one frame takes the plural; why_new=the component reaches only rates of at least 1; seam=none; no_claim=the wording's quality
  it('words each cause of a slow GPU, with its measurement', () => {
    expect(slowLabel({ cause: 'software', adapter: '  SwiftShader Device (BrowserWebGpu, Cpu) ' })).toMatch(
      /^Your browser draws WebGPU on the CPU \(SwiftShader Device\), not on a graphics card/,
    );
    // Only the last bracket is the backend's: a name's own brackets stay.
    expect(slowLabel({ cause: 'software', adapter: 'ANGLE (Apple, M2) (BrowserWebGpu, Cpu)' })).toMatch(
      /^Your browser draws WebGPU on the CPU \(ANGLE \(Apple, M2\)\), not on a graphics card/,
    );
    // As a browser reports it (an empty GPUAdapterInfo.description): no name, no backend.
    expect(slowLabel({ cause: 'software', adapter: ' (BrowserWebGpu, Cpu)' })).toMatch(
      /^Your browser draws WebGPU on the CPU, not on a graphics card/,
    );
    // Rounded down: just under 4 a second is 3, never the bound itself.
    expect(slowLabel({ cause: 'probe', fps: 3.9 })).toContain('only 3 frames a second');
    expect(slowLabel({ cause: 'probe', fps: 0.4 })).toMatch(
      /^Your GPU is too slow for this live picture: it draws only one frame a second while it renders, so the page lags/,
    );
  });

  // Value: protects=once the figure fails, the red failure label is the only one: the amber slow-GPU warning leaves; fails_when=the state guard on the warning in FigureStatus is dropped or inverted; why_new=no test combines a slow GPU with a failure; seam=none (FakeHandle.lost); no_claim=the CSS colours
  it('drops the slow-GPU warning once the figure fails', async () => {
    const engine = new FakeEngine();
    const handle = new FakeHandle(1_000_000);
    engine.next = handle;
    const scheduler = new ManualScheduler();
    const { figure } = mount(engine, scheduler);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    scheduler.frameMs = 500;
    await act(async () => {
      for (let i = 0; i < 6; i++) scheduler.tick();
    });
    expect(figure.querySelector('.warp-slow')).not.toBeNull();
    handle.lost = true;
    await act(async () => scheduler.tick());
    expect(figure.dataset.state).toBe('failed');
    expect(figure.querySelector('.warp-slow')).toBeNull();
    expect(screen.getByRole('alert').textContent).toMatch(/GPU unavailable/);
  });

  it('labels a GPU failure and retries', async () => {
    const engine = new FakeEngine();
    engine.failNext = new Error('no GPU adapter');
    const { figure } = mount(engine);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('failed');
    expect(screen.getByRole('alert').textContent).toMatch(/GPU unavailable \(no GPU adapter\)/);
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
  });

  // Value: protects=a scene file that cannot be fetched leaves the poster with the reason (URL and HTTP status) and a Retry, without starting the GPU, and Retry fetches the file again; fails_when=fetchScene stops checking r.ok (the 404 page reaches the renderer as a scene), or keeps a failed fetch in its cache so every Retry replays the old error; why_new=every other test stubs fetch with a 200, so the fetch-failure path of the component is unexercised; seam=none (the global fetch); no_claim=the label's wording, or a fetch that never settles
  it('labels a scene that cannot be fetched and fetches it again on Retry', async () => {
    const fetch = vi.fn(async () => new Response('Not Found', { status: 404 }));
    vi.stubGlobal('fetch', fetch);
    const engine = new FakeEngine();
    // A URL of its own: the component caches scene files per URL.
    const { figure } = mount(engine, new ManualScheduler(), 'scenes/missing.json');
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('failed');
    expect(screen.getByRole('alert').textContent).toContain(
      'The scene scenes/missing.json cannot be rendered live (HTTP 404)',
    );
    expect(screen.getByAltText('the black hole')).toBeTruthy();
    expect(engine.starts).toBe(0);

    fetch.mockImplementation(async () => new Response('{"scene": true}', { status: 200 }));
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
      await settle();
    });
    expect(fetch).toHaveBeenCalledTimes(2);
    expect(figure.dataset.state).toBe('live');
    expect(engine.starts).toBe(1);
  });

  // Value: protects=a server that answers a missing scene with its web page (a single-page app's fallback, as vite preview does) gets the scene label, not 'GPU unavailable' with a JSON parser message, and no GPU start; fails_when=fetchScene checks only r.ok again; why_new=exploratory QA (checkpoint 005: '?scene=missing.json' read 'GPU unavailable ((root): expected value at line 1 column 1)'); seam=the global fetch; no_claim=other content types
  it('labels a web page sent for a scene as a scene failure', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('<!doctype html>', { headers: { 'content-type': 'text/html' } })),
    );
    const engine = new FakeEngine();
    const { figure } = mount(engine, new ManualScheduler(), 'scenes/html.json');
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(screen.getByRole('alert').textContent).toMatch(
      /^The scene scenes\/html\.json cannot be rendered live \(the server sent a web page, not a scene file\)/,
    );
    expect(engine.starts).toBe(0);
  });

  // Value: protects=Retry keeps keyboard focus inside the figure while its label unmounts and comes back, so a keyboard or screen-reader user is not thrown to the top of the document, and without scrolling the page; fails_when=the handler stops focusing the figure, focuses it with scrolling (exploratory QA: 0 to 164 px), or the figure loses tabIndex=-1; why_new=design review, confirmed by exploratory QA (checkpoint 007: focus on BODY after Retry); seam=none; no_claim=the browser's focus ring
  it('keeps focus in the figure after Retry', async () => {
    const engine = new FakeEngine();
    engine.failNext = new Error('no GPU adapter');
    const { figure } = mount(engine);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    engine.failNext = new Error('no GPU adapter');
    const focus = vi.spyOn(figure, 'focus');
    await act(async () => {
      const retry = screen.getByRole('button', { name: 'Retry' });
      retry.focus();
      fireEvent.click(retry);
      await settle();
    });
    expect(figure.dataset.state).toBe('failed');
    expect(document.activeElement).toBe(figure);
    expect(focus).toHaveBeenCalledWith({ preventScroll: true });
  });

  // Value: protects=unmounting a live figure frees its device and releases the page's live slot; fails_when=the effect cleanup stops calling controller.dispose(), so a route change or hot reload leaks a GPU device and a stale slot holder; why_new=testing review (no test unmounted a figure); seam=none; no_claim=React's StrictMode double mount
  it('frees the device and the slot when a live figure unmounts', async () => {
    const engine = new FakeEngine();
    const { figure, view, slot } = mount(engine);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(slot.holderId).toBeDefined();
    view.unmount();
    expect(engine.handles[0].freed).toBe(true);
    expect(slot.holderId).toBeUndefined();
  });

  // Value: protects=a figure goes live only once a quarter of it is in view, and returns to its poster only once it is out of view, so a sliver at the viewport's edge neither creates a device nor takes the slot, and small scrolls near the line never rebuild it; fails_when=the observer reads isIntersecting alone again (true for one visible pixel), or stops the figure below the quarter again; why_new=red-team review, then the focused performance review; seam=the IntersectionObserver stand-in's ratio; no_claim=the browser's threshold delivery
  it('goes live from a quarter in view and stops only out of view', async () => {
    const engine = new FakeEngine();
    const { figure } = mount(engine);
    await act(async () => {
      intersect(pictureOf(figure), true, 0.1);
      await settle();
    });
    expect(figure.dataset.state).toBe('poster');
    expect(engine.starts).toBe(0);
    await act(async () => {
      intersect(pictureOf(figure), true, 0.25);
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
    await act(async () => intersect(pictureOf(figure), true, 0.2));
    expect(figure.dataset.state).toBe('live');
    await act(async () => intersect(pictureOf(figure), false));
    expect(figure.dataset.state).toBe('poster');
    expect(engine.starts).toBe(1);
  });

  // Value: protects=a figure that comes back into view starts again from the scene file its first start fetched, without the network, and a Retry after a failed start fetches the file again; fails_when=every start refetches (a server gone since the page loaded fails a figure the reader merely scrolled back to: 'cannot be rendered live (Failed to fetch)'), or a Retry replays the cached file, so a fixed scene never loads; why_new=the reader found the figure failing to come back with the dev server stopped; seam=the global fetch, counted, and a fetch that rejects; no_claim=the browser's HTTP cache
  it('starts again from the scene file it fetched, and fetches it afresh on Retry', async () => {
    const engine = new FakeEngine();
    const { figure } = mount(engine);
    const scrolled = async (visible: boolean) =>
      act(async () => {
        intersect(pictureOf(figure), visible);
        await settle();
      });
    await scrolled(true);
    expect(figure.dataset.state).toBe('live');
    expect(fetch).toHaveBeenCalledTimes(1);
    // The server is gone: scrolling away and back still starts.
    vi.mocked(fetch).mockRejectedValue(new TypeError('Failed to fetch'));
    await scrolled(false);
    await scrolled(true);
    expect(figure.dataset.state).toBe('live');
    expect(engine.starts).toBe(2);
    expect(fetch).toHaveBeenCalledTimes(1);
    // A failed start, then Retry: the file again, which the server serves again.
    vi.mocked(fetch).mockResolvedValue(new Response('{"scene": 2}', { status: 200 }));
    engine.failNext = new Error('device lost');
    await scrolled(false);
    await scrolled(true);
    expect(figure.dataset.state).toBe('failed');
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
    expect(fetch).toHaveBeenCalledTimes(2);
    expect(engine.scenes.at(-1)).toBe('{"scene": 2}');
  });

  // Value: protects=a figure goes live by the share of its picture in view, not of the whole figure, so a tall figure (Demo 1: controls and caption below the picture, about twice its height) neither needs half its picture in view to start nor keeps the slot while only its controls are on screen; fails_when=useLiveFigure observes the figure element again; why_new=red team, T14 third pass; seam=the IntersectionObserver stand-in reports only to observers of the element; no_claim=the browser's intersection geometry
  it('goes live by the share of its picture in view', async () => {
    const engine = new FakeEngine();
    const { figure } = mount(engine);
    await act(async () => {
      intersect(figure, true);
      await settle();
    });
    expect(engine.starts).toBe(0);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
  });

  // Value: protects=the figure keeps the scene's shape before its poster loads (no layout shift, and the canvas is never squashed): the poster carries the scene's size and the frame its aspect ratio; fails_when=the width/height props stop reaching the img or the frame; why_new=performance and design review, and exploratory QA (checkpoint 005: a 16 px frame); seam=none; no_claim=layout in a real browser (jsdom computes none)
  it("reserves the scene's shape before the poster loads", () => {
    const { figure } = mount(new FakeEngine());
    const poster = screen.getByAltText('the black hole');
    expect([poster.getAttribute('width'), poster.getAttribute('height')]).toEqual(['320', '180']);
    expect(figure.querySelector<HTMLElement>('.warp-frame')!.style.aspectRatio).toBe('320 / 180');
  });

  // Value: protects=a crashed renderer is labelled as a crash with the advice to reload and offers no Retry, and a figure without a poster never claims an oracle still, in its source line nor in its labels; fails_when=the crash label falls back to 'GPU unavailable' with a Retry into the broken instance, or a line or label says 'oracle's still' over an empty frame; why_new=adversarial review (Q10) and Codex (a crafted ?poster= could pair any still with any scene); seam=FakeHandle.trapped; no_claim=the label's styling
  it('labels a crash without Retry, and claims no still without a poster', async () => {
    const engine = new FakeEngine();
    const scheduler = new ManualScheduler();
    const { figure } = mount(engine, scheduler);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    engine.handles[0].trapped = true;
    await act(async () => scheduler.tick());
    expect(screen.getByRole('alert').textContent).toBe(
      "The live renderer crashed (unreachable), so this is the f64 oracle's still; reload the page to try again.",
    );
    expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
    cleanup();

    render(<Renderer scene="scenes/x.json" poster="" alt="x" engine={new FakeEngine(false)} />);
    expect(screen.queryByRole('img')).toBeNull();
    expect(screen.getByText('no oracle still for this scene')).toBeTruthy();
    expect(screen.getByRole('status').textContent).not.toMatch(/oracle's still/);
    cleanup();

    const failing = new FakeEngine();
    failing.failNext = new Error('no GPU adapter');
    const view = render(
      <Renderer
        scene="scenes/x.json"
        poster=""
        alt="x"
        engine={failing}
        slot={new LiveSlot()}
        scheduler={new ManualScheduler()}
      />,
    );
    await act(async () => {
      intersect(pictureOf(view.container.querySelector('figure')!), true);
      await settle();
    });
    expect(screen.getByRole('alert').textContent).toMatch(
      /^GPU unavailable \(no GPU adapter\), and there is no oracle still for this scene\./,
    );
  });

  // Value: protects=the loading overlay and the source line name the wait a start is in: the scene download first, the GPU's shaders only once the scene is in; fails_when=the controller stops setting startPhase, or the overlay falls back to 'Compiling GPU shaders' for every starting state (a slow scene fetch, before any shader exists); why_new=review finding (the overlay said shaders were compiling while the scene file was still loading); seam=the global fetch, held open; no_claim=how long either wait takes
  it('says the scene is loading until it is in, then that shaders compile, then hides once live', async () => {
    let answer: (r: Response) => void = () => {};
    vi.stubGlobal(
      'fetch',
      vi.fn(() => new Promise<Response>((resolve) => (answer = resolve))),
    );
    const engine = new FakeEngine();
    engine.hold = true;
    const { figure } = mount(engine);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    expect(screen.getByRole('status').textContent).toMatch(/Loading the scene…/);
    expect(screen.getByRole('status').textContent).not.toMatch(/shaders/);
    expect(screen.getByText(/f64 oracle still · loading the scene/)).toBeTruthy();

    await act(async () => {
      answer(new Response('{"scene": true}', { status: 200 }));
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    const status = screen.getByRole('status');
    expect(status.classList.contains('warp-loading')).toBe(true);
    expect(status.querySelector('.warp-spinner')).toBeTruthy();
    expect(status.textContent).toMatch(/Compiling GPU shaders/);
    expect(screen.getByText(/f64 oracle still · compiling GPU shaders/)).toBeTruthy();

    await act(async () => {
      engine.resolve();
      await settle();
    });
    expect(figure.dataset.state).toBe('live');
    expect(figure.querySelector('.warp-loading')).toBeNull();
  });

  // Value: protects=sourceLabel and FigureFrame treat an empty or whitespace-only startingNote as absent and fall back to the active startPhase note instead of throwing on note[0].toUpperCase(); fails_when=FigureFrame uses nullish coalescing ?? on startingNote without trimming/fallback; why_new=review finding (outside-voice#10, specialist-batched#2, adversarial-native#6); seam=none; no_claim=custom non-empty startingNote rendering (covered in orbit-view.test.tsx)
  it('falls back to the phase note when startingNote is empty or whitespace', () => {
    const snap = { state: 'starting' as const, progress: 0, startPhase: 'loading' as const };
    expect(sourceLabel(snap, true, 'oracle', '')).toBe('f64 oracle still · loading the scene');
    expect(sourceLabel(snap, true, 'oracle', '   ')).toBe('f64 oracle still · loading the scene');
    const live = {
      controller: {} as never,
      snapshot: snap,
      figure: { current: null },
      frame: { current: null },
    };
    const { container } = render(
      <FigureFrame live={live} poster="poster.png" width={320} height={180} alt="Scene" startingNote="" />,
    );
    expect(container.querySelector('.warp-loading-title')!.textContent).toBe('Loading the scene…');
  });
});
