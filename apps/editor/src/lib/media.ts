// Image, video and camera textures. Files live in this browser's media
// library keyed by content hash (the project stores only the hash); frames
// are drawn into a small canvas and sent to the engine per texture node.

import { glbHash } from './asset-store';
import { setMediaPreview } from './previews';
import type { GraphDocument } from './graph-types';

const DB_NAME = 'grafix-media-v1';
const STORE = 'media';
/** Largest file the library accepts. */
export const MEDIA_LIMIT = 300_000_000;
const IMAGE_SIDE = 1024;
const VIDEO_SIDE = 640;
const FRAME_MS = 1000 / 30;
/** Longest side of the copy kept for an image's card preview. */
const PREVIEW_SIDE = 384;

export interface StoredMedia { bytes: Uint8Array; type: string; name: string }
export type MediaReader = (id: string) => Promise<StoredMedia | null>;
export interface TextureSink {
  uploadTexture(nodeId: string, width: number, height: number, rgba: Uint8Array): void;
}

function database(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, 1);
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains(STORE)) request.result.createObjectStore(STORE);
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error('Media storage unavailable'));
  });
}

/** Stores media under `id`, the content hash of its bytes. */
export async function putMedia(id: string, media: StoredMedia): Promise<void> {
  const db = await database();
  try {
    await new Promise<void>((resolve, reject) => {
      const transaction = db.transaction(STORE, 'readwrite');
      transaction.objectStore(STORE).put(media, id);
      transaction.oncomplete = () => resolve();
      transaction.onerror = () => reject(transaction.error ?? new Error('Media write failed'));
      transaction.onabort = () => reject(transaction.error ?? new Error('Media storage aborted'));
    });
  } finally { db.close(); }
}

/** Stores `file` and returns its content hash. */
export async function storeMedia(file: File, kind: 'image' | 'video'): Promise<string> {
  if (!file.type.startsWith(kind + '/')) throw new Error('Choose a ' + kind + ' file');
  if (file.size > MEDIA_LIMIT) throw new Error('Media files are limited to 300 MB');
  const bytes = new Uint8Array(await file.arrayBuffer());
  const id = await glbHash(bytes);
  await putMedia(id, { bytes, type: file.type, name: file.name.slice(0, 80) });
  return id;
}

export async function readMedia(id: string): Promise<StoredMedia | null> {
  const db = await database();
  try {
    return await new Promise<StoredMedia | null>((resolve, reject) => {
      const request = db.transaction(STORE, 'readonly').objectStore(STORE).get(id);
      request.onsuccess = () => {
        const value = request.result as StoredMedia | undefined;
        resolve(value ? { ...value, bytes: new Uint8Array(value.bytes) } : null);
      };
      request.onerror = () => reject(request.error ?? new Error('Media read failed'));
    });
  } finally { db.close(); }
}

/** Media files a project's texture nodes use. */
export function mediaIds(document: GraphDocument): string[] {
  return [...new Set(document.nodes
    .filter((n) => n.type === 'texture.image' || n.type === 'texture.video')
    .map((n) => String(n.params.asset_ref || '')).filter(Boolean))];
}

