// Number settings: a slider range that covers useful values, and dragging a
// setting's name or number left and right to change it.

import type { ParamSpec } from './graph-types';

/**
 * The slider's range. Hard limits can be far wider than anything useful
 * (a count up to 100,000 whose default is 500), which leaves the useful
 * values in the first pixels of the track. Past 200 units wide the slider
 * covers about four times the default, or more when the value is already
 * further out; typing and dragging still reach the hard limits. Angles keep
 * their full turn.
 */
export function softRange(param: Pick<ParamSpec, 'min' | 'max' | 'default' | 'unit'>, value: number): [number, number] {
  const min = param.min ?? 0;
  const max = param.max ?? 1;
  if (param.unit === '°' || max - min <= 200) return [min, max];
  const reach = Math.max(Math.abs(Number(param.default)) * 4, Math.abs(value) * 1.5, 10);
  return min < 0 ? [Math.max(min, -reach), Math.min(max, reach)] : [min, Math.min(max, min + reach)];
}

/** How far one pixel of drag moves a value whose slider spans `range`. */
export function perPixel(range: [number, number], integer = false): number {
  const step = (range[1] - range[0]) / 400;
  return integer ? Math.max(step, 0.25) : step;
}

export interface ScrubOptions {
  value: () => number;
  /** Change per pixel; Shift drags ten times finer, Alt ten times coarser. */
  perPixel: () => number;
  min?: number;
  max?: number;
  integer?: boolean;
  onbegin?: () => void;
  onchange: (value: number) => void;
  onend?: () => void;
}

/**
 * Svelte action: drag the element sideways to change a number. A press that
 * moves less than a few pixels stays an ordinary click (focusing an input,
 * or the control a label is for).
 */
export function scrub(node: HTMLElement, initial: ScrubOptions) {
  let options = initial;
  let press: { id: number; x: number; last: number; value: number; active: boolean } | null = null;

  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    press = { id: event.pointerId, x: event.clientX, last: event.clientX, value: options.value(), active: false };
  }
  function move(event: PointerEvent) {
    if (!press || press.id !== event.pointerId) return;
    if (!press.active) {
      if (Math.abs(event.clientX - press.x) < 4) return;
      press.active = true;
      press.last = event.clientX;
      node.setPointerCapture(event.pointerId);
      node.classList.add('scrubbing');
      if (document.activeElement === node) node.blur();
      options.onbegin?.();
    }
    event.preventDefault();
    const factor = event.shiftKey ? 0.1 : event.altKey ? 10 : 1;
    press.value += (event.clientX - press.last) * options.perPixel() * factor;
    press.last = event.clientX;
    press.value = Math.max(options.min ?? -Infinity, Math.min(options.max ?? Infinity, press.value));
    const shown = options.integer ? Math.round(press.value) : Number(press.value.toPrecision(6));
    options.onchange(shown);
  }
  function up(event: PointerEvent) {
    if (!press || press.id !== event.pointerId) return;
    const active = press.active;
    press = null;
    if (!active) return;
    node.classList.remove('scrubbing');
    if (node.hasPointerCapture(event.pointerId)) node.releasePointerCapture(event.pointerId);
    options.onend?.();
    // The drag ends in a click; it must not also focus the control.
    node.addEventListener('click', (click) => { click.preventDefault(); click.stopPropagation(); },
      { capture: true, once: true });
  }

  node.addEventListener('pointerdown', down);
  node.addEventListener('pointermove', move);
  node.addEventListener('pointerup', up);
  node.addEventListener('pointercancel', up);
  return {
    update(next: ScrubOptions) { options = next; },
    destroy() {
      node.removeEventListener('pointerdown', down);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', up);
      node.removeEventListener('pointercancel', up);
    },
  };
}
