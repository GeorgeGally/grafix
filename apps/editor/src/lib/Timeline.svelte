<script lang="ts">
  // Every animated setting of the composition at once: one row per node,
  // one lane per keyed setting, a ruler you can scrub and a curve view
  // that shows and edits a setting's value over time. Edits go to the
  // graph editor as events, so the document keeps one owner and every
  // edit is one undo step.
  import { engine } from './engine';
  import { PORT_COLORS, type AnimationTrack, type GraphDocument, type NodeSpec } from './graph-types';
  import { nodeTitle, paramLabel } from './labels';
  import { editTrack, roundTime, sampleTrack, valueRange } from './animation';

  let { document = null, selected = null, seconds = 0, duration, onseek }: {
    document?: GraphDocument | null;
    selected?: string | null;
    seconds?: number;
    duration: number;
    onseek: (seconds: number) => void;
  } = $props();

  const PAD = 10;
  const ROW = 24;

  let catalog = $state<NodeSpec[]>([]);
  $effect(() => {
    if (!document || catalog.length) return;
    try { catalog = engine.graphSchema(); } catch { /* engine not ready yet */ }
  });
  const specOf = (type: string) => catalog.find((spec) => spec.type_id === type);

  let mode = $state<'keys' | 'curves'>('keys');
  let collapsed = $state<string[]>([]);
  let focus = $state<{ node: string; parameter: string } | null>(null);
  let width = $state(0);
  let bodyHeight = $state(0);

  type Row =
    | { kind: 'node'; node: string; title: string; color: string; times: number[] }
    | { kind: 'track'; node: string; track: AnimationTrack; label: string };

  // Nodes in graph order, each followed by its keyed settings.
  const rows = $derived.by(() => {
    const out: Row[] = [];
    const tracks = document?.tracks ?? [];
    for (const node of document?.nodes ?? []) {
      const own = tracks.filter((track) => track.node === node.id);
      if (!own.length) continue;
      const spec = specOf(node.type);
      const times: number[] = [];
      for (const track of own) {
        for (const key of track.keys) {
          if (!times.some((time) => Math.abs(time - key.time) < 0.005)) times.push(key.time);
        }
      }
      out.push({
        kind: 'node', node: node.id, title: nodeTitle(node, spec),
        color: PORT_COLORS[spec?.outputs[0]?.data_type as keyof typeof PORT_COLORS] ?? 'var(--faint)',
        times: times.sort((a, b) => a - b),
      });
      if (collapsed.includes(node.id)) continue;
      for (const track of own) {
        out.push({ kind: 'track', node: node.id, track, label: paramLabel(node.type, track.parameter) });
      }
    }
    return out;
  });

  // The curve view shows the focused setting, else the selected node's first.
  const curve = $derived.by(() => {
    const tracks = document?.tracks ?? [];
    const found = (focus && tracks.find((t) => t.node === focus!.node && t.parameter === focus!.parameter))
      ?? tracks.find((t) => t.node === selected) ?? tracks[0];
    if (!found) return null;
    const node = document?.nodes.find((n) => n.id === found.node);
    return { track: found, label: paramLabel(node?.type ?? '', found.parameter) };
  });
  const isFocused = (node: string, parameter: string) =>
    curve?.track.node === node && curve.track.parameter === parameter;

  // Time on the lanes.
  const span = $derived(Math.max(duration, 0.01));
  const xOf = (time: number) => PAD + (Math.min(time, span) / span) * Math.max(1, width - PAD * 2);
  function timeAt(clientX: number, box: DOMRect): number {
    const share = (clientX - box.left - PAD) / Math.max(1, box.width - PAD * 2);
    return roundTime(Math.min(duration, Math.max(0, share * duration)));
  }
  const ticks = $derived.by(() => {
    const perSecond = Math.max(1, width - PAD * 2) / span;
    const major = [0.25, 0.5, 1, 2, 5, 10, 20, 30].find((step) => step * perSecond >= 56) ?? 60;
    const minor = major * perSecond >= 80 ? major / 4 : major / 2;
    const out: { time: number; major: boolean }[] = [];
    for (let i = 0; i * minor <= span + 1e-6; i++) {
      const time = i * minor;
      out.push({ time, major: Math.abs(time / major - Math.round(time / major)) < 1e-6 });
    }
    return out;
  });

  // Scrubbing the ruler or an empty stretch of lane. The pointer is only
  // captured once it moves, so a double-click still reaches the lane under it.
  let scrubbing: number | null = null;
  function scrubDown(event: PointerEvent) {
    if (event.button !== 0) return;
    scrubbing = event.pointerId;
    onseek(timeAt(event.clientX, lanesBox()));
  }
  function scrubMove(event: PointerEvent) {
    if (scrubbing !== event.pointerId) return;
    if (!(event.buttons & 1)) { scrubbing = null; return; }
    const target = event.currentTarget as HTMLElement;
    if (!target.hasPointerCapture(event.pointerId)) target.setPointerCapture(event.pointerId);
    onseek(timeAt(event.clientX, lanesBox()));
  }
  function scrubUp(event: PointerEvent) { if (scrubbing === event.pointerId) scrubbing = null; }
  let lanes = $state<HTMLDivElement | undefined>(undefined);
  const lanesBox = () => lanes!.getBoundingClientRect();

  // Dragging a key: along time in the lanes, along time and value in curves.
  type Drag = {
    node: string; parameter: string | null; from: number; value: number;
    at: number; to: number; pointer: number; x: number; y: number; moved: boolean;
    range?: { low: number; high: number };
  };
  let drag = $state<Drag | null>(null);
  function keyDown(event: PointerEvent, node: string, parameter: string | null, time: number, value = 0) {
    if (event.button !== 0) return;
    event.stopPropagation();
    event.preventDefault();
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
    if (parameter) focus = { node, parameter };
    const track = parameter ? document?.tracks?.find((t) => t.node === node && t.parameter === parameter) : undefined;
    drag = { node, parameter, from: time, value, at: time, to: value, pointer: event.pointerId,
      x: event.clientX, y: event.clientY, moved: false, range: track && mode === 'curves' ? valueRange(track) : undefined };
  }
  function keyMove(event: PointerEvent) {
    if (!drag || drag.pointer !== event.pointerId) return;
    if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) > 3) drag.moved = true;
    if (!drag.moved) return;
    drag.at = timeAt(event.clientX, lanesBox());
    if (drag.range) drag.to = valueAt(event.clientY, drag.range);
  }
  function keyUp(event: PointerEvent) {
    if (!drag || drag.pointer !== event.pointerId) return;
    const { node, parameter, from, at, to, moved, range } = drag;
    drag = null;
    if (!moved) { onseek(from); return; }
    if (!parameter) {
      if (Math.abs(at - from) >= 0.005)
        window.dispatchEvent(new CustomEvent('grafix:key-edit', { detail: { node, from, to: at } }));
      return;
    }
    editTrack({ node, parameter, op: 'move', time: from, to: range ? { time: at, value: to } : { time: at } });
  }
  function keyKey(event: KeyboardEvent, node: string, parameter: string | null, time: number) {
    const remove = event.key === 'Delete' || event.key === 'Backspace';
    const nudge = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0;
    if (!remove && !nudge) return;
    event.preventDefault();
    event.stopPropagation();
    const to = remove ? null : roundTime(Math.min(duration, Math.max(0, time + nudge * (event.shiftKey ? 1 : 0.1))));
    if (!parameter) {
      window.dispatchEvent(new CustomEvent('grafix:key-edit', { detail: { node, from: time, to } }));
    } else if (to === null) {
      editTrack({ node, parameter, op: 'remove', time });
    } else {
      editTrack({ node, parameter, op: 'move', time, to: { time: to } });
    }
  }
  function addKey(event: MouseEvent, track: AnimationTrack) {
    const time = timeAt(event.clientX, lanesBox());
    editTrack({ node: track.node, parameter: track.parameter, op: 'add', time, value: sampleTrack(track, time) ?? 0 });
  }
  function selectNode(id: string) {
    window.dispatchEvent(new CustomEvent('grafix:viewport-select', { detail: id }));
  }
  function toggle(id: string) {
    collapsed = collapsed.includes(id) ? collapsed.filter((n) => n !== id) : [...collapsed, id];
  }
  const keyTime = (node: string, parameter: string | null, time: number) =>
    drag && drag.moved && drag.node === node && drag.parameter === parameter && drag.from === time ? drag.at : time;

  // The curve view.
  const PADY = 14;
  const graphHeight = $derived(Math.max(80, bodyHeight));
  function valueAt(clientY: number, range: { low: number; high: number }): number {
    const box = lanesBox();
    const share = (clientY - box.top - PADY) / Math.max(1, graphHeight - PADY * 2);
    return range.high - share * (range.high - range.low);
  }
  const curveView = $derived.by(() => {
    if (!curve || mode !== 'curves' || width <= 0) return null;
    const live = drag && drag.moved && drag.parameter === curve.track.parameter && drag.node === curve.track.node ? drag : null;
    const keys = curve.track.keys
      .map((key) => live && key.time === live.from ? { time: live.at, value: live.range ? live.to : key.value, from: key.time } : { ...key, from: key.time })
      .filter((key, _, all) => !live || key.from === live.from || Math.abs(key.time - live.at) >= 0.005)
      .sort((a, b) => a.time - b.time);
    const shown = { ...curve.track, keys };
    const range = live?.range ?? valueRange(curve.track);
    const yOf = (value: number) => PADY + ((range.high - value) / (range.high - range.low)) * (graphHeight - PADY * 2);
    let path = '';
    const step = 2;
    for (let x = PAD; x <= width - PAD + 0.5; x += step) {
      const time = ((x - PAD) / Math.max(1, width - PAD * 2)) * span;
      const y = yOf(sampleTrack(shown, time) ?? 0);
      path += (path ? 'L' : 'M') + x.toFixed(1) + ',' + y.toFixed(1);
    }
    const grid = [0, 0.25, 0.5, 0.75, 1].map((share) => {
      const value = range.high - share * (range.high - range.low);
      return { y: yOf(value), value };
    });
    return { keys, path, grid, yOf };
  });
  const fmt = (value: number) => Math.abs(value) >= 100 ? value.toFixed(0) : Math.abs(value) >= 10 ? value.toFixed(1) : value.toFixed(2);
