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
  Baseline,
  Command,
  Design,
  DesignStats,
  DocState,
  DocumentChangedEvent,
  EngineApi,
  FabricProfile,
  Features,
  FontList,
  Format,
  HostApi,
  KObject,
  MachineProfile,
  McpActivity,
  McpApi,
  McpStatus,
  ObjectId,
  PatternData,
  PickedFile,
  Point,
  Polyline,
  RecoveryInfo,
  Rect,
  RenderOptions,
  SvgImportOptions,
  Thread,
  ThreadChart,
  Warning,
} from '@kasnak/engine-api';
import { defaultFill, defaultSatin, newObject } from '@kasnak/engine-api';
import { flattenPath, transformPolyline, polylinePath } from '../lib/bezier';
import {
  applyAffine,
  boundsOfPoints,
  dist,
  distToPolyline,
  IDENTITY_AFFINE,
  pointInPolygon,
  rectsIntersect,
} from '../lib/geometry';
import { ellipsePath, rectanglePath } from '../lib/shapes';
import { encodeBuffer, type StitchRecord } from '../lib/stitchBuffer';
import { CAP_HEIGHT, GLYPH_ADVANCE, SPACE_ADVANCE, glyphStrokes } from './mockFont';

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
    settings: { machine: 'generic-vp3', hoop: null, fabric: 'woven-cotton', travel_threshold: 2, trim_threshold: null, thread_chart: null, defaults_version: 1 },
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
    case 'path':
      return flattenPath(s.path, 0.1).map((l) => transformPolyline(l, m));
    case 'column':
      return [...flattenPath(s.rail_a, 0.1), ...flattenPath(s.rail_b, 0.1)].map((l) => transformPolyline(l, m));
    case 'points':
      return [{ points: s.points.map((p) => applyAffine(m, p)), closed: false }];
    case 'stitches':
      return [{ points: s.stitches.filter((c) => c.kind === 'stitch').map((p) => applyAffine(m, p)), closed: false }];
    case 'text':
      return textStrokes(o).map((pts) => ({ points: pts, closed: false }));
  }
}

function textStrokes(o: KObject): Point[][] {
  if (o.shape.type !== 'text') return [];
  const s = o.shape;
  const m = o.transform ?? IDENTITY_AFFINE;
  const scale = s.height_mm / CAP_HEIGHT;
  const lines = s.text.split('\n');
  const out: Point[][] = [];
  lines.forEach((line, li) => {
    const chars = [...line];
    const width = chars.reduce((w, ch) => w + (glyphStrokes(ch) ? GLYPH_ADVANCE : SPACE_ADVANCE), 0) * scale + chars.length * s.letter_spacing;
    let x0 = s.align === 'left' ? 0 : s.align === 'right' ? -width : -width / 2;
    const yBase = li * s.height_mm * s.line_spacing;
    for (const ch of chars) {
      const g = glyphStrokes(ch);
      if (g) {
        for (const stroke of g) {
          const pts = stroke.map((p) => {
            const lx = x0 + p.x * scale;
            const ly = yBase + (p.y - CAP_HEIGHT) * scale;
            return applyAffine(m, bend(lx, ly, s.baseline));
          });
          out.push(pts);
        }
      }
      x0 += (g ? GLYPH_ADVANCE : SPACE_ADVANCE) * scale + s.letter_spacing;
    }
  });
  return out;
}

