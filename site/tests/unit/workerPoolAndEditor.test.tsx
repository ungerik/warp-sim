import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

afterEach(cleanup);

import { SpacetimeEditor } from '../../src/components/SpacetimeEditor';
import { EDITOR_PRESETS, serializeEditorScene } from '../../src/editorPresets';
import { type LiveHandle, loadWasm, wasmEngine } from '../../src/live/engine';
import type { WorkerRequest, WorkerResponse } from '../../src/workers/oracle.worker';
import {
  getSharedOraclePool,
  OracleWorkerPool,
  splitTiles,
  type WorkerLike,
} from '../../src/workers/pool';

describe('splitTiles', () => {
  it('covers the full image without overlap or gaps', () => {
    const tiles = splitTiles(100, 70, 48);
    expect(tiles).toEqual([
      { x: 0, y: 0, width: 48, height: 48 },
      { x: 48, y: 0, width: 48, height: 48 },
      { x: 96, y: 0, width: 4, height: 48 },
      { x: 0, y: 48, width: 48, height: 22 },
      { x: 48, y: 48, width: 48, height: 22 },
      { x: 96, y: 48, width: 4, height: 22 },
    ]);
  });
});

describe('OracleWorkerPool', () => {
  it('reassigns an in-flight task when a worker crashes', async () => {
    let spawned = 0;
    const factory = (): WorkerLike => {
      const idx = ++spawned;
      const w: WorkerLike = {
        onmessage: null,
        onerror: null,
        postMessage(req: WorkerRequest) {
          queueMicrotask(() => {
            if (idx === 1) {
              w.onerror?.({ message: 'simulated OOM crash' });
            } else {
              const res: WorkerResponse = {
                id: req.id,
                ok: true,
                kind: 'json',
                json: JSON.stringify({
                  tier: 'general_relativity',
                  plane: 'xy',
                  offset: 0,
                  half_extent: 10,
                  dims: [4, 4],
                  total_cells_3d: 64,
                  empty_fraction_3d: 0.5,
                  invalid_fraction_3d: 0,
                  gpu_bytes: 2048,
                  cells: [],
                }),
              };
              w.onmessage?.({ data: res } as MessageEvent<WorkerResponse>);
            }
          });
        },
        terminate() {},
      };
      return w;
    };

    const pool = new OracleWorkerPool({ size: 1, maxRetries: 2, factory });
    const slice = await pool.computeBoundsSlice('{}', 'xy', 0, 10, 4);
    expect(slice.total_cells_3d).toBe(64);
    expect(pool.reassignedCount).toBe(1);
    expect(spawned).toBe(2);
    pool.dispose();
  });

  it('cancels queued tasks from superseded revisions via AbortSignal', async () => {
    const resolvers: Array<() => void> = [];
    const factory = (): WorkerLike => {
      const w: WorkerLike = {
        onmessage: null,
        onerror: null,
        postMessage(req: WorkerRequest) {
          resolvers.push(() => {
            w.onmessage?.({
              data: { id: req.id, ok: true, kind: 'json', json: '{}' },
            } as MessageEvent<WorkerResponse>);
          });
        },
        terminate() {},
      };
      return w;
    };

    const pool = new OracleWorkerPool({ size: 1, factory });
    const p1 = pool.computeBoundsSlice('{}', 'xy', 0, 10, 4);
    const ac = new AbortController();
    const p2 = pool.computeBoundsSlice('{}', 'xy', 0, 10, 4, ac.signal);
    ac.abort();

    await expect(p2).rejects.toThrow(/Cancelled/);
    resolvers[0]();
    await expect(p1).resolves.toBeDefined();
    pool.dispose();
  });

  it('rejects when worker crash retries are exhausted', async () => {
    const factory = (): WorkerLike => {
      const w: WorkerLike = {
        onmessage: null,
        onerror: null,
        postMessage() {
          queueMicrotask(() => {
            w.onerror?.({ message: 'persistent trap' });
          });
        },
        terminate() {},
      };
      return w;
    };

    const pool = new OracleWorkerPool({ size: 1, maxRetries: 1, factory });
    await expect(pool.computeBoundsSlice('{}', 'xy', 0, 10, 4)).rejects.toThrow(/persistent trap/);
    expect(pool.reassignedCount).toBe(1);
    pool.dispose();
  });

  it('settles aborted in-flight tasks immediately and rejects pending tasks on dispose()', async () => {
    const factory = (): WorkerLike => ({
      onmessage: null,
      onerror: null,
      postMessage() {},
      terminate() {},
    });

    const pool = new OracleWorkerPool({ size: 1, factory });
    const ac = new AbortController();
    const inFlight = pool.computeBoundsSlice('{}', 'xy', 0, 10, 4, ac.signal);
    ac.abort();
    await expect(inFlight).rejects.toThrow(/Cancelled/);

    const queued = pool.computeBoundsSlice('{}', 'xy', 0, 10, 4);
    pool.dispose();
    await expect(queued).rejects.toThrow(/disposed/);
  });

  // Value: protects=time-scrubber playback reaching 100%: a cancelled tile must not hold its worker; fails_when=aborting an in-flight task only rejects its promise and the worker keeps grinding the stale tile; why_new=/code-review finding on OracleWorkerPool
  it('replaces the worker of an aborted in-flight task so the next revision starts at once', async () => {
    const workers: Array<WorkerLike & { terminated: boolean; posted: WorkerRequest[] }> = [];
    const factory = (): WorkerLike => {
      const w = {
        onmessage: null as WorkerLike['onmessage'],
        onerror: null as WorkerLike['onerror'],
        terminated: false,
        posted: [] as WorkerRequest[],
        postMessage(req: WorkerRequest) {
          w.posted.push(req);
        },
        terminate() {
          w.terminated = true;
        },
      };
      workers.push(w);
      return w;
    };

    const pool = new OracleWorkerPool({ size: 1, factory });
    const stale = new AbortController();
    const old = pool.computeBoundsSlice('{}', 'xy', 0, 10, 4, stale.signal);
    const current = pool.computeBoundsSlice('{}', 'xy', 0, 10, 4);
    expect(workers).toHaveLength(1);
    expect(workers[0].posted).toHaveLength(1);

    stale.abort();
    await expect(old).rejects.toThrow(/Cancelled/);
    expect(workers[0].terminated).toBe(true);
    expect(workers).toHaveLength(2);
    // The current revision's task went straight to the fresh worker.
    expect(workers[1].posted).toHaveLength(1);
    const id = workers[1].posted[0].id;
    workers[1].onmessage?.({
      data: { id, ok: true, kind: 'json', json: '{"total_cells_3d":8}' },
    } as MessageEvent<WorkerResponse>);
    await expect(current).resolves.toMatchObject({ total_cells_3d: 8 });
    pool.dispose();
  });
});

