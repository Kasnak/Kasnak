// ui-lettering (K4) runtime glue, installed by <KasnakApp/> (callable from tests): loads the
// favourite fonts, my fonts and roster export choices, clears per-document lettering state when the
// tab changes, and frees the scratch document on unmount.

import type { Controller } from '../store/controller';
import { onLibraryRestored } from '../library/backup';
import { closeScratch } from './scratch';
import { LETTERING_SETTINGS, sanitizeFavourites, sanitizeMyFonts, sanitizeRosterExport } from './state';

export async function loadLetteringPrefs(c: Controller): Promise<void> {
  const host = c.root.host;
  const load = async (key: string): Promise<unknown> => {
    try {
      return await host.loadSetting<unknown>(key);
    } catch {
      return null;
    }
  };
  const [fav, mine, exp] = await Promise.all([load(LETTERING_SETTINGS.favourites), load(LETTERING_SETTINGS.myFonts), load(LETTERING_SETTINGS.rosterExport)]);
  const s = c.store.getState();
  c.store.setState({ lettering: { ...s.lettering, loaded: true, favourites: sanitizeFavourites(fav), myFonts: sanitizeMyFonts(mine), rosterExport: sanitizeRosterExport(exp) } });
}

export function installLettering(c: Controller): () => void {
  const store = c.store;
  const unsub = store.subscribe((s, prev) => {
    // Letter selection and the previewed name-list row belong to the document on show.
    if (s.activeTab !== prev.activeTab && (s.lettering.letterSel || s.lettering.rosterRow !== null)) {
      store.setState({ lettering: { ...s.lettering, letterSel: null, rosterRow: null } });
    }
    // A letter selection of an object that is gone or no longer selected is dropped.
    const sel = s.lettering.letterSel;
    if (sel && s.selection !== prev.selection && !(s.selection.length === 1 && s.selection[0] === sel.id)) {
      store.setState({ lettering: { ...store.getState().lettering, letterSel: null } });
    }
  });
  const unRestore = onLibraryRestored(c, (keys) => {
    if (keys.some((k) => (Object.values(LETTERING_SETTINGS) as string[]).includes(k))) void loadLetteringPrefs(c);
  });
  if (!store.getState().lettering.loaded) void loadLetteringPrefs(c);
  return () => {
    unsub();
    unRestore();
    void closeScratch(c);
  };
}
