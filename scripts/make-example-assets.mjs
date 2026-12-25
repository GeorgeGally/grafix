#!/usr/bin/env node
// Generates the original files the Imported GLB, Image and Video examples
// use, into assets/examples/. Everything is drawn by the code below; there
// is no third-party content.
//
//   node scripts/make-example-assets.mjs
//
// The video needs ffmpeg with libx264 on PATH. Each file's SHA-256 is
// printed: it is the asset ID in crates/graph-core/src/node_examples.rs,
// so update it there after regenerating (encoders differ between versions).

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

const OUT = join(dirname(fileURLToPath(import.meta.url)), '..', 'assets', 'examples');
mkdirSync(OUT, { recursive: true });

const clamp = (x, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, x));
const mix = (a, b, t) => a + (b - a) * t;
const smooth = (lo, hi, x) => {
  const t = clamp((x - lo) / (hi - lo));
  return t * t * (3 - 2 * t);
};

// ---------------------------------------------------------------- totem.glb

/** Flat-shaded triangles, grouped by material. */
class Solid {
  constructor() {
    this.parts = new Map();
  }
  triangle(material, a, b, c) {
    const part = this.parts.get(material) ?? { positions: [], normals: [] };
    this.parts.set(material, part);
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    const v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const length = Math.hypot(...n) || 1;
    for (const point of [a, b, c]) {
      part.positions.push(...point);
      part.normals.push(n[0] / length, n[1] / length, n[2] / length);
    }
  }
  /** An n-sided ring of points at height y, turned by `turn` radians. */
  static ring(sides, radius, y, turn = 0) {
    return Array.from({ length: sides }, (_, i) => {
      const angle = turn + (i / sides) * Math.PI * 2;
      return [Math.cos(angle) * radius, y, Math.sin(angle) * radius];
    });
  }
  /** A frustum between two rings, capped top and bottom. */
  frustum(material, sides, low, high, turn = 0) {
    const bottom = Solid.ring(sides, low.radius, low.y, turn);
    const top = Solid.ring(sides, high.radius, high.y, turn);
    for (let i = 0; i < sides; i++) {
      const j = (i + 1) % sides;
      this.triangle(material, bottom[i], top[i], top[j]);
      this.triangle(material, bottom[i], top[j], bottom[j]);
      this.triangle(material, [0, high.y, 0], top[j], top[i]);
      this.triangle(material, [0, low.y, 0], bottom[i], bottom[j]);
    }
  }
  /** Two pyramids sharing an n-sided girdle. */
  gem(material, sides, radius, y, up, down, turn = 0) {
    const girdle = Solid.ring(sides, radius, y, turn);
    for (let i = 0; i < sides; i++) {
      const j = (i + 1) % sides;
      this.triangle(material, girdle[i], [0, y + up, 0], girdle[j]);
      this.triangle(material, girdle[j], [0, y - down, 0], girdle[i]);
    }
  }
  icosahedron(material, radius, y) {
    const t = (1 + Math.sqrt(5)) / 2;
    const scale = radius / Math.hypot(1, t);
    const corners = [
      [-1, t, 0], [1, t, 0], [-1, -t, 0], [1, -t, 0], [0, -1, t], [0, 1, t],
      [0, -1, -t], [0, 1, -t], [t, 0, -1], [t, 0, 1], [-t, 0, -1], [-t, 0, 1],
    ].map(([x, py, z]) => [x * scale, py * scale + y, z * scale]);
    const faces = [
      [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4],
      [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8],
      [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for (const [a, b, c] of faces) this.triangle(material, corners[a], corners[b], corners[c]);
  }
}

function totem() {
  const solid = new Solid();
  solid.frustum('ivory', 6, { radius: 0.95, y: 0 }, { radius: 0.78, y: 0.26 });
  solid.gem('terracotta', 6, 0.82, 1.02, 0.72, 0.72, Math.PI / 6);
  solid.frustum('gold', 8, { radius: 0.5, y: 1.72 }, { radius: 0.5, y: 1.86 });
  solid.icosahedron('ivory', 0.6, 2.44);
  solid.frustum('gold', 8, { radius: 0.3, y: 3.02 }, { radius: 0.3, y: 3.12 });
  solid.gem('terracotta', 4, 0.3, 3.5, 0.62, 0.36);
  const surfaces = {
    ivory: { baseColorFactor: [0.93, 0.9, 0.82, 1], metallicFactor: 0, roughnessFactor: 0.55 },
    terracotta: { baseColorFactor: [0.78, 0.27, 0.16, 1], metallicFactor: 0, roughnessFactor: 0.7 },
    gold: { baseColorFactor: [1, 0.74, 0.32, 1], metallicFactor: 1, roughnessFactor: 0.32 },
  };
  const gltf = {
    asset: { version: '2.0', generator: 'grafix make-example-assets' },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes: [{ mesh: 0, name: 'Totem' }],
    meshes: [{ name: 'Totem', primitives: [] }],
    materials: [],
    accessors: [],
    bufferViews: [],
    buffers: [{ byteLength: 0 }],
  };
  const chunks = [];
  let offset = 0;
  const accessor = (values, bounds) => {
    const bytes = Buffer.from(new Float32Array(values).buffer);
    gltf.bufferViews.push({ buffer: 0, byteOffset: offset, byteLength: bytes.length, target: 34962 });
    gltf.accessors.push({
      bufferView: gltf.bufferViews.length - 1, componentType: 5126, count: values.length / 3, type: 'VEC3', ...bounds,
    });
    chunks.push(bytes);
    offset += bytes.length;
    return gltf.accessors.length - 1;
  };
  for (const [name, part] of solid.parts) {
    const axis = (i) => part.positions.filter((_, index) => index % 3 === i);
    const bounds = {
      min: [0, 1, 2].map((i) => Math.min(...axis(i))),
      max: [0, 1, 2].map((i) => Math.max(...axis(i))),
    };
    gltf.materials.push({ name, pbrMetallicRoughness: surfaces[name] });
    gltf.meshes[0].primitives.push({
      attributes: { POSITION: accessor(part.positions, bounds), NORMAL: accessor(part.normals, {}) },
      material: gltf.materials.length - 1,
    });
  }
  const bin = Buffer.concat(chunks);
  gltf.buffers[0].byteLength = bin.length;
  let json = Buffer.from(JSON.stringify(gltf));
  json = Buffer.concat([json, Buffer.alloc((4 - (json.length % 4)) % 4, 0x20)]);
  const header = Buffer.alloc(12);
  header.writeUInt32LE(0x46546c67, 0);
  header.writeUInt32LE(2, 4);
  header.writeUInt32LE(12 + 8 + json.length + 8 + bin.length, 8);
  const chunk = (type, data) => {
    const head = Buffer.alloc(8);
    head.writeUInt32LE(data.length, 0);
    head.writeUInt32LE(type, 4);
    return Buffer.concat([head, data]);
  };
  return Buffer.concat([header, chunk(0x4e4f534a, json), chunk(0x004e4942, bin)]);
}

// ---------------------------------------------------------------- dunes.png

function crc32(bytes) {
  let crc = ~0;
  for (const byte of bytes) {
    crc ^= byte;
    for (let k = 0; k < 8; k++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }
  return ~crc >>> 0;
}

function png(width, height, rgb) {
  const rows = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0; y < height; y++) {
    rgb.copy(rows, y * (width * 3 + 1) + 1, y * width * 3, (y + 1) * width * 3);
  }
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc32(body), body.length + 4);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(rows, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** A low sun over ridges of dunes, in flat poster colours. */
function dunes() {
  const [width, height] = [800, 1000];
  const sky = [[0.1, 0.07, 0.27], [0.55, 0.16, 0.42], [0.98, 0.45, 0.28], [1.0, 0.78, 0.45]];
  const ridges = [
    { base: 0.56, color: [0.72, 0.3, 0.33], waves: [[1.3, 0.035, 0.4], [3.1, 0.012, 1.7]] },
    { base: 0.64, color: [0.55, 0.2, 0.33], waves: [[1.0, 0.045, 2.2], [2.6, 0.016, 0.3]] },
    { base: 0.73, color: [0.38, 0.13, 0.31], waves: [[0.8, 0.055, 4.0], [2.2, 0.018, 2.9]] },
    { base: 0.83, color: [0.23, 0.08, 0.25], waves: [[0.7, 0.06, 5.3], [1.9, 0.02, 1.1]] },
    { base: 0.93, color: [0.1, 0.04, 0.15], waves: [[0.6, 0.05, 0.9], [1.7, 0.02, 3.6]] },
  ];
  const sun = { x: 0.62, y: 0.4, radius: 0.17 };
  const pixels = Buffer.alloc(width * height * 3);
  for (let py = 0; py < height; py++) {
    for (let px = 0; px < width; px++) {
      const u = (px + 0.5) / width;
      const v = (py + 0.5) / height;
      const band = clamp(v / 0.6) * (sky.length - 1);
      const from = Math.min(sky.length - 2, Math.floor(band));
      let color = sky[from].map((c, i) => mix(c, sky[from + 1][i], smooth(0, 1, band - from)));
      const distance = Math.hypot(u - sun.x, (v - sun.y) * (height / width));
      const glow = Math.exp(-distance * 5) * 0.35;
      const disc = 1 - smooth(sun.radius - 0.002, sun.radius + 0.002, distance);
      // Thin gaps cut the lower half of the sun into bars.
      const bars = v > sun.y + 0.02 && ((v - sun.y) * 26) % 1 < 0.32 ? 0 : 1;
      color = color.map((c, i) => mix(c + glow, [1.0, 0.93, 0.7][i], disc * bars));
      for (const ridge of ridges) {
        let edge = ridge.base;
        for (const [frequency, amplitude, phase] of ridge.waves) {
          edge += Math.sin(u * frequency * Math.PI * 2 + phase) * amplitude;
        }
        const cover = smooth(edge - 0.0015, edge + 0.0015, v);
        // Each ridge is lighter along its crest.
        const crest = 1 + 0.35 * Math.exp(-(v - edge) * 22);
        color = color.map((c, i) => mix(c, ridge.color[i] * crest, cover));
      }
      const at = (py * width + px) * 3;
      for (let i = 0; i < 3; i++) pixels[at + i] = Math.round(clamp(color[i]) * 255);
    }
  }
  return png(width, height, pixels);
}

// -------------------------------------------------------------- ripples.mp4

/** Two sets of rings crossing; the last frame leads back into the first. */
function ripples(path) {
  const [width, height, frames, fps] = [480, 270, 96, 24];
  const palette = (t) => [0, 1, 2].map((i) => 0.5 + 0.5 * Math.cos(Math.PI * 2 * (t + [0.0, 0.33, 0.67][i])));
  const raw = Buffer.alloc(width * height * 3 * frames);
  for (let frame = 0; frame < frames; frame++) {
    const turn = (frame / frames) * Math.PI * 2;
    const centres = [
      [0.5 + 0.22 * Math.cos(turn), 0.5 + 0.3 * Math.sin(turn)],
      [0.5 - 0.22 * Math.cos(turn), 0.5 - 0.3 * Math.sin(turn)],
    ];
    for (let py = 0; py < height; py++) {
      for (let px = 0; px < width; px++) {
        const u = ((px + 0.5) / width - 0.5) * (width / height) + 0.5;
        const v = (py + 0.5) / height;
        let wave = 0;
        for (const [cx, cy] of centres) {
          wave += Math.sin(Math.hypot(u - cx, v - cy) * 38 - turn * 3);
        }
        const lines = smooth(0.15, 0.6, Math.abs(wave) / 2);
        const tint = palette(Math.hypot(u - 0.5, v - 0.5) * 0.9 - frame / frames);
        const at = ((frame * height + py) * width + px) * 3;
        for (let i = 0; i < 3; i++) raw[at + i] = Math.round(clamp(tint[i] * lines * 1.1 + 0.02) * 255);
      }
    }
  }
  const result = spawnSync('ffmpeg', [
    '-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', `${width}x${height}`,
    '-r', String(fps), '-i', '-', '-an', '-c:v', 'libx264', '-preset', 'veryslow', '-crf', '27',
    '-pix_fmt', 'yuv420p', '-movflags', '+faststart', '-map_metadata', '-1', '-fflags', '+bitexact',
    path,
  ], { input: raw, maxBuffer: 1 << 28 });
  if (result.status !== 0) throw new Error('ffmpeg failed: ' + (result.stderr?.toString() || result.error));
}

writeFileSync(join(OUT, 'totem.glb'), totem());
writeFileSync(join(OUT, 'dunes.png'), dunes());
ripples(join(OUT, 'ripples.mp4'));
for (const file of ['totem.glb', 'dunes.png', 'ripples.mp4']) {
  const bytes = readFileSync(join(OUT, file));
  console.log(createHash('sha256').update(bytes).digest('hex'), bytes.length, file);
}
