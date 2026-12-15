// HostApi for the browser: file dialogs via <input type=file>, saving via the File System Access
// API when available (else a download), settings in localStorage, autosave/recovery in IndexedDB
// (localStorage fallback), external links via window.open, files from the OS via the PWA File
// Handling API (launchQueue).
//
// Autosaves (D-39 tabs): one record per (browser-tab session, document). Record key:
// `<session>` for the single legacy autosave (no docKey), `<session>|<docKey>` per document.
// A session holds a Web Lock while its page is open, so its autosaves are never offered as
// recoveries to other pages.

import type { FileFilter, HostApi, PickedFile, RecoveryInfo, SavedFile } from '@kasnak/engine-api';
import { openPersonaliseTab } from './handover';

export interface WebHostOptions {
  /** Prefix of localStorage keys (default 'kasnak:'). */
  storagePrefix?: string;
  /** IndexedDB database name (default 'kasnak-web'). */
  dbName?: string;
}

/** An autosave snapshot of this tab (used to restore the document after an engine crash). */
export interface AutosaveSnapshot {
  name: string;
  savedAt: string;
  bytes: Uint8Array;
}

/** The web HostApi plus web-only helpers. */
export interface WebHost extends HostApi {
  /** Id of this page's session (autosave key prefix). */
  readonly sessionId: string;
  /** The latest autosave this page wrote for `docKey` (or the legacy single autosave). */
  currentAutosave(docKey?: string): Promise<AutosaveSnapshot | null>;
  takeRecoveries(): Promise<(RecoveryInfo & { docKey: string })[]>;
}

interface AutosaveRecord {
  /** Store key: `<owner>` (legacy) or `<owner>|<docKey>`. */
  session: string;
  /** Session that wrote it (absent in legacy records: = `session`). */
  owner?: string;
  /** Document key (absent/null in legacy records). */
  docKey?: string | null;
  name: string;
  savedAt: string;
  bytes: Uint8Array;
}

const ownerOf = (r: AutosaveRecord): string => r.owner ?? r.session.split('|')[0];
const docKeyOf = (r: AutosaveRecord): string | null =>
  r.docKey ?? (r.session.includes('|') ? r.session.slice(r.session.indexOf('|') + 1) : null);

const STORE = 'autosave';
const LOCK_PREFIX = 'kasnak-session:';
/** Orphaned autosaves older than this are dropped. */
const MAX_AGE_MS = 30 * 24 * 3600 * 1000;

const MIME: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  svg: 'image/svg+xml',
  json: 'application/json',
  pdf: 'application/pdf',
};

function newSessionId(): string {
  try {
    return crypto.randomUUID();
  } catch {
    return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  }
}

/** Bytes of a File/Blob (FileReader fallback for environments without Blob.arrayBuffer). */
function fileBytes(file: Blob): Promise<Uint8Array> {
  if (typeof file.arrayBuffer === 'function') return file.arrayBuffer().then((b) => new Uint8Array(b));
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer));
    reader.onerror = () => reject(reader.error ?? new Error('could not read the file'));
    reader.readAsArrayBuffer(file);
  });
}

function acceptAttribute(filters: FileFilter[]): string {
  const exts = filters.flatMap((f) => f.extensions).filter((e) => e && e !== '*');
  return [...new Set(exts.map((e) => `.${e.replace(/^\./, '').toLowerCase()}`))].join(',');
}

/** Show the browser file picker; resolves null when the user cancels. */
function pickFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    if (accept) input.accept = accept;
    input.style.display = 'none';
    let settled = false;
    let focusTimer: ReturnType<typeof setTimeout> | undefined;
    const finish = (file: File | null) => {
      if (settled) return;
      settled = true;
      if (focusTimer) clearTimeout(focusTimer);
      window.removeEventListener('focus', onFocus);
      input.remove();
      resolve(file);
    };
    // Browsers without the input 'cancel' event: focus comes back when the dialog closes.
    const onFocus = () => {
      focusTimer = setTimeout(() => {
        if (!input.files || input.files.length === 0) finish(null);
      }, 1500);
    };
    input.addEventListener('change', () => finish(input.files?.[0] ?? null));
    input.addEventListener('cancel', () => finish(null));
    window.addEventListener('focus', onFocus);
    document.body.appendChild(input);
    input.click();
  });
}

