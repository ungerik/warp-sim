# Critical review: the 4D spacetime tree

Reviewed 2026-10-18 using the engineering review skill. Target: `docs/designs/warp-sim.md`, especially lines 83–105, with the full design and existing reviewer concerns read for context. This is a design review, not an implementation audit. The repository currently contains instructions, a README and design material; there is no renderer or test suite to inspect.

**Verdict: retain adaptive spacetime sampling as a candidate backend, but do not commit to the proposed tree as the product's foundation yet.** The `MetricProvider` abstraction and independent reference renderer are the stronger foundation. The tree's data layout should follow a demonstrated numerical reconstruction contract. The current text specifies a storage idea and performance aspirations but leaves the rules that determine the simulated geometry unresolved.

Independent temporal refinement is sensible. It is not itself a mathematical mistake. The biggest risks are inconsistent derivatives, invalid interpolation, seam artifacts, shared errors in the oracle, and confusing physical causality with cache dependencies. These can produce convincing, reproducible, physically incorrect pictures.

P1 below means resolve before relying on the affected tree capability; it does not block the analytic Schwarzschild harness. P2 means resolve in the design/prototype before claiming the affected optimization or performance. Confidence refers to the identified design gap, not a prediction that every possible implementation fails.

## 1. P1: define one reconstructed metric, then derive everything from it

**Confidence: 10/10.** Evidence: line 103, “Cells store metric samples, first and second derivatives”; line 83, “Sampled cells store second derivatives sampled from the generating function”.

Storing derivatives can be appropriate, for example as constraints on a Hermite reconstruction. The missing rule is that all returned quantities must describe the same reconstructed field. Independently interpolating the metric and its exact sampled derivatives generally does not satisfy this rule:

```text
interpolate(derivative(g)) != derivative(interpolate(g))
interpolate(inverse(g))   != inverse(interpolate(g))
```

Concrete example: let a generator have `g_xx = 1 + x²`. At `x=0,1`, independently interpolate values and exact first derivatives linearly. The reconstructed metric is `1+x`, whose derivative is `1`; the supplied derivative is `2x`. At `x=0.25`, the supplied derivative is `0.5`. Forming Christoffels from that derivative evolves geodesics for a connection that is not the Levi-Civita connection of the returned metric. In the simple metric `ds²=-dt²+g_xx dx²+dy²+dz²`, an initially null affine tangent with `kx=1` immediately develops `d(g(k,k))/dλ = 0.5`. Reducing the integration step cannot eliminate this model inconsistency. The same initial null-constraint defect remains under a regular change of parameter.

Second derivatives have an even larger consequence: the energy-cost overlay could describe the original generator while rays follow a different interpolated geometry. Exact samples do not imply exact derivatives between samples. Calling finite-difference diagnostics “second-order accurate” also requires stated temporal and spatial stencils, sufficient source smoothness and a convergence study; it does not follow from using a nominal second-order stencil.

**Recommendation:** specify a unique reconstructed field `g_tilde(x,t)` or a unique reconstruction of its ADM variables. Compute its inverse algebraically and its derivatives by differentiating that reconstruction. Stored derivative samples may constrain the reconstruction; they must not become unrelated query results. Derive Christoffels and curvature consistently. If displaying source-generator diagnostics separately, label that distinction and measure its disagreement with the sampled representation.

For smooth scenes, prefer continuous first derivatives across interfaces for ordinary geodesic integration, and continuous second derivatives where a pointwise curvature overlay is promised. Lower-regularity schemes can be valid, but need explicit interface treatment and a convergence contract. This is a recommendation about the numerical model, not a claim that C2 continuity is mandatory for every GR discretization.

## 2. P1: valid samples do not guarantee a valid metric between them

**Confidence: 10/10.** Evidence: line 84, “every Sampled cell carries a validity flag computed at build time: eigenvalue signature (−,+,+,+) and det g below a negative margin”, together with line 103's interpolation requirement.

The design does not say how a cell-wide claim is established. Checking its corners or a finite set of samples is insufficient for an arbitrary interpolant.

Use the document's own shift family, with unit lapse and Euclidean spatial metric. In the `(t,x)` block:

```text
g(beta) = [[beta²-1, -beta], [-beta, 1]]
g(+2)   = [[3, -2], [-2, 1]]
g(-2)   = [[3,  2], [ 2, 1]]
```

