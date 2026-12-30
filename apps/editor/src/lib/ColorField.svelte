<script module lang="ts">
  /** 0..1 RGB, as colour settings store it. */
  export type Rgb = [number, number, number];

  const RECENT_KEY = 'grafix:colours:recent:v1';
  const RECENT_MAX = 10;

  export const PALETTE = [
    '#ffffff', '#b4b7be', '#575b63', '#0b0c0e', '#f2786b', '#ff9a3c', '#f2d45c',
    '#6fcf97', '#4fd1c5', '#5b9dff', '#a78bfa', '#f472b6',
  ];

  export function toHex(rgb: readonly number[]): string {
    return '#' + [0, 1, 2].map((i) => Math.round(Math.max(0, Math.min(1, Number(rgb[i]) || 0)) * 255)
      .toString(16).padStart(2, '0')).join('');
  }
  /** `#rgb` or `#rrggbb`, with or without the #; null when it is not a colour. */
  export function fromHex(text: string): Rgb | null {
    let h = text.trim().replace(/^#/, '').toLowerCase();
    if (/^[0-9a-f]{3}$/.test(h)) h = [...h].map((c) => c + c).join('');
    if (!/^[0-9a-f]{6}$/.test(h)) return null;
    return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255) as Rgb;
  }
  /** Hue 0..360, saturation and brightness 0..1. */
  export function toHsb([r, g, b]: readonly number[]): [number, number, number] {
    const max = Math.max(r, g, b);
    const d = max - Math.min(r, g, b);
    let h = 0;
    if (d) h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return [(h * 60 + 360) % 360, max ? d / max : 0, max];
  }
  export function fromHsb(h: number, s: number, v: number): Rgb {
    const f = (n: number) => {
      const k = (n + h / 60) % 6;
      return v - v * s * Math.max(0, Math.min(k, 4 - k, 1));
    };
    // Whole 8-bit steps, like a typed hex value.
    return [f(5), f(3), f(1)].map((c) => Math.round(c * 255) / 255) as Rgb;
  }

  export function recentColours(): string[] {
    try {
      const list = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]');
      return Array.isArray(list) ? list.filter((c) => typeof c === 'string' && fromHex(c)).slice(0, RECENT_MAX) : [];
    } catch { return []; }
  }
  function remember(hex: string) {
    const list = [hex, ...recentColours().filter((c) => c !== hex)].slice(0, RECENT_MAX);
    try { localStorage.setItem(RECENT_KEY, JSON.stringify(list)); } catch { /* storage full or off */ }
    window.dispatchEvent(new CustomEvent('grafix:recent-colours'));
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';

  let { id, label, value, onbegin, oninput, oncommit }: {
    /** Id of the hex field, so a <label for> names it. */
    id: string;
    /** What the colour is, for the picker's accessible names. */
    label: string;
    value: readonly number[];
    /** A change starts: everything until `oncommit` is one undo step. */
    onbegin: () => void;
    oninput: (value: Rgb) => void;
    oncommit: () => void;
  } = $props();

  const hex = $derived(toHex(value));
  let open = $state(false);
  let draft = $state<string | null>(null);
  let recent = $state<string[]>(recentColours());
  // Hue and saturation survive passing through black or grey while dragging.
  let hsb = $state<[number, number, number]>([0, 0, 0]);
  let trigger = $state<HTMLButtonElement | undefined>(undefined);
  let popover = $state<HTMLDivElement | undefined>(undefined);
  let place = $state({ left: 0, top: 0 });

  function sync() {
    const next = toHsb(value);
    if (toHex(fromHsb(...hsb)) !== hex) hsb = next[1] === 0 || next[2] === 0 ? [hsb[0], next[1], next[2]] : next;
  }
  function setHsb(h: number, s: number, v: number) {
    hsb = [(h + 360) % 360, Math.max(0, Math.min(1, s)), Math.max(0, Math.min(1, v))];
    oninput(fromHsb(...hsb));
  }

  async function show() {
    if (open) { close(); return; }
    hsb = toHsb(value);
    recent = recentColours();
    onbegin();
    open = true;
    await tick();
    position();
    popover?.focus();
  }
  function close(restoreFocus = true) {
    if (!open) return;
    open = false;
    remember(hex);
    oncommit();
    if (restoreFocus) trigger?.focus();
  }
  function position() {
    if (!trigger || !popover) return;
    const at = trigger.getBoundingClientRect();
    const size = popover.getBoundingClientRect();
    const below = at.bottom + 6;
    const top = below + size.height > innerHeight - 8 ? Math.max(8, at.top - 6 - size.height) : below;
    const left = Math.max(8, Math.min(innerWidth - size.width - 8, at.right - size.width));
    place = { left, top };
  }

  // Saturation (x) and brightness (y) by pointer.
  function dragField(event: PointerEvent) {
    const el = event.currentTarget as HTMLElement;
    if (event.type === 'pointerdown') el.setPointerCapture(event.pointerId);
    else if (!el.hasPointerCapture(event.pointerId)) return;
    const box = el.getBoundingClientRect();
    setHsb(hsb[0], (event.clientX - box.left) / box.width, 1 - (event.clientY - box.top) / box.height);
  }
  function dragHue(event: PointerEvent) {
    const el = event.currentTarget as HTMLElement;
    if (event.type === 'pointerdown') el.setPointerCapture(event.pointerId);
    else if (!el.hasPointerCapture(event.pointerId)) return;
    const box = el.getBoundingClientRect();
    setHsb(Math.max(0, Math.min(359.9, (event.clientX - box.left) / box.width * 360)), hsb[1], hsb[2]);
  }
  function fieldKey(event: KeyboardEvent) {
    const step = event.shiftKey ? 0.1 : 0.01;
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, step], ArrowDown: [0, -step],
    };
    const move = moves[event.key];
    if (!move) return;
    event.preventDefault();
    setHsb(hsb[0], hsb[1] + move[0], hsb[2] + move[1]);
  }
  function hueKey(event: KeyboardEvent) {
    const step = event.shiftKey ? 10 : 1;
    const delta = { ArrowLeft: -step, ArrowDown: -step, ArrowRight: step, ArrowUp: step }[event.key];
    if (delta === undefined) return;
    event.preventDefault();
    setHsb(hsb[0] + delta, hsb[1], hsb[2]);
  }
  function chip(colour: string) {
    const rgb = fromHex(colour)!;
    hsb = toHsb(rgb);
    oninput(rgb);
  }

  // Typing a hex value: a change of its own, committed when the field is left.
  let typing = false;
  function typeHex(text: string) {
    draft = text;
    const rgb = fromHex(text);
    if (!rgb) return;
    if (!typing && !open) { typing = true; onbegin(); }
    hsb = toHsb(rgb);
    oninput(rgb);
  }
  function leaveHex() {
    draft = null;
    if (!typing) return;
    typing = false;
    remember(hex);
    oncommit();
  }

  function popoverKey(event: KeyboardEvent) {
    if (event.key === 'Escape' || event.key === 'Enter' && (event.target as HTMLElement).tagName !== 'BUTTON') {
      event.preventDefault(); event.stopPropagation(); close();
    }
  }
  function outside(event: PointerEvent) {
    if (open && !popover?.contains(event.target as Node) && !trigger?.contains(event.target as Node)) close(false);
  }
  $effect(() => { if (open) sync(); });
  // Another colour field remembered a colour.
  $effect(() => {
    const refresh = () => (recent = recentColours());
    window.addEventListener('grafix:recent-colours', refresh);
    return () => window.removeEventListener('grafix:recent-colours', refresh);
  });
