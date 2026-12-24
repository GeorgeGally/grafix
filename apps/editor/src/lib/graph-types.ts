export type PortType = 'geometry' | 'effector' | 'material' | 'scene_object' | 'instance_set' | 'texture2_d' | 'light' | 'scene' | 'camera' | 'effect' | 'float' | 'particles' | 'environment';
/** `multiple`: the input accepts any number of cables. */
export interface PortSpec { name: string; data_type: PortType; multiple?: boolean }
export type GraphParamValue = number | string | boolean | number[];
export interface ParamSpec {
  name: string;
  kind: 'number' | 'enum' | 'bool' | 'color' | 'asset_ref' | 'text';
  /** Whole numbers only. */
  integer?: boolean;
  default: GraphParamValue;
  min?: number;
  max?: number;
  options?: string[];
  group?: string;
  unit?: string;
  /** For a node with a variant (a Geometry's shape): the variants this setting applies to. */
  shown_for?: string[];
}
export interface NodeSpec {
  type_id: string; title: string; category: string; description: string;
  inputs: PortSpec[]; outputs: PortSpec[]; params: ParamSpec[];
  /** The choice setting that picks what the node is (shape, layout). */
  variant?: string;
}
export interface GraphNode { id: string; type: string; label?: string; version: number; params: Record<string, GraphParamValue>; ui: { x: number; y: number } }
export interface GraphEdge { from: { node: string; port: string }; to: { node: string; port: string } }
export interface AnimationKey { time: number; value: number }
export interface AnimationTrack {
  node: string;
  parameter: string;
  interpolation: 'linear' | 'step' | 'smooth';
  keys: AnimationKey[];
}
export interface GraphDocument {
  format_version: number;
  name: string;
  nodes: GraphNode[];
  edges: GraphEdge[];
  tracks?: AnimationTrack[];
  timeline?: { duration: number };
}
export interface NodeExecutionStatus {
  id: string;
  state: 'active' | 'inactive' | 'partial' | 'incomplete' | 'unsupported';
  message: string;
}
export interface GraphCardData {
  spec: NodeSpec;
  label?: string;
  execution?: NodeExecutionStatus;
  /** Number parameters a modifier drives: shown as sockets on the card. */
  driven?: string[];
  [key: string]: unknown;
}
export const PROJECT_STORAGE_KEY = 'grafix:graph:v1';

/** Selection mirrored into the viewport for axis drag controls. */
export interface SpatialSelection {
  id: string;
  title: string;
  active: boolean;
  position: { x: number; y: number; z: number };
}

/** Socket colour per data type, shared by node cards and the palette. */
export const PORT_COLORS: Record<PortType, string> = {
  effector: '#b4c89f', material: '#c6a7d5', geometry: '#dcb482', scene_object: '#dcb482',
  instance_set: '#e8b27d', texture2_d: '#96b4ea', light: '#f1df9d', scene: '#ced7eb',
  camera: '#c6b7fa', effect: '#a5cfba', float: '#b6c3ce', particles: '#f0a8c0',
  environment: '#9fd4dc',
};
