// HostApi for the desktop: native dialogs (plugin-dialog) + Rust file/settings/autosave commands.

import { Channel } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { HostApi, PickedFile, RecoveryInfo, SavedFile, UpdateInfo } from '@kasnak/engine-api';
import { call, callBinary } from './ipc';
import { createDesktopLibrary, desktopHostK3 } from './library';
import {
  DOC_HEADER,
  NAME_HEADER,
  baseName,
  decodeFrame,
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

async function readPath(path: string): Promise<PickedFile> {
  const bytes = new Uint8Array(await callBinary('read_file', { path }));
  return { name: baseName(path), path, bytes };
}

export function createDesktopHost(shared: DesktopShared): HostApi {
  return {
    buildInfo: __KASNAK_BUILD__,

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
      if (name.toLowerCase().endsWith('.kas')) {
        // Marks the written snapshot as saved (Rust-side dirty flag / title); never fails the save.
        const saved = shared.kasRevisions.get(data);
        await call('mark_saved', {
          doc: saved?.doc ?? shared.activeDoc,
          revision: saved?.revision ?? null,
          name,
        }).catch(() => undefined);
      }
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

    onOpenFiles(listener: (files: PickedFile[]) => void): () => void {
      let disposed = false;
      const drain = async () => {
        const paths = await call<string[]>('take_open_files').catch(() => [] as string[]);
        const files: PickedFile[] = [];
        for (const path of paths) {
          try {
            files.push(await readPath(path));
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
    },

    async openUrl(url: string): Promise<void> {
      await call<void>('open_url', { url });
    },

    async startupFile(): Promise<PickedFile | null> {
      const buffer = await callBinary('startup_file');
      if (buffer.byteLength === 0) return null;
      const frame = decodeFrame<{ name: string; path: string }>(buffer);
      return { name: frame.header.name, path: frame.header.path, bytes: framePayload(buffer, frame) };
    },

    // D-68: signed in-app updates (src-tauri/src/updates.rs)
    updates: {
      check: () => call<UpdateInfo | null>('update_check'),
      async install(onProgress): Promise<void> {
        const progress = new Channel<{ done: number; total: number | null }>();
        progress.onmessage = (p) => onProgress?.(p.done, p.total ?? null);
        await call<void>('update_install', { progress });
      },
    },

    // wave K3 (D-52, MC-05, OU-14)
    library: createDesktopLibrary(),
    ...desktopHostK3,
  };
}
