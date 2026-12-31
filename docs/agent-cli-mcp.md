# Agent CLI & Local MCP Server

`warp-sim` ships an agent-friendly CLI surface and a local, unauthenticated
Model Context Protocol (MCP) server built on the shared warm rendering engine in
[`crates/server`](../crates/server/src/lib.rs).

Keeping one persistent `render::Renderer` and bounded LRU `TerrainCache` alive
across calls compiles each WGSL shader pipeline (`desert`, `stars`, `voyage`,
`voyage_outside` for a warp bubble seen from beside its track, `lattice`,
`wormhole`, `wormhole_to_hole` for a black hole beyond it, and `black_bounce`)
and decodes the Papoose Lake USGS 3DEP terrain grids **once** (see the measured
warm-engine numbers in [`docs/performance.md`](performance.md#persistent-warm-engine-warp-sim-batch-and-warp-sim-mcp)).
GPU renders run one at a time on that engine (each can hold gigabytes of GPU
memory), so concurrent MCP calls queue rather than render in parallel.

---

## Fast CLI Workflow

Every scene-taking subcommand accepts a file path, `-` for stdin, or
`preset:<name>` (e.g. `preset:papoose`, `preset:arizona`, `preset:warp-bubble`,
`preset:voyage`, `preset:black-hole`, `preset:two-black-holes`,
`preset:interstellar-physics`).

### Fast GPU-only renders with inline patches

```sh
warp-sim render preset:papoose \
  --gpu-only \
  --width 320 --height 180 --samples 1 \
  --set entities[bubble].clock_rate=0.25 \
  --set entities[bubble].speed=0.4 \
  --set entities[bubble].shape=heart \
  --compare-flat \
  --json \
  -o candidate.png
```

- `--gpu-only`: skips the double-precision CPU oracle (ideal for desert/hull/voyage and picture-sky scenes where terrain, hull, and sky are GPU-only; for a picture sky the oracle paints its numbered grid instead).
- `--assets-dir DIR` (MCP field `assets_dir`): directory holding the scene's assets—Papoose terrain (`<hash>.png`) or a sky picture (`<hash>.png`, `.jpg` or `.jpeg`, up to 256 MiB and 16,384 px a side, BLAKE3-verified on every scene)—when not in `assets/` beside the scene file.
- `--set PATH=VALUE` (repeatable): patches the scene JSON before validation; array elements can be addressed by numeric index (`entities[2].speed=0.5`) or entity `id` (`entities[bubble].clock_rate=0.25`). Setting a key or element to `null` removes it.
- `--width`, `--height`, `--samples`, `--camera-pos X,Y,Z`, `--camera-look-at X,Y,Z`, `--camera-up X,Y,Z`, `--fov DEG`: quick view and quality overrides.
- `--compare-flat`: renders the flat-space baseline (warp, black-hole and wormhole entities stripped) to report `hull_visible_fraction_vs_flat` (`< 0.1` indicates near-total cloaking, `> 1.0` magnification).
- `--json`: writes structured optical diagnostics to stdout (`classes`, `hull_image_count`, `hull_bbox`, `hull_angular_extent_deg`, `hull_visible_fraction_vs_flat`, `trapped_fraction`, `failure_pixels`, timing, and adapter info).
- `--checkpoint-dir` and `--no-resume` belong to the tiled oracle render only: combined with any of the flags above, a stdin scene or a `preset:` scene, they are a usage error (exit 64).
- Output paths follow the tiled render's rules: an `-o` that would overwrite the scene file (or names a directory) is a usage error (exit 64).

### Warm multi-view / parameter-sweep batches

```sh
warp-sim batch sweep.json --contact-sheet sheet.png --output-dir frames/
```

Example `sweep.json`:

```json
{
  "preset": "papoose",
  "camera": { "width": 320, "height": 180 },
  "samples": 2,
  "compare_flat": true,
  "contact_sheet": true,
  "variants": [
    { "label": "side_c0.3", "patches": { "entities[bubble].clock_rate": 0.3 } },
    { "label": "side_heart", "patches": { "entities[bubble].shape": "heart", "entities[bubble].speed": 0.5 } },
    { "label": "below_c0.3", "camera": { "position": [0.0, 0.0, 0.5], "look_at": [0.0, 0.0, 5.0] } }
  ]
}
```

- Unknown keys in the batch spec or in a variant are refused (exit 64), so a
  misspelled `patches` or `camera` cannot render the unpatched base scene under
  the variant's label. A variant may also set `samples` and its own `output`
  path; the spec may set `mode`, `contact_sheet_columns`, `contact_sheet_path`
  and `output_dir`.
- Every file the batch would write (variant PNGs, their `.gpu.png` siblings and
  the contact sheet) is checked before the first render: two that name the same
  file, however spelled or cased, refuse the whole batch (exit 64).

### Physics inspection, 2D slices, geodesics, and oracle diffs

```sh
# Mode A exotic energy budget, WEC/NEC/SEC/DEC violations, horizons, chronology,
# plus a 2D clock_rate PNG slice and a 2D null/timelike geodesic bundle plot:
warp-sim inspect preset:papoose \
  --slice clock_rate --plane xz --size 64 --slice-png clock_xz.png \
  --geodesics --ray-count 15 --geodesics-png geodesics.png

# Pixel-by-pixel GPU f32 vs CPU f64 oracle acceptance check & heatmap:
warp-sim diff preset:schwarzschild-tiny --heatmap diff.png

# Machine-readable schema and starter presets:
warp-sim schema
warp-sim preset
warp-sim preset papoose --set entities[bubble].clock_rate=0.5
```

On a wormhole, `warp-sim inspect` ends with an error if no cell of the sampling
box lies beyond the throat, because there is nothing to inspect; this also
applies when `--slice` or `--geodesics` are requested in the same call. The MCP
tools `render_slice` and `trace_geodesics` are not affected.

Try `warp-sim diff preset:two-black-holes` to compare the paths of light
behind the [coloured shadows](../README.md#two-black-holes-at-once).
Both `diff` and the MCP call `diff_oracle` use the numbered grid and count
a ray ending in different holes as a class flip. Near each hole, where
light can orbit, they still check where rays end but leave displacement
out of the verdict. If this covers every pixel, the JSON `note` says so.

---

## Local MCP Server (No Auth)

`warp-sim mcp` wraps every CLI operation and project information source as MCP
**tools**, **resources**, and **prompts** over a single warm `Engine`.

### Stdio transport (for Claude Code, Cursor, T3 Code, Codex, etc.)

```sh
warp-sim mcp --warmup desert,stars
```

Example MCP client configuration:

```json
{
  "mcpServers": {
    "warp-sim": {
      "command": "warp-sim",
      "args": ["mcp", "--warmup", "desert,stars"]
    }
  }
}
```

### Local HTTP transport (Streamable HTTP, loopback-only, no auth)

Run one long-lived local daemon that multiple agents can share with zero cold
startup:

```sh
warp-sim mcp --http 127.0.0.1:7337 --warmup all
```

`--warmup` accepts any comma-separated combination of `stars`, `desert`,
`voyage`, `voyage_outside`, `lattice`, `wormhole`, `wormhole_to_hole` and
`black_bounce`, or `all`. The `warmup` argument of the `server_status` tool
takes the same names as a JSON array, one name per element, without `all`.

Endpoints:
- `POST http://127.0.0.1:7337/mcp` — MCP JSON-RPC 2.0 endpoint (no authentication; supports `Content-Length` and `Transfer-Encoding: chunked`)
- `GET http://127.0.0.1:7337/health` — live GPU adapter, warm pipelines, cached terrains, and average warm render latency JSON

Non-loopback bind addresses are refused unconditionally, and any HTTP request
carrying a non-loopback `Origin` header is rejected with `403 Forbidden` (no
`Access-Control-Allow-Origin: *`).

### MCP Tools

| Tool | Purpose |
|---|---|
| `validate_scene` | Validate preset/file/inline scene + patches; returns BLAKE3 revision ID and entity-path issues |
| `render_scene` | Warm GPU (default) or oracle still; returns optical & null-drift diagnostics JSON, honesty-layer flags, optional 257-ray probes, and inline `image/png` (plus optional disk write) |
| `render_batch` | Warm multi-view / parameter sweep with labelled contact sheet PNG + per-variant diagnostics |
| `inspect_physics` | Mode A exotic energy budget, energy condition margins, ADM identity, horizon/Hawking readout, chronology & reliability gauge |
| `render_slice` | 2D pure-GR scalar field slice (`clock_rate`, `lapse`, `shift_speed`, `kretschmann`, `wec_min_margin`, etc.) as stats JSON + PNG |
| `trace_geodesics` | Equatorial null geodesic bundle + timelike `test_particle_set` traces as JSON + 2D trajectory plot PNG (in a wormhole scene, a ray's samples switch to the far side's mirrored coordinates where it crosses the throat) |
| `diff_oracle` | Pixel-by-pixel GPU f32 vs CPU f64 oracle acceptance check over the spacetime & numbered-grid sky + displacement heatmap PNG |
| `get_scene_preset` | Return any bundled scene preset JSON with optional patches applied |
| `list_presets` | List all bundled starter and demo scene presets |
| `get_scene_schema` | Return the complete machine-readable scene schema, constraints, honesty labels, and patch syntax |
| `server_status` | Live GPU adapter, warm shader caches, terrain cache count, average warm latency, and on-demand `warmup` |

Inline `image/png` results larger than 2048 px on a side are box-filtered down
to fit for the inline copy; files written to disk keep their full size.

### MCP Resources (`warp-sim://`)

- `warp-sim://schema/scene` — complete machine-readable scene schema, entity constraints, overlay fields, and patch syntax
- `warp-sim://presets` and `warp-sim://preset/{name}` — starter & demo scene JSONs
- `warp-sim://status` — live engine & warm-cache status JSON
- `warp-sim://docs/index`, `warp-sim://docs/{readme,agent-cli-mcp,design,s4-demo,validation,performance}` — project docs
- `warp-sim://research/{lazar-s4-optical-claims,s4-site-and-scene,puthoff-and-knuth-2019,quantum-limits,curvature-environment-effects}` — UAP optical claims & spacetime engineering research catalog

### MCP Prompts

- `uap-metric-exploration` — iterative workflow for matching a UAP sighting description with flat-slice warp metrics
- `lazar-s4-visibility-test` — underside-invisibility vs side-visibility experiment workflow on `papoose`
