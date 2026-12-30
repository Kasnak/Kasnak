// A self-contained in-memory EngineApi for tests and the dev harness. It implements the full
// contract with simplified stitch generation (run, satin zig-zag, scan-line fill, rings,
// stroke-font text) so the UI can be exercised without the Rust engine. Not a reference for
// stitch quality.

import type {
  AiApi,
  AiProvider,
  AiProviderConfig,
  AiTurn,
  AutoDigitizeOptions,
  ColorPreview,
  Command,
  ConversionRow,
  Design,
  DesignStats,
  DocState,
  DocumentChangedEvent,
  EmbInfo,
  EngineApi,
  ExportOptions,
  FabricProfile,
  Features,
  FontList,
  FontRef,
  Format,
  HostApi,
  GeometryApi,
  ImportedChart,
  ImportReport,
  KObject,
  MachineImportOptions,
  MachineProfile,
  McpActivity,
  McpApi,
  McpStatus,
  ObjectId,
  Path,
  PatternData,
  PickedFile,
  Point,
  Polyline,
  RecoveryInfo,
  Rect,
  RenderOptions,
  ReportRequest,
  SvgImportOptions,
  Thread,
  ThreadChart,
  ThreadUsage,
  VectorExportOptions,
  Warning,
} from '@kasnak/engine-api';
import { DEFAULTS_VERSION, defaultFill, defaultLocks, defaultSatin, newObject } from '@kasnak/engine-api';
import { flattenPath, transformPolyline, polylinePath } from '../lib/bezier';
import {
  applyAffine,
  boundsOfPoints,
  dist,
  distToPolyline,
  IDENTITY_AFFINE,
  invert,
  pointInPolygon,
  rectsIntersect,
} from '../lib/geometry';
import { ellipsePath, rectanglePath } from '../lib/shapes';
import { decodeBuffer, encodeBuffer, type StitchRecord } from '../lib/stitchBuffer';
import { buildTimeline, timeModelFor } from '../lib/sim';
import { nearestThreads } from '../lib/color';
import { densityGridFromBuffer } from '../shell/density';
import { parseChartFileDetailed } from '../production/charts';
// ui-lettering (K4): lettering, envelopes, fonts, text to objects, roster export
import { envelopeLines, mockConvertFont, mockFontInfo, mockRosterFiles, mockTextParts, mockTextStrokes, mockTextToObjects } from './mockLettering';
// ui-hooping (K5): multi-hooping plan / export stand-ins
import { mockHoopingFiles, mockHoopingPlan } from './mockHooping';
import { mockHoopingPattern, withHoopingPreview } from './mockHooping'; // ui-k45 (glyphLayout / hooping preview)
import { mockGlyphLayout } from './mockLettering'; // ui-k45 (glyphLayout / hooping preview)
import type { Hooping, HoopingSettings } from '@kasnak/engine-api'; // ui-k45 (glyphLayout / hooping preview)
// ui-decor (K5): built-in motifs, motif from object, split at a point, appliqué batching, pins, lace check, link syncing
import { mockBatchCommand, mockBuiltinMotifs, mockLaceWarnings, mockMotifFromObject, mockPinnedRuns, mockSplitCommand } from './mockDecor';
import { syncLinks } from '../decor/linkGeometry';
import { booleanPath, breakApartPath, dividePaths, knifePath, offsetPath, pathOfRings, simplifyPath, strokeRing, unionAll, type Ring } from './mockGeometry';

// ----- catalogs ---------------------------------------------------------------------------------

const hoop = (id: string, name: string, width: number, height: number) => ({ id, name, width, height });

export const MOCK_MACHINES: MachineProfile[] = [
  {
    id: 'generic-vp3',
    brand: 'Generic',
    model: 'Pfaff / Husqvarna Viking (VP3)',
    formats: ['vp3'],
    needles: 1,
    trimmer: true,
    color_change: 'stop',
    trim_mode: { type: 'command' },
    max_stitch: 7,
    min_stitch: 0.3,
    max_jump: 12.7,
    trim_threshold: 2,
    hoops: [hoop('100x100', '100 × 100 mm', 100, 100), hoop('120x115', '120 × 115 mm', 120, 115), hoop('240x150', '240 × 150 mm', 240, 150)],
    notes: '',
  },
  {
    id: 'pfaff-creative-1.5',
    brand: 'Pfaff',
    model: 'Creative 1.5',
    class: 'home',
    formats: ['vp3'],
    needles: 1,
    trimmer: true,
    color_change: 'stop',
    trim_mode: { type: 'command' },
    max_stitch: 7,
    min_stitch: 0.3,
    max_jump: 12.7,
    trim_threshold: 2,
    hoops: [hoop('creative-120x115', 'creative 120 × 115', 120, 115), hoop('creative-240x150', 'creative 240 × 150', 240, 150)],
    notes: '',
  },
  {
    id: 'generic-dst',
    brand: 'Generic',
    model: 'Tajima-compatible multi-needle (DST)',
    formats: ['dst'],
    needles: 12,
    trimmer: true,
    color_change: 'needle_change',
    trim_mode: { type: 'jumps', count: 3 },
    max_stitch: 7,
    min_stitch: 0.3,
    max_jump: 12.1,
    trim_threshold: 2,
    hoops: [hoop('15cm', '15 cm round', 150, 150), hoop('30x30', '300 × 300 mm', 300, 300)],
    notes: '',
  },
  {
    id: 'generic-pes',
    brand: 'Generic',
    model: 'Brother / Baby Lock (PES)',
    formats: ['pes'],
    needles: 1,
    trimmer: true,
    color_change: 'stop',
    trim_mode: { type: 'command' },
    max_stitch: 7,
    min_stitch: 0.3,
    max_jump: 12.7,
    trim_threshold: 2,
    hoops: [hoop('100x100', '100 × 100 mm', 100, 100), hoop('130x180', '130 × 180 mm', 130, 180)],
    notes: '',
  },
  {
    id: 'generic-jef',
    brand: 'Generic',
    model: 'Janome (JEF)',
    formats: ['jef'],
    needles: 1,
    trimmer: true,
    color_change: 'stop',
    trim_mode: { type: 'command' },
    max_stitch: 7,
    min_stitch: 0.3,
    max_jump: 12.7,
    trim_threshold: 2,
    hoops: [hoop('sq14', 'SQ14 140 × 140 mm', 140, 140), hoop('sq20', 'SQ20 200 × 200 mm', 200, 200)],
    notes: '',
  },
  // MA-01: made-up entries shaped like the researched list (brand → model by class); not machine data.
  ...(
    [
      ['acme-stitch-100', 'Acme', 'Stitch 100', 'home', ['pes', 'dst'], 1, [{ ...hoop('acme-large', 'Large', 180, 130), included: true }, { ...hoop('acme-small', 'Small', 100, 100), included: false }]],
      ['acme-pro-10', 'Acme', 'Pro 10', 'home-multi', ['pes', 'dst'], 10, [hoop('acme-pro', 'Pro frame', 300, 200)]],
      ['zenith-z-1506', 'Zenith', 'Z-1506', 'industrial', ['dst'], 15, [{ ...hoop('zenith-round', 'Round 15', 150, 150), included: true }, { ...hoop('zenith-frame', 'Frame 500 × 400', 500, 400), included: false }]],
    ] as const
  ).map(
    ([id, brand, model, cls, formats, needles, hoops]): MachineProfile => ({
      id,
      brand,
      model,
      class: cls,
      formats: [...formats],
      needles,
      trimmer: true,
      color_change: needles > 1 ? 'needle_change' : 'stop',
      trim_mode: { type: 'command' },
      max_stitch: 7,
      min_stitch: 0.3,
      max_jump: 12.7,
      trim_threshold: 2,
      hoops: [...hoops],
      notes: '',
      ...(needles > 10 ? { heads: 6, cap: true } : {}),
      ...(id === 'acme-pro-10' ? { unverified: true, notes: 'File format assumed (PES): the maker’s pages name none.' } : {}),
    }),
  ),
];

export const MOCK_FABRICS: FabricProfile[] = [
  { id: 'woven-cotton', name: 'Woven cotton', spacing_factor: 1, pull_comp_add: 0, underlay: 'standard', notes: 'Tear-away stabiliser.' },
  { id: 'denim', name: 'Denim / canvas / twill', spacing_factor: 1, pull_comp_add: 0, underlay: 'standard', notes: 'Tear-away or cut-away stabiliser.' },
  { id: 'knit', name: 'Jersey / T-shirt knit', spacing_factor: 1.1, pull_comp_add: 0.2, underlay: 'strong', notes: "Cut-away stabiliser. Don't stretch the fabric in the hoop." },
  { id: 'towel', name: 'Towel / terry', spacing_factor: 1.1, pull_comp_add: 0.2, underlay: 'strong', notes: 'Water-soluble topping is essential.' },
  { id: 'felt', name: 'Felt', spacing_factor: 1, pull_comp_add: 0.05, underlay: 'light', notes: 'Light tear-away or none.' },
];

const DEFAULT_PALETTE: Thread[] = [
  { color: '#1b1b1b', name: 'Black' },
  { color: '#f5f5f0', name: 'White' },
  { color: '#c8102e', name: 'Red' },
  { color: '#0047ab', name: 'Royal Blue' },
  { color: '#00843d', name: 'Green' },
  { color: '#ffcd00', name: 'Yellow' },
  { color: '#ff8200', name: 'Orange' },
  { color: '#6d2077', name: 'Purple' },
  { color: '#8b5a2b', name: 'Brown' },
  { color: '#8a8d8f', name: 'Grey' },
];

/** A small generated chart (hue wheel × lightness) so colour matching has something to match. */
function mockChart(): ThreadChart {
  const threads: Thread[] = [];
  const hsl = (h: number, s: number, l: number) => {
    const a = s * Math.min(l, 1 - l);
    const f = (n: number) => {
      const k = (n + h / 30) % 12;
      const c = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
      return Math.round(c * 255)
        .toString(16)
        .padStart(2, '0');
    };
    return `#${f(0)}${f(8)}${f(4)}`;
  };
  let n = 1;
  for (let h = 0; h < 360; h += 20) {
    for (const l of [0.3, 0.5, 0.7]) {
      threads.push({ color: hsl(h, 0.75, l), name: `Mock ${n}`, brand: 'Mock', code: String(1000 + n) });
      n++;
    }
  }
  for (const l of [0.05, 0.3, 0.55, 0.8, 0.97]) threads.push({ color: hsl(0, 0, l), name: `Mock grey ${n}`, brand: 'Mock', code: String(1000 + n++) });
  return { id: 'mock-basic', name: 'Mock basic', threads };
}

function newDesign(): Design {
  return {
    meta: { name: 'Untitled', author: '', notes: '', created: null, modified: null },
    settings: { machine: 'generic-vp3', hoop: null, fabric: 'woven-cotton', travel_threshold: 2, trim_threshold: null, thread_chart: null, defaults_version: DEFAULTS_VERSION },
    palette: DEFAULT_PALETTE.map((t) => ({ ...t })),
    objects: [],
  };
}

const clone = <T>(v: T): T => structuredClone(v);

// ----- geometry of objects ----------------------------------------------------------------------

/** World-space outlines of an object. */
export function objectPolylines(o: KObject): Polyline[] {
  const m = o.transform ?? IDENTITY_AFFINE;
  const s = o.shape;
  switch (s.type) {
    // ui-lettering (K4): envelopes warp the shape before the transform (envelopeLines)
    case 'path':
      return envelopeLines(o, flattenPath(s.path, 0.1)).map((l) => transformPolyline(l, m));
    case 'column':
      return envelopeLines(o, [...flattenPath(s.rail_a, 0.1), ...flattenPath(s.rail_b, 0.1)]).map((l) => transformPolyline(l, m));
    case 'points':
      return [{ points: s.points.map((p) => applyAffine(m, p)), closed: false }];
    case 'stitches':
      return [{ points: s.stitches.filter((c) => c.kind === 'stitch').map((p) => applyAffine(m, p)), closed: false }];
    case 'text':
      return textStrokes(o).map((pts) => ({ points: pts, closed: false }));
  }
}

function textStrokes(o: KObject): Point[][] {
  // ui-lettering (K4): letters laid out like kasnak-text with per-letter adjustments, vertical
  // text and envelopes (testing/mockLettering.ts) (replaces the K3 layout).
  return o.shape.type === 'text' ? mockTextStrokes(o) : [];
}

// ----- geometry (D-46, GeometryApi.outline) ------------------------------------------------------

