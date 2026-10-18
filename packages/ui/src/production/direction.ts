// Reverse sewing direction (SQ-13): controls where an object starts, which way push builds up
// and where the travel to the next object begins.
//   - lines (run, satin line, manual points): the path runs the other way;
//   - satin columns: both rails run the other way (the column sews from its other end);
//   - areas (fill, satin fill, contour, appliqué…): entry and exit swap — pins when the object has
//     them, else the points where its stitches start and end now become the pins the other way round.
// Entry / exit pins always swap. One undo step for the whole selection.

import type { KObject, Path, PathNode, Point, SubPath } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { isClosedPath } from '../lib/bezier';
import { CMD_STITCH, decodeBuffer } from '../lib/stitchBuffer';
import type { Controller } from '../store/controller';

/** A node with its handles swapped (the curve is the same, walked the other way). */
function flipNode(n: PathNode): PathNode {
  const out: PathNode = { p: n.p, kind: n.kind };
  if (n.h_out) out.h_in = n.h_out;
  if (n.h_in) out.h_out = n.h_in;
  return out;
}

/** The same subpath walked backwards; a closed one keeps its first node. */
export function reverseSubPath(sp: SubPath): SubPath {
  if (sp.nodes.length < 2) return sp;
  const flipped = sp.nodes.map(flipNode);
  const nodes = sp.closed ? [flipped[0], ...flipped.slice(1).reverse()] : flipped.reverse();
  return { nodes, closed: sp.closed };
}

/** Every subpath reversed; open paths also sew their pieces in the opposite order. */
export function reversePath(path: Path): Path {
  const subs = path.subpaths.map(reverseSubPath);
  return { subpaths: isClosedPath(path) ? subs : subs.reverse() };
}

export type ReverseKind = 'line' | 'column' | 'area' | null;

/** How `o` can be reversed (null = not at all: text, imported stitches). */
export function reverseKind(o: KObject): ReverseKind {
  const s = o.shape;
  if (s.type === 'column') return 'column';
  if (s.type === 'points') return 'line';
  if (s.type !== 'path') return null;
  const closed = isClosedPath(s.path);
  if (!closed) return 'line';
  if (o.stitch.type === 'run' || (o.stitch.type === 'satin' && o.stitch.centre_line)) return 'line';
  return 'area';
}

/**
 * `o` sewn the other way (unchanged when it cannot be reversed). `ends`: where an area's stitches
 * start and end now (used when it has no pins).
 */
export function reverseObject(o: KObject, ends?: { first: Point; last: Point } | null): KObject {
  const kind = reverseKind(o);
  if (!kind) return o;
  const out: KObject = { ...o };
  if (kind === 'area' && !o.entry && !o.exit && ends) {
    out.entry = { ...ends.last };
    out.exit = { ...ends.first };
    return out;
  }
  if (o.entry || o.exit) {
    delete out.entry;
    delete out.exit;
    if (o.exit) out.entry = o.exit;
    if (o.entry) out.exit = o.entry;
  }
  const s = o.shape;
  if (s.type === 'column') {
    out.shape = { ...s, rail_a: reversePath(s.rail_a), rail_b: reversePath(s.rail_b), rungs: s.rungs.slice().reverse() };
  } else if (s.type === 'points') {
    out.shape = { ...s, points: s.points.slice().reverse() };
  } else if (s.type === 'path' && (kind === 'line' || !(o.entry || o.exit))) {
    out.shape = { ...s, path: reversePath(s.path) };
  }
  return out;
}

export function canReverse(objs: KObject[]): boolean {
  return objs.some((o) => !o.locked && reverseKind(o) !== null);
}

/** First and last needle point of a stitch buffer (design mm), null when it has no stitches. */
export function stitchEnds(buffer: ArrayBuffer): { first: Point; last: Point } | null {
  const d = decodeBuffer(buffer);
  let first = -1;
  let last = -1;
  for (let i = 0; i < d.count; i++) {
    if (d.kind[i] !== CMD_STITCH) continue;
    if (first < 0) first = i;
    last = i;
  }
  if (first < 0) return null;
  return { first: { x: d.x[first], y: d.y[first] }, last: { x: d.x[last], y: d.y[last] } };
}

/** Reverse the selected objects (one undo step). */
export async function reverseSelection(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const ids = s.selection;
  const objs = s.design?.objects.filter((o) => ids.includes(o.id)) ?? [];
  if (!canReverse(objs)) {
    c.toast('info', c.t('prod.reverse.none'));
    return false;
  }
  // Areas without pins: where their stitches start and end now.
  const ends = new Map<string, { first: Point; last: Point } | null>();
  await Promise.all(
    objs
      .filter((o) => !o.locked && reverseKind(o) === 'area' && !o.entry && !o.exit)
      .map(async (o) => ends.set(o.id, stitchEnds(await c.engine.objectStitches(o.id).catch(() => new ArrayBuffer(0))))),
  );
  const ok = await c.updateObjects(ids, (o) => (o.locked ? o : reverseObject(o, ends.get(o.id))), cmdLabel('prod.cmd.reverse'));
  if (ok) c.toast('success', c.t('prod.reverse.done', { count: objs.filter((o) => !o.locked && reverseKind(o)).length }));
  return ok;
}
