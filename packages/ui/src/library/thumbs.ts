// Lazy library thumbnails (LB-01). Only tiles on screen ask for a thumbnail; the newest request
// is served first (after a fast scroll the tiles now in view load before the ones scrolled past),
// at most a few host calls run at once, requests for tiles that left the screen are dropped, and
// a bounded cache (blob URLs, oldest unused revoked first) keeps memory flat with thousands of files.

import { useEffect, useState } from 'react';
import type { LibraryEntry } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';
import { imageMimeOf, toBase64 } from './model';
import { libraryApi } from './state';

export const THUMB_PX = 256;

type Listener = (url: string | null) => void;

export class ThumbnailCache {
  /** key → URL (null = no thumbnail); Map order = least recently used first. */
  private urls = new Map<string, string | null>();
  private listeners = new Map<string, Set<Listener>>();
  /** Waiting requests; `batch` = the render pass that asked (newest batch first, in order within it). */
  private queue: { key: string; path: string; batch: number }[] = [];
  private inflight = 0;
  private loading = new Set<string>();
  private batch = 0;
  private batchOpen = false;

  constructor(
    private readonly load: (path: string) => Promise<Uint8Array | null>,
    private readonly max = 600,
    private readonly concurrency = 4,
  ) {}

  static key(e: Pick<LibraryEntry, 'path' | 'modified' | 'size_bytes'>): string {
    return `${e.path}|${e.modified}|${e.size_bytes}`;
  }

  /** Cached URL (null = none), undefined = not loaded yet. */
  peek(key: string): string | null | undefined {
    if (!this.urls.has(key)) return undefined;
    const v = this.urls.get(key)!;
    // touch (LRU)
    this.urls.delete(key);
    this.urls.set(key, v);
    return v;
  }

  /** Ask for a thumbnail; `cb` runs once it is there. Returns the release function. */
  request(e: Pick<LibraryEntry, 'path' | 'modified' | 'size_bytes'>, cb: Listener): () => void {
    const key = ThumbnailCache.key(e);
    let set = this.listeners.get(key);
    if (!set) {
      set = new Set();
      this.listeners.set(key, set);
    }
    set.add(cb);
    if (this.urls.has(key)) {
      cb(this.urls.get(key)!);
    } else if (!this.loading.has(key)) {
      // new, or asked again: (move) to the front of the line
      const i = this.queue.findIndex((q) => q.key === key);
      if (i >= 0) this.queue.splice(i, 1);
      // Requests made in the same tick (one render of the visible tiles) form a batch; the
      // newest batch is served first (after a fast scroll, what is on screen now), in order.
      if (!this.batchOpen) {
        this.batchOpen = true;
        this.batch++;
        queueMicrotask(() => {
          this.batchOpen = false;
          this.pump();
        });
      }
      this.queue.push({ key, path: e.path, batch: this.batch });
    }
    return () => {
      const s = this.listeners.get(key);
      s?.delete(cb);
      if (s && s.size === 0) {
        this.listeners.delete(key);
        this.queue = this.queue.filter((q) => q.key !== key);
      }
    };
  }

  /** Requests waiting (tests, diagnostics). */
  get pending(): number {
    return this.queue.length;
  }

  get running(): number {
    return this.inflight;
  }

  get size(): number {
    return this.urls.size;
  }

  private pump(): void {
    while (this.inflight < this.concurrency && this.queue.length) {
      let best = 0;
      for (let i = 1; i < this.queue.length; i++) if (this.queue[i].batch > this.queue[best].batch) best = i;
      const [job] = this.queue.splice(best, 1);
      this.inflight++;
      this.loading.add(job.key);
      let url: string | null = null;
      void this.load(job.path)
        .then((bytes) => {
          url = bytes && bytes.length ? toUrl(bytes) : null;
        })
        .catch(() => {
          url = null;
        })
        .finally(() => {
          this.inflight--;
          this.loading.delete(job.key);
          this.store(job.key, url);
          this.listeners.get(job.key)?.forEach((l) => l(url));
          this.pump();
        });
    }
  }

  private store(key: string, url: string | null): void {
    this.urls.delete(key);
    this.urls.set(key, url);
    if (this.urls.size <= this.max) return;
    for (const [k, v] of this.urls) {
      if (this.urls.size <= this.max) break;
      if (this.listeners.has(k)) continue; // on screen
      this.urls.delete(k);
      revoke(v);
    }
  }

  /** Forget everything (rescan, unmount). */
  clear(): void {
    for (const v of this.urls.values()) revoke(v);
    this.urls.clear();
    this.queue = [];
  }
}

function toUrl(bytes: Uint8Array): string {
  const type = imageMimeOf(bytes);
  if (typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function') return URL.createObjectURL(new Blob([bytes as BlobPart], { type }));
  return `data:${type};base64,${toBase64(bytes)}`;
}

function revoke(url: string | null): void {
  if (url && url.startsWith('blob:') && typeof URL.revokeObjectURL === 'function') URL.revokeObjectURL(url);
}

const caches = new WeakMap<Controller, ThumbnailCache>();

/** The thumbnail cache of an app's library. */
export function thumbnailCache(c: Controller): ThumbnailCache {
  let cache = caches.get(c);
  if (!cache) {
    cache = new ThumbnailCache((path) => libraryApi(c)?.thumbnail(path, THUMB_PX) ?? Promise.resolve(null));
    caches.set(c, cache);
  }
  return cache;
}

/** The thumbnail URL of a library entry while the calling tile is mounted (undefined = loading). */
export function useThumbnail(e: LibraryEntry): string | null | undefined {
  const c = useController();
  const cache = thumbnailCache(c);
  const key = ThumbnailCache.key(e);
  const [url, setUrl] = useState<string | null | undefined>(() => cache.peek(key));
  useEffect(() => {
    setUrl(cache.peek(key));
    return cache.request(e, setUrl);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cache, key]);
  return url;
}