/**
 * The area an object covers (world mm), like the engine's `outline_of`: closed paths by their
 * outline (holes kept), columns by the area between the rails, open lines by their stroke (run
 * 0.5 mm, satin line its width), text by its (mock) glyph strokes.
 */
export function objectAreaRings(o: KObject): Ring[] {
  const m = o.transform ?? IDENTITY_AFFINE;
  const s = o.shape;
  const half = o.stitch.type === 'satin' ? Math.max(0.25, o.stitch.width / 2) : 0.25;
  switch (s.type) {
    case 'path': {
      const lines = flattenPath(s.path, 0.05).map((l) => transformPolyline(l, m));
      const closed = lines.filter((l) => l.closed && l.points.length >= 3).map((l) => l.points);
      const strokes = lines.filter((l) => !l.closed).map((l) => [strokeRing(l.points, half)]);
      return strokes.length ? unionAll([closed, ...strokes].filter((x) => x.length)) : closed;
    }
    case 'column': {
      const a = flattenPath(s.rail_a, 0.05)[0]?.points ?? [];
      const b = flattenPath(s.rail_b, 0.05)[0]?.points ?? [];
      const ring = [...a, ...b.slice().reverse()].map((p) => applyAffine(m, p));
      return ring.length >= 3 ? [ring] : [];
    }
    case 'text': {
      const w = Math.max(0.3, s.height_mm * 0.055 * s.weight);
      return unionAll(textStrokes(o).map((pts) => [strokeRing(pts, w)]));
    }
    case 'points':
      return [strokeRing(s.points.map((p) => applyAffine(m, p)), 0.25)];
    case 'stitches':
      return [strokeRing(s.stitches.filter((c) => c.kind === 'stitch').map((p) => applyAffine(m, p)), 0.25)];
  }
}

/** 1×1 transparent PNG (base64). */
const ONE_PIXEL_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';

/** Colours the mock colour-reduction preview reports (largest area first). */
const PREVIEW_COLORS = ['#2a9d8f', '#e9c46a', '#264653', '#f4a261', '#e76f51', '#8ab17d', '#1d3557', '#a8dadc'];

// ----- stitch generation (simplified) -------------------------------------------------------------

function resample(points: Point[], step: number, closed: boolean): Point[] {
  const pts = closed && points.length > 2 ? [...points, points[0]] : points;
  if (pts.length < 2) return pts.slice();
  const out: Point[] = [pts[0]];
  let carry = 0;
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1];
    const b = pts[i];
    const len = dist(a, b);
    let d = step - carry;
    while (d < len) {
      out.push({ x: a.x + ((b.x - a.x) * d) / len, y: a.y + ((b.y - a.y) * d) / len });
      d += step;
    }
    carry = len - (d - step);
    if (i === pts.length - 1 && dist(out[out.length - 1], b) > 0.2) out.push(b);
  }
  return out;
}

/** Zig-zag along `points`; with a fixed `angleDeg` every stitch runs in that direction. */
function zigzag(points: Point[], width: number, spacing: number, closed: boolean, angleDeg: number | null = null): Point[] {
  const c = resample(points, Math.max(0.2, spacing), closed);
  const out: Point[] = [];
  for (let i = 0; i < c.length; i++) {
    const a = c[Math.max(0, i - 1)];
    const b = c[Math.min(c.length - 1, i + 1)];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const l = Math.hypot(dx, dy) || 1;
    const fixed = angleDeg === null ? null : (angleDeg * Math.PI) / 180;
    const nx = fixed === null ? -dy / l : Math.cos(fixed);
    const ny = fixed === null ? dx / l : Math.sin(fixed);
    const side = i % 2 === 0 ? 1 : -1;
    out.push({ x: c[i].x + (nx * width * side) / 2, y: c[i].y + (ny * width * side) / 2 });
  }
  return out;
}

function scanFill(polys: Point[][], angleDeg: number, spacing: number, stitchLen: number): Point[][] {
  const r = (-angleDeg * Math.PI) / 180;
  const cos = Math.cos(r);
  const sin = Math.sin(r);
  const rot = (p: Point): Point => ({ x: p.x * cos - p.y * sin, y: p.x * sin + p.y * cos });
  const unrot = (p: Point): Point => ({ x: p.x * cos + p.y * sin, y: -p.x * sin + p.y * cos });
  const rp = polys.map((p) => p.map(rot));
  const b = boundsOfPoints(rp.flat());
  if (!b) return [];
  let sp = Math.max(0.25, spacing);
  while ((b.max.y - b.min.y) / sp > 700) sp *= 1.5;
  const rows: Point[][] = [];
  let row = 0;
  for (let y = b.min.y + sp / 2; y < b.max.y; y += sp, row++) {
    const xs: number[] = [];
    for (const poly of rp) {
      for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
        const a = poly[i];
        const c = poly[j];
        if (a.y > y !== c.y > y) xs.push(a.x + ((y - a.y) * (c.x - a.x)) / (c.y - a.y));
      }
    }
    xs.sort((p, q) => p - q);
    const segs: Point[][] = [];
    for (let k = 0; k + 1 < xs.length; k += 2) {
      const seg: Point[] = [{ x: xs[k], y }];
      const offset = ((row % 4) / 4) * stitchLen;
      let x = Math.ceil((xs[k] - offset) / stitchLen) * stitchLen + offset;
      for (; x < xs[k + 1] - 0.3; x += stitchLen) if (x > xs[k] + 0.3) seg.push({ x, y });
      seg.push({ x: xs[k + 1], y });
      segs.push(row % 2 === 0 ? seg : seg.reverse());
    }
    if (row % 2 === 1) segs.reverse();
    rows.push(...segs);
  }
  return rows.map((s) => s.map(unrot));
}

// ui-lettering (K4): the stitch helpers testing/mockLettering.ts sews text parts with
const MOCK_STITCH_HELPERS = { zigzag, resample };

/** ui-lettering (K4): what an object sews, by thread: nothing for hidden and guide objects (OS-13), parts for text. */
function sewingParts(o: KObject): { o: KObject; thread: number; runs: Point[][] }[] {
  if (!o.visible || o.guide) return [];
  if (o.shape.type === 'text') return mockTextParts(o, MOCK_STITCH_HELPERS).map((p) => ({ o, ...p }));
  return [{ o, thread: o.thread, runs: generateRuns(o) }];
}

/** Stitch runs of one object (world coordinates); each run starts after a jump. */
export function generateRuns(o: KObject): Point[][] {
  const st = o.stitch;
  if (o.shape.type === 'stitches') {
    const m = o.transform ?? IDENTITY_AFFINE;
    const runs: Point[][] = [[]];
    for (const c of o.shape.stitches) {
      if (c.kind === 'stitch') runs[runs.length - 1].push(applyAffine(m, c));
      else if (runs[runs.length - 1].length) runs.push([]);
    }
    return runs.filter((r) => r.length);
  }
  // ui-lettering (K4): shadow, letters (order, colours) and border (testing/mockLettering.ts)
  if (o.shape.type === 'text') return mockTextParts(o, MOCK_STITCH_HELPERS).flatMap((p) => p.runs);
  const lines = objectPolylines(o);
  // Satin column from two rails: stitch back and forth between points at equal arc length.
  if (o.shape.type === 'column') {
    const m = o.transform ?? IDENTITY_AFFINE;
    // ui-lettering (K4): both rails warped by the envelope (one box)
    const [ra, rb] = (() => {
      const la = flattenPath(o.shape.rail_a, 0.1);
      const all = envelopeLines(o, [...la, ...flattenPath(o.shape.rail_b, 0.1)]);
      return [all.slice(0, la.length), all.slice(la.length)];
    })();
    const a = ra.map((l) => transformPolyline(l, m))[0]?.points ?? [];
    const b = rb.map((l) => transformPolyline(l, m))[0]?.points ?? [];
    if (a.length < 2 || b.length < 2) return [];
    const spacing = st.type === 'satin' ? Math.max(0.3, st.spacing) : 0.4;
    const len = Math.max(polyLen(a), polyLen(b));
    const n = Math.max(2, Math.ceil(len / spacing));
    const out: Point[] = [];
    for (let i = 0; i <= n; i++) out.push(pointAt(i % 2 === 0 ? a : b, i / n));
    return [out];
  }
  switch (st.type) {
    case 'run': {
      const runs = lines.map((l) => resample(l.points, st.length, l.closed));
      if (st.repeats >= 3) return runs.map((r) => [...r, ...r.slice().reverse(), ...r]);
      return runs;
    }
    case 'satin': {
      const closed = lines.every((l) => l.closed);
      // Closed path with centre_line: a border of `width` along each outline.
      const fixed = st.angle_deg ?? null;
      if (closed && st.centre_line) return lines.map((l) => zigzag(l.points, st.width, st.spacing, true, fixed));
      // A ring with one hole (border): zig-zag between the two rings along their midline.
      if (closed && lines.length === 2 && lines[0].points.length === lines[1].points.length) {
        const [a, c] = lines;
        const mid = a.points.map((p, i) => ({ x: (p.x + c.points[i].x) / 2, y: (p.y + c.points[i].y) / 2 }));
        const w = dist(a.points[0], c.points[0]);
        return [zigzag(mid, w, st.spacing, true, fixed)];
      }
      // Satin filling a closed shape at a fixed angle: long stitches across the shape.
      if (closed && fixed !== null) {
        const rows = scanFill(lines.map((l) => l.points), fixed, st.spacing, 1e6);
        return [rows.flatMap((r) => [r[0], r[r.length - 1]])];
      }
      return lines.map((l) => zigzag(l.points, closed ? 3 : st.width, st.spacing, l.closed, fixed));
    }
    case 'fill':
      return scanFill(
        lines.filter((l) => l.closed).map((l) => l.points),
        st.angle_deg,
        st.spacing,
        st.stitch_length,
      );
    case 'contour': {
      const out: Point[][] = [];
      for (const l of lines) {
        const b = boundsOfPoints(l.points);
        if (!b) continue;
        const c = { x: (b.min.x + b.max.x) / 2, y: (b.min.y + b.max.y) / 2 };
        const size = Math.max(b.max.x - b.min.x, b.max.y - b.min.y) / 2;
        for (let k = 1; k > 0.05; k -= Math.max(0.4, st.spacing) / size) {
          out.push(resample(l.points.map((p) => ({ x: c.x + (p.x - c.x) * k, y: c.y + (p.y - c.y) * k })), st.stitch_length, true));
        }
      }
      return out;
    }
    case 'applique':
      // placement, tack-down, cover (the pattern stops after the first two stages)
      return [
        ...lines.map((l) => resample(l.points, 2.5, l.closed)),
        ...lines.map((l) => resample(l.points, 1.5, l.closed)),
        ...lines.map((l) => zigzag(l.points, st.cover_width, st.cover_spacing, l.closed)),
      ];
    case 'manual':
      return lines.map((l) => l.points);
    // ui-decor (K5): motif runs denser along the line, motif fills as rows (mock look only)
    case 'motif_run':
      return lines.map((l) => resample(l.points, Math.max(0.5, st.size / 4), l.closed));
    case 'motif_fill':
      return scanFill(
        lines.filter((l) => l.closed).map((l) => l.points),
        st.angle_deg,
        Math.max(0.5, st.spacing_y),
        Math.max(0.5, st.size / 2),
      );
    default:
      return lines.map((l) => resample(l.points, 2.5, l.closed));
  }
}

// ----- engine -------------------------------------------------------------------------------------

