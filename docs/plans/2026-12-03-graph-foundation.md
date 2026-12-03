# Grafix: graph-first implementation sequence

Status: foundation started; NOT a completed node editor or GPU particle engine.

## Why
The default branch at the start of this work is Gate A: Bevy/WebGPU renderer, instancing, field compute and Svelte diagnostics. The planned node editor and typed runtime are not on that branch. Do not confuse proof-of-rendering with a working creative instrument.

## This change
Introduce an engine-independent graph-core crate with versioned JSON, typed ports, unique node IDs, single-input connection rules, deterministic DAG ordering, downstream invalidation, and unit tests for valid graphs, cycles, type errors, missing nodes and duplicate inputs.

## Next implementation increments
1. Integrate graph-core into workspace, bridge-wasm and the Bevy command queue. Keep GPU resources as opaque Rust-side handles.
2. Rust-owned node registry: schemas for geometry, transforms, instancing, materials, cameras and render outputs. Export registry metadata to Svelte; reject incompatible links.
3. Svelte Flow graph editor: create by click/drag/search, connect, select, move, delete, undo/redo, save/reload. Each UI action must have an integration test.
4. Incremental runner: compile changed subgraphs, retain stable entities, evaluate only dirty nodes, report node-specific errors.
5. Finish existing 3D node settings and GLB transform controls before adding more categories.
6. GPU particle subsystem: resident buffers, fixed-step simulation, field forces, shape attraction and SDF sampling.
7. Particle rendering: depth, density lighting, swept-disc motion blur, compositing and tone mapping.
8. Timeline, audio modulation, export and production presets.

## Non-negotiable acceptance criteria
- A parameter edit changes the correct live output without engine restart.
- Invalid edges are blocked with a visible reason.
- Saving and loading preserves graph IDs, parameters, connections and layout.
- Deleting nodes releases associated render resources.
- Repeated graph edits do not leak GPU memory.
- Device loss and shader failure are surfaced, never silently ignored.
- Canonical scenes have automated tests and recorded frame times.

## Caveats
This initial crate is only a validated graph data model; no editor integration or GPU implementation is claimed. Before merging, run cargo test -p graph-core, cargo fmt --check, scripts/check.sh and the browser smoke test. Update Cargo.lock when adding the crate to the workspace.
