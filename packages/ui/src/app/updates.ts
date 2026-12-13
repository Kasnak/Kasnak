// D-68: in-app updates (desktop). Help ▸ Check for updates…, and a quiet check once a day at
// start (Settings can turn it off). Installing downloads the signed update and Kasnak restarts as
// the new version (Windows: only the program files are swapped, no setup window); it is refused
// while a design has unsaved changes, so nothing is lost.

import type { Controller } from '../store/controller';
import { errorMessage } from '../lib/format';
import { shownBuild } from './buildInfo';

export const UPDATE_SETTINGS = { auto: 'updates.auto', lastCheck: 'updates.lastCheck' } as const;

const DAY_MS = 24 * 60 * 60 * 1000;
/** The start-up check waits so it never slows the first screen. */
export const STARTUP_CHECK_DELAY_MS = 8000;
/** An update notice stays longer than an ordinary toast. */
const NOTICE_MS = 20000;

/** Ask the update feed. `manual` (Help menu) also reports "up to date" and failures. */
export async function checkForUpdates(c: Controller, manual: boolean): Promise<void> {
  const host = c.root.host;
  if (!host.updates) return;
  try {
    const found = await host.updates.check();
    void host.saveSetting(UPDATE_SETTINGS.lastCheck, Date.now()).catch(() => undefined);
    if (found) {
      c.toast('info', c.t('updates.available', { version: found.version }), { label: c.t('updates.install'), run: () => void installUpdate(c) }, NOTICE_MS);
    } else if (manual) {
      c.toast('success', c.t('updates.upToDate', { version: shownBuild(host).version }));
    }
  } catch (e) {
    if (manual) c.toast('warning', c.t('updates.checkFailed', { message: errorMessage(e) }));
  }
}

/** Download, verify and install the update found by the last check. */
export async function installUpdate(c: Controller): Promise<void> {
  const updates = c.root.host.updates;
  if (!updates) return;
  if (c.anyDirty()) {
    c.toast('warning', c.t('updates.saveFirst'));
    return;
  }
  c.store.setState({ busy: c.t('updates.downloading') });
  try {
    await updates.install((done, total) => {
      const busy = !total ? c.t('updates.downloading') : done >= total ? c.t('updates.installing') : c.t('updates.downloadingPct', { pct: Math.floor((done / total) * 100) });
      c.store.setState({ busy });
    });
    // Kasnak is restarting as the new version by now.
  } catch (e) {
    c.store.setState({ busy: null });
    c.toast('error', c.t('updates.failed', { message: errorMessage(e) }));
  }
}

/** The quiet start-up check: at most once a day, unless turned off. Returns the cancel function. */
export function scheduleUpdateCheck(c: Controller): () => void {
  const host = c.root.host;
  if (!host.updates) return () => undefined;
  const timer = setTimeout(() => {
    void (async () => {
      const [auto, last] = await Promise.all([
        host.loadSetting<boolean>(UPDATE_SETTINGS.auto).catch(() => null),
        host.loadSetting<number>(UPDATE_SETTINGS.lastCheck).catch(() => null),
      ]);
      if (auto === false) return;
      if (typeof last === 'number' && Date.now() - last < DAY_MS && Date.now() >= last) return;
      await checkForUpdates(c, false);
    })();
  }, STARTUP_CHECK_DELAY_MS);
  return () => clearTimeout(timer);
}
