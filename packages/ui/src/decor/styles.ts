// ui-decor (K5): named stitch styles (CU-07; D-61). A style is an object's stitch settings (stitch
// type and parameters, underlay, lock stitches) under a name. Three lists:
//   starter   – shipped with Kasnak (translated names, ids `starter:…`), can be hidden
//   mine      – the user's library, kept in the UI preferences (`ui.decor`)
//   design    – styles shared with the design (`Design.styles`, `set_styles`), so the file carries
//               them to another computer; "Add to my styles" copies one into the library
// Applying a style is one undo step; it keeps what belongs to the shape (stitch angle, satin width
// and border / fill mode, radial centre, guide curves, stamps, split lines) and skips objects whose
// shape cannot take the style's stitch type.

import type { Design, KObject, LockSettings, NamedStyle, ObjectId, StitchKind, Underlay } from '@kasnak/engine-api';
import { defaultFill, defaultLocks, defaultOpenFill, defaultRun, defaultSatin, newId } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { availableStitchKinds } from '../lib/objects';
import type { Controller } from '../store/controller';
import { decorStore, MAX_USER_STYLES, setDecorPrefs, type UserStyle } from './state';

export const STARTER_PREFIX = 'starter:';

/** Starter styles (values for typical cases; the defaults of the engine elsewhere, D-48). */
export const STARTER_STYLES: UserStyle[] = [
  {
    // Small letters (3–6 mm): a little more open, light pull compensation, centre-run underlay.
    id: `${STARTER_PREFIX}small_lettering_satin`,
    name: 'small_lettering_satin',
    stitch: { type: 'satin', ...defaultSatin(), spacing: 0.38, pull_comp: 0.15, auto_spacing: true, short_stitches: true },
    underlay: { mode: 'manual', layers: [{ kind: 'center_run', spacing: 2, stitch_length: 2, inset: 0, angle_offset_deg: 90 }] },
    locks: defaultLocks(),
  },
  {
    // Towels / fleece: denser rows, more pull compensation and a crossing underlay that flattens the pile.
    id: `${STARTER_PREFIX}towel_fill`,
    name: 'towel_fill',
    stitch: { type: 'fill', ...defaultFill(), spacing: 0.36, stitch_length: 3.5, pull_comp: 0.35 },
    underlay: {
      mode: 'manual',
      layers: [
        { kind: 'edge_run', spacing: 2, stitch_length: 2.5, inset: 0.5, angle_offset_deg: 0 },
        { kind: 'tatami', spacing: 1.5, stitch_length: 3, inset: 0.6, angle_offset_deg: 90 },
      ],
    },
    locks: defaultLocks(),
  },
  {
    // Light backgrounds: open rows with a little random offset, no underlay, so the fabric shows.
    id: `${STARTER_PREFIX}light_background_fill`,
    name: 'light_background_fill',
    stitch: { type: 'fill', ...defaultFill(), spacing: 0.7, stitch_length: 5, random_offset: 0.3 },
    underlay: { mode: 'none' },
    locks: defaultLocks(),
  },
  {
    // Bold outline: a triple (bean) run of 2.5 mm stitches.
    id: `${STARTER_PREFIX}bold_outline`,
    name: 'bold_outline',
    stitch: { type: 'run', ...defaultRun(), length: 2.5, repeats: 3 },
    locks: defaultLocks(),
  },
  {
    // Free-standing lace base (SP-02).
    id: `${STARTER_PREFIX}lace_lattice`,
    name: 'lace_lattice',
    stitch: { type: 'open_fill', ...defaultOpenFill(), pattern: 'lattice', spacing: 2 },
    underlay: { mode: 'none' },
    locks: defaultLocks(),
  },
];

export const isStarter = (id: string) => id.startsWith(STARTER_PREFIX);

/** Display name (starter styles are translated). */
export function styleName(t: (k: string, o?: Record<string, unknown>) => string, s: Pick<UserStyle, 'id' | 'name'>): string {
  return isStarter(s.id) ? t(`decor.styles.starter.${s.name}`, { defaultValue: s.name }) : s.name;
}

export interface StyleRow {
  style: UserStyle;
  source: 'starter' | 'mine' | 'design';
  favourite: boolean;
  /** Also in the design (shared). */
  shared: boolean;
}

