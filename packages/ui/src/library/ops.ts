// Library operations (LB-01 … LB-05, ui-library K3): the view (side / full), watched folders and
// scanning, opening designs in tabs (D-39), inserting a design into the current one (drag onto
// the canvas or the menu), contact sheets, CSV lists and "show in folder". Everything that talks
// to `host.library` goes through here.

import { READABLE_MACHINE_EXTENSIONS, type Design, type EngineApi, type LibraryEntry, type ObjectId, type PickedFile, type Point, type Rect } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { cmdLabel } from '../app/labels';
import { baseName, errorMessage, extension, safeFileStem } from '../lib/format';
import { centringDelta, makeClipboard, pasteCommands } from '../lib/clipboard';
import { cloneObjects } from '../lib/objects';
import { clipboardGroups, copyGroupsCommand } from '../arrange/groups';
import { csvSeparator, CSV_COLUMNS, defaultPage, isUnder, libraryCsv, VECTOR_EXTS, type CsvColumn } from './model';
import { libraryApi, libraryStore, setFilters, withBusy, type PaneMode } from './state';
import { thumbnailCache } from './thumbs';
import { askImportOptions, explainUnsupported, showImportReport } from './importOptions';

/** Machine-file extensions the editor opens (OU-02: every format the engine reads; same list as the controller's). */
export const MACHINE_EXTS = READABLE_MACHINE_EXTENSIONS;
/** At most this many designs open in tabs from one command. */
export const MAX_OPEN_AT_ONCE = 12;

// ----- the view --------------------------------------------------------------------------------------

/** Show the library (side or full view); loads the folders and scans the first time. */
export function openLibrary(c: Controller, mode?: 'side' | 'full'): void {
  const st = libraryStore(c);
  if (!libraryApi(c)) return;
  const pane = mode ?? st.getState().lastOpen;
  st.setState({ pane, lastOpen: pane });
  void ensureLoaded(c);
  void loadRecent(c);
}

export function closeLibrary(c: Controller): void {
  libraryStore(c).setState({ pane: 'closed', dragging: false });
}

export function toggleLibrary(c: Controller): void {
  if (libraryStore(c).getState().pane === 'closed') openLibrary(c);
  else closeLibrary(c);
}

export function setPane(c: Controller, pane: PaneMode): void {
  if (pane === 'closed') closeLibrary(c);
  else openLibrary(c, pane);
}

// ----- folders and scanning --------------------------------------------------------------------------

let scanSeq = 0;

/** D-73: the folder filter value that shows the recent designs instead of the watched folders. */
export const RECENT_FOLDER = '\u0000recent';

/** D-73: refresh the designs opened or saved in Kasnak (where the host keeps them). */
export async function loadRecent(c: Controller): Promise<void> {
  const lib = libraryApi(c);
  if (!lib?.recent) return;
  try {
    const recent = await lib.recent();
    libraryStore(c).setState({ recent });
  } catch {
    /* the recent list is a convenience; the folders still work */
  }
}

/** D-73: watch the folder of a recent design (no folder dialog: the user saved or opened there). */
export async function addRecentFolder(c: Controller, folder: string): Promise<void> {
  const lib = libraryApi(c);
  if (!lib?.addRecentFolder) return;
  let path: string | null;
  try {
    path = await lib.addRecentFolder(folder);
  } catch (e) {
    c.toast('error', c.t('library.errors.folder', { message: errorMessage(e) }));
    return;
  }
  if (!path) return;
  const st = libraryStore(c);
  if (!st.getState().folders.includes(path)) st.setState((s) => ({ folders: [...s.folders, path] }));
  if (st.getState().prefs.filters.folder === RECENT_FOLDER) setFilters(c, { folder: '' });
  await rescan(c, path);
}

/** Read the folders and scan once (first time the library is shown). */
export async function ensureLoaded(c: Controller): Promise<void> {
  const s = libraryStore(c).getState();
  if (s.loaded || s.scanning) return;
  await rescan(c);
}

/**
 * Scan every watched folder (or just `folder`, replacing its entries). Newer scans win; the
 * progress shows in the library header.
 */
export async function rescan(c: Controller, folder?: string): Promise<void> {
  const lib = libraryApi(c);
  if (!lib) return;
  const st = libraryStore(c);
  const seq = ++scanSeq;
  st.setState({ scanning: { done: 0, total: 0 } });
  try {
    const folders = await lib.folders();
    if (seq !== scanSeq) return;
    st.setState({ folders });
    if (!folders.length) {
      st.setState({ entries: [], loaded: true, scanning: null, selection: [] });
      return;
    }
    const found = await lib.scan(folder, (done, total) => {
      if (seq === scanSeq) st.setState({ scanning: { done, total } });
    });
    if (seq !== scanSeq) return;
    const keep = folder ? st.getState().entries.filter((e) => !isUnder(e.path, folder)) : [];
    const entries = [...keep, ...found];
    const paths = new Set(entries.map((e) => e.path));
    if (!folder) thumbnailCache(c).clear();
    st.setState((s) => ({
      entries,
      loaded: true,
      scanning: null,
      selection: s.selection.filter((p) => paths.has(p)),
      focus: s.focus && paths.has(s.focus) ? s.focus : null,
    }));
  } catch (e) {
    if (seq !== scanSeq) return;
    st.setState({ scanning: null, loaded: true });
    c.toast('error', c.t('library.errors.scan', { message: errorMessage(e) }));
  }
}

