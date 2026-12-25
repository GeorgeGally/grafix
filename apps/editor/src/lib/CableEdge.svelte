<script lang="ts">
  // A cable between two sockets. It is easy to grab: a wide invisible hit
  // area, a highlight under the pointer, a × to remove it while hovered or
  // selected, and its input end can be dragged off the socket (dropped on
  // empty canvas it disconnects, on another input it moves there).
  import { BaseEdge, EdgeLabel, EdgeReconnectAnchor, getSmoothStepPath, type EdgeProps } from '@xyflow/svelte';

  let { id, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition,
    style, selected, data }: EdgeProps = $props();

  const geometry = $derived(getSmoothStepPath({
    sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition,
  }));
  let hovered = $state(false);
  let reconnecting = $state(false);
  let leaveTimer: ReturnType<typeof setTimeout> | undefined;
  function enter() { clearTimeout(leaveTimer); hovered = true; }
  // Short grace so the pointer can travel from the cable to its ×.
  function leave() { clearTimeout(leaveTimer); leaveTimer = setTimeout(() => (hovered = false), 180); }
  const remove = $derived(data?.remove as (() => void) | undefined);
</script>

<BaseEdge {id} path={geometry[0]} {style} interactionWidth={0}
  class={[hovered && 'hovered', reconnecting && 'reconnecting']}/>
<path d={geometry[0]} class="cable-hit" fill="none" style="stroke:transparent; stroke-width:24px"
  role="presentation" onpointerenter={enter} onpointerleave={leave}/>
{#if (hovered || selected) && !reconnecting && remove}
  <EdgeLabel x={geometry[1]} y={geometry[2]} class="nodrag nopan">
    <button type="button" class="cable-remove" aria-label="Remove cable" title="Remove cable"
      onpointerenter={enter} onpointerleave={leave}
      onclick={(event) => { event.stopPropagation(); remove(); }}>×</button>
  </EdgeLabel>
{/if}
<EdgeReconnectAnchor type="target" bind:reconnecting size={22}
  position={{ x: targetX - 11, y: targetY }}
  class="cable-end" aria-label="Drag to move or disconnect this cable"
  onpointerenter={enter} onpointerleave={leave}/>

<style>
  .cable-hit { cursor:pointer; pointer-events:stroke; }
  :global(.svelte-flow__edge-path.hovered) { stroke-width:3 !important; opacity:1 !important; }
  :global(.svelte-flow__edge-path.reconnecting) { opacity:.15 !important; }
  .cable-remove {
    display:grid; place-items:center; width:20px; height:20px; padding:0;
    border:1px solid #3a4352; border-radius:50%; background:#181c23; color:#c8d0dd;
    font-size:14px; line-height:1; cursor:pointer; pointer-events:all;
  }
  .cable-remove:hover { background:#361f22; border-color:#5a2e2c; color:#ffb3a8; }
  :global(.cable-end) { cursor:grab; }
</style>
