// The reader's own picture as the sky behind the black hole: from a file, a
// drop or the webcam to the pixels the renderer takes. Everything here
// happens in the page's memory:
//
//   file ──► the browser decodes it (its orientation applied) ──► at most
//   MAX_PIXELS of RGBA ──► the renderer's memory (crates/web/src/sky.rs),
//   under the BLAKE3 name of the file ──► the scene names it:
//   sky.pattern = { image: { asset: name, projection } }
//
// PRIVACY. No function in this file, and none of the photo sky's component,
// sends, stores or logs a reader's picture. The browser test
// tests/e2e/photo-sky.spec.ts watches the network and the page's storage
// while a picture is chosen and saved, another is dropped, and the webcam
// runs. The built-in pictures are the site's own files, fetched like any
// other.

import { loadWasm } from './engine';
import { type SceneFile, sceneFor, type View } from './view';

/** How a picture lies on the sky (`scene::SkyProjection`). */
export type Projection = 'panorama' | 'mirrored';

/** A picture the renderer holds, as the scene names it. */
export interface SkyPicture {
  /** Only a choice from the site's menu is shareable, even for identical files. */
  builtIn?: 'panorama' | 'photo';
  /** The file's BLAKE3 hash (of a webcam frame: its pixels'). */
  asset: string;
  projection: Projection;
}

/** Demo 1's view with a picture as its sky, or without: then the stars. */
export interface PhotoView extends View {
  picture?: SkyPicture;
}

/** The pictures the site offers itself, both rendered by this project (crates/cli/tests/sky_pictures.rs). */
export const BUILT_IN = [
  {
    id: 'panorama',
    label: 'Desert panorama',
    asset: '96e284406ed87dc3629b70eeeb0576736bdd7500ef4d64252768c306c7784562',
    projection: 'panorama',
    elevationDeg: -6,
  },
  {
    id: 'photo',
    label: 'Desert photo',
    asset: '88765f2df32c49ca5d56525b4ff6100c83052b88194f7fba6d3bd0a62f976314',
    projection: 'mirrored',
    elevationDeg: 9,
  },
] as const satisfies readonly (SkyPicture & {
  id: string;
  label: string;
  /** The camera's height that shows it best: the one of its scene file. */
  elevationDeg: number;
})[];

/**
 * `view` with `picture` as its sky, the middle of the picture straight
 * behind the hole (a picture's middle lies towards +y), so that what the
 * photo is of is what the hole bends into a ring. The distance and the field
 * of view stay the reader's.
 */
export function facing(view: PhotoView, picture: SkyPicture, elevationDeg = 0): PhotoView {
  return { ...view, gridSky: false, picture, azimuthDeg: -90, elevationDeg, yawDeg: 0, pitchDeg: 0 };
}

/** The URL of a built-in picture. */
export const builtInUrl = (asset: string) => `demo/photo-sky/assets/${asset}.jpg`;

/**
 * The most pixels a picture keeps, 16 million (5656 × 2828 as a panorama):
 * larger ones are scaled down. Each takes 4 bytes, and a third more for the
 * picture's coarser levels, in the page's memory and again on the GPU.
 */
export const MAX_PIXELS = 16_000_000;

/** The longest side a picture keeps: every WebGPU device takes textures this large. */
export const MAX_SIDE = 8192;

/** The size a `width`×`height` picture is kept at. */
export function keptSize(width: number, height: number): [number, number] {
  const scale = Math.min(1, MAX_SIDE / Math.max(width, height), Math.sqrt(MAX_PIXELS / (width * height)));
  const side = (v: number) => Math.max(1, Math.floor(v * scale));
  return scale === 1 ? [width, height] : [side(width), side(height)];
}

/**
 * How a picture of this shape most likely lies on the sky: a 360° panorama
 * is twice as wide as high (within 2 %, as some cameras crop a few rows);
 * anything else is an ordinary photo. The reader can say otherwise.
 */
export function guessProjection(width: number, height: number): Projection {
  return Math.abs(width / height - 2) <= 0.04 ? 'panorama' : 'mirrored';
}