export interface MockEngineOptions {
  platform?: 'desktop' | 'web' | 'mobile';
  features?: Partial<Features>;
  /** Include the AI API (desktop). Default: platform === 'desktop'. */
  ai?: boolean;
  design?: Design;
  /** Artificial delay for every call (ms). */
  latencyMs?: number;
  /** Initial host settings. */
  settings?: Record<string, unknown>;
  recovery?: RecoveryInfo | null;
  /** Offer MCP (D-32). Default: true. Web: WebMCP, `mcpAvailable` says whether the browser has it. */
  mcp?: boolean;
  mcpAvailable?: boolean;
  /** Provide `readEmb` (D-34). Default: platform === 'desktop'. */
  emb?: boolean;
  /** What `readEmb` returns (default: a small preview with a title). */
  embInfo?: EmbInfo;
  /** Several documents / tabs (D-39): createDocument, activate, closeDocument. Default: true. */
  tabs?: boolean;
  /** Autosaves left by an unclean exit, per document (`host.takeRecoveries`, tabs only). */
  recoveries?: (RecoveryInfo & { docKey: string })[];
  /** More documents the host keeps alive (tabs before a reload): returned by listDocuments after the first. */
  moreDocuments?: Design[];
  /** Offer `geometry` (D-46 shaping calls). Default: true; false = an adapter without it. */
  geometry?: boolean;
  /** Offer `previewColors` (AD-04). Default: true. */
  previewColors?: boolean;
  /** Offer `densityGrid` (CV-23). Default: true. */
  densityGrid?: boolean;
  // ----- wave K3 (ui-production owns these fakes) -----
  /** Offer `report` (PDF reports, D-50). Default: true. */
  report?: boolean;
  /** Offer `exportVector` (OU-11, AP-05). Default: true. */
  exportVector?: boolean;
  /** Offer `importVector` (IO-02, PDF / AI). Default: true. */
  importVector?: boolean;
  /** Offer `setUserCharts` (CO-05, D-51). Default: true. */
  userCharts?: boolean;
  /** Report `DesignStats.thread_usage` (CO-13). Default: true. */
  threadUsage?: boolean;
  /** Offer `upgradeDefaults` (D-53). Default: true. */
  upgradeDefaults?: boolean;
  /** Offer `parseThreadChart` and `conversionTable` (CO-05, CO-06). Default: true. */
  chartHelpers?: boolean;
  /** Offer `lastImportReport` (IO-07). Default: true. */
  importReport?: boolean;
  /** Host `writeFile` / `revealPath` (export sets, recent exports). Default: platform === 'desktop'. */
  hostFiles?: boolean;
  // ----- wave K4 (ui-lettering owns these fakes, testing/mockLettering.ts) -----
  /** Offer `fontInfo` (LT-02, LT-15, LT-16). Default: true. */
  fontInfo?: boolean;
  /** Offer `textToObjects` (LT-18). Default: true. */
  textToObjects?: boolean;
  /** Offer `breakIntoColumns` (MA-16). Default: true. */
  breakIntoColumns?: boolean;
  /** Offer `convertFont` (LT-04). Default: platform === 'desktop'. */
  convertFont?: boolean;
  /** Offer `exportRoster` (LT-22). Default: true. */
  exportRoster?: boolean;
  /** Offer host `pickFolder`, answering this folder (null = cancelled). Default: not offered. */
  pickFolder?: string | null;
  // ----- wave K5 (ui-hooping, testing/mockHooping.ts) -----
  /** Offer `hoopingPlan` and `exportHoopings` (D-58). Default: true. */
  hooping?: boolean;
  // ----- wave K5 (ui-decor, testing/mockDecor.ts) -----
  /** Offer `builtinMotifs`, `motifFromObject`, `splitObjectAt`, `batchApplique` (D-59…D-61). Default: true. */
  decor?: boolean;
  // ----- ui-k45 (glyphLayout / hooping preview) -----
  /** Offer `glyphLayout` (LT-10). Default: true; false = an adapter without it (probe / outline estimate). */
  glyphLayout?: boolean;
  /** Offer `hoopingPattern` (D-58). Default: as `hooping`; false = the per-hooping view filters the design's stream. */
  hoopingPattern?: boolean;
}

/** A 64 px JPEG standing in for the preview embedded in an EMB file. */
const MOCK_EMB_PREVIEW =
  '/9j/4AAQSkZJRgABAQAAAQABAAD/4gHYSUNDX1BST0ZJTEUAAQEAAAHIAAAAAAQwAABtbnRyUkdCIFhZWiAH4AABAAEAAAAAAABhY3NwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQAA9tYAAQAAAADTLQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAlkZXNjAAAA8AAAACRyWFlaAAABFAAAABRnWFlaAAABKAAAABRiWFlaAAABPAAAABR3dHB0AAABUAAAABRyVFJDAAABZAAAAChnVFJDAAABZAAAAChiVFJDAAABZAAAAChjcHJ0AAABjAAAADxtbHVjAAAAAAAAAAEAAAAMZW5VUwAAAAgAAAAcAHMAUgBHAEJYWVogAAAAAAAAb6IAADj1AAADkFhZWiAAAAAAAABimQAAt4UAABjaWFlaIAAAAAAAACSgAAAPhAAAts9YWVogAAAAAAAA9tYAAQAAAADTLXBhcmEAAAAAAAQAAAACZmYAAPKnAAANWQAAE9AAAApbAAAAAAAAAABtbHVjAAAAAAAAAAEAAAAMZW5VUwAAACAAAAAcAEcAbwBvAGcAbABlACAASQBuAGMALgAgADIAMAAxADb/2wBDAA0JCgsKCA0LCgsODg0PEyAVExISEyccHhcgLikxMC4pLSwzOko+MzZGNywtQFdBRkxOUlNSMj5aYVpQYEpRUk//2wBDAQ4ODhMREyYVFSZPNS01T09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT0//wAARCABAAEADASIAAhEBAxEB/8QAGgAAAgMBAQAAAAAAAAAAAAAAAAYCBAcFA//EADAQAAMAAQIDBgUEAgMAAAAAAAECAwAEEQUGMRMhUWFxsQcSIkGhMkKBkRQjM0Ry/8QAFwEBAQEBAAAAAAAAAAAAAAAAAAMEAv/EAB8RAAICAQQDAAAAAAAAAAAAAAABAgQDERITIRQxQf/aAAwDAQACEQMRAD8A07DDIWrOEmraizmg3ZmOwA9cAnhijr+e9KjmXDNLTVuDsXP0r/H3P4zl05u5hqf9en0kR9vpJP5OdbWTlmhH2zQsMzxObuYJ/wDJp9JUDr9JBP8ARzq6DnvSUoJcT0tNGx/f+pf5+4/o42sRzQl6Y3YZCNZ3ktY0Wk2G6sp3BHrk85KHne09PCl7MEnNSzMfsBmZcX4pqeY9WXctLQzO0pA/q8z5+2NHxC1Lx4CmnQgHU2VWHio7/cDFSaCc1ReijbKQX0x28zgtqCc0mvyzUKPAZYjpb3G8pMw8egw0ke31U5Hox7/TGdFVECoAFA2AGZ7Nni0SXZKnU8jWUn0LFtLeA3rJlHj1GV6TSi/K6hh543uquhVwCpGxBxY1cew1VJDop7vTFazy6prsW6nj6Si+jy4TxXU8uatWRmpoKMO1ke/bzHn7/fNNhaeogl4uHnRQysD3EZl9EFJsjdGG2Nfw+1T24C8KHf8AxrMi+h2PuTmia+lamZzW1h8QtM9eApdP+vZWb0Pd7kYqTcUmrr0Yb5qN4y1EHjdFedB8rKw7iMzHi3C9Ty7qilA1NDRj2VR37eR88QfwW8LmtyPXSW7DVTqeinv9MZ0ZXQMhBUjcEYoTolFDIwYHwyxHVXgNpVZR4dRmezW5dGn2Sp2/H1jJdDO7KiFnICgbknFjV27fVUqOjHu9MLaq9xtWrMPDoMr0ok1+ajBR4nFatxatvsW7fkaRiugo4nNnboo3ONfw90rR4C+ocd+pszD/AMju9wcV+EcK1PMerCIGloZnelSP1eQ8/bNOhGengkYoEnNQqqOgAzRN/CtTC4LcyeQtKd5NKyK83GzKw3ByeGTNgo8Q5E0tHNeF6l9Ix/Yd2X33H5zlPyjzDMkJfSVA6fURv/YzQ8M63MnLDCXtGeJyjzDUgPfSSH3+ok/gZ1eH8iaWdO14nqqaxvsgHyL/AD37n8Y3YY3MRwwj6RCMZaeKxhNZzQbKqjYAZPDDOSh//9k=';

export interface MockEngine extends EngineApi {
  /** Test hooks. */
  mock: {
    /** File returned by the next host.openFile (null = cancel). */
    nextOpenFile: PickedFile | null | undefined;
    saved: { name: string; data: Uint8Array; path?: string }[];
    settings: Map<string, unknown>;
    autosaves: { name: string; kas: Uint8Array; docKey?: string }[];
    /** docKeys passed to host.clearRecovery (undefined = the legacy single autosave). */
    clearedRecoveries: (string | undefined)[];
    /** Every open document (tabs), in creation order; closed ones are removed. */
    documents(): MockEngine[];
    /** The document the UI activated last. */
    active(): MockEngine;
    /** Simulate the OS asking the running app to open files (second launch). */
    openFiles(files: PickedFile[]): void;
    /** Last selection the UI reported for this document (setSelection). */
    selection(): string[];
    urls: string[];
    calls: string[];
    getDesign(): Design;
    // ----- wave K3 -----
    /** `openFile` calls with their import options (IO-07). */
    openOptions: { name: string; options?: MachineImportOptions }[];
    /** `report` requests (D-50). */
    reports: ReportRequest[];
    /** `exportVector` options. */
    vectorExports: VectorExportOptions[];
    /** `renderPng` options. */
    renders: Partial<RenderOptions>[];
    /** `exportMachine` calls with their options. */
    exports: { format: Format; options?: ExportOptions }[];
    /** Charts last given to `setUserCharts`. */
    userCharts(): ThreadChart[];
    /** `host.writeFile` calls. */
    written: { path: string; data: Uint8Array }[];
    /** `host.revealPath` calls. */
    revealed: string[];
    // ----- wave K4 (ui-lettering) -----
    /** `exportRoster` calls. */
    rosterExports: { format: Format; options: { combined: boolean; colorway?: number | null } }[];
    /** File names given to `convertFont`. */
    convertedFonts: string[];
    // ----- wave K5 (ui-hooping) -----
    /** `exportHoopings` calls. */
    hoopingExports: { format: Format; options?: ExportOptions }[];
    // ----- ui-k45 (glyphLayout / hooping preview) -----
    /** The `preview` argument of every `hoopingPlan` call (null = the document's plan). */
    hoopingPlanPreviews: ({ hoopings?: Hooping[]; settings?: HoopingSettings } | null)[];
    /** Apply `command` as an external AI app would (one undo step) and emit the event. */
    externalChange(command: Command, label: string): void;
    /** Simulate an engine restart that reloads `design` (history lost) and emit the event. */
    restart(design?: Design): void;
  };
}

