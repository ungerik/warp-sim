<!-- ship-request: {"version": "v1.0.0"} -->
## Unreleased (#36)

### Added

- GitHub social-preview image ([`docs/social-preview/warp-sim.png`](docs/social-preview/warp-sim.png)) and its SVG title overlay ([`docs/social-preview/title.svg`](docs/social-preview/title.svg)), with regeneration steps in [`docs/dev-setup.md`](docs/dev-setup.md).
- A **Roadmap** section at the top of [`TODOS.md`](TODOS.md) collecting the open design milestones, deferred features, and open design questions.
- An **Acceptance criteria** section in [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md) summarizing the verification gates for milestones 1, 2, and the showcase.

### Changed

- Rewrote the opening of [`README.md`](README.md) for readers encountering the public repository for the first time, adding badges, an opening black-hole still, live demo links per section, demo titles in place of internal numbers, a table of all site pages, and clearer boundaries between validated black-hole scenes and preview demos.
- Focused [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md) and [`docs/designs/s4-demo.md`](docs/designs/s4-demo.md) on the premises, architecture, implementation notes, and numbered decisions that the codebase references, leaving out completed task lists and effort estimates.
- Described the static host contract in plain words in [`.github/workflows/ci.yml`](.github/workflows/ci.yml) and [`README.md`](README.md) ("Deploying the site").

### Fixed

- Corrected the crate dependency graph, termination-class list (`FAR_SKY`, no `DISK`), compiled-versus-hand-written metric descriptions, non-GR layer default exceptions, evidence-fingerprint path list (`crates/metric-compiler`), and unbuilt-feature markers across [`README.md`](README.md), [`AGENTS.md`](AGENTS.md), [`docs/designs/warp-sim.md`](docs/designs/warp-sim.md), [`docs/validation.md`](docs/validation.md) (with [`docs/validation.html`](docs/validation.html) re-rendered), and [`referee/README.md`](referee/README.md).
- Updated [`docs/designs/s4-demo.md`](docs/designs/s4-demo.md) to reflect the build-time compiled bubble metric, current GPU step caps, Bogacki–Shampine secondary-ray limits, baked plant grid, lobe/corona dimensions, and 16-sample anti-aliasing contract.
- Added missing warp-voyage camera-optics controls (**Bloom & diffraction spikes**, **Auto-exposure (eye adaptation)**, **Optical vignette**) to [`README.md`](README.md).
- Listed the spinning black hole and the warp voyage's bubble among the metrics that [`referee/README.md`](referee/README.md) describes, with what each is checked against.
- Added links to the cited papers and existing oracle-test references in [`TODOS.md`](TODOS.md), named the demos by page instead of number in its open entries, and updated file references in [`docs/reviews/4d-spacetime-tree-review.md`](docs/reviews/4d-spacetime-tree-review.md) and [`scripts/fetch_papoose_terrain.py`](scripts/fetch_papoose_terrain.py) to use repository and `target/` paths.

### Removed

- Removed `scripts/plan_treemap.py` (which parsed the former task list in `docs/designs/warp-sim.md`) and its instructions in [`AGENTS.md`](AGENTS.md).
