// Fill brush: a stroke of the round brush becomes fill in the active thread. Areas come from the
// engine's geometry (offset = the brushed area, boolean union / subtract = the same operations as
// weld and subtract in arrange/shaping.ts, simplify = smooth outlines). One stroke = one undo step.
//
// Merging (geometry.ts `mergePlan`): paint that touches fills of the same thread becomes one shape
// with them, kept in the topmost one's place, unless an object of another thread sewn after it
// overlaps the paint (it would then cover paint that a new object on top would not): then the paint
// is a new object on top. Alt-paint subtracts the brushed area from the same-thread fills under it.

import { type Command, type GeometryApi, type KObject, type Path } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { polylinePath, transformPath } from '../lib/bezier';
import { IDENTITY_AFFINE, polylineLength, rectsIntersect } from '../lib/geometry';
import { makePathObject, nextName, objectThreads } from '../lib/objects';
import { ellipsePath } from '../lib/shapes';
import { isEmptyPath, withWorldShape } from '../arrange/shaping';
import type { Controller } from '../store/controller';
import { isBrushFill, mergePlan, strokeBox, type Stroke } from './geometry';

/** Outline tolerance of brushed fills (mm): smooth curves instead of thousands of polygon points. */
export const OUTLINE_TOL = 0.1;
/** Paint reaching this close to a fill of the same thread joins it (mm). */
const TOUCH = 0.1;

export const worldPath = (o: KObject): Path => (o.shape.type === 'path' ? transformPath(o.shape.path, o.transform ?? IDENTITY_AFFINE) : { subpaths: [] });

/** The area a stroke covers, its line grown by `r` (round ends); a dab is a circle. */
export function brushArea(g: GeometryApi, s: Stroke, r = s.r): Promise<Path> {
  const p = s.points[0];
  if (s.points.length < 2 || polylineLength(s.points) < r * 0.05) return Promise.resolve(ellipsePath({ x: p.x - r, y: p.y - r }, { x: p.x + r, y: p.y + r }));
  return g.offset(polylinePath(s.points, false), r, 'round');
}

export const overlaps = async (g: GeometryApi, a: Path, b: Path) => !isEmptyPath(await g.boolean('intersect', a, b));

/** The design changed while the geometry was computed: refuse rather than overwrite newer edits. */
export function changedMeanwhile(c: Controller, revision: number): boolean {
  if (c.store.getState().doc.revision === revision) return false;
  c.toast('info', c.t('arr.shape.changed'));
  return true;
}

export function failed(c: Controller, e: unknown): false {
  c.toast('error', c.t('errors.command', { message: e instanceof Error ? e.message : String(e) }));
  return false;
}

/** Apply one fill brush stroke (`erase`: Alt, subtract). False when nothing changed. */
export async function paintStroke(c: Controller, s: Stroke, erase: boolean): Promise<boolean> {
  const g = c.engine.geometry;
  const st = c.store.getState();
  const d = st.design;
  if (!g || !d || !s.points.length) return false;
  const rev = st.doc.revision;
  const thread = Math.min(st.activeThread, Math.max(0, d.palette.length - 1));
  const box = strokeBox({ ...s, r: s.r + TOUCH });
  const near = (o: KObject, b = box) => {
    const ob = st.bounds[o.id];
    return !ob || rectsIntersect(ob, b);
  };
  const objs = d.objects;
  try {
    if (erase) {
      const area = await brushArea(g, s);
      const cut = new Map<string, Path>();
      for (const o of objs) {
        if (!isBrushFill(o, thread) || !o.visible || !near(o)) continue;
        const w = worldPath(o);
        if (!(await overlaps(g, w, area))) continue;
        const rest = await g.boolean('subtract', w, area);
        cut.set(o.id, isEmptyPath(rest) ? rest : await g.simplify(rest, OUTLINE_TOL));
      }
      if (!cut.size) return false;
      if (changedMeanwhile(c, rev)) return false;
      return c.exec((cur) => {
        const cmds: Command[] = [];
        const gone: string[] = [];
        for (const [id, p] of cut) {
          const o = cur.objects.find((x) => x.id === id);
          if (!o) continue;
          if (isEmptyPath(p)) gone.push(id);
          else cmds.push({ type: 'update_object', object: withWorldShape(o, p) });
        }
        if (gone.length) cmds.push({ type: 'remove_objects', ids: gone });
        return c.batch(cmds, cmdLabel('brushes.cmd.erase'));
      });
    }

    const [area, touch] = await Promise.all([brushArea(g, s), brushArea(g, s, s.r + TOUCH)]);
    const cands: number[] = [];
    for (let i = 0; i < objs.length; i++) {
      const o = objs[i];
      if (isBrushFill(o, thread) && o.visible && near(o) && (await overlaps(g, worldPath(o), touch))) cands.push(i);
    }
    const outlines = new Map<number, Promise<Path>>();
    const outline = (j: number) => {
      if (!outlines.has(j)) outlines.set(j, g.outline([objs[j].id]));
      return outlines.get(j)!;
    };
    const plan = await mergePlan(
      cands,
      objs.length,
      (j) => !objs[j].guide && objectThreads(objs[j]).some((t) => t !== thread),
      async (j) => near(objs[j]) && overlaps(g, await outline(j), area),
      async (i, j) => {
        const bi = st.bounds[objs[i].id];
        return (!bi || near(objs[j], bi)) && overlaps(g, await outline(j), worldPath(objs[i]));
      },
    );
    let shape = plan.length ? touch : area;
    for (const i of plan) shape = await g.boolean('union', shape, worldPath(objs[i]));
    shape = await g.simplify(shape, OUTLINE_TOL);
    if (isEmptyPath(shape) || changedMeanwhile(c, rev)) return false;

    if (plan.length) {
      const keep = objs[plan[0]].id;
      const others = plan.slice(1).map((i) => objs[i].id);
      return c.exec(
        (cur) => {
          const o = cur.objects.find((x) => x.id === keep);
          if (!o) return null;
          const cmds: Command[] = [{ type: 'update_object', object: withWorldShape(o, shape) }];
          if (others.length) cmds.push({ type: 'remove_objects', ids: others });
          return c.batch(cmds, cmdLabel('brushes.cmd.paint'));
        },
        { select: [keep] },
      );
    }
    const obj = makePathObject(shape, thread, nextName(d, c.t('brushes.name')), c.newStitch(true));
    return c.exec(() => c.batch([{ type: 'add_object', object: obj }], cmdLabel('brushes.cmd.paint')), { select: [obj.id] });
  } catch (e) {
    return failed(c, e);
  }
}
