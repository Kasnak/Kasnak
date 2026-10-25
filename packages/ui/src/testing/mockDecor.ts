// ui-decor (K5): simplified stand-ins for the wave K5 decorative engine calls, used by the mock
// engine (testing/mockEngine.ts, marked "ui-decor (K5)"):
//   builtinMotifs     – 20 motifs + 12 fill patterns with small original drawings (not the engine's)
//   motifFromObject   – the object's outlines normalised like the engine (x 0..1, y centred)
//   splitObjectAt     – lines split at the nearest point, areas cut by a line through the point
//                       (across the fill rows), columns at the nearest rung position; one step
//                       "Split object"; text refused
//   batchApplique     – ≥ 2 closed appliqués become one branch unit (no geometry cut in the mock)
//   link syncing      – `syncLinks` after every command and preview (decor/linkGeometry.ts)
//   pins              – trim / stop records after the needle point nearest each pin
//   lace check        – `lace_one_direction` for fills / satins, `lace_island` for parts touching
//                       nothing, when `settings.lace`

import type { BranchUnit, Command, Design, KObject, Motif, MotifInfo, ObjectId, Path, PathNode, Point, Polyline, Warning } from '@kasnak/engine-api';
import { newId } from '@kasnak/engine-api';
import { flattenPath, polylinePath } from '../lib/bezier';
import { applyAffine, boundsOfPoints, dist, IDENTITY_AFFINE, invert, rectsIntersect } from '../lib/geometry';
import { isClosedPath } from '../lib/bezier';

// ----- built-in library (mock drawings) ---------------------------------------------------------------

const P = (x: number, y: number): Point => ({ x, y });
const line = (pts: Point[], closed = false): Path => polylinePath(pts, closed);
const join = (...paths: Path[]): Path => ({ subpaths: paths.flatMap((p) => p.subpaths) });
const arc = (cx: number, cy: number, r: number, a0: number, a1: number, n = 16): Point[] => Array.from({ length: n + 1 }, (_, i) => P(cx + r * Math.cos(a0 + ((a1 - a0) * i) / n), cy + r * Math.sin(a0 + ((a1 - a0) * i) / n)));
const ring = (cx: number, cy: number, r: number, n = 20) => line(arc(cx, cy, r, 0, 2 * Math.PI, n).slice(0, n), true);
const wavePts = (amp: number, n = 24, phase = 0) => Array.from({ length: n + 1 }, (_, i) => P(i / n, amp * Math.sin(phase + (2 * Math.PI * i) / n)));

