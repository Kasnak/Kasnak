// @vitest-environment jsdom
// jsdom has no IndexedDB and no Web Locks: this exercises the localStorage fallback and treats
// every other session as closed.
import { beforeEach, describe, expect, it } from 'vitest';
import { createWebHost } from './host';

beforeEach(() => {
  localStorage.clear();
});

describe('web host settings', () => {
  it('stores JSON settings and clears them with null', async () => {
    const host = createWebHost();
    expect(await host.loadSetting('lang')).toBeNull();
    await host.saveSetting('lang', 'tr');
    await host.saveSetting('recent', [{ name: 'a.kas' }]);
    expect(await host.loadSetting<string>('lang')).toBe('tr');
    expect(await host.loadSetting('recent')).toEqual([{ name: 'a.kas' }]);
    await host.saveSetting('lang', null);
    expect(await host.loadSetting('lang')).toBeNull();
  });

  it('survives corrupted setting values', async () => {
    const host = createWebHost();
    localStorage.setItem('kasnak:setting:bad', '{not json');
    expect(await host.loadSetting('bad')).toBeNull();
  });
});

describe('autosave and recovery', () => {
  it('offers the autosave of a closed session once, then adopts it', async () => {
    const crashed = createWebHost();
    await crashed.autosave('Rose', new Uint8Array([1, 2, 3]));
    expect((await crashed.currentAutosave())?.bytes).toEqual(new Uint8Array([1, 2, 3]));
    // its own autosave is never offered to itself
    expect(await crashed.takeRecovery()).toBeNull();

    const next = createWebHost();
    const r = await next.takeRecovery();
    expect(r?.name).toBe('Rose');
    expect(r?.bytes).toEqual(new Uint8Array([1, 2, 3]));
    // adopted: now this session's autosave; the crashed session's record is gone
    expect((await next.currentAutosave())?.name).toBe('Rose');
    expect(Object.keys(localStorage).filter((k) => k.startsWith('kasnak:autosave:'))).toHaveLength(1);
  });

  it('never offers the autosave of a tab that is still open (Web Locks)', async () => {
    const held = new Set<string>();
    const locks = {
      request: (name: string) => {
        held.add(name);
        return new Promise<void>(() => {});
      },
      query: async () => ({ held: [...held].map((name) => ({ name })) }),
    };
    Object.defineProperty(navigator, 'locks', { value: locks, configurable: true });
    try {
      const open = createWebHost();
      await open.autosave('Open tab', new Uint8Array([1]));
      const other = createWebHost();
      expect(await other.takeRecovery()).toBeNull();
      // the first tab closes (its lock is released): now its autosave is offered
      held.delete(`kasnak-session:${open.sessionId}`);
      expect((await other.takeRecovery())?.name).toBe('Open tab');
      // adopted by `other`, which is alive: not offered to a third tab
      expect(await createWebHost().takeRecovery()).toBeNull();
    } finally {
      Reflect.deleteProperty(navigator, 'locks');
    }
  });

  it('offers the newest orphan and keeps this session autosave', async () => {
    const a = createWebHost();
    await a.autosave('Old', new Uint8Array([1]));
    await new Promise((r) => setTimeout(r, 5));
    const b = createWebHost();
    await b.autosave('New', new Uint8Array([2]));
    const me = createWebHost();
    await me.autosave('Mine', new Uint8Array([9]));
    const r = await me.takeRecovery();
    expect(r?.name).toBe('New');
    expect((await me.currentAutosave())?.name).toBe('Mine');
    expect((await me.takeRecovery())?.name).toBe('Old');
  });

  it('clearRecovery forgets this session autosave', async () => {
    const host = createWebHost();
    await host.autosave('X', new Uint8Array([7]));
    await host.clearRecovery();
    expect(await host.currentAutosave()).toBeNull();
    expect(await createWebHost().takeRecovery()).toBeNull();
  });
});

describe('per-document autosave (tabs)', () => {
  it('keeps one autosave per document key and clears them separately', async () => {
    const host = createWebHost();
    await host.autosave('A', new Uint8Array([1]), 'doc-a');
    await host.autosave('B', new Uint8Array([2]), 'doc-b');
    await host.autosave('Legacy', new Uint8Array([3]));
    expect((await host.currentAutosave('doc-a'))?.name).toBe('A');
    expect((await host.currentAutosave('doc-b'))?.name).toBe('B');
    expect((await host.currentAutosave())?.name).toBe('Legacy');
    await host.clearRecovery('doc-a');
    expect(await host.currentAutosave('doc-a')).toBeNull();
    expect((await host.currentAutosave('doc-b'))?.name).toBe('B');
  });

  it('knows a reload of this tab from another closed tab', async () => {
    sessionStorage.clear();
    const other = createWebHost();
    await other.autosave('Other tab', new Uint8Array([1]), 'a');
    sessionStorage.clear(); // a different browser tab has its own sessionStorage
    const before = createWebHost();
    await before.autosave('Mine', new Uint8Array([2]), 'b');
    const recs = await createWebHost().takeRecoveries();
    expect(Object.fromEntries(recs.map((r) => [r.name, r.reloaded]))).toEqual({ Mine: true, 'Other tab': false });
  });

  it('takeRecoveries returns every document of closed sessions, each once', async () => {
    const closed = createWebHost();
    await closed.autosave('Tab 1', new Uint8Array([1]), 'k1');
    await new Promise((r) => setTimeout(r, 2));
    await closed.autosave('Tab 2', new Uint8Array([2]), 'k2');
    await closed.autosave('Old single', new Uint8Array([3]));

    const me = createWebHost();
    const recs = await me.takeRecoveries();
    expect(recs.map((r) => r.name).sort()).toEqual(['Old single', 'Tab 1', 'Tab 2']);
    expect(recs.find((r) => r.name === 'Tab 1')?.docKey).toBe('k1');
    const legacy = recs.find((r) => r.name === 'Old single')!;
    expect(legacy.docKey).toMatch(/^recovered-/);
    // adopted by `me` (still open in a real browser): the clear calls dispose of them
    for (const r of recs) await me.clearRecovery(r.docKey);
    expect(await createWebHost().takeRecoveries()).toEqual([]);
  });
});

describe('files from the OS (launchQueue)', () => {
  it('delivers launched files to onOpenFiles, also when they arrive before the listener', async () => {
    let consumer: ((p: { files: { getFile(): Promise<File> }[] }) => void) | null = null;
    Object.defineProperty(window, 'launchQueue', {
      value: { setConsumer: (c: typeof consumer) => (consumer = c) },
      configurable: true,
    });
    try {
      const host = createWebHost();
      expect(typeof host.onOpenFiles).toBe('function');
      const file = new File([new Uint8Array([9, 8])], 'rose.dst');
      consumer!({ files: [{ getFile: async () => file }] });
      await new Promise((r) => setTimeout(r, 10));
      const got: string[] = [];
      const off = host.onOpenFiles!((files) => got.push(...files.map((f) => `${f.name}:${f.bytes.length}`)));
      expect(got).toEqual(['rose.dst:2']);
      consumer!({ files: [{ getFile: async () => new File(['x'], 'b.kas') }] });
      await new Promise((r) => setTimeout(r, 10));
      expect(got).toEqual(['rose.dst:2', 'b.kas:1']);
      off();
    } finally {
      Reflect.deleteProperty(window, 'launchQueue');
    }
    expect(createWebHost().onOpenFiles).toBeUndefined();
  });
});
