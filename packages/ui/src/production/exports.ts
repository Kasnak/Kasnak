// Exports (OU-08 export set, OU-14 export history) and the active colourway in every output.
//
// Export set: the machine file plus, in the same step, the worksheet PDF and a preview PNG —
// remembered per machine (`ui.exportSets`). On the desktop the extra files are written next to the
// machine file without more dialogs (`host.writeFile`); elsewhere each is saved / downloaded.
// Every finished export is added to the recent-exports list (`ui.exportHistory`, newest first),
// whose entries can be shown in the file manager when the host can (`host.revealPath`).

import { FORMATS, type ExportOptions, type Format, type RenderOptions } from '@kasnak/engine-api';
import { errorMessage, safeFileStem } from '../lib/format';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { currentMachine, documentName, suggestedStem } from '../store/store';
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
  format: Format;
  /** File name stem (no extension). */
  stem: string;
  colorway: number | null;
  /** Also write the worksheet PDF / a preview PNG (OU-08). */
  worksheet?: boolean;
  png?: boolean;
}

/**
 * Export the machine file (and the rest of the set) in one step. Returns true when the machine
 * file was written. Extra files that fail are reported without undoing the machine file.
 */
export async function runExport(c: Controller, req: ExportRequest): Promise<boolean> {
  const s = c.store.getState();
  const max = c.engine.features.maxStitches;
  if (max != null && (s.stats?.stitch_count ?? 0) > max) {
    c.toast('error', c.t('limits.stitches', { max }));
    return false;
  }
  const engine = c.engine;
  const stem = safeFileStem(req.stem, 'design');
  const fileName = `${stem}.${req.format}`;
  const options = machineExportOptions(s, req.colorway);
  try {
    const data = await withBusy(c, c.t('busy.exporting'), () => c.run(() => (options ? engine.exportMachine(req.format, options) : engine.exportMachine(req.format))));
    const info = FORMATS.find((f) => f.id === req.format);
    const saved = await c.root.host.saveFile({
      title: c.t('export.title'),
      defaultName: fileName,
      filters: [{ name: info?.name ?? req.format.toUpperCase(), extensions: [req.format] }],
      data,
    });
    if (!saved) return false;
    recordExport(c, { name: saved.name, path: saved.path, kind: 'machine', format: req.format });
    const extras: string[] = [];
    if (req.worksheet || req.png) {
      const savedStem = saved.name.replace(/\.[^.]+$/, '') || stem;
      if (req.worksheet && reportAvailable(c)) {
        const ok = await writeExtra(c, saved.path, `${savedStem}-worksheet.pdf`, 'pdf', 'report', () =>
          c.run(() => engine.report!(buildReportRequest(c, { kind: 'worksheet', colorway: req.colorway }))),
        );
        if (ok) extras.push(ok);
      }
      if (req.png) {
        const ok = await writeExtra(c, saved.path, `${savedStem}.png`, 'png', 'png', () =>
          c.run(() => engine.renderPng({ width_px: 1600, height_px: 1600, background: null, realistic: engine.features.realisticRender, show_jumps: false, padding_px: 48, ...(req.colorway === null ? {} : { colorway: req.colorway }) })),
        );
        if (ok) extras.push(ok);
      }
    }
    if (extras.length) {
      const reveal = saved.path && canReveal(c) ? { label: c.t('prod.history.reveal'), run: () => void revealExport(c, saved.path ?? null) } : undefined;
      c.toast('success', c.t('prod.exportSet.done', { name: saved.name, count: extras.length }), reveal);
    } else savedToast(c, saved.name, saved.path);
    return true;
  } catch (e) {
    c.toast('error', c.t('errors.export', { message: errorMessage(e) }));
    return false;
  }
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
  return runExport(c, { format: set.formats.find((f) => formats.includes(f)) ?? formats[0], stem, colorway: activeColorwayIndex(s), worksheet: set.worksheet, png: set.png });
}

export { savedToast };
