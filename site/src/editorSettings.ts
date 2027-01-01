import { EDITOR_PRESETS, type EditorEntity, type EditorPreset, type EditorScene } from './editorPresets';
import { type Fields, readFields, writeFields } from './settings';

export function newEntity(kind: EditorEntity['kind'], id: string): EditorEntity {
  let next: EditorEntity;
  if (kind === 'black_hole') {
    next = { kind: 'black_hole', id, mass: 1.0, spin: 0.5, position: [0, 0, 0] };
  } else if (kind === 'shift_lobe') {
    next = {
      kind: 'shift_lobe',
      id,
      centre: [0, 0, 0],
      radius: 6,
      wall: 2,
      strength: 0.4,
      aim: [0, 0, 1],
      shape: 'sphere',
    };
  } else if (kind === 'lapse_lobe') {
    next = {
      kind: 'lapse_lobe',
      id,
      centre: [0, 0, 0],
      radius: 6,
      wall: 2,
      clock_rate: 0.7,
      shape: 'sphere',
    };
  } else {
    next = {
      kind: 'test_particle_set',
      id,
      medium: 'air',
      origin: [0, -12, 0],
      span: [6, 0, 0],
      velocity: [0, 0.35, 0],
      count: 9,
      duration: 50,
    };
  }
  return next;
}

// Rebuild added objects from the same templates as the Add buttons. A URL can
// change the exposed dials, never the scene schema or renderer workload limits.
function template(scene: EditorScene, id: string) {
  const existing = scene.entities.find((e) => e.id === id);
  if (existing) return existing;
  const match = /^(black_hole|shift_lobe|lapse_lobe|test_particle_set)-\d+$/.exec(id);
  return match ? newEntity(match[1] as EditorEntity['kind'], id) : undefined;
}

function dials(e: EditorEntity): Fields {
  switch (e.kind) {
    case 'black_hole': return { mass: e.mass, spin: e.spin };
    case 'shift_lobe': return { strength: e.strength, radius: e.radius, wall: e.wall, x: e.centre[0] };
    case 'lapse_lobe': return { clockRate: e.clock_rate, radius: e.radius, wall: e.wall };
    case 'test_particle_set': return { vy: e.velocity[1], count: e.count, duration: e.duration };
  }
}

function camera({ camera, sky }: EditorScene) {
  return { distance: -camera.position[1], time: camera.time, fovDeg: camera.vertical_fov_deg, sky: sky.pattern };
}

const within = (value: string | number | boolean, min: number, max: number) =>
  Math.max(min, Math.min(Number(value), max));

export function readScene(query: URLSearchParams | null, base: EditorScene) {
  const scene = structuredClone(base);
  if (!query) return scene;
  const fields = readFields(query, '', camera(base), { sky: ['numbered_grid', 'stars'] });
  scene.camera.position[1] = -within(fields.distance, 8, 60);
  scene.camera.time = within(fields.time, 0, 40);
  scene.camera.vertical_fov_deg = within(fields.fovDeg, 25, 90);
  scene.sky.pattern = fields.sky;

  const roster = query.get('entities');
  if (roster !== null) {
    const ids = roster ? roster.split(',') : [];
    const items = ids.map((id) => template(base, id));
    const holes = items.filter((e) => e?.kind === 'black_hole').length;
    const lobes = items.some((e) => e?.kind === 'shift_lobe' || e?.kind === 'lapse_lobe');
    if (holes <= 1 && !(holes && lobes) && new Set(ids).size === ids.length && items.every((e) => e !== undefined)) {
      scene.entities = structuredClone(items);
    }
  }
  for (const e of scene.entities) {
    const v = readFields(query, e.id + '.', dials(e));
    if (e.kind === 'black_hole') {
      e.mass = within(v.mass, 0.5, 3);
      e.spin = within(v.spin, -0.99, 0.99);
    } else if (e.kind === 'test_particle_set') {
      e.velocity[1] = within(v.vy, 0.05, 0.85);
      e.count = Math.round(within(v.count, 3, 19));
      e.duration = within(v.duration, 10, 100);
    } else {
      e.radius = within(v.radius, 2, 12);
      e.wall = within(v.wall, 0.5, 4);
      if (e.kind === 'shift_lobe') {
        e.strength = within(v.strength, 0, 1.5);
        e.centre[0] = within(v.x, -8, 8);
      } else e.clock_rate = within(v.clockRate, 0.1, 2);
    }
  }
  return scene;
}

const rosterOf = (scene: EditorScene) => scene.entities.map((e) => e.id).join(',');

export function writeScene(params: URLSearchParams, preset: EditorPreset, scene: EditorScene) {
  // Clear dials of removed objects and of the previous preset.
  const previous = EDITOR_PRESETS.find((p) => p.id === params.get('preset')) ?? EDITOR_PRESETS[0];
  const previousIds = params.get('entities') ?? rosterOf(previous.scene);
  for (const id of previousIds.split(',')) {
    const entity = template(previous.scene, id);
    if (entity) for (const key of Object.keys(dials(entity))) params.delete(id + '.' + key);
  }
  writeFields(params, '',
    { preset: 'kerr', entities: rosterOf(preset.scene), ...camera(preset.scene) },
    { preset: preset.id, entities: rosterOf(scene), ...camera(scene) },
  );
  for (const e of scene.entities) {
    writeFields(params, e.id + '.', dials(template(preset.scene, e.id)!), dials(e));
  }
}
