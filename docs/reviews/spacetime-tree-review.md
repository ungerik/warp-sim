# Critical review: "The 4D spacetime tree (Sampled backend)"

Section reviewed: docs/designs/warp-sim.md, "The 4D spacetime tree (Sampled backend)", 2026-10-18.
Sources merged: Claude session review (this workspace), Codex gpt-5.6-sol cold read of the section (22 findings),
and the arithmetic witnesses in `tree-counterexamples.py` from the other agent (all four PASS when run).

## Verdict

The intuition is right: sampled metrics need an adaptive structure, and time resolution must vary by region.
The section as written would be rebuilt after implementation for four reasons: it does not define how the
metric is reconstructed between samples (and the obvious choices break the physics); it does not define the
tree; it assumes a stationary frame that composed scenes do not have; and it asks one structure to be two.
A fifth point is a simplification, not a flaw: the editor's scenes do not need a time axis at all.

## Findings, deduplicated and ranked

### A. Critical: reconstruction between samples

A1. **Independently interpolated g and dg give a non-metric-compatible connection.** Christoffels formed from
separately interpolated derivatives are not the derivatives of the metric the ray moves through, so the geodesic
update does not preserve g(k,k)=0 even with an exact integrator. Witness: generator g_xx=1+x^2 sampled at 0 and 1,
query at x=0.25, null drift rate 0.5 (tree-counterexamples.py). Codex #6, Claude #1.
Remedy: one reconstruction per cell; Christoffels by differentiating it at query time; stored derivatives may
feed the reconstruction but are never returned as separate fields.

A2. **C0 across faces is not enough.** AMR prolongation that matches node values leaves dg discontinuous at faces,
so Christoffels are multivalued on the face and step control thrashes. Witness: coarse trace 0 and fine cubic
trace agree at nodes and differ between them (tree-counterexamples.py). Codex #5, Claude #1.
Remedy: a globally C1 reconstruction with explicit coarse-fine constraints in every refined axis; integrator
clips every step (and every RK stage) to the next face, re-evaluates on the far side, and re-projects momentum
onto the null cone at the crossing; drift per crossing is a diff-harness metric. The sentence "derivatives are
exact at sample points" is false on hanging faces and must go.

A3. **Lorentzian samples do not give a Lorentzian interpolant.** Two valid shift-vector metrics with beta=+2 and
beta=-2 average to diag(3,1,1,1), which is positive-definite, not Lorentzian (tree-counterexamples.py). A
per-cell validity flag computed at samples cannot certify the interior. Codex #10, other agent.
Remedy: interpolate ADM primitives, never g_{mu nu}: lapse alpha>0, shift beta^i, spatial metric gamma_ij. A
convex combination of positive-definite gamma is positive-definite and alpha stays positive under linear or
B-spline interpolation, so the reconstructed metric is Lorentzian by construction. Hermite cubics can overshoot;
if used, bound them per cell or prefer a B-spline basis. This turns "store ADM variables" from a storage
optimisation into a correctness requirement.

A4. **Second derivatives are not available from a C1 reconstruction.** They jump at faces and are undefined on
them; sampled second derivatives at hanging nodes violate both neighbours' interpolants. Codex #7, Claude #6.
Remedy: do not store or return second derivatives from the tree. Curvature diagnostics come from the generator
by automatic differentiation at the query point when a generator exists, and from finite differences with a
labelled accuracy and face guard zones for ingested data only.

A5. **The basis must be chosen before the cell layout.** Tensor-product C1 Hermite in 3D or 4D needs mixed
derivatives beyond the gradient; B-splines need shared control points with support across cells. Codex #8.
Remedy: pick the basis first (recommendation: cubic B-spline on bricks, see C2), enumerate degrees of freedom
and stencil, then design ownership, ghost data and coarse-fine constraints around it.

### B. Critical: what the structure is

B1. **"Each cell subdivides its own time axis" is not a tree.** It is a product mesh; once spatial refinement
changes with time, parentage, coverage and neighbour relations are ambiguous. Codex #1, Claude #3.

B2. **The editor's scenes do not need a time axis.** A backward ray crosses a 30 m scene in about 0.1 us; a slider
or hover ramp changes the metric over seconds; the metric is static to 1e-7 during a ray's flight. Quasi-static
per-frame 3D structures are exact for every slider scene. Per-region time refinement matters only for dynamics on
light-crossing timescales: mergers, near-c bubble ramp-ups, wormhole dynamics. Slow timelike test particles see
the metric change, but a per-frame sequence serves them. Claude #2.

