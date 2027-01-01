import { type Choices, type Fields, readFields } from '../settings';
import type { SceneFile, View } from './view';

export interface ViewSettings<V> {
  prefix?: string;
  choices?: Choices;
  fields: (view: V) => Fields;
  restore?: (view: V, fields: Fields) => V;
  clamp: (view: V, file: SceneFile) => V;
}

// Keep the public camera fields explicit. Some models also hold private
// picture assets, transient pointer samples or constants from the scene file.
export function cameraFields({ distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg }: View) {
  return { distance, azimuthDeg, elevationDeg, yawDeg, pitchDeg, fovDeg };
}

export function sharedView<V extends object>(
  settings: ViewSettings<V>, query: URLSearchParams, opening: V, file: SceneFile,
): V {
  const defaults = settings.fields(opening);
  const fields = readFields(query, settings.prefix ?? '', defaults, settings.choices);
  if (Object.keys(defaults).every((key) => fields[key] === defaults[key])) return opening;
  const view = settings.restore ? settings.restore(opening, fields) : { ...opening, ...fields };
  // Freeze the shared instant even on a device that normally autoplays.
  if ('playing' in view) view.playing = false;
  return settings.clamp(view, file);
}
