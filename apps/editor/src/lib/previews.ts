// Small live pictures on node cards, so you can see where a picture goes
// wrong without opening each node. Everything is drawn in the editor from
// what it already has: the media it feeds the engine, a texture's own
// settings and the live signal values.
import type { GraphParamValue, NodeSpec } from './graph-types';
import { swatchStyle } from './presets';

export type PreviewKind = 'media' | 'pattern' | 'material' | 'sky' | 'signal';

/** Preview strip height (px) per kind. */
const STRIP: Record<PreviewKind, number> = {
  media: 96, pattern: 96, material: 56, sky: 40, signal: 36,
};
/** Space under the strip, inside the card. */
export const PREVIEW_GAP = 10;

export function previewKind(type: string, spec?: NodeSpec): PreviewKind | null {
  if (type === 'texture.image' || type === 'texture.video' || type === 'texture.webcam') return 'media';
  if (type === 'texture.pattern') return 'pattern';
  if (type === 'material.pbr') return 'material';
  if (type === 'environment.atmosphere') return 'sky';
  if (spec?.outputs.some((port) => port.data_type === 'float')) return 'signal';
  return null;
}

export function previewStrip(kind: PreviewKind): number { return STRIP[kind]; }

/** How much taller a card is for its preview. */
export function previewExtra(type: string, spec?: NodeSpec): number {
  const kind = previewKind(type, spec);
  return kind ? STRIP[kind] + PREVIEW_GAP : 0;
}

// --- Sources -------------------------------------------------------------

export interface MediaPreview { source: CanvasImageSource; width: number; height: number; mirror?: boolean }
const media = new Map<string, MediaPreview>();
/** MediaFeeds shares what it decodes for the engine; null when a feed stops. */
export function setMediaPreview(id: string, preview: MediaPreview | null) {
  const old = media.get(id);
  if (old && old.source instanceof ImageBitmap && old.source !== preview?.source) old.source.close();
  if (preview) media.set(id, preview); else media.delete(id);
}

/** Four seconds of values at the preview rate. */
const HISTORY = 80;
const signals = new Map<string, { values: Float32Array; next: number; filled: number }>();
let readSignals: (() => Record<string, number>) | null = null;
/** Where live signal values come from; read once per preview frame while a signal card shows. */
export function setSignalSource(read: (() => Record<string, number>) | null) { readSignals = read; }
function recordSignals(values: Record<string, number> | undefined) {
  if (!values) return;
  for (const [id, value] of Object.entries(values)) {
    let track = signals.get(id);
    if (!track) signals.set(id, track = { values: new Float32Array(HISTORY), next: 0, filled: 0 });
    track.values[track.next] = Number.isFinite(value) ? value : 0;
    track.next = (track.next + 1) % HISTORY;
    track.filled = Math.min(HISTORY, track.filled + 1);
  }
}

// --- Static previews -------------------------------------------------------

/** A CSS background for previews that need no canvas. */
export function staticPreview(type: string, params: Record<string, GraphParamValue>): string | null {
  if (type === 'material.pbr' || type === 'environment.atmosphere') return swatchStyle(type, params);
  return null;
}

// --- Drawing -----------------------------------------------------------------

/** The texture node feeding a material's base texture, so its ball can wear it. */
export interface TextureSource { id: string; type: string; params: Record<string, GraphParamValue> }

interface Target {
  texture?: () => TextureSource | null;
  canvas: HTMLCanvasElement;
  context: CanvasRenderingContext2D;
  kind: PreviewKind;
  id: string;
  params: () => Record<string, GraphParamValue>;
  /** Pattern pictures depend only on settings: redraw when they change. */
  drawn?: string;
  /** The card's data colour, read once. */
  color?: string;
}
const targets = new Set<Target>();
let loop = 0;
let last = 0;
const FRAME_MS = 1000 / 20;

function tick(now: number) {
  loop = requestAnimationFrame(tick);
  if (now - last < FRAME_MS) return;
  last = now;
  if (readSignals && [...targets].some((target) => target.kind === 'signal')) {
    try { recordSignals(readSignals()); } catch { /* engine not ready */ }
  }
  for (const target of targets) draw(target);
}

/** Draws a card's preview into `canvas` until the returned function is called. */
export function attachPreview(canvas: HTMLCanvasElement, kind: PreviewKind, id: string,
  params: () => Record<string, GraphParamValue>, texture?: () => TextureSource | null): () => void {
  const context = canvas.getContext('2d');
  if (!context) return () => {};
  const target: Target = { canvas, context, kind, id, params, texture };
  targets.add(target);
  draw(target);
  if (!loop) loop = requestAnimationFrame(tick);
  return () => {
    targets.delete(target);
    if (!targets.size) { cancelAnimationFrame(loop); loop = 0; }
  };
}

