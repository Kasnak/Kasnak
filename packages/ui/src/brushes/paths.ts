// Smooth brush, path eraser and join brush: a stroke changes the selected path objects (with nothing
// selected: the unlocked path objects under the brush). One stroke = one undo step.
//
// Path eraser on a fill (an area): the brushed area is cut out as a notch, the shape stays a fill.
// On a line, or on a closed outline sewn as a line (run, satin border): the brushed part is cut
// away and the rest stays as open pieces in the same object (the join brush joins them again).

import type { Command, KObject, Path, SubPath } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { isClosedPath, polylinePath } from '../lib/bezier';
import { rectsIntersect } from '../lib/geometry';
import { isEmptyPath, withWorldShape } from '../arrange/shaping';
import type { Controller } from '../store/controller';
import { brushArea, changedMeanwhile, failed, OUTLINE_TOL, overlaps, worldPath } from './fill';
import { applySmooth, closeSubPathAtEnds, eraseLines, isAreaObject, joinSubPaths, openEnds, pickEnds, smoothedSection, smoothPlan, strokeBox, type Stroke } from './geometry';

/** The path objects a stroke works on: the selected ones, or with nothing selected, those under the brush. */
function brushTargets(c: Controller, s: Stroke, filter: (o: KObject) => boolean = () => true): KObject[] {
  const st = c.store.getState();
  const objs = st.design?.objects.filter((o) => o.shape.type === 'path' && !o.locked && o.visible && !o.envelope && filter(o)) ?? [];
  const sel = new Set(st.selection);
  if (sel.size) return objs.filter((o) => sel.has(o.id));
  const box = strokeBox(s);
  return objs.filter((o) => !!st.bounds[o.id] && rectsIntersect(st.bounds[o.id], box));
}

const nothing = (c: Controller, key = 'brushes.nothing'): false => {
  c.toast('info', c.t(key));
  return false;
};

/** Write world paths back (empty = remove the object), one labelled undo step. */
function commit(c: Controller, paths: Map<string, Path>, label: string, rev: number, mutate: (o: KObject) => KObject = (o) => o, select?: string[]): Promise<boolean> {
  if (!paths.size) return Promise.resolve(nothing(c));
  if (changedMeanwhile(c, rev)) return Promise.resolve(false);
  return c.exec(
    (d) => {
      const cmds: Command[] = [];
      const gone: string[] = [];
      for (const [id, p] of paths) {
        const o = d.objects.find((x) => x.id === id);
        if (!o) continue;
        if (isEmptyPath(p)) gone.push(id);
        else cmds.push({ type: 'update_object', object: mutate(withWorldShape(o, p)) });
      }
      if (gone.length) cmds.push({ type: 'remove_objects', ids: gone });
      return c.batch(cmds, cmdLabel(label));
    },
    select ? { select } : {},
  );
}

/** Smooth brush: the brushed stretches without wobble shorter than about `tolerance` mm, refitted (corners kept). */
export async function smoothStroke(c: Controller, s: Stroke, tolerance: number): Promise<boolean> {
  const g = c.engine.geometry;
  if (!g) return false;
  const rev = c.store.getState().doc.revision;
  const out = new Map<string, Path>();
  let found = false;
  try {
    for (const o of brushTargets(c, s)) {
      const world = worldPath(o);
      let changed = false;
      const subpaths: SubPath[] = [];
      for (const sp of world.subpaths) {
        const plan = smoothPlan(sp, s);
        let next: SubPath | undefined;
        found ||= !!plan;
        if (plan) {
          // average the wobble out, then fit curves to what is left (fewer nodes, corners kept)
          const fit = async ([a, b]: [number, number]) => (await g.simplify(polylinePath(smoothedSection(plan.nodes, a, b, tolerance), false), tolerance)).subpaths[0]?.nodes ?? null;
          next = applySmooth(plan, await Promise.all(plan.sections.map(fit)));
        }
        const better = !!next && next.nodes.length < sp.nodes.length;
        changed ||= better;
        subpaths.push(better ? next! : sp);
      }
      if (changed) out.set(o.id, { subpaths });
    }
  } catch (e) {
    return failed(c, e);
  }
  // brushed, but nothing got simpler: say how to smooth more
  if (found && !out.size) return nothing(c, 'brushes.noSmoother');
  return commit(c, out, 'brushes.cmd.smooth', rev);
}

/** Path eraser: cut the brushed part out of lines (open ends stay), a notch out of fills. */
export async function eraseStroke(c: Controller, s: Stroke): Promise<boolean> {
  const g = c.engine.geometry;
  if (!g) return false;
  const rev = c.store.getState().doc.revision;
  const out = new Map<string, Path>();
  try {
    let area: Path | null = null;
    for (const o of brushTargets(c, s)) {
      const world = worldPath(o);
      if (!isAreaObject(o)) {
        const cut = eraseLines(world, s);
        if (cut) out.set(o.id, cut);
        continue;
      }
      area ??= await brushArea(g, s);
      if (!(await overlaps(g, world, area))) continue;
      const rest = await g.boolean('subtract', world, area);
      out.set(o.id, isEmptyPath(rest) ? rest : await g.simplify(rest, OUTLINE_TOL));
    }
  } catch (e) {
    return failed(c, e);
  }
  // as the knife: start / end points of the old shape no longer apply
  return commit(c, out, 'brushes.cmd.cut', rev, (o) => {
    const x = { ...o };
    delete x.entry;
    delete x.exit;
    return x;
  });
}

const hasOpenLine = (o: KObject) => o.shape.type === 'path' && o.shape.path.subpaths.some((sp) => !sp.closed && sp.nodes.length >= 2);

/** Join brush: join the two open ends the stroke scrubs between (one line's two ends: close it). */
export async function joinStroke(c: Controller, s: Stroke): Promise<boolean> {
  const rev = c.store.getState().doc.revision;
  const targets = brushTargets(c, s, hasOpenLine);
  const worlds = new Map(targets.map((o) => [o.id, worldPath(o)]));
  const pick = pickEnds(
    targets.flatMap((o) => openEnds(o.id, worlds.get(o.id)!)),
    s,
  );
  if (!pick) return nothing(c, 'brushes.noEnds');
  const [a, b] = pick;
  const pa = worlds.get(a.id)!.subpaths;
  const out = new Map<string, Path>();
  let label = 'draw.cmd.join';
  if (a.id === b.id && a.sp === b.sp) {
    const closed = closeSubPathAtEnds(pa[a.sp]);
    if (!closed) return nothing(c, 'brushes.noEnds');
    out.set(a.id, { subpaths: pa.map((sp, i) => (i === a.sp ? closed : sp)) });
    label = 'draw.cmd.close';
  } else {
    const pb = worlds.get(b.id)!.subpaths;
    const joined = joinSubPaths(pa[a.sp], a.atStart, pb[b.sp], b.atStart);
    out.set(a.id, { subpaths: pa.flatMap((sp, i) => (i === a.sp ? [joined] : a.id === b.id && i === b.sp ? [] : [sp])) });
    if (a.id !== b.id) out.set(b.id, { subpaths: pb.filter((_, i) => i !== b.sp) });
  }
  // a satin line closed into a loop stays a border (as Close path does)
  const border = (o: KObject): KObject =>
    o.stitch.type === 'satin' && o.shape.type === 'path' && isClosedPath(o.shape.path) ? { ...o, stitch: { ...o.stitch, centre_line: true } } : o;
  return commit(c, out, label, rev, border, [a.id]);
}
