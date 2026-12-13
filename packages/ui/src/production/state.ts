// ui-production (K3): store slices and stored preferences of the production / threads / output
// features. Per tab (`productionDoc`, in DOC_KEYS): the colourway being viewed. Shared
// (`production`): the user's thread charts, report settings, export sets per machine, what is
// threaded on each machine, defaults for new objects, recent exports and the mock-up chosen for
// the next approval sheet. Every list / object below is kept in a host setting (PROD_SETTINGS) and
// sanitised when loaded (it may come from an older build, a backup or a hand-edited file).

import { FORMATS } from '@kasnak/engine-api';
import type {
  Format,
  LockSettings,
  ReportKind,
  StitchKind,
  StitchKindName,
  Thread,
  ThreadChart,
  Underlay,
} from '@kasnak/engine-api';

/** Host setting keys (LB-09 backs up all but the history). */
export const PROD_SETTINGS = {
  userCharts: 'ui.userCharts',
  report: 'ui.reportSettings',
  exportSets: 'ui.exportSets',
  needleLoads: 'ui.needleLoads',
  newDefaults: 'ui.newDefaults',
  history: 'ui.exportHistory',
  usage: 'ui.threadUsage',
} as const;

/** Per document: which colourway the canvas shows (CO-08); null = the main palette. */
export interface ProductionDocState {
  colorway: number | null;
}

export const INITIAL_PRODUCTION_DOC: ProductionDocState = { colorway: null };

/** A thread chart the user imported or keeps ("my stash"): ids start with `user-` (D-51). */
export interface UserChart extends ThreadChart {
  /** The "my stash" chart (threads the user owns). */
  stash?: boolean;
  /** RFC 3339 time of the import. */
  imported?: string;
}

/** ui-decor (K5): + 'roster' (the name list, worksheet) and 'guides' (guide objects, every kind). */
export type ReportSectionKey = 'picture' | 'colors' | 'sequence' | 'stops' | 'fabric' | 'hoop' | 'needles' | 'thread_usage' | 'notes' | 'roster' | 'guides';

/** Report settings saved per user (OU-06). */
export interface ReportSettings {
  company: string;
  /** Logo as a data: URL (PNG / JPEG), null = none. */
  logo: string | null;
  page: 'a4' | 'letter';
  /** null = follow the length-unit preference. */
  units: 'mm' | 'inch' | null;
  /** Default sections per report kind. */
  sections: Record<ReportKind, Partial<Record<ReportSectionKey, boolean>>>;
}

/** What "Export" also writes for a machine (OU-08), remembered per machine id. */
export interface ExportSet {
  /** Machine formats written (every one ticked in the export dialog). */
  formats: Format[];
  worksheet: boolean;
  png: boolean;
}

export type ExportKind = 'machine' | 'png' | 'report' | 'vector';

/** One finished export (OU-14). */
export interface ExportRecord {
  id: string;
  /** RFC 3339. */
  at: string;
  /** File name written. */
  name: string;
  /** Full path on the desktop; null on the web (downloads). */
  path: string | null;
  kind: ExportKind;
  /** Extension without dot (dst, png, pdf, svg…). */
  format: string;
  /** Design name at the time. */
  design: string;
}

/** Full settings for new objects of one stitch type (CU-08). */
export interface NewDefault {
  stitch: StitchKind;
  underlay: Underlay;
  locks: LockSettings;
}

export type NewDefaults = Partial<Record<StitchKindName, NewDefault>>;

export interface ProductionUiState {
  /** Preferences have been read from the host. */
  loaded: boolean;
  userCharts: UserChart[];
  report: ReportSettings;
  exportSets: Record<string, ExportSet>;
  /** Thread on each needle per machine id (index = needle − 1), CO-14. */
  needleLoads: Record<string, (Thread | null)[]>;
  newDefaults: NewDefaults;
  history: ExportRecord[];
  /** Mock-up chosen in the product preview for the next approval sheet (D-37, OU-05). */
  mockup: { png: Uint8Array; label: string } | null;
  /** Thread usage / shopping list choices (CO-13). */
  usagePrefs: UsagePrefs;
  /** AD-10: the last auto-digitize (image + new region ids) the AI may improve. */
  lastDigitize: { image: Uint8Array; ids: string[]; revision: number } | null;
}

/**
 * Default sections per report kind (the engine's defaults, written out so the dialog can show them).
 * ui-decor (K5): the hooping order sheet (D-58) and the name list / guide sections (kasnak-report
 * `Show::resolve`: roster on the worksheet, guides on every kind).
 */
