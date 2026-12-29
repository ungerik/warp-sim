<!-- ship-request: {"bump": "minor", "reason": "new navigation, merged pages and site background"} -->
## Unreleased (ungerik/topic-navigation)

### Added

- Topic navigation bar with illustrated dropdown menus (**Warp bubbles**, **Black holes**, **Wormholes**, **How it works**) plus **Editor**, folding behind a **Menu** button on narrow screens, and a **Next** card at the bottom of each page.
- Fixed nebula and spiral-galaxy backdrop behind the centred page column on wide screens (from 1280 px / 80 rem; narrower screens do not download it).
- Link to the GitHub source repository in every page's footer and on the home page.

### Changed

- Redesigned the home page with a wide black-hole hero image ("See what bent space looks like") and topic-grouped demo cards.
- Combined **Flowing space** and **Gravitational waves** into **Space in motion** (`space-in-motion.html`), and **Ray tracing** and **Engine** into **How it works** (`how-it-works.html`); the old URLs (`lattice.html`, `gravitational-wave.html`, `raytracing.html`, `engine.html`) forward to the new pages while preserving query parameters such as `?debug=`.
- Moved engine developer notes out of the site into `docs/engine.md`, shortened page introductions to at most two sentences above the opening picture, and styled prose links in the site's blue.

### Fixed

- Literal `&gg;` and `&approx;` entities shown as text on the warp-voyage page and `&gg;` on the flowing-space page, switches touching each other on the flowing-space view, and internal milestone/demo labels appearing in reader copy.
