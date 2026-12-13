// Shape builder: the regions of the overlap arrangement of some closed shapes (every piece of area
// covered by the same set of shapes, one per island) and the edit that merges or removes some of
// them. All geometry goes through the engine's polygon booleans (`EngineApi.geometry`).
//
//   merge  – the picked regions become one shape with the stitch settings and thread of the shape
//            on top at the first picked region; their area leaves every shape that covered it.
//            One picked region = that region becomes a shape of its own.
//   remove – the picked regions' area leaves every shape that covered it.
// Shapes left empty are removed; the others keep their objects (and settings). One undo step.

import { newId, type Command, type GeometryApi, type KObject, type ObjectId, type Path, type Point, type Rect } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { flattenSubPath, transformPath } from '../lib/bezier';
import { pointInPolygon, rectsIntersect } from '../lib/geometry';
import { isEmptyPath, isShapeObject, withWorldShape } from '../arrange/shaping';
import type { Controller } from '../store/controller';

/** shortcut: the arrangement is built from pairwise booleans; above this many shapes it gets slow (upgrade: one engine call). */
export const MAX_BUILDER_SHAPES = 12;

export interface Shape {
  id: ObjectId;
  /** World outline. */
  path: Path;
}

export interface Region {
  path: Path;
  /** Shapes covering it, in sewing order (the last one is on top). */
  ids: ObjectId[];
  /** Flattened rings (hit testing, even-odd). */
  rings: Point[][];
  box: Rect;
}

function boxOf(rings: Point[][]): Rect {
  const pts = rings.flat();
  return {
    min: { x: Math.min(...pts.map((p) => p.x)), y: Math.min(...pts.map((p) => p.y)) },
    max: { x: Math.max(...pts.map((p) => p.x)), y: Math.max(...pts.map((p) => p.y)) },
  };
}

const ringsOf = (path: Path) => path.subpaths.map((sp) => flattenSubPath(sp, 0.05).points).filter((r) => r.length >= 3);

/** The world outline of a shape object (columns through the engine's outline). */
export async function worldShape(g: GeometryApi, o: KObject): Promise<Path> {
  if (o.shape.type === 'path') return o.transform ? transformPath(o.shape.path, o.transform) : o.shape.path;
  return g.outline([o.id]);
}

/** The selected, unlocked, visible closed shapes (sewing order). */
export function builderObjects(design: { objects: KObject[] } | null, selection: ObjectId[]): KObject[] {
  const sel = new Set(selection);
  return design?.objects.filter((o) => sel.has(o.id) && !o.locked && o.visible && isShapeObject(o)) ?? [];
}

/**
 * Regions of the arrangement of `shapes` (sewing order): every island of area covered by the same
 * set of shapes. Built one shape at a time: each existing region splits into the part inside the
 * new shape and the part outside, and the new shape's uncovered rest is added.
 */
export async function overlapRegions(g: GeometryApi, shapes: Shape[]): Promise<Region[]> {
  let regions: { path: Path; ids: ObjectId[] }[] = [];
  for (const s of shapes) {
    const sBox = boxOf(ringsOf(s.path));
    const next: { path: Path; ids: ObjectId[] }[] = [];
    let rest = s.path;
    for (const r of regions) {
      if (!rectsIntersect(boxOf(ringsOf(r.path)), sBox)) {
        next.push(r);
        continue;
      }
      const inside = await g.boolean('intersect', r.path, s.path);
      if (isEmptyPath(inside)) {
        next.push(r);
        continue;
      }
      next.push({ path: inside, ids: [...r.ids, s.id] });
      const outside = await g.boolean('subtract', r.path, s.path);
      if (!isEmptyPath(outside)) next.push({ path: outside, ids: r.ids });
      rest = isEmptyPath(rest) ? rest : await g.boolean('subtract', rest, r.path);
    }
    if (!isEmptyPath(rest)) next.push({ path: rest, ids: [s.id] });
    regions = next;
  }
  const out: Region[] = [];
  for (const r of regions) {
    const islands = r.path.subpaths.length > 1 ? await g.breakApart(r.path) : [r.path];
    for (const path of islands) {
      const rings = ringsOf(path);
      if (rings.length) out.push({ path, ids: r.ids, rings, box: boxOf(rings) });
    }
  }
  return out;
}

