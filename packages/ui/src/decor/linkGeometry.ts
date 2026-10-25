// ui-decor (K5): linked copies (AR-18 mirror, AR-19 wreath / kaleidoscope, AR-20 array; D-59) —
// the pure geometry, written to match the engine's `links.rs` exactly (the engine rewrites the
// copies after every command; the UI needs the same placements to draw handles, to build new
// copies, to check whether an edit keeps a link valid, and the mock engine uses it to sync).
//
//   mirror horizontal = left–right (axis: the vertical line x = centre.x), vertical = top–bottom
//   (axis y = centre.y), both = three copies (left–right, top–bottom, 180° turn);
//   wreath = count − 1 copies turned by k·360°/count around the centre (clockwise on screen, Y
//   down); kaleidoscope mirrors every odd copy across the line from the centre through the source;
//   array = rows · cols − 1 copies, row by row, moved by (c·dx, r·dy).

import type { Affine, Design, KObject, Link, LinkKind, ObjectId, Point, StitchKind } from '@kasnak/engine-api';
import { applyAffine, IDENTITY_AFFINE, isIdentity, multiply, rotation } from '../lib/geometry';

/** The nil UUID: a deleted copy's slot (the other copies keep their places). */
export const NIL_ID: ObjectId = '00000000-0000-0000-0000-000000000000';

/** Most copies one link makes (engine `MAX_LINK_COPIES`). */
export const MAX_LINK_COPIES = 1000;

/** Mirror across the line through `c` with unit direction `u`. */
export function reflectAffine(c: Point, u: Point): Affine {
  const a = 2 * u.x * u.x - 1;
  const b = 2 * u.x * u.y;
  const d = 2 * u.y * u.y - 1;
  return [a, b, b, d, c.x - (a * c.x + b * c.y), c.y - (b * c.x + d * c.y)];
}

const finite = (p: Point | null | undefined): p is Point => !!p && Number.isFinite(p.x) && Number.isFinite(p.y);

/** Points of an object's shape (nodes, rail nodes, points, stitches), shape coordinates. */
function shapePoints(o: KObject): Point[] {
  const s = o.shape;
  switch (s.type) {
    case 'path':
      return s.path.subpaths.flatMap((sp) => sp.nodes.map((n) => n.p));
    case 'column':
      return [...s.rail_a.subpaths, ...s.rail_b.subpaths].flatMap((sp) => sp.nodes.map((n) => n.p));
    case 'points':
      return s.points;
    case 'stitches':
      return s.stitches.map((c) => ({ x: c.x, y: c.y }));
    case 'text':
      return [{ x: 0, y: 0 }];
  }
}

/** Where the source sits (design mm): the centre of its shape's points after its transform. */
export function sourceAnchor(o: KObject): Point {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of shapePoints(o)) {
    if (!finite(p)) continue;
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  const c = minX <= maxX ? { x: (minX + maxX) / 2, y: (minY + maxY) / 2 } : { x: 0, y: 0 };
  return applyAffine(o.transform ?? IDENTITY_AFFINE, c);
}

/** `first` then `second` (Rust `first.then(second)`). */
const then = (first: Affine, second: Affine): Affine => multiply(second, first);

/** The placement of every copy position of `kind` (design mm, after the source's own transform). */
export function linkPlacements(kind: LinkKind, source: KObject): Affine[] {
  switch (kind.type) {
    case 'mirror': {
      const c = finite(kind.centre) ? kind.centre : { x: 0, y: 0 };
      const h = reflectAffine(c, { x: 0, y: 1 });
      const v = reflectAffine(c, { x: 1, y: 0 });
      if (kind.axis === 'horizontal') return [h];
      if (kind.axis === 'vertical') return [v];
      return [h, v, then(h, v)];
    }
    case 'wreath': {
      const n = Math.max(1, Math.min(MAX_LINK_COPIES + 1, Math.floor(kind.count)));
      const c = finite(kind.centre) ? kind.centre : { x: 0, y: 0 };
      const a = sourceAnchor(source);
      const dx = a.x - c.x;
      const dy = a.y - c.y;
      const len = Math.hypot(dx, dy);
      const radial = len > 1e-9 ? { x: dx / len, y: dy / len } : { x: 0, y: -1 };
      const mirror = reflectAffine(c, radial);
      const out: Affine[] = [];
      for (let k = 1; k < n; k++) {
        const turn = rotation((360 * k) / n, c);
        out.push(kind.kaleidoscope && k % 2 === 1 ? then(mirror, turn) : turn);
      }
      return out;
    }
    case 'array': {
      const dx = Number.isFinite(kind.dx) ? kind.dx : 0;
      const dy = Number.isFinite(kind.dy) ? kind.dy : 0;
      const out: Affine[] = [];
      for (let r = 0; r < Math.max(0, Math.floor(kind.rows)); r++) {
        for (let col = 0; col < Math.max(0, Math.floor(kind.cols)); col++) {
          if (r === 0 && col === 0) continue;
          if (out.length >= MAX_LINK_COPIES) return out;
          out.push([1, 0, 0, 1, col * dx, r * dy]);
        }
      }
      return out;
    }
  }
}

/** Number of copies `kind` makes. */
export function copyCount(kind: LinkKind): number {
  switch (kind.type) {
    case 'mirror':
      return kind.axis === 'both' ? 3 : 1;
    case 'wreath':
      return Math.max(0, Math.min(MAX_LINK_COPIES, Math.floor(kind.count) - 1));
    case 'array':
      return Math.max(0, Math.min(MAX_LINK_COPIES, Math.floor(kind.rows) * Math.floor(kind.cols) - 1));
  }
}