/** Trigger a download of `data` as `name`. */
export function downloadBytes(name: string, data: Uint8Array, mime = 'application/octet-stream'): void {
  const blob = new Blob([new Uint8Array(data)], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.rel = 'noopener';
  a.style.display = 'none';
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

interface SaveFilePickerHandle {
  name: string;
  createWritable(): Promise<{ write(data: Uint8Array): Promise<void>; close(): Promise<void> }>;
}
type ShowSaveFilePicker = (options: {
  suggestedName?: string;
  types?: { description: string; accept: Record<string, string[]> }[];
}) => Promise<SaveFilePickerHandle>;

function extensionOf(name: string): string {
  const i = name.lastIndexOf('.');
  return i >= 0 ? name.slice(i + 1).toLowerCase() : '';
}

// ----- IndexedDB ---------------------------------------------------------------------------

function idbRequest<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error('IndexedDB request failed'));
  });
}

function openDb(name: string): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === 'undefined') {
      reject(new Error('IndexedDB is not available'));
      return;
    }
    const req = indexedDB.open(name, 1);
    req.onupgradeneeded = () => {
      if (!req.result.objectStoreNames.contains(STORE)) req.result.createObjectStore(STORE, { keyPath: 'session' });
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error('IndexedDB open failed'));
    req.onblocked = () => reject(new Error('IndexedDB open blocked'));
  });
}

/** Autosave storage: IndexedDB, or localStorage (base64) when IndexedDB is unavailable. */
interface AutosaveStore {
  put(rec: AutosaveRecord): Promise<void>;
  get(session: string): Promise<AutosaveRecord | null>;
  all(): Promise<AutosaveRecord[]>;
  delete(session: string): Promise<void>;
}

function idbStore(dbName: string): AutosaveStore {
  let db: Promise<IDBDatabase> | null = null;
  const conn = () => (db ??= openDb(dbName));
  const tx = async (mode: IDBTransactionMode) => (await conn()).transaction(STORE, mode).objectStore(STORE);
  return {
    async put(rec) {
      await idbRequest((await tx('readwrite')).put(rec));
    },
    async get(session) {
      return ((await idbRequest((await tx('readonly')).get(session))) as AutosaveRecord | undefined) ?? null;
    },
    async all() {
      return (await idbRequest((await tx('readonly')).getAll())) as AutosaveRecord[];
    },
    async delete(session) {
      await idbRequest((await tx('readwrite')).delete(session));
    },
  };
}

function toBase64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

