// ui-hooping (K5): the mock engine's stand-ins for multi-hooping (D-58): `hoopingPlan` splits the
// stitches by hoop field (each stitch goes to the first hooping, in sewing order, whose field holds
// it — no colour edges, no overlap), outlines are the convex hulls of each object's part, and
// `exportHoopings` writes one fake machine file per hooping. The real split is the engine's.

import type { Design, Format, Hooping, HoopingPlan, HoopingSettings, KObject, NamedFile, Point, Polyline, Thread, Warning } from '@kasnak/engine-api'; // ui-k45: Hooping, HoopingSettings, Thread
import { hoopingFrame, inFrame, matchMarks, toLocal, type Frame } from '../hooping/geometry'; // ui-k45: matchMarks, toLocal, Frame
import { hoopingSettingsOf } from '../hooping/state'; // ui-k45
import type { StitchRecord } from '../lib/stitchBuffer'; // ui-k45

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
  const marks = mockRegistrationMarks(d); // ui-k45: registration marks (design mm)
  return {
    hoopings: hoopings.map((h, i) => ({ id: h.id, stitch_count: stitches[i], color_count: threads[i].size, outlines: outlines[i], marks_in: marks[i].in, marks_out: marks[i].out })),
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

// ----- ui-k45 (glyphLayout / hooping preview): live previews and one hooping's own stream -----------

/**
 * The design as `hoopingPlan(preview)` sees it: other hoopings and / or hooping settings, the
 * objects unchanged (the document is not touched).
 */
export function withHoopingPreview(d: Design, preview?: { hoopings?: Hooping[]; settings?: HoopingSettings } | null): Design {
  if (!preview || (!preview.hoopings && !preview.settings)) return d;
  return {
    ...d,
    hoopings: preview.hoopings ?? d.hoopings,
    settings: preview.settings ? { ...d.settings, hooping: { ...preview.settings } } : d.settings,
  };
}

/** Arm of a registration crosshair and its stitch length (mm). */
export const MOCK_MARK_ARM = 4;
const MARK_STEP = 1;
const BASTING_STEP = 4;

function segment(a: Point, b: Point, step: number, out: Point[]): void {
  const n = Math.max(1, Math.ceil(Math.hypot(b.x - a.x, b.y - a.y) / step));
  for (let i = 1; i <= n; i++) out.push({ x: a.x + ((b.x - a.x) * i) / n, y: a.y + ((b.y - a.y) * i) / n });
}

/** A crosshair like the engine's (`kasnak_plan::crosshair`): left → right → centre → up → down. */
export function mockCrosshair(at: Point, arm = MOCK_MARK_ARM): Point[] {
  const p = (dx: number, dy: number) => ({ x: at.x + dx, y: at.y + dy });
  const pts = [p(-arm, 0)];
  segment(p(-arm, 0), p(arm, 0), MARK_STEP, pts);
  segment(p(arm, 0), p(0, 0), MARK_STEP, pts);
  segment(p(0, 0), p(0, -arm), MARK_STEP, pts);
  segment(p(0, -arm), p(0, arm), MARK_STEP, pts);
  return pts;
}

/** The earlier hooping each hooping aligns to (its marks come from that overlap), -1 for none. */
function markSources(frames: Frame[]): number[] {
  return frames.map((f, k) => {
    for (let j = k - 1; j >= 0; j--) if (matchMarks(frames[j], f).length) return j;
    return -1;
  });
}

/**
 * Registration-mark centres per hooping (design mm) when `registration_marks` is on: `in` = sewn
 * first, on the overlap with the earlier hooping it aligns to; `out` = sewn last, the same points of
 * every later hooping aligning to it (like `HoopingPlan.hoopings[i].marks_in / marks_out`).
 */
export function mockRegistrationMarks(d: Design): { in: Point[]; out: Point[] }[] {
  const hoopings = d.hoopings ?? [];
  const out = hoopings.map(() => ({ in: [] as Point[], out: [] as Point[] }));
  if (!hoopingSettingsOf(d.settings).registration_marks) return out;
  const frames = hoopings.map(hoopingFrame);
  markSources(frames).forEach((j, k) => {
    if (j < 0) return;
    const pts = matchMarks(frames[j], frames[k]);
    out[k].in.push(...pts);
    out[j].out.push(...pts.map((p) => ({ ...p })));
  });
  return out;
}

/**
 * `hoopingPattern(index)` of the mock: hooping `index` as its file sews it, in **hoop coordinates**
 * (origin = hoop centre, hoop axes): its stitches (first hooping holding a stitch, like
 * `mockHoopingPlan`) with jumps / trims / colour changes, the registration marks sewn first (aligning
 * to the earlier hooping) and last (for the later ones) when `registration_marks` is on, and the
 * basting box (needle drops + `basting_margin`, inside the field) as its own first block in the
 * first thread when `baste_each` is on. Errors like the engine: no hoopings, or nothing to sew.
 */
export function mockHoopingPattern(d: Design, partsOf: PartsOf, index: number, trimAt = 3): { records: StitchRecord[]; threads: Thread[] } {
  const hoopings = d.hoopings ?? [];
  if (!hoopings.length) throw new Error('the design has no hoopings');
  if (!(index >= 0 && index < hoopings.length)) throw new Error(`no hooping ${index}`);
  const settings = hoopingSettingsOf(d.settings);
  const frames = hoopings.map(hoopingFrame);
  const f = frames[index];
  const local = (p: Point) => toLocal(f, p.x, p.y);
  // This hooping's runs, by thread, in sewing order.
  const parts: { thread: number; runs: Point[][] }[] = [];
  const sewnBy = new Set<number>();
  for (const o of d.objects) {
    for (const part of partsOf(o)) {
      const runs: Point[][] = [];
      for (const run of part.runs) {
        let cur: Point[] = [];
        for (const p of run) {
          const owner = frames.findIndex((x) => inFrame(x, p.x, p.y));
          if (owner >= 0) sewnBy.add(owner);
          if (owner === index) cur.push(local(p));
          else if (cur.length) {
            runs.push(cur);
            cur = [];
          }
        }
        if (cur.length) runs.push(cur);
      }
      if (!runs.length) continue;
      const last = parts[parts.length - 1];
      if (last && last.thread === part.thread) last.runs.push(...runs);
      else parts.push({ thread: part.thread, runs });
    }
  }
  if (!parts.length) throw new Error(`hooping ${index} sews nothing`);
  const regMarks = mockRegistrationMarks(d)[index];
  const marksIn = regMarks.in.map(local);
  const marksOut = regMarks.out.map(local);
  const firstSewn = hoopings.findIndex((_, k) => sewnBy.has(k));
  const baste = settings.baste_each || (firstSewn === index && (d.settings.basting ?? 'off') !== 'off');

  const records: StitchRecord[] = [];
  const threads: Thread[] = [];
  let block = -1;
  let last: Point | null = null;
  const threadOf = (slot: number): Thread => ({ ...(d.palette[slot] ?? { color: '#000000', name: '?' }) });
  const newBlock = (slot: number) => {
    if (last && block >= 0) records.push({ x: last.x, y: last.y, kind: 2, block }, { x: last.x, y: last.y, kind: 3, block });
    block++;
    threads.push(threadOf(slot));
  };
  const sew = (run: Point[]) => {
    if (!run.length) return;
    const start = run[0];
    if (last && Math.hypot(last.x - start.x, last.y - start.y) > 1) {
      if (Math.hypot(last.x - start.x, last.y - start.y) >= trimAt) records.push({ x: last.x, y: last.y, kind: 2, block });
      records.push({ x: start.x, y: start.y, kind: 1, block });
    } else if (!last) records.push({ x: start.x, y: start.y, kind: 1, block });
    for (const p of run) records.push({ x: p.x, y: p.y, kind: 0, block });
    last = run[run.length - 1];
  };

  newBlock(parts[0].thread);
  for (const m of marksIn) sew(mockCrosshair(m));
  if (baste) {
    const drops = parts.flatMap((p) => p.runs.flat());
    const xs = drops.map((p) => p.x);
    const ys = drops.map((p) => p.y);
    const margin = d.settings.basting_margin ?? 5;
    const x0 = Math.max(-f.hw + 1, Math.min(...xs) - margin);
    const x1 = Math.min(f.hw - 1, Math.max(...xs) + margin);
    const y0 = Math.max(-f.hh + 1, Math.min(...ys) - margin);
    const y1 = Math.min(f.hh - 1, Math.max(...ys) + margin);
    const ring = [{ x: x0, y: y0 }];
    segment({ x: x0, y: y0 }, { x: x1, y: y0 }, BASTING_STEP, ring);
    segment({ x: x1, y: y0 }, { x: x1, y: y1 }, BASTING_STEP, ring);
    segment({ x: x1, y: y1 }, { x: x0, y: y1 }, BASTING_STEP, ring);
    segment({ x: x0, y: y1 }, { x: x0, y: y0 }, BASTING_STEP, ring);
    sew(ring);
    // Basting is a block of its own (same thread as the first one).
    newBlock(parts[0].thread);
  }
  parts.forEach((p, i) => {
    if (i > 0) newBlock(p.thread);
    for (const run of p.runs) sew(run);
  });
  for (const m of marksOut) sew(mockCrosshair(m));
  const end = last as Point | null;
  if (end) records.push({ x: end.x, y: end.y, kind: 5, block: Math.max(0, block) });
  return { records, threads };
}
