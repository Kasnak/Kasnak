// ui-decor (K5): the decorative tools' own state — one small vanilla store per app (like the
// hooping and library stores), so a handle drag or a pin selection never re-renders the editor:
//   prefs        – the user's style library (CU-07), favourites, hidden starter styles, "My motifs"
//                  (D-60), the motifs new motif lines / fills get, the fill kind before lace mode
//                  (host setting `ui.decor`, sanitised on load)
//   drag         – the canvas handle being dragged (link, radial centre, pin) with its live value
//   selectedPin  – the pin marker chosen on the canvas (Delete removes it)
//   styleNaming  – the name being typed for "Save as style" in the style manager (function panel;
//                  ui-fixes, owner report 2026-10-26: the manager is no longer a modal dialog)

import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import type { LinkKind, LockSettings, Motif, ObjectId, Path, Point, StitchKind, Underlay } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';
import type { NewFillKind } from '../lib/newStitch';

export const DECOR_SETTING = 'ui.decor';

/** A named style in the user's library (CU-07, D-61): the `NamedStyle` shape. */
export interface UserStyle {
  id: string;
  name: string;
  stitch: StitchKind;
  underlay?: Underlay;
  locks?: LockSettings;
}

export interface DecorPrefs {
  styles: UserStyle[];
  /** Favourite style ids (starter, mine or the design's). */
  favourites: string[];
  /** Starter styles the user removed from the list. */
  hiddenStarters: string[];
  /** Motifs and fill patterns the user made (copied into a design when used). */
  myMotifs: Motif[];
  /** Motif of new motif lines / fills (OS-09, FS-10). */
  newMotifRun: string;
  newMotifFill: string;
  /** "New fills" before lace mode switched them to the lattice (SP-02). */
  lacePrevFill: NewFillKind | null;
}

export const DEFAULT_DECOR_PREFS: DecorPrefs = {
  styles: [],
  favourites: [],
  hiddenStarters: [],
  myMotifs: [],
  newMotifRun: 'builtin:leaf',
  newMotifFill: 'builtin:flower',
  lacePrevFill: null,
};

export const MAX_USER_STYLES = 200;
export const MAX_MY_MOTIFS = 100;

/** A canvas handle being dragged; the overlay draws its live value. */
export type DecorDrag =
  | { what: 'link'; tab: string; linkId: string; kind: LinkKind; sourceMove: Point | null; label: string }
  | { what: 'radial'; tab: string; id: ObjectId; centre: Point }
  | { what: 'pin'; tab: string; id: ObjectId; index: number; at: Point };

export interface DecorState {
  prefs: DecorPrefs;
  prefsLoaded: boolean;
  drag: DecorDrag | null;
  selectedPin: { tab: string; id: ObjectId; index: number } | null;
  styleNaming: string | null;
}

export function initialDecorState(): DecorState {
  return { prefs: DEFAULT_DECOR_PREFS, prefsLoaded: false, drag: null, selectedPin: null, styleNaming: null };
}

export type DecorStore = StoreApi<DecorState>;

const stores = new WeakMap<Controller, DecorStore>();

/** The decor store of an app (created on first use). */
export function decorStore(c: Controller): DecorStore {
  let s = stores.get(c);
  if (!s) {
    s = createStore<DecorState>()(() => initialDecorState());
    stores.set(c, s);
  }
  return s;
}

/** Subscribe to a slice of the decor store (strict equality). */
export function useDecor<T>(selector: (s: DecorState) => T): T {
  return useStore(decorStore(useController()), selector);
}

// ----- sanitising stored values -----------------------------------------------------------------

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const STITCH_TYPES = ['run', 'satin', 'fill', 'contour', 'applique', 'stipple', 'cross', 'open_fill', 'motif_run', 'motif_fill', 'tartan', 'ripple'];

function sanitizePath(v: unknown): Path | null {
  if (!isObj(v) || !Array.isArray(v.subpaths)) return null;
  const subpaths = [];
  for (const sp of v.subpaths.slice(0, 200)) {
    if (!isObj(sp) || !Array.isArray(sp.nodes)) continue;
    const nodes = [];
    for (const n of sp.nodes.slice(0, 20000)) {
      if (!isObj(n) || !isObj(n.p) || typeof n.p.x !== 'number' || typeof n.p.y !== 'number' || !Number.isFinite(n.p.x) || !Number.isFinite(n.p.y)) continue;
      const node: Path['subpaths'][number]['nodes'][number] = { p: { x: n.p.x, y: n.p.y }, kind: n.kind === 'smooth' || n.kind === 'symmetric' ? n.kind : 'corner' };
      for (const h of ['h_in', 'h_out'] as const) {
        const hv = n[h];
        if (isObj(hv) && typeof hv.x === 'number' && typeof hv.y === 'number' && Number.isFinite(hv.x) && Number.isFinite(hv.y)) node[h] = { x: hv.x, y: hv.y };
      }
      nodes.push(node);
    }
    if (nodes.length >= 2) subpaths.push({ nodes, closed: sp.closed === true });
  }
  return subpaths.length ? { subpaths } : null;
}

