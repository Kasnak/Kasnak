// The user's own fabric profiles (EF-18, D-44): "Save as my fabric" from the current fabric with
// edited density factor / pull compensation / underlay strength / notes, a "My fabrics" list in
// the UI preferences (host setting `ui.fabrics`), and import / export as `.kasfabric` JSON.
// Choosing one stores a **copy** in the design (`settings.custom_fabric`) and selects it by id.

import type { DesignSettings, FabricProfile, UnderlayStrength } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { cmdLabel } from '../app/labels';

/** A fabric profile plus the built-in fabric it was made from (for stabiliser advice). */
export interface UserFabric extends FabricProfile {
  basedOn?: string;
}

export const FABRIC_PREFS_SETTING = 'ui.fabrics';
export const KASFABRIC_EXT = 'kasfabric';
export const KASFABRIC_FORMAT = 'kasnak-fabric';
export const SPACING_FACTOR_RANGE = [0.7, 1.6] as const;
export const PULL_COMP_RANGE = [0, 0.6] as const;
export const EMPTY_FABRICS: UserFabric[] = [];
const UNDERLAYS: UnderlayStrength[] = ['light', 'standard', 'strong'];
const MAX_FABRICS = 100;

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const clamp = (v: number, [lo, hi]: readonly [number, number]) => Math.min(hi, Math.max(lo, v));

/** A stored / imported fabric made safe; null when unusable. */
export function sanitizeFabric(v: unknown): UserFabric | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  if (typeof o.id !== 'string' || !o.id || typeof o.name !== 'string' || !o.name.trim()) return null;
  if (!finite(o.spacing_factor) || !finite(o.pull_comp_add)) return null;
  const out: UserFabric = {
    id: o.id.slice(0, 80),
    name: o.name.trim().slice(0, 60),
    spacing_factor: Math.round(clamp(o.spacing_factor, SPACING_FACTOR_RANGE) * 100) / 100,
    pull_comp_add: Math.round(clamp(o.pull_comp_add, PULL_COMP_RANGE) * 100) / 100,
    underlay: UNDERLAYS.includes(o.underlay as UnderlayStrength) ? (o.underlay as UnderlayStrength) : 'standard',
    notes: typeof o.notes === 'string' ? o.notes.slice(0, 1000) : '',
  };
  if (typeof o.basedOn === 'string' && o.basedOn) out.basedOn = o.basedOn.slice(0, 80);
  return out;
}

export function sanitizeFabrics(v: unknown): UserFabric[] {
  const seen = new Set<string>();
  const out: UserFabric[] = [];
  for (const f of Array.isArray(v) ? v : []) {
    const s = sanitizeFabric(f);
    if (s && !seen.has(s.id) && out.length < MAX_FABRICS) {
      seen.add(s.id);
      out.push(s);
    }
  }
  return out;
}

export function isUserFabricId(id: string): boolean {
  return id.startsWith('user-');
}

/** A new user fabric from `base` with `edits` (fresh id unless one is given). */
export function makeUserFabric(base: FabricProfile, edits: Partial<Omit<FabricProfile, 'id'>>, id?: string): UserFabric {
  const basedOn = (base as UserFabric).basedOn ?? (isUserFabricId(base.id) ? undefined : base.id);
  const f = sanitizeFabric({ ...base, ...edits, id: id ?? `user-${crypto.randomUUID()}`, basedOn });
  // edits are validated by the form; fall back to the base values if something is off
  return f ?? { ...base, id: id ?? `user-${crypto.randomUUID()}`, basedOn };
}

/** `.kasfabric` file bytes (UTF-8 JSON). */
export function serializeKasfabric(f: FabricProfile): Uint8Array {
  const { id, name, spacing_factor, pull_comp_add, underlay, notes } = f;
  const basedOn = (f as UserFabric).basedOn;
  const doc = { format: KASFABRIC_FORMAT, version: 1, fabric: { id, name, spacing_factor, pull_comp_add, underlay, notes, ...(basedOn ? { basedOn } : {}) } };
  return new TextEncoder().encode(`${JSON.stringify(doc, null, 2)}\n`);
}

