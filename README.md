# grafix

Browser-first, node-based real-time 3D graphics engine. Rust + Bevy 0.20 on
WebGPU, a Svelte 5 interface, custom WGSL/WESL shaders. See
[docs/PLAN.md](docs/PLAN.md) for the full plan.

**Status: engine v2.** Every number setting can be driven or keyframed, and
there are GPU particles, audio and MIDI input, point and spot lights, fog and
sky, image, video, webcam and pattern textures, text, a post stack, feedback
trails and noise deformers, plus Play and a standalone web export. See
[engine v2](docs/decisions/2026-12-24-engine-v2.md) for the audit, the ten new
capabilities and their limits. Earlier gates: [Gate A](docs/decisions/gate-a-spike.md),
[Gate B](docs/decisions/gate-b-implementation.md).

## Requirements

- [rustup](https://rustup.rs). `rust-toolchain.toml` pins Rust 1.99.1 and the
  `wasm32-unknown-unknown` target; rustup installs them on first build.
- Node 22 or newer.
- A WebGPU browser: Chrome 113+ on desktop. There is no WebGL fallback.

## Live visuals

Press **Examples** in the graph toolbar to open the gallery; a first visit
with no saved project opens it for you. Search it, then pick a card: each plays
from 0 s. It lists the showcases below, then every node type under its palette
category: each node has one small example that shows what it does. Escape, the
close button or a click outside closes it. A selected
node's inspector opens the same example with **Open example**; Undo brings
your project back.

| Example | Shows |
| --- | --- |
| Studio | One sphere on a seamless floor under key, fill and rim lights: a starting point |
| Vortex | Two spiral cloners seen from inside, a noise effector, fog and feedback |
| Orrery | Ring cloners turned by LFOs, a Random Effector belt, a point light |
| Firefly Forest | A scattered grid of trunks, drifting particles, squared fog, a flickering lantern |
| Showroom | The bundled GLB model under a spot light, filmed by a keyframed camera |
| Unfold | Keys on a cloner, an effector, a material and the camera |
| Pulse | Audio bands added to an idle LFO drive two rings of bars and a core |
| Hyperspace | Particle streaks and zooming feedback |
| Molten | A noise pattern glowing through a noise-deformed sphere, with embers |
| Particle Fountain, Light Rig, Type Specimen, Kaleido Grade, Echoes | Particles, local lights, text, the post stack and feedback trails |

The Imported GLB, Image and Video examples use three original files in
`assets/examples/`, drawn by `scripts/make-example-assets.mjs`. Opening one
puts its file in this browser's library, as importing it would. A node type
with no example fails `cargo test -p graph-core`: build one in
`crates/graph-core/src/node_examples.rs`. Gallery cards show the static
pictures in `assets/thumbs/<slug>.jpg`; a new example also needs one there
(512x288 JPEG), or that test fails.

A PBR Material's inspector opens with material swatches (Chrome, Gold, Clay,
Glass and more) and Atmosphere's with sky swatches (Night, Dusk, Day and more).
A click sets every setting it lists as one undo step; cabled settings keep their
driver.

- **Drive anything:** drag from a Float output (LFO, Noise, Math, Remap,
  Smooth, Time, Audio, MIDI CC, Pointer) and drop it on any node card, then
  pick the setting. The card grows a row for it; the inspector shows the live
  value and an unlink button.
- **Keyframe anything:** the diamond beside any undriven number adds a key at
  the playhead. Keys interpolate linear, smooth or step.
- **Audio:** projects with an Audio node show a source picker in the
  transport: microphone, an audio file or a built-in test beat.
- **MIDI:** select a MIDI CC node and press **Learn**, then move a control.
- **Media:** Image and Video nodes import files into this browser's library;
  Camera Feed uses the webcam. Connect a texture to a PBR Material.

## First multi-object composition (Gate C0/C1)

Run the editor, open **Examples** in the graph toolbar and pick **Two Materials**, and select the red
and blue Cube (Geometry) or PBR Material nodes. Changes to transform, base colour,
metallic, roughness and visibility are graph-owned, independent and persistent.
The bundled [two-material-cubes preset](assets/presets/two-material-cubes.grafix.json)
is also importable with **Open**. Multiple directional lights can be connected
to the Scene.light input. Disconnected objects and lights are removed.

**R0 authoring trust:** Creative controls now live in the graph only; open
**Debug** for read-only telemetry and a benchmark that restores the graph.
PBR materials connected to a cloner's source shape now affect
clones in native and custom GPU modes (the fast custom shader uses approximate,
not full, PBR lighting). Per-node evaluation badges explain disconnected or
partially supported paths. See [R0 implementation and visual checklist](docs/decisions/r0-graph-owns-scene.md).

