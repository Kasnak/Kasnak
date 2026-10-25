// "Personalise names…" on the web (LT-23, HostApi.openPersonalise): the editor hands its design
// (.kas bytes) to the personalisation mode in a new tab and keeps its own document. The design
// waits under a random one-time id carried in the new tab's URL (`?personalise&design=<id>`; the
// id is not personal data): in localStorage when it fits (written synchronously before the tab
// opens), else in IndexedDB. The personalisation page takes it (read once, then deleted).
// Handovers older than a day are cleared on the next handover.

/** One handed-over design. */
export interface Handover {
  id: string;
  name: string;
  bytes: Uint8Array;
  /** Unix ms. */
  created: number;
}

/** Storage of handovers (IndexedDB in the browser; injectable for tests). */
export interface HandoverStore {
  put(h: Handover): Promise<void>;
  get(id: string): Promise<Handover | null>;
  delete(id: string): Promise<void>;
  all(): Promise<Handover[]>;
}

/** URL parameter carrying the handover id. */
export const HANDOVER_PARAM = 'design';
const DB_NAME = 'kasnak-web-handover';
const STORE = 'designs';
const MAX_AGE_MS = 24 * 60 * 60 * 1000;

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error('IndexedDB request failed'));
  });
}

/** The browser's handover store (its own small database, separate from autosaves). */
export function idbHandoverStore(dbName = DB_NAME): HandoverStore {
  let db: Promise<IDBDatabase> | null = null;
  const conn = () =>
    (db ??= new Promise<IDBDatabase>((resolve, reject) => {
      if (typeof indexedDB === 'undefined') {
        reject(new Error('This browser cannot hand designs to another tab (no IndexedDB).'));
        return;
      }
      const req = indexedDB.open(dbName, 1);
      req.onupgradeneeded = () => {
        if (!req.result.objectStoreNames.contains(STORE)) req.result.createObjectStore(STORE, { keyPath: 'id' });
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error ?? new Error('IndexedDB open failed'));
    }));
  const store = async (mode: IDBTransactionMode) => (await conn()).transaction(STORE, mode).objectStore(STORE);
  return {
    async put(h) {
      await request((await store('readwrite')).put(h));
    },
    async get(id) {
      return ((await request((await store('readonly')).get(id))) as Handover | undefined) ?? null;
    },
    async delete(id) {
      await request((await store('readwrite')).delete(id));
    },
    async all() {
      return (await request((await store('readonly')).getAll())) as Handover[];
    },
  };
}

function newId(): string {
  try {
    return crypto.randomUUID();
  } catch {
    return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  }
}

/** The personalisation page's URL for handover `id`, based on the current page's URL. */
export function personaliseUrl(base: string, id: string): string {
  const url = new URL(base);
  url.search = `?personalise&${HANDOVER_PARAM}=${encodeURIComponent(id)}`;
  url.hash = '';
  return url.toString();
}

/** Quick, synchronous handover store (localStorage) for designs that fit; see `openPersonaliseTab`. */
export interface QuickStore {
  /** Store synchronously; false when it does not fit (or storage is unavailable). */
  trySet(h: Handover): boolean;
  /** Take (read and delete) a stored handover. */
  take(id: string): Handover | null;
  /** Remove handovers older than `maxAgeMs`. */
  prune(now: number, maxAgeMs: number): void;
}

const QUICK_PREFIX = 'kasnak:handover:';
/** Largest design (base64 characters) kept in localStorage; bigger ones go to IndexedDB. */
const QUICK_MAX_CHARS = 3_000_000;

function toBase64(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}

function fromBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** localStorage as a quick store (synchronous, so the design is saved before the tab opens). */
export function localQuickStore(storage: Storage | null = typeof localStorage === 'undefined' ? null : localStorage): QuickStore {
  return {
    trySet(h) {
      if (!storage) return false;
      try {
        const b64 = toBase64(h.bytes);
        if (b64.length > QUICK_MAX_CHARS) return false;
        storage.setItem(QUICK_PREFIX + h.id, JSON.stringify({ name: h.name, created: h.created, b64 }));
        return true;
      } catch {
        return false; // quota, private mode
      }
    },
    take(id) {
      if (!storage) return null;
      try {
        const raw = storage.getItem(QUICK_PREFIX + id);
        if (!raw) return null;
        storage.removeItem(QUICK_PREFIX + id);
        const v = JSON.parse(raw) as { name: string; created: number; b64: string };
        return { id, name: v.name, created: v.created, bytes: fromBase64(v.b64) };
      } catch {
        return null;
      }
    },
    prune(now, maxAgeMs) {
      if (!storage) return;
      try {
        for (let i = storage.length - 1; i >= 0; i--) {
          const key = storage.key(i);
          if (!key?.startsWith(QUICK_PREFIX)) continue;
          const created = (JSON.parse(storage.getItem(key) ?? '{}') as { created?: number }).created ?? 0;
          if (now - created > maxAgeMs) storage.removeItem(key);
        }
      } catch {
        // best effort
      }
    },
  };
}

/**
 * Hand `bytes` to the personalisation mode in a new tab. A design that fits is saved in
 * localStorage synchronously *before* the tab opens (nothing is lost even if this page goes away
 * at once); a bigger one goes to IndexedDB right after the tab opened (the click still counts as a
 * user action, so pop-up blockers allow it) and the new page waits for it.
 */
export async function openPersonaliseTab(
  bytes: Uint8Array,
  name: string,
  deps: {
    store?: HandoverStore;
    quick?: QuickStore;
    open?: (url: string) => unknown;
    base?: string;
    now?: () => number;
  } = {},
): Promise<string> {
  const store = deps.store ?? idbHandoverStore();
  const quick = deps.quick ?? localQuickStore();
  const now = deps.now ?? Date.now;
  const id = newId();
  const url = personaliseUrl(deps.base ?? window.location.href, id);
  const record: Handover = { id, name: name || 'design', bytes: bytes.slice(), created: now() };
  const quickDone = quick.trySet(record);
  const win = (deps.open ?? ((u: string) => window.open(u, '_blank')))(url);
  // Stored even when no window came back: some embedders open the page but return null. A
  // handover nobody takes is cleared after a day.
  if (!quickDone) await store.put(record);
  quick.prune(now(), MAX_AGE_MS);
  for (const h of await store.all().catch(() => [] as Handover[])) {
    if (now() - h.created > MAX_AGE_MS) await store.delete(h.id).catch(() => undefined);
  }
  if (!win) throw new Error('The browser blocked the new tab. Allow pop-ups for Kasnak and try again.');
  return id;
}

/**
 * Take the design handed over as `id` (read once, then deleted). Waits up to `timeoutMs` for the
 * editor tab to finish storing it; `null` when there is none (e.g. the page was reloaded).
 */
export async function takeHandover(
  id: string,
  deps: { store?: HandoverStore; quick?: QuickStore; timeoutMs?: number; sleep?: (ms: number) => Promise<void> } = {},
): Promise<Handover | null> {
  const store = deps.store ?? idbHandoverStore();
  const quick = deps.quick ?? localQuickStore();
  const sleep = deps.sleep ?? ((ms: number) => new Promise<void>((r) => setTimeout(r, ms)));
  const deadline = deps.timeoutMs ?? 5000;
  for (let waited = 0; ; waited += 100) {
    const fast = quick.take(id);
    if (fast) return fast;
    const h = await store.get(id).catch(() => null);
    if (h) {
      await store.delete(id).catch(() => undefined);
      return h;
    }
    if (waited >= deadline) return null;
    await sleep(100);
  }
}

/** The handover id in a page URL (`?personalise&design=<id>`), if any. */
export function handoverIdOf(search: string): string | null {
  try {
    const id = new URLSearchParams(search).get(HANDOVER_PARAM);
    return id && id.trim() ? id.trim() : null;
  } catch {
    return null;
  }
}
