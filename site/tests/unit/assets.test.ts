// The height assets of Demo 6's scene (src/live/assets.ts): fetched once a
// page, a failed fetch tried again, a Retry after the renderer refused them
// fetched afresh, and only names that are BLAKE3 hashes asked for.

import { afterEach, describe, expect, it, vi } from 'vitest';

import { assetNames, fetchAssets } from '../../src/live/assets';

const png = (bytes: number[]) =>
  new Response(new Uint8Array(bytes), { status: 200, headers: { 'content-type': 'image/png' } });

/** A scene file naming `names` as its terrain grids' assets, under its own folder. */
const scene = (...names: string[]) =>
  JSON.stringify({ entities: [{ kind: 'environment', terrain: names.map((asset) => ({ asset })) }] });

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('the height assets', () => {
  // Value: protects=only names that are BLAKE3 hashes (64 lowercase hex digits) of an environment's grids are asked for, so a scene cannot make the page fetch an arbitrary path; fails_when=assetNames loosens its pattern or reads other entities; why_new=assets.ts had no unit test (review finding); seam=none; no_claim=the renderer's own hash check
  it('names only the hashes of the terrain grids', () => {
    const a = 'a'.repeat(64);
    const json = {
      entities: [
        { kind: 'hull', terrain: [{ asset: 'b'.repeat(64) }] },
        { kind: 'environment', terrain: [{ asset: a }, { asset: '../index' }, { asset: 'A'.repeat(64) }] },
      ],
    };
    expect(assetNames(json)).toEqual([a]);
    expect(assetNames(undefined)).toEqual([]);
  });

  // Value: protects=a failed fetch is not kept (the next start fetches it again), an asset that arrived is fetched once a page, and a Retry after the renderer refused the bytes (fresh) fetches them again past the browser's cache; fails_when=the rejected promise stays in the cache, the cache key loses the scene's folder, or fresh does not bypass the caches; why_new=review finding (an asset that failed its hash stayed cached across Retry); seam=a stubbed fetch; no_claim=a real network's failures
  it('keeps what arrived, tries a failure again, and fetches afresh on a Retry', async () => {
    const name = '1'.repeat(64);
    const fetch = vi
      .fn()
      .mockResolvedValueOnce(new Response('', { status: 404 }))
      .mockImplementation(async () => png([1, 2]));
    vi.stubGlobal('fetch', fetch);
    const json = scene(name);
    await expect(fetchAssets('demo/s4/papoose.json', json)).rejects.toThrow('terrain missing');
    const got = await fetchAssets('demo/s4/papoose.json', json);
    expect(got.get(name)).toEqual(new Uint8Array([1, 2]));
    expect(fetch).toHaveBeenCalledTimes(2);
    expect(fetch.mock.calls[1][0]).toBe(`demo/s4/assets/${name}.png`);
    // Kept for the page's later starts.
    await fetchAssets('demo/s4/papoose.json', json);
    expect(fetch).toHaveBeenCalledTimes(2);
    // A Retry after the renderer refused them: past both caches.
    await fetchAssets('demo/s4/papoose.json', json, true);
    expect(fetch).toHaveBeenCalledTimes(3);
    expect(fetch.mock.calls[2][1]).toEqual({ cache: 'no-cache' });
  });

  // Value: protects=a fetch that fails after a fresh one replaced it (a Retry while the old was still on its way) leaves the fresh one cached; fails_when=a failure forgets whatever the cache holds for its URL; why_new=review finding (a late failure evicted the fresh asset); seam=a stubbed fetch; no_claim=none beyond protects
  it('keeps a fresh fetch when an older one fails late', async () => {
    const name = '3'.repeat(64);
    let failOld: (err: unknown) => void = () => {};
    const fetch = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise<Response>((_, reject) => {
            failOld = reject;
          }),
      )
      .mockImplementation(async () => png([7]));
    vi.stubGlobal('fetch', fetch);
    const json = scene(name);
    const old = fetchAssets('demo/s4/papoose.json', json);
    await fetchAssets('demo/s4/papoose.json', json, true);
    failOld(new Error('the network went away'));
    await expect(old).rejects.toThrow('terrain missing');
    expect((await fetchAssets('demo/s4/papoose.json', json)).get(name)).toEqual(new Uint8Array([7]));
    expect(fetch).toHaveBeenCalledTimes(2);
  });

  // Value: protects=an answer that is not a PNG (vite answers a missing file with its index.html) is "terrain missing", not bytes handed to the renderer; fails_when=the content-type check is dropped; why_new=assets.ts had no unit test; seam=a stubbed fetch; no_claim=the browser's own content sniffing
  it('refuses an answer that is not a PNG', async () => {
    const name = '2'.repeat(64);
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('<!doctype html>', { status: 200, headers: { 'content-type': 'text/html' } })),
    );
    await expect(fetchAssets('demo/s4/papoose.json', scene(name))).rejects.toThrow(
      'the server sent text/html, not a PNG',
    );
  });
});
