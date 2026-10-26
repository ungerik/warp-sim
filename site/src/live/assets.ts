// The height assets of a scene with a desert environment (Showcase Demo 6,
// docs/designs/s4-demo.md, decision R3): 16-bit PNGs named by the BLAKE3
// hash of their bytes in an `assets/` folder beside the scene file. The page
// fetches them; the renderer decodes them and checks every hash, so a stale
// file is a scene error there. A file the server does not have, or answers
// with its web page (vite's fallback for a missing file is index.html), is
// "terrain missing" here: the figure keeps its poster and says so.

import { SceneError } from './engine';

/** The asset hashes a scene file names: its environment's terrain grids. */
export function assetNames(scene: unknown): string[] {
  const entities = (scene as { entities?: unknown })?.entities;
  if (!Array.isArray(entities)) return [];
  const names: string[] = [];
  for (const entity of entities) {
    const e = entity as { kind?: unknown; terrain?: unknown };
    if (e?.kind !== 'environment' || !Array.isArray(e.terrain)) continue;
    for (const grid of e.terrain) {
      const asset = (grid as { asset?: unknown })?.asset;
      if (typeof asset === 'string' && /^[0-9a-f]{64}$/.test(asset)) names.push(asset);
    }
  }
  return names;
}

/** The URL of asset `name` for the scene file at `sceneUrl`. */
export function assetUrl(sceneUrl: string, name: string): string {
  const base = sceneUrl.slice(0, sceneUrl.lastIndexOf('/') + 1);
  return `${base}assets/${name}.png`;
}

/** Assets fetched on this page, by URL: a figure's later starts reuse them. */
const fetched = new Map<string, Promise<Uint8Array>>();

async function fetchAsset(url: string, name: string, fresh: boolean): Promise<Uint8Array> {
  const missing = (why: string) => new SceneError(`terrain missing: assets/${name.slice(0, 8)}… ${why}`);
  const r = await fetch(url, fresh ? { cache: 'no-cache' } : undefined).catch((err: unknown) => {
    throw missing(err instanceof Error ? err.message : String(err));
  });
  if (!r.ok) throw missing(`(HTTP ${r.status})`);
  const type = r.headers.get('content-type') ?? '';
  if (!type.includes('image/png')) throw missing(`(the server sent ${type || 'no type'}, not a PNG)`);
  const bytes = await r.arrayBuffer().catch((err: unknown) => {
    throw missing(err instanceof Error ? err.message : String(err));
  });
  return new Uint8Array(bytes);
}

/**
 * The height assets the scene file `sceneJson` at `sceneUrl` names, fetched
 * once per page; a failed fetch is tried again on the next call. `fresh`
 * (a Retry after the renderer refused them) fetches them again, past the
 * page's and the browser's caches.
 */
export async function fetchAssets(
  sceneUrl: string,
  sceneJson: string,
  fresh = false,
): Promise<Map<string, Uint8Array>> {
  let scene: unknown;
  try {
    scene = JSON.parse(sceneJson);
  } catch {
    return new Map();
  }
  const names = assetNames(scene);
  const entries = await Promise.all(
    names.map(async (name) => {
      const url = assetUrl(sceneUrl, name);
      if (fresh) fetched.delete(url);
      let pending = fetched.get(url);
      if (!pending) {
        const fetching = fetchAsset(url, name, fresh);
        pending = fetching;
        fetched.set(url, fetching);
        // A failure forgets the fetch, unless a fresh one replaced it since.
        fetching.catch(() => {
          if (fetched.get(url) === fetching) fetched.delete(url);
        });
      }
      return [name, await pending] as const;
    }),
  );
  return new Map(entries);
}
