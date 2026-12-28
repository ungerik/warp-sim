// Saving the live picture. A WebGPU canvas can be read only in the task that
// drew it (its drawing buffer goes to the screen after that), so a picture is
// saved by drawing it once more and copying it at once. `capturing` wraps the
// engine a figure starts its view with, to keep hold of the view that can
// draw.

import type { Engine, LiveHandle } from './engine';

export interface CapturingEngine extends Engine {
  /**
   * The live picture as a PNG of the canvas's full size; undefined while no
   * view is live, while the live one is still tracing its picture, or when
   * the canvas could not be drawn just now.
   */
  capture(): Promise<Blob | undefined>;
}

export function capturing(engine: Engine): CapturingEngine {
  let live: { view: LiveHandle; canvas: HTMLCanvasElement } | undefined;
  return {
    ...engine,
    async start(canvas, sceneJson, signal, options) {
      const view = await engine.start(canvas, sceneJson, signal, options);
      const mine = { view, canvas };
      live = mine;
      const free = view.free.bind(view);
      view.free = () => {
        if (live === mine) live = undefined;
        free();
      };
      return view;
    },
    async capture() {
      if (!live?.view.done) return undefined;
      const { view, canvas } = live;
      const copy = document.createElement('canvas');
      copy.width = canvas.width;
      copy.height = canvas.height;
      const context = copy.getContext('2d');
      if (!context) return undefined;
      // No await between the two: the canvas is empty after this task.
      view.frame(performance.now());
      context.drawImage(canvas, 0, 0);
      // The canvas gave the frame no texture to draw into (the wasm `frame`
      // does not say so): the copy is empty, and the next try draws again.
      if (context.getImageData(0, 0, 1, 1).data[3] === 0) return undefined;
      const png = await new Promise<Blob | null>((done) => copy.toBlob(done, 'image/png'));
      return png ?? undefined;
    },
  };
}
