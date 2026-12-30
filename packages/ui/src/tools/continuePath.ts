// Continue an open line from its end (IN-13): with a single open path selected, the line tools
// (line, satin line, pen, open shape) mark its two end points; pressing on one continues that
// object instead of starting a new one. Finishing updates the object (one undo step); continuing
// from the start point keeps the original sewing direction.
// Joining (IN-04): while the pen draws, clicking an open end of a selected line joins the two into
// that line (the line being continued: its other end closes it).

import type { KObject, Path, PathNode, Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { transformPath } from '../lib/bezier';
import { dist, IDENTITY_AFFINE, invert } from '../lib/geometry';
import type { AppState, ToolId } from '../store/store';
import type { ToolContext } from './types';
import { reach } from '../lib/fingers';

export const CONTINUE_TOOLS: ReadonlySet<ToolId> = new Set<ToolId>(['line', 'satin', 'pen', 'openShape']);
const HIT_PX = 8;

/** An unlocked, visible path of one open subpath with 2+ points. */
function isOpenLine(o: KObject | undefined): o is KObject {
  if (!o || o.locked || !o.visible || o.shape.type !== 'path') return false;
  const sp = o.shape.path.subpaths;
  return sp.length === 1 && !sp[0].closed && sp[0].nodes.length >= 2;
}

/** The selected object a line tool can continue: one unlocked open path. */
export function continuableObject(s: Pick<AppState, 'selection' | 'design' | 'tool'>): KObject | null {
  if (!CONTINUE_TOOLS.has(s.tool) || s.selection.length !== 1 || !s.design) return null;
  const o = s.design.objects.find((x) => x.id === s.selection[0]);
  return isOpenLine(o) ? o : null;
}

const worldNodes = (o: KObject): PathNode[] =>
  o.shape.type === 'path' ? transformPath(o.shape.path, o.transform ?? IDENTITY_AFFINE).subpaths[0].nodes.map((n) => structuredClone(n)) : [];

/** World positions of the two end points of the continuable selection (none otherwise). */
export function continuableEnds(s: Pick<AppState, 'selection' | 'design' | 'tool'>): Point[] {
  const o = continuableObject(s);
  if (!o) return [];
  const nodes = worldNodes(o);
  return [nodes[0].p, nodes[nodes.length - 1].p];
}

export interface ContinueBase {
  object: KObject;
  /** Continued from the first point (the result is turned back at the end). */
  atStart: boolean;
  /** World nodes, oriented so that the continued end is the last node. */
  nodes: PathNode[];
}

/** The nodes in the other direction (handles swapped). */
export function reverseNodes(nodes: PathNode[]): PathNode[] {
  return [...nodes].reverse().map((n) => {
    const r: PathNode = { p: { ...n.p }, kind: n.kind };
    if (n.h_out) r.h_in = { ...n.h_out };
    if (n.h_in) r.h_out = { ...n.h_in };
    return r;
  });
}

/** The end of `o` under the pointer (screen), oriented as a base; `skip` leaves one end out. */
function endAt(ctx: ToolContext, o: KObject, screen: Point, skip?: 'start' | 'end'): ContinueBase | null {
  const nodes = worldNodes(o);
  if (skip !== 'end' && dist(ctx.toScreen(nodes[nodes.length - 1].p), screen) <= reach(HIT_PX)) return { object: o, atStart: false, nodes };
  if (skip !== 'start' && dist(ctx.toScreen(nodes[0].p), screen) <= reach(HIT_PX)) return { object: o, atStart: true, nodes: reverseNodes(nodes) };
  return null;
}

/** The end under the pointer (screen), if a line tool may continue the selection from it. */
export function hitContinueEnd(ctx: ToolContext, screen: Point): ContinueBase | null {
  const o = continuableObject(ctx.state());
  return o ? endAt(ctx, o, screen) : null;
}

/** An open end of a selected line the pen's line can join (of the line it continues: the other end). */
export function hitJoinEnd(ctx: ToolContext, screen: Point, base: ContinueBase | null): ContinueBase | null {
  const s = ctx.state();
  for (const id of s.selection) {
    const o = s.design?.objects.find((x) => x.id === id);
    if (!isOpenLine(o)) continue;
    const hit = endAt(ctx, o, screen, base?.object.id === o.id ? (base.atStart ? 'start' : 'end') : undefined);
    if (hit) return hit;
  }
  return null;
}

/**
 * Join the base with the continuation: `added[0]` is the base's end point again (it keeps its
 * incoming handle). Returns world nodes in the object's original direction.
 */
export function joinContinued(base: ContinueBase, added: PathNode[]): PathNode[] {
  const head = base.nodes.slice(0, -1).map((n) => structuredClone(n));
  const end = base.nodes[base.nodes.length - 1];
  const first = { ...structuredClone(added[0]) };
  if (end.h_in) first.h_in = { ...end.h_in };
  else delete first.h_in;
  const all = [...head, first, ...added.slice(1).map((n) => structuredClone(n))];
  return base.atStart ? reverseNodes(all) : all;
}

/** Nodes whose last point repeats the first, as a closed loop (the last one's incoming handle moves to the first). */
export function closeNodes(nodes: PathNode[]): PathNode[] {
  const out = nodes.map((n) => structuredClone(n));
  const last = out[out.length - 1];
  if (out.length > 2 && dist(last.p, out[0].p) < 1e-6) {
    out.pop();
    if (last.h_in) out[0].h_in = last.h_in;
    else delete out[0].h_in;
  }
  return out;
}

/** Path preview: the base and what is added so far (world). */
export function continuedPreview(base: ContinueBase, added: PathNode[]): Path {
  const nodes = added.length ? [...base.nodes.slice(0, -1), ...added] : base.nodes;
  return { subpaths: [{ closed: false, nodes }] };
}

/** Write the continued (joined, closed) line back into the object (one undo step). */
export function commitContinued(ctx: ToolContext, base: ContinueBase, worldNodes: PathNode[], closed = false, labelKey = 'canvasK1.cmd_continueLine'): Promise<boolean> {
  const m = base.object.transform ?? IDENTITY_AFFINE;
  const inv = invert(m) ?? IDENTITY_AFFINE;
  const local = transformPath({ subpaths: [{ closed, nodes: worldNodes }] }, inv);
  const id = base.object.id;
  return ctx.controller.updateObjects(
    [id],
    (o) => (o.shape.type === 'path' ? { ...o, shape: { type: 'path', path: local } } : o),
    cmdLabel(labelKey),
    { endPreview: true },
  );
}