Both samples have determinant `-1` and one negative eigenvalue. Their componentwise midpoint is `diag(3,1)`; with the other spatial directions included it is `diag(3,1,1,1)`. It has no timelike direction. The true midpoint of a smoothly changing shift can instead have `beta=0` and be Minkowski. Interpolation has destroyed a valid geometry.

**Recommendation:** for the initial backend, require a valid spacelike time slicing and reconstruct signature-preserving variables. One candidate is positive lapse `alpha=exp(a)` and spatial metric `gamma=L Lᵀ`, with exponentiated diagonal entries of the lower-triangular `L`; reconstruct `a`, the shift, and `L`'s parameters, then build the full metric. Differentiate through these operations. This is a candidate to benchmark, not a free numerical cure: finite-precision overflow, underflow, near-zero lapse and severe conditioning still require checks.

The ADM decomposition provides the lapse/shift/spatial-metric representation and its slicing assumptions; choosing a Cholesky parameterization here is my implementation recommendation. [Vincent, Gourgoulhon and Novak, §§2.1–2.3](https://arxiv.org/html/1208.3927v2).

Distinguish at least `VALID`, `INVALID_GEOMETRY`, `UNRESOLVED`, and `OUT_OF_DOMAIN`. A cell that cannot be certified or resolved under a memory budget is not proof that the requested geometry is impossible. In particular, the inverse fitter must not treat a renderer-resource failure as physical evidence against a candidate. Use a fallback, refine, or return a separate numerical failure.

## 3. P1: “consistent interpolation at hanging nodes” is not a complete interface scheme

**Confidence: 9/10.** Evidence: line 103, “the coarse-fine face rule (consistent interpolation at hanging nodes) applies in all four axes, which is the known AMR answer”. Line 131 explicitly leaves interpolation order open.

A hanging node is a fine-grid node that has no matching coarse-grid node. Making values agree there does not, by itself, define matching functions and derivatives over the entire shared spacetime face. For example, a coarse trace `0` and a fine trace `t(t-0.5)(t-1)` agree at `t=0,0.5,1`, but differ at `t=0.25`. Independent time partitions also need compatible face traces over overlapping intervals. First-derivative jumps change the connection; unresolved seam behavior can make lensing or energy features follow mesh boundaries.

AMR is a family of algorithms, not a universal continuity guarantee. AMReX explicitly separates temporal interpolation, spatial interpolation, ghost filling and synchronization. Its documentation even notes that a property preserved by one spatial interpolator can be lost when combined with temporal interpolation. This is evidence that the operators and their composition matter, not evidence that its fluid solver should be copied into this renderer. [AMReX AmrCore documentation](https://amrex-codes.github.io/amrex/docs_html/AmrCore.html).

**Recommendation:** choose and test the reconstruction basis before the hierarchy. Specify shared degrees of freedom, face ownership, prolongation/restriction, temporal interval compatibility, and continuity of values and derivatives. A bounded refinement ratio and dyadic time intervals simplify bookkeeping but do not themselves guarantee smoothness. Shared spline coefficients, constrained Hermite patches, or a carefully differentiated smooth overlap scheme are candidates; each needs validity and convergence checks.

Also define whether spatial refinement is permanent over the entire cached history or can change per temporal interval. Permanent spatial refinement can accumulate the swept volume of a moving compact field. That may be acceptable for short clips, but it is a measurable cost, not a consequence eliminated by time adaptivity.

## 4. P1: the oracle must expose representation error separately from integration error

**Confidence: 9/10.** Evidence: line 105, “the tree is used for oracle stills”; line 105 benchmarks “classification disagreement against f64”; line 93 defines the GPU-versus-oracle diff harness.

The existing direct-versus-sampled benchmark is a good start. The risk is the ordinary reference path silently reusing the same sampled data or interpolation as the GPU. Both paths could then agree while tracing the wrong geometry. Promoting f32 samples to f64 does not restore the generator's precision. Smaller f64 integration steps do not correct sampling or reconstruction errors.

**Recommendation:** keep separate comparisons:

```text
source generator evaluated directly in f64
        │  representation + sampling error
        ▼
CPU f64 integration of the sampled reconstruction
        │  quantization + GPU arithmetic/integrator differences
        ▼
GPU f32 integration of the sampled reconstruction
```

When isolating errors, additionally integrate a CPU copy of the exact quantized GPU payload, and compare that to a reconstruction built from f64 source samples. Keep the quantities and camera conventions identical. For source grids without a closed-form generator, compare against a source-native evaluator and available spatial/time resolution studies; report source uncertainty rather than calling the resampled result exact.

Compare path class, source/sky coordinates, emission time, redshift and timelike trajectories as well as null drift. Null drift is necessary but not sufficient: a wrong path can remain exactly null in the wrong metric.

## 5. P1: define coordinates, ray state and the meaning of “local frame”

**Confidence: 9/10.** Evidence: line 103, “in a local frame (small coordinates keep f32 honest)” and “built in the frame where the metric is stationary”; line 85 requires a non-affine integrator; line 17 includes wormhole traversal.

Three different concepts are currently conflated: rebasing a numerical coordinate origin, changing coordinate charts, and expressing tensors in an orthonormal frame. They have different transformation rules. If adjacent cells use unrelated frames, raw metric components and partial derivatives cannot be interpolated together. Christoffels are not tensors under a general coordinate change. An orthonormal-frame geodesic integrator requires the corresponding frame connection. These distinctions follow from the connection transformation law. [Carroll, lecture notes, chapter 3](https://arxiv.org/abs/gr-qc/9712019).

Even simple origin rebasing must happen before precision is lost: `f32(1e9+1)-f32(1e9)` is zero, whereas `f32((1e9+1)-1e9)` is one. A local interpolator cannot repair a ray whose global position or time was already rounded. Normalized cell coordinates also need the correct first- and second-derivative scale factors.

**Recommendation:** start with one declared coordinate chart per supported domain, common units and tensor basis, and cell-relative spatial and temporal state that preserves precision during transitions. Treat local coordinates initially as storage coordinates, with explicit transformations back to the integration basis. Carry a chart/domain identifier and reserve an explicit transition mechanism for wormholes or other domains that need it; do not assume an ordinary Cartesian octree supplies manifold connectivity.

If coordinate time is the non-affine parameter, require it to remain a valid time function on the supported region (`g^tt<0` for spacelike slices), or provide a different parameter/chart when it fails. Lorentzian signature alone does not establish that condition. This is an explicit initial capability boundary, not a rejection of geometries outside it.

The stationary optimization also needs a narrower claim: it applies when the **complete metric** is time-independent in the selected coordinates. An isolated constant-velocity bubble can qualify; a moving bubble plus a black-hole background, two relatively moving lobes, or changing lobe shape generally does not. Transform observer and emitter worldlines, camera frames, hulls and frequency calculations consistently. Moving objects can coexist with a time-independent metric, but their intersection queries still use ray event time.

## 6. P1: define historical coverage, refinement error and curved-path traversal

**Confidence: 9/10.** Evidence: line 103, “A backward ray walks the 4D tree” and “cell-adaptive stepping”; line 89 supplies a scene time range. No policy connects those statements.

A ray arriving at the camera now evaluates the metric and hits objects at earlier events. Near-trapped rays can need much longer history than a direct distance/c estimate. A finite cache needs a declared spacetime domain, a past boundary rule and a physical or numerical ray-termination policy. Treating missing history as sky or as a black-hole capture would generate false observations.

The integrator's error estimate also does not bound reconstruction error. A narrow wall or brief pulse can fall between sampling locations and look exactly flat at every evaluation the integrator makes. Refinement based only on curvature magnitude is insufficient: metric components and connections can vary in flat curvilinear coordinates, and small optical errors can accumulate along long paths.

**Recommendation:** define separate error budgets for source sampling, reconstruction, quantization and integration. Use generator support/derivative information where available, spatial and temporal refinement studies, and checks against source-native data. Cached scene time coverage must include the needed past or return `HISTORY_UNAVAILABLE`; extension by stationarity or a specified background is allowed only when it is part of the model.

Each integrator stage must locate the correct spacetime patch or remain in a patch where the approximation is valid. Specify how steps are split or rejected at reconstruction boundaries, how rejected trials and dense output are handled, and how boundary ties guarantee progress. Straight-ray voxel traversal is not sufficient for a curved trajectory. Hull intersection must examine the integrated segment against the hull worldtube, not just its endpoints or its position at camera time.

These are missing contracts, not reasons to prohibit adaptive stepping. Correct handling of patch changes and reconstruction smoothness determines which stepping strategy is appropriate.

## 7. P2: physical light cones are not a general cache invalidation rule

**Confidence: 9/10.** Evidence: line 103, “Light-cone-bounded invalidation applies to physically evolved metrics (mergers, bubble collapse)”.

The restriction to evolved metrics is an improvement, but is still too broad. Physical disturbances have causal domains of dependence. Cached coordinate components depend additionally on the evolution formulation, gauge, interpolation stencils and any constraint solves. Numerical-relativity gauge modes can propagate outside the physical light cone without carrying superluminal physical information. This occurs in concrete BSSN formulations. [Brown et al., Turduckening black holes](https://arxiv.org/abs/0809.3533). Elliptic gauge/constraint treatments can introduce nonlocal dependencies. [Gundlach and Martín-García](https://arxiv.org/abs/gr-qc/0604035).

**Recommendation:** invalidate from explicit source revisions and known computational dependencies. Imported history should normally be treated as immutable chunks; new source output appends or replaces versioned chunks. Enable causal update pruning only for a particular evolution backend that supplies a conservative dependency bound, including numerical stencil and gauge effects. Invalidation does not generate the new metric: an evolution solver or supplied history still has to provide it.

A slider edit creating a new candidate metric correctly defines a new revision. Compact support can later permit local cache rebuilding, including a halo for reconstruction dependencies, without invoking physical signal propagation.

## 8. P2: the memory and latency claims need an actual payload and build model

**Confidence: 10/10 for accounting and API limits; throughput remains unmeasured.** Evidence: line 105, “at most 256 MB of GPU buffers (the WebGPU default maximum buffer size)” and “a rebuild of at most 100 ms”.

For a symmetric 4-metric, a complete sample containing all first and unique second partial derivatives has:

```text
10 metric components
10 × 4  first partial derivatives
10 × 10 symmetric second partial derivatives
= 150 f32 scalars = 600 bytes per 4D sample
```

Stationary data still takes 400 bytes per sample if all spatial derivatives through second order are stored. A 256 MiB payload fits approximately 447,392 full 4D samples, before topology, sharing indices, padding, ghost regions, interpolation coefficients, allocator state or staging buffers. A naive cell carrying sixteen unshared full corner samples takes 9,600 bytes, allowing about 27,962 cells before overhead. These are accounting examples for the stated payload, not an assertion that corner duplication is required. Compression, shared samples and derived derivatives can change the result substantially.

WebGPU's core default `maxBufferSize` is 256 MiB **per buffer**, not a promised aggregate residency budget; the default `maxStorageBufferBindingSize` is 128 MiB. A large buffer does not automatically imply it can be exposed as one storage binding. Request supported limits deliberately or split bindings, and handle allocation failure. [W3C WebGPU limits](https://www.w3.org/TR/webgpu/#limits).

**Recommendation:** separate the integration payload from optional curvature diagnostics where the reconstruction permits it. Benchmark an explicit byte layout, node count, temporal span and scene. Include old/new tree residency and scratch memory in the peak budget. Measure full edit-to-visible-result latency, not merely the sampling dispatch.

Adaptive rebuilding is generally a pipeline: estimate error, tag/refine/coarsen, allocate/compact, generate samples or coefficients, resolve interfaces, validate, then publish. A fixed preallocated topology can make a slider refresh much simpler, but then topology changes and capacity overflow need their own path. GPU compute moves work off the UI thread; it does not establish a 100 ms bound or prevent render starvation. Keep dispatches bounded and benchmark under rendering load.

Candidate layouts should include contiguous bricks with per-brick temporal intervals, the proposed per-cell time hierarchy, and direct evaluation of generators. Layout choice should be made at matched image/path accuracy, not just matched nominal resolution.

## 9. P1: publish complete metric revisions atomically

**Confidence: 9/10.** Evidence: line 105 rebuilds on slider edits while supporting live rendering and fallback; lines 87 and 95 require progressive output and inverse fitting. No revision-lifetime rule is described.

An edit can arrive while a multi-dispatch frame or long ray is still using the old tree. Updating payloads or topology in place can make a single ray traverse two different candidate spacetimes. Progressive accumulation can combine different metrics. An inverse fitter can score a stale frame against new parameters. These failures are especially dangerous because they can look like temporal optical effects.

**Recommendation:** queries bind to an immutable scene/metric revision. Build a new revision separately, then publish a complete topology-plus-payload bundle. A continued ray must finish against its original revision or restart; it must never silently switch. Invalidate image accumulation and diagnostic caches on relevant revisions. Coalesce slider updates and cancel obsolete builds. Record the revision in images, probes and fit results.

Distinguish physical time within one metric from editor revision changes. The full old/new/scratch residency must be counted in finding 8. On capacity failure, preserve the last valid revision with an explicit stale indicator, use an approved evaluator fallback, or return a numerical failure. Do not silently mix approximations or score a partial build.

## 10. P1: test temporal adaptivity before committing to the production structure

**Confidence: 10/10.** Evidence: lines 105 and 117–121: static Schwarzschild/Kerr benchmark rows precede the first sampled lobe; the moving-bubble row and populated time levels are deferred to milestone 4.

The static harness is correctly first. However, static fields cannot exercise independently refined time intervals, temporal seams, history exhaustion or moving-coordinate equivalence. A constant-velocity bubble evaluated only in comoving coordinates also avoids the very temporal mechanism that needs validation.

**Recommendation:** before making the hierarchy a production dependency, add a small dynamic analytic manufactured case, such as a smooth compact shift pulse with known derivatives. Evaluate it directly in f64 and through the sampled backend. Force crossings of unequal temporal levels and spatial coarse-fine faces. Run constant-velocity cases both in lab coordinates, where the field moves, and in comoving coordinates, where it is time-independent, with matching transformed observers and sources. This is a backend proof, not a demand to build the full milestone-4 showpiece early.

Use at least three refinement levels to measure observed convergence, with integration tolerance tightened independently. Define acceptance before tuning the test, including travel time and frequency errors. The proposed 0.5-pixel image threshold is a possible provisional visual gate, not an adequate numerical contract by itself; critical-region masks must be declared and bounded rather than expanded to hide errors.

## Recommended minimum architecture

```text
metric specification / immutable imported history
                    │
          source evaluator + revision + domain/chart
                    │
         ┌──────────┴──────────┐
         │                     │
 direct f64 reference    sampled reconstruction builder
         │                     │
         │              immutable validated field
         │                     │
         │             ┌───────┴────────┐
         │        CPU evaluator     GPU evaluator
         │             │                │
         └─────────────┴────────────────┘
          matched rays / images / diagnostics / convergence
```

The query contract needs a declared coordinate basis, units, source revision, domain, derivative-consistent values and numerical status. The index locates the reconstruction; it does not independently define Christoffels, physical causality or energy cost. Build and test the reconstruction first on a simple mesh, then add spatial and temporal adaptivity behind the same interface. Do not require all possible metric families to be analytic; do not require all analytic families to pass through the cache.

## Verification plan and failure map

No project tests currently exist. The following are proposed gates, not passed tests.

```text
source -> reconstruction
  [GAP] same-field derivatives and inverse consistency
  [GAP] signature/conditioning throughout a patch
  [GAP] spatial + temporal interface traces
          -> query/chart transition
  [GAP] coordinate precision and tensor transformations
  [GAP] domain/history errors distinct from physical outcomes
          -> integration -> observable
  [GAP] thin wall/pulse and curved segment intersections
  [GAP] independent reference and resolution convergence
          -> live publication / fit
  [GAP] rapid edits, continued rays and stale results
  [GAP] bounded build, peak memory and fallback
```

| Gate | Setup and required observation | Silent failure prevented |
|---|---|---|
| G1: reconstruction | Compare returned derivatives to derivatives of the actual interpolant at random interior points and faces; check inverse residuals | Image and energy overlay describe different geometries |
| G2: validity | The ±2 shift example, very small lapse, anisotropic positive spatial metric, overflow and unresolved cells | Valid nodes conceal invalid interiors; resources mistaken for physics |
| G3: seams | Exact polynomial manufactured fields; random face times and positions; rays crossing fine/coarse interfaces in both directions | Lensing or energy artifacts follow the mesh |
| G4: coordinates | Minkowski in Cartesian and a nontrivial smooth coordinate chart; large origins; spatial and time rebasing | False forces, false curvature, lost position/time precision |
| G5: dynamic history | Smooth shift pulse, unequal time intervals, exact boundaries, exhausted history, moving hull | Wrong retarded state or missing history becomes sky/capture |
| G6: integration | Thin support between large trial steps; grazing boundaries; rejected steps; curved segment crossing a thin hull | Missed metric support or hull; non-progress loops |
| G7: reference independence | Direct f64 vs sampled f64 vs quantized CPU vs GPU, at three mesh resolutions and independent ODE tolerances | Shared model error passes the diff heatmap |
| G8: stationarity | Same constant-velocity metric in lab/comoving coordinates with transformed camera/emitter; then a moving bubble plus fixed background | Illicit removal of time dependence |
| G9: revisions | Rapid edits while multi-dispatch rays run; cancel/refill; fit result arrives late | Hybrid spacetime, stale accumulation or incorrect loss |
| G10: resource behavior | Adapter with default limits; capacity overflow; source without analytic fallback; simultaneous build/render | Crashes, frozen UI or unlabeled degraded results |

For G1–G8, define dimensional scaling and observable tolerances in the benchmark fixtures, then require convergent behavior. Do not claim one universal numerical tolerance across all units, camera configurations and near-critical rays. For G9–G10, require exact revision/status behavior as well as measured latency and peak allocation. Re-evaluate fitted candidates at finer resolution and the direct/source reference where available, so optimization cannot exploit reconstruction artifacts.

## Implementation tasks proposed by this review

These are recommendations, not approved changes to the source design. The sequence matters more than an unsupported effort estimate for numerical research.

- [ ] T1 (P1, findings 1–3, 5): write the reconstruction and coordinate contract, including signature-preserving representation and spatial/temporal interface rules. Verify with G1–G4.
- [ ] T2 (P1, findings 4, 10): build a direct f64 versus sampled f64 numerical spike, including a genuinely time-dependent analytic case. Verify with G5, G7 and G8 before freezing the tree layout.
- [ ] T3 (P1, findings 6, 9): specify domain/status handling, curved-step transitions and immutable revision ownership. Verify with G5, G6 and G9.
- [ ] T4 (P2, finding 8): compare explicit GPU layouts at matched accuracy, with all allocation/build costs included. Verify with G10 and complete edit-to-frame timing.
- [ ] T5 (P2, finding 7): replace generic light-cone invalidation with revision/dependency rules; leave solver-specific causal pruning conditional on a supplied dependency contract.

Proposed implementation is sequential until the numerical contract and CPU spike stabilize. GPU packing and the independent reference fixtures can then be developed independently against that contract. No parallel agents were run during this review.

## Scope and existing work

What already exists locally: the design and research notes, not a renderer. Reuse the design's analytic provider, f64 reference, benchmark separation and explicit non-GR layers. The primary sources above establish useful mathematical and AMR foundations; none establishes this exact independent-per-cell 4D/WebGPU implementation as a ready-made solution.

Not in scope for this review: UAP witness accuracy, the routing shell's cloaking claims, plasma/fluid physics, UI visual design, metric-compiler library choice, deployment, and building an Einstein-equation solver. They do not need to be resolved to test this backend's numerical contract. A general manifold atlas and solver-specific causal invalidation can be implemented later, while their required metadata and capability limits should be declared now.

The existing reviewer-concerns section already notices the storage-binding limit and `Numerical`/`Sampled` ambiguity. This review adds the interpolation counterexamples, independent-reference requirement, coordinate/revision contracts, and temporal proof gate. Choose whether `Numerical` is a source-native reference provider or an ingestion path; either can work if its relationship to `Sampled` and its uncertainty are explicit.

## Evidence and completion

Four arithmetic witnesses and payload accounting are reproducible with:

```bash
python3 .context/reviews/tree-counterexamples.py
```

These verify failure modes of possible implementations; they do not benchmark the unbuilt tree. Browser throughput, the 100 ms rebuild target, choice of reconstruction basis and best GPU hierarchy remain unmeasured. Primary-source checks and the executable witnesses support the review; no independent external reviewer or agent was run.

Review status: **DONE_WITH_CONCERNS**. Ten findings: six architecture findings (1, 2, 3, 5, 6, 7), one lifecycle/code-contract finding (9), two validation findings (4, 10), and one performance/resource finding (8). Ten proposed verification gates. The original design was not edited. Recommendations remain open rather than being recorded as accepted architecture decisions.
