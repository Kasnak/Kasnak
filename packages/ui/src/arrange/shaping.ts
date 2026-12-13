// Shaping commands of wave K1 (ui-arrange). Geometry comes from the optional, pure
// `EngineApi.geometry` (D-46; the commands are hidden when the adapter lacks it), except the
// "pure path data" ones (combine, close path, remove holes, fill a hole exactly). Results are
// applied as ordinary commands: one labelled batch = one undo step. Merging commands keep the
// top object (last in sewing order): its id, place in the order, group and stitch settings.
//
//   AR-09 weld · AR-10 subtract (front from back / back from front) · AR-11 intersect ·
//   AR-12 divide (overlap) · AR-13 combine · AR-14 break apart · AR-16 outline / offset ·
//   IN-14 close path · IN-15 simplify · IN-16 remove holes / fill a hole · FS-16 knockdown.

import {
  defaultStitch,
  knockdownParams,
  newId,
  newObject,
  type Affine,
  type Command,
  type Design,
  type GeometryApi,
  type KObject,
  type ObjectId,
  type Path,
  type PathNode,
  type StitchKind,
  type SubPath,
} from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { flattenSubPath, isClosedPath, mapPath, transformPath } from '../lib/bezier';
import { hexDistance } from '../lib/color';
import { applyAffine, invert, pointInPolygon } from '../lib/geometry';
import { borderThread, switchStitch } from '../lib/objects';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { joinGroupCommand } from './groups';

// ----- helpers ------------------------------------------------------------------------------------------

export const geometryOf = (c: Controller): GeometryApi | null => c.engine.geometry ?? null;

/** A shape booleans work on: a closed path or a satin column (text joins in wave K4). */
export function isShapeObject(o: KObject): boolean {
  if (o.shape.type === 'column') return true;
  return o.shape.type === 'path' && isClosedPath(o.shape.path);
}

export function isEmptyPath(p: Path | null | undefined): boolean {
  return !p || !p.subpaths.some((sp) => sp.nodes.length >= (sp.closed ? 3 : 2));
}

export function nodeCount(p: Path): number {
  return p.subpaths.reduce((s, sp) => s + sp.nodes.length, 0);
}

/** Uniform scale of a transform (for tolerances in the object's own frame). */
function scaleOf(m: Affine | undefined): number {
  if (!m) return 1;
  return Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1;
}

/** The object's shape in design coordinates (paths exactly; columns via the engine's outline). */
async function worldShape(g: GeometryApi | null, o: KObject): Promise<Path> {
  if (o.shape.type === 'path') return o.transform ? transformPath(o.shape.path, o.transform) : o.shape.path;
  if (!g) throw new Error('geometry unavailable');
  return g.outline([o.id]);
}

/** `o` with a new shape given in design coordinates (mapped into its own frame; transform kept). */
export function withWorldShape(o: KObject, world: Path): KObject {
  const inv = o.transform ? invert(o.transform) : null;
  if (o.transform && !inv) {
    const out: KObject = { ...o, shape: { type: 'path', path: world } };
    delete out.transform;
    return out;
  }
  return { ...o, shape: { type: 'path', path: inv ? mapPath(world, (p) => applyAffine(inv, p)) : world } };
}

/** Selected, unlocked objects in sewing order. */
function selectedObjects(s: Pick<AppState, 'design' | 'selection'>, filter: (o: KObject) => boolean): KObject[] {
  const sel = new Set(s.selection);
  return s.design?.objects.filter((o) => sel.has(o.id) && !o.locked && filter(o)) ?? [];
}

/** The design changed while the geometry was computed: refuse rather than overwrite newer edits. */
function staleGuard(c: Controller, revision: number): boolean {
  if (c.store.getState().doc.revision === revision) return false;
  c.toast('info', c.t('arr.shape.changed'));
  return true;
}

/**
 * Run a shaping command; when the engine takes longer than 250 ms (big designs) the busy card
 * shows so the wait is visible. Geometry runs in the engine (worker / IPC), never on the UI thread.
 */
