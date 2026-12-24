# grafix

Browser-first, node-based real-time 3D graphics engine. Rust + Bevy 0.20 on
WebGPU, a Svelte 5 interface, custom WGSL/WESL shaders. See
[docs/PLAN.md](docs/PLAN.md) for the full plan.

**Status: Gate A passed; Gate B implemented; Gate C0/C1 multi-object node foundations implemented on `feat/typed-graph-editor` (visual acceptance pending).** Gate A renderer is the graphics backend for the first graph nodes. See [Gate A](docs/decisions/gate-a-spike.md) and [Gate B](docs/decisions/gate-b-implementation.md).

## Requirements

- [rustup](https://rustup.rs). `rust-toolchain.toml` pins Rust 1.99.1 and the
  `wasm32-unknown-unknown` target; rustup installs them on first build.
- Node 22 or newer.
- A WebGPU browser: Chrome 113+ on desktop. There is no WebGL fallback.

## First multi-object composition (Gate C0/C1)

Run the editor, choose **Examples → Two materials** in the graph toolbar, and select the red
and blue Cube or PBR Material nodes. Changes to transform, base colour,
metallic, roughness and visibility are graph-owned, independent and persistent.
The bundled [two-material-cubes preset](assets/presets/two-material-cubes.grafix.json)
is also importable with **Open**. Multiple directional lights can be connected
to the Scene.light input. Disconnected objects and lights are removed.

**R0 authoring trust:** Creative controls now live in the graph only; open
**Debug** for read-only telemetry and a benchmark that restores the graph.
PBR materials connected to the Cube source of Fibonacci Cloner now affect
clones in native and custom GPU modes (the fast custom shader uses approximate,
not full, PBR lighting). Per-node evaluation badges explain disconnected or
partially supported paths. See [R0 implementation and visual checklist](docs/decisions/r0-graph-owns-scene.md).

**Not yet shipped:** arbitrary GLB file import, PBR material override for glTF,
primitive variety, deformers, object raycast gizmos, GPU-only uniform transforms
and full Gate C. The browser CI uses a mocked renderer for UI tests; real
macOS/Chrome WebGPU imagery and performance still need acceptance.

## Authoring workspace and procedural primitives (R1 / R3 / early R4)

The updated editor supports a draggable viewport/graph divider and resizable
palette/inspector panes. Press **Tab** or **Cmd/Ctrl+K** to quick-add a node;
use **Cmd/Ctrl+D** to duplicate, **Cmd/Ctrl+C/V** to copy/paste in the graph,
and **Arrange** to lay out connections. Rename a node in its inspector,
filter properties, edit precise numeric values and reset individual settings.
Palette categories fold accordion-style; open state is remembered between
visits, and search still finds nodes in folded categories.

Executable geometry nodes include **Cube** (dimensions), **Sphere**
(radius, segments and rings), **Cylinder** (radius and height),
**Plane** (width and depth), and **Torus** (inner/outer radius).
Their materials and transforms remain independent. **Grid** and **Radial
Cloners** use deterministic distributions and can instance these shapes.
The **Scene** inspector now owns the demo grid and ambient light controls.
The **LFO** can drive Bloom, Aberration and Vignette intensity through
typed value connections.

See [implementation notes and acceptance checklist](docs/decisions/2026-11-22-r1-r3-editor-geometry.md).
**Not yet supported:** arbitrary GLB import, click-to-select 3D gizmos,
full timeline/keyframes, deformers, general multi-cloner evaluation or true
WebGPU visual regression CI.

## R2–R4 authoring additions (feature branch)

- **Import GLB** accepts local self-contained binary glTF files (50 MB maximum),
  stores them in IndexedDB, and assigns a content-addressed resource to the new
  `Imported GLB` node. The **Assets** palette can reuse previously imported models.
  Saved JSON projects do not bundle their original GLB bytes (keep the source files); [Export](#play-and-export) does.
- Click a graph-owned viewport object to select it, then **F** to frame it.
  Overlay **Move / Rotate / Scale** supports axis dragging and snapping (W/E/R).
- **Twist Deformer** modifies procedural mesh vertices; **Random Effector**
  jitters clone positions and sizes deterministically by seed.
- Use the viewport **timeline** to pause, seek, change speed and duration.
  Diamond controls in the inspector set keyframes for supported object transforms
  and PBR scalar settings. The custom GPU cloner now uses seekable shader time.
- Implementation details, limitations and real-GPU verification checklist:
  [R2–R4 implementation report](docs/decisions/2026-11-23-r2-r4-implementation.md).

**Still pending:** real macOS Chrome/WebGPU visual acceptance, true 3D
mesh-anchored gizmos, multiple independent cloners, GPU-only group transforms,
broader general modulation and curved keyframe interpolation.

## Play and export

**Play** (toolbar, or `P`) shows the scene alone, full screen and still live:
drag to orbit, scroll to zoom. `Esc` returns to the editor.

**Export** downloads `<project>.zip`: a folder holding a standalone web
player (`index.html`), the engine, `project.grafix.json` and every asset the
project uses (imported GLBs included). It plays without the editor from any
static host:

```sh
unzip my-project.zip && cd my-project && python3 -m http.server 8000
# open http://localhost:8000/
```

Browsers load WebAssembly only over http(s), so opening `index.html` from
disk does not work. The player renders with WebGPU and has no fallback: it
needs a current desktop Chrome or Edge (113+), or another browser with WebGPU
enabled, and says so when it is missing. Export uses the production build
(`scripts/build-web.sh` then `scripts/serve.sh`); the dev server has no player
bundle to pack.

## Build and run

```sh
scripts/build-web.sh   # release wasm -> wasm-bindgen -> Vite production bundle
scripts/serve.sh       # http://127.0.0.1:4173/
```

`scripts/build-web.sh` installs `wasm-bindgen-cli` into `.tools/` at the exact
version `Cargo.lock` pins, so the bindings always match the crate. Development
loop with hot reload of the UI:

```sh
scripts/build-web.sh --wasm          # rebuild after Rust changes (add --dev for faster compiles)
(cd apps/editor && npm run dev)      # http://127.0.0.1:5173/
```

Native build (same engine, desktop window, reads `assets/` from disk):

```sh
cargo run --release -p graphics-cli -- --instancing custom 10000
```

Static checks: `scripts/check.sh` (rustfmt, clippy for wasm and native, svelte-check). Run `(cd apps/editor && npm install)` to update the package lock when checking out the new editor dependencies. Graph tests: `cargo test --locked -p graph-core`.

Append `?bench` to the URL to run the instancing benchmark sweep on load;
results appear in the **Debug** diagnostics panel and on `window.__grafixBench`.

## Layout

| Path | Role |
| --- | --- |
| `crates/graph-core` | Typed graph documents, node registry, validator, compiler and tests |
| `crates/graphics-shaders` | WGSL/WESL sources, embedded into the binary |
| `crates/graphics-gpu` | Render-world extensions: post-process pass, custom instancing, compute pass |
| `crates/graphics-bevy` | App assembly: scene, PBR, lights, orbit camera, clone modes, command queue, telemetry, render error handling |
| `crates/bridge-wasm` | JS/WASM API (`start`, `set_param`, `set_instancing`, `telemetry`, ...) |
| `crates/graphics-cli` | Native host for the same app |
| `apps/editor` | Svelte Flow patch workspace, generated inspector, viewport, diagnostics, benchmarks and JSON projects |
| `assets/demo` | License-safe demo assets (see `assets/demo/LICENSE.md`) |
| `tests/benchmarks` | Recorded capability reports and benchmark results |

Dependencies are pinned: Bevy `=0.20.1`, `Cargo.lock`, exact npm versions with
`package-lock.json`.
