<script lang="ts">
  import { Handle, Position, useUpdateNodeInternals, type NodeProps } from '@xyflow/svelte';
  import { PORT_COLORS, type GraphCardData, type PortType } from './graph-types';
  import { accepts, cableDrag } from './connection-drag.svelte';
  import { attachPreview, PREVIEW_GAP, previewExtra, previewKind, previewStrip, staticPreview, type PreviewKind, type TextureSource } from './previews';

  let { id, data, selected = false }: NodeProps = $props();
  const spec = $derived((data as GraphCardData).spec);
  const execution = $derived((data as GraphCardData).execution);
  const label = $derived((data as GraphCardData).label || spec.title);
  // A folded card is only its title bar; every socket sits on its edge.
  const collapsed = $derived(!!(data as GraphCardData).collapsed);
  const toggle = $derived((data as GraphCardData).toggle);
  // Sockets move when the card folds: tell the flow, but not on first draw,
  // which it measures itself (an early update would cancel its first fit).
  const updateInternals = useUpdateNodeInternals();
  let wasCollapsed: boolean | undefined;
  $effect(() => {
    if (wasCollapsed !== undefined && wasCollapsed !== collapsed) updateInternals(id);
    wasCollapsed = collapsed;
  });
  // Every number parameter is also a socket; the ones a modifier drives
  // show on the card so their cables have somewhere to land.
  const driven = $derived((data as GraphCardData).driven ?? []);
  const rows = $derived(Math.max(spec.inputs.length + driven.length, spec.outputs.length, 1));
  const humanize = (name: string) => {
    const words = name.replaceAll('_', ' ');
    return words.charAt(0).toUpperCase() + words.slice(1);
  };
  // Live is the normal state, so it carries no badge. Only exceptions speak;
  // a bypassed card says it by its dashed, dimmed look.
  const status = $derived(
    !execution || execution.state === 'active' || execution.state === 'bypassed' ? null
      : execution.state === 'partial' ? 'Approximate'
      : execution.state === 'inactive' ? 'Not connected'
      : execution.state[0].toUpperCase() + execution.state.slice(1),
  );
  const params = $derived((data as GraphCardData).params ?? {});
  const kind = $derived(previewKind(spec.type_id, spec));
  const texture = $derived(((data as GraphCardData).texture as TextureSource | undefined) ?? null);
  const still = $derived(kind && !texture ? staticPreview(spec.type_id, params) : null);
  function preview(canvas: HTMLCanvasElement, options: { kind: PreviewKind; id: string }) {
    let detach = attachPreview(canvas, options.kind, options.id, () => params, () => texture);
    return {
      update(next: { kind: PreviewKind; id: string }) {
        detach();
        detach = attachPreview(canvas, next.kind, next.id, () => params, () => texture);
      },
      destroy: () => detach(),
    };
  }
  const HEAD = 36;
  const ROW = 24;
  const handleStyle = (i: number, color: string, side: 'left' | 'right') =>
    `top:${collapsed ? HEAD / 2 : HEAD + 6 + i * ROW + ROW / 2}px; ${side}:-6px; background:${color}; --port-color:${color};`;
  // While a cable is dragged, sockets that would take it light up and the
  // rest step back.
  const fit = (side: 'source' | 'target', type: PortType) => {
    const drag = cableDrag.current;
    if (!drag) return '';
    return accepts(drag, id, side, type) ? 'accepts' : 'refuses';
  };
</script>

