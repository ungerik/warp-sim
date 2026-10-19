# Developer setup

Everything below was run on macOS (Apple Silicon); Linux differs only in the
package manager.

## Rust

`rust-toolchain.toml` pins the toolchain (1.99.1 with rustfmt, clippy and the
`wasm32-unknown-unknown` target). rustup installs it on first use; to do it
explicitly:

```sh
rustup toolchain install          # reads rust-toolchain.toml
cargo check --workspace
cargo test --workspace
```

## WASM

The `web` crate pins `wasm-bindgen` to an exact version, and the CLI must
match it:

```sh
cargo install wasm-bindgen-cli --version 0.2.129 --locked
cargo build --target wasm32-unknown-unknown -p web
```

`cargo test --target wasm32-unknown-unknown -p web` runs the Rust/WASM
revision-id parity test in Node through `wasm-bindgen-test-runner`
(`.cargo/config.toml`).

When bumping `wasm-bindgen` (root `Cargo.toml`, together with
`wasm-bindgen-test`), bump the CLI version in the same commit everywhere it
is named: this file, `.github/workflows/ci.yml`, `.cargo/config.toml`,
`AGENTS.md` and `.gstack/pregate.json`.

## SymPy referee

The symbolic referee (`referee/`) runs in its own virtual environment:

```sh
uv venv referee/.venv --python 3.13
uv pip install --python referee/.venv/bin/python -r referee/requirements.txt
referee/.venv/bin/python -c "import sympy; print(sympy.__version__)"
referee/.venv/bin/python referee/sympy_referee.py --check
```

`referee/requirements.txt` is a hashed lock compiled from
`referee/requirements.in`; after changing a pin there, recompile it:

```sh
cd referee && uv pip compile requirements.in --generate-hashes --python-version 3.13 -o requirements.txt
```

How the referee chain works and when to regenerate fixtures: `referee/README.md`.

## GPU tests

GPU tests and the validation ladder's GPU column run locally only (decision
D7 B). They arrive with the renderer (task T4) and will be gated by
`WARP_GPU_TESTS=1`; until then no test needs a GPU.

## Gyoto (one-time, for the probe-ray fixture)

Gyoto is GPL and never linked; it is built once, outside the repository, to
generate `fixtures/gyoto/`. Build steps: `fixtures/gyoto/BUILD.md`.