export function createMockEngine(opts: MockEngineOptions = {}): MockEngine {
  const platform = opts.platform ?? 'desktop';
  const web = platform === 'web';
  const features: Features = {
    ai: !web,
    autoDigitize: !web,
    systemFonts: !web,
    realisticRender: !web,
    advancedStitches: !web,
    productionSheet: !web,
    maxStitches: web ? 30000 : null,
    maxObjects: web ? 50 : null,
    ...opts.features,
  };
  const latency = opts.latencyMs ?? 0;
  const chart = mockChart();
  const settings = new Map<string, unknown>(Object.entries(opts.settings ?? {}));
  let recovery = opts.recovery ?? null;
  let recoveries = opts.recoveries ?? [];
  const clearedRecoveries: (string | undefined)[] = [];
  const openFilesListeners = new Set<(files: PickedFile[]) => void>();
  const tabs = opts.tabs ?? true;
  const saved: MockEngine['mock']['saved'] = [];
  const autosaves: MockEngine['mock']['autosaves'] = [];
  const urls: string[] = [];
  const calls: string[] = [];
  const hooks = { nextOpenFile: undefined as PickedFile | null | undefined };
  // wave K3 recorders (shared by every document, like `calls`)
  const openOptions: MockEngine['mock']['openOptions'] = [];
  const reports: ReportRequest[] = [];
  const vectorExports: VectorExportOptions[] = [];
  const renders: Partial<RenderOptions>[] = [];
  const machineExports: MockEngine['mock']['exports'] = [];
  const written: MockEngine['mock']['written'] = [];
  const revealed: string[] = [];
  // ui-lettering (K4) recorders
  const rosterExports: MockEngine['mock']['rosterExports'] = [];
  const convertedFonts: string[] = [];
  // ui-hooping (K5) recorder
  const hoopingExports: MockEngine['mock']['hoopingExports'] = [];
  const hoopingPlanPreviews: MockEngine['mock']['hoopingPlanPreviews'] = []; // ui-k45 (glyphLayout / hooping preview)
  let userCharts: ThreadChart[] = [];
  const hostFiles = opts.hostFiles ?? platform === 'desktop';

  const delay = async <T>(name: string, v: () => T): Promise<T> => {
    calls.push(name);
    if (latency) await new Promise((r) => setTimeout(r, latency));
    return v();
  };

  const host: HostApi = {
    async openFile(o) {
      calls.push('host.openFile');
      if (hooks.nextOpenFile !== undefined) {
        const f = hooks.nextOpenFile;
        hooks.nextOpenFile = undefined;
        return f;
      }
      if (typeof document === 'undefined' || typeof navigator !== 'undefined' && /jsdom/i.test(navigator.userAgent)) return null;
      return new Promise<PickedFile | null>((resolve) => {
        const input = document.createElement('input');
        input.type = 'file';
        input.accept = o.filters.flatMap((f) => f.extensions.map((e) => `.${e}`)).join(',');
        input.onchange = async () => {
          const file = input.files?.[0];
          if (!file) return resolve(null);
          resolve({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) });
        };
        input.click();
      });
    },
    async saveFile(o) {
      calls.push('host.saveFile');
      saved.push({ name: o.defaultName, data: o.data, path: o.path });
      if (typeof document !== 'undefined' && typeof URL.createObjectURL === 'function' && !/jsdom/i.test(navigator.userAgent)) {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([o.data as BlobPart]));
        a.download = o.defaultName;
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 1000);
      }
      return { name: o.defaultName, path: platform === 'desktop' ? (o.path ?? `C:/Mock/${o.defaultName}`) : undefined };
    },
    async loadSetting<T>(key: string) {
      return (settings.has(key) ? (settings.get(key) as T) : null) as T | null;
    },
    async saveSetting<T>(key: string, value: T) {
      settings.set(key, value);
    },
    async autosave(name, kas, docKey) {
      autosaves.push({ name, kas, docKey });
    },
    async takeRecovery() {
      const r = recovery;
      recovery = null;
      return r;
    },
    async clearRecovery(docKey) {
      clearedRecoveries.push(docKey);
      if (docKey !== undefined) recoveries = recoveries.filter((r) => r.docKey !== docKey);
      else {
        recovery = null;
        if (platform === 'desktop') recoveries = []; // host.rs: no key = every document
      }
    },
    ...(tabs
      ? {
          async takeRecoveries() {
            const r = recoveries;
            recoveries = [];
            return r;
          },
          onOpenFiles(listener: (files: PickedFile[]) => void) {
            openFilesListeners.add(listener);
            return () => void openFilesListeners.delete(listener);
          },
        }
      : {}),
    ...(hostFiles
      ? {
          async writeFile(path: string, data: Uint8Array) {
            calls.push('host.writeFile');
            written.push({ path, data });
          },
          // Files written earlier in this mock count as existing: `a.pes` → `a (2).pes`.
          async writeNewFile(path: string, data: Uint8Array) {
            calls.push('host.writeNewFile');
            const dot = path.lastIndexOf('.');
            let free = path;
            for (let n = 2; written.some((w) => w.path === free); n++) free = `${path.slice(0, dot)} (${n})${path.slice(dot)}`;
            written.push({ path: free, data });
            return free;
          },
          async revealPath(path: string) {
            calls.push('host.revealPath');
            revealed.push(path);
          },
        }
      : {}),
    // ui-lettering (K4): roster export into a folder (opt-in)
    ...(opts.pickFolder !== undefined
      ? {
          async pickFolder() {
            calls.push('host.pickFolder');
            return opts.pickFolder ?? null;
          },
        }
      : {}),
    async openUrl(url) {
      urls.push(url);
      if (typeof window !== 'undefined' && typeof window.open === 'function' && !/jsdom/i.test(navigator.userAgent)) window.open(url, '_blank', 'noopener');
    },
  };

  const ai = (opts.ai ?? !web) ? createMockAi(() => (activeDoc ?? docs[0]).mock.getDesign()) : null;

  // ----- MCP (D-32) -----
  let mcpEnabled = false;
  let token = 'mock-token-0001';
  const activity: McpActivity[] = [];
  const mcpStatus = (): McpStatus => ({
    transport: web ? 'webmcp' : 'http',
    enabled: mcpEnabled,
    available: web ? (opts.mcpAvailable ?? false) : true,
    url: web ? null : 'http://127.0.0.1:47123/mcp',
    token: web ? null : token,
    snippets: web
      ? []
      : [
          { client: 'Claude Desktop', text: JSON.stringify({ mcpServers: { kasnak: { command: 'kasnak-mcp', args: ['--app'] } } }, null, 2) },
          { client: 'Claude Code', text: `claude mcp add --transport http kasnak http://127.0.0.1:47123/mcp --header "Authorization: Bearer ${token}"` },
        ],
    activity: activity.slice(0, 50),
  });
  const mcp: McpApi | null =
    opts.mcp === false
      ? null
      : {
          status: async () => mcpStatus(),
          setEnabled: async (on) => {
            if (web && !(opts.mcpAvailable ?? false) && on) return mcpStatus();
            mcpEnabled = on;
            return mcpStatus();
          },
          regenerateToken: async () => {
            token = `mock-token-${Math.random().toString(16).slice(2, 10)}`;
            return mcpStatus();
          },
        };

  // ----- documents (one per tab, D-39) -----
  const docs: MockEngine[] = [];
  let activeDoc: MockEngine | null = null;
  let docCounter = 0;

  const makeDocument = (initial?: Design): MockEngine => {
    const documentId = `mock-doc-${++docCounter}`;
    let uiSelection: string[] = [];
    let design: Design = initial ? clone(initial) : newDesign();
    let revision = 1;
    // IO-07: what the import options changed in the last machine file opened (null = none yet).
    let importReport: ImportReport | null = null;
    const assets = new Map<string, Uint8Array>();
    const undoStack: { design: Design; label: string }[] = [];
    const redoStack: { design: Design; label: string }[] = [];
    const docState = (): DocState => ({
      revision,
      canUndo: undoStack.length > 0,
      canRedo: redoStack.length > 0,
      undoLabel: undoStack[undoStack.length - 1]?.label ?? null,
      redoLabel: redoStack[redoStack.length - 1]?.label ?? null,
    });

    const labelOf = (c: Command): string => {
      switch (c.type) {
        case 'batch':
          return c.label;
        case 'add_object':
          return 'Add object';
        case 'update_object':
          return 'Edit object';
        case 'remove_objects':
          return 'Delete';
        case 'reorder':
          return 'Reorder';
        case 'set_palette':
          return 'Edit palette';
        case 'set_settings':
          return 'Settings';
        case 'set_meta':
          return 'Rename';
        case 'set_backdrop':
          return 'Tracing image';
        case 'set_groups':
          return 'Change groups';
        case 'set_guides':
          return 'Change guides';
        case 'set_colorways':
          return 'Change colorways';
        case 'set_hoopings':
          return 'Change hoopings';
        case 'set_motifs':
          return 'Change motifs';
        case 'set_roster':
          return 'Change name list';
        case 'set_links':
          return 'Change linked copies';
        case 'set_branches':
          return 'Change branching';
        case 'set_styles':
          return 'Change styles';
        case 'set_hidden_issues':
          return 'Hide or show issues';
        case 'set_comments':
          return 'Change comments';
      }
    };

    // Canvas comments (mirrors the engine): attached ones follow their object's transform; a
    // comment whose object is gone is detached and stays where it was.
    const followComments = (d: Design, before: KObject, after: KObject): void => {
      const inv = invert(before.transform ?? IDENTITY_AFFINE);
      if (!inv || JSON.stringify(before.transform ?? null) === JSON.stringify(after.transform ?? null)) return;
      for (const cm of d.comments ?? []) if (cm.object === after.id) cm.at = applyAffine(after.transform ?? IDENTITY_AFFINE, applyAffine(inv, cm.at));
    };
    const detachComments = (d: Design): void => {
      const ids = new Set(d.objects.map((o) => o.id));
      for (const cm of d.comments ?? []) if (cm.object && !ids.has(cm.object)) cm.object = null;
    };

    // Mirrors Rust Design::prune_groups (D-43): stale members, missing parents, empty groups.
    const pruneGroups = (d: Design): void => {
      if (!d.groups) return;
      const ids = new Set(d.objects.map((o) => o.id));
      const seen = new Set<string>();
      for (const g of d.groups) g.members = g.members.filter((m) => ids.has(m) && !seen.has(m) && (seen.add(m), true));
      for (;;) {
        const gids = new Set(d.groups.map((g) => g.id));
        for (const g of d.groups) if (g.parent && (!gids.has(g.parent) || g.parent === g.id)) g.parent = null;
        const parents = new Set<string>(d.groups.flatMap((g) => (g.parent ? [g.parent] : [])));
        const before = d.groups.length;
        d.groups = d.groups.filter((g): boolean => g.members.length > 0 || parents.has(g.id));
        if (d.groups.length === before) break;
      }
    };

    const applyTo = (d: Design, c: Command): void => {
      switch (c.type) {
        case 'add_object': {
          if (d.objects.some((o) => o.id === c.object.id)) throw new Error('duplicate object id');
          if (c.object.thread >= d.palette.length) throw new Error('thread index out of range');
          const idx = c.index == null ? d.objects.length : Math.max(0, Math.min(d.objects.length, c.index));
          d.objects.splice(idx, 0, clone(c.object));
          break;
        }
        case 'update_object': {
          const i = d.objects.findIndex((o) => o.id === c.object.id);
          if (i < 0) throw new Error('object not found');
          const before = d.objects[i];
          d.objects[i] = clone(c.object);
          followComments(d, before, d.objects[i]);
          break;
        }
        case 'remove_objects':
          d.objects = d.objects.filter((o) => !c.ids.includes(o.id));
          pruneGroups(d);
          detachComments(d);
          break;
        case 'reorder': {
          const map = new Map(d.objects.map((o) => [o.id, o]));
          if (c.ids.length !== d.objects.length || c.ids.some((id) => !map.has(id))) throw new Error('reorder: ids must be a permutation');
          d.objects = c.ids.map((id) => map.get(id)!);
          break;
        }
        case 'set_palette':
          if (c.palette.length === 0) throw new Error('palette cannot be empty');
          d.palette = clone(c.palette);
          break;
        case 'set_settings':
          d.settings = clone(c.settings);
          break;
        case 'set_meta':
          d.meta = clone(c.meta);
          break;
        case 'set_backdrop':
          if (c.backdrop && !assets.has(c.backdrop.asset)) throw new Error('unknown asset');
          d.backdrop = c.backdrop ? clone(c.backdrop) : null;
          break;
        case 'set_groups':
          d.groups = clone(c.groups);
          pruneGroups(d);
          break;
        case 'set_guides':
          d.guides = clone(c.guides);
          break;
        case 'set_colorways':
          d.colorways = clone(c.colorways);
          break;
        case 'set_hoopings':
          d.hoopings = clone(c.hoopings);
          break;
        case 'set_motifs':
          d.motifs = clone(c.motifs);
          break;
        case 'set_roster':
          d.roster = c.roster ? clone(c.roster) : null;
          break;
        case 'set_links':
          d.links = clone(c.links);
          break;
        case 'set_branches':
          d.branches = clone(c.branches);
          break;
        case 'set_styles':
          d.styles = clone(c.styles);
          break;
        case 'set_hidden_issues':
          d.hidden_issues = clone(c.hidden);
          break;
        case 'set_comments':
          d.comments = clone(c.comments);
          detachComments(d);
          break;
        case 'batch':
          for (const sub of c.commands) applyTo(d, sub);
          break;
      }
    };

    const commit = (c: Command) => {
      const next = clone(design);
      applyTo(next, c);
      syncLinks(next); // ui-decor (K5, D-59): the engine rewrites linked copies after every command
      if (next.objects.some((o) => o.thread >= next.palette.length)) throw new Error('thread index out of range');
      undoStack.push({ design, label: labelOf(c) });
      redoStack.length = 0;
      design = next;
      revision++;
    };

    const machineOf = (d: Design) => MOCK_MACHINES.find((m) => m.id === d.settings.machine) ?? MOCK_MACHINES[0];

    const buildPattern = (d: Design): { records: StitchRecord[]; threads: Thread[] } => {
      const records: StitchRecord[] = [];
      const threads: Thread[] = [];
      let block = -1;
      let curThread = -1;
      let last: Point | null = null;
      const trimAt = d.settings.trim_threshold ?? machineOf(d).trim_threshold;
      // ui-lettering (K4): guides are never stitched; text sews in parts with their own threads (sewingParts)
      for (const part of d.objects.flatMap(sewingParts)) {
        const o = part.o;
        // ui-decor (K5, SM-03): runs split at pinned machine functions (trim / stop after that needle point)
        const pinned = mockPinnedRuns(o, part.runs.filter((r) => r.length > 0));
        const runs = pinned.runs;
        if (!runs.length) continue;
        if (part.thread !== curThread) {
          if (last && block >= 0) records.push({ x: last.x, y: last.y, kind: 2, block }, { x: last.x, y: last.y, kind: 3, block });
          block++;
          curThread = part.thread;
          threads.push(clone(d.palette[part.thread] ?? { color: '#000000', name: '?' }));
        }
        // Appliqué: a machine stop after the placement and after the tack-down stage.
        const stage = o.stitch.type === 'applique' ? runs.length / 3 : 0;
        for (const [ri, run] of runs.entries()) {
          if (stage > 0 && (ri === stage || ri === 2 * stage) && last) records.push({ x: last.x, y: last.y, kind: 4, block });
          const start = run[0];
          if (last && dist(last, start) > 1) {
            if (dist(last, start) >= trimAt) records.push({ x: last.x, y: last.y, kind: 2, block });
            records.push({ x: start.x, y: start.y, kind: 1, block });
          } else if (!last) records.push({ x: start.x, y: start.y, kind: 1, block });
          for (const p of run) records.push({ x: p.x, y: p.y, kind: 0, block });
          last = run[run.length - 1];
          // ui-decor (K5, SM-03)
          const fn = pinned.after.get(ri);
          if (fn === 'trim') records.push({ x: last.x, y: last.y, kind: 2, block });
          else if (fn === 'stop') records.push({ x: last.x, y: last.y, kind: 4, block });
        }
      }
      if (last) records.push({ x: last.x, y: last.y, kind: 5, block: Math.max(0, block) });
      return { records, threads };
    };

    const patternData = (d: Design): PatternData => {
      const { records, threads } = buildPattern(d);
      return { revision, buffer: encodeBuffer(records), threads };
    };

    const boundsOf = (o: KObject): Rect | null => {
      const runs = generateRuns(o);
      const pts = runs.flat();
      const outline = objectPolylines(o).flatMap((l) => l.points);
      return boundsOfPoints(pts.length ? [...pts, ...outline] : outline);
    };

    const stats = (d: Design): DesignStats => {
      const { records, threads } = buildPattern(d);
      let stitches = 0;
      let jumps = 0;
      let trims = 0;
      let colors = 0;
      let stops = 0;
      for (const r of records) {
        if (r.kind === 0) stitches++;
        else if (r.kind === 1) jumps++;
        else if (r.kind === 2) trims++;
        else if (r.kind === 3) colors++;
        else if (r.kind === 4) stops++;
      }
      // The engine's time model (docs/engine/engine.md §6), like the simulator's.
      const tl = buildTimeline(decodeBuffer(encodeBuffer(records)), timeModelFor(machineOf(d)));
      // CO-13: thread per palette slot (mock: path + 0.8 mm take-up per stitch, bobbin 35 % of the path).
      const usage = new Map<number, ThreadUsage>();
      const slotOfBlock = blockSlots(d);
      let prev: { x: number; y: number } | null = null;
      for (const r of records) {
        if (r.kind === 0) {
          const slot = slotOfBlock[r.block] ?? 0;
          let u = usage.get(slot);
          if (!u) usage.set(slot, (u = { thread: slot, stitches: 0, top_m: 0, bobbin_m: 0 }));
          const len = prev ? dist(prev, r) : 0;
          u.stitches++;
          u.top_m += (len + 0.8) / 1000;
          u.bobbin_m += (len * 0.35) / 1000;
        }
        prev = r;
      }
      const b = boundsOfPoints(records.filter((r) => r.kind === 0));
      return {
        object_count: d.objects.length,
        stitch_count: stitches,
        jump_count: jumps,
        trim_count: trims,
        color_changes: colors,
        stops,
        thread_count: threads.length,
        distinct_threads: new Set(d.objects.map((o) => o.thread)).size,
        width_mm: b ? b.max.x - b.min.x : 0,
        height_mm: b ? b.max.y - b.min.y : 0,
        estimated_seconds: tl.total,
        ...(opts.threadUsage === false ? {} : { thread_usage: [...usage.values()] }),
      };
    };

    /** Palette slot of every colour block of `buildPattern` (one block per run of visible stitched objects of one slot). */
    const blockSlots = (d: Design): number[] => {
      const out: number[] = [];
      let cur = -1;
      // ui-lettering (K4): like buildPattern (sewingParts)
      for (const part of d.objects.flatMap(sewingParts)) {
        if (!part.runs.some((r) => r.length)) continue;
        if (part.thread !== cur) {
          out.push(part.thread);
          cur = part.thread;
        }
      }
      return out;
    };

    /** The design with colourway `cw` as its palette (D-49), for exports and renders. */
    const withColorway = (d: Design, cw: number | null | undefined): Design => {
      if (cw === null || cw === undefined) return d;
      const way = d.colorways?.[cw];
      if (!way) throw new Error(`unknown colourway ${cw}`);
      return { ...d, palette: d.palette.map((t, i) => way.threads[i] ?? t) };
    };

    /** SVG / DXF of outlines, stitch lines or appliqué cut pieces (OU-11, AP-05; mock geometry). */
    const vectorFile = (o: VectorExportOptions): Uint8Array => {
      const d = withColorway(design, o.colorway);
      const lines: { points: Point[]; closed: boolean; color: string }[] = [];
      for (const obj of d.objects) {
        if (!obj.visible) continue;
        const color = d.palette[obj.thread]?.color ?? '#000000';
        if (o.content === 'stitches') for (const run of generateRuns(obj)) lines.push({ points: run, closed: false, color });
        else if (o.content === 'outlines' || obj.stitch.type === 'applique') for (const l of objectPolylines(obj)) lines.push({ points: l.points, closed: l.closed, color: o.content === 'outlines' ? color : '#000000' });
      }
      if (!lines.length) throw new Error(o.content === 'applique_pieces' ? 'The design has no appliqué pieces.' : 'Nothing to export.');
      const pts = lines.map((l) => ({ ...l, points: l.points.map((q) => ({ x: o.mirror ? -q.x : q.x, y: q.y })) }));
      if (o.format === 'dxf') {
        const body = pts.map((l) => ['0', 'LWPOLYLINE', '8', 'KASNAK', '90', String(l.points.length), '70', l.closed ? '1' : '0', ...l.points.flatMap((q) => ['10', q.x.toFixed(3), '20', (-q.y).toFixed(3)])].join('\n')).join('\n');
        return new TextEncoder().encode(`0\nSECTION\n2\nENTITIES\n${body}\n0\nENDSEC\n0\nEOF\n`);
      }
      const b = boundsOfPoints(pts.flatMap((l) => l.points)) ?? { min: { x: 0, y: 0 }, max: { x: 1, y: 1 } };
      const vb = `${b.min.x.toFixed(2)} ${b.min.y.toFixed(2)} ${Math.max(1, b.max.x - b.min.x).toFixed(2)} ${Math.max(1, b.max.y - b.min.y).toFixed(2)}`;
      const body = pts.map((l) => `<${l.closed ? 'polygon' : 'polyline'} fill="none" stroke="${l.color}" stroke-width="0.2" points="${l.points.map((q) => `${q.x.toFixed(2)},${q.y.toFixed(2)}`).join(' ')}"/>`).join('');
      return new TextEncoder().encode(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}" width="${(b.max.x - b.min.x).toFixed(2)}mm" height="${(b.max.y - b.min.y).toFixed(2)}mm">${body}</svg>`);
    };

    const validate = (d: Design): Warning[] => {
      const out: Warning[] = [];
      const m = machineOf(d);
      const h = m.hoops.find((x) => x.id === d.settings.hoop) ?? m.hoops[0];
      for (const o of d.objects) {
        const b = boundsOf(o);
        const center = b ? { x: (b.min.x + b.max.x) / 2, y: (b.min.y + b.max.y) / 2 } : null;
        if (o.shape.type === 'text' && o.shape.height_mm < 4)
          out.push({ severity: 'warning', code: 'text_too_small', message: 'Text smaller than 4 mm may not sew cleanly.', object: o.id, position: center });
        if (o.stitch.type === 'satin' && o.shape.type === 'path' && o.stitch.width > 10)
          out.push({ severity: 'warning', code: 'satin_too_wide', message: 'Satin wider than 10 mm will snag; use fill or split satin.', object: o.id, position: center });
        if (o.stitch.type === 'fill' && o.stitch.spacing < 0.3)
          out.push({ severity: 'warning', code: 'too_dense', message: 'Very dense fill: risk of puckering and thread breaks.', object: o.id, position: center });
      }
      const st = stats(d);
      // ui-hooping (K5, D-58): a design with hoopings is checked per hooping (hoopingPlan), not against one hoop
      if (h && !(d.hoopings?.length) && (st.width_mm > h.width || st.height_mm > h.height))
        out.push({ severity: 'error', code: 'hoop_too_small', message: `The design (${st.width_mm.toFixed(0)} × ${st.height_mm.toFixed(0)} mm) is larger than the hoop.`, object: null, position: null });
      // ui-decor (K5, SP-02): the free-standing lace check
      out.push(...mockLaceWarnings(d, boundsOf));
      return out;
    };

    const fakeImportedObject = (name: string): { objects: KObject[]; threads: Thread[] } => {
      const stitches = [] as { x: number; y: number; kind: 'stitch' | 'jump' | 'trim' }[];
      for (let i = 0; i < 900; i++) {
        const a = i * 0.21;
        const r = 4 + i * 0.035;
        stitches.push({ x: Math.cos(a) * r, y: Math.sin(a) * r, kind: 'stitch' });
      }
      const obj = newObject({ type: 'stitches', stitches }, { type: 'imported' }, 0, name);
      return { objects: [obj], threads: [{ color: '#c8102e', name: 'Imported 1' }] };
    };

    const addImported = (objects: KObject[], threads: Thread[], label: string): ObjectId[] => {
      const cmds: Command[] = [];
      const palette = [...design.palette];
      const map = threads.map((t) => {
        const i = palette.findIndex((p) => p.color.toLowerCase() === t.color.toLowerCase());
        if (i >= 0) return i;
        palette.push(t);
        return palette.length - 1;
      });
      if (palette.length !== design.palette.length) cmds.push({ type: 'set_palette', palette });
      for (const o of objects) cmds.push({ type: 'add_object', object: { ...o, thread: map[o.thread] ?? 0 }, index: null });
      commit({ type: 'batch', commands: cmds, label });
      return objects.map((o) => o.id);
    };

    const importSvgText = (svg: string, options: Partial<SvgImportOptions>): ObjectId[] => {
      const objs: KObject[] = [];
      const threads: Thread[] = [];
      const threadFor = (fill: string | null): number => {
        const c = fill && /^#[0-9a-f]{6}$/i.test(fill) ? fill.toLowerCase() : '#333333';
        let i = threads.findIndex((t) => t.color === c);
        if (i < 0) {
          threads.push({ color: c, name: `SVG ${threads.length + 1}` });
          i = threads.length - 1;
        }
        return i;
      };
      if (typeof DOMParser !== 'undefined') {
        const doc = new DOMParser().parseFromString(svg, 'image/svg+xml');
        doc.querySelectorAll('rect').forEach((el) => {
          const x = Number(el.getAttribute('x') ?? 0);
          const y = Number(el.getAttribute('y') ?? 0);
          const w = Number(el.getAttribute('width') ?? 0);
          const h = Number(el.getAttribute('height') ?? 0);
          objs.push(newObject({ type: 'path', path: rectanglePath({ x, y }, { x: x + w, y: y + h }) }, { type: 'fill', ...defaultFill() }, threadFor(el.getAttribute('fill')), 'SVG rect'));
        });
        doc.querySelectorAll('circle, ellipse').forEach((el) => {
          const cx = Number(el.getAttribute('cx') ?? 0);
          const cy = Number(el.getAttribute('cy') ?? 0);
          const rx = Number(el.getAttribute('r') ?? el.getAttribute('rx') ?? 0);
          const ry = Number(el.getAttribute('r') ?? el.getAttribute('ry') ?? 0);
          objs.push(newObject({ type: 'path', path: ellipsePath({ x: cx - rx, y: cy - ry }, { x: cx + rx, y: cy + ry }) }, { type: 'fill', ...defaultFill() }, threadFor(el.getAttribute('fill')), 'SVG ellipse'));
        });
        doc.querySelectorAll('polygon, polyline').forEach((el) => {
          const nums = (el.getAttribute('points') ?? '').trim().split(/[\s,]+/).map(Number);
          const pts: Point[] = [];
          for (let i = 0; i + 1 < nums.length; i += 2) pts.push({ x: nums[i], y: nums[i + 1] });
          const closed = el.tagName.toLowerCase() === 'polygon';
          if (pts.length > 1)
            objs.push(newObject({ type: 'path', path: polylinePath(pts, closed) }, closed ? { type: 'fill', ...defaultFill() } : { type: 'run', length: 2.5, repeats: 1 }, threadFor(el.getAttribute('fill')), 'SVG shape'));
        });
      }
      if (!objs.length) throw new Error('No supported shapes found in the SVG (mock engine supports rect, circle, ellipse, polygon, polyline).');
      // fit / centre
      const b = boundsOfPoints(objs.flatMap((o) => objectPolylines(o).flatMap((l) => l.points)))!;
      const w = b.max.x - b.min.x || 1;
      const s = options.target_width_mm ? options.target_width_mm / w : 1;
      const cx = (b.min.x + b.max.x) / 2;
      const cy = (b.min.y + b.max.y) / 2;
      const center = options.center !== false;
      const m: [number, number, number, number, number, number] = [s, 0, 0, s, center ? -cx * s : 0, center ? -cy * s : 0];
      objs.forEach((o) => (o.transform = m));
      return addImported(objs, threads, 'Import SVG');
    };

    // Pure geometry (nothing changes); `outline` reads this document's objects.
    const geometry: GeometryApi = {
      outline: (ids) =>
        delay('geometry.outline', (): Path => {
          const sets = ids.map((id) => {
            const o = design.objects.find((x) => x.id === id);
            if (!o) throw new Error('object not found');
            return objectAreaRings(o);
          });
          return pathOfRings(unionAll(sets.filter((s) => s.length)));
        }),
      boolean: (op, a, b) => delay('geometry.boolean', () => booleanPath(op, a, b)),
      offset: (path, distance) => delay('geometry.offset', () => offsetPath(path, distance)),
      simplify: (path, tolerance) => delay('geometry.simplify', () => simplifyPath(path, tolerance)),
      breakApart: (path) => delay('geometry.breakApart', () => breakApartPath(path)),
      divide: (paths, overlap) => delay('geometry.divide', () => dividePaths(paths, overlap)),
      knife: (path, line, overlap) => delay('geometry.knife', () => knifePath(path, line, overlap)),
    };

    const listeners = new Set<(e: DocumentChangedEvent) => void>();
    const emit = (e: DocumentChangedEvent) => listeners.forEach((l) => l(e));
    const engine: MockEngine = {
      platform,
      features: { ...features, ai: features.ai && !!ai },
      host,
      ai,
      mcp,
      ...(tabs
        ? {
            documentId,
            createDocument: () => delay('createDocument', () => makeDocument()),
            activate: () =>
              delay('activate', () => {
                activeDoc = engine;
              }),
            closeDocument: () =>
              delay('closeDocument', () => {
                if (docs.length <= 1) throw new Error('cannot close the last document');
                docs.splice(docs.indexOf(engine), 1);
                if (activeDoc === engine) activeDoc = docs[0];
              }),
            listDocuments: () =>
              delay('listDocuments', () => {
                const active = activeDoc ?? docs[0];
                return [active, ...docs.filter((d) => d !== active)];
              }),
          }
        : {}),
      setSelection: (ids) =>
        delay('setSelection', () => {
          uiSelection = [...ids];
        }),
      onDocumentChanged: (listener) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      state: () => delay('state', docState),
      design: () => delay('design', () => clone(design)),
      newDesign: () =>
        delay('newDesign', () => {
          importReport = null;
          design = newDesign();
          undoStack.length = 0;
          redoStack.length = 0;
          revision++;
          return docState();
        }),
      apply: (c) =>
        delay('apply', () => {
          commit(c);
          return docState();
        }),
      undo: () =>
        delay('undo', () => {
          const u = undoStack.pop();
          if (u) {
            redoStack.push({ design, label: u.label });
            design = u.design;
            revision++;
          }
          return docState();
        }),
      redo: () =>
        delay('redo', () => {
          const r = redoStack.pop();
          if (r) {
            undoStack.push({ design, label: r.label });
            design = r.design;
            revision++;
          }
          return docState();
        }),
      autoSequence: () =>
        delay('autoSequence', () => {
          const ids = [...design.objects].sort((a, b) => a.thread - b.thread).map((o) => o.id);
          commit({ type: 'batch', commands: [{ type: 'reorder', ids }], label: 'Auto-sequence' });
          return docState();
        }),
      pattern: () => delay('pattern', () => patternData(design)),
      previewPattern: (c) =>
        delay('previewPattern', () => {
          const d = clone(design);
          applyTo(d, c);
          syncLinks(d); // ui-decor (K5)
          return patternData(d);
        }),
      // D-96: the mock sews no underlay, travel or locks, so the top stitching is the pattern
      topPattern: (c) =>
        delay('topPattern', () => {
          const d = clone(design);
          if (c) applyTo(d, c);
          syncLinks(d);
          return patternData(d);
        }),
      objectStitches: (id) =>
        delay('objectStitches', () => {
          const o = design.objects.find((x) => x.id === id);
          if (!o) throw new Error('object not found');
          const recs: StitchRecord[] = [];
          // ui-lettering (K4, OS-13): guides have no stitches
          if (o.guide) return encodeBuffer(recs);
          for (const run of generateRuns(o)) {
            if (!run.length) continue;
            recs.push({ x: run[0].x, y: run[0].y, kind: 1, block: 0 });
            for (const p of run) recs.push({ x: p.x, y: p.y, kind: 0, block: 0 });
          }
          return encodeBuffer(recs);
        }),
      objectOutlines: (id) =>
        delay('objectOutlines', () => {
          const o = design.objects.find((x) => x.id === id);
          if (!o) throw new Error('object not found');
          return objectPolylines(o);
        }),
      objectBounds: () =>
        delay('objectBounds', () => {
          const out: Record<ObjectId, Rect> = {};
          for (const o of design.objects) {
            const b = boundsOf(o);
            if (b) out[o.id] = b;
          }
          return out;
        }),
      hitTest: (p, tol) =>
        delay('hitTest', () => {
          for (let i = design.objects.length - 1; i >= 0; i--) {
            const o = design.objects[i];
            if (!o.visible) continue;
            const lines = objectPolylines(o);
            const half = o.stitch.type === 'satin' && o.shape.type === 'path' ? o.stitch.width / 2 : o.shape.type === 'text' ? o.shape.height_mm * 0.15 : 0;
            // even-odd over all closed rings, so holes (e.g. a satin border ring) are not hits
            const inside = lines.filter((l) => l.closed && pointInPolygon(p, l.points)).length % 2 === 1;
            const hollow = o.stitch.type === 'run' || (o.stitch.type === 'satin' && o.stitch.centre_line);
            if (!hollow && inside) return o.id;
            if (lines.some((l) => distToPolyline(p, l) <= tol + half)) return o.id;
          }
          return null;
        }),
      objectsInRect: (r) =>
        delay('objectsInRect', () => design.objects.filter((o) => o.visible && (() => { const b = boundsOf(o); return !!b && rectsIntersect(b, r); })()).map((o) => o.id)),
      stats: () => delay('stats', () => stats(design)),
      validate: () => delay('validate', () => validate(design)),
      machines: () => delay('machines', () => clone(MOCK_MACHINES)),
      fabrics: () => delay('fabrics', () => clone(MOCK_FABRICS)),
      threadCharts: () => delay('threadCharts', () => [clone(chart)]),
      // ui-lettering (K4): more built-in names so the font picker's groups have members (they all draw the mock font)
      fonts: () => delay('fonts', (): FontList => ({ builtin: ['kasnak-sans', 'kasnak-script', 'kasnak-serif', 'kasnak-block', 'kasnak-small'], system: features.systemFonts ? ['Arial', 'Georgia', 'Segoe UI'] : [] })),
      openFile: (name, bytes, options?: MachineImportOptions) =>
        delay('openFile', () => {
          openOptions.push(options === undefined ? { name } : { name, options });
          const ext = name.split('.').pop()?.toLowerCase();
          if (ext === 'kas') {
            importReport = null;
            const parsed = JSON.parse(new TextDecoder().decode(bytes)) as Design & { __assets?: Record<string, string> };
            for (const [k, v] of Object.entries(parsed.__assets ?? {})) assets.set(k, Uint8Array.from(atob(v), (c) => c.charCodeAt(0)));
            delete parsed.__assets;
            design = parsed;
            undoStack.length = 0;
            redoStack.length = 0;
            revision++;
            return [];
          }
          if (ext === 'svg') return importSvgText(new TextDecoder().decode(bytes), { center: true });
          if (['dst', 'vp3', 'pes', 'jef', 'exp', 'tap', 'sew', 'u01'].includes(ext ?? '')) {
            const { objects, threads } = fakeImportedObject(name.replace(/\.[^.]+$/, ''));
            importReport = {
              removed_stitches: options?.min_stitch ? 12 : 0,
              merged_blocks: options?.merge_same_color ? 1 : 0,
              mapped_threads: options?.thread_chart ? 2 : 0,
              max_delta_e: options?.thread_chart ? 3.5 : 0,
              warnings: options?.lenient ? ['Stitch 1,204: unknown command skipped'] : [],
            };
            return addImported(objects, threads, 'Import');
          }
          if (['hus', 'vip', 'pcs', 'pec', 'xxx', 'art'].includes(ext ?? '')) {
            throw new Error(`${(ext ?? '').toUpperCase()} files are not supported yet: export the design as DST, PES or VP3 from the program that made it.`);
          }
          throw new Error(`Unsupported file: ${name}`);
        }),
      saveKas: () =>
        delay('saveKas', () => {
          // Like a real .kas, the backdrop image travels inside the file.
          const a = design.backdrop ? assets.get(design.backdrop.asset) : undefined;
          const out = a ? { ...design, __assets: { [design.backdrop!.asset]: toBase64(a) } } : design;
          return new TextEncoder().encode(JSON.stringify(out));
        }),
      putAsset: (bytes: Uint8Array, fileName: string) =>
        delay('putAsset', () => {
          // Content-addressed like the engine (a cheap FNV-1a hash is enough for the mock).
          let h = 0x811c9dc5;
          for (const b of bytes) h = Math.imul(h ^ b, 0x01000193) >>> 0;
          const ext = fileName.split('.').pop()?.toLowerCase() ?? 'bin';
          const name = `${h.toString(16).padStart(8, '0')}-${bytes.length}.${ext}`;
          assets.set(name, bytes.slice());
          return name;
        }),
      getAsset: (name: string) =>
        delay('getAsset', () => {
          const a = assets.get(name);
          if (!a) throw new Error(`unknown asset ${name}`);
          return a.slice();
        }),
      digitizeBackdropRegion: features.autoDigitize
        ? (point: Point, o: Partial<AutoDigitizeOptions> & { tolerance?: number }) =>
            delay('digitizeBackdropRegion', () => {
              if (!design.backdrop) throw new Error('No tracing image.');
              // ΔE tolerance like the engine (default 12): a wider tolerance grabs a bigger region.
            const r = 4 + (o.tolerance ?? 12) / 2;
              const path = ellipsePath({ x: point.x - r, y: point.y - r }, { x: point.x + r, y: point.y + r });
              const objs = [newObject({ type: 'path', path }, { type: 'fill', ...defaultFill() }, 0, 'Region')];
              const threads = [{ color: '#2a9d8f', name: 'Teal' }];
              if (o.outlines) {
                threads.push({ color: o.outline_color ?? '#1b1b1b', name: 'Contour' });
                objs.push(newObject({ type: 'path', path }, mockOutlineStitch(o), 1, 'Contour'));
              }
              return addImported(objs, threads, 'Digitize region');
            })
        : undefined,
      exportMachine: (format: Format, options?: ExportOptions) =>
        delay('exportMachine', () => {
          machineExports.push(options === undefined ? { format } : { format, options });
          const st = stats(design);
          if (features.maxStitches != null && st.stitch_count > features.maxStitches) throw new Error('Design exceeds the web edition stitch limit.');
          const d = withColorway(design, options?.colorway);
          return new TextEncoder().encode(`MOCK ${format.toUpperCase()} ${st.stitch_count} ${d.palette.map((t) => t.color).join(',')}`);
        }),
      renderPng: (o: Partial<RenderOptions>) =>
        delay('renderPng', () => {
          renders.push({ ...o });
          withColorway(design, o.colorway);
          // 1×1 transparent PNG
          return Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=='), (c) => c.charCodeAt(0));
        }),
      importSvg: (svg, o) => delay('importSvg', () => importSvgText(svg, o)),
      analyzeImage: (image: Uint8Array) =>
        delay('analyzeImage', () => ({
          width_px: 240,
          height_px: 240,
          has_transparency: false,
          background: '#ffffff',
          content_width_px: 200 + (image.length % 7),
          content_height_px: 200,
          suggested_colors: 3,
          palette: ['#2a9d8f', '#e9c46a', '#264653'],
        })),
      readEmb:
        (opts.emb ?? platform === 'desktop')
          ? (bytes: Uint8Array) =>
              delay('readEmb', () => {
                void bytes;
                return (
                  opts.embInfo ?? {
                    title: 'Rose badge',
                    author: 'Mock Studio',
                    subject: null,
                    comments: null,
                    previewJpeg: Uint8Array.from(atob(MOCK_EMB_PREVIEW), (c) => c.charCodeAt(0)),
                  }
                );
              })
          : undefined,
      autoDigitize: (image: Uint8Array, o: Partial<AutoDigitizeOptions>) =>
        delay('autoDigitize', () => {
          if (!features.autoDigitize) throw new Error('Auto-digitize is not available in this edition.');
          void image;
          const w = o.width_mm ?? 80;
          const r = w / 2;
          const outer = ellipsePath({ x: -r, y: -r * 0.8 }, { x: r, y: r * 0.8 });
          const inner = ellipsePath({ x: -r * 0.45, y: -r * 0.45 }, { x: r * 0.45, y: r * 0.45 });
          const objs = [
            newObject({ type: 'path', path: outer }, { type: 'fill', ...defaultFill(), angle_deg: 30 }, 0, 'Region 1'),
            newObject({ type: 'path', path: inner }, { type: 'fill', ...defaultFill(), angle_deg: 120 }, 1, 'Region 2'),
          ];
          const threads = [{ color: '#2a9d8f', name: 'Teal' }, { color: '#e9c46a', name: 'Sand' }, { color: '#264653', name: 'Ink' }];
          // One contrasting contour (colour / stitch like the engine's options), sewn last.
          if (o.outlines) {
            threads.push({ color: o.outline_color ?? '#1b1b1b', name: 'Contour' });
            objs.push(newObject({ type: 'path', path: outer }, mockOutlineStitch(o), threads.length - 1, 'Contour'));
          }
          void o.style;
          void o.line_art;
          // ui-lettering (K4, AD-06): outlines only = the region outlines as guide objects
          if (o.outlines_only) {
            const guides = [outer, inner].map((path, i) => ({ ...newObject({ type: 'path', path }, { type: 'run', length: 2, repeats: 1 }, i, `Outline ${i + 1}`), guide: true }));
            return addImported(guides, threads.slice(0, 2), 'Auto-digitize');
          }
          return addImported(objs, threads, 'Auto-digitize');
        }),
      // ----- wave K1 / K2 (D-46): simplified stand-ins (testing/mockGeometry.ts) -----
      geometry: opts.geometry === false ? undefined : geometry,
      previewColors:
        opts.previewColors === false
          ? undefined
          : (image: Uint8Array, o: Partial<AutoDigitizeOptions>) =>
              delay('previewColors', (): ColorPreview => {
                void image;
                const n = Math.max(1, Math.min(PREVIEW_COLORS.length, o.max_colors || 3));
                const crop = o.crop ?? null;
                let palette = PREVIEW_COLORS.slice(0, n);
                let names: string[] = [];
                if (o.thread_chart) {
                  const known = o.thread_chart === chart.id ? chart : userCharts.find((x) => x.id === o.thread_chart);
                  if (!known) throw new Error(`unknown thread chart ${o.thread_chart}`);
                  const matched = palette.map((c) => nearestThreads(c, known.threads)[0]?.thread ?? { color: c, name: c });
                  palette = matched.map((t) => t.color);
                  names = matched.map((t) => t.name);
                }
                return {
                  png: Uint8Array.from(atob(ONE_PIXEL_PNG), (c) => c.charCodeAt(0)),
                  width_px: crop ? Math.max(1, Math.round(crop.width)) : 240,
                  height_px: crop ? Math.max(1, Math.round(crop.height)) : 240,
                  palette,
                  thread_names: names,
                };
              }),
      densityGrid: opts.densityGrid === false ? undefined : (cell: number) => delay('densityGrid', () => densityGridFromBuffer(patternData(design).buffer, cell)),
      // ----- wave K3 (D-49…D-52): simplified stand-ins -----
      report:
        opts.report === false
          ? undefined
          : (request: ReportRequest) =>
              delay('report', () => {
                reports.push(request);
                withColorway(design, request.colorway);
                const st = stats(design);
                const on = Object.entries(request.sections ?? {}).filter(([, v]) => v).map(([k]) => k);
                return mockPdf(request.page ?? 'a4', [
                  `Kasnak mock ${request.kind}${request.company ? ` - ${request.company}` : ''}`,
                  `Design: ${design.meta.name}  Colourway: ${request.colorway ?? 'main'}`,
                  `Stitches: ${st.stitch_count}  Size: ${st.width_mm.toFixed(1)} x ${st.height_mm.toFixed(1)} mm  Units: ${request.units ?? 'mm'}`,
                  `Customer: ${request.customer ?? '-'}  Logo: ${request.logo ? 'yes' : 'no'}  Mock-up: ${request.mockup_png ? 'yes' : 'no'}`,
                  `Sections: ${on.join(', ') || 'defaults'}`,
                  `Notes: ${request.notes ?? ''}`,
                ]);
              }),
      exportVector:
        opts.exportVector === false
          ? undefined
          : (o: VectorExportOptions) =>
              delay('exportVector', () => {
                vectorExports.push({ ...o });
                return vectorFile(o);
              }),
      importVector:
        opts.importVector === false
          ? undefined
          : (fileName: string, bytes: Uint8Array, o: Partial<SvgImportOptions>) =>
              delay('importVector', () => {
                void bytes;
                const w = o.target_width_mm ?? 40;
                return importSvgText(`<svg><rect x="0" y="0" width="${w}" height="${w / 2}" fill="#2a9d8f"/></svg>`, { ...o, target_width_mm: w, center: o.center ?? true }).map((id) => {
                  void fileName;
                  return id;
                });
              }),
      // D-53: like Rust Design::defaults_upgrade_commands — untouched old satin density / push
      // compensation and old lock stitches move to the new defaults, plus the version; one undo step.
      upgradeDefaults:
        opts.upgradeDefaults === false
          ? undefined
          : () =>
              delay('upgradeDefaults', () => {
                if (design.settings.defaults_version >= DEFAULTS_VERSION) return docState();
                const cmds: Command[] = [];
                const fresh = defaultLocks();
                for (const o of design.objects) {
                  const u = clone(o);
                  if (u.stitch.type === 'satin') {
                    if (u.stitch.auto_spacing !== true && u.stitch.spacing === 0.4) u.stitch.auto_spacing = true;
                    if (u.stitch.push_comp === undefined || u.stitch.push_comp === 0) u.stitch.push_comp = null;
                  }
                  const l = u.locks;
                  const oldLocks = l.style === 'back_and_forth' && l.length === 0.7 && l.count === 3 && l.tie_off_style == null && l.tie_off_length == null && l.tie_off_count == null;
                  if (oldLocks) u.locks = { ...fresh, tie_in: l.tie_in, tie_off: l.tie_off };
                  if (JSON.stringify(u) !== JSON.stringify(o)) cmds.push({ type: 'update_object', object: u });
                }
                cmds.push({ type: 'set_settings', settings: { ...design.settings, defaults_version: DEFAULTS_VERSION } });
                commit({ type: 'batch', commands: cmds, label: 'Update to current defaults' });
                return docState();
              }),
      // D-81 (stand-in for the thread-layer cap): "Remove hidden stitching" on the given / all unlocked fills; no step when nothing changes
      reduceThreadStacks: (ids: ObjectId[]) =>
        delay('reduceThreadStacks', () => {
          const cmds: Command[] = design.objects
            .filter((o) => (!ids.length || ids.includes(o.id)) && !o.locked && o.stitch.type === 'fill' && o.remove_overlaps !== true)
            .map((o) => ({ type: 'update_object', object: { ...clone(o), remove_overlaps: true } }));
          if (cmds.length) commit({ type: 'batch', commands: cmds, label: 'Reduce thread stacks' });
          return docState();
        }),
      lastImportReport: opts.importReport === false ? undefined : () => delay('lastImportReport', () => (importReport ? clone(importReport) : null)),
      // CO-05 / CO-06 engine helpers (the mock reads with the UI's fallback reader and matches with CIEDE2000).
      parseThreadChart:
        opts.chartHelpers === false
          ? undefined
          : (fileName: string, bytes: Uint8Array) =>
              delay('parseThreadChart', (): ImportedChart => {
                const r = parseChartFileDetailed(fileName, bytes);
                const brands = new Set(r.chart.threads.map((t) => t.brand).filter(Boolean));
                return { chart: { id: 'imported', name: r.chart.name, threads: r.chart.threads }, brand: brands.size === 1 ? [...brands][0]! : null, skipped: r.skipped };
              }),
      conversionTable:
        opts.chartHelpers === false
          ? undefined
          : (fromId: string, toId: string) =>
              delay('conversionTable', (): ConversionRow[] => {
                const all = [chart, ...userCharts];
                const from = all.find((x) => x.id === fromId);
                const to = all.find((x) => x.id === toId);
                if (!from || !to) throw new Error(`unknown thread chart ${!from ? fromId : toId}`);
                return from.threads.map((t, i) => {
                  const m = nearestThreads(t.color, to.threads, 1)[0];
                  return { from_index: i, from: t, to_index: m ? m.index : null, to: m ? m.thread : null, delta_e: m ? m.distance : null };
                });
              }),
      setUserCharts:
        opts.userCharts === false
          ? undefined
          : (charts: ThreadChart[]) =>
              delay('setUserCharts', () => {
                userCharts = clone(charts);
              }),
      // ----- wave K4 (ui-lettering, D-54…D-56): simplified stand-ins (testing/mockLettering.ts) -----
      fontInfo: opts.fontInfo === false ? undefined : (font: FontRef) => delay('fontInfo', () => mockFontInfo(font, assets)),
      textToObjects:
        opts.textToObjects === false
          ? undefined
          : (id: ObjectId) =>
              delay('textToObjects', () => {
                commit(mockTextToObjects(design, id, MOCK_STITCH_HELPERS));
                return docState();
              }),
      // MA-16: a satin path becomes two columns (the halves of its bounds); the engine splits by its real columns
      breakIntoColumns:
        opts.breakIntoColumns === false
          ? undefined
          : (id: ObjectId) =>
              delay('breakIntoColumns', () => {
                const i = design.objects.findIndex((x) => x.id === id);
                const o = design.objects[i];
                if (!o || o.stitch.type !== 'satin' || o.shape.type !== 'path') throw new Error('only satin paths can be broken into columns');
                const pts = o.shape.path.subpaths.flatMap((sp) => sp.nodes.map((n) => n.p));
                const xs = pts.map((p) => p.x);
                const ys = pts.map((p) => p.y);
                const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
                const xm = (x0 + x1) / 2;
                const rail = (a: number, b: number, y: number) => ({ subpaths: [{ closed: false, nodes: [{ p: { x: a, y }, kind: 'corner' as const }, { p: { x: b, y }, kind: 'corner' as const }] }] });
                const cols = [[x0, xm], [xm, x1]].map(([a, b]) => ({ ...clone(o), id: crypto.randomUUID(), shape: { type: 'column' as const, rail_a: rail(a, b, y0), rail_b: rail(a, b, y1), rungs: [] } }));
                const cmds: Command[] = [{ type: 'remove_objects', ids: [id] }];
                cols.forEach((object, k) => cmds.push({ type: 'add_object', object, index: i + k }));
                commit({ type: 'batch', commands: cmds, label: 'Break into columns' });
                return docState();
              }),
      convertFont:
        (opts.convertFont ?? platform === 'desktop')
          ? (fileName: string, bytes: Uint8Array) =>
              delay('convertFont', () => {
                convertedFonts.push(fileName);
                return mockConvertFont(fileName, bytes);
              })
          : undefined,
      exportRoster:
        opts.exportRoster === false
          ? undefined
          : (format: Format, options: { combined: boolean; colorway?: number | null }) =>
              delay('exportRoster', () => {
                rosterExports.push({ format, options: { ...options } });
                return mockRosterFiles(withColorway(design, options.colorway), format, options.combined, (d) => stats(d).stitch_count);
              }),
      // ----- wave K5 (ui-hooping, D-58): split by hoop field (testing/mockHooping.ts) -----
      // ui-k45 (glyphLayout / hooping preview): `preview` plans a copy with other hoopings / settings
      hoopingPlan:
        opts.hooping === false
          ? undefined
          : (preview?: { hoopings?: Hooping[]; settings?: HoopingSettings }) =>
              delay('hoopingPlan', () => {
                hoopingPlanPreviews.push(preview ? clone(preview) : null);
                return mockHoopingPlan(withHoopingPreview(design, preview), sewingParts);
              }),
      // ui-k45 (glyphLayout / hooping preview): one hooping's stream in hoop coordinates; letter placements
      hoopingPattern:
        (opts.hoopingPattern ?? opts.hooping) === false
          ? undefined
          : (index: number) =>
              delay('hoopingPattern', (): PatternData => {
                const r = mockHoopingPattern(design, sewingParts, index, design.settings.trim_threshold ?? machineOf(design).trim_threshold);
                return { revision, buffer: encodeBuffer(r.records), threads: r.threads };
              }),
      glyphLayout:
        opts.glyphLayout === false
          ? undefined
          : (id: ObjectId) =>
              delay('glyphLayout', () => {
                const o = design.objects.find((x) => x.id === id);
                if (!o) throw new Error(`no object ${id}`);
                return mockGlyphLayout(o);
              }),
      exportHoopings:
        opts.hooping === false
          ? undefined
          : (format: Format, options?: ExportOptions) =>
              delay('exportHoopings', () => {
                hoopingExports.push(options === undefined ? { format } : { format, options });
                const d = withColorway(design, options?.colorway);
                return mockHoopingFiles(d, format, mockHoopingPlan(d, sewingParts));
              }),
      // ----- wave K5 (ui-decor, D-59…D-61): simplified stand-ins (testing/mockDecor.ts) -----
      builtinMotifs: opts.decor === false ? undefined : () => delay('builtinMotifs', () => mockBuiltinMotifs()),
      motifFromObject:
        opts.decor === false
          ? undefined
          : (id: ObjectId) =>
              delay('motifFromObject', () => {
                const o = design.objects.find((x) => x.id === id);
                if (!o) throw new Error('object not found');
                return mockMotifFromObject(o, objectPolylines(o));
              }),
      splitObjectAt:
        opts.decor === false
          ? undefined
          : (id: ObjectId, point: Point) =>
              delay('splitObjectAt', () => {
                commit(mockSplitCommand(design, id, point));
                return docState();
              }),
      batchApplique:
        opts.decor === false
          ? undefined
          : (ids: ObjectId[]) =>
              delay('batchApplique', () => {
                commit(mockBatchCommand(design, ids));
                return docState();
              }),
      mock: {
        get nextOpenFile() {
          return hooks.nextOpenFile;
        },
        set nextOpenFile(v) {
          hooks.nextOpenFile = v;
        },
        saved,
        settings,
        autosaves,
        clearedRecoveries,
        urls,
        calls,
        documents: () => docs.slice(),
        active: () => activeDoc ?? docs[0],
        openFiles: (files) => openFilesListeners.forEach((l) => l(files)),
        selection: () => uiSelection.slice(),
        getDesign: () => clone(design),
        openOptions,
        reports,
        vectorExports,
        renders,
        exports: machineExports,
        userCharts: () => clone(userCharts),
        written,
        revealed,
        // ui-lettering (K4)
        rosterExports,
        convertedFonts,
        // ui-hooping (K5)
        hoopingExports,
        hoopingPlanPreviews, // ui-k45 (glyphLayout / hooping preview)
        externalChange: (command, label) => {
          commit(command.type === 'batch' ? { ...command, label } : { type: 'batch', commands: [command], label });
          activity.unshift({ at: new Date().toISOString(), tool: 'edit_design', ok: true, change: label });
          emit({ revision, source: 'mcp', label });
        },
        restart: (d) => {
          if (d) design = clone(d);
          undoStack.length = 0;
          redoStack.length = 0;
          revision = 1;
          emit({ revision, source: 'engine-restart', label: null });
        },
      },
    };
    docs.push(engine);
    return engine;
  };

  const first = makeDocument(opts.design);
  for (const d of opts.moreDocuments ?? []) makeDocument(d);
  activeDoc = first;
  return first;
}