function fromBase64(b64: string): Uint8Array {
  const s = atob(b64);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

function localStore(prefix: string): AutosaveStore {
  const key = (session: string) => `${prefix}autosave:${session}`;
  const read = (k: string): AutosaveRecord | null => {
    try {
      const raw = localStorage.getItem(k);
      if (!raw) return null;
      const r = JSON.parse(raw) as Omit<AutosaveRecord, 'bytes'> & { bytes: string };
      return { ...r, bytes: fromBase64(r.bytes) };
    } catch {
      return null;
    }
  };
  return {
    async put(rec) {
      try {
        localStorage.setItem(key(rec.session), JSON.stringify({ ...rec, bytes: toBase64(rec.bytes) }));
      } catch {
        // quota exceeded / storage disabled: autosave is best effort
      }
    },
    async get(session) {
      return read(key(session));
    },
    async all() {
      const out: AutosaveRecord[] = [];
      try {
        for (let i = 0; i < localStorage.length; i++) {
          const k = localStorage.key(i);
          if (k && k.startsWith(`${prefix}autosave:`)) {
            const r = read(k);
            if (r) out.push(r);
          }
        }
      } catch {
        // storage disabled
      }
      return out;
    },
    async delete(session) {
      try {
        localStorage.removeItem(key(session));
      } catch {
        // storage disabled
      }
    },
  };
}

/** A store that tries IndexedDB first and permanently falls back to localStorage on failure. */
function autosaveStore(dbName: string, prefix: string): AutosaveStore {
  const idb = idbStore(dbName);
  const local = localStore(prefix);
  let useLocal = typeof indexedDB === 'undefined';
  const pick = async <T>(op: (s: AutosaveStore) => Promise<T>): Promise<T> => {
    if (!useLocal) {
      try {
        return await op(idb);
      } catch {
        useLocal = true;
      }
    }
    return op(local);
  };
  return {
    put: (rec) => pick((s) => s.put(rec)),
    get: (session) => pick((s) => s.get(session)),
    all: () => pick((s) => s.all()),
    delete: (session) => pick((s) => s.delete(session)),
  };
}

// ----- sessions (which tabs are alive) ----------------------------------------------------

interface LockManagerLike {
  request(name: string, callback: () => Promise<void>): Promise<void>;
  query(): Promise<{ held?: { name?: string }[] }>;
}

function lockManager(): LockManagerLike | null {
  const nav = typeof navigator !== 'undefined' ? (navigator as Navigator & { locks?: LockManagerLike }) : null;
  return nav?.locks ?? null;
}

/** Hold a Web Lock for the lifetime of this tab so other tabs know its autosave is not orphaned. */
function holdSessionLock(session: string): void {
  const locks = lockManager();
  if (!locks) return;
  locks.request(LOCK_PREFIX + session, () => new Promise<void>(() => {})).catch(() => {});
}

async function liveSessions(): Promise<Set<string>> {
  const locks = lockManager();
  const out = new Set<string>();
  if (!locks) return out;
  try {
    const q = await locks.query();
    for (const l of q.held ?? []) {
      if (l.name?.startsWith(LOCK_PREFIX)) out.add(l.name.slice(LOCK_PREFIX.length));
    }
  } catch {
    // no lock info: treat every other session as closed
  }
  return out;
}

// ----- files from the OS (PWA File Handling API) -------------------------------------------

interface LaunchParamsLike {
  files?: readonly { kind?: string; getFile(): Promise<File> }[];
}
interface LaunchQueueLike {
  setConsumer(consumer: (params: LaunchParamsLike) => void): void;
}

/**
 * `onOpenFiles` backed by `window.launchQueue` (installed PWA opened with files, see
 * `file_handlers` in the web manifest), or null when the browser has no File Handling API.
 * Files that arrive before anyone listens are kept and delivered to the first listener.
 */
function launchQueueFiles(): HostApi['onOpenFiles'] | null {
  const queue =
    typeof window !== 'undefined' ? (window as Window & { launchQueue?: LaunchQueueLike }).launchQueue : undefined;
  if (!queue || typeof queue.setConsumer !== 'function') return null;
  const listeners = new Set<(files: PickedFile[]) => void>();
  let pending: PickedFile[] = [];
  queue.setConsumer((params) => {
    void (async () => {
      const picked: PickedFile[] = [];
      for (const handle of params.files ?? []) {
        try {
          const file = await handle.getFile();
          picked.push({ name: file.name, bytes: await fileBytes(file) });
        } catch {
          // unreadable entry (e.g. a directory): skip
        }
      }
      if (picked.length === 0) return;
      if (listeners.size === 0) pending = pending.concat(picked);
      for (const l of listeners) l(picked);
    })();
  });
  return (listener) => {
    listeners.add(listener);
    if (pending.length > 0) {
      const p = pending;
      pending = [];
      listener(p);
    }
    return () => {
      listeners.delete(listener);
    };
  };
}

// ----- the host ----------------------------------------------------------------------------

/** Create the web HostApi. */
export function createWebHost(options: WebHostOptions = {}): WebHost {
  const prefix = options.storagePrefix ?? 'kasnak:';
  const store = autosaveStore(options.dbName ?? 'kasnak-web', prefix);
  const sessionId = newSessionId();
  holdSessionLock(sessionId);
  /** The session this browser tab had before a reload (sessionStorage lives as long as the tab). */
  let previous: string | null = null;
  try {
    previous = sessionStorage.getItem(`${prefix}session`);
    sessionStorage.setItem(`${prefix}session`, sessionId);
  } catch {
    // storage disabled: a reload is treated like any closed session
  }

  const settingKey = (key: string) => `${prefix}setting:${key}`;
  /** Store key of this session's autosave for `docKey` (legacy single autosave without). */
  const keyFor = (docKey?: string | null) => (docKey ? `${sessionId}|${docKey}` : sessionId);

  /** Autosaves of sessions that are no longer open (newest first); drops very old ones. */
  const orphans = async (): Promise<AutosaveRecord[]> => {
    const live = await liveSessions();
    const now = Date.now();
    const out: AutosaveRecord[] = [];
    for (const r of await store.all()) {
      const owner = ownerOf(r);
      if (owner === sessionId || live.has(owner)) continue;
      if (now - Date.parse(r.savedAt) > MAX_AGE_MS) await store.delete(r.session);
      else out.push(r);
    }
    return out.sort((a, b) => b.savedAt.localeCompare(a.savedAt));
  };

  /** Move an orphan under this session (offered once; never overwrites this page's own). */
  const adopt = async (r: AutosaveRecord, docKey: string | null): Promise<void> => {
    const key = keyFor(docKey);
    if (!(await store.get(key))) await store.put({ ...r, session: key, owner: sessionId, docKey });
    await store.delete(r.session);
  };

  const onOpenFiles = launchQueueFiles();

  const host: WebHost = {
    sessionId,

    async openFile({ filters }): Promise<PickedFile | null> {
      const file = await pickFile(acceptAttribute(filters));
      if (!file) return null;
      return { name: file.name, bytes: await fileBytes(file) };
    },

    async saveFile({ defaultName, filters, data }): Promise<SavedFile | null> {
      const picker = (window as Window & { showSaveFilePicker?: ShowSaveFilePicker }).showSaveFilePicker;
      if (typeof picker === 'function') {
        try {
          const types = filters
            .filter((f) => f.extensions.length > 0 && !f.extensions.includes('*'))
            .map((f) => {
              const mime = MIME[f.extensions[0].toLowerCase()] ?? 'application/octet-stream';
              return { description: f.name, accept: { [mime]: f.extensions.map((e) => `.${e.toLowerCase()}`) } };
            });
          const handle = await picker.call(window, { suggestedName: defaultName, types });
          const writable = await handle.createWritable();
          await writable.write(data);
          await writable.close();
          return { name: handle.name };
        } catch (e) {
          if (e instanceof DOMException && e.name === 'AbortError') return null;
          // SecurityError / NotAllowedError (e.g. no user gesture left) or bad types: download.
        }
      }
      downloadBytes(defaultName, data, MIME[extensionOf(defaultName)]);
      return { name: defaultName };
    },

    async loadSetting<T>(key: string): Promise<T | null> {
      try {
        const raw = localStorage.getItem(settingKey(key));
        return raw === null ? null : (JSON.parse(raw) as T);
      } catch {
        return null;
      }
    },

    async saveSetting<T>(key: string, value: T): Promise<void> {
      try {
        if (value === undefined || value === null) localStorage.removeItem(settingKey(key));
        else localStorage.setItem(settingKey(key), JSON.stringify(value));
      } catch {
        // storage disabled or full: settings are best effort on the web
      }
    },

    /** Rejects when the browser refuses to store it, so nothing is thrown away on the strength of it. */
    async autosave(name: string, kas: Uint8Array, docKey?: string): Promise<void> {
      await store.put({
        session: keyFor(docKey),
        owner: sessionId,
        docKey: docKey ?? null,
        name,
        savedAt: new Date().toISOString(),
        bytes: new Uint8Array(kas),
      });
    },

    async takeRecovery(): Promise<RecoveryInfo | null> {
      try {
        const newest = (await orphans())[0];
        if (!newest) return null;
        // Adopted as this page's single (legacy) autosave: clearRecovery() disposes of it.
        await adopt(newest, null);
        return { savedAt: newest.savedAt, name: newest.name, bytes: newest.bytes };
      } catch {
        return null;
      }
    },

    async takeRecoveries(): Promise<(RecoveryInfo & { docKey: string })[]> {
      try {
        const out: (RecoveryInfo & { docKey: string })[] = [];
        for (const r of await orphans()) {
          // Legacy records get a key of their own so clearRecovery(docKey) can drop them.
          const docKey = docKeyOf(r) ?? `recovered-${ownerOf(r)}`;
          await adopt(r, docKey);
          out.push({ docKey, savedAt: r.savedAt, name: r.name, bytes: r.bytes, reloaded: ownerOf(r) === previous });
        }
        return out;
      } catch {
        return [];
      }
    },

    async clearRecovery(docKey?: string): Promise<void> {
      try {
        await store.delete(keyFor(docKey));
      } catch {
        // best effort
      }
    },

    async openUrl(url: string): Promise<void> {
      let parsed: URL;
      try {
        parsed = new URL(url, window.location.href);
      } catch {
        return;
      }
      if (!['http:', 'https:', 'mailto:'].includes(parsed.protocol)) return;
      window.open(parsed.href, '_blank', 'noopener,noreferrer');
    },

    /** LT-23: the personalisation mode in a new tab with this design (the editor keeps its own). */
    async openPersonalise(kas: Uint8Array, name: string): Promise<void> {
      await openPersonaliseTab(kas, name);
    },

    async currentAutosave(docKey?: string): Promise<AutosaveSnapshot | null> {
      try {
        const r = await store.get(keyFor(docKey));
        return r ? { name: r.name, savedAt: r.savedAt, bytes: r.bytes } : null;
      } catch {
        return null;
      }
    },
  };
  if (onOpenFiles) host.onOpenFiles = onOpenFiles;
  return host;
}
