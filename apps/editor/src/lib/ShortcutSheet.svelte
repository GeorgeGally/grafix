<script lang="ts">
  import { onMount } from 'svelte';

  let { onclose }: { onclose: () => void } = $props();

  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  const mod = mac ? '⌘' : 'Ctrl+';
  const shift = mac ? '⇧' : 'Shift+';
  // Keys of one entry are alternatives ("or") unless they are a set.
  const groups: { name: string; keys: [string, string[], boolean?][] }[] = [
    { name: 'Graph', keys: [
      ['Add node', ['Tab', mod + 'K']],
      ['Undo', [mod + 'Z']],
      ['Redo', [shift + mod + 'Z']],
      ['Copy node', [mod + 'C']],
      ['Paste node', [mod + 'V']],
      ['Duplicate node', [mod + 'D']],
      ['Group selected', [mod + 'G']],
      ['Bypass node', ['B']],
      ['Delete', [mac ? '⌫' : 'Delete']],
      ['More actions', ['Right-click']],
    ] },
    { name: 'Viewport', keys: [
      ['Orbit', ['Drag']],
      ['Pan', ['Right-drag']],
      ['Zoom', ['Scroll']],
      ['Frame selected', ['F']],
      ['Move, rotate, scale', ['W', 'E', 'R'], true],
    ] },
    { name: 'Play', keys: [
      ['Play full screen', ['P']],
      ['Leave Play', ['Esc']],
      ['These shortcuts', ['?']],
    ] },
  ];

  let dialog = $state<HTMLDivElement | undefined>(undefined);
  onMount(() => dialog?.focus());
  function keydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === 'Escape' || event.key === '?') { event.preventDefault(); onclose(); }
    if (event.key === 'Tab') event.preventDefault();
  }
</script>

<svelte:window onkeydowncapture={keydown}/>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="backdrop" onclick={(event) => { if (event.target === event.currentTarget) onclose(); }}>
  <div bind:this={dialog} class="sheet" role="dialog" aria-modal="true" aria-label="Keyboard shortcuts" tabindex="-1">
    <header>
      <h2>Keyboard shortcuts</h2>
      <button class="close" onclick={onclose} aria-label="Close shortcuts" title="Close (Esc)">
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
        </svg>
      </button>
    </header>
    <div class="body">
      {#each groups as group (group.name)}
        <section aria-label={group.name}>
          <h3>{group.name}</h3>
          <dl>
            {#each group.keys as [action, keys, set] (action)}
              <dt>{action}</dt>
              <dd>{#each keys as key, i (key)}{#if i && !set}<span class="or">or</span>{/if}<kbd>{key}</kbd>{/each}</dd>
            {/each}
          </dl>
        </section>
      {/each}
    </div>
  </div>
</div>

<style>
.backdrop { position:fixed; inset:0; z-index:60; display:grid; place-items:center; padding:24px; background:rgb(6 7 9 / .62); backdrop-filter:blur(2px); }
.sheet { display:flex; flex-direction:column; width:min(760px, 100%); max-height:100%; overflow:hidden; background:var(--panel); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:0 24px 64px rgb(0 0 0 / .55); outline:none; }
header { display:flex; align-items:center; justify-content:space-between; padding:12px 12px 12px 20px; border-bottom:1px solid var(--line); }
h2 { margin:0; font-size:14px; font-weight:600; color:var(--text); }
.close { display:grid; place-items:center; width:var(--control-h); height:var(--control-h); padding:0; color:var(--text-2); background:transparent; border:1px solid transparent; border-radius:var(--r-md); }
.close:hover { color:var(--text); background:var(--hover); }
.body { display:grid; grid-template-columns:repeat(auto-fit, minmax(210px, 1fr)); gap:24px 32px; overflow:auto; padding:20px 20px 24px; }
h3 { margin:0 0 12px; font-size:12px; font-weight:600; color:var(--text-2); }
dl { display:grid; grid-template-columns:minmax(0, 1fr) auto; gap:8px 12px; align-items:center; margin:0; }
dt { color:var(--text); font-size:12px; }
dd { display:flex; align-items:center; gap:4px; margin:0; }
kbd { min-width:20px; height:20px; padding:0 6px; color:var(--text-2); background:var(--field); border:1px solid var(--line-strong); border-bottom-width:2px; border-radius:var(--r-sm); font:11px/18px var(--sans); text-align:center; }
.or { color:var(--muted); font-size:11px; }
</style>
