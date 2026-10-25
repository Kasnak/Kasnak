// "Export my Kasnak library" (LB-09, ui-library K3): the user's own assets — hoops, fabrics, thread
// charts and "my stash", shortcuts, quick strip, templates, report and export settings, needle
// loads, new-object defaults, import options — live in host settings; a backup is one JSON file
// (`.kasbackup`). Restoring merges: lists by id (the backup's version wins for the same id),
// keyed settings by key, the quick strip by command; nothing the user has now is deleted.

import type { Controller } from '../store/controller';
import { errorMessage } from '../lib/format';
import { sanitizeHoopPrefs, HOOP_PREFS_SETTING, type HoopPrefs } from '../lib/userHoops';
import { FABRIC_PREFS_SETTING, sanitizeFabrics } from '../lib/userFabrics';
import { MACHINE_PREFS_SETTING, sanitizeMachines } from '../lib/userMachines';
import { MAX_QUICK, SHELL_SETTINGS, sanitizeOverrides, sanitizeQuickStrip } from '../shell/prefs';
import { IMPORT_PREFS_SETTING, sanitizeImportPrefs } from './importOptions';
import { sanitizeTemplates, TEMPLATES_SETTING } from './templates';
import { libraryStore, loadSettingSafe, saveSettingSafe } from './state';
import { revealAction } from './ops';
// ui-elements (K4): my elements, elements on keys, monogram styles
import { sanitizeKeys, sanitizeStyles, sanitizeUserElements } from '../elements/prefs';
import { ELEMENTS_SETTINGS, elementsStore } from '../elements/state';
// ui-decor (K5): stitch styles and my motifs
import { DECOR_SETTING, decorStore, mergeDecorPrefs, sanitizeDecorPrefs } from '../decor/state';

export const BACKUP_FORMAT = 'kasnak-library';
export const BACKUP_VERSION = 1;
export const BACKUP_EXT = 'kasbackup';
/** Larger files are refused (a backup with many templates stays far below). */
export const MAX_BACKUP_BYTES = 64 * 1024 * 1024;

export interface BackupFile {
  format: typeof BACKUP_FORMAT;
  version: number;
  /** RFC 3339. */
  created: string;
  /** setting key → value, as stored by the app. */
  items: Record<string, unknown>;
}

type Json = Record<string, unknown>;
const isObject = (v: unknown): v is Json => !!v && typeof v === 'object' && !Array.isArray(v);
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** How one kind of asset is counted, merged and applied. */
interface AssetKind {
  key: string;
  /** i18n key of its name in the restore summary. */
  label: string;
  /** Clean a stored / restored value; undefined = unusable. */
  sanitize(v: unknown): unknown;
  /** Number of items in a value. */
  count(v: unknown): number;
  /** Items of `incoming` that are new / differ from `current`. */
  diff(current: unknown, incoming: unknown): { added: number; updated: number };
  merge(current: unknown, incoming: unknown): unknown;
  /** Put the merged value into the running app (store fields); others reload via onLibraryRestored. */
  apply?(c: Controller, value: unknown): void;
}

function idList(key: string, label: string, sanitize: (v: unknown) => unknown, apply?: AssetKind['apply']): AssetKind {
  const items = (v: unknown) => (Array.isArray(v) ? (v.filter((x) => isObject(x) && typeof x.id === 'string') as (Json & { id: string })[]) : []);
  return {
    key,
    label,
    sanitize,
    count: (v) => items(v).length,
    diff: (cur, inc) => {
      const now = new Map(items(cur).map((x) => [x.id, x]));
      let added = 0;
      let updated = 0;
      for (const x of items(inc)) {
        const old = now.get(x.id);
        if (!old) added++;
        else if (!same(old, x)) updated++;
      }
      return { added, updated };
    },
    merge: (cur, inc) => {
      const out = items(cur).slice();
      for (const x of items(inc)) {
        const i = out.findIndex((y) => y.id === x.id);
        if (i >= 0) out[i] = x;
        else out.push(x);
      }
      return out;
    },
    apply,
  };
}

