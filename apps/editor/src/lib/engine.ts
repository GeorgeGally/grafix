// Thin typed wrapper over the wasm-bindgen package produced by
// scripts/build-web.sh. The UI talks to the engine only through this file.

import init, * as wasm from '../wasm-pkg/bridge_wasm.js';

import type { GraphDocument, NodeSpec, NodeExecutionStatus } from './graph-types';

export type InstancingMode = 'off' | 'builtin' | 'unbatched' | 'custom';

export interface ParamSpec {
  name: string;
  min: number;
  max: number;
}

export interface RenderCapabilities {
  adapter_name: string;
  vendor: number;
  device: number;
  device_type: string;
  driver: string;
  driver_info: string;
  backend: string;
  gpu_preprocessing: string;
  features: string[];
  limits: Record<string, number>;
}

export interface Telemetry {
  frame: number;
  fps: number;
  frame_ms: number;
  cpu_ms: number;
  entities: number;
  clone_entities: number;
  instances: number;
  instancing: { mode: InstancingMode; count: number; animate: boolean } | null;
  indirect_drawing: boolean;
  compute_dispatches: number;
  instance_uploads: number;
  model: string;
  errors: string[];
  device_lost: boolean;
  rendering_stopped: boolean;
  renderer_inits: number;
  params: Record<string, number> | null;
  playback: { seconds: number; playing: boolean; rate: number; duration: number };
  window: { physical_width: number; physical_height: number; scale_factor: number };
  render: RenderCapabilities | null;
}

export async function startEngine(canvasSelector: string): Promise<void> {
  await init();
  wasm.start(canvasSelector, 'assets');
}

export const engine = {
  setParam: (name: string, value: number) => wasm.set_param(name, value),
  setInstancing: (mode: InstancingMode, count: number) => wasm.set_instancing(mode, count),
  setAnimateClones: (animate: boolean) => wasm.set_animate_clones(animate),
  resetCamera: () => wasm.reset_camera(),
  takeSelection: (): string | undefined => wasm.take_selection() ?? undefined,
  frameNode: (id: string) => wasm.frame_node(id),
  setPlayback: (seconds: number, playing: boolean, rate: number, duration: number) => wasm.set_playback(seconds, playing, rate, duration),
  uploadGlb: (id: string, bytes: Uint8Array) => wasm.upload_glb(id, bytes),
  telemetry: (): Telemetry => JSON.parse(wasm.telemetry()),
  paramSchema: (): ParamSpec[] => JSON.parse(wasm.param_schema()),
  graphSchema: (): NodeSpec[] => JSON.parse(wasm.graph_schema()),
  graphStatus: (): NodeExecutionStatus[] => JSON.parse(wasm.graph_status()),
  graphDownstream: (nodeId: string): string[] => JSON.parse(wasm.graph_downstream(nodeId)),
  defaultGraph: (): GraphDocument => JSON.parse(wasm.default_graph()),
  loadGraph: (document: string) => wasm.load_graph(document),
  setNodeParam: (nodeId: string, name: string, value: number) => wasm.set_node_param(nodeId, name, value),
};
