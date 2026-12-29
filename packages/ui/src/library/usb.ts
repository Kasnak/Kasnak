// "Save to USB stick" (MC-05) and "Share" (OU-12), ui-library K3.
//
// USB: the target (stick, folder on it, format) is remembered per machine profile (host setting
// `ui.usbTargets`); with the stick plugged in, one click writes the machine file there
// (`host.writeFile`). The first time, or when the stick is missing, a small dialog asks.
// Share: the Web Share API on the web (machine file + picture); "Show in folder" on desktop.

import { FORMATS, type Format } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { currentMachine, suggestedStem } from '../store/store';
import { errorMessage, safeFileStem } from '../lib/format';
import { joinPath, safeFolder, samePath, shortFolder } from './model';
import { loadSettingSafe, saveSettingSafe } from './state';

export const USB_SETTING = 'ui.usbTargets';

export interface UsbTarget {
  /** Drive root as the host reports it ("E:\\", "/Volumes/STICK"). */
  drive: string;
  label: string;
  /** Folder on the stick ('' = top level). */
  folder: string;
  format: Format;
}

export type UsbTargets = Record<string, UsbTarget>;

const isFormat = (v: unknown): v is Format => FORMATS.some((f) => f.id === v);

export function sanitizeUsbTargets(v: unknown): UsbTargets {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return {};
  const out: UsbTargets = {};
  for (const [k, t] of Object.entries(v as Record<string, unknown>)) {
    if (!t || typeof t !== 'object' || k.length > 200) continue;
    const o = t as Record<string, unknown>;
    if (typeof o.drive !== 'string' || !o.drive || o.drive.length > 500 || !isFormat(o.format)) continue;
    out[k] = {
      drive: o.drive,
      label: typeof o.label === 'string' ? o.label.slice(0, 100) : shortFolder(o.drive),
      folder: typeof o.folder === 'string' ? safeFolder(o.folder) : '',
      format: o.format,
    };
  }
  return out;
}

export function usbSupported(c: Controller): boolean {
  const h = c.root.host;
  return typeof h.removableDrives === 'function' && typeof h.writeFile === 'function';
}

export async function loadUsbTargets(c: Controller): Promise<UsbTargets> {
  return sanitizeUsbTargets(await loadSettingSafe<unknown>(c, USB_SETTING));
}

export async function rememberUsbTarget(c: Controller, machine: string, target: UsbTarget): Promise<void> {
  const all = await loadUsbTargets(c);
  all[machine] = { ...target, folder: safeFolder(target.folder) };
  await saveSettingSafe(c, USB_SETTING, all);
}

/** The machine profile the target is remembered for (the design's machine). */
export function usbMachineId(c: Controller): string {
  return c.store.getState().design?.settings.machine ?? currentMachine(c.store.getState())?.id ?? '';
}

export async function listDrives(c: Controller): Promise<{ path: string; label: string }[]> {
  try {
    return (await c.root.host.removableDrives?.()) ?? [];
  } catch {
    return [];
  }
}

/** File name for the stick: the design's name and the format's extension. */
export function usbFileName(c: Controller, format: Format): string {
  const stem = safeFileStem(suggestedStem(c.store.getState(), c.t('app.untitled')), 'design');
  return `${stem}.${format}`;
}

/** Write the design to `target` as `fileName`. Returns the full path, or null on error (toast shown). */
export async function writeToUsb(c: Controller, target: UsbTarget, fileName: string): Promise<string | null> {
  const write = c.root.host.writeFile;
  if (!write) return null;
  const max = c.engine.features.maxStitches;
  if (max != null && (c.store.getState().stats?.stitch_count ?? 0) > max) {
    c.toast('error', c.t('limits.stitches', { max }));
    return null;
  }
  const path = joinPath(target.drive, target.folder, fileName);
  try {
    const data = await c.run(() => c.engine.exportMachine(target.format));
    await write.call(c.root.host, path, data);
  } catch (e) {
    c.toast('error', c.t('library.usb.failed', { message: errorMessage(e) }));
    return null;
  }
  const reveal = c.root.host.revealPath;
  c.toast(
    'success',
    c.t('library.usb.saved', { name: fileName, drive: target.label || shortFolder(target.drive) }),
    reveal ? { label: c.t('library.showInFolder'), run: () => void reveal.call(c.root.host, path).catch(() => undefined) } : undefined,
  );
  return path;
}