function keyedMap(key: string, label: string): AssetKind {
  const obj = (v: unknown): Json => (isObject(v) ? v : {});
  return {
    key,
    label,
    sanitize: (v) => (isObject(v) ? v : undefined),
    count: (v) => Object.keys(obj(v)).length,
    diff: (cur, inc) => {
      let added = 0;
      let updated = 0;
      const now = obj(cur);
      for (const [k, v] of Object.entries(obj(inc))) {
        if (!(k in now)) added++;
        else if (!same(now[k], v)) updated++;
      }
      return { added, updated };
    },
    merge: (cur, inc) => ({ ...obj(cur), ...obj(inc) }),
  };
}

function wholeValue(key: string, label: string, sanitize: (v: unknown) => unknown, apply?: AssetKind['apply'], merge?: AssetKind['merge']): AssetKind {
  return {
    key,
    label,
    sanitize,
    count: (v) => (v === undefined || v === null ? 0 : 1),
    diff: (cur, inc) => (cur === undefined || cur === null ? { added: 1, updated: 0 } : same(cur, inc) ? { added: 0, updated: 0 } : { added: 0, updated: 1 }),
    merge: merge ?? ((_cur, inc) => inc),
    apply,
  };
}

/** Every asset a backup carries, in the order shown. Keys of ui-production: see docs/ui.md §16 (production) and §17 (library). */
export const BACKUP_ASSETS: AssetKind[] = [
  {
    key: HOOP_PREFS_SETTING,
    label: 'library.backup.hoops',
    sanitize: (v) => (isObject(v) ? sanitizeHoopPrefs(v) : undefined),
    count: (v) => (isObject(v) && Array.isArray(v.mine) ? v.mine.length : 0),
    diff: (cur, inc) => idList('', '', (x) => x).diff((cur as HoopPrefs | undefined)?.mine, (inc as HoopPrefs | undefined)?.mine),
    merge: (cur, inc) => {
      const a = sanitizeHoopPrefs(cur);
      const b = sanitizeHoopPrefs(inc);
      const mine = idList('', '', (x) => x).merge(a.mine, b.mine);
      return sanitizeHoopPrefs({ mine, favourites: [...new Set([...a.favourites, ...b.favourites])], favouritesOnly: a.favouritesOnly });
    },
    apply: (c, v) => c.store.setState({ hoopPrefs: sanitizeHoopPrefs(v) }),
  },
  idList(FABRIC_PREFS_SETTING, 'library.backup.fabrics', (v) => (Array.isArray(v) ? sanitizeFabrics(v) : undefined), (c, v) => c.store.setState({ userFabrics: sanitizeFabrics(v) })),
  // ui-panels (K3): my machines (OU-03)
  idList(MACHINE_PREFS_SETTING, 'library.backup.machines', (v) => (Array.isArray(v) ? sanitizeMachines(v) : undefined), (c, v) => c.store.setState({ userMachines: sanitizeMachines(v) })),
  idList('ui.userCharts', 'library.backup.charts', (v) =>
    Array.isArray(v) ? v.filter((x) => isObject(x) && typeof x.id === 'string' && typeof x.name === 'string' && Array.isArray(x.threads)) : undefined,
  ),
  idList(TEMPLATES_SETTING, 'library.backup.templates', (v) => (Array.isArray(v) ? sanitizeTemplates(v) : undefined), (c, v) => libraryStore(c).setState({ templates: sanitizeTemplates(v) })),
  {
    ...keyedMap(SHELL_SETTINGS.shortcuts, 'library.backup.shortcuts'),
    sanitize: (v) => (isObject(v) ? sanitizeOverrides(v) : undefined),
    apply: (c, v) => c.store.setState({ shortcutOverrides: sanitizeOverrides(v) }),
  },
  {
    key: SHELL_SETTINGS.quickStrip,
    label: 'library.backup.quickStrip',
    sanitize: (v) => (Array.isArray(v) ? sanitizeQuickStrip(v) : undefined),
    count: (v) => (Array.isArray(v) ? v.length : 0),
    diff: (cur, inc) => {
      const now = new Set(Array.isArray(cur) ? cur : []);
      return { added: (Array.isArray(inc) ? inc : []).filter((x) => !now.has(x)).length, updated: 0 };
    },
    merge: (cur, inc) => sanitizeQuickStrip([...(Array.isArray(cur) ? cur : []), ...(Array.isArray(inc) ? inc : [])]).slice(0, MAX_QUICK),
    apply: (c, v) => c.store.setState({ quickStrip: sanitizeQuickStrip(v) }),
  },
  wholeValue(
    'ui.reportSettings',
    'library.backup.report',
    (v) => (isObject(v) ? v : undefined),
    undefined,
    (cur, inc) => {
      const a = isObject(cur) ? cur : {};
      const b = isObject(inc) ? inc : {};
      const out: Json = { ...a };
      for (const [k, v] of Object.entries(b)) {
        if (v === null || v === undefined || v === '') continue; // an empty logo / company never wipes yours
        out[k] = isObject(v) && isObject(a[k]) ? { ...(a[k] as Json), ...v } : v;
      }
      return out;
    },
  ),
  keyedMap('ui.exportSets', 'library.backup.exportSets'),
  keyedMap('ui.needleLoads', 'library.backup.needles'),
  keyedMap('ui.newDefaults', 'library.backup.newDefaults'),
  wholeValue(IMPORT_PREFS_SETTING, 'library.backup.importOptions', (v) => (isObject(v) ? sanitizeImportPrefs(v) : undefined), (c, v) =>
    libraryStore(c).setState({ importPrefs: sanitizeImportPrefs(v) }),
  ),
  // ui-elements (K4): my elements (LB-07), elements on keys (LB-08), monogram styles (LT-20)
  idList(ELEMENTS_SETTINGS.mine, 'elements.backup.mine', (v) => (Array.isArray(v) ? sanitizeUserElements(v) : undefined), (c, v) => elementsStore(c).setState({ mine: sanitizeUserElements(v) })),
  {
    ...keyedMap(ELEMENTS_SETTINGS.keys, 'elements.backup.keys'),
    sanitize: (v) => (isObject(v) ? sanitizeKeys(v) : undefined),
    apply: (c, v) => elementsStore(c).setState({ keys: sanitizeKeys(v) }),
  },
  idList(ELEMENTS_SETTINGS.styles, 'elements.backup.styles', (v) => (Array.isArray(v) ? sanitizeStyles(v) : undefined), (c, v) => elementsStore(c).setState({ styles: sanitizeStyles(v) })),
  // ui-decor (K5): stitch styles (CU-07) and my motifs (D-60), merged by id on restore
  wholeValue(DECOR_SETTING, 'decor.backup', (v) => (isObject(v) ? sanitizeDecorPrefs(v) : undefined), (c, v) => decorStore(c).setState({ prefs: sanitizeDecorPrefs(v) }), mergeDecorPrefs),
];

