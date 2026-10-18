// Machine-file import options (IO-07, ui-library K3). The first machine file the user opens asks
// once — with a live preview of what each option does to that file — and the choice is remembered
// (host setting `ui.importOptions`). Afterwards files open silently with it; the options come back
// only on request: "Import options" in the tab bar of a tab opened from a machine file, or the
// command palette. The options reach the engine as `openFile(name, bytes, options)`; afterwards
// `lastImportReport` says what they changed (a short summary, warnings of a lenient read never silent).

import { READABLE_MACHINE_EXTENSIONS, type DesignStats, type EngineApi, type ImportReport, type MachineImportOptions, type ThreadChart } from '@kasnak/engine-api';
import type { TFunction } from 'i18next';
import type { Controller } from '../store/controller';
import { isDirty } from '../store/store';
import { errorMessage, extension } from '../lib/format';
import { libraryStore, loadSettingSafe, saveSettingSafe } from './state';

export const IMPORT_PREFS_SETTING = 'ui.importOptions';
export const MIN_STITCH_MAX = 3;

/** Every option with a value (missing = keep the file as it is). */
export type FullImportOptions = { min_stitch: number; merge_same_color: boolean; thread_chart: string | null; lenient: boolean };

export interface ImportPrefs {
  /** The user has answered the question once (never asked again unless they ask). */
  asked: boolean;
  options: FullImportOptions;
}

export const KEEP_AS_IS: FullImportOptions = { min_stitch: 0, merge_same_color: false, thread_chart: null, lenient: false };
export const DEFAULT_IMPORT_PREFS: ImportPrefs = { asked: false, options: KEEP_AS_IS };

export function sanitizeImportOptions(v: unknown): FullImportOptions {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return KEEP_AS_IS;
  const o = v as Record<string, unknown>;
  const min = typeof o.min_stitch === 'number' && Number.isFinite(o.min_stitch) ? Math.min(MIN_STITCH_MAX, Math.max(0, Math.round(o.min_stitch * 100) / 100)) : 0;
  return {
    min_stitch: min,
    merge_same_color: o.merge_same_color === true,
    thread_chart: typeof o.thread_chart === 'string' && o.thread_chart.length > 0 && o.thread_chart.length <= 200 ? o.thread_chart : null,
    lenient: o.lenient === true,
  };
}

export function sanitizeImportPrefs(v: unknown): ImportPrefs {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return DEFAULT_IMPORT_PREFS;
  const o = v as Record<string, unknown>;
  return { asked: o.asked === true, options: sanitizeImportOptions(o.options) };
}

/** Does `o` change anything when reading? */
export function changesFile(o: FullImportOptions): boolean {
  return o.min_stitch > 0 || o.merge_same_color || o.thread_chart !== null || o.lenient;
}

/** What goes to `engine.openFile`: only the options that change something (undefined = none). */
export function engineOptions(o: FullImportOptions, charts?: readonly ThreadChart[]): MachineImportOptions | undefined {
  const out: MachineImportOptions = {};
  if (o.min_stitch > 0) out.min_stitch = o.min_stitch;
  if (o.merge_same_color) out.merge_same_color = true;
  // A chart that is gone (user chart deleted) is ignored rather than failing every open.
  if (o.thread_chart && (!charts || charts.some((c) => c.id === o.thread_chart))) out.thread_chart = o.thread_chart;
  if (o.lenient) out.lenient = true;
  return Object.keys(out).length ? out : undefined;
}

/** Short descriptions of the options in effect ("Drops stitches under 0.3 mm", …); empty = as the file is. */
export function describeOptions(t: TFunction, o: FullImportOptions, charts: readonly ThreadChart[], locale: string): string[] {
  const out: string[] = [];
  if (o.min_stitch > 0) out.push(t('library.import.chipMin', { mm: new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(o.min_stitch) }));
  if (o.merge_same_color) out.push(t('library.import.chipMerge'));
  if (o.thread_chart) {
    const chart = charts.find((c) => c.id === o.thread_chart);
    if (chart) out.push(t('library.import.chipChart', { chart: chart.name }));
  }
  if (o.lenient) out.push(t('library.import.chipLenient'));
  return out;
}