/** A picture's pixels, decoded: `width * height * 4` bytes of sRGB RGBA. */
export interface Pixels {
  width: number;
  height: number;
  rgba: Uint8Array;
}

/** What went wrong with a picture, in words for the reader. */
export class PictureError extends Error {
  override name = 'PictureError';
}

/** The pixels of `source` drawn at `width`×`height`, mirrored left to right if asked. */
export function pixelsOf(source: CanvasImageSource, width: number, height: number, mirror = false): Pixels {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) throw new PictureError('This browser gave no canvas to read the picture with.');
  // A transparent picture lies over black: a sky is opaque.
  context.fillRect(0, 0, width, height);
  context.imageSmoothingQuality = 'high';
  if (mirror) context.setTransform(-1, 0, 0, 1, width, 0);
  context.drawImage(source, 0, 0, width, height);
  const { data } = context.getImageData(0, 0, width, height);
  // Safari keeps a canvas's memory until it is collected: let go of it now.
  canvas.width = 0;
  return { width, height, rgba: new Uint8Array(data.buffer) };
}

/** Decodes an image file with the browser's own decoder. */
export async function decodePicture(file: Blob): Promise<Pixels> {
  // createImageBitmap turns a phone's photo upright by its EXIF orientation.
  const bitmap = await createImageBitmap(file).catch(() => {
    throw new PictureError('This browser cannot read that file as a picture. JPEG and PNG always work.');
  });
  try {
    return pixelsOf(bitmap, ...keptSize(bitmap.width, bitmap.height));
  } finally {
    bitmap.close();
  }
}

/** The renderer's part: names pictures and holds their pixels. */
export interface PictureStore {
  name(bytes: Uint8Array): string;
  set(name: string, pixels: Pixels): void;
}

/** The renderer's own store (crates/web/src/sky.rs). */
export async function wasmStore(): Promise<PictureStore> {
  const wasm = await loadWasm();
  return {
    name: (bytes) => wasm.sky_picture_name(bytes),
    set: (name, { width, height, rgba }) => wasm.set_sky_picture(name, width, height, rgba),
  };
}

/** An image file read, but not yet with the renderer. */
export interface ReadPicture {
  /** Its projection is guessed from its shape. */
  picture: SkyPicture;
  /**
   * Hands it to the renderer, which keeps few pictures: only for one that is
   * shown next, or it pushes out the one that is on screen.
   */
  keep(): void;
}

/** Reads an image file. */
export async function readPicture(file: Blob, store: PictureStore): Promise<ReadPicture> {
  const pixels = await decodePicture(file);
  const asset = store.name(new Uint8Array(await file.arrayBuffer()));
  return {
    picture: { asset, projection: guessProjection(pixels.width, pixels.height) },
    keep: () => store.set(asset, pixels),
  };
}

/** The widest webcam frame handed over: a new one comes many times a second. */
const FRAME_WIDTH = 960;

/** Hands one frame of the webcam to the renderer, left and right swapped as a mirror shows it. */
export function takeFrame(video: HTMLVideoElement, store: PictureStore): SkyPicture {
  const scale = Math.min(1, FRAME_WIDTH / video.videoWidth);
  const side = (v: number) => Math.max(1, Math.round(v * scale));
  const pixels = pixelsOf(video, side(video.videoWidth), side(video.videoHeight), true);
  const asset = store.name(pixels.rgba);
  store.set(asset, pixels);
  return { asset, projection: 'mirrored' };
}

/** The scene `base` seen with `view`: its picture is the sky, unless the numbered grid is asked for. */
export function photoSceneFor(base: SceneFile, view: PhotoView, width: number, height: number): string {
  const json = sceneFor(base, view, width, height);
  if (!view.picture || view.gridSky) return json;
  const { asset, projection } = view.picture;
  const scene = JSON.parse(json) as { sky?: object };
  return JSON.stringify({ ...scene, sky: { ...scene.sky, pattern: { image: { asset, projection } } } });
}
