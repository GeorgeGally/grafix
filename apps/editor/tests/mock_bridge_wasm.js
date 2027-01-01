// Test-only browser stub. Never ship this file in a release build.
// The node registry and the shipped examples are the real ones, generated
// by graph-core (`editor_fixtures_match_the_registry_and_examples`).
import nodeTypes from '../../tests/fixtures/graph-schema.json';
import examples from '../../tests/fixtures/examples.json';

const node = (id, type, x, y, params = {}) => ({
  id, type, ui: { x, y }, params, version: 1,
});
const edge = (a, b, c, d) => ({
  from: { node: a, port: b }, to: { node: c, port: d },
});
const initial = {
  format_version: 3, name: 'Browser Interaction Test',
  nodes: [
    node('cube', 'geometry.shape', 100, 250, { shape: 'cube' }),
    node('clones', 'clone.cloner', 370, 240, { layout: 'sphere', count: 2000, mode: 'custom', animate: 'on' }),
    node('scene', 'scene.compose', 680, 250),
    node('camera', 'camera.orbit', 680, 430),
    node('output', 'render.output', 1010, 250),
  ],
  edges: [
    edge('cube', 'geometry', 'clones', 'source'),
    edge('clones', 'instances', 'scene', 'clones'),
    edge('scene', 'scene', 'output', 'scene'),
    edge('camera', 'camera', 'output', 'camera'),
  ],
};

