// Off-main-thread procedural Arizona terrain building (src/live/terrain.ts)
// and OrbitView's prepareEdit flow for Showcase Demo 6: worker lifecycle,
// zero-copy install, immediate termination, cancellation on switch back to
// Papoose, edits during the build, second switch, and failure rollback.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { OrbitView } from '../../src/components/OrbitView';
import { ground } from '../../src/components/ground';
import { LiveSlot } from '../../src/live/slot';
import {
  ArizonaTerrainBuilder,
  arizonaSeedOf,
  prepareArizonaEdit,
  type TerrainWorkerLike,
} from '../../src/live/terrain';
import type { WorkerRequest, WorkerResponse } from '../../src/workers/oracle.worker';
import { FakeEngine, ManualScheduler, settle } from './fakes';
import { intersect, pictureOf } from './setup';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const s4Text = readFileSync(join(site, 'public/demo/s4/papoose.json'), 'utf8');

class FakeTerrainWorker implements TerrainWorkerLike {
  onmessage: ((ev: MessageEvent<WorkerResponse>) => void) | null = null;
  onerror: ((ev: ErrorEvent | { message?: string }) => void) | null = null;
  onmessageerror: ((ev: MessageEvent) => void) | null = null;
  messages: WorkerRequest[] = [];
  terminated = false;

  postMessage(message: WorkerRequest): void {
    this.messages.push(message);
  }

  terminate(): void {
    this.terminated = true;
  }

  succeed(data = new Float32Array([1, 2, 3]), steepness = new Float64Array([0.1, 0.2, 0.3])): void {
    const id = this.messages.at(-1)?.id ?? 1;
    this.onmessage?.({
      data: { id, ok: true, kind: 'arizona_terrain', data, steepness },
    } as MessageEvent<WorkerResponse>);
  }

  failMessage(error: string): void {
    const id = this.messages.at(-1)?.id ?? 1;
    this.onmessage?.({
      data: { id, ok: false, error },
    } as MessageEvent<WorkerResponse>);
  }

  crash(message = 'worker script failed to load'): void {
    this.onerror?.({ message });
  }
}

describe('arizonaSeedOf', () => {
  it('extracts the seed of an Arizona environment and ignores Papoose or malformed JSON', () => {
    expect(arizonaSeedOf(s4Text)).toBeUndefined();
    expect(
      arizonaSeedOf(JSON.stringify({ entities: [{ kind: 'environment', site: 'arizona', seed: 7 }] })),
    ).toBe(7);
    expect(
      arizonaSeedOf(JSON.stringify({ entities: [{ kind: 'environment', site: 'arizona' }] })),
    ).toBe(0);
    expect(arizonaSeedOf('{not json')).toBeUndefined();
  });
});

