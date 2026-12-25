// Keyframe maths shared by the timeline's lanes and curve view.
// Mirrors `graph_core::sample_track` so what the timeline draws is what the
// engine plays.

import type { AnimationTrack } from './graph-types';

/** A track's value at `seconds`: held before the first and after the last key. */
export function sampleTrack(track: AnimationTrack, seconds: number): number | undefined {
  const keys = track.keys;
  if (!keys.length) return undefined;
  if (seconds <= keys[0].time) return keys[0].value;
  for (let i = 1; i < keys.length; i++) {
    const a = keys[i - 1];
    const b = keys[i];
    if (seconds <= b.time) {
      if (track.interpolation === 'step') return a.value;
      let t = Math.min(1, Math.max(0, (seconds - a.time) / (b.time - a.time)));
      if (track.interpolation === 'smooth') t = t * t * (3 - 2 * t);
      return a.value + (b.value - a.value) * t;
    }
  }
  return keys[keys.length - 1].value;
}

/** Value range a curve is drawn in: its keys, padded, never zero height. */
export function valueRange(track: AnimationTrack): { low: number; high: number } {
  let low = Math.min(...track.keys.map((key) => key.value));
  let high = Math.max(...track.keys.map((key) => key.value));
  if (high - low < 1e-6) {
    const pad = Math.max(1, Math.abs(low) * 0.5);
    low -= pad;
    high += pad;
  }
  const pad = (high - low) * 0.12;
  return { low: low - pad, high: high + pad };
}

/** Time rounded to the hundredth the document stores. */
export function roundTime(seconds: number): number {
  return Math.round(Math.min(120, Math.max(0, seconds)) * 100) / 100;
}

export type TrackEdit =
  | { node: string; parameter: string; op: 'move'; time: number; to: { time: number; value?: number } }
  | { node: string; parameter: string; op: 'remove'; time: number }
  | { node: string; parameter: string; op: 'add'; time: number; value: number }
  | { node: string; parameter: string; op: 'interpolation'; interpolation: AnimationTrack['interpolation'] };

/** Sends one edit to the graph editor, which owns the document and its undo. */
export function editTrack(edit: TrackEdit): void {
  window.dispatchEvent(new CustomEvent('grafix:track-edit', { detail: edit }));
}
