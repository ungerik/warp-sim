# External symbolic oracles for metric / Christoffel verification — findings

Legend: Effort S/M/L = integrating as a CI check. "Alcubierre symbolic f" = can you leave the shape function f(r_s) as an undefined function?

## 1. SageManifolds (SageMath)
- Differential-geometry layer of SageMath; Python API. `PseudoRiemannianMetric` offers `christoffel_symbols(chart)`, `christoffel_symbols_display(only_nonzero=…)`, `riemann()`, `ricci()`, `ricci_scalar()`, `inverse()`, components set via `g[0,0] = …`; results are symbolic expressions (`.expr()`), switchable to SymPy via `M.set_calculus_method('sympy')`, `latex(...)` works on any object — https://doc.sagemath.org/html/en/reference/manifolds/sage/manifolds/differentiable/metric.html
- Built-in examples: Schwarzschild, Kerr, Kerr-Newman, RN, de Sitter, FLRW, TOV… — **no Alcubierre or Morris-Thorne** notebook on the official examples page — https://sagemanifolds.obspm.fr/examples.html (a 2025 warp-drive thesis ships SageManifolds code in an appendix: https://arxiv.org/pdf/2508.20348)
- Arbitrary `function('f')(t,x,y,z)` is supported by Sage's symbolic ring, so time-dependent metrics with symbolic f are fine (standard Sage; FLRW notebook uses a(t)).
- Latest: SageMath 10.10 (28 Sep 2026); 11.0 betas in progress — https://github.com/sagemath/sage/releases
- Licence: distribution is GPL-3.0-only; the Sage library code is GPL-2.0-or-later — https://raw.githubusercontent.com/sagemath/sage/develop/COPYING.txt
- Install: multi-GB conda/binary; lighter: pip-installable fork **passagemath** (`passagemath-symbolics` "provides … differential geometry (SageManifolds)"), GPLv2+ — https://github.com/passagemath/passagemath
- Use: external process in CI (or one-off golden generation); never link. Effort: **M** (install weight), output as JSON via `str(expr)`/`._sympy_()` is easy.

## 2. EinsteinPy (Python, MIT) — effectively dormant
- `einsteinpy.symbolic`: `MetricTensor(arr, syms, config)`, `ChristoffelSymbols.from_metric(g)` (config `"ull"`, first index upper; result is a SymPy Array via `.tensor()`), `RiemannCurvatureTensor`, `RicciTensor`, `EinsteinTensor`, `change_config` — https://raw.githubusercontent.com/einsteinpy/einsteinpy/main/src/einsteinpy/symbolic/christoffel.py
- Predefined: `AlcubierreWarp`, `Schwarzschild`, `Kerr`, `KerrNewman`, `ReissnerNordstorm`, `Minkowski*`, `DeSitter`, `AntiDeSitter`, `Godel`, `Ernst`, `JanisNewmanWinicour`, `BarriolaVilekin`, `BertottiKasner`, `BesselGravitationalWave`, `CMetric`, `Davidson` — no Morris-Thorne — https://raw.githubusercontent.com/einsteinpy/einsteinpy/main/src/einsteinpy/symbolic/predefined/__init__.py
- **Caveat**: `AlcubierreWarp` hard-codes the tanh shape function, `v` and `x_s` are plain symbols (not functions of t), and `r_s = sqrt((x-x_s)**2 + y + z)` — missing squares on y, z. Do not use it as a golden reference without fixing — https://raw.githubusercontent.com/einsteinpy/einsteinpy/main/src/einsteinpy/symbolic/predefined/alcubierre_warp.py
- Last PyPI release 0.4.0, 5 May 2021, `requires_python>=3.7`, `sympy>=1.1` — https://pypi.org/pypi/einsteinpy/json ; last commit on main 18 May 2024 — https://github.com/einsteinpy/einsteinpy/commits/main
- Install: `pip install einsteinpy` (also conda-forge, apt) — https://github.com/einsteinpy/einsteinpy
- Use: still usable as a thin SymPy wrapper (you supply the metric array yourself); you can `sympy.lambdify` the array. Effort **S**, but treat as unmaintained; a generic SymPy script (item 4/own code) gives the same thing without the dependency.

