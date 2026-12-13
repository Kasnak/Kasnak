// Defaults for new objects (CU-08): "Use as default for new fills / lines" stores the selected
// object's full stitch parameters, underlay and lock stitches per stitch type (UI preference
// `ui.newDefaults`). New shapes drawn with that stitch type start with them; the "New fills /
// New lines" pickers still decide the type and what makes a line look the way it was picked
// (line look and repeats, satin line width and border mode, open zigzag spacing).

import type { KObject, StitchKind, StitchKindName } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { selectedObjects } from '../store/store';
import { PROD_SETTINGS, type NewDefault, type NewDefaults } from './state';

/** Stitch types whose defaults can be stored (shape-only kinds are left out). */
export const DEFAULTABLE: StitchKindName[] = ['run', 'satin', 'fill', 'contour', 'applique', 'stipple', 'cross', 'open_fill', 'ripple'];

export function canUseAsDefault(o: KObject | undefined): boolean {
  return !!o && DEFAULTABLE.includes(o.stitch.type) && o.shape.type !== 'text' && o.shape.type !== 'stitches';
}

/**
 * The stitch a new object gets: the stored parameters of its type with the fields the picker
 * decided kept from `picked`.
 */
export function mergeStitchDefault(picked: StitchKind, stored: StitchKind | undefined): StitchKind {
  if (!stored || stored.type !== picked.type) return picked;
  const merged = { ...structuredClone(stored) } as StitchKind;
  if (picked.type === 'run' && merged.type === 'run') {
    merged.repeats = picked.repeats;
    merged.style = picked.style ? structuredClone(picked.style) : merged.style;
    // A stored style keeps its own parameters when the picker asked for the same look.
    if (stored.type === 'run' && stored.style && picked.style && stored.style.type === picked.style.type) merged.style = structuredClone(stored.style);
  }
  if (picked.type === 'satin' && merged.type === 'satin') {
    merged.width = picked.width;
    merged.centre_line = picked.centre_line;
    // Open zigzag (wide fixed spacing) stays open.
    if (picked.auto_spacing === false && picked.spacing >= 1) {
      merged.spacing = picked.spacing;
      merged.auto_spacing = false;
    }
  }
  return merged;
}

export function newDefaultsOf(s: Pick<AppState, 'production'>): NewDefaults {
  return s.production.newDefaults;
}

/** Store the selected object's settings as the default for new objects of its stitch type. */
export function storeAsDefault(c: Controller): boolean {
  const s = c.store.getState();
  const o = selectedObjects(s)[0];
  if (!canUseAsDefault(o)) {
    c.toast('info', c.t('prod.defaults.notPossible'));
    return false;
  }
  const entry: NewDefault = { stitch: structuredClone(o.stitch), underlay: structuredClone(o.underlay), locks: structuredClone(o.locks) };
  setNewDefaults(c, { ...s.production.newDefaults, [o.stitch.type]: entry });
  c.toast('success', c.t('prod.defaults.saved', { kind: c.t(`stitch.${o.stitch.type}`) }), {
    label: c.t('prod.defaults.reset'),
    run: () => resetDefault(c, o.stitch.type),
  });
  return true;
}

export function resetDefault(c: Controller, kind?: StitchKindName): void {
  const cur = c.store.getState().production.newDefaults;
  if (!kind) return setNewDefaults(c, {});
  const next = { ...cur };
  delete next[kind];
  setNewDefaults(c, next);
}

export function setNewDefaults(c: Controller, next: NewDefaults): void {
  const s = c.store.getState();
  c.store.setState({ production: { ...s.production, newDefaults: next } });
  void c.root.host.saveSetting(PROD_SETTINGS.newDefaults, next).catch(() => undefined);
}

/** Controller hook: the stitch of a new object (`Controller.newStitch`). */
export function applyStitchDefault(s: Pick<AppState, 'production'>, picked: StitchKind): StitchKind {
  return mergeStitchDefault(picked, s.production.newDefaults[picked.type]?.stitch);
}

/**
 * Controller hook (`addObjects` with an "Add …" label): new objects of a type with stored defaults
 * get its underlay and lock stitches (their stitch already came from `applyStitchDefault`).
 */
export function applyObjectDefaults(s: Pick<AppState, 'production'>, objects: KObject[], label: string): KObject[] {
  if (!/^k:cmd\.add(\||$)/.test(label)) return objects;
  const defaults = s.production.newDefaults;
  if (!Object.keys(defaults).length) return objects;
  return objects.map((o) => {
    const d = defaults[o.stitch.type];
    if (!d || o.shape.type === 'text') return o;
    return { ...o, underlay: structuredClone(d.underlay), locks: structuredClone(d.locks) };
  });
}
