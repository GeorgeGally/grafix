<script lang="ts">
  // The selected node's keys as diamonds over the timeline scrub bar.
  // Click one to jump there, drag it to retime it, Delete to remove it.
  // Edits go to the graph editor as `grafix:key-edit` events, so the
  // document keeps one owner and each edit is one undo step.
  import type { GraphDocument } from './graph-types';

  let { document = null, node = null, duration, onseek }: {
    document?: GraphDocument | null;
    node?: string | null;
    duration: number;
    onseek: (seconds: number) => void;
  } = $props();

  // One diamond per moment the node has any key.
  const times = $derived.by(() => {
    const found: number[] = [];
    for (const track of document?.tracks ?? []) {
      if (track.node !== node) continue;
      for (const key of track.keys) {
        if (!found.some((time) => Math.abs(time - key.time) < 0.005)) found.push(key.time);
      }
    }
    return found.sort((a, b) => a - b);
  });

  let strip = $state<HTMLDivElement | undefined>(undefined);
  let drag = $state<{ from: number; at: number; pointer: number; x: number; moved: boolean } | null>(null);

  // Matches the range input's track, inset by half its thumb.
  const THUMB = 6;
  function timeAt(clientX: number): number {
    if (!strip) return 0;
    const box = strip.getBoundingClientRect();
    const share = (clientX - box.left - THUMB) / Math.max(1, box.width - THUMB * 2);
    return Math.round(Math.min(duration, Math.max(0, share * duration)) * 100) / 100;
  }
  function edit(from: number, to: number | null) {
    if (!node) return;
    window.dispatchEvent(new CustomEvent('grafix:key-edit', { detail: { node, from, to } }));
  }
  function down(event: PointerEvent, time: number) {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    drag = { from: time, at: time, pointer: event.pointerId, x: event.clientX, moved: false };
    event.preventDefault();
  }
  function move(event: PointerEvent) {
    if (!drag || drag.pointer !== event.pointerId) return;
    if (Math.abs(event.clientX - drag.x) > 3) drag.moved = true;
    if (drag.moved) drag.at = timeAt(event.clientX);
  }
  function up(event: PointerEvent) {
    if (!drag || drag.pointer !== event.pointerId) return;
    const { from, at, moved } = drag;
    drag = null;
    if (moved && Math.abs(at - from) >= 0.005) edit(from, at);
    else onseek(from);
  }
  function key(event: KeyboardEvent, time: number) {
    if (event.key === 'Delete' || event.key === 'Backspace') {
      event.preventDefault();
      event.stopPropagation();
      edit(time, null);
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault();
      const step = (event.shiftKey ? 1 : 0.1) * (event.key === 'ArrowLeft' ? -1 : 1);
      edit(time, Math.min(duration, Math.max(0, time + step)));
    }
  }
</script>

{#if times.length}
  <div class="keys" bind:this={strip} role="group" aria-label="Keys of the selected node">
    {#each times as time (time)}
      {@const shown = drag?.from === time ? drag.at : time}
      <button class="key" class:dragging={drag?.from === time}
        style:left={`calc(${THUMB}px + (100% - ${THUMB * 2}px) * ${Math.min(1, shown / Math.max(duration, 0.01))})`}
        aria-label={'Key at ' + time.toFixed(2) + ' seconds'}
        title={shown.toFixed(2) + 's'}
        onpointerdown={(event) => down(event, time)}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={() => (drag = null)}
        onkeydown={(event) => key(event, time)}></button>
    {/each}
  </div>
{/if}

<style>
  .keys { position:absolute; inset:0; pointer-events:none; }
  .key {
    position:absolute; top:50%; width:11px; height:11px; padding:0; margin:0;
    transform:translate(-50%, -50%) rotate(45deg);
    background:var(--key); border:1.5px solid #141518; border-radius:2px;
    pointer-events:auto; cursor:ew-resize; touch-action:none;
    transition:background-color var(--fast) var(--ease), box-shadow var(--fast) var(--ease);
  }
  .key:hover:not(:disabled), .key:focus-visible, .key.dragging { background:#f6d7a3; outline:none; box-shadow:0 0 0 3px rgb(232 189 120 / .3); }
</style>