// ----- remembered prefs -----------------------------------------------------------------------------

const loaded = new WeakMap<Controller, Promise<ImportPrefs>>();

/** The remembered options (loaded once per app). */
export function loadImportPrefs(c: Controller): Promise<ImportPrefs> {
  let p = loaded.get(c);
  if (!p) {
    p = loadSettingSafe<unknown>(c, IMPORT_PREFS_SETTING).then((v) => {
      const prefs = v === null ? libraryStore(c).getState().importPrefs : sanitizeImportPrefs(v);
      libraryStore(c).setState({ importPrefs: prefs });
      return prefs;
    });
    loaded.set(c, p);
  }
  return p;
}

export function saveImportPrefs(c: Controller, prefs: ImportPrefs): void {
  const clean = { asked: prefs.asked, options: sanitizeImportOptions(prefs.options) };
  libraryStore(c).setState({ importPrefs: clean });
  loaded.set(c, Promise.resolve(clean));
  void saveSettingSafe(c, IMPORT_PREFS_SETTING, clean);
}

// ----- the open flow ---------------------------------------------------------------------------------

const overrides = new WeakMap<Controller, MachineImportOptions | undefined>();

/**
 * Options for opening machine file `name` (LibraryHooks.importOptions). Asks once (dialog with a
 * live preview of this file), then uses the remembered options. While another dialog is open
 * (e.g. a file arriving from the OS during the welcome) the remembered options are used.
 */
export async function askImportOptions(c: Controller, name: string, bytes: Uint8Array): Promise<MachineImportOptions | undefined | null> {
  if (overrides.has(c)) {
    const o = overrides.get(c);
    overrides.delete(c);
    return o;
  }
  const prefs = await loadImportPrefs(c);
  if (prefs.asked || c.store.getState().dialog) return engineOptions(prefs.options, c.store.getState().charts);
  return new Promise((resolve) => {
    let done = false;
    let unsubscribe = () => {};
    const finish = (v: MachineImportOptions | undefined | null) => {
      if (done) return;
      done = true;
      unsubscribe();
      resolve(v);
    };
    const dialog = { type: 'importOptions' as const, mode: 'ask' as const, file: { name, bytes }, resolve: finish };
    c.openDialog({ kind: 'library', dialog });
    // Closed (Esc, ×, Cancel) or replaced by another dialog without an answer: the open is cancelled.
    unsubscribe = c.store.subscribe((s) => {
      if (!s.dialog || s.dialog.kind !== 'library' || s.dialog.dialog !== dialog) finish(null);
    });
  });
}

/** Open the remembered options for editing (palette, library menu). */
export function editImportOptions(c: Controller): void {
  c.openDialog({ kind: 'library', dialog: { type: 'importOptions', mode: 'edit' } });
}

// ----- tabs opened from machine files ----------------------------------------------------------------

export interface ImportSource {
  name: string;
  bytes: Uint8Array;
  options: MachineImportOptions | undefined;
  /** What the options changed (`engine.lastImportReport`), once known. */
  report: ImportReport | null;
}

const sources = new WeakMap<EngineApi, ImportSource>();

/**
 * LibraryHooks.opened: remember the file behind a tab (so "Import options" can open it again) and
 * tell the user what the options changed. Called right after `openFile`, inside the command queue,
 * so the engine's report is about this file.
 */
export function rememberImport(c: Controller, engine: EngineApi, name: string, bytes: Uint8Array, options: MachineImportOptions | undefined, asTab = true): void {
  const src: ImportSource = { name, bytes, options, report: null };
  if (asTab) {
    sources.set(engine, src);
    libraryStore(c).setState((s) => ({ importsVersion: s.importsVersion + 1 }));
  }
  const ask = engine.lastImportReport;
  if (!ask) return;
  void ask
    .call(engine)
    .then((report) => {
      if (!report) return;
      src.report = report;
      if (asTab) libraryStore(c).setState((s) => ({ importsVersion: s.importsVersion + 1 }));
      showImportReport(c, name, report, options?.thread_chart ?? null);
    })
    .catch(() => undefined);
}