B3. **Remedy for B1+B2: two modes, both standard.**
- Quasi-static mode: one 3D sparse brick grid per frame (see C2), rebuilt only where a generator changed.
- Relativistic mode: a Berger-Oliger level hierarchy, the numerical-relativity standard (Carpet in Einstein
  Toolkit uses it): each refinement level has a spatial grid and a time step, finer levels subcycle in time. This
  gives "finer space gets finer time" with unique parents, full coverage, well-defined prolongation in space and
  time, and it matches the format of the data milestone 5 ingests. Do not invent a per-cell time tree.

B4. **Point location must be direction-independent 4D lookup.** Every RK stage locates an arbitrary (t,x);
walking by decreasing t assumes t is a global time function monotonic along rays. Codex #2.
Remedy: declare a global chart with a global time (guaranteed by alpha>0 and gamma positive-definite in ADM
form), a root spacetime domain, out-of-range behaviour, cached current leaf and explicit face-crossing logic.

### C. Critical/High: frames, composition, traversal

C1. **No stationary frame for a composed scene; per-source frames cannot be combined naively.** Metric components
and the shift-composition guarantee are chart-dependent; a constant-velocity bubble is stationary in its comoving
chart only if the background and boundaries are too. Codex #3, #4; Claude #4.
Remedy: one global chart. Every source is an ADM-primitive generator with a worldline in that chart. A lobe moving
at velocity v is beta(x - v t), which is exactly an Alcubierre-type time-dependent shift in the global chart and
remains Lorentzian under summation; the same holds for lapse and 3-metric generators translated along worldlines.
A per-source cache in comoving coordinates is allowed only as a storage trick for the generator's primitives,
composed in the global chart at query time. Stationarity is a verified property of the complete provider, never
declared by a lobe.

C2. **Pointer-chasing per RK stage is the wrong GPU shape.** Random traversal, varying leaf depth and lensing
incoherence give latency stalls and subgroup divergence at every stage. Codex #13, Claude #8.
Remedy: leaves are dense bricks (4^3 or 8^3 samples) in Morton-ordered pages under a shallow index (dense top
grid plus one or two levels); each ray caches its current brick; neighbour links on bricks; bounded depth;
benchmark the full integrator query, not an isolated lookup.

C3. **"Local frame" needs a precise meaning and cell-relative ray state.** Translation alone does not make f32
honest: normalised-cell derivatives scale by 1/h and 1/h^2, inversion near horizons and large global t still
dominate, and per-cell tetrads would add basis-derivative terms. Witness: f32(1e9+1)-f32(1e9)=0 but
f32((1e9+1)-1e9)=1, so rebase before conversion (tree-counterexamples.py). Codex #11, #12; Claude #7.
Remedy: local means translated and scaled coordinates in the one global basis, never a per-cell tetrad; ray
state is (brick id, local offset) re-based at every crossing, or camera-relative high/low pairs; momentum scaled
to cell size; condition numbers tested in the error atlas.

C4. **Cell size is not an error bound.** A high-order step can cross several cells in intermediate stages while
its endpoints stay in one. Codex #14.
Remedy: store conservative per-cell bounds (max Christoffel magnitude or reconstruction error) and feed them to
the step controller; clip stages to faces.

### D. High: two structures, budgets, rebuild

D1. **Two structures are hiding in one word.** A bounds/validity structure (per-cell max curvature, min lapse,
validity, empty flag) is coarse, cheap and useful for every backend including analytic ones: big steps across
flat space, small steps near walls, no trial steps. A metric storage structure holds the field and is needed only
where no closed form exists. Claude #5, Codex #21.
Remedy: build the bounds structure for all backends in milestone 2; build storage only for painted fields and
ingested data; direct generator evaluation is the default for analytic sources. The benchmark question becomes
"at what lobe count does storage beat evaluation", with the expected answer "not at three".

D2. **Storage must be computed, not asserted.** 10+40+100 components is 600 B per sample, 840 B with ordered
second derivatives; 16 unshared 4D corner samples are 9.6 KB per cell, about 28k cells in 256 MiB before
metadata (tree-counterexamples.py, Codex #9). With A3 and A4 applied (ADM primitives, varied components only, no
second derivatives, shared brick samples) a shift-lobe scene stores 3 to 10 floats per sample.
Remedy: a byte-level layout including samples, topology, bounds, flags, double buffers and staging.

D3. **256 MB is not bindable storage.** Default maxStorageBufferBindingSize is 128 MiB; higher limits must be
requested at device creation; topology, outputs, staging and old/new trees share the budget. Codex #17, prior
reviewer R2-6.
Remedy: page storage across bindings, request limits with fallback, define a guaranteed low profile.