## 3. OGRePy (Python) / OGRe (Mathematica), Barak Shoshany — MIT
- OGRePy: object-oriented tensor calculus on SymPy; `Metric(coords=…, components=…)` then built-in Christoffel, Riemann, Ricci, Einstein, Weyl, Kretschmann, curve Lagrangian; `components()` returns a SymPy `Array` (so `lambdify` is trivial), `line_element()` a SymPy expr; TeX export of components (matrix or unique non-zero list) and Mathematica-format export; no JSON. Alcubierre, Schwarzschild, FLRW (time-dependent a(t)) are worked examples with f kept as a function — https://github.com/bshoshany/OGRePy
- v2.0.0 released 2026-05-11; requires Python 3.14+, SymPy >= 1.14, ipykernel (Jupyter-oriented, but importable) — https://pypi.org/pypi/OGRePy/json
- OGRe (Mathematica): MIT, v2.0.0 (2026-05-02); `TNewMetric`, `TExport`/`TExportAll`/`TImport` (Mathematica Association `.m` files, no JSON); Alcubierre is a documented user-defined example — https://github.com/bshoshany/OGRe
- Use: OGRePy is the best-maintained permissive Python oracle; CI job `pip install OGRePy`, build metric from your exported SymPy string, compare Christoffels symbolically (`simplify(a-b)==0`) or numerically. Effort **S–M** (Python 3.14 requirement is the main friction).

## 4. sympy.diffgeom (BSD-3-Clause, part of SymPy)
- `metric_to_Christoffel_1st/2nd(expr)`, `metric_to_Riemann_components`, `metric_to_Ricci_components`; metric given as sum of `TensorProduct(dx_i, dx_j)` of a `CoordSystem`'s base one-forms; returns nested arrays in the chart's canonical basis — https://docs.sympy.org/latest/modules/diffgeom.html
- Coordinates are ordinary symbols, so time dependence and `Function('f')(...)` work; no built-in metric library; no Einstein tensor helper; simplification can blow up for poorly chosen charts (docs). Writing the 10-line Γ formula directly on a `sympy.Matrix` is simpler and avoids diffgeom's one-form plumbing (this is exactly what EinsteinPy/OGRePy/pystein do internally).
- Effort **S**; pip-only; the natural target for "export metric as SymPy, diff Christoffels at sample points via lambdify".

## 5. xAct (xTensor/xCoba, Mathematica)
- GPL ("distributed as free software under the GNU General Public License", version not stated on site); current 1.3.0, 29 Dec 2025; xCoba does component Christoffel/curvature via `MetricCompute` and `Christoffel[cd, PDchart]` — https://www.xact.es/ , https://xact.es/xCoba/ , https://groups.google.com/g/xact/c/4AUxvwbeJrM
- Needs a Mathematica licence; no headless free runtime in CI (Wolfram Engine free tier is for dev use only — verify terms). Export via TexAct (TeX) or `Export` to JSON by hand. Effort **L**; one-off golden generation only.

## 6. Cadabra2 (GPL-3.0)
- Field-theory CAS, Python-programmable, TeX-like input; component computations work by giving metric components as substitution rules and `evaluate(ch, rules, rhsonly=True)`, round-tripping through SymPy; Schwarzschild notebook computes Christoffel, Riemann, Ricci, Kretschmann — https://cadabra.science/notebooks/schwarzschild.html ; licence https://cadabra.science/license.html ; 2.6.0 (14 Oct 2026) adds pip and Debian packages — https://cadabra.science/
- Suitable but roundabout for plain component Christoffels (its strength is abstract index algebra); undefined f(r,t) in rules should work (not demonstrated). Effort **M**; external process only.

