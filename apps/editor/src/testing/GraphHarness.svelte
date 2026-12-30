<script lang="ts">
  import { SvelteFlowProvider } from '@xyflow/svelte';
  import GraphEditor from '../lib/GraphEditor.svelte';
  import TimelineKeys from '../lib/TimelineKeys.svelte';
  import Timeline from '../lib/Timeline.svelte';
  import { onMount } from 'svelte';
  import { engine, type Telemetry } from '../lib/engine';
  import type { GraphDocument, SpatialSelection } from '../lib/graph-types';
  import { startViewportHandles } from '../lib/viewport-handles';
  import RenderDialog from '../lib/RenderDialog.svelte';

  // The timeline strip, wired to the editor the way App wires it.
  let activeDocument = $state<GraphDocument | null>(null);
  let selectedNode = $state<string | null>(null);
  const duration = 12;
  // Polled like App polls the engine; tests set window.__grafixTelemetry.
  let telemetry = $state<Telemetry | null>(null);
  // Viewport handles, wired as App wires them; tests pick the tool and snap.
  let spatial = $state<SpatialSelection | null>(null);
  // The Render dialog as App opens it; tests read the settings it starts with.
  let renderOpen = $state(false);
  onMount(() => {
    const timer = setInterval(() => (telemetry = engine.telemetry()), 100);
    const stop = startViewportHandles(() => {
      const t = window as unknown as { __grafixTool?: 'position' | 'rotation' | 'scale'; __grafixSnap?: boolean };
      return { id: spatial?.active ? spatial.id : null, tool: t.__grafixTool ?? 'position', snap: !!t.__grafixSnap };
    });
    return () => { clearInterval(timer); stop(); };
  });
</script>
<div class="harness">
  <SvelteFlowProvider>
    <GraphEditor ready={true} {telemetry}
      onSelect={(id) => (selectedNode = id)}
      onSpatialSelection={(value) => (spatial = value)}
      onGraphChange={(value) => (activeDocument = value)}
      onRender={() => (renderOpen = true)}/>
  </SvelteFlowProvider>
  {#if renderOpen}
    <RenderDialog output={activeDocument?.output ?? null} loopLength={activeDocument?.timeline?.duration ?? duration}
      progress={null} error={null}
      onstart={(settings) => { (window as unknown as Record<string, unknown>).__grafixRenderStart = settings; renderOpen = false; }}
      oncancel={() => {}} onclose={() => (renderOpen = false)}/>
  {/if}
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