/** Fits `width` x `height` inside `side` x `side`, keeping the aspect. */
export function fit(width: number, height: number, side: number): [number, number] {
  const scale = Math.min(1, side / Math.max(width, height, 1));
  return [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
}

interface Feed {
  key: string;
  stop(): void;
  /** Video and camera feeds: called every animation frame. */
  frame?(now: number): void;
}

export class MediaFeeds {
  private feeds = new Map<string, Feed>();
  private canvas = document.createElement('canvas');
  private context = this.canvas.getContext('2d', { willReadFrequently: true })!;
  private loop = 0;

  constructor(private sink: TextureSink, private read: MediaReader,
    private report: (message: string) => void = () => {}) {}

  /** Starts, restarts and stops feeds to match the project's texture nodes. */
  sync(document: GraphDocument | null) {
    const wanted = new Map<string, { type: string; asset: string; mirror: boolean; speed: number }>();
    for (const node of document?.nodes ?? []) {
      if (!['texture.image', 'texture.video', 'texture.webcam'].includes(node.type)) continue;
      const asset = String(node.params.asset_ref || '');
      if (node.type !== 'texture.webcam' && !asset) continue;
      wanted.set(node.id, {
        type: node.type, asset,
        mirror: node.params.mirror !== false,
        speed: Number(node.params.speed ?? 1) || 1,
      });
    }
    for (const [id, feed] of this.feeds) {
      const want = wanted.get(id);
      if (!want || feed.key !== this.key(want)) {
        feed.stop();
        this.feeds.delete(id);
        setMediaPreview(id, null);
      }
    }
    for (const [id, want] of wanted) {
      if (this.feeds.has(id)) continue;
      const feed: Feed = { key: this.key(want), stop: () => {} };
      this.feeds.set(id, feed);
      const started = want.type === 'texture.image' ? this.image(id, want.asset, feed)
        : want.type === 'texture.video' ? this.video(id, want.asset, want.speed, feed)
        : this.webcam(id, want.mirror, feed);
      started.catch((cause) => this.report(String(cause instanceof Error ? cause.message : cause)));
    }
    cancelAnimationFrame(this.loop);
    if ([...this.feeds.values()].some((f) => f.frame) || wanted.size) {
      const tick = (now: number) => {
        for (const feed of this.feeds.values()) feed.frame?.(now);
        if (this.feeds.size) this.loop = requestAnimationFrame(tick);
      };
      this.loop = requestAnimationFrame(tick);
    }
  }

  stop() {
    cancelAnimationFrame(this.loop);
    for (const [id, feed] of this.feeds) { feed.stop(); setMediaPreview(id, null); }
    this.feeds.clear();
  }

  private key(want: { type: string; asset: string; mirror: boolean; speed: number }) {
    return [want.type, want.asset, want.mirror, want.speed].join(':');
  }

  private upload(id: string, source: CanvasImageSource, width: number, height: number,
    side: number, mirror = false) {
    const [w, h] = fit(width, height, side);
    if (this.canvas.width !== w) this.canvas.width = w;
    if (this.canvas.height !== h) this.canvas.height = h;
    this.context.save();
    if (mirror) {
      this.context.translate(w, 0);
      this.context.scale(-1, 1);
    }
    this.context.drawImage(source, 0, 0, w, h);
    this.context.restore();
    const pixels = this.context.getImageData(0, 0, w, h).data;
    this.sink.uploadTexture(id, w, h, new Uint8Array(pixels.buffer, pixels.byteOffset, pixels.byteLength));
  }

  private async image(id: string, asset: string, feed: Feed) {
    const media = await this.read(asset);
    if (!media) throw new Error('Image ' + asset.slice(0, 12) + ' is not in this browser. Import it again.');
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(media.bytes)], { type: media.type }));
    if (this.feeds.get(id) !== feed) return bitmap.close();
    this.upload(id, bitmap, bitmap.width, bitmap.height, IMAGE_SIDE);
    const [w, h] = fit(bitmap.width, bitmap.height, PREVIEW_SIDE);
    const small = await createImageBitmap(bitmap, { resizeWidth: w, resizeHeight: h, resizeQuality: 'medium' });
    bitmap.close();
    if (this.feeds.get(id) !== feed) return small.close();
    setMediaPreview(id, { source: small, width: w, height: h });
  }

  private playing(video: HTMLVideoElement, id: string, feed: Feed, mirror: boolean) {
    let last = 0;
    let shared = false;
    feed.frame = (now) => {
      if (video.readyState < 2 || now - last < FRAME_MS) return;
      if (!shared) {
        // The card draws the same element the engine is fed from.
        setMediaPreview(id, { source: video, width: video.videoWidth, height: video.videoHeight, mirror });
        shared = true;
      }
      last = now;
      this.upload(id, video, video.videoWidth, video.videoHeight, VIDEO_SIDE, mirror);
    };
  }

  private async video(id: string, asset: string, speed: number, feed: Feed) {
    const media = await this.read(asset);
    if (!media) throw new Error('Video ' + asset.slice(0, 12) + ' is not in this browser. Import it again.');
    const url = URL.createObjectURL(new Blob([new Uint8Array(media.bytes)], { type: media.type }));
    const video = Object.assign(document.createElement('video'), {
      src: url, muted: true, loop: true, playsInline: true, playbackRate: speed,
    });
    feed.stop = () => { video.pause(); video.removeAttribute('src'); URL.revokeObjectURL(url); };
    if (this.feeds.get(id) !== feed) return feed.stop();
    this.playing(video, id, feed, false);
    await video.play();
  }

  private async webcam(id: string, mirror: boolean, feed: Feed) {
    const stream = await navigator.mediaDevices.getUserMedia({
      video: { width: { ideal: 1280 }, height: { ideal: 720 } }, audio: false,
    });
    const video = Object.assign(document.createElement('video'), {
      srcObject: stream, muted: true, playsInline: true,
    });
    feed.stop = () => { video.pause(); stream.getTracks().forEach((track) => track.stop()); };
    if (this.feeds.get(id) !== feed) return feed.stop();
    this.playing(video, id, feed, mirror);
    await video.play();
  }
}
