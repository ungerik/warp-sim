// The light rays the reader clicked, over the picture (ray-view.ts): each a
// line in a colour of its own with a dot at every integration step, a ring
// where it ended and one mark where it came to the camera. Decoration for
// assistive technology: the list under the picture says how each ended.
//
// Where no camera can stand (inside a hole, or where space streams past
// faster than light, as all around the voyage's ship above 1 c) there is no
// picture: the lines are drawn alone (`bare`), with the hole or the bubble
// they bend at in outline.

import { useMemo } from 'react';

import { endingOf, frameOf, outlinesOf, type Point2, Projection, type RayLine } from '../live/ray-view';
import type { SceneFile } from '../live/view';

/** The lines' colours in turn, apart from each other and from sky, sand and night. */
const COLOURS = ['#ffd23f', '#4de1ff', '#ff6fb5', '#8cff66', '#ff9142', '#b79bff'];
export const colourOf = (index: number) => COLOURS[index % COLOURS.length];

/** The picture's height in the drawing's units: about the CSS pixels of a figure on a laptop. */
const HEIGHT = 540;

/** More dots than this in a line would hide it. */
const MOST_DOTS = 400;

export function RayLines({
  rays,
  sceneJson,
  bare,
}: {
  rays: readonly RayLine[];
  /** The scene whose camera the lines are seen with. */
  sceneJson: string;
  /** Cover the picture: it is not this camera's. */
  bare: boolean;
}) {
  const scene = useMemo(() => JSON.parse(sceneJson) as SceneFile, [sceneJson]);
  const { camera } = scene;
  const aspect = camera.width / camera.height;
  const scale = Math.hypot(...camera.look_at.map((c, i) => c - camera.position[i]));
  const view = new Projection(frameOf(camera), camera.vertical_fov_deg, aspect, scale);
  const at = ([x, y]: Point2) => `${(x * HEIGHT).toFixed(1)} ${(y * HEIGHT).toFixed(1)}`;
  const place = (p: Point2 | undefined) => p && { cx: p[0] * HEIGHT, cy: p[1] * HEIGHT };
  // Far outside the picture a dot is not worth drawing.
  const inView = (p: Point2 | undefined): p is Point2 =>
    p !== undefined && Math.abs(p[0] - aspect / 2) < aspect && Math.abs(p[1] - 0.5) < 1;
  const pathOf = (points: RayLine['points']) =>
    view
      .line(points)
      .map((part) => `M${part.map(at).join('L')}`)
      .join('');
  return (
    <svg className="warp-rays" data-bare={bare ? '' : undefined} viewBox={`0 0 ${aspect * HEIGHT} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
      {bare && <path className="warp-ray-outline" d={outlinesOf(scene).map(pathOf).join('')} />}
      {rays.map((ray, index) => {
        const colour = colourOf(index);
        const path = pathOf(ray.points);
        const dots = ray.steps.slice(1, -1).map((step) => view.point(ray.points[step]));
        const end = place(view.point(ray.points[ray.points.length - 1]));
        const start = view.point(ray.points[0]);
        return (
          <g key={index} data-ending={endingOf(ray)?.name}>
            <path className="warp-ray-halo" d={path} />
            <path d={path} stroke={colour} />
            {dots.length <= MOST_DOTS &&
              dots.filter(inView).map((dot, i) => <circle key={i} {...place(dot)} r={2.4} fill={colour} />)}
            {end && <circle className="warp-ray-end" {...end} r={6} stroke={colour} />}
            {inView(start) && (
              // Where the camera stood that saw this ray: a small eye.
              <path
                className="warp-ray-eye"
                transform={`translate(${at(start).replace(' ', ',')})`}
                d="M-10 0Q0-9 10 0Q0 9-10 0ZM-3 0a3 3 0 1 0 6 0a3 3 0 1 0-6 0"
              />
            )}
          </g>
        );
      })}
    </svg>
  );
}
