// Live inputs for the engine: audio analysis (microphone, an audio file or
// a built-in test beat), MIDI control changes and the pointer. Everything
// reduces to a few numbers per frame; no audio or pixels cross into wasm.

import type { AudioBands } from './engine';
import type { GraphDocument } from './graph-types';

export type AudioSource = 'off' | 'microphone' | 'file' | 'beat';

export interface LiveSink {
  setAudio(bands: AudioBands): void;
  setPointer(x: number, y: number): void;
  setMidi(channel: number, controller: number, value: number): void;
}

const BANDS: Record<'bass' | 'mid' | 'treble', [number, number]> = {
  bass: [20, 250],
  mid: [250, 2000],
  treble: [2000, 12000],
};

/** Mean of 0..255 analyser bins within [lo, hi) Hz, as 0..1. */
export function bandLevel(bins: Uint8Array, sampleRate: number, [lo, hi]: [number, number]): number {
  const hz = sampleRate / 2 / bins.length;
  const from = Math.max(0, Math.floor(lo / hz));
  const to = Math.min(bins.length, Math.max(from + 1, Math.ceil(hi / hz)));
  let sum = 0;
  for (let i = from; i < to; i++) sum += bins[i];
  return sum / (to - from) / 255;
}

/**
 * Onset detector on the bass band: a beat is bass rising well above its
 * recent average; the output is a pulse that decays over ~120 ms.
 */
export class BeatDetector {
  private average = 0;
  private pulse = 0;
  private since = 1;

  update(bass: number, dt: number): number {
    this.since += dt;
    this.average += (bass - this.average) * Math.min(1, dt / 0.6);
    if (bass > 0.2 && bass > this.average * 1.3 && this.since > 0.22) {
      this.pulse = 1;
      this.since = 0;
    } else {
      this.pulse *= Math.exp(-dt / 0.12);
    }
    return this.pulse;
  }
}

/** A 120 BPM loop of kick, hats and bass, scheduled ahead on the audio clock. */
function startBeat(context: AudioContext, out: AudioNode): () => void {
  const beat = 0.5;
  let next = context.currentTime + 0.05;
  let step = 0;
  const noise = context.createBuffer(1, context.sampleRate * 0.2, context.sampleRate);
  const samples = noise.getChannelData(0);
  for (let i = 0; i < samples.length; i++) samples[i] = Math.random() * 2 - 1;
  const kick = (time: number) => {
    const osc = context.createOscillator();
    const gain = context.createGain();
    osc.frequency.setValueAtTime(130, time);
    osc.frequency.exponentialRampToValueAtTime(42, time + 0.18);
    gain.gain.setValueAtTime(0.9, time);
    gain.gain.exponentialRampToValueAtTime(0.001, time + 0.35);
    osc.connect(gain).connect(out);
    osc.start(time);
    osc.stop(time + 0.4);
  };
  const hat = (time: number) => {
    const source = context.createBufferSource();
    const filter = context.createBiquadFilter();
    const gain = context.createGain();
    source.buffer = noise;
    filter.type = 'highpass';
    filter.frequency.value = 7000;
    gain.gain.setValueAtTime(0.25, time);
    gain.gain.exponentialRampToValueAtTime(0.001, time + 0.06);
    source.connect(filter).connect(gain).connect(out);
    source.start(time);
    source.stop(time + 0.08);
  };
  const bass = (time: number, note: number) => {
    const osc = context.createOscillator();
    const gain = context.createGain();
    osc.type = 'sawtooth';
    osc.frequency.value = 55 * 2 ** (note / 12);
    gain.gain.setValueAtTime(0.12, time);
    gain.gain.exponentialRampToValueAtTime(0.001, time + beat * 0.45);
    osc.connect(gain).connect(out);
    osc.start(time);
    osc.stop(time + beat * 0.5);
  };
  const notes = [0, 0, 3, 5, 0, 0, 7, 5];
  const timer = setInterval(() => {
    while (next < context.currentTime + 0.2) {
      if (step % 2 === 0) kick(next);
      else hat(next);
      bass(next, notes[step % notes.length]);
      next += beat / 2;
      step++;
    }
  }, 50);
  return () => clearInterval(timer);
}

export class LiveInputs {
  source = $state<AudioSource>('off');
  error = $state<string | null>(null);
  bands = $state<AudioBands>({ level: 0, bass: 0, mid: 0, treble: 0, beat: 0 });
  /** The last control change, for MIDI learn. */
  lastMidi = $state<{ channel: number; controller: number } | null>(null);

  private context: AudioContext | null = null;
  private analyser: AnalyserNode | null = null;
  private stopSource: (() => void) | null = null;
  private frame = 0;
  private request = 0;
  private last = 0;
  private detector = new BeatDetector();
  private midi: MIDIAccess | null = null;
  private midiRequested = false;

  constructor(private sink: LiveSink) {}

