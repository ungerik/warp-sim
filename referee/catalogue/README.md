# Catalogue of Spacetimes: Schwarzschild transcription

These are static symbolic fixtures transcribed from T. Müller and F. Grave, *Catalogue of
Spacetimes*, [arXiv:0904.4184v3](https://arxiv.org/abs/0904.4184v3) (4 Nov 2010). v3 was the
latest arXiv version on 2026-10-18. The PDF has SHA-256
`13c6633f85a03bb11ea8e0f0ed63af9d55e4985bfb8e765d02e97ad5f9639e2d`.

| File | Contents |
|---|---|
| [`schwarzschild.json`](schwarzschild.json) | Transcription, plus derived Kerr-Schild charts (clearly separated) |
| [`check_catalogue.py`](check_catalogue.py) | SymPy checker; exits 1 on any mismatch |

## What was transcribed

The transcription is exactly as printed, with ϑ → `theta` and ϕ → `phi`:

| Chart | Section, page | Equations | Content |
|---|---|---|---|
| Schwarzschild coordinates (t, r, ϑ, ϕ) | 2.2.1, p. 18 | 2.2.1, 2.2.2a-c | Line element, metric components (read off 2.2.1), 9 Christoffel symbols |
| Ingoing Eddington-Finkelstein (v, r, ϑ, ϕ) | 2.2.4, p. 22 | 2.2.35-2.2.38c | Coordinate change cv = ct + r + r_s ln(r − r_s), line element, metric tensor, 11 Christoffel symbols |

Each Christoffel entry has these fields:

- `upper`, `lower`: the indices of Γ^upper_{lower0 lower1}, upper index first, with the lower
  pair in the printed order;
- `equation`: the equation number;
- `printed`: the printed form, in Unicode;
- `sympy`: a SymPy-parsable string that keeps the printed structure.

The catalogue lists only non-vanishing symbols, one per symmetric lower pair. The checker
verifies that every unlisted symbol is zero.

**Eddington-Finkelstein charts.** The catalogue prints only the *ingoing* chart, and only in the
advanced null coordinate v. It has no outgoing (retarded u) chart and no time-coordinate
(Kerr-Schild) form. The project's metric is Cartesian Kerr-Schild,
g = η + (2M/r) l⊗l, with l_μ = (1, ±x/r, ±y/r, ±z/r). So `schwarzschild.json` also has a
`derived_charts` section. It is **not** from the catalogue: it states each coordinate change and
the checker verifies it against the transcription.

| Derived chart | Map to catalogue coordinates | Line element |
|---|---|---|
| Ingoing Kerr-Schild, spherical (T, r, ϑ, ϕ) | v = T + r/c, i.e. T = t + (r_s/c) ln(r − r_s) | −(1 − r_s/r) c² dT² + 2 (r_s/r) c dT dr + (1 + r_s/r) dr² + r² dΩ² |
| Outgoing Kerr-Schild, spherical | v = −T + r/c (time reversal; with retarded c·u = ct − r − r_s ln(r − r_s), T = u + r/c = t − (r_s/c) ln(r − r_s)) | −(1 − r_s/r) c² dT² − 2 (r_s/r) c dT dr + (1 + r_s/r) dr² + r² dΩ² |
| Ingoing Kerr-Schild, Cartesian (T, x, y, z) | the spherical map composed with r = \|x\|, ϑ = acos(z/r), ϕ = atan2(y, x) | diag(−c², 1, 1, 1) + (r_s/r) l⊗l, l_μ = (c, x/r, y/r, z/r) |
| Outgoing Kerr-Schild, Cartesian | same, with v = −T + r/c | same form, with l_μ = (c, −x/r, −y/r, −z/r) |

With c = 1 and r_s = 2M, the Cartesian rows are the project's ingoing and outgoing metrics.

## Conventions

- **Signature.** The catalogue's convention is +2 (Sec. 1.2, p. 2). The line elements are written
  −(1 − r_s/r) c² dt² + …, so the signature is (−,+,+,+), the same as this project. No sign
  flips are needed.
- **Constants.** c and G are kept, with r_s = 2GM/c². For the project's units
  (G = c = M = 1), substitute `c = 1, r_s = 2`.
- **Christoffel symbols.** Γ^μ_{νλ} = ½ g^{μρ}(g_{ρν,λ} + g_{ρλ,ν} − g_{νλ,ρ}) (Eq. 1.3.3).
  This is the usual convention, with the upper index first.
- **Unit remark.** Eq. 2.2.35 takes the log of a dimensional quantity, ln(r − r_s). It differs
  from r_s ln(r/r_s − 1) by a constant, and the metric is unaffected.

## Running the checker

```sh
referee/.venv/bin/python referee/catalogue/check_catalogue.py   # needs only sympy; ~4 s
```

For each transcribed chart, the checker does two things:

1. It checks that the line element equals Σ g_{μν} dx^μ dx^ν of the transcribed components.
2. It recomputes all 40 Christoffel symbols with SymPy, then simplifies (computed − transcribed)
   to 0. That covers the listed symbols and confirms the unlisted ones are zero.

For each derived chart, it also does two things:

1. It checks that the stated metric is the pullback of catalogue Eq. 2.2.37 under the stated map.
2. It transforms the transcribed Eq. 2.2.38 symbols with the full tensor law (including the
   second-derivative term) and compares them with symbols computed directly from the derived
   metric.

Spherical charts are checked symbolically. Cartesian charts are checked in exact arithmetic,
with c and r_s kept symbolic, at five integer points with integer radius.

**Errata.** If an entry carries an `erratum: {sympy, evidence}` field, the checker uses the
corrected form. It also requires the printed form to fail, so an unnecessary erratum is
reported as an error.

## Result (sympy 1.14.0)

All 20 transcribed symbols match: 9 from Eq. 2.2.2 and 11 from Eq. 2.2.38. The unlisted symbols
vanish (31 and 29), and both line elements agree with their metric components. All four derived
Kerr-Schild charts are consistent with the catalogue. **No errata were found.**

To confirm the checker actually catches errors, each of these corruptions was run on a copy and
made it exit 1:

- a sign flip in Γ^v_vv;
- a dropped Γ^r_vr;
- a wrong g_vr;
- a wrong derived map;
- a wrong l sign in the Cartesian outgoing chart;
- an unnecessary erratum.

A valid erratum on a deliberately misprinted entry passes.

## Not transcribed

The same pages also contain:

- partial derivatives of Γ (2.2.3, 2.2.39);
- Riemann components (2.2.4, 2.2.40);
- tetrads;
- the pseudo-Cartesian Schwarzschild metric (2.2.2, Eq. 2.2.18), which prints no Christoffel
  symbols;
- isotropic, Kruskal-Szekeres, tortoise, Painlevé-Gullstrand and Israel charts (2.2.3, 2.2.5-2.2.8).

These can be added in the same format if needed.
