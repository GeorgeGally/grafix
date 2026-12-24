// The cable being dragged right now, shared between the editor (which sees
// the drag start and end) and every node card (which lights up the sockets
// that would accept it).

import type { PortType } from './graph-types';

export interface CableDrag {
  node: string;
  /** Which side the drag started from: an output (source) or an input (target). */
  side: 'source' | 'target';
  type: PortType;
}

export const cableDrag = $state<{ current: CableDrag | null }>({ current: null });

/** Whether a socket would accept the cable being dragged. */
export function accepts(drag: CableDrag, node: string, side: 'source' | 'target', type: PortType): boolean {
  return drag.node !== node && drag.side !== side && drag.type === type;
}
