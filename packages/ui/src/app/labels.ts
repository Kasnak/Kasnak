// Translated labels for engine catalog data. Built-in fabric profiles are translated by id;
// unknown ids fall back to the engine's (English) text.

import type { TFunction } from 'i18next';
import type { FabricProfile, MachineProfile, Warning } from '@kasnak/engine-api';

export function fabricLabel(t: TFunction, f: FabricProfile): { name: string; notes: string } {
  return {
    name: t(`fabrics.${f.id}.name`, { defaultValue: f.name }),
    notes: t(`fabrics.${f.id}.notes`, { defaultValue: f.notes }),
  };
}

export function machineLabel(t: TFunction, m: MachineProfile): string {
  if (m.brand === 'Generic') return t(`machines.${m.id}`, { defaultValue: m.model });
  return `${m.brand} ${m.model}`;
}

/**
 * Text of a validation warning. English shows the engine's detailed message; other languages
 * show a translated summary for known codes (the engine only speaks English).
 */
export function warningText(t: TFunction, language: string, w: Warning): string {
  if (language.startsWith('en') && w.message) return w.message;
  return t(`warnings.codes.${w.code}`, { defaultValue: w.message });
}
