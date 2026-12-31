<!-- ship-request: {"bump": "patch", "reason": "fixes S4 Arizona terrain main-thread freeze and GPU multi-dispatch non-determinism"} -->
## Unreleased (fix/s4-frames-arizona-freeze)

### Fixed

- The S4 hover test page (`s4.html`) now builds the procedural Arizona terrain in a Web Worker instead of on the browser's main thread, eliminating the ~180–200 ms UI freeze on the first switch to Arizona (longest frame dropped to 16.8 ms) while keeping terrain heights and scene revisions bit-identical. Switching back to Papoose or hitting a worker failure cancels or rolls back cleanly, and revisiting Arizona reuses the cached terrain synchronously.
- Fixed an Apple Metal multi-dispatch shader miscompilation in `integrator.wgsl` where passing `&ray.max_drift` into `accept_state` could zero adaptive step state across 32-thread simdgroups on budget-split GPU dispatches, causing intermittent non-deterministic frames.
- Switched GPU uniform buffer uploads in `Session::pin()` (`scene`, `render`, `desert`) and `Session::new()` (`probe_list`) to mapped-at-creation initialization via a lost-device-safe helper, removing unmapped `queue.write_buffer` races before first use.
