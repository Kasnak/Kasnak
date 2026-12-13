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
  // ui-fn (arrange/digitize): codes whose message names a hooping, an object or a count get a
  // translated text with those values (`warnings.detail.<code>`) when the message can be read
  const args = warningArgs(w, language);
  if (args && 'hooping' in args) {
    // a numbered hooping reads "Hooping 2" (hooping.nth); a named one "Hooping “Left”"
    args.hooping = /^\d+$/.test(args.hooping) ? t('hooping.nth', { n: args.hooping }) : t('warnings.hoopingNamed', { name: args.hooping });
  }
  if (args) return t(`warnings.detail.${w.code}`, { ...args, defaultValue: t(`warnings.codes.${w.code}`, { defaultValue: w.message }) });
  return t(`warnings.codes.${w.code}`, { defaultValue: w.message });
}

/**
 * ui-fn (arrange/digitize): the values in the engine's (English) message of these codes, read with
 * the engine's own wording (crates/kasnak-engine/src/{hooping,validate}.rs, kasnak-wasm core.rs).
 * Every code listed here has `warnings.detail.<code>` texts; several patterns per code are tried in order.
 */
export const WARNING_ARGS: Record<string, RegExp[]> = {
  // `hooping`: the hooping's name ("" = unnamed: the summary is used); also "Hooping 2" without quotes
  hooping_invalid: [/^Hooping "(?<hooping>.*)" has no usable hoop size or position\./, /^Hooping (?<hooping>[^"]\S*) has no usable hoop/],
  hooping_empty: [/^Hooping "(?<hooping>.*)" sews nothing\./, /^Hooping (?<hooping>[^"]\S*) sews nothing\./],
  hooping_no_marks: [/^Hooping "(?<hooping>.*)" does not overlap an earlier hooping enough/, /^Hooping (?<hooping>[^"]\S*) does not overlap an earlier hooping/],
  hooping_marks_on_design: [/between hoopings (?<a>\d+) and (?<b>\d+) lie on the design/],
  hooping_layer_order: [/^"(?<name>.*)" is sewn in hooping (?<n>\d+) but lies on stitching/, /^A part of "(?<name>.*)" in hooping (?<n>\d+) lies under stitching/],
  hooping_split: [/^(?<count>\d+) object\(s\) are split between hoopings with (?<overlap>[\d.]+) mm overlap/],
  hooping_uncovered: [/^(?<count>\d+) needle drops lie outside every hooping/],
  backdrop_missing: [/^The backdrop image "(?<name>.*)" is missing/],
  invalid_machine: [/^Machine profile "(?<name>.*)" has unusable values/],
  web_object_limit: [/has (?<count>[\d,.\s ]+) objects; Kasnak Web edits designs with up to (?<max>[\d,.\s ]+)\./],
  web_stitch_limit: [/has (?<count>[\d,.\s ]+) stitches; Kasnak Web edits designs with up to (?<max>[\d,.\s ]+)\./],
  // wave Z (D-66): the new checks (crates/kasnak-engine/src/validate.rs)
  satin_too_narrow: [/is at most (?<width>[\d.]+) mm wide; satin narrower than (?<min>[\d.]+) mm/],
  fill_too_small: [/is only (?<w>[\d.]+) × (?<h>[\d.]+) mm; fills smaller than (?<min>[\d.]+) mm/],
  fill_too_narrow: [/is narrower than (?<min>[\d.]+) mm in (?<count>\d+) places? \(about (?<width>[\d.]+) mm\)/],
  letters_too_small: [/has (?<cap>[\d.]+) mm capitals; letters lower than (?<min>[\d.]+) mm/],
  near_hoop_edge: [/comes within (?<gap>[\d.]+) mm of the edge.*?keep at\s+least (?<min>[\d.]+) mm free/],
  jump_not_trimmed: [/^(?<count>\d+) jumps? longer than (?<min>[\d.]+) mm (?:is|are) not trimmed \(longest (?<longest>[\d.]+) mm\)/],
  stitch_too_short: [/(?<count>\d+) stitch(?:es)? (?:added while planning .*?)?shorter than\s+(?<min>[\d.]+) mm \(shortest (?<shortest>[\d.]+) mm\)/],
  stitch_too_long: [/(?<count>\d+) stitch(?:es)? (?:added while planning .*?)?longer than (?<max>[\d.]+) mm \(longest (?<longest>[\d.]+) mm\)/],
  piece_too_short: [/(?<count>\d+) pieces? of stitching between two cuts spanning less than (?<min>[\d.]+) mm/],
  needle_pile: [/pile up in (?<count>\d+) spots? \(up to (?<most>\d+) in/],
  // the objects' names are left out: an unnamed one reads "Fill object" in the engine's English
  gap_too_narrow: [/is only (?<gap>[\d.]+) mm from .*?; cloth narrower than (?<min>[\d.]+) mm/],
  // D-93: one design-wide warning for spots over the thread-layer cap (crates/kasnak-engine/src/validate.rs)
  thread_stack: [/over (?<max>\d+) layers deep in (?<count>\d+) spots? \((?<area>[\d.]+) mm² in all, up to (?<most>\d+) layers near \((?<x>-?[\d.]+), (?<y>-?[\d.]+)\) mm\)/],
  // Zigzag head-to-head: lettering below its font's range, stacked fills with parallel rows
  text_below_font_range: [/is (?<cap>[\d.]+) mm high; its font sews well from (?<min>[\d.]+) mm/],
  fills_same_direction: [/ to (?<angle>-?[\d.]+)°\.$/],
};

/** The values of a warning's message (numbers in the reader's format), or null when it can't be read. */
export function warningArgs(w: Pick<Warning, 'code' | 'message'>, language: string): Record<string, string> | null {
  for (const re of WARNING_ARGS[w.code] ?? []) {
    const m = re.exec(w.message ?? '');
    if (!m?.groups) continue;
    const out: Record<string, string> = {};
    // an empty name (an unnamed hooping in the engine's message) says nothing: use the summary
    if (Object.values(m.groups).some((v) => !(v ?? '').trim())) return null;
    for (const [k, v] of Object.entries(m.groups)) {
      const s = (v ?? '').trim();
      // numbers follow the language: decimals ("1.5" → "1,5") and grouped counts ("12,345" → "12.345")
      if (/^-?\d+\.\d+$/.test(s)) out[k] = Number(s).toLocaleString(language);
      else if (/^\d{1,3}(,\d{3})+$/.test(s)) out[k] = Number(s.replace(/,/g, '')).toLocaleString(language);
      else out[k] = s;
    }
    return out;
  }
  return null;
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
  'Reduce thread stacks': 'cmd.reduceThreadStacks', // D-81: engine.reduceThreadStacks()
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
  // MA-16: engine label BREAK_INTO_COLUMNS_LABEL (kasnak-engine columns.rs)
  'Break into columns': 'columns.actions.breakIntoColumns',
  // canvas comments: the engine's label of `set_comments` (e.g. written by the AI assistant)
  'Change comments': 'comments.cmd.change',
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