export function sanitizeMotif(v: unknown): Motif | null {
  if (!isObj(v)) return null;
  const id = typeof v.id === 'string' ? v.id.slice(0, 80) : '';
  if (!id || id.startsWith('builtin:')) return null;
  const path = sanitizePath(v.path);
  if (!path) return null;
  return { id, name: typeof v.name === 'string' ? v.name.slice(0, 80) : '', kind: v.kind === 'pattern' ? 'pattern' : 'motif', path };
}

export function sanitizeStyle(v: unknown): UserStyle | null {
  if (!isObj(v) || !isObj(v.stitch)) return null;
  const id = typeof v.id === 'string' ? v.id.slice(0, 80) : '';
  const name = typeof v.name === 'string' ? v.name.trim().slice(0, 80) : '';
  if (!id || !name || !STITCH_TYPES.includes(String(v.stitch.type))) return null;
  const out: UserStyle = { id, name, stitch: structuredClone(v.stitch) as unknown as StitchKind };
  if (isObj(v.underlay) && ['auto', 'none', 'manual'].includes(String(v.underlay.mode))) {
    if (v.underlay.mode !== 'manual' || Array.isArray(v.underlay.layers)) out.underlay = structuredClone(v.underlay) as unknown as Underlay;
  }
  if (isObj(v.locks) && typeof v.locks.tie_in === 'boolean' && typeof v.locks.tie_off === 'boolean') out.locks = structuredClone(v.locks) as unknown as LockSettings;
  return out;
}

const NEW_FILLS: NewFillKind[] = ['fill', 'satin', 'contour', 'applique', 'stipple', 'cross', 'open_fill', 'motif_fill', 'lattice', 'ripple'];

export function sanitizeDecorPrefs(v: unknown): DecorPrefs {
  if (!isObj(v)) return DEFAULT_DECOR_PREFS;
  const ids = new Set<string>();
  const styles: UserStyle[] = [];
  for (const s of Array.isArray(v.styles) ? v.styles : []) {
    const st = sanitizeStyle(s);
    if (st && !ids.has(st.id) && styles.length < MAX_USER_STYLES) {
      ids.add(st.id);
      styles.push(st);
    }
  }
  const strings = (x: unknown, max: number) => [...new Set((Array.isArray(x) ? x : []).filter((s): s is string => typeof s === 'string').map((s) => s.slice(0, 80)))].slice(0, max);
  const motifIds = new Set<string>();
  const myMotifs: Motif[] = [];
  for (const m of Array.isArray(v.myMotifs) ? v.myMotifs : []) {
    const mm = sanitizeMotif(m);
    if (mm && !motifIds.has(mm.id) && myMotifs.length < MAX_MY_MOTIFS) {
      motifIds.add(mm.id);
      myMotifs.push(mm);
    }
  }
  const motifId = (x: unknown, d: string) => (typeof x === 'string' && x.length > 0 && x.length <= 80 ? x : d);
  return {
    styles,
    favourites: strings(v.favourites, 400),
    hiddenStarters: strings(v.hiddenStarters, 100),
    myMotifs,
    newMotifRun: motifId(v.newMotifRun, DEFAULT_DECOR_PREFS.newMotifRun),
    newMotifFill: motifId(v.newMotifFill, DEFAULT_DECOR_PREFS.newMotifFill),
    lacePrevFill: NEW_FILLS.includes(v.lacePrevFill as NewFillKind) ? (v.lacePrevFill as NewFillKind) : null,
  };
}

/** Library backup (LB-09) restore: styles and motifs merged by id (the backup's win), favourites joined. */
export function mergeDecorPrefs(cur: unknown, inc: unknown): DecorPrefs {
  const a = sanitizeDecorPrefs(cur);
  const b = sanitizeDecorPrefs(inc);
  const byId = <T extends { id: string }>(x: T[], y: T[]) => [...y, ...x.filter((s) => !y.some((t) => t.id === s.id))];
  return sanitizeDecorPrefs({
    ...a,
    styles: byId(a.styles, b.styles),
    myMotifs: byId(a.myMotifs, b.myMotifs),
    favourites: [...new Set([...a.favourites, ...b.favourites])],
    hiddenStarters: [...new Set([...a.hiddenStarters, ...b.hiddenStarters])],
  });
}

/** Read the stored preferences (once per app). */
export async function loadDecorPrefs(c: Controller): Promise<void> {
  let v: unknown = null;
  try {
    v = await c.root.host.loadSetting<unknown>(DECOR_SETTING);
  } catch {
    v = null;
  }
  decorStore(c).setState({ prefs: sanitizeDecorPrefs(v), prefsLoaded: true });
}

/** Change and store the preferences. */
export function setDecorPrefs(c: Controller, patch: Partial<DecorPrefs>): void {
  const st = decorStore(c);
  const prefs = { ...st.getState().prefs, ...patch };
  st.setState({ prefs });
  void c.root.host.saveSetting(DECOR_SETTING, prefs).catch(() => undefined);
}
