# Grafix: graph-first implementation sequence

Status: foundation complete and reconciled with the typed graph editor.

## Why
Gate A proved the Bevy/WebGPU renderer, instancing, compute field and
diagnostics. A creative instrument needs one engine-independent description
of a scene that the editor, the validator and the renderer all share.

## What the foundation is
`crates/graph-core` is that description. It has no Bevy, DOM or WebGPU
types. It owns:

- **Versioned documents.** `Document::from_json` opens any saved format from
  `OLDEST_FORMAT_VERSION` to `FORMAT_VERSION`, runs one migration step per
  version in order, then validates. A project from a newer build is refused
  with a message naming both versions. Bumping `FORMAT_VERSION` without a
  matching migration step fails to compile.
- **Typed ports and the node registry.** Every node type, socket type and
  parameter range comes from `registry()`; the editor palette and inspector
  are generated from it.
- **Validation.** Unique IDs, known types, typed and in-range parameters, one
  source per input (except the Scene's multi-object inputs), no duplicate
  edges, no cycles, valid animation tracks, at most one output.
- **Deterministic execution order.** `validate` returns a topological order
  in which every node precedes everything it feeds.
- **Downstream invalidation.** `downstream(doc, id)` is every node an edit to
  `id` reaches. The editor uses it to light up the cables of the selected
  node; renderers use it to know what to re-evaluate.
- **Compilation** of the reachable graph into renderer controls with stable,
  graph-owned object IDs.

The first prototype of this crate (a separate `Graph` type with its own
registry) was folded into the live crate rather than kept alongside it:
both validated the same rules, and only the live crate is wired to the
editor and renderer.

## Delivered increments
1. graph-core integrated into the workspace, the WASM bridge and the Bevy
   command queue; GPU resources stay Rust-side.
2. Rust-owned node registry exported to Svelte; incompatible links rejected.
3. Svelte Flow editor: add by click, drag or search; connect, select, move,
   delete, undo/redo, save and reload, each covered by a browser test.
4. Versioned loading with migrations, and downstream invalidation.

## Next increments
5. Incremental runner: evaluate only the downstream set of an edit, keep
   stable entities, report errors against the node that caused them.
6. GPU particle subsystem and particle rendering.
7. Timeline, audio modulation and production presets.

In-editor Play and standalone web export are delivered; see the README.

## Acceptance criteria
- A parameter edit changes the correct live output without engine restart.
- Invalid edges are blocked with a visible reason.
- Saving and loading preserves graph IDs, parameters, connections and layout.
- Opening an older supported project upgrades it; a newer one is refused
  with a clear message, never half-loaded.
- Deleting nodes releases associated render resources.
- Device loss and shader failure are surfaced, never silently ignored.

## Checks
`cargo test --locked -p graph-core`, `cargo fmt --all -- --check`,
`scripts/check.sh` and the browser editor tests
(`apps/editor/tests/graph.spec.ts`).
