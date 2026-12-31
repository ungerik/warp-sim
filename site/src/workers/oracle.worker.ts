// Web Worker hosting one instance of the f64 WASM oracle, Diff column,
// curvature slices, Mode A cost diagnostics, coarse bounds slices,
// geodesic/particle tracers, the renderer's rays step by step, an octree
// over a scene's curvature, and one-shot procedural Arizona terrain builds
// for Showcase Demo 6 (`site/src/live/terrain.ts`).

import init, {
  build_arizona_terrain,
  oracle_render_diff_tile,
  oracle_render_tile,
  scene_bounds_slice_json,
  scene_cost_diagnostics_json,
  scene_curvature_slice_json,
  scene_geodesics_json,
  scene_ray_overview_json,
  scene_space_tree_json,
} from '../wasm/warp_sim';

export type WorkerRequest =
  | {
      id: number;
      kind: 'oracle_tile';
      sceneJson: string;
      x: number;
      y: number;
      width: number;
      height: number;
    }
  | {
      id: number;
      kind: 'diff_tile';
      sceneJson: string;
      x: number;
      y: number;
      width: number;
      height: number;
      compareRtol: number;
    }
  | {
      id: number;
      kind: 'curvature_slice';
      sceneJson: string;
      field: string;
      plane: string;
      offset: number;
      halfExtent: number;
      size: number;
    }
  | {
      id: number;
      kind: 'cost_diagnostics';
      sceneJson: string;
      halfExtent: number;
      gridN: number;
    }
  | {
      id: number;
      kind: 'bounds_slice';
      sceneJson: string;
      plane: string;
      offset: number;
      halfExtent: number;
      nPerAxis: number;
    }
  | {
      id: number;
      kind: 'geodesics';
      sceneJson: string;
      maxImpact: number;
      rayCount: number;
      zPlane: number;
    }
  | {
      id: number;
      kind: 'ray_overview';
      sceneJson: string;
      columns: number;
      rows: number;
      pathEvery: number;
    }
  | {
      id: number;
      kind: 'space_tree';
      sceneJson: string;
    }
  | {
      id: number;
      kind: 'arizona_terrain';
      seed: number;
    };

export type WorkerResponse =
  | {
      id: number;
      ok: true;
      kind: 'oracle_tile';
      diagnosticsJson: string;
      rgba: Uint8Array;
      classes: Uint8Array;
      frequencyRatios: Float32Array;
    }
  | {
      id: number;
      ok: true;
      kind: 'diff_tile';
      diagnosticsJson: string;
      heatmapRgba: Uint8Array;
    }
  | {
      id: number;
      ok: true;
      kind: 'arizona_terrain';
      data: Float32Array;
      steepness: Float64Array;
    }
  | {
      id: number;
      ok: true;
      kind: 'json';
      json: string;
    }
  | {
      id: number;
      ok: false;
      error: string;
    };

let wasmReady: Promise<unknown> | null = null;
function ensureWasm(): Promise<unknown> {
  if (!wasmReady) {
    wasmReady = init().catch((err) => {
      wasmReady = null;
      throw err;
    });
  }
  return wasmReady;
}

const workerSelf = globalThis as unknown as {
  onmessage: ((ev: MessageEvent<WorkerRequest>) => void) | null;
  postMessage: (msg: WorkerResponse, transfer?: Transferable[]) => void;
  close?: () => void;
};

workerSelf.onmessage = async (ev: MessageEvent<WorkerRequest>) => {
  const req = ev.data;
  try {
    await ensureWasm();
    switch (req.kind) {
      case 'oracle_tile': {
        const res = oracle_render_tile(req.sceneJson, req.x, req.y, req.width, req.height);
        const diagnosticsJson = res.diagnostics_json();
        const rgba = res.rgba();
        const classes = res.classes();
        const frequencyRatios = res.frequency_ratios();
        res.free();
        workerSelf.postMessage(
          {
            id: req.id,
            ok: true,
            kind: 'oracle_tile',
            diagnosticsJson,
            rgba,
            classes,
            frequencyRatios,
          },
          [rgba.buffer, classes.buffer, frequencyRatios.buffer],
        );
        return;
      }
      case 'diff_tile': {
        const res = oracle_render_diff_tile(
          req.sceneJson,
          req.x,
          req.y,
          req.width,
          req.height,
          req.compareRtol,
        );
        const diagnosticsJson = res.diagnostics_json();
        const heatmapRgba = res.heatmap_rgba();
        res.free();
        workerSelf.postMessage(
          {
            id: req.id,
            ok: true,
            kind: 'diff_tile',
            diagnosticsJson,
            heatmapRgba,
          },
          [heatmapRgba.buffer],
        );
        return;
      }
      case 'curvature_slice': {
        const json = scene_curvature_slice_json(
          req.sceneJson,
          req.field,
          req.plane,
          req.offset,
          req.halfExtent,
          req.size,
        );
        workerSelf.postMessage({ id: req.id, ok: true, kind: 'json', json });
        return;
      }
      case 'cost_diagnostics': {
        const json = scene_cost_diagnostics_json(req.sceneJson, req.halfExtent, req.gridN);
        workerSelf.postMessage({ id: req.id, ok: true, kind: 'json', json });
        return;
      }
      case 'bounds_slice': {
        const json = scene_bounds_slice_json(
          req.sceneJson,
          req.plane,
          req.offset,
          req.halfExtent,
          req.nPerAxis,
        );
        workerSelf.postMessage({ id: req.id, ok: true, kind: 'json', json });
        return;
      }
      case 'geodesics': {
        const json = scene_geodesics_json(
          req.sceneJson,
          req.maxImpact,
          req.rayCount,
          req.zPlane,
        );
        workerSelf.postMessage({ id: req.id, ok: true, kind: 'json', json });
        return;
      }
      case 'ray_overview': {
        const json = scene_ray_overview_json(req.sceneJson, req.columns, req.rows, req.pathEvery);
        workerSelf.postMessage({ id: req.id, ok: true, kind: 'json', json });
        return;
      }
      case 'space_tree': {
        const json = scene_space_tree_json(req.sceneJson);
        workerSelf.postMessage({ id: req.id, ok: true, kind: 'json', json });
        return;
      }
      case 'arizona_terrain': {
        const res = build_arizona_terrain(req.seed);
        const data = res.data();
        const steepness = res.steepness();
        res.free();
        workerSelf.postMessage(
          { id: req.id, ok: true, kind: 'arizona_terrain', data, steepness },
          [data.buffer, steepness.buffer],
        );
        return;
      }
    }
  } catch (err) {
    // A WebAssembly.RuntimeError (trap/OOM) can leave WASM linear memory in an
    // inconsistent state; notify the pool via an unhandled error so the slot is
    // terminated and respawned cleanly.
    if (typeof WebAssembly !== 'undefined' && err instanceof WebAssembly.RuntimeError) {
      wasmReady = null;
      queueMicrotask(() => {
        throw err;
      });
      return;
    }
    const message = err instanceof Error ? err.message : String(err);
    workerSelf.postMessage({ id: req.id, ok: false, error: message });
  }
};
