// ui-decor (K5) runtime glue, installed once per app by the canvas layer (DecorLayer, reference
// counted) and callable from tests: stored preferences, the pin keys (Delete removes the chosen
// pin, Esc lets it go), the chosen pin kept valid after undo / tab changes. Plus the two controller
// hooks (marked "ui-decor (K5)" in store/controller.ts): linked-copy followers on every command and
// the motif of new motif lines / fills.

import type { Command, Design, StitchKind } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { withLinkFollowers } from './links';
import { removePin } from './pins';
import { decorStore, loadDecorPrefs } from './state';

const installs = new WeakMap<Controller, { count: number; dispose: () => void }>();

function isTyping(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  if (!el?.tagName) return false;
  if (el.isContentEditable || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') return true;
  if (el.tagName !== 'INPUT') return false;
  return !['checkbox', 'radio', 'range', 'button', 'color'].includes((el as HTMLInputElement).type);
}

/** Pin keys (window, capture phase, so Delete removes the pin instead of the selected objects). */
export function installPinKeys(c: Controller): () => void {
  const st = decorStore(c);
  const onKey = (e: KeyboardEvent) => {
    const pin = st.getState().selectedPin;
    if (!pin || e.defaultPrevented || isTyping(e.target) || c.store.getState().dialog) return;
    if (pin.tab !== c.store.getState().activeTab) return;
    if ((e.key === 'Delete' || e.key === 'Backspace') && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      e.stopPropagation();
      st.setState({ selectedPin: null });
      void removePin(c, pin.id, pin.index);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      st.setState({ selectedPin: null });
    }
  };
  window.addEventListener('keydown', onKey, true);
  return () => window.removeEventListener('keydown', onKey, true);
}

/** Forget a chosen pin that no longer exists (undo, delete, another tab) and drags of other tabs. */
export function installDecorSync(c: Controller): () => void {
  const st = decorStore(c);
  return c.store.subscribe((s, prev) => {
    if (s.design === prev.design && s.activeTab === prev.activeTab && s.selection === prev.selection && s.tool === prev.tool) return;
    const d = st.getState();
    const pin = d.selectedPin;
    if (pin) {
      // Choosing objects or a tool lets the pin go (Delete then acts on the objects again).
      const o = s.design?.objects.find((x) => x.id === pin.id);
      if (pin.tab !== s.activeTab || !o?.pins?.[pin.index] || s.selection !== prev.selection || s.tool !== prev.tool) st.setState({ selectedPin: null });
    }
    if (d.drag && d.drag.tab !== s.activeTab) st.setState({ drag: null });
  });
}

/** Install the decor glue once per app (reference counted); returns the uninstaller. */
export function installDecor(c: Controller): () => void {
  const cur = installs.get(c);
  if (cur) {
    cur.count++;
  } else {
    if (!decorStore(c).getState().prefsLoaded) void loadDecorPrefs(c);
    const offs = [installPinKeys(c), installDecorSync(c)];
    installs.set(c, { count: 1, dispose: () => offs.forEach((f) => f()) });
  }
  return () => {
    const e = installs.get(c);
    if (!e) return;
    e.count--;
    if (e.count <= 0) {
      e.dispose();
      installs.delete(c);
    }
  };
}

// ----- controller hooks ---------------------------------------------------------------------------

/** Every command: keep linked copies valid (see decor/links.ts); toast when copies were unlinked. */
export function decorFollowers(c: Controller, design: Design, cmd: Command | null): Command | null {
  return withLinkFollowers(design, cmd, (count) => c.toast('info', c.t('decor.link.unlinkedEdit', { count })));
}

/** New motif lines / fills get the motif chosen in the "New lines / New fills" pickers. */
export function decorNewStitch(c: Controller, stitch: StitchKind): StitchKind {
  const prefs = decorStore(c).getState().prefs;
  // A motif of My motifs is used only once the design has its copy (the picker adds it).
  const usable = (id: string) => id.startsWith('builtin:') || !!c.store.getState().design?.motifs?.some((m) => m.id === id);
  if (stitch.type === 'motif_run' && prefs.newMotifRun && usable(prefs.newMotifRun)) return { ...stitch, motif: prefs.newMotifRun };
  if (stitch.type === 'motif_fill' && prefs.newMotifFill && usable(prefs.newMotifFill)) return { ...stitch, motif: prefs.newMotifFill };
  return stitch;
}
