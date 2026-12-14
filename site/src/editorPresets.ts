// Typed scene model and presets for the Milestone 2 React editor shell and
// Explainer page 2 live figures. Every scene serialises directly to schema
// version 1 JSON validated by Rust/WASM `scene_revision_id`.

export type EditorEntity =
  | {
      kind: 'black_hole';
      id: string;
      mass: number;
      spin: number;
      position: [number, number, number];
    }
  | {
      kind: 'shift_lobe';
      id: string;
      centre: [number, number, number];
      radius: number;
      wall: number;
      strength: number;
      aim: [number, number, number];
      shape: 'sphere' | 'heart';
    }
  | {
      kind: 'lapse_lobe';
      id: string;
      centre: [number, number, number];
      radius: number;
      wall: number;
      clock_rate: number;
      shape: 'sphere' | 'heart';
    }
  | {
      kind: 'test_particle_set';
      id: string;
      medium: 'dust' | 'air' | 'water';
      origin: [number, number, number];
      span: [number, number, number];
      velocity: [number, number, number];
      count: number;
      duration: number;
    };

export interface EditorScene {
  schema_version: 1;
  name: string;
  entities: EditorEntity[];
  camera: {
    model: 'pinhole';
    time: number;
    position: [number, number, number];
    look_at: [number, number, number];
    up: [number, number, number];
    vertical_fov_deg: number;
    width: number;
    height: number;
  };
  sky: {
    r_sky: number;
    pattern: 'numbered_grid' | 'stars';
  };
  oracle: {
    rtol: number;
    atol: number;
    capture_delta: number;
    max_steps: number;
    null_tolerance: number;
  };
}

export interface EditorPreset {
  key: string;
  label: string;
  badge: 'validated' | 'preview';
  summary: string;
  halfExtent: number;
  scene: EditorScene;
}

const DEFAULT_ORACLE = {
  rtol: 1e-10,
  atol: 1e-10,
  capture_delta: 0.01,
  max_steps: 20000,
  null_tolerance: 1e-5,
};