describe('EDITOR_PRESETS and SpacetimeEditor', () => {
  // Value: protects=slider drags edit the entity the user selected; fails_when=removing an entity listed above the selection leaves selectedIdx unchanged, so the next entity down becomes selected; why_new=/code-review finding on removeEntity
  it('keeps the selected entity selected when one above it is removed', () => {
    render(<SpacetimeEditor initialPresetKey="composed-lobes" />);
    const active = () => document.querySelector('.ed-tree-btn.active')?.textContent ?? '';
    fireEvent.click(screen.getByRole('button', { name: /^lapse-core/ }));
    expect(active()).toMatch(/^lapse-core/);
    fireEvent.click(screen.getByRole('button', { name: 'Remove shift-core' }));
    expect(active()).toMatch(/^lapse-core/);
  });

  it('serialises every preset cleanly with schema_version 1', () => {
    for (const preset of EDITOR_PRESETS) {
      const parsed = JSON.parse(serializeEditorScene(preset.scene));
      expect(parsed.schema_version).toBe(1);
      expect(Array.isArray(parsed.entities)).toBe(true);
    }
  });

  it('renders scene tree, entity library, all view tabs, and time scrubber', () => {
    render(<SpacetimeEditor initialPresetKey="composed-lobes" />);
    expect(screen.getByRole('tab', { name: 'Camera' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Oracle' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Diff' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Curvature' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Tree cells' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Geodesics' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Clocks' })).toBeTruthy();

    // Add a new shift lobe from the entity library and verify it joins the scene tree.
    fireEvent.click(screen.getByRole('button', { name: '+ Shift Lobe' }));
    expect(screen.getByText(/shift_lobe-4/i)).toBeTruthy();

    // Deleting an entity and adding another must never produce a colliding ID.
    const removeButtons = screen.getAllByRole('button', { name: /Remove /i });
    fireEvent.click(removeButtons[0]);
    fireEvent.click(screen.getByRole('button', { name: '+ Shift Lobe' }));
    expect(screen.getByText(/shift_lobe-5/i)).toBeTruthy();

    // Switch to Curvature tab and verify GR field selector appears.
    fireEvent.click(screen.getByRole('tab', { name: 'Curvature' }));
    expect(screen.getByLabelText(/Field:/i)).toBeTruthy();

    // Value: protects=the editor's view tabs say which one is shown (exactly one aria-selected, which is all the segmented control's highlight reads), its time scrubber sits with the viewport it scrubs and moves the scene's time, and the camera's sliders, now in the right panel, still edit the camera; fails_when=a tab click shows the view without moving aria-selected (no tab or two look chosen: the `active` class is gone), the scrubber leaves the viewport's region, loses its `t =` label or stops setting the time, or the moved camera sliders lose their labels or their handlers; why_new=the widget redesign moved the scrubber under the viewport and the camera to the right panel, and made aria-selected the tabs' only state; this test named the scrubber but never touched it, and none read the tabs' state; seam=none; no_claim=how any of it looks or where it is laid out (jsdom lays nothing out), playback (the debounce test below)
    const selected = () =>
      screen
        .getAllByRole('tab')
        .filter((t) => t.getAttribute('aria-selected') === 'true')
        .map((t) => t.textContent);
    expect(selected()).toEqual(['Curvature']);
    fireEvent.click(screen.getByRole('tab', { name: 'Clocks' }));
    expect(selected()).toEqual(['Clocks']);

    const viewport = within(screen.getByRole('main', { name: 'Viewport' }));
    const scrubber = viewport.getByRole('slider', { name: /^t = 0\.0$/ }) as HTMLInputElement;
    expect(viewport.getByRole('button', { name: 'Play' })).toBeTruthy();
    fireEvent.change(scrubber, { target: { value: '12.5' } });
    expect(viewport.getByRole('slider', { name: /^t = 12\.5$/ })).toBe(scrubber);
    // The track is filled up to the thumb: 12.5 of 40.
    expect(scrubber.style.getPropertyValue('--ui-fill')).toBe('31.25%');

    const camera = within(screen.getByRole('complementary', { name: 'Camera, diagnostics and cost' }));
    const fov = camera.getByRole('slider', { name: 'Vertical FOV' }) as HTMLInputElement;
    fireEvent.change(fov, { target: { value: '70' } });
    expect(fov.getAttribute('aria-valuetext')).toBe('70.0°');
    const distance = camera.getByRole('slider', { name: 'Distance |y|' }) as HTMLInputElement;
    fireEvent.change(distance, { target: { value: '30' } });
    expect(distance.getAttribute('aria-valuetext')).toBe('30.0');
    // The camera's move left the time where the scrubber put it.
    expect(scrubber.value).toBe('12.5');
  });

  it('does not wedge WebGPU startup when scene edits occur while wasmEngine.start is in flight', async () => {
    const availSpy = vi.spyOn(wasmEngine, 'available').mockReturnValue(true);
    let resolveStart!: (handle: LiveHandle) => void;
    const updates: string[] = [];
    const freeSpy = vi.fn();
    const startSpy = vi.spyOn(wasmEngine, 'start').mockImplementation(
      () =>
        new Promise<LiveHandle>((resolve) => {
          resolveStart = resolve;
        }),
    );

    const { unmount } = render(<SpacetimeEditor initialPresetKey="composed-lobes" />);
    expect(startSpy).toHaveBeenCalledTimes(1);

    // Edit the scene while wasmEngine.start() is still in flight.
    fireEvent.click(screen.getByRole('button', { name: '+ Shift Lobe' }));
    expect(startSpy).toHaveBeenCalledTimes(1);

    await act(async () => {
      resolveStart({
        adapter: 'MockGPU',
        done: true,
        previewing: false,
        frame: () => 1,
        update: (json: string) => {
          updates.push(json);
          return 'mock-revision';
        },
        free: freeSpy,
      } as unknown as LiveHandle);
    });

    // Startup must not wedge: the latest edited scene is pushed via update().
    expect(updates.length).toBe(1);
    expect(updates[0]).toContain('shift_lobe-4');

    unmount();
    expect(freeSpy).toHaveBeenCalledTimes(1);
    startSpy.mockRestore();
    availSpy.mockRestore();
  });

  it('falls back cleanly to the f64 oracle even if both frame() and free() throw', async () => {
    const availSpy = vi.spyOn(wasmEngine, 'available').mockReturnValue(true);
    let rafCb: FrameRequestCallback | null = null;
    const rafSpy = vi
      .spyOn(window, 'requestAnimationFrame')
      .mockImplementation((cb: FrameRequestCallback) => {
        rafCb = cb;
        return 1;
      });
    const cancelSpy = vi.spyOn(window, 'cancelAnimationFrame').mockImplementation(() => {});
    const startSpy = vi.spyOn(wasmEngine, 'start').mockResolvedValue({
      adapter: 'MockGPU',
      done: false,
      previewing: false,
      frame: () => {
        throw new Error('simulated WASM trap');
      },
      update: () => 'rev',
      free: () => {
        throw new Error('secondary trap on free');
      },
    } as unknown as LiveHandle);

    render(<SpacetimeEditor initialPresetKey="composed-lobes" />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(rafCb).not.toBeNull();
    await act(async () => {
      rafCb!(16);
    });
    expect(screen.getByText(/falling back to f64 WASM oracle/i)).toBeTruthy();

    startSpy.mockRestore();
    availSpy.mockRestore();
    rafSpy.mockRestore();
    cancelSpy.mockRestore();
  });

  // Value: protects=single shared WASM init promise across LiveCameraPanel and SpacetimeEditor; fails_when=concurrent loadWasm() and wasmEngine.prepare() calls return distinct promises and race __wbg_init(); why_new=adversarial review finding on concurrent WASM initialization; seam=none; no_claim=real browser WebAssembly instantiation
  it('shares one deduplicated WASM init promise between loadWasm() and wasmEngine.prepare()', () => {
    const p1 = loadWasm();
    const p2 = wasmEngine.prepare?.();
    expect(p2).toBe(p1);
    void p1.catch(() => {});
  });

  // Value: protects=SpacetimeEditor debouncing slider edits and pausing diagnostics during playback ticks; fails_when=playback ticks or rapid edits immediately dispatch and abort worker diagnostics every tick; why_new=adversarial review finding on worker termination/respawn storm; seam=none; no_claim=worker pool implementation details beyond computeCostDiagnostics call count
  it('debounces rapid edits and pauses worker diagnostic dispatches during playback', () => {
    vi.useFakeTimers();
    const originalWorker = globalThis.Worker;
    const fakePool = getSharedOraclePool();
    const costSpy = vi
      .spyOn(fakePool, 'computeCostDiagnostics')
      .mockImplementation(() => new Promise(() => {}));
    (globalThis as unknown as { Worker: unknown }).Worker = class FakeWorker {};
    try {
      render(<SpacetimeEditor initialPresetKey="composed-lobes" />);
      // Initial mount dispatches immediately once.
      expect(costSpy).toHaveBeenCalledTimes(1);

      // Rapid entity additions within the 150 ms debounce window coalesce into one dispatch.
      fireEvent.click(screen.getByRole('button', { name: '+ Shift Lobe' }));
      fireEvent.click(screen.getByRole('button', { name: '+ Shift Lobe' }));
      expect(costSpy).toHaveBeenCalledTimes(1);
      act(() => {
        vi.advanceTimersByTime(160);
      });
      expect(costSpy).toHaveBeenCalledTimes(2);

      // Pressing Play advances camera.time every 180 ms without firing new diagnostic batches.
      fireEvent.click(screen.getByRole('button', { name: 'Play' }));
      act(() => {
        vi.advanceTimersByTime(600);
      });
      expect(costSpy).toHaveBeenCalledTimes(2);

      // Pausing triggers a single debounced sync for the settled timestamp.
      fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
      act(() => {
        vi.advanceTimersByTime(160);
      });
      expect(costSpy).toHaveBeenCalledTimes(3);
    } finally {
      costSpy.mockRestore();
      (globalThis as unknown as { Worker: unknown }).Worker = originalWorker;
      vi.useRealTimers();
    }
  });
});
