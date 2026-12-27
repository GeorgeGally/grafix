// Where a new node goes and what it plugs into. Pure functions over the
// graph document, so the editor and its tests share one set of rules.

import type { GraphDocument, GraphEdge, GraphNode, NodeSpec, PortSpec, PortType } from './graph-types';
import { previewExtra } from './previews';

/** Card geometry, matching GraphNode's layout. */
export const CARD_WIDTH = 196;
export function cardHeight(spec: NodeSpec | undefined, collapsed = false): number {
  if (collapsed) return 36;
  const rows = Math.max(spec?.inputs.length ?? 0, spec?.outputs.length ?? 0, 1);
  return 36 + rows * 24 + 12 + (spec ? previewExtra(spec.type_id, spec) : 0);
}

/** Inputs a new node may fill without replacing an existing cable. */
function freeInputs(document: GraphDocument, node: GraphNode, spec: NodeSpec): PortSpec[] {
  return spec.inputs.filter((input) => input.multiple ||
    !document.edges.some((e) => e.to.node === node.id && e.to.port === input.name));
}

/**
 * Sockets a new node is never wired into on its own: what a Cloner copies
 * (another cloner's set) or scatters over (a surface or model) is a
 * deliberate choice, made by dragging a cable.
 */
const DELIBERATE: Record<string, string[]> = { 'clone.cloner': ['clones', 'surface', 'model'] };
const automatic = (type: string) => (port: PortSpec) => !DELIBERATE[type]?.includes(port.name);

/** The end of a cable dragged out of a socket and let go over empty canvas. */
export interface LooseCable {
  node: string;
  port: string;
  /** The socket's side: an output (source) or an input (target). */
  side: 'source' | 'target';
  type: PortType;
}

/** Whether a node of `spec` has a socket the loose cable can plug into. */
export function fitsCable(spec: NodeSpec, cable: LooseCable): boolean {
  if (cable.side === 'target') return spec.outputs.some((o) => o.data_type === cable.type);
  return spec.inputs.some((i) => i.data_type === cable.type) ||
    (cable.type === 'float' && spec.params.some((p) => p.kind === 'number'));
}

/**
 * The cable that joins a new node to a loose cable's socket, and any cable it
 * replaces (an input that takes one cable gives up its old one). A float
 * cable meeting a node with no float socket returns `drive: true`: the
 * caller asks which number setting it should drive.
 */
export function joinCable(
  document: GraphDocument,
  getSpec: (type: string) => NodeSpec | undefined,
  added: GraphNode,
  cable: LooseCable,
): { add: GraphEdge[]; remove: GraphEdge[]; drive: boolean } {
  const spec = getSpec(added.type);
  if (!spec) return { add: [], remove: [], drive: false };
  if (cable.side === 'source') {
    const input = spec.inputs.find((i) => i.data_type === cable.type);
    if (!input) return { add: [], remove: [], drive: cable.type === 'float' };
    return { add: [{ from: { node: cable.node, port: cable.port }, to: { node: added.id, port: input.name } }],
      remove: [], drive: false };
  }
  const output = spec.outputs.find((o) => o.data_type === cable.type);
  if (!output) return { add: [], remove: [], drive: false };
  const target = document.nodes.find((n) => n.id === cable.node);
  const many = target && getSpec(target.type)?.inputs.find((i) => i.name === cable.port)?.multiple;
  return {
    add: [{ from: { node: added.id, port: output.name }, to: { node: cable.node, port: cable.port } }],
    remove: many ? [] : document.edges.filter((e) => e.to.node === cable.node && e.to.port === cable.port),
    drive: false,
  };
}

export interface AutoWire {
  /** Cables to add. */
  add: GraphEdge[];
  /** Cables to remove, when the new node is inserted into an existing one. */
  remove: GraphEdge[];
  /** The node the new card should sit beside, and on which side. */
  anchor: { node: GraphNode; side: 'left' | 'right' } | null;
}

