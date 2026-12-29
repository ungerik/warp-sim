# Symbolic referee

The metrics — compiled from a single symbolic definition to f64 Rust and f32
WGSL for Schwarzschild, Kerr, and the flat-slice warp bubbles
([`crates/metric/build.rs`](../crates/metric/build.rs)), and hand-written pairs
for the charged black holes, wormholes, and black bounce — are verified against
SymPy in a chain that terminates at published sources:

## Verification chain

1. **Published catalogue ([`catalogue/`](catalogue/README.md)):** Schwarzschild
   Christoffel symbols transcribed from the *Catalogue of Spacetimes* (Müller
   and Grave, [arXiv:0904.4184v3](https://arxiv.org/abs/0904.4184v3)), plus the
   Kerr-Schild charts derived from them.
   [`catalogue/check_catalogue.py`](catalogue/check_catalogue.py) verifies the
   transcription and the coordinate derivations symbolically.
2. **Metric definitions ([`metrics/`](metrics/)):** symbolic metric
   definitions checked independently of the build-time compiler in
   [`crates/metric-compiler`](../crates/metric-compiler).
   [`sympy_referee.py`](sympy_referee.py) checks each definition against its
   anchor, then evaluates the metric, inverse, Christoffel symbols, and
   geodesic acceleration at fixed sample points in 40-digit arithmetic (or the
   definition's `precision_digits`):
   - [`schwarzschild_kerr_schild.json`](metrics/schwarzschild_kerr_schild.json)
     must match the catalogue-derived Kerr-Schild charts.
   - [`kerr_kerr_schild.json`](metrics/kerr_kerr_schild.json), the spinning
     black hole ([Kerr 1963](https://doi.org/10.1103/PhysRevLett.11.237);
     [Visser 2007](https://arxiv.org/abs/0706.0622), eqs. 27-29), must equal the
     catalogue-derived Schwarzschild charts at a test point when the spin is
     zero. With spin, at another test point, it must drag space along with the
     rotation in both its ingoing and its outgoing form, and solve the vacuum
     Einstein equation: every component of its Ricci tensor stays below 10⁻¹⁸ in
     40-digit arithmetic.
   - The S4 page's warp bubbles
     ([`flat_slice_bubbles.json`](metrics/flat_slice_bubbles.json) and
     [`flat_slice_heart.json`](metrics/flat_slice_heart.json), Lazar's
     heart-shaped bubble beside a sphere) must match their ADM line element
     ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)². In the parameter set marked `alcubierre`,
     the metric must also match Alcubierre's line element and top hat
     ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)), lowered and
     rescaled by 2⁻²⁴ just as the Rust and WGSL implementations do. These are
     evaluated at 120 digits because SymPy differentiates `tanh` as `1 − tanh²`,
     which suffers cancellation at 40 digits deep inside a thin-walled bubble.
   - The warp voyage's bubble
     ([`flat_slice_comoving.json`](metrics/flat_slice_comoving.json)) is
     described in coordinates that travel with the ship, where the stars outside
     stream past at the constant shift −v_s
     ([Clark, Hiscock and Larson 1999](https://arxiv.org/abs/gr-qc/9907019)). It
     must match the same ADM line element, and is evaluated at 120 digits for the
     same reason: at 0.9 c, at 5 c, and flying obliquely faster than light with
     slowed clocks.
   - The charged black holes at rest
     ([`majumdar_papapetrou.json`](metrics/majumdar_papapetrou.json)) must have
     a harmonic potential, solve the Einstein-Maxwell equations with the
     electric potential 1/U, and reduce to the extremal Reissner-Nordström
     black hole when only one hole is present. See
     [Majumdar (1947)](https://doi.org/10.1103/PhysRev.72.390) and
     [Papapetrou (1947)](https://inspirehep.net/literature/4126) for the
     solution and [Hartle and Hawking (1972)](https://doi.org/10.1007/BF01645696)
     for its interpretation as several black holes at rest.
   - The wormhole page's two wormholes
     ([`wormhole_ellis.json`](metrics/wormhole_ellis.json) and
     [`wormhole_interstellar.json`](metrics/wormhole_interstellar.json)) must
     match ds² = −dt² + dl² + r(l)² dΩ² with Ellis's r(l)
     ([doi:10.1063/1.1666161](https://doi.org/10.1063/1.1666161)) and that of
     James et al. ([arXiv:1502.03809](https://arxiv.org/abs/1502.03809), eq. 5),
     pulled back to the Cartesian coordinates of one side, |x⃗| = ρ + |l|.
   - The hole-to-wormhole demo's black bounce
     ([`black_bounce.json`](metrics/black_bounce.json)) must match
     ds² = −f dt² + dl²/f + (l² + a²) dΩ² with f = 1 − 2m/√(l² + a²)
     ([Simpson and Visser 2019](https://doi.org/10.1088/1475-7516/2019/02/042))
     on the same coordinates, for both of its time coordinates: Kerr-Schild
     time where it has a horizon, the time of the clocks at rest where not.
3. **Evaluated fixtures ([`fixtures/`](fixtures/)):** written as
   `fixtures/<name>.<hash>.json`, keyed by the first 16 hex digits of the
   metric file's SHA-256.
   [`crates/metric/tests/sympy_referee.rs`](../crates/metric/tests/sympy_referee.rs)
   compares the Rust implementation against them to a relative tolerance of
   `1e-10`.

## Running the checks

```sh
uv venv referee/.venv --python 3.13
uv pip install --python referee/.venv/bin/python -r referee/requirements.txt
referee/.venv/bin/python referee/catalogue/check_catalogue.py
referee/.venv/bin/python referee/sympy_referee.py           # regenerate fixtures
referee/.venv/bin/python referee/sympy_referee.py --check   # check fixtures (what CI runs)
```

Editing a metric file changes its hash: regenerate the fixture and commit both
files, otherwise the Rust test will not find its matching fixture. See
[`docs/dev-setup.md`](../docs/dev-setup.md#sympy-referee) for updating the
hashed dependency lock [`requirements.txt`](requirements.txt).