## 7. Rust
- **symbolica** 3.0.1 (29 Sep 2026), crates.io licence "non-standard": source-available; free only for non-affiliated hobbyists / one-core academic use; "Server or CI use requires a separate quote"; no distribution of modified versions; cannot be used as an oracle for a "Competing Product" — https://crates.io/api/v1/crates/symbolica , https://symbolica.io/license/ , https://raw.githubusercontent.com/symbolica-dev/symbolica/main/License.md . **Not usable** in an open-source CI.
- **gravica** (Python on Symbolica, MIT, 0.1.1, Mar 2026): Christoffel→Einstein/Weyl chain, built-ins Minkowski/Schwarzschild/Kerr/FLRW/RN/dS/AdS/Gödel — inherits Symbolica's runtime licence — https://pypi.org/pypi/gravica/json
- **autograv** 0.1.2 (Aug 2026, MIT): numeric Christoffel/Riemann/Ricci/Einstein via forward-mode AD on a user `MetricField`; built-ins Minkowski, Schwarzschild, spherical polar. Useful as an independent *numeric* cross-check crate you could link (MIT) — https://docs.rs/autograv
- **tensor-calc** 0.1.3 (Sep 2025, MIT OR Apache-2.0): claims "symbolic Einstein equation solver", 1.4% documented, no user-metric Christoffel API shown — not credible as an oracle — https://docs.rs/tensor-calc
- General CAS crates: **egg** 0.11.0 (MIT, e-graphs, not a CAS) — https://crates.io/api/v1/crates/egg ; **feanor-math** 3.6.1 (MIT, number theory/rings, no calculus) — https://crates.io/api/v1/crates/feanor-math ; **cas-rs** 0.2.0 (MIT, "CalcScript" REPL, early) — https://crates.io/api/v1/crates/cas-rs ; **symbolic_expressions** 5.0.3 (2017, MIT/Apache, S-expression parser only) — https://crates.io/api/v1/crates/symbolic_expressions ; **rsymbol**: not on crates.io (404). No Rust symbolic-Christoffel crate exists; keep the symbolic side in Python/Sage.

## 8. Julia
- No maintained registered package computes Christoffels from a `Symbolics.jl` metric. **SymbolicTensors.jl** (MIT, SymPy.jl backend, 59 commits, "Rough TODO", no releases) shows a Christoffel example — https://github.com/rjrosati/SymbolicTensors.jl ; **XAct.jl** (sashakile, 2026 docs, licence/version unstated, abstract-index focus) — https://saxa.xyz/XAct.jl/notebooks/basics/ ; Tensorial.jl/Einstein.jl are numeric/PDE tools.
- **Gradus.jl** (GPL-3.0; moved to Codeberg) computes Christoffels numerically by ForwardDiff from `metric_components`; has Kerr, Morris-Thorne, Johannsen, Kerr-Newman; static axisymmetric API, "subject to rapid breaking changes" — https://github.com/astro-group-bristol/Gradus.jl , https://astro-group.codeberg.page/Gradus.jl/dev/custom-metrics , https://arxiv.org/pdf/2510.15049 . Numeric cross-check only; GPL => external process. Effort **M–L**.