export async function withProgress<T>(c: Controller, fn: () => Promise<T>): Promise<T> {
  const label = c.t('arr.busy.shaping');
  const timer = setTimeout(() => c.store.setState({ busy: label }), 250);
  try {
    return await fn();
  } finally {
    clearTimeout(timer);
    if (c.store.getState().busy === label) c.store.setState({ busy: null });
  }
}

function fail(c: Controller, key: string): false {
  c.toast('info', c.t(key));
  return false;
}

// ----- AR-09 / AR-11 weld, intersect; AR-10 subtract --------------------------------------------------

export const canMerge = (s: Pick<AppState, 'design' | 'selection'>) => selectedObjects(s, isShapeObject).length >= 2;

async function mergeSelection(c: Controller, op: 'union' | 'intersect', label: string): Promise<boolean> {
  const g = geometryOf(c);
  const s = c.store.getState();
  const objs = selectedObjects(s, isShapeObject);
  if (!g) return false;
  if (objs.length < 2) return fail(c, 'arr.shape.needTwo');
  const rev = s.doc.revision;
  let acc: Path;
  try {
    const paths = await Promise.all(objs.map((o) => worldShape(g, o)));
    acc = paths[0];
    for (const p of paths.slice(1)) acc = await g.boolean(op, acc, p);
  } catch (e) {
    c.toast('error', c.t('errors.command', { message: e instanceof Error ? e.message : String(e) }));
    return false;
  }
  if (isEmptyPath(acc)) return fail(c, 'arr.shape.noOverlap');
  if (staleGuard(c, rev)) return false;
  const top = objs[objs.length - 1];
  const others = objs.slice(0, -1).map((o) => o.id);
  return c.exec(
    (d) => {
      const cur = d.objects.find((o) => o.id === top.id);
      if (!cur) return null;
      return c.batch([{ type: 'update_object', object: withWorldShape(cur, acc) }, { type: 'remove_objects', ids: others }], label);
    },
    { select: [top.id] },
  );
}

/** AR-09: one outline from the selected shapes (top object's settings). */
export const weldSelection = (c: Controller) => withProgress(c, () => mergeSelection(c, 'union', cmdLabel('arr.cmd.weld')));
/** AR-11: only the area all selected shapes share. */
export const intersectSelection = (c: Controller) => withProgress(c, () => mergeSelection(c, 'intersect', cmdLabel('arr.cmd.intersect')));

/**
 * AR-10 subtract. `front` (default): the top shape cuts its area out of the shapes below it and
 * stays. `back`: the shapes below cut their area out of the top shape. Shapes cut away entirely
 * are removed. One undo step.
 */
export const subtractSelection = (c: Controller, mode: 'front' | 'back' = 'front') => withProgress(c, () => subtractImpl(c, mode));

async function subtractImpl(c: Controller, mode: 'front' | 'back'): Promise<boolean> {
  const g = geometryOf(c);
  const s = c.store.getState();
  const objs = selectedObjects(s, isShapeObject);
  if (!g) return false;
  if (objs.length < 2) return fail(c, 'arr.shape.needTwo');
  const rev = s.doc.revision;
  const top = objs[objs.length - 1];
  const below = objs.slice(0, -1);
  const results = new Map<ObjectId, Path>();
  try {
    const paths = new Map(await Promise.all(objs.map(async (o) => [o.id, await worldShape(g, o)] as const)));
    if (mode === 'front') {
      for (const o of below) results.set(o.id, await g.boolean('subtract', paths.get(o.id)!, paths.get(top.id)!));
    } else {
      let cutter = paths.get(below[0].id)!;
      for (const o of below.slice(1)) cutter = await g.boolean('union', cutter, paths.get(o.id)!);
      results.set(top.id, await g.boolean('subtract', paths.get(top.id)!, cutter));
    }
  } catch (e) {
    c.toast('error', c.t('errors.command', { message: e instanceof Error ? e.message : String(e) }));
    return false;
  }
  if (staleGuard(c, rev)) return false;
  return c.exec((d) => {
    const cmds: Command[] = [];
    const gone: ObjectId[] = [];
    for (const [id, p] of results) {
      const cur = d.objects.find((o) => o.id === id);
      if (!cur) continue;
      if (isEmptyPath(p)) gone.push(id);
      else cmds.push({ type: 'update_object', object: withWorldShape(cur, p) });
    }
    if (gone.length) cmds.push({ type: 'remove_objects', ids: gone });
    return c.batch(cmds, cmdLabel(mode === 'front' ? 'arr.cmd.subtractFront' : 'arr.cmd.subtractBack'));
  });
}