export const EDITOR_PRESETS: EditorPreset[] = [
  {
    key: 'kerr',
    label: 'Spinning Black Hole (Kerr a/M = 0.9)',
    badge: 'validated',
    summary:
      'Compiled outgoing Kerr-Schild metric gated by Gralla-Lupsasca shadow, geokerr 1e-6, and SymPy 1e-10.',
    halfExtent: 12,
    scene: {
      schema_version: 1,
      name: 'kerr-a09-editor',
      entities: [
        { kind: 'black_hole', id: 'kerr-bh', mass: 1.0, spin: 0.9, position: [0, 0, 0] },
        {
          kind: 'test_particle_set',
          id: 'orbit-rake',
          medium: 'dust',
          origin: [0, -12, 0],
          span: [9, 0, 0],
          velocity: [0, 0.35, 0],
          count: 9,
          duration: 50,
        },
      ],
      camera: {
        model: 'pinhole',
        time: 0,
        position: [0, -24, 0],
        look_at: [0, 0, 0],
        up: [0, 0, 1],
        vertical_fov_deg: 45,
        width: 240,
        height: 144,
      },
      sky: { r_sky: 1000, pattern: 'numbered_grid' },
      oracle: DEFAULT_ORACLE,
    },
  },
  {
    key: 'schwarzschild',
    label: 'Schwarzschild Black Hole (a = 0)',
    badge: 'validated',
    summary: 'Non-rotating compiled Kerr-Schild black hole with circular-orbit test particles.',
    halfExtent: 12,
    scene: {
      schema_version: 1,
      name: 'schwarzschild-editor',
      entities: [
        { kind: 'black_hole', id: 'bh', mass: 1.0, spin: 0.0, position: [0, 0, 0] },
        {
          kind: 'test_particle_set',
          id: 'dust-rake',
          medium: 'dust',
          origin: [0, -12, 0],
          span: [8, 0, 0],
          velocity: [0, 0.3, 0],
          count: 9,
          duration: 50,
        },
      ],
      camera: {
        model: 'pinhole',
        time: 0,
        position: [0, -30, 0],
        look_at: [0, 0, 0],
        up: [0, 0, 1],
        vertical_fov_deg: 50,
        width: 240,
        height: 144,
      },
      sky: { r_sky: 1000, pattern: 'numbered_grid' },
      oracle: DEFAULT_ORACLE,
    },
  },
  {
    key: 'shift-lobe',
    label: 'First Shift-Vector Lobe (Direct)',
    badge: 'preview',
    summary: 'Pure shift-vector lobe (unit lapse, β = 0.5c along +z) with air test-particle rake.',
    halfExtent: 16,
    scene: {
      schema_version: 1,
      name: 'first-shift-lobe',
      entities: [
        {
          kind: 'shift_lobe',
          id: 'shift-1',
          centre: [0, 0, 0],
          radius: 6,
          wall: 2,
          strength: 0.5,
          aim: [0, 0, 1],
          shape: 'sphere',
        },
        {
          kind: 'test_particle_set',
          id: 'air-rake',
          medium: 'air',
          origin: [0, -14, 0],
          span: [7, 0, 0],
          velocity: [0, 0.35, 0],
          count: 9,
          duration: 55,
        },
      ],
      camera: {
        model: 'pinhole',
        time: 0,
        position: [0, -28, 0],
        look_at: [0, 0, 0],
        up: [0, 0, 1],
        vertical_fov_deg: 55,
        width: 240,
        height: 144,
      },
      sky: { r_sky: 1000, pattern: 'numbered_grid' },
      oracle: DEFAULT_ORACLE,
    },
  },
  {
    key: 'composed-lobes',
    label: 'Composed Shift + Lapse Lobes',
    badge: 'preview',
    summary:
      'Additive ADM composition of a shift-vector lobe and a slow-clock lapse lobe (α₀ = 0.65).',
    halfExtent: 16,
    scene: {
      schema_version: 1,
      name: 'composed-shift-lapse',
      entities: [
        {
          kind: 'shift_lobe',
          id: 'shift-core',
          centre: [0, 0, 0],
          radius: 6,
          wall: 2,
          strength: 0.45,
          aim: [0, 0, 1],
          shape: 'sphere',
        },
        {
          kind: 'lapse_lobe',
          id: 'lapse-core',
          centre: [0, 0, 0],
          radius: 6,
          wall: 2,
          clock_rate: 0.65,
          shape: 'sphere',
        },
        {
          kind: 'test_particle_set',
          id: 'air-parcels',
          medium: 'air',
          origin: [0, -14, 0],
          span: [7, 0, 0],
          velocity: [0, 0.35, 0],
          count: 9,
          duration: 55,
        },
      ],
      camera: {
        model: 'pinhole',
        time: 0,
        position: [0, -28, 0],
        look_at: [0, 0, 0],
        up: [0, 0, 1],
        vertical_fov_deg: 55,
        width: 240,
        height: 144,
      },
      sky: { r_sky: 1000, pattern: 'numbered_grid' },
      oracle: DEFAULT_ORACLE,
    },
  },
  {
    key: 'minkowski',
    label: 'Flat Minkowski Spacetime',
    badge: 'validated',
    summary: 'Zero curvature reference: zero WEC violations, 100% flat-cell skip, exact clocks.',
    halfExtent: 12,
    scene: {
      schema_version: 1,
      name: 'minkowski-editor',
      entities: [
        {
          kind: 'test_particle_set',
          id: 'inertial',
          medium: 'dust',
          origin: [0, -10, 0],
          span: [6, 0, 0],
          velocity: [0, 0.5, 0],
          count: 7,
          duration: 35,
        },
      ],
      camera: {
        model: 'pinhole',
        time: 0,
        position: [0, -20, 0],
        look_at: [0, 0, 0],
        up: [0, 0, 1],
        vertical_fov_deg: 55,
        width: 240,
        height: 144,
      },
      sky: { r_sky: 1000, pattern: 'numbered_grid' },
      oracle: DEFAULT_ORACLE,
    },
  },
];

/** Serialises an EditorScene cleanly to schema-v1 JSON (omitting default fields). */
export function serializeEditorScene(scene: EditorScene): string {
  const entities = scene.entities.map((e) => {
    if (e.kind === 'shift_lobe') {
      const { shape, ...rest } = e;
      return shape === 'sphere' ? rest : e;
    }
    if (e.kind === 'lapse_lobe') {
      const { shape, ...rest } = e;
      return shape === 'sphere' ? rest : e;
    }
    if (e.kind === 'test_particle_set') {
      const { medium, ...rest } = e;
      return medium === 'dust' ? rest : e;
    }
    return e;
  });
  return JSON.stringify({ ...scene, entities });
}