function size(target: Target): [number, number] {
  const { canvas } = target;
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  const width = Math.max(1, Math.round(canvas.clientWidth * ratio));
  const height = Math.max(1, Math.round(canvas.clientHeight * ratio));
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
  return [width, height];
}

function draw(target: Target) {
  const [w, h] = size(target);
  const c = target.context;
  if (target.kind === 'pattern') {
    const params = target.params();
    const key = JSON.stringify([w, h, params.pattern, params.color_a, params.color_b, params.repeat]);
    if (key === target.drawn) return;
    target.drawn = key;
    drawPattern(c, w, h, params);
  } else if (target.kind === 'signal') {
    target.color ??= getComputedStyle(target.canvas).getPropertyValue('--type-color').trim() || '#9ec5ff';
    drawSignal(c, w, h, signals.get(target.id), target.color);
  } else if (target.kind === 'media') {
    const preview = media.get(target.id);
    c.clearRect(0, 0, w, h);
    if (preview) cover(c, preview.source, preview.width, preview.height, w, h, preview.mirror);
  } else if (target.kind === 'material') {
    const params = target.params();
    const texture = target.texture?.() ?? null;
    // Media changes every frame; everything else only when its settings do.
    const key = texture?.type.startsWith('texture.') && texture.type !== 'texture.pattern' ? null
      : JSON.stringify([w, h, params, texture]);
    if (key && key === target.drawn) return;
    target.drawn = key ?? undefined;
    drawBall(c, w, h, params, texture);
  }
}

const swatchCanvas = document.createElement('canvas');
/** A lit ball wearing the material's texture, tinted by its base colour. */
function drawBall(c: CanvasRenderingContext2D, w: number, h: number,
  params: Record<string, GraphParamValue>, texture: TextureSource | null) {
  c.clearRect(0, 0, w, h);
  const r = Math.round(h * 0.36);
  const x = w / 2, y = h / 2;
  c.save();
  c.fillStyle = 'rgb(0 0 0 / .45)';
  c.beginPath(); c.ellipse(x, y + r * 0.92, r * 0.8, r * 0.18, 0, 0, Math.PI * 2); c.fill();
  c.beginPath(); c.arc(x, y, r, 0, Math.PI * 2); c.clip();
  c.fillStyle = rgb(params.base_color, [0.66, 0.82, 0.96]);
  c.fillRect(x - r, y - r, r * 2, r * 2);
  if (texture) {
    let source: CanvasImageSource | null = null, sw = 0, sh = 0, mirror = false;
    if (texture.type === 'texture.pattern') {
      swatchCanvas.width = swatchCanvas.height = r * 2;
      drawPattern(swatchCanvas.getContext('2d')!, r * 2, r * 2, texture.params);
      source = swatchCanvas; sw = sh = r * 2;
    } else {
      const found = media.get(texture.id);
      if (found) ({ source, width: sw, height: sh, mirror = false } = found);
    }
    if (source) {
      c.globalCompositeOperation = 'multiply';
      c.translate(x - r, y - r);
      cover(c, source, sw, sh, r * 2, r * 2, mirror);
      c.setTransform(1, 0, 0, 1, 0, 0);
      c.globalCompositeOperation = 'source-over';
    }
  }
  const rough = Number(params.roughness ?? 0.5);
  const metal = Number(params.metallic ?? 0);
  const shine = c.createRadialGradient(x - r * 0.32, y - r * 0.44, 0, x - r * 0.32, y - r * 0.44, r * (0.16 + rough * 0.7));
  shine.addColorStop(0, `rgb(255 255 255 / ${((1 - rough) * (metal > 0.5 ? 0.95 : 0.75)).toFixed(2)})`);
  shine.addColorStop(1, 'rgb(255 255 255 / 0)');
  const shade = c.createRadialGradient(x, y, r * 0.5, x, y, r);
  shade.addColorStop(0, 'rgb(0 0 0 / 0)');
  shade.addColorStop(1, `rgb(0 0 0 / ${metal > 0.5 ? 0.7 : 0.55})`);
  c.fillStyle = shade; c.fillRect(x - r, y - r, r * 2, r * 2);
  c.fillStyle = shine; c.fillRect(x - r, y - r, r * 2, r * 2);
  c.restore();
}