// ----- export ----------------------------------------------------------------------------------------

/** The backup of everything the user has now (only assets that exist). */
export async function collectBackup(c: Controller): Promise<BackupFile> {
  const items: Record<string, unknown> = {};
  for (const a of BACKUP_ASSETS) {
    const v = await loadSettingSafe<unknown>(c, a.key);
    const clean = v === null ? undefined : a.sanitize(v);
    if (clean !== undefined && a.count(clean) > 0) items[a.key] = clean;
  }
  return { format: BACKUP_FORMAT, version: BACKUP_VERSION, created: new Date().toISOString(), items };
}

function today(): string {
  return new Date().toISOString().slice(0, 10);
}

/** LB-09: save "Kasnak library <date>.kasbackup". */
export async function exportBackup(c: Controller): Promise<boolean> {
  try {
    const backup = await collectBackup(c);
    const n = Object.keys(backup.items).length;
    if (!n) {
      c.toast('info', c.t('library.backup.nothing'));
      return false;
    }
    const saved = await c.root.host.saveFile({
      title: c.t('library.backup.exportTitle'),
      defaultName: `${c.t('library.backup.fileName')} ${today()}.${BACKUP_EXT}`,
      filters: [{ name: c.t('library.backup.fileType'), extensions: [BACKUP_EXT] }],
      data: new TextEncoder().encode(JSON.stringify(backup)),
    });
    if (!saved) return false;
    c.toast('success', c.t('library.backup.exported', { name: saved.name }), revealAction(c, saved.path));
    return true;
  } catch (e) {
    c.toast('error', c.t('errors.save', { message: errorMessage(e) }));
    return false;
  }
}

