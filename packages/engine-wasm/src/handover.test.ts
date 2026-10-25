// HostApi.openPersonalise on the web (LT-23): hand a design to the personalisation mode in a new tab.
import { describe, expect, it } from 'vitest';
import { handoverIdOf, localQuickStore, openPersonaliseTab, personaliseUrl, takeHandover, type Handover, type HandoverStore } from './handover';
import { createWebHost } from './host';

function memoryStore(): HandoverStore & { items: Map<string, Handover> } {
  const items = new Map<string, Handover>();
  return {
    items,
    async put(h) {
      items.set(h.id, h);
    },
    async get(id) {
      return items.get(id) ?? null;
    },
    async delete(id) {
      items.delete(id);
    },
    async all() {
      return [...items.values()];
    },
  };
}

describe('personalisation handover', () => {
  it('opens the personalisation page in a new tab and stores the design under a one-time id', async () => {
    const store = memoryStore();
    store.items.set('old', { id: 'old', name: 'x', bytes: new Uint8Array(), created: 0 });
    const opened: string[] = [];
    const bytes = new Uint8Array([0x50, 0x4b, 3]);
    const id = await openPersonaliseTab(bytes, 'Team shirt', {
      store,
      quick: localQuickStore(null),
      base: 'https://kasnak.org/app/?bench#x',
      open: (u) => opened.push(u),
      now: () => 2 * 24 * 3600 * 1000,
    });
    expect(opened).toEqual([`https://kasnak.org/app/?personalise&design=${id}`]);
    expect(store.items.get(id)).toMatchObject({ name: 'Team shirt', bytes: new Uint8Array([0x50, 0x4b, 3]) });
    expect(store.items.get(id)!.bytes).not.toBe(bytes); // a copy: the editor may reuse its buffer
    expect(store.items.has('old')).toBe(false); // stale handovers are cleared
    expect(handoverIdOf(new URL(opened[0]).search)).toBe(id);
  });

  it('reports a blocked pop-up instead of losing the editor', async () => {
    await expect(openPersonaliseTab(new Uint8Array([1]), 'x', { store: memoryStore(), quick: localQuickStore(null), base: 'http://localhost/', open: () => null })).rejects.toThrow(
      /blocked the new tab/,
    );
  });

  it('the page takes the design once, waiting for the editor to finish storing it', async () => {
    const store = memoryStore();
    let ticks = 0;
    const sleep = async () => {
      if (++ticks === 3) store.items.set('d1', { id: 'd1', name: 'Rose', bytes: new Uint8Array([9]), created: 1 });
    };
    const h = await takeHandover('d1', { store, quick: localQuickStore(null), sleep, timeoutMs: 2000 });
    expect(h?.name).toBe('Rose');
    expect(store.items.has('d1')).toBe(false);
    expect(await takeHandover('d1', { store, quick: localQuickStore(null), sleep: async () => undefined, timeoutMs: 300 })).toBeNull();
  });

  it('saves designs that fit in localStorage before the tab opens', async () => {
    const data = new Map<string, string>();
    const storage = {
      get length() {
        return data.size;
      },
      key: (i: number) => [...data.keys()][i] ?? null,
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
      removeItem: (k: string) => void data.delete(k),
      clear: () => data.clear(),
    } as Storage;
    data.set('kasnak:handover:stale', JSON.stringify({ name: 'x', created: 0, b64: '' }));
    const quick = localQuickStore(storage);
    const store = memoryStore();
    let storedWhenOpened = false;
    const id = await openPersonaliseTab(new Uint8Array([7, 8, 9]), 'Rose', {
      store,
      quick,
      base: 'http://localhost/',
      open: () => {
        storedWhenOpened = [...data.keys()].some((k) => k.startsWith('kasnak:handover:') && k !== 'kasnak:handover:stale');
        return {};
      },
      now: () => 2 * 24 * 3600 * 1000,
    });
    expect(storedWhenOpened).toBe(true);
    expect(store.items.size).toBe(0); // IndexedDB not needed
    expect(data.has('kasnak:handover:stale')).toBe(false);
    const h = await takeHandover(id, { store, quick, timeoutMs: 0 });
    expect(h).toMatchObject({ id, name: 'Rose', bytes: new Uint8Array([7, 8, 9]) });
    expect(data.size).toBe(0);
  });

  it('urls and ids', () => {
    expect(personaliseUrl('http://127.0.0.1:5199/', 'a b')).toBe('http://127.0.0.1:5199/?personalise&design=a%20b');
    expect(handoverIdOf('?personalise')).toBeNull();
    expect(handoverIdOf('?personalise&design=')).toBeNull();
  });

  it('the web host offers openPersonalise', () => {
    expect(typeof createWebHost().openPersonalise).toBe('function');
  });
});
