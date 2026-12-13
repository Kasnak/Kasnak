// The user's own machine profiles (OU-03, D-44): "Save as my machine" from the current machine
// with edited brand / model, formats, needles, trimmer, colour change, trim mode, stitch limits,
// trim threshold and hoops; a "My machines" list in the UI preferences (host setting
// `ui.machines`); import / export as `.kasmachine` JSON. Choosing one stores a **copy** in the
// design (`settings.custom_machine`) and selects it by id (`settings.machine`), so the design opens
// with the same machine on any computer. Numbers use the engine's safe ranges
// (kasnak-engine `sanitize_machine`): max stitch 1–50 mm, min stitch 0 – max / 4, trim threshold
// 0.1–1000 mm, max jump 1–1000 mm, needles ≥ 1.

import { FORMATS, type CheckLimits, type DesignSettings, type Hoop, type MachineProfile, type TrimMode } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { cmdLabel } from '../app/labels';
import { unionRects } from './geometry';
import { sanitizeHoop } from './userHoops';

export const MACHINE_PREFS_SETTING = 'ui.machines';
export const KASMACHINE_EXT = 'kasmachine';
export const KASMACHINE_FORMAT = 'kasnak-machine';
export const EMPTY_MACHINES: MachineProfile[] = [];
/** Formats a user machine can save (the writable machine formats). */
export const MACHINE_FORMATS: string[] = FORMATS.map((f) => f.id);
export const MAX_STITCH_RANGE = [1, 50] as const;
export const TRIM_THRESHOLD_RANGE = [0.1, 1000] as const;
export const MAX_JUMP_RANGE = [1, 1000] as const;
export const NEEDLES_RANGE = [1, 24] as const; // MA-01: industrial machines have up to 24
const MAX_MACHINES = 50;

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const r2 = (v: number) => Math.round(v * 100) / 100;

function sanitizeTrimMode(v: unknown): TrimMode {
  const o = (v && typeof v === 'object' ? v : {}) as Record<string, unknown>;
  if (o.type === 'none') return { type: 'none' };
  if (o.type === 'jumps') return { type: 'jumps', count: finite(o.count) ? clamp(Math.round(o.count), 1, 9) : 3 };
  return { type: 'command' };
}

/** wave Z (D-66): the design-check limits a machine can carry (mm; density in mm of thread per mm²). */
export const CHECK_LIMIT_KEYS = [
  'narrowest_satin',
  'widest_satin',
  'smallest_fill',
  'narrowest_fill',
  'smallest_letters',
  'narrowest_gap',
  'longest_uncut_jump',
  'shortest_piece_between_cuts',
  'density',
  'hoop_margin',
] as const satisfies readonly (keyof CheckLimits)[];

/** Check limits made safe (0–1000, two decimals); null when none is set (= built in). */
export function sanitizeCheckLimits(v: unknown): CheckLimits | null {
  const o = (v && typeof v === 'object' ? v : {}) as Record<string, unknown>;
  const out: CheckLimits = {};
  for (const k of CHECK_LIMIT_KEYS) {
    const n = o[k];
    if (finite(n) && n >= 0) out[k] = r2(clamp(n, 0, 1000));
  }
  return Object.keys(out).length ? out : null;
}

