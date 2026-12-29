// "How a picture is traced": what the renderer does for every pixel, shown
// on its own rays. The figures are drawn from what crates/web's step
// recorder (ray_steps.rs) and terrain march (ground_cut.rs) return; the
// GPU tests hold the recorder's counts against the GPU's.

import { StrictMode, useCallback, useEffect, useMemo, useState } from 'react';

import { GroundSearch } from './components/raytracing/GroundSearch';
import { Herd } from './components/raytracing/Herd';
import { Octree } from './components/raytracing/Octree';
import { OneRay, type ToleranceId, TOLERANCES } from './components/raytracing/OneRay';
import { type Pixel, RayTheatre } from './components/raytracing/RayTheatre';
import { Choice } from './components/raytracing/stage';
import { SiteFooter } from './components/SiteFooter';
import { SiteNav } from './components/SiteNav';
import { useBrowserValue } from './hydration';
import {
  COLUMNS,
  type GroundCut,
  type GroundMarch,
  PATH_EVERY,
  pixelNdc,
  RAY_SCENES,
  type RaySceneId,
  type RaySteps,
  ROWS,
} from './live/rays';
import { mount } from './mount';
import './page.css';
import './raytracing.css';
import { useWasmModule } from './workers/hooks';
import { getSharedOraclePool } from './workers/pool';

const jsonOf = (id: RaySceneId) => RAY_SCENES.find((s) => s.id === id)!.json;

/** What the workers compute of a scene, once per page. */
const once = <T,>(compute: (json: string) => Promise<T>) => {
  const kept = new Map<RaySceneId, Promise<T>>();
  return (id: RaySceneId): Promise<T> => {
    let result = kept.get(id);
    if (!result) {
      result = compute(jsonOf(id));
      // A failure is not kept: choosing the scene again tries again.
      result.catch(() => kept.delete(id));
      kept.set(id, result);
    }
    return result;
  };
};

const overviewOf = once((json) => getSharedOraclePool().traceOverview(json, COLUMNS, ROWS, PATH_EVERY));
const treeOf = once((json) => getSharedOraclePool().buildSpaceTree(json));

const messageOf = (err: unknown) => (err instanceof Error ? err.message : String(err));

interface Computed<T> {
  value: T | null;
  /** Why there is none. */
  error: string | null;
}

/** A scene's result of one of the two above, once it is there. */
function useComputed<T>(of: (id: RaySceneId) => Promise<T>, id: RaySceneId): Computed<T> {
  const [state, setState] = useState<Computed<T> & { id: RaySceneId }>({ id, value: null, error: null });
  useEffect(() => {
    if (typeof Worker === 'undefined') return;
    let gone = false;
    of(id).then(
      (value) => !gone && setState({ id, value, error: null }),
      (err: unknown) => !gone && setState({ id, value: null, error: messageOf(err) }),
    );
    return () => {
      gone = true;
    };
  }, [of, id]);
  return state.id === id ? state : { value: null, error: null };
}

type Wasm = NonNullable<ReturnType<typeof useWasmModule>>;

function trace(wasm: Wasm | null, id: RaySceneId, x: number, y: number, tolerance?: number): RaySteps | null {
  return wasm ? (JSON.parse(wasm.scene_ray_steps_json(jsonOf(id), x, y, tolerance)) as RaySteps) : null;
}

function Failed({ error }: { error: string | null }) {
  return error ? (
    <p className="page-note" role="alert">
      This figure could not be computed in this browser: {error}
    </p>
  ) : null;
}