The browser CI runs the editor against a mocked renderer that serves the
real node registry; real WebGPU imagery is checked by hand in Chrome.

## Authoring workspace and procedural primitives (R1 / R3 / early R4)

The updated editor supports a draggable viewport/graph divider and resizable
palette/inspector panes. Press **Tab** or **Cmd/Ctrl+K** to quick-add a node
(it searches everyday words too, such as "glow" for Bloom; arrow keys pick,
and Tab adds the node under the pointer); use **Cmd/Ctrl+D** to duplicate,
**Cmd/Ctrl+C/V** to copy/paste in the graph, and **Arrange** to lay the graph
out backwards from the Output, each node just left of what it feeds, at a zoom
where card text stays readable (the minimap hides when the graph pane is short). A new node is wired in where it fits without
replacing any cable: into a free input of the selected node, after the selected node, or
into the Scene or Output, and it is placed beside that node, clear of other
cards. Press **Cmd/Ctrl+G** (or **Group**) to put the selected cards on a titled,
coloured backdrop: dragging its body carries the cards on it, its edges resize
it, double-click renames it, and the inspector sets its colour or deletes it
(the cards stay). The button on a card header folds it to its title bar; cables
stay attached. Press **B** (or **Bypass** in a node's right-click menu or
inspector) to switch the selected nodes off: the card dims, and whatever feeds
its input of the type it outputs goes straight through, so a bypassed deformer
hands on its source geometry and a bypassed cloner the clones fed into it; a
node with nothing to pass on, such as a post effect or a modifier, simply stops
applying. Press **B** again to turn it back on. Groups, folding and bypass are
saved with the project. Image, Video, Camera Feed,
Pattern, PBR Material and Atmosphere cards show a live picture strip, and every
node that outputs a signal traces its last 4 seconds; a folded card hides it. Cables are coloured by the data they carry; while one is dragged, the
sockets that accept it light up, and a refused drop says why. Let a cable go
over empty canvas to open quick add with only the nodes it fits; the chosen
node lands there, already connected. To remove a cable, hover it and
click its **×**, select it and press Delete or Backspace, or drag its input
end off the socket and let go over empty canvas (let go on another input to
move it there). Undo brings a removed cable back. Rename a node in
its inspector, filter properties, edit precise numeric values and reset
individual settings. Drag a number setting's name or value left and right to
change it (Shift for fine steps, Alt for coarse). Sliders cover the useful
range (a Cloner's count slider, for one, stops near a few thousand); typing or
dragging still reaches the full limits. On/off settings are checkboxes, and
the Cloner's **Drawing** setting reads Fast, Full lighting or One by one.
**Use current view** on an **Orbit Camera** saves the shot framed in the
viewport into the camera, as one undo step. The inspector opens at the top of the selected node
with its own settings first; ways to attach it to other nodes and Transform come
after, and Transform folds away.
Palette categories fold accordion-style; open state is remembered between
visits, and search still finds nodes in folded categories.
Right-click a node, cable, group, selection, empty canvas or the viewport for its
actions; press **?** for the keyboard shortcut sheet. Stats float over the editor
rather than taking a column, and resizing the graph pane re-fits a graph you
have not panned or zoomed.

One **Geometry** node makes every primitive: pick its **Shape** (cube,
sphere, cylinder, cone, plane, torus or text) in the inspector, which then
shows that shape's own settings. Changing the shape keeps the node's cables
and the settings shapes share. One **Cloner** does the same for layouts:
sphere, grid, ring, spiral, **line**, **path** (through points you type as
`x y z, x y z, ...`), **surface** (scattered over a shape plugged into its
*surface* socket or a model plugged into *model*) and **scatter** (at random
through a box standing on the floor). Plug another Cloner into *clones* to
copy its whole set at every copy (the total stays within the Drawing limit,
100,000 or 10,000 for One by one), and use **Step rotation** and **Step
scale** to turn and grow each copy a little more than the last. The **Clone
Garden** example shows them all. A grid is set by its **Columns**, **Rows** and
**Layers**, so it is always complete; a new one is a flat 10 x 10 square
standing on the floor, and grids saved before open as the flat square nearest
their old count (64 copies become 8 x 8). Searching the palette for a shape or layout,
such as "torus", adds a node already set to it. Projects saved with the
older separate Cube, Sphere or Grid Cloner nodes open unchanged.
The **Scene** inspector now owns the demo grid and ambient light controls.
The **LFO** and the other modifiers can drive any number setting (see
[Live visuals](#live-visuals)).

See [implementation notes and acceptance checklist](docs/decisions/2026-11-22-r1-r3-editor-geometry.md).

## R2–R4 authoring additions (feature branch)

- **Import GLB** accepts local self-contained binary glTF files (50 MB maximum),
  stores them in IndexedDB, and assigns a content-addressed resource to the new
  `Imported GLB` node. The **Assets** palette can reuse previously imported models,
  and an `Imported GLB` node's inspector picks one by name or imports a new one.
  Saved JSON projects do not bundle their original GLB bytes (keep the source files); [Export](#play-and-export) does.
- Double-click a graph-owned viewport object to select it, then **F** to frame it.
  A single click or an orbit drag in the viewport keeps the node you are editing selected.
  Overlay **Move / Rotate / Scale** supports axis dragging and snapping (W/E/R).
  The node you are editing also carries on-object handles in the viewport: a ring
  outlines it, and arrows move, rings rotate and boxed ends scale along each axis.
  Drag a handle to edit; each drag is one undo step. Handles hide in Play.
- **Twist Deformer** modifies procedural mesh vertices; **Random Effector**
  jitters clone positions and sizes deterministically by seed.
- With nothing selected the inspector shows the **Project** panel: output size
  (Fill window, HD, 4K, Square, Portrait, Vertical, Ultrawide or Custom), which
  frames the viewport to that aspect, plus loop length and the
  Scene background. Loop length is saved with the project.
- Use the viewport **timeline** to pause, seek and change speed.
  Diamond controls in the inspector set keyframes for supported object transforms
  and PBR scalar settings; setting one pauses playback at that moment. The
  **Timeline** button docks a panel under the transport (it opens itself on the
  first key; drag its top edge to resize). **Keys** shows every keyed node with
  a lane per setting: drag a key to retime it, double-click a lane to add one,
  press Delete to remove or the arrow keys to nudge, and pick each setting's
  easing on its row. **Curves** draws the focused setting as value over time,
  with keys draggable in time and value. The ruler scrubs the playhead. The
  custom GPU cloner now uses seekable shader time.
- Implementation details, limitations and real-GPU verification checklist:
  [R2–R4 implementation report](docs/decisions/2026-11-23-r2-r4-implementation.md).

**Still pending:** mesh-surface-anchored gizmos, GPU-only group transforms and
WebGPU visual regression in CI.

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

**Render** (toolbar) writes the animation out frame by frame, at a fixed size,
frame rate and length (up to 600 s), independent of playback speed. Choose an
MP4 (H.264 or VP9, downloaded) or a PNG sequence written into a folder you pick
(`name_0001.png`, …). The MP4 is built in memory, so the dialog shows a size
estimate and refuses renders over about 2 GB; use a PNG sequence for those.
Render needs `MediaStreamTrackProcessor` (Chrome or Edge), MP4 also WebCodecs,
and PNG sequences folder access (`showDirectoryPicker`). `Esc` cancels
a running render.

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

Static checks: `scripts/check.sh` (rustfmt, clippy for wasm and native, svelte-check). Run `(cd apps/editor && npm install)` to update the package lock when checking out the new editor dependencies. Graph tests: `cargo test --locked -p graph-core`. The browser tests' node registry and examples (`apps/editor/tests/fixtures`) are generated from graph-core; after changing either, run `UPDATE_FIXTURES=1 cargo test -p graph-core editor_fixtures`.

Append `?bench` to the URL to run the instancing benchmark sweep on load;
results appear in the **Debug** diagnostics panel and on `window.__grafixBench`.

## Layout

| Path | Role |
| --- | --- |
| `crates/graph-core` | Typed graph documents, node registry, validator, compiler and tests |
| `crates/graphics-shaders` | WGSL/WESL sources, embedded into the binary |
| `crates/graphics-gpu` | Render-world extensions: post-process pass, custom instancing, compute pass |
| `crates/graphics-bevy` | App assembly: scene, PBR, lights, orbit camera, on-object handles, clone modes, command queue, telemetry, render error handling |
| `crates/bridge-wasm` | JS/WASM API (`start`, `set_param`, `set_instancing`, `telemetry`, `signal_values`, ...) |
| `crates/graphics-cli` | Native host for the same app |
| `apps/editor` | Svelte Flow patch workspace, generated inspector, viewport, diagnostics, benchmarks and JSON projects |
| `assets/demo` | License-safe demo assets (see `assets/demo/LICENSE.md`) |
| `tests/benchmarks` | Recorded capability reports and benchmark results |

Dependencies are pinned: Bevy `=0.20.1`, `Cargo.lock`, exact npm versions with
`package-lock.json`.