/** Does the report say anything (changes or warnings)? */
export function reportHasNews(r: ImportReport): boolean {
  return r.removed_stitches > 0 || r.merged_blocks > 0 || r.mapped_threads > 0 || r.warnings.length > 0;
}

/** "Removed 312 tiny stitches · merged 2 colour blocks · 1 warning" parts (empty = nothing happened). */
export function reportSummary(t: TFunction, r: ImportReport, chartName: string | null, locale: string): string[] {
  const n = (v: number) => new Intl.NumberFormat(locale).format(v);
  const out: string[] = [];
  if (r.removed_stitches > 0) out.push(t('library.report.removed', { count: r.removed_stitches, n: n(r.removed_stitches) }));
  if (r.merged_blocks > 0) out.push(t('library.report.merged', { count: r.merged_blocks }));
  if (r.mapped_threads > 0)
    out.push(
      chartName
        ? t('library.report.mappedTo', { count: r.mapped_threads, chart: chartName, de: new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(r.max_delta_e) })
        : t('library.report.mapped', { count: r.mapped_threads, de: new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(r.max_delta_e) }),
    );
  if (r.warnings.length) out.push(t('library.report.warnings', { count: r.warnings.length }));
  // the first part starts the sentence
  if (out.length) out[0] = out[0].charAt(0).toLocaleUpperCase(locale) + out[0].slice(1);
  return out;
}

/** A short, dismissable summary after an import with options; warnings open the details. */
export function showImportReport(c: Controller, name: string, report: ImportReport, chartId: string | null): void {
  if (!reportHasNews(report)) return;
  const chart = chartId ? (c.store.getState().charts.find((x) => x.id === chartId)?.name ?? null) : null;
  const parts = reportSummary(c.t, report, chart, c.store.getState().language);
  const warn = report.warnings.length > 0;
  c.toast(warn ? 'warning' : 'info', `${name}: ${parts.join(' · ')}`, {
    label: c.t(warn ? 'library.report.details' : 'library.report.show'),
    run: () => c.openDialog({ kind: 'library', dialog: { type: 'importReport', name, report, chart } }),
  });
}

// ----- formats Kasnak does not read (OU-02) ----------------------------------------------------------

/** Embroidery formats people try to open; the engine explains why it can't (yet). */
const KNOWN_EMBROIDERY_EXTS = ['hus', 'vip', 'vp4', 'xxx', 'pcs', 'pcm', 'pcq', 'pcd', 'shv', 'ksm', '10o', 'dsb', 'dsz', 'emd', 'gnc', 'pec', 'phb', 'phc', 'art', 'csd', 't01', 't09', 'tbf', 'u00', 'u01', 'sew', 'jpx', 'max', 'mit', 'stx', 'zhs', 'zsk', 'fdr', 'bro', 'cnd', 'pmv', 'ofm', 'emt', 'tap', 'edr'];

/** Is this a known embroidery format that this engine doesn't read? */
export function isKnownUnreadable(name: string): boolean {
  const ext = extension(name);
  return KNOWN_EMBROIDERY_EXTS.includes(ext) && !READABLE_MACHINE_EXTENSIONS.includes(ext);
}

/**
 * LibraryHooks.explainUnsupported: read the file in a scratch document so the engine's own
 * explanation ("HUS files are not supported yet: …") is shown as is. Needs `createDocument`.
 */
export function explainUnsupported(c: Controller, name: string, bytes: Uint8Array): boolean {
  if (!isKnownUnreadable(name) || typeof c.root.createDocument !== 'function') return false;
  void (async () => {
    let doc: EngineApi | null = null;
    try {
      doc = await c.root.createDocument!();
      await doc.openFile(name, bytes);
      c.toast('error', c.t('errors.unsupported', { name }));
    } catch (e) {
      c.toast('error', errorMessage(e));
    } finally {
      if (doc) await doc.closeDocument?.().catch(() => undefined);
    }
  })();
  return true;
}

