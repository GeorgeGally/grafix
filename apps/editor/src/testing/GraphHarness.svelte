<script lang="ts">
  import { SvelteFlowProvider } from '@xyflow/svelte';
  import GraphEditor from '../lib/GraphEditor.svelte';
  import TimelineKeys from '../lib/TimelineKeys.svelte';
  import Timeline from '../lib/Timeline.svelte';
  import { onMount } from 'svelte';
  import { engine, type Telemetry } from '../lib/engine';
  import type { GraphDocument } from '../lib/graph-types';

  // The timeline strip, wired to the editor the way App wires it.
  let activeDocument = $state<GraphDocument | null>(null);
  let selectedNode = $state<string | null>(null);
  const duration = 12;
  // Polled like App polls the engine; tests set window.__grafixTelemetry.
  let telemetry = $state<Telemetry | null>(null);
  onMount(() => {
    const timer = setInterval(() => (telemetry = engine.telemetry()), 100);
    return () => clearInterval(timer);
  });
</script>
<div class="harness">
  <SvelteFlowProvider>
    <GraphEditor ready={true} {telemetry}
      onSelect={(id) => (selectedNode = id)}
      onGraphChange={(value) => (activeDocument = value)}/>
  </SvelteFlowProvider>
  <div class="timeline" aria-label="Animation transport">
    <TimelineKeys document={activeDocument} node={selectedNode} {duration}
      onseek={(seconds) => engine.setPlayback(seconds, false, 1, duration)}/>
  </div>
  <!-- Like App, the timeline shows once something is keyed. -->
  {#if activeDocument?.tracks?.length}
    <div class="dock">
      <Timeline document={activeDocument} selected={selectedNode} {duration}
        seconds={telemetry?.playback?.seconds ?? 0}
        onseek={(seconds) => engine.setPlayback(seconds, false, 1, duration)}/>
    </div>
  {/if}
</div>
<style>
  .harness { display:grid; grid-template-rows:minmax(0,1fr) 28px auto; height:100%; }
  .timeline { position:relative; margin:0 12px; }
  .dock { height:176px; }
</style>