export async function addFolder(c: Controller): Promise<void> {
  const lib = libraryApi(c);
  if (!lib) return;
  let path: string | null;
  try {
    path = await lib.addFolder();
  } catch (e) {
    c.toast('error', c.t('library.errors.folder', { message: errorMessage(e) }));
    return;
  }
  if (!path) return;
  const st = libraryStore(c);
  if (!st.getState().folders.includes(path)) st.setState((s) => ({ folders: [...s.folders, path] }));
  await rescan(c, path);
}

export async function removeFolder(c: Controller, path: string): Promise<void> {
  const lib = libraryApi(c);
  if (!lib) return;
  try {
    await lib.removeFolder(path);
  } catch (e) {
    c.toast('error', c.t('library.errors.folder', { message: errorMessage(e) }));
    return;
  }
  libraryStore(c).setState((s) => ({
    folders: s.folders.filter((f) => f !== path),
    entries: s.entries.filter((e) => !isUnder(e.path, path)),
    selection: s.selection.filter((p) => !isUnder(p, path)),
    prefs: s.prefs.filters.folder === path ? { ...s.prefs, filters: { ...s.prefs.filters, folder: '' } } : s.prefs,
  }));
}

// ----- open / insert ---------------------------------------------------------------------------------

async function readFile(c: Controller, path: string): Promise<PickedFile | null> {
  const lib = libraryApi(c);
  if (!lib) return null;
  try {
    return await lib.open(path);
  } catch (e) {
    c.toast('error', c.t('errors.open', { message: errorMessage(e) }));
    return null;
  }
}

/** Open designs, each in its own tab (an untouched empty tab is reused; open files just show their tab). */
export async function openEntries(c: Controller, paths: string[]): Promise<void> {
  const list = paths.slice(0, MAX_OPEN_AT_ONCE);
  if (paths.length > list.length) c.toast('info', c.t('library.openLimit', { count: list.length }));
  // From the full view, show the editor with the design.
  const st = libraryStore(c);
  if (st.getState().pane === 'full') st.setState({ pane: 'closed' });
  for (const path of list) {
    const f = await readFile(c, path);
    if (f) await c.openPicked(f.name, f.bytes, f.path ?? path);
  }
}

interface Insertable {
  design: Design;
  bounds: Record<ObjectId, Rect>;
}

/** Read a design file into a scratch document (never a tab) and return its objects. */
async function readDesign(c: Controller, file: PickedFile): Promise<Insertable | null> {
  const ext = extension(file.name);
  const vector = VECTOR_EXTS.includes(ext);
  if (!['kas', 'svg', ...MACHINE_EXTS].includes(ext) && !(vector && c.root.importVector)) {
    if (!explainUnsupported(c, file.name, file.bytes)) c.toast('error', c.t('errors.unsupported', { name: file.name }));
    return null;
  }
  const options = MACHINE_EXTS.includes(ext) ? await askImportOptions(c, file.name, file.bytes) : undefined;
  if (options === null) return null;
  const root = c.root;
  if (!root.createDocument) return null;
  let doc: EngineApi | null = null;
  try {
    doc = await root.createDocument();
    if (ext === 'svg') await doc.importSvg(new TextDecoder().decode(file.bytes), { target_width_mm: null, center: true });
    else if (vector) await doc.importVector!(file.name, file.bytes, { target_width_mm: null, center: true });
    else {
      await doc.openFile(file.name, file.bytes, options);
      // IO-07: what the import options changed (warnings of a lenient read are never silent)
      const report = await doc.lastImportReport?.().catch(() => null);
      if (report) showImportReport(c, file.name, report, options?.thread_chart ?? null);
    }
    const [design, bounds] = await Promise.all([doc.design(), doc.objectBounds()]);
    return { design, bounds };
  } catch (e) {
    c.toast('error', c.t('errors.open', { message: errorMessage(e) }));
    return null;
  } finally {
    if (doc) await doc.closeDocument?.().catch(() => undefined);
  }
}

/**
 * Insert library designs into the current design (drag onto the canvas, or "Insert into this
 * design"): each one centred at `at` (the drop point; default the view centre), later ones a little
 * further, threads merged into the palette — one undo step per design, selected afterwards.
 */