/** The machine file a tab's document was opened from, if any. */
export function importSourceOf(engine: EngineApi): ImportSource | undefined {
  return sources.get(engine);
}

/** "Import options" of the active tab (tab bar chip / tab menu). */
export function editTabImport(c: Controller): void {
  const src = importSourceOf(c.engine);
  if (!src) return editImportOptions(c);
  c.openDialog({ kind: 'library', dialog: { type: 'importOptions', mode: 'reopen', file: { name: src.name, bytes: src.bytes }, engine: c.engine } });
}

/**
 * Open the file of tab `engine` again with `options`. The new tab takes the old one's place; the
 * old tab closes when it has no changes of its own (otherwise both stay, side by side).
 */
export async function reopenImport(c: Controller, engine: EngineApi, options: MachineImportOptions | undefined): Promise<boolean> {
  const src = importSourceOf(engine);
  if (!src) return false;
  const st = c.store.getState();
  const oldId = c.engine === engine ? st.activeTab : null;
  const index = oldId ? st.tabs.findIndex((x) => x.id === oldId) : -1;
  const clean = c.engine === engine && !isDirty(st);
  overrides.set(c, options);
  try {
    await c.openPicked(src.name, src.bytes, null);
  } finally {
    overrides.delete(c);
  }
  const newId = c.store.getState().activeTab;
  if (!oldId || newId === oldId) return true;
  if (clean && c.tabsSupported) {
    await c.closeTab(oldId);
    if (index >= 0) c.moveTab(newId, index);
  }
  return true;
}

// ----- live preview (what the options do to this file) ----------------------------------------------

export interface ImportPreview {
  stats: DesignStats;
  png: Uint8Array | null;
}

/**
 * Reads a file with options in a scratch document (never shown as a tab) so the dialog can show
 * "Stitches 12,480 → 12,105 · Colour changes 9 → 6" and a picture while the user changes options.
 * One read in flight; the newest options win. Needs `createDocument` (else no preview).
 */
export class ImportPreviewer {
  private doc: Promise<EngineApi | null> | null = null;
  private busy = false;
  private next: { options: MachineImportOptions | undefined; done: (p: ImportPreview | null) => void } | null = null;
  private closed = false;

  constructor(
    private readonly c: Controller,
    private readonly file: { name: string; bytes: Uint8Array },
  ) {}

  get supported(): boolean {
    return typeof this.c.root.createDocument === 'function';
  }

  private scratch(): Promise<EngineApi | null> {
    if (!this.doc) this.doc = this.supported ? this.c.root.createDocument!().catch(() => null) : Promise.resolve(null);
    return this.doc;
  }

  /** Preview `options`; resolves null when superseded, failed or unsupported. */
  preview(options: MachineImportOptions | undefined): Promise<ImportPreview | null> {
    return new Promise((resolve) => {
      this.next?.done(null);
      this.next = { options, done: resolve };
      void this.pump();
    });
  }

  private async pump(): Promise<void> {
    if (this.busy || !this.next) return;
    const job = this.next;
    this.next = null;
    this.busy = true;
    let result: ImportPreview | null = null;
    try {
      const doc = await this.scratch();
      if (doc && !this.closed) {
        await doc.newDesign();
        await doc.openFile(this.file.name, this.file.bytes, job.options);
        const [stats, png] = await Promise.all([
          doc.stats(),
          doc.renderPng({ width_px: 220, height_px: 220, background: null, realistic: false, show_jumps: false, padding_px: 6 }).catch(() => null),
        ]);
        result = { stats, png };
      }
    } catch {
      result = null;
    } finally {
      this.busy = false;
    }
    job.done(this.closed ? null : result);
    void this.pump();
  }

  /** Free the scratch document. */
  async dispose(): Promise<void> {
    this.closed = true;
    this.next?.done(null);
    this.next = null;
    const doc = await this.doc;
    this.doc = null;
    if (doc) await doc.closeDocument?.().catch(() => undefined);
  }
}
