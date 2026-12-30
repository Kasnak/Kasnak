// HostApi for the desktop: native dialogs (plugin-dialog) + Rust file/settings/autosave commands.

import { Channel } from '@tauri-apps/api/core';
import { createAppMenu, isMacDesktop } from './appMenu';
import { listen } from '@tauri-apps/api/event';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { CrashStatus, HostApi, PickedFile, RecoveryInfo, SavedFile, UpdateInfo, WindowApi } from '@kasnak/engine-api';
import { call, callBinary } from './ipc';
import { createDesktopLibrary, desktopHostK3 } from './library';
import {
  DOC_HEADER,
  NAME_HEADER,
  baseName,
  decodeFrame,
  encodeFrame,
  encodeHeaderValue,
  ensureExtension,
  framePayload,
} from './frame';

/** Event the Rust side emits when files wait in `take_open_files`. */
export const OPEN_FILES_EVENT = 'kasnak://open-files';

/** `.kas` byte arrays handed out by `saveKas`: which document and engine revision they hold. */
export type KasRevisions = WeakMap<Uint8Array, { doc: string; revision: number }>;

/** State shared by every document's EngineApi (tabs, D-39). */
export interface DesktopShared {
  kasRevisions: KasRevisions;
  /** Id of the active document (fallback target of `mark_saved`). */
  activeDoc: string;
}

/** Set by the Tauri CLI while it builds the front end (vite.config.ts `envPrefix`). */
export const MOBILE = /^(android|ios)$/.test(import.meta.env.TAURI_ENV_PLATFORM ?? '');

async function readPath(path: string): Promise<PickedFile> {
  const bytes = new Uint8Array(await callBinary('read_file', { path }));
  return { name: baseName(path), path, bytes };
}

/**
 * D-71: window controls for Kasnak's own title bar. Windows only: the main window is created
 * without the system title bar there (src-tauri/src/window.rs); elsewhere the system one stays.
 * The window module is loaded on first use.
 */
export function desktopWindow(): WindowApi {
  const current = () => import('@tauri-apps/api/window').then((m) => m.getCurrentWindow());
  return {
    minimize: () => current().then((w) => w.minimize()),
    toggleMaximize: () => current().then((w) => w.toggleMaximize()),
    // A close request: window.rs still asks about unsaved changes.
    close: () => current().then((w) => w.close()),
    startDragging: () => current().then((w) => w.startDragging()),
    isMaximized: () => current().then((w) => w.isMaximized()),
    onMaximizedChange(listener) {
      let disposed = false;
      let last: boolean | null = null;
      const check = () =>
        void current()
          .then((w) => w.isMaximized())
          .then((m) => {
            if (!disposed && m !== last) {
              last = m;
              listener(m);
            }
          })
          .catch(() => undefined);
      const stop = current().then((w) => w.onResized(check));
      check();
      return () => {
        disposed = true;
        void stop.then((f) => f()).catch(() => undefined);
      };
    },
  };
}

const frameless = typeof navigator !== 'undefined' && /Windows/.test(navigator.userAgent);

/** `onOpenFiles`: collect the files the OS handed over, reading each with `read`. */
const openFilesWith =
  (read: (path: string) => Promise<PickedFile>) =>
  (listener: (files: PickedFile[]) => void): (() => void) => {
    let disposed = false;
    const drain = async () => {
      const paths = await call<string[]>('take_open_files').catch(() => [] as string[]);
      const files: PickedFile[] = [];
      for (const path of paths) {
        try {
          files.push(await read(path));
        } catch (error) {
          console.error('[kasnak] cannot read file opened by the OS', path, error);
        }
      }
      if (files.length > 0 && !disposed) listener(files);
    };
    const unlisten = listen(OPEN_FILES_EVENT, () => void drain());
    void drain(); // files that arrived before the UI subscribed
    return () => {
      disposed = true;
      void unlisten.then((stop) => stop()).catch(() => undefined);
    };
  };

