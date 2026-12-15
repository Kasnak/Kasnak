// D-68: in-app updates (desktop; the web edition has the same button and reloads the page instead). Help ▸ Check for updates…, and a quiet check at start and every
// few hours (Settings can turn it off); a found update shows a button in the top bar (D-104).
// Installing downloads the signed update and Kasnak restarts as the new version (Windows: only the
// program files are swapped, no setup window); it is refused while a design has unsaved changes, so
// nothing is lost.

import type { Controller } from '../store/controller';
import { errorMessage } from '../lib/format';
import { shownBuild } from './buildInfo';

export const UPDATE_SETTINGS = { auto: 'updates.auto', skip: 'updates.skip' } as const;

/** Kasnak often stays open for days, so the quiet check repeats. */
export const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;
const RELEASES = 'https://github.com/Kasnak/Kasnak/releases/tag/v';
/** The start-up check waits so it never slows the first screen. */
export const STARTUP_CHECK_DELAY_MS = 8000;
/** An update notice stays longer than an ordinary toast. */
const NOTICE_MS = 20000;

/**
 * Ask the update feed; a found update shows the top bar button. `manual` (Help menu) also reports
 * the result, and finds a skipped version again.
 */
export async function checkForUpdates(c: Controller, manual: boolean): Promise<void> {
  const host = c.root.host;
  if (!host.updates) return;
  try {
    const found = await host.updates.check();
    const skipped = !!found && !manual && (await host.loadSetting<string>(UPDATE_SETTINGS.skip).catch(() => null)) === found.version;
    if (!skipped) c.store.setState({ update: found?.version ?? null });
    if (found && manual) {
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
  c.store.setState({ busy: c.t(updates.reloads ? 'updates.reloading' : 'updates.downloading') });
  // Web: every open design is kept and comes back after the reload. Desktop: nothing may be unsaved.
  if (updates.reloads ? !(await c.autosave(true)) : c.anyDirty()) {
    c.store.setState({ busy: null });
    c.toast('warning', c.t('updates.saveFirst'));
    return;
  }
  c.reloading = !!updates.reloads;
  try {
    await updates.install((done, total) => {
      if (updates.reloads) return;
      const busy = !total ? c.t('updates.downloading') : done >= total ? c.t('updates.installing') : c.t('updates.downloadingPct', { pct: Math.floor((done / total) * 100) });
      c.store.setState({ busy });
    });
    // Kasnak is restarting as the new version by now.
  } catch (e) {
    c.reloading = false;
    c.store.setState({ busy: null });
    c.toast('error', c.t('updates.failed', { message: errorMessage(e) }));
  }
}

/** The release page: what changed, and the installers. */
export function showReleaseNotes(c: Controller, version: string): void {
  void c.root.host.openUrl(RELEASES + version).catch(() => undefined);
}

/** Hide the button until a newer version is out. */
export function skipUpdate(c: Controller, version: string): void {
  c.store.setState({ update: null });
  void c.root.host.saveSetting(UPDATE_SETTINGS.skip, version).catch(() => undefined);
}

/** The quiet check at start and every few hours, unless turned off. Returns the cancel function. */
export function scheduleUpdateCheck(c: Controller): () => void {
  const host = c.root.host;
  if (!host.updates) return () => undefined;
  const check = async () => {
    // Read each time: the switch in Settings works without a restart.
    const auto = await host.loadSetting<boolean>(UPDATE_SETTINGS.auto).catch(() => null);
    if (auto !== false) await checkForUpdates(c, false);
  };
  const first = setTimeout(() => void check(), STARTUP_CHECK_DELAY_MS);
  const repeat = setInterval(() => void check(), CHECK_EVERY_MS);
  return () => {
    clearTimeout(first);
    clearInterval(repeat);
  };
}
