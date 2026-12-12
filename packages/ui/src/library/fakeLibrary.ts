// A fake desktop design library (`HostApi.library`, D-52) plus removable drives, writeFile and
// revealPath — for the ui-library (K3) tests and the dev harness. Everything happens in memory;
// every call is recorded.

import type { ConvertResult, EngineApi, Format, HostApi, LibraryApi, LibraryEntry, MachineImportOptions, PickedFile, Thread } from '@kasnak/engine-api';

const PALETTE = ['#1f3a93', '#e0a526', '#c0392b', '#27ae60', '#8e44ad', '#16a085', '#2c3e50', '#d35400', '#7f8c8d', '#f1c40f'];

/** A library entry for `path` (sizes, counts and threads made up from the name). */
export function fakeEntry(path: string, patch: Partial<LibraryEntry> = {}): LibraryEntry {
  const base = path.split(/[\\/]/).pop() ?? path;
  const dot = base.lastIndexOf('.');
  const name = dot > 0 ? base.slice(0, dot) : base;
  const ext = dot > 0 ? base.slice(dot + 1).toLowerCase() : '';
  let h = 0;
  for (const ch of path) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  const colors = 1 + (h % 6);
  const threads: Thread[] = Array.from({ length: colors }, (_, i) => ({ color: PALETTE[(h + i) % PALETTE.length], name: `Thread ${i + 1}` }));
  return {
    path,
    name,
    ext,
    size_bytes: 1000 + (h % 90000),
    modified: new Date(Date.UTC(2026, 0, 1) + (h % 300) * 86_400_000).toISOString(),
    width_mm: 20 + (h % 180),
    height_mm: 20 + ((h >> 8) % 180),
    stitch_count: 1000 + (h % 60000),
    color_count: colors,
    threads,
    machine: null,
    hoop: null,
    error: null,
    ...patch,
  };
}

/** `count` entries in `folder` (mixed formats), e.g. for virtualisation and performance tests. */
export function fakeEntries(count: number, folder = 'C:\\Designs', exts = ['pes', 'dst', 'kas', 'jef', 'exp', 'vp3']): LibraryEntry[] {
  return Array.from({ length: count }, (_, i) => fakeEntry(`${folder}\\Design ${String(i + 1).padStart(5, '0')}.${exts[i % exts.length]}`));
}

export interface FakeLibrary extends LibraryApi {
  fake: {
    folders: string[];
    entries: LibraryEntry[];
    /** D-73: what `recent()` returns. */
    recent: LibraryEntry[];
    /** Bytes returned by `open(path)`; default: a few bytes (machine files in the mock engine don't care). */
    files: Map<string, PickedFile>;
    /** Result of the next `addFolder()` (null = cancelled). */
    nextFolder: string | null;
    calls: string[];
    revealed: string[];
    converted: { paths: string[]; format: Format; options?: { outDir?: string; machine?: string; import?: MachineImportOptions } }[];
    contactSheets: { paths: string[]; options?: { page?: 'a4' | 'letter'; language?: 'en' | 'tr' } }[];
    thumbnails: string[];
    /** Paths whose conversion fails. */
    failConvert: Set<string>;
  };
}

/** A 1×1 PNG. */
const PNG_1PX = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=='), (c) => c.charCodeAt(0));