const MOTIFS: [string, string, () => Path][] = [
  ['leaf', 'Leaf', () => join(line([P(0, 0), P(0.2, 0), ...arc(0.55, 0.15, 0.4, Math.PI * 1.15, Math.PI * 1.85, 10), P(0.8, 0), P(1, 0)]), line([P(0.2, 0), P(0.8, 0)]))],
  ['heart', 'Heart', () => line([P(0, 0), P(0.5, 0), P(0.25, -0.35), ...arc(0.37, -0.45, 0.13, Math.PI, 2 * Math.PI, 6), ...arc(0.63, -0.45, 0.13, Math.PI, 2 * Math.PI, 6), P(0.75, -0.35), P(0.5, 0), P(1, 0)])],
  ['star', 'Star', () => line([P(0, 0), P(0.35, 0), ...Array.from({ length: 11 }, (_, i) => { const a = -Math.PI / 2 + (i * Math.PI) / 5 + Math.PI; const r = i % 2 ? 0.14 : 0.32; return P(0.5 + r * Math.cos(a), -0.32 + r * Math.sin(a)); }), P(0.65, 0), P(1, 0)])],
  ['wave', 'Wave', () => line(wavePts(0.3))],
  ['scallop', 'Scallop', () => line(arc(0.5, 0, 0.5, Math.PI, 2 * Math.PI, 16))],
  ['vine', 'Vine', () => join(line(wavePts(0.25)), line([P(0.25, -0.25), P(0.35, -0.5), P(0.4, -0.3)]))],
  ['flower', 'Flower', () => join(line([P(0, 0), P(0.38, 0)]), ...Array.from({ length: 6 }, (_, k) => ring(0.5 + 0.18 * Math.cos((k * Math.PI) / 3), 0.18 * Math.sin((k * Math.PI) / 3), 0.1, 10)), line([P(0.62, 0), P(1, 0)]))],
  ['arrow', 'Arrow', () => line([P(0, 0), P(0.8, 0), P(0.65, -0.2), P(1, 0), P(0.65, 0.2), P(0.8, 0)])],
  ['diamond', 'Diamond', () => line([P(0, 0), P(0.2, 0), P(0.5, -0.3), P(0.8, 0), P(0.5, 0.3), P(0.2, 0), P(0.8, 0), P(1, 0)])],
  ['meander', 'Meander', () => line([P(0, 0.3), P(0, -0.3), P(0.6, -0.3), P(0.6, 0.1), P(0.3, 0.1), P(0.3, -0.1), P(0.4, -0.1), P(0.4, 0.3), P(1, 0.3)])],
  ['zigzag', 'Zigzag', () => line([P(0, 0), P(0.25, -0.3), P(0.5, 0), P(0.75, 0.3), P(1, 0)])],
  ['crenel', 'Crenel', () => line([P(0, 0), P(0.25, 0), P(0.25, -0.3), P(0.75, -0.3), P(0.75, 0), P(1, 0)])],
  ['circle', 'Circle', () => line([P(0, 0), ...arc(0.5, 0, 0.5, Math.PI, 3 * Math.PI, 20), P(1, 0)])],
  ['loop', 'Loop', () => line([P(0, 0), P(0.6, 0), ...arc(0.5, -0.15, 0.15, 0, -2 * Math.PI, 12), P(1, 0)])],
  ['tulip', 'Tulip', () => line([P(0, 0), P(0.4, 0), P(0.3, -0.35), P(0.42, -0.25), P(0.5, -0.4), P(0.58, -0.25), P(0.7, -0.35), P(0.6, 0), P(1, 0)])],
  ['fern', 'Fern', () => join(line([P(0, 0), P(1, 0)]), ...[0.2, 0.4, 0.6, 0.8].map((x) => line([P(x, 0), P(x + 0.08, -0.25)])), ...[0.3, 0.5, 0.7].map((x) => line([P(x, 0), P(x + 0.08, 0.25)])))],
  ['cross', 'Cross', () => join(line([P(0, 0), P(0.3, 0), P(0.7, -0.4)]), line([P(0.3, -0.4), P(0.7, 0), P(1, 0)]))],
  ['snowflake', 'Snowflake', () => join(line([P(0, 0), P(1, 0)]), line([P(0.5, -0.4), P(0.5, 0.4)]), line([P(0.25, -0.25), P(0.75, 0.25)]), line([P(0.25, 0.25), P(0.75, -0.25)]))],
  ['teardrop', 'Teardrop', () => line([P(0, 0), P(0.3, 0), ...arc(0.55, -0.15, 0.25, Math.PI * 0.8, Math.PI * 2.2, 12), P(0.3, 0), P(1, 0)])],
  ['clover', 'Clover', () => join(line([P(0, 0), P(1, 0)]), ring(0.5, -0.22, 0.12, 10), ring(0.38, -0.08, 0.12, 10), ring(0.62, -0.08, 0.12, 10))],
];

const PATTERNS: [string, string, () => Path][] = [
  ['diamond', 'Diamond lattice', () => join(line([P(0, 0.5), P(0.5, 0), P(1, 0.5), P(0.5, 1)], true))],
  ['brick', 'Brick', () => join(line([P(0, 0), P(1, 0)]), line([P(0, 0.5), P(1, 0.5)]), line([P(0.5, 0), P(0.5, 0.5)]), line([P(0, 0.5), P(0, 1)]))],
  ['wave', 'Waves', () => join(line(wavePts(0.12).map((p) => P(p.x, p.y + 0.25))), line(wavePts(0.12).map((p) => P(p.x, p.y + 0.75))))],
  ['basket', 'Basket weave', () => join(line([P(0, 0.25), P(0.5, 0.25)]), line([P(0, 0.4), P(0.5, 0.4)]), line([P(0.7, 0), P(0.7, 0.5)]), line([P(0.85, 0), P(0.85, 0.5)]))],
  ['scale', 'Scales', () => join(line(arc(0.5, 0, 0.5, 0, Math.PI, 12)))],
  ['chevron', 'Chevron', () => line([P(0, 0.75), P(0.5, 0.25), P(1, 0.75)])],
  ['circle', 'Circles', () => ring(0.5, 0.5, 0.35)],
  ['cross_hatch', 'Cross-hatch', () => join(line([P(0, 0), P(1, 1)]), line([P(1, 0), P(0, 1)]))],
  ['honeycomb', 'Honeycomb', () => line(Array.from({ length: 6 }, (_, k) => P(0.5 + 0.45 * Math.cos((k * Math.PI) / 3), 0.5 + 0.45 * Math.sin((k * Math.PI) / 3))), true)],
  ['stripe', 'Stripes', () => line([P(0, 0.5), P(1, 0.5)])],
  ['herringbone', 'Herringbone', () => join(line([P(0, 0), P(0.5, 0.5)]), line([P(0.5, 0.5), P(1, 0)]), line([P(0, 0.5), P(0.5, 1)]))],
  ['rings', 'Rings', () => join(ring(0.5, 0.5, 0.4), ring(0.5, 0.5, 0.2, 12))],
];