D4. **100 ms universal rebuild is unsupported for an adaptive topology.** Error estimation, split decisions,
balancing, prefix allocation, compaction, sampling, certification and publication are dependent passes; writing
256 MB alone is 2.56 GB/s. GPU compute does not remove submission latency, allocation or watchdog limits, and
topology size is unknown until refinement finishes. Codex #15, #16; Claude #9.
Remedy: fixed topology for live slider edits (resample only), asynchronous double-buffered rebuild for topology
changes, versioning and cancellation for rapid edits, progressive refinement after publishing a coarse valid
structure; 100 ms is a device-qualified target for the resample path, not a guarantee.

D5. **The refinement criterion is missing.** "Changes fast" is not operational; metric-component variation can
miss inverse-metric, Christoffel and geodesic error in poorly conditioned coordinates. Codex #20, Claude #9.
Remedy: tolerances on reconstructed primitives and on the connection, conservative per-cell estimators, 2:1
balance, maximum depth, deterministic degradation when the memory budget is hit.

### E. High: evolved spacetimes and ingestion

E1. **Light-cone-bounded invalidation has no consumer and is not valid for NR data anyway.** The tool never
evolves Einstein's equations; Einstein Toolkit delivers a complete history. Within NR, gauge and constraint
propagation speeds depend on the formulation and need not equal the coordinate light cone, and constraint-
satisfying initial data changes require elliptic solves across a slice. Codex #18, Claude #10.
Remedy: drop "invalidation" as a mechanism; keep "temporal refinement follows the wavefront" as a heuristic
for ingested histories.

E2. **Einstein Toolkit ingestion needs a contract.** Outputs are 3+1 fields on discrete slices and refinement
levels with gauge changes and regridding, not a 4-metric with reliable time derivatives. Codex #19.
Remedy: specify required fields (lapse, shift, gamma_ij, extrinsic curvature if time derivatives are rebuilt),
cadence, level structure, gauge, prolongation history, and invalid zones around temporal and AMR boundaries.
Adopting Berger-Oliger levels (B3) makes ingestion a format match instead of a resampling.

E3. **The planned benchmark rows avoid the hard cases.** Schwarzschild, Kerr and one bubble do not exercise
independently moving sources, time-dependent refinement, nonconforming time faces, invalid sculpted regions,
regridded ingestion, or rays repeatedly crossing refinement boundaries. Codex #22.
Remedy: add adversarial rows for each, measuring returned g, connection consistency, null drift, curvature
error, traversal divergence and rebuild latency against the f64 oracle.

## Decisions to record in the design doc

1. Reconstruction: one C1 reconstruction per brick of ADM primitives (alpha, beta^i, gamma_ij); basis chosen
   first (recommendation: cubic B-spline on bricks); Christoffels by differentiating it; no separately returned
   or stored derivative fields; no second derivatives in the structure; curvature from generator autodiff or
   labelled finite differences for ingested data.
2. Lorentzian by construction: interpolate ADM primitives only; alpha>0 and gamma positive-definite preserved by
   the basis or certified per cell; validity flag means "certified", not "sampled points were fine".
3. Structure: quasi-static mode = per-frame 3D sparse brick grid; relativistic mode = Berger-Oliger level
   hierarchy with time subcycling tied to spatial level. No per-cell independent time axis. Mode chosen by the
   scene's light-crossing time over metric-change time.
4. Chart: one global chart with a global time; sources are ADM generators with worldlines; comoving caches are
   a storage trick only; stationarity is verified on the composed provider.
5. Integrator contract: cell-relative ray state in one global basis, steps and stages clipped to faces,
   re-evaluation across faces, null re-projection at crossings, per-cell bounds drive step control.
6. Two structures: bounds/validity structure for every backend in milestone 2; metric storage only for the
   Sampled backend; direct evaluation is the default for analytic generators.
7. Budgets: byte-level layout; 128 MiB binding pages; fixed-topology resample for live edits with a
   device-qualified 100 ms target; asynchronous double-buffered rebuild for topology changes.
8. Evolved spacetimes: drop invalidation as a mechanism; Einstein Toolkit ingestion contract; Berger-Oliger
   levels as the native format.
9. Benchmarks: adversarial rows per E3; crossover benchmark lobe count versus direct evaluation.
10. Milestones: the time-refined structure moves to milestones 4 and 5; milestone 2 delivers the bounds structure
    and the quasi-static brick grid; milestone 3 (Lazar) runs on direct evaluation plus bounds.

## Disagreement log

- Claude recommended an octree of per-leaf time trees; Codex showed it is a product mesh without unique parents
  once spatial refinement varies in time. Resolved in favour of Berger-Oliger levels, which also match Einstein
  Toolkit data.
- Claude recommended per-source trees composed at query time; Codex objected that independent rest frames cannot
  be combined naively. Resolved: compose ADM primitives in one global chart; comoving caches are storage only.
