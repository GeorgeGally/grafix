<script lang="ts">
  import { Handle, Position, type NodeProps } from '@xyflow/svelte';
  import { PORT_COLORS, type GraphCardData, type PortType } from './graph-types';
  import { accepts, cableDrag } from './connection-drag.svelte';

  let { id, data, selected = false }: NodeProps = $props();
  const spec = $derived((data as GraphCardData).spec);
  const execution = $derived((data as GraphCardData).execution);
  const label = $derived((data as GraphCardData).label || spec.title);
  // Every number parameter is also a socket; the ones a modifier drives
  // show on the card so their cables have somewhere to land.
  const driven = $derived((data as GraphCardData).driven ?? []);
  const rows = $derived(Math.max(spec.inputs.length + driven.length, spec.outputs.length, 1));
  const humanize = (name: string) => {
    const words = name.replaceAll('_', ' ');
    return words.charAt(0).toUpperCase() + words.slice(1);
  };
  // Live is the normal state, so it carries no badge. Only exceptions speak.
  const status = $derived(
    !execution || execution.state === 'active' ? null
      : execution.state === 'partial' ? 'Approximate'
      : execution.state === 'inactive' ? 'Not connected'
      : execution.state[0].toUpperCase() + execution.state.slice(1),
  );
  const HEAD = 36;
  const ROW = 24;
  const handleStyle = (i: number, color: string, side: 'left' | 'right') =>
    `top:${HEAD + 6 + i * ROW + ROW / 2}px; ${side}:-6px; background:${color}; --port-color:${color};`;
  // While a cable is dragged, sockets that would take it light up and the
  // rest step back.
  const fit = (side: 'source' | 'target', type: PortType) => {
    const drag = cableDrag.current;
    if (!drag) return '';
    return accepts(drag, id, side, type) ? 'accepts' : 'refuses';
  };
</script>

<div class="node" class:selected class:inactive={execution?.state === 'inactive'}
  class:partial={execution?.state === 'partial'} style:--rows={rows}
  title={execution?.message}>
  <div class="head">
    <strong>{label}</strong>
    {#if status}<small class="status">{status}</small>{/if}
  </div>
  <div class="ports">
    <div>
      {#each spec.inputs as input, i (input.name)}
        <div class="port">
          <Handle type="target" id={input.name} position={Position.Left}
            class={fit('target', input.data_type)}
            style={handleStyle(i, PORT_COLORS[input.data_type] ?? '#b6c3ce', 'left')}/>
          <span>{input.name}</span>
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
          <span>{output.name}</span>
          <Handle type="source" id={output.name} position={Position.Right}
            class={fit('source', output.data_type)}
            style={handleStyle(i, PORT_COLORS[output.data_type] ?? '#b6c3ce', 'right')}/>
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .node {
    width: 196px;
    min-height: calc(36px + var(--rows) * 24px + 12px);
    background: #181c24;
    border: 1px solid #353d4a;
    border-radius: 8px;
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.28);
    color: var(--text);
    font: 12px/1.3 var(--sans);
  }
  .node.inactive { opacity: 0.6; }
  .node.partial { border-color: #8a6c45; }
  .node.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent), 0 8px 24px rgb(0 0 0 / 0.3);
  }
  .head {
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 0 12px;
    border-bottom: 1px solid #2a313c;
  }
  .head strong {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    font-weight: 600;
  }
  .status { flex: none; font-size: 11px; color: #e2bd7e; }
  .node.inactive .status { color: var(--muted); }
  .ports { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; padding: 6px 12px; }
  .port { height: 24px; display: flex; align-items: center; color: var(--muted); white-space: nowrap; }
  .output { justify-content: flex-end; }
  .driven { color: #cfd8e0; }
  .port span { overflow: hidden; text-overflow: ellipsis; }
  .node :global(.svelte-flow__handle) { width: 11px; height: 11px; border: 2px solid #181c24; transition: opacity .12s, scale .12s, box-shadow .12s; }
  .node :global(.svelte-flow__handle.accepts) {
    scale: 1.35;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--port-color) 35%, transparent);
  }
  .node :global(.svelte-flow__handle.refuses) { opacity: .25; }
</style>