/** A stitch direction (degrees) seen through the linear part of `t`. */
export function turnAngle(deg: number, t: Affine): number {
  if (!Number.isFinite(deg)) return deg;
  const a = (deg * Math.PI) / 180;
  const vx = t[0] * Math.cos(a) + t[2] * Math.sin(a);
  const vy = t[1] * Math.cos(a) + t[3] * Math.sin(a);
  if (Math.hypot(vx, vy) < 1e-12) return deg;
  return (Math.atan2(vy, vx) * 180) / Math.PI;
}

function turnStitch(stitch: StitchKind, t: Affine): StitchKind {
  if (t[0] === 1 && t[1] === 0 && t[2] === 0 && t[3] === 1) return stitch; // a pure move (arrays)
  switch (stitch.type) {
    case 'fill':
      return { ...stitch, angle_deg: turnAngle(stitch.angle_deg, t), ...(stitch.texture ? { texture: { ...stitch.texture, angle_deg: turnAngle(stitch.texture.angle_deg, t) } } : {}) };
    case 'satin':
      return stitch.angle_deg === null ? stitch : { ...stitch, angle_deg: turnAngle(stitch.angle_deg, t) };
    case 'open_fill':
      return { ...stitch, angle_deg: turnAngle(stitch.angle_deg, t) };
    case 'motif_fill':
      return { ...stitch, angle_deg: turnAngle(stitch.angle_deg, t) };
    default:
      return stitch;
  }
}

/** The copy object `copy` rewritten from `source` with placement `t` (engine `copy_from`). */
export function copyFrom(source: KObject, t: Affine, copy: KObject, syncThread: boolean): KObject {
  const o: KObject = structuredClone(source);
  o.id = copy.id;
  o.name = copy.name;
  o.visible = copy.visible;
  o.locked = copy.locked;
  if (copy.connector === undefined) delete o.connector;
  else o.connector = copy.connector;
  if (!syncThread) o.thread = copy.thread;
  const m = multiply(t, source.transform ?? IDENTITY_AFFINE);
  if (isIdentity(m)) delete o.transform;
  else o.transform = m;
  if (source.entry) o.entry = applyAffine(t, source.entry);
  if (source.exit) o.exit = applyAffine(t, source.exit);
  if (source.pins) o.pins = source.pins.map((p) => ({ at: applyAffine(t, p.at), kind: p.kind }));
  o.stitch = turnStitch(o.stitch, t);
  return o;
}

/** The link `id` is part of (as its source or one of its copies). */
export function linkOf(design: Design | null | undefined, id: ObjectId): { link: Link; index: number; role: 'source' | 'copy'; slot: number } | null {
  const links = design?.links ?? [];
  for (let i = 0; i < links.length; i++) {
    const l = links[i];
    if (l.source === id) return { link: l, index: i, role: 'source', slot: -1 };
    const slot = l.copies.indexOf(id);
    if (slot >= 0 && id !== NIL_ID) return { link: l, index: i, role: 'copy', slot };
  }
  return null;
}

/** Live copies of a link (nil slots left out). */
export function liveCopies(l: Link): ObjectId[] {
  return l.copies.filter((c) => c !== NIL_ID);
}

/**
 * Prune links of deleted objects and rewrite every copy from its source (engine `sync_links`).
 * Mutates `design`; does nothing without links.
 */
export function syncLinks(design: Design): void {
  if (!design.links?.length) return;
  const ids = new Set(design.objects.map((o) => o.id));
  const links = design.links
    .map((l) => ({ ...l, copies: l.copies.map((c) => (c !== NIL_ID && (c === l.source || !ids.has(c)) ? NIL_ID : c)) }))
    .filter((l) => ids.has(l.source) && l.copies.some((c) => c !== NIL_ID));
  const at = new Map(design.objects.map((o, i) => [o.id, i]));
  for (const l of links) {
    const si = at.get(l.source);
    const source = si === undefined ? undefined : design.objects[si];
    if (!source) continue;
    const placements = linkPlacements(l.kind, source);
    l.copies.forEach((id, k) => {
      if (id === NIL_ID || !placements[k]) return;
      const i = at.get(id);
      if (i === undefined) return;
      design.objects[i] = copyFrom(source, placements[k], design.objects[i], l.sync_thread !== false);
    });
  }
  design.links = links;
}

/** Deep equality with a tolerance for numbers (engine and UI round differently). */
export function nearlyEqual(a: unknown, b: unknown, eps = 1e-6): boolean {
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) <= eps * Math.max(1, Math.abs(a), Math.abs(b));
  if (a === b) return true;
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {
    const bb = b as unknown[];
    return a.length === bb.length && a.every((v, i) => nearlyEqual(v, bb[i], eps));
  }
  const ao = a as Record<string, unknown>;
  const bo = b as Record<string, unknown>;
  const keys = new Set([...Object.keys(ao), ...Object.keys(bo)]);
  // Optional fields the engine omits when they have no effect: missing = null = false = [].
  const blank = (v: unknown) => v === undefined || v === null || v === false || (Array.isArray(v) && v.length === 0);
  for (const k of keys) {
    const va = ao[k];
    const vb = bo[k];
    // A missing key equals undefined; an omitted transform equals identity.
    if (blank(va) && blank(vb)) continue;
    if (k === 'transform') {
      if (!nearlyEqual(va ?? IDENTITY_AFFINE, vb ?? IDENTITY_AFFINE, eps)) return false;
      continue;
    }
    if (!nearlyEqual(va, vb, eps)) return false;
  }
  return true;
}

/** The world point a wreath / mirror handle sits on and the axis line of a mirror (for drawing). */
export function mirrorAxes(kind: Extract<LinkKind, { type: 'mirror' }>): ('x' | 'y')[] {
  return kind.axis === 'horizontal' ? ['x'] : kind.axis === 'vertical' ? ['y'] : ['x', 'y'];
}
