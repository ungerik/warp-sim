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

When bumping `wasm-bindgen` in the root `Cargo.toml`, bump the CLI version
here and in CI in the same commit.

## SymPy referee

The symbolic referee (`referee/`) runs in its own virtual environment:

```sh
uv venv referee/.venv --python 3.13
uv pip install --python referee/.venv/bin/python -r referee/requirements.txt
referee/.venv/bin/python -c "import sympy; print(sympy.__version__)"
referee/.venv/bin/python referee/sympy_referee.py --check
```

How the referee chain works and when to regenerate fixtures: `referee/README.md`.

## GPU tests

GPU tests and the validation ladder's GPU column run locally only (decision
D7 B). They are skipped unless `WARP_GPU_TESTS=1` is set.

## Gyoto (one-time, for the probe-ray fixture)

Gyoto is GPL and never linked; it is built once, outside the repository, to
generate `fixtures/gyoto/`. Build steps: `fixtures/gyoto/BUILD.md`.
