<script module lang="ts">
  import type { RenderFormat } from './render';

  export interface RenderSettings {
    format: RenderFormat;
    width: number;
    height: number;
    fps: number;
    seconds: number;
  }
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { OUTPUT_SIZES } from './output-sizes';
  import { evenSize, MAX_VIDEO_BYTES, TOO_LARGE, videoBytes, type RenderProgress } from './render';

  let { output, loopLength, progress, error, onstart, oncancel, onclose }: {
    /** The project's output size, if it has one. */
    output: { width: number; height: number } | null;
    loopLength: number;
    /** Frames done while a render runs; null when idle. */
    progress: RenderProgress | null;
    error: string | null;
    onstart: (settings: RenderSettings) => void;
    oncancel: () => void;
    onclose: () => void;
  } = $props();

  const RATES = [24, 25, 30, 50, 60];
  const sizes = $derived.by(() => {
    const list = OUTPUT_SIZES.map(({ label, size }) => ({ label, width: size[0], height: size[1] }));
    if (output && !list.some((s) => s.width === output.width && s.height === output.height)) {
      list.unshift({ label: 'Project', width: output.width, height: output.height });
    }
    return list;
  });
  // Starts from the project's size and loop length as the dialog opens.
  const initial = untrack(() => ({ size: output ?? { width: 1920, height: 1080 }, seconds: loopLength }));
  let format = $state<RenderFormat>('video');
  let size = $state(`${initial.size.width}x${initial.size.height}`);
  let fps = $state(30);
  let seconds = $state(initial.seconds);
  const running = $derived(progress !== null);
  const share = $derived(progress ? progress.frame / progress.frames : 0);

  let dialog = $state<HTMLDivElement | undefined>(undefined);
  let start = $state<HTMLButtonElement | undefined>(undefined);
  onMount(() => start?.focus());

  const job = $derived.by(() => {
    const [width, height] = size.split('x').map(Number);
    return { width: evenSize(width), height: evenSize(height), fps,
      seconds: Math.max(0.1, Math.min(600, Number(seconds) || loopLength)) };
  });
  const bytes = $derived(videoBytes(job));
  const tooLarge = $derived(format === 'video' && bytes > MAX_VIDEO_BYTES);
  const estimate = $derived(bytes >= 1e9 ? `About ${(bytes / 1e9).toFixed(1)} GB` : `About ${Math.max(1, Math.round(bytes / 1e6))} MB`);

  function submit() {
    if (tooLarge) return;
    onstart({ format, ...job });
  }

  // The dialog owns the keyboard while open: no editor shortcuts behind it.
  function keydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === 'Escape') { event.preventDefault(); (running ? oncancel : onclose)(); return; }
    if (event.key !== 'Tab' || !dialog) return;
    const stops = [...dialog.querySelectorAll<HTMLElement>('button, input, select')]
      .filter((el) => !(el as HTMLButtonElement).disabled);
    const first = stops[0];
    const last = stops[stops.length - 1];
    if (!first || !last) return;
    const active = document.activeElement;
    if (!dialog.contains(active) || (event.shiftKey && active === first)) { event.preventDefault(); (event.shiftKey ? last : first).focus(); }
    else if (!event.shiftKey && active === last) { event.preventDefault(); first.focus(); }
  }
</script>

