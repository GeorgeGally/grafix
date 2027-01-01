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
export interface GraphNode {
  id: string; type: string; label?: string; version: number; params: Record<string, GraphParamValue>;
  ui: { x: number; y: number; collapsed?: boolean };
  /** Switched off: the engine skips it, passing its input through where it can. */
  bypass?: boolean;
}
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
  /** Loop length in seconds. */
  timeline?: { duration: number };
  frames?: GraphFrame[];
  /** The picture size the project is made for; missing fills the window. */
  output?: { width: number; height: number };
}
/** A titled backdrop behind a group of cards; it only organises the graph. */
export interface GraphFrame { id: string; label: string; color?: FrameColor; x: number; y: number; width: number; height: number }
/** Matches graph_core::FRAME_COLORS. */
export const FRAME_COLORS = ['grey', 'blue', 'teal', 'green', 'amber', 'rose', 'violet'] as const;
export type FrameColor = typeof FRAME_COLORS[number];
/** What a frame's flow node carries; edits go back through the callbacks. */
export interface FrameData {
  label: string;
  color: FrameColor;
  rename: (label: string) => void;
  resized: () => void;
  [key: string]: unknown;
}
export const FRAME_TINTS: Record<FrameColor, string> = {
  grey: '#8a8f99', blue: '#5b9dff', teal: '#4fc1b6', green: '#7cc47f', amber: '#e0b46c', rose: '#ee7d93', violet: '#a98bf2',
};
export interface NodeExecutionStatus {
  id: string;
  state: 'active' | 'inactive' | 'partial' | 'incomplete' | 'unsupported' | 'bypassed';
  message: string;
}
export interface GraphCardData {
  spec: NodeSpec;
  label?: string;
  execution?: NodeExecutionStatus;
  /** Number parameters a modifier drives: shown as sockets on the card. */
  driven?: string[];
  /** Folded to its title bar. */
  collapsed?: boolean;
  /** Switched off. */
  bypassed?: boolean;
  /** The node's settings, for previews drawn from them. */
  params?: Record<string, GraphParamValue>;
  toggle?: () => void;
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