export function mockBuiltinMotifs(): MotifInfo[] {
  return [
    ...MOTIFS.map(([id, name, draw]) => ({ id: `builtin:${id}`, name, kind: 'motif' as const, path: draw() })),
    ...PATTERNS.map(([id, name, draw]) => ({ id: `builtin:${id}`, name, kind: 'pattern' as const, path: draw() })),
  ];
}

// ----- user motifs --------------------------------------------------------------------------------

/** The object's lines normalised as a motif (x 0..1, y centred on 0; very tall: height = 4 × length). */
export function mockMotifFromObject(o: KObject, polylines: Polyline[]): Motif {
  const lines = polylines.filter((l) => l.points.length >= 2);
  const pts = lines.flatMap((l) => l.points);
  const b = boundsOfPoints(pts);
  if (!b || !lines.length) throw new Error('The object has no lines to make a motif from.');
  const w = b.max.x - b.min.x;
  const h = b.max.y - b.min.y;
  const k = 1 / Math.max(w, h / 4, 1e-6);
  const cy = (b.min.y + b.max.y) / 2;
  const path: Path = { subpaths: lines.map((l) => ({ closed: l.closed, nodes: l.points.map((p): PathNode => ({ p: { x: (p.x - b.min.x) * k, y: (p.y - cy) * k }, kind: 'corner' })) })) };
  return { id: newId(), name: o.name || 'Motif', kind: 'motif', path };
}

// ----- split at a point (SM-04) -----------------------------------------------------------------------

/** Clip a ring to the half-plane n·p ≥ c (Sutherland–Hodgman). */
function clipRing(ring: Point[], n: Point, c: number): Point[] {
  const out: Point[] = [];
  const inside = (p: Point) => n.x * p.x + n.y * p.y >= c;
  for (let i = 0; i < ring.length; i++) {
    const a = ring[i];
    const b = ring[(i + 1) % ring.length];
    const ia = inside(a);
    const ib = inside(b);
    if (ia) out.push(a);
    if (ia !== ib) {
      const da = n.x * a.x + n.y * a.y - c;
      const db = n.x * b.x + n.y * b.y - c;
      const t = da / (da - db);
      out.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
    }
  }
  return out;
}

function nearestIndex(points: Point[], p: Point): number {
  let best = 0;
  let bd = Infinity;
  points.forEach((q, i) => {
    const d = dist(q, p);
    if (d < bd) {
      bd = d;
      best = i;
    }
  });
  return best;
}

