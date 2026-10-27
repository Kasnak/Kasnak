// ui-decor (K5): patterned and shaped fills (D-60) — radial centre (FS-05), guide curves (FS-06),
// textured fill (FS-07), stamps (FS-08), split lines (FS-09) and two-colour blending (FS-18).
// Every value lives in `FillParams` in **shape coordinates** (before the object's transform), so
// it moves, scales and turns with the object; the canvas works in design mm, so world points are
// mapped through the inverse transform. Each change is one undo step; drags preview live.

import type { Command, DensityProfile, Design, FillParams, FillTexture, KObject, ObjectId, Path, Point, Thread } from '@kasnak/engine-api';
import { newId } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { isClosedPath, transformPath } from '../lib/bezier';
import { applyAffine, IDENTITY_AFFINE, invert } from '../lib/geometry';
import { hexToHsl, hslToHex } from './colors';
import type { Controller } from '../store/controller';

/** At most two guide curves steer a fill (the engine ignores more). */
export const MAX_GUIDE_CURVES = 2;
export const TEXTURE_SCALE_MIN = 1;
export const TEXTURE_SCALE_MAX = 100;
export const DEFAULT_TEXTURE: FillTexture = { pattern: 'builtin:diamond', scale: 8, angle_deg: 0 };

/** A closed-path fill (the kind the K5 fill options apply to). */
export function isDecorFill(o: KObject | null | undefined): o is KObject & { stitch: { type: 'fill' } & FillParams } {
  return !!o && o.stitch.type === 'fill' && o.shape.type === 'path' && isClosedPath(o.shape.path);
}

/** The single selected fill, if any. */
export function selectedFill(s: { selection: ObjectId[]; design: Design | null }): KObject | null {
  if (s.selection.length !== 1) return null;
  const o = s.design?.objects.find((x) => x.id === s.selection[0]);
  return isDecorFill(o) && !o.locked ? o : null;
}

