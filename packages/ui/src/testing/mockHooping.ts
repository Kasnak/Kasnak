// ui-hooping (K5): the mock engine's stand-ins for multi-hooping (D-58): `hoopingPlan` splits the
// stitches by hoop field (each stitch goes to the first hooping, in sewing order, whose field holds
// it — no colour edges, no overlap), outlines are the convex hulls of each object's part, and
// `exportHoopings` writes one fake machine file per hooping. The real split is the engine's.

import type { Design, Format, HoopingPlan, KObject, NamedFile, Point, Polyline, Warning } from '@kasnak/engine-api';
import { hoopingFrame, inFrame } from '../hooping/geometry';

/** What an object sews: stitch runs per thread (the mock engine's `sewingParts`). */
export type PartsOf = (o: KObject) => { thread: number; runs: Point[][] }[];

function hull(points: Point[]): Point[] {
  const pts = [...points].sort((a, b) => a.x - b.x || a.y - b.y);
  if (pts.length < 3) return pts;
  const cross = (o: Point, a: Point, b: Point) => (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
  const lower: Point[] = [];
  for (const p of pts) {
    while (lower.length >= 2 && cross(lower[lower.length - 2], lower[lower.length - 1], p) <= 0) lower.pop();
    lower.push(p);
  }
  const upper: Point[] = [];
  for (let i = pts.length - 1; i >= 0; i--) {
    const p = pts[i];
    while (upper.length >= 2 && cross(upper[upper.length - 2], upper[upper.length - 1], p) <= 0) upper.pop();
    upper.push(p);
  }
  return lower.slice(0, -1).concat(upper.slice(0, -1));
}

/** Closed outline around a set of points: hull, or a 1 mm box for degenerate sets. */
function outlineOf(points: Point[]): Polyline {
  const h = hull(points);
  if (h.length >= 3) return { points: h, closed: true };
  const xs = points.map((p) => p.x);
  const ys = points.map((p) => p.y);
  const x0 = Math.min(...xs) - 0.5;
  const x1 = Math.max(...xs) + 0.5;
  const y0 = Math.min(...ys) - 0.5;
  const y1 = Math.max(...ys) + 0.5;
  return { points: [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }], closed: true };
}

export function mockHoopingPlan(d: Design, partsOf: PartsOf): HoopingPlan {
  const hoopings = d.hoopings ?? [];
  const frames = hoopings.map(hoopingFrame);
  const stitches = hoopings.map(() => 0);
  const threads = hoopings.map(() => new Set<number>());
  const outlines: Polyline[][] = hoopings.map(() => []);
  const uncovered: Polyline[] = [];
  let lost = 0;
  let lostAt: Point | null = null;
  for (const o of d.objects) {
    const per = new Map<number, Point[]>();
    for (const part of partsOf(o)) {
      for (const run of part.runs)
        for (const p of run) {
          const k = frames.findIndex((f) => inFrame(f, p.x, p.y));
          let list = per.get(k);
          if (!list) per.set(k, (list = []));
          list.push(p);
          if (k >= 0) {
            stitches[k]++;
            threads[k].add(part.thread);
          } else {
            lost++;
            lostAt ??= p;
          }
        }
    }
    for (const [k, pts] of per) {
      if (!pts.length) continue;
      if (k < 0) uncovered.push(outlineOf(pts));
      else outlines[k].push(outlineOf(pts));
    }
  }
  const warnings: Warning[] = [];
  if (lost) warnings.push({ severity: 'error', code: 'hooping_uncovered', message: `${lost} stitches are not in any hooping.`, object: null, position: lostAt });
  hoopings.forEach((h, i) => {
    if (!stitches[i]) warnings.push({ severity: 'warning', code: 'hooping_empty', message: `Hooping ${i + 1} sews nothing.`, object: null, position: h.center });
  });
  return {
    hoopings: hoopings.map((h, i) => ({ id: h.id, stitch_count: stitches[i], color_count: threads[i].size, outlines: outlines[i] })),
    uncovered,
    warnings,
  };
}

/** One fake machine file per hooping, in sewing order; refused while an area is not covered. */
export function mockHoopingFiles(d: Design, format: Format, plan: HoopingPlan): NamedFile[] {
  if (!(d.hoopings ?? []).length) throw new Error('The design has no hoopings.');
  if (plan.uncovered.length) throw new Error('Some of the design is not in any hooping.');
  const stem = (d.meta.name || 'design').replace(/[^\w-]+/g, '_');
  const n = plan.hoopings.length;
  return plan.hoopings.map((h, i) => ({
    name: `${stem}-${i + 1}.${format}`,
    bytes: new TextEncoder().encode(`MOCK ${format.toUpperCase()} hooping ${i + 1}/${n} ${h.stitch_count} stitches ${h.color_count} colours`),
  }));
}
