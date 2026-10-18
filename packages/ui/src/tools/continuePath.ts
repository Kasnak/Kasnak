// Continue an open line from its end (IN-13): with a single open path selected, the line tools
// (line, satin line, pen, open shape) mark its two end points; pressing on one continues that
// object instead of starting a new one. Finishing updates the object (one undo step); continuing
// from the start point keeps the original sewing direction.

import type { KObject, Path, PathNode, Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { transformPath } from '../lib/bezier';
import { dist, IDENTITY_AFFINE, invert } from '../lib/geometry';
import type { AppState, ToolId } from '../store/store';
import type { ToolContext } from './types';

export const CONTINUE_TOOLS: ReadonlySet<ToolId> = new Set<ToolId>(['line', 'satin', 'pen', 'openShape']);
const HIT_PX = 8;

/** The selected object a line tool can continue: one unlocked open path. */
export function continuableObject(s: Pick<AppState, 'selection' | 'design' | 'tool'>): KObject | null {
  if (!CONTINUE_TOOLS.has(s.tool) || s.selection.length !== 1 || !s.design) return null;
  const o = s.design.objects.find((x) => x.id === s.selection[0]);
  if (!o || o.locked || !o.visible || o.shape.type !== 'path') return null;
  const sp = o.shape.path.subpaths;
  return sp.length === 1 && !sp[0].closed && sp[0].nodes.length >= 2 ? o : null;
}

/** World positions of the two end points of the continuable selection (none otherwise). */
export function continuableEnds(s: Pick<AppState, 'selection' | 'design' | 'tool'>): Point[] {
  const o = continuableObject(s);
  if (!o || o.shape.type !== 'path') return [];
  const nodes = transformPath(o.shape.path, o.transform ?? IDENTITY_AFFINE).subpaths[0].nodes;
  return [nodes[0].p, nodes[nodes.length - 1].p];
}

export interface ContinueBase {
  object: KObject;
  /** Continued from the first point (the result is turned back at the end). */
  atStart: boolean;
  /** World nodes, oriented so that the continued end is the last node. */
  nodes: PathNode[];
}

function reverseNodes(nodes: PathNode[]): PathNode[] {
  return [...nodes].reverse().map((n) => {
    const r: PathNode = { p: { ...n.p }, kind: n.kind };
    if (n.h_out) r.h_in = { ...n.h_out };
    if (n.h_in) r.h_out = { ...n.h_in };
    return r;
  });
}

/** The end under the pointer (screen), if a line tool may continue the selection from it. */
export function hitContinueEnd(ctx: ToolContext, screen: Point): ContinueBase | null {
  const o = continuableObject(ctx.state());
  if (!o || o.shape.type !== 'path') return null;
  const nodes = transformPath(o.shape.path, o.transform ?? IDENTITY_AFFINE).subpaths[0].nodes.map((n) => structuredClone(n));
  const last = nodes[nodes.length - 1];
  if (dist(ctx.toScreen(last.p), screen) <= HIT_PX) return { object: o, atStart: false, nodes };
  if (dist(ctx.toScreen(nodes[0].p), screen) <= HIT_PX) return { object: o, atStart: true, nodes: reverseNodes(nodes) };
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

/** Path preview: the base and what is added so far (world). */
export function continuedPreview(base: ContinueBase, added: PathNode[]): Path {
  const nodes = added.length ? [...base.nodes.slice(0, -1), ...added] : base.nodes;
  return { subpaths: [{ closed: false, nodes }] };
}

/** Write the continued line back into the object (one undo step). */
export function commitContinued(ctx: ToolContext, base: ContinueBase, worldNodes: PathNode[]): Promise<boolean> {
  const m = base.object.transform ?? IDENTITY_AFFINE;
  const inv = invert(m) ?? IDENTITY_AFFINE;
  const local = transformPath({ subpaths: [{ closed: false, nodes: worldNodes }] }, inv);
  const id = base.object.id;
  return ctx.controller.updateObjects(
    [id],
    (o) => (o.shape.type === 'path' ? { ...o, shape: { type: 'path', path: local } } : o),
    cmdLabel('canvasK1.cmd_continueLine'),
    { endPreview: true },
  );
}
