// "How it works": what the renderer does for every pixel, shown on its own
// rays, and where its formulas come from. The figures are drawn from what crates/web's step
// recorder (ray_steps.rs) and terrain march (ground_cut.rs) return; the
// GPU tests hold the recorder's counts against the GPU's.

import { StrictMode, useCallback, useEffect, useMemo, useState } from 'react';

import { useSetting } from './settings';
import { GroundSearch } from './components/raytracing/GroundSearch';
import { Herd } from './components/raytracing/Herd';
import { Octree } from './components/raytracing/Octree';
import { OneRay, type ToleranceId, TOLERANCES } from './components/raytracing/OneRay';
import { type Pixel, RayTheatre } from './components/raytracing/RayTheatre';
import { Choice } from './components/raytracing/stage';
import { SitePage } from './components/SitePage';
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
import './how-it-works.css';
import { useWasmModule } from './workers/hooks';
import { getSharedOraclePool } from './workers/pool';

/** Flat space has no slow rays for a thread group to wait for. */
const HERD_SCENES = RAY_SCENES.filter((s) => s.id !== 'flat');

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

  const [scene, setScene] = useSetting<RaySceneId>('scene', 'black-hole', RAY_SCENES.map((s) => s.id));
  const [column, setColumn] = useSetting<number>('column', 43, (n) => Number.isInteger(n) && n >= 0 && n < COLUMNS);
  const [row, setRow] = useSetting<number>('row', 17, (n) => Number.isInteger(n) && n >= 0 && n < ROWS);
  const pixel = useMemo(() => ({ column, row }), [column, row]);
  const setPixel = (p: Pixel) => { setColumn(p.column); setRow(p.row); };
  const theatre = useComputed(overviewOf, scene);
  const pixelRay = useMemo(() => trace(wasm, scene, ...pixelNdc(pixel.column, pixel.row)), [wasm, scene, pixel]);

  const [rayScene, setRayScene] = useSetting<RaySceneId>('rayScene', 'black-hole', RAY_SCENES.map((s) => s.id));
  const [aim, setAim] = useSetting<number>('aim', 0.31, (n) => n >= 0 && n <= 1);
  const [tolerance, setTolerance] = useSetting<ToleranceId>('tolerance', 'own', TOLERANCES.map((t) => t.id));
  const single = useComputed(overviewOf, rayScene);
  const oneRay = useMemo(
    () => trace(wasm, rayScene, aim, 0, TOLERANCES.find((t) => t.id === tolerance)!.value),
    [wasm, rayScene, aim, tolerance],
  );

  const [treeScene, setTreeScene] = useSetting<RaySceneId>('treeScene', 'black-hole', RAY_SCENES.map((s) => s.id));
  const [treeAim, setTreeAim] = useSetting<number>('treeAim', 0.31, (n) => n >= 0 && n <= 1);
  const tree = useComputed(treeOf, treeScene);
  const treeView = useComputed(overviewOf, treeScene);
  const treeRay = useMemo(() => trace(wasm, treeScene, treeAim, 0), [wasm, treeScene, treeAim]);

  const cut = useMemo(() => (wasm ? (JSON.parse(wasm.ground_cut_json()) as GroundCut) : null), [wasm]);
  const march = useCallback(
    (height: number, slope: number) =>
      JSON.parse(wasm!.ground_march_json(0, cut!.heights[0] + height, slope)) as GroundMarch,
    [wasm, cut],
  );

  const [herdScene, setHerdScene] = useSetting<RaySceneId>('herdScene', 'bubble', HERD_SCENES.map((s) => s.id));
  const herd = useComputed(overviewOf, herdScene);

  return (
    <SitePage page="how-it-works" className="rays-page">
      <h1>How it works</h1>
      <p>
        A camera collects light; the renderer runs that backwards and follows one ray from every pixel
        through curved spacetime, until it falls into a black hole, meets a surface or reaches the sky.
        Below, the camera on the left looks at a black hole, and every ray takes its next step at the
        same moment.
      </p>

      <figure className="rays-figure ui">
        <div className="rays-scenes">
          <Choice label="Scene" lead value={scene} options={RAY_SCENES} disabled={!live} onChange={setScene} />
        </div>
        <Failed error={theatre.error ?? wasmError} />
        {/* Keep the camera and layer when changing scenes. */}
        <RayTheatre scene={scene} overview={theatre.value} pixel={pixel} ray={pixelRay} onPixel={setPixel} />
        <figcaption>
          The rays of a {COLUMNS} &times; {ROWS} pixel picture; every {PATH_EVERY}th one each way is drawn.
          Drag the scene to look from another side, and click a pixel in the small picture to follow its
          ray in white. Lengths are in units of the black hole&rsquo;s mass, M: its horizon has a radius of
          2&nbsp;M. The rays go on to a sky 10,000&nbsp;M away, painted with a coloured grid. In flat space
          a ray is one straight step, and the picture is done at once.
        </figcaption>
      </figure>

      <p>
        What a ray finds at its end is the pixel&rsquo;s colour. In general no formula gives the whole
        path at once, so the ray is cut into steps, and most of the engine&rsquo;s work goes into making
        those steps <strong>as few and as long as the picture allows</strong>. Bright pieces are short
        steps: watch them crowd together where spacetime bends most.
      </p>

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
        (The coarse cells and bricks in the{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/engine.md">engine&rsquo;s developer notes</a>{' '}
        belong to the editor and to experiments; the live pictures don&rsquo;t use them either.)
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
            options={HERD_SCENES}
            disabled={!live}
            onChange={setHerdScene}
          />
        </div>
        <Failed error={herd.error} />
        <Herd overview={herd.value} />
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
          <a href="space-in-motion.html?debug=rays">falling with flowing space</a>.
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

      <h2 id="formulas">Where the formulas come from</h2>
      <p>
        A curved spacetime is described by its <em>metric</em>, a formula that says how far apart two
        neighbouring points are, and how much time passes between them. Everything a ray does follows
        from it. The renderer needs that formula twice: in 32-bit numbers for the graphics card, which
        is fast, and in 64-bit numbers for a slow program on the processor, which checks it. Written
        twice by hand, the two would sooner or later disagree in some sign.
      </p>
      <p>
        So most spacetimes here are written down <strong>once</strong>, as a symbolic formula, and a small
        compiler turns it into both programs. It also works out the derivatives, which say how the
        metric changes from place to place and so how light bends. Before any of it draws a picture:
      </p>
      <ul>
        <li>
          <strong>Computer algebra checks the formula.</strong> A separate program (SymPy) works the
          compiled metrics out on its own, with 40 to 120 digits, and must agree to one part in ten
          billion.
        </li>
        <li>
          <strong>Known answers check the rays.</strong> For the spinning black hole of Kerr, exact
          formulas give the edge of its shadow (Gralla &amp; Lupsasca 2020,{' '}
          <a href="https://arxiv.org/abs/1910.12873">arXiv:1910.12873</a>) and the paths of its light
          (Dexter &amp; Agol 2009, <a href="https://arxiv.org/abs/0903.0620">arXiv:0903.0620</a>). The
          traced shadow&rsquo;s size agrees to within 0.15&nbsp;% and the paths to within a millionth. In
          the <a href="editor.html?preset=kerr">editor</a>, spin that hole and open the{' '}
          <em>Geodesics</em> tab to watch its rays: the spin moves the shadow to one side.
        </li>
        <li>
          <strong>The slow program checks the fast one,</strong> pixel by pixel, on a sky with a
          numbered grid:
        </li>
      </ul>
      <div className="rays-pair">
        <figure>
          <img
            src="images/black-hole-gpu.png"
            width={320}
            height={180}
            loading="lazy"
            alt="A black disc in the middle of a coloured, numbered grid that is pulled into rings around it."
          />
          <figcaption>The graphics card&rsquo;s picture of a black hole before the grid sky.</figcaption>
        </figure>
        <figure>
          <img
            src="images/black-hole-heatmap.png"
            width={320}
            height={180}
            loading="lazy"
            alt="The same view as a map of differences: dark almost everywhere, a little lighter in a narrow ring around the black disc."
          />
          <figcaption>
            How far its rays end from the slow program&rsquo;s: darker is closer. They part most in the
            ring where light circles the hole.
          </figcaption>
        </figure>
      </div>
      <p>
        The{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/validation.md">validation report</a>{' '}
        has every test picture with its scale and its errors. Pictures the slow program has not checked
        yet are labelled <strong>preview</strong> on their pages.
      </p>

      <h2>What a spacetime would cost</h2>
      <p>
        Any metric can be written down; Einstein&rsquo;s equations then say what matter it would take.
        For warp bubbles the answer is matter that some passing observer would measure to have{' '}
        <strong>negative energy</strong> (Santiago, Schuster &amp; Visser 2021,{' '}
        <a href="https://arxiv.org/abs/2105.03079">arXiv:2105.03079</a>). An observer at rest may see
        nothing wrong, so the engine asks many: at each place it tries 70 directions and six speeds up to
        99.5&nbsp;% of light&rsquo;s, much as the Warp Factory toolkit does (Helmerich et al. 2024,{' '}
        <a href="https://arxiv.org/abs/2404.03095">arXiv:2404.03095</a>). Build a bubble in the{' '}
        <a href="editor.html?preset=composed-lobes">editor</a> and open the <em>Curvature</em> tab: it
        shows where that energy would have to sit.
      </p>
      <p>
        How the compiler, the curvature checks and the experimental sampled spacetimes are built is in the{' '}
        <a href="https://github.com/ungerik/warp-sim/blob/main/docs/engine.md">
          engine&rsquo;s developer notes
        </a>
        .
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
        <li>
          Alcubierre, M. (1994). <em>The warp drive: hyper-fast travel within general relativity</em>.
          Class. Quantum Grav. 11, L73.{' '}
          <a href="https://arxiv.org/abs/gr-qc/0009013">arXiv:gr-qc/0009013</a>
        </li>
        <li>
          Dexter, J. &amp; Agol, E. (2009). <em>A Fast New Public Code for Computing Photon Orbits in a Kerr Spacetime</em> (geokerr). ApJ 696, 1616.{' '}
          <a href="https://arxiv.org/abs/0903.0620">arXiv:0903.0620</a>
        </li>
        <li>
          Gralla, S. E. &amp; Lupsasca, A. (2020). <em>Lensing by Kerr Black Holes</em>. Phys. Rev. D 101, 044031.{' '}
          <a href="https://arxiv.org/abs/1910.12873">arXiv:1910.12873</a>
        </li>
        <li>
          Müller, T. &amp; Weiskopf, D. (2012). <em>Detailed study of null and timelike geodesics in the Alcubierre warp spacetime</em>. Gen. Relativ. Gravit. 44, 509.{' '}
          <a href="https://arxiv.org/abs/1107.5650">arXiv:1107.5650</a>
        </li>
        <li>
          Hawking, S. W. (1975). <em>Particle Creation by Black Holes</em>. Commun. Math. Phys. 43, 199.{' '}
          <a href="https://doi.org/10.1007/BF02345020">doi:10.1007/BF02345020</a>
        </li>
        <li>
          Finazzi, S., Liberati, S. &amp; Barceló, C. (2009). <em>Semiclassical instability of dynamical warp drives</em>. Phys. Rev. D 79, 124017.{' '}
          <a href="https://arxiv.org/abs/0904.0141">arXiv:0904.0141</a>
        </li>
        <li>
          McMonigal, B., Lewis, G. F. &amp; O&apos;Byrne, P. (2012). <em>The Alcubierre Warp Drive: On the Matter of Matter</em>. Phys. Rev. D 85, 064024.{' '}
          <a href="https://arxiv.org/abs/1202.5708">arXiv:1202.5708</a>
        </li>
        <li>
          Santiago, J., Schuster, S. &amp; Visser, M. (2021). <em>Generic warp drives violate the null energy condition</em>. Phys. Rev. D 105, 064038.{' '}
          <a href="https://arxiv.org/abs/2105.03079">arXiv:2105.03079</a>
        </li>
        <li>
          Bobrick, A. &amp; Martire, G. (2021). <em>Introducing physical warp drives</em>. Class. Quantum Grav. 38, 105009.{' '}
          <a href="https://arxiv.org/abs/2102.06824">arXiv:2102.06824</a>
        </li>
        <li>
          Helmerich, C., Fuchs, J., Bobrick, A., Sellers, L., Melcher, B. &amp; Martire, G. (2024).{' '}
          <em>Analyzing warp drive spacetimes with Warp Factory</em>. Class. Quantum Grav. 41, 095009.{' '}
          <a href="https://arxiv.org/abs/2404.03095">arXiv:2404.03095</a>
        </li>
        <li>
          Everett, A. E. (1996). <em>Warp drive and causality</em>. Phys. Rev. D 53, 7365.{' '}
          <a href="https://doi.org/10.1103/PhysRevD.53.7365">doi:10.1103/PhysRevD.53.7365</a>
        </li>
        <li>
          Shoshany, B. &amp; Snodgrass, M. (2023). <em>Warp drives and closed timelike curves</em>. Phys. Rev. D 108, 064019.{' '}
          <a href="https://arxiv.org/abs/2309.10072">arXiv:2309.10072</a>
        </li>
      </ul>
    </SitePage>
  );
}

mount(
  'how-it-works.html',
  <StrictMode>
    <Page />
  </StrictMode>,
);
