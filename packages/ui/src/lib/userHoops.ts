// The user's own hoops (HO-03, D-44): "Add hoop" (name, size, rectangle / oval), a "My hoops"
// list and favourites, kept in the UI preferences (host setting `ui.hoops`), outside designs.
// Choosing a user hoop stores a **copy** in the design (`settings.custom_hoop`) and selects it
// by id (`settings.hoop`), so the design opens with the same hoop on any computer.

import type { DesignSettings, Hoop, MachineProfile } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { cmdLabel } from '../app/labels';

export type HoopShape = 'rect' | 'oval';

export interface HoopPrefs {
  /** "My hoops" (ids start with `user-`). */
  mine: Hoop[];
  /** Favourite hoop ids (machine hoops and my hoops). */
  favourites: string[];
  /** The hoop picker lists favourites only. */
  favouritesOnly: boolean;
}

export const HOOP_PREFS_SETTING = 'ui.hoops';
export const DEFAULT_HOOP_PREFS: HoopPrefs = { mine: [], favourites: [], favouritesOnly: false };
/** Sewing-field limits for a user hoop (mm). */
export const HOOP_MIN_MM = 20;
export const HOOP_MAX_MM = 1500;
const MAX_HOOPS = 100;

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** A stored hoop made safe; null when unusable. */
export function sanitizeHoop(v: unknown): Hoop | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  if (typeof o.id !== 'string' || !o.id || typeof o.name !== 'string') return null;
  if (!finite(o.width) || !finite(o.height)) return null;
  if (o.width < HOOP_MIN_MM || o.height < HOOP_MIN_MM || o.width > HOOP_MAX_MM || o.height > HOOP_MAX_MM) return null;
  return { id: o.id.slice(0, 80), name: o.name.trim().slice(0, 60) || o.id, width: o.width, height: o.height, shape: o.shape === 'oval' ? 'oval' : 'rect' };
}

export function sanitizeHoopPrefs(v: unknown): HoopPrefs {
  const o = (v && typeof v === 'object' ? v : {}) as Record<string, unknown>;
  const seen = new Set<string>();
  const mine: Hoop[] = [];
  for (const h of Array.isArray(o.mine) ? o.mine : []) {
    const s = sanitizeHoop(h);
    if (s && !seen.has(s.id) && mine.length < MAX_HOOPS) {
      seen.add(s.id);
      mine.push(s);
    }
  }
  const favourites = Array.isArray(o.favourites) ? [...new Set(o.favourites.filter((x): x is string => typeof x === 'string'))].slice(0, 200) : [];
  return { mine, favourites, favouritesOnly: o.favouritesOnly === true };
}

/** Problems with "Add hoop" input (i18n keys), empty when it can be added. */
export function hoopInputErrors(name: string, width: number, height: number): string[] {
  const errors: string[] = [];
  if (!name.trim()) errors.push('hoops.errorName');
  if (!(width >= HOOP_MIN_MM && width <= HOOP_MAX_MM && height >= HOOP_MIN_MM && height <= HOOP_MAX_MM)) errors.push('hoops.errorSize');
  return errors;
}

export function newUserHoop(name: string, width: number, height: number, shape: HoopShape, id?: string): Hoop {
  return {
    id: id ?? `user-${crypto.randomUUID()}`,
    name: name.trim().slice(0, 60),
    width: Math.round(width * 100) / 100,
    height: Math.round(height * 100) / 100,
    shape,
  };
}

export type HoopSource = 'machine' | 'mine' | 'design';

export interface HoopChoice {
  hoop: Hoop;
  source: HoopSource;
  favourite: boolean;
}

/**
 * Hoops for a picker: the machine's hoops, then my hoops, then the design's own custom hoop when
 * it is not in my list (opened on another computer). With `favouritesOnly` only favourites —
 * plus the hoop in use, so the current choice never disappears.
 */
export function hoopChoices(machine: MachineProfile | undefined, settings: Pick<DesignSettings, 'hoop' | 'custom_hoop'> | undefined, prefs: HoopPrefs, favouritesOnly = prefs.favouritesOnly): HoopChoice[] {
  const fav = new Set(prefs.favourites);
  const out: HoopChoice[] = [];
  for (const h of machine?.hoops ?? []) out.push({ hoop: h, source: 'machine', favourite: fav.has(h.id) });
  for (const h of prefs.mine) if (!out.some((c) => c.hoop.id === h.id)) out.push({ hoop: h, source: 'mine', favourite: fav.has(h.id) });
  const custom = settings?.custom_hoop;
  if (custom && !out.some((c) => c.hoop.id === custom.id)) out.push({ hoop: custom, source: 'design', favourite: fav.has(custom.id) });
  if (!favouritesOnly) return out;
  const current = settings?.hoop ?? null;
  return out.filter((c) => c.favourite || c.hoop.id === current);
}

/** The settings patch that selects `hoop` (a copy goes into the design for user hoops). */
export function hoopSettingsPatch(choice: HoopChoice): Partial<DesignSettings> {
  if (choice.source === 'machine') return { hoop: choice.hoop.id };
  return { hoop: choice.hoop.id, custom_hoop: { ...choice.hoop } };
}

// ----- controller wiring (store field `hoopPrefs`, host setting `ui.hoops`) -------------------

const loaded = new WeakSet<Controller>();

/** Read the saved hoops once per controller. */
export function loadHoopPrefs(c: Controller): void {
  if (loaded.has(c)) return;
  loaded.add(c);
  let p: Promise<unknown>;
  try {
    p = c.root.host.loadSetting<unknown>(HOOP_PREFS_SETTING);
  } catch {
    return;
  }
  void p
    .then((v) => {
      if (v !== null && v !== undefined && c.store.getState().hoopPrefs === DEFAULT_HOOP_PREFS) c.store.setState({ hoopPrefs: sanitizeHoopPrefs(v) });
    })
    .catch(() => undefined);
}

export function setHoopPrefs(c: Controller, patch: Partial<HoopPrefs>): HoopPrefs {
  const next = sanitizeHoopPrefs({ ...c.store.getState().hoopPrefs, ...patch });
  c.store.setState({ hoopPrefs: next });
  try {
    void c.root.host.saveSetting(HOOP_PREFS_SETTING, next).catch(() => undefined);
  } catch {
    // storage unavailable (private mode): the list lives for this session only
  }
  return next;
}

export function addUserHoop(c: Controller, hoop: Hoop): void {
  const prefs = c.store.getState().hoopPrefs;
  setHoopPrefs(c, { mine: [...prefs.mine.filter((h) => h.id !== hoop.id), hoop] });
}

export function removeUserHoop(c: Controller, id: string): void {
  const prefs = c.store.getState().hoopPrefs;
  setHoopPrefs(c, { mine: prefs.mine.filter((h) => h.id !== id), favourites: prefs.favourites.filter((f) => f !== id) });
}

export function toggleFavouriteHoop(c: Controller, id: string): void {
  const prefs = c.store.getState().hoopPrefs;
  const has = prefs.favourites.includes(id);
  setHoopPrefs(c, { favourites: has ? prefs.favourites.filter((f) => f !== id) : [...prefs.favourites, id] });
}

/** Use a hoop in the current design (one undo step). */
export function chooseHoop(c: Controller, choice: HoopChoice): Promise<boolean> {
  return c.setSettings(hoopSettingsPatch(choice), cmdLabel('cmd.hoop'));
}