// ----- AR-12 divide ------------------------------------------------------------------------------------

/** Divide the selected shapes into adjoining pieces (front on top), overlapping by `overlap` mm. */
export async function planDivide(c: Controller, ids: ObjectId[], overlap: number): Promise<Command | null> {
  const g = geometryOf(c);
  const s = c.store.getState();
  const objs = s.design?.objects.filter((o) => ids.includes(o.id) && isShapeObject(o) && !o.locked) ?? [];
  if (!g || objs.length < 2) return null;
  const paths = await Promise.all(objs.map((o) => worldShape(g, o)));
  const pieces = await g.divide(paths, Math.max(0, overlap));
  const cmds: Command[] = [];
  const gone: ObjectId[] = [];
  objs.forEach((o, i) => {
    const p = pieces[i];
    if (isEmptyPath(p)) gone.push(o.id);
    else cmds.push({ type: 'update_object', object: withWorldShape(o, p) });
  });
  if (gone.length) cmds.push({ type: 'remove_objects', ids: gone });
  return cmds.length ? { type: 'batch', commands: cmds, label: cmdLabel('arr.cmd.divide') } : null;
}

// ----- AR-13 combine (pure) ------------------------------------------------------------------------------

const isClosedPathObject = (o: KObject) => o.shape.type === 'path' && isClosedPath(o.shape.path);
export const canCombine = (s: Pick<AppState, 'design' | 'selection'>) => selectedObjects(s, isClosedPathObject).length >= 2;

/** Combine the selected closed shapes into the top one (all outlines and holes kept, even-odd). */
export function planCombine(d: Design, selection: ObjectId[]): { cmds: Command[]; top: ObjectId } | null {
  const objs = selectedObjects({ design: d, selection }, isClosedPathObject);
  if (objs.length < 2) return null;
  const top = objs[objs.length - 1];
  const world: Path = {
    subpaths: objs.flatMap((o) => (o.shape.type === 'path' ? (o.transform ? transformPath(o.shape.path, o.transform) : structuredClone(o.shape.path)).subpaths : [])),
  };
  return {
    top: top.id,
    cmds: [
      { type: 'update_object', object: withWorldShape(top, world) },
      { type: 'remove_objects', ids: objs.slice(0, -1).map((o) => o.id) },
    ],
  };
}

export function combineSelection(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const first = s.design ? planCombine(s.design, s.selection) : null;
  if (!first) return Promise.resolve(fail(c, 'arr.shape.needTwoClosed'));
  return c.exec(
    (d) => {
      const plan = planCombine(d, c.store.getState().selection);
      return plan ? c.batch(plan.cmds, cmdLabel('arr.cmd.combine')) : null;
    },
    { select: [first.top] },
  );
}

// ----- AR-14 break apart ----------------------------------------------------------------------------------

/** A path object with more than one island or line (break apart applies). */
export function isMultiPart(o: KObject): boolean {
  if (o.shape.type !== 'path' || o.locked) return false;
  const sps = o.shape.path.subpaths;
  if (sps.length < 2) return false;
  const open = sps.filter((sp) => !sp.closed).length;
  if (open > 0) return sps.length > 1;
  return outerCount(o.shape.path) > 1;
}

/** Number of outer outlines (even nesting depth) of a path. */
function outerCount(path: Path): number {
  const rings = path.subpaths.filter((sp) => sp.closed).map((sp) => flattenSubPath(sp, 0.1).points);
  return depths(rings).filter((d) => d % 2 === 0).length;
}