/** Fills the box with the source, cropping to keep its aspect. */
function cover(c: CanvasRenderingContext2D, source: CanvasImageSource, sw: number, sh: number,
  w: number, h: number, mirror = false) {
  if (!sw || !sh) return;
  const scale = Math.max(w / sw, h / sh);
  const cw = w / scale, ch = h / scale;
  c.save();
  if (mirror) { c.translate(w, 0); c.scale(-1, 1); }
  try { c.drawImage(source, (sw - cw) / 2, (sh - ch) / 2, cw, ch, 0, 0, w, h); } catch { /* not decoded yet */ }
  c.restore();
}

const rgb = (value: GraphParamValue | undefined, fallback: [number, number, number]) => {
  const [r, g, b] = Array.isArray(value) && value.length === 3 ? value.map(Number) : fallback;
  const to = (v: number) => Math.round(Math.max(0, Math.min(1, v)) * 255);
  return `rgb(${to(r)} ${to(g)} ${to(b)})`;
};

function drawPattern(c: CanvasRenderingContext2D, w: number, h: number, params: Record<string, GraphParamValue>) {
  const a = rgb(params.color_a, [0.95, 0.95, 0.95]);
  const b = rgb(params.color_b, [0.08, 0.09, 0.11]);
  const repeat = Math.max(1, Math.min(64, Number(params.repeat ?? 8)));
  // The texture is square; the strip shows its middle at the same cell size.
  const cell = w / repeat;
  const cols = Math.ceil(w / cell), rows = Math.ceil(h / cell);
  const top = (h - rows * cell) / 2;
  c.fillStyle = b;
  c.fillRect(0, 0, w, h);
  c.fillStyle = a;
  switch (String(params.pattern ?? 'checker')) {
    case 'stripes':
      for (let x = 0; x < cols; x++) c.fillRect(x * cell, 0, cell / 2, h);
      break;
    case 'dots':
      for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
        c.beginPath();
        c.arc((x + 0.5) * cell, top + (y + 0.5) * cell, cell * 0.3, 0, Math.PI * 2);
        c.fill();
      }
      break;
    case 'gradient': {
      const gradient = c.createLinearGradient(0, 0, w, 0);
      gradient.addColorStop(0, b);
      gradient.addColorStop(1, a);
      c.fillStyle = gradient;
      c.fillRect(0, 0, w, h);
      break;
    }
    case 'noise': {
      const n = Math.max(2, Math.round(repeat * 2));
      const size = w / n;
      for (let y = 0; y * size < h; y++) for (let x = 0; x < n; x++) {
        c.globalAlpha = hash(x, y);
        c.fillRect(x * size, y * size, size + 0.5, size + 0.5);
      }
      c.globalAlpha = 1;
      break;
    }
    default:
      for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
        if ((x + y) % 2 === 0) c.fillRect(x * cell, top + y * cell, cell, cell);
      }
  }
}

function hash(x: number, y: number): number {
  const s = Math.sin(x * 127.1 + y * 311.7) * 43758.5453;
  return s - Math.floor(s);
}

function drawSignal(c: CanvasRenderingContext2D, w: number, h: number,
  track: { values: Float32Array; next: number; filled: number } | undefined, color: string) {
  c.clearRect(0, 0, w, h);
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  if (!track || track.filled < 2) return;
  const values: number[] = [];
  for (let i = track.filled; i > 0; i--) values.push(track.values[(track.next - i + HISTORY) % HISTORY]);
  let low = Math.min(...values), high = Math.max(...values);
  if (high - low < 1e-6) { low -= 0.5; high += 0.5; }
  const pad = 3 * ratio;
  const y = (v: number) => pad + (1 - (v - low) / (high - low)) * (h - pad * 2);
  const x = (i: number) => w - (values.length - 1 - i) * (w / (HISTORY - 1));
  if (low < 0 && high > 0) {
    c.strokeStyle = 'rgb(255 255 255 / .08)';
    c.lineWidth = ratio;
    c.beginPath(); c.moveTo(0, y(0)); c.lineTo(w, y(0)); c.stroke();
  }
  c.beginPath();
  values.forEach((v, i) => (i ? c.lineTo(x(i), y(v)) : c.moveTo(x(i), y(v))));
  c.strokeStyle = color;
  c.lineWidth = 1.5 * ratio;
  c.lineJoin = 'round';
  c.stroke();
  c.lineTo(x(values.length - 1), h);
  c.lineTo(x(0), h);
  c.closePath();
  c.globalAlpha = 0.14;
  c.fillStyle = color;
  c.fill();
  c.globalAlpha = 1;
  c.beginPath();
  c.arc(x(values.length - 1), y(values[values.length - 1]), 2 * ratio, 0, Math.PI * 2);
  c.fillStyle = color;
  c.fill();
}