## 9. Others
- **Catalogue of Spacetimes** (Müller & Grave, arXiv:0904.4184 v3, 4 Nov 2010, arXiv non-exclusive licence): gives, per metric, closed-form metric components, **Christoffel symbols explicitly**, partial derivatives of Γ, Riemann/Ricci/Weyl/Kretschmann (for most), local tetrads, Euler-Lagrange. Includes **2.3 Alcubierre Warp** (Γ in terms of f, f_t, f_x, f_y, f_z, v_s(t) — i.e. valid for a generic shape function, derivatives of tanh f given separately) and **2.16 Morris-Thorne**, plus Schwarzschild (8 charts), Kerr (BL), Kottler, Gödel, FLRW, dS, TaubNUT, etc. Signature +2, keeps c and G. Excellent static golden source (transcribe into test fixtures; Alcubierre's Riemann/Ricci only in the Maple sheet) — https://arxiv.org/abs/0904.4184
- **GraviPy** (BSD, SymPy): last release 0.2.0, 25 Sep 2019; repo has 1 commit — dead — https://pypi.org/pypi/GraviPy/json , https://github.com/wojciechczaja/GraviPy
- **pytearcat** (GPL-3.0, 0.0.8, 21 Oct 2024; SymPy or Giac core; Christoffel/Riemann/Ricci/Einstein modules) — https://pypi.org/pypi/pytearcat/json
- **PyGRO** (GPL-3.0, 1.0.3, 30 Apr 2026, SymPy): `Metric(name, coordinates, line_element=str, …)`, `Metric.Christoffel()`, `g`, `g_inv`; compiles symbolic metrics with SymPy `autowrap` (C), "auxiliary functions approach" lets f be a numeric Python callable plus user-supplied partials — https://pypi.org/pypi/pygro/json , https://rdellamonica.github.io/pygro/create_metric.html
- **pystein** (MIT, sympy.diffgeom-based, `christoffel_symbol_component(i,j,k,g)`, small/unversioned) — https://github.com/JWKennington/pystein
- **GRTensorIII** (Maple 2015+, v2.8 Oct 2023): custom "free of charge" licence, authors retain all rights, redistribution only with notice — not OSS — https://raw.githubusercontent.com/grtensor/grtensor/master/License
- **Maxima ctensor** (GPL; Maxima 5.50.0, 17 Aug 2026): `cmetric()`, `christof(mcs)`, `riemann`, `ricci`; note Γ index ordering differs from texts — https://maxima.sourceforge.io/versions.html , https://flex.phys.tohoku.ac.jp/texi/maxima/maxima_29.html
- Web calculators (iTensor, Wolfram Function Repository `ChristoffelSymbols`): fine for one-off checks, not CI — https://resources.wolframcloud.com/FunctionRepository/resources/ChristoffelSymbols/

## Summary table

| Tool | Lang | Licence | Alcubierre built-in | Symbolic f(r_s), t-dependent | CI fit | Effort |
|---|---|---|---|---|---|---|
| SageManifolds | Python/Sage | GPL-3 dist / GPL-2+ lib | no (user-defined) | yes | ext. process, heavy | M |
| EinsteinPy | Python | MIT | yes, but buggy | yes if you build metric yourself | dormant | S |
| OGRePy | Python | MIT | example, not preset | yes | good (py3.14) | S–M |
| sympy.diffgeom / plain SymPy | Python | BSD-3 | no | yes | best | S |
| xAct | Mathematica | GPL | no | yes | one-off | L |
| Cadabra2 | Python/C++ | GPL-3 | no | likely | ext. process | M |
| Symbolica/gravica | Rust/Python | source-available, CI needs quote | Kerr yes, Alcubierre no | n/a | **avoid** | — |
| autograv | Rust | MIT | no | numeric only | linkable numeric check | S |
| Gradus.jl | Julia | GPL-3 | no (Morris-Thorne yes) | numeric AD | ext. process | M–L |
| Catalogue of Spacetimes | PDF | arXiv licence | **yes** + Morris-Thorne | Γ given for generic f | static fixtures | S |

## Recommendation
1. Static golden fixtures: transcribe Christoffels for Schwarzschild, Kerr, Alcubierre (generic f), Morris-Thorne from the Catalogue of Spacetimes (mind +2 signature and c, G).
2. CI symbolic oracle: export each metric as a SymPy expression string; a Python job (BSD/MIT stack: SymPy, optionally OGRePy) recomputes Γ/Riemann/Ricci/Einstein, `lambdify`s them, and compares against the Rust f64 oracle at sample points via JSON. Keep `Function('f')(r_s)` symbolic and substitute a concrete f only at evaluation.
3. Optional independent numeric check inside Rust: autograv (MIT, AD-based).
4. Run SageManifolds/Cadabra/xAct only as out-of-process or one-off cross-checks because of GPL/proprietary hosts; do not use Symbolica in an open-source CI.