- Codex #4 (a single bubble is not stationary once a background or boundary exists) narrows the comoving-frame
  trick to a cache optimisation, never a mode of the structure.

---

# Round 2 (2026-10-18, after the third agent's review and the horizon-escape stress case)

## What the third review adds beyond round 1

- **Validation ladder.** If the oracle renders from the same sampled reconstruction as the GPU, their agreement
  validates nothing about the reconstruction. Three columns, two deltas: direct f64 generator evaluation ->
  sampled reconstruction integrated in f64 (reconstruction error) -> sampled reconstruction on GPU
  (quantisation and integration error). For ingested data, source-resolution studies and reported source
  uncertainty. Adopt as the `diff` crate's definition.
- **Immutable scene revisions, atomic publication, history coverage.** A slider edit must not replace the
  metric under a ray in flight; progressive rendering and the fitter must tag results with a revision id;
  unfinished rays finish on their revision or restart. Backward rays near trapped orbits need far more
  history than distance/c suggests; missing history is an explicit termination class (OUT_OF_DOMAIN), never
  silently sky or capture. Adopt as a provider contract, independent of any tree.
- **Dependency tracking, not causal pruning.** Causality is not a cache-invalidation guarantee (gauge modes
  outside the light cone; constraint changes are elliptic). Start with revisions plus explicit dependency
  tracking; add causal pruning only when a specific evolution backend supplies a conservative bound. Matches
  round-1 E1; sharper statement.
- **Reconstruction proof before any time-refined structure.** One genuinely time-dependent analytic field
  sampled with unequal temporal levels and coarse-fine crossings, convergence measured across resolutions in
  travel time, frequency shift and classification, not only image and null drift. Gate for milestone 4.
  Candidate field: an exact pp-wave or linearised TT gravitational-wave pulse (analytic, time-dependent, known
  optics), or an accelerating Alcubierre bubble.

## Stress case: a warp bubble between two rotating black holes, escaping a horizon

What the case means in the prescribed tier: Kerr-Schild (horizon-penetrating) chart, two Kerr metrics
superposed and driven by trajectories, plus a bubble shift field along the ship worldline, composed in ADM
primitives in the global chart. In the river picture (Hamilton & Lisle 2008) the horizon is where the inward
flow of space reaches c; a bubble is a local counter-flow. If the composed outward shift exceeds the inflow at
the ship's radius, outgoing null rays from the interior reach infinity and the ship leaves. The tool measures
this directly: launch null geodesics from the interior and classify escape/capture; locate apparent horizons
as surfaces of vanishing outgoing null expansion; render the pilot's view. Honesty layer: the constraint
residual says how far the composed metric is from a solution; the energy-condition readout shows the negative
energy placed inside the hole; the light-cone view shows Krasnikov's steering problem (at superluminal bubble
speed the pilot cannot signal the front wall, so the bubble must be pre-laid). Known results that frame it:
Olum 1998 (superluminal travel requires negative energy), Gao & Wald 2000 (with energy conditions nothing beats
light; with them violated the composed spacetime simply has no horizon there), Hiscock 1997 (horizons form
inside superluminal bubbles). Architectural demands this case adds: horizon-penetrating global chart (already
chosen), relativistic mode (rotating holes have no stationary frame and change on light-crossing times),
superposed-Kerr-Schild-with-trajectories as a prescribed generator, an apparent-horizon/expansion diagnostic,
an escape-classification predicate, and the pilot's light-cone overlay. It is a milestone-5 scene; it exercises
nothing the foundation below does not already require.

## Foundation statement for the go decision

1. The product's core is the `MetricProvider` contract plus the independent reference path (direct f64
   evaluation of the generator), with the validation ladder as the harness. Not the tree.
2. Provider contract includes: reconstruction rules (one C1 reconstruction of ADM primitives, Christoffels by
   differentiation, Lorentzian by construction), revision/history semantics (immutable revisions, atomic
   publication, OUT_OF_DOMAIN), global chart with global time, cell-relative ray state, step clipping and null
   re-projection at faces.
3. Sampled backend has two modes: quasi-static per-frame brick grid (editor scenes) and Berger-Oliger levels
   (relativistic scenes and ingestion). No per-cell independent time axis. A bounds/validity structure serves
   every backend.
4. Gates: static reconstruction proof in milestone 2 before the quasi-static backend is used; time-dependent
   reconstruction proof before milestone 4; adversarial benchmark rows; direct evaluation default for analytic
   sources.
5. Milestone 3 (Lazar) runs on direct evaluation plus bounds; no sampled time structure before the proof.
6. Affectors and solution tiers (prescribed / superposed with true dynamics / evolved via external NR code,
   with constraint residual as the honesty meter) are recorded as a pending design addition, not yet folded in.