/** Every style the panels list: favourites first, then mine, the design's, the starters. */
export function styleRows(c: Controller, design: Design | null): StyleRow[] {
  const prefs = decorStore(c).getState().prefs;
  const fav = new Set(prefs.favourites);
  const inDesign = new Map((design?.styles ?? []).map((s) => [s.id, s]));
  const mineIds = new Set(prefs.styles.map((s) => s.id));
  const rows: StyleRow[] = [
    ...prefs.styles.map((s) => ({ style: s, source: 'mine' as const, favourite: fav.has(s.id), shared: inDesign.has(s.id) })),
    ...[...inDesign.values()].filter((s) => !mineIds.has(s.id)).map((s) => ({ style: s as UserStyle, source: 'design' as const, favourite: fav.has(s.id), shared: true })),
    ...STARTER_STYLES.filter((s) => !prefs.hiddenStarters.includes(s.id)).map((s) => ({ style: s, source: 'starter' as const, favourite: fav.has(s.id), shared: inDesign.has(s.id) })),
  ];
  return [...rows.filter((r) => r.favourite), ...rows.filter((r) => !r.favourite)];
}

/** Can `o` take `style` (its shape supports the stitch type)? */
export function styleFits(o: KObject, style: Pick<UserStyle, 'stitch'>, advanced: boolean): boolean {
  if (o.locked || o.shape.type === 'stitches') return false;
  if (o.shape.type === 'text') return style.stitch.type === 'satin' || style.stitch.type === 'fill';
  return o.stitch.type === style.stitch.type || availableStitchKinds(o, advanced).includes(style.stitch.type);
}

/** The object's stitch with the style applied (keeping what belongs to the shape). */
export function styledStitch(o: KObject, style: Pick<UserStyle, 'stitch'>): StitchKind {
  const next = structuredClone(style.stitch) as StitchKind;
  const cur = o.stitch;
  if (next.type === 'satin' && cur.type === 'satin') {
    next.width = cur.width;
    next.centre_line = cur.centre_line;
    next.angle_deg = cur.angle_deg;
  }
  if ((next.type === 'fill' || next.type === 'open_fill' || next.type === 'motif_fill') && (cur.type === 'fill' || cur.type === 'open_fill' || cur.type === 'motif_fill')) next.angle_deg = cur.angle_deg;
  if (next.type === 'fill' && cur.type === 'fill') {
    for (const k of ['radial_centre', 'guide_curves', 'stamps', 'split_lines'] as const) {
      const v = cur[k];
      if (v !== undefined && v !== null) (next as unknown as Record<string, unknown>)[k] = structuredClone(v);
      else delete (next as unknown as Record<string, unknown>)[k];
    }
  }
  return next;
}

/** `o` with the style (text objects take only underlay and lock stitches). */
export function applyStyleTo(o: KObject, style: Pick<UserStyle, 'stitch' | 'underlay' | 'locks'>, advanced: boolean): KObject {
  if (!styleFits(o, style, advanced)) return o;
  const out: KObject = { ...o };
  if (o.shape.type !== 'text') out.stitch = styledStitch(o, style);
  if (style.underlay) out.underlay = structuredClone(style.underlay) as Underlay;
  if (style.locks) out.locks = structuredClone(style.locks) as LockSettings;
  return out;
}

/** Apply a style to objects (one undo step); returns how many changed. */
export async function applyStyle(c: Controller, style: UserStyle, ids?: ObjectId[]): Promise<number> {
  const s = c.store.getState();
  const targets = ids ?? s.selection;
  const adv = c.engine.features.advancedStitches;
  const fits = (s.design?.objects ?? []).filter((o) => targets.includes(o.id) && styleFits(o, style, adv));
  if (!fits.length) {
    c.toast('info', c.t('decor.styles.noFit'));
    return 0;
  }
  const ok = await c.updateObjects(fits.map((o) => o.id), (o) => applyStyleTo(o, style, adv), cmdLabel('decor.cmd.applyStyle', { name: isStarter(style.id) ? `$t:decor.styles.starter.${style.name}` : style.name }) /* ui-fixes (owner report 2026-10-26): starter styles showed their id in the undo label */);
  if (ok && fits.length < targets.length) c.toast('info', c.t('decor.styles.someSkipped', { count: targets.length - fits.length }));
  return ok ? fits.length : 0;
}

/** The style of an object's current settings. */
export function styleFromObject(o: KObject, name: string): UserStyle {
  const stitch = structuredClone(o.stitch) as StitchKind;
  if (stitch.type === 'fill') {
    // shape-bound values are not part of a style
    delete stitch.radial_centre;
    delete stitch.guide_curves;
    delete stitch.stamps;
    delete stitch.split_lines;
  }
  return { id: newId(), name: name.trim().slice(0, 80), stitch, underlay: structuredClone(o.underlay), locks: structuredClone(o.locks) };
}

