<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import { slide } from 'svelte/transition';
  import {
    SvelteFlow, Controls, MiniMap, Background, BackgroundVariant, useSvelteFlow,
    type Node as FlowNode, type Edge as FlowEdge, type Connection,
    type OnConnectStart, type OnConnectEnd, type OnReconnectEnd,
  } from '@xyflow/svelte';
  import '@xyflow/svelte/dist/style.css';
  import GraphNode from './GraphNode.svelte';
  import FrameNode from './FrameNode.svelte';
  import CableEdge from './CableEdge.svelte';
  import {checkGlb, glbHash, readGlb, storeGlb, listStoredGlb,
    type StoredGlb} from './asset-store';
  import { engine, type Example, type Telemetry } from './engine';
  import { installExampleAssets } from './example-assets';
  import { exportPlayer, fetchBuildFile } from './export';
  import { OUTPUT_SIZES } from './output-sizes';
  import ColorField from './ColorField.svelte';
  import MessageLog from './MessageLog.svelte';
  import ContextMenu, { type MenuItem } from './ContextMenu.svelte';
  import ShortcutSheet from './ShortcutSheet.svelte';
  import { messages } from './messages.svelte';
  import { readMedia, storeMedia } from './media';
  import { autoWire, besidePosition, cardHeight, CARD_WIDTH, fitsCable, freeSpot, joinCable,
    type Box, type LooseCable } from './wiring';
  import { searchNodes } from './node-search';
  import { perPixel, scrub, softRange, type ScrubOptions } from './number-scrub';
  import { isToggle, nodeTitle, optionLabel, paramLabel, variantTitle } from './labels';
  import { roundTime, type TrackEdit } from './animation';
  import { presetsFor, type Preset } from './presets';
  import PresetSwatches from './PresetSwatches.svelte';
  import { previewExtra, setSignalSource } from './previews';
  import ExampleGallery, { type GalleryItem } from './ExampleGallery.svelte';
  import { cableDrag } from './connection-drag.svelte';
  import {
    PROJECT_STORAGE_KEY,
    type GraphDocument, type GraphNode as GraphRecord,
    type GraphCardData, type GraphEdge, type NodeSpec, type SpatialSelection, type GraphParamValue,
    type NodeExecutionStatus, type AnimationTrack, type PortSpec, PORT_COLORS,
    FRAME_COLORS, FRAME_TINTS, type FrameData, type GraphFrame,
  } from './graph-types';

  let { ready = false, telemetry = null, suspended = false, welcome = false, lastMidi = null, viewport, onSpatialSelection, onSelect, onGraphChange, onPlay, onRender, onExample }: {
    ready?: boolean;
    /** The render viewport, shown above the graph between palette and inspector. */
    viewport?: Snippet;
    /** Hidden behind Play: ignore keyboard shortcuts. */
    suspended?: boolean;
    /** Open the examples on a first visit, when there is no saved project. */
    welcome?: boolean;
    telemetry?: Telemetry | null;
    /** The last MIDI control change received, for MIDI learn. */
    lastMidi?: { channel: number; controller: number } | null;
    onSpatialSelection?: (value: SpatialSelection | null) => void;
    /** The selected node, so the timeline can show its keys. */
    onSelect?: (id: string | null) => void;
    onGraphChange?: (value: GraphDocument) => void;
    onPlay?: () => void;
    /** Open the Render dialog: video or image files of the animation. */
    onRender?: () => void;
    /** An example loaded: the host restarts the timeline at its length. */
    onExample?: (document: GraphDocument) => void;
  } = $props();
  const { screenToFlowPosition, setCenter, getZoom, fitView, getViewport, setViewport } = useSvelteFlow();
  // Graph zoom, so card and frame titles can stay readable far out.
  let zoom = $state(1);
  // Frames are flow nodes too, told apart from cards by node type; the id prefix only avoids id collisions.
  const FRAME_PREFIX = 'frame:';
  const isFrame = (node: { type?: string }) => node.type === 'frame';
  let selectedFrame = $state<string | null>(null);
  let flowElement: HTMLDivElement | undefined;
  let flowHeight = $state(0);
  // A short graph pane keeps its room for cards, not the minimap.
  const MINIMAP_ROOM = 360;
  const nodeTypes = { grafix: GraphNode, frame: FrameNode };
  const edgeTypes = { cable: CableEdge };

  let initialized = $state(false);
  let doc = $state<GraphDocument | null>(null);
  const frame = $derived(doc?.frames?.find((item) => item.id === selectedFrame) ?? null);
  let catalog = $state<NodeSpec[]>([]);
  let examples = $state<Example[]>([]);
  /** Parameter list opened by dropping a modifier's cable on a node. */
  let picker = $state<{ x: number; y: number; source: string; port: string;
    target: string; query: string } | null>(null);
  let nodes = $state.raw<FlowNode<GraphCardData>[]>([]);
  let edges = $state.raw<FlowEdge[]>([]);
  let execution = $state<NodeExecutionStatus[]>([]);
  let selectedId = $state<string | null>(null);
  let search = $state('');
  let assetLibrary = $state<StoredGlb[]>([]);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let history = $state<GraphDocument[]>([]);
  let future = $state<GraphDocument[]>([]);
  let gesture: GraphDocument | null = null;
  let commandOpen = $state(false);
  let commandSearch = $state('');
  let commandInput = $state<HTMLInputElement | undefined>(undefined);
  let commandIndex = $state(0);
  // Where the pointer last was over the graph, so Tab adds under it.
  let graphPointer: { x: number; y: number } | null = null;
  let commandAt: { x: number; y: number } | undefined;
  /** A cable let go over empty canvas: quick add offers only nodes it fits. */
  let commandCable = $state<LooseCable | null>(null);
  let inspectorElement = $state<HTMLElement | undefined>(undefined);
  const TRANSFORM_OPEN_KEY = 'grafix:inspector:transform-open';
  let transformOpen = $state(localStorage.getItem(TRANSFORM_OPEN_KEY) === '1');
  function rememberTransformOpen(value: boolean) {
    if (value === transformOpen) return;
    transformOpen = value;
    localStorage.setItem(TRANSFORM_OPEN_KEY, value ? '1' : '0');
  }
  let dropTip = $state<{ x: number; y: number; text: string } | null>(null);
  let propertySearch = $state('');
  let clipboard: GraphRecord | null = null;
  // Side panes start wider on big screens; dragging their edge resizes them.
  const wide = innerWidth >= 2000;
  let inspectorWidth = $state(wide ? 360 : 300);
  let paletteWidth = $state(wide ? 216 : 184);
  let bodyElement: HTMLDivElement;
  let paneDrag: 'palette' | 'inspector' | null = null;

  const selected = $derived(doc?.nodes.find((n) => n.id === selectedId) ?? null);
  const selectedSpec = $derived(catalog.find((s) => s.type_id === selected?.type) ?? null);
  const hasTransform = $derived(!!selectedSpec?.params.some((p) => p.name === 'position_x'));
  const selectedTracks = $derived((doc?.tracks ?? []).filter((track) => track.node === selectedId));
  /** Selected node's number parameters driven by a modifier -> that modifier. */
  const drivers = $derived.by(() => {
    const map = new Map<string, GraphRecord>();
    if (!doc || !selected || !selectedSpec) return map;
    for (const edge of doc.edges) {
      if (edge.to.node !== selected.id || selectedSpec.inputs.some((p) => p.name === edge.to.port)) continue;
      const source = doc.nodes.find((n) => n.id === edge.from.node);
      if (source) map.set(edge.to.port, source);
    }
    return map;
  });
  // The engine owns execution semantics, including known approximations;
  // cable reachability alone is not a reliable "live" status.
  const selectedExecution = $derived(execution.find((n) => n.id === selectedId) ?? null);
  const selectedActive = $derived(
    selectedExecution?.state === 'active' || selectedExecution?.state === 'partial'
  );
  const parameterGroups = $derived.by(() => {
    if (!selectedSpec) return [];
    const grouped = new Map<string, NodeSpec['params']>();
    for (const param of selectedSpec.params) {
      if (/^(position|rotation|scale)_[xyz]$/.test(param.name)) continue;
      if (param.name === selectedSpec.variant) continue;
      if (selected && !applies(param, selected, selectedSpec)) continue;
      if (propertySearch && !(param.name + ' ' + param.group)
        .toLowerCase().includes(propertySearch.trim().toLowerCase())) continue;
      const group = param.group ?? 'General';
      if (!grouped.has(group)) grouped.set(group, []);
      grouped.get(group)!.push(param);
    }
    return [...grouped].map(([name, params]) => ({ name, params }));
  });
  // What the palette and quick add offer. A node with a variant is one
  // entry, plus one per variant while searching, so "torus" finds a
  // Geometry set to Torus.
  interface Entry { key: string; spec: NodeSpec; title: string; preset?: Record<string, GraphParamValue> }
  function entries(query: string): Entry[] {
    const q = query.trim().toLowerCase();
    const found: Entry[] = [];
    for (const spec of catalog) {
      if ((spec.title + ' ' + spec.category + ' ' + spec.type_id).toLowerCase().includes(q)) {
        found.push({ key: spec.type_id, spec, title: spec.title });
      }
      const options = spec.variant && q ? spec.params.find((p) => p.name === spec.variant)?.options ?? [] : [];
      for (const option of options) {
        const title = variantName(spec, option);
        if (title.toLowerCase().includes(q)) {
          found.push({ key: spec.type_id + ':' + option, spec, title, preset: { [spec.variant!]: option } });
        }
      }
    }
    return found;
  }
  const results = $derived(entries(search));

  const paletteGroups = $derived.by(() => {
    const groups = new Map<string, Entry[]>();
    for (const entry of results) {
      if (!groups.has(entry.spec.category)) groups.set(entry.spec.category, []);
      groups.get(entry.spec.category)!.push(entry);
    }
    return [...groups].map(([name, specs]) => ({ name, specs }));
  });
  function exampleFor(type: string): Example | undefined {
    return examples.find((example) => example.feature?.node_type === type);
  }
  // The Examples menu lists the showcases, then each node's own example
  // under the node's palette category.
  const nodeExampleGroups = $derived.by(() => {
    const groups = new Map<string, NodeSpec[]>();
    for (const spec of catalog) {
      if (!exampleFor(spec.type_id)) continue;
      groups.set(spec.category, [...(groups.get(spec.category) ?? []), spec]);
    }
    return [...groups].map(([name, specs]) => ({ name, specs }));
  });
  /** The texture node feeding a material's base texture, for its card's ball. */
  function baseTexture(document: GraphDocument, node: GraphRecord) {
    if (node.type !== 'material.pbr') return undefined;
    const edge = document.edges.find((e) => e.to.node === node.id && e.to.port === 'base_texture');
    const source = edge && document.nodes.find((n) => n.id === edge.from.node);
    return source ? { id: source.id, type: source.type, params: source.params } : undefined;
  }
  // Signal cards draw their recent values, read straight from the engine.
  $effect(() => {
    if (!ready) return;
    setSignalSource(() => engine.signalValues());
    return () => setSignalSource(null);
  });
  // The project's own settings, shown when nothing is selected.
  let customSize = $state(false);
  const sizeChoice = $derived.by(() => {
    const output = doc?.output;
    if (!output) return 'fill';
    const preset = OUTPUT_SIZES.find(({ size }) => size[0] === output.width && size[1] === output.height);
    return preset && !customSize ? preset.size.join('x') : 'custom';
  });
  const loopLength = $derived(doc?.timeline?.duration ?? telemetry?.playback?.duration ?? 12);
  /** The Scene the Output renders, whose background is the project's. */
  const projectScene = $derived.by(() => {
    if (!doc) return null;
    const output = doc.nodes.find((n) => n.type === 'render.output');
    const edge = output && doc.edges.find((e) => e.to.node === output.id && e.to.port === 'scene');
    return doc.nodes.find((n) => n.id === edge?.from.node && n.type === 'scene.compose') ?? null;
  });
  function updateProject(change: (next: GraphDocument) => void) {
    if (!doc) return;
    const next = clone(doc);
    change(next);
    open(next);
  }
  const clampSize = (value: number) => Math.round(Math.max(16, Math.min(8192, value || 16)));
  function setOutput(choice: string) {
    if (choice === 'custom' && doc?.output) { customSize = true; return; }
    updateProject((next) => {
      if (choice === 'fill') delete next.output;
      else if (choice === 'custom') next.output = next.output ?? { width: 1920, height: 1080 };
      else { const [width, height] = choice.split('x').map(Number); next.output = { width, height }; }
    });
    customSize = choice === 'custom';
  }
  function setOutputSize(width: number, height: number) {
    updateProject((next) => { next.output = { width: clampSize(width), height: clampSize(height) }; });
    customSize = true;
  }
  function setTimeline(change: { duration: number }) {
    updateProject((next) => { next.timeline = { ...(next.timeline ?? { duration: loopLength }), ...change }; });
  }
  let galleryOpen = $state(false);
  const galleryScenes = $derived<GalleryItem[]>([
    ...examples.filter((example) => example.showcase)
      .map((example) => ({ id: example.slug, title: example.title, thumb: example.slug })),
    { id: 'two', title: 'Two Materials', thumb: 'two-materials' },
  ]);
  const galleryGroups = $derived(nodeExampleGroups.map((group) => ({
    name: group.name,
    items: group.specs.map((spec) => ({
      id: 'node:' + spec.type_id, title: spec.title, thumb: exampleFor(spec.type_id)?.slug ?? '',
    })),
  })));
  function pickExample(choice: string) {
    galleryOpen = false;
    if (choice === 'two') void loadTwoObjects();
    else if (choice.startsWith('node:')) void loadExample(exampleFor(choice.slice(5)), true);
    else void loadExample(examples.find((entry) => entry.slug === choice));
  }
  // Palette categories fold like an accordion. The first two start open;
  // every choice is remembered. A search shows all matches, folded or not.
  const FOLD_STORAGE_KEY = 'grafix:palette:open:v1';
  let openGroups = $state<Record<string, boolean>>(readFolds());
  function readFolds(): Record<string, boolean> {
    try {
      const saved = JSON.parse(localStorage.getItem(FOLD_STORAGE_KEY) ?? '{}');
      return saved && typeof saved === 'object' && !Array.isArray(saved) ? saved : {};
    } catch { return {}; }
  }
  const categories = $derived([...new Set(catalog.map((spec) => spec.category))]);
  function groupOpen(name: string): boolean {
    return openGroups[name] ?? categories.indexOf(name) < 2;
  }
  function toggleGroup(name: string) {
    openGroups = { ...openGroups, [name]: !groupOpen(name) };
    localStorage.setItem(FOLD_STORAGE_KEY, JSON.stringify(openGroups));
  }
  const searching = $derived(search.trim() !== '');
  const foldMotion = typeof matchMedia === 'function' &&
    matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 140;
  function humanize(name: string): string {
    const words = name.replaceAll('_', ' ');
    return words.charAt(0).toUpperCase() + words.slice(1);
  }

  const commandResults = $derived.by((): Entry[] => {
    const cable = commandCable;
    const fits = (spec: NodeSpec) => !cable || fitsCable(spec, cable);
    const found = searchNodes(catalog, commandSearch, Infinity).filter(fits)
      .map((spec) => ({ key: spec.type_id, spec, title: spec.title }));
    const query = commandSearch.trim().toLowerCase();
    const variants = entries(commandSearch).filter((entry) => entry.preset && fits(entry.spec));
    const exact = variants.filter((entry) => entry.title.toLowerCase() === query);
    return [...exact, ...found, ...variants.filter((entry) => !exact.includes(entry))].slice(0, 12);
  });

  // Svelte 5 $state creates proxies. structuredClone(proxy) throws a
  // DataCloneError and silently breaks add/connect/parameter edits.
  // $state.snapshot produces a deep, plain-data copy of our JSON document.
  function clone<T>(value: T): T { return $state.snapshot(value) as unknown as T; }

  // Mirror the selected spatial node into the viewport. The graph remains the
  // single source of truth; this is just a read-only interaction surface.
  $effect(() => {
    if (!hasTransform || !selected || !selectedSpec) {
      onSpatialSelection?.(null);
      return;
    }
    const position = Object.fromEntries(['x', 'y', 'z'].map((axis) => {
      const name = 'position_' + axis;
      const param = selectedSpec.params.find((p) => p.name === name);
      return [axis, Number(selected.params[name] ?? param?.default ?? 0)];
    })) as { x: number; y: number; z: number };
    onSpatialSelection?.({
      id: selected.id,
      title: nodeName(selected),
      active: selectedActive,
      position,
    });
  });

  // Light up the path an edit to the selected node travels: every cable
  // between nodes the engine reports downstream of it.
  $effect(() => {
    const id = selectedId;
    if (!doc) return;
    let reached = new Set<string>();
    if (id) {
      try { reached = new Set(engine.graphDownstream(id)); } catch { /* engine not ready */ }
    }
    edges = untrack(() => edges).map((edge) => ({
      ...edge,
      class: reached.has(edge.source) && reached.has(edge.target) ? 'feeds' : undefined,
    }));
  });

  // Picking a card anywhere (graph, viewport, timeline) leaves frame editing.
  $effect(() => { if (selectedId) untrack(() => (selectedFrame = null)); });

  // A newly selected node's inspector starts at its top, not wherever the
  // previous node's inspector was scrolled to.
  $effect(() => {
    const id = selectedId;
    untrack(() => {
      if (inspectorElement) inspectorElement.scrollTop = 0;
      onSelect?.(id);
    });
  });

  // The timeline's key diamonds retime (`to`) or delete (`to: null`) every
  // key the node has at `from`, as one undo step.
  $effect(() => {
    function onKeyEdit(event: Event) {
      const detail = (event as CustomEvent<{ node: string; from: number; to: number | null }>).detail;
      if (!doc || !detail) return;
      const next = clone(doc);
      const to = detail.to === null ? null : Math.round(Math.min(120, Math.max(0, detail.to)) * 100) / 100;
      let changed = false;
      for (const track of next.tracks ?? []) {
        if (track.node !== detail.node) continue;
        const moving = track.keys.filter((key) => Math.abs(key.time - detail.from) < 0.005);
        if (!moving.length) continue;
        changed = true;
        track.keys = track.keys.filter((key) => !moving.includes(key) &&
          (to === null || Math.abs(key.time - to) >= 0.005));
        if (to !== null) track.keys.push({ ...moving[0], time: to });
        track.keys.sort((a, b) => a.time - b.time);
      }
      if (!changed) return;
      next.tracks = (next.tracks ?? []).filter((track) => track.keys.length > 0);
      if (open(next)) {
        notice = to === null ? 'Removed key at ' + detail.from.toFixed(2) + 's'
          : 'Moved key to ' + to.toFixed(2) + 's';
      }
    }
    window.addEventListener('grafix:key-edit', onKeyEdit);
    return () => window.removeEventListener('grafix:key-edit', onKeyEdit);
  });

  // The timeline's lanes and curves edit one setting's keys: move a key in
  // time (and value, in the curve view), add one, remove one or change how
  // the setting eases between keys. Each is one undo step.
  $effect(() => {
    function onTrackEdit(event: Event) {
      const edit = (event as CustomEvent<TrackEdit>).detail;
      if (!doc || !edit) return;
      const next = clone(doc);
      const track = (next.tracks ?? []).find((item) => item.node === edit.node && item.parameter === edit.parameter);
      if (!track) return;
      const type = next.nodes.find((node) => node.id === edit.node)?.type;
      const param = type ? getSpec(type)?.params.find((p) => p.name === edit.parameter) : undefined;
      const fit = (value: number) => {
        let fitted = Math.max(param?.min ?? -Infinity, Math.min(param?.max ?? Infinity, value));
        if (param?.integer) fitted = Math.round(fitted);
        return Math.round(fitted * 1000) / 1000;
      };
      const near = (a: number, b: number) => Math.abs(a - b) < 0.005;
      const label = paramLabel(type ?? '', edit.parameter);
      let message: string;
      if (edit.op === 'interpolation') {
        if ((track.interpolation || 'linear') === edit.interpolation) return;
        track.interpolation = edit.interpolation;
        message = label + ' eases ' + edit.interpolation;
      } else if (edit.op === 'remove') {
        const before = track.keys.length;
        track.keys = track.keys.filter((key) => !near(key.time, edit.time));
        if (track.keys.length === before) return;
        message = 'Removed ' + label + ' key at ' + edit.time.toFixed(2) + 's';
      } else {
        const time = roundTime(edit.op === 'add' ? edit.time : edit.to.time);
        let value: number;
        if (edit.op === 'add') {
          value = fit(edit.value);
        } else {
          const moving = track.keys.find((key) => near(key.time, edit.time));
          if (!moving) return;
          value = edit.to.value === undefined ? moving.value : fit(edit.to.value);
          if (near(moving.time, time) && moving.value === value) return;
          track.keys = track.keys.filter((key) => key !== moving);
        }
        track.keys = track.keys.filter((key) => !near(key.time, time));
        track.keys.push({ time, value });
        track.keys.sort((a, b) => a.time - b.time);
        message = (edit.op === 'add' ? 'Added ' : 'Moved ') + label + ' key to ' + time.toFixed(2) + 's';
      }
      next.tracks = (next.tracks ?? []).filter((item) => item.keys.length > 0);
      if (open(next)) notice = message;
    }
    window.addEventListener('grafix:track-edit', onTrackEdit);
    return () => window.removeEventListener('grafix:track-edit', onTrackEdit);
  });
  /** Moves the playhead, paused, so the viewport shows that moment. */
  function seek(time: number) {
    const playback = telemetry?.playback;
    engine.setPlayback(time, false, playback?.rate ?? 1, playback?.duration ?? 12);
  }

  // Every refusal and confirmation goes to the one message log. A notice
  // clears itself so the same one can be said again.
  $effect(() => {
    if (!notice) return;
    const said = notice;
    untrack(() => messages.report(said));
    const timer = setTimeout(() => (notice = null), 4000);
    return () => clearTimeout(timer);
  });
  /** A refused action: shown until fixed, and logged every time. */
  function fail(problem: string) {
    error = problem;
    messages.report(problem, 'error');
  }
  $effect(() => { if (!error) untrack(() => messages.settle('editor')); });

  $effect(() => {
    function onViewportSelect(event: Event) {
      const id = (event as CustomEvent<string>).detail;
      if (!doc?.nodes.some((node) => node.id === id)) return;
      selectedId = id;
      nodes = nodes.map((node) => ({ ...node, selected: node.id === id }));
    }
    window.addEventListener('grafix:viewport-select', onViewportSelect);
    return () => window.removeEventListener('grafix:viewport-select', onViewportSelect);
  });

  $effect(() => {
    function onViewportMove(event: Event) {
      const detail = (event as CustomEvent<{
        phase: 'begin' | 'update' | 'end';
        axis: 'x' | 'y' | 'z';
        delta: number;
        tool?: 'position' | 'rotation' | 'scale';
        snap?: boolean;
        /** The delta is a share of the current value (scale handles). */
        relative?: boolean;
      }>).detail;
      if (!detail || !selected || !selectedSpec || !hasTransform || !selectedActive) return;
      if (detail.phase === 'begin') {
        beginParamEdit();
      } else if (detail.phase === 'end') {
        finishParamEdit();
      } else if (detail.phase === 'update' && Number.isFinite(detail.delta)) {
        const tool = detail.tool ?? 'position';
        const name = tool + '_' + detail.axis;
        const def = selectedSpec.params.find((p) => p.name === name);
        if (!def) return;
        const current = Number(selected.params[name] ?? def.default);
        let next = detail.relative ? current * (1 + detail.delta) : current + detail.delta;
        if (detail.snap) {
          const interval = tool === 'rotation' ? 15 : tool === 'scale' ? 0.1 : 0.25;
          next = Math.round(next / interval) * interval;
          if (detail.relative && Math.abs(next - current) < 1e-9) {
            next = current + Math.sign(detail.delta) * interval;
          }
        }
        next = Math.max(def.min ?? -100, Math.min(def.max ?? 100, next));
        paramValue(name, Math.round(next * 1000) / 1000);
      }
    }
    window.addEventListener('grafix:viewport-transform', onViewportMove);
    return () => window.removeEventListener('grafix:viewport-transform', onViewportMove);
  });
  function getSpec(type: string): NodeSpec | undefined {
    return catalog.find((s) => s.type_id === type);
  }
  /** A declared input, or a number parameter (which takes a float cable). */
  function inputPort(spec: NodeSpec | undefined, name: string): PortSpec | undefined {
    const declared = spec?.inputs.find((p) => p.name === name);
    if (declared) return declared;
    return spec?.params.some((p) => p.name === name && p.kind === 'number')
      ? { name, data_type: 'float' } : undefined;
  }
  function drivenParams(document: GraphDocument, node: GraphRecord, spec: NodeSpec | undefined): string[] {
    return document.edges
      .filter((e) => e.to.node === node.id && !spec?.inputs.some((p) => p.name === e.to.port))
      .map((e) => e.to.port);
  }
  /** The variant a node is (a Geometry's shape), or null for other nodes. */
  function variantOf(node: GraphRecord, spec: NodeSpec | undefined): string | null {
    if (!spec?.variant) return null;
    const value = node.params[spec.variant] ?? spec.params.find((p) => p.name === spec.variant)?.default;
    return value === undefined ? null : String(value);
  }
  function applies(param: NodeSpec['params'][number], node: GraphRecord, spec: NodeSpec): boolean {
    const variant = variantOf(node, spec);
    return variant === null || !param.shown_for?.length || param.shown_for.includes(variant);
  }
  /** "Sphere" for a Geometry, "Ring cloner" for a Cloner. */
  const variantName = variantTitle;
  function defaultName(node: GraphRecord): string {
    return nodeTitle({ ...node, label: undefined }, getSpec(node.type));
  }
  function nodeName(node: GraphRecord): string {
    return nodeTitle(node, getSpec(node.type));
  }
  function upgrade(document: GraphDocument): GraphDocument {
    return engine.upgradeGraph(document);
  }
  function edgeId(edge: GraphEdge): string {
    return `${edge.from.node}:${edge.from.port}->${edge.to.node}:${edge.to.port}`;
  }
  // A saved project can name a node type this engine build does not know.
  // Render it as a card with the sockets its edges use instead of crashing.
  function missingSpec(document: GraphDocument, node: GraphRecord): NodeSpec {
    const ports = (side: 'from' | 'to') => [...new Set(document.edges
      .filter((e) => e[side].node === node.id).map((e) => e[side].port))]
      .map((name) => ({ name, data_type: 'float' as const }));
    return { type_id: node.type, title: node.type, category: 'Unknown',
      description: 'This engine build has no ' + node.type + ' node.',
      inputs: ports('to'), outputs: ports('from'), params: [] };
  }
  /** A cable takes the colour of the data it carries, like its sockets. */
  function cableColor(document: GraphDocument, edge: GraphEdge): string {
    const from = document.nodes.find((n) => n.id === edge.from.node);
    const type = from && getSpec(from.type)?.outputs.find((p) => p.name === edge.from.port)?.data_type;
    return (type && PORT_COLORS[type]) ?? '#5d6b7c';
  }
  function syncFlow(document: GraphDocument) {
    // Frames sit far below every card, even a selected (raised) one.
    // Typed as cards for the shared node list; `isFrame` tells them apart by type.
    const frames = (document.frames ?? []).map((f) => ({
      id: FRAME_PREFIX + f.id, type: 'frame', position: { x: f.x, y: f.y },
      width: f.width, height: f.height, zIndex: -1001, selected: f.id === selectedFrame,
      ariaLabel: 'Group ' + f.label,
      data: {
        label: f.label, color: f.color ?? 'grey',
        rename: (label: string) => updateFrame(f.id, { label }),
        resized: () => syncPositions(),
      } satisfies FrameData,
    })) as unknown as FlowNode<GraphCardData>[];
    nodes = [...frames, ...document.nodes.map((n) => ({
      id: n.id, type: 'grafix', position: { x: n.ui.x, y: n.ui.y },
      ariaLabel: nodeName(n),
      data: {
        spec: getSpec(n.type) ?? missingSpec(document, n),
        label: nodeName(n),
        execution: execution.find((status) => status.id === n.id),
        driven: getSpec(n.type) ? drivenParams(document, n, getSpec(n.type)) : [],
        collapsed: !!n.ui.collapsed,
        bypassed: !!n.bypass,
        toggle: () => toggleCollapsed(n.id),
        params: n.params,
        texture: baseTexture(document, n),
      },
    }))];
    edges = document.edges.map((e) => ({
      id: edgeId(e), source: e.from.node, sourceHandle: e.from.port,
      target: e.to.node, targetHandle: e.to.port, type: 'cable',
      style: '--edge-color:' + cableColor(document, e),
      data: { remove: () => removeCable(edgeId(e)) },
    }));
  }
  function persist() {
    if (doc) localStorage.setItem(PROJECT_STORAGE_KEY, JSON.stringify(doc));
  }
  function open(document: GraphDocument, remember = true): boolean {
    try {
      engine.loadGraph(JSON.stringify(document));
      execution = engine.graphStatus();
      if (remember && doc) { history = [...history.slice(-49), clone(doc)]; future = []; }
      if (doc?.output?.width !== document.output?.width || doc?.output?.height !== document.output?.height) customSize = false;
      doc = clone(document);
      onGraphChange?.(clone(document));
      syncFlow(document);
      if (selectedId && !document.nodes.some((n) => n.id === selectedId)) selectedId = null;
      error = null;
      persist();
      return true;
    } catch (cause) {
      fail(String(cause));
      return false;
    }
  }

  async function hydrateAssets(document: GraphDocument): Promise<void> {
    for (const node of document.nodes) {
      if (node.type !== 'asset.glb') continue;
      const id = String(node.params.asset_ref || '');
      if (!id) continue;
      const bytes = await readGlb(id);
      if (!bytes) throw new Error('GLB asset ' + id.slice(0, 12) +
        ' is not in this browser. Reimport its original .glb to relink it.');
      engine.uploadGlb(id, bytes);
    }
  }

  $effect(() => {
    if (!ready || initialized) return;
    initialized = true;
    catalog = engine.graphSchema();
    try { examples = engine.exampleGraphs(); } catch { examples = []; }
    void (async () => {
      try { assetLibrary = await listStoredGlb(); } catch (cause) { fail(String(cause)); }
      try {
        const saved = localStorage.getItem(PROJECT_STORAGE_KEY);
        if (saved) {
          const savedDoc = upgrade(JSON.parse(saved) as GraphDocument);
          await hydrateAssets(savedDoc);
          if (open(savedDoc, false)) return;
        }
      } catch (cause) { fail(String(cause)); }
      open(engine.defaultGraph(), false);
      if (welcome && examples.length) galleryOpen = true;
    })();
  });

  /** Every card's box in graph coordinates, measured where rendered. */
  function cardBoxes(document: GraphDocument): Box[] {
    return document.nodes.map((n) => {
      const flow = nodes.find((f) => f.id === n.id && !isFrame(f));
      return { x: n.ui.x, y: n.ui.y,
        width: flow?.measured?.width ?? CARD_WIDTH,
        height: flow?.measured?.height ?? cardHeight(getSpec(n.type)) };
    });
  }
  // A new node joins the patch where the work is: wired into the selected
  // node (or the Scene / Output) when a free input of its type exists,
  // placed beside what it connects to (or under the pointer), and never on
  // top of another card.
  function add(spec: NodeSpec, client?: { x: number; y: number },
    preset: Record<string, GraphParamValue> = {}, title = spec.title, cable: LooseCable | null = null) {
    if (!doc || !flowElement) return;
    const rect = flowElement.getBoundingClientRect();
    const point = client ?? { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
    const position = screenToFlowPosition(point);
    // Center the node under the pointer, rather than adding it offscreen
    // at an arbitrary graph coordinate. At the end of a loose cable, the
    // card's socket side meets the cable instead.
    position.x -= !cable ? CARD_WIDTH / 2 : cable.side === 'source' ? -12 : CARD_WIDTH + 12;
    position.y -= cardHeight(spec) / 2;
    const node: GraphRecord = {
      id: spec.type_id.replaceAll('.', '-') + '-' + crypto.randomUUID().slice(0, 8),
      type: spec.type_id, version: 1,
      params: { ...Object.fromEntries(spec.params.map((p) => [p.name, p.default])), ...preset },
      ui: position,
    };
    const next = clone(doc);
    const boxes = cardBoxes(next);
    next.nodes.push(node);
    const joined = cable ? joinCable(next, getSpec, node, cable) : null;
    const wire = joined ? { ...joined, anchor: null }
      : autoWire(next, getSpec, node, selected ? clone(selected) : null);
    if (!client && wire.anchor) {
      const box = boxes[doc.nodes.findIndex((n) => n.id === wire.anchor!.node.id)];
      if (box) node.ui = besidePosition(box, wire.anchor.side);
    }
    node.ui = freeSpot(node.ui, { width: CARD_WIDTH, height: cardHeight(spec) }, boxes);
    const removed = new Set(wire.remove.map(edgeId));
    next.edges = [...next.edges.filter((e) => !removed.has(edgeId(e))), ...wire.add];
    if (wire.add.some((e) => e.from.node === node.id)) giveClonerShape(next, node.id);
    if (open(next)) {
      selectedId = node.id;
      search = '';
      const target = wire.add.find((e) => e.from.node === node.id)?.to.node ??
        wire.add.find((e) => e.to.node === node.id)?.from.node;
      const partner = target && next.nodes.find((n) => n.id === target);
      notice = partner
        ? 'Added ' + title + ', connected to ' + nodeName(partner) + '.'
        : 'Added ' + title + ' — connect it to Output to make it live.';
      // A float cable on a node without a float socket drives a setting.
      if (joined?.drive && cable && client) {
        picker = { x: client.x, y: client.y, source: cable.node, port: cable.port, target: node.id, query: '' };
      }
      // Keep click-created nodes in view; native drop retains its location.
      if (!client) requestAnimationFrame(() => {
        void setCenter(node.ui.x + CARD_WIDTH / 2, node.ui.y + cardHeight(spec) / 2,
          { zoom: Math.max(0.6, getZoom()), duration: 200 });
      });
    }
  }

  function renameNode(label: string) {
    if (!doc || !selected) return;
    const trimmed = label.trim();
    if (!trimmed || trimmed.length > 80) {
      fail('Node name must be 1–80 characters.');
      return;
    }
    const next = clone(doc);
    const item = next.nodes.find((n) => n.id === selected.id);
    if (!item) return;
    const def = selectedSpec?.title ?? '';
    if (trimmed === (item.label || def)) return;
    item.label = trimmed === def ? undefined : trimmed;
    open(next);
  }

  function duplicate() {
    if (!doc || !selected) return;
    const next = clone(doc);
    const copy = clone(selected);
    copy.id = selected.type.replaceAll('.', '-') + '-' + crypto.randomUUID().slice(0, 8);
    copy.label = copy.label ? copy.label + ' copy' : undefined;
    copy.ui = { x: copy.ui.x + 38, y: copy.ui.y + 56 };
    next.nodes.push(copy);
    next.tracks = [...(next.tracks ?? []),
      ...(doc.tracks ?? []).filter((track) => track.node === selected.id)
        .map((track) => ({...clone(track), node: copy.id}))];
    if (open(next)) {
      selectedId = copy.id;
      notice = 'Duplicated node. Connect its sockets to use it.';
    }
  }
  function copySelected() {
    if (selected) {
      clipboard = clone(selected);
      notice = 'Node copied. Press ⌘V / Ctrl+V to paste.';
    }
  }
  function pasteSelected() {
    if (!doc || !clipboard) return;
    const next = clone(doc);
    const copy = clone(clipboard);
    copy.id = copy.type.replaceAll('.', '-') + '-' + crypto.randomUUID().slice(0, 8);
    copy.ui = { x: copy.ui.x + 76, y: copy.ui.y + 72 };
    next.nodes.push(copy);
    if (open(next)) {
      selectedId = copy.id;
      notice = 'Pasted a disconnected copy of the node.';
    }
  }
  // Slider ranges are fixed while a node stays selected, so dragging the
  // slider never moves its own end; they widen when a value is set past them.
  const softRanges = new Map<string, [number, number]>();
  function soft(param: NodeSpec['params'][number]): [number, number] {
    const value = Number(selected?.params[param.name] ?? param.default);
    const key = `${selectedId}:${param.name}`;
    let range = softRanges.get(key);
    if (!range || value < range[0] || value > range[1]) {
      range = softRange(param, value);
      softRanges.set(key, range);
    }
    return range;
  }
  /** How far along its slider a setting sits, 0-100, for the filled track. */
  function fill(param: NodeSpec['params'][number]): number {
    const [low, high] = soft(param);
    const value = Number(selected?.params[param.name] ?? param.default);
    return high > low ? Math.max(0, Math.min(100, (value - low) / (high - low) * 100)) : 0;
  }
  /** Drag a setting's name or number sideways to change it. */
  function scrubbing(param: NodeSpec['params'][number], step?: number): ScrubOptions {
    return {
      value: () => Number(selected?.params[param.name] ?? param.default),
      perPixel: () => step ?? perPixel(soft(param), param.integer),
      min: param.min, max: param.max, integer: param.integer,
      onbegin: beginParamEdit,
      onchange: (value) => paramValue(param.name, value),
      onend: finishParamEdit,
    };
  }
  function resetParam(name: string) {
    if (!selectedSpec) return;
    const p = selectedSpec.params.find((candidate) => candidate.name === name);
    if (p) paramValue(name, clone(p.default));
  }
  // Frames the whole patch, but never so far out that card text can't be read.
  function frameGraph() {
    fitted = true;
    requestAnimationFrame(() => void fitView({ padding: 0.08, minZoom: 0.5, maxZoom: 1, duration: 200 }));
  }
  // Resizing the graph pane re-fits a framed graph; once the person has
  // panned or zoomed, it keeps what was in the middle in the middle.
  let fitted = true;
  let flowSize: { width: number; height: number } | null = null;
  $effect(() => {
    if (!flowElement) return;
    const element = flowElement;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const observer = new ResizeObserver(() => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        const size = { width: element.clientWidth, height: element.clientHeight };
        const before = flowSize;
        flowSize = size;
        if (!before || !size.width || !size.height ||
          (before.width === size.width && before.height === size.height)) return;
        // Same framing as the first load, so the whole graph stays in view.
        if (fitted) { void fitView({ padding: 0.08, maxZoom: 1 }); return; }
        const view = getViewport();
        void setViewport({ ...view, x: view.x + (size.width - before.width) / 2, y: view.y + (size.height - before.height) / 2 });
      }, 120);
    });
    observer.observe(element);
    return () => { observer.disconnect(); clearTimeout(timer); };
  });

  // Right-click menus on cards, cables, the canvas and (from the host) the viewport.
  let menu = $state<{ x: number; y: number; label: string; items: MenuItem[] } | null>(null);
  let shortcutsOpen = $state(false);
  const mod = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl+';
  function nodeMenu({ event, node }: { event: MouseEvent; node: FlowNode<GraphCardData> }) {
    event.preventDefault();
    if (isFrame(node)) {
      const id = node.id.slice(FRAME_PREFIX.length);
      selectedFrame = id; selectedId = null;
      menu = { x: event.clientX, y: event.clientY, label: 'Group', items: [
        { label: 'Delete group', danger: true, run: () => deleteFrame(id) },
      ] };
      return;
    }
    selectedId = node.id; selectedFrame = null;
    const id = node.id;
    menu = { x: event.clientX, y: event.clientY, label: nodeName(selected!) + ' actions', items: [
      { label: 'Frame in viewport', shortcut: 'F', disabled: !selectedActive, run: () => engine.frameNode(id) },
      { label: 'Duplicate', shortcut: mod + 'D', run: duplicate },
      { label: 'Copy', shortcut: mod + 'C', run: copySelected },
      { label: 'Group', shortcut: mod + 'G', run: frameSelection },
      { label: selected?.bypass ? 'Turn on' : 'Bypass', shortcut: 'B', disabled: !canBypass(selected), run: () => toggleBypass([id]) },
      'separator',
      { label: 'Delete', shortcut: '⌫', danger: true, run: remove },
    ] };
  }
  function paneMenu({ event }: { event: MouseEvent }) {
    event.preventDefault();
    const at = { x: event.clientX, y: event.clientY };
    menu = { x: at.x, y: at.y, label: 'Graph actions', items: [
      { label: 'Add node here', shortcut: 'Tab', run: () => showCommand(false, null, at) },
      { label: 'Paste', shortcut: mod + 'V', disabled: !clipboard, run: pasteSelected },
      'separator',
      { label: 'Arrange', run: arrangeGraph },
      { label: 'Fit graph', run: frameGraph },
      'separator',
      { label: 'Keyboard shortcuts', shortcut: '?', run: () => (shortcutsOpen = true) },
    ] };
  }
  function cableMenu({ event, edge }: { event: MouseEvent; edge: FlowEdge }) {
    event.preventDefault();
    menu = { x: event.clientX, y: event.clientY, label: 'Cable actions', items: [
      { label: 'Remove cable', danger: true, run: () => removeCable(edge.id) },
    ] };
  }
  function selectionMenu({ event }: { event: MouseEvent }) {
    event.preventDefault();
    menu = { x: event.clientX, y: event.clientY, label: 'Selection actions', items: [
      { label: 'Group', shortcut: mod + 'G', run: frameSelection },
      { label: 'Bypass', shortcut: 'B', run: () => toggleBypass(pickedCards()) },
    ] };
  }
  // The viewport (owned by the host) asks for a menu or the shortcut sheet.
  $effect(() => {
    const show = (event: Event) => {
      const detail = (event as CustomEvent<{ x: number; y: number; items: MenuItem[] }>).detail;
      menu = { ...detail, label: 'Viewport actions', items: [...detail.items, 'separator',
        { label: 'Keyboard shortcuts', shortcut: '?', run: () => (shortcutsOpen = true) }] };
    };
    window.addEventListener('grafix:viewport-menu', show);
    return () => window.removeEventListener('grafix:viewport-menu', show);
  });
  // Lays cards out backwards from where cables end (the Output): each node's
  // column is its longest cable path to the end, so a node sits just left of
  // what it feeds. Columns stack by real card height (declared inputs plus
  // driven settings, see GraphNode) and follow the order of what they feed,
  // so cables cross as little as possible.
  function arrange(project: GraphDocument) {
    const members = frameMembers(project);
    const depth = new Map(project.nodes.map((n) => [n.id, 0]));
    for (let step = 0; step < project.nodes.length; step++) {
      let changed = false;
      for (const e of project.edges) {
        const d = Math.min(project.nodes.length - 1, (depth.get(e.to.node) ?? 0) + 1);
        if (d > (depth.get(e.from.node) ?? 0)) {
          depth.set(e.from.node, d);
          changed = true;
        }
      }
      if (!changed) break;
    }
    const columns = new Map<number, GraphRecord[]>();
    for (const node of project.nodes) {
      const column = depth.get(node.id) ?? 0;
      columns.set(column, [...(columns.get(column) ?? []), node]);
    }
    const last = Math.max(0, ...columns.keys());
    const middle = new Map<string, number>();
    for (const column of [...columns.keys()].sort((a, b) => a - b)) {
      const nodes = columns.get(column)!;
      const order = new Map(nodes.map((node, index) => {
        const targets = project.edges.filter((e) => e.from.node === node.id && middle.has(e.to.node))
          .map((e) => middle.get(e.to.node)!);
        return [node.id, targets.length ? targets.reduce((a, b) => a + b, 0) / targets.length : 1e9 + index];
      }));
      nodes.sort((a, b) => order.get(a.id)! - order.get(b.id)!);
      let top = 0;
      for (const node of nodes) {
        const spec = getSpec(node.type);
        const inputs = (spec?.inputs.length ?? 0) + drivenParams(project, node, spec).length;
        const height = node.ui.collapsed ? 36 : 36 + Math.max(inputs, spec?.outputs.length ?? 0, 1) * 24 + 12 + previewExtra(node.type, spec);
        node.ui = { ...node.ui, x: (last - column) * 230, y: top };
        middle.set(node.id, top + height / 2);
        top += height + 24;
      }
    }
    // Each frame wraps the cards it held before, wherever they went.
    for (const item of project.frames ?? []) {
      const cards = project.nodes.filter((node) => members.get(item.id)?.has(node.id));
      if (cards.length) Object.assign(item, frameAround(project, cards));
    }
  }
  /** Card size in graph units, as drawn. */
  function cardBox(project: GraphDocument, node: GraphRecord) {
    const flow = nodes.find((n) => n.id === node.id && !isFrame(n));
    const spec = getSpec(node.type);
    const inputs = (spec?.inputs.length ?? 0) + drivenParams(project, node, spec).length;
    const height = node.ui.collapsed ? 36 : 36 + Math.max(inputs, spec?.outputs.length ?? 0, 1) * 24 + 12 + previewExtra(node.type, spec);
    return { width: flow?.measured?.width ?? CARD_WIDTH, height: node.ui.collapsed ? 36 : flow?.measured?.height ?? height };
  }
  /** The cards whose centre lies on each frame. */
  function frameMembers(project: GraphDocument): Map<string, Set<string>> {
    const out = new Map<string, Set<string>>();
    for (const item of project.frames ?? []) {
      const inside = new Set<string>();
      for (const node of project.nodes) {
        const box = cardBox(project, node);
        const cx = node.ui.x + box.width / 2, cy = node.ui.y + box.height / 2;
        if (cx >= item.x && cx <= item.x + item.width && cy >= item.y && cy <= item.y + item.height) inside.add(node.id);
      }
      out.set(item.id, inside);
    }
    return out;
  }
  const FRAME_PAD = 24;
  const FRAME_TITLE = 32;
  function frameAround(project: GraphDocument, cards: GraphRecord[]) {
    let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
    for (const node of cards) {
      const box = cardBox(project, node);
      left = Math.min(left, node.ui.x); top = Math.min(top, node.ui.y);
      right = Math.max(right, node.ui.x + box.width); bottom = Math.max(bottom, node.ui.y + box.height);
    }
    return {
      x: Math.round(left - FRAME_PAD), y: Math.round(top - FRAME_PAD - FRAME_TITLE),
      width: Math.round(right - left + FRAME_PAD * 2), height: Math.round(bottom - top + FRAME_PAD * 2 + FRAME_TITLE),
    };
  }
  /** Wraps the selected cards (or the one being edited) in a titled frame. */
  function frameSelection() {
    if (!doc) return;
    const picked = new Set(nodes.filter((n) => n.selected && !isFrame(n)).map((n) => n.id));
    if (!picked.size && selectedId) picked.add(selectedId);
    const cards = doc.nodes.filter((node) => picked.has(node.id));
    if (!cards.length) return;
    const next = clone(doc);
    const taken = new Set((next.frames ?? []).map((item) => item.id));
    let n = taken.size + 1;
    while (taken.has('frame-' + n)) n++;
    // Named for what it holds when that is one kind of node.
    const kinds = [...new Set(cards.map((node) => getSpec(node.type)?.category ?? ''))];
    const label = kinds.length === 1 && kinds[0] ? kinds[0] : 'Group';
    next.frames = [...(next.frames ?? []), { id: 'frame-' + n, label, color: 'grey', ...frameAround(next, cards) }];
    selectedFrame = 'frame-' + n;
    selectedId = null;
    if (open(next)) notice = 'Grouped ' + cards.length + (cards.length === 1 ? ' node' : ' nodes');
  }
  function updateFrame(id: string, patch: Partial<GraphFrame>) {
    if (!doc) return;
    const next = clone(doc);
    const item = next.frames?.find((candidate) => candidate.id === id);
    if (!item) return;
    Object.assign(item, patch);
    open(next);
  }
  function deleteFrame(id: string) {
    if (!doc) return;
    const next = clone(doc);
    next.frames = (next.frames ?? []).filter((item) => item.id !== id);
    if (!next.frames.length) delete next.frames;
    if (selectedFrame === id) selectedFrame = null;
    if (open(next)) notice = 'Removed group; its nodes stay';
  }
  /** The Output is where the picture leaves the graph: it cannot be skipped. */
  const canBypass = (node: GraphRecord | null) => !!node && node.type !== 'render.output';
  /** Cards selected on the canvas, or the one in the inspector. */
  function pickedCards(): string[] {
    const picked = nodes.filter((n) => n.selected && !isFrame(n)).map((n) => n.id);
    return picked.length ? picked : selectedId ? [selectedId] : [];
  }
  /** Bypasses the nodes, or turns them all back on when every one is already off. */
  function toggleBypass(ids: string[]) {
    if (!doc) return;
    const next = clone(doc);
    const targets = next.nodes.filter((node) => ids.includes(node.id) && canBypass(node));
    if (!targets.length) return;
    const off = !targets.every((node) => node.bypass);
    for (const node of targets) {
      if (off) node.bypass = true; else delete node.bypass;
    }
    const name = targets.length === 1 ? nodeName(targets[0]) : targets.length + ' nodes';
    if (open(next)) notice = off ? name + ' bypassed' : name + ' on';
  }
  function toggleCollapsed(id: string) {
    if (!doc) return;
    const next = clone(doc);
    const node = next.nodes.find((candidate) => candidate.id === id);
    if (!node) return;
    if (node.ui.collapsed) delete node.ui.collapsed; else node.ui.collapsed = true;
    open(next);
  }
  // Dragging a frame carries the cards (and smaller frames) on it.
  let carried: { id: string; start: { x: number; y: number }; items: Map<string, { x: number; y: number }> } | null = null;
  function nodeDragStart({ targetNode }: { targetNode: FlowNode | null }) {
    carried = null;
    if (!targetNode || !isFrame(targetNode)) return;
    const width = targetNode.width ?? targetNode.measured?.width ?? 0;
    const height = targetNode.height ?? targetNode.measured?.height ?? 0;
    const { x, y } = targetNode.position;
    const items = new Map<string, { x: number; y: number }>();
    for (const node of nodes) {
      if (node.id === targetNode.id || node.selected) continue;
      const w = node.width ?? node.measured?.width ?? CARD_WIDTH;
      const h = node.height ?? node.measured?.height ?? 36;
      const inside = isFrame(node)
        ? node.position.x >= x && node.position.y >= y && node.position.x + w <= x + width && node.position.y + h <= y + height
        : node.position.x + w / 2 >= x && node.position.x + w / 2 <= x + width && node.position.y + h / 2 >= y && node.position.y + h / 2 <= y + height;
      if (inside) items.set(node.id, { ...node.position });
    }
    carried = { id: targetNode.id, start: { x, y }, items };
  }
  function nodeDrag({ targetNode }: { targetNode: FlowNode | null }) {
    const carry = carried;
    if (!carry || !targetNode || targetNode.id !== carry.id || !carry.items.size) return;
    const dx = targetNode.position.x - carry.start.x;
    const dy = targetNode.position.y - carry.start.y;
    nodes = nodes.map((node) => {
      const from = carry.items.get(node.id);
      return from ? { ...node, position: { x: from.x + dx, y: from.y + dy } } : node;
    });
  }
  function nodeDragStop() {
    carried = null;
    syncPositions();
  }
  function arrangeGraph() {
    if (!doc) return;
    const next = clone(doc);
    arrange(next);
    if (open(next)) {
      notice = 'Arranged.';
      frameGraph();
    }
  }
  /** Opens quick add; from the keyboard it adds under the graph pointer. */
  function showCommand(fromKeyboard = false, cable: LooseCable | null = null,
    at?: { x: number; y: number }) {
    if (!doc) return;
    commandSearch = '';
    commandIndex = 0;
    commandCable = cable;
    commandAt = at ?? (fromKeyboard && graphPointer ? graphPointer : undefined);
    commandOpen = true;
    requestAnimationFrame(() => commandInput?.focus());
  }
  function closeCommand() {
    commandOpen = false;
    commandCable = null;
  }
  function addFromCommand(entry: Entry) {
    const cable = commandCable;
    closeCommand();
    add(entry.spec, commandAt, entry.preset, entry.title, cable);
  }
  function commandKeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (!commandResults.length) return;
      const step = event.key === 'ArrowDown' ? 1 : -1;
      commandIndex = (commandIndex + step + commandResults.length) % commandResults.length;
      requestAnimationFrame(() => document.querySelector('.command-options .active')
        ?.scrollIntoView({ block: 'nearest' }));
    } else if (event.key === 'Enter' && commandResults.length) {
      event.preventDefault();
      addFromCommand(commandResults[Math.min(commandIndex, commandResults.length - 1)]);
    }
  }
  function trackGraphPointer(event: PointerEvent) {
    graphPointer = { x: event.clientX, y: event.clientY };
  }
  function dragPane(event: PointerEvent, which: 'palette' | 'inspector') {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    paneDrag = which;
    event.preventDefault();
  }
  function movePane(event: PointerEvent) {
    if (!paneDrag || !bodyElement) return;
    const rect = bodyElement.getBoundingClientRect();
    if (paneDrag === 'palette') {
      paletteWidth = Math.max(110, Math.min(330, event.clientX - rect.left));
    } else {
      inspectorWidth = Math.max(210, Math.min(510, rect.right - event.clientX));
    }
  }
  function endPane() { paneDrag = null; }

  function dragStart(event: DragEvent, entry: Entry) {
    if (!event.dataTransfer) return;
    event.dataTransfer.setData('application/grafix-node', entry.key);
    event.dataTransfer.effectAllowed = 'copy';
  }
  function dragOver(event: DragEvent) {
    if (event.dataTransfer?.types.includes('application/grafix-node')) {
      event.preventDefault();
      event.dataTransfer.dropEffect = 'copy';
    }
  }
  function drop(event: DragEvent) {
    const typeId = event.dataTransfer?.getData('application/grafix-node');
    if (!typeId) return;
    event.preventDefault();
    const [type, variant] = typeId.split(':');
    const spec = catalog.find((entry) => entry.type_id === type);
    if (spec) {
      add(spec, { x: event.clientX, y: event.clientY },
        variant && spec.variant ? { [spec.variant]: variant } : {},
        variant ? variantName(spec, variant) : spec.title);
    }
  }

  // A palette node starts as a reusable scratch node. One obvious action
  // makes it live: its first output into the Scene or Output input of the
  // same type.
  const quickLink = $derived.by(() => {
    if (!selected || !selectedSpec) return undefined;
    for (const target of ['scene.compose', 'render.output']) {
      const targetSpec = getSpec(target);
      if (!targetSpec || selected.type === target) continue;
      for (const output of selectedSpec.outputs) {
        // The Scene's texture input shows the compute field only.
        if (output.data_type === 'texture2_d' && selected.type !== 'field.compute2d') continue;
        const input = targetSpec.inputs.find((p) => p.data_type === output.data_type);
        if (input) {
          return { target, input: input.name, output: output.name,
            label: 'Connect to ' + targetSpec.title };
        }
      }
    }
    return undefined;
  });
  const quickLinkActive = $derived.by(() => {
    if (!doc || !selected || !quickLink) return false;
    const destinations = new Set(doc.nodes.filter((node) => node.type === quickLink.target)
      .map((node) => node.id));
    return doc.edges.some((edge) => edge.from.node === selected.id &&
      edge.from.port === quickLink.output && edge.to.port === quickLink.input &&
      destinations.has(edge.to.node));
  });

  /** A cloner with nothing to copy would draw nothing: give it a shape. */
  function giveClonerShape(project: GraphDocument, id: string) {
    const cloner = project.nodes.find((node) => node.id === id);
    const geometry = project.nodes.find((node) => node.type.startsWith('geometry.'));
    if (cloner?.type.startsWith('clone.') && geometry &&
      !project.edges.some((edge) => edge.to.node === id && edge.to.port === 'source')) {
      project.edges.push({
        from: { node: geometry.id, port: 'geometry' },
        to: { node: id, port: 'source' },
      });
    }
  }
  function connectToOutput() {
    if (!doc || !selected || !quickLink) return;
    const destination = doc.nodes.find((node) => node.type === quickLink.target);
    if (!destination) {
      fail('Add a ' + quickLink.target + ' node first.');
      return;
    }
    const next = clone(doc);
    const multi = inputPort(getSpec(destination.type), quickLink.input)?.multiple;
    if (!multi) {
      next.edges = next.edges.filter((edge) =>
        !(edge.to.node === destination.id && edge.to.port === quickLink.input));
    }
    next.edges.push({
      from: { node: selected.id, port: quickLink.output },
      to: { node: destination.id, port: quickLink.input },
    });
    giveClonerShape(next, selected.id);
    if (open(next)) notice = nodeName(selected) + ' is connected to the ' + getSpec(quickLink.target)?.title + '.';
  }

  // MIDI learn: the next control change received sets the selected node.
  let learning = $state<string | null>(null);
  let learnedFrom: typeof lastMidi = null;
  function learnMidi() {
    if (!selected) return;
    learning = selected.id;
    learnedFrom = lastMidi;
  }
  $effect(() => {
    const message = lastMidi;
    if (!learning || !message || message === learnedFrom) return;
    const id = learning;
    learning = null;
    untrack(() => {
      if (!doc) return;
      const next = clone(doc);
      const node = next.nodes.find((n) => n.id === id);
      if (!node) return;
      node.params.channel = message.channel;
      node.params.controller = message.controller;
      if (open(next)) notice = 'MIDI ' + message.channel + ' / CC ' + message.controller;
    });
  });

  async function importMedia(event: Event, kind: 'image' | 'video') {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    try {
      paramValue('asset_ref', await storeMedia(file, kind));
      notice = file.name;
    } catch (cause) { fail(String(cause instanceof Error ? cause.message : cause)); }
  }
  function formatValue(value: number): string {
    return Math.abs(value) >= 1000 ? value.toFixed(0) : Math.abs(value) >= 10 ? value.toFixed(1) : value.toFixed(3);
  }

  let effectorTarget = $state('');
  function attachEffector() {
    if (!doc || !selected || !selected.type.startsWith('effector.')) return;
    const target = doc.nodes.find((node) => node.id === effectorTarget &&
      node.type.startsWith('clone.'));
    if (!target) return;
    if (doc.edges.some((edge) => edge.from.node === selected.id && edge.to.node === target.id)) return;
    const next = clone(doc);
    next.edges.push({
      from: {node: selected.id, port: 'effector'},
      to: {node: target.id, port: 'effector'},
    });
    if (open(next)) notice = nodeName(selected) + ' acts on ' + nodeName(target);
  }

  let materialTarget = $state('');
  function attachMaterial() {
    if (!doc || !selected || selected.type !== 'material.pbr') return;
    const cube = doc.nodes.find((node) => node.id === materialTarget &&
      node.type.startsWith('geometry.'));
    if (!cube) return;
    const next = clone(doc);
    next.edges = next.edges.filter((edge) =>
      !(edge.to.node === cube.id && edge.to.port === 'material'));
    next.edges.push({
      from: { node: selected.id, port: 'material' },
      to: { node: cube.id, port: 'material' },
    });
    if (open(next)) notice = 'Material applied to ' + nodeName(cube);
  }

  // The viewport orbits its own camera; this writes that view into the
  // Orbit Camera node, so the shot survives a reload, Play and export.
  function useCurrentView() {
    const view = telemetry?.editor_view;
    if (!doc || !selected || !selectedSpec || selected.type !== 'camera.orbit' || !view) return;
    const next = clone(doc);
    const node = next.nodes.find((entry) => entry.id === selected.id);
    if (!node) return;
    const values: Record<string, number> = {
      target_x: view.target[0], target_y: view.target[1], target_z: view.target[2],
      distance: view.distance, yaw: view.yaw, pitch: view.pitch,
    };
    for (const [name, value] of Object.entries(values)) {
      const param = selectedSpec.params.find((p) => p.name === name);
      if (!param || drivers.has(name)) continue;
      node.params[name] = Math.round(Math.max(param.min ?? -Infinity, Math.min(param.max ?? Infinity, value)) * 1000) / 1000;
    }
    if (open(next)) notice = 'Camera set to the current view.';
  }

  function resetTransform() {
    if (!doc || !selected || !selectedSpec) return;
    const next = clone(doc);
    const node = next.nodes.find((entry) => entry.id === selected.id);
    if (!node) return;
    for (const param of selectedSpec.params) {
      if (/^(position|rotation|scale)_[xyz]$/.test(param.name)) {
        node.params[param.name] = Number(param.default);
      }
    }
    open(next);
  }

  function remove() {
    if (!doc || !selectedId) return;
    const next = clone(doc);
    next.nodes = next.nodes.filter((n) => n.id !== selectedId);
    next.edges = next.edges.filter((e) => e.from.node !== selectedId && e.to.node !== selectedId);
    next.tracks = (next.tracks ?? []).filter((track) => track.node !== selectedId);
    open(next);
  }
  function onDeleted(deleted: { nodes: FlowNode<GraphCardData>[]; edges: FlowEdge[] }) {
    if (!doc) return;
    const removedNodes = new Set(deleted.nodes.filter((n) => !isFrame(n)).map((n) => n.id));
    const removedFrames = new Set(deleted.nodes.filter(isFrame).map((n) => n.id.slice(FRAME_PREFIX.length)));
    const removedEdges = new Set(deleted.edges.map((e) => e.id));
    const next = clone(doc);
    if (removedFrames.size) {
      next.frames = (next.frames ?? []).filter((item) => !removedFrames.has(item.id));
      if (!next.frames.length) delete next.frames;
      if (selectedFrame && removedFrames.has(selectedFrame)) selectedFrame = null;
    }
    next.nodes = next.nodes.filter((n) => !removedNodes.has(n.id));
    next.tracks = (next.tracks ?? []).filter((track) => !removedNodes.has(track.node));
    next.edges = next.edges.filter((e) => !removedNodes.has(e.from.node) &&
      !removedNodes.has(e.to.node) && !removedEdges.has(edgeId(e)));
    open(next);
  }
  function connectionProblem(c: Connection | FlowEdge): string | null {
    if (!doc || !c.sourceHandle || !c.targetHandle) return 'Both sockets must be present';
    const from = doc.nodes.find((n) => n.id === c.source);
    const to = doc.nodes.find((n) => n.id === c.target);
    if (!from || !to) return 'Node missing';
    const out = getSpec(from.type)?.outputs.find((p) => p.name === c.sourceHandle);
    const input = inputPort(getSpec(to.type), c.targetHandle);
    if (!out || !input) return 'Unknown socket';
    if (out.data_type !== input.data_type) {
      return 'Incompatible sockets: ' + out.data_type + ' → ' + input.data_type;
    }
    if (c.source === c.target) return 'An object cannot connect to itself';
    if (doc.edges.some((e) => e.from.node === c.source &&
      e.from.port === c.sourceHandle && e.to.node === c.target &&
      e.to.port === c.targetHandle)) return 'Already connected';
    // Reject cycles at the pointer, before attempting the Rust transaction.
    const visited = new Set<string>();
    const stack = [c.target];
    while (stack.length) {
      const id = stack.pop()!;
      if (id === c.source) return 'Connection creates a cycle';
      if (visited.has(id)) continue;
      visited.add(id);
      for (const edge of doc.edges) if (edge.from.node === id) stack.push(edge.to.node);
    }
    return null;
  }
  function validConnection(c: Connection | FlowEdge): boolean {
    return connectionProblem(c) === null;
  }
  const connectStart: OnConnectStart = (_event, { nodeId, handleId, handleType }) => {
    const node = doc?.nodes.find((n) => n.id === nodeId);
    const spec = node && getSpec(node.type);
    const port = handleType === 'source'
      ? spec?.outputs.find((p) => p.name === handleId)
      : spec?.inputs.find((p) => p.name === handleId);
    cableDrag.current = node && port && handleType
      ? { node: node.id, side: handleType, type: port.data_type } : null;
  };
  // A drop on a socket that refuses the cable says why, at the pointer.
  let dropTipTimer: ReturnType<typeof setTimeout> | undefined;
  function explainRefusal(event: MouseEvent | TouchEvent, state: Parameters<OnConnectEnd>[1]) {
    if (state.isValid !== false || !state.fromHandle || !state.toHandle) return;
    const fromOutput = state.fromHandle.type === 'source';
    const [out, input] = fromOutput ? [state.fromHandle, state.toHandle] : [state.toHandle, state.fromHandle];
    const problem = out.type === input.type
      ? (out.type === 'source' ? 'Outputs connect to inputs' : 'Inputs connect to outputs')
      : connectionProblem({ source: out.nodeId, sourceHandle: out.id ?? null,
        target: input.nodeId, targetHandle: input.id ?? null });
    if (!problem) return;
    const point = 'changedTouches' in event ? event.changedTouches[0] : event;
    dropTip = { x: point.clientX, y: point.clientY, text: problem };
    clearTimeout(dropTipTimer);
    dropTipTimer = setTimeout(() => (dropTip = null), 2500);
  }
  function removeCable(id: string) {
    if (!doc) return;
    const next = clone(doc);
    next.edges = next.edges.filter((e) => edgeId(e) !== id);
    if (next.edges.length !== doc.edges.length) open(next);
  }
  // A cable's input end dragged off its socket: dropped on another input it
  // moves there, dropped on empty canvas it disconnects. Neither opens quick
  // add the way a new cable let go on empty canvas does.
  let reconnecting = false;
  function reconnect(old: FlowEdge, c: Connection) {
    if (!doc) return;
    if (old.source === c.source && old.sourceHandle === c.sourceHandle &&
      old.target === c.target && old.targetHandle === c.targetHandle) { syncFlow(doc); return; }
    const problem = connectionProblem(c);
    if (problem) { fail(problem); syncFlow(doc); return; }
    const base = clone(doc);
    base.edges = base.edges.filter((e) => edgeId(e) !== old.id);
    if (!connect(c, base)) syncFlow(doc);
  }
  const reconnectEnd: OnReconnectEnd = (event, edge, _type, state) => {
    reconnecting = false;
    if (!doc || state.isValid || state.toHandle) return;
    const point = 'changedTouches' in event ? event.changedTouches[0] : event;
    const over = document.elementFromPoint(point.clientX, point.clientY);
    if (over?.closest('.svelte-flow__node, .svelte-flow__minimap, .svelte-flow__controls')) syncFlow(doc);
    else removeCable(edge.id);
  };
  function connect(c: Connection, base?: GraphDocument): boolean {
    if (!doc || !c.sourceHandle || !c.targetHandle) return false;
    if (!base) {
      const problem = connectionProblem(c);
      if (problem) { fail(problem); return false; }
    }
    const next = base ?? clone(doc);
    const target = doc.nodes.find((n) => n.id === c.target);
    const multi = target && inputPort(getSpec(target.type), c.targetHandle)?.multiple;
    if (!multi) {
      next.edges = next.edges.filter((e) => !(e.to.node === c.target && e.to.port === c.targetHandle));
    }
    if (next.edges.some((e) => e.from.node === c.source && e.from.port === c.sourceHandle &&
      e.to.node === c.target && e.to.port === c.targetHandle)) return false;
    next.edges.push({
      from: { node: c.source, port: c.sourceHandle },
      to: { node: c.target, port: c.targetHandle },
    });
    return open(next); // Rust rejects invalid cycles without replacing the working document.
  }
  function syncPositions() {
    if (!doc) return;
    const next = clone(doc);
    let moved = false;
    for (const record of next.nodes) {
      const node = nodes.find((n) => n.id === record.id && !isFrame(n));
      if (node && (record.ui.x !== node.position.x || record.ui.y !== node.position.y)) {
        record.ui = { ...record.ui, x: node.position.x, y: node.position.y }; moved = true;
      }
    }
    for (const item of next.frames ?? []) {
      const node = nodes.find((n) => n.id === FRAME_PREFIX + item.id && isFrame(n));
      if (!node) continue;
      const box = {
        x: Math.round(node.position.x), y: Math.round(node.position.y),
        width: Math.round(node.width ?? node.measured?.width ?? item.width),
        height: Math.round(node.height ?? node.measured?.height ?? item.height),
      };
      if (box.x !== item.x || box.y !== item.y || box.width !== item.width || box.height !== item.height) {
        Object.assign(item, box); moved = true;
      }
    }
    if (moved) {
      history = [...history.slice(-49), clone(doc)];
      future = [];
      doc = next; persist();
      onGraphChange?.(clone(next));
    }
  }
  function keyframable(name: string): boolean {
    if (!selectedSpec) return false;
    return selectedSpec.params.some((p) => p.name === name && p.kind === 'number') &&
      !drivers.has(name);
  }
  /** Connect a modifier's output to a number parameter, replacing any driver. */
  function drive(source: string, port: string, target: string, param: string) {
    if (!doc) return;
    const next = clone(doc);
    next.edges = next.edges.filter((e) => !(e.to.node === target && e.to.port === param));
    next.edges.push({ from: { node: source, port }, to: { node: target, port: param } });
    picker = null;
    const from = doc.nodes.find((n) => n.id === source);
    if (open(next) && from) notice = humanize(param) + ' follows ' + nodeName(from);
  }
  function unlink(param: string) {
    if (!doc || !selected) return;
    const next = clone(doc);
    next.edges = next.edges.filter((e) => !(e.to.node === selected.id && e.to.port === param));
    open(next);
  }
  // Dropping a modifier's cable anywhere on a card offers that node's
  // number parameters, so modulating needs no socket per parameter.
  // A cable let go over empty canvas opens quick add, offering only nodes
  // with a socket it fits; the chosen node lands there, already connected.
  const connectEnd: OnConnectEnd = (event, state) => {
    const drag = cableDrag.current;
    cableDrag.current = null;
    explainRefusal(event, state);
    if (reconnecting) return;
    if (!doc || state.isValid || !state.fromNode || !state.fromHandle?.id) return;
    const point = 'changedTouches' in event ? event.changedTouches[0] : event;
    const card = document.elementFromPoint(point.clientX, point.clientY)
      ?.closest('.svelte-flow__node');
    if (!card && !state.toHandle && drag) {
      showCommand(false, { node: drag.node, port: state.fromHandle.id, side: drag.side, type: drag.type },
        { x: point.clientX, y: point.clientY });
      return;
    }
    const from = doc.nodes.find((n) => n.id === state.fromNode!.id);
    const out = from && getSpec(from.type)?.outputs.find((p) => p.name === state.fromHandle!.id);
    if (!from || out?.data_type !== 'float') return;
    const target = card?.getAttribute('data-id');
    if (!target || target === from.id) return;
    picker = { x: point.clientX, y: point.clientY, source: from.id, port: out.name, target, query: '' };
  };
  const pickerOptions = $derived.by(() => {
    if (!doc || !picker) return [];
    const target = doc.nodes.find((n) => n.id === picker!.target);
    const spec = target && getSpec(target.type);
    if (!spec) return [];
    const query = picker.query.trim().toLowerCase();
    return spec.params.filter((p) => p.kind === 'number' && applies(p, target, spec) &&
      (!query || (p.name + ' ' + (p.group ?? '')).toLowerCase().includes(query)));
  });
  function keyframe(name: string) {
    if (!doc || !selected || !selectedSpec || !keyframable(name)) return;
    const descriptor = selectedSpec.params.find((param) => param.name === name);
    if (!descriptor) return;
    const time = Math.round(Math.min(120, Math.max(0,
      telemetry?.playback?.seconds ?? 0)) * 100) / 100;
    const value = Number(selected.params[name] ?? descriptor.default);
    const next = clone(doc);
    next.tracks ??= [];
    let track: AnimationTrack | undefined = next.tracks.find((item) =>
      item.node === selected.id && item.parameter === name);
    if (!track) {
      track = { node: selected.id, parameter: name, interpolation: 'linear', keys: [] };
      next.tracks.push(track);
    }
    track.keys = track.keys.filter((key) => Math.abs(key.time - time) >= 0.005);
    track.keys.push({ time, value });
    track.keys.sort((a, b) => a.time - b.time);
    if (open(next)) {
      notice = 'Keyframed ' + name + ' at ' + time.toFixed(2) + 's';
      // Setting a key holds the playhead there, so the next edit lands on
      // the same moment instead of wherever playback has moved on to.
      if (telemetry?.playback?.playing) seek(time);
    }
  }
  function deleteTrack(name: string) {
    if (!doc || !selected) return;
    const next = clone(doc);
    next.tracks = (next.tracks ?? []).filter((track) =>
      !(track.node === selected.id && track.parameter === name));
    if (open(next)) notice = 'Removed animation track ' + name;
  }
  function removeKeyframe(name: string, time: number) {
    if (!doc || !selected) return;
    const next = clone(doc);
    const track = (next.tracks ?? []).find((item) =>
      item.node === selected.id && item.parameter === name);
    if (!track) return;
    track.keys = track.keys.filter((key) => key.time !== time);
    next.tracks = (next.tracks ?? []).filter((item) => item.keys.length > 0);
    open(next);
  }
  function changeInterpolation(name: string, interpolation: AnimationTrack['interpolation']) {
    if (!doc || !selected) return;
    const next = clone(doc);
    const track = (next.tracks ?? []).find((item) =>
      item.node === selected.id && item.parameter === name);
    if (!track) return;
    track.interpolation = interpolation;
    open(next);
  }
  function paramValue(name: string, value: GraphParamValue) {
    if (!doc || !selected) return;
    const next = clone(doc);
    const target = next.nodes.find((n) => n.id === selected.id);
    if (!target) return;
    target.params[name] = value;
    try {
      if (typeof value === 'number') {
        engine.setNodeParam(target.id, name, value);
        doc = next; persist(); error = null;
        onGraphChange?.(clone(next));
      } else {
        // A colour drag produces many native input events. Commit the latest
        // validated graph without adding one undo item per intermediate swatch.
        open(next, gesture === null);
      }
    } catch (cause) { fail(String(cause)); }
  }
  /** Sets every setting a preset lists, in one undo step; driven settings keep their driver. */
  function applyPreset(preset: Preset) {
    if (!doc || !selected || !selectedSpec) return;
    const next = clone(doc);
    const target = next.nodes.find((n) => n.id === selected.id);
    if (!target) return;
    for (const [name, value] of Object.entries(preset.values)) {
      if (!selectedSpec.params.some((p) => p.name === name) || drivers.has(name)) continue;
      target.params[name] = clone(value);
    }
    open(next);
  }
  function colorChannels(value: GraphParamValue): number[] {
    return Array.isArray(value) && value.length === 3 ? value.map(Number) : [0, 0, 0];
  }
  function beginParamEdit() { if (!gesture && doc) gesture = clone(doc); }
  function finishParamEdit() {
    if (gesture && doc && JSON.stringify(gesture) !== JSON.stringify(doc)) {
      history = [...history.slice(-49), gesture]; future = [];
    }
    gesture = null;
  }
  function undo() {
    if (!doc || !history.length) return;
    const previous = history.at(-1)!;
    const current = clone(doc);
    if (open(previous, false)) {
      history = history.slice(0, -1); future = [...future, current];
    }
  }
  function redo() {
    if (!doc || !future.length) return;
    const following = future.at(-1)!;
    const current = clone(doc);
    if (open(following, false)) {
      future = future.slice(0, -1); history = [...history, current];
    }
  }
  function download() {
    if (!doc) return;
    syncPositions();
    const blob = new Blob([JSON.stringify(doc, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url; a.download = 'composition.grafix.json'; a.click();
    URL.revokeObjectURL(url);
  }
  let exporting = $state(false);
  async function exportProject() {
    if (!doc || exporting) return;
    syncPositions();
    exporting = true;
    try {
      const project = { ...clone(doc), timeline: doc.timeline ?? { duration: telemetry?.playback?.duration ?? 12 } };
      const { blob, folder } = await exportPlayer(project, { fetchFile: fetchBuildFile, readGlb, readMedia });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url; a.download = folder + '.zip'; a.click();
      setTimeout(() => URL.revokeObjectURL(url), 60_000);
      notice = 'Exported ' + folder + '.zip. Serve the folder from any web host.';
      error = null;
    } catch (cause) {
      fail(String(cause));
    } finally {
      exporting = false;
    }
  }
  async function upload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const imported = upgrade(JSON.parse(await file.text()) as GraphDocument);
      await hydrateAssets(imported);
      if (open(imported)) frameGraph();
    } catch (cause) { fail(String(cause)); }
    input.value = '';
  }
  async function addAssetReference(id: string, name: string) {
    if (!doc) return;
    const bytes = await readGlb(id);
    if (!bytes) throw new Error('Stored GLB is missing: ' + name);
    engine.uploadGlb(id, bytes);
    const spec = catalog.find((node) => node.type_id === 'asset.glb');
    if (!spec) throw new Error('Import node unavailable in this engine build');
    const node: GraphRecord = {
      id: 'glb-' + crypto.randomUUID().slice(0, 8),
      type: 'asset.glb', version: 1, label: name.slice(0, 80),
      params: {...Object.fromEntries(spec.params.map(param =>
        [param.name, clone(param.default)])), asset_ref: id},
      ui: {x:90, y:90 + doc.nodes.filter(node => node.type === 'asset.glb').length * 130},
    };
    const next = clone(doc);
    next.nodes.push(node);
    const scene = next.nodes.find(node => node.type === 'scene.compose');
    if (scene) next.edges.push({
      from: {node: node.id, port: 'object'},
      to: {node: scene.id, port: 'model'},
    });
    if (open(next)) {
      selectedId = node.id;
      notice = name + ' added to the scene.';
    }
  }

  /** Points the selected Imported GLB node at a model from the library. */
  async function assignGlb(id: string) {
    if (!selected || selected.type !== 'asset.glb' || !id) return;
    try {
      const bytes = await readGlb(id);
      if (!bytes) throw new Error('This model is no longer stored in this browser. Import it again.');
      engine.uploadGlb(id, bytes);
      paramValue('asset_ref', id);
      const name = assetLibrary.find((item) => item.id === id)?.name;
      if (name && !selected.label) renameNode(name.replace(/\.glb$/i, ''));
    } catch (cause) { fail(String(cause instanceof Error ? cause.message : cause)); }
  }
  /** Imports a .glb file straight into the selected Imported GLB node. */
  async function importGlbInto(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      checkGlb(bytes);
      const id = await glbHash(bytes);
      await storeGlb(id, bytes, file.name);
      assetLibrary = await listStoredGlb();
      await assignGlb(id);
    } catch (cause) { fail(String(cause instanceof Error ? cause.message : cause)); }
  }
  async function importGlb(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file || !doc) return;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      checkGlb(bytes);
      const id = await glbHash(bytes);
      await storeGlb(id, bytes, file.name);
      engine.uploadGlb(id, bytes);
      await addAssetReference(id, file.name);
      assetLibrary = await listStoredGlb();
    } catch (cause) { fail(String(cause)); }
  }

  /** A file under the build's assets folder. */
  async function fetchAsset(path: string): Promise<Response> {
    // Dev pages can live under /tests/ while the Vite public directory
    // stays rooted at /. The production build uses Vite's relative base
    // so deployments under a subpath still resolve bundled assets.
    const assetBase = import.meta.env.DEV ? '/' : import.meta.env.BASE_URL;
    const response = await fetch(new URL(assetBase + 'assets/' + path, document.baseURI));
    if (!response.ok) throw new Error('Example file ' + path + ' unavailable; rebuild the assets.');
    return response;
  }
  async function loadTwoObjects() {
    try {
      const response = await fetchAsset('presets/two-material-cubes.grafix.json');
      if (open(upgrade(await response.json() as GraphDocument))) {
        selectedId = null;
        frameGraph();
        notice = 'Two materials example loaded.';
      }
    } catch (cause) {
      fail(String(cause));
    }
  }
  /** Opens an example; `focus` also selects the node it is the example for. */
  async function loadExample(example: Example | undefined, focus = false) {
    if (!example) return;
    const project = clone(example.document);
    arrange(project);
    try {
      if (example.assets?.length) {
        await installExampleAssets(example.assets, async (file) =>
          new Uint8Array(await (await fetchAsset(file)).arrayBuffer()));
        assetLibrary = await listStoredGlb();
        await hydrateAssets(project);
      }
    } catch (cause) {
      fail(String(cause instanceof Error ? cause.message : cause));
      return;
    }
    if (open(project)) {
      selectedId = focus ? example.feature?.node ?? null : null;
      nodes = nodes.map((node) => ({ ...node, selected: node.id === selectedId }));
      frameGraph();
      notice = example.title;
      onExample?.(example.document);
    }
  }
  function reset() {
    // Opening pushes the current composition onto the undo stack.
    if (open(engine.defaultGraph())) {
      selectedId = null;
      frameGraph();
      notice = 'Default scene loaded.';
    }
  }
  function keydown(event: KeyboardEvent) {
    if (suspended || galleryOpen || shortcutsOpen) return;
    if (event.key === 'Escape' && commandOpen) {
      event.preventDefault(); closeCommand(); return;
    }
    const typing = event.target instanceof HTMLInputElement ||
      event.target instanceof HTMLTextAreaElement ||
      event.target instanceof HTMLSelectElement ||
      (event.target instanceof HTMLElement && event.target.isContentEditable);
    const modifier = event.metaKey || event.ctrlKey;
    if (!typing && ((modifier && event.key.toLowerCase() === 'k') ||
      (event.key === 'Tab' && !event.shiftKey && !event.altKey && !modifier))) {
      event.preventDefault(); showCommand(true); return;
    }
    if (typing || commandOpen) return;
    if (event.key === '?' && !modifier) { event.preventDefault(); shortcutsOpen = true; return; }
    if (modifier && event.key.toLowerCase() === 'z') {
      event.preventDefault();
      if (event.shiftKey) redo(); else undo();
    } else if (!modifier && event.key.toLowerCase() === 'f' && selected && selectedActive) {
      event.preventDefault();
      engine.frameNode(selected.id);
    } else if (!modifier && !event.altKey && event.key.toLowerCase() === 'p' && doc) {
      event.preventDefault(); onPlay?.();
    } else if (!modifier && !event.altKey && event.key.toLowerCase() === 'b') {
      event.preventDefault(); toggleBypass(pickedCards());
    } else if (modifier && event.key.toLowerCase() === 'g') {
      event.preventDefault(); frameSelection();
    } else if (modifier && event.key.toLowerCase() === 'd') {
      event.preventDefault(); duplicate();
    } else if (modifier && event.key.toLowerCase() === 'c' && selected) {
      event.preventDefault(); copySelected();
    } else if (modifier && event.key.toLowerCase() === 'v' && clipboard) {
      event.preventDefault(); pasteSelected();
    }
  }
