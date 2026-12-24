// Words the inspector shows for settings whose engine names are technical.

import type { ParamSpec } from './graph-types';

const PARAM_LABELS: Record<string, Record<string, string>> = {
  'clone.cloner': { mode: 'Drawing' },
};

const OPTION_LABELS: Record<string, Record<string, Record<string, string>>> = {
  'clone.cloner': {
    mode: { custom: 'Fast', builtin: 'Full lighting', unbatched: 'One by one' },
  },
};

function humanize(name: string): string {
  const words = name.replaceAll('_', ' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** A setting's name as the inspector shows it. */
export function paramLabel(type: string, name: string): string {
  return PARAM_LABELS[type]?.[name] ?? humanize(name);
}

/** One choice of a setting, as the inspector shows it. */
export function optionLabel(type: string, name: string, option: string): string {
  return OPTION_LABELS[type]?.[name]?.[option] ?? humanize(option);
}

/** A choice between only "on" and "off" reads better as a checkbox. */
export function isToggle(param: Pick<ParamSpec, 'kind' | 'options'>): boolean {
  const options = param.options ?? [];
  return param.kind === 'enum' && options.length === 2 && options.includes('on') && options.includes('off');
}
