// ui-decor (K5): motifs and fill patterns (OS-09 motif run, FS-10 / FS-11 motif fill and column,
// FS-07 textured fill; D-60). Three sources, one picker:
//   built-in   – `engine.builtinMotifs()` (original Kasnak artwork with drawings for the previews);
//                an engine without the call gets the same ids from the list below, as text tiles
//   the design – `Design.motifs` (embedded, travel with the file)
//   mine       – motifs the user made, kept in the UI preferences; using one copies it into the
//                design in the same undo step, so a design never depends on this computer
// "Make motif from selection" asks the engine to normalise a run object's lines
// (`engine.motifFromObject`) and adds the result to the design (`set_motifs`) and to My motifs.

import type { Command, Design, EngineApi, KObject, Motif, MotifInfo, Path, Point } from '@kasnak/engine-api';
import { newId } from '@kasnak/engine-api';
import { flattenPath, mapPath } from '../lib/bezier';
import { cmdLabel } from '../app/labels';
import { errorMessage } from '../lib/format';
import type { Controller } from '../store/controller';
import { decorStore, MAX_MY_MOTIFS, setDecorPrefs } from './state';

export type MotifKindName = 'motif' | 'pattern';
export const BUILTIN_PREFIX = 'builtin:';

/** Built-in ids (engine `motif.rs` library: 20 motifs, 12 fill patterns). */
export const BUILTIN_MOTIF_IDS = ['leaf', 'heart', 'star', 'wave', 'scallop', 'vine', 'flower', 'arrow', 'diamond', 'meander', 'zigzag', 'crenel', 'circle', 'loop', 'tulip', 'fern', 'cross', 'snowflake', 'teardrop', 'clover'] as const;
export const BUILTIN_PATTERN_IDS = ['diamond', 'brick', 'wave', 'basket', 'scale', 'chevron', 'circle', 'cross_hatch', 'honeycomb', 'stripe', 'herringbone', 'rings'] as const;

export const isBuiltin = (id: string) => id.startsWith(BUILTIN_PREFIX);

/** One entry of a picker. `path` null = no drawing (text tile). */
export interface MotifEntry {
  id: string;
  kind: MotifKindName;
  name: string;
  path: Path | null;
  source: 'builtin' | 'design' | 'mine';
}

const cache = new WeakMap<EngineApi, Promise<MotifInfo[] | null>>();

/** The engine's built-in motifs (once per engine); null when the engine has no such call. */
export function loadBuiltinMotifs(engine: EngineApi): Promise<MotifInfo[] | null> {
  let p = cache.get(engine);
  if (!p) {
    const fn = engine.builtinMotifs;
    p = fn ? fn.call(engine).catch(() => null) : Promise.resolve(null);
    cache.set(engine, p);
  }
  return p;
}

/** Built-in entries of a kind: the engine's (with drawings) or the fallback ids. */
export function builtinEntries(list: MotifInfo[] | null, kind: MotifKindName): MotifEntry[] {
  if (list) return list.filter((m) => m.kind === kind).map((m) => ({ id: m.id, kind, name: m.name, path: m.path, source: 'builtin' as const }));
  const ids = kind === 'motif' ? BUILTIN_MOTIF_IDS : BUILTIN_PATTERN_IDS;
  return ids.map((id) => ({ id: `${BUILTIN_PREFIX}${id}`, kind, name: id, path: null, source: 'builtin' as const }));
}

/** All entries a picker of `kind` shows: the design's, mine (not already in the design), built-in. */
export function pickerEntries(design: Design | null, mine: Motif[], builtin: MotifInfo[] | null, kind: MotifKindName): MotifEntry[] {
  const inDesign = (design?.motifs ?? []).filter((m) => m.kind === kind);
  const ids = new Set(inDesign.map((m) => m.id));
  return [
    ...inDesign.map((m) => ({ id: m.id, kind, name: m.name, path: m.path, source: 'design' as const })),
    ...mine.filter((m) => m.kind === kind && !ids.has(m.id)).map((m) => ({ id: m.id, kind, name: m.name, path: m.path, source: 'mine' as const })),
    ...builtinEntries(builtin, kind),
  ];
}

/** Translated name of an entry (built-ins by id; others as named). */
export function motifName(t: (k: string, o?: Record<string, unknown>) => string, e: Pick<MotifEntry, 'id' | 'kind' | 'name'>): string {
  if (isBuiltin(e.id)) {
    const key = e.id.slice(BUILTIN_PREFIX.length);
    return t(`decor.motifNames.${e.kind}.${key}`, { defaultValue: e.name || key });
  }
  return e.name || t('decor.motif.unnamed');
}

/** Name of the motif with `id` for display (any source). */
export function motifLabel(t: (k: string, o?: Record<string, unknown>) => string, id: string, kind: MotifKindName, design: Design | null, mine: Motif[]): string {
  if (isBuiltin(id)) return motifName(t, { id, kind, name: '' });
  const m = design?.motifs?.find((x) => x.id === id) ?? mine.find((x) => x.id === id);
  return m ? motifName(t, m) : t('decor.motif.missing');
}

/**
 * SVG path data of a preview (unit coordinates): a motif repeated `repeats` times along the line
 * (x 0..repeats, y −0.7..0.7), a pattern tiled 2 × 2 (0..2).
 */