</script>

<svelte:window onkeydown={keydown}/>
{#if menu}
  <ContextMenu x={menu.x} y={menu.y} label={menu.label} items={menu.items} onclose={() => (menu = null)}/>
{/if}
{#if shortcutsOpen}
  <ShortcutSheet onclose={() => (shortcutsOpen = false)}/>
{/if}
{#if galleryOpen}
  <ExampleGallery scenes={galleryScenes} groups={galleryGroups} onpick={pickExample}
    onclose={() => (galleryOpen = false)}/>
{/if}

<section class="graph-workspace" class:suspended aria-label="Procedural node editor">
  <header class="bar">
    <strong class="brand"><svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="4" cy="8" r="2.2"/><circle cx="12" cy="4" r="2.2"/><circle cx="12" cy="12" r="2.2"/><path d="M6 8c3 0 3-4 4-4M6 8c3 0 3 4 4 4"/></svg>Grafix</strong>
    <input class="name" aria-label="Composition name" value={doc?.name ?? ''} disabled={!doc}
      onchange={(event) => {
        if (!doc) return;
        const next = clone(doc); next.name = event.currentTarget.value; open(next);
      }}/>
    <div class="history">
      <button class="icon" onclick={undo} disabled={!history.length} aria-label="Undo" title="Undo (⌘Z)">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 4 2.5 7.5 6 11M3 7.5h6.5a3.5 3.5 0 0 1 0 7H8"/></svg>
      </button>
      <button class="icon" onclick={redo} disabled={!future.length} aria-label="Redo" title="Redo (⇧⌘Z)">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 4l3.5 3.5L10 11M13 7.5H6.5a3.5 3.5 0 0 0 0 7H8"/></svg>
      </button>
    </div>
    <span class="sep" aria-hidden="true"></span>
    <button onclick={() => showCommand()} disabled={!doc} title="Add node (Tab)">Add node</button>
    <button onclick={arrangeGraph} disabled={!doc}>Arrange</button>
    <button onclick={frameSelection} disabled={!doc || (!selectedId && !nodes.some((n) => n.selected && !isFrame(n)))}
      title="Group the selected nodes (⌘G)">Group</button>
    <span class="spacer">
      {#if messages.live?.level === 'error'}<span class="bar-error" role="alert" title={messages.live.text}>{messages.live.text}</span>
      {:else if messages.live}<span class="status" role="status" title={messages.live.text}>{messages.live.text}</span>{/if}
    </span>
    <MessageLog/>
    <button class="examples" onclick={() => (galleryOpen = true)} disabled={!doc || !examples.length}
      aria-haspopup="dialog">Examples</button>
    <label class="import">Open<input type="file" accept=".json,application/json" onchange={upload}/></label>
    <label class="import">Import GLB<input type="file" accept=".glb,model/gltf-binary"
      aria-label="Import GLB asset" onchange={importGlb}/></label>
    <button onclick={download} disabled={!doc}>Save</button>
    <button onclick={exportProject} disabled={!doc || exporting}
      title="Download a web player of this project">{exporting ? 'Exporting…' : 'Export'}</button>
    <button onclick={() => onRender?.()} disabled={!doc || !ready} aria-haspopup="dialog"
      title="Render the animation to video or image files">Render</button>
    <button class="primary play" onclick={() => onPlay?.()} disabled={!doc} title="Play full screen (P)">
      <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><path d="M4 2.6v10.8a.6.6 0 0 0 .9.5l8.6-5.4a.6.6 0 0 0 0-1L4.9 2.1a.6.6 0 0 0-.9.5z"/></svg>
      Play
    </button>
  </header>
  <div class="body" bind:this={bodyElement}
    style:--palette-width={paletteWidth + 'px'}
    style:--inspector-width={inspectorWidth + 'px'}>
    <aside class="palette">
      <input id="grafix-node-search" aria-label="Search nodes" placeholder="Search nodes"
        bind:value={search} disabled={!doc}/>
      {#each paletteGroups as group (group.name)}
        {@const open = searching || groupOpen(group.name)}
        {@const listId = 'palette-' + group.name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}
        <section class="palette-group" aria-label={group.name}>
          {#if searching}
            <h4>{group.name}</h4>
          {:else}
            <h4>
              <button class="group-toggle" aria-expanded={open} aria-controls={listId}
                onclick={() => toggleGroup(group.name)}>
                <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M3.5 2 7 5 3.5 8"/></svg>{group.name}
              </button>
            </h4>
          {/if}
          {#if open}
            <div class="group-nodes" id={listId} transition:slide={{ duration: foldMotion }}>
              {#each group.specs as entry (entry.key)}
                <button title={entry.spec.description}
                  aria-label={'Add ' + entry.title}
                  draggable={!!doc}
                  ondragstart={(event) => dragStart(event, entry)}
                  onclick={() => add(entry.spec, undefined, entry.preset, entry.title)}
                  disabled={!doc}>
                  <i style:background={PORT_COLORS[entry.spec.outputs[0]?.data_type] ?? '#6b7480'}></i>{entry.title}
                </button>
              {/each}
            </div>
          {/if}
        </section>
      {:else}
        <p class="empty">No nodes match.</p>
      {/each}
      {#if assetLibrary.length}
        <div class="asset-library" aria-label="Imported GLB library">
          <h4>Imported models</h4>
          {#each assetLibrary as item (item.id)}
            <button aria-label={'Add asset ' + item.name} title={item.id}
              onclick={() => void addAssetReference(item.id, item.name).catch(cause =>
                fail(String(cause)))}>
              <span>{item.name}</span>
              <small>{(item.size / 1_000_000).toFixed(2)} MB</small>
            </button>
          {/each}
        </div>
      {/if}
    </aside>
    <button type="button" class="pane-divider" aria-label="Resize palette"
      onpointerdown={(event) => dragPane(event, 'palette')} onpointermove={movePane}
      onpointerup={endPane} onpointercancel={endPane}></button>
    <div class="center" class:with-viewport={!!viewport}>
    {@render viewport?.()}
    <div class="flow" role="application" aria-label="Node graph canvas" bind:this={flowElement}
      bind:clientHeight={flowHeight}
      class:cable-drag={!!cableDrag.current}
      class:far={zoom < 0.6} style:--zoom={zoom}
      style:--drag-color={cableDrag.current ? PORT_COLORS[cableDrag.current.type] : undefined}
      ondragover={dragOver} ondrop={drop}
      onpointermove={trackGraphPointer} onpointerleave={() => (graphPointer = null)}>
      {#if doc}
        <SvelteFlow bind:nodes bind:edges {nodeTypes} {edgeTypes} colorMode="dark"
          deleteKey={['Backspace', 'Delete']}
          fitView fitViewOptions={{ padding: 0.08, maxZoom: 1 }} minZoom={0.2}
          isValidConnection={validConnection}
          onconnect={connect}
          onconnectstart={connectStart}
          onconnectend={connectEnd}
          onreconnectstart={() => (reconnecting = true)}
          onreconnect={reconnect}
          onreconnectend={reconnectEnd}
          ondelete={onDeleted}
          elevateNodesOnSelect={false}
          onnodeclick={({ node }) => {
            if (isFrame(node)) { selectedFrame = node.id.slice(FRAME_PREFIX.length); selectedId = null; }
            else { selectedId = node.id; selectedFrame = null; }
          }}
          onpaneclick={() => { selectedId = null; selectedFrame = null; }}
          onnodecontextmenu={nodeMenu}
          onpanecontextmenu={paneMenu}
          onedgecontextmenu={cableMenu}
          onselectioncontextmenu={selectionMenu}
          onmovestart={(event) => { if (event) fitted = false; }}
          onmove={(_, viewport) => (zoom = viewport.zoom)}
          onnodedragstart={nodeDragStart}
          onnodedrag={nodeDrag}
          onnodedragstop={nodeDragStop}>
          <Background variant={BackgroundVariant.Lines} gap={24} lineWidth={1}/>
          <Controls/>
          {#if flowHeight >= MINIMAP_ROOM}<MiniMap pannable zoomable width={148} height={96} bgColor="#12161c"
            maskColor="rgb(8 10 13 / 0.6)" nodeColor="#3a4352" nodeBorderRadius={4}/>{/if}
        </SvelteFlow>
      {:else}
        <p class="loading">Starting engine…</p>
      {/if}
    </div>
    </div>
    <button type="button" class="pane-divider" aria-label="Resize inspector"
      onpointerdown={(event) => dragPane(event, 'inspector')} onpointermove={movePane}
      onpointerup={endPane} onpointercancel={endPane}></button>
    <aside class="inspector" bind:this={inspectorElement}>
      {#if selected && selectedSpec}
        <div class="inspector-head" title={selectedSpec.description}
          style:--type-color={PORT_COLORS[selectedSpec.outputs[0]?.data_type] ?? 'var(--faint)'}>
        <div class="title-row">
          <i class="type" aria-hidden="true"></i>
          <input id="grafix-node-title" class="node-title" aria-label="Node name"
            title="Rename node"
            value={nodeName(selected)}
            onkeydown={(event) => { if (event.key === 'Enter') event.currentTarget.blur(); }}
            onchange={(event) => renameNode(event.currentTarget.value)}/>
        </div>
        <div class="node-actions">
          <button onclick={duplicate} title="Duplicate (⌘D)">Duplicate</button>
          {#if canBypass(selected)}
            <button onclick={() => toggleBypass([selected.id])} aria-pressed={!!selected.bypass}
              title={(selected.bypass ? 'Turn on' : 'Bypass') + ' (B)'}>{selected.bypass ? 'Turn on' : 'Bypass'}</button>
          {/if}
          {#if exampleFor(selected.type)}
            <button onclick={() => void loadExample(exampleFor(selected.type), true)}
              title={'Open the ' + selectedSpec.title + ' example'}>Open example</button>
          {/if}
          {#if selected.type === 'camera.orbit'}
            <button onclick={useCurrentView} disabled={!telemetry?.editor_view}
              title="Save the view the viewport shows into this camera">Use current view</button>
          {/if}
          {#if selectedActive && hasTransform}
            <button onclick={() => engine.frameNode(selected.id)} title="Frame in viewport (F)">Frame in viewport</button>
          {/if}
        </div>
        </div>
        {#if selectedActive}
          <p class="active-note">Connected to render output</p>
          {#if selectedExecution?.state === 'partial'}
            <p class="partial-note" role="status">{selectedExecution.message}. Set the cloner's Drawing to Full lighting for exact lighting.</p>
          {/if}
          {#if selected.type.startsWith('clone.')}
            {@const set = telemetry?.clone_sets?.find((entry) => entry.id === selected.id)}
            {#if set}
              <p class="runtime-value" data-testid="live-clone-count">
                {set.count.toLocaleString()} copies · {optionLabel('clone.cloner', 'mode', set.mode)}
              </p>
            {/if}
          {/if}
        {:else}
          <div class="inactive-note">
            {#if selectedExecution?.state === 'bypassed'}
              Bypassed. Changes here won't affect the viewport.
            {:else if selectedExecution?.state === 'inactive'}
              Not connected to Output. Changes here won't affect the viewport.
            {:else}
              {selectedExecution?.message ?? 'Not connected to Output'}. This node is not fully evaluated.
            {/if}
          </div>
        {/if}
        {#if selectedSpec.outputs.some((p) => p.data_type === 'float')}
          {@const value = telemetry?.signals?.[selected.id]}
          <div class="signal-readout">
            <span>Output</span>
            <output aria-label="Live output">{value === undefined ? '—' : formatValue(value)}</output>
            {#if selected.type === 'input.midi'}
              <button onclick={learnMidi} aria-pressed={learning === selected.id}>
                {learning === selected.id ? 'Move a control…' : 'Learn'}
              </button>
            {/if}
          </div>
        {/if}
        {#if quickLink && !quickLinkActive}
          <button class="make-visible" onclick={connectToOutput}>{quickLink.label}</button>
        {/if}
        {#if selectedSpec.variant}
          {@const variant = selectedSpec.params.find((p) => p.name === selectedSpec.variant)}
          {#if variant}
            <div class="variant-picker">
              <label for={selected.id + '-' + variant.name}>{paramLabel(selected.type, variant.name)}</label>
              <select id={selected.id + '-' + variant.name}
                value={String(selected.params[variant.name] ?? variant.default)}
                onchange={(event) => paramValue(variant.name, event.currentTarget.value)}>
                {#each variant.options ?? [] as option}
                  <option value={option}>{optionLabel(selected.type, variant.name, option)}</option>
                {/each}
              </select>
            </div>
          {/if}
        {/if}
        {#if presetsFor(selected.type)}
          <PresetSwatches type={selected.type} presets={presetsFor(selected.type)!}
            params={selected.params} label={selectedSpec.title + ' presets'} onapply={applyPreset}/>
        {/if}
        {#if selectedSpec.params.length}
          <input class="property-filter" aria-label="Filter properties" placeholder="Find a property…"
            bind:value={propertySearch}/>
        {/if}
        {#each parameterGroups as group (group.name)}
          <section class="parameter-group" aria-label={group.name + ' parameters'}>
            <h4>{group.name}</h4>
            {#each group.params as param (param.name)}
              <div class="parameter">
                <label for={selected.id + '-' + param.name}
                  class:scrubbable={param.kind === 'number' && !drivers.has(param.name)}
                  use:scrub={param.kind === 'number' && !drivers.has(param.name) ? scrubbing(param)
                    : { value: () => 0, perPixel: () => 0, onchange: () => {} }}>
                  {paramLabel(selected.type, param.name)}
                  {#if param.unit}<span class="parameter-unit">{param.unit}</span>{/if}
                </label>
                {#if param.kind === 'number' && drivers.has(param.name)}
                  {@const source = drivers.get(param.name)!}
                  {@const live = telemetry?.driven?.[selected.id + '.' + param.name]}
                  <output class="driven-value" aria-label={'Driven ' + param.name}>
                    {live === undefined ? '—' : formatValue(live)}
                  </output>
                  <button class="reset-property" aria-label={'Unlink ' + param.name}
                    title="Unlink" onclick={() => unlink(param.name)}>×</button>
                  <span></span>
                  <button class="driver" onclick={() => (selectedId = source.id)}
                    aria-label={'Select ' + nodeName(source)}>
                    <i aria-hidden="true"></i>{nodeName(source)}
                  </button>
                {:else if param.kind === 'number'}
                  <label class="exact-label" for={selected.id + '-' + param.name + '-exact'}>
                    <input id={selected.id + '-' + param.name + '-exact'} type="number"
                      aria-label={'Exact ' + param.name} use:scrub={scrubbing(param)}
                      min={param.min} max={param.max} step="any"
                      value={Number(selected.params[param.name] ?? param.default)}
                      onfocus={beginParamEdit}
                      oninput={(event) => {
                        const raw = event.currentTarget.value;
                        const value = Number(raw);
                        if (raw !== '' && Number.isFinite(value) &&
                          value >= (param.min ?? -Infinity) && value <= (param.max ?? Infinity)) {
                            paramValue(param.name, value);
                        }
                      }}
                      onblur={finishParamEdit}/>
                  </label>
                  <button class="reset-property" aria-label={'Reset ' + param.name}
                    title="Reset to default" onclick={() => resetParam(param.name)}>↺</button>
                  {#if keyframable(param.name)}
                    <button class="keyframe-button" aria-label={'Keyframe ' + param.name}
                      class:keyed={selectedTracks.some((track) => track.parameter === param.name)}
                      title="Set key at current time" onclick={() => keyframe(param.name)}>
                      {selectedTracks.some((track) => track.parameter === param.name) ? '◆' : '◇'}
                    </button>
                  {/if}
                  <input id={selected.id + '-' + param.name} type="range"
                    style:--fill={fill(param) + '%'}
                    min={soft(param)[0]} max={soft(param)[1]}
                    step={param.integer ? 1 : param.name === 'intensity' ? 100 : 'any'}
                    value={Number(selected.params[param.name] ?? param.default)}
                    onpointerdown={beginParamEdit}
                    onfocus={beginParamEdit}
                    oninput={(event) => paramValue(param.name, Number(event.currentTarget.value))}
                    onchange={finishParamEdit}
                    onblur={finishParamEdit}/>
                {:else if param.kind === 'bool'}
                  <button class="reset-property" aria-label={'Reset ' + param.name}
                    onclick={() => resetParam(param.name)}>↺</button>
                  <input id={selected.id + '-' + param.name}
                    type="checkbox" class="property-check"
                    checked={Boolean(selected.params[param.name] ?? param.default)}
                    onchange={(event) => paramValue(param.name, event.currentTarget.checked)}/>
                {:else if param.kind === 'asset_ref' && (selected.type === 'texture.image' || selected.type === 'texture.video')}
                  {@const kind = selected.type === 'texture.image' ? 'image' : 'video'}
                  <label class="import-media">
                    {selected.params[param.name] ? 'Replace ' + kind + '…' : 'Import ' + kind + '…'}
                    <input type="file" accept={kind + '/*'} aria-label={'Import ' + kind}
                      onchange={(event) => void importMedia(event, kind)}/>
                  </label>
                {:else if param.kind === 'asset_ref'}
                  <span></span>
                {:else if param.kind === 'text'}
                  <textarea id={selected.id + '-' + param.name} class="property-text" rows="2"
                    maxlength="500" value={String(selected.params[param.name] ?? param.default)}
                    onchange={(event) => paramValue(param.name, event.currentTarget.value)}></textarea>
                {:else if param.kind === 'color'}
                  <button class="reset-property" aria-label={'Reset ' + param.name}
                    onclick={() => resetParam(param.name)}>↺</button>
                  <ColorField id={selected.id + '-' + param.name} label={paramLabel(selected.type, param.name)}
                    value={colorChannels(selected.params[param.name] ?? param.default)}
                    onbegin={beginParamEdit}
                    oninput={(value) => paramValue(param.name, value)}
                    oncommit={finishParamEdit}/>
                {:else if isToggle(param)}
                  <button class="reset-property" aria-label={'Reset ' + param.name}
                    onclick={() => resetParam(param.name)}>↺</button>
                  <input id={selected.id + '-' + param.name}
                    type="checkbox" class="property-check"
                    checked={String(selected.params[param.name] ?? param.default) === 'on'}
                    onchange={(event) => paramValue(param.name, event.currentTarget.checked ? 'on' : 'off')}/>
                {:else}
                  <button class="reset-property" aria-label={'Reset ' + param.name}
                    onclick={() => resetParam(param.name)}>↺</button>
                  <select id={selected.id + '-' + param.name}
                    value={String(selected.params[param.name] ?? param.default)}
                    onchange={(event) => paramValue(param.name, event.currentTarget.value)}>
                    {#each param.options ?? [] as option}
                      <option value={option}>{optionLabel(selected.type, param.name, option)}</option>
                    {/each}
                  </select>
                {/if}
              </div>
            {/each}
          </section>
        {/each}
        {#if selected.type === 'asset.glb'}
          {@const current = String(selected.params.asset_ref || '')}
          <div class="material-target">
            <label for="glb-model">Model</label>
            <select id="glb-model" value={current}
              onchange={(event) => void assignGlb(event.currentTarget.value)}>
              <option value="" disabled>{assetLibrary.length ? 'Choose a model…' : 'No models imported yet'}</option>
              {#each assetLibrary as item (item.id)}
                <option value={item.id}>{item.name}</option>
              {/each}
            </select>
            <label class="import-media">
              Import GLB…
              <input type="file" accept=".glb,model/gltf-binary" aria-label="Import a GLB into this node"
                onchange={(event) => void importGlbInto(event)}/>
            </label>
            <small>Models are kept in this browser. Keep the original files.</small>
          </div>
        {/if}
        {#if selected.type.startsWith('effector.') && doc}
          <div class="material-target">
            <label for="effector-target">Assign effector to</label>
            <select id="effector-target" bind:value={effectorTarget}>
              <option value="">Choose cloner…</option>
              {#each doc.nodes.filter((n) => n.type.startsWith('clone.')) as cloner (cloner.id)}
                <option value={cloner.id}>{nodeName(cloner)}</option>
              {/each}
            </select>
            <button onclick={attachEffector} disabled={!effectorTarget}>Apply effector</button>
          </div>
        {/if}
        {#if selected.type === 'material.pbr' && doc}
          <div class="material-target">
            <label for="material-target">Assign material to</label>
            <select id="material-target" bind:value={materialTarget}>
              <option value="">Choose geometry…</option>
              {#each doc.nodes.filter((n) => n.type.startsWith('geometry.')) as cube (cube.id)}
                <option value={cube.id}>{nodeName(cube)}</option>
              {/each}
            </select>
            <button onclick={attachMaterial} disabled={!materialTarget}>Apply material</button>
          </div>
        {/if}
        {#if hasTransform}
          <details class="transform-controls" open={transformOpen}
            ontoggle={(event) => rememberTransformOpen(event.currentTarget.open)}>
            <summary class="transform-heading">
              <h4>Transform</h4>
              {#if !transformOpen}
                <span class="transform-summary">{['x', 'y', 'z'].map((axis) =>
                  Number(selected.params['position_' + axis] ?? 0).toFixed(2)).join('  ')}</span>
              {/if}
              {#if selectedTracks.some((track) => /^(position|rotation|scale)_/.test(track.parameter))}
                <span class="transform-keyed" title="Keyframed">◆</span>
              {/if}
              {#if transformOpen}
                <button class="reset-transform"
                  onclick={(event) => { event.preventDefault(); resetTransform(); }}>Reset</button>
              {/if}
            </summary>
            {#each ['position', 'rotation', 'scale'] as group}
              <div class="transform-group">
                <div class="transform-label">{humanize(group)}{group === 'rotation' ? ' °' : ''}</div>
                <div class="transform-axes">
                  {#each ['x', 'y', 'z'] as axis}
                    {@const key = group + '_' + axis}
                    {@const param = selectedSpec.params.find((entry) => entry.name === key)}
                    {#if param}
                      <div class="axis-cell">
                      <label class="axis-control" for={selected.id + '-' + key}>
                        <span class:axis-x={axis === 'x'} class:axis-y={axis === 'y'} class:axis-z={axis === 'z'}>{axis.toUpperCase()}</span>
                        <input
                          use:scrub={scrubbing(param, group === 'rotation' ? 0.5 : group === 'scale' ? 0.005 : 0.01)}
                          id={selected.id + '-' + key}
                          type="number"
                          min={param.min}
                          max={param.max}
                          step={group === 'scale' ? 0.01 : 0.1}
                          value={Number(selected.params[key] ?? param.default)}
                          onfocus={beginParamEdit}
                          oninput={(event) => {
                            const raw = event.currentTarget.value;
                            if (raw === '' || raw === '-') return;
                            const value = Number(raw);
                            if (Number.isFinite(value) && value >= (param.min ?? -Infinity) &&
                              value <= (param.max ?? Infinity)) paramValue(key, value);
                          }}
                          onblur={finishParamEdit}
                        />
                      </label>
                      {#if keyframable(key)}
                        <button class="keyframe-button" title={'Set keyframe at current time for ' + key}
                          class:keyed={selectedTracks.some((track) => track.parameter === key)}
                          aria-label={'Keyframe ' + key} onclick={() => keyframe(key)}>
                          {selectedTracks.some((track) => track.parameter === key) ? '◆' : '◇'}
                        </button>
                      {/if}
                      </div>
                    {/if}
                  {/each}
                </div>
              </div>
            {/each}
          </details>
        {/if}
        {#if selectedTracks.length}
          <section class="animation-tracks" aria-label="Animation tracks">
            <h4>Animation</h4>
            {#each selectedTracks as track (track.parameter)}
              <div class="animation-track">
                <strong>{paramLabel(selected.type, track.parameter)}</strong>
                <select aria-label={'Interpolation ' + track.parameter}
                  value={track.interpolation || 'linear'}
                  onchange={(event) => changeInterpolation(track.parameter,
                    event.currentTarget.value as AnimationTrack['interpolation'])}>
                  <option value="linear">Linear</option><option value="smooth">Smooth</option>
                  <option value="step">Step</option>
                </select>
                <button aria-label={'Remove track ' + track.parameter}
                  onclick={() => deleteTrack(track.parameter)}>×</button>
                <div class="animation-keys">
                  {#each track.keys as key (key.time)}
                    <span class="animation-key">
                      <button class="key-time" title={'Go to ' + key.time.toFixed(2) + 's'}
                        aria-label={'Go to key ' + track.parameter + ' at ' + key.time + ' seconds'}
                        onclick={() => seek(key.time)}>
                        {key.time.toFixed(2)}s · {key.value.toFixed(2)}
                      </button>
                      <button class="key-remove" title="Remove key"
                        aria-label={'Remove key ' + track.parameter + ' at ' + key.time + ' seconds'}
                        onclick={() => removeKeyframe(track.parameter, key.time)}>×</button>
                    </span>
                  {/each}
                </div>
              </div>
            {/each}
          </section>
        {/if}
        <div class="actions"><button class="danger" onclick={remove}>Delete node</button></div>
      {:else if frame}
        <div class="inspector-head frame-head">
          <div class="title-row">
            <i class="type" style:background={FRAME_TINTS[frame.color ?? 'grey']}></i>
            <input class="node-title" aria-label="Group name" value={frame.label} maxlength="80"
              onkeydown={(event) => { if (event.key === 'Enter') event.currentTarget.blur(); }}
              onchange={(event) => { const label = event.currentTarget.value.trim(); if (label) updateFrame(frame.id, { label }); }}/>
          </div>
        </div>
        <div class="frame-colors" role="radiogroup" aria-label="Group colour">
          {#each FRAME_COLORS as color (color)}
            <button role="radio" aria-checked={(frame.color ?? 'grey') === color} aria-label={color}
              class="swatch" class:on={(frame.color ?? 'grey') === color} style:--swatch={FRAME_TINTS[color]}
              onclick={() => updateFrame(frame.id, { color })}></button>
          {/each}
        </div>
        <div class="actions"><button class="danger" onclick={() => deleteFrame(frame.id)}>Delete group</button></div>
      {:else if doc}
        <div class="inspector-head project-head">
          <div class="title-row">
            <i class="type" aria-hidden="true"></i>
            <input class="node-title" aria-label="Project name" value={doc.name}
              onkeydown={(event) => { if (event.key === 'Enter') event.currentTarget.blur(); }}
              onchange={(event) => { const name = event.currentTarget.value.trim(); if (name) updateProject((next) => { next.name = name; }); }}/>
          </div>
        </div>
        <section class="parameter-group" aria-label="Output settings">
          <h4>Output</h4>
          <div class="parameter">
            <label for="project-size">Size</label>
            <select id="project-size" class="project-wide" value={sizeChoice} onchange={(event) => setOutput(event.currentTarget.value)}>
              <option value="fill">Fill window</option>
              {#each OUTPUT_SIZES as preset (preset.label)}
                <option value={preset.size.join('x')}>{preset.label} {preset.size[0]}×{preset.size[1]}</option>
              {/each}
              <option value="custom">Custom</option>
            </select>
          </div>
          {#if doc.output}
            {@const output = doc.output}
            <div class="parameter">
              <label for="project-width">Width</label>
              <input id="project-width" class="project-number" type="number" min="16" max="8192" step="1"
                value={output.width}
                onchange={(event) => setOutputSize(Number(event.currentTarget.value), output.height)}/>
              <span class="parameter-unit">px</span>
            </div>
            <div class="parameter">
              <label for="project-height">Height</label>
              <input id="project-height" class="project-number" type="number" min="16" max="8192" step="1"
                value={output.height}
                onchange={(event) => setOutputSize(output.width, Number(event.currentTarget.value))}/>
              <span class="parameter-unit">px</span>
            </div>
          {/if}
        </section>
        <section class="parameter-group" aria-label="Time settings">
          <h4>Time</h4>
          <div class="parameter">
            <label for="project-length">Loop length</label>
            <input id="project-length" class="project-number" type="number" min="1" max="120" step="1"
              value={loopLength}
              onchange={(event) => setTimeline({ duration: Math.max(1, Math.min(120, Math.round(Number(event.currentTarget.value)) || 12)) })}/>
            <span class="parameter-unit">s</span>
          </div>
        </section>
        {#if projectScene}
          {@const scene = projectScene}
          <section class="parameter-group" aria-label="Look settings">
            <h4>Look</h4>
            <div class="parameter">
              <label for="project-background">Background</label>
              <ColorField id="project-background" label="Background"
                value={colorChannels(scene.params.background ?? [0.015, 0.017, 0.022])}
                onbegin={beginParamEdit}
                oninput={(value) => {
                  const next = clone(doc!);
                  const target = next.nodes.find((n) => n.id === scene.id);
                  if (target) { target.params.background = value; open(next, false); }
                }}
                oncommit={finishParamEdit}/>
            </div>
          </section>
        {/if}
      {:else}
        <p class="empty">Select a node to edit it.</p>
      {/if}
    </aside>
  </div>
</section>
{#if picker}
  <div class="picker-backdrop" role="presentation" onclick={() => (picker = null)}
    onkeydown={(event) => { if (event.key === 'Escape') picker = null; }}>
    <div class="param-picker" role="dialog" aria-label="Drive a parameter" tabindex="-1"
      style:left={Math.min(picker.x, innerWidth - 240) + 'px'}
      style:top={Math.min(picker.y, innerHeight - 320) + 'px'}
      onclick={(event) => event.stopPropagation()}
      onkeydown={(event) => event.stopPropagation()}>
      <!-- svelte-ignore a11y_autofocus -->
      <input aria-label="Find a parameter" placeholder="Find a parameter…" autofocus
        bind:value={picker.query}
        onkeydown={(event) => {
          if (event.key === 'Escape') picker = null;
          else if (event.key === 'Enter' && picker && pickerOptions.length) {
            drive(picker.source, picker.port, picker.target, pickerOptions[0].name);
          }
        }}/>
      <div class="picker-options">
        {#each pickerOptions as param (param.name)}
          <button onclick={() => picker && drive(picker.source, picker.port, picker.target, param.name)}>
            <span>{humanize(param.name)}</span>{#if param.group}<small>{param.group}</small>{/if}
          </button>
        {:else}
          <p class="empty">No number parameters.</p>
        {/each}
      </div>
    </div>
  </div>
{/if}
{#if dropTip}
  <p class="drop-tip" role="status" style:left={dropTip.x + 'px'} style:top={dropTip.y + 'px'}>{dropTip.text}</p>
{/if}
{#if commandOpen}
  <div class="command-backdrop">
    <dialog open class="command-dialog" aria-label="Quick add node">
      <input class="command-search" bind:this={commandInput} bind:value={commandSearch}
        aria-label="Quick add search" placeholder="Find a node…"
        oninput={() => (commandIndex = 0)}
        onkeydown={commandKeydown}/>
      <div class="command-options">
        {#each commandResults as entry, index (entry.key)}
          <button class:active={index === commandIndex} aria-current={index === commandIndex}
            title={entry.spec.description}
            onpointermove={() => (commandIndex = index)}
            onclick={() => addFromCommand(entry)}>
            <span>{entry.title}</span><small>{entry.spec.category}</small>
          </button>
        {:else}
          <p class="command-empty">No matches</p>
        {/each}
      </div>
    </dialog>
  </div>
{/if}
<style>
.graph-workspace { display:grid; grid-template-rows:44px minmax(0,1fr); height:100%; min-height:0; background:var(--panel); }

/* Toolbar: quiet buttons, one primary action. */
.bar { display:flex; align-items:center; gap:4px; padding:0 12px; background:var(--panel); border-bottom:1px solid var(--line); overflow-x:auto; scrollbar-width:none; }
.bar::-webkit-scrollbar { display:none; }
.bar > * { flex:none; }
.brand { display:inline-flex; align-items:center; gap:8px; margin-right:8px; font-size:13px; font-weight:600; }
.brand svg { width:16px; height:16px; fill:none; stroke:var(--accent); stroke-width:1.4; stroke-linecap:round; }
.brand svg circle { fill:var(--accent); stroke:none; }
.bar .name { width:200px; min-width:90px; flex:0 1 200px; height:var(--control-h); padding:0 8px; background:transparent; border-color:transparent; font-size:13px; font-weight:500; }
.bar .name:hover:not(:disabled) { background:var(--hover); border-color:transparent; }
.bar .name:focus { background:var(--field); border-color:var(--accent); }
.sep { width:1px; height:16px; margin:0 8px; background:var(--line-strong); }
.history { display:flex; gap:2px; }
.icon { display:grid; place-items:center; width:var(--control-h); height:var(--control-h); padding:0; background:transparent; border-color:transparent; color:var(--text-2); }
.icon:hover:not(:disabled) { background:var(--hover); border-color:transparent; color:var(--text); }
.icon svg { width:16px; height:16px; fill:none; stroke:currentColor; stroke-width:1.5; stroke-linecap:round; stroke-linejoin:round; }
.spacer { flex:1 1 auto; min-width:16px; display:flex; justify-content:flex-end; padding:0 8px; overflow:hidden; }
.status, .bar-error { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:12px; }
.status { color:var(--muted); }
.bar-error { color:var(--danger); }
.bar button:not(.icon), .import, .examples { height:var(--control-h); padding:0 10px; white-space:nowrap; color:var(--text-2); background-color:transparent; border:1px solid transparent; border-radius:var(--r-md); font-size:12px; }
.bar button:not(.icon):hover:not(:disabled), .import:hover, .examples:hover:not(:disabled) { color:var(--text); background-color:var(--hover); border-color:transparent; }
.import { display:inline-flex; align-items:center; cursor:pointer; transition:background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
.import input { display:none; }
.bar button.primary { margin-left:8px; padding:0 12px; color:#fff; background:var(--accent); font-weight:600; }
.bar button.primary:hover:not(:disabled) { color:#fff; background:var(--accent-strong); }
.bar .play { display:inline-flex; align-items:center; gap:6px; }
.bar .play svg { fill:currentColor; }

/* Palette | graph (under the viewport) | inspector. */
.body { display:grid; grid-template-columns: var(--palette-width) 1px minmax(0,1fr) 1px var(--inspector-width); min-height:0; }
.pane-divider { position:relative; z-index:6; padding:0; border:0; border-radius:0; background:var(--line); cursor:col-resize; touch-action:none; }
.pane-divider::after { content:''; position:absolute; inset:0 -3px; }
.pane-divider:hover:not(:disabled), .pane-divider:active:not(:disabled) { background:var(--accent); }
.center { display:grid; grid-template-rows:minmax(0,1fr); min-width:0; min-height:0; }
.center.with-viewport { grid-template-rows:minmax(0, calc(var(--viewport-share, 55%) - 3px)) 6px minmax(0,1fr); }

.palette, .inspector { min-height:0; overflow-y:auto; background:var(--panel); }
.palette { padding:12px 8px 16px; }
.palette > input { display:block; width:100%; height:var(--control-h); margin-bottom:8px; padding:0 8px; }
.palette-group { margin-top:2px; }
.palette-group h4, .asset-library h4 { margin:0; padding:0 8px; font-size:12px; font-weight:600; color:var(--text-2); }
.palette-group h4:not(:has(button)) { padding:12px 8px 4px; color:var(--muted); }
.palette-group .group-toggle { display:flex; align-items:center; gap:8px; width:100%; height:var(--control-h); margin:0 -8px; width:calc(100% + 16px); padding:0 8px; font:inherit; font-weight:600; color:inherit; background:transparent; border:none; border-radius:var(--r-md); }
.palette-group .group-toggle:hover { background:var(--hover); color:var(--text); }
.group-toggle svg { flex:none; width:10px; height:10px; fill:none; stroke:var(--muted); stroke-width:1.6; stroke-linecap:round; stroke-linejoin:round; transition:transform var(--fast) var(--ease); }
.group-toggle[aria-expanded="true"] svg { transform:rotate(90deg); }
.group-nodes { display:grid; gap:0; padding-bottom:8px; }
.palette-group .group-nodes button { display:flex; align-items:center; gap:8px; height:var(--control-h); padding:0 8px 0 26px; text-align:left; color:var(--text-2); background:transparent; border:none; cursor:grab; }
.palette-group .group-nodes button:hover:not(:disabled) { background:var(--hover); color:var(--text); }
.palette-group .group-nodes button:active:not(:disabled) { cursor:grabbing; }
.palette-group i { flex:none; width:6px; height:6px; border-radius:50%; }
.empty { margin:8px; color:var(--muted); }
.asset-library { margin-top:16px; padding-top:12px; border-top:1px solid var(--line); display:grid; gap:2px; }
.asset-library h4 { padding-bottom:4px; color:var(--muted); }
.asset-library button { display:grid; gap:2px; text-align:left; padding:6px 8px; color:var(--text-2); background:transparent; border:none; }
.asset-library button:hover { background:var(--hover); color:var(--text); }
.asset-library button span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.asset-library button small { color:var(--muted); font-size:11px; }

/* Graph canvas. */
.flow { position:relative; min-width:0; min-height:0; background:var(--canvas); }
.flow :global(.svelte-flow) { width:100%; height:100%; --xy-background-color:var(--canvas); --xy-background-pattern-color:#15161a; }
.flow :global(.svelte-flow__controls) { box-shadow:var(--shadow-float); border:1px solid var(--line-strong); border-radius:var(--r-lg); overflow:hidden; background:var(--panel-raised); }
.flow :global(.svelte-flow__controls-button) { width:28px; height:28px; padding:6px; background:var(--panel-raised); color:var(--text-2); border:0; border-bottom:1px solid var(--line); border-radius:0; }
.flow :global(.svelte-flow__controls-button:last-child) { border-bottom:0; }
.flow :global(.svelte-flow__controls-button:hover) { background:var(--hover); color:var(--text); }
.flow :global(.svelte-flow__controls-button svg) { fill:currentColor; max-width:12px; max-height:12px; }
.flow :global(.svelte-flow__minimap) { border:1px solid var(--line-strong); border-radius:var(--r-lg); overflow:hidden; box-shadow:var(--shadow-float); }
.flow :global(.svelte-flow__attribution) { background:transparent; opacity:.3; font-size:11px; }
.flow :global(.svelte-flow__attribution a) { color:var(--muted); }
.flow :global(.svelte-flow__edge-path) { stroke:var(--edge-color, #5d6470); stroke-width:2; opacity:.6; transition:opacity var(--fast) var(--ease), stroke-width var(--fast) var(--ease); }
.flow :global(.svelte-flow__edge:hover .svelte-flow__edge-path) { opacity:.9; }
.flow :global(.svelte-flow__edge.feeds .svelte-flow__edge-path) { stroke-width:2.5; opacity:1; }
.flow :global(.svelte-flow__edge.selected .svelte-flow__edge-path) { stroke:var(--accent); stroke-width:2.5; opacity:1; }
.flow :global(.svelte-flow__connection-path) { stroke:var(--drag-color, var(--accent)); stroke-width:2; }
.flow :global(.svelte-flow__selection) { background:var(--accent-soft); border:1px solid var(--accent); border-radius:var(--r-sm); }
.drop-tip { position:fixed; z-index:20; margin:0; padding:4px 8px; transform:translate(12px, -50%); background:#2a1715; border:1px solid #5a2c27; border-radius:var(--r-md); color:#ffb4aa; font-size:12px; pointer-events:none; white-space:nowrap; box-shadow:var(--shadow-float); }
.loading { margin:0; padding:16px; color:var(--muted); }

/* Inspector. */
.inspector { padding:0 16px 24px; }
/* Name, type and actions stay in view while the settings scroll. */
.inspector-head { position:sticky; top:0; z-index:3; margin:0 -16px 12px; padding:12px 16px; background:var(--panel); border-bottom:1px solid var(--line); }
.title-row { display:flex; align-items:center; gap:4px; }
.inspector-head .type { flex:none; width:8px; height:8px; margin:0 4px 0 2px; border-radius:50%; background:var(--type-color); box-shadow:0 0 0 3px color-mix(in srgb, var(--type-color) 18%, transparent); }
.node-title { flex:1; min-width:0; height:32px; margin:0; padding:0 6px; background:transparent; border-color:transparent; font-size:15px; font-weight:600; }
.node-title:hover { background:var(--hover); border-color:transparent; }
.node-title:focus { background:var(--field); border-color:var(--accent); }
.node-actions { display:flex; flex-wrap:wrap; gap:4px; margin-top:8px; }
.node-actions:empty { display:none; }
.node-actions button { height:24px; padding:0 8px; color:var(--text-2); font-size:12px; }
.node-actions button:hover:not(:disabled) { color:var(--text); }
.active-note { display:flex; align-items:center; gap:8px; margin:0 0 4px; color:var(--text-2); }
.active-note::before { content:''; width:6px; height:6px; border-radius:50%; background:var(--ok); box-shadow:0 0 0 3px rgb(111 207 151 / .15); }
.runtime-value { margin:0 0 0 14px; color:var(--muted); font:11px var(--mono); }
.partial-note { margin:8px 0 0; padding:8px 12px; color:var(--warn); background:var(--warn-soft); border:1px solid rgb(224 180 108 / .2); border-radius:var(--r-md); line-height:1.5; }
.inactive-note { padding:8px 12px; color:var(--warn); background:var(--warn-soft); border:1px solid rgb(224 180 108 / .2); border-radius:var(--r-md); line-height:1.5; }
.make-visible { width:100%; height:32px; margin:12px 0 0; padding:0 12px; white-space:normal; color:var(--accent-strong); background:var(--accent-soft); border-color:rgb(91 157 255 / .35); }
.make-visible:hover:not(:disabled) { color:#fff; background:rgb(91 157 255 / .28); border-color:var(--accent); }
.material-target { display:grid; gap:8px; margin-top:16px; padding:12px; background:var(--panel-raised); border:1px solid var(--line); border-radius:var(--r-md); }
.material-target > label { color:var(--text-2); }
.material-target button { height:var(--control-h); }
.variant-picker { display:grid; grid-template-columns:minmax(64px,.85fr) minmax(0,1fr) 60px 20px 20px; align-items:center; column-gap:4px; margin-top:12px; }
.variant-picker select { grid-column:2 / -1; }
.variant-picker label { color:var(--text-2); }
.variant-picker select { width:100%; height:var(--control-h); padding:0 24px 0 8px; }
.material-target select { width:100%; height:var(--control-h); padding:0 24px 0 8px; }
.material-target small { color:var(--muted); font-size:11px; }

h4 { font-size:12px; }
.frame-colors { display:flex; gap:8px; padding:12px 16px 16px; }
.swatch { width:24px; height:24px; min-height:0; padding:0; border-radius:50%; background:var(--swatch); border:2px solid transparent; box-shadow:inset 0 0 0 1px rgb(0 0 0 / .25); }
.swatch:hover:not(:disabled) { background:var(--swatch); border-color:var(--line-strong); }
.swatch.on { border-color:var(--text); }
.transform-controls, .animation-tracks { margin-top:16px; }
.animation-tracks h4 { display:flex; align-items:center; height:28px; margin:0 -16px 4px; padding:0 16px; background:var(--panel-raised); border-top:1px solid var(--line); border-bottom:1px solid var(--line); }
.parameter-group { margin-top:16px; padding-bottom:4px; }
.transform-heading { display:flex; align-items:center; gap:8px; height:28px; margin:0 -16px; padding:0 16px; background:var(--panel-raised); border-top:1px solid var(--line); border-bottom:1px solid var(--line); cursor:pointer; list-style:none; transition:background-color var(--fast) var(--ease); }
.transform-heading:hover { background:var(--hover); }
.transform-heading h4 { font-size:12px; }
.transform-heading::-webkit-details-marker { display:none; }
.transform-heading::before { content:''; flex:none; width:5px; height:5px; margin:0 2px; border-right:1.5px solid var(--muted); border-bottom:1.5px solid var(--muted); transform:rotate(-45deg); transition:transform var(--fast) var(--ease); }
.transform-controls[open] > .transform-heading::before { transform:rotate(45deg); }
.transform-summary { flex:1; color:var(--muted); font:11px var(--mono); white-space:pre; text-align:right; }
.transform-keyed { color:var(--key); font-size:11px; }
.reset-transform { margin-left:auto; height:24px; padding:0 8px; font-size:12px; color:var(--text-2); background:transparent; border-color:transparent; }
.reset-transform:hover:not(:disabled) { border-color:transparent; }
.transform-group { margin-top:12px; }
.transform-label { margin-bottom:4px; color:var(--text-2); }
.transform-axes { display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:4px; }
.axis-cell { display:flex; gap:2px; min-width:0; }
.axis-cell .axis-control { flex:1; }
.axis-control { position:relative; min-width:0; }
.axis-control span { position:absolute; left:8px; top:50%; transform:translateY(-50%); font-size:11px; font-weight:600; pointer-events:none; }
.axis-x { color:#e8908a; } .axis-y { color:#8fd19c; } .axis-z { color:#86aef0; }
.axis-control input { width:100%; min-width:0; height:var(--control-h); padding:0 6px 0 20px; font:11px var(--mono); font-variant-numeric:tabular-nums; }
.keyframe-button { flex:none; display:grid; place-items:center; width:20px; height:var(--control-h); padding:0; color:var(--faint); background:transparent; border:1px solid transparent; border-radius:var(--r-sm); font-size:11px; }
.keyframe-button:hover:not(:disabled) { color:var(--key); background:var(--hover); border-color:transparent; }
.keyframe-button.keyed { color:var(--key); }
.property-filter { display:block; width:100%; height:var(--control-h); margin-top:12px; padding:0 8px 0 28px; background-image:url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Ccircle cx='7' cy='7' r='4.5' fill='none' stroke='%23575b63' stroke-width='1.4'/%3E%3Cpath d='m10.5 10.5 3 3' stroke='%23575b63' stroke-width='1.4' stroke-linecap='round'/%3E%3C/svg%3E"); background-repeat:no-repeat; background-position:8px center; background-size:14px; }
/* Group names sit on a band that runs to both edges of the inspector. */
.parameter-group h4 { display:flex; align-items:center; height:28px; margin:0 -16px 4px; padding:0 16px; color:var(--text); background:var(--panel-raised); border-top:1px solid var(--line); border-bottom:1px solid var(--line); }
/* One setting, one row: name, slider, value, reset, key. */
.parameter { display:grid; grid-template-columns:minmax(64px,.85fr) minmax(0,1fr) 60px 20px 20px; grid-template-areas:"label control value reset key"; align-items:center; column-gap:4px; row-gap:4px; min-height:30px; }
.parameter > label:first-child { grid-area:label; min-width:0; padding:4px 0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; color:var(--text-2); transition:color var(--fast) var(--ease); }
.parameter > .exact-label, .parameter > .driven-value { grid-area:value; }
.parameter > .reset-property { grid-area:reset; }
.parameter > .keyframe-button { grid-area:key; }
.parameter > .driver { grid-column:2 / -1; grid-row:2; }
.parameter > .property-check { grid-area:control; justify-self:start; margin:0; }
.parameter > select, .parameter > :global(.color-field), .parameter > .import-media { grid-column:2 / 4; grid-row:1; }
.parameter > .property-text { grid-column:1 / -1; }
.parameter > .project-number { grid-column:2 / 4; grid-row:1; width:100%; font-family:var(--mono); text-align:right; }
.parameter > select.project-wide { grid-column:2 / -1; }
.parameter > .project-number + .parameter-unit { grid-area:reset; color:var(--muted); }
.project-head .type { background:var(--accent); box-shadow:0 0 0 3px var(--accent-soft); }
.parameter > span:empty { display:none; }
.parameter > label.scrubbable, .exact-label input, .axis-control input { cursor:ew-resize; }
.parameter > label.scrubbable { user-select:none; touch-action:none; }
.parameter > label.scrubbable:hover, :global(.scrubbing) { color:var(--accent-strong); }
.exact-label input:focus, .axis-control input:focus { cursor:text; }
.parameter-unit { margin-left:4px; color:var(--muted); font-size:11px; }
.exact-label { display:block; min-width:0; }
.exact-label input { width:100%; height:24px; padding:0 6px; font:11px var(--mono); font-variant-numeric:tabular-nums; text-align:right; }
.reset-property { display:grid; place-items:center; width:20px; height:24px; padding:0; background:transparent; border-color:transparent; color:var(--faint); font-size:12px; }
.reset-property:hover:not(:disabled) { color:var(--text); background:var(--hover); border-color:transparent; }
.parameter input[type="range"] { grid-area:control; width:100%; min-width:0; margin:0; }
.parameter select { width:100%; height:24px; padding:0 22px 0 8px; }
.driven-value { font:11px var(--mono); font-variant-numeric:tabular-nums; color:var(--text); text-align:right; }
.driver { display:flex; align-items:center; gap:8px; width:100%; height:24px; padding:0 8px; text-align:left; background:var(--field); border-color:var(--line-strong); border-radius:var(--r-sm); color:var(--text-2); }
.driver i { width:6px; height:6px; border-radius:50%; background:#b6c3ce; }
.driver:hover:not(:disabled) { color:var(--text); }
.property-text { width:100%; padding:6px 8px; resize:vertical; font:12px var(--sans); }
.import-media { display:grid; place-items:center; height:24px; padding:0 8px; color:var(--text-2); background:var(--panel-raised); border:1px solid var(--line-strong); border-radius:var(--r-md); cursor:pointer; transition:background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
.import-media:hover { color:var(--text); background:var(--hover); }
.import-media input { display:none; }
.signal-readout { display:flex; align-items:center; gap:8px; margin-top:12px; padding:8px 12px; background:var(--field); border:1px solid var(--line); border-radius:var(--r-md); }
.signal-readout span { color:var(--muted); }
.signal-readout output { flex:1; font:13px var(--mono); font-variant-numeric:tabular-nums; text-align:right; }
.signal-readout button { height:24px; padding:0 10px; }
.signal-readout button[aria-pressed="true"] { color:var(--accent-strong); border-color:var(--accent); }

/* Floating pickers. */
.picker-backdrop { position:fixed; inset:0; z-index:40; }
.param-picker { position:fixed; width:232px; max-height:300px; display:grid; grid-template-rows:auto minmax(0,1fr); background:var(--panel-raised); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:var(--shadow-float); overflow:hidden; animation:pop var(--fast) var(--ease); }
.param-picker input { margin:8px; height:var(--control-h); padding:0 8px; }
.picker-options { overflow:auto; padding:0 4px 4px; }
.picker-options button { display:flex; justify-content:space-between; align-items:center; gap:8px; width:100%; height:var(--control-h); padding:0 8px; text-align:left; background:transparent; border-color:transparent; }
.picker-options button:hover, .picker-options button:focus-visible { background:var(--hover); border-color:transparent; }
.picker-options small { color:var(--muted); font-size:11px; }

.animation-track { display:flex; flex-wrap:wrap; align-items:center; gap:4px; margin:12px 0; }
.animation-track strong { flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; color:var(--text-2); font-weight:500; }
.animation-track select { height:24px; padding:0 22px 0 6px; font-size:11px; }
.animation-track > button { display:grid; place-items:center; width:24px; height:24px; padding:0; color:var(--muted); background:transparent; border-color:transparent; }
.animation-track > button:hover:not(:disabled) { color:var(--text); border-color:transparent; }
.animation-keys { flex-basis:100%; display:flex; flex-wrap:wrap; gap:4px; }
.animation-key { display:inline-flex; border:1px solid rgb(232 189 120 / .25); border-radius:var(--r-sm); background:rgb(232 189 120 / .08); overflow:hidden; }
.animation-key button { height:22px; padding:0 6px; color:var(--key); background:transparent; border:0; border-radius:0; font:11px var(--mono); }
.animation-key .key-remove { padding:0 6px; border-left:1px solid rgb(232 189 120 / .2); color:rgb(232 189 120 / .7); }
.animation-key button:hover:not(:disabled) { background:rgb(232 189 120 / .16); color:#f3d6a4; }
.actions { margin-top:24px; }
.danger { height:var(--control-h); color:var(--danger); background:transparent; border-color:var(--line-strong); }
.danger:hover:not(:disabled) { color:#fff; background:var(--danger-soft); border-color:var(--danger); }
.inspector > .empty { display:grid; place-items:center; height:100%; margin:0; color:var(--muted); text-align:center; }

.command-backdrop { position:fixed; inset:0; z-index:999; display:grid; place-items:start center; padding-top:min(15vh,128px); background:rgb(0 0 0 / .5); animation:fade var(--fast) var(--ease); }
.command-dialog { position:static; display:grid; gap:4px; width:min(440px,calc(100vw - 32px)); margin:0; padding:8px; background:var(--panel-raised); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:0 24px 80px rgb(0 0 0 / .6), 0 0 0 1px rgb(255 255 255 / .04); color:var(--text); animation:pop 160ms var(--ease); }
.command-search { width:100%; height:40px; margin-bottom:4px; padding:0 12px; font-size:13px; background:var(--field); }
.command-options { display:grid; gap:0; max-height:380px; overflow:auto; }
.command-options button { display:flex; justify-content:space-between; align-items:center; height:32px; padding:0 12px; text-align:left; background:transparent; border-color:transparent; font-size:13px; }
.command-options button:hover, .command-options button:focus-visible, .command-options button.active { background:var(--hover); border-color:transparent; }
.command-options button.active { background:var(--accent-soft); }
.command-empty { margin:0; padding:8px 12px; color:var(--muted); }
.command-options small { color:var(--muted); font-size:11px; }
@keyframes pop { from { opacity:0; transform:translateY(-4px) scale(.98); } }
@keyframes fade { from { opacity:0; } }

/* Play: the viewport alone. */
/* Hidden children leave the grid, so the body becomes its only row. */
.graph-workspace.suspended { grid-template-rows:minmax(0,1fr); }
.graph-workspace.suspended .bar, .suspended .palette, .suspended .inspector, .suspended .pane-divider, .suspended .flow { display:none; }
.suspended .body { grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr); }
.suspended .center.with-viewport { grid-template-rows:minmax(0,1fr); }

@media (max-width:1000px) {
  .body { grid-template-columns:160px 1px minmax(0,1fr) 1px 260px; }
  .flow :global(.svelte-flow__minimap) { display:none; }
}
@media (max-width:700px) {
  .body { grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr) auto; }
  .palette, .pane-divider { display:none; }
  .body:has(.node-title) { grid-template-rows:minmax(0,1fr) minmax(0,45%); }
  .inspector { border-top:1px solid var(--line); }
  .inspector:not(:has(.node-title)) { display:none; }
  .bar .name { display:none; }
}
</style>