async function markSaved(shared: DesktopShared, data: Uint8Array, name: string): Promise<void> {
  if (!name.toLowerCase().endsWith('.kas')) return;
  // Marks the written snapshot as saved (Rust-side dirty flag / title); never fails the save.
  const saved = shared.kasRevisions.get(data);
  await call('mark_saved', {
    doc: saved?.doc ?? shared.activeDoc,
    revision: saved?.revision ?? null,
    name,
  }).catch(() => undefined);
}

export function createDesktopHost(shared: DesktopShared): HostApi {
  return {
    buildInfo: __KASNAK_BUILD__,
    // macOS: the menus in the system menu bar; the UI hides its own.
    appMenu: isMacDesktop() ? createAppMenu() : undefined,

    async openFile({ title, filters }): Promise<PickedFile | null> {
      const path = await open({ title, filters, multiple: false, directory: false });
      if (path === null) return null;
      return readPath(path);
    },

    async saveFile({ title, defaultName, filters, data, path }): Promise<SavedFile | null> {
      let target = path ?? null;
      if (!target) {
        const picked = await save({ title, defaultPath: defaultName, filters });
        if (picked === null) return null;
        target = ensureExtension(picked, filters[0]?.extensions[0]);
      }
      await call<void>('write_file', data, { [NAME_HEADER]: encodeHeaderValue(target) });
      const name = baseName(target);
      await markSaved(shared, data, name);
      return { name, path: target };
    },

    loadSetting<T>(key: string): Promise<T | null> {
      return call<T | null>('load_setting', { key });
    },

    async saveSetting<T>(key: string, value: T): Promise<void> {
      await call<void>('save_setting', { key, value: value ?? null });
    },

    async autosave(name: string, kas: Uint8Array, docKey?: string): Promise<void> {
      const headers: Record<string, string> = { [NAME_HEADER]: encodeHeaderValue(name) };
      if (docKey) headers[DOC_HEADER] = encodeHeaderValue(docKey);
      await call<void>('autosave', kas, headers);
    },

    async takeRecovery(): Promise<RecoveryInfo | null> {
      const buffer = await callBinary('take_recovery');
      if (buffer.byteLength === 0) return null;
      const frame = decodeFrame<{ savedAt: string; name: string }>(buffer);
      return { savedAt: frame.header.savedAt, name: frame.header.name, bytes: framePayload(buffer, frame) };
    },

    async takeRecoveries(): Promise<(RecoveryInfo & { docKey: string })[]> {
      const buffer = await callBinary('take_recoveries');
      const frame = decodeFrame<{
        items: { savedAt: string; name: string; docKey: string; offset: number; length: number }[];
      }>(buffer);
      return frame.header.items.map((item) => {
        const start = frame.payloadOffset + item.offset;
        if (item.offset < 0 || item.length < 0 || item.offset + item.length > frame.payloadLength) {
          throw new Error('invalid recovery frame');
        }
        return {
          savedAt: item.savedAt,
          name: item.name,
          docKey: item.docKey,
          bytes: new Uint8Array(buffer.slice(start, start + item.length)),
        };
      });
    },

    async clearRecovery(docKey?: string): Promise<void> {
      await call<void>('clear_recovery', { docKey: docKey ?? null });
    },

    onOpenFiles: openFilesWith(readPath),

    async openUrl(url: string): Promise<void> {
      await call<void>('open_url', { url });
    },

    async startupFile(): Promise<PickedFile | null> {
      const buffer = await callBinary('startup_file');
      if (buffer.byteLength === 0) return null;
      const frame = decodeFrame<{ name: string; path: string }>(buffer);
      return { name: frame.header.name, path: frame.header.path, bytes: framePayload(buffer, frame) };
    },

    // D-71: Kasnak draws the title bar (Windows)
    ...(frameless ? { window: desktopWindow() } : {}),

    // D-68: signed in-app updates (src-tauri/src/updates.rs)
    updates: {
      check: () => call<UpdateInfo | null>('update_check'),
      async install(onProgress): Promise<void> {
        const progress = new Channel<{ done: number; total: number | null }>();
        progress.onmessage = (p) => onProgress?.(p.done, p.total ?? null);
        await call<void>('update_install', { progress });
      },
    },

    // MA-15: crash logs (src-tauri/src/crash.rs)
    crashes: {
      write: (text) => call<void>('crash_report_write', { text }),
      status: () => call<CrashStatus>('crash_status'),
    },

    // wave K3 (D-52, MC-05, OU-14)
    library: createDesktopLibrary(),
    ...desktopHostK3,
  };
}

