<script lang="ts">
  import { tick } from 'svelte';
  import { messages } from './messages.svelte';

  const SOURCE = { editor: 'Editor', engine: 'Engine', gpu: 'GPU' } as const;
  let open = $state(false);
  let copied = $state(false);
  let trigger = $state<HTMLButtonElement | undefined>(undefined);
  let panel = $state<HTMLDivElement | undefined>(undefined);
  // Fixed under the button: the toolbar scrolls sideways and would clip it.
  let place = $state({ top: 0, right: 0 });
  const time = (at: number) => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });

  async function toggle() {
    open = !open;
    if (!open) return;
    messages.seen();
    copied = false;
    const at = trigger!.getBoundingClientRect();
    place = { top: at.bottom + 6, right: Math.max(8, innerWidth - at.right) };
    await tick();
    panel?.focus();
  }
  function close() {
    open = false;
    trigger?.focus();
  }
  async function copy() {
    const text = messages.list.map((m) =>
      `${time(m.at)} ${SOURCE[m.source]} ${m.level === 'error' ? 'error' : 'info'}: ${m.text}${m.count > 1 ? ` (×${m.count})` : ''}`).join('\n');
    try { await navigator.clipboard.writeText(text); copied = true; } catch { copied = false; }
  }
  function outside(event: PointerEvent) {
    if (open && !panel?.contains(event.target as Node) && !trigger?.contains(event.target as Node)) open = false;
  }
  // While open, new messages count as seen.
  $effect(() => { if (open && messages.unseen) messages.seen(); });
</script>

<svelte:window onpointerdowncapture={outside}/>

<span class="log">
  <button bind:this={trigger} class="log-toggle" class:alert={messages.unseen > 0}
    aria-label={messages.unseen ? `Messages, ${messages.unseen} new ${messages.unseen === 1 ? 'error' : 'errors'}` : 'Messages'}
    title="Messages" aria-haspopup="dialog" aria-expanded={open} onclick={toggle}>
    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4h10M3 8h10M3 12h6"/></svg>
    {#if messages.unseen}<span class="badge" aria-hidden="true">{messages.unseen > 9 ? '9+' : messages.unseen}</span>{/if}
  </button>
  {#if open}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div bind:this={panel} class="panel" role="dialog" aria-label="Messages" tabindex="-1"
      style:top={place.top + 'px'} style:right={place.right + 'px'}
      onkeydown={(event) => { if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); close(); } }}>
      {#if messages.list.length}
        <ol>
          {#each messages.list as message (message.id)}
            <li class:error={message.level === 'error'}>
              <i aria-hidden="true"></i>
              <span class="text">{message.text}{#if message.count > 1}<span class="count"> ×{message.count}</span>{/if}</span>
              <span class="meta">{SOURCE[message.source]} · {time(message.at)}</span>
            </li>
          {/each}
        </ol>
        <footer>
          <button onclick={copy}>{copied ? 'Copied' : 'Copy'}</button>
          <button onclick={() => messages.clear()}>Clear</button>
        </footer>
      {:else}
        <p class="empty">No messages</p>
      {/if}
    </div>
  {/if}
</span>

<style>
.log { display:flex; }
.log-toggle { position:relative; display:grid; place-items:center; width:var(--control-h); height:var(--control-h); padding:0; color:var(--text-2); background:transparent; border-color:transparent; }
.log-toggle:hover, .log-toggle[aria-expanded='true'] { color:var(--text); background:var(--hover); border-color:transparent; }
.log-toggle svg { width:16px; height:16px; fill:none; stroke:currentColor; stroke-width:1.5; stroke-linecap:round; }
.log-toggle.alert { color:var(--danger); }
.badge { position:absolute; top:1px; right:1px; min-width:14px; height:14px; padding:0 3px; color:#fff; background:var(--danger); border-radius:7px; font:600 9px/14px var(--sans); text-align:center; pointer-events:none; }
.panel { position:fixed; z-index:65; display:flex; flex-direction:column; width:400px; max-height:min(480px, 70vh); background:var(--panel-raised); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:var(--shadow-float); outline:none; }
ol { flex:1; min-height:0; overflow:auto; margin:0; padding:4px 0; list-style:none; }
li { display:grid; grid-template-columns:6px minmax(0, 1fr); column-gap:10px; row-gap:2px; padding:8px 16px; }
li + li { border-top:1px solid var(--line); }
li i { width:6px; height:6px; margin-top:6px; border-radius:50%; background:var(--muted); }
li.error i { background:var(--danger); }
.text { color:var(--text); font-size:12px; line-height:1.5; overflow-wrap:anywhere; }
li.error .text { color:#ffb4aa; }
.count { color:var(--muted); }
.meta { grid-column:2; color:var(--muted); font-size:11px; font-variant-numeric:tabular-nums; }
footer { display:flex; justify-content:flex-end; gap:8px; padding:12px 16px; border-top:1px solid var(--line); }
footer button { min-width:64px; height:var(--control-h); }
.empty { margin:0; padding:24px 16px; color:var(--muted); font-size:12px; text-align:center; }
</style>
