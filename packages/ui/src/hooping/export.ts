// ui-hooping (K5): one machine file per hooping, in sewing order (D-58, `engine.exportHoopings`),
// in each format ticked in the export dialog (a format that fails does not stop the others).
//
// Where the files go:
//   - a folder: desktop hosts with `pickFolder` + `writeFile` ask once for the folder and write all
//     (files already there are kept: `rose-1 (2).pes` when the host has `writeNewFile`);
//     with only `writeFile` the first file goes through the save dialog and the others next to it;
//     the web downloads each file (`saveFile`);
//   - a USB stick (MC-05): the remembered stick / folder of the machine, all files written there.
// Every file lands in the recent exports (OU-14). Export is refused while an area is not covered.

import type { Format, Hooping } from '@kasnak/engine-api';
import { FORMATS } from '@kasnak/engine-api';
import { errorMessage, safeFileStem } from '../lib/format';
import type { Controller } from '../store/controller';
import { canReveal, machineExportOptions, recordExport, revealExport, siblingPath, withBusy, type ExportResult } from '../production/exports';
import { joinPath, shortFolder } from '../library/model';
import type { UsbTarget } from '../library/usb';
import { designHoopings, enterHoopingMode } from './commands';
import { currentPlan, uncoveredCount } from './plan';

export function hoopingExportAvailable(c: Controller): boolean {
  return typeof c.engine.exportHoopings === 'function';
}

/** File names: `<stem>-1.<ext>`, or `<stem>-1-<name>.<ext>` for a named hooping. */
export function hoopingFileNames(stem: string, hoopings: Pick<Hooping, 'name'>[], format: Format): string[] {
  const base = safeFileStem(stem, 'design');
  return hoopings.map((h, i) => {
    const name = safeFileStem(h.name ?? '', '');
    return `${base}-${i + 1}${name ? `-${name}` : ''}.${format}`;
  });
}

export type HoopingExportTarget = { kind: 'files' } | { kind: 'usb'; target: UsbTarget };

export interface HoopingExportRequest {
  /** One file per hooping in each of these formats. */
  formats: Format[];
  stem: string;
  colorway: number | null;
  target: HoopingExportTarget;
}

/** Why the export cannot run now (i18n key), or null. */
export function hoopingExportBlocker(c: Controller): string | null {
  if (!hoopingExportAvailable(c)) return 'hooping.export.unavailable';
  if (!designHoopings(c.store.getState()).length) return 'hooping.export.none';
  if (uncoveredCount(currentPlan(c)) > 0) return 'hooping.export.uncovered';
  return null;
}

/** Export every hooping in every format. Null = refused or cancelled; failures are listed, not thrown. */
export async function runHoopingExport(c: Controller, req: HoopingExportRequest): Promise<ExportResult | null> {
  const blocker = hoopingExportBlocker(c);
  if (blocker) {
    c.toast('error', c.t(blocker), blocker === 'hooping.export.uncovered' ? { label: c.t('hooping.export.show'), run: () => enterHoopingMode(c) } : undefined);
    return null;
  }
  const engine = c.engine;
  const host = c.root.host;
  const hoopings = designHoopings(c.store.getState());
  const options = machineExportOptions(c.store.getState(), req.colorway);
  const res: ExportResult = { written: [], failed: [] };
  const files: { name: string; bytes: Uint8Array; format: Format }[] = [];
  for (const format of req.formats) {
    try {
      const out = await withBusy(c, c.t('busy.exporting'), () => c.run(() => (options ? engine.exportHoopings!(format, options) : engine.exportHoopings!(format))));
      if (!out.length) throw new Error(c.t('hooping.export.nothing'));
      // Our names when the engine made one file per hooping; else the engine's, with the stem.
      const names = out.length === hoopings.length ? hoopingFileNames(req.stem, hoopings, format) : out.map((f, i) => `${safeFileStem(req.stem, 'design')}-${safeFileStem(f.name, String(i + 1))}`);
      out.forEach((f, i) => files.push({ name: names[i], bytes: f.bytes, format }));
    } catch (e) {
      res.failed.push({ name: format.toUpperCase(), reason: errorMessage(e) });
    }
  }
  const expected = files.length + res.failed.length * hoopings.length;
  if (!files.length) {
    c.toast('error', c.t('errors.export', { message: res.failed.map((f) => f.reason).join('; ') }));
    return res;
  }
  // A USB stick: the machine's remembered folder, written as always. Else a folder chosen once
  // (nothing there replaced when the host can), or the first file's save dialog with the others
  // next to it, or (web) one download each.
  const usb = req.target.kind === 'usb' ? req.target.target : null;
  const folder = usb ? joinPath(usb.drive, usb.folder) : host.pickFolder && host.writeFile ? await host.pickFolder({ title: c.t('hooping.export.folderTitle', { count: files.length }) }) : undefined;
  if (folder === null) return null;
  let first: string | null = null;
  for (let i = 0; i < files.length; i++) {
    const f = files[i];
    try {
      let out: { name: string; path: string | null };
      if (folder) {
        const path = joinPath(folder, f.name);
        if (!usb && host.writeNewFile) {
          const p = await host.writeNewFile(path, f.bytes);
          out = { name: shortFolder(p), path: p };
        } else {
          if (!host.writeFile) throw new Error('writeFile');
          await host.writeFile(path, f.bytes);
          out = { name: f.name, path };
        }
      } else if (first && host.writeFile) {
        const path = siblingPath(first, f.name);
        await host.writeFile(path, f.bytes);
        out = { name: f.name, path };
      } else {
        const saved = await host.saveFile({ title: c.t('hooping.export.saveTitle', { n: i + 1, count: files.length }), defaultName: f.name, filters: [{ name: FORMATS.find((x) => x.id === f.format)?.name ?? f.format.toUpperCase(), extensions: [f.format] }], data: f.bytes });
        if (!saved) break;
        first ??= saved.path ?? null;
        out = { name: saved.name, path: saved.path ?? null };
      }
      recordExport(c, { ...out, kind: 'machine', format: f.format });
      res.written.push(out);
    } catch (e) {
      res.failed.push({ name: f.name, reason: errorMessage(e) });
    }
  }
  const written = res.written;
  if (!written.length) {
    if (res.failed.length) c.toast('error', c.t('errors.export', { message: res.failed.map((f) => f.reason).join('; ') }));
    return res.failed.length ? res : null;
  }
  const reveal = written[0].path && canReveal(c) ? { label: c.t('prod.history.reveal'), run: () => void revealExport(c, written[0].path) } : undefined;
  const where = usb ? usb.label || shortFolder(usb.drive) : null;
  const complete = written.length === expected;
  c.toast(
    complete ? 'success' : 'warning',
    where && complete
      ? c.t('hooping.export.doneUsb', { count: written.length, drive: where })
      : complete
        ? c.t('hooping.export.done', { count: written.length, first: written[0].name })
        : c.t('hooping.export.partial', { done: written.length, count: expected }),
    reveal,
  );
  return res;
}