  /** Pointer over `element` as -1..1 with +y up. */
  attachPointer(element: HTMLElement): () => void {
    const move = (event: PointerEvent) => {
      const box = element.getBoundingClientRect();
      if (!box.width || !box.height) return;
      const x = ((event.clientX - box.left) / box.width) * 2 - 1;
      const y = 1 - ((event.clientY - box.top) / box.height) * 2;
      this.sink.setPointer(Math.max(-1, Math.min(1, x)), Math.max(-1, Math.min(1, y)));
    };
    element.addEventListener('pointermove', move);
    return () => element.removeEventListener('pointermove', move);
  }

  async setSource(source: AudioSource, file?: File): Promise<void> {
    this.stop();
    this.error = null;
    if (source === 'off') return;
    const request = this.request;
    let teardown: (() => void) | null = null;
    try {
      const context = (this.context ??= new AudioContext());
      await context.resume();
      if (request !== this.request) return;
      const analyser = context.createAnalyser();
      analyser.fftSize = 2048;
      analyser.smoothingTimeConstant = 0.55;
      if (source === 'microphone') {
        const stream = await navigator.mediaDevices.getUserMedia({
          audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
        });
        const input = context.createMediaStreamSource(stream);
        teardown = () => {
          input.disconnect();
          stream.getTracks().forEach((track) => track.stop());
        };
        input.connect(analyser);
      } else if (source === 'file') {
        if (!file) throw new Error('Choose an audio file');
        const element = new Audio(URL.createObjectURL(file));
        element.loop = true;
        const input = context.createMediaElementSource(element);
        teardown = () => {
          element.pause();
          input.disconnect();
          analyser.disconnect();
          URL.revokeObjectURL(element.src);
        };
        input.connect(analyser);
        analyser.connect(context.destination);
        await element.play();
      } else {
        const out = context.createGain();
        out.gain.value = 0.6;
        out.connect(analyser);
        analyser.connect(context.destination);
        const stopBeat = startBeat(context, out);
        teardown = () => {
          stopBeat();
          out.disconnect();
          analyser.disconnect();
        };
      }
      if (request !== this.request) {
        teardown();
        return;
      }
      this.stopSource = teardown;
      this.analyser = analyser;
      this.source = source;
      this.last = performance.now();
      this.frame = requestAnimationFrame(this.tick);
    } catch (cause) {
      teardown?.();
      if (request !== this.request) return;
      this.stop();
      this.error = cause instanceof Error ? cause.message : String(cause);
    }
  }

  private tick = (now: number) => {
    const analyser = this.analyser;
    if (!analyser || !this.context) return;
    const dt = Math.min(0.1, (now - this.last) / 1000);
    this.last = now;
    const bins = new Uint8Array(analyser.frequencyBinCount);
    analyser.getByteFrequencyData(bins);
    const wave = new Float32Array(analyser.fftSize);
    analyser.getFloatTimeDomainData(wave);
    let sum = 0;
    for (const sample of wave) sum += sample * sample;
    const rate = this.context.sampleRate;
    const bass = bandLevel(bins, rate, BANDS.bass);
    const bands: AudioBands = {
      level: Math.min(1, Math.sqrt(sum / wave.length) * 3),
      bass,
      mid: bandLevel(bins, rate, BANDS.mid),
      treble: Math.min(1, bandLevel(bins, rate, BANDS.treble) * 1.6),
      beat: this.detector.update(bass, dt),
    };
    this.bands = bands;
    this.sink.setAudio(bands);
    this.frame = requestAnimationFrame(this.tick);
  };

  stop() {
    this.request++;
    cancelAnimationFrame(this.frame);
    this.stopSource?.();
    this.stopSource = null;
    this.analyser = null;
    this.source = 'off';
    const silent = { level: 0, bass: 0, mid: 0, treble: 0, beat: 0 };
    this.bands = silent;
    this.sink.setAudio(silent);
  }

  /** Ask for MIDI once a project uses a MIDI node. */
  async syncMidi(document: GraphDocument | null): Promise<void> {
    if (this.midiRequested || !document?.nodes.some((n) => n.type === 'input.midi')) return;
    this.midiRequested = true;
    if (!navigator.requestMIDIAccess) {
      this.error = 'This browser has no Web MIDI';
      return;
    }
    try {
      this.midi = await navigator.requestMIDIAccess();
      const listen = () => {
        for (const input of this.midi!.inputs.values()) input.onmidimessage = this.onMidi;
      };
      listen();
      this.midi.onstatechange = listen;
    } catch (cause) {
      this.error = 'MIDI unavailable: ' + (cause instanceof Error ? cause.message : String(cause));
    }
  }

  private onMidi = (event: MIDIMessageEvent) => {
    const data = event.data;
    if (!data || data.length < 3 || (data[0] & 0xf0) !== 0xb0) return;
    const channel = (data[0] & 0x0f) + 1;
    this.lastMidi = { channel, controller: data[1] };
    this.sink.setMidi(channel, data[1], data[2]);
  };
}