export const REPORT_SECTIONS: Record<ReportKind, ReportSectionKey[]> = {
  worksheet: ['picture', 'colors', 'sequence', 'stops', 'fabric', 'hoop', 'needles', 'thread_usage', 'notes', 'roster', 'guides'],
  approval: ['picture', 'colors', 'notes', 'guides'],
  placement: ['hoop', 'notes', 'guides'],
  hoopings: ['picture', 'colors', 'hoop', 'notes', 'guides'],
};

export function defaultReportSettings(): ReportSettings {
  const all = (kind: ReportKind) => Object.fromEntries(REPORT_SECTIONS[kind].map((k) => [k, true])) as Partial<Record<ReportSectionKey, boolean>>;
  return {
    company: '',
    logo: null,
    page: 'a4',
    units: null,
    sections: {
      worksheet: all('worksheet'),
      approval: all('approval'),
      placement: all('placement'),
      hoopings: all('hoopings'),
    },
  };
}

/** Cone size, pieces to sew and waste allowance of the thread usage (CO-13). */
export interface UsagePrefs {
  coneMetres: number;
  quantity: number;
  /** 0.1 = 10 % extra. */
  waste: number;
}

export const DEFAULT_USAGE_PREFS: UsagePrefs = { coneMetres: 1000, quantity: 1, waste: 0.1 };

export const INITIAL_PRODUCTION_UI: ProductionUiState = {
  loaded: false,
  userCharts: [],
  report: defaultReportSettings(),
  exportSets: {},
  needleLoads: {},
  newDefaults: {},
  history: [],
  mockup: null,
  usagePrefs: DEFAULT_USAGE_PREFS,
  lastDigitize: null,
};

/** Which production dialog is open (store `dialog: { kind: 'production', view }`). */
export type ProductionView =
  | { id: 'report'; kind?: ReportKind }
  | { id: 'vector'; content?: 'outlines' | 'stitches' | 'applique_pieces' }
  | { id: 'charts'; tab?: 'mine' | 'convert' }
  | { id: 'needles' }
  | { id: 'shopping' }
  | { id: 'history' };

// ----- sanitising stored values ---------------------------------------------------------------

const MAX_CHARTS = 50;
const MAX_CHART_THREADS = 5000;
const MAX_HISTORY = 50;
const HEX = /^#[0-9a-f]{6}$/i;
/** Writable machine formats only (PM: read-only formats such as SEW / U01 are never offered for export). */
const WRITABLE: Format[] = FORMATS.map((f) => f.id);
// ui-decor (K5): + roster, guides. Saved settings from older builds (no 'hoopings' kind, no roster /
// guides) fall back to the defaults for what they lack (sanitizeReportSettings merges per kind).
const SECTION_KEYS: ReportSectionKey[] = ['picture', 'colors', 'sequence', 'stops', 'fabric', 'hoop', 'needles', 'thread_usage', 'notes', 'roster', 'guides'];

const str = (v: unknown, max: number): string | undefined => (typeof v === 'string' ? v.slice(0, max) : undefined);
const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

export function sanitizeThread(v: unknown): Thread | null {
  if (!isObj(v)) return null;
  const color = typeof v.color === 'string' ? v.color.trim().toLowerCase() : '';
  if (!HEX.test(color)) return null;
  const t: Thread = { color, name: (str(v.name, 80) ?? '').trim() || color.toUpperCase() };
  const brand = str(v.brand, 60)?.trim();
  const code = str(v.code, 40)?.trim();
  if (brand) t.brand = brand;
  if (code) t.code = code;
  return t;
}

export function sanitizeChart(v: unknown): UserChart | null {
  if (!isObj(v)) return null;
  const id = str(v.id, 80);
  const name = str(v.name, 80)?.trim();
  if (!id || !id.startsWith('user-') || !name) return null;
  const threads = (Array.isArray(v.threads) ? v.threads : []).slice(0, MAX_CHART_THREADS).map(sanitizeThread).filter((t): t is Thread => !!t);
  const out: UserChart = { id, name, threads };
  if (v.stash === true) out.stash = true;
  const imported = str(v.imported, 40);
  if (imported) out.imported = imported;
  return out;
}

export function sanitizeCharts(v: unknown): UserChart[] {
  const seen = new Set<string>();
  const out: UserChart[] = [];
  for (const c of Array.isArray(v) ? v : []) {
    const s = sanitizeChart(c);
    if (s && !seen.has(s.id) && out.length < MAX_CHARTS) {
      seen.add(s.id);
      out.push(s);
    }
  }
  return out;
}

