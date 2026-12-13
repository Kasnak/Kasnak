// MA-01: helpers of the built-in machine list (hundreds of models from makers' public specs):
// display names, search, brand → model groups by class, the largest sewing field and grouped
// options for plain <Select>s.

import { MACHINE_CLASSES, type Hoop, type MachineClass, type MachineProfile } from '@kasnak/engine-api';
import type { TFunction } from 'i18next';
import { machineLabel } from '../app/labels';
import { isUserMachineId } from '../lib/userMachines';

export const GENERIC_BRAND = 'Generic';
export type ClassKey = MachineClass | 'other';

/** Display name of a machine (user machines: brand + model). */
export function machineName(t: TFunction, m: MachineProfile): string {
  return isUserMachineId(m.id) ? [m.brand, m.model].filter(Boolean).join(' ') : machineLabel(t, m);
}

/** The hoop with the largest sewing field. */
export function largestHoop(m: MachineProfile): Hoop | undefined {
  return m.hoops.reduce<Hoop | undefined>((a, h) => (!a || h.width * h.height > a.width * a.height ? h : a), undefined);
}

const fold = (s: string) => s.normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase();

/** Does the machine match every word of `query` (brand, model, id, `label`, formats; case and accents ignored)? */
export function machineMatches(m: MachineProfile, query: string, label = ''): boolean {
  const text = fold(`${m.brand} ${m.model} ${m.id} ${label} ${m.formats.join(' ')}`);
  return fold(query).split(/\s+/).filter(Boolean).every((w) => text.includes(w));
}

export interface ClassGroup {
  cls: ClassKey;
  brands: { brand: string; models: MachineProfile[] }[];
}

const classOf = (m: MachineProfile): ClassKey => (m.class && MACHINE_CLASSES.includes(m.class) ? m.class : 'other');
const byName = (a: string, b: string) => a.localeCompare(b, 'en', { sensitivity: 'base' });

/** Machines other than the generic profiles: by class (home … industrial, other), brands A–Z, models in list order. */
export function groupByClass(machines: MachineProfile[]): ClassGroup[] {
  const out: ClassGroup[] = [];
  for (const cls of [...MACHINE_CLASSES, 'other'] as ClassKey[]) {
    const inClass = machines.filter((m) => m.brand !== GENERIC_BRAND && classOf(m) === cls);
    const brands = [...new Set(inClass.map((m) => m.brand))].sort(byName);
    if (brands.length) out.push({ cls, brands: brands.map((brand) => ({ brand, models: inClass.filter((m) => m.brand === brand) })) });
  }
  return out;
}

/** Options for a plain <Select>: the generic profiles first, then one group per brand (A–Z). */
export function machineOptions(t: TFunction, machines: MachineProfile[]): { value: string; label: string; group?: string }[] {
  const generic = machines.filter((m) => m.brand === GENERIC_BRAND);
  const rest = machines.filter((m) => m.brand !== GENERIC_BRAND).sort((a, b) => byName(a.brand, b.brand));
  return [...generic.map((m) => ({ value: m.id, label: machineLabel(t, m) })), ...rest.map((m) => ({ value: m.id, label: m.model, group: m.brand }))];
}
