// ui-hooping (K5): one machine file per hooping, in sewing order (D-58, `engine.exportHoopings`).
//
// Where the files go:
//   - a folder: desktop hosts with `pickFolder` + `writeFile` ask once for the folder and write all;
//     with only `writeFile` the first file goes through the save dialog and the others next to it;
//     the web downloads each file (`saveFile`);
//   - a USB stick (MC-05): the remembered stick / folder of the machine, all files written there.
// Every file lands in the recent exports (OU-14). Export is refused while an area is not covered.

import type { Format, Hooping } from '@kasnak/engine-api';
import { FORMATS } from '@kasnak/engine-api';
import { errorMessage, safeFileStem } from '../lib/format';
import type { Controller } from '../store/controller';
import { canReveal, machineExportOptions, recordExport, revealExport, siblingPath, withBusy } from '../production/exports';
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
  format: Format;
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

/** Export every hooping. Returns the number of files written (0 = cancelled or failed). */
export async function runHoopingExport(c: Controller, req: HoopingExportRequest): Promise<number> {
  const blocker = hoopingExportBlocker(c);
  if (blocker) {
    c.toast('error', c.t(blocker), blocker === 'hooping.export.uncovered' ? { label: c.t('hooping.export.show'), run: () => enterHoopingMode(c) } : undefined);
    return 0;
  }
  const engine = c.engine;
  const host = c.root.host;
  const hoopings = designHoopings(c.store.getState());
  const options = machineExportOptions(c.store.getState(), req.colorway);
  let files: { name: string; bytes: Uint8Array }[];
  try {
    files = await withBusy(c, c.t('busy.exporting'), () => c.run(() => (options ? engine.exportHoopings!(req.format, options) : engine.exportHoopings!(req.format))));
  } catch (e) {
    c.toast('error', c.t('errors.export', { message: errorMessage(e) }));
    return 0;
  }
  if (!files.length) {
    c.toast('error', c.t('hooping.export.nothing'));
    return 0;
  }
  // Our names when the engine made one file per hooping; else the engine's, with the stem.
  const names = files.length === hoopings.length ? hoopingFileNames(req.stem, hoopings, req.format) : files.map((f, i) => `${safeFileStem(req.stem, 'design')}-${safeFileStem(f.name, String(i + 1))}`);
  const info = FORMATS.find((f) => f.id === req.format);
  const filters = [{ name: info?.name ?? req.format.toUpperCase(), extensions: [req.format] }];
  const written: { name: string; path: string | null }[] = [];
  try {
    if (req.target.kind === 'usb') {
      if (!host.writeFile) throw new Error('writeFile');
      for (let i = 0; i < files.length; i++) {
        const path = joinPath(req.target.target.drive, req.target.target.folder, names[i]);
        await host.writeFile(path, files[i].bytes);
        written.push({ name: names[i], path });
      }
    } else if (host.pickFolder && host.writeFile) {
      const folder = await host.pickFolder({ title: c.t('hooping.export.folderTitle', { count: files.length }) });
      if (!folder) return 0;
      for (let i = 0; i < files.length; i++) {
        const path = joinPath(folder, names[i]);
        await host.writeFile(path, files[i].bytes);
        written.push({ name: names[i], path });
      }
    } else {
      const first = await host.saveFile({ title: c.t('hooping.export.saveTitle', { n: 1, count: files.length }), defaultName: names[0], filters, data: files[0].bytes });
      if (!first) return 0;
      written.push({ name: first.name, path: first.path ?? null });
      for (let i = 1; i < files.length; i++) {
        if (first.path && host.writeFile) {
          const path = siblingPath(first.path, names[i]);
          await host.writeFile(path, files[i].bytes);
          written.push({ name: names[i], path });
        } else {
          const saved = await host.saveFile({ title: c.t('hooping.export.saveTitle', { n: i + 1, count: files.length }), defaultName: names[i], filters, data: files[i].bytes });
          if (!saved) break;
          written.push({ name: saved.name, path: saved.path ?? null });
        }
      }
    }
  } catch (e) {
    c.toast('error', c.t('errors.export', { message: errorMessage(e) }));
  }
  for (const w of written) recordExport(c, { name: w.name, path: w.path, kind: 'machine', format: req.format });
  if (!written.length) return 0;
  const reveal = written[0].path && canReveal(c) ? { label: c.t('prod.history.reveal'), run: () => void revealExport(c, written[0].path) } : undefined;
  const where = req.target.kind === 'usb' ? req.target.target.label || shortFolder(req.target.target.drive) : null;
  c.toast(
    written.length === files.length ? 'success' : 'warning',
    where
      ? c.t('hooping.export.doneUsb', { count: written.length, drive: where })
      : written.length === files.length
        ? c.t('hooping.export.done', { count: written.length, first: written[0].name })
        : c.t('hooping.export.partial', { done: written.length, count: files.length }),
    reveal,
  );
  return written.length;
}
