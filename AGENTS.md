# Agent instructions

## Skill routing

When the user's request matches an available skill, invoke it via the Skill tool. Route only to skills in the session's available-skills list; answer directly for quick questions or small scoped edits.

Key routing rules:
- Product ideas/brainstorming → invoke /office-hours
- Strategy/scope → invoke /plan-ceo-review
- Architecture → invoke /plan-eng-review
- Design system/plan review → invoke /design-consultation or /plan-design-review
- Full review pipeline → invoke /autoplan
- Bugs/errors → invoke /investigate
- QA/testing site behavior → invoke /qa or /qa-only
- Code review/diff check → invoke /review
- Visual polish → invoke /design-review
- Ship/deploy/PR → invoke /ship or /land-and-deploy
- Save progress → invoke /context-save
- Resume context → invoke /context-restore
- Author a backlog-ready spec/issue → invoke /spec

## Testing

Run before committing (CI runs the same; GPU tests are local-only per decision D7 B):

- `cargo test --workspace --locked` — unit, referee and CLI end-to-end tests
- `WARP_GPU_TESTS=1 cargo test -p render -p cli` — GPU tests (local only, decision D7 B; run before merging changes to `crates/render`, `crates/metric/shaders` or the camera)
- `cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --target wasm32-unknown-unknown -p web --locked` — Rust/WASM revision-id parity (needs wasm-bindgen-cli 0.2.129)
- `referee/.venv/bin/python referee/catalogue/check_catalogue.py && referee/.venv/bin/python referee/sympy_referee.py --check` — SymPy referee (setup: `docs/dev-setup.md`)