describe('ArizonaTerrainBuilder', () => {
  // Value: protects=the worker builds Arizona once, terminates immediately after transferring the buffers, shares an in-flight build across concurrent callers, terminates on cancellation, and retries cleanly after errors; fails_when=a worker stays alive after completion, a duplicate worker spawns for the same seed, cancelling leaves a worker running, or a failed build caches the seed as ready; why_new=off-main-thread Arizona terrain builder is new; seam=FakeTerrainWorker and stubbed installer; no_claim=real Web Worker or WASM binary execution (webgpu.spec.ts)
  it('builds once, terminates the worker, shares in-flight builds, cancels, and retries after failures', async () => {
    const workers: FakeTerrainWorker[] = [];
    const installed: { seed: number; len: number }[] = [];
    const builder = new ArizonaTerrainBuilder({
      factory: () => {
        const w = new FakeTerrainWorker();
        workers.push(w);
        return w;
      },
      install: async (seed, data) => {
        installed.push({ seed, len: data.length });
      },
    });

    // Cancel before finishing: worker is terminated and seed stays unbuilt.
    const ac1 = new AbortController();
    const cancelled = builder.build(1, ac1.signal);
    expect(workers).toHaveLength(1);
    ac1.abort();
    await expect(cancelled).rejects.toMatchObject({ name: 'AbortError' });
    expect(workers[0].terminated).toBe(true);
    expect(builder.isReady(1)).toBe(false);

    // Worker failure: rejected, worker terminated, seed stays unbuilt for retry.
    const failing = builder.build(1);
    expect(workers).toHaveLength(2);
    workers[1].crash('network error');
    await expect(failing).rejects.toThrow('network error');
    expect(workers[1].terminated).toBe(true);
    expect(builder.isReady(1)).toBe(false);

    // Two concurrent callers for the same seed share one worker; aborting only
    // the first keeps the worker alive for the second.
    const acA = new AbortController();
    const acB = new AbortController();
    const pA = builder.build(1, acA.signal);
    const pB = builder.build(1, acB.signal);
    expect(workers).toHaveLength(3);
    acA.abort();
    await expect(pA).rejects.toMatchObject({ name: 'AbortError' });
    expect(workers[2].terminated).toBe(false);

    workers[2].succeed(new Float32Array([4, 5, 6, 7]));
    await expect(pB).resolves.toBeUndefined();
    expect(workers[2].terminated).toBe(true);
    expect(builder.isReady(1)).toBe(true);
    expect(installed).toEqual([{ seed: 1, len: 4 }]);

    // Once installed, build returns immediately without spawning another worker.
    await expect(builder.build(1)).resolves.toBeUndefined();
    expect(workers).toHaveLength(3);
  });

  // Value: protects=synchronous throws in factory() or postMessage() do not leave a rejected entry stuck in inFlight or hit a TDZ ReferenceError, and a signal-less caller is not killed when a signal-bearing peer aborts; fails_when=a synchronous worker startup error poisons inFlight forever or an anonymous caller hangs after a peer aborts; why_new=review findings (adversarial #1, standards B1/B3, spec c3); seam=FakeTerrainWorker; no_claim=real browser Worker availability
  it('recovers from synchronous factory/postMessage throws and protects signal-less callers', async () => {
    let calls = 0;
    const workers: FakeTerrainWorker[] = [];
    const builder = new ArizonaTerrainBuilder({
      factory: () => {
        calls += 1;
        if (calls === 1) throw new Error('workers disabled');
        const w = new FakeTerrainWorker();
        if (calls === 2) {
          w.postMessage = () => {
            throw new Error('postMessage refused');
          };
        }
        workers.push(w);
        return w;
      },
      install: async () => {},
    });

    // Synchronous factory() throw: returns real error and allows retry.
    await expect(builder.build(1)).rejects.toThrow('workers disabled');
    // Synchronous postMessage() throw: returns real error, terminates worker, allows retry.
    await expect(builder.build(1)).rejects.toThrow('postMessage refused');
    expect(workers[0].terminated).toBe(true);

    // Signal-less caller + signal-bearing caller: aborting the signal must NOT
    // terminate the worker while the signal-less caller is still waiting.
    const anon = builder.build(1);
    const ac = new AbortController();
    const withSignal = builder.build(1, ac.signal);
    expect(workers).toHaveLength(2);
    ac.abort();
    await expect(withSignal).rejects.toMatchObject({ name: 'AbortError' });
    expect(workers[1].terminated).toBe(false);

    workers[1].succeed();
    await expect(anon).resolves.toBeUndefined();
    expect(workers[1].terminated).toBe(true);
    expect(builder.isReady(1)).toBe(true);
  });

  // Value: protects=a stalled terrain worker times out instead of hanging the Arizona switch forever, terminates the stalled worker, and lets a retry spawn a fresh worker; fails_when=a worker that never posts a message leaves the build promise pending indefinitely; why_new=review finding (claude-code-review #7); seam=FakeTerrainWorker with Vitest fake timers; no_claim=real browser network stall timing
  it('times out a stalled worker and allows a retry with a fresh worker', async () => {
    vi.useFakeTimers();
    try {
      const workers: FakeTerrainWorker[] = [];
      const builder = new ArizonaTerrainBuilder({
        factory: () => {
          const w = new FakeTerrainWorker();
          workers.push(w);
          return w;
        },
        install: async () => {},
      });

      const stalled = builder.build(1);
      expect(workers).toHaveLength(1);
      const rejection = expect(stalled).rejects.toThrow(/not built within 60 s/);
      await vi.advanceTimersByTimeAsync(60_000);
      await rejection;
      expect(workers[0].terminated).toBe(true);
      expect(builder.isReady(1)).toBe(false);

      const retry = builder.build(1);
      expect(workers).toHaveLength(2);
      workers[1].succeed();
      await expect(retry).resolves.toBeUndefined();
      expect(workers[1].terminated).toBe(true);
      expect(builder.isReady(1)).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('OrbitView off-main-thread Arizona switch', () => {
  beforeEach(() => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(s4Text, { status: 200 })),
    );
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  async function mountS4(builder: ArizonaTerrainBuilder) {
    const engine = new FakeEngine();
    const scheduler = new ManualScheduler();
    const view = render(
      <OrbitView
        scene="demo/s4/papoose.json"
        poster="demo/s4/papoose.png"
        width={1280}
        height={720}
        model={ground}
        prepareEdit={(json, signal) => prepareArizonaEdit(json, signal, builder)}
        alt="S4"
        engine={engine}
        slot={new LiveSlot()}
        scheduler={scheduler}
      />,
    );
    const figure = view.container.querySelector('figure')!;
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    // Advance to 'done' on Papoose.
    await act(async () => {
      scheduler.tick();
      scheduler.tick();
      scheduler.tick();
    });
    expect(figure.dataset.state).toBe('done');
    return { engine, scheduler, figure, view };
  }

  // Value: protects=switching S4 to Arizona keeps the figure live (not done), shows the busy overlay without calling handle.update synchronously, handles a switch back to Papoose by aborting the worker, applies edits made during the build once it finishes, rolls back with a notice on worker failure, and switches synchronously on a second visit; fails_when=selectOption blocks on handle.update before the worker resolves, data-state stays 'done' during the build, switching back leaves the worker running or sends Arizona later, or failure leaves the select stuck on Arizona; why_new=off-main-thread Arizona integration in OrbitView is new; seam=FakeEngine and FakeTerrainWorker; no_claim=real Chrome frame times (webgpu.spec.ts)
  it('handles switch-back, concurrent edits, worker failure rollback, and cached second switch', async () => {
    const workers: FakeTerrainWorker[] = [];
    const builder = new ArizonaTerrainBuilder({
      factory: () => {
        const w = new FakeTerrainWorker();
        workers.push(w);
        return w;
      },
      install: async () => {},
    });
    const { engine, scheduler, figure } = await mountS4(builder);
    const handle = engine.handles[0];
    const desertSelect = screen.getByLabelText('Desert') as HTMLSelectElement;

    // 1. Switch to Arizona, then immediately switch back to Papoose before worker finishes.
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    expect(workers).toHaveLength(1);
    expect(handle.updates).toHaveLength(0);
    expect(figure.dataset.state).toBe('live');
    expect(figure.querySelector('.warp-loading-title')?.textContent).toBe(
      'Building the Arizona terrain…',
    );
    expect(figure.querySelector('.warp-source')?.textContent).toBe(
      'f32 GPU, live · building the Arizona terrain',
    );

    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'papoose' } });
    });
    expect(workers[0].terminated).toBe(true);
    expect(handle.updates).toHaveLength(0);
    expect(figure.dataset.state).toBe('done');
    expect(figure.querySelector('.warp-loading-title')).toBeNull();

    // 2. Switch to Arizona again, worker fails -> rolls back to Papoose with a status notice.
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    expect(workers).toHaveLength(2);
    await act(async () => {
      workers[1].crash('WASM fetch failed');
      await settle();
    });
    expect(desertSelect.value).toBe('papoose');
    expect(figure.dataset.state).toBe('done');
    expect(handle.updates).toHaveLength(0);
    expect(screen.getByText(/WASM fetch failed/)).toBeTruthy();

    // 3. Switch to Arizona again, edit Time of day while building, then worker succeeds.
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    expect(workers).toHaveLength(3);
    expect(screen.queryByText(/WASM fetch failed/)).toBeNull();
    await act(async () => {
      fireEvent.change(screen.getByLabelText('Time of day'), { target: { value: '9' } });
    });
    // Still building in the same worker; no synchronous handle.update yet.
    expect(workers).toHaveLength(3);
    expect(handle.updates).toHaveLength(0);

    await act(async () => {
      workers[2].succeed();
      await settle();
    });
    expect(workers[2].terminated).toBe(true);
    expect(handle.updates).toHaveLength(1);
    const sent = JSON.parse(handle.updates[0]) as {
      entities: { kind: string; site?: string; sun?: { elevation_deg: number } }[];
    };
    const env = sent.entities.find((e) => e.kind === 'environment')!;
    expect(env.site).toBe('arizona');
    // The 9:00 edit made while building was preserved.
    expect(env.sun!.elevation_deg).toBeGreaterThan(40);

    // Finish tracing Arizona, switch to Papoose, then back to Arizona: instant, no 4th worker.
    await act(async () => {
      scheduler.tick();
      scheduler.tick();
      scheduler.tick();
    });
    expect(figure.dataset.state).toBe('done');
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'papoose' } });
    });
    expect(handle.updates).toHaveLength(2);
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    expect(handle.updates).toHaveLength(3);
    expect(workers).toHaveLength(3);
  });

  // Value: protects=switching to Arizona while the picture is scrolled out of view starts the worker immediately and joins that same in-flight build when the picture scrolls back into view (loadScene) without spawning a second worker or blocking startInteractive; fails_when=loadScene ignores prepareEdit (starting synchronously on the main thread) or spawns a duplicate worker; why_new=the Site card sits below the fold on laptop screens so switches often happen off-screen; seam=FakeEngine and FakeTerrainWorker; no_claim=real IntersectionObserver scrolling
  it('joins an off-screen Arizona build when the picture scrolls back into view', async () => {
    const workers: FakeTerrainWorker[] = [];
    const builder = new ArizonaTerrainBuilder({
      factory: () => {
        const w = new FakeTerrainWorker();
        workers.push(w);
        return w;
      },
      install: async () => {},
    });
    const { engine, figure } = await mountS4(builder);
    // Scroll the picture out of view -> poster state.
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    expect(figure.dataset.state).toBe('poster');

    // Switch to Arizona while off-screen: worker starts immediately.
    const desertSelect = screen.getByLabelText('Desert') as HTMLSelectElement;
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    expect(workers).toHaveLength(1);

    // Scroll back into view before the worker finishes: loadScene waits on the same worker
    // and shows the terrain-building note during starting.
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(workers).toHaveLength(1);
    expect(engine.starts).toBe(1);
    expect(figure.querySelector('.warp-loading-title')?.textContent).toBe(
      'Building the Arizona terrain…',
    );

    await act(async () => {
      workers[0].succeed();
      await settle();
    });
    expect(engine.starts).toBe(2);
    // Consuming the matching editBuild prevents a redundant handle.update on the same scene.
    expect(engine.handles[1].updates).toHaveLength(0);
    const restarted = JSON.parse(engine.scenes[1]) as {
      entities: { kind: string; site?: string }[];
    };
    expect(restarted.entities.find((e) => e.kind === 'environment')?.site).toBe('arizona');
  });

  // Value: protects=switching back to Papoose or hitting a worker failure while loadScene is awaiting an off-screen Arizona build cancels the worker and rolls back to Papoose cleanly without wedging the figure in 'failed'; fails_when=loadScene leaks its AbortController on switch-back (leaving the worker running and starting on stale Arizona) or throws SceneError on failure (disabling controls); why_new=review findings (adversarial #2/#3, standards B2, spec c1); seam=FakeEngine and FakeTerrainWorker; no_claim=real WebGPU restart
  it('cancels on switch-back and rolls back on failure while loadScene awaits an off-screen build', async () => {
    const workers: FakeTerrainWorker[] = [];
    const builder = new ArizonaTerrainBuilder({
      factory: () => {
        const w = new FakeTerrainWorker();
        workers.push(w);
        return w;
      },
      install: async () => {},
    });
    const { engine, figure } = await mountS4(builder);
    const desertSelect = screen.getByLabelText('Desert') as HTMLSelectElement;

    // 1. Switch to Arizona off-screen, scroll in -> out -> in (aborted first start must
    // not pollute sent.current), then switch back to Papoose before the worker finishes.
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(workers).toHaveLength(1);
    expect(figure.dataset.state).toBe('starting');
    // Scroll out and back in while the worker is still running: worker stays alive.
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    expect(workers[0].terminated).toBe(false);
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(workers).toHaveLength(1);
    expect(figure.dataset.state).toBe('starting');

    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'papoose' } });
      await settle();
    });
    expect(workers[0].terminated).toBe(true);
    expect(engine.starts).toBe(2);
    expect(engine.handles[1].updates).toHaveLength(0);
    const startedAfterCancel = JSON.parse(engine.scenes[1]) as {
      entities: { kind: string; site?: string }[];
    };
    expect(startedAfterCancel.entities.find((e) => e.kind === 'environment')?.site).toBe('papoose');

    // 2. Scroll away, switch to Arizona again, scroll back into starting, and fail the worker.
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(workers).toHaveLength(2);

    await act(async () => {
      workers[1].crash('worker download failed');
      await settle();
    });
    // Rolled back to Papoose with notice, started cleanly (NOT failed).
    expect(desertSelect.value).toBe('papoose');
    expect(figure.dataset.state).not.toBe('failed');
    expect(engine.starts).toBe(3);
    expect(screen.getByText(/worker download failed/)).toBeTruthy();
    const startedAfterFail = JSON.parse(engine.scenes[2]) as {
      entities: { kind: string; site?: string }[];
    };
    expect(startedAfterFail.entities.find((e) => e.kind === 'environment')?.site).toBe('papoose');
  });

  // Value: protects=batched scroll-out+scroll-in in one tick clears the superseded loadScene's loadBuild before awaiting so a worker finishing mid-load does not leave editBuild/editPreparing stuck or queue a redundant update; fails_when=loadScene #2 leaves loadBuild.current pointing to loadScene #1 while awaiting prepareStart/renderer so sendMove returns early and editPreparing stays stuck forever; why_new=review round 3 finding on OrbitView loadScene supersession; seam=FakeEngine and FakeTerrainWorker; no_claim=real WebGPU restart
  it('clears editPreparing cleanly when a batched scroll-out/in supersedes loadScene and the worker finishes mid-load', async () => {
    const workers: FakeTerrainWorker[] = [];
    const builder = new ArizonaTerrainBuilder({
      factory: () => {
        const w = new FakeTerrainWorker();
        workers.push(w);
        return w;
      },
      install: async () => {},
    });
    const { engine, scheduler, figure } = await mountS4(builder);
    const desertSelect = screen.getByLabelText('Desert') as HTMLSelectElement;

    // Switch to Arizona off-screen and scroll back in so loadScene #1 awaits the worker.
    await act(async () => {
      intersect(pictureOf(figure), false);
      await settle();
    });
    await act(async () => {
      fireEvent.change(desertSelect, { target: { value: 'arizona' } });
    });
    await act(async () => {
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(workers).toHaveLength(1);
    expect(figure.dataset.state).toBe('starting');

    // Batched out + in in the same tick supersedes loadScene #1 with loadScene #2
    // without letting React commit an intermediate 'poster' state. Hold loadScene #2
    // suspended on `await renderer` so the worker finishes mid-load while
    // `loadSceneActive` is set.
    let releasePrepare: (() => void) | undefined;
    engine.prepare = () =>
      new Promise<void>((resolve) => {
        releasePrepare = resolve;
      });
    await act(async () => {
      intersect(pictureOf(figure), false);
      intersect(pictureOf(figure), true);
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    expect(figure.querySelector('.warp-loading-title')?.textContent).toBe(
      'Building the Arizona terrain…',
    );

    // Worker finishes while loadScene #2 is still suspended on renderer: early
    // loadBuild clearing lets sendMove clear editPreparing right away, while
    // loadSceneActive prevents a redundant controller.update().
    await act(async () => {
      workers[0].succeed();
      await settle();
    });
    expect(figure.dataset.state).toBe('starting');
    expect(figure.querySelector('.warp-loading-title')?.textContent).not.toBe(
      'Building the Arizona terrain…',
    );

    await act(async () => {
      releasePrepare!();
      await settle();
    });

    expect(figure.dataset.state).toBe('live');
    expect(figure.querySelector('.warp-loading-title')).toBeNull();
    await act(async () => {
      scheduler.tick();
      scheduler.tick();
      scheduler.tick();
    });
    expect(figure.dataset.state).toBe('done');
    expect(engine.starts).toBe(2);
    expect(engine.handles[1].updates).toHaveLength(0);
    const started = JSON.parse(engine.scenes[1]) as {
      entities: { kind: string; site?: string }[];
    };
    expect(started.entities.find((e) => e.kind === 'environment')?.site).toBe('arizona');
  });
});