/**
 * MC-05 one click: with a remembered target for this machine and its stick plugged in, write at
 * once; otherwise open the dialog (choose the stick, folder and format).
 */
export async function quickSaveToUsb(c: Controller): Promise<void> {
  if (!usbSupported(c)) return;
  const [targets, drives] = await Promise.all([loadUsbTargets(c), listDrives(c)]);
  const target = targets[usbMachineId(c)];
  const drive = target ? drives.find((d) => samePath(d.path, target.drive)) : undefined;
  if (!target || !drive) {
    c.openDialog({ kind: 'library', dialog: { type: 'usb' } });
    return;
  }
  await writeToUsb(c, { ...target, drive: drive.path, label: drive.label || target.label }, usbFileName(c, target.format));
}

// ----- share (OU-12) ---------------------------------------------------------------------------------

/** 'app' = the phone's share sheet; 'web' = Web Share with files; 'reveal' = desktop "Show in folder"; null = not offered. */
export function shareMode(c: Controller): 'app' | 'web' | 'reveal' | null {
  if (c.root.host.shareFiles) return 'app';
  if (c.root.platform === 'desktop') return typeof c.root.host.revealPath === 'function' ? 'reveal' : null;
  try {
    const nav = globalThis.navigator as Navigator | undefined;
    if (!nav || typeof nav.share !== 'function' || typeof nav.canShare !== 'function' || typeof File === 'undefined') return null;
    return nav.canShare({ files: [new File([new Uint8Array(1)], 'x.png', { type: 'image/png' })] }) ? 'web' : null;
  } catch {
    return null;
  }
}

/** OU-12: share the design (web, phones) or show its file in the file manager (desktop). */
export async function shareDesign(c: Controller): Promise<void> {
  const mode = shareMode(c);
  if (mode === 'reveal') {
    const path = c.store.getState().file.path;
    if (!path) {
      c.toast('info', c.t('library.share.saveFirst'), { label: c.t('menu.save'), run: () => void c.save() });
      return;
    }
    try {
      await c.root.host.revealPath!(path);
    } catch (e) {
      c.toast('error', c.t('library.errors.reveal', { message: errorMessage(e) }));
    }
    return;
  }
  if (!mode) return;
  const format = c.machineFormats()[0] ?? 'dst';
  const stem = safeFileStem(suggestedStem(c.store.getState(), c.t('app.untitled')), 'design');
  try {
    const [machine, png] = await Promise.all([
      c.run(() => c.engine.exportMachine(format)),
      c.run(() => c.engine.renderPng({ width_px: 800, height_px: 800, background: '#ffffff', realistic: false, show_jumps: false, padding_px: 24 })).catch(() => null),
    ]);
    if (mode === 'app') {
      const shared = [{ name: `${stem}.${format}`, data: machine }];
      if (png) shared.push({ name: `${stem}.png`, data: png });
      await c.root.host.shareFiles!(shared);
      return;
    }
    const files = [new File([machine as BlobPart], `${stem}.${format}`, { type: 'application/octet-stream' })];
    if (png) files.push(new File([png as BlobPart], `${stem}.png`, { type: 'image/png' }));
    const nav = globalThis.navigator;
    const data: ShareData = { title: stem, files };
    if (!nav.canShare(data)) {
      c.toast('error', c.t('library.share.unsupported'));
      return;
    }
    await nav.share(data);
  } catch (e) {
    if (e instanceof Error && e.name === 'AbortError') return; // the user closed the share sheet
    c.toast('error', c.t('library.share.failed', { message: errorMessage(e) }));
  }
}
