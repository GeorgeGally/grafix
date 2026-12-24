<script lang="ts">
  import { SvelteFlowProvider } from '@xyflow/svelte';
  import GraphEditor from '../lib/GraphEditor.svelte';
  import TimelineKeys from '../lib/TimelineKeys.svelte';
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
</div>
<style>
  .harness { display:grid; grid-template-rows:minmax(0,1fr) 28px; height:100%; }
  .timeline { position:relative; margin:0 12px; }
</style>
