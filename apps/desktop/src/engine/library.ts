// HostApi.library (design library, D-52) and the other K3 host services on the desktop:
// removable drives (MC-05), writing to a chosen path, revealing files, picking folders.
// Rust side: apps/desktop/src-tauri/src/library.rs. Scans and conversions report progress through
// the `kasnak://progress` event of their task id.

import { listen } from '@tauri-apps/api/event';
import type {
  ConvertResult,
  Format,
  LibraryApi,
  LibraryEntry,
  MachineImportOptions,
  PickedFile,
} from '@kasnak/engine-api';
import { call, callBinary } from './ipc';
import { NAME_HEADER, decodeFrame, encodeHeaderValue, framePayload } from './frame';

/** Event carrying `{ task, done, total }` of a library scan or conversion. */
export const PROGRESS_EVENT = 'kasnak://progress';

interface ProgressPayload {
  task: string;
  done: number;
  total: number;
}

let taskSeq = 0;

/** Run `run(task)` while forwarding the progress events of `task` to `onProgress`. */
export async function withProgress<T>(
  kind: string,
  onProgress: ((done: number, total: number) => void) | undefined,
  run: (task: string | null) => Promise<T>,
): Promise<T> {
  if (!onProgress) return run(null);
  const task = `${kind}-${Date.now().toString(36)}-${++taskSeq}`;
  const stop = await listen<ProgressPayload>(PROGRESS_EVENT, (event) => {
    if (event.payload.task === task) onProgress(event.payload.done, event.payload.total);
  });
  try {
    return await run(task);
  } finally {
    stop();
  }
}

export function createDesktopLibrary(): LibraryApi {
  return {
    folders: () => call<string[]>('library_folders'),
    addFolder: () => call<string | null>('library_add_folder', { title: null }),
    removeFolder: (path: string) => call<void>('library_remove_folder', { path }),
    // D-73: designs opened or saved here, and adding the folder of one of them
    recent: () => call<LibraryEntry[]>('library_recent'),
    addRecentFolder: (path: string) => call<string | null>('library_add_recent_folder', { path }),
    scan: (folder?: string, onProgress?: (done: number, total: number) => void) =>
      withProgress('scan', onProgress, (task) => call<LibraryEntry[]>('library_scan', { folder: folder ?? null, task })),
    async thumbnail(path: string, sizePx: number): Promise<Uint8Array | null> {
      const buffer = await callBinary('library_thumbnail', { path, sizePx });
      return buffer.byteLength > 0 ? new Uint8Array(buffer) : null;
    },
    async open(path: string): Promise<PickedFile> {
      const buffer = await callBinary('library_open', { path });
      const frame = decodeFrame<{ name: string; path: string }>(buffer);
      return { name: frame.header.name, path: frame.header.path, bytes: framePayload(buffer, frame) };
    },
    convert: (
      paths: string[],
      format: Format,
      options?: { outDir?: string; machine?: string; import?: MachineImportOptions },
      onProgress?: (done: number, total: number) => void,
    ) =>
      withProgress('convert', onProgress, (task) =>
        call<ConvertResult[]>('library_convert', { paths, format, options: options ?? null, task }),
      ),
    async contactSheet(paths: string[], options?: { page?: 'a4' | 'letter'; language?: 'en' | 'tr' }) {
      return new Uint8Array(await callBinary('library_contact_sheet', { paths, options: options ?? null }));
    },
    reveal: (path: string) => call<void>('reveal_path', { path }),
  };
}

/** The other K3 host services (HostApi members). */
export const desktopHostK3 = {
  removableDrives: () => call<{ path: string; label: string }[]>('removable_drives'),
  /** Write bytes to a path the user chose earlier (missing folders are created). */
  writeFile: async (path: string, data: Uint8Array): Promise<void> => {
    await call<void>('write_file', data, { [NAME_HEADER]: encodeHeaderValue(path) });
  },
  /** Write next to existing files without replacing them (`rose (2).pes`); returns the path written. */
  writeNewFile: (path: string, data: Uint8Array) => call<string>('write_new_file', data, { [NAME_HEADER]: encodeHeaderValue(path) }),
  revealPath: (path: string) => call<void>('reveal_path', { path }),
  pickFolder: (options?: { title?: string }) => call<string | null>('pick_folder', { title: options?.title ?? null }),
};