/** A stored / imported machine made safe; null when unusable (no id / name, no format, no hoop). */
export function sanitizeMachine(v: unknown): MachineProfile | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  if (typeof o.id !== 'string' || !o.id) return null;
  const brand = typeof o.brand === 'string' ? o.brand.trim().slice(0, 60) : '';
  const model = typeof o.model === 'string' ? o.model.trim().slice(0, 60) : '';
  if (!brand && !model) return null;
  const formats = Array.isArray(o.formats)
    ? [...new Set(o.formats.filter((f): f is string => typeof f === 'string').map((f) => f.toLowerCase()))].filter((f) => MACHINE_FORMATS.includes(f))
    : [];
  if (!formats.length) return null;
  const hoops: Hoop[] = [];
  for (const h of Array.isArray(o.hoops) ? o.hoops : []) {
    const s = sanitizeHoop(h);
    if (s && !hoops.some((x) => x.id === s.id)) hoops.push(s);
  }
  if (!hoops.length) return null;
  const limits = sanitizeCheckLimits(o.check_limits); // wave Z (D-66)
  const maxStitch = r2(finite(o.max_stitch) ? clamp(o.max_stitch, ...MAX_STITCH_RANGE) : 7);
  return {
    id: o.id.slice(0, 80),
    brand,
    model,
    formats,
    needles: finite(o.needles) ? clamp(Math.round(o.needles), ...NEEDLES_RANGE) : 1,
    trimmer: o.trimmer === true,
    color_change: o.color_change === 'needle_change' ? 'needle_change' : 'stop',
    trim_mode: sanitizeTrimMode(o.trim_mode),
    max_stitch: maxStitch,
    min_stitch: r2(finite(o.min_stitch) ? clamp(o.min_stitch, 0, maxStitch / 4) : Math.min(0.3, maxStitch / 4)),
    max_jump: r2(finite(o.max_jump) ? clamp(o.max_jump, ...MAX_JUMP_RANGE) : 12.1),
    trim_threshold: r2(finite(o.trim_threshold) ? clamp(o.trim_threshold, ...TRIM_THRESHOLD_RANGE) : 2),
    hoops: hoops.slice(0, 40),
    notes: typeof o.notes === 'string' ? o.notes.slice(0, 1000) : '',
    ...(limits ? { check_limits: limits } : {}),
  };
}

export function sanitizeMachines(v: unknown): MachineProfile[] {
  const seen = new Set<string>();
  const out: MachineProfile[] = [];
  for (const m of Array.isArray(v) ? v : []) {
    const s = sanitizeMachine(m);
    if (s && !seen.has(s.id) && out.length < MAX_MACHINES) {
      seen.add(s.id);
      out.push(s);
    }
  }
  return out;
}

export function isUserMachineId(id: string): boolean {
  return id.startsWith('user-');
}

/** Problems with the form input (i18n keys), empty when it can be saved. */
export function machineInputErrors(m: Pick<MachineProfile, 'brand' | 'model' | 'formats' | 'hoops'>): string[] {
  const errors: string[] = [];
  if (!m.brand.trim() && !m.model.trim()) errors.push('myMachines.errorName');
  if (!m.formats.length) errors.push('myMachines.errorFormats');
  if (!m.hoops.length) errors.push('myMachines.errorHoops');
  return errors;
}

/** A user machine from `base` with `edits` (fresh `user-` id unless one is given). */
export function makeUserMachine(base: MachineProfile, edits: Partial<Omit<MachineProfile, 'id'>>, id?: string): MachineProfile | null {
  return sanitizeMachine({ ...base, ...edits, id: id ?? `user-${crypto.randomUUID()}` });
}

/** `.kasmachine` file bytes (UTF-8 JSON). */
export function serializeKasmachine(m: MachineProfile): Uint8Array {
  return new TextEncoder().encode(`${JSON.stringify({ format: KASMACHINE_FORMAT, version: 1, machine: m }, null, 2)}\n`);
}

/** Read a `.kasmachine` file (or a bare profile JSON); throws Error('myMachines.errorFile'). */
export function parseKasmachine(bytes: Uint8Array): MachineProfile {
  if (bytes.byteLength > 256 * 1024) throw new Error('myMachines.errorFile');
  let doc: unknown;
  try {
    doc = JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    throw new Error('myMachines.errorFile');
  }
  const o = (doc && typeof doc === 'object' ? doc : {}) as Record<string, unknown>;
  const m = sanitizeMachine(o.format === KASMACHINE_FORMAT ? o.machine : o);
  if (!m) throw new Error('myMachines.errorFile');
  if (!isUserMachineId(m.id)) m.id = `user-${m.id}`;
  return m;
}