export default async function init() {}
export function graph_schema() { return JSON.stringify(nodeTypes); }
export function graph_status() {
  const doc = globalThis.__grafixGraph || initial;
  const reachable = new Set();
  const stack = doc.nodes.filter((n) => n.type === 'render.output').map((n) => n.id);
  while (stack.length) {
    const id = stack.pop();
    if (reachable.has(id)) continue;
    reachable.add(id);
    for (const edge of doc.edges) if (edge.to.node === id) stack.push(edge.from.node);
  }
  const approximate = new Set();
  for (const cloner of doc.nodes.filter((n) => n.type.startsWith('clone.') &&
      reachable.has(n.id) && (n.params.mode ?? 'custom') === 'custom')) {
    const source = doc.edges.find((e) => e.to.node === cloner.id && e.to.port === 'source');
    const material = source && doc.edges.find((e) => e.to.node === source.from.node &&
      e.to.port === 'material');
    if (material) approximate.add(material.from.node);
  }
  return JSON.stringify(doc.nodes.map((n) => n.bypass ? { id: n.id, state: 'bypassed', message: 'Bypassed' } : ({
    id: n.id,
    state: !reachable.has(n.id) ? 'inactive' :
      approximate.has(n.id) ? 'partial' :
      n.type.startsWith('clone.') && !doc.edges.some((e) =>
        e.to.node === n.id && e.to.port === 'source') ? 'incomplete' : 'active',
    message: !reachable.has(n.id) ? 'Not connected to output' :
      approximate.has(n.id) ? 'A Fast cloner draws this with simplified lighting' :
      'Connected to render output',
  })));
}
export function graph_downstream(id) {
  const doc = globalThis.__grafixGraph || initial;
  if (!doc.nodes.some((n) => n.id === id)) return '[]';
  const reached = new Set();
  const stack = [id];
  while (stack.length) {
    const current = stack.pop();
    if (reached.has(current)) continue;
    reached.add(current);
    for (const edge of doc.edges) if (edge.from.node === current) stack.push(edge.to.node);
  }
  return JSON.stringify([...reached].sort());
}
export function default_graph() { return JSON.stringify(initial); }
export function load_graph(data) {
  const project = JSON.parse(data);
  if (project.nodes.filter((n) => n.type === 'render.output').length > 1) {
    throw new Error('only one output supported');
  }
  globalThis.__grafixGraph = project;
}
export function set_node_param(id, key, value) {
  const node = globalThis.__grafixGraph.nodes.find((n) => n.id === id);
  if (!node) throw new Error('unknown node');
  node.params[key] = value;
}
export function start() {}
export function set_param() {}
export function set_instancing() {}
export function set_animate_clones() {}
export function reset_camera() {}
export function take_selection() { return undefined; }
export function frame_node(id) { globalThis.__grafixFramed = id; }
// Tests read what handles show and queue handle drags as the engine would.
export function set_handles(id, tool) { globalThis.__grafixHandles = { id: id ?? null, tool }; }
export function take_handle_events() {
  const events = globalThis.__grafixHandleEvents ?? [];
  globalThis.__grafixHandleEvents = [];
  return JSON.stringify(events);
}
export function upload_glb(id, bytes) { globalThis.__grafixUploaded = {id, length:bytes.length}; }
export function set_playback(seconds, playing, rate, duration) {
  globalThis.__grafixPlayback = {seconds, playing, rate, duration};
}
export function telemetry() {
  return JSON.stringify(globalThis.__grafixTelemetry ?? {});
}
// Tests set `__grafixSignals` to drive signal card previews.
export function signal_values() {
  return JSON.stringify(globalThis.__grafixSignals ?? globalThis.__grafixTelemetry?.signals ?? {});
}
// Format 1's separate primitive and cloner nodes, as graph-core's
// migration folds them (crates/graph-core/src/migrate.rs, fold_variant).
const LEGACY = {
  'geometry.cube': ['geometry.shape', 'shape', 'cube', {}],
  'geometry.sphere': ['geometry.shape', 'shape', 'sphere', {}],
  'geometry.cylinder': ['geometry.shape', 'shape', 'cylinder', {}],
  'geometry.cone': ['geometry.shape', 'shape', 'cone', {}],
  'geometry.plane': ['geometry.shape', 'shape', 'plane', { width: 2, depth: 2 }],
  'geometry.torus': ['geometry.shape', 'shape', 'torus', {}],
  'geometry.text': ['geometry.shape', 'shape', 'text', { depth: 0.25 }],
  'clone.fibonacci': ['clone.cloner', 'layout', 'sphere', { count: 2000, animate: 'on' }],
  'clone.grid': ['clone.cloner', 'layout', 'grid', { count: 125 }],
  'clone.radial': ['clone.cloner', 'layout', 'ring', { count: 80 }],
  'clone.spiral': ['clone.cloner', 'layout', 'spiral', { count: 300, radius: 2.5 }],
};
export function upgrade_graph(data) {
  const project = JSON.parse(data);
  if (!Number.isInteger(project.format_version)) throw new Error('not a grafix document: format_version is missing');
  if (project.format_version < 2) {
    for (const n of project.nodes) {
      const legacy = LEGACY[n.type];
      if (!legacy) continue;
      const [type, variant, value, defaults] = legacy;
      n.type = type;
      n.params = { ...defaults, ...n.params, [variant]: value };
    }
  }
  if (project.format_version < 3) {
    // Same rule as graph-core: the nearest flat square grid.
    for (const n of project.nodes) {
      if (n.type !== 'clone.cloner' || n.params?.layout !== 'grid') continue;
      const count = Math.max(1, Math.round(n.params.count ?? 500));
      const nearest = (value, unit) => Math.max(1, Math.floor((value + Math.floor(unit / 2)) / unit));
      let columns = 100, rows = 100, layers = Math.min(100, nearest(count, 10000));
      if (count <= 10000) {
        columns = 1;
        while (columns * columns < count) columns += 1;
        rows = nearest(count, columns);
        layers = 1;
      }
      Object.assign(n.params, { columns, rows, layers });
    }
  }
  return JSON.stringify({ ...project, format_version: 3 });
}
export function example_graphs() { return JSON.stringify(examples); }
export function set_audio(level, bass, mid, treble, beat) {
  globalThis.__grafixAudio = { level, bass, mid, treble, beat };
}
export function set_pointer(x, y) { globalThis.__grafixPointer = [x, y]; }
export function set_midi(channel, controller, value) {
  globalThis.__grafixMidi = { channel, controller, value };
}
export function upload_texture(id, width, height, rgba) {
  (globalThis.__grafixTextures ??= {})[id] = { width, height, length: rgba.length };
}
export function param_schema() { return '[]'; }
// Offline render: steps are recorded; each paints the canvas a colour that
// follows the rendered time, so captured frames differ from one another.
let renderedFrames = 0;
let renderTime = 0;
export function render_step(seconds) {
  if (!globalThis.__grafixRenderSteps) { renderedFrames = 0; renderTime = 0; globalThis.__grafixRenderSteps = []; }
  globalThis.__grafixRenderSteps.push(seconds);
  renderTime += seconds;
  const canvas = document.getElementById('grafix-canvas');
  const context = canvas?.getContext('2d');
  if (context) {
    context.fillStyle = `hsl(${Math.round(renderTime * 240) % 360} 80% 50%)`;
    context.fillRect(0, 0, canvas.width, canvas.height);
  }
  renderedFrames++;
}
export function rendered_frames() { return renderedFrames; }
export function render_end() {
  globalThis.__grafixRenderEnded = (globalThis.__grafixRenderEnded ?? 0) + 1;
  globalThis.__grafixRenderSteps = undefined;
  renderedFrames = 0;
}
