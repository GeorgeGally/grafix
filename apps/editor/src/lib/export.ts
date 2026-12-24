// Export the current project as a self-contained web player: the player
// page and engine from this build, the project, and every asset it uses,
// zipped into one folder that any static web server can host.

import { createZip, type ZipEntry } from './zip';
import type { GraphDocument } from './graph-types';
import { mediaIds, type MediaReader } from './media';

export interface ExportSources {
  /** Bytes of a file of this build, by path relative to the editor page. */
  fetchFile: (path: string) => Promise<Uint8Array<ArrayBuffer>>;
  /** Bytes of an imported GLB by content hash, if this browser has it. */
  readGlb: (id: string) => Promise<Uint8Array | null>;
  /** An imported image or video by content hash, if this browser has it. */
  readMedia: MediaReader;
}

/** Media files of an export: content hash -> path and type. */
export const MEDIA_MANIFEST = 'media.json';
export interface MediaManifest { [id: string]: { path: string; type: string } }

const EXTENSIONS: Record<string, string> = {
  'image/png': 'png', 'image/jpeg': 'jpg', 'image/webp': 'webp', 'image/gif': 'gif',
  'video/mp4': 'mp4', 'video/webm': 'webm', 'video/quicktime': 'mov',
};

/** Listed by the production build; the player page plus everything it loads. */
export const PLAYER_MANIFEST = 'player-files.json';
const DEMO_MODEL = ['assets/demo/BoomBox.glb', 'assets/demo/LICENSE.md'];

export function exportFolderName(name: string): string {
  const slug = name.normalize('NFKD').replace(/[^\w\s-]/g, '').trim().toLowerCase()
    .replace(/[\s_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 60);
  return slug || 'grafix-project';
}

function readme(title: string): string {
  return `${title}

A Grafix project exported as a web player.

Run it
  Upload this folder to any static web host, or serve it locally, e.g.
    python3 -m http.server 8000
  then open http://localhost:8000/ in the browser.
  Opening index.html straight from disk does not work: browsers only load
  WebAssembly over http(s).

Browser
  The player renders with WebGPU and has no fallback. Use a current desktop
  Chrome or Edge (version 113 or newer). Other browsers work only where they
  have WebGPU enabled.

Controls
  Drag to orbit, right-drag to pan, scroll to zoom. F toggles full screen.
  Projects that react to sound listen to the microphone after you press the
  speaker button; add ?audio=beat to the address for a built-in test beat.

Files
  index.html, assets/      the player and the Grafix engine
  project.grafix.json      the project; open it in the Grafix editor to edit
`;
}

const encode = (text: string) => new TextEncoder().encode(text);

/** The files of the exported folder, before zipping. Paths are relative to it. */
export async function playerFiles(project: GraphDocument, sources: ExportSources): Promise<ZipEntry[]> {
  let manifest: unknown;
  try {
    manifest = JSON.parse(new TextDecoder().decode(await sources.fetchFile(PLAYER_MANIFEST)));
  } catch {
    throw new Error('Export needs the production build: run scripts/build-web.sh, then scripts/serve.sh.');
  }
  if (!Array.isArray(manifest) || !manifest.includes('player.html') ||
    manifest.some((path) => typeof path !== 'string' || path.includes('..') || path.startsWith('/'))) {
    throw new Error('The player file list of this build is damaged; rebuild it.');
  }
  const files: ZipEntry[] = [];
  for (const path of manifest as string[]) {
    files.push({ path: path === 'player.html' ? 'index.html' : path, data: await sources.fetchFile(path) });
  }
  if (project.nodes.some((node) => node.type === 'asset.boombox')) {
    for (const path of DEMO_MODEL) files.push({ path, data: await sources.fetchFile(path) });
  }
  const glbs = new Set(project.nodes.filter((node) => node.type === 'asset.glb')
    .map((node) => String(node.params.asset_ref || '')).filter(Boolean));
  for (const id of glbs) {
    const bytes = await sources.readGlb(id);
    if (!bytes) {
      throw new Error('GLB ' + id.slice(0, 12) + ' is not in this browser. Reimport it, then export again.');
    }
    files.push({ path: `assets/uploads/${id}.glb`, data: new Uint8Array(bytes) });
  }
  const media: MediaManifest = {};
  for (const id of mediaIds(project)) {
    const stored = await sources.readMedia(id);
    if (!stored) {
      throw new Error('Media ' + id.slice(0, 12) + ' is not in this browser. Reimport it, then export again.');
    }
    const path = `assets/media/${id}.${EXTENSIONS[stored.type] ?? 'bin'}`;
    media[id] = { path, type: stored.type };
    files.push({ path, data: new Uint8Array(stored.bytes) });
  }
  if (Object.keys(media).length) {
    files.push({ path: MEDIA_MANIFEST, data: encode(JSON.stringify(media, null, 2)) });
  }
  files.push({ path: 'project.grafix.json', data: encode(JSON.stringify(project, null, 2)) });
  files.push({ path: 'README.txt', data: encode(readme(project.name)) });
  return files;
}

export async function exportPlayer(project: GraphDocument, sources: ExportSources): Promise<{ blob: Blob; folder: string }> {
  const folder = exportFolderName(project.name);
  const files = await playerFiles(project, sources);
  const blob = await createZip(files.map((file) => ({ ...file, path: folder + '/' + file.path })));
  return { blob, folder };
}

/** Fetches build files relative to the running editor page. */
export async function fetchBuildFile(path: string): Promise<Uint8Array<ArrayBuffer>> {
  const response = await fetch(new URL(path, document.baseURI));
  if (!response.ok) throw new Error('Missing build file ' + path);
  return new Uint8Array(await response.arrayBuffer());
}
