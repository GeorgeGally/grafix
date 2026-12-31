<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import GraphEditor from './lib/GraphEditor.svelte';
  import TimelineKeys from './lib/TimelineKeys.svelte';
  import Timeline from './lib/Timeline.svelte';
  import type { SpatialSelection, GraphDocument } from './lib/graph-types';
  import { SvelteFlowProvider } from '@xyflow/svelte';
  import {
    counters,
    installGpuProbes,
    onGpuEvent,
    probeBrowser,
    simulateDeviceLoss,
    simulateValidationError,
    type BrowserCapabilities,
  } from './lib/gpu-probe';
  import { engine, startEngine, type Telemetry } from './lib/engine';
  import { startViewportHandles } from './lib/viewport-handles';
  import { runBench, type BenchResult } from './lib/bench';
  import { LiveInputs, type AudioSource } from './lib/live.svelte';
  import { MediaFeeds, readMedia } from './lib/media';
  import RenderDialog, { type RenderSettings } from './lib/RenderDialog.svelte';
  import { framesSink, frameCount, renderFrames, videoSink, type RenderProgress } from './lib/render';
  import { exportFolderName } from './lib/export';
  import { messages } from './lib/messages.svelte';

  type Overlay = { title: string; message: string; action: 'reload' | 'none' } | null;

  let telemetry = $state<Telemetry | null>(null);
  let drawsPerFrame = $state(0);
  let browser = $state<BrowserCapabilities | null>(null);
  let overlay = $state<Overlay>(null);
  let gpuErrors = $state<string[]>([]);
  let benchProgress = $state<string | null>(null);
  let benchResults = $state<BenchResult[] | null>(null);
  let copied = $state(false);
  let engineFailed = $state(false);
  let selectedSpatial = $state<SpatialSelection | null>(null);
  let playback = $state({seconds: 0, playing: true, rate: 1, duration: 12});
  let scrubbing = $state(false);
  function applyPlayback(change: Partial<typeof playback> = {}) {
    playback = {...playback, ...change};
    engine.setPlayback(playback.seconds, playback.playing, playback.rate, playback.duration);
  }
  let activeDocument = $state<GraphDocument | null>(null);
  let selectedNode = $state<string | null>(null);
  // Sound, MIDI, pointer and video feeds into the running graph.
  let live = $state<LiveInputs | null>(null);
  let media: MediaFeeds | null = null;
  let audioFile = $state<HTMLInputElement | undefined>(undefined);
  const usesAudio = $derived(activeDocument?.nodes.some((n) => n.type === 'input.audio') ?? false);
  $effect(() => {
    const doc = activeDocument ? $state.snapshot(activeDocument) as GraphDocument : null;
    media?.sync(doc);
    void live?.syncMidi(doc);
  });
  function chooseAudio(source: AudioSource) {
    if (source === 'file') audioFile?.click();
    else void live?.setSource(source);
  }
  // The project's loop length drives playback whenever it changes.
  $effect(() => {
    const duration = activeDocument?.timeline?.duration;
    if (duration && duration !== playback.duration) applyPlayback({ duration });
  });
  const output = $derived(activeDocument?.output ?? null);
  function startExample(document: GraphDocument) {
    applyPlayback({ seconds: 0, playing: true, duration: document.timeline?.duration ?? playback.duration });
  }
  // Play: the scene alone, full screen, still live and interactive.
  let playing = $state(false);
  let playIdle = $state(false);
  let playIdleTimer: ReturnType<typeof setTimeout> | undefined;
  function wakePlay() {
    playIdle = false;
    clearTimeout(playIdleTimer);
    playIdleTimer = setTimeout(() => (playIdle = true), 2500);
  }
  function enterPlay() {
    if (playing) return;
    playing = true;
    wakePlay();
    void document.documentElement.requestFullscreen?.().catch(() => {});
  }
  function exitPlay() {
    if (!playing) return;
    playing = false;
    clearTimeout(playIdleTimer);
    if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
  }
  function onFullscreenChange() {
    // Leaving full screen (Esc) also leaves Play.
    if (!document.fullscreenElement) exitPlay();
  }
  // Render: the canvas is held at the output size while the engine steps
  // through the animation frame by frame.
  let renderOpen = $state(false);
  let renderProgress = $state<RenderProgress | null>(null);
  let renderError = $state<string | null>(null);
  let renderTarget = $state<{ width: number; height: number } | null>(null);
  let renderAbort: AbortController | null = null;
  let pictureSize = $state({ width: 0, height: 0 });
  const renderScale = $derived(renderTarget && pictureSize.width
    ? Math.min(1, pictureSize.width * devicePixelRatio / renderTarget.width, pictureSize.height * devicePixelRatio / renderTarget.height)
    : 1);
  const canvasElement = () => document.getElementById('grafix-canvas') as HTMLCanvasElement;
  function saveFile(blob: Blob, name: string) {
    const url = URL.createObjectURL(blob);
    const link = Object.assign(document.createElement('a'), { href: url, download: name });
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  async function canvasAt(width: number, height: number) {
    const started = performance.now();
    while (performance.now() - started < 3000) {
      const size = engine.telemetry().window;
      if (size && Math.abs(size.physical_width - width) <= 1 && Math.abs(size.physical_height - height) <= 1) return;
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
    throw new Error(`The canvas did not reach ${width} × ${height}.`);
  }
  async function startRender(settings: RenderSettings) {
    if (renderProgress) return;
    const name = exportFolderName(activeDocument?.name ?? '');
    const job = { width: settings.width, height: settings.height, fps: settings.fps, seconds: settings.seconds };
    renderError = null;
    let folder: FileSystemDirectoryHandle | null = null;
    if (settings.format === 'frames') {
      const pick = (window as unknown as { showDirectoryPicker?: (options: object) => Promise<FileSystemDirectoryHandle> }).showDirectoryPicker;
      if (!pick) { renderError = 'This browser cannot write image files to a folder.'; return; }
      try {
        folder = await pick({ id: 'grafix-render', mode: 'readwrite' });
      } catch {
        return; // The folder picker was dismissed.
      }
    }
    const before = { ...playback };
    renderAbort = new AbortController();
    renderProgress = { frame: 0, frames: frameCount(job) };
    renderTarget = { width: job.width, height: job.height };
    try {
      await canvasAt(job.width, job.height);
      applyPlayback({ seconds: 0, playing: true, rate: 1 });
      const sink = folder ? framesSink(folder, name, job) : await videoSink(job);
      const blob = await renderFrames(canvasElement(), engine, job, sink,
        { signal: renderAbort.signal, onProgress: (progress) => (renderProgress = progress) });
      if (blob) saveFile(blob, name + '.mp4');
      renderOpen = false;
      messages.report(blob ? `Rendered ${name}.mp4` : `Rendered ${renderProgress?.frames ?? 0} frames to ${folder?.name ?? 'the folder'}`);
    } catch (cause) {
      if ((cause as DOMException)?.name === 'AbortError') renderOpen = false;
      else {
        renderError = cause instanceof Error ? cause.message : String(cause);
        messages.report('Render failed: ' + renderError, 'error');
      }
    } finally {
      renderAbort = null;
      renderProgress = null;
      renderTarget = null;
      applyPlayback(before);
    }
  }
  // Right-click in the viewport opens its menu; right-drag still pans, so
  // the menu waits for the button to come up without the pointer moving.
  let rightDown: { x: number; y: number; moved: boolean } | null = null;
  function viewportPointerDown(event: PointerEvent) {
    if (event.button === 2) rightDown = { x: event.clientX, y: event.clientY, moved: false };
  }
  function viewportPointerMove(event: PointerEvent) {
    if (rightDown && Math.hypot(event.clientX - rightDown.x, event.clientY - rightDown.y) > 4) rightDown.moved = true;
  }
  function viewportPointerUp(event: PointerEvent) {
    const down = rightDown;
    rightDown = null;
    if (event.button !== 2 || !down || down.moved || playing || renderTarget) return;
    const selected = selectedSpatial?.active ? selectedSpatial : null;
    window.dispatchEvent(new CustomEvent('grafix:viewport-menu', { detail: { x: event.clientX, y: event.clientY, items: [
      { label: selected ? 'Frame ' + selected.title : 'Frame selected', shortcut: 'F', disabled: !selected,
        run: () => selected && engine.frameNode(selected.id) },
      { label: 'Reset camera', run: () => engine.resetCamera() },
      'separator',
      { label: 'Play full screen', shortcut: 'P', run: enterPlay },
      { label: 'Render…', run: () => { renderError = null; renderOpen = true; } },
      { label: outputWindow ? 'Close output window' : 'Output window', run: toggleOutputWindow },
    ] } }));
  }
  // A second window showing the picture live, for a projector or screen.
  let outputWindow = $state<Window | null>(null);
  function toggleOutputWindow() {
    if (outputWindow && !outputWindow.closed) { outputWindow.close(); outputWindow = null; return; }
    const win = window.open('', 'grafix-output', 'popup,width=960,height=540');
    if (!win) {
      messages.report('The browser blocked the output window.', 'error');
      return;
    }
    const stream = canvasElement().captureStream(60);
    const page = win.document;
    page.title = (activeDocument?.name ?? 'Grafix') + ' output';
    page.body.replaceChildren();
    Object.assign(page.body.style, { margin: '0', background: '#000', overflow: 'hidden', cursor: 'none' });
    const video = page.createElement('video');
    Object.assign(video, { muted: true, autoplay: true, playsInline: true, srcObject: stream });
    Object.assign(video.style, { display: 'block', width: '100vw', height: '100vh', objectFit: 'contain' });
    // Double-click fills the screen the window is on.
    video.ondblclick = () => void (page.fullscreenElement ? page.exitFullscreen() : video.requestFullscreen());
    page.body.append(video);
    void video.play().catch(() => {});
    win.addEventListener('pagehide', () => {
      stream.getTracks().forEach((track) => track.stop());
      if (outputWindow === win) outputWindow = null;
    });
    outputWindow = win;
  }
  let showDiagnostics = $state(false);
  // The timeline docks under the transport. It opens by itself the first
  // time a setting gets a key, and its top edge drags to resize it.
  let timelineOpen = $state(false);
  let timelineHeight = $state(innerHeight >= 1200 ? 240 : 176);
  let keyedCount = 0;
  $effect(() => {
    const count = activeDocument?.tracks?.length ?? 0;
    if (count > keyedCount && keyedCount === 0 && !timelineOpen) timelineOpen = true;
    keyedCount = count;
  });
  let timelineResize: { pointer: number; y: number; height: number } | null = null;
  function beginTimelineResize(event: PointerEvent) {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    timelineResize = { pointer: event.pointerId, y: event.clientY, height: timelineHeight };
  }
  function moveTimelineResize(event: PointerEvent) {
    if (!timelineResize || timelineResize.pointer !== event.pointerId) return;
    const viewport = (event.currentTarget as HTMLElement).closest('.viewport') as HTMLElement | null;
    const room = Math.max(120, (viewport?.clientHeight ?? 600) - 160);
    timelineHeight = Math.round(Math.min(room, Math.max(96, timelineResize.height + timelineResize.y - event.clientY)));
  }
  function endTimelineResize() { timelineResize = null; }
  let viewportShare = $state(54);
  let resizingViewport = false;
  let viewportTool = $state<'position' | 'rotation' | 'scale'>('position');
  let viewportSnap = $state(false);
  let viewportDrag: {
    axis: 'x' | 'y' | 'z';
    pointerId: number;
    x: number;
    y: number;
  } | null = null;

  function beginStageResize(event: PointerEvent) {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    resizingViewport = true;
    event.preventDefault();
  }
  function moveStageResize(event: PointerEvent) {
    const stage = (event.currentTarget as HTMLElement).parentElement;
    if (!resizingViewport || !stage) return;
    const box = stage.getBoundingClientRect();
    viewportShare = Math.max(20, Math.min(80, (event.clientY - box.top) / box.height * 100));
  }
  function endStageResize() { resizingViewport = false; }

  function notifyTransform(phase: 'begin' | 'update' | 'end',
    axis: 'x' | 'y' | 'z', delta = 0) {
    window.dispatchEvent(new CustomEvent('grafix:viewport-transform', {
      detail: { phase, axis, delta, tool: viewportTool, snap: viewportSnap },
    }));
  }

  function beginViewportDrag(event: PointerEvent, axis: 'x' | 'y' | 'z') {
    if (!selectedSpatial?.active) return;
    (event.currentTarget as HTMLButtonElement).setPointerCapture(event.pointerId);
    viewportDrag = { axis, pointerId: event.pointerId, x: event.clientX, y: event.clientY };
    notifyTransform('begin', axis);
    event.preventDefault();
    event.stopPropagation();
  }

  function moveViewportDrag(event: PointerEvent) {
    if (!viewportDrag || viewportDrag.pointerId !== event.pointerId) return;
    const delta = viewportDrag.axis === 'y'
      ? viewportDrag.y - event.clientY
      : event.clientX - viewportDrag.x;
    // Small, fixed world-unit sensitivity so movements are deliberate.
    const sensitivity = viewportTool === 'rotation' ? 0.75
      : viewportTool === 'scale' ? 0.0075 : 0.02;
    notifyTransform('update', viewportDrag.axis, delta * sensitivity);
    viewportDrag.x = event.clientX;
    viewportDrag.y = event.clientY;
    event.preventDefault();
    event.stopPropagation();
  }

  function endViewportDrag(event: PointerEvent) {
    if (!viewportDrag || viewportDrag.pointerId !== event.pointerId) return;
    notifyTransform('end', viewportDrag.axis);
    viewportDrag = null;
    event.stopPropagation();
  }

  function viewportShortcuts(event: KeyboardEvent) {
    if (playing) {
      if (event.key === 'Escape') { event.preventDefault(); exitPlay(); }
      return;
    }
    if (!selectedSpatial?.active || event.metaKey || event.ctrlKey || event.altKey ||
      event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement ||
      event.target instanceof HTMLSelectElement) return;
    if (event.key.toLowerCase() === 'w') viewportTool = 'position';
    if (event.key.toLowerCase() === 'e') viewportTool = 'rotation';
    if (event.key.toLowerCase() === 'r') viewportTool = 'scale';
  }

  // Engine and GPU errors join the message log, each once. The engine's own
  // list is authoritative; the JS-side device listener only fills in when
  // the engine cannot report (e.g. it is wedged).
  const logged = new Set<string>();
  $effect(() => {
    const engineErrors = telemetry?.errors ?? [];
    const source = engineErrors.length > 0 ? 'engine' : 'gpu';
    for (const text of engineErrors.length > 0 ? engineErrors : gpuErrors) {
      if (logged.has(text)) continue;
      logged.add(text);
      untrack(() => messages.report(text.length > 400 ? text.slice(0, 400) + '…' : text, 'error', source));
    }
  });

  function report() {
    return {
      collected_at: new Date().toISOString(),
      browser,
      engine: telemetry?.render ?? null,
      canvas: telemetry?.window ?? null,
    };
  }

  async function copyReport() {
    await navigator.clipboard.writeText(JSON.stringify(report(), null, 2));
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  async function bench() {
    benchResults = null;
    benchProgress = 'starting';
    try {
      const results = await runBench(undefined, (done, total) => {
        benchProgress = `${done} / ${total}`;
      });
      benchResults = results;
      (window as unknown as Record<string, unknown>).__grafixBench = results;
    } catch (cause) {
      messages.report('Benchmark failed: ' + String(cause), 'error');
    } finally {
      benchProgress = null;
      // The benchmark writes imperative render parameters only. Restore the
      // latest saved graph even after a failed/incomplete benchmark.
      if (activeDocument) {
        try {
          engine.loadGraph(JSON.stringify($state.snapshot(activeDocument)));
        } catch (cause) {
          messages.report('Could not restore the project after benchmarking: ' + String(cause), 'error');
        }
      }
    }
  }

  function simulateLoss() {
    if (!simulateDeviceLoss()) gpuErrors = [...gpuErrors, 'No engine GPU device captured yet.'];
  }

  let stopHandles = () => {};
  onMount(() => {
    let lostAtInit = -1;
    const offGpu = onGpuEvent((event) => {
      if (event.kind === 'device-lost') {
        lostAtInit = telemetry?.renderer_inits ?? 0;
        overlay = {
          title: 'GPU device lost',
          message: `${event.reason}${event.message ? `: ${event.message}` : ''}`,
          action: 'reload',
        };
      } else {
        if (!gpuErrors.includes(event.message)) gpuErrors = [...gpuErrors.slice(-4), event.message];
      }
    });
    const onFatal = (event: Event) => {
      overlay = {
        title: 'Engine stopped',
        message: String((event as CustomEvent).detail),
        action: 'reload',
      };
    };
    window.addEventListener('grafix:fatal', onFatal);

    let timer: ReturnType<typeof setInterval> | undefined;
    let detachPointer = () => {};
    let lastDraws = 0;
    let lastFrame = 0;

    (async () => {
      installGpuProbes();
      browser = await probeBrowser();
      if (browser.unsupportedReason) {
        overlay = {
          title: 'WebGPU unavailable',
          message: `${browser.unsupportedReason} This build renders with WebGPU only; there is no WebGL fallback.`,
          action: 'none',
        };
        engineFailed = true;
        return;
      }
      try {
        await startEngine('#grafix-canvas');
      } catch (err) {
        overlay = { title: 'Engine failed to start', message: String(err), action: 'reload' };
        engineFailed = true;
        return;
      }
      live = new LiveInputs(engine);
      detachPointer = live.attachPointer(document.getElementById('grafix-canvas')!);
      // Handles on the edited object; none in Play.
      stopHandles = startViewportHandles(() => ({
        id: !playing && !renderTarget && selectedSpatial?.active ? selectedSpatial.id : null,
        tool: viewportTool,
        snap: viewportSnap,
        at: selectedSpatial?.position,
      }));
      media = new MediaFeeds(engine, readMedia, (problem) => {
        messages.report(problem, 'error');
      });
      if (activeDocument) media.sync($state.snapshot(activeDocument) as GraphDocument);
      timer = setInterval(() => {
        const t = engine.telemetry();
        const frames = t.frame - lastFrame;
        if (frames > 0) drawsPerFrame = (counters.draws - lastDraws) / frames;
        lastDraws = counters.draws;
        lastFrame = t.frame;
        if (lostAtInit >= 0 && t.renderer_inits > lostAtInit && !t.device_lost) {
          overlay = null;
          lostAtInit = -1;
          messages.report('GPU device was lost and the renderer recovered.');
        }
        if (t.rendering_stopped && !overlay) {
          overlay = {
            title: 'Rendering stopped',
            message: t.errors[t.errors.length - 1] ?? 'The GPU reported an error.',
            action: 'reload',
          };
        }
        telemetry = t;
        if (t.playback && !scrubbing) {
          playback = { seconds: t.playback.seconds, playing: t.playback.playing,
            rate: t.playback.rate, duration: t.playback.duration };
        }
        const picked = engine.takeSelection();
        if (picked) window.dispatchEvent(new CustomEvent('grafix:viewport-select', { detail: picked }));
      }, 250);
      (window as unknown as Record<string, unknown>).__grafix = {
        engine,
        live,
        counters,
        report,
        runBench,
        simulateDeviceLoss,
        simulateValidationError,
      };
      if (new URLSearchParams(location.search).has('bench')) {
        await new Promise((r) => setTimeout(r, 3000));
        await bench();
      }
    })();

    return () => {
      stopHandles();
      offGpu();
      window.removeEventListener('grafix:fatal', onFatal);
      clearInterval(timer);
      detachPointer();
      live?.stop();
      media?.stop();
    };
  });
</script>

<svelte:window onkeydown={viewportShortcuts} onpointermove={() => playing && wakePlay()}
  onpagehide={() => outputWindow?.close()}/>
<svelte:document onfullscreenchange={onFullscreenChange}/>
{#if renderOpen}
  <RenderDialog output={output} loopLength={playback.duration} progress={renderProgress} error={renderError}
    onstart={startRender} oncancel={() => renderAbort?.abort()} onclose={() => (renderOpen = false)}/>
{/if}
{#snippet viewport()}
  <section class="viewport" style:--timeline-h={timelineOpen ? timelineHeight + 'px' : '0px'}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="picture" onpointerdown={viewportPointerDown} onpointermove={viewportPointerMove}
      onpointerup={viewportPointerUp} oncontextmenu={(event) => event.preventDefault()}
      bind:clientWidth={pictureSize.width} bind:clientHeight={pictureSize.height}>
      <!-- With an output size, the render keeps its aspect inside the pane.
           While rendering, the canvas is the output size, shown scaled down. -->
      <div class="picture-frame" class:framed={!!output && !renderTarget} class:rendering={!!renderTarget}
        style:--render-w={renderTarget ? renderTarget.width / devicePixelRatio + 'px' : null}
        style:--render-h={renderTarget ? renderTarget.height / devicePixelRatio + 'px' : null}
        style:--render-scale={renderScale}
        style:--aspect={output ? output.width / output.height : null}
        data-output={output ? output.width + 'x' + output.height : null}>
        <canvas id="grafix-canvas" tabindex="-1"></canvas>
      </div>
    </div>
    {#if !telemetry && !engineFailed}
      <p class="starting" role="status">Starting engine…</p>
    {/if}
    {#if playing}
      <button class="exit-play" onclick={exitPlay} aria-label="Exit play" title="Exit play (Esc)">
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8"/></svg>
      </button>
    {/if}
    <div class="transport" aria-label="Animation transport">
      <button aria-label={playback.playing ? 'Pause animation' : 'Play animation'}
        onclick={() => applyPlayback({playing: !playback.playing})}>
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" fill="currentColor">
          {#if playback.playing}<rect x="3.5" y="2.5" width="3" height="11" rx="1"/><rect x="9.5" y="2.5" width="3" height="11" rx="1"/>
          {:else}<path d="M4 2.6v10.8a.6.6 0 0 0 .9.5l8.6-5.4a.6.6 0 0 0 0-1L4.9 2.1a.6.6 0 0 0-.9.5z"/>{/if}
        </svg>
      </button>
      <span class="transport-time" title="Loop length is a project setting">{playback.seconds.toFixed(1)}<span class="transport-length">{` / ${playback.duration}s`}</span></span>
      <div class="scrub" style:--ticks={Math.max(1, Math.round(playback.duration))}>
        <input type="range" aria-label="Scrub animation timeline"
          style:--fill={Math.min(100, playback.seconds / Math.max(playback.duration, 0.01) * 100) + '%'}
          min="0" max={playback.duration} step="0.01" value={playback.seconds}
          onpointerdown={() => (scrubbing = true)}
          oninput={(event) => applyPlayback({seconds: Number(event.currentTarget.value), playing: false})}
          onpointerup={() => (scrubbing = false)}
          onblur={() => (scrubbing = false)}/>
        <TimelineKeys document={activeDocument} node={selectedNode} duration={playback.duration}
          onseek={(seconds) => applyPlayback({ seconds, playing: false })}/>
      </div>
      <select aria-label="Animation playback speed" value={String(playback.rate)}
        onchange={(event) => applyPlayback({rate: Number(event.currentTarget.value)})}>
        <option value="0.25">¼×</option><option value="0.5">½×</option>
        <option value="1">1×</option><option value="2">2×</option><option value="4">4×</option>
      </select>
      {#if usesAudio && live}
        <span class="audio-source">
          <i class="audio-level" style:--level={live.bands.level} aria-hidden="true"></i>
          <select aria-label="Audio source" value={live.source}
            onchange={(event) => chooseAudio(event.currentTarget.value as AudioSource)}>
            <option value="off">No sound</option>
            <option value="microphone">Microphone</option>
            <option value="file">Audio file…</option>
            <option value="beat">Test beat</option>
          </select>
          <input type="file" accept="audio/*" hidden bind:this={audioFile}
            aria-label="Audio file"
            onchange={(event) => {
              const file = event.currentTarget.files?.[0];
              event.currentTarget.value = '';
              if (file) void live?.setSource('file', file);
            }}/>
        </span>
      {/if}
      <button class="diagnostics-toggle" aria-pressed={timelineOpen}
        onclick={() => (timelineOpen = !timelineOpen)}>Timeline</button>
      <button class="diagnostics-toggle" aria-pressed={!!outputWindow} disabled={!telemetry}
        title="Show the picture in a second window, for another screen"
        onclick={toggleOutputWindow}>Output</button>
      <button class="diagnostics-toggle" aria-pressed={showDiagnostics}
        onclick={() => (showDiagnostics = !showDiagnostics)}>
        {showDiagnostics ? 'Hide stats' : 'Stats'}
      </button>
    </div>
    {#if timelineOpen}
      <div class="timeline-dock" style:height={timelineHeight + 'px'}>
        <button type="button" class="timeline-resize" aria-label="Resize timeline"
          onpointerdown={beginTimelineResize} onpointermove={moveTimelineResize}
          onpointerup={endTimelineResize} onpointercancel={endTimelineResize}></button>
        <Timeline document={activeDocument} selected={selectedNode} seconds={playback.seconds}
          duration={playback.duration} onseek={(seconds) => applyPlayback({ seconds, playing: false })}/>
      </div>
    {/if}
    {#if selectedSpatial}
      <div class="viewport-transform" aria-label="Selected object transform">
        <div class="viewport-transform-title">
          <strong>{selectedSpatial.title}</strong>
          {#if !selectedSpatial.active}<small>Not connected</small>{/if}
        </div>
        <div class="viewport-tools" role="group" aria-label="Viewport transform mode">
          {#each [{id:'position', title:'Move', key:'W'}, {id:'rotation',title:'Rotate', key:'E'}, {id:'scale',title:'Scale', key:'R'}] as tool (tool.id)}
            <button class:active={viewportTool === tool.id} title={tool.title + ' (' + tool.key + ')'}
              aria-label={tool.title + ' selected object'} aria-pressed={viewportTool === tool.id}
              onclick={() => (viewportTool = tool.id as typeof viewportTool)}>{tool.title}</button>
          {/each}
          <label><input type="checkbox" bind:checked={viewportSnap}/> Snap</label>
        </div>
        <div class="viewport-axes">
          {#each ['x', 'y', 'z'] as axis}
            <button
              class={'viewport-axis axis-' + axis}
              aria-label={'Drag to ' + viewportTool + ' ' + selectedSpatial.title + ' on ' + axis.toUpperCase()}
              title={'Drag to change ' + viewportTool + ' ' + axis.toUpperCase()}
              disabled={!selectedSpatial.active}
              onpointerdown={(event) => beginViewportDrag(event, axis as 'x' | 'y' | 'z')}
              onpointermove={moveViewportDrag}
              onpointerup={endViewportDrag}
              onpointercancel={endViewportDrag}>
              {axis.toUpperCase()}
              <span>{viewportTool === 'position' ? selectedSpatial.position[axis as 'x' | 'y' | 'z'].toFixed(2) : '↔'}</span>
            </button>
          {/each}
        </div>
      </div>
    {/if}
    {#if overlay}
      <div class="overlay" role="alertdialog" aria-labelledby="overlay-title">
        <div class="overlay-card">
          <h1 id="overlay-title">{overlay.title}</h1>
          <p>{overlay.message}</p>
          {#if overlay.action === 'reload'}
            <button onclick={() => location.reload()}>Reload</button>
          {/if}
        </div>
      </div>
    {/if}
  </section>
  <button type="button" class="stage-divider" aria-label="Resize viewport and graph"
    onpointerdown={beginStageResize} onpointermove={moveStageResize}
    onpointerup={endStageResize} onpointercancel={endStageResize}>
    <span></span>
  </button>
{/snippet}

<main class="shell" class:show-diagnostics={showDiagnostics && !playing} class:playing class:play-idle={playing && playIdle}
  style:--viewport-share={viewportShare + '%'}>
  <SvelteFlowProvider>
    <GraphEditor ready={!!telemetry} {telemetry} suspended={playing} welcome {viewport}
      onSpatialSelection={(value) => (selectedSpatial = value)}
      onSelect={(id) => (selectedNode = id)}
      onGraphChange={(value) => (activeDocument = value)}
      onExample={startExample}
      lastMidi={live?.lastMidi ?? null}
      onPlay={enterPlay}
      onRender={() => { renderError = null; renderOpen = true; }}/>
  </SvelteFlowProvider>
  <footer class="status-bar" aria-label="Engine status">
    {#if telemetry}
      <span><i class="live" aria-hidden="true"></i>{telemetry.fps.toFixed(0)} fps</span>
      <span>{telemetry.frame_ms.toFixed(1)} ms</span>
      <span>CPU {telemetry.cpu_ms.toFixed(2)} ms</span>
      <span>{drawsPerFrame.toFixed(0)} draws</span>
      <span>{telemetry.instances.toLocaleString()} instances</span>
      <span class="grow"></span>
      <span>{telemetry.window.physical_width} × {telemetry.window.physical_height}</span>
      <span>{telemetry.render?.backend ?? 'WebGPU'}</span>
    {:else}
      <span>{engineFailed ? 'Engine not running' : 'Starting engine…'}</span>
    {/if}
  </footer>

  {#if showDiagnostics && !playing}
  <aside class="panel" aria-label="Debug diagnostics">
    <button class="panel-close" onclick={() => (showDiagnostics = false)} aria-label="Close stats" title="Close">
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8"/></svg>
    </button>
    <section>
      <h2>Diagnostics</h2>
      {#if telemetry}
        <dl class="stats">
          <dt>Model</dt><dd>{telemetry.model}</dd>
          <dt>Entities</dt><dd>{telemetry.entities.toLocaleString()}</dd>
          <dt>Instances</dt><dd>{telemetry.instances.toLocaleString()}</dd>
          <dt>Draws / frame</dt><dd>{drawsPerFrame.toFixed(1)}</dd>
          <dt>Indirect draws</dt><dd>{telemetry.indirect_drawing ? 'on' : 'off'}</dd>
          <dt>Compute passes</dt><dd>{telemetry.compute_dispatches.toLocaleString()}</dd>
          <dt>Instance uploads</dt><dd>{telemetry.instance_uploads}</dd>
          <dt>Pipelines</dt><dd>{counters.pipelinesCreated}</dd>
        </dl>
      {:else}
        <p class="muted">{engineFailed ? 'Engine not running' : 'Starting engine…'}</p>
      {/if}
      <div class="actions">
        <button onclick={bench} disabled={!telemetry || benchProgress !== null}>
          {benchProgress ? `Benchmarking ${benchProgress}` : 'Run benchmark'}
        </button>
      </div>
      {#if benchResults}
        <div class="bench">
          <table>
            <thead>
              <tr><th>Mode</th><th>Count</th><th>ms</th><th>CPU</th><th>Draws</th></tr>
            </thead>
            <tbody>
              {#each benchResults as r, i (i)}
                <tr>
                  <td>{r.mode}{r.animate ? '' : ' static'}</td>
                  <td>{r.count.toLocaleString()}</td>
                  <td>{r.frameMsMean}</td>
                  <td>{r.cpuMs}</td>
                  <td>{r.drawsPerFrame}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>

    <section>
      <h2>Device</h2>
      {#if browser?.adapter || telemetry?.render}
        <dl class="stats">
          <dt>Adapter</dt><dd>{telemetry?.render?.adapter_name || browser?.adapter?.description || browser?.adapter?.vendor}</dd>
          <dt>Architecture</dt><dd>{browser?.adapter?.architecture || '—'}</dd>
          <dt>Backend</dt><dd>{telemetry?.render?.backend ?? '—'}</dd>
          <dt>GPU culling</dt><dd>{telemetry?.render?.gpu_preprocessing ?? '—'}</dd>
          <dt>Max storage</dt><dd>{((telemetry?.render?.limits.max_storage_buffer_binding_size ?? 0) / 2 ** 20).toFixed(0)} MiB</dd>
        </dl>
      {/if}
      <div class="actions">
        <button onclick={copyReport} disabled={!browser}>{copied ? 'Copied' : 'Copy report'}</button>
        <button onclick={simulateLoss} disabled={!telemetry}>Simulate device loss</button>
      </div>
    </section>
  </aside>
  {/if}
</main>

<style>
  .shell {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) 24px;
    height: 100%;
  }
  .shell.playing { grid-template-rows: minmax(0, 1fr); }
  .shell.playing .status-bar { display: none; }
  .status-bar {
    grid-column: 1; display: flex; align-items: center; gap: 16px; min-width: 0; padding: 0 12px;
    overflow: hidden; white-space: nowrap; color: var(--muted); background: var(--panel);
    border-top: 1px solid var(--line); font: 11px var(--mono); font-variant-numeric: tabular-nums;
  }
  .status-bar .grow { flex: 1; }
  .status-bar .live { display: inline-block; width: 6px; height: 6px; margin-right: 6px; border-radius: 50%; background: var(--ok); vertical-align: 1px; }
  .shell.playing .stage-divider,
  .shell.playing .viewport > :not(.picture):not(.exit-play):not(.overlay) { display: none; }
  .shell.play-idle { cursor: none; }

  /* Everything that floats over the render shares one surface. */
  .exit-play, .viewport-transform {
    background: rgb(19 20 24 / 0.8);
    backdrop-filter: blur(12px) saturate(1.2);
    -webkit-backdrop-filter: blur(12px) saturate(1.2);
    border: 1px solid rgb(255 255 255 / 0.08);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
  }
  .exit-play {
    position: absolute; z-index: 5; top: 16px; right: 16px; display: grid; place-items: center;
    width: 36px; height: 36px; padding: 0; border-radius: var(--r-lg); color: var(--text);
    transition: opacity .4s var(--ease), background-color var(--fast) var(--ease);
  }
  .exit-play svg { fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; }
  .play-idle .exit-play { opacity: 0; pointer-events: none; }
  .starting {
    position: absolute; inset: 0; display: grid; place-items: center; margin: 0;
    color: var(--muted); pointer-events: none;
  }

  /* The timeline is docked under the render, full width, like a real transport. */
  .transport {
    position: relative; z-index: 4;
    display: flex; align-items: center; gap: 8px; height: 40px;
    padding: 0 8px 0 6px; color: var(--text-2);
    background: var(--panel); border-top: 1px solid var(--line);
  }
  .transport button {
    flex: none; display: grid; place-items: center; width: 28px; height: 28px; padding: 0;
    color: var(--text); background: transparent; border: 0; border-radius: var(--r-md);
  }
  .transport button:hover:not(:disabled) { background: rgb(255 255 255 / 0.08); }
  .scrub { position: relative; flex: 1; min-width: 40px; height: 28px; display: flex; align-items: center; }
  /* One tick a second under the scrub track. */
  .scrub::before {
    content: ''; position: absolute; left: 6px; right: 6px; bottom: 2px; height: 5px; pointer-events: none;
    background: repeating-linear-gradient(to right, var(--line-strong) 0 1px, transparent 1px calc(100% / var(--ticks)));
    border-right: 1px solid var(--line-strong);
  }
  .transport input[type=range] { width: 100%; margin: 0; }
  .transport select { height: 24px; font-size: 11px; }
  .transport select { padding: 0 20px 0 6px; background-position: right 5px center; }
  .transport-length { color: var(--muted); }
  .transport-time { min-width: 40px; color: var(--text); font: 11px var(--mono); font-variant-numeric: tabular-nums; }
  .audio-source { display: flex; align-items: center; gap: 6px; }
  .audio-level { width: 3px; height: 16px; border-radius: 2px; background: linear-gradient(to top, var(--accent) calc(var(--level) * 100%), var(--active) 0); }
  .transport .diagnostics-toggle {
    width: auto; height: 24px; margin-left: 4px; padding: 0 8px;
    color: var(--muted); font-size: 11px; border: 1px solid var(--line-strong);
  }
  .transport .diagnostics-toggle:hover:not(:disabled), .transport .diagnostics-toggle[aria-pressed="true"] { color: var(--text); background: var(--hover); }
  .timeline-dock { position: relative; z-index: 4; min-height: 0; }
  .timeline-resize {
    position: absolute; z-index: 3; top: -3px; left: 0; right: 0; height: 7px; min-height: 0; padding: 0;
    border: 0; border-radius: 0; background: transparent; cursor: row-resize; touch-action: none;
  }
  .timeline-resize:hover:not(:disabled), .timeline-resize:active { background: linear-gradient(transparent 3px, var(--accent) 3px 4px, transparent 4px); }
  .stage-divider {
    position: relative; z-index: 6; display: grid; place-items: center; padding: 0;
    border: 0; border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); border-radius: 0;
    background: var(--panel); cursor: row-resize; touch-action: none;
  }
  .stage-divider::after { content: ''; position: absolute; inset: -3px 0; }
  .stage-divider span { width: 32px; height: 2px; background: var(--line-strong); border-radius: 2px; transition: background-color var(--fast) var(--ease), width var(--fast) var(--ease); }
  .stage-divider:hover:not(:disabled) { background: var(--panel); }
  .stage-divider:hover span, .stage-divider:active span { width: 48px; background: var(--accent); }

  .viewport-transform {
    position: absolute; z-index: 3; top: 12px; right: 12px; width: 232px; padding: 12px;
    border-radius: var(--r-lg); color: var(--text);
  }
  .viewport-transform-title { display: flex; justify-content: space-between; align-items: center; gap: 8px; margin-bottom: 8px; }
  .viewport-transform-title strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
  .viewport-transform-title small { flex: none; color: var(--warn); font-size: 11px; }
  .viewport-tools { display: flex; align-items: center; gap: 2px; margin-bottom: 8px; padding: 2px; background: rgb(0 0 0 / 0.3); border-radius: var(--r-md); }
  .viewport-tools button { flex: 1; height: 24px; padding: 0; background: transparent; border: 0; border-radius: var(--r-sm); color: var(--muted); font-size: 11px; }
  .viewport-tools button:hover:not(:disabled) { background: rgb(255 255 255 / 0.06); color: var(--text); }
  .viewport-tools button.active { background: rgb(255 255 255 / 0.12); color: var(--text); }
  .viewport-tools label { display: flex; align-items: center; gap: 4px; padding: 0 6px; color: var(--muted); font-size: 11px; cursor: pointer; }
  .viewport-axes { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; }
  .viewport-axis {
    display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 6px 4px;
    background: rgb(0 0 0 / 0.25); border: 1px solid rgb(255 255 255 / 0.06); border-radius: var(--r-md);
    touch-action: none; user-select: none; cursor: ew-resize; font-size: 11px; font-weight: 600;
  }
  .viewport-axis:hover:not(:disabled) { background: rgb(255 255 255 / 0.06); border-color: rgb(255 255 255 / 0.12); }
  .viewport-axis span { color: var(--text-2); font: 11px var(--mono); font-variant-numeric: tabular-nums; }
  .viewport-axis.axis-x { color: #e8908a; }
  .viewport-axis.axis-y { color: #8fd19c; cursor: ns-resize; }
  .viewport-axis.axis-z { color: #86aef0; }
  .viewport-axis:disabled { cursor: not-allowed; opacity: 0.4; }
  @media (max-width: 700px) {
    .transport select, .transport-length { display: none; }
    .viewport-transform { width: 200px; padding: 8px; }
    .viewport-tools label { padding: 0 4px; }
  }
  .viewport {
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto auto;
    min-width: 0;
    min-height: 0;
    background: #000;
  }
  .picture { position: relative; display: grid; place-items: center; min-width: 0; min-height: 0; overflow: hidden; container-type: size; }
  .picture-frame { width: 100%; height: 100%; min-height: 0; }
  .picture-frame.rendering {
    position: absolute;
    left: 50%;
    top: 50%;
    width: var(--render-w);
    height: var(--render-h);
    transform: translate(-50%, -50%) scale(var(--render-scale));
  }
  .picture-frame.framed {
    width: min(100cqw, 100cqh * var(--aspect));
    height: min(100cqh, 100cqw / var(--aspect));
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.08);
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 0;
    outline: none;
  }
  .overlay {
    position: absolute;
    z-index: 7;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgb(5 6 8 / 0.8);
    backdrop-filter: blur(4px);
  }
  .overlay-card {
    max-width: 440px;
    padding: 24px;
    background: var(--panel-raised);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-float);
  }
  .overlay-card h1 { font-size: 15px; }
  .overlay-card p {
    margin: 8px 0 0;
    color: var(--text-2);
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .overlay-card button { height: 32px; margin-top: 24px; padding: 0 16px; color: #fff; background: var(--accent); border-color: transparent; font-weight: 600; }
  .overlay-card button:hover:not(:disabled) { background: var(--accent-strong); border-color: transparent; }

  /* Stats float over the editor instead of taking a column from it. */
  .panel {
    position: fixed;
    z-index: 40;
    right: 12px;
    bottom: 36px;
    width: 300px;
    max-height: min(640px, calc(100vh - 120px));
    overflow-y: auto;
    background: var(--panel-raised);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-float);
    animation: appear var(--fast) var(--ease);
  }
  @keyframes appear { from { opacity: 0; transform: translateY(4px); } }
  .panel-close {
    position: absolute;
    top: 10px;
    right: 10px;
    display: grid;
    place-items: center;
    width: var(--control-h);
    height: var(--control-h);
    padding: 0;
    color: var(--text-2);
    background: transparent;
    border-color: transparent;
  }
  .panel-close:hover:not(:disabled) { color: var(--text); background: var(--hover); border-color: transparent; }
  .panel-close svg { fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; }
  .panel section {
    padding: 16px 16px 24px;
    border-bottom: 1px solid var(--line);
  }
  .panel section:last-of-type { border-bottom: 0; }
  .panel h2 { margin-bottom: 12px; }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 24px;
  }
  .actions button { height: var(--control-h); }
  .stats {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 8px 12px;
    margin: 0;
  }
  .stats dt { color: var(--muted); }
  .stats dd {
    margin: 0;
    text-align: right;
    font-family: var(--mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .muted { color: var(--muted); margin: 0; }
  .bench { margin-top: 16px; overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font: 11px var(--mono); font-variant-numeric: tabular-nums; }
  th, td { padding: 4px; text-align: right; white-space: nowrap; border-bottom: 1px solid var(--line); }
  th:first-child, td:first-child { text-align: left; }
  th { color: var(--muted); font-weight: 500; }
</style>
