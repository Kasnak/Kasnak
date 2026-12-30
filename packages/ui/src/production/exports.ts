// Exports (OU-08 export set, OU-14 export history) and the active colourway in every output.
//
// Export set: the machine file in every ticked format (several: one folder for all on the
// desktop) plus, in the same step, the worksheet PDF and a preview PNG — remembered per machine
// (`ui.exportSets`). On the desktop the extra files are written next to the
// machine file without more dialogs (`host.writeFile`); elsewhere each is saved / downloaded.
// Every finished export is added to the recent-exports list (`ui.exportHistory`, newest first),
// whose entries can be shown in the file manager when the host can (`host.revealPath`).

import { FORMATS, type DesignStats, type ExportOptions, type Format, type RenderOptions } from '@kasnak/engine-api';
import { errorMessage, safeFileStem } from '../lib/format';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { currentMachine, documentName, suggestedStem } from '../store/store';
import { createZip } from '../lettering/zip';
import { joinPath, shortFolder } from '../library/model';
import { activeColorwayIndex } from './colorways';
import { buildReportRequest, reportAvailable } from './reports';
import { HISTORY_LIMIT, PROD_SETTINGS, type ExportKind, type ExportRecord, type ExportSet } from './state';

// ----- busy state --------------------------------------------------------------------------------------

export async function withBusy<T>(c: Controller, label: string, fn: () => Promise<T>): Promise<T> {
  c.store.setState({ busy: label });
  try {
    return await fn();
  } finally {
    c.store.setState({ busy: null });
  }
}

// ----- history (OU-14) -----------------------------------------------------------------------------------