export function createFakeLibrary(init: { folders?: string[]; entries?: LibraryEntry[]; thumbnails?: boolean; recent?: LibraryEntry[] } = {}): FakeLibrary {
  const fake: FakeLibrary['fake'] = {
    folders: init.folders ?? ['C:\\Designs'],
    recent: init.recent ?? [],
    entries: init.entries ?? [],
    files: new Map(),
    nextFolder: null,
    calls: [],
    revealed: [],
    converted: [],
    contactSheets: [],
    thumbnails: [],
    failConvert: new Set(),
  };
  const under = (p: string, f: string) => p.toLowerCase().startsWith(f.toLowerCase().replace(/[\\/]+$/, '') + '\\') || p.toLowerCase().startsWith(f.toLowerCase().replace(/[\\/]+$/, '') + '/');
  return {
    fake,
    async folders() {
      fake.calls.push('folders');
      return fake.folders.slice();
    },
    async addFolder() {
      fake.calls.push('addFolder');
      const f = fake.nextFolder;
      if (f && !fake.folders.includes(f)) fake.folders.push(f);
      return f;
    },
    // D-73
    async recent() {
      fake.calls.push('recent');
      return fake.recent.map((e) => ({ ...e, threads: e.threads.map((t) => ({ ...t })) }));
    },
    async addRecentFolder(path) {
      fake.calls.push(`addRecentFolder:${path}`);
      if (!fake.recent.some((e) => under(e.path, path))) throw new Error(`${path} is not the folder of a recent design`);
      if (!fake.folders.includes(path)) fake.folders.push(path);
      return path;
    },
    async removeFolder(path) {
      fake.calls.push(`removeFolder:${path}`);
      fake.folders = fake.folders.filter((f) => f !== path);
    },
    async scan(folder, onProgress) {
      fake.calls.push(folder ? `scan:${folder}` : 'scan');
      const list = fake.entries.filter((e) => (folder ? under(e.path, folder) : fake.folders.some((f) => under(e.path, f))));
      onProgress?.(0, list.length);
      onProgress?.(list.length, list.length);
      return list.map((e) => ({ ...e, threads: e.threads.map((t) => ({ ...t })) }));
    },
    async thumbnail(path) {
      fake.thumbnails.push(path);
      return init.thumbnails === false ? null : PNG_1PX.slice();
    },
    async open(path) {
      fake.calls.push(`open:${path}`);
      const f = fake.files.get(path);
      if (f) return { ...f, bytes: f.bytes.slice() };
      const name = path.split(/[\\/]/).pop() ?? path;
      return { name, path, bytes: new Uint8Array([1, 2, 3]) };
    },
    async convert(paths, format, options, onProgress) {
      fake.converted.push({ paths: paths.slice(), format, options });
      const out: ConvertResult[] = [];
      paths.forEach((p, i) => {
        const stem = p.replace(/\.[^.\\/]+$/, '');
        const name = (stem.split(/[\\/]/).pop() ?? stem) + `.${format}`;
        out.push(
          fake.failConvert.has(p)
            ? { path: p, output: null, error: 'The file is damaged.' }
            : { path: p, output: options?.outDir ? `${options.outDir.replace(/[\\/]+$/, '')}\\${name}` : `${stem}.${format}`, error: null },
        );
        onProgress?.(i + 1, paths.length);
      });
      return out;
    },
    async contactSheet(paths, options) {
      fake.contactSheets.push({ paths: paths.slice(), options });
      return new TextEncoder().encode('%PDF-1.7 fake');
    },
    async reveal(path) {
      fake.revealed.push(path);
    },
  };
}

export interface FakeHostExtras {
  drives: { path: string; label: string }[];
  writes: { path: string; data: Uint8Array }[];
  revealed: string[];
}

/**
 * Give an engine's host the desktop K3 services: `library`, `removableDrives`, `writeFile`,
 * `revealPath`. The host object is shared by every document (tab) of the engine.
 */
export function attachDesktopServices(engine: EngineApi, lib: LibraryApi | null, drives: { path: string; label: string }[] = []): FakeHostExtras {
  const extras: FakeHostExtras = { drives, writes: [], revealed: [] };
  const host = engine.host as HostApi;
  Object.assign(host, {
    library: lib ?? undefined,
    removableDrives: async () => extras.drives.slice(),
    writeFile: async (path: string, data: Uint8Array) => {
      extras.writes.push({ path, data });
    },
    revealPath: async (path: string) => {
      extras.revealed.push(path);
    },
  });
  return extras;
}