export async function insertEntries(c: Controller, paths: string[], at?: Point | null): Promise<boolean> {
  const list = paths.slice(0, MAX_OPEN_AT_ONCE);
  if (!c.root.createDocument) {
    // Without scratch documents (single-document adapters) the file is imported like File ▸ Import.
    for (const path of list) {
      const f = await readFile(c, path);
      if (f) await c.importPicked(f.name, f.bytes);
    }
    return true;
  }
  let ok = false;
  for (let i = 0; i < list.length; i++) {
    const f = await readFile(c, list[i]);
    if (!f) continue;
    const ext = extension(f.name);
    if (ext === 'emb') {
      await c.showEmb(f.name, f.bytes);
      continue;
    }
    const read = await readDesign(c, f);
    if (!read) continue;
    if (!read.design.objects.length) {
      c.toast('info', c.t('library.nothingToInsert', { name: f.name }));
      continue;
    }
    const s = c.store.getState();
    const center = at ?? { x: s.view.centerX, y: s.view.centerY };
    const target = { x: center.x + i * 5, y: center.y + i * 5 };
    if (await insertDesign(c, read, target, baseName(f.name))) ok = true;
  }
  return ok;
}

async function insertDesign(c: Controller, read: Insertable, at: Point, name: string): Promise<boolean> {
  const d = read.design;
  const data = makeClipboard(d, d.objects, read.bounds, null);
  const groups = clipboardGroups(d, d.objects.map((o) => o.id));
  const delta = centringDelta(data, at);
  const objects = cloneObjects(data.objects, delta.x, delta.y);
  return c.exec(
    (target) => {
      const cmds = pasteCommands(target, data.threads, objects);
      const groupCmd = groups.length ? copyGroupsCommand(target, groups, data.objects.map((o) => o.id), objects.map((o) => o.id)) : null;
      return c.batch(groupCmd ? [...cmds, groupCmd] : cmds, cmdLabel('library.cmdInsert', { name }));
    },
    { select: objects.map((o) => o.id) },
  );
}

// ----- contact sheet, CSV, show in folder ---------------------------------------------------------

function locale(c: Controller): string {
  const lang = c.store.getState().language;
  try {
    const nav = globalThis.navigator?.language ?? '';
    return nav.toLowerCase().startsWith(lang) ? nav : lang;
  } catch {
    return lang;
  }
}

/** LB-04: a PDF contact sheet of the designs, saved where the user chooses. */
export async function saveContactSheet(c: Controller, paths: string[]): Promise<boolean> {
  const lib = libraryApi(c);
  if (!lib || !paths.length) return false;
  const language = c.store.getState().language === 'tr' ? 'tr' : 'en'; // the PDF speaks English or Turkish
  try {
    const pdf = await withBusy(c, c.t('library.busy.contactSheet', { count: paths.length }), () => lib.contactSheet(paths, { page: defaultPage(locale(c)), language }));
    const saved = await c.root.host.saveFile({
      title: c.t('library.contactSheet'),
      defaultName: `${safeFileStem(c.t('library.contactSheetFile'), 'Contact sheet')}.pdf`,
      filters: [{ name: 'PDF', extensions: ['pdf'] }],
      data: pdf,
    });
    if (!saved) return false;
    c.toast('success', c.t('library.saved', { name: saved.name }), revealAction(c, saved.path));
    return true;
  } catch (e) {
    c.toast('error', c.t('library.errors.contactSheet', { message: errorMessage(e) }));
    return false;
  }
}

/** LB-05: the designs as a CSV list (opens in any spreadsheet). */
export async function saveCsv(c: Controller, entries: readonly LibraryEntry[]): Promise<boolean> {
  if (!entries.length) return false;
  const language = c.store.getState().language;
  const headers = Object.fromEntries(CSV_COLUMNS.map((k) => [k, c.t(`library.csv.${k}`)])) as Record<CsvColumn, string>;
  const text = libraryCsv(entries, { headers, separator: csvSeparator(language) });
  try {
    const saved = await c.root.host.saveFile({
      title: c.t('library.csvList'),
      defaultName: `${safeFileStem(c.t('library.csvFile'), 'Designs')}.csv`,
      filters: [{ name: 'CSV', extensions: ['csv'] }],
      data: new TextEncoder().encode(text),
    });
    if (!saved) return false;
    c.toast('success', c.t('library.saved', { name: saved.name }), revealAction(c, saved.path));
    return true;
  } catch (e) {
    c.toast('error', c.t('errors.save', { message: errorMessage(e) }));
    return false;
  }
}

/** Reveal a file in the system file manager (library API, else the host's revealPath). */
export async function reveal(c: Controller, path: string): Promise<void> {
  try {
    const lib = libraryApi(c);
    if (lib) await lib.reveal(path);
    else await c.root.host.revealPath?.(path);
  } catch (e) {
    c.toast('error', c.t('library.errors.reveal', { message: errorMessage(e) }));
  }
}

/** Toast action "Show in folder" for a written file (desktop), else none. */
export function revealAction(c: Controller, path: string | undefined | null): { label: string; run: () => void } | undefined {
  if (!path || (!libraryApi(c) && !c.root.host.revealPath)) return undefined;
  return { label: c.t('library.showInFolder'), run: () => void reveal(c, path) };
}
