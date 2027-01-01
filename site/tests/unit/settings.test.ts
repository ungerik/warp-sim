import { readFileSync } from 'node:fs';

import { describe, expect, it } from 'vitest';

import { ground } from '../../src/components/ground';
import { holeToWormhole } from '../../src/components/hole-to-wormhole';
import { interstellar } from '../../src/components/InterstellarView';
import { lattice } from '../../src/components/lattice';
import { photoBlackHole } from '../../src/components/photo-sky';
import { twoBlackHoles } from '../../src/components/two-black-holes';
import { voyage } from '../../src/components/voyage';
import { wave } from '../../src/components/wave';
import { wormhole } from '../../src/components/wormhole';
import { EDITOR_PRESETS } from '../../src/editorPresets';
import { newEntity, readScene, writeScene } from '../../src/editorSettings';
import { type CameraModel, NO_WORLD } from '../../src/live/camera';
import { LAZAR_PRESETS } from '../../src/live/ground';
import type { SceneFile } from '../../src/live/view';
import { setViewpoint } from '../../src/live/voyage';
import { sharedView, writeView } from '../../src/live/viewSettings';
import { writeFields } from '../../src/settings';

const demo = (name: string): SceneFile => JSON.parse(readFileSync('public/demo/' + name + '.json', 'utf8'));

function checkModel<V extends { fovDeg: number }>(name: string, model: CameraModel<V>) {
  it(name + ' reopens the scene rendered by each preset', () => {
    const file = demo(name);
    const opening = model.viewOf(file);
    const settings = model.settings!;
    const params = new URLSearchParams('source=demo');
    expect(sharedView(settings, params, opening, file)).toBe(opening);
    const scene = (v: V) => JSON.parse(model.sceneFor(file, v, 320, 180, NO_WORLD));
    for (const preset of model.presets(opening, opening)) {
      const view = preset.apply(opening, file);
      writeFields(params, settings.prefix ?? '', settings.fields(opening), settings.fields(view));
      const restored = sharedView(settings, params, opening, file);
      expect(scene(restored), preset.name).toEqual(scene(view));
    }
    writeFields(params, settings.prefix ?? '', settings.fields(opening), settings.fields(opening));
    expect(params.toString()).toBe('source=demo');
  });
}

