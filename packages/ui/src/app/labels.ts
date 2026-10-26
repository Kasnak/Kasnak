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

// ----- undo labels ------------------------------------------------------------------------------
// Commands are stored in the engine's history with a *label key* (plus arguments) rather than
// translated text, so "Undo …" always shows in the current language. Argument values written as
// "$t:<key>" are translated too. Labels from elsewhere (engine, AI) are shown as they are, except
// the engine's own fixed labels, which are mapped to keys.

const LABEL_PREFIX = 'k:';

export type LabelArgs = Record<string, string | number>;

export function cmdLabel(key: string, args?: LabelArgs): string {
  return `${LABEL_PREFIX}${key}${args ? `|${JSON.stringify(args)}` : ''}`;
}

const ENGINE_LABELS: Record<string, string> = {
  'Update to current defaults': 'cmd.updateDefaults', // D-53: engine.upgradeDefaults()
  'Import SVG': 'cmd.importSvg',
  'Import machine file': 'cmd.importMachine',
  'Auto-digitize image': 'cmd.autoDigitize',
  'Auto-sequence': 'cmd.autoSequence',
  'Add object': 'cmd.addObject',
  'Edit object': 'cmd.editObject',
  'Change sewing order': 'cmd.reorder',
  'Change threads': 'cmd.palette',
  'Change design settings': 'cmd.settings',
  'Change design info': 'cmd.renameDesign',
  'Digitize region': 'cmd.digitizeRegion',
  'Change backdrop': 'cmd.backdrop',
  // ui-decor (K5): engine commands splitObjectAt (SM-04) and batchApplique (AP-06)
  'Split object': 'decor.cmd.split',
  'Batch appliqué': 'decor.cmd.batchApplique',
  // ui-fixes (owner report 2026-10-26): the audit found "Undo: Convert text to objects" in English
  // in the Turkish UI (engine label TEXT_TO_OBJECTS_LABEL, kasnak-engine text_ops.rs)
  'Convert text to objects': 'lettering.actions.textToObjects',
};

export function displayLabel(t: TFunction, label: string | null): string | null {
  if (label === null) return null;
  if (label.startsWith(LABEL_PREFIX)) {
    const body = label.slice(LABEL_PREFIX.length);
    const bar = body.indexOf('|');
    const key = bar < 0 ? body : body.slice(0, bar);
    let args: LabelArgs = {};
    if (bar >= 0) {
      try {
        args = JSON.parse(body.slice(bar + 1)) as LabelArgs;
      } catch {
        args = {};
      }
    }
    const resolved: LabelArgs = {};
    for (const [k, v] of Object.entries(args)) resolved[k] = typeof v === 'string' && v.startsWith('$t:') ? t(v.slice(3)) : v;
    return t(key, resolved);
  }
  const mapped = ENGINE_LABELS[label];
  return mapped ? t(mapped) : label;
}
