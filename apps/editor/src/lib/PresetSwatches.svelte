<script lang="ts">
  import type { GraphParamValue } from './graph-types';
  import { swatchStyle, type Preset } from './presets';

  let { type, presets, params, label, onapply }: {
    type: string;
    presets: Preset[];
    /** The node's current settings, to mark the preset they match. */
    params: Record<string, GraphParamValue>;
    label: string;
    onapply: (preset: Preset) => void;
  } = $props();

  const same = (a: GraphParamValue | undefined, b: GraphParamValue) =>
    Array.isArray(b) ? Array.isArray(a) && a.length === b.length && b.every((v, i) => Math.abs(Number(a[i]) - v) < 1e-4)
      : typeof b === 'number' ? Math.abs(Number(a) - b) < 1e-4 : a === b;
  const matches = (preset: Preset) =>
    Object.entries(preset.values).every(([name, value]) => same(params[name], value));
</script>

<div class="presets" role="group" aria-label={label} class:sky={type === 'environment.atmosphere'}>
  {#each presets as preset (preset.name)}
    <button class="preset" aria-label={preset.name + ' preset'} aria-pressed={matches(preset)}
      title={preset.name} onclick={() => onapply(preset)}>
      <span class="swatch" style:background={swatchStyle(type, preset.values)}></span>
      <span class="name">{preset.name}</span>
    </button>
  {/each}
</div>

<style>
.presets { display:grid; grid-template-columns:repeat(6, minmax(0, 1fr)); gap:6px 4px; margin-top:12px; }
.preset { display:flex; flex-direction:column; align-items:center; gap:4px; min-width:0; padding:4px 0 2px; color:var(--muted); background:transparent; border:1px solid transparent; border-radius:var(--r-md); cursor:pointer; }
.preset:hover { color:var(--text); background:var(--hover); }
.preset:focus-visible { outline:2px solid var(--accent); outline-offset:1px; }
.preset[aria-pressed='true'] { color:var(--text); border-color:var(--line-strong); background:var(--panel-raised); }
.swatch { width:32px; height:32px; border-radius:50%; box-shadow:inset 0 0 0 1px rgb(255 255 255 / .08), 0 2px 6px rgb(0 0 0 / .45); }
.sky .swatch { width:100%; max-width:40px; height:28px; border-radius:var(--r-sm); }
.name { max-width:100%; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:10px; line-height:12px; }
</style>
