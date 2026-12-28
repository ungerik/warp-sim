// The telescope figure (src/components/TelescopeView.tsx) in a DOM: the
// published image beside ours with its credit, the controls that steer the
// renderer, and the stills that stand in where there is no WebGPU.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { TelescopeView } from '../../src/components/TelescopeView';
import { LiveSlot } from '../../src/live/slot';
import { FakeEngine, ManualScheduler, settle } from './fakes';
import { intersect, pictureOf } from './setup';

const site = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const sceneText = readFileSync(join(site, 'public/demo/telescope-m87.json'), 'utf8');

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

interface Sent {
  entities: { spin: number; disk: { telescope: { gravitational_radius_uas: number; beam_fwhm_uas: number } } }[];
}

async function show(engine: FakeEngine) {
  const view = render(<TelescopeView engine={engine} slot={new LiveSlot()} scheduler={new ManualScheduler()} />);
  const figure = view.container.querySelector('figure')!;
  await act(async () => {
    intersect(pictureOf(figure), true);
    await settle();
  });
  const images = () => [...figure.querySelectorAll('img')].map((i) => i.getAttribute('src'));
  return { figure, images };
}

describe('TelescopeView', () => {
  // Value: protects=each control of the telescope figure steers the renderer once, and switching the black hole changes both pictures together, so ours never stands beside the other hole's image; fails_when=a dial stops reaching the scene, one change sends two revisions, or the published image stays behind; why_new=the figure is new; seam=none (FakeEngine stands in for the WASM renderer); no_claim=the picture (webgpu.spec.ts, local only)
  it('sends the blur, the angle, the spin and the black hole as scenes', async () => {
    const engine = new FakeEngine();
    const { figure, images } = await show(engine);
    expect(figure.dataset.state).toBe('live');
    // The poster is the opening view: no preview has to cover it.
    expect(engine.options[0]).toEqual({ interactive: true, previewFirst: false });
    const handle = engine.handles[0];
    const hole = () => (JSON.parse(handle.updates.at(-1)!) as Sent).entities[0];
    const slide = (name: string, value: string) =>
      act(async () => fireEvent.change(screen.getByRole('slider', { name }), { target: { value } }));
    expect(images()).toEqual(['demo/telescope-m87.png', 'eht/m87.png']);

    await slide('Blur (µas)', '7');
    expect(hole().disk.telescope.beam_fwhm_uas).toBe(7);
    await slide('Viewing angle', '60');
    await slide('Spin a/M', '0.3');
    expect(hole().spin).toBe(0.3);
    expect(handle.updates).toHaveLength(3);

    // The other hole opens at its own angle and spin, and keeps the blur.
    await act(async () => fireEvent.click(screen.getByRole('radio', { name: 'Sagittarius A*' })));
    expect(handle.updates).toHaveLength(4);
    expect(hole().disk.telescope).toMatchObject({ gravitational_radius_uas: 5.125, beam_fwhm_uas: 7 });
    expect(hole().spin).toBe(0.8);
    expect(images()[1]).toBe('eht/sgr-a.png');

    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Perfect telescope' })));
    expect(hole().disk.telescope.beam_fwhm_uas).toBe(0);
    // Pressed again it is the same scene: no new revision.
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Perfect telescope' })));
    expect(handle.updates).toHaveLength(5);

    // The measured ring lies over both pictures, at one size.
    await act(async () => fireEvent.click(screen.getByRole('checkbox', { name: /measured ring \(51.8 ± 2.3 µas\)/ })));
    const radii = [...figure.querySelectorAll('circle')].map((c) => c.getAttribute('r'));
    expect(radii).toEqual(['25.9', '25.9']);
  });

  // Value: protects=a reader without WebGPU can still compare both holes, blurred and sharp, and the credit the images' licence asks for is always there; fails_when=the buttons need the renderer, the caption describes the live settings instead of the still, or the credit goes; why_new=the figure is new; seam=none; no_claim=the stills themselves (demo_files.rs)
  it('switches between the stills without WebGPU, beside the credited image', async () => {
    const { figure, images } = await show(new FakeEngine(false));
    expect(figure.dataset.state).toBe('unsupported');
    expect(screen.queryAllByRole('slider')).toHaveLength(0);
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Perfect telescope' })));
    expect(images()).toEqual(['demo/telescope-m87-sharp.png', 'eht/m87.png']);
    await act(async () => fireEvent.click(screen.getByRole('radio', { name: 'Sagittarius A*' })));
    expect(images()).toEqual(['demo/telescope-sgr-a-sharp.png', 'eht/sgr-a.png']);
    expect(figure.textContent).toContain('Sagittarius A*, unblurred (perfect telescope), viewed 10° from its spin axis');
    expect(screen.getByRole('link', { name: 'EHT Collaboration' }).getAttribute('href')).toBe(
      'https://www.eso.org/public/images/eso2208-eht-mwa/',
    );
    expect(screen.getByRole('link', { name: 'CC BY 4.0' }).getAttribute('href')).toBe(
      'https://creativecommons.org/licenses/by/4.0/',
    );
  });
});