/** File name stem for an exported machine. */
export function machineFileStem(m: Pick<MachineProfile, 'brand' | 'model'>): string {
  // eslint-disable-next-line no-control-regex
  return `${m.brand} ${m.model}`.replace(/[<>:"/\\|?*\u0000-\u001f]/g, '').replace(/\s+/g, ' ').trim().slice(0, 60) || 'machine';
}

/**
 * The settings patch that selects a machine: its id, a hoop the design fits in (UX F1), and for
 * user machines a copy in the design.
 */
export function machineSettingsPatch(m: MachineProfile, builtin: boolean, design: { width: number; height: number } | null): Partial<DesignSettings> {
  const patch: Partial<DesignSettings> = { machine: m.id, hoop: fittingHoop(m, design) };
  if (!builtin) patch.custom_machine = structuredClone(m);
  return patch;
}

/** The smallest hoop the design fits in, else the largest; the first without a design (like store `pickHoop`, UX F1). */
function fittingHoop(m: MachineProfile, design: { width: number; height: number } | null): string | null {
  const hoops = m.hoops;
  if (!hoops.length) return null;
  if (!design || design.width <= 0 || design.height <= 0) return hoops[0].id;
  const area = (h: Hoop) => h.width * h.height;
  const fits = hoops.filter((h) => h.width + 1e-6 >= design.width && h.height + 1e-6 >= design.height).sort((a, b) => area(a) - area(b));
  return (fits[0] ?? [...hoops].sort((a, b) => area(b) - area(a))[0]).id;
}

// ----- controller wiring (store field `userMachines`, host setting `ui.machines`) -------------

const loaded = new WeakSet<Controller>();

export function loadUserMachines(c: Controller): void {
  if (loaded.has(c)) return;
  loaded.add(c);
  let p: Promise<unknown>;
  try {
    p = c.root.host.loadSetting<unknown>(MACHINE_PREFS_SETTING);
  } catch {
    return;
  }
  void p
    .then((v) => {
      if (Array.isArray(v) && c.store.getState().userMachines === EMPTY_MACHINES) c.store.setState({ userMachines: sanitizeMachines(v) });
    })
    .catch(() => undefined);
}

export function setUserMachines(c: Controller, list: MachineProfile[]): void {
  const next = sanitizeMachines(list);
  c.store.setState({ userMachines: next });
  try {
    void c.root.host.saveSetting(MACHINE_PREFS_SETTING, next).catch(() => undefined);
  } catch {
    // storage unavailable: kept for this session only
  }
}

/** Add or replace (same id) a user machine. */
export function saveUserMachine(c: Controller, m: MachineProfile): void {
  const list = c.store.getState().userMachines;
  const i = list.findIndex((x) => x.id === m.id);
  setUserMachines(c, i >= 0 ? list.map((x, j) => (j === i ? m : x)) : [...list, m]);
}

export function removeUserMachine(c: Controller, id: string): void {
  setUserMachines(c, c.store.getState().userMachines.filter((m) => m.id !== id));
}

/** Use a machine in the current design (one undo step). */
export function chooseMachine(c: Controller, m: MachineProfile): Promise<boolean> {
  const s = c.store.getState();
  const builtin = s.machines.some((b) => b.id === m.id);
  const r = unionRects(Object.values(s.bounds));
  const size = r ? { width: r.max.x - r.min.x, height: r.max.y - r.min.y } : null;
  return c.setSettings(machineSettingsPatch(m, builtin, size), cmdLabel('cmd.machine'));
}

/** Export a machine as `.kasmachine` (save dialog / download). */
export async function exportMachine(c: Controller, m: MachineProfile, title?: string): Promise<boolean> {
  const saved = await c.root.host.saveFile({
    title,
    defaultName: `${machineFileStem(m)}.${KASMACHINE_EXT}`,
    filters: [{ name: 'Kasnak machine', extensions: [KASMACHINE_EXT] }],
    data: serializeKasmachine(m),
  });
  return saved !== null;
}

/** Import a `.kasmachine` file into My machines (null = cancelled). */
export async function importMachine(c: Controller, title?: string): Promise<MachineProfile | null> {
  const picked = await c.root.host.openFile({ title, filters: [{ name: 'Kasnak machine', extensions: [KASMACHINE_EXT, 'json'] }] });
  if (!picked) return null;
  const m = parseKasmachine(picked.bytes);
  saveUserMachine(c, m);
  return m;
}