/** The engine's "Split object" as a mock batch (part 1 keeps the object, part 2 follows it). */
export function mockSplitCommand(design: Design, id: ObjectId, world: Point): Command {
  const i = design.objects.findIndex((o) => o.id === id);
  const o = design.objects[i];
  if (!o) throw new Error('object not found');
  if (o.shape.type === 'text') throw new Error('Text cannot be split: convert it to objects first.');
  const inv = invert(o.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
  const p = applyAffine(inv, world);
  let a: KObject;
  let b: KObject;
  const s = o.shape;
  if (s.type === 'path' && isClosedPath(s.path)) {
    // a line through the point across the fill rows (fills), else vertical
    const ang = o.stitch.type === 'fill' ? ((o.stitch.angle_deg + 90) * Math.PI) / 180 : Math.PI / 2;
    const dir = { x: Math.cos(ang), y: Math.sin(ang) };
    const n = { x: -dir.y, y: dir.x };
    const c = n.x * p.x + n.y * p.y;
    const rings = flattenPath(s.path, 0.1).filter((l) => l.closed).map((l) => l.points);
    const first = rings[0]?.[0] ?? p;
    const side = n.x * first.x + n.y * first.y >= c ? 1 : -1;
    const keep = (sg: number) => rings.map((r) => clipRing(r, { x: n.x * sg, y: n.y * sg }, c * sg)).filter((r) => r.length >= 3);
    const ra = keep(side);
    const rb = keep(-side);
    if (!ra.length || !rb.length) throw new Error('The point does not cut the object.');
    a = { ...o, shape: { type: 'path', path: { subpaths: ra.map((r) => polylinePath(r, true).subpaths[0]) } } };
    b = { ...structuredClone(o), id: newId(), name: `${o.name} (2)`, shape: { type: 'path', path: { subpaths: rb.map((r) => polylinePath(r, true).subpaths[0]) } } };
  } else if (s.type === 'path') {
    // the nearest point on the line (projected onto its nearest segment)
    const pts = flattenPath(s.path, 0.05)[0]?.points ?? [];
    let best = { i: -1, q: p, d: Infinity, t: 0 };
    for (let k = 1; k < pts.length; k++) {
      const u = pts[k - 1];
      const v = pts[k];
      const vx = v.x - u.x;
      const vy = v.y - u.y;
      const t = Math.max(0, Math.min(1, ((p.x - u.x) * vx + (p.y - u.y) * vy) / (vx * vx + vy * vy || 1)));
      const q = { x: u.x + vx * t, y: u.y + vy * t };
      const dd = dist(q, p);
      if (dd < best.d) best = { i: k, q, d: dd, t };
    }
    if (best.i < 0 || (best.i === 1 && best.t < 0.02) || (best.i === pts.length - 1 && best.t > 0.98)) throw new Error('Split nearer the middle of the line.');
    a = { ...o, shape: { type: 'path', path: polylinePath([...pts.slice(0, best.i), best.q], false) } };
    b = { ...structuredClone(o), id: newId(), name: `${o.name} (2)`, shape: { type: 'path', path: polylinePath([best.q, ...pts.slice(best.i)], false) } };
  } else if (s.type === 'column') {
    const ra = flattenPath(s.rail_a, 0.05)[0]?.points ?? [];
    const rb = flattenPath(s.rail_b, 0.05)[0]?.points ?? [];
    const ka = nearestIndex(ra, p);
    const kb = nearestIndex(rb, p);
    if (ka <= 0 || ka >= ra.length - 1 || kb <= 0 || kb >= rb.length - 1) throw new Error('Split nearer the middle of the column.');
    a = { ...o, shape: { type: 'column', rail_a: polylinePath(ra.slice(0, ka + 1), false), rail_b: polylinePath(rb.slice(0, kb + 1), false), rungs: [] } };
    b = { ...structuredClone(o), id: newId(), name: `${o.name} (2)`, shape: { type: 'column', rail_a: polylinePath(ra.slice(ka), false), rail_b: polylinePath(rb.slice(kb), false), rungs: [] } };
  } else if (s.type === 'points') {
    const k = nearestIndex(s.points, p);
    if (k <= 0 || k >= s.points.length - 1) throw new Error('Split nearer the middle.');
    a = { ...o, shape: { type: 'points', points: s.points.slice(0, k + 1) } };
    b = { ...structuredClone(o), id: newId(), name: `${o.name} (2)`, shape: { type: 'points', points: s.points.slice(k) } };
  } else {
    const st = s.stitches;
    const k = nearestIndex(st, p);
    if (k <= 0 || k >= st.length - 1) throw new Error('Split nearer the middle.');
    a = { ...o, shape: { type: 'stitches', stitches: st.slice(0, k + 1) } };
    b = { ...structuredClone(o), id: newId(), name: `${o.name} (2)`, shape: { type: 'stitches', stitches: st.slice(k) } };
  }
  // pins go to the part they lie nearer; part 2 is in the same branch unit
  delete b.entry;
  delete a.exit;
  const branches = (design.branches ?? []).map((u) => (u.members.includes(id) ? { ...u, members: u.members.flatMap((m) => (m === id ? [m, b.id] : [m])) } : u));
  const cmds: Command[] = [
    { type: 'update_object', object: a },
    { type: 'add_object', object: b, index: i + 1 },
  ];
  if (design.branches?.some((u) => u.members.includes(id))) cmds.push({ type: 'set_branches', branches });
  return { type: 'batch', commands: cmds, label: 'Split object' };
}

// ----- appliqué batching (AP-06) ----------------------------------------------------------------------

export function mockBatchCommand(design: Design, ids: ObjectId[]): Command {
  const objs = design.objects.filter((o) => ids.includes(o.id) && o.stitch.type === 'applique' && o.shape.type === 'path' && isClosedPath(o.shape.path));
  if (objs.length < 2) throw new Error('Batch appliqué needs at least two appliqués with closed shapes.');
  const set = new Set(objs.map((o) => o.id));
  const units: BranchUnit[] = (design.branches ?? []).map((u) => ({ ...u, members: u.members.filter((m) => !set.has(m)) })).filter((u) => u.members.length >= 2);
  units.push({ id: newId(), members: objs.map((o) => o.id) });
  return { type: 'batch', commands: [{ type: 'set_branches', branches: units }], label: 'Batch appliqué' };
}

// ----- pins in the planned stream (SM-03) ----------------------------------------------------------------

/** Runs split after the needle point nearest each pin, with the function to insert there. */
export function mockPinnedRuns(o: KObject, runs: Point[][]): { runs: Point[][]; after: Map<number, 'trim' | 'stop' | 'tie_off'> } {
  const after = new Map<number, 'trim' | 'stop' | 'tie_off'>();
  if (!o.pins?.length) return { runs, after };
  let out = runs.map((r) => r.slice());
  for (const pin of o.pins) {
    let best: { r: number; i: number; d: number } | null = null;
    out.forEach((r, ri) =>
      r.forEach((p, i) => {
        const d = dist(p, pin.at);
        if (!best || d < best.d) best = { r: ri, i, d };
      }),
    );
    if (!best) continue;
    const { r, i } = best as { r: number; i: number };
    const run = out[r];
    if (i >= run.length - 1) {
      after.set(r, pin.kind);
      continue;
    }
    const head = run.slice(0, i + 1);
    const tail = run.slice(i);
    out = [...out.slice(0, r), head, tail, ...out.slice(r + 1)];
    // shift markers after r
    const shifted = new Map<number, 'trim' | 'stop' | 'tie_off'>();
    for (const [k, v] of after) shifted.set(k > r ? k + 1 : k, v);
    shifted.set(r, pin.kind);
    after.clear();
    for (const [k, v] of shifted) after.set(k, v);
  }
  return { runs: out, after };
}

// ----- lace checks (SP-02) -----------------------------------------------------------------------------

export function mockLaceWarnings(design: Design, boundsOf: (o: KObject) => { min: Point; max: Point } | null): Warning[] {
  if (!design.settings.lace) return [];
  const out: Warning[] = [];
  const objs = design.objects.filter((o) => o.visible && !o.guide);
  const boxes = new Map(objs.map((o) => [o.id, boundsOf(o)]));
  for (const o of objs) {
    const b = boxes.get(o.id);
    if (!b) continue;
    const centre = { x: (b.min.x + b.max.x) / 2, y: (b.min.y + b.max.y) / 2 };
    const lattice = o.stitch.type === 'open_fill' && o.stitch.pattern === 'lattice';
    const crossing = o.underlay.mode === 'manual' && o.underlay.layers.length > 0;
    if ((o.stitch.type === 'fill' || o.stitch.type === 'satin') && !lattice && !crossing)
      out.push({ severity: 'warning', code: 'lace_one_direction', message: 'Free-standing lace: an area has stitches in one direction only; it will unravel without the stabiliser. Add a crossing layer (lattice or underlay at another angle).', object: null, position: centre });
    if (objs.length > 1 && !objs.some((x) => x !== o && boxes.get(x.id) && rectsIntersect(b, boxes.get(x.id)!)))
      out.push({ severity: 'warning', code: 'lace_island', message: 'Free-standing lace: stitching is not connected to the rest of the lace; it will fall out when the stabiliser is washed away.', object: null, position: centre });
  }
  return out;
}