// ----- AI -----------------------------------------------------------------------------------------

function createMockAi(getDesign: () => Design): AiApi {
  const presets: AiProviderConfig[] = [
    { id: 'ollama', name: 'Ollama', kind: 'open_ai_compatible', base_url: 'http://localhost:11434/v1', model: 'llama3.1', vision_model: null, local: true, consented: false },
    { id: 'lmstudio', name: 'LM Studio', kind: 'open_ai_compatible', base_url: 'http://localhost:1234/v1', model: 'local-model', vision_model: null, local: true, consented: false },
    { id: 'openai', name: 'OpenAI', kind: 'open_ai_compatible', base_url: 'https://api.openai.com/v1', model: 'gpt-4o-mini', vision_model: null, local: false, consented: false },
    { id: 'anthropic', name: 'Anthropic', kind: 'anthropic', base_url: 'https://api.anthropic.com', model: 'claude-sonnet', vision_model: null, local: false, consented: false },
    { id: 'gemini', name: 'Google Gemini', kind: 'gemini', base_url: 'https://generativelanguage.googleapis.com', model: 'gemini-flash', vision_model: null, local: false, consented: false },
  ];
  let providers: AiProvider[] = [];
  const keys = new Map<string, string>();
  const list = () => providers.map((p) => ({ ...p, has_key: keys.has(p.id) }));
  return {
    presets: async () => clone(presets),
    providers: async () => list(),
    saveProvider: async (config, apiKey) => {
      if (apiKey === '') keys.delete(config.id);
      else if (apiKey) keys.set(config.id, apiKey);
      const p = { ...config, has_key: keys.has(config.id) };
      providers = providers.some((x) => x.id === config.id) ? providers.map((x) => (x.id === config.id ? p : x)) : [...providers, p];
      return list();
    },
    removeProvider: async (id) => {
      providers = providers.filter((p) => p.id !== id);
      keys.delete(id);
      return list();
    },
    testProvider: async (id) => {
      const p = providers.find((x) => x.id === id);
      if (!p) return { ok: false, message: 'Unknown provider' };
      if (!p.local && !keys.has(id)) return { ok: false, message: 'No API key stored for this provider.' };
      return { ok: true, message: `Connected to ${p.name} (mock).` };
    },
    listModels: async (id) => {
      const p = providers.find((x) => x.id === id);
      return p ? [p.model, `${p.model}-large`, `${p.model}-mini`] : [];
    },
    // AD-10: a vision model turns each digitized fill region by 15° (mock proposal).
    suggestRegions: async (_providerId, image, regions): Promise<AiTurn> => {
      await new Promise((r) => setTimeout(r, 50));
      void image;
      const d = getDesign();
      const cmds: Command[] = [];
      const changes: string[] = [];
      for (const o of d.objects.filter((x) => regions.includes(x.id))) {
        if (o.stitch.type !== 'fill') continue;
        const angle = (o.stitch.angle_deg + 15) % 180;
        cmds.push({ type: 'update_object', object: { ...o, stitch: { ...o.stitch, angle_deg: angle } } });
        changes.push(`${o.name || 'Region'}: fill angle → ${angle}°`);
      }
      const proposal: Command | null = cmds.length ? { type: 'batch', commands: cmds, label: 'AI: improve regions' } : null;
      return { reply: proposal ? `I suggest ${cmds.length} change${cmds.length > 1 ? 's' : ''} to the regions.` : 'The regions look fine.', proposal, changes, usage: { input_tokens: 1500, output_tokens: 80 } };
    },
    chat: async (_providerId, messages, selection): Promise<AiTurn> => {
      await new Promise((r) => setTimeout(r, 300));
      const d = getDesign();
      const last = messages[messages.length - 1]?.content.toLowerCase() ?? '';
      const targets = d.objects.filter((o) => (selection.length ? selection.includes(o.id) : true));
      const cmds: Command[] = [];
      const changes: string[] = [];
      if (/satin/.test(last)) {
        for (const o of targets.filter((x) => x.shape.type === 'path' && x.stitch.type !== 'satin')) {
          cmds.push({ type: 'update_object', object: { ...o, stitch: { type: 'satin', ...defaultSatin() } } });
          changes.push(`${o.name || 'Object'}: stitch type → satin`);
        }
      }
      if (/bold|kalın/.test(last)) {
        for (const o of targets.filter((x) => x.shape.type === 'text')) {
          if (o.shape.type !== 'text') continue;
          cmds.push({ type: 'update_object', object: { ...o, shape: { ...o.shape, weight: Math.min(2, o.shape.weight + 0.3) } } });
          changes.push(`${o.name || 'Text'}: weight → ${(o.shape.weight + 0.3).toFixed(1)}`);
        }
      }
      if (/dens|sık/.test(last)) {
        for (const o of targets.filter((x) => x.stitch.type === 'fill')) {
          if (o.stitch.type !== 'fill') continue;
          cmds.push({ type: 'update_object', object: { ...o, stitch: { ...o.stitch, spacing: Math.max(0.3, o.stitch.spacing - 0.05) } } });
          changes.push(`${o.name || 'Fill'}: row spacing → ${(o.stitch.spacing - 0.05).toFixed(2)} mm`);
        }
      }
      const proposal: Command | null = cmds.length ? { type: 'batch', commands: cmds, label: 'AI assistant' } : null;
      return {
        reply: proposal
          ? `I prepared ${cmds.length} change${cmds.length > 1 ? 's' : ''}. Preview them on the canvas, then apply or discard.`
          : 'This mock assistant understands requests about "satin", "bolder" text and "denser" fills.',
        proposal,
        changes,
        usage: { input_tokens: 812, output_tokens: 64 },
      };
    },
  };
}