function bend(x: number, y: number, b: Baseline): Point {
  if (b.type === 'arc' || b.type === 'circle') {
    const r = b.radius;
    const up = b.type === 'circle' || b.clockwise;
    if (up) {
      const th = x / r;
      const rr = r - y; // y is negative above the baseline
      return { x: rr * Math.sin(th), y: r - rr * Math.cos(th) };
    }
    const th = -x / r;
    const rr = r + y;
    return { x: -rr * Math.sin(th), y: -r + rr * Math.cos(th) };
  }
  return { x, y };
}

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
  if (o.shape.type === 'text') {
    const strokes = textStrokes(o);
    const s = o.shape;
    const glyph = s.glyph_stitch === 'auto' ? (s.height_mm < 5 ? 'run' : 'satin') : s.glyph_stitch;
    const width = Math.max(0.6, s.height_mm * 0.11 * s.weight);
    return strokes.map((pts) => (glyph === 'run' ? resample(pts, 2, false) : zigzag(pts, width, 0.45, false, s.angle_deg ?? null)));
  }
  const lines = objectPolylines(o);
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
      return [...lines.map((l) => resample(l.points, 2.5, l.closed)), ...lines.map((l) => zigzag(l.points, st.cover_width, st.cover_spacing, l.closed))];
    case 'manual':
      return lines.map((l) => l.points);
    default:
      return lines.map((l) => resample(l.points, 2.5, l.closed));
  }
}

// ----- engine -------------------------------------------------------------------------------------

export interface MockEngineOptions {
  platform?: 'desktop' | 'web';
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
}

