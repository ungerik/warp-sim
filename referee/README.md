# Symbolic referee

The hand-written metrics are checked against SymPy in a chain that ends at a
published source:

1. `catalogue/`: Schwarzschild Christoffel symbols transcribed from the
   Catalogue of Spacetimes (Müller and Grave, arXiv:0904.4184v3), plus the
   Kerr-Schild charts derived from them. `check_catalogue.py` verifies the
   transcription and the derivations symbolically.
2. `metrics/*.json`: the metric strings (the form the milestone-2 compiler
   will consume). `sympy_referee.py` checks they equal the catalogue-derived
   charts, then evaluates the metric, inverse, Christoffel symbols and the
   geodesic acceleration at fixed sample points in 40-digit arithmetic.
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