// ----- restore ---------------------------------------------------------------------------------------

export class BackupError extends Error {
  constructor(readonly code: 'tooBig' | 'notBackup' | 'newer') {
    super(code);
  }
}

/** Parse and validate a backup file (throws BackupError). Unknown keys are ignored. */
export function parseBackup(bytes: Uint8Array): BackupFile {
  if (bytes.length > MAX_BACKUP_BYTES) throw new BackupError('tooBig');
  let v: unknown;
  try {
    v = JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    throw new BackupError('notBackup');
  }
  if (!isObject(v) || v.format !== BACKUP_FORMAT || typeof v.version !== 'number' || !isObject(v.items)) throw new BackupError('notBackup');
  if (v.version > BACKUP_VERSION) throw new BackupError('newer');
  const items: Record<string, unknown> = {};
  for (const a of BACKUP_ASSETS) {
    if (!(a.key in v.items)) continue;
    const clean = a.sanitize(v.items[a.key]);
    if (clean !== undefined) items[a.key] = clean;
  }
  return { format: BACKUP_FORMAT, version: v.version, created: typeof v.created === 'string' ? v.created : '', items };
}

export interface RestorePlanItem {
  key: string;
  label: string;
  /** Items in the backup. */
  total: number;
  added: number;
  updated: number;
}

/** What a restore would change, per asset (only assets in the backup). */
export async function planRestore(c: Controller, backup: BackupFile): Promise<RestorePlanItem[]> {
  const out: RestorePlanItem[] = [];
  for (const a of BACKUP_ASSETS) {
    if (!(a.key in backup.items)) continue;
    const incoming = backup.items[a.key];
    const current = await loadSettingSafe<unknown>(c, a.key);
    const cur = current === null ? undefined : a.sanitize(current);
    out.push({ key: a.key, label: a.label, total: a.count(incoming), ...a.diff(cur, incoming) });
  }
  return out;
}

const restoreListeners = new WeakMap<Controller, Set<(keys: string[]) => void>>();

/** Called after a restore with the setting keys that changed (other modules reload their prefs). */
export function onLibraryRestored(c: Controller, listener: (keys: string[]) => void): () => void {
  let set = restoreListeners.get(c);
  if (!set) {
    set = new Set();
    restoreListeners.set(c, set);
  }
  set.add(listener);
  return () => set.delete(listener);
}

/** Merge the backup into the user's settings and the running app. Returns the keys changed. */
export async function applyRestore(c: Controller, backup: BackupFile): Promise<string[]> {
  const changed: string[] = [];
  for (const a of BACKUP_ASSETS) {
    if (!(a.key in backup.items)) continue;
    const current = await loadSettingSafe<unknown>(c, a.key);
    const cur = current === null ? undefined : a.sanitize(current);
    const merged = a.sanitize(a.merge(cur, backup.items[a.key]));
    if (merged === undefined || same(cur, merged)) continue;
    await saveSettingSafe(c, a.key, merged);
    a.apply?.(c, merged);
    changed.push(a.key);
  }
  if (changed.length) restoreListeners.get(c)?.forEach((l) => l(changed));
  return changed;
}

/** "Restore my Kasnak library…": pick a backup, then show what will be merged. */
export async function pickRestore(c: Controller): Promise<void> {
  let picked;
  try {
    picked = await c.root.host.openFile({ title: c.t('library.backup.restoreTitle'), filters: [{ name: c.t('library.backup.fileType'), extensions: [BACKUP_EXT, 'json'] }] });
  } catch (e) {
    c.toast('error', c.t('errors.open', { message: errorMessage(e) }));
    return;
  }
  if (!picked) return;
  let backup: BackupFile;
  try {
    backup = parseBackup(picked.bytes);
  } catch (e) {
    const code = e instanceof BackupError ? e.code : 'notBackup';
    c.toast('error', c.t(`library.backup.errors.${code}`, { name: picked.name }));
    return;
  }
  const plan = await planRestore(c, backup);
  if (!plan.length) {
    c.toast('info', c.t('library.backup.empty', { name: picked.name }));
    return;
  }
  c.openDialog({ kind: 'library', dialog: { type: 'restore', name: picked.name, backup, plan } });
}
