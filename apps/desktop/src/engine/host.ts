// HostApi for the desktop: native dialogs (plugin-dialog) + Rust file/settings/autosave commands.

import { open, save } from '@tauri-apps/plugin-dialog';
import type { HostApi, PickedFile, RecoveryInfo, SavedFile } from '@kasnak/engine-api';
import { call, callBinary } from './ipc';
import { NAME_HEADER, baseName, decodeFrame, encodeHeaderValue, ensureExtension, framePayload } from './frame';

/** `.kas` byte arrays handed out by `saveKas`, mapped to the engine revision they contain. */
export type KasRevisions = WeakMap<Uint8Array, number>;

export function createDesktopHost(kasRevisions: KasRevisions): HostApi {
  return {
    async openFile({ title, filters }): Promise<PickedFile | null> {
      const path = await open({ title, filters, multiple: false, directory: false });
      if (path === null) return null;
      const bytes = new Uint8Array(await callBinary('read_file', { path }));
      return { name: baseName(path), path, bytes };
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
        // Clears the dirty marker in the window title; never fails the save itself.
        await call('mark_saved', { revision: kasRevisions.get(data) ?? null, name }).catch(() => undefined);
      }
      return { name, path: target };
    },

    loadSetting<T>(key: string): Promise<T | null> {
      return call<T | null>('load_setting', { key });
    },

    async saveSetting<T>(key: string, value: T): Promise<void> {
      await call<void>('save_setting', { key, value: value ?? null });
    },

    async autosave(name: string, kas: Uint8Array): Promise<void> {
      await call<void>('autosave', kas, { [NAME_HEADER]: encodeHeaderValue(name) });
    },

    async takeRecovery(): Promise<RecoveryInfo | null> {
      const buffer = await callBinary('take_recovery');
      if (buffer.byteLength === 0) return null;
      const frame = decodeFrame<{ savedAt: string; name: string }>(buffer);
      return { savedAt: frame.header.savedAt, name: frame.header.name, bytes: framePayload(buffer, frame) };
    },

    async clearRecovery(): Promise<void> {
      await call<void>('clear_recovery');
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
  };
}