/** Index of the region under `p` (world), or -1. */
export function regionAt(regions: Region[], p: Point): number {
  return regions.findIndex((r) => {
    if (p.x < r.box.min.x || p.x > r.box.max.x || p.y < r.box.min.y || p.y > r.box.max.y) return false;
    return r.rings.reduce((n, ring) => n + (pointInPolygon(p, ring) ? 1 : 0), 0) % 2 === 1;
  });
}

/**
 * The commands of a shape-builder edit (see the file comment) and the objects to select after it,
 * or null when nothing changes. `shapes` are the world outlines the regions were built from.
 */
export async function planBuild(
  g: GeometryApi,
  objects: KObject[],
  shapes: Shape[],
  regions: Region[],
  picked: number[],
  mode: 'merge' | 'remove',
): Promise<{ cmds: Command[]; select: ObjectId[] } | null> {
  const regs = [...new Set(picked)].map((i) => regions[i]).filter(Boolean);
  if (!regs.length) return null;
  let area = regs[0].path;
  for (const r of regs.slice(1)) area = await g.boolean('union', area, r.path);
  if (isEmptyPath(area)) return null;
  const byId = new Map(objects.map((o) => [o.id, o]));
  const world = new Map(shapes.map((s) => [s.id, s.path]));
  const affected = shapes.map((s) => s.id).filter((id) => regs.some((r) => r.ids.includes(id)));
  const source = byId.get(regs[0].ids[regs[0].ids.length - 1]);
  const cmds: Command[] = [];
  const gone: ObjectId[] = [];
  const select: ObjectId[] = [];
  let reused = false;
  for (const id of affected) {
    const o = byId.get(id);
    const w = world.get(id);
    if (!o || !w) continue;
    const rest = await g.boolean('subtract', w, area);
    if (!isEmptyPath(rest)) {
      cmds.push({ type: 'update_object', object: withWorldShape(o, rest) });
      select.push(id);
    } else if (mode === 'merge' && id === source?.id) {
      // the source is used up: it becomes the merged shape (keeps its id and place in the order)
      cmds.push({ type: 'update_object', object: withWorldShape(o, area) });
      select.push(id);
      reused = true;
    } else gone.push(id);
  }
  if (mode === 'merge' && source && !reused) {
    const piece: KObject = { ...withWorldShape(structuredClone(source), area), id: newId() };
    delete piece.entry;
    delete piece.exit;
    delete piece.angle_lines;
    const index = objects.findIndex((o) => o.id === source.id);
    cmds.push({ type: 'add_object', object: piece, index: index + 1 });
    select.push(piece.id);
  }
  if (gone.length) cmds.push({ type: 'remove_objects', ids: gone });
  // unaffected shapes stay selected so the next edit can follow
  for (const s of shapes) if (!affected.includes(s.id)) select.push(s.id);
  return cmds.length ? { cmds, select } : null;
}

/** Apply a planned edit as one undo step (refused when the design changed meanwhile). */
export async function applyBuild(c: Controller, revision: number, plan: { cmds: Command[]; select: ObjectId[] }, mode: 'merge' | 'remove'): Promise<boolean> {
  if (c.store.getState().doc.revision !== revision) {
    c.toast('info', c.t('arr.shape.changed'));
    return false;
  }
  // add_object indices refer to the order before the edit: add first, update, remove last
  const order = (x: Command) => (x.type === 'add_object' ? 0 : x.type === 'update_object' ? 1 : 2);
  const cmds = [...plan.cmds].sort((a, b) => order(a) - order(b));
  return c.exec(() => c.batch(cmds, cmdLabel(mode === 'merge' ? 'builders.cmd.merge' : 'builders.cmd.remove')), { select: plan.select });
}
