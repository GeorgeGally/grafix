// Starting looks for the nodes whose settings are slow to dial in by hand.
// A preset sets every value it lists in one undo step; settings it leaves
// out keep what they had.
import type { GraphParamValue } from './graph-types';

export type Rgb = [number, number, number];
export interface Preset {
  name: string;
  values: Record<string, GraphParamValue>;
}

function material(name: string, base: Rgb, metallic: number, roughness: number,
  extra: Partial<{ clearcoat: number; opacity: number; emissive: Rgb; glow: number }> = {}): Preset {
  return {
    name,
    values: {
      base_color: base, metallic, roughness,
      clearcoat: extra.clearcoat ?? 0,
      opacity: extra.opacity ?? 1,
      emissive_color: extra.emissive ?? [0, 0, 0],
      emissive_strength: extra.glow ?? 0,
    },
  };
}

export const MATERIAL_PRESETS: Preset[] = [
  material('Chrome', [0.95, 0.95, 0.96], 1, 0.05),
  material('Gold', [1.0, 0.77, 0.34], 1, 0.22),
  material('Copper', [0.96, 0.58, 0.42], 1, 0.3),
  material('Steel', [0.62, 0.63, 0.65], 1, 0.48),
  material('Plastic', [0.85, 0.12, 0.1], 0, 0.18, { clearcoat: 0.8 }),
  material('Paint', [0.05, 0.16, 0.5], 0.5, 0.35, { clearcoat: 1 }),
  material('Clay', [0.78, 0.69, 0.6], 0, 0.9),
  material('Rubber', [0.06, 0.06, 0.07], 0, 0.75),
  material('Enamel', [0.94, 0.93, 0.9], 0, 0.12, { clearcoat: 1 }),
  material('Glass', [0.82, 0.9, 0.95], 0, 0.04, { opacity: 0.25, clearcoat: 1 }),
  material('Neon', [0.1, 0.9, 1.0], 0, 0.4, { emissive: [0.1, 0.9, 1.0], glow: 8 }),
  material('Lava', [0.2, 0.04, 0.02], 0, 0.85, { emissive: [1.0, 0.32, 0.05], glow: 4 }),
];

function sky(name: string, top: Rgb, horizon: Rgb, bottom: Rgb, fog: string, fogColor: Rgb,
  density: number, glow: number): Preset {
  return {
    name,
    values: {
      sky: true, sky_top: top, sky_horizon: horizon, sky_bottom: bottom,
      fog, fog_color: fogColor, fog_density: density, sun_glow: glow,
    },
  };
}

export const ATMOSPHERE_PRESETS: Preset[] = [
  sky('Night', [0.01, 0.015, 0.04], [0.06, 0.07, 0.14], [0.005, 0.005, 0.01], 'exponential', [0.03, 0.035, 0.07], 0.05, 0.2),
  sky('Dusk', [0.06, 0.07, 0.2], [0.85, 0.38, 0.22], [0.04, 0.02, 0.03], 'exponential', [0.35, 0.18, 0.16], 0.04, 1.2),
  sky('Dawn', [0.28, 0.42, 0.7], [0.98, 0.72, 0.55], [0.2, 0.18, 0.2], 'exponential', [0.75, 0.62, 0.58], 0.03, 0.9),
  sky('Day', [0.16, 0.4, 0.85], [0.7, 0.82, 0.95], [0.35, 0.37, 0.4], 'exponential', [0.62, 0.72, 0.85], 0.012, 0.5),
  sky('Studio', [0.05, 0.05, 0.055], [0.14, 0.14, 0.15], [0.04, 0.04, 0.045], 'exponential', [0.08, 0.08, 0.09], 0.03, 0),
  sky('Haze', [0.42, 0.44, 0.48], [0.66, 0.66, 0.66], [0.36, 0.36, 0.38], 'exponential_squared', [0.6, 0.61, 0.63], 0.09, 0.3),
];

/** The presets offered for a node type, if any. */
export function presetsFor(type: string): Preset[] | undefined {
  if (type === 'material.pbr') return MATERIAL_PRESETS;
  if (type === 'environment.atmosphere') return ATMOSPHERE_PRESETS;
  return undefined;
}

const css = (c: GraphParamValue | undefined, fallback: Rgb = [0, 0, 0]) => {
  const [r, g, b] = Array.isArray(c) && c.length === 3 ? c.map(Number) : fallback;
  const to = (v: number) => Math.round(Math.max(0, Math.min(1, v)) * 255);
  return `rgb(${to(r)} ${to(g)} ${to(b)})`;
};

/** A CSS background that previews a preset: a lit ball for a material, the sky for an atmosphere. */
export function swatchStyle(type: string, values: Record<string, GraphParamValue>): string {
  if (type === 'environment.atmosphere') {
    return `linear-gradient(180deg, ${css(values.sky_top)} 0%, ${css(values.sky_horizon)} 62%, ${css(values.sky_bottom)} 100%)`;
  }
  const base = css(values.base_color);
  const rough = Number(values.roughness ?? 0.5);
  const metal = Number(values.metallic ?? 0);
  const glow = Number(values.emissive_strength ?? 0) > 0;
  const spot = Math.round(8 + rough * 34);
  const shine = (1 - rough) * (metal > 0.5 ? 0.95 : 0.75);
  const rim = glow ? css(values.emissive_color) : `rgb(0 0 0 / ${metal > 0.5 ? 0.7 : 0.55})`;
  return [
    `radial-gradient(circle at 34% 28%, rgb(255 255 255 / ${shine.toFixed(2)}) 0, rgb(255 255 255 / 0) ${spot}%)`,
    `radial-gradient(circle at 50% 50%, ${glow ? css(values.emissive_color) : base} 0, ${base} 52%, ${rim} 100%)`,
  ].join(', ');
}