<div class="node" class:selected class:collapsed class:inactive={execution?.state === 'inactive'}
  class:bypassed={!!(data as GraphCardData).bypassed}
  class:partial={execution?.state === 'partial'} style:--rows={rows}
  style:--preview={(collapsed ? 0 : previewExtra(spec.type_id, spec)) + 'px'}
  style:--type-color={PORT_COLORS[spec.outputs[0]?.data_type] ?? 'var(--faint)'}
  title={execution?.message}>
  <div class="head">
    <i class="type" aria-hidden="true"></i>
    <strong>{label}</strong>
    {#if status}<small class="status">{status}</small>{/if}
    {#if toggle}
      <button type="button" class="fold nodrag" aria-label={(collapsed ? 'Unfold ' : 'Fold ') + label}
        aria-expanded={!collapsed} title={collapsed ? 'Unfold' : 'Fold'}
        onclick={(event) => { event.stopPropagation(); toggle(); }}>
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true"><path d="M3 4.5l3 3 3-3"/></svg>
      </button>
    {/if}
  </div>
  <div class="ports">
    <div>
      {#each spec.inputs as input, i (input.name)}
        <div class="port">
          <Handle type="target" id={input.name} position={Position.Left}
            class={fit('target', input.data_type)}
            style={handleStyle(i, PORT_COLORS[input.data_type] ?? '#b6c3ce', 'left')}/>
          <span>{humanize(input.name)}</span>
        </div>
      {/each}
      {#each driven as param, i (param)}
        <div class="port driven">
          <Handle type="target" id={param} position={Position.Left}
            style={handleStyle(spec.inputs.length + i, PORT_COLORS.float, 'left')}/>
          <span>{humanize(param)}</span>
        </div>
      {/each}
    </div>
    <div>
      {#each spec.outputs as output, i (output.name)}
        <div class="port output">
          <span>{humanize(output.name)}</span>
          <Handle type="source" id={output.name} position={Position.Right}
            class={fit('source', output.data_type)}
            style={handleStyle(i, PORT_COLORS[output.data_type] ?? '#b6c3ce', 'right')}/>
        </div>
      {/each}
    </div>
  </div>
  {#if kind && !collapsed}
    <div class="preview {kind}" style:height={previewStrip(kind) + 'px'} style:margin-bottom={PREVIEW_GAP + 'px'}
      data-testid="card-preview">
      {#if kind === 'material' && !texture}
        <span class="ball" style:background={still}></span>
      {:else if kind === 'sky'}
        <span class="sky" style:background={still}></span>
      {:else}
        <canvas use:preview={{ kind, id }}></canvas>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* Geometry (36px head, 24px rows, 6px padding) matches wiring.ts cardHeight. */
  .node {
    width: 196px;
    min-height: calc(36px + var(--rows) * 24px + 12px + var(--preview, 0px));
    background: #18191d;
    border: 1px solid #2a2c33;
    border-radius: var(--r-md);
    box-shadow: 0 1px 0 rgb(255 255 255 / 0.03) inset, 0 6px 18px rgb(0 0 0 / 0.35);
    color: var(--text);
    font: 11px/1.3 var(--sans);
    transition: border-color var(--fast) var(--ease), box-shadow var(--fast) var(--ease), opacity var(--fast) var(--ease);
  }
  .node:hover { border-color: #3a3d45; }
  .node.collapsed { min-height: 36px; }
  .node.collapsed .head { border-bottom-color: transparent; border-radius: calc(var(--r-md) - 1px); }
  .node.collapsed .ports { height: 0; padding: 0; overflow: visible; }
  .node.collapsed .port { height: 0; }
  .node.collapsed .port span { display: none; }
  .fold {
    flex: none; display: grid; place-items: center; width: 20px; height: 20px; min-height: 0; padding: 0; margin-right: -6px;
    color: var(--muted); background: transparent; border: 0; border-radius: var(--r-sm); opacity: 0;
    transition: opacity var(--fast) var(--ease), background-color var(--fast) var(--ease);
  }
  .fold svg { fill: none; stroke: currentColor; stroke-width: 1.5; transition: transform var(--fast) var(--ease); }
  .node.collapsed .fold svg { transform: rotate(-90deg); }
  .node:hover .fold, .node.selected .fold, .node.collapsed .fold, .fold:focus-visible { opacity: 1; }
  .fold:hover { color: var(--text); background: rgb(255 255 255 / 0.08); }
  /* Far out, titles grow so they stay readable and socket names step back. */
  .head strong { font-size: clamp(12px, calc(11px / var(--zoom, 1)), 28px); }
  :global(.flow.far) .port span, :global(.flow.far) .status { opacity: 0; }
  .node.inactive { opacity: 0.55; }
  /* Off: dimmed, with a dashed edge so it reads apart from a loose card. */
  .node.bypassed { opacity: 0.5; border-style: dashed; border-color: #4a4d56; }
  .node.bypassed .head { background: #1b1c21; border-bottom-color: #25272d; }
  .node.bypassed .type { background: transparent; box-shadow: inset 0 0 0 1.5px var(--type-color); }
  .node.partial { border-color: #5a4a30; }
  .node.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent), 0 0 0 5px var(--accent-soft), 0 8px 24px rgb(0 0 0 / 0.4);
  }
  .head {
    height: 36px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    /* Each card's header carries the colour of the data it makes. */
    background: color-mix(in srgb, var(--type-color) 13%, #1b1c21);
    border-bottom: 1px solid color-mix(in srgb, var(--type-color) 18%, #25272d);
    border-radius: calc(var(--r-md) - 1px) calc(var(--r-md) - 1px) 0 0;
  }
  .type {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--type-color);
  }
  .head strong {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .status {
    flex: none;
    padding: 1px 6px;
    border-radius: var(--r-sm);
    background: var(--warn-soft);
    color: var(--warn);
    font-size: 11px;
  }
  .node.inactive .status { background: var(--active); color: var(--muted); }
  .node.inactive .head { background: #1b1c21; border-bottom-color: #25272d; }
  .ports { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; padding: 6px 12px; }
  .preview {
    position: relative;
    margin: 0 12px;
    overflow: hidden;
    background: #0f1013;
    border: 1px solid #25272d;
    border-radius: var(--r-sm);
  }
  .preview canvas, .preview .sky { position: absolute; inset: 0; display: block; width: 100%; height: 100%; }
  .preview.signal { background: transparent; border-color: transparent; }
  .preview.material { display: grid; place-items: center; background: radial-gradient(120% 90% at 50% 0%, #22242a, #0f1013 70%); }
  .ball { width: 40px; height: 40px; border-radius: 50%; box-shadow: 0 6px 10px rgb(0 0 0 / .5); }
  .port { height: 24px; display: flex; align-items: center; color: var(--muted); white-space: nowrap; }
  .output { justify-content: flex-end; color: var(--text-2); }
  .driven { color: var(--text-2); }
  .port span { overflow: hidden; text-overflow: ellipsis; }
  .node :global(.svelte-flow__handle) {
    width: 10px;
    height: 10px;
    border: 2px solid #18191d;
    transition: opacity var(--fast) var(--ease), scale var(--fast) var(--ease), box-shadow var(--fast) var(--ease);
  }
  .node :global(.svelte-flow__handle:hover) { scale: 1.3; }
  .node :global(.svelte-flow__handle.accepts) {
    scale: 1.4;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--port-color) 35%, transparent);
  }
  .node :global(.svelte-flow__handle.refuses) { opacity: .2; }
</style>