describe('shared views', () => {
  checkModel('black-hole', photoBlackHole);
  checkModel('interstellar', interstellar);
  checkModel('s4/papoose', ground);
  checkModel('wormhole', wormhole);
  checkModel('voyage', voyage);
  checkModel('two-black-holes', twoBlackHoles);
  checkModel('hole-to-wormhole', holeToWormhole);
  checkModel('lattice', lattice);
  checkModel('gravitational-wave', wave);

  it('shares each outside preset and keeps both cameras when changing sides', () => {
    const file = demo('voyage');
    const opening = voyage.viewOf(file);
    const settings = voyage.settings!;
    const defaults = settings.fields(opening);
    const params = new URLSearchParams('viewpoint=outside');
    const outside = sharedView(settings, params, opening, file);
    expect(outside).toEqual({ ...setViewpoint(opening, 'outside'), playing: false });
    const adjusted = {
      ...outside, fovDeg: 48, otherFovDeg: 92, outsideDistance: 67, outsideSpeed: 3,
      radius: 11, wall: 2, ship: false, trackLights: false, marks: false,
    };
    for (const preset of voyage.presets(opening, adjusted)) {
      const view = preset.apply(adjusted, file);
      writeFields(params, '', defaults, settings.fields({ ...view, outsideHeld: true }));
      expect(params.has('outsideHeld')).toBe(false);
      expect(params.get('fovDeg')).toBe('92');
      expect(params.get('outsideFovDeg')).toBe('48');
      const restored = sharedView(settings, params, opening, file);
      expect(restored, preset.name).toEqual(view);
      const cockpit = setViewpoint(restored, 'cockpit');
      writeFields(params, '', defaults, settings.fields(cockpit));
      expect(params.has('viewpoint')).toBe(false);
      expect(sharedView(settings, params, opening, file)).toEqual(cockpit);
    }
    writeFields(params, '', defaults, defaults);
    expect(params.size).toBe(0);
  });

  it('separates figures, ignores invalid values and limits the camera', () => {
    const params = new URLSearchParams('spin=0.1&disk.spin=0.5&disk.fovDeg=Infinity&disk.filmLook=nope&disk.distance=-1');
    const file = demo('interstellar');
    const opening = interstellar.viewOf(file);
    const view = sharedView(interstellar.settings!, params, opening, file);
    expect(view.spin).toBe(0.5);
    expect(view.distance).toBeGreaterThan(0);
    expect(view.fovDeg).toBe(opening.fovDeg);
    expect(view.filmLook).toBe(opening.filmLook);
  });

  it('keeps the paused moment of a flight and ignores unknown destinations', () => {
    const params = new URLSearchParams('position=1.23456789&destination=unknown&lookBack=1');
    const file = demo('wormhole');
    const opening = wormhole.viewOf(file);
    expect(sharedView(wormhole.settings!, params, opening, file)).toMatchObject({
      position: 1.23456789, playing: false, destination: opening.destination, lookBack: true,
    });
  });

  it('preserves a paused opening pose and bounds fractional flight positions', () => {
    const file = demo('wormhole');
    const opening = { ...wormhole.viewOf(file), playing: true };
    const settings = wormhole.settings!;
    const params = new URLSearchParams();
    writeView(params, settings, opening, { ...opening, playing: false });
    expect(params.toString()).toBe('paused=true');
    expect(sharedView(settings, params, opening, file).playing).toBe(false);
    writeView(params, settings, opening, opening);
    expect(params.size).toBe(0);
    params.set('position', '20.00001');
    expect(sharedView(settings, params, opening, file).position).toBe(20);
  });

  it('shares bubble arrangements, walking and time of day', () => {
    const file = demo('s4/papoose');
    const opening = ground.viewOf(file);
    const settings = ground.settings!;
    for (const { bubble } of [...LAZAR_PRESETS, { bubble: undefined }]) {
      const view = { ...opening, mode: 'walk' as const, aim: undefined, hour: 3, sun: undefined, bubble };
      const params = new URLSearchParams();
      writeFields(params, '', settings.fields(opening), settings.fields(view));
      expect(sharedView(settings, params, opening, file)).toEqual(view);
    }
  });

  it('does not expose local photo identifiers', () => {
    const view = photoBlackHole.viewOf(demo('black-hole'));
    expect(photoBlackHole.settings!.fields({ ...view, picture: { asset: 'private', projection: 'mirrored' } }))
      .toEqual(photoBlackHole.settings!.fields(view));
  });
});

describe('editor URLs', () => {
  it.each(EDITOR_PRESETS)('round trips the controls for $id', (preset) => {
    const params = new URLSearchParams();
    const scene = readScene(params, preset.scene);
    expect(scene).toEqual(preset.scene);
    writeScene(params, preset, scene);
    expect(params.toString()).toBe(preset.id === 'kerr' ? '' : 'preset=' + preset.id);
    scene.entities = [newEntity('shift_lobe', 'shift_lobe-3'), newEntity('lapse_lobe', 'lapse_lobe-4')];
    scene.camera.position[1] = -52;
    scene.camera.time = 10;
    scene.sky.pattern = 'stars';
    writeScene(params, preset, scene);
    params.set('shift_lobe-3.x', '-5');
    params.set('lapse_lobe-4.clockRate', '1.4');
    const restored = readScene(params, preset.scene);
    expect(restored.entities[0]).toMatchObject({ centre: [-5, 0, 0] });
    expect(restored.entities[1]).toMatchObject({ clock_rate: 1.4 });
    expect(restored.camera).toEqual(scene.camera);
    expect(restored.sky).toEqual(scene.sky);
    writeScene(params, EDITOR_PRESETS[0], EDITOR_PRESETS[0].scene);
    expect(params.size).toBe(0);
  });
});
