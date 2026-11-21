# Symbolic referee

The hand-written metrics are checked against SymPy in a chain that ends at a
published source:

1. `catalogue/`: Schwarzschild Christoffel symbols transcribed from the
   Catalogue of Spacetimes (Müller and Grave, arXiv:0904.4184v3), plus the
   Kerr-Schild charts derived from them. `check_catalogue.py` verifies the
   transcription and the derivations symbolically.
2. `metrics/*.json`: the metric strings (the form the milestone-2 compiler
   will consume). `sympy_referee.py` checks them against their anchor, then
   evaluates the metric, inverse, Christoffel symbols and the geodesic
   acceleration at fixed sample points in 40-digit arithmetic (or the
   definition's `precision_digits`). Schwarzschild's strings must equal the
   catalogue-derived charts. The warp bubbles' (`flat_slice_bubbles.json`,
   and `flat_slice_heart.json`, Lazar's heart-shaped bubble beside a
   sphere; Showcase Demo 6) must equal their ADM line element
   ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)², and in the parameter set marked
   `alcubierre` Alcubierre's line element and top hat
   ([arXiv:gr-qc/0009013](https://arxiv.org/abs/gr-qc/0009013)), lowered and
   rescaled by 2⁻²⁴ as the Rust and WGSL copies do. They are evaluated at 120
   digits: SymPy differentiates tanh as 1 − tanh², which cancels at 40 digits
   deep inside a thin-walled bubble.
3. `fixtures/<name>.<hash>.json`: those values, keyed by the first 16 hex
   digits of the SHA-256 of the metric file. `crates/metric/tests/sympy_referee.rs`
   compares the Rust implementation against them at a relative 1e-10.

```sh
uv venv referee/.venv --python 3.13
uv pip install --python referee/.venv/bin/python -r referee/requirements.txt
referee/.venv/bin/python referee/catalogue/check_catalogue.py
referee/.venv/bin/python referee/sympy_referee.py           # regenerate
referee/.venv/bin/python referee/sympy_referee.py --check   # what CI runs
```

Editing a metric string changes its hash: regenerate the fixture and commit
both, or the Rust test cannot find its fixture.