/** Objects whose settings can be saved as a style. */
export function canSaveStyle(o: KObject | undefined): boolean {
  return !!o && o.shape.type !== 'text' && o.stitch.type !== 'manual' && o.stitch.type !== 'imported';
}

/** "Save as style" (user library). */
export function saveStyle(c: Controller, o: KObject, name: string): UserStyle | null {
  if (!canSaveStyle(o) || !name.trim()) return null;
  const st = styleFromObject(o, name);
  const prefs = decorStore(c).getState().prefs;
  if (prefs.styles.length >= MAX_USER_STYLES) {
    c.toast('warning', c.t('decor.styles.full', { count: MAX_USER_STYLES }));
    return null;
  }
  setDecorPrefs(c, { styles: [st, ...prefs.styles] });
  c.toast('success', c.t('decor.styles.saved', { name: st.name }));
  return st;
}

export function renameStyle(c: Controller, id: string, name: string): Promise<boolean> {
  const n = name.trim().slice(0, 80);
  const prefs = decorStore(c).getState().prefs;
  if (!n) return Promise.resolve(false);
  if (prefs.styles.some((s) => s.id === id)) setDecorPrefs(c, { styles: prefs.styles.map((s) => (s.id === id ? { ...s, name: n } : s)) });
  // a shared copy in the design follows (undoable)
  return c.exec((d) => {
    if (!d.styles?.some((s) => s.id === id && s.name !== n)) return null;
    return c.batch([{ type: 'set_styles', styles: d.styles.map((s) => (s.id === id ? { ...s, name: n } : s)) }], cmdLabel('decor.cmd.renameStyle'));
  });
}

export function toggleFavourite(c: Controller, id: string): void {
  const prefs = decorStore(c).getState().prefs;
  setDecorPrefs(c, { favourites: prefs.favourites.includes(id) ? prefs.favourites.filter((x) => x !== id) : [id, ...prefs.favourites] });
}

/** Delete from the library (starters are hidden). The design's copy stays (remove it with "Share with design" off). */
export function deleteStyle(c: Controller, id: string): void {
  const prefs = decorStore(c).getState().prefs;
  if (isStarter(id)) setDecorPrefs(c, { hiddenStarters: [...prefs.hiddenStarters, id], favourites: prefs.favourites.filter((x) => x !== id) });
  else setDecorPrefs(c, { styles: prefs.styles.filter((s) => s.id !== id), favourites: prefs.favourites.filter((x) => x !== id) });
}

export function restoreStarters(c: Controller): void {
  setDecorPrefs(c, { hiddenStarters: [] });
}

/** "Share with design" on / off (`set_styles`, one undo step). */
export function setShared(c: Controller, style: UserStyle, on: boolean): Promise<boolean> {
  return c.exec((d) => {
    const cur = d.styles ?? [];
    const has = cur.some((s) => s.id === style.id);
    if (has === on) return null;
    const named: NamedStyle = structuredClone({ id: style.id, name: style.name, stitch: style.stitch, ...(style.underlay ? { underlay: style.underlay } : {}), ...(style.locks ? { locks: style.locks } : {}) });
    return c.batch([{ type: 'set_styles', styles: on ? [...cur, named] : cur.filter((s) => s.id !== style.id) }], cmdLabel(on ? 'decor.cmd.shareStyle' : 'decor.cmd.unshareStyle'));
  });
}

/** Copy a style found in the design into the user's library. */
export function adoptStyle(c: Controller, style: NamedStyle): void {
  const prefs = decorStore(c).getState().prefs;
  if (prefs.styles.some((s) => s.id === style.id)) return;
  setDecorPrefs(c, { styles: [structuredClone(style) as UserStyle, ...prefs.styles].slice(0, MAX_USER_STYLES) });
  c.toast('success', c.t('decor.styles.adopted', { name: style.name }));
}

/** Short description of a style's settings (stitch type and its main value). */
export function styleSummary(t: (k: string, o?: Record<string, unknown>) => string, s: UserStyle): string {
  const st = s.stitch;
  const kind = t(`stitch.${st.type}`);
  switch (st.type) {
    case 'fill':
    case 'contour':
      return `${kind} · ${st.spacing.toFixed(2)} ${t('units.mm')}`;
    case 'satin':
      return `${kind} · ${st.spacing.toFixed(2)} ${t('units.mm')}`;
    case 'run':
      return `${kind} · ${st.length.toFixed(1)} ${t('units.mm')}${st.repeats >= 3 ? ' ×3' : ''}`;
    default:
      return kind;
  }
}
