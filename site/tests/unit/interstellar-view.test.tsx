// The Interstellar figure (src/components/InterstellarView.tsx) in a DOM:
// OrbitView with the disk's camera model, whose card holds the hole's spin
// beside the camera's field of view, and whose look switch leads the group
// right under the picture.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { interstellar } from '../../src/components/InterstellarView';
import { OrbitView } from '../../src/components/OrbitView';
import { iscoRadius } from '../../src/live/disk';
import { LiveSlot } from '../../src/live/slot';
import type { SceneFile } from '../../src/live/view';
import { FakeEngine, ManualScheduler, settle } from './fakes';
import { intersect, pictureOf } from './setup';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const sceneText = readFileSync(join(site, 'public/demo/interstellar.json'), 'utf8');

beforeEach(() => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response(sceneText, { status: 200 })),
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

type Hole = { spin?: number; disk?: { film_look?: boolean } };

describe('OrbitView with the Interstellar model', () => {
  // Value: protects=the Interstellar figure keeps every control it had, each steering the renderer: one field-of-view slider, placed by the model in its card beside the spin (the figure hands it over and renders none itself), the spin slider (announcing the disk's inner edge it moves), and the film/physics switch in the group right under the picture, before the caption; fails_when=a model that lays out its own cards drops the field-of-view slider it is handed (the figure then has none) or the figure renders a second one, the spin or the look stops reaching the scene, the spin's announcement falls back to the bare number, or the look switch leaves the group under the picture; why_new=the hand-over of the field-of-view slider to the model's cards is new, and nothing mounted this model in a DOM: only the local WebGPU test drives the look and the spin, and none moves this figure's field of view; seam=none (FakeEngine stands in for the WASM renderer); no_claim=the picture (webgpu.spec.ts, local only), the disk view's limits (disk.test.ts)
  it('keeps one field-of-view slider beside the spin, and sends the spin, the field of view and the look as scenes', async () => {
    const engine = new FakeEngine();
    const view = render(
      <OrbitView
        scene="demo/interstellar.json"
        poster="demo/interstellar.png"
        width={1280}
        height={720}
        model={interstellar}
        alt="the disk"
        caption="What the picture shows."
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
    expect(figure.dataset.state).toBe('live');
    const handle = engine.handles[0];
    const last = () => JSON.parse(handle.updates.at(-1)!) as SceneFile;
    const hole = () => (last().entities as Hole[]).find((e) => e.disk)!;

    // One card: the spin, then the field of view the figure handed the model.
    const cards = within(screen.getByRole('group', { name: 'The black hole and its disk' }));
    expect(cards.getAllByRole('slider').map((s) => s.getAttribute('aria-valuetext'))).toEqual([
      `a/M = 0.60, the disk's inner edge at ${iscoRadius(0.6).toFixed(2)} M`,
      `${Math.round(JSON.parse(sceneText).camera.vertical_fov_deg)}°`,
    ]);
    expect(screen.getAllByRole('slider', { name: 'Field of view' })).toHaveLength(1);
    const fov = cards.getByRole('slider', { name: 'Field of view' }) as HTMLInputElement;
    const spin = cards.getByRole('slider', { name: 'Spin a/M' }) as HTMLInputElement;
    expect(handle.updates).toEqual([]);

    await act(async () => fireEvent.change(spin, { target: { value: '0.9' } }));
    expect(handle.updates).toHaveLength(1);
    expect(hole().spin).toBe(0.9);
    expect(spin.getAttribute('aria-valuetext')).toBe(
      `a/M = 0.90, the disk's inner edge at ${iscoRadius(0.9).toFixed(2)} M`,
    );

    await act(async () => fireEvent.change(fov, { target: { value: '40' } }));
    expect(handle.updates).toHaveLength(2);
    expect(last().camera.vertical_fov_deg).toBe(40);
    expect(fov.getAttribute('aria-valuetext')).toBe('40°');
    // The spin is kept through the camera's move.
    expect(hole().spin).toBe(0.9);

    // The look: the film's first, in the group right under the picture's
    // source line and before the caption.
    const lead = figure.querySelector('.warp-lead-controls')!;
    expect(lead.previousElementSibling!.classList.contains('warp-source')).toBe(true);
    expect(lead.nextElementSibling!.classList.contains('warp-caption')).toBe(true);
    const look = within(within(lead as HTMLElement).getByRole('radiogroup', { name: 'How the disk looks' }));
    const film = look.getByRole('radio', { name: 'As in the film (no shifts)' }) as HTMLInputElement;
    const physics = look.getByRole('radio', { name: /^As physics says/ }) as HTMLInputElement;
    expect([film.checked, physics.checked]).toEqual([true, false]);
    await act(async () => fireEvent.click(physics));
    expect(handle.updates).toHaveLength(3);
    expect([film.checked, physics.checked]).toEqual([false, true]);
    expect(hole().disk!.film_look).toBeUndefined();
    await act(async () => fireEvent.click(film));
    expect(handle.updates).toHaveLength(4);
    expect(hole().disk!.film_look).toBe(true);
  });
});
