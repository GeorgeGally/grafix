// Offline render: the engine draws one frame at a time, each exactly one
// frame-length later, and every frame is read back from the canvas and
// handed to a sink: an MP4 encoder or a folder of PNG files. A frame takes
// as long as it needs, so a heavy scene renders without dropped frames.

import { codecFor, Mp4Writer, type Mp4Codec } from './mp4';

export type RenderFormat = 'video' | 'frames';

// Chrome has it on the page; TypeScript's DOM types do not list it yet.
declare global {
  class MediaStreamTrackProcessor {
    constructor(init: { track: MediaStreamTrack });
    readonly readable: ReadableStream<VideoFrame>;
  }
}

export interface RenderJob {
  width: number;
  height: number;
  fps: number;
  /** Seconds to render, from 0. */
  seconds: number;
}

/** The engine calls a render needs. */
export interface StepEngine {
  renderStep: (seconds: number) => void;
  renderedFrames: () => number;
  renderEnd: () => void;
}

export interface FrameSink {
  frame: (frame: VideoFrame, index: number) => Promise<void>;
  /** Called once after the last frame; returns the file, if there is one. */
  finish: () => Promise<Blob | null>;
  /** Called instead of finish when the render stops early. */
  abort: () => void;
}

export const frameCount = (job: RenderJob) => Math.max(1, Math.round(job.seconds * job.fps));

/** H.264 and VP9 both need even sides. */
export const evenSize = (value: number) => Math.max(2, Math.round(value / 2) * 2);

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
/** Bits per second for a sharp picture without a huge file. */
export const bitrate = (job: RenderJob) =>
  Math.round(Math.min(120e6, Math.max(4e6, job.width * job.height * job.fps * 0.12)));

/** An MP4 is built in memory, so a video past this size is refused. */
export const MAX_VIDEO_BYTES = 2e9;

export const videoBytes = (job: RenderJob) => Math.round((bitrate(job) * job.seconds) / 8);

export const TOO_LARGE = 'Too large for a video. Shorten it, or lower the size or frame rate.';

/** The first codec this browser can encode at this size, H.264 first. */
export async function pickCodec(job: RenderJob): Promise<{ codec: Mp4Codec; config: VideoEncoderConfig } | null> {
  if (typeof VideoEncoder === 'undefined') return null;
  for (const codec of ['avc', 'vp9'] as Mp4Codec[]) {
    const config: VideoEncoderConfig = {
      codec: codecFor(codec, job.width, job.height, job.fps).codec,
      width: job.width,
      height: job.height,
      framerate: job.fps,
      bitrate: bitrate(job),
      latencyMode: 'quality',
      ...(codec === 'avc' ? { avc: { format: 'avc' } } : {}),
    } as VideoEncoderConfig;
    try {
      if ((await VideoEncoder.isConfigSupported(config)).supported) return { codec, config };
    } catch { /* try the next codec */ }
  }
  return null;
}

/** Encodes frames into an MP4 held in memory. */
export async function videoSink(job: RenderJob): Promise<FrameSink> {
  if (videoBytes(job) > MAX_VIDEO_BYTES) throw new Error(TOO_LARGE);
  const picked = await pickCodec(job);
  if (!picked) throw new Error(`This browser cannot encode ${job.width} × ${job.height} video.`);
  const writer = new Mp4Writer({ codec: picked.codec, width: job.width, height: job.height, fps: job.fps });
  let failure: Error | null = null;
  let release: (() => void) | null = null;
  const encoder = new VideoEncoder({
    output: (chunk, metadata) => writer.add(chunk, metadata),
    error: (error) => {
      failure = error instanceof Error ? error : new Error(String(error));
      release?.();
    },
  });
  encoder.configure(picked.config);
  const keyEvery = Math.max(1, Math.round(job.fps * 2));
  return {
    async frame(frame, index) {
      if (failure) throw failure;
      // Keep the encoder's queue short so memory stays flat on long renders.
      while (!failure && encoder.state === 'configured' && encoder.encodeQueueSize > 4) {
        await new Promise<void>((resolve) => {
          release = resolve;
          encoder.addEventListener('dequeue', () => resolve(), { once: true });
        });
      }
      if (failure) throw failure;
      encoder.encode(frame, { keyFrame: index % keyEvery === 0 });
    },
    async finish() {
      await encoder.flush();
      encoder.close();
      if (failure) throw failure;
      return writer.finish();
    },
    abort() {
      if (encoder.state !== 'closed') encoder.close();
      release?.();
    },
  };
}