</script>

<section class="timeline" aria-label="Timeline">
  <div class="bar">
    <div class="modes" role="group" aria-label="Timeline view">
      <button class:on={mode === 'keys'} aria-pressed={mode === 'keys'} onclick={() => (mode = 'keys')}>Keys</button>
      <button class:on={mode === 'curves'} aria-pressed={mode === 'curves'} onclick={() => (mode = 'curves')}>Curves</button>
    </div>
  </div>
  <div class="ruler" role="slider" tabindex="-1" aria-label="Timeline ruler" aria-valuemin={0} aria-valuemax={duration}
    aria-valuenow={seconds} bind:clientWidth={width}
    onpointerdown={scrubDown} onpointermove={scrubMove} onpointerup={scrubUp} onpointercancel={scrubUp}>
    {#each ticks as tick (tick.time)}
      <i class="tick" class:major={tick.major} style:left={xOf(tick.time) + 'px'}></i>
      {#if tick.major && xOf(tick.time) < width - 28}<span class="tick-label" style:left={xOf(tick.time) + 'px'}>{+tick.time.toFixed(2)}s</span>{/if}
    {/each}
    <i class="head" style:left={xOf(seconds) + 'px'}></i>
  </div>

  <div class="body" bind:clientHeight={bodyHeight}>
    <div class="heads">
      {#each rows as row (row.kind + row.node + (row.kind === 'track' ? row.track.parameter : ''))}
        {#if row.kind === 'node'}
          <div class="row node-row" class:selected={row.node === selected}>
            <button class="chevron" aria-label={(collapsed.includes(row.node) ? 'Show ' : 'Hide ') + row.title + ' settings'}
              aria-expanded={!collapsed.includes(row.node)} onclick={() => toggle(row.node)}>
              <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true"><path d="M4 3l3 3-3 3"/></svg>
            </button>
            <button class="node-name" style:--type-color={row.color} onclick={() => selectNode(row.node)}>
              <i class="dot"></i>{row.title}
            </button>
          </div>
        {:else}
          <div class="row track-row" class:focused={mode === 'curves' && isFocused(row.node, row.track.parameter)}>
            <button class="track-name" onclick={() => { focus = { node: row.node, parameter: row.track.parameter }; }}>
              {row.label}
            </button>
            <select aria-label={'Easing of ' + row.label} value={row.track.interpolation || 'linear'}
              onchange={(event) => editTrack({ node: row.node, parameter: row.track.parameter, op: 'interpolation',
                interpolation: event.currentTarget.value as AnimationTrack['interpolation'] })}>
              <option value="linear">Linear</option>
              <option value="smooth">Smooth</option>
              <option value="step">Step</option>
            </select>
          </div>
        {/if}
      {:else}
        <p class="empty">No keys</p>
      {/each}
    </div>

    <div class="lanes" bind:this={lanes} class:curves={mode === 'curves'}
      style:height={mode === 'curves' ? graphHeight + 'px' : null}
      role="presentation" onpointerdown={scrubDown} onpointermove={scrubMove} onpointerup={scrubUp} onpointercancel={scrubUp}>
      {#if mode === 'keys'}
        {#each rows as row (row.kind + row.node + (row.kind === 'track' ? row.track.parameter : ''))}
          {#if row.kind === 'node'}
            <div class="lane node-lane" class:selected={row.node === selected} role="group" aria-label={row.title + ' keys'}>
              {#each row.times as time (time)}
                <button class="key summary" class:dragging={drag?.node === row.node && drag.parameter === null && drag.from === time}
                  style:left={xOf(keyTime(row.node, null, time)) + 'px'}
                  aria-label={row.title + ' key at ' + time.toFixed(2) + ' seconds'} title={time.toFixed(2) + 's'}
                  onpointerdown={(event) => keyDown(event, row.node, null, time)}
                  onpointermove={keyMove} onpointerup={keyUp} onpointercancel={() => (drag = null)}
                  onkeydown={(event) => keyKey(event, row.node, null, time)}></button>
              {/each}
            </div>
          {:else}
            {@const keys = row.track.keys}
            <div class="lane track-lane" role="group" aria-label={row.label + ' keys'}
              ondblclick={(event) => addKey(event, row.track)}>
              {#each keys.slice(1) as key, i (key.time)}
                <i class={'span ' + (row.track.interpolation || 'linear')}
                  style:left={xOf(keys[i].time) + 'px'} style:width={Math.max(0, xOf(key.time) - xOf(keys[i].time)) + 'px'}></i>
              {/each}
              {#each keys as key (key.time)}
                <button class="key" class:dragging={drag?.node === row.node && drag.parameter === row.track.parameter && drag.from === key.time}
                  style:left={xOf(keyTime(row.node, row.track.parameter, key.time)) + 'px'}
                  aria-label={row.label + ' key at ' + key.time.toFixed(2) + ' seconds'}
                  title={key.time.toFixed(2) + 's · ' + fmt(key.value)}
                  onpointerdown={(event) => keyDown(event, row.node, row.track.parameter, key.time, key.value)}
                  onpointermove={keyMove} onpointerup={keyUp} onpointercancel={() => (drag = null)}
                  ondblclick={(event) => event.stopPropagation()}
                  onkeydown={(event) => keyKey(event, row.node, row.track.parameter, key.time)}></button>
              {/each}
            </div>
          {/if}
        {/each}
      {:else if curveView && curve}
        <svg class="graph" width={width} height={graphHeight} role="group" aria-label={'Curve of ' + curve.label}
          ondblclick={(event) => {
            const time = timeAt(event.clientX, lanesBox());
            editTrack({ node: curve.track.node, parameter: curve.track.parameter, op: 'add', time,
              value: valueAt(event.clientY, valueRange(curve.track)) });
          }}>
          {#each curveView.grid as line (line.y)}
            <line class="grid" x1={PAD} x2={width - PAD} y1={line.y} y2={line.y}/>
            <text class="grid-label" x={PAD + 14} y={line.y - 4}>{fmt(line.value)}</text>
          {/each}
          <path class="curve" d={curveView.path}/>
          {#each curveView.keys as key (key.from)}
            {@const active = drag?.node === curve.track.node && drag.parameter === curve.track.parameter && drag.from === key.from}
            <circle class="point" class:dragging={active} cx={xOf(key.time)} cy={curveView.yOf(key.value)} r="5"
              role="button" tabindex="0" aria-label={curve.label + ' key at ' + key.from.toFixed(2) + ' seconds'}
              onpointerdown={(event) => keyDown(event, curve.track.node, curve.track.parameter, key.from, key.value)}
              onpointermove={keyMove} onpointerup={keyUp} onpointercancel={() => (drag = null)}
              ondblclick={(event) => event.stopPropagation()}
              onkeydown={(event) => keyKey(event, curve.track.node, curve.track.parameter, key.from)}/>
            {#if active && drag?.moved}
              <text class="readout" x={xOf(key.time) + 9} y={curveView.yOf(key.value) - 9}>{key.time.toFixed(2)}s · {fmt(key.value)}</text>
            {/if}
          {/each}
        </svg>
      {/if}
      <i class="head" style:left={xOf(seconds) + 'px'}></i>
    </div>
  </div>
</section>

<style>
  .timeline {
    --head-width: 216px;
    display: grid; grid-template-columns: var(--head-width) minmax(0, 1fr); grid-template-rows: 28px minmax(0, 1fr);
    min-height: 0; height: 100%; background: var(--canvas); border-top: 1px solid var(--line); user-select: none;
  }
  .bar { display: flex; align-items: center; gap: 8px; padding: 0 8px; min-width: 0; background: var(--panel); border-right: 1px solid var(--line); border-bottom: 1px solid var(--line); }
  .modes { display: flex; gap: 2px; padding: 2px; background: var(--field); border-radius: var(--r-md); }
  .modes button { height: 20px; min-height: 0; padding: 0 8px; border: 0; border-radius: var(--r-sm); background: transparent; color: var(--muted); font-size: 11px; }
  .modes button:hover:not(:disabled) { color: var(--text); background: var(--hover); }
  .modes button.on { color: var(--text); background: var(--active); }

  .ruler { position: relative; overflow: hidden; background: var(--panel); border-bottom: 1px solid var(--line); cursor: ew-resize; touch-action: none; }
  .tick { position: absolute; bottom: 0; width: 1px; height: 4px; background: var(--line-strong); }
  .tick.major { height: 8px; background: var(--faint); }
  .tick-label { position: absolute; top: 4px; padding-left: 4px; color: var(--muted); font: 10px var(--mono); font-variant-numeric: tabular-nums; pointer-events: none; }
  .head { position: absolute; top: 0; bottom: 0; width: 1px; margin-left: -0.5px; background: var(--accent); pointer-events: none; z-index: 2; }
  .ruler .head::before { content: ''; position: absolute; top: 0; left: -4px; width: 9px; height: 7px; background: var(--accent); clip-path: polygon(0 0, 100% 0, 50% 100%); }

  .body { grid-column: 1 / -1; display: grid; grid-template-columns: var(--head-width) minmax(0, 1fr); min-height: 0; overflow-y: auto; overflow-x: hidden; }
  .heads { background: var(--panel); border-right: 1px solid var(--line); min-height: 100%; }
  .row { display: flex; align-items: center; gap: 4px; height: 24px; padding: 0 8px 0 4px; border-bottom: 1px solid var(--line); }
  .row button { min-height: 0; border: 0; background: transparent; }
  .node-row { background: var(--panel-raised); }
  .node-row.selected { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent); }
  .chevron { display: grid; place-items: center; width: 18px; height: 18px; padding: 0; color: var(--muted); border-radius: var(--r-sm); }
  .chevron svg { fill: none; stroke: currentColor; stroke-width: 1.5; transition: transform var(--fast) var(--ease); }
  .chevron[aria-expanded="true"] svg { transform: rotate(90deg); }
  .chevron:hover:not(:disabled) { color: var(--text); background: var(--hover); }
  .node-name { display: flex; align-items: center; gap: 6px; min-width: 0; height: 20px; padding: 0 4px; color: var(--text); font-size: 12px; font-weight: 600; border-radius: var(--r-sm); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .node-name:hover:not(:disabled) { background: var(--hover); }
  .dot { flex: none; width: 6px; height: 6px; border-radius: 50%; background: var(--type-color); }
  .track-row { padding-left: 26px; }
  .track-row.focused { background: var(--accent-soft); }
  .track-name { flex: 1; min-width: 0; height: 20px; padding: 0 4px; text-align: left; color: var(--text-2); font-size: 12px; border-radius: var(--r-sm); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .track-name:hover:not(:disabled) { color: var(--text); background: var(--hover); }
  .track-row select { flex: none; width: 76px; height: 20px; min-height: 0; padding: 0 18px 0 6px; font-size: 11px; background-position: right 4px center; }
  .empty { margin: 0; padding: 8px 12px; color: var(--faint); font-size: 12px; }

  .lanes { position: relative; min-height: 100%; touch-action: none; cursor: ew-resize; }
  .lanes.curves { position: sticky; top: 0; align-self: start; min-height: 0; cursor: crosshair; }
  .lane { position: relative; height: 24px; border-bottom: 1px solid var(--line); }
  .node-lane { background: rgb(255 255 255 / 0.02); }
  .node-lane.selected { background: color-mix(in srgb, var(--accent) 6%, transparent); }
  .span { position: absolute; top: 11px; height: 2px; background: color-mix(in srgb, var(--key) 40%, transparent); pointer-events: none; }
  .span.step { top: 8px; height: 6px; background: transparent; border-top: 2px solid color-mix(in srgb, var(--key) 40%, transparent); border-right: 2px solid color-mix(in srgb, var(--key) 40%, transparent); }
  .span.smooth { border-radius: 2px; background: linear-gradient(to right, color-mix(in srgb, var(--key) 15%, transparent), color-mix(in srgb, var(--key) 55%, transparent), color-mix(in srgb, var(--key) 15%, transparent)); }
  .key {
    position: absolute; top: 50%; width: 10px; height: 10px; min-height: 0; padding: 0; margin: 0;
    transform: translate(-50%, -50%) rotate(45deg);
    background: var(--key); border: 1.5px solid #141518; border-radius: 2px;
    cursor: ew-resize; touch-action: none; z-index: 1;
    transition: background-color var(--fast) var(--ease), box-shadow var(--fast) var(--ease);
  }
  .key.summary { width: 8px; height: 8px; background: var(--text-2); }
  .key:hover:not(:disabled), .key:focus-visible, .key.dragging { background: #f6d7a3; outline: none; box-shadow: 0 0 0 3px rgb(232 189 120 / 0.3); }

  .graph { position: absolute; inset: 0; overflow: visible; }
  .grid { stroke: var(--line); stroke-width: 1; }
  .grid-label { fill: var(--faint); font: 10px var(--mono); }
  .curve { fill: none; stroke: var(--key); stroke-width: 1.75; stroke-linejoin: round; }
  .point { fill: var(--key); stroke: #141518; stroke-width: 1.5; cursor: move; transition: r var(--fast) var(--ease); }
  .point:hover, .point:focus-visible, .point.dragging { r: 6.5; fill: #f6d7a3; outline: none; }
  .readout { fill: var(--text); font: 11px var(--mono); paint-order: stroke; stroke: var(--canvas); stroke-width: 3px; pointer-events: none; }
</style>