function depths(rings: { x: number; y: number }[][]): number[] {
  return rings.map((r, i) => {
    if (r.length < 2) return 0;
    const p = { x: (r[0].x + r[1].x) / 2, y: (r[0].y + r[1].y) / 2 };
    return rings.reduce((n, o, j) => n + (j !== i && o.length >= 3 && pointInPolygon(p, o) ? 1 : 0), 0);
  });
}

export const canBreakApart = (s: Pick<AppState, 'design' | 'selection'>) => selectedObjects(s, isMultiPart).length > 0;

/** AR-14: every island (with its holes) / line of the selected objects becomes its own object. */
export const breakApartSelection = (c: Controller) => withProgress(c, () => breakApartImpl(c));

async function breakApartImpl(c: Controller): Promise<boolean> {
  const g = geometryOf(c);
  const s = c.store.getState();
  const objs = selectedObjects(s, isMultiPart);
  if (!g) return false;
  if (!objs.length) return fail(c, 'arr.shape.nothingToBreak');
  const rev = s.doc.revision;
  let parts: Path[][];
  try {
    parts = await Promise.all(objs.map((o) => g.breakApart(o.shape.type === 'path' ? o.shape.path : { subpaths: [] })));
  } catch (e) {
    c.toast('error', c.t('errors.command', { message: e instanceof Error ? e.message : String(e) }));
    return false;
  }
  if (staleGuard(c, rev)) return false;
  const newIds: ObjectId[] = [];
  const ok = await c.exec(
    (d) => {
      const cmds: Command[] = [];
      let design = d;
      // From the end of the sewing order, so insert positions stay valid.
      const items = objs.map((o, k) => ({ o, parts: parts[k], index: d.objects.findIndex((x) => x.id === o.id) })).filter((x) => x.index >= 0 && x.parts.length > 1);
      items.sort((a, b) => b.index - a.index);
      for (const { o, parts: ps, index } of items) {
        const cur = d.objects[index];
        cmds.push({ type: 'update_object', object: { ...cur, shape: { type: 'path', path: ps[0] } } });
        const added: ObjectId[] = [];
        ps.slice(1).forEach((p, k) => {
          const piece: KObject = { ...structuredClone(cur), id: newId(), name: `${cur.name || c.t(`stitch.${cur.stitch.type}`)} ${k + 2}`, shape: { type: 'path', path: p } };
          delete piece.entry;
          delete piece.exit;
          if (!isClosedPath(p) && piece.stitch.type !== 'run' && piece.stitch.type !== 'satin') piece.stitch = defaultStitch('run');
          cmds.push({ type: 'add_object', object: piece, index: index + 1 + k });
          added.push(piece.id);
        });
        const join = joinGroupCommand(design, o.id, added);
        if (join && join.type === 'set_groups') {
          cmds.push(join);
          design = { ...design, groups: join.groups };
        }
        newIds.push(o.id, ...added);
      }
      return c.batch(cmds, cmdLabel('arr.cmd.breakApart'));
    },
    // Filled while the command is built: every piece ends up selected.
    { select: newIds },
  );
  return ok;
}

// ----- AR-16 outline / offset ------------------------------------------------------------------------------

export type OutlineStyle = 'run' | 'bean' | 'satin' | 'ring';

export interface OffsetParams {
  /** mm; negative = inside. */
  distance: number;
  style: OutlineStyle;
  /** Satin line width / ring width (mm). */
  width: number;
}

export const DEFAULT_OFFSET: OffsetParams = { distance: 2, style: 'run', width: 2 };

function outlineStitch(p: OffsetParams): StitchKind {
  switch (p.style) {
    case 'run':
      return { ...(defaultStitch('run') as Extract<StitchKind, { type: 'run' }>), repeats: 1 };
    case 'bean':
      return { ...(defaultStitch('run') as Extract<StitchKind, { type: 'run' }>), repeats: 3 };
    case 'satin':
      return { ...(defaultStitch('satin') as Extract<StitchKind, { type: 'satin' }>), centre_line: true, width: Math.max(0.5, p.width) };
    case 'ring':
      return defaultStitch('fill');
  }
}

