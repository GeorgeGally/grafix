// Minimal MP4 writer for rendered video: one video track of H.264 or VP9
// chunks from WebCodecs, no dependencies. Samples go into one mdat in
// order, the index (moov) follows, so the file plays and seeks anywhere.

export type Mp4Codec = 'avc' | 'vp9';

export interface Mp4Track {
  codec: Mp4Codec;
  width: number;
  height: number;
  /** Frames per second; every sample lasts one frame. */
  fps: number;
}

const TIMESCALE_PER_FRAME = 1000;

class Bytes {
  private parts: number[] = [];
  u8(v: number) { this.parts.push(v & 0xff); return this; }
  u16(v: number) { return this.u8(v >>> 8).u8(v); }
  u32(v: number) { return this.u16(v >>> 16).u16(v); }
  u64(v: number) { return this.u32(Math.floor(v / 2 ** 32)).u32(v >>> 0); }
  ascii(text: string) { for (const ch of text) this.u8(ch.charCodeAt(0)); return this; }
  zeros(count: number) { for (let i = 0; i < count; i++) this.u8(0); return this; }
  raw(data: Uint8Array) { for (const b of data) this.u8(b); return this; }
  get bytes() { return new Uint8Array(this.parts); }
}

function box(type: string, ...content: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const size = 8 + content.reduce((n, part) => n + part.length, 0);
  const out = new Uint8Array(size);
  new DataView(out.buffer).setUint32(0, size);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  let at = 8;
  for (const part of content) { out.set(part, at); at += part.length; }
  return out;
}

/** A box with a version byte and 24 bits of flags before its content. */
function fullBox(type: string, version: number, flags: number, content: Bytes): Uint8Array<ArrayBuffer> {
  return box(type, new Bytes().u8(version).u8(flags >>> 16).u16(flags).bytes, content.bytes);
}

const MATRIX = [0x00010000, 0, 0, 0, 0x00010000, 0, 0, 0, 0x40000000];
function matrix(b: Bytes) { for (const v of MATRIX) b.u32(v); return b; }

/** VP9 codec configuration (vpcC) for 8-bit 4:2:0 BT.709. */
function vpcC(level: number): Uint8Array<ArrayBuffer> {
  return fullBox('vpcC', 1, 0, new Bytes().u8(0).u8(level).u8((8 << 4) | (1 << 1)).u8(1).u8(1).u8(1).u16(0));
}

/** The codec string for the encoder and the level written in the file. */
export function codecFor(codec: Mp4Codec, width: number, height: number, fps: number): { codec: string; level: number } {
  const big = width * height > 1920 * 1088;
  if (codec === 'avc') {
    // High profile; level 4.2 covers 1080p60, 5.2 covers 4K60.
    const level = big ? 0x34 : 0x2a;
    return { codec: 'avc1.6400' + level.toString(16), level };
  }
  const level = big ? (fps > 30 ? 52 : 51) : 41;
  return { codec: `vp09.00.${level}.08`, level };
}

export class Mp4Writer {
  private samples: Uint8Array<ArrayBuffer>[] = [];
  private keyframes: number[] = [];
  private description: Uint8Array | null = null;

  constructor(private track: Mp4Track) {}

  get frames() { return this.samples.length; }

  /** Adds the next encoded frame, in display order. */
  add(chunk: EncodedVideoChunk, metadata?: EncodedVideoChunkMetadata) {
    const config = metadata?.decoderConfig?.description;
    if (config && !this.description) {
      this.description = ArrayBuffer.isView(config)
        ? new Uint8Array(config.buffer.slice(config.byteOffset, config.byteOffset + config.byteLength))
        : new Uint8Array(config.slice(0));
    }
    const data = new Uint8Array(chunk.byteLength);
    chunk.copyTo(data);
    this.samples.push(data);
    if (chunk.type === 'key') this.keyframes.push(this.samples.length);
  }

  /** The finished file. */
  finish(): Blob {
    const { codec, width, height, fps } = this.track;
    if (!this.samples.length) throw new Error('No frames were encoded.');
    if (codec === 'avc' && !this.description) throw new Error('The H.264 encoder gave no configuration.');
    const timescale = fps * TIMESCALE_PER_FRAME;
    const count = this.samples.length;
    const duration = count * TIMESCALE_PER_FRAME;
    const ftyp = box('ftyp', new Bytes().ascii('isom').u32(0x200)
      .ascii('isom').ascii('iso2').ascii(codec === 'avc' ? 'avc1' : 'vp09').ascii('mp41').bytes);
    const payload = this.samples.reduce((n, s) => n + s.length, 0);
    // A 64-bit mdat header, so long renders past 4 GB still index.
    const mdatHeader = new Bytes().u32(1).ascii('mdat').u64(16 + payload).bytes;
    const dataStart = ftyp.length + mdatHeader.length;

    const mvhd = fullBox('mvhd', 0, 0, matrix(new Bytes().u32(0).u32(0).u32(timescale).u32(duration)
      .u32(0x00010000).u16(0x0100).zeros(10)).zeros(24).u32(2));
    const tkhd = fullBox('tkhd', 0, 3, matrix(new Bytes().u32(0).u32(0).u32(1).u32(0).u32(duration)
      .zeros(8).u16(0).u16(0).u16(0).u16(0)).u32(width << 16 >>> 0).u32(height << 16 >>> 0));
    const mdhd = fullBox('mdhd', 0, 0, new Bytes().u32(0).u32(0).u32(timescale).u32(duration).u16(0x55c4).u16(0));
    const hdlr = fullBox('hdlr', 0, 0, new Bytes().u32(0).ascii('vide').zeros(12).ascii('VideoHandler').u8(0));
    const vmhd = fullBox('vmhd', 0, 1, new Bytes().zeros(8));
    const dinf = box('dinf', fullBox('dref', 0, 0, new Bytes().u32(1).raw(fullBox('url ', 0, 1, new Bytes()))));
    const { level } = codecFor(codec, width, height, fps);
    const config = codec === 'avc' ? box('avcC', this.description!) : vpcC(level);
    const entry = box(codec === 'avc' ? 'avc1' : 'vp09', new Bytes().zeros(6).u16(1).zeros(16)
      .u16(width).u16(height).u32(0x00480000).u32(0x00480000).u32(0).u16(1).zeros(32)
      .u16(0x18).u16(0xffff).bytes, config);
    const stsd = fullBox('stsd', 0, 0, new Bytes().u32(1).raw(entry));
    const stts = fullBox('stts', 0, 0, new Bytes().u32(1).u32(count).u32(TIMESCALE_PER_FRAME));
    const stss = new Bytes().u32(this.keyframes.length);
    for (const k of this.keyframes) stss.u32(k);
    const stsc = fullBox('stsc', 0, 0, new Bytes().u32(1).u32(1).u32(count).u32(1));
    const stsz = new Bytes().u32(0).u32(count);
    for (const s of this.samples) stsz.u32(s.length);
    const co64 = fullBox('co64', 0, 0, new Bytes().u32(1).u64(dataStart));
    const stbl = box('stbl', stsd, stts, fullBox('stss', 0, 0, stss), stsc, fullBox('stsz', 0, 0, stsz), co64);
    const moov = box('moov', mvhd, box('trak', tkhd, box('mdia', mdhd, hdlr, box('minf', vmhd, dinf, stbl))));
    return new Blob([ftyp, mdatHeader, ...this.samples, moov], { type: 'video/mp4' });
  }
}
