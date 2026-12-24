// Where a new node goes and what it plugs into. Pure functions over the
// graph document, so the editor and its tests share one set of rules.

import type { GraphDocument, GraphEdge, GraphNode, NodeSpec, PortSpec } from './graph-types';

/** Card geometry, matching GraphNode's layout. */
export const CARD_WIDTH = 196;
export function cardHeight(spec: NodeSpec | undefined): number {
  const rows = Math.max(spec?.inputs.length ?? 0, spec?.outputs.length ?? 0, 1);
  return 36 + rows * 24 + 12;
}

/** Scene inputs that collect any number of cables; every other input takes one. */
export function acceptsMany(nodeType: string, port: string): boolean {
  return nodeType === 'scene.compose' && ['model', 'geometry', 'light'].includes(port);
}

/** Inputs a new node may fill without replacing an existing cable. */
function freeInputs(document: GraphDocument, node: GraphNode, spec: NodeSpec): PortSpec[] {
  return spec.inputs.filter((input) => acceptsMany(node.type, input.name) ||
    !document.edges.some((e) => e.to.node === node.id && e.to.port === input.name));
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
    for (const input of freeInputs(document, selected, selectedSpec)) {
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
      const input = addedSpec.inputs.find((i) => i.data_type === output.data_type);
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