/**
 * AR-16: an outline around the objects' joined area (`base` = geometry.outline(ids)), `distance`
 * away, as a run / bean / satin line or a filled ring `width` wide. Sewn after the last of them,
 * in a contrasting thread. `id` keeps the preview and the commit the same object.
 */
export async function planOffset(c: Controller, ids: ObjectId[], base: Path, p: OffsetParams, id: ObjectId): Promise<Command | null> {
  const g = geometryOf(c);
  const s = c.store.getState();
  const d = s.design;
  if (!g || !d || isEmptyPath(base)) return null;
  let path: Path;
  if (p.style === 'ring') {
    const outer = await g.offset(base, p.distance + Math.max(0.3, p.width), 'round');
    const inner = p.distance ? await g.offset(base, p.distance, 'round') : base;
    path = isEmptyPath(inner) ? outer : await g.boolean('subtract', outer, inner);
  } else path = p.distance ? await g.offset(base, p.distance, 'round') : base;
  if (isEmptyPath(path)) return null;
  const objs = d.objects.filter((o) => ids.includes(o.id));
  const last = Math.max(-1, ...objs.map((o) => d.objects.indexOf(o)));
  const thread = borderThread(d.palette, objs[objs.length - 1]?.thread ?? 0, s.fabricColor);
  const object: KObject = { ...newObject({ type: 'path', path }, outlineStitch(p), thread, c.t('arr.shape.outlineName')), id };
  return { type: 'batch', commands: [{ type: 'add_object', object, index: last + 1 }], label: cmdLabel('arr.cmd.outline') };
}

// ----- IN-14 close path (pure) --------------------------------------------------------------------------------

const hasOpen = (o: KObject) => o.shape.type === 'path' && o.shape.path.subpaths.some((sp) => !sp.closed && sp.nodes.length >= 3);
export const canClosePath = (s: Pick<AppState, 'design' | 'selection'>) => selectedObjects(s, hasOpen).length > 0;

/** Close an open subpath: straight, or smooth (automatic handles at the joint). */
export function closeSubPath(sp: SubPath, smooth: boolean): SubPath {
  if (sp.closed || sp.nodes.length < 3) return sp;
  const nodes: PathNode[] = sp.nodes.map((n) => structuredClone(n));
  if (smooth) {
    const n = nodes.length;
    const tangent = (prev: PathNode, next: PathNode) => ({ x: (next.p.x - prev.p.x) / 6, y: (next.p.y - prev.p.y) / 6 });
    const last = nodes[n - 1];
    const first = nodes[0];
    const tl = tangent(nodes[n - 2], first);
    const tf = tangent(last, nodes[1]);
    nodes[n - 1] = { ...last, kind: 'smooth', h_in: { x: last.p.x - tl.x, y: last.p.y - tl.y }, h_out: { x: last.p.x + tl.x, y: last.p.y + tl.y } };
    nodes[0] = { ...first, kind: 'smooth', h_in: { x: first.p.x - tf.x, y: first.p.y - tf.y }, h_out: { x: first.p.x + tf.x, y: first.p.y + tf.y } };
  }
  return { closed: true, nodes };
}

/** IN-14: close the open lines of the selected objects; a satin line keeps its border look. */
export async function closePaths(c: Controller, smooth: boolean): Promise<boolean> {
  const targets = selectedObjects(c.store.getState(), hasOpen).map((o) => o.id);
  if (!targets.length) return fail(c, 'arr.shape.nothingToClose');
  const ok = await c.updateObjects(
    targets,
    (o) => {
      if (o.shape.type !== 'path') return o;
      const path = { subpaths: o.shape.path.subpaths.map((sp) => closeSubPath(sp, smooth)) };
      const stitch = o.stitch.type === 'satin' && isClosedPath(path) ? { ...o.stitch, centre_line: true } : o.stitch;
      return { ...o, shape: { type: 'path', path }, stitch };
    },
    cmdLabel(smooth ? 'arr.cmd.closeSmooth' : 'arr.cmd.closeStraight'),
  );
  // Offer a fill for the now closed shapes (one more undo step, only when asked).
  if (ok) {
    c.toast('success', c.t('arr.shape.closed'), {
      label: c.t('arr.shape.makeFill'),
      run: () => void c.updateObjects(targets, (o) => (o.shape.type === 'path' && isClosedPath(o.shape.path) ? switchStitch(o, 'fill') : o), cmdLabel('cmd.stitchType', { type: '$t:stitch.fill' })),
    });
  }
  return ok;
}

