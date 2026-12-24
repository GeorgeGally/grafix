// Quick-add search: match what people call a thing, not only its title.

import type { NodeSpec } from './graph-types';

// Everyday words for each node, keyed by type id or type-id prefix.
const SYNONYMS: Record<string, string[]> = {
  'asset.': ['model', 'mesh', 'gltf', 'glb', 'object'],
  'geometry.': ['mesh', 'shape', 'primitive', 'object'],
  'deform.twist': ['bend', 'warp', 'spiral', 'deform'],
  'material.pbr': ['shader', 'surface', 'colour', 'color', 'metal', 'texture'],
  'effector.random': ['jitter', 'noise', 'randomize', 'scatter'],
  'clone.': ['copy', 'copies', 'array', 'instance', 'instances', 'repeat', 'duplicate', 'scatter'],
  'lighting.': ['lamp', 'sun', 'shadow'],
  'field.compute2d': ['noise', 'pattern', 'procedural', 'texture', 'generator'],
  'scene.compose': ['world', 'group', 'collect'],
  'camera.': ['view', 'lens', 'shot'],
  'fx.bloom': ['glow', 'glare', 'halo', 'post', 'effect'],
  'fx.aberration': ['rgb split', 'chromatic', 'fringe', 'lens', 'glitch', 'post', 'effect'],
  'fx.vignette': ['darken', 'edges', 'frame', 'post', 'effect'],
  'animation.lfo': ['oscillator', 'sine', 'wave', 'modulate', 'animate', 'pulse'],
  'render.output': ['render', 'final', 'screen', 'display'],
};

function synonyms(spec: NodeSpec): string[] {
  return Object.entries(SYNONYMS)
    .filter(([key]) => key.endsWith('.') ? spec.type_id.startsWith(key) : spec.type_id === key)
    .flatMap(([, words]) => words);
}

/** Lower is better; Infinity means no match. */
function score(spec: NodeSpec, terms: string[]): number {
  const title = spec.title.toLowerCase();
  const words = title.split(/\s+/);
  const aliases = synonyms(spec);
  const haystack = [spec.category, spec.type_id, spec.description].join(' ').toLowerCase();
  let total = 0;
  for (const term of terms) {
    if (title === term) total += 0;
    else if (title.startsWith(term)) total += 1;
    else if (words.some((word) => word.startsWith(term))) total += 2;
    else if (aliases.some((alias) => alias.startsWith(term))) total += 3;
    else if (title.includes(term)) total += 4;
    else if (haystack.includes(term)) total += 5;
    else return Infinity;
  }
  return total;
}

/** Catalog entries matching every word of `query`, best match first. */
export function searchNodes(catalog: NodeSpec[], query: string, limit = 12): NodeSpec[] {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const offered = catalog.filter((spec) => spec.type_id !== 'math.add');
  if (!terms.length) return offered.slice(0, limit);
  return offered
    .map((spec, index) => ({ spec, index, rank: score(spec, terms) }))
    .filter((entry) => entry.rank !== Infinity)
    .sort((a, b) => a.rank - b.rank || a.index - b.index)
    .slice(0, limit)
    .map((entry) => entry.spec);
}