/** Writes each frame as name_0001.png into a folder the person chose. */
export function framesSink(folder: FileSystemDirectoryHandle, name: string, job: RenderJob): FrameSink {
  const digits = Math.max(4, String(frameCount(job)).length);
  const canvas = new OffscreenCanvas(job.width, job.height);
  const context = canvas.getContext('2d')!;
  return {
    async frame(frame, index) {
      context.drawImage(frame, 0, 0, job.width, job.height);
      const png = await canvas.convertToBlob({ type: 'image/png' });
      const file = await folder.getFileHandle(`${name}_${String(index + 1).padStart(digits, '0')}.png`, { create: true });
      const out = await file.createWritable();
      await out.write(png);
      await out.close();
    },
    async finish() { return null; },
    abort() {},
  };
}

export interface RenderProgress { frame: number; frames: number }

/**
 * Steps the engine through the job and feeds every frame to `sink`. The
 * caller has already sized the canvas, paused editor overlays and seeked
 * the transport to 0 with playback running.
 */
export async function renderFrames(canvas: HTMLCanvasElement, engine: StepEngine, job: RenderJob, sink: FrameSink,
  options: { signal?: AbortSignal; onProgress?: (progress: RenderProgress) => void; stallMs?: number } = {}): Promise<Blob | null> {
  const frames = frameCount(job);
  const step = 1 / job.fps;
  const frameUs = 1e6 / job.fps;
  // A WebGPU canvas drops its picture once shown, so frames are read
  // through a capture stream that takes one picture per request.
  // Frames leave at the job size whatever size the canvas came out at.
  const resized = new OffscreenCanvas(job.width, job.height);
  const context = resized.getContext('2d')!;
  let track: CanvasCaptureMediaStreamTrack | undefined;
  let reader: ReadableStreamDefaultReader<VideoFrame> | undefined;
  const aborted = new Promise<never>((_, reject) => {
    const stop = () => reject(new DOMException('Render cancelled', 'AbortError'));
    if (options.signal?.aborted) stop();
    else options.signal?.addEventListener('abort', stop, { once: true });
  });
  aborted.catch(() => {});
  try {
    if (typeof MediaStreamTrackProcessor === 'undefined') throw new Error('This browser cannot capture frames for rendering. Use Chrome.');
    track = canvas.captureStream(0).getVideoTracks()[0] as CanvasCaptureMediaStreamTrack;
    reader = new MediaStreamTrackProcessor({ track }).readable.getReader();
    for (let index = 0; index < frames; index++) {
      if (options.signal?.aborted) throw new DOMException('Render cancelled', 'AbortError');
      // The first frame redraws the current moment; each next one is a frame later.
      engine.renderStep(index === 0 ? 0 : step);
      const started = performance.now();
      while (engine.renderedFrames() < index + 1) {
        if (performance.now() - started > (options.stallMs ?? 15000)) throw new Error('The engine stopped drawing frames.');
        await nextFrame();
      }
      track.requestFrame();
      const { value: captured } = await reader.read();
      if (!captured) throw new Error('The canvas stopped giving frames.');
      const exact = captured.displayWidth === job.width && captured.displayHeight === job.height;
      if (!exact) context.drawImage(captured, 0, 0, job.width, job.height);
      const frame = new VideoFrame(exact ? captured : resized,
        { timestamp: Math.round(index * frameUs), duration: Math.round(frameUs) });
      captured.close();
      try { await Promise.race([sink.frame(frame, index), aborted]); } finally { frame.close(); }
      options.onProgress?.({ frame: index + 1, frames });
    }
    return await sink.finish();
  } catch (error) {
    sink.abort();
    throw error;
  } finally {
    engine.renderEnd();
    void reader?.cancel().catch(() => {});
    track?.stop();
  }
}