/**
 * Wire a freshly added node into the graph without replacing any existing
 * cable. In order of preference:
 *  1. into a free input of the selected node (its new source);
 *  2. from the selected node's output into the new node, taking over the
 *     selected node's single onward cable when the new node passes the same
 *     type through (insert);
 *  3. into a free Scene or Output input of the matching type.
 */
export function autoWire(
  document: GraphDocument,
  getSpec: (type: string) => NodeSpec | undefined,
  added: GraphNode,
  selected: GraphNode | null,
): AutoWire {
  const none: AutoWire = { add: [], remove: [], anchor: null };
  const addedSpec = getSpec(added.type);
  if (!addedSpec) return none;
  const selectedSpec = selected && selected.id !== added.id ? getSpec(selected.type) : undefined;

  if (selected && selectedSpec) {
    for (const input of freeInputs(document, selected, selectedSpec).filter(automatic(selected.type))) {
      const output = addedSpec.outputs.find((o) => o.data_type === input.data_type);
      if (output) {
        return {
          add: [{ from: { node: added.id, port: output.name }, to: { node: selected.id, port: input.name } }],
          remove: [],
          anchor: { node: selected, side: 'left' },
        };
      }
    }
    for (const output of selectedSpec.outputs) {
      const input = addedSpec.inputs.filter(automatic(added.type))
        .find((i) => i.data_type === output.data_type);
      if (!input) continue;
      const wire: AutoWire = {
        add: [{ from: { node: selected.id, port: output.name }, to: { node: added.id, port: input.name } }],
        remove: [],
        anchor: { node: selected, side: 'right' },
      };
      const passThrough = addedSpec.outputs.find((o) => o.data_type === output.data_type);
      const onward = document.edges.filter((e) => e.from.node === selected.id && e.from.port === output.name);
      if (passThrough && onward.length === 1) {
        wire.remove.push(onward[0]);
        wire.add.push({ from: { node: added.id, port: passThrough.name }, to: onward[0].to });
      }
      return wire;
    }
  }

  for (const targetType of ['scene.compose', 'render.output']) {
    if (added.type === targetType) continue;
    const target = document.nodes.find((n) => n.type === targetType);
    const targetSpec = target && getSpec(target.type);
    if (!target || !targetSpec) continue;
    for (const input of freeInputs(document, target, targetSpec)) {
      const output = addedSpec.outputs.find((o) => o.data_type === input.data_type);
      if (output) {
        return {
          add: [{ from: { node: added.id, port: output.name }, to: { node: target.id, port: input.name } }],
          remove: [],
          anchor: { node: target, side: 'left' },
        };
      }
    }
  }
  return none;
}

export interface Box { x: number; y: number; width: number; height: number }

/** Where a card beside `anchor` should start, before collision checks. */
export function besidePosition(anchor: Box, side: 'left' | 'right', gap = 64): { x: number; y: number } {
  return {
    x: side === 'left' ? anchor.x - CARD_WIDTH - gap : anchor.x + anchor.width + gap,
    y: anchor.y,
  };
}

/**
 * The nearest spot to `want` (searching down, then up, in small steps)
 * where a card of `size` overlaps none of `others`.
 */
export function freeSpot(
  want: { x: number; y: number },
  size: { width: number; height: number },
  others: Box[],
  margin = 20,
): { x: number; y: number } {
  const overlaps = (x: number, y: number) => others.some((box) =>
    x < box.x + box.width + margin && x + size.width + margin > box.x &&
    y < box.y + box.height + margin && y + size.height + margin > box.y);
  const step = 24;
  for (let k = 0; k < 120; k++) {
    const offset = Math.ceil(k / 2) * step * (k % 2 === 1 ? 1 : -1);
    if (!overlaps(want.x, want.y + offset)) return { x: want.x, y: want.y + offset };
  }
  return want;
}