</script>

<svelte:window onpointerdowncapture={outside} onresize={() => open && position()}/>

<span class="color-field">
  <button bind:this={trigger} type="button" class="color-swatch" style:--colour={hex}
    aria-label="Colour picker" title={label} aria-haspopup="dialog" aria-expanded={open} onclick={show}></button>
  <input {id} class="color-hex" spellcheck="false" autocomplete="off" maxlength="7"
    value={draft ?? hex}
    oninput={(event) => typeHex(event.currentTarget.value)}
    onchange={leaveHex} onblur={leaveHex}
    onkeydown={(event) => { if (event.key === 'Enter') event.currentTarget.blur(); }}/>
</span>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div bind:this={popover} class="picker" role="dialog" aria-label={label} tabindex="-1"
    style:left={place.left + 'px'} style:top={place.top + 'px'} onkeydown={popoverKey}>
    <div class="field" role="slider" tabindex="0" aria-label="Saturation and brightness"
      aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(hsb[1] * 100)}
      aria-valuetext={`Saturation ${Math.round(hsb[1] * 100)}%, brightness ${Math.round(hsb[2] * 100)}%`}
      style:--hue={hsb[0]}
      onpointerdown={dragField} onpointermove={dragField} onkeydown={fieldKey}>
      <i style:left={hsb[1] * 100 + '%'} style:top={(1 - hsb[2]) * 100 + '%'} style:--colour={hex}></i>
    </div>
    <div class="hue" role="slider" tabindex="0" aria-label="Hue"
      aria-valuemin={0} aria-valuemax={360} aria-valuenow={Math.round(hsb[0])}
      onpointerdown={dragHue} onpointermove={dragHue} onkeydown={hueKey}>
      <i style:left={hsb[0] / 360 * 100 + '%'} style:--hue={hsb[0]}></i>
    </div>
    <div class="chips" role="group" aria-label="Swatches">
      {#each PALETTE as colour (colour)}
        <button type="button" class="chip" class:on={colour === hex} style:--colour={colour}
          aria-label={colour} onclick={() => chip(colour)}></button>
      {/each}
    </div>
    {#if recent.length}
      <div class="chips recent" role="group" aria-label="Recent colours">
        {#each recent as colour (colour)}
          <button type="button" class="chip" class:on={colour === hex} style:--colour={colour}
            aria-label={colour} onclick={() => chip(colour)}></button>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
.color-field { display:grid; grid-template-columns:24px minmax(0, 1fr); gap:4px; width:100%; }
.color-swatch { width:24px; height:24px; padding:0; background:var(--colour); border:1px solid var(--line-strong); border-radius:var(--r-sm); box-shadow:inset 0 0 0 1px rgb(0 0 0 / .25); cursor:pointer; }
.color-swatch:hover { background:var(--colour); border-color:#3b3e46; }
.color-swatch[aria-expanded='true'] { border-color:var(--accent); }
.color-hex { min-width:0; height:24px; padding:0 8px; font:12px var(--mono); text-transform:lowercase; }
.picker { position:fixed; z-index:70; display:grid; gap:12px; width:224px; padding:12px; background:var(--panel-raised); border:1px solid var(--line-strong); border-radius:var(--r-lg); box-shadow:var(--shadow-float); outline:none; }
.field { position:relative; height:136px; border-radius:var(--r-sm); cursor:crosshair; touch-action:none;
  background:linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, hsl(calc(var(--hue) * 1deg) 100% 50%)); }
.hue { position:relative; height:12px; border-radius:6px; cursor:ew-resize; touch-action:none;
  background:linear-gradient(to right, #f00, #ff0 16.67%, #0f0 33.33%, #0ff 50%, #00f 66.67%, #f0f 83.33%, #f00); }
.field i, .hue i { position:absolute; width:12px; height:12px; border:2px solid #fff; border-radius:50%; box-shadow:0 0 0 1px rgb(0 0 0 / .4), 0 1px 3px rgb(0 0 0 / .4); transform:translate(-50%, -50%); pointer-events:none; }
.field i { background:var(--colour); }
.hue i { top:50%; background:hsl(calc(var(--hue) * 1deg) 100% 50%); }
.field:focus-visible, .hue:focus-visible { outline:2px solid var(--accent); outline-offset:2px; }
.chips { display:grid; grid-template-columns:repeat(6, 1fr); gap:6px; }
.recent { padding-top:12px; border-top:1px solid var(--line); }
.chip { aspect-ratio:1; padding:0; background:var(--colour); border:1px solid rgb(255 255 255 / .1); border-radius:var(--r-sm); transition:transform var(--fast) var(--ease); }
.chip:hover { background:var(--colour); border-color:rgb(255 255 255 / .35); transform:scale(1.08); }
.chip.on { box-shadow:0 0 0 2px var(--panel-raised), 0 0 0 3px var(--accent); }
</style>
