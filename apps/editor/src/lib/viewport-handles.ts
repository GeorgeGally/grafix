// Keeps the engine's on-object handles on the node being edited, and turns
// handle drags into the same viewport-transform edits the X/Y/Z panel sends,
// so the graph editor stays the one owner of the document and its undo.

import { engine, type HandleEvent, type HandleTool } from './engine';

export interface HandleState {
  /** The node whose handles show, or null for none. */
  id: string | null;
  tool: HandleTool;
  snap: boolean;
  /** Where the node says it is, for nodes without a scene object. */
  at?: { x: number; y: number; z: number };
}

const SNAP_STEP: Record<HandleTool, number> = { position: 0.25, rotation: 15, scale: 0.1 };

/** Starts mirroring `state()` every frame; returns a stop function. */
export function startViewportHandles(state: () => HandleState): () => void {
  let shown: string | null = null;
  // A snapped drag gathers small steps until they make a whole step.
  let carry = 0;
  let frame = 0;
  const send = (phase: HandleEvent['phase'], axis: HandleEvent['axis'], delta: number, now: HandleState) =>
    window.dispatchEvent(new CustomEvent('grafix:viewport-transform', {
      detail: { phase, axis, delta, tool: now.tool, snap: now.snap, relative: now.tool === 'scale' },
    }));
  const pump = () => {
    const now = state();
    const at = now.at ?? { x: 0, y: 0, z: 0 };
    const key = [now.id ?? '', now.tool, at.x, at.y, at.z].join('|');
    if (key !== shown) {
      try { engine.setHandles(now.id, now.tool, at); shown = key; } catch { /* engine not ready yet */ }
    }
    let events: HandleEvent[] = [];
    try { events = engine.takeHandleEvents(); } catch { /* engine not ready yet */ }
    for (const event of events) {
      if (event.phase !== 'update') {
        carry = 0;
        send(event.phase, event.axis, 0, now);
        continue;
      }
      let delta = event.delta;
      if (now.snap) {
        const step = SNAP_STEP[now.tool];
        carry += delta;
        delta = Math.trunc(carry / step) * step;
        carry -= delta;
        if (!delta) continue;
      }
      send('update', event.axis, delta, now);
    }
    frame = requestAnimationFrame(pump);
  };
  frame = requestAnimationFrame(pump);
  return () => cancelAnimationFrame(frame);
}
