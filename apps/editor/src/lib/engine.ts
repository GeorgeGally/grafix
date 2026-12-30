// Thin typed wrapper over the wasm-bindgen package produced by
// scripts/build-web.sh. The UI talks to the engine only through this file.

import init, * as wasm from '../wasm-pkg/bridge_wasm.js';

import type { GraphDocument, NodeSpec, NodeExecutionStatus } from './graph-types';

/** A bundled file an example needs in this browser's library, named by its content hash. */
export interface ExampleAsset {
  id: string;
  /** Path below the build's assets folder. */
  file: string;
  kind: 'glb' | 'image' | 'video';
  media_type: string;
  name: string;
}
export interface Example {
  slug: string;
  title: string;
  /** Listed among the showcases; the rest are reached through their node. */
  showcase: boolean;
  /** The node type this is the example for, and that node's ID in the document. */
  feature?: { node_type: string; node: string };
  assets?: ExampleAsset[];
  document: GraphDocument;
}
export interface AudioBands { level: number; bass: number; mid: number; treble: number; beat: number }

export type InstancingMode = 'off' | 'builtin' | 'unbatched' | 'custom';
/** What the viewport handles change, named like the node settings. */
export type HandleTool = 'position' | 'rotation' | 'scale';
/** One step of a handle drag: world units, degrees, or a scale factor change. */
export interface HandleEvent { phase: 'begin' | 'update' | 'end'; axis: 'x' | 'y' | 'z'; delta: number }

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
  clone_sets?: { id: string; count: number; mode: InstancingMode }[];
  particles?: number;
  /** Modifier outputs by node ID. */
  signals?: Record<string, number>;
  /** Values modifiers drove this frame, keyed "node.param". */
  driven?: Record<string, number>;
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
  /** What the editor's viewport camera shows now, in camera-node units. */
  editor_view?: { target: [number, number, number]; distance: number; yaw: number; pitch: number } | null;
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
  /** On-object handles on `id` (none when null) for the transform tool. */
  setHandles: (id: string | null, tool: HandleTool, at = { x: 0, y: 0, z: 0 }) =>
    wasm.set_handles(id ?? undefined, tool, at.x, at.y, at.z),
  takeHandleEvents: (): HandleEvent[] => JSON.parse(wasm.take_handle_events()),
  setPlayback: (seconds: number, playing: boolean, rate: number, duration: number) => wasm.set_playback(seconds, playing, rate, duration),
  /** Offline render: freezes time, then draws one frame `seconds` later. */
  renderStep: (seconds: number) => wasm.render_step(seconds),
  /** Frames drawn on request since the render began. */
  renderedFrames: (): number => wasm.rendered_frames(),
  /** Ends an offline render; time follows the clock again. */
  renderEnd: () => wasm.render_end(),
  uploadGlb: (id: string, bytes: Uint8Array) => wasm.upload_glb(id, bytes),
  telemetry: (): Telemetry => JSON.parse(wasm.telemetry()),
  /** Live signal values by node ID; light enough to read every frame. */
  signalValues: (): Record<string, number> => JSON.parse(wasm.signal_values()),
  paramSchema: (): ParamSpec[] => JSON.parse(wasm.param_schema()),
  graphSchema: (): NodeSpec[] => JSON.parse(wasm.graph_schema()),
  graphStatus: (): NodeExecutionStatus[] => JSON.parse(wasm.graph_status()),
  graphDownstream: (nodeId: string): string[] => JSON.parse(wasm.graph_downstream(nodeId)),
  defaultGraph: (): GraphDocument => JSON.parse(wasm.default_graph()),
  loadGraph: (document: string) => wasm.load_graph(document),
  /** A saved project in the format this build writes. */
  upgradeGraph: (document: GraphDocument): GraphDocument =>
    JSON.parse(wasm.upgrade_graph(JSON.stringify(document))),
  exampleGraphs: (): Example[] => JSON.parse(wasm.example_graphs()),
  setAudio: (bands: AudioBands) =>
    wasm.set_audio(bands.level, bands.bass, bands.mid, bands.treble, bands.beat),
  setPointer: (x: number, y: number) => wasm.set_pointer(x, y),
  setMidi: (channel: number, controller: number, value: number) =>
    wasm.set_midi(channel, controller, value),
  uploadTexture: (nodeId: string, width: number, height: number, rgba: Uint8Array) =>
    wasm.upload_texture(nodeId, width, height, rgba),
  setNodeParam: (nodeId: string, name: string, value: number) => wasm.set_node_param(nodeId, name, value),
};
