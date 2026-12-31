<script module lang="ts">
  export type MenuItem =
    | { label: string; shortcut?: string; disabled?: boolean; danger?: boolean; run: () => void }
    | 'separator';
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte';

  let { x, y, label, items, onclose }: {
    /** Where the pointer was, in viewport pixels. */
    x: number;
    y: number;
    label: string;
    items: MenuItem[];
    onclose: () => void;
  } = $props();

  let menu = $state<HTMLDivElement | undefined>(undefined);
  let place = $state({ left: 0, top: 0 });
  const buttons = () => [...(menu?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])];

  onMount(async () => {
    place = { left: x, top: y };
    await tick();
    if (!menu) return;
    // Stay on screen: open left or up when there is no room.
    const size = menu.getBoundingClientRect();
    place = {
      left: x + size.width > innerWidth - 8 ? Math.max(8, x - size.width) : x,
      top: y + size.height > innerHeight - 8 ? Math.max(8, y - size.height) : y,
    };
    buttons()[0]?.focus();
  });

  function pick(item: Exclude<MenuItem, 'separator'>) {
    onclose();
    item.run();
  }
  function keydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === 'Escape' || event.key === 'Tab') { event.preventDefault(); onclose(); return; }
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const all = buttons();
    if (!all.length) return;
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? all.length - 1
      : (at + (event.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length;
    all[next].focus();
  }
  function outside(event: PointerEvent) {
    if (!menu?.contains(event.target as Node)) onclose();
  }
</script>

<svelte:window onpointerdowncapture={outside} onblur={onclose} onresize={onclose}/>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div bind:this={menu} class="menu" role="menu" aria-label={label} tabindex="-1"
  style:left={place.left + 'px'} style:top={place.top + 'px'}
  onkeydown={keydown} oncontextmenu={(event) => event.preventDefault()}>
  {#each items as item, i (i)}
    {#if item === 'separator'}
      <hr/>
    {:else}
      <button type="button" role="menuitem" class:danger={item.danger} disabled={item.disabled}
        onclick={() => pick(item)}>
        <span>{item.label}</span>
        {#if item.shortcut}<kbd>{item.shortcut}</kbd>{/if}
      </button>
    {/if}
  {/each}
</div>

<style>
.menu { position:fixed; z-index:80; display:grid; min-width:200px; padding:4px; background:var(--panel-raised); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:var(--shadow-float); outline:none; animation:appear var(--fast) var(--ease); }
@keyframes appear { from { opacity:0; transform:translateY(-2px); } }
button { display:flex; align-items:center; justify-content:space-between; gap:24px; height:28px; padding:0 8px; color:var(--text); background:transparent; border:0; border-radius:var(--r-sm); font-size:12px; text-align:left; }
button:hover:not(:disabled), button:focus-visible { background:var(--accent-soft); outline:none; }
button.danger { color:var(--danger); }
button.danger:hover:not(:disabled), button.danger:focus-visible { background:var(--danger-soft); }
kbd { color:var(--muted); font:11px var(--sans); }
hr { height:1px; margin:4px 0; background:var(--line); border:0; }
</style>
