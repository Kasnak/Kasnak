import { afterEach, describe, expect, it, vi } from 'vitest';
import type { HostApi, UpdateInfo, UpdatesApi } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { createActions } from './actions';
import { CHECK_EVERY_MS, checkForUpdates, installUpdate, scheduleUpdateCheck, skipUpdate, STARTUP_CHECK_DELAY_MS, UPDATE_SETTINGS } from './updates';

function fakeUpdates(found: UpdateInfo | null | Error) {
  const calls: string[] = [];
  const updates: UpdatesApi = {
    async check() {
      calls.push('check');
      if (found instanceof Error) throw found;
      return found;
    },
    async install(onProgress) {
      calls.push('install');
      onProgress?.(50, 200);
      onProgress?.(200, 200);
    },
  };
  return { updates, calls };
}

async function setup(updates: UpdatesApi | undefined, settings: Record<string, unknown> = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, ...settings } });
  (engine.host as HostApi).updates = updates;
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  return { engine, store, c };
}

const toasts = (c: Controller) => c.store.getState().toasts;

afterEach(() => vi.useRealTimers());

describe('in-app updates (D-68)', () => {
  it('offers a found update and installs it with progress', async () => {
    const f = fakeUpdates({ version: '9.9.9' });
    const { c, store } = await setup(f.updates);
    const seen: (string | null)[] = [];
    const unsub = store.subscribe((s) => seen.push(s.busy));
    await checkForUpdates(c, true);
    const notice = toasts(c).at(-1);
    expect(notice?.message).toBe('Kasnak 9.9.9 is ready to install.');
    expect(notice?.action?.label).toBe('Update now');
    notice!.action!.run();
    await vi.waitFor(() => expect(f.calls).toEqual(['check', 'install']));
    expect(seen).toContain('Downloading the update… 25 %');
    expect(seen).toContain('Installing the update: Kasnak opens again by itself.');
    unsub();
    c.dispose();
  });

  it('refuses to install over unsaved changes', async () => {
    const f = fakeUpdates({ version: '9.9.9' });
    const { c } = await setup(f.updates);
    await c.addObjects([makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 20, y: 20 }), 0, 'Square')], 'Add');
    await checkForUpdates(c, true);
    toasts(c).at(-1)!.action!.run();
    await vi.waitFor(() => expect(toasts(c).at(-1)?.message).toMatch(/^Save or close your unsaved designs first/));
    expect(f.calls).toEqual(['check']);
    c.dispose();
  });

  it('reports "up to date" and failures only when asked from the menu', async () => {
    const none = await setup(fakeUpdates(null).updates);
    await checkForUpdates(none.c, false);
    expect(toasts(none.c)).toHaveLength(0);
    await checkForUpdates(none.c, true);
    expect(toasts(none.c).at(-1)?.message).toMatch(/^Kasnak .+ is up to date\.$/);
    none.c.dispose();

    const offline = await setup(fakeUpdates(new Error('offline')).updates);
    await checkForUpdates(offline.c, false);
    expect(toasts(offline.c)).toHaveLength(0);
    await checkForUpdates(offline.c, true);
    expect(toasts(offline.c).at(-1)?.message).toBe('Could not check for updates: offline');
    offline.c.dispose();
  });

  it('a quiet check shows the button without a message, and a skipped version stays hidden', async () => {
    let version = '9.9.9';
    const updates: UpdatesApi = { check: async () => ({ version }), install: async () => undefined };
    const { c, store } = await setup(updates);
    const shown = () => store.getState().update;
    await checkForUpdates(c, false);
    expect(shown()).toBe('9.9.9');
    expect(toasts(c)).toHaveLength(0);

    skipUpdate(c, '9.9.9');
    expect(shown()).toBeNull();
    await checkForUpdates(c, false);
    expect(shown()).toBeNull();
    // Asking from the menu finds it again; so does the next version.
    await checkForUpdates(c, true);
    expect(shown()).toBe('9.9.9');
    skipUpdate(c, '9.9.9');
    version = '9.9.10';
    await checkForUpdates(c, false);
    expect(shown()).toBe('9.9.10');
    c.dispose();
  });

  it('checks at every start and every few hours unless turned off', async () => {
    const checks = async (settings: Record<string, unknown>) => {
      const f = fakeUpdates(null);
      const { c } = await setup(f.updates, settings);
      vi.useFakeTimers();
      const stop = scheduleUpdateCheck(c);
      await vi.advanceTimersByTimeAsync(STARTUP_CHECK_DELAY_MS + 10);
      const atStart = f.calls.length;
      await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS);
      const later = f.calls.length;
      stop();
      await vi.advanceTimersByTimeAsync(2 * CHECK_EVERY_MS);
      vi.useRealTimers();
      c.dispose();
      return [atStart, later, f.calls.length];
    };
    expect(await checks({})).toEqual([1, 2, 2]);
    expect(await checks({ [UPDATE_SETTINGS.auto]: false })).toEqual([0, 0, 0]);
  });

  it('shows Help ▸ Check for updates only where the host can update', async () => {
    const desktop = await setup(fakeUpdates(null).updates);
    expect(createActions(desktop.c).some((a) => a.id === 'help.updates')).toBe(true);
    desktop.c.dispose();
    const web = await setup(undefined);
    expect(createActions(web.c).some((a) => a.id === 'help.updates')).toBe(false);
    web.c.dispose();
  });
});

describe('web updates: the page reloads and nothing is lost', () => {
  const web = (install = vi.fn(async () => undefined)) => ({ install, updates: { reloads: true, check: async () => ({ version: '9.9.9' }), install } as UpdatesApi });
  const square = () => makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }), 0, 'A');

  it('keeps every open design, saved ones too, then reloads without asking', async () => {
    const w = web();
    const { engine, c } = await setup(w.updates);
    await c.addObjects([square()], 'Add');
    await c.settled();
    expect(c.anyDirty()).toBe(true);
    await c.save();
    await c.settled();
    expect(c.anyDirty()).toBe(false);
    await c.newTab();
    await c.addObjects([square()], 'Add');
    await c.settled();
    w.install.mockImplementation(async () => {
      // by the time the page reloads, both designs are stored
      expect(new Set(engine.mock.autosaves.map((a) => a.docKey)).size).toBe(2);
      expect(c.reloading).toBe(true);
      return undefined;
    });
    await installUpdate(c);
    expect(w.install).toHaveBeenCalledTimes(1);
    expect(toasts(c).some((x) => x.kind === 'warning')).toBe(false);
    c.dispose();
  });

  it('does not reload when a design could not be stored', async () => {
    const w = web();
    const { engine, store, c } = await setup(w.updates);
    await c.addObjects([square()], 'Add');
    await c.settled();
    engine.host.autosave = () => Promise.reject(new Error('quota'));
    await installUpdate(c);
    expect(w.install).not.toHaveBeenCalled();
    expect(c.reloading).toBe(false);
    expect(store.getState().busy).toBeNull();
    expect(toasts(c).at(-1)?.message).toContain('Save or close');
    c.dispose();
  });
});