<svelte:window onkeydowncapture={keydown}/>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="backdrop" onclick={(event) => { if (event.target === event.currentTarget && !running) onclose(); }}>
  <div bind:this={dialog} class="dialog" role="dialog" aria-modal="true" aria-label="Render">
    <header>
      <h2>Render</h2>
      <button class="close" onclick={() => (running ? oncancel : onclose)()} aria-label="Close render" title="Close (Esc)">
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
        </svg>
      </button>
    </header>
    <form class="body" onsubmit={(event) => { event.preventDefault(); submit(); }}>
      <div class="row">
        <span class="label" id="render-format">Format</span>
        <div class="segments" role="group" aria-labelledby="render-format">
          <button type="button" aria-pressed={format === 'video'} disabled={running}
            onclick={() => (format = 'video')}>Video</button>
          <button type="button" aria-pressed={format === 'frames'} disabled={running}
            onclick={() => (format = 'frames')}>Image sequence</button>
        </div>
      </div>
      <div class="row">
        <label class="label" for="render-size">Size</label>
        <select id="render-size" bind:value={size} disabled={running}>
          {#each sizes as option (option.label)}
            <option value={`${option.width}x${option.height}`}>{option.label} {option.width}×{option.height}</option>
          {/each}
        </select>
      </div>
      <div class="row">
        <label class="label" for="render-rate">Frame rate</label>
        <select id="render-rate" bind:value={fps} disabled={running}>
          {#each RATES as rate (rate)}<option value={rate}>{rate} fps</option>{/each}
        </select>
      </div>
      <div class="row">
        <label class="label" for="render-length">Length</label>
        <span class="number">
          <input id="render-length" type="number" min="0.1" max="600" step="0.1" bind:value={seconds} disabled={running}/>
          <span class="unit">s</span>
        </span>
      </div>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if tooLarge && !running}<p class="error" role="alert">{TOO_LARGE}</p>{/if}
      <footer>
        {#if progress}
          <div class="progress" role="progressbar" aria-label="Render progress"
            aria-valuemin={0} aria-valuemax={progress.frames} aria-valuenow={progress.frame}>
            <i style:--share={share}></i>
          </div>
          <span class="count">{progress.frame} / {progress.frames}</span>
          <button type="button" onclick={oncancel}>Cancel</button>
        {:else}
          {#if format === 'video'}<span class="estimate">{estimate}</span>{/if}
          <button type="button" onclick={onclose}>Cancel</button>
          <button bind:this={start} type="submit" class="primary" disabled={tooLarge}>Render</button>
        {/if}
      </footer>
    </form>
  </div>
</div>

<style>
.backdrop { position:fixed; inset:0; z-index:60; display:grid; place-items:center; padding:24px; background:rgb(6 7 9 / .62); backdrop-filter:blur(2px); }
.dialog { width:min(400px, 100%); background:var(--panel); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:0 24px 64px rgb(0 0 0 / .55); }
header { display:flex; align-items:center; justify-content:space-between; padding:12px 12px 12px 20px; border-bottom:1px solid var(--line); }
h2 { margin:0; font-size:14px; font-weight:600; color:var(--text); }
.close { display:grid; place-items:center; width:var(--control-h); height:var(--control-h); padding:0; color:var(--text-2); background:transparent; border:1px solid transparent; border-radius:var(--r-md); }
.close:hover { color:var(--text); background:var(--hover); }
.body { display:grid; gap:8px; padding:16px 20px 20px; }
.row { display:grid; grid-template-columns:88px minmax(0, 1fr); align-items:center; gap:12px; }
.label { color:var(--text-2); font-size:12px; }
select, .number { width:100%; height:var(--control-h); }
select { padding-left:8px; }
.number { position:relative; display:block; }
.number input { width:100%; height:100%; padding:0 24px 0 8px; font-variant-numeric:tabular-nums; }
.unit { position:absolute; right:10px; top:50%; transform:translateY(-50%); color:var(--muted); font-size:12px; pointer-events:none; }
.segments { display:grid; grid-template-columns:1fr 1fr; gap:2px; padding:2px; background:var(--field); border:1px solid var(--line); border-radius:var(--r-md); }
.segments button { height:calc(var(--control-h) - 6px); padding:0 8px; color:var(--text-2); background:transparent; border:0; border-radius:var(--r-sm); font-size:12px; transition:background var(--fast) var(--ease), color var(--fast) var(--ease); }
.segments button:hover:not(:disabled) { color:var(--text); background:var(--hover); }
.segments button[aria-pressed='true'] { color:var(--text); background:var(--active); }
.error { margin:4px 0 0; color:var(--danger); font-size:12px; line-height:1.5; overflow-wrap:anywhere; }
footer button { min-width:72px; height:var(--control-h); }
footer .primary { color:#fff; background:var(--accent); border-color:transparent; font-weight:600; }
footer .primary:hover { color:#fff; background:var(--accent-strong); }
footer { display:flex; align-items:center; justify-content:flex-end; gap:8px; margin-top:16px; }
.estimate { margin-right:auto; color:var(--muted); font-size:12px; font-variant-numeric:tabular-nums; }
footer .primary:disabled { opacity:.45; }
.progress { flex:1; height:4px; overflow:hidden; background:var(--active); border-radius:2px; }
.progress i { display:block; width:100%; height:100%; background:var(--accent); transform-origin:left; transform:scaleX(var(--share)); transition:transform var(--fast) linear; }
.count { min-width:72px; color:var(--text-2); font:12px var(--mono); font-variant-numeric:tabular-nums; text-align:right; }
</style>