// ----- IN-15 simplify ------------------------------------------------------------------------------------------

export const canSimplify = (s: Pick<AppState, 'design' | 'selection'>) => {
  const objs = selectedObjects(s, (o) => o.shape.type === 'path');
  return objs.length === 1;
};

/** The simplified object (tolerance in design mm) and its node counts before / after. */
export async function planSimplify(c: Controller, id: ObjectId, tolerance: number): Promise<{ cmd: Command; before: number; after: number } | null> {
  const g = geometryOf(c);
  const o = c.store.getState().design?.objects.find((x) => x.id === id);
  if (!g || !o || o.shape.type !== 'path') return null;
  const path = await g.simplify(o.shape.path, Math.max(0.01, tolerance) / scaleOf(o.transform));
  if (isEmptyPath(path)) return null;
  return {
    before: nodeCount(o.shape.path),
    after: nodeCount(path),
    cmd: { type: 'batch', commands: [{ type: 'update_object', object: { ...o, shape: { type: 'path', path } } }], label: cmdLabel('arr.cmd.simplify') },
  };
}

// ----- IN-16 holes ------------------------------------------------------------------------------------------

/** Indices of the hole subpaths (odd nesting depth) of a path. */
export function holeIndices(path: Path): number[] {
  const closed = path.subpaths.map((sp, i) => ({ sp, i })).filter((x) => x.sp.closed);
  const d = depths(closed.map((x) => flattenSubPath(x.sp, 0.1).points));
  return closed.filter((_, k) => d[k] % 2 === 1).map((x) => x.i);
}

const hasHoles = (o: KObject) => o.shape.type === 'path' && holeIndices(o.shape.path).length > 0;
export const canEditHoles = (s: Pick<AppState, 'design' | 'selection'>) => selectedObjects(s, hasHoles).length > 0;

/** IN-16: remove the holes (and islands inside them) of the selected shapes. */
export function removeHoles(c: Controller): Promise<boolean> {
  const targets = selectedObjects(c.store.getState(), hasHoles).map((o) => o.id);
  if (!targets.length) return Promise.resolve(fail(c, 'arr.shape.noHoles'));
  return c.updateObjects(
    targets,
    (o) => {
      if (o.shape.type !== 'path') return o;
      const closed = o.shape.path.subpaths.map((sp, i) => ({ sp, i })).filter((x) => x.sp.closed);
      const d = depths(closed.map((x) => flattenSubPath(x.sp, 0.1).points));
      const outer = new Set(closed.filter((_, k) => d[k] === 0).map((x) => x.i));
      return { ...o, shape: { type: 'path', path: { subpaths: o.shape.path.subpaths.filter((sp, i) => !sp.closed || outer.has(i)) } } };
    },
    cmdLabel('arr.cmd.removeHoles'),
  );
}

/**
 * IN-16: every hole of the shape becomes a new object (the shape keeps its hole), exactly the
 * hole or `overlap` mm larger so it tucks under the edge. Sewn right after the shape, in the
 * active thread, with the shape's stitch settings when they suit an area (else a fill).
 */