export function recordExport(c: Controller, rec: { name: string; path?: string | null; kind: ExportKind; format: string }): ExportRecord {
  const s = c.store.getState();
  const entry: ExportRecord = {
    id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`,
    at: new Date().toISOString(),
    name: rec.name,
    path: rec.path ?? null,
    kind: rec.kind,
    format: rec.format.toLowerCase(),
    design: documentName(s, c.t('app.untitled')),
  };
  const history = [entry, ...s.production.history].slice(0, HISTORY_LIMIT);
  c.store.setState({ production: { ...s.production, history } });
  void c.root.host.saveSetting(PROD_SETTINGS.history, history).catch(() => undefined);
  return entry;
}

export function clearHistory(c: Controller): void {
  const s = c.store.getState();
  c.store.setState({ production: { ...s.production, history: [] } });
  void c.root.host.saveSetting(PROD_SETTINGS.history, []).catch(() => undefined);
}

export function canReveal(c: Controller): boolean {
  return typeof c.root.host.revealPath === 'function';
}

export async function revealExport(c: Controller, path: string | null): Promise<void> {
  if (!path || !c.root.host.revealPath) return;
  try {
    await c.root.host.revealPath(path);
  } catch (e) {
    c.toast('error', c.t('prod.history.revealFailed', { message: errorMessage(e) }));
  }
}

/** Toast after a save; desktop: "Show in folder". */
function savedToast(c: Controller, name: string, path: string | null | undefined): void {
  const reveal = path && canReveal(c) ? { label: c.t('prod.history.reveal'), run: () => void revealExport(c, path) } : undefined;
  c.toast('success', c.t('export.done', { name }), reveal);
}

// ----- controller hooks: colourway in every output -----------------------------------------------------

/** Options for `exportMachine` (null = none, so older adapters get exactly the old call). */
export function machineExportOptions(s: Pick<AppState, 'design' | 'productionDoc'>, colorway?: number | null): ExportOptions | null {
  const cw = colorway === undefined ? activeColorwayIndex(s) : colorway;
  return cw === null ? null : { colorway: cw };
}

/** Render options with the active colourway (unless the caller chose one). */
export function renderOptionsWithColorway(s: Pick<AppState, 'design' | 'productionDoc'>, options: Partial<RenderOptions>): Partial<RenderOptions> {
  if (options.colorway !== undefined) return options;
  const cw = activeColorwayIndex(s);
  return cw === null ? options : { ...options, colorway: cw };
}

// ----- export set (OU-08) -----------------------------------------------------------------------------------

export function exportSetFor(s: Pick<AppState, 'production' | 'design' | 'machines'>, machineId: string, fallback: Format): ExportSet {
  const set = s.production.exportSets[machineId];
  return set && set.formats.length ? set : { formats: [fallback], worksheet: false, png: false };
}

export function saveExportSet(c: Controller, machineId: string, set: ExportSet): void {
  const s = c.store.getState();
  const exportSets = { ...s.production.exportSets, [machineId]: set };
  c.store.setState({ production: { ...s.production, exportSets } });
  void c.root.host.saveSetting(PROD_SETTINGS.exportSets, exportSets).catch(() => undefined);
}

/** `C:\a\b\name.dst` → `C:\a\b\` + `file` (same separator). */
export function siblingPath(path: string, file: string): string {
  const i = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return i >= 0 ? `${path.slice(0, i + 1)}${file}` : file;
}

export interface ExportRequest {
  /** Machine formats: one file each, all with the same stem (the export set remembers them all). */
  formats: Format[];
  /** File name stem (no extension). */
  stem: string;
  colorway: number | null;
  /** Also write the worksheet PDF / a preview PNG (OU-08), once. */
  worksheet?: boolean;
  png?: boolean;
  /** Hand the files to another app instead of saving them (`host.shareFiles`). */
  share?: boolean;
}

/** What an export wrote, and what it could not write with the reason (the dialog lists those). */
export interface ExportResult {
  written: { name: string; path: string | null }[];
  failed: { name: string; reason: string }[];
}

/** The writers' own limits (kasnak-formats): PES colour slots, VP3 colour count, the DST header's counters. */
const FORMAT_LIMITS: Partial<Record<Format, { blocks?: number; changes?: number; stitches?: number }>> = {
  pes: { blocks: 255 },
  vp3: { blocks: 65_535 },
  dst: { changes: 999, stitches: 9_999_999 },
};

/** Why `format` cannot hold the design (a warning on its row, the export stays possible), or null. */
export function formatLimitWarning(c: Pick<Controller, 't'>, format: Format, stats: DesignStats | null): string | null {
  const l = FORMAT_LIMITS[format];
  if (!l || !stats) return null;
  const ext = format.toUpperCase();
  if (l.blocks != null && stats.thread_count > l.blocks) return c.t('export.limitColors', { ext, max: l.blocks, n: stats.thread_count });
  if (l.changes != null && stats.color_changes > l.changes) return c.t('export.limitChanges', { ext, max: l.changes, n: stats.color_changes });
  if (l.stitches != null && stats.stitch_count > l.stitches) return c.t('export.limitStitches', { ext, max: l.stitches });
  return null;
}

const filtersFor = (ext: string) => [{ name: FORMATS.find((f) => f.id === ext)?.name ?? ext.toUpperCase(), extensions: [ext] }];

const worksheetPdf = (c: Controller, colorway: number | null) => c.run(() => c.engine.report!(buildReportRequest(c, { kind: 'worksheet', colorway })));

const previewPng = (c: Controller, colorway: number | null) =>
  c.run(() => c.engine.renderPng({ width_px: 1600, height_px: 1600, background: null, realistic: c.engine.features.realisticRender, show_jumps: false, padding_px: 48, ...(colorway === null ? {} : { colorway }) }));

/**
 * Export the machine file(s) (and the rest of the set) in one step. One format: the save dialog
 * as always, extras next to the file. Several: see `exportMany`. Null = cancelled or refused.
 * Extra files that fail are reported without undoing the machine file.
 */
export async function runExport(c: Controller, req: ExportRequest): Promise<ExportResult | null> {
  const s = c.store.getState();
  const max = c.engine.features.maxStitches;
  if (max != null && (s.stats?.stitch_count ?? 0) > max) {
    c.toast('error', c.t('limits.stitches', { max }));
    return null;
  }
  const engine = c.engine;
  const stem = safeFileStem(req.stem, 'design');
  const options = machineExportOptions(s, req.colorway);
  const machineFile = (format: Format) => withBusy(c, c.t('busy.exporting'), () => c.run(() => (options ? engine.exportMachine(format, options) : engine.exportMachine(format))));
  if (req.share) return shareExport(c, req, stem, machineFile);
  if (req.formats.length > 1) return exportMany(c, req, stem, machineFile);
  const format = req.formats[0];
  const fileName = `${stem}.${format}`;
  try {
    const data = await machineFile(format);
    const saved = await c.root.host.saveFile({ title: c.t('export.title'), defaultName: fileName, filters: filtersFor(format), data });
    if (!saved) return null;
    recordExport(c, { name: saved.name, path: saved.path, kind: 'machine', format });
    const extras: string[] = [];
    if (req.worksheet || req.png) {
      const savedStem = saved.name.replace(/\.[^.]+$/, '') || stem;
      if (req.worksheet && reportAvailable(c)) {
        const ok = await writeExtra(c, saved.path, `${savedStem}-worksheet.pdf`, 'pdf', 'report', () => worksheetPdf(c, req.colorway));
        if (ok) extras.push(ok);
      }
      if (req.png) {
        const ok = await writeExtra(c, saved.path, `${savedStem}.png`, 'png', 'png', () => previewPng(c, req.colorway));
        if (ok) extras.push(ok);
      }
    }
    if (extras.length) {
      const reveal = saved.path && canReveal(c) ? { label: c.t('prod.history.reveal'), run: () => void revealExport(c, saved.path ?? null) } : undefined;
      c.toast('success', c.t('prod.exportSet.done', { name: saved.name, count: extras.length }), reveal);
    } else savedToast(c, saved.name, saved.path);
    return { written: [{ name: saved.name, path: saved.path ?? null }], failed: [] };
  } catch (e) {
    c.toast('error', c.t('errors.export', { message: errorMessage(e) }));
    return { written: [], failed: [{ name: fileName, reason: errorMessage(e) }] };
  }
}

/** Phones: the same files, offered to other apps in one go. */
async function shareExport(c: Controller, req: ExportRequest, stem: string, machineFile: (f: Format) => Promise<Uint8Array>): Promise<ExportResult> {
  const files: { name: string; data: Uint8Array }[] = [];
  try {
    for (const f of req.formats) files.push({ name: `${stem}.${f}`, data: await machineFile(f) });
    if (req.worksheet && reportAvailable(c)) files.push({ name: `${stem}-worksheet.pdf`, data: await worksheetPdf(c, req.colorway) });
    if (req.png) files.push({ name: `${stem}.png`, data: await previewPng(c, req.colorway) });
    await c.root.host.shareFiles!(files);
    return { written: files.map((f) => ({ name: f.name, path: null })), failed: [] };
  } catch (e) {
    c.toast('error', c.t('library.share.failed', { message: errorMessage(e) }));
    return { written: [], failed: [{ name: stem, reason: errorMessage(e) }] };
  }
}

/**
 * Several formats in one step. Desktop: one folder for all, files there are never replaced
 * (`rose (2).pes`). Elsewhere each file is saved / downloaded on its own; the toast then offers
 * all of them as one ZIP in case the browser blocked some downloads. A format that fails does
 * not stop the others.
 */
async function exportMany(c: Controller, req: ExportRequest, stem: string, machineFile: (f: Format) => Promise<Uint8Array>): Promise<ExportResult | null> {
  const host = c.root.host;
  const folder = host.pickFolder && host.writeNewFile ? await host.pickFolder({ title: c.t('export.folderTitle', { n: req.formats.length }) }) : undefined;
  if (folder === null) return null;
  const res: ExportResult = { written: [], failed: [] };
  const files: { name: string; bytes: Uint8Array }[] = [];
  /** Write one file; false = the user cancelled its save dialog (stop). */
  const put = async (name: string, kind: ExportKind, ext: string, make: () => Promise<Uint8Array>): Promise<boolean> => {
    try {
      const data = await make();
      let out: { name: string; path: string | null };
      if (folder) {
        const path = await host.writeNewFile!(joinPath(folder, name), data);
        out = { name: shortFolder(path), path };
      } else {
        const saved = await host.saveFile({ title: c.t('export.title'), defaultName: name, filters: filtersFor(ext), data });
        if (!saved) return false;
        out = { name: saved.name, path: saved.path ?? null };
      }
      recordExport(c, { ...out, kind, format: ext });
      res.written.push(out);
      files.push({ name: out.name, bytes: data });
    } catch (e) {
      res.failed.push({ name, reason: errorMessage(e) });
    }
    return true;
  };
  let go = true;
  for (const f of req.formats) if (go) go = await put(`${stem}.${f}`, 'machine', f, () => machineFile(f));
  if (go && req.worksheet && reportAvailable(c)) go = await put(`${stem}-worksheet.pdf`, 'report', 'pdf', () => worksheetPdf(c, req.colorway));
  if (go && req.png) await put(`${stem}.png`, 'png', 'png', () => previewPng(c, req.colorway));
  if (!res.written.length && !res.failed.length) return null;
  const first = res.written[0]?.path;
  const action =
    !folder && files.length > 1
      ? {
          label: c.t('export.zip'),
          run: () =>
            void host
              .saveFile({ title: c.t('export.title'), defaultName: `${stem}.zip`, filters: [{ name: 'ZIP', extensions: ['zip'] }], data: createZip(files) })
              .catch((e) => c.toast('error', c.t('errors.export', { message: errorMessage(e) }))),
        }
      : first && canReveal(c)
        ? { label: c.t('prod.history.reveal'), run: () => void revealExport(c, first) }
        : undefined;
  const ms = action ? 12_000 : undefined;
  if (res.failed.length) {
    const failed = res.failed.map((f) => `${f.name}: ${f.reason}`).join('; ');
    c.toast(res.written.length ? 'warning' : 'error', c.t('export.partial', { done: res.written.length, total: res.written.length + res.failed.length, failed }), action, ms);
  } else c.toast('success', c.t('export.doneMany', { n: res.written.length }), action, ms);
  return res;
}

/** Write one extra file of a set: next to `basePath` when the host can, else through a save dialog / download. */
async function writeExtra(c: Controller, basePath: string | undefined, name: string, ext: string, kind: ExportKind, make: () => Promise<Uint8Array>): Promise<string | null> {
  try {
    const data = await make();
    const host = c.root.host;
    if (basePath && host.writeFile) {
      const path = siblingPath(basePath, name);
      await host.writeFile(path, data);
      recordExport(c, { name, path, kind, format: ext });
      return name;
    }
    const saved = await host.saveFile({ title: c.t('export.title'), defaultName: name, filters: [{ name: ext.toUpperCase(), extensions: [ext] }], data });
    if (!saved) return null;
    recordExport(c, { name: saved.name, path: saved.path, kind, format: ext });
    return saved.name;
  } catch (e) {
    c.toast('error', c.t('prod.exportSet.extraFailed', { name, message: errorMessage(e) }));
    return null;
  }
}

/** "Export set" from the palette / menu: the remembered set of the machine, no dialog. */
export async function exportRememberedSet(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const machine = currentMachine(s);
  const formats = c.machineFormats();
  if (!s.design || !s.design.objects.length) return false;
  const set = exportSetFor(s, machine?.id ?? '', formats[0]);
  const stem = suggestedStem(s, c.t('app.untitled'));
  const picked = set.formats.filter((f) => formats.includes(f));
  const res = await runExport(c, { formats: picked.length ? picked : [formats[0]], stem, colorway: activeColorwayIndex(s), worksheet: set.worksheet, png: set.png });
  return !!res?.written.length;
}

export { savedToast };