/** Read a `.kasfabric` file; throws an Error with an i18n key as message when invalid. */
export function parseKasfabric(bytes: Uint8Array): UserFabric {
  if (bytes.byteLength > 64 * 1024) throw new Error('myFabrics.errorFile');
  let doc: unknown;
  try {
    doc = JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    throw new Error('myFabrics.errorFile');
  }
  const o = (doc && typeof doc === 'object' ? doc : {}) as Record<string, unknown>;
  const raw = o.format === KASFABRIC_FORMAT ? o.fabric : o;
  const f = sanitizeFabric(raw);
  if (!f) throw new Error('myFabrics.errorFile');
  // imported fabrics always live in the user's namespace
  if (!isUserFabricId(f.id)) f.id = `user-${f.id}`;
  return f;
}

/** File name stem for an exported fabric. */
export function fabricFileStem(name: string): string {
  // eslint-disable-next-line no-control-regex
  return name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, '').trim().slice(0, 60) || 'fabric';
}

/** The settings patch that selects a fabric (user fabrics are copied into the design). */
export function fabricSettingsPatch(f: FabricProfile, builtin: boolean): Partial<DesignSettings> {
  if (builtin) return { fabric: f.id };
  const { id, name, spacing_factor, pull_comp_add, underlay, notes } = f;
  return { fabric: id, custom_fabric: { id, name, spacing_factor, pull_comp_add, underlay, notes } };
}

// ----- controller wiring (store field `userFabrics`, host setting `ui.fabrics`) ---------------

const loaded = new WeakSet<Controller>();

export function loadUserFabrics(c: Controller): void {
  if (loaded.has(c)) return;
  loaded.add(c);
  let p: Promise<unknown>;
  try {
    p = c.root.host.loadSetting<unknown>(FABRIC_PREFS_SETTING);
  } catch {
    return;
  }
  void p
    .then((v) => {
      if (Array.isArray(v) && c.store.getState().userFabrics === EMPTY_FABRICS) c.store.setState({ userFabrics: sanitizeFabrics(v) });
    })
    .catch(() => undefined);
}

export function setUserFabrics(c: Controller, list: UserFabric[]): void {
  const next = sanitizeFabrics(list);
  c.store.setState({ userFabrics: next });
  try {
    void c.root.host.saveSetting(FABRIC_PREFS_SETTING, next).catch(() => undefined);
  } catch {
    // storage unavailable: kept for this session only
  }
}

/** Add or replace (same id) a user fabric. */
export function saveUserFabric(c: Controller, f: UserFabric): void {
  const list = c.store.getState().userFabrics;
  const i = list.findIndex((x) => x.id === f.id);
  setUserFabrics(c, i >= 0 ? list.map((x, j) => (j === i ? f : x)) : [...list, f]);
}

export function removeUserFabric(c: Controller, id: string): void {
  setUserFabrics(c, c.store.getState().userFabrics.filter((f) => f.id !== id));
}

/** Use a fabric in the current design (one undo step). */
export function chooseFabric(c: Controller, f: FabricProfile): Promise<boolean> {
  const builtin = c.store.getState().fabrics.some((b) => b.id === f.id);
  return c.setSettings(fabricSettingsPatch(f, builtin), cmdLabel('cmd.fabric'));
}

/** Export a fabric as `.kasfabric` (save dialog / download). */
export async function exportFabric(c: Controller, f: FabricProfile, title?: string): Promise<boolean> {
  const saved = await c.root.host.saveFile({
    title,
    defaultName: `${fabricFileStem(f.name)}.${KASFABRIC_EXT}`,
    filters: [{ name: 'Kasnak fabric', extensions: [KASFABRIC_EXT] }],
    data: serializeKasfabric(f),
  });
  return saved !== null;
}

/** Import `.kasfabric` files into My fabrics; returns the imported fabric (null = cancelled). */
export async function importFabric(c: Controller, title?: string): Promise<UserFabric | null> {
  const picked = await c.root.host.openFile({ title, filters: [{ name: 'Kasnak fabric', extensions: [KASFABRIC_EXT, 'json'] }] });
  if (!picked) return null;
  const f = parseKasfabric(picked.bytes);
  saveUserFabric(c, f);
  return f;
}