export async function planFillHoles(c: Controller, id: ObjectId, overlap: number, ids: ObjectId[]): Promise<Command | null> {
  const s = c.store.getState();
  const d = s.design;
  const o = d?.objects.find((x) => x.id === id);
  if (!d || !o || o.shape.type !== 'path') return null;
  const holes = holeIndices(o.shape.path).map((i) => o.shape.type === 'path' ? o.shape.path.subpaths[i] : null).filter((x): x is SubPath => !!x);
  if (!holes.length) return null;
  const g = geometryOf(c);
  const index = d.objects.indexOf(o);
  const areaStitch = ['fill', 'contour', 'stipple', 'cross', 'open_fill', 'ripple'].includes(o.stitch.type) ? structuredClone(o.stitch) : defaultStitch('fill');
  const thread = Math.min(s.activeThread, d.palette.length - 1);
  const cmds: Command[] = [];
  for (let k = 0; k < holes.length; k++) {
    let path: Path = { subpaths: [{ ...structuredClone(holes[k]), closed: true }] };
    let transform = o.transform;
    if (overlap > 0 && g) {
      path = await g.offset(o.transform ? transformPath(path, o.transform) : path, overlap, 'round');
      transform = undefined;
    }
    if (isEmptyPath(path)) continue;
    const obj: KObject = { ...newObject({ type: 'path', path }, areaStitch, thread, c.t('arr.shape.holeFillName')), id: ids[k] ?? newId() };
    if (transform) obj.transform = [...transform] as Affine;
    cmds.push({ type: 'add_object', object: obj, index: index + 1 + k });
  }
  if (!cmds.length) return null;
  const join = joinGroupCommand(d, o.id, cmds.flatMap((x) => (x.type === 'add_object' ? [x.object.id] : [])));
  if (join) cmds.push(join);
  return { type: 'batch', commands: cmds, label: cmdLabel('arr.cmd.fillHoles') };
}

// ----- FS-16 knockdown ---------------------------------------------------------------------------------------

/** Fabric profiles whose pile swallows stitches (knockdown suggested). */
export const PILE_FABRICS = ['towel', 'fleece', 'terry', 'velvet', 'minky'];

export const isPileFabric = (fabric: string | undefined) => !!fabric && PILE_FABRICS.some((f) => fabric.toLowerCase().includes(f));

/** Knockdown distance around the design (mm). */
export const KNOCKDOWN_MARGIN = 2;

/**
 * FS-16: a knockdown base under the selection (or the whole design): the joined outline grown by
 * 2 mm as an open grid fill (`knockdownParams`), sewn first, in the thread closest to the fabric.
 */
export const addKnockdown = (c: Controller) => withProgress(c, () => addKnockdownImpl(c));

async function addKnockdownImpl(c: Controller): Promise<boolean> {
  const g = geometryOf(c);
  const s = c.store.getState();
  const d = s.design;
  if (!g || !d) return false;
  const sel = new Set(s.selection);
  const targets = d.objects.filter((o) => o.visible && (sel.size ? sel.has(o.id) : true) && !(o.stitch.type === 'open_fill' && o.stitch.pattern === 'grid'));
  if (!targets.length) return fail(c, 'arr.shape.nothingToKnockDown');
  const rev = s.doc.revision;
  let path: Path;
  try {
    path = await g.offset(await g.outline(targets.map((o) => o.id)), KNOCKDOWN_MARGIN, 'round');
  } catch (e) {
    c.toast('error', c.t('errors.command', { message: e instanceof Error ? e.message : String(e) }));
    return false;
  }
  if (isEmptyPath(path)) return false;
  if (staleGuard(c, rev)) return false;
  let thread = 0;
  let best = Infinity;
  d.palette.forEach((t, i) => {
    const dist = hexDistance(t.color, s.fabricColor);
    if (dist < best) {
      best = dist;
      thread = i;
    }
  });
  const obj = newObject({ type: 'path', path }, { type: 'open_fill', ...knockdownParams() }, thread, c.t('arr.shape.knockdownName'));
  const first = Math.min(...targets.map((o) => d.objects.indexOf(o)));
  return c.exec(() => c.batch([{ type: 'add_object', object: obj, index: Math.max(0, first) }], cmdLabel('arr.cmd.knockdown')), { select: [obj.id] });
}
