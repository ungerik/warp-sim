# Bruneton Schwarzschild tables: node samples

Samples taken at exact texels from the two precomputed tables of Eric Bruneton's
[black_hole_shader](https://github.com/ebruneton/black_hole_shader) (paper:
[arXiv:2010.08735](https://arxiv.org/abs/2010.08735)), BSD-3-Clause. The licence notice is
in `LICENSE`. The data comes from upstream commit `e72b3f293409893a6fa25528b29572c96fc57f57`.

| File | Contents |
|---|---|
| `deflection_samples.json` | 468 nodes of `deflection.dat` (512 x 512): 36 columns x 13 rows |
| `inverse_radius_samples.json` | 120 nodes of `inverse_radius.dat` (64 x 32): 20 columns x 6 rows |
| `make_samples.py` | Regenerates both files from the `.dat` tables. Its `CONVENTIONS` dict is the source of the `conventions` object. |
| `LICENSE` | Upstream BSD-3 notice, verbatim |

Each JSON file starts with a `conventions` object giving the definitions, mappings, units, upstream
commit, table SHA-256, generation steps and agreement statistics. Each sample has three parts:

- the table indices `i`, `k`;
- the node parameters, in Bruneton units (`bruneton_units`) and in M = 1 units (`m_units`);
- for each stored channel, the float32 bits, the exact decimal of the float32 (`stored`), an
  mpmath `reference`, and `abs_err` / `rel_err`.

## Units

Bruneton uses r_s = 2GM/c² = 1 and c = 1. This project uses G = c = M = 1, so r_s = 2. The
conversions are:

- r = 2 r_B, b = 2 b_B = 2/e, u_M = 1/r = u_B / 2
- t_M = 2 t_B
- angles are unchanged

Bruneton's orbit equation is (du/dφ)² = e² − u²(1 − u) with u = r_s/r and e = r_s/b. With M = 1
it reads (du/dφ)² = 1/b² − u² + 2u³.

## What `deflection.dat` stores

The tables are **not committed upstream**. They are written by
`black_hole/preprocess/preprocess_main.cc` (`SaveTexture`, lines 49-68). The format is
little-endian float32 with a header `[NX, NY]` (stored as floats), followed by two floats per
texel at offset `2*(i + k*NX) + 2`.

Each texel holds `[Δ (rad), t]`. The deflection is

    Δ(e, u) = φ(u) − atan2(u, du/dφ)

(`functions.cc:113`; Algorithm 1 at `paper.tex:333-334`). It is taken along the ray that comes
from infinity (u = 0 at φ = 0, du/dφ = e) and is evaluated on its **incoming branch**
(du/dφ ≥ 0). That branch runs from infinity to the first apsis or to the horizon.

Geometrically, in the coordinate plane (x, y) = (r cos φ, r sin φ), the incoming ray has asymptote
y = b and travels towards −x. Its coordinate tangent direction at radius r is χ = π + Δ. So Δ ≥ 0
is the rotation of the coordinate tangent towards the hole, accumulated between infinity and r.

- **Coordinate angle.** Δ is a coordinate angle. A static observer at finite r measures a
  different angle; the two agree as r → ∞.
- **Kerr-Schild.** Kerr-Schild coordinates share r, θ, φ with Schwarzschild coordinates; only the
  time coordinate differs. So Δ applies unchanged to the project's Cartesian Kerr-Schild oracle.
- **Total deflection.** For scatter columns, row k = 511 is the apsis. The infinity-to-infinity
  deflection is 2Δ(e, u_a) = 2φ_a − π. Darwin's exact formula gives the same quantity.
- **Ray tracer use.** A ray at r moving outward escapes rotated by Δ(e, u). A ray moving inward
  with e² < μ escapes rotated by 2Δ(e, u_a) − Δ(e, u). With e² > μ it is captured
  (`functions.glsl:357-364`).
- **Weak-field tail.** Δ(e, u) = 3u⁴/(8e³) + O(u⁵) in Bruneton units. In M = 1 units this is
  (3/4) b³/r⁴. Use it for the r_sky-to-infinity correction. It agrees with the quadrature to a
  relative 2e-8 at u_B = 1e-4.

### Grid

- **Columns.** For i = 0..511, set tex_u = i/511 and x = 1 − exp(−50 (tex_u − ½)²). Then
  e² = μ·x when tex_u < ½, else e² = μ/x, with μ = 4/27 (`functions.cc:86-94`; Appendix A at
  `paper.tex:737-745`). Columns 0-255 are scatter rays: e² runs from μ(1 − 3.7e-6) down to
  7.1e-6. Columns 256-511 are capture rays: e² runs from 3095 down to μ(1 + 3.7e-6).
- **Rows.** For k = 0..511, set v = k/511.
  - Scatter: u = u_a (1 − (1 − v)²), where u_a = ⅓ + ⅔ sin(⅓ asin(2e²/μ − 1)) (paper Eq. 9).
  - Capture: v = (√(2/3) ± √|u − 2/3|) / (√(2/3) + √(1/3)), with ± the sign of u − 2/3
    (`functions.glsl:171-179`).
- **Row k = 0** is u = 0, stored as exactly 0, and is not sampled.
- **Row k = 511** holds the state at the last Euler step before du/dφ < 0 (apsis) or u ≥ 1
  (horizon) (`functions.cc:107-111`). It is not an interpolated node.

### Time channel (secondary)

t is the Schwarzschild coordinate time (units r_s/c) since the ray crossed u = 0.01, which is
r = 200 M:

    t = ∫_{0.01}^{u} e dx / (x²(1 − x)√(e² − x²(1 − x)))

(`functions.cc:129-131`). The threshold is checked once per Euler step, which gives each column a
nearly constant offset of up to 0.1·e. That is about 0.013 on scatter columns and 2.7 on column
256. t diverges at the horizon. Do not use t as a coordinate-time referee.

## What `inverse_radius.dat` stores

Each texel holds `[u, t]`, where U(e, φ) = u(φ) is the inverse radius after the ray from infinity
has swept azimuth φ (`functions.cc:152-196`). For scatter rays this continues past the apsis
onto the outgoing branch. It is a plain Schwarzschild orbit quantity; only the grid is tuned for
the shader's accretion-disc lookups.

- **Columns.** e² = (1/tex_u − 1)/6 with tex_u = clamp(i/63, 0.001, 0.999). Columns 0 and 63
  are clamped.
- **Rows.** φ = (k/31)·φ_ub with φ_ub = (1 + e²)/(⅓ + 2e³).
- **Domain.** φ_ub stays at least 5.6% below the horizon crossing (capture) and below the
  outgoing asymptote (scatter) on all 64 columns, so every node is physical.
- **Unit blocks.** In this file, `u` and `r` in the unit blocks are the reference outputs. The
  inputs are e and φ.

## Accuracy: the stored deflections are good to about 1e-5, not float32 precision

Upstream builds the tables by integrating u'' = 3/2 u² − u with semi-implicit Euler at
dφ = 1e-5 (`functions.cc:100`, `:132-134`). It then interpolates linearly onto the nodes. The
paper says it uses "the Euler method" (`paper.tex:392`), and upstream's own tests accept 1e-3
(`functions_test.cc:58`).

To confirm the error comes from the integrator and not from a misread convention, I rebuilt the
generator with dφ = 1e-6 and 1e-7. That was done in a patched copy outside the repo; dφ = 1e-5
reproduces upstream bit for bit. The error falls 10× per decade, which is first-order convergence
to the mpmath reference:

| dφ | max abs error (rad) | median rel error (1386-node survey) |
|---|---|---|
| 1e-5 (upstream) | 2.50e-5 | 1.9e-5 |
| 1e-6 | 1.67e-6 | 1.8e-6 |
| 1e-7 | 7.4e-7 | 1.9e-7 |

Why the error is first order: semi-implicit Euler is leapfrog with du/dφ staggered half a step
behind u. So u is second-order accurate, and `inverse_radius.dat` matches to float32 precision.
But atan2(u, du/dφ) picks up a bias of about (dφ/2)·u²(1 − 3u/2)/(e² + u³). That predicts the
stored error within 10% at 75% of the sampled interior nodes. The worst errors are on
near-critical columns at rows 510-511.

Results for the committed samples, stored value minus mpmath reference:

| Channel | Samples | max abs err | max rel err | median rel err |
|---|---|---|---|---|
| Δ, all | 468 | 2.50e-5 rad | 3.3e2 (tiny Δ ≈ 1e-13 at row 1) | 7.9e-6 |
| Δ ≥ 0.1 rad | 235 | 2.50e-5 rad | 3.1e-5 | 5.8e-7 |
| t (deflection.dat) | 450 | 2.71 r_s/c | 2.8e-2 | 5.1e-5 |
| U (inverse_radius.dat) | 120 | 2.8e-8 | 5.5e-8 | 2.5e-8 |
| t (inverse_radius.dat) | 120 | 0.25 r_s/c | 6.5e-3 | 1.0e-4 |

How to use this in tests:

- **Stored Δ.** Use it as a coarse external referee: |Δ_oracle − stored| ≤ 3e-5 rad.
- **Tight checks.** The milestone-1 "relative 1e-6" check cannot be met against the stored
  values. Compare against the per-sample `reference` instead. It is an independent mpmath
  evaluation of the same definition at the same node.
- **Stored U.** It is accurate to float32 precision and can be used directly.

## Reference computation

The reference uses mpmath at 40 digits, computing φ(u) = ∫₀ᵘ dx/√(e² − x²(1 − x)) by two
independent methods:

- scatter: Carlson R_F (DLMF 19.29.4), cross-checked by tanh-sinh after x = u_a − s²;
- capture: tanh-sinh, cross-checked by Gauss-Legendre, both split at u = 2/3.

The two methods agree to 1.8e-17 relative. For U(e, φ), root-finding on φ(u) is cross-checked by
mpmath's Taylor ODE solver, with agreement of 3e-39. The reference also reproduces the 4th-order
weak-field series of the total deflection.

## Regenerating

```sh
git clone https://github.com/ebruneton/black_hole_shader ~/.local/src/black_hole_shader
cd ~/.local/src/black_hole_shader
git checkout e72b3f293409893a6fa25528b29572c96fc57f57
git submodule update --init submodules/dimensional_types    # 1bf62b699f91d380ae9cfe6516891a89af77186d
make output/black_hole/demo/deflection.dat                  # ~3 s; writes both tables
shasum -a 256 output/black_hole/demo/*.dat
# 1080f45a12fba81321771c2071f4a31795444b110833f61384a9bdf7d057c19d  deflection.dat
# 7fa22a9270e61f2842c97fb1a9398bcb13e1a965ad39b0f73169354a0d608b04  inverse_radius.dat

cd <repo>
python fixtures/bruneton/make_samples.py \
  --deflection ~/.local/src/black_hole_shader/output/black_hole/demo/deflection.dat \
  --inverse-radius ~/.local/src/black_hole_shader/output/black_hole/demo/inverse_radius.dat \
  --upstream-commit e72b3f293409893a6fa25528b29572c96fc57f57    # ~10 s, needs mpmath
```

- **Toolchain.** Built with Apple clang 21.0.0 on arm64. Rebuilding with `-ffp-contract=off`
  gives bit-identical tables, so FMA contraction does not affect them.
- **Upstream tests.** `make unit_tests` passes all 19 upstream tests.
