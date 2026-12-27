<script module lang="ts">
  export interface GalleryItem {
    /** What `onpick` receives. */
    id: string;
    title: string;
    /** File name under assets/thumbs, without the extension. */
    thumb: string;
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte';

  let { scenes, groups, onpick, onclose }: {
    scenes: GalleryItem[];
    /** Node examples by palette category. */
    groups: { name: string; items: GalleryItem[] }[];
    onpick: (id: string) => void;
    onclose: () => void;
  } = $props();

  let query = $state('');
  let search: HTMLInputElement | undefined;
  let dialog: HTMLDivElement | undefined;
  const assetBase = import.meta.env.DEV ? '/' : import.meta.env.BASE_URL;
  const thumbUrl = (name: string) => new URL(assetBase + 'assets/thumbs/' + name + '.jpg', document.baseURI).href;

  const words = $derived(query.trim().toLowerCase().split(/\s+/).filter(Boolean));
  const fits = (text: string) => words.every((word) => text.toLowerCase().includes(word));
  const shownScenes = $derived(scenes.filter((item) => fits(item.title)));
  const shownGroups = $derived(groups
    .map((group) => ({ ...group, items: group.items.filter((item) => fits(item.title + ' ' + group.name)) }))
    .filter((group) => group.items.length));

  onMount(() => search?.focus());

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); onclose(); return; }
    if (event.key !== 'Tab' || !dialog) return;
    const stops = [...dialog.querySelectorAll<HTMLElement>('button, input')].filter((el) => !el.hidden);
    const first = stops[0];
    const last = stops[stops.length - 1];
    if (!first || !last) return;
    const active = document.activeElement;
    const inside = active ? dialog.contains(active) : false;
    if (!inside || (event.shiftKey && active === first)) { event.preventDefault(); (event.shiftKey ? last : first).focus(); }
    else if (!event.shiftKey && active === last) { event.preventDefault(); first.focus(); }
  }
</script>

<svelte:window onkeydown={keydown}/>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="backdrop" onclick={(event) => { if (event.target === event.currentTarget) onclose(); }}>
  <div bind:this={dialog} class="gallery" role="dialog" aria-modal="true" aria-label="Examples">
    <header>
      <h2>Examples</h2>
      <input bind:this={search} bind:value={query} type="search" aria-label="Search examples"
        placeholder="Search"/>
      <button class="close" onclick={onclose} aria-label="Close examples" title="Close (Esc)">
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
        </svg>
      </button>
    </header>
    <div class="body">
      {#if shownScenes.length}
        <section aria-label="Scenes">
          <h3>Scenes</h3>
          <div class="grid scenes">
            {#each shownScenes as item (item.id)}
              <button class="card" onclick={() => onpick(item.id)}>
                <span class="thumb"><img src={thumbUrl(item.thumb)} alt="" loading="lazy" decoding="async"
                  onerror={(event) => ((event.currentTarget as HTMLImageElement).hidden = true)}/></span>
                <span class="title">{item.title}</span>
              </button>
            {/each}
          </div>
        </section>
      {/if}
      {#each shownGroups as group (group.name)}
        <section aria-label={group.name + ' examples'}>
          <h3>{group.name}</h3>
          <div class="grid nodes">
            {#each group.items as item (item.id)}
              <button class="card" onclick={() => onpick(item.id)}>
                <span class="thumb"><img src={thumbUrl(item.thumb)} alt="" loading="lazy" decoding="async"
                  onerror={(event) => ((event.currentTarget as HTMLImageElement).hidden = true)}/></span>
                <span class="title">{item.title}</span>
              </button>
            {/each}
          </div>
        </section>
      {/each}
      {#if !shownScenes.length && !shownGroups.length}
        <p class="empty">No example matches “{query.trim()}”.</p>
      {/if}
    </div>
  </div>
</div>

<style>
.backdrop { position:fixed; inset:0; z-index:60; display:grid; place-items:center; padding:24px; background:rgb(6 7 9 / .62); backdrop-filter:blur(2px); }
.gallery { display:flex; flex-direction:column; width:min(1120px, 100%); max-height:min(860px, 100%); overflow:hidden; background:var(--panel); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:0 24px 64px rgb(0 0 0 / .55); }
header { display:flex; align-items:center; gap:12px; padding:14px 16px 14px 20px; border-bottom:1px solid var(--line); }
h2 { margin:0; font-size:14px; font-weight:600; color:var(--text); }
header input { flex:0 1 260px; margin-left:auto; height:var(--control-h); }
.close { display:grid; place-items:center; width:var(--control-h); height:var(--control-h); padding:0; color:var(--text-2); background:transparent; border:1px solid transparent; border-radius:var(--r-md); }
.close:hover { color:var(--text); background:var(--hover); }
.body { overflow:auto; padding:8px 20px 24px; }
section { margin-top:16px; }
h3 { margin:0 0 10px; font-size:12px; font-weight:600; color:var(--text-2); }
.grid { display:grid; gap:16px 12px; }
.scenes { grid-template-columns:repeat(auto-fill, minmax(200px, 1fr)); }
.nodes { grid-template-columns:repeat(auto-fill, minmax(150px, 1fr)); }
.card { display:flex; flex-direction:column; gap:6px; min-width:0; padding:0; color:var(--text-2); text-align:left; background:transparent; border:0; cursor:pointer; }
.thumb { display:block; aspect-ratio:16 / 9; overflow:hidden; background:var(--field); border:1px solid var(--line); border-radius:var(--r-md); transition:border-color .12s var(--ease); }
.thumb img { display:block; width:100%; height:100%; object-fit:cover; transition:transform .25s var(--ease); }
.card:hover .thumb, .card:focus-visible .thumb { border-color:var(--accent); }
.card:hover img { transform:scale(1.03); }
.card:hover, .card:focus-visible { color:var(--text); }
.card:focus-visible { outline:none; }
.title { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:12px; }
.empty { margin:32px 0; color:var(--muted); text-align:center; }
</style>
