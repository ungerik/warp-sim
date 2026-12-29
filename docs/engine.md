# Engine: developer notes

How the parts behind the pictures are built: the metric compiler, the checks
the Kerr metric passed, the curvature and energy-condition diagnostics, and the
experimental sampled backend. The site's
[How it works](https://warp-sim.unger.software/how-it-works.html) explains the
same engine to readers; the evidence for the pictures is in
[`validation.md`](validation.md), the GPU's speed in
[`performance.md`](performance.md).

To try the diagnostics on a scene of your own, open the
[editor](https://warp-sim.unger.software/editor.html): its *Geodesics*,
*Curvature* and *Tree cells* tabs draw what the sections below describe.

## Two tiers of metric provider, one source of formulas

Every spacetime backend implements Tier 1 (`MetricProvider`) in
[`crates/metric`](../crates/metric); the analytic backends (`AnalyticProvider`:
`Minkowski`, `Schwarzschild`, `Kerr`, `FlatSlice`, `MajumdarPapapetrou` and
`Wormhole`, including `BlackBounce`) also implement Tier 2
(`MetricDerivatives`), while the experimental sampled backend (`SampledMetric`)
implements Tier 1 and `Christoffel` only:

- **Tier 1** (`MetricProvider`) sits on the ray tracer's hot path. It supplies
  `g_μν`, `g^μν` and the geodesic acceleration `a^μ = −Γ^μ_αβ k^α k^β` directly,
  without ever writing out the 40 components of the Christoffel symbols.
- **Tier 2** (`MetricDerivatives`) runs off the hot path. It supplies exact first
  and second coordinate derivatives (`∂g` and `∂²g`) for the Riemann, Ricci,
  Weyl, Einstein, stress-energy and electric tidal tensors.

Separate Rust (f64) and WGSL (f32) formulas, kept in step by hand, would risk a
silent sign or index error between the CPU oracle and the GPU.
[`crates/metric-compiler`](../crates/metric-compiler) therefore compiles
`Schwarzschild`, `Kerr` and `FlatSlice` (composed ADM warp bubbles and
shift/lapse lobes) once at build time
([`crates/metric/build.rs`](../crates/metric/build.rs)), from a single symbolic
expression tree, with forward-mode automatic differentiation,
common-subexpression elimination, and a `let_implicit` node for implicit
coordinate functions such as the Kerr–Schild radius `r(x, y, z)`. It emits both
the Rust and the WGSL. The remaining analytic metrics (`Minkowski`,
`MajumdarPapapetrou` in
[`shaders/charged_holes.wgsl`](../crates/metric/shaders/charged_holes.wgsl), and
`Wormhole` / `BlackBounce` in
[`shaders/metric.wgsl`](../crates/metric/shaders/metric.wgsl)) are written by
hand. Both the compiled and the hand-written metrics are checked against the
SymPy referee ([`referee/`](../referee/README.md)) to a relative tolerance of
10⁻¹⁰.

Geodesics are integrated with a non-affine Dormand–Prince RK45 solver
parametrised by coordinate time `t` (`dλ/dt = 1/k^t`): backward null camera rays
(`g(k, k) = 0`) in outgoing Kerr–Schild coordinates, forward timelike test
particles (`g(u, u) = −1`) in ingoing ones. Coordinate time avoids the stall of
the affine parameter at superluminal warp-bubble walls (Müller & Weiskopf 2012,
*Detailed study of null and timelike geodesics in the Alcubierre warp
spacetime*, [arXiv:1107.5650](https://arxiv.org/abs/1107.5650), appendix B).

## The gate the Kerr metric passed

Before any warp bubble was added, the compiled Kerr metric had to pass three
independent checks:

| Check | Bound |
|---|---|
| Critical shadow curve of Gralla & Lupsasca (2020, [arXiv:1910.12873](https://arxiv.org/abs/1910.12873)), at a/M = 0.5, 0.9 and 0.998 | 1.5×10⁻³ of the shadow's radius |
| Analytic rays of `geokerr`, Dexter & Agol (2009, [arXiv:0903.0620](https://arxiv.org/abs/0903.0620)) | 10⁻⁶ |
| GPU column against the oracle (the difference heatmap) | no regression |

| f32 GPU column | Displacement heatmap against the f64 oracle |
|:---:|:---:|
| ![A black disc in the middle of a coloured, numbered grid pulled into rings around it](validation/images/black-hole-gpu.png) | ![Displacement heatmap between the GPU column and the f64 oracle: dark almost everywhere, brighter in a narrow ring around the shadow](validation/images/black-hole-heatmap.png) |

*The black-hole validation scene (Schwarzschild, 30 M, 320 × 180) from
[`validation.md`](validation.md): the GPU column (left) and how far each
pixel's ray ends from the f64 oracle (right; darker is closer).*

## Curvature, energy conditions and coarse bounds

[`crates/layers`](../crates/layers) evaluates every metric a scene composes
(`curvature`, and `plausibility` in its Mode A, "unknown classical source").
Following Santiago, Schuster & Visser (2021,
[arXiv:2105.03079](https://arxiv.org/abs/2105.03079)) and Warp Factory (Helmerich
et al. 2024, [arXiv:2404.03095](https://arxiv.org/abs/2404.03095)), it never trusts
the Eulerian energy density `ρ_E = T_μν n^μ n^ν` alone. It samples 70 spatial
directions and 6 boost speeds up to 0.995 c, to detect violations of the weak,
null, strong and dominant energy conditions that only a moving observer sees,
and spacelike energy flux.

The coarse `BoundsGrid` certifies flat, empty cells, which can be crossed in a
single stride, and bounds the local Christoffel gradients before tracing begins.

## The sampled backend, and why analytic metrics don't use it

For spacetimes that are painted or come from numerical relativity, and so have no
closed form, [`crates/metric/src/sampled.rs`](../crates/metric/src/sampled.rs)
stores ADM fields in Morton-ordered sparse bricks of 4³ cells with a ghost halo of
one cell (7³ cubic B-spline control points per brick). The local fourth-order
quasi-interpolant `c_i = (−f_(i−1) + 8 f_i − f_(i+1)) / 6` gives C² continuity
across the faces of bricks of one level, a certificate over each brick (by the
convex hull) that the metric stays Lorentzian, and analytic Christoffel symbols
compatible with the metric. At a brick's face the integrator clips the step to the
face, measures the null drift, projects `k^t` back onto the light cone and discards
the stale first-same-as-last slope.

Errors of the sampled first shift lobe against direct evaluation
(`static_reconstruction_proof_on_first_shift_lobe` in
[`crates/diff/tests/sampled_proof.rs`](../crates/diff/tests/sampled_proof.rs),
R = 6, wall = 2, domain [−32, 32]³; observed order 3.56):

| Bricks | Cell spacing h | Deflection angle (rad) | Relative travel time | Relative frequency shift | Null drift |
|---|---|---|---|---|---|
| 4³ | 4.0 | 1.879×10⁻¹ | 5.567×10⁻³ | 2.607×10⁻² | 2.79×10⁻¹⁰ |
| 8³ | 2.0 | 6.902×10⁻² | 2.116×10⁻³ | 5.123×10⁻³ | 2.16×10⁻¹⁰ |
| 16³ | 1.0 | 9.185×10⁻³ | 2.818×10⁻⁴ | 4.537×10⁻⁴ | 2.83×10⁻¹⁰ |
| 32³ | 0.5 | 7.77×10⁻⁴ | 2.383×10⁻⁵ | 3.809×10⁻⁵ | 1.83×10⁻¹⁰ |

The same backend on metrics that do have a closed form shows why those are always
evaluated directly: direct evaluation is 30 to 50 times faster at machine
precision, while the sampled error falls at order 3.95 as the bricks are halved
(`direct_vs_sampled_benchmark_schwarzschild_and_kerr` in
[`crates/diff/tests/sampled_proof.rs`](../crates/diff/tests/sampled_proof.rs);
the wall-clock timings below are from a run of that test on an unrecorded
machine):

| Spacetime | Bricks (h) | Active / invalid | GPU storage | Metric L∞ error | Deflection error | Direct vs sampled |
|---|---|---|---|---|---|---|
| Schwarzschild | 8³ (1.50 M) | 504 / 8 | 6.62 MiB | 2.23×10⁻⁵ | 1.60×10⁻⁴ rad | 38 vs 1288 µs/ray (34×) |
| Schwarzschild | 16³ (0.75 M) | 4088 / 8 | 53.66 MiB | 1.52×10⁻⁶ | 1.03×10⁻⁵ rad | 38 vs 1908 µs/ray (50×) |
| Kerr (a = 0.9) | 8³ (1.50 M) | 504 / 8 | 6.62 MiB | 2.10×10⁻⁵ | 2.71×10⁻⁴ rad | 46 vs 1463 µs/ray (32×) |
| Kerr (a = 0.9) | 16³ (0.75 M) | 4088 / 8 | 53.66 MiB | 1.44×10⁻⁶ | 1.76×10⁻⁵ rad | 46 vs 1957 µs/ray (43×) |

## Five failure modes the design avoids

The integrator, sampled backend and curvature diagnostics avoid five common
failure modes:

1. **The affine parameter stalls at a warp bubble's rim.** Affinely parametrised
   photons lose precision exponentially at a superluminal shift horizon.
   Integrating in coordinate time `t`, with an explicit trap for the blueshift at
   the horizon, bounds every ray's number of steps.
2. **Piecewise-linear interpolation of the metric.** Trilinear tables have
   discontinuous first derivatives at every voxel face, which kicks `Γ^μ_αβ` by
   O(h) and blows up the null drift. Cubic B-spline bricks with a ghost halo of one
   cell stay C² across every face and keep the drift there below 10⁻⁹.
3. **Stale slopes across brick faces.** Carrying Dormand–Prince's
   first-same-as-last slope over a face leaks the old brick's polynomial into the
   next step. The integrator projects `k^t` again and evaluates the right-hand side
   afresh on the far side.
4. **A positive Eulerian density that hides a violation.** A flat slice with only a
   lapse has `ρ_E = 0` everywhere, and overlapping perpendicular shift bubbles can
   have `ρ_E > 0`, while boosted observers still see the weak energy condition
   violated. Mode A therefore always samples observers.
5. **A silent step at the sampled domain's wall.** Cutting off a compactly
   supported field within 2h of the outer boundary makes a jump against the flat
   space outside. A flat collar of at least 2h removes it.

Separately, [`docs/reviews/tree-counterexamples.py`](reviews/tree-counterexamples.py)
holds five small arithmetic witnesses from the spacetime-tree design review:
that linearly interpolating two Lorentzian metrics (`β = ±2`) can yield a
non-Lorentzian average (`diag(3, 1, 1, 1)`), that separately interpolated
derivatives break metric compatibility and produce null drift (`0.5` in the
example), that matching coarse and fine values at interface nodes still leaves
unequal traces between nodes, that converting to global `f32` before rebasing
loses a unit offset, and the byte cost of storing full derivative jets per cell.
