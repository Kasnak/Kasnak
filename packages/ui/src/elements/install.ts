// ui-elements (K4) runtime glue, installed once per <KasnakApp/> (KasnakApp.tsx): loads my elements,
// key assignments and monogram styles, reloads them after a library restore, takes element drops on
// the canvas (LB-07 drag to insert), and closes the floating panel on Esc or when the tab changes.

import type { Controller } from '../store/controller';
import { screenToWorld } from '../lib/view';
import { onLibraryRestored } from '../library/backup';
import { ELEMENT_DRAG_TYPE } from './ElementsPanel';
import { findItem, insertItem } from './insert';
import { loadElementsPrefs } from './prefs';
import { ELEMENTS_SETTINGS, elementsStore } from './state';
import { openPanel } from './actions';

export function installElements(c: Controller): () => void {
  const st = elementsStore(c);
  if (!st.getState().loaded) void loadElementsPrefs(c);
  const unRestore = onLibraryRestored(c, (keys) => {
    if (keys.some((k) => (Object.values(ELEMENTS_SETTINGS) as string[]).includes(k))) void loadElementsPrefs(c);
  });
  const unTabs = c.store.subscribe((s, prev) => {
    if (s.activeTab === prev.activeTab) return;
    const e = st.getState();
    if (e.panel || e.lastKey) {
      if (e.panel) c.cancelPreview();
      st.setState({ panel: null, lastKey: null });
    }
  });

  // Esc closes the floating panel wherever the focus is (an open menu / popover closes first).
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== 'Escape' || e.defaultPrevented || !st.getState().panel || c.store.getState().dialog) return;
    if (document.querySelector('[data-radix-popper-content-wrapper]')) return;
    e.preventDefault();
    openPanel(c, null);
  };
  window.addEventListener('keydown', onKey, true);

  // ----- drop elements on the canvas -----
  const canvasOf = (e: DragEvent): HTMLElement | null => {
    const el = e.target instanceof Element ? e.target.closest<HTMLElement>('.k-canvas') : null;
    return el && e.dataTransfer?.types.includes(ELEMENT_DRAG_TYPE) ? el : null;
  };
  let hint: HTMLElement | null = null;
  const setHint = (el: HTMLElement | null) => {
    if (hint === el) return;
    hint?.classList.remove('k-el-drop');
    hint = el;
    hint?.classList.add('k-el-drop');
  };
  const onDragOver = (e: DragEvent) => {
    if (!e.dataTransfer?.types.includes(ELEMENT_DRAG_TYPE)) return;
    const el = canvasOf(e);
    setHint(el);
    if (!el) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
  };
  const onDragLeave = (e: DragEvent) => {
    if (!e.relatedTarget || !(e.relatedTarget instanceof Element) || !e.relatedTarget.closest('.k-canvas')) setHint(null);
  };
  const onDrop = (e: DragEvent) => {
    const el = canvasOf(e);
    setHint(null);
    if (!el) return;
    e.preventDefault();
    let id = '';
    try {
      const data = JSON.parse(e.dataTransfer?.getData(ELEMENT_DRAG_TYPE) ?? '{}') as { id?: unknown };
      id = typeof data.id === 'string' ? data.id : '';
    } catch {
      id = '';
    }
    const item = id ? findItem(c, id) : undefined;
    if (!item) return;
    const rect = el.getBoundingClientRect();
    const s = c.store.getState();
    const at = Number.isFinite(e.clientX) && Number.isFinite(e.clientY) ? screenToWorld(s.view, s.viewport, { x: e.clientX - rect.left, y: e.clientY - rect.top }) : null;
    void insertItem(c, item, at);
  };
  const onDragEnd = () => setHint(null);
  window.addEventListener('dragover', onDragOver);
  window.addEventListener('dragleave', onDragLeave);
  window.addEventListener('drop', onDrop);
  window.addEventListener('dragend', onDragEnd);

  return () => {
    unRestore();
    unTabs();
    setHint(null);
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('dragover', onDragOver);
    window.removeEventListener('dragleave', onDragLeave);
    window.removeEventListener('drop', onDrop);
    window.removeEventListener('dragend', onDragEnd);
  };
}