function Page() {
  const [wasmError, setWasmError] = useState<string | null>(null);
  const wasm = useWasmModule((err) => setWasmError(messageOf(err)));
  // The prerendered controls take input only once React has the page.
  const live = useBrowserValue(() => true, false);

  const [scene, setScene] = useState<RaySceneId>('black-hole');
  const [pixel, setPixel] = useState<Pixel>({ column: 43, row: 17 });
  const theatre = useComputed(overviewOf, scene);
  const pixelRay = useMemo(() => trace(wasm, scene, ...pixelNdc(pixel.column, pixel.row)), [wasm, scene, pixel]);

  const [rayScene, setRayScene] = useState<RaySceneId>('black-hole');
  const [aim, setAim] = useState(0.31);
  const [tolerance, setTolerance] = useState<ToleranceId>('own');
  const single = useComputed(overviewOf, rayScene);
  const oneRay = useMemo(
    () => trace(wasm, rayScene, aim, 0, TOLERANCES.find((t) => t.id === tolerance)!.value),
    [wasm, rayScene, aim, tolerance],
  );

  const [treeScene, setTreeScene] = useState<RaySceneId>('black-hole');
  const [treeAim, setTreeAim] = useState(0.31);
  const tree = useComputed(treeOf, treeScene);
  const treeView = useComputed(overviewOf, treeScene);
  const treeRay = useMemo(() => trace(wasm, treeScene, treeAim, 0), [wasm, treeScene, treeAim]);

  const cut = useMemo(() => (wasm ? (JSON.parse(wasm.ground_cut_json()) as GroundCut) : null), [wasm]);
  const march = useCallback(
    (height: number, slope: number) =>
      JSON.parse(wasm!.ground_march_json(0, cut!.heights[0] + height, slope)) as GroundMarch,
    [wasm, cut],
  );

  const [herdScene, setHerdScene] = useState<RaySceneId>('bubble');
  const herd = useComputed(overviewOf, herdScene);

  return (
    <main className="rays-page">
      <SiteNav current="raytracing" />
      <h1>How a picture is traced</h1>
      <p>
        A camera collects light. The renderer runs that backwards: from the camera it sends one ray
        through every pixel and follows it through curved spacetime until it falls into a black hole,
        meets a surface or reaches the sky. What it finds there is the pixel&rsquo;s colour. In
        general no formula gives the whole path at once, so the ray is cut into steps, and most of the engine&rsquo;s work
        goes into making those steps <strong>as few and as long as the picture allows</strong>.
      </p>
      <p>
        Below, the camera on the left looks at a black hole. Every ray takes its next step at the same
        moment. Bright pieces are short steps: watch them crowd together where spacetime bends most.
      </p>

      <figure className="rays-figure ui">
        <div className="rays-scenes">
          <Choice label="Scene" lead value={scene} options={RAY_SCENES} disabled={!live} onChange={setScene} />
        </div>
        <Failed error={theatre.error ?? wasmError} />
        {/* A new scene starts its own clock. */}
        <RayTheatre key={scene} scene={scene} overview={theatre.value} pixel={pixel} ray={pixelRay} onPixel={setPixel} />
        <figcaption>
          The rays of a {COLUMNS} &times; {ROWS} pixel picture; every {PATH_EVERY}th one each way is drawn.
          Drag the scene to look from another side, and click a pixel in the small picture to follow its
          ray in white. Lengths are in units of the black hole&rsquo;s mass, M: its horizon has a radius of
          2&nbsp;M. The rays go on to a sky 10,000&nbsp;M away, painted with a coloured grid. In flat space
          a ray is one straight step, and the picture is done at once.
        </figcaption>
      </figure>

      <h2>One ray: try a step, measure the error, keep it or shorten it</h2>
      <p>
        Light in curved spacetime follows a <em>geodesic</em>, the straightest path there is. Its equation
        says how the ray&rsquo;s direction changes <em>here</em>, not where it will end up. So the renderer
        attempts a step: it evaluates that equation at <strong>six points</strong> along the way, the
        yellow probes in the next figure, and combines them into two estimates of where the step ends, one more accurate than the other. How far
        the two disagree is the step&rsquo;s error (the Dormand&ndash;Prince method,{' '}
        <a href="https://doi.org/10.1016/0771-050X(80)90013-3">doi:10.1016/0771-050X(80)90013-3</a>).
      </p>
      <ul>
        <li>
          <strong>Error small enough:</strong> the step is kept, and the next one may be up to ten times
          longer.
        </li>
        <li>
          <strong>Error too large:</strong> the attempt is thrown away and repeated, shorter.
        </li>
      </ul>
      <p>
        No one tells the ray where the black hole is. It feels its way: the steps shorten as the curvature
        grows, and stretch again on the way out.
      </p>

      <figure className="rays-figure ui">
        <div className="rays-scenes">
          <Choice label="Scene of the single ray" value={rayScene} options={RAY_SCENES} disabled={!live} onChange={setRayScene} />
        </div>
        <Failed error={single.error ?? wasmError} />
        <OneRay
          key={rayScene}
          overview={single.value}
          ray={oneRay}
          aim={aim}
          tolerance={tolerance}
          disabled={!live}
          onAim={setAim}
          onTolerance={setTolerance}
        />
        <figcaption>
          One ray from above, attempt by attempt; the bars are the attempts&rsquo; lengths, each line ten
          times the one below. At 31&nbsp;% the ray passes so close to the orbit where light can circle the
          hole that it swings around before it leaves. Allow an
          error of 10⁻³ and a third of the steps still finds the same way out; at 10⁻² the ray leaves in a
          clearly wrong direction.
        </figcaption>
      </figure>
      <p>
        <strong>Around a warp bubble</strong> the renderer knows more, and uses it. Spacetime bends only in
        the bubble&rsquo;s wall and is exactly flat a little way outside it, so a ray out there crosses all
        of the empty space in one leap, without a single probe. Near the wall the opposite holds: a long
        step could jump clean over the thin wall and notice nothing, so there its length is capped, whatever
        the error says.
      </p>

      <h2>And space? The octree that isn&rsquo;t there</h2>
      <p>
        There is another way to spend the work where light bends: divide up <em>space</em> instead of each
        ray. Put a cube around the scene and split it into eight boxes; split every box again in which light
        can still turn too much; stop where it can&rsquo;t. That is an <strong>octree</strong>, and an early
        plan for this renderer had one at its core.
      </p>

      <figure className="rays-figure ui">
        <div className="rays-scenes">
          <Choice label="Scene of the octree" value={treeScene} options={RAY_SCENES} disabled={!live} onChange={setTreeScene} />
        </div>
        <Failed error={tree.error ?? treeView.error ?? wasmError} />
        <Octree
          key={treeScene}
          tree={tree.value}
          overview={treeView.value}
          ray={treeRay}
          aim={treeAim}
          onAim={setTreeAim}
        />
        <figcaption>
          <strong>Built for this page; the renderer does not use it.</strong> The boxes come from the
          engine&rsquo;s own bounds: a box is split while its width times the strongest bending in it (the
          largest Christoffel symbol, with a margin) exceeds a half, down to boxes of 0.75&nbsp;M, where the
          figure stops. The cube is 48&nbsp;M wide and shown cut open at the height of
          the black hole or bubble. Drag to turn it.
        </figcaption>
      </figure>
      <p>
        The tree and the steps find the same thing: small boxes and short steps sit in the same places. But
        the boxes don&rsquo;t save the steps. A box knows how strongly light may bend inside it, not where a
        ray that enters here comes out, so the ray must be stepped through it all the same. On top of that
        it would have to look up the next box at every face, and on a GPU neighbouring threads then read
        from different places and wait for each other. The step rule needs no table, no stops at faces, and
        nothing to rebuild when a slider changes the bubble. So the renderer cuts up{' '}
        <strong>each ray</strong>, not space. How the plan changed is on record in the{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/designs/warp-sim.md">design document</a>
        , premise 4.
        (The coarse cells and bricks on the <a href="engine.html">engine page</a> belong to the editor and to
        experiments; the live pictures don&rsquo;t use them either.)
      </p>

      <h2>Where the renderer does divide up space: the ground</h2>
      <p>
        Terrain is different. The desert of the <a href="s4.html">S4 demo</a> is a grid of heights with far
        too many cells to test one by one, and it stays the same from frame to frame. Over it lies the flat
        sister of an octree, a <strong>quadtree</strong>: each box on one level covers four on the level
        below, and stores only the <strong>highest point</strong> of the ground in it. A ray that passes
        above a box&rsquo;s highest point can&rsquo;t touch anything in it and skips it whole. If it might,
        the ray asks the smaller boxes inside. After every skip it tries a larger box again (Tevs, Ihrke
        &amp; Seidel 2008,{' '}
        <a href="https://doi.org/10.1145/1342250.1342279">doi:10.1145/1342250.1342279</a>).
      </p>

      <figure className="rays-figure ui">
        <Failed error={wasmError} />
        <GroundSearch cut={cut} marchOf={cut ? march : null} />
        <figcaption>
          A slice through the renderer&rsquo;s made-up Arizona terrain, 2.56&nbsp;km long, its heights
          stretched to show them. In a slice each box has two halves instead of four quarters. The strip
          shows the whole pyramid: one box over everything on top, 256 cells of 10&nbsp;m at the bottom.
        </figcaption>
      </figure>

      <h2>Thousands of rays at once: nobody waits, if it can be helped</h2>
      <p>
        A GPU runs its threads in groups, 32 on the machine this renderer was tuned on, and a group is done
        only when its <strong>slowest</strong> ray is. A ray that grazes a bubble&rsquo;s wall can take ten
        times the steps of its neighbour, and the neighbour&rsquo;s thread then sits idle. The renderer does
        three things about it:
      </p>
      <ul>
        <li>
          <strong>Neighbours stay together.</strong> A group takes a tile of 8 &times; 4 pixels, not 32
          pixels of a row: rays that start closer together take more similar numbers of steps.
        </li>
        <li>
          <strong>Rounds are short.</strong> In each round of a full-size picture a ray may take about 224 probes (more in
          a small one, whose rounds are quickly done); then it pauses, wherever it is.
        </li>
        <li>
          <strong>Groups are formed anew.</strong> Before every round the unfinished rays close ranks, so no
          thread is spent on a pixel that is done (Aila &amp; Laine 2009,{' '}
          <a href="https://doi.org/10.1145/1572769.1572792">doi:10.1145/1572769.1572792</a>; Laine, Karras
          &amp; Aila 2013, <a href="https://doi.org/10.1145/2492045.2492060">doi:10.1145/2492045.2492060</a>
          ).
        </li>
      </ul>

      <figure className="rays-figure ui">
        <div className="rays-scenes">
          <Choice
            label="Scene of the thread groups"
            value={herdScene}
            options={RAY_SCENES.filter((s) => s.id !== 'flat')}
            disabled={!live}
            onChange={setHerdScene}
          />
        </div>
        <Failed error={herd.error} />
        <Herd key={herdScene} overview={herd.value} />
        <figcaption>
          Each square is a pixel of the small picture and the thread that works on it. The shares are{' '}
          <strong>counted</strong> from the rays&rsquo; real numbers of probes, not measured on a GPU, and in
          a full-size picture, where neighbours are more alike, less time is lost. The renderer also lets the
          last few rays run longer rounds, which is left out here.{' '}
          <a href="https://github.com/ungerik/warp-sim/blob/main/docs/performance.md">
            Where the GPU&rsquo;s time goes
          </a>{' '}
          has the measurements.
        </figcaption>
      </figure>

      <h2>See it in the live scenes</h2>
      <p>
        With WebGPU, every scene you can steer in the demos can show its own light rays. The controls are in{' '}
        <strong>Renderer and keys</strong>, the fold under the picture; these links open with them on.
      </p>
      <ul>
        <li>
          Draw the rays you click, then drag to see them from the side:{' '}
          <a href="black-hole.html?debug=rays">bent around a black hole</a>,{' '}
          <a href="s4.html?debug=rays">through the bubble in the desert</a>,{' '}
          <a href="lattice.html?debug=rays">falling with flowing space</a>.
        </li>
        <li>
          Colour every pixel by the work its ray took:{' '}
          <a href="black-hole.html?debug=steps">steps around the black hole</a>,{' '}
          <a href="s4.html?debug=evaluations">evaluations in the desert</a>.
        </li>
        <li>
          Or by <a href="voyage.html?debug=ending">how its ray ended</a>, inside a ship&rsquo;s bubble.
        </li>
      </ul>

      <h2>How true are these figures?</h2>
      <p>
        The pictures&rsquo; renderer keeps only how many steps each ray took. The rays you click in the live
        scenes are recorded on the graphics card and show every step that was kept, but not the attempts
        that were refused, nor their probes. For this page the same loop, with the same step rule, error limit and shortcuts, runs in WebAssembly on your CPU and writes
        everything down. A test compares it with the GPU on these three scenes, pixel by pixel and with
        the same error limit as here: on average
        the step counts agree within 2&nbsp;%, and at least 95&nbsp;% of the rays are within two steps. So
        the figures need no WebGPU. How the finished pictures are checked is in the{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">validation report</a>.
      </p>

      <h2>Sources</h2>
      <ul className="rays-refs">
        <li>
          Dormand, J. R., &amp; Prince, P. J. (1980). A family of embedded Runge&ndash;Kutta formulae.{' '}
          <i>Journal of Computational and Applied Mathematics</i>, 6(1), 19&ndash;26.{' '}
          <a href="https://doi.org/10.1016/0771-050X(80)90013-3">doi:10.1016/0771-050X(80)90013-3</a>
        </li>
        <li>
          Tevs, A., Ihrke, I., &amp; Seidel, H.-P. (2008). Maximum mipmaps for fast, accurate, and scalable
          dynamic height field rendering. <i>I3D 2008</i>, 183&ndash;190.{' '}
          <a href="https://doi.org/10.1145/1342250.1342279">doi:10.1145/1342250.1342279</a>
        </li>
        <li>
          Aila, T., &amp; Laine, S. (2009). Understanding the efficiency of ray traversal on GPUs.{' '}
          <i>High Performance Graphics 2009</i>, 145&ndash;149.{' '}
          <a href="https://doi.org/10.1145/1572769.1572792">doi:10.1145/1572769.1572792</a>
        </li>
        <li>
          Laine, S., Karras, T., &amp; Aila, T. (2013). Megakernels considered harmful: wavefront path
          tracing on GPUs. <i>High-Performance Graphics 2013</i>, 137&ndash;143.{' '}
          <a href="https://doi.org/10.1145/2492045.2492060">doi:10.1145/2492045.2492060</a>
        </li>
      </ul>
      <SiteFooter />
    </main>
  );
}

mount(
  'raytracing.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
