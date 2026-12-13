// MA-01: standard hoops by system (hoopPresets.json, written by scripts/import-machines.mjs from the
// researched list) offered as starting points in the custom-hoop form. Sizes landscape, in mm.

import data from './hoopPresets.json';

export interface HoopPreset {
  system: string;
  brand: string;
  name: string;
  width: number;
  height: number;
  shape?: 'oval';
}

export const HOOP_PRESETS: HoopPreset[] = data as HoopPreset[];

/** The name a preset gives a new hoop: the maker's hoop name, with the brand when it lacks it. */
export function presetHoopName(p: HoopPreset): string {
  return p.name.toLowerCase().includes(p.brand.toLowerCase()) ? p.name : `${p.brand} ${p.name}`;
}
