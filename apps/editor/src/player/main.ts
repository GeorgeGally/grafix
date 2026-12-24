// Standalone player for an exported project: the scene only, live, with no
// editor. Loads project.grafix.json and the assets next to it.

import './player.css';
import { engine, startEngine } from '../lib/engine';
import type { GraphDocument } from '../lib/graph-types';
import { MEDIA_MANIFEST, type MediaManifest } from '../lib/export';
import { LiveInputs } from '../lib/live.svelte';
import { MediaFeeds, mediaIds, type StoredMedia } from '../lib/media';

const root = document.querySelector<HTMLElement>('.player')!;
const message = document.getElementById('message')!;
const fullscreenButton = document.getElementById('fullscreen') as HTMLButtonElement;
const audioButton = document.getElementById('audio') as HTMLButtonElement;

function show(text: string, detail = '') {
  message.replaceChildren(document.createTextNode(text));
  if (detail) {
    const small = document.createElement('small');
    small.textContent = detail;
    message.append(small);
  }
  message.hidden = false;
}

const WEBGPU_HELP = 'Open it in a current desktop Chrome or Edge (version 113 or newer), '
  + 'or another browser with WebGPU turned on.';

async function webgpuProblem(): Promise<string | null> {
  const gpu = (navigator as Navigator & { gpu?: { requestAdapter(): Promise<unknown> } }).gpu;
  if (!gpu) return 'This browser has no WebGPU.';
  try {
    if (!(await gpu.requestAdapter())) return 'WebGPU is available but found no usable graphics adapter.';
  } catch {
    return 'WebGPU is available but found no usable graphics adapter.';
  }
  return null;
}

async function fetchBytes(path: string): Promise<Uint8Array> {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`Missing ${path}`);
  return new Uint8Array(await response.arrayBuffer());
}

function toggleFullscreen() {
  if (document.fullscreenElement) void document.exitFullscreen();
  else void root.requestFullscreen?.().catch(() => {});
}

// Controls fade out with the cursor after a moment of stillness.
let idleTimer: ReturnType<typeof setTimeout> | undefined;
function wake() {
  root.classList.remove('idle');
  clearTimeout(idleTimer);
  idleTimer = setTimeout(() => root.classList.add('idle'), 2500);
}

async function play() {
  const problem = await webgpuProblem();
  if (problem) {
    show(problem + ' This piece renders with WebGPU only.', WEBGPU_HELP);
    return;
  }
  let project: GraphDocument & { timeline?: { duration?: number } };
  try {
    const response = await fetch('project.grafix.json');
    if (!response.ok) throw new Error('project.grafix.json is missing');
    project = await response.json();
  } catch (cause) {
    show('Could not open the project.', String(cause));
    return;
  }
  document.title = project.name || 'Grafix';
  window.addEventListener('grafix:fatal', (event) => {
    show('The engine stopped.', String((event as CustomEvent).detail));
  });
  try {
    await startEngine('#grafix-canvas');
    for (const node of project.nodes) {
      const id = node.type === 'asset.glb' ? String(node.params.asset_ref || '') : '';
      if (id) engine.uploadGlb(id, await fetchBytes(`assets/uploads/${id}.glb`));
    }
    engine.loadGraph(JSON.stringify(project));
    const duration = Number(project.timeline?.duration);
    engine.setPlayback(0, true, 1, Number.isFinite(duration) ? duration : 12);
    await startLive(project);
  } catch (cause) {
    show('Could not start the project.', String(cause));
    return;
  }
  const watch = setInterval(() => {
    const state = engine.telemetry();
    if (state.rendering_stopped) {
      show('Rendering stopped.', state.errors.at(-1) ?? '');
      clearInterval(watch);
    } else if (state.frame > 2 && message.textContent === 'Loading…') {
      message.hidden = true;
    }
  }, 250);
  (window as unknown as Record<string, unknown>).__grafixPlayer = { engine, project };
}

async function mediaReader(project: GraphDocument): Promise<(id: string) => Promise<StoredMedia | null>> {
  let manifest: MediaManifest = {};
  // Exports write the manifest only when the project uses imported media.
  if (mediaIds(project).length) {
    const response = await fetch(MEDIA_MANIFEST);
    if (response.ok) manifest = await response.json();
  }
  return async (id) => {
    const entry = manifest[id];
    return entry ? { bytes: await fetchBytes(entry.path), type: entry.type, name: id } : null;
  };
}

// Pointer, MIDI, sound and video feeds, as in the editor.
async function startLive(project: GraphDocument) {
  const live = new LiveInputs(engine);
  live.attachPointer(document.getElementById('grafix-canvas')!);
  void live.syncMidi(project);
  const media = new MediaFeeds(engine, await mediaReader(project), (problem) => show(problem));
  media.sync(project);
  if (!project.nodes.some((node) => node.type === 'input.audio')) return;
  const beat = new URLSearchParams(location.search).get('audio') === 'beat';
  audioButton.hidden = false;
  audioButton.addEventListener('click', async () => {
    if (live.source !== 'off') {
      live.stop();
      audioButton.setAttribute('aria-pressed', 'false');
      return;
    }
    await live.setSource(beat ? 'beat' : 'microphone');
    if (live.error) show('No sound input.', live.error);
    audioButton.setAttribute('aria-pressed', String(live.source !== 'off'));
  });
  (window as unknown as Record<string, unknown>).__grafixLive = live;
}

fullscreenButton.addEventListener('click', toggleFullscreen);
window.addEventListener('keydown', (event) => {
  if (event.key.toLowerCase() === 'f' && !event.metaKey && !event.ctrlKey && !event.altKey) toggleFullscreen();
});
window.addEventListener('pointermove', wake);
wake();
void play();
