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