const inverseOf = (o: KObject) => invert(o.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;

/** World → shape coordinates of `o`. */
export function toShape(o: KObject, p: Point): Point {
  return applyAffine(inverseOf(o), p);
}

/** Shape → world coordinates of `o`. */
export function toWorld(o: KObject, p: Point): Point {
  return applyAffine(o.transform ?? IDENTITY_AFFINE, p);
}

export function pathToShape(o: KObject, path: Path): Path {
  return transformPath(path, inverseOf(o));
}

export function pathToWorld(o: KObject, path: Path): Path {
  return transformPath(path, o.transform ?? IDENTITY_AFFINE);
}

/** `o` with fill field `key` set (null / [] remove it, so old designs stay unchanged). */
export function withFill<K extends 'radial_centre' | 'guide_curves' | 'texture' | 'stamps' | 'split_lines'>(o: KObject, key: K, value: FillParams[K]): KObject {
  if (o.stitch.type !== 'fill') return o;
  const stitch = { ...o.stitch } as Record<string, unknown>;
  const empty = value === null || value === undefined || (Array.isArray(value) && value.length === 0);
  if (empty) delete stitch[key];
  else stitch[key] = value;
  return { ...o, stitch: stitch as unknown as KObject['stitch'] };
}

export function fillParams(o: KObject): FillParams | null {
  return o.stitch.type === 'fill' ? o.stitch : null;
}

/** Centre of the shape's nodes (shape coordinates): where a new radial centre goes. */
export function shapeCentre(o: KObject): Point {
  if (o.shape.type !== 'path') return { x: 0, y: 0 };
  const pts = o.shape.path.subpaths.flatMap((sp) => sp.nodes.map((n) => n.p));
  if (!pts.length) return { x: 0, y: 0 };
  const xs = pts.map((p) => p.x);
  const ys = pts.map((p) => p.y);
  return { x: (Math.min(...xs) + Math.max(...xs)) / 2, y: (Math.min(...ys) + Math.max(...ys)) / 2 };
}

const label = (key: string) => cmdLabel(`decor.cmd.${key}`);

/** FS-05: radial on (centre of the shape) or off. */
export function setRadial(c: Controller, ids: ObjectId[], on: boolean): Promise<boolean> {
  return c.updateObjects(ids, (o) => (isDecorFill(o) ? withFill(o, 'radial_centre', on ? (fillParams(o)?.radial_centre ?? shapeCentre(o)) : null) : o), label(on ? 'radialOn' : 'radialOff'));
}

/** FS-05: the radial centre at world point `p` (preview or commit). */
export function radialAt(o: KObject, p: Point): KObject {
  return withFill(o, 'radial_centre', toShape(o, p));
}

/** FS-06: add a guide curve (world path); the oldest goes when there would be more than two. */
export function addGuideCurve(o: KObject, world: Path): { obj: KObject; replaced: boolean } {
  const cur = fillParams(o)?.guide_curves ?? [];
  const next = [...cur, pathToShape(o, world)];
  const replaced = next.length > MAX_GUIDE_CURVES;
  return { obj: withFill(o, 'guide_curves', next.slice(-MAX_GUIDE_CURVES)), replaced };
}

/** FS-07: the texture (null = off). */
export function setTexture(c: Controller, ids: ObjectId[], texture: FillTexture | null): Promise<boolean> {
  return c.updateObjects(ids, (o) => (isDecorFill(o) ? withFill(o, 'texture', texture) : o), label(texture ? 'texture' : 'textureOff'));
}

/** Clear one list (guides, stamps, split lines) of the fills. */
export function clearFillList(c: Controller, ids: ObjectId[], key: 'guide_curves' | 'stamps' | 'split_lines'): Promise<boolean> {
  const names = { guide_curves: 'clearGuides', stamps: 'clearStamps', split_lines: 'clearSplitLines' } as const;
  return c.updateObjects(ids, (o) => (isDecorFill(o) ? withFill(o, key, []) : o), label(names[key]));
}

/** World outlines of an object that can become a stamp (its own path when it has one). */
export function stampPathsOf(o: KObject, outlines: { points: Point[]; closed: boolean }[] | undefined): Path | null {
  if (o.shape.type === 'path') return transformPath(o.shape.path, o.transform ?? IDENTITY_AFFINE);
  if (!outlines?.length) return null;
  return {
    subpaths: outlines.filter((l) => l.points.length >= 2).map((l) => ({ closed: l.closed, nodes: l.points.map((p) => ({ p, kind: 'corner' as const })) })),
  };
}

/** FS-08: `fill` with the world path added as stamp outlines (subpath by subpath). */
export function addStamp(fill: KObject, world: Path): KObject {
  const shape = pathToShape(fill, world);
  const cur = fillParams(fill)?.stamps ?? [];
  return withFill(fill, 'stamps', [...cur, ...shape.subpaths.map((sp) => ({ subpaths: [sp] }))]);
}

/** FS-08: the commands that turn `shapeIds` into stamps of `fillId` (the shapes are removed unless `keep`). */
export function buildStampCommands(d: Design, fillId: ObjectId, stamps: { id: ObjectId; world: Path }[], keep: boolean): Command[] | null {
  const fill = d.objects.find((o) => o.id === fillId);
  if (!isDecorFill(fill) || !stamps.length) return null;
  let next: KObject = fill;
  for (const s of stamps) next = addStamp(next, s.world);
  const cmds: Command[] = [{ type: 'update_object', object: next }];
  if (!keep) cmds.push({ type: 'remove_objects', ids: stamps.map((s) => s.id) });
  return cmds;
}

/** FS-08 without dragging: the selected shapes stamp the selected fill (the last fill in the selection). */
export async function stampSelection(c: Controller, keep = false): Promise<boolean> {
  const s = c.store.getState();
  const d = s.design;
  if (!d) return false;
  const sel = d.objects.filter((o) => s.selection.includes(o.id));
  const fill = [...sel].reverse().find((o) => isDecorFill(o) && !o.locked);
  const shapes = sel.filter((o) => o !== fill && !o.locked);
  if (!fill || !shapes.length) {
    c.toast('info', c.t('decor.fill.stampHow'));
    return false;
  }
  const stamps = shapes.map((o) => ({ id: o.id, world: stampPathsOf(o, s.outlines[o.id]) })).filter((x): x is { id: ObjectId; world: Path } => !!x.world);
  return c.exec((design) => {
    const cmds = buildStampCommands(design, fill.id, stamps, keep);
    return cmds ? c.batch(cmds, label('stamp')) : null;
  }, { select: [fill.id] });
}

// ----- FS-18 two-colour blend ---------------------------------------------------------------------

const BLEND_STOPS = [0, 1 / 3, 2 / 3, 1];
/** Lightest coverage of a blend layer (1 / the engine's largest spacing factor, 4). */
const MIN_COVER = 0.25;

const round2 = (v: number) => Math.round(v * 100) / 100;

/** Density profile from coverage values at the blend stops (factor = 1 / coverage). */
function profileOf(cover: (t: number) => number): DensityProfile {
  return { stops: BLEND_STOPS.map((at) => ({ at: round2(at), factor: round2(1 / Math.max(MIN_COVER, Math.min(1, cover(at)))) })) };
}

/** Coverage (0.25..1) of a density profile at `at` (linear between stops, held outside). */
export function coverageAt(p: DensityProfile | null | undefined, at: number): number {
  if (!p?.stops.length) return 1;
  const s = [...p.stops].sort((a, b) => a.at - b.at);
  let f = s[0].factor;
  if (at >= s[s.length - 1].at) f = s[s.length - 1].factor;
  else
    for (let i = 1; i < s.length; i++)
      if (at <= s[i].at) {
        const k = s[i].at - s[i - 1].at > 1e-9 ? (at - s[i - 1].at) / (s[i].at - s[i - 1].at) : 1;
        f = s[i - 1].factor + (s[i].factor - s[i - 1].factor) * k;
        break;
      }
  return 1 / Math.max(1e-6, f);
}

/**
 * The two profiles of a blend: the base keeps its own profile (or fades from full to light), the
 * top layer is its complement, so together the area stays covered (coverage ≈ 1.25 everywhere).
 */
export function blendProfiles(base: DensityProfile | null | undefined): { base: DensityProfile; top: DensityProfile } {
  const b = base?.stops.length ? base : profileOf((t) => 1 - (1 - MIN_COVER) * t);
  return { base: b, top: profileOf((t) => 1 + MIN_COVER - coverageAt(b, t)) };
}

/** Palette slot for the top layer: the active thread when it differs, else the next used / any other slot, else a new lighter thread. */
export function blendThread(palette: Thread[], baseThread: number, active: number): { thread: number; palette: Thread[] | null } {
  if (active !== baseThread && active >= 0 && active < palette.length) return { thread: active, palette: null };
  if (palette.length > 1) return { thread: (baseThread + 1) % palette.length, palette: null };
  const t = palette[baseThread] ?? palette[0];
  const hsl = hexToHsl(t?.color ?? '#808080');
  const color = hslToHex(hsl.h, hsl.s, hsl.l > 0.5 ? hsl.l - 0.3 : hsl.l + 0.3);
  return { thread: palette.length, palette: [...palette, { color, name: color.toUpperCase() }] };
}

/** Objects a blend can be made from: fills and satins (both take a density profile). */
export function canBlend(o: KObject | undefined): boolean {
  return !!o && !o.locked && (isDecorFill(o) || o.stitch.type === 'satin');
}

/** FS-18: a second object on top with the complementary profile in another thread; one undo step. */
export async function blendTwoColours(c: Controller): Promise<ObjectId | null> {
  const s = c.store.getState();
  const d = s.design;
  const o = s.selection.length === 1 ? d?.objects.find((x) => x.id === s.selection[0]) : undefined;
  if (!d || !o || !canBlend(o)) {
    c.toast('info', c.t('decor.fill.blendHow'));
    return null;
  }
  const id = newId();
  const ok = await c.exec((design) => {
    const cur = design.objects.find((x) => x.id === o.id);
    if (!cur || (cur.stitch.type !== 'fill' && cur.stitch.type !== 'satin')) return null;
    const p = blendProfiles(cur.stitch.density_profile);
    const pick = blendThread(design.palette, cur.thread, c.store.getState().activeThread);
    const base: KObject = { ...cur, stitch: { ...cur.stitch, density_profile: p.base } as KObject['stitch'] };
    const top: KObject = { ...structuredClone(cur), id, name: c.t('decor.fill.blendName', { name: cur.name || c.t(`stitch.${cur.stitch.type}`) }), thread: pick.thread, stitch: { ...cur.stitch, density_profile: p.top } as KObject['stitch'], underlay: { mode: 'none' } };
    delete top.pins;
    delete top.entry;
    delete top.exit;
    const index = design.objects.findIndex((x) => x.id === cur.id) + 1;
    const cmds: Command[] = [];
    if (pick.palette) cmds.push({ type: 'set_palette', palette: pick.palette });
    cmds.push({ type: 'update_object', object: base }, { type: 'add_object', object: top, index });
    return c.batch(cmds, label('blend'));
  }, { select: [id] });
  if (ok) {
    reselectOnUndo(c, id, o.id);
    c.toast('success', c.t('decor.fill.blendDone'));
  }
  return ok ? id : null;
}

// ui-fn (arrange/digitize), owner report 2026-10-27: an obvious way out of the blend — "Remove blend
// layer" on either of its two objects. A blend is recognised by its shape: the layer comes right
// after the base, has the same stitch kind, shape and transform, and the complementary profile.

const sameProfile = (a: DensityProfile | null | undefined, b: DensityProfile | null | undefined) =>
  JSON.stringify((a?.stops ?? []).map((s) => [round2(s.at), round2(s.factor)])) === JSON.stringify((b?.stops ?? []).map((s) => [round2(s.at), round2(s.factor)]));

function isBlendPair(base: KObject | undefined, layer: KObject | undefined): boolean {
  if (!base || !layer || base.id === layer.id) return false;
  if ((base.stitch.type !== 'fill' && base.stitch.type !== 'satin') || layer.stitch.type !== base.stitch.type) return false;
  if (JSON.stringify(base.shape) !== JSON.stringify(layer.shape) || JSON.stringify(base.transform ?? null) !== JSON.stringify(layer.transform ?? null)) return false;
  const bp = base.stitch.density_profile;
  return !!bp?.stops.length && sameProfile(layer.stitch.density_profile, blendProfiles(bp).top);
}

/** The two-colour blend `id` belongs to (as its base or its layer), or null. */
export function blendPair(d: Design | null, id: ObjectId): { base: KObject; layer: KObject } | null {
  const i = d?.objects.findIndex((o) => o.id === id) ?? -1;
  if (!d || i < 0) return null;
  if (isBlendPair(d.objects[i], d.objects[i + 1])) return { base: d.objects[i], layer: d.objects[i + 1] };
  if (isBlendPair(d.objects[i - 1], d.objects[i])) return { base: d.objects[i - 1], layer: d.objects[i] };
  return null;
}

/** Remove the blend layer of `id`'s blend: the base gets its full density back (one undo step, Undo in the toast). */
export async function removeBlendLayer(c: Controller, id: ObjectId): Promise<boolean> {
  const pair = blendPair(c.store.getState().design, id);
  if (!pair) return false;
  const ok = await c.exec(
    (d) => {
      const cur = blendPair(d, pair.base.id);
      if (!cur || cur.layer.id !== pair.layer.id || cur.base.locked || cur.layer.locked) return null;
      // the fade a blend gives a base without its own profile goes; a profile of its own stays
      const fade = blendProfiles(null).base;
      const prof = (cur.base.stitch as { density_profile?: DensityProfile | null }).density_profile;
      const own = sameProfile(prof, fade) ? null : prof;
      const base = { ...cur.base, stitch: { ...cur.base.stitch, density_profile: own } } as KObject;
      return c.batch([{ type: 'update_object', object: base }, { type: 'remove_objects', ids: [cur.layer.id] }], cmdLabel('decor.backOut.removeBlendCmd'));
    },
    { select: [pair.base.id] },
  );
  if (ok) c.toast('success', c.t('decor.backOut.blendRemoved'), { label: c.t('menu.undo'), run: () => void c.undo() });
  return ok;
}

// ui-fn (arrange/digitize), audit: undoing the blend removes its new layer, which was the
// selection, so the selection used to end up empty. Undo selects the original object again.
const blendLayers = new WeakMap<Controller, Map<ObjectId, ObjectId>>();

/** After an undo of the blend that made `layer` from `source`, select `source` (once per app). */
function reselectOnUndo(c: Controller, layer: ObjectId, source: ObjectId): void {
  let pairs = blendLayers.get(c);
  if (!pairs) {
    const map = new Map<ObjectId, ObjectId>();
    pairs = map;
    blendLayers.set(c, map);
    c.store.subscribe((s, prev) => {
      // an undo of the blend: its label moves to Redo, the layer disappears with the selection
      if (s.design === prev.design || !s.design || !prev.design || s.selection.length || s.doc.redoLabel !== label('blend')) return;
      for (const [top, base] of map) {
        if (s.design.objects.some((o) => o.id === top) || !prev.design.objects.some((o) => o.id === top)) continue;
        if (s.design.objects.some((o) => o.id === base)) c.select([base], { exact: true });
        return;
      }
    });
  }
  pairs.set(layer, source);
}