export interface MockEngine extends EngineApi {
  /** Test hooks. */
  mock: {
    /** File returned by the next host.openFile (null = cancel). */
    nextOpenFile: PickedFile | null | undefined;
    saved: { name: string; data: Uint8Array; path?: string }[];
    settings: Map<string, unknown>;
    autosaves: { name: string; kas: Uint8Array }[];
    urls: string[];
    calls: string[];
    getDesign(): Design;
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
  let design: Design = opts.design ? clone(opts.design) : newDesign();
  let revision = 1;
  const undoStack: { design: Design; label: string }[] = [];
  const redoStack: { design: Design; label: string }[] = [];
  const latency = opts.latencyMs ?? 0;
  const chart = mockChart();
  const settings = new Map<string, unknown>(Object.entries(opts.settings ?? {}));
  let recovery = opts.recovery ?? null;
  const saved: MockEngine['mock']['saved'] = [];
  const autosaves: MockEngine['mock']['autosaves'] = [];
  const urls: string[] = [];
  const calls: string[] = [];
  const hooks = { nextOpenFile: undefined as PickedFile | null | undefined };

  const delay = async <T>(name: string, v: () => T): Promise<T> => {
    calls.push(name);
    if (latency) await new Promise((r) => setTimeout(r, latency));
    return v();
  };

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
        d.objects[i] = clone(c.object);
        break;
      }
      case 'remove_objects':
        d.objects = d.objects.filter((o) => !c.ids.includes(o.id));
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
      case 'batch':
        for (const sub of c.commands) applyTo(d, sub);
        break;
    }
  };

  const commit = (c: Command) => {
    const next = clone(design);
    applyTo(next, c);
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
    for (const o of d.objects) {
      if (!o.visible) continue;
      const runs = generateRuns(o).filter((r) => r.length > 0);
      if (!runs.length) continue;
      if (o.thread !== curThread) {
        if (last && block >= 0) records.push({ x: last.x, y: last.y, kind: 2, block }, { x: last.x, y: last.y, kind: 3, block });
        block++;
        curThread = o.thread;
        threads.push(clone(d.palette[o.thread] ?? { color: '#000000', name: '?' }));
      }
      for (const run of runs) {
        const start = run[0];
        if (last && dist(last, start) > 1) {
          if (dist(last, start) >= trimAt) records.push({ x: last.x, y: last.y, kind: 2, block });
          records.push({ x: start.x, y: start.y, kind: 1, block });
        } else if (!last) records.push({ x: start.x, y: start.y, kind: 1, block });
        for (const p of run) records.push({ x: p.x, y: p.y, kind: 0, block });
        last = run[run.length - 1];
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
    for (const r of records) {
      if (r.kind === 0) stitches++;
      else if (r.kind === 1) jumps++;
      else if (r.kind === 2) trims++;
      else if (r.kind === 3) colors++;
    }
    const b = boundsOfPoints(records.filter((r) => r.kind === 0));
    return {
      object_count: d.objects.length,
      stitch_count: stitches,
      jump_count: jumps,
      trim_count: trims,
      color_changes: colors,
      stops: 0,
      thread_count: threads.length,
      width_mm: b ? b.max.x - b.min.x : 0,
      height_mm: b ? b.max.y - b.min.y : 0,
      estimated_seconds: (stitches / 800) * 60 + trims * 6 + colors * 30,
    };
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
    if (h && (st.width_mm > h.width || st.height_mm > h.height))
      out.push({ severity: 'error', code: 'hoop_too_small', message: `The design (${st.width_mm.toFixed(0)} × ${st.height_mm.toFixed(0)} mm) is larger than the hoop.`, object: null, position: null });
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
    async autosave(name, kas) {
      autosaves.push({ name, kas });
    },
    async takeRecovery() {
      const r = recovery;
      recovery = null;
      return r;
    },
    async clearRecovery() {
      recovery = null;
    },
    async openUrl(url) {
      urls.push(url);
      if (typeof window !== 'undefined' && typeof window.open === 'function' && !/jsdom/i.test(navigator.userAgent)) window.open(url, '_blank', 'noopener');
    },
  };

  const ai = (opts.ai ?? !web) ? createMockAi(() => design) : null;

  // ----- MCP (D-32) -----
  const listeners = new Set<(e: DocumentChangedEvent) => void>();
  const emit = (e: DocumentChangedEvent) => listeners.forEach((l) => l(e));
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

  const engine: MockEngine = {
    platform,
    features: { ...features, ai: features.ai && !!ai },
    host,
    ai,
    mcp,
    onDocumentChanged: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    state: () => delay('state', docState),
    design: () => delay('design', () => clone(design)),
    newDesign: () =>
      delay('newDesign', () => {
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
        return patternData(d);
      }),
    objectStitches: (id) =>
      delay('objectStitches', () => {
        const o = design.objects.find((x) => x.id === id);
        if (!o) throw new Error('object not found');
        const recs: StitchRecord[] = [];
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
    fonts: () => delay('fonts', (): FontList => ({ builtin: ['kasnak-sans', 'kasnak-script'], system: features.systemFonts ? ['Arial', 'Georgia', 'Segoe UI'] : [] })),
    openFile: (name, bytes) =>
      delay('openFile', () => {
        const ext = name.split('.').pop()?.toLowerCase();
        if (ext === 'kas') {
          const parsed = JSON.parse(new TextDecoder().decode(bytes)) as Design;
          design = parsed;
          undoStack.length = 0;
          redoStack.length = 0;
          revision++;
          return [];
        }
        if (ext === 'svg') return importSvgText(new TextDecoder().decode(bytes), { center: true });
        if (['dst', 'vp3', 'pes', 'jef', 'exp'].includes(ext ?? '')) {
          const { objects, threads } = fakeImportedObject(name.replace(/\.[^.]+$/, ''));
          return addImported(objects, threads, 'Import');
        }
        throw new Error(`Unsupported file: ${name}`);
      }),
    saveKas: () => delay('saveKas', () => new TextEncoder().encode(JSON.stringify(design))),
    exportMachine: (format: Format) =>
      delay('exportMachine', () => {
        const st = stats(design);
        if (features.maxStitches != null && st.stitch_count > features.maxStitches) throw new Error('Design exceeds the web edition stitch limit.');
        return new TextEncoder().encode(`MOCK ${format.toUpperCase()} ${st.stitch_count}`);
      }),
    renderPng: (o: Partial<RenderOptions>) =>
      delay('renderPng', () => {
        void o;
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
        if (o.outlines) objs.push(newObject({ type: 'path', path: outer }, { type: 'run', length: 2, repeats: 3 }, 2, 'Outline'));
        return addImported(objs, [{ color: '#2a9d8f', name: 'Teal' }, { color: '#e9c46a', name: 'Sand' }, { color: '#264653', name: 'Ink' }], 'Auto-digitize');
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
      urls,
      calls,
      getDesign: () => clone(design),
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
  return engine;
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