function polyLen(p: Point[]): number {
  let l = 0;
  for (let i = 1; i < p.length; i++) l += dist(p[i - 1], p[i]);
  return l;
}

/** Point at normalised arc length `t` (0..1) along a polyline. */
function pointAt(p: Point[], t: number): Point {
  const total = polyLen(p);
  let target = Math.max(0, Math.min(1, t)) * total;
  for (let i = 1; i < p.length; i++) {
    const d = dist(p[i - 1], p[i]);
    if (target <= d || i === p.length - 1) {
      const k = d > 0 ? Math.min(1, target / d) : 0;
      return { x: p[i - 1].x + (p[i].x - p[i - 1].x) * k, y: p[i - 1].y + (p[i].y - p[i - 1].y) * k };
    }
    target -= d;
  }
  return p[p.length - 1];
}

/** A small but valid one-page PDF with lines of text (the mock report, so PDF viewers show something). */
function mockPdf(page: 'a4' | 'letter', lines: string[]): Uint8Array {
  const [w, h] = page === 'letter' ? [612, 792] : [595, 842];
  const esc = (t: string) => t.replace(/[^\x20-\x7e]/g, '?').replace(/([()\\])/g, '\\$1');
  const text = lines.map((l, i) => `BT /F1 ${i === 0 ? 18 : 11} Tf 56 ${h - 72 - i * 22} Td (${esc(l)}) Tj ET`).join('\n');
  const objs = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${w} ${h}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>`,
    `<< /Length ${text.length} >>\nstream\n${text}\nendstream`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
  ];
  let out = '%PDF-1.4\n';
  const offsets: number[] = [];
  objs.forEach((o, i) => {
    offsets.push(out.length);
    out += `${i + 1} 0 obj\n${o}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n${offsets.map((o) => `${String(o).padStart(10, '0')} 00000 n \n`).join('')}`;
  out += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return new TextEncoder().encode(out);
}

function toBase64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** The contour stitch an auto-digitize option set asks for (run / triple / satin line). */
function mockOutlineStitch(o: Partial<AutoDigitizeOptions>): KObject['stitch'] {
  if (o.outline_style === 'satin') return { type: 'satin', ...defaultSatin(), width: o.outline_width_mm ?? 0.9, centre_line: true };
  return { type: 'run', length: 2, repeats: o.outline_style === 'run' ? 1 : 3 };
}