export function sanitizeReportSettings(v: unknown): ReportSettings {
  const d = defaultReportSettings();
  if (!isObj(v)) return d;
  const logo = typeof v.logo === 'string' && /^data:image\/(png|jpeg);base64,/.test(v.logo) && v.logo.length < 2_800_000 ? v.logo : null;
  const sections = { ...d.sections };
  if (isObj(v.sections)) {
    for (const kind of Object.keys(sections) as ReportKind[]) {
      const src = v.sections[kind];
      if (!isObj(src)) continue;
      const next: Partial<Record<ReportSectionKey, boolean>> = {};
      for (const k of SECTION_KEYS) if (typeof src[k] === 'boolean') next[k] = src[k] as boolean;
      sections[kind] = { ...d.sections[kind], ...next };
    }
  }
  return {
    company: str(v.company, 120) ?? '',
    logo,
    page: v.page === 'letter' ? 'letter' : 'a4',
    units: v.units === 'mm' || v.units === 'inch' ? v.units : null,
    sections,
  };
}

export function sanitizeExportSets(v: unknown): Record<string, ExportSet> {
  const out: Record<string, ExportSet> = {};
  if (!isObj(v)) return out;
  for (const [machine, set] of Object.entries(v).slice(0, 200)) {
    if (!isObj(set)) continue;
    const formats = (Array.isArray(set.formats) ? set.formats : []).filter((f): f is Format => WRITABLE.includes(f as Format));
    out[machine.slice(0, 80)] = { formats: [...new Set(formats)], worksheet: set.worksheet === true, png: set.png === true };
  }
  return out;
}

export function sanitizeNeedleLoads(v: unknown): Record<string, (Thread | null)[]> {
  const out: Record<string, (Thread | null)[]> = {};
  if (!isObj(v)) return out;
  for (const [machine, loads] of Object.entries(v).slice(0, 200)) {
    if (!Array.isArray(loads)) continue;
    out[machine.slice(0, 80)] = loads.slice(0, 64).map((t) => (t === null ? null : sanitizeThread(t)));
  }
  return out;
}

// ui-decor (K5): + motif run / fill (CU-08 defaults for the new kinds)
const STITCH_TYPES: StitchKindName[] = ['run', 'satin', 'fill', 'contour', 'applique', 'stipple', 'cross', 'open_fill', 'motif_run', 'motif_fill', 'ripple'];

export function sanitizeNewDefaults(v: unknown): NewDefaults {
  const out: NewDefaults = {};
  if (!isObj(v)) return out;
  for (const kind of STITCH_TYPES) {
    const d = v[kind];
    if (!isObj(d) || !isObj(d.stitch) || d.stitch.type !== kind || !isObj(d.underlay) || !isObj(d.locks)) continue;
    const mode = d.underlay.mode;
    if (mode !== 'auto' && mode !== 'none' && mode !== 'manual') continue;
    if (typeof d.locks.tie_in !== 'boolean' || typeof d.locks.tie_off !== 'boolean') continue;
    out[kind] = structuredClone({ stitch: d.stitch, underlay: d.underlay, locks: d.locks }) as unknown as NewDefault;
  }
  return out;
}

export function sanitizeHistory(v: unknown): ExportRecord[] {
  const kinds: ExportKind[] = ['machine', 'png', 'report', 'vector'];
  const out: ExportRecord[] = [];
  for (const r of Array.isArray(v) ? v : []) {
    if (!isObj(r)) continue;
    const name = str(r.name, 260);
    const at = str(r.at, 40);
    if (!name || !at || !kinds.includes(r.kind as ExportKind)) continue;
    out.push({
      id: str(r.id, 60) ?? `${at}-${out.length}`,
      at,
      name,
      path: typeof r.path === 'string' ? r.path.slice(0, 1024) : null,
      kind: r.kind as ExportKind,
      format: str(r.format, 10) ?? '',
      design: str(r.design, 120) ?? '',
    });
    if (out.length >= MAX_HISTORY) break;
  }
  return out;
}

export const HISTORY_LIMIT = MAX_HISTORY;

export function sanitizeUsagePrefs(v: unknown): UsagePrefs {
  if (!isObj(v)) return DEFAULT_USAGE_PREFS;
  const num = (x: unknown, lo: number, hi: number, d: number) => (typeof x === 'number' && Number.isFinite(x) ? Math.min(hi, Math.max(lo, x)) : d);
  return {
    coneMetres: Math.round(num(v.coneMetres, 50, 100000, DEFAULT_USAGE_PREFS.coneMetres)),
    quantity: Math.round(num(v.quantity, 1, 1000000, 1)),
    waste: num(v.waste, 0, 1, DEFAULT_USAGE_PREFS.waste),
  };
}