export function previewPathData(path: Path, kind: MotifKindName, repeats = 2): string {
  const lines = flattenPath(path, 0.01);
  const parts: string[] = [];
  const tiles: Point[] = kind === 'motif' ? Array.from({ length: repeats }, (_, i) => ({ x: i, y: 0 })) : [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }];
  for (const off of tiles) {
    for (const l of lines) {
      if (l.points.length < 2) continue;
      parts.push(`M${l.points.map((p) => `${(p.x + off.x).toFixed(3)} ${(p.y + off.y).toFixed(3)}`).join('L')}${l.closed ? 'Z' : ''}`);
    }
  }
  return parts.join('');
}

export function previewViewBox(kind: MotifKindName, repeats = 2): string {
  return kind === 'motif' ? `-0.1 -0.8 ${repeats + 0.2} 1.6` : '-0.05 -0.05 2.1 2.1';
}

/**
 * A motif drawing re-scaled as a fill pattern tile (FS-07): the larger extent spans 0..1 from
 * (0, 0), like the engine's `MotifKind::Pattern` normalisation.
 */
export function asPattern(m: Motif): Motif {
  const pts = flattenPath(m.path, 0.01).flatMap((l) => l.points);
  if (!pts.length) return { ...m, kind: 'pattern' };
  const minX = Math.min(...pts.map((p) => p.x));
  const minY = Math.min(...pts.map((p) => p.y));
  const ext = Math.max(Math.max(...pts.map((p) => p.x)) - minX, Math.max(...pts.map((p) => p.y)) - minY) || 1;
  return { ...m, kind: 'pattern', path: mapPath(m.path, (p) => ({ x: (p.x - minX) / ext, y: (p.y - minY) / ext })) };
}

/** Objects that can become a motif: lines and outlines (runs, satin lines, motif runs, manual or imported stitches). */
export function canMakeMotif(o: KObject): boolean {
  if (o.guide || o.shape.type === 'text') return false;
  return true;
}

/** Commands that copy a motif the design does not have yet (from My motifs) into it. */
export function ensureMotifInDesign(c: Controller, design: Design, id: string): Command[] {
  if (isBuiltin(id) || design.motifs?.some((m) => m.id === id)) return [];
  const mine = decorStore(c).getState().prefs.myMotifs.find((m) => m.id === id);
  if (!mine) return [];
  return [{ type: 'set_motifs', motifs: [...(design.motifs ?? []), structuredClone(mine)] }];
}

/** Ids of the motifs the design's objects use. */
export function usedMotifIds(design: Design): Set<string> {
  const out = new Set<string>();
  for (const o of design.objects) {
    const s = o.stitch;
    if (s.type === 'motif_run' || s.type === 'motif_fill') out.add(s.motif);
    if (s.type === 'fill' && s.texture) out.add(s.texture.pattern);
  }
  return out;
}

/**
 * "Make motif from selection" (D-60): the engine normalises the object's lines; the motif goes into
 * the design (one undo step) and into My motifs. Returns the new motif, or null (with a toast).
 */
export async function makeMotifFromSelection(c: Controller, kind: MotifKindName = 'motif'): Promise<Motif | null> {
  const s = c.store.getState();
  const id = s.selection[0];
  const obj = s.design?.objects.find((o) => o.id === id);
  const fn = c.engine.motifFromObject;
  if (!obj || !fn) return null;
  if (!canMakeMotif(obj)) {
    c.toast('info', c.t('decor.motif.cannotMake'));
    return null;
  }
  let made: Motif;
  try {
    made = await c.run(() => fn.call(c.engine, obj.id));
  } catch (e) {
    c.toast('error', c.t('decor.motif.makeFailed', { message: errorMessage(e) }));
    return null;
  }
  const base: Motif = { ...made, id: made.id && !isBuiltin(made.id) ? made.id : newId(), name: (obj.name || made.name || c.t('decor.motif.defaultName')).slice(0, 80), kind: 'motif' };
  const motif = kind === 'pattern' ? asPattern(base) : base;
  // a fresh id when the engine reuses one the design already has
  if (s.design?.motifs?.some((m) => m.id === motif.id)) motif.id = newId();
  const ok = await c.exec((d) => c.batch([{ type: 'set_motifs', motifs: [...(d.motifs ?? []), motif] }], cmdLabel(kind === 'pattern' ? 'decor.cmd.makePattern' : 'decor.cmd.makeMotif')));
  if (!ok) return null;
  const prefs = decorStore(c).getState().prefs;
  setDecorPrefs(c, { myMotifs: [motif, ...prefs.myMotifs.filter((m) => m.id !== motif.id)].slice(0, MAX_MY_MOTIFS) });
  c.toast('success', c.t(kind === 'pattern' ? 'decor.motif.madePattern' : 'decor.motif.made', { name: motif.name }));
  return motif;
}

/** Remove a motif from the design (only when no object uses it). */
export function removeDesignMotif(c: Controller, id: string): Promise<boolean> {
  return c.exec((d) => {
    if (usedMotifIds(d).has(id) || !d.motifs?.some((m) => m.id === id)) return null;
    return c.batch([{ type: 'set_motifs', motifs: d.motifs.filter((m) => m.id !== id) }], cmdLabel('decor.cmd.removeMotif'));
  });
}

/** Forget a motif of My motifs (designs that use it keep their copy). */
export function removeMyMotif(c: Controller, id: string): void {
  setDecorPrefs(c, { myMotifs: decorStore(c).getState().prefs.myMotifs.filter((m) => m.id !== id) });
}