/**
 * Endings Android knows a type for. It keeps the ending of a second file with the same name only when the
 * type fits: without one "heart.png" became "heart.png (1)", which no app opens.
 */
const KNOWN_TO_ANDROID = /\.(png|svg|pdf|csv|json|zip|mp4|gif|dxf)$/i;

/**
 * Phones and tablets (D-121): the same services with files by address (src-tauri/src/mobile.rs) and
 * sharing; no folders, drives, library or in-app updates.
 */
export function createMobileHost(shared: DesktopShared): HostApi {
  const { buildInfo, loadSetting, saveSetting, autosave, takeRecovery, takeRecoveries, clearRecovery, openUrl, crashes } =
    createDesktopHost(shared);
  const nameOf = (path: string) => call<string>('file_name', { path });
  // No `path`: the address of an opened file can only be read, so the first Save asks for a place.
  const read = async (path: string): Promise<PickedFile> => {
    const [name, bytes] = await Promise.all([nameOf(path), callBinary('read_file', { path })]);
    return { name, bytes: new Uint8Array(bytes) };
  };
  return {
    buildInfo,
    loadSetting,
    saveSetting,
    autosave,
    takeRecovery,
    takeRecoveries,
    clearRecovery,
    openUrl,
    crashes,

    // No filters: the systems do not know .kas, .dst or .pes and would hide those files.
    async openFile(): Promise<PickedFile | null> {
      const path = await open({ multiple: false, directory: false });
      return path === null ? null : read(path);
    },

    async saveFile({ defaultName, data, path }): Promise<SavedFile | null> {
      const type = KNOWN_TO_ANDROID.exec(defaultName)?.[1].toLowerCase() ?? 'application/octet-stream';
      const target = path ?? (await save({ defaultPath: defaultName, filters: [{ name: '', extensions: [type] }] }));
      if (target === null) return null;
      await call<void>('write_file', data, { [NAME_HEADER]: encodeHeaderValue(target) });
      const name = await nameOf(target);
      await markSaved(shared, data, name);
      return { name, path: target };
    },

    onOpenFiles: openFilesWith(read),

    // The apps' native code sends the event (FilesPlugin.kt, src/mobile.rs).
    onKeyboard(listener) {
      const changed = (e: Event) => listener((e as CustomEvent<boolean>).detail);
      window.addEventListener('kasnak-keyboard', changed);
      call<boolean>('keyboard_connected').then(listener, () => undefined);
      return () => window.removeEventListener('kasnak-keyboard', changed);
    },

    async shareFiles(files): Promise<void> {
      if (/Android/.test(navigator.userAgent)) {
        const header = files.map((f) => ({ name: f.name, length: f.data.byteLength }));
        await call<void>('share_files', encodeFrame(header, files.map((f) => f.data)));
        return;
      }
      const list = files.map((f) => new File([f.data as BlobPart], f.name, { type: 'application/octet-stream' }));
      await navigator.share({ files: list }).catch((e: unknown) => {
        if (!(e instanceof Error && e.name === 'AbortError')) throw e; // the user closed the sheet
      });
    },
  };
}
