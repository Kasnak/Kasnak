// Runtime glue of the ui-library (K3) features, installed once per <KasnakApp/> (KasnakApp.tsx):
// the controller hooks for machine-file import options (IO-07) and PDF / AI import (IO-02), the
// remembered library view, and dropping library designs onto the canvas (LB-01 drag to insert).

import type { Controller } from '../store/controller';
import { screenToWorld } from '../lib/view';
import { VECTOR_EXTS } from './model';
import { askImportOptions, explainUnsupported, loadImportPrefs, rememberImport } from './importOptions';
import { insertEntries } from './ops';
import { LIBRARY_PREFS_SETTING, libraryApi, libraryStore, loadSettingSafe, sanitizeLibraryPrefs } from './state';
import { loadTemplates } from './templates';

/** Drag data type of library tiles: JSON `{ paths: string[] }`. */
export const LIBRARY_DRAG_TYPE = 'application/x-kasnak-library';

export function installLibrary(c: Controller): () => void {
  let disposed = false;
  c.libraryHooks = {
    importOptions: (name, bytes) => askImportOptions(c, name, bytes),
    opened: (engine, name, bytes, options, asTab) => rememberImport(c, engine, name, bytes, options, asTab),
    explainUnsupported: (name, bytes) => explainUnsupported(c, name, bytes),
    vectorExts: () => (typeof c.root.importVector === 'function' ? VECTOR_EXTS : []),
    openVector: (name, bytes, replace) => c.openDialog({ kind: 'library', dialog: { type: 'vector', name, bytes, replace } }),
  };

  void loadImportPrefs(c);
  void loadTemplates(c);
  if (libraryApi(c)) {
    void loadSettingSafe<unknown>(c, LIBRARY_PREFS_SETTING).then((v) => {
      if (!disposed && v !== null) libraryStore(c).setState({ prefs: sanitizeLibraryPrefs(v) });
    });
  }

  // ----- drop library designs on the canvas -----
  const canvasOf = (e: DragEvent): HTMLElement | null => {
    const el = e.target instanceof Element ? e.target.closest<HTMLElement>('.k-canvas') : null;
    return el && e.dataTransfer?.types.includes(LIBRARY_DRAG_TYPE) ? el : null;
  };
  let hint: HTMLElement | null = null;
  const setHint = (el: HTMLElement | null) => {
    if (hint === el) return;
    hint?.classList.remove('k-lib-drop');
    hint = el;
    hint?.classList.add('k-lib-drop');
  };
  const onDragOver = (e: DragEvent) => {
    const el = canvasOf(e);
    setHint(el);
    if (!el) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
  };
  const onDragLeave = (e: DragEvent) => {
    if (!e.relatedTarget || !(e.relatedTarget instanceof Element) || !e.relatedTarget.closest('.k-canvas')) setHint(null);
  };
  const onDrop = (e: DragEvent) => {
    const el = canvasOf(e);
    setHint(null);
    libraryStore(c).setState({ dragging: false });
    if (!el) return;
    e.preventDefault();
    let paths: string[] = [];
    try {
      const data = JSON.parse(e.dataTransfer?.getData(LIBRARY_DRAG_TYPE) ?? '{}') as { paths?: unknown };
      paths = Array.isArray(data.paths) ? data.paths.filter((p): p is string => typeof p === 'string') : [];
    } catch {
      paths = [];
    }
    if (!paths.length) return;
    const rect = el.getBoundingClientRect();
    const s = c.store.getState();
    const at = Number.isFinite(e.clientX) && Number.isFinite(e.clientY) ? screenToWorld(s.view, s.viewport, { x: e.clientX - rect.left, y: e.clientY - rect.top }) : null;
    void insertEntries(c, paths, at);
  };
  const onDragEnd = () => {
    setHint(null);
    libraryStore(c).setState({ dragging: false });
  };
  window.addEventListener('dragover', onDragOver);
  window.addEventListener('dragleave', onDragLeave);
  window.addEventListener('drop', onDrop);
  window.addEventListener('dragend', onDragEnd);

  return () => {
    disposed = true;
    setHint(null);
    window.removeEventListener('dragover', onDragOver);
    window.removeEventListener('dragleave', onDragLeave);
    window.removeEventListener('drop', onDrop);
    window.removeEventListener('dragend', onDragEnd);
    if (c.libraryHooks?.importOptions) c.libraryHooks = null;
  };
}
