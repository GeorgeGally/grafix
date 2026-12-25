<script lang="ts">
  // A titled backdrop behind a group of cards. Dragging it carries the
  // cards on it; its edges resize it while selected; double-click the
  // title to rename it. The graph editor owns the document, so edits go
  // back through the callbacks in `data`.
  import { NodeResizer, type NodeProps } from '@xyflow/svelte';
  import { FRAME_TINTS, type FrameData } from './graph-types';

  let { data, selected = false }: NodeProps = $props();
  const frame = $derived(data as FrameData);
  let editing = $state(false);
  let input = $state<HTMLInputElement | undefined>(undefined);
  $effect(() => { if (editing) input?.select(); });
  function finish(save: boolean) {
    if (!editing) return;
    editing = false;
    const label = input?.value.trim().slice(0, 80) ?? '';
    if (save && label && label !== frame.label) frame.rename(label);
  }
</script>

<NodeResizer isVisible={selected} minWidth={120} minHeight={80}
  color="var(--frame-tint)" handleClass="frame-handle" lineClass="frame-line"
  onResizeEnd={() => frame.resized()}/>
<div class="frame" class:selected style:--frame-tint={FRAME_TINTS[frame.color] ?? FRAME_TINTS.grey}>
  <div class="title">
    {#if editing}
      <input bind:this={input} class="nodrag" aria-label="Group name" value={frame.label} maxlength="80"
        onkeydown={(event) => {
          event.stopPropagation();
          if (event.key === 'Enter') finish(true);
          else if (event.key === 'Escape') finish(false);
        }}
        onblur={() => finish(true)}/>
    {:else}
      <span role="heading" aria-level="3" ondblclick={() => (editing = true)}>{frame.label}</span>
    {/if}
  </div>
</div>

<style>
  .frame {
    width: 100%; height: 100%;
    background: color-mix(in srgb, var(--frame-tint) 7%, transparent);
    border: 1px solid color-mix(in srgb, var(--frame-tint) 24%, transparent);
    border-radius: var(--r-lg);
    transition: border-color var(--fast) var(--ease), background-color var(--fast) var(--ease);
  }
  .frame:hover { border-color: color-mix(in srgb, var(--frame-tint) 40%, transparent); }
  .frame.selected { border-color: color-mix(in srgb, var(--frame-tint) 70%, transparent); }
  /* The title stays readable when the graph is zoomed far out. */
  .title {
    display: flex; align-items: center; height: 32px; padding: 0 12px;
    color: color-mix(in srgb, var(--frame-tint) 80%, var(--text));
    font-size: clamp(13px, calc(13px / var(--zoom, 1)), 40px); font-weight: 600;
    transform-origin: left center;
  }
  .title span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: text; }
  .title input {
    width: 100%; height: 24px; min-height: 0; padding: 0 6px;
    font: inherit; color: var(--text); background: var(--field);
    border: 1px solid var(--accent); border-radius: var(--r-sm);
  }
  :global(.frame-handle) { width: 9px !important; height: 9px !important; border-radius: 2px !important; border: 1.5px solid var(--canvas) !important; }
</style>